//! The list of the folder shown (phase 1, milestone M2): the listing fed by
//! the lister, sorted by what the model says, with the hidden and system
//! entries kept out of sight unless asked for. It turns what its list tells it
//! into [`Event`]s for the app, which owns the model.
//!
//! The list itself is behind [`ListControl`] (`control.rs`): ours, drawn by
//! us ([`OwnList`]). What the rows show is in [`Rows`] (`rows.rs`), which the
//! view and the list share.

pub mod control;
mod edgescroll;
pub mod rows;

use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateFontIndirectW, DeleteObject, GetObjectW, HFONT, LOGFONTW, ScreenToClient,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_ADD, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F2,
    VK_F5, VK_F9, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN, VK_SHIFT, VK_SUBTRACT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, MoveWindow};
use windows::core::Result;
use y_plore::controls::dark::UxDark;
use y_plore::controls::text::{format_size, group_digits, message_font};
use y_plore::listing::fileicons;
use y_plore::listing::icons::IconIndex;
use y_plore::listing::lister::{Lister, Update, take};
use y_plore::listing::{Collation, Listing, SortKey};
use y_plore::model;
use y_plore::model::complete::Subfolders;
use y_plore::model::display::Display;
use y_plore::model::names::{self, NameError};
use y_plore::model::tabs::ViewMemory;
use y_plore::vcs::badge::{BadgeLook, DeletedFade};
use y_plore::vcs::marks::RowStates;

use crate::ui::filecache;
use crate::ui::gitstyle;
use crate::ui::listimages;
use crate::ui::rename;
use crate::ui::toplevel;

use crate::ui::ownlist::OwnList;
use control::{Column, ListControl, Notice};
use rows::{Rows, SharedRows, colors, rgba};

pub use y_plore::msgs::WM_LIST_MIDDLE;

/// Selections above this many rows are counted but not summed.
const SUM_LIMIT: usize = 2000;

/// What the app is told about.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Enter or a double-click on this row.
    Open(usize),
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

pub struct View {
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
    pub fn new(parent: HWND, dpi: u32, hide_hidden: bool, listed: u32) -> Result<Self> {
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
            list,
            model,
            lister: Lister::new(parent, listed, false),
            generation: 0,
            sort: (SortKey::Name, false),
            column: None,
            deleted_icons: IconIndex::new(false),
            dpi,
            hide_hidden,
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
        let looks = toplevel::looks_in(dir);
        let local = !fileicons::is_remote(dir);
        {
            let mut rows = self.model.borrow_mut();
            rows.dir = dir.to_string();
            rows.folder_looks = looks;
            rows.local = local;
            rows.listing = Listing::default();
            rows.listing.set_hide_hidden(self.hide_hidden);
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
        let looks = toplevel::looks_in(&self.dir());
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

    /// The badges to put on the icons of rows that have a git state, or none.
    pub fn set_badges(&mut self, badges: Option<BadgeLook>) {
        let old = std::mem::replace(&mut self.model.borrow_mut().badges, badges);
        if old != badges {
            self.list.repaint();
        }
    }

    /// The rows of deleted files and folders to add, faded so; or none.
    pub fn set_deleted(&mut self, deleted: Option<DeletedFade>) {
        let old = std::mem::replace(&mut self.model.borrow_mut().deleted, deleted);
        if old != deleted {
            self.list.repaint();
        }
    }

    /// The git states of the rows, or none: the git column comes and goes
    /// with them, a list sorted on it follows them, and so do the rows of
    /// what was deleted.
    pub fn set_git(&mut self, git: Option<RowStates>) {
        let changed = self.model.borrow().git != git;
        let mut sorted_by_git = false;
        if changed {
            let before = self.effective_sort();
            self.model.borrow_mut().git = git;
            self.sync_column();
            self.show_sort_arrow();
            sorted_by_git = [before, self.effective_sort()]
                .iter()
                .any(|sort| sort.0 == SortKey::Git);
        }
        // A listing under way gets its deleted rows and is sorted when it
        // ends. A name being edited is known by its row, which must not move:
        // asked again later (every look at git asks).
        let may_move = self.may_move();
        let deleted = may_move.then(|| self.deleted_to_change()).flatten();
        let moved = deleted.is_some() || (may_move && sorted_by_git);
        if moved {
            self.rearrange(deleted);
        }
        if changed || moved {
            self.list.repaint();
        }
    }

    /// The rows of deleted files and folders there should be: what git says
    /// was deleted in the folder and its listing does not have. None while it
    /// is read, or if it could not be.
    fn deleted_wanted(&self) -> Vec<(String, bool)> {
        let rows = self.model.borrow();
        let (Some(git), Some(_)) = (&rows.git, rows.deleted) else {
            return Vec::new();
        };
        if !matches!(self.state, State::Done) {
            return Vec::new();
        }
        let mut wanted = git.deleted();
        if !wanted.is_empty() {
            let on_disk: HashSet<String> = (0..rows.listing.len())
                .filter(|&index| !rows.listing.entry(index).ghost)
                .map(|index| rows.name(index).to_lowercase())
                .collect();
            wanted.retain(|(name, _)| !on_disk.contains(&name.to_lowercase()));
        }
        wanted
    }

    /// The deleted rows to put in the listing, with their types' icons, if
    /// they are not the ones there.
    fn deleted_to_change(&mut self) -> Option<Vec<(String, bool, i32)>> {
        let wanted = self.deleted_wanted();
        if self
            .model
            .borrow()
            .listing
            .ghosts()
            .eq(wanted.iter().cloned())
        {
            return None;
        }
        Some(
            wanted
                .into_iter()
                .map(|(name, is_dir)| {
                    let attributes = if is_dir {
                        FILE_ATTRIBUTE_DIRECTORY.0
                    } else {
                        FILE_ATTRIBUTE_NORMAL.0
                    };
                    let units: Vec<u16> = name.encode_utf16().collect();
                    let icon = self.deleted_icons.index(&[], &units, attributes);
                    (name, is_dir, icon)
                })
                .collect(),
        )
    }

    /// What names a row's entry through a change of the rows: its place among
    /// those on disk, which does not change, or a deleted one's name.
    fn held(&self, row: usize) -> Option<Held> {
        let rows = self.model.borrow();
        let (index, entry) = rows.listing.row(row)?;
        Some(if entry.ghost {
            Held::Deleted(rows.name(index))
        } else {
            Held::OnDisk(index)
        })
    }

    /// The selected rows.
    fn selected_rows(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.list.next_selected(None), |&row| {
            self.list.next_selected(Some(row))
        })
    }

    /// Changes the deleted rows (if `deleted`) and sorts again.
    fn rearrange(&mut self, deleted: Option<Vec<(String, bool, i32)>>) {
        self.keeping_items(|view| {
            if let Some(deleted) = &deleted {
                view.model.borrow_mut().listing.set_ghosts(deleted);
            }
            view.sort_rows();
        });
    }

    /// Runs `change`, which may move, add or take away rows, and **keeps the
    /// selection, the focus and the start of a Shift+click on the same
    /// items**: the list knows them by row, so what was selected would
    /// otherwise be other files, for `Delete` to take. An item no longer shown
    /// leaves the selection. **Every change of the rows goes through here**,
    /// but for those that only add at the end.
    fn keeping_items(&mut self, change: impl FnOnce(&mut Self)) {
        let selected: Vec<Held> = self
            .selected_rows()
            .filter_map(|row| self.held(row))
            .collect();
        let focused = self.list.focused().and_then(|row| self.held(row));
        let anchor = self.list.anchor().and_then(|row| self.held(row));
        let edited = self
            .editing
            .and_then(|(row, _)| Some((row, self.held(row)?)));
        let (order, ghosts) = {
            let rows = self.model.borrow();
            let ghosts: Vec<(String, bool)> = rows.listing.ghosts().collect();
            (rows.listing.order.clone(), ghosts)
        };
        change(self);
        // The borrow ends before the list is told: it reads the rows.
        let (count, selected, focused, anchor, moved) = {
            let rows = self.model.borrow();
            let listing = &rows.listing;
            if listing.order == order && listing.ghosts().eq(ghosts) {
                return;
            }
            // Where each entry is now.
            let mut places = vec![None; listing.len()];
            for (row, &index) in listing.order.iter().enumerate() {
                places[index as usize] = Some(row);
            }
            // **Never a row that is not there.**
            let row_of = |held: &Held| {
                let index = match held {
                    Held::OnDisk(index) => Some(*index),
                    Held::Deleted(name) => listing
                        .find_shown_name(name)
                        .filter(|&index| listing.entry(index).ghost),
                };
                index.and_then(|index| places.get(index).copied().flatten())
            };
            // A name being edited is known by its row too: if another item is
            // to be there, the edit ends first, and nothing is renamed.
            let moved = edited.is_some_and(|(row, held)| row_of(&held) != Some(row));
            let selected: Vec<usize> = selected.iter().filter_map(row_of).collect();
            (
                listing.rows(),
                selected,
                focused.as_ref().and_then(row_of),
                anchor.as_ref().and_then(row_of),
                moved,
            )
        };
        if moved {
            self.editing = None;
            self.list.cancel_edit();
        }
        self.list.reset(count, &selected, focused, anchor);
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

    /// Whether another item of the folder than `except_row`'s is called
    /// `name` (case ignored; hidden items count). Asked of the entries read,
    /// never of the disk.
    fn name_taken(&self, name: &str, except_row: Option<usize>) -> bool {
        let listing = &self.model.borrow().listing;
        let own = except_row
            .and_then(|row| listing.row(row))
            .map(|(index, _)| index);
        listing
            .find_name(name)
            .is_some_and(|index| Some(index) != own)
    }

    /// `base`, or `base (2)`… when the folder has that name already.
    pub fn unused_name(&self, base: &str) -> String {
        names::unused_name(base, &|name| self.name_taken(name, None))
    }

    /// Selects `name` (and opens its name for editing if `rename`) once the
    /// listing has it: a folder just created, an item just renamed.
    pub fn select_when_listed(&mut self, name: &str, rename: bool) {
        self.pending = Some(Pending {
            names: vec![name.to_string()],
            rename,
            top: None,
            focus: true,
        });
    }

    /// Selects what a copy or a move put here (`made`, whole paths), once the
    /// listing has it; what went elsewhere (a drop on a folder row) is left
    /// out. The keyboard focus stays where it is. Whether anything is waited
    /// for.
    pub fn select_arrived(&mut self, made: &[String]) -> bool {
        let names = arrived_here(&self.dir(), made);
        if names.is_empty() {
            return false;
        }
        self.pending = Some(Pending {
            names,
            rename: false,
            top: None,
            focus: false,
        });
        true
    }

    /// What is selected and where the list is scrolled to, to be put back
    /// later (a quiet refresh, or coming back to a tab).
    pub fn capture(&self) -> ViewMemory {
        let rows = self.model.borrow();
        let selected = self
            .selected_rows()
            .filter_map(|row| rows.listing.row(row))
            .map(|(index, _)| rows.name(index))
            .collect();
        let top = Some(self.list.top_row());
        ViewMemory {
            selected,
            top,
            filter: self.filter.clone(),
        }
    }

    /// What the list will show once listed, for the session's state: what is
    /// still to be put back if the folder is being read (a tab just shown, a
    /// restored window), else what it shows now.
    pub fn memory(&self) -> ViewMemory {
        match &self.pending {
            Some(pending) => ViewMemory {
                selected: pending.names.clone(),
                top: pending.top,
                filter: self
                    .pending_filter
                    .clone()
                    .unwrap_or_else(|| self.filter.clone()),
            },
            None => self.capture(),
        }
    }

    /// Puts `memory` back once the folder is listed (after the next
    /// [`show`](Self::show)); the list takes the focus if `focus`.
    pub fn restore(&mut self, memory: &ViewMemory, focus: bool) {
        self.pending_filter = Some(memory.filter.clone());
        self.pending = Some(Pending {
            names: memory.selected.clone(),
            rename: false,
            top: memory.top,
            focus,
        });
    }

    /// Before reading the same folder again quietly (something changed on
    /// disk): the selection and the place in the list are put back after.
    pub fn remember_selection(&mut self) {
        let memory = self.capture();
        // SAFETY: asks which window has the focus.
        let focus = unsafe { GetFocus() } == self.hwnd();
        self.restore(&memory, focus);
    }

    /// Whether a name is being edited.
    pub fn is_editing(&self) -> bool {
        // A box a list took away itself (its row scrolled out of sight) is no
        // edit: the window says it is gone, whatever was told.
        self.editing
            // SAFETY: a plain query about a window that may be gone.
            .is_some_and(|(_, edit)| unsafe { IsWindow(Some(edit)) }.as_bool())
    }

    /// When the folder shown was last asked for.
    pub fn requested(&self) -> Instant {
        self.requested
    }

    /// Drops the wish above (the operation was cancelled or failed).
    pub fn forget_pending(&mut self) {
        self.pending = None;
    }

    /// Whether rows are waited for (to be selected once listed).
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// If the items waited for are listed: selects them, brings the first into
    /// view (or puts the view back where it was), gives the list the focus
    /// when asked to, and starts the rename when that was asked for.
    pub fn apply_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let (found, count) = {
            let listing = &self.model.borrow().listing;
            let found: Vec<usize> = pending
                .names
                .iter()
                .filter_map(|name| listing.find_shown_name(name))
                .filter_map(|index| listing.row_of(index))
                .collect();
            (found, listing.rows())
        };
        let Some(&first) = found.first() else {
            // Hidden, or gone: nothing to select.
            return;
        };
        self.list.clear_selection();
        for &row in &found {
            self.list.select(row);
        }
        self.list.focus_row(first);
        match pending.top {
            // The row that was at the top goes back to the top.
            Some(top) => self.list.scroll_to_top(top, count),
            None => self.list.ensure_visible(first),
        }
        if pending.focus {
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(self.hwnd())) };
        }
        if pending.rename && found.len() == 1 {
            self.start_edit(first);
        }
    }

    /// F2: edit the name of the focused item.
    pub fn begin_rename(&mut self) {
        if let Some(row) = self.list.focused()
            && !self.is_deleted_row(row)
        {
            self.start_edit(row);
        }
    }

    /// Opens `row`'s name for editing, its box followed from here.
    fn start_edit(&mut self, row: usize) {
        if let Some(edit) = self.list.edit_name(row) {
            self.edit_started(row, edit);
        }
    }

    /// A box is open on `row`: the app checks what is typed in it.
    fn edit_started(&mut self, row: usize, edit: HWND) {
        rename::install(edit, self.parent);
        self.editing = Some((row, edit));
    }

    /// A key typed in the rename box ([`rename::WM_RENAME_KEY`]); whether to
    /// swallow it. A character Windows refuses in a name is turned away with
    /// the tip, and Enter on a name that cannot be used shows why instead of
    /// ending the edit (an empty name ends it: nothing is renamed).
    pub fn on_edit_key(&self, key: usize, is_char: bool) -> bool {
        let Some((row, edit)) = self.editing else {
            return false;
        };
        let error = if is_char {
            match char::from_u32(key as u32) {
                Some(c) if names::is_invalid_char(c) => Some(NameError::InvalidChar),
                _ => None,
            }
        } else if key == usize::from(VK_RETURN.0) {
            match names::clean_name(&rename::text(edit), &|n| self.name_taken(n, Some(row))) {
                Err(NameError::Empty) | Ok(_) => None,
                Err(error) => Some(error),
            }
        } else {
            None
        };
        match error {
            Some(error) => {
                rename::show_tip(edit, "Can't use that name", &error.message());
                true
            }
            None => false,
        }
    }

    /// The paths of the selected rows **on disk**, and whether each is a
    /// folder is left to the shell: what delete, copy, cut and drag act on.
    pub fn selected_paths(&self) -> Vec<String> {
        self.selected_rows()
            .filter_map(|row| self.path_of_row(row))
            .map(|(path, _)| path)
            .collect()
    }

    /// The paths of all the selected rows, deleted ones included: **to be
    /// copied as text, and for nothing else.**
    pub fn selected_path_texts(&self) -> Vec<String> {
        let rows = self.model.borrow();
        self.selected_rows()
            .filter_map(|row| rows.listing.row(row))
            .map(|(index, _)| model::join(&rows.dir, &rows.name(index)))
            .collect()
    }

    /// Whether the selection is of deleted rows only.
    pub fn only_deleted_selected(&self) -> bool {
        let rows = self.model.borrow();
        let mut selected = self.selected_rows().peekable();
        selected.peek().is_some() && selected.all(|row| rows.listing.disk_row(row).is_none())
    }

    /// Whether `row` is of something deleted.
    pub fn is_deleted_row(&self, row: usize) -> bool {
        self.model.borrow().is_deleted_row(row)
    }

    /// The row under a screen point, if there is an item there.
    pub fn row_at(&self, screen: POINT) -> Option<usize> {
        let mut client = screen;
        // SAFETY: converts for our own list window.
        let _ = unsafe { ScreenToClient(self.hwnd(), &mut client) };
        self.list.row_at(client)
    }

    /// Nothing selected (a right-click on the empty part of the list).
    pub fn clear_selection(&mut self) {
        self.list.clear_selection();
    }

    /// Whether the first selected item **on disk** is a folder: the one the
    /// first of [`selected_paths`](Self::selected_paths) is.
    pub fn first_selected_is_dir(&self) -> bool {
        let rows = self.model.borrow();
        self.selected_rows()
            .find_map(|row| rows.listing.disk_row(row))
            .is_some_and(|(_, entry)| entry.is_dir())
    }

    /// Where a menu opened from the keyboard goes: under the focused item,
    /// in screen coordinates.
    pub fn focused_point(&self) -> Option<POINT> {
        let rect = self.list.name_rect(self.list.focused()?)?;
        let mut point = POINT {
            x: rect.left,
            y: rect.bottom,
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(self.hwnd(), &mut point) };
        Some(point)
    }

    /// The paths of the selected folders (what opens in tabs).
    pub fn selected_folders(&self) -> Vec<String> {
        self.selected_rows()
            .filter_map(|row| self.path_of_row(row))
            .filter_map(|(path, is_dir)| is_dir.then_some(path))
            .collect()
    }

    /// The path of a row **on disk** and whether it is a folder; `None` for a
    /// deleted one. Every action on a file gets its paths here.
    pub fn path_of_row(&self, row: usize) -> Option<(String, bool)> {
        self.model.borrow().path_of_row(row)
    }

    /// The folder row under a screen point, and its path: where files dropped
    /// there would go. `None` over a file, a deleted row or no row: those
    /// drops go into the folder shown.
    pub fn folder_at(&self, screen: POINT) -> Option<(usize, String)> {
        let row = self.row_at(screen)?;
        let (path, is_dir) = self.path_of_row(row)?;
        is_dir.then_some((row, path))
    }

    /// Files dragged over the list at `screen` (`None`: they left, or were
    /// dropped): held near the top or the bottom, the rows scroll
    /// ([`edgescroll`]). Called at each `DragOver`, before the row under the
    /// pointer is looked for.
    pub fn drag_scroll(&mut self, screen: Option<POINT>) {
        self.drag_scroll_at(screen, Instant::now());
    }

    fn drag_scroll_at(&mut self, screen: Option<POINT>, now: Instant) {
        let Some(mut client) = screen else {
            self.edge.stop();
            return;
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ScreenToClient(self.hwnd(), &mut client) };
        let area = self.list.rows_area();
        let along = if area.sideways { client.x } else { client.y };
        let by = self.edge.step(along, area, now);
        if by != 0 {
            self.list.scroll_pixels(by);
        }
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

    /// How many rows are selected, and their size when there are not too many
    /// to add up.
    fn selection(&self) -> (usize, Option<u64>) {
        let count = self.list.selected_count();
        if count == 0 || count > SUM_LIMIT {
            return (count, None);
        }
        let (mut on_disk, mut total) = (0, 0u64);
        let rows = self.model.borrow();
        for row in self.selected_rows() {
            if let Some((_, entry)) = rows.listing.disk_row(row) {
                on_disk += 1;
                if !entry.is_dir() {
                    total += entry.size;
                }
            }
        }
        (on_disk, Some(total))
    }

    /// The numbers of the listing that just ended, once.
    pub fn take_report(&mut self) -> Option<Report> {
        self.report.take()
    }

    /// How many rows are shown now.
    pub fn rows(&self) -> usize {
        self.model.borrow().listing.rows()
    }

    /// Whether the folder is still being read.
    pub fn is_loading(&self) -> bool {
        matches!(self.state, State::Loading)
    }

    /// Why the folder could not be read, once the listing is over.
    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// The status line in its parts, for a status bar that gives some up
    /// when narrow: the line (items, deleted, hidden), what is selected (`3
    /// selected`), and its size.
    pub fn status_parts(&self) -> (String, Option<String>, Option<String>) {
        match &self.state {
            State::Loading => {
                // A slow place (a share, a distribution starting) says how
                // long it has been, and that going elsewhere cancels.
                let seconds = self.requested.elapsed().as_secs();
                let waiting = if seconds >= 2 {
                    format!(" {seconds} s · go elsewhere to cancel")
                } else {
                    String::new()
                };
                let count = self.rows();
                let line = if count == 0 {
                    format!("Reading the folder…{waiting}")
                } else {
                    format!(
                        "Reading… {} items so far{waiting}",
                        group_digits(count as u64)
                    )
                };
                return (line, None, None);
            }
            State::Failed(error) => {
                return (format!("Cannot read this folder: {error}"), None, None);
            }
            State::Done => {}
        }
        // What is deleted is counted apart.
        let (ghosts, rows, total, hidden) = {
            let listing = &self.model.borrow().listing;
            let (ghosts, all_ghosts) = listing.ghost_rows();
            (
                ghosts,
                listing.rows() - ghosts,
                listing.total_rows() - all_ghosts,
                listing.len() - listing.total_rows(),
            )
        };
        let mut line = if self.filter.is_empty() {
            match rows {
                1 => "1 item".to_string(),
                n => format!("{} items", group_digits(n as u64)),
            }
        } else {
            format!(
                "{} of {} shown (Esc clears the filter)",
                group_digits(rows as u64),
                group_digits(total as u64)
            )
        };
        if ghosts > 0 {
            line += &format!(" · {} deleted", group_digits(ghosts as u64));
        }
        if hidden > 0 {
            line += &format!(
                " · {} hidden (Ctrl+H shows them)",
                group_digits(hidden as u64)
            );
        } else if !self.hide_hidden {
            line += " · hidden files shown (Ctrl+H hides them)";
        }
        let (count, size) = self.selection();
        if count == 0 {
            return (line, None, None);
        }
        (
            line,
            Some(format!("{} selected", group_digits(count as u64))),
            size.map(format_size),
        )
    }

    /// A `WM_NOTIFY` of the window: `None` if it is not the list's. The
    /// `LRESULT` is the answer to give back.
    pub fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Event>)> {
        let (answer, notice) = self.list.on_notify(lparam)?;
        Some((answer, notice.and_then(|notice| self.on_list(notice))))
    }

    /// What the list tells, as the app is to hear it.
    fn on_list(&mut self, notice: Notice) -> Option<Event> {
        // SAFETY: reads the keyboard state of this thread.
        let held = |key: u16| unsafe { GetKeyState(i32::from(key)) } < 0;
        match notice {
            // Ctrl+Enter opens tabs instead (see `Event::OpenInTabs`).
            Notice::Activated(row) => (!held(VK_CONTROL.0)).then_some(Event::Open(row)),
            Notice::Key(key) => self.on_key(key, held(VK_CONTROL.0), held(VK_SHIFT.0)),
            Notice::HeaderClicked(key) => Some(Event::Sort(key)),
            Notice::HeaderMenu { column, at } => Some(Event::HeaderMenu { column, at }),
            Notice::SelectionChanged => Some(Event::Selection),
            Notice::DragStarted => Some(Event::Drag),
            Notice::Zoom(up) => Some(Event::Zoom(up)),
            Notice::EditEnded(typed) => self.on_edit_ended(typed),
        }
    }

    fn on_key(&self, key: u16, ctrl: bool, shift: bool) -> Option<Event> {
        match key {
            k if k == VK_BACK.0 => Some(Event::Up),
            k if !ctrl && k == VK_TAB.0 => Some(Event::OtherPane),
            k if k == VK_F5.0 => Some(Event::Refresh),
            k if ctrl && k == VK_RETURN.0 => Some(Event::OpenInTabs { foreground: shift }),
            k if k == VK_F2.0 => Some(Event::Rename),
            k if ctrl && shift && k == u16::from(b'C') => Some(Event::CopyPath),
            k if ctrl && !shift && k == u16::from(b'C') => Some(Event::Copy { cut: false }),
            k if ctrl && !shift && k == u16::from(b'X') => Some(Event::Copy { cut: true }),
            k if ctrl && !shift && k == u16::from(b'V') => Some(Event::Paste),
            k if k == VK_DELETE.0 => Some(Event::Delete { permanent: shift }),
            k if ctrl && shift && k == u16::from(b'N') => Some(Event::NewFolder),
            k if k == VK_F9.0 => Some(Event::Trim),
            k if ctrl && (k == VK_OEM_PLUS.0 || k == VK_ADD.0) => Some(Event::Zoom(true)),
            k if ctrl && (k == VK_OEM_MINUS.0 || k == VK_SUBTRACT.0) => Some(Event::Zoom(false)),
            k if ctrl && k == u16::from(b'H') => Some(Event::ToggleHidden),
            k if k == VK_ESCAPE.0 && !self.filter.is_empty() => Some(Event::ClearFilter),
            k if k == VK_ESCAPE.0 => Some(Event::CancelCut),
            _ => None,
        }
    }

    /// The edit ended with `typed` (`None`: cancelled): the rename to do, if
    /// the name is valid and new.
    fn on_edit_ended(&mut self, typed: Option<String>) -> Option<Event> {
        let (row, _) = self.editing.take()?;
        let typed = typed?;
        let unchanged = {
            let rows = self.model.borrow();
            rows.listing
                .row(row)
                .is_some_and(|(index, _)| rows.name(index) == typed)
        };
        match names::clean_name(&typed, &|n| self.name_taken(n, Some(row))) {
            Ok(name) if !unchanged => Some(Event::Renamed { row, name }),
            _ => None,
        }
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
