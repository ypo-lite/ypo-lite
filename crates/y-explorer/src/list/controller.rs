//! The list of the folder shown (phase 1, milestone M2): the listing fed by
//! the lister, sorted by what the model says, with the hidden and system
//! entries kept out of sight unless asked for. It turns what its list tells it
//! into [`Event`]s for the app, which owns the model.
//!
//! The list itself is behind [`ListControl`] (`control.rs`): ours, drawn by
//! us ([`OwnList`]). What the rows show is in [`Rows`] (`rows.rs`), which the
//! view and the list share.
//!
//! Files: `git.rs` (the git look, deleted files), `keep.rs` (memory, names,
//! what to select), `naming.rs` (renaming in place), `selected.rs` (the
//! selection, a row under a point), `status.rs` (the status line),
//! `notify.rs` (what the list tells), `edgescroll.rs`.

pub mod control;
mod edgescroll;
mod git;
mod keep;
mod naming;
mod notify;
pub mod rows;
mod selected;
mod status;

use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::controls::dark::UxDark;
use crate::controls::text::{format_size, group_digits, message_font};
use crate::icons::system::IconIndex;
use crate::list::read::lister::{Lister, Update, take};
use crate::list::read::{Collation, Listing, SortKey};
use crate::look::Look;
use crate::tab;
use crate::tab::complete::Subfolders;
use crate::tab::display::Display;
use crate::tab::history::ViewMemory;
use crate::tab::names::{self, NameError};
use crate::vcs::badge::{BadgeLook, DeletedFade};
use crate::vcs::marks::RowStates;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateFontIndirectW, DeleteObject, GetObjectW, HFONT, LOGFONTW, ScreenToClient,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, VK_ADD, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F2, VK_F5, VK_F9,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN, VK_SHIFT, VK_SUBTRACT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, MoveWindow};
use windows::core::Result;
use y_core::icon::guard;

use crate::icons::filecache;
use crate::icons::listimages;
use crate::list::name_box;
use crate::vcs::gitstyle;

use crate::list::control::OwnList;
use control::{Column, ListControl, Notice};
use rows::{Rows, SharedRows, colors, rgba};

pub use crate::win_msgs::WM_LIST_MIDDLE;

/// Selections above this many rows are counted but not summed.
const SUM_LIMIT: usize = 2000;

/// What the app is told about.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// A double-click on this row.
    Open(usize),
    /// Enter: what is selected, or this row (the caret's) alone.
    OpenSelection(usize),
    /// `Tab` (or `Shift+Tab`): the keyboard and the focus pane go to the
    /// other list (dual pane).
    OtherPane,
    Up,
    Refresh,
    ToggleHidden,
    /// Esc in the list while a filter is on: the filter goes.
    ClearFilter,
    /// Esc in the list with no filter: a cut is cancelled (own list plan, N1).
    CancelCut,
    /// F9: trim the working set (what `--stats` uses to see what the process
    /// really needs).
    Trim,
    /// A click on a column header.
    Sort(SortKey),
    /// A right click on the header: its menu, about `column` (the one under
    /// the pointer, if any), at `at` (screen).
    HeaderMenu {
        column: Option<Column>,
        at: (i32, i32),
    },
    /// The selection changed (the status line shows it).
    Selection,
    /// `Ctrl` + wheel, `Ctrl` `+` / `-`: the pictures one size larger
    /// (`true`) or smaller, in our list.
    Zoom(bool),
    /// F2: rename the focused item in place.
    Rename,
    /// Ctrl+Shift+N: a new folder, named as soon as it exists.
    NewFolder,
    /// Ctrl+C or Ctrl+X on the selection (`cut`: to move when pasted).
    Copy {
        cut: bool,
    },
    /// Ctrl+V: what is on the clipboard goes into the folder shown.
    Paste,
    /// Ctrl+Shift+C: the selected paths as text.
    CopyPath,
    /// The user started dragging the selection out of the list.
    Drag,
    /// Ctrl+Enter (a background tab) or Ctrl+Shift+Enter (a tab that opens
    /// in front): the selected folders each in a new tab.
    OpenInTabs {
        foreground: bool,
    },
    /// Delete (to the Recycle Bin) or Shift+Delete (for good) on the selection.
    Delete {
        permanent: bool,
    },
    /// The edit box ended with a name that is valid and new.
    Renamed {
        row: usize,
        name: String,
    },
}

/// Items to select once the listing has them (what was just renamed or
/// created; what was selected before a quiet refresh), and what else to
/// restore.
struct Pending {
    names: Vec<String>,
    /// Open the name for editing (one item only).
    rename: bool,
    /// The row that was at the top of the view, to put back.
    top: Option<usize>,
    /// Give the list the focus (it had it, or a new item wants it).
    focus: bool,
}

enum State {
    Loading,
    Done,
    Failed(String),
}

/// The looks the application gives the folders directly in a folder, by name
/// in ASCII lower case.
pub type LooksIn = fn(&str) -> HashMap<String, Look>;

pub struct View {
    looks_in: LooksIn,
    list: Box<dyn ListControl>,
    /// What the rows show, which the list reads too. **Never borrowed mutably
    /// across a call to the list or to Windows** (see `rows.rs`).
    model: SharedRows,
    lister: Lister,
    generation: u64,
    /// The sort the tab asks for; [`View::effective_sort`] is what applies.
    sort: (SortKey, bool),
    /// The git column there is: none, or whether it is in words.
    column: Option<bool>,
    /// The icons of their types, asked by name: no file is read.
    deleted_icons: IconIndex,
    dpi: u32,
    hide_hidden: bool,
    /// The folders are listed before the files: the tab's wish.
    folders_first: bool,
    /// The type-to-filter text (D9) the list shows, and the one a tab being
    /// shown asks for (`restore`), taken by the next `show`.
    filter: String,
    pending_filter: Option<String>,
    state: State,
    requested: Instant,
    /// The last listing's time to the first rows and to the end.
    first_rows: Option<Duration>,
    read: Duration,
    /// The numbers of the listing that just ended, until taken.
    report: Option<Report>,
    parent: HWND,
    /// The row being renamed and its edit box.
    editing: Option<(usize, HWND)>,
    pending: Option<Pending>,
    /// A listing ended, until the folder tree takes it: the folder's
    /// last-write time, or `None` if it failed.
    ended: Option<Option<i64>>,
    /// Files held near the top or the bottom: the rows scroll.
    edge: edgescroll::EdgeScroll,
}

/// The names of the paths of `made` that are right in `dir` (case ignored,
/// as the file system does).
fn arrived_here(dir: &str, made: &[String]) -> Vec<String> {
    let dir = dir.trim_end_matches('\\');
    made.iter()
        .filter_map(|path| path.rsplit_once('\\'))
        .filter(|(parent, name)| !name.is_empty() && parent.eq_ignore_ascii_case(dir))
        .map(|(_, name)| name.to_string())
        .collect()
}

/// How one listing went, for the `--stats` log.
pub struct Report {
    pub dir: String,
    /// Entries read, and rows shown (the hidden ones are not).
    pub entries: usize,
    pub rows: usize,
    /// From the request to the first rows reaching the list.
    pub first_rows: Option<Duration>,
    /// On the lister's thread, request to last entry, icons included.
    pub read: Duration,
    /// On the UI thread, once the last batch is in.
    pub sort: Duration,
    /// From the request to the list showing everything, sorted.
    pub shown: Duration,
    /// What the entry store itself holds (names, entries, order), after it
    /// gave back its spare capacity.
    pub store_bytes: usize,
    pub error: Option<String>,
}

impl View {
    /// Creates the list as a child of `parent`; results of the lister are
    /// posted to `parent` as `listed` (`WM_LISTED` for the main pane).
    pub fn new(
        parent: HWND,
        dpi: u32,
        hide_hidden: bool,
        listed: u32,
        looks_in: LooksIn,
    ) -> Result<Self> {
        let font = message_font(dpi);
        let model = Rc::new(RefCell::new(Rows {
            listing: Listing::default(),
            dir: String::new(),
            folder_looks: HashMap::new(),
            local: false,
            dark: false,
            text_color: rgba(colors(false).1),
            git: None,
            badges: None,
            deleted: None,
            font,
            struck: struck_through(font),
            dpi,
            pixels: listimages::base(),
        }));
        listimages::hold(listimages::base());
        let list: Box<dyn ListControl> =
            Box::new(OwnList::create(parent, dpi, font, model.clone())?);
        Ok(Self {
            looks_in,
            list,
            model,
            lister: Lister::new(parent, listed, false),
            generation: 0,
            sort: (SortKey::Name, false),
            column: None,
            deleted_icons: IconIndex::new(false),
            dpi,
            hide_hidden,
            folders_first: true,
            filter: String::new(),
            pending_filter: None,
            state: State::Done,
            requested: Instant::now(),
            first_rows: None,
            read: Duration::ZERO,
            report: None,
            parent,
            editing: None,
            pending: None,
            ended: None,
            edge: edgescroll::EdgeScroll::default(),
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.list.hwnd()
    }

    /// Paints the rows again (what they show changed elsewhere: the marks of
    /// the clipboard).
    pub fn repaint(&self) {
        self.list.repaint();
    }

    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: our own child window.
        let _ = unsafe { MoveWindow(self.hwnd(), x, y, width, height, true) };
    }

    /// The font and the columns follow the DPI.
    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        let font = message_font(dpi);
        let (old, old_struck) = {
            let mut rows = self.model.borrow_mut();
            rows.dpi = dpi;
            (
                std::mem::replace(&mut rows.font, font),
                std::mem::replace(&mut rows.struck, struck_through(font)),
            )
        };
        self.list.set_dpi(dpi, font, self.column);
        // SAFETY: the old fonts are no longer selected anywhere.
        unsafe {
            let _ = DeleteObject(old.into());
            let _ = DeleteObject(old_struck.into());
        }
    }

    /// The dark or light look of the list.
    pub fn apply_theme(&mut self, ux: &UxDark, dark: bool) {
        {
            let mut rows = self.model.borrow_mut();
            rows.dark = dark;
            rows.text_color = rgba(colors(dark).1);
        }
        self.list.apply_theme(ux, dark);
    }

    /// How the selection is painted: as the focus pane's or not, or as the
    /// keyboard says (`None`, one pane).
    pub fn set_emphasis(&mut self, emphasis: Option<bool>) {
        self.list.set_emphasis(emphasis);
    }

    /// Reads the folder shown again, keeping the selection and the place in
    /// the list (something changed on disk).
    pub fn reread(&mut self) {
        let dir = self.dir().to_string();
        self.remember_selection();
        self.show(&dir, self.sort);
    }

    /// Whether the entry called `name` is a row of the list now. A name the
    /// folder does not have yet counts as shown (the read will tell).
    pub fn shows_name(&self, name: &str) -> bool {
        let rows = self.model.borrow();
        rows.listing
            .find_name(name)
            .is_none_or(|index| rows.listing.row_of(index).is_some())
    }

    /// Lists `dir` (on the lister's thread; a newer call cancels an older
    /// one) sorted as `sort` says.
    pub fn show(&mut self, dir: &str, sort: (SortKey, bool)) {
        // The filter belongs to the folder: the one a tab brings back, or the
        // one kept while the same folder is read again; going to another
        // folder drops it.
        let filter = match self.pending_filter.take() {
            Some(filter) => filter,
            None if self.dir().eq_ignore_ascii_case(dir) => std::mem::take(&mut self.filter),
            None => String::new(),
        };
        // Another folder: a name being edited is not of it.
        if self.editing.take().is_some() {
            self.list.cancel_edit();
        }
        let looks = (self.looks_in)(dir);
        let local = !guard::is_remote(dir);
        {
            let mut rows = self.model.borrow_mut();
            rows.dir = dir.to_string();
            rows.folder_looks = looks;
            rows.local = local;
            rows.listing = Listing::default();
            rows.listing.set_hide_hidden(self.hide_hidden);
            rows.listing.set_folders_first(self.folders_first);
            rows.listing.set_filter(&filter);
        }
        let pixels = self.model.borrow().pixels;
        filecache::show(self.hwnd(), local.then_some(dir), pixels);
        self.sort = sort;
        self.filter = filter;
        self.list.set_count(0, false);
        self.show_sort_arrow();
        self.state = State::Loading;
        self.requested = Instant::now();
        self.first_rows = None;
        self.ended = None;
        let path: Vec<u16> = dir.encode_utf16().collect();
        self.generation = self.lister.list(&path);
    }

    /// A folder's look, or what one draws, may have changed: the rows show it.
    pub fn looks_changed(&mut self) {
        let looks = (self.looks_in)(&self.dir());
        self.model.borrow_mut().folder_looks = looks;
        self.restyle();
        self.list.repaint();
    }

    /// F5: the files' own icons are read again too.
    pub fn reload_icons(&self) {
        filecache::reload(self.hwnd());
    }

    /// Shows the rows as the tab's `display` says: its pictures from the
    /// image list of its size, held while shown.
    pub fn set_display(&mut self, display: Display) {
        let pixels = listimages::pixels(display.size());
        let before = std::mem::replace(&mut self.model.borrow_mut().pixels, pixels);
        if before != pixels {
            listimages::hold(pixels);
            let (dir, local) = {
                let rows = self.model.borrow();
                (rows.dir.clone(), rows.local)
            };
            // The files' own icons of that size.
            filecache::show(
                self.hwnd(),
                (local && !dir.is_empty()).then_some(&*dir),
                pixels,
            );
            listimages::let_go(before);
        }
        self.list.set_display(display);
    }

    /// Whether hidden files are hidden now (`Ctrl+H`).
    pub fn hides_hidden(&self) -> bool {
        self.hide_hidden
    }

    /// Whether the rows can be sorted by git state: there is a git column.
    pub fn can_sort_by_git(&self) -> bool {
        self.column.is_some()
    }

    /// Sorts what is there, now and at the end of the current listing.
    pub fn set_sort(&mut self, sort: (SortKey, bool)) {
        self.sort = sort;
        self.keeping_items(Self::sort_rows);
        self.show_sort_arrow();
    }

    /// The sort that applies: a tab sorted on the git column is sorted by
    /// name where there is none, and keeps its wish for where there is one.
    fn effective_sort(&self) -> (SortKey, bool) {
        match self.sort {
            (SortKey::Git, _) if self.column.is_none() => (SortKey::Name, false),
            sort => sort,
        }
    }

    /// Whether the rows may move now: not while the folder is read (its end
    /// sorts), nor while a name is edited.
    fn may_move(&self) -> bool {
        !self.is_loading() && self.editing.is_none()
    }

    /// Adds, takes away or changes the git column, as the git states and the
    /// settings ask.
    fn sync_column(&mut self) {
        let style = gitstyle::current();
        let has_git = self.model.borrow().git.is_some();
        let wanted = (has_git && style.column).then_some(style.words);
        if self.column == wanted {
            return;
        }
        self.list.set_git_column(wanted, self.dpi);
        self.column = wanted;
    }

    /// git's look may have changed: the column, and a sort by it.
    fn restyle(&mut self) {
        self.sync_column();
        self.show_sort_arrow();
        // The order of urgency, or what a folder shows, may have changed.
        if self.sort.0 == SortKey::Git && self.may_move() {
            self.rearrange(None);
        }
    }

    fn show_sort_arrow(&mut self) {
        let (key, descending) = self.effective_sort();
        self.list.set_sort_arrow(key, descending);
    }

    /// Sorts the entries as [`View::effective_sort`] says.
    fn sort_rows(&mut self) {
        let (key, descending) = self.effective_sort();
        let rows = &mut *self.model.borrow_mut();
        if key == SortKey::Git
            && let Some(git) = &rows.git
        {
            let style = gitstyle::current();
            let priority = style.priority();
            rows.listing.set_ranks(|name, is_dir| {
                let name = String::from_utf16_lossy(name);
                RowStates::rank(git.totals(&name, is_dir, style.folders), &priority)
            });
        }
        rows.listing.sort(key, descending, Collation::Fast);
    }

    /// The text the list is filtered on (empty: no filter).
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Shows only the names that contain `text` (type-to-filter, D9); empty
    /// shows them all. The selection goes (its rows moved). True if it changed.
    pub fn set_filter(&mut self, text: &str) -> bool {
        if self.filter == text {
            return false;
        }
        self.filter = text.to_string();
        self.clear_selection();
        self.keeping_items(|view| {
            view.model.borrow_mut().listing.set_filter(text);
        });
        true
    }

    /// Shows or hides the hidden and system entries, without reading again.
    pub fn toggle_hidden(&mut self) {
        self.hide_hidden = !self.hide_hidden;
        self.keeping_items(|view| {
            let hide = view.hide_hidden;
            view.model.borrow_mut().listing.set_hide_hidden(hide);
            view.sort_rows();
        });
    }

    /// Lists the folders before the files, or among them (the tab's choice),
    /// without reading again.
    pub fn set_folders_first(&mut self, first: bool) {
        if self.folders_first == first {
            return;
        }
        self.folders_first = first;
        self.keeping_items(|view| {
            view.model.borrow_mut().listing.set_folders_first(first);
            view.sort_rows();
        });
    }

    /// Handles `WM_LISTED`; whether the status line changed.
    pub fn on_listed(&mut self, wparam: WPARAM, lparam: LPARAM) -> bool {
        // SAFETY: the lister posted this box for this message, taken once.
        let update = unsafe { take(lparam) };
        if wparam.0 as u64 != self.generation {
            return false;
        }
        match *update {
            Update::Batch(batch) => {
                if self.first_rows.is_none() {
                    self.first_rows = Some(self.requested.elapsed());
                }
                let count = {
                    let mut rows = self.model.borrow_mut();
                    rows.listing.append(batch);
                    rows.listing.rows()
                };
                self.list.set_count(count, true);
                true
            }
            Update::Done {
                elapsed,
                error,
                written,
                ..
            } => {
                self.ended = Some(error.is_none().then_some(written));
                self.read = elapsed;
                // Done (or failed) before the deleted rows are asked for.
                self.state = match &error {
                    Some(error) => State::Failed(error.clone()),
                    None => State::Done,
                };
                let deleted = self.deleted_to_change();
                let sorting = Instant::now();
                // What was picked while it was read stays picked.
                self.rearrange(deleted);
                let sort = sorting.elapsed();
                self.model.borrow_mut().listing.shrink();
                self.list.repaint();
                let rows = self.model.borrow();
                self.report = Some(Report {
                    dir: rows.dir.clone(),
                    entries: rows.listing.len(),
                    rows: rows.listing.rows(),
                    first_rows: self.first_rows,
                    read: elapsed,
                    sort,
                    shown: self.requested.elapsed(),
                    store_bytes: rows.listing.heap_bytes(),
                    error: error.clone(),
                });
                true
            }
        }
    }

    /// The folder shown.
    pub fn dir(&self) -> Ref<'_, str> {
        Ref::map(self.model.borrow(), |rows| rows.dir.as_str())
    }

    /// Once for each listing that ended: the folder and what the folder tree
    /// takes of it (its subfolders, as the tree's own listings keep them;
    /// `None` if it failed).
    pub fn take_subfolders(
        &mut self,
        max: usize,
        hide_dots: bool,
    ) -> Option<(String, Option<Subfolders>)> {
        let found = self.ended.take()?.map(|written| {
            let mut found = Subfolders::default();
            found.written = written;
            let listing = &self.model.borrow().listing;
            for index in 0..listing.len() {
                let entry = listing.entry(index);
                if !entry.ghost {
                    found.entry(listing.name(index), entry.attributes, max, hide_dots);
                }
            }
            found
        });
        Some((self.dir().to_string(), found))
    }

    /// The files of the folder the list shows, as the tree shows them (see
    /// [`complete::FileNames`]): the first `keep` names, and how many more.
    pub fn listed_files(&self, hide_dots: bool, keep: usize) -> (Vec<String>, usize) {
        let mut files = crate::tab::complete::FileNames::default();
        let listing = &self.model.borrow().listing;
        for index in 0..listing.len() {
            let entry = listing.entry(index);
            if !entry.ghost {
                files.entry(listing.name(index), entry.attributes, hide_dots);
            }
        }
        files.finish(keep)
    }

    /// The columns a user may hide that the list has now, and whether each is
    /// shown.
    pub fn optional_columns(&self) -> Vec<(Column, bool)> {
        self.list.optional_columns()
    }

    /// Hides exactly `hidden` (never the name).
    pub fn set_hidden_columns(&mut self, hidden: &[Column]) {
        self.list.set_hidden_columns(hidden);
    }

    pub fn fit_column(&mut self, column: Column) {
        self.list.fit_column(column);
    }

    pub fn reset_columns(&mut self) {
        self.list.reset_columns();
    }

    /// Shows `row` as the folder a drop would go into (`None`: no row).
    pub fn set_drop_row(&mut self, row: Option<usize>) {
        self.list.set_drop_row(row);
    }

    #[cfg(test)]
    pub fn drop_row(&self) -> Option<usize> {
        self.list.drop_row()
    }
}

/// Names the entry of a row through a change of the rows.
enum Held {
    /// Its place among the entries, which those on disk keep.
    OnDisk(usize),
    Deleted(String),
}

/// `font`, struck through.
fn struck_through(font: HFONT) -> HFONT {
    let mut log = LOGFONTW::default();
    // SAFETY: a font of ours, and a buffer of the size given.
    unsafe {
        GetObjectW(
            font.into(),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut log).cast()),
        );
        log.lfStrikeOut = 1;
        CreateFontIndirectW(&log)
    }
}

#[cfg(test)]
mod tests;

impl Drop for View {
    fn drop(&mut self) {
        filecache::show(self.hwnd(), None, 0);
        let rows = self.model.borrow();
        listimages::let_go(rows.pixels);
        // SAFETY: the fonts are ours; the list is destroyed with its parent.
        unsafe {
            let _ = DeleteObject(rows.font.into());
            let _ = DeleteObject(rows.struck.into());
        }
    }
}
