//! The list of the folder shown (phase 1, milestone M2): a virtual
//! `ListView` fed by the lister, sorted by what the model says, with the
//! hidden and system entries kept out of sight unless asked for. It turns the
//! control's notifications into [`Event`]s for the app, which owns the model.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, ClientToScreen, CreateFontIndirectW, DeleteObject, GetObjectW,
    GetSysColor, HFONT, InvalidateRect, LOGFONTW, ScreenToClient, SelectObject, SetTextColor,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM, CDRF_DODEFAULT,
    CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_NOTIFYSUBITEMDRAW,
    LIST_VIEW_ITEM_STATE_FLAGS, LVHITTESTINFO, LVIF_STATE, LVIR_BOUNDS, LVIR_LABEL, LVIS_FOCUSED,
    LVIS_SELECTED, LVITEMW, LVM_CANCELEDITLABEL, LVM_EDITLABELW, LVM_ENSUREVISIBLE,
    LVM_GETCOUNTPERPAGE, LVM_GETEDITCONTROL, LVM_GETHEADER, LVM_GETITEMRECT, LVM_GETNEXTITEM,
    LVM_GETSELECTEDCOUNT, LVM_GETSELECTIONMARK, LVM_GETSUBITEMRECT, LVM_GETTOOLTIPS,
    LVM_GETTOPINDEX, LVM_HITTEST, LVM_SETBKCOLOR, LVM_SETITEMSTATE, LVM_SETSELECTIONMARK,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVN_BEGINDRAG, LVN_BEGINLABELEDITW, LVN_COLUMNCLICK,
    LVN_ENDLABELEDITW, LVN_GETDISPINFOW, LVN_GETINFOTIPW, LVN_ITEMACTIVATE, LVN_ITEMCHANGED,
    LVN_KEYDOWN, LVN_ODFINDITEMW, LVN_ODSTATECHANGED, LVNI_FOCUSED, LVNI_SELECTED, NM_CUSTOMDRAW,
    NMCUSTOMDRAW, NMHDR, NMITEMACTIVATE, NMLISTVIEW, NMLVCUSTOMDRAW, NMLVDISPINFOW,
    NMLVGETINFOTIPW, NMLVKEYDOWN, SetWindowTheme,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F2, VK_F5,
    VK_F9, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetParent, MoveWindow, PostMessageW, SendMessageW, WM_MBUTTONUP, WM_NOTIFY, WM_THEMECHANGED,
};
use windows::core::{PCWSTR, Result};
use y_core::window::lparam_point;
use y_plore::complete::Subfolders;
use y_plore::dark::UxDark;
use y_plore::fileicons;
use y_plore::icons::IconIndex;
use y_plore::imagecache::Stamp;
use y_plore::lister::WM_LISTED;
use y_plore::lister::{Lister, Update, take};
use y_plore::listing::{Collation, Entry, Listing, Method, SortKey};
use y_plore::look::{ListIcons, Look};
use y_plore::model;
use y_plore::model::names::{self, NameError};
use y_plore::model::tabs::ViewMemory;
use y_plore::ui::{
    COLUMN_GIT, COLUMN_MODIFIED, COLUMN_NAME, COLUMN_SIZE, FileList, format_size, group_digits,
    message_font, wide,
};
use y_plore::vcs::badge::{BadgeLook, DeletedFade};
use y_plore::vcs::marks::RowStates;
use y_plore::vcs::style::Symbol;

use crate::ui::filecache;
use crate::ui::gitcolumn;
use crate::ui::gitstyle;
use crate::ui::listimages;
use crate::ui::looks;
use crate::ui::paint::Rgba;
use crate::ui::rename;
use crate::ui::toplevel;

pub use y_plore::msgs::WM_LIST_MIDDLE;

/// The text colour the list's subclass gives the column headers (a
/// `COLORREF`), or `u32::MAX` to leave them alone. A static because a
/// subclass procedure has no other easy way to reach the view's state.
static HEADER_TEXT: AtomicU32 = AtomicU32::new(u32::MAX);

/// Selections above this many rows are counted but not summed.
const SUM_LIMIT: usize = 2000;

/// What the app is told about.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Enter or a double-click on this row.
    Open(usize),
    Up,
    Refresh,
    ToggleHidden,
    /// Esc in the list while a filter is on: the filter goes.
    ClearFilter,
    /// F9: trim the working set (what `--stats` uses to see what the process
    /// really needs).
    Trim,
    /// A click on a column header.
    Sort(SortKey),
    /// The selection changed (the status line shows it).
    Selection,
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
    list: FileList,
    lister: Lister,
    listing: Listing,
    generation: u64,
    dir: String,
    /// The subfolders of `dir` that have a look of their own, by name in
    /// ASCII lower case.
    folder_looks: HashMap<String, Look>,
    /// Whether files' own icons are read in `dir`: not on the network.
    local: bool,
    /// How a look's glyph is drawn: the theme, and the list's text colour
    /// for one without a colour.
    dark: bool,
    text_color: Rgba,
    /// The sort the tab asks for; [`View::effective_sort`] is what applies.
    sort: (SortKey, bool),
    /// The git states of this folder's rows, in a repository that shows git:
    /// the git column is there with them.
    git: Option<RowStates>,
    /// The badges the icons take, in a list with git states.
    badges: Option<BadgeLook>,
    /// The git column there is: none, or whether it is in words.
    column: Option<bool>,
    /// The rows of what was deleted, in a list with git states: how they are
    /// faded, or none.
    deleted: Option<DeletedFade>,
    /// The icons of their types, asked by name: no file is read.
    deleted_icons: IconIndex,
    /// The list's font, struck through, for their names.
    struck: HFONT,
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
    font: HFONT,
    parent: HWND,
    /// The row being renamed and its edit box.
    editing: Option<(usize, HWND)>,
    pending: Option<Pending>,
    /// A listing ended, until the folder tree takes it: the folder's
    /// last-write time, or `None` if it failed.
    ended: Option<Option<i64>>,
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

fn colors(dark: bool) -> (COLORREF, COLORREF) {
    if dark {
        (COLORREF(0x0020_2020), COLORREF(0x00F0_F0F0))
    } else {
        // SAFETY: plain system colour queries.
        unsafe {
            (
                COLORREF(GetSysColor(COLOR_WINDOW)),
                COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
            )
        }
    }
}

/// The list's subclass: gives the header's text our colour. The header
/// notifies its parent, the list, not our window; its dark theme keeps the
/// text black otherwise (spike S3).
unsafe extern "system" fn list_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MBUTTONUP {
        // A middle click on a row: the window decides (a folder opens in a
        // background tab). The list tells it, it has no notification for this.
        let mut hit = LVHITTESTINFO {
            pt: POINT {
                x: lparam_point(lparam).0,
                y: lparam_point(lparam).1,
            },
            ..Default::default()
        };
        // SAFETY: a hit test on this very list, a post to its parent.
        unsafe {
            let row = SendMessageW(
                hwnd,
                LVM_HITTEST,
                None,
                Some(LPARAM(&mut hit as *mut _ as isize)),
            );
            if row.0 >= 0 {
                let _ = PostMessageW(
                    GetParent(hwnd).ok(),
                    WM_LIST_MIDDLE,
                    WPARAM(row.0 as usize),
                    LPARAM(0),
                );
            }
        }
        return LRESULT(0);
    }
    if msg == WM_NOTIFY {
        // SAFETY: WM_NOTIFY carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let color = HEADER_TEXT.load(Ordering::Relaxed);
        if header.code == NM_CUSTOMDRAW && color != u32::MAX {
            // SAFETY: NM_CUSTOMDRAW carries an NMCUSTOMDRAW.
            let draw = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            if draw.dwDrawStage == CDDS_PREPAINT {
                return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
            }
            if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                // SAFETY: the DC the header paints with.
                unsafe { SetTextColor(draw.hdc, COLORREF(color)) };
                return LRESULT(CDRF_DODEFAULT as isize);
            }
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn theme(hwnd: HWND, name: &str) {
    let name = wide(name);
    // SAFETY: our own control; a NUL-terminated name.
    unsafe {
        let _ = SetWindowTheme(hwnd, PCWSTR(name.as_ptr()), PCWSTR::null());
        SendMessageW(hwnd, WM_THEMECHANGED, None, None);
    }
}

/// A `COLORREF` as the painter's colour.
fn rgba(color: COLORREF) -> Rgba {
    let [red, green, blue, _] = color.0.to_le_bytes();
    Rgba(red, green, blue, 255)
}

fn column_of(key: SortKey) -> i32 {
    match key {
        SortKey::Name => COLUMN_NAME,
        SortKey::Modified => COLUMN_MODIFIED,
        SortKey::Size => COLUMN_SIZE,
        SortKey::Git => COLUMN_GIT,
    }
}

impl View {
    /// Creates the list as a child of `parent`; results of the lister are
    /// posted to `parent` as [`WM_LISTED`].
    pub fn new(parent: HWND, id: i32, dpi: u32, hide_hidden: bool) -> Result<Self> {
        let list = FileList::create(parent, id, dpi, listimages::handle())?;
        list.remove_edge();
        list.enable_label_edit();
        list.ask_for_overlays();
        // SAFETY: our own child window and a procedure that outlives it.
        let _ = unsafe { SetWindowSubclass(list.hwnd, Some(list_subclass), 1, 0) };
        let font = message_font(dpi);
        list.set_font(font);
        Ok(Self {
            list,
            lister: Lister::new(parent, WM_LISTED, false),
            listing: Listing::default(),
            generation: 0,
            dir: String::new(),
            folder_looks: HashMap::new(),
            local: false,
            dark: false,
            text_color: rgba(colors(false).1),
            sort: (SortKey::Name, false),
            git: None,
            badges: None,
            column: None,
            deleted: None,
            deleted_icons: IconIndex::new(false),
            struck: struck_through(font),
            dpi,
            hide_hidden,
            filter: String::new(),
            pending_filter: None,
            state: State::Done,
            requested: Instant::now(),
            first_rows: None,
            read: Duration::ZERO,
            report: None,
            font,
            parent,
            editing: None,
            pending: None,
            ended: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.list.hwnd
    }

    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: our own child window.
        let _ = unsafe { MoveWindow(self.list.hwnd, x, y, width, height, true) };
    }

    /// The font and the columns follow the DPI.
    pub fn set_dpi(&mut self, dpi: u32) {
        let old = self.font;
        self.dpi = dpi;
        self.font = message_font(dpi);
        let old_struck = std::mem::replace(&mut self.struck, struck_through(self.font));
        self.list.set_font(self.font);
        self.list.set_dpi(dpi);
        if self.column == Some(true) {
            self.list.set_git_width(WORDS_WIDTH, dpi);
        }
        // SAFETY: the old fonts are no longer selected anywhere.
        unsafe {
            let _ = DeleteObject(old.into());
            let _ = DeleteObject(old_struck.into());
        }
    }

    /// The dark or light look of the list, its header and its tooltips (the
    /// recipe spike S3 settled on).
    pub fn apply_theme(&mut self, ux: &UxDark, dark: bool) {
        let (window, text) = colors(dark);
        self.dark = dark;
        self.text_color = rgba(text);
        let list = self.list.hwnd;
        ux.allow_for_window(list, dark);
        theme(
            list,
            if dark {
                "DarkMode_Explorer"
            } else {
                "Explorer"
            },
        );
        let header = HWND(self.list.send(LVM_GETHEADER, 0, 0) as _);
        ux.allow_for_window(header, dark);
        theme(
            header,
            if dark {
                "DarkMode_ItemsView"
            } else {
                "ItemsView"
            },
        );
        let tooltips = HWND(self.list.send(LVM_GETTOOLTIPS, 0, 0) as _);
        if !tooltips.is_invalid() {
            ux.allow_for_window(tooltips, dark);
            theme(
                tooltips,
                if dark {
                    "DarkMode_Explorer"
                } else {
                    "Explorer"
                },
            );
        }
        self.list.send(LVM_SETBKCOLOR, 0, window.0 as isize);
        self.list.send(LVM_SETTEXTBKCOLOR, 0, window.0 as isize);
        self.list.send(LVM_SETTEXTCOLOR, 0, text.0 as isize);
        // The header's text stays black in its dark theme: our colour.
        HEADER_TEXT.store(text.0, Ordering::Relaxed);
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(list), None, true) };
    }

    /// Lists `dir` (on the lister's thread; a newer call cancels an older
    /// one) sorted as `sort` says.
    pub fn show(&mut self, dir: &str, sort: (SortKey, bool)) {
        // The filter belongs to the folder: the one a tab brings back, or the
        // one kept while the same folder is read again; going to another
        // folder drops it.
        let filter = match self.pending_filter.take() {
            Some(filter) => filter,
            None if self.dir.eq_ignore_ascii_case(dir) => std::mem::take(&mut self.filter),
            None => String::new(),
        };
        self.dir = dir.to_string();
        self.folder_looks = toplevel::looks_in(dir);
        self.local = !fileicons::is_remote(dir);
        filecache::show(self.list.hwnd, self.local.then_some(dir));
        self.sort = sort;
        self.listing = Listing::default();
        self.listing.set_hide_hidden(self.hide_hidden);
        self.listing.set_filter(&filter);
        self.filter = filter;
        self.list.set_count(0, false);
        self.show_sort_arrow();
        self.state = State::Loading;
        self.requested = Instant::now();
        self.first_rows = None;
        self.ended = None;
        let path: Vec<u16> = dir.encode_utf16().collect();
        self.generation = self.lister.list(&path, Method::HandleInfo);
    }

    /// A folder's look, or what one draws, may have changed: the rows show it.
    pub fn looks_changed(&mut self) {
        self.folder_looks = toplevel::looks_in(&self.dir);
        self.restyle();
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
    }

    /// F5: the files' own icons are read again too.
    pub fn reload_icons(&self) {
        filecache::reload(self.list.hwnd);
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
        let wanted = (self.git.is_some() && style.column).then_some(style.words);
        if self.column == wanted {
            return;
        }
        self.list.set_git_column(false, self.dpi);
        if let Some(words) = wanted {
            self.list.set_git_column(true, self.dpi);
            if words {
                self.list.set_git_width(WORDS_WIDTH, self.dpi);
            }
        }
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

    fn show_sort_arrow(&self) {
        let (key, descending) = self.effective_sort();
        self.list.set_sort_arrow(column_of(key), descending);
    }

    /// Sorts the entries as [`View::effective_sort`] says.
    fn sort_rows(&mut self) {
        let (key, descending) = self.effective_sort();
        if key == SortKey::Git
            && let Some(git) = &self.git
        {
            let style = gitstyle::current();
            let priority = style.priority();
            self.listing.set_ranks(|name, is_dir| {
                let name = String::from_utf16_lossy(name);
                RowStates::rank(git.totals(&name, is_dir, style.folders), &priority)
            });
        }
        self.listing.sort(key, descending, Collation::Fast);
    }

    /// The badges to put on the icons of rows that have a git state, or none.
    pub fn set_badges(&mut self, badges: Option<BadgeLook>) {
        if std::mem::replace(&mut self.badges, badges) != badges {
            // SAFETY: repaint our own child.
            let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
        }
    }

    /// The rows of deleted files and folders to add, faded so; or none.
    pub fn set_deleted(&mut self, deleted: Option<DeletedFade>) {
        if std::mem::replace(&mut self.deleted, deleted) != deleted {
            // SAFETY: repaint our own child.
            let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
        }
    }

    /// The git states of the rows, or none: the git column comes and goes
    /// with them, a list sorted on it follows them, and so do the rows of
    /// what was deleted.
    pub fn set_git(&mut self, git: Option<RowStates>) {
        let changed = self.git != git;
        let mut sorted_by_git = false;
        if changed {
            let before = self.effective_sort();
            self.git = git;
            self.sync_column();
            self.show_sort_arrow();
            sorted_by_git = [before, self.effective_sort()]
                .iter()
                .any(|sort| sort.0 == SortKey::Git);
        }
        // A listing under way gets its deleted rows and is sorted when it
        // ends. A name being edited is known by its row, which must not move:
        // asked again later (every look at git asks).
        let may_move = !self.is_loading() && self.editing.is_none();
        let deleted = may_move.then(|| self.deleted_to_change()).flatten();
        let moved = deleted.is_some() || (may_move && sorted_by_git);
        if moved {
            self.rearrange(deleted);
        }
        if changed || moved {
            // SAFETY: repaint our own child.
            let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
        }
    }

    /// The rows of deleted files and folders there should be: what git says
    /// was deleted in the folder and its listing does not have. None while it
    /// is read, or if it could not be.
    fn deleted_wanted(&self) -> Vec<(String, bool)> {
        let (Some(git), Some(_)) = (&self.git, self.deleted) else {
            return Vec::new();
        };
        if !matches!(self.state, State::Done) {
            return Vec::new();
        }
        let mut wanted = git.deleted();
        if !wanted.is_empty() {
            let on_disk: HashSet<String> = (0..self.listing.len())
                .filter(|&index| !self.listing.entry(index).ghost)
                .map(|index| String::from_utf16_lossy(self.listing.name(index)).to_lowercase())
                .collect();
            wanted.retain(|(name, _)| !on_disk.contains(&name.to_lowercase()));
        }
        wanted
    }

    /// The deleted rows to put in the listing, with their types' icons, if
    /// they are not the ones there.
    fn deleted_to_change(&mut self) -> Option<Vec<(String, bool, i32)>> {
        let wanted = self.deleted_wanted();
        if self.listing.ghosts().eq(wanted.iter().cloned()) {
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
    fn held(&self, row: isize) -> Option<Held> {
        let row = usize::try_from(row).ok()?;
        let (index, entry) = self.listing.row(row)?;
        Some(if entry.ghost {
            Held::Deleted(String::from_utf16_lossy(self.listing.name(index)))
        } else {
            Held::OnDisk(index)
        })
    }

    /// The selected rows.
    fn selected_rows(&self) -> impl Iterator<Item = usize> + '_ {
        let mut row = -1isize;
        std::iter::from_fn(move || {
            row = self
                .list
                .send(LVM_GETNEXTITEM, row as usize, LVNI_SELECTED as isize);
            usize::try_from(row).ok()
        })
    }

    /// Changes the deleted rows (if `deleted`) and sorts again.
    fn rearrange(&mut self, deleted: Option<Vec<(String, bool, i32)>>) {
        self.keeping_items(|view| {
            if let Some(deleted) = &deleted {
                view.listing.set_ghosts(deleted);
            }
            view.sort_rows();
        });
    }

    /// Runs `change`, which may move, add or take away rows, and **keeps the
    /// selection, the focus and the start of a Shift+click on the same
    /// items**: the control knows them by row, so what was selected would
    /// otherwise be other files, for `Delete` to take. An item no longer shown
    /// leaves the selection. **Every change of the rows goes through here**,
    /// but for those that only add at the end.
    fn keeping_items(&mut self, change: impl FnOnce(&mut Self)) {
        let selected: Vec<Held> = self
            .selected_rows()
            .filter_map(|row| self.held(row as isize))
            .collect();
        let focused = self.held(
            self.list
                .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize),
        );
        let mark = self.held(self.list.send(LVM_GETSELECTIONMARK, 0, 0));
        let edited = self
            .editing
            .and_then(|(row, _)| Some((row, self.held(row as isize)?)));
        let before = self.listing.order.clone();
        let deleted: Vec<(String, bool)> = self.listing.ghosts().collect();
        change(self);
        if self.listing.order == before && self.listing.ghosts().eq(deleted) {
            return;
        }
        // Where each entry is now.
        let mut rows = vec![None; self.listing.len()];
        for (row, &index) in self.listing.order.iter().enumerate() {
            rows[index as usize] = Some(row);
        }
        // **Never a row that is not there**: to the control, -1 is every row.
        let row_of = |held: &Held| {
            let index = match held {
                Held::OnDisk(index) => Some(*index),
                Held::Deleted(name) => self
                    .listing
                    .find_shown_name(name)
                    .filter(|&index| self.listing.entry(index).ghost),
            };
            index.and_then(|index| rows.get(index).copied().flatten())
        };
        let selected: Vec<usize> = selected.iter().filter_map(row_of).collect();
        let focused = focused.as_ref().and_then(row_of);
        let mark = mark.as_ref().and_then(row_of);
        // A name being edited is known by its row too: if another item is to
        // be there, the edit ends first, and nothing is renamed.
        let moved = edited.is_some_and(|(row, held)| row_of(&held) != Some(row));
        if moved {
            self.editing = None;
            self.list.send(LVM_CANCELEDITLABEL, 0, 0);
        }
        let both = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
        let clear = LVITEMW {
            stateMask: both,
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as isize);
        self.list.set_count(self.listing.rows(), true);
        let select = LVITEMW {
            mask: LVIF_STATE,
            state: LVIS_SELECTED,
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        // All of them at once when it is all: a message for each of 100 000
        // rows would be long.
        let all = !selected.is_empty() && selected.len() == self.listing.rows();
        let each = if all { vec![usize::MAX] } else { selected };
        for row in each {
            self.list
                .send(LVM_SETITEMSTATE, row, &select as *const _ as isize);
        }
        if let Some(row) = focused {
            let focus = LVITEMW {
                mask: LVIF_STATE,
                state: LVIS_FOCUSED,
                stateMask: LVIS_FOCUSED,
                ..Default::default()
            };
            self.list
                .send(LVM_SETITEMSTATE, row, &focus as *const _ as isize);
        }
        // -1: no start, rather than the row of another item.
        let mark = mark.map_or(-1, |row| row as isize);
        self.list.send(LVM_SETSELECTIONMARK, 0, mark);
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
    }

    /// The list's custom drawing: only the git column's cells get ours, over
    /// what the control draws (background, selection).
    fn on_custom_draw(&self, lparam: LPARAM) -> LRESULT {
        // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        let stage = draw.nmcd.dwDrawStage;
        let git_cell = draw.iSubItem == COLUMN_GIT;
        let answer = match &self.git {
            None => CDRF_DODEFAULT,
            Some(_) if stage == CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
            Some(_) if stage == CDDS_ITEMPREPAINT => CDRF_NOTIFYSUBITEMDRAW,
            Some(_) if stage.0 == CDDS_ITEMPREPAINT.0 | CDDS_SUBITEM.0 => {
                let mut answer = if git_cell {
                    CDRF_NOTIFYPOSTPAINT
                } else {
                    CDRF_DODEFAULT
                };
                let style = gitstyle::current();
                if style.name_color || self.listing.ghosts().next().is_some() {
                    // Said for every cell: the DC keeps what was said last.
                    let row = self.listing.row(draw.nmcd.dwItemSpec);
                    let ghost = row.is_some_and(|(_, entry)| entry.ghost);
                    let name_cell = draw.iSubItem == COLUMN_NAME;
                    let named =
                        row.filter(|_| style.name_color && name_cell)
                            .and_then(|(index, entry)| {
                                let git = self.git.as_ref()?;
                                let name = String::from_utf16_lossy(self.listing.name(index));
                                let state = git
                                    .totals(&name, folder_on_disk(entry), style.folders)?
                                    .badge(&style.priority())?;
                                let text = self.text_color.packed();
                                let catalog = looks::catalog();
                                Some(Rgba::rgb(style.rgb(state, &catalog, self.dark, text)))
                            });
                    let struck = ghost && name_cell;
                    let font = if struck { self.struck } else { self.font };
                    // SAFETY: the DC the control draws with, our own fonts.
                    unsafe { SelectObject(draw.nmcd.hdc, font.into()) };
                    draw.clrText = if ghost {
                        COLORREF(if self.dark { DIMMED_DARK } else { DIMMED_LIGHT })
                    } else {
                        let Rgba(red, green, blue, _) = named.unwrap_or(self.text_color);
                        COLORREF(u32::from_le_bytes([red, green, blue, 0]))
                    };
                    answer |= CDRF_NEWFONT;
                }
                answer
            }
            Some(git) if stage.0 == CDDS_ITEMPOSTPAINT.0 | CDDS_SUBITEM.0 && git_cell => {
                let row = draw.nmcd.dwItemSpec;
                let mut cell = RECT {
                    left: LVIR_BOUNDS as i32,
                    top: COLUMN_GIT,
                    ..Default::default()
                };
                let found = self
                    .list
                    .send(LVM_GETSUBITEMRECT, row, &mut cell as *mut _ as isize);
                if found != 0
                    && let Some((index, entry)) = self.listing.row(row)
                {
                    let name = String::from_utf16_lossy(self.listing.name(index));
                    let style = gitstyle::current();
                    let totals = git.totals(&name, folder_on_disk(entry), style.folders);
                    let states = RowStates::column(totals, &style.priority());
                    if style.words {
                        gitcolumn::draw_words(
                            draw.nmcd.hdc,
                            cell,
                            states,
                            self.font,
                            self.text_color,
                            self.dpi,
                        );
                    } else {
                        let look = gitcolumn::Look {
                            dpi: self.dpi,
                            dark: self.dark,
                            text: self.text_color,
                        };
                        gitcolumn::draw(draw.nmcd.hdc, cell, states, look);
                    }
                }
                CDRF_DODEFAULT
            }
            Some(_) => CDRF_DODEFAULT,
        };
        LRESULT(answer as isize)
    }

    /// The tip of a renamed row says what it was; a long name's own text, if
    /// the control put it there, stays.
    fn on_info_tip(&self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVGETINFOTIPW for this code.
        let tip = unsafe { &mut *(lparam.0 as *mut NMLVGETINFOTIPW) };
        let Some(git) = &self.git else { return };
        let room = usize::try_from(tip.cchTextMax).unwrap_or(0);
        let Some((index, _)) = usize::try_from(tip.iItem)
            .ok()
            .and_then(|row| self.listing.row(row))
        else {
            return;
        };
        let name = String::from_utf16_lossy(self.listing.name(index));
        let Some(original) = git.original(&name) else {
            return;
        };
        if room == 0 || tip.pszText.is_null() {
            return;
        }
        // SAFETY: the control's text, NUL-terminated.
        let mut text = unsafe { tip.pszText.to_string() }.unwrap_or_default();
        if !text.is_empty() {
            text.push('\n');
        }
        text += &format!("Renamed from {}", original.replace('/', "\\"));
        let mut units: Vec<u16> = text.encode_utf16().take(room - 1).collect();
        units.push(0);
        // SAFETY: the buffer holds `cchTextMax` units, and no more are copied.
        unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), tip.pszText.0, units.len()) };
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
            view.listing.set_filter(text);
        });
        true
    }

    /// Shows or hides the hidden and system entries, without reading again.
    pub fn toggle_hidden(&mut self) {
        self.hide_hidden = !self.hide_hidden;
        self.keeping_items(|view| {
            view.listing.set_hide_hidden(view.hide_hidden);
            view.sort_rows();
        });
    }

    /// Handles [`WM_LISTED`]; whether the status line changed.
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
                self.listing.append(batch);
                self.list.set_count(self.listing.rows(), true);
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
                self.listing.shrink();
                // SAFETY: repaint our own child.
                let _ = unsafe { InvalidateRect(Some(self.list.hwnd), None, false) };
                self.report = Some(Report {
                    dir: self.dir.clone(),
                    entries: self.listing.len(),
                    rows: self.listing.rows(),
                    first_rows: self.first_rows,
                    read: elapsed,
                    sort,
                    shown: self.requested.elapsed(),
                    store_bytes: self.listing.heap_bytes(),
                    error: error.clone(),
                });
                true
            }
        }
    }

    /// The folder shown.
    pub fn dir(&self) -> &str {
        &self.dir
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
            for index in 0..self.listing.len() {
                let entry = self.listing.entry(index);
                if !entry.ghost {
                    found.entry(self.listing.name(index), entry.attributes, max, hide_dots);
                }
            }
            found
        });
        Some((self.dir.clone(), found))
    }

    /// Whether another item of the folder than `except_row`'s is called
    /// `name` (case ignored; hidden items count). Asked of the entries read,
    /// never of the disk.
    fn name_taken(&self, name: &str, except_row: Option<usize>) -> bool {
        let own = except_row
            .and_then(|row| self.listing.row(row))
            .map(|(index, _)| index);
        self.listing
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

    /// What is selected and where the list is scrolled to, to be put back
    /// later (a quiet refresh, or coming back to a tab).
    pub fn capture(&self) -> ViewMemory {
        let selected = self
            .selected_rows()
            .filter_map(|row| self.listing.row(row))
            .map(|(index, _)| String::from_utf16_lossy(self.listing.name(index)))
            .collect();
        let top = usize::try_from(self.list.send(LVM_GETTOPINDEX, 0, 0)).ok();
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
        let focus = unsafe { GetFocus() } == self.list.hwnd;
        self.restore(&memory, focus);
    }

    /// Whether a name is being edited.
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    /// When the folder shown was last asked for.
    pub fn requested(&self) -> Instant {
        self.requested
    }

    /// Drops the wish above (the operation was cancelled or failed).
    pub fn forget_pending(&mut self) {
        self.pending = None;
    }

    /// If the items waited for are listed: selects them, brings the first into
    /// view (or puts the view back where it was), gives the list the focus
    /// when asked to, and starts the rename when that was asked for.
    pub fn apply_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let rows: Vec<usize> = pending
            .names
            .iter()
            .filter_map(|name| self.listing.find_shown_name(name))
            .filter_map(|index| self.listing.row_of(index))
            .collect();
        let Some(&first) = rows.first() else {
            // Hidden, or gone: nothing to select.
            return;
        };
        let clear = LVITEMW {
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as isize);
        let selected = LVITEMW {
            mask: LVIF_STATE,
            state: LVIS_SELECTED,
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        for &row in &rows {
            self.list
                .send(LVM_SETITEMSTATE, row, &selected as *const _ as isize);
        }
        let both = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
        let focused = LVITEMW {
            mask: LVIF_STATE,
            state: both,
            stateMask: both,
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, first, &focused as *const _ as isize);
        match pending.top {
            Some(top) => {
                // The row that was at the top goes back to the top.
                let page = self.list.send(LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize;
                let last = self.listing.rows().saturating_sub(1);
                self.list
                    .send(LVM_ENSUREVISIBLE, (top + page - 1).min(last), 0);
                self.list.send(LVM_ENSUREVISIBLE, top.min(last), 0);
            }
            None => {
                self.list.send(LVM_ENSUREVISIBLE, first, 0);
            }
        }
        if pending.focus {
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(self.list.hwnd)) };
        }
        if pending.rename && rows.len() == 1 {
            self.list.send(LVM_EDITLABELW, first, 0);
        }
    }

    /// F2: edit the name of the focused item.
    pub fn begin_rename(&self) {
        let row = self
            .list
            .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        if row >= 0 && !self.is_deleted_row(row as usize) {
            self.list.send(LVM_EDITLABELW, row as usize, 0);
        }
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
        self.selected_rows()
            .filter_map(|row| self.listing.row(row))
            .map(|(index, _)| {
                let name = String::from_utf16_lossy(self.listing.name(index));
                model::join(&self.dir, &name)
            })
            .collect()
    }

    /// Whether the selection is of deleted rows only.
    pub fn only_deleted_selected(&self) -> bool {
        let mut rows = self.selected_rows().peekable();
        rows.peek().is_some() && rows.all(|row| self.listing.disk_row(row).is_none())
    }

    /// Whether `row` is of something deleted.
    pub fn is_deleted_row(&self, row: usize) -> bool {
        self.listing.row(row).is_some_and(|(_, entry)| entry.ghost)
    }

    /// The row under a screen point, if there is an item there.
    pub fn row_at(&self, screen: POINT) -> Option<usize> {
        let mut client = screen;
        // SAFETY: converts for our own list window.
        let _ = unsafe { ScreenToClient(self.list.hwnd, &mut client) };
        let mut hit = LVHITTESTINFO {
            pt: client,
            ..Default::default()
        };
        let row = self.list.send(LVM_HITTEST, 0, &mut hit as *mut _ as isize);
        usize::try_from(row).ok()
    }

    /// Nothing selected (a right-click on the empty part of the list).
    pub fn clear_selection(&self) {
        let clear = LVITEMW {
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        self.list
            .send(LVM_SETITEMSTATE, usize::MAX, &clear as *const _ as isize);
    }

    /// Whether the first selected item **on disk** is a folder: the one the
    /// first of [`selected_paths`](Self::selected_paths) is.
    pub fn first_selected_is_dir(&self) -> bool {
        self.selected_rows()
            .find_map(|row| self.listing.disk_row(row))
            .is_some_and(|(_, entry)| entry.is_dir())
    }

    /// Where a menu opened from the keyboard goes: under the focused item,
    /// in screen coordinates.
    pub fn focused_point(&self) -> Option<POINT> {
        let row = self
            .list
            .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        let row = usize::try_from(row).ok()?;
        let mut rect = RECT {
            left: LVIR_LABEL as i32,
            ..Default::default()
        };
        if self
            .list
            .send(LVM_GETITEMRECT, row, &mut rect as *mut _ as isize)
            == 0
        {
            return None;
        }
        let mut point = POINT {
            x: rect.left,
            y: rect.bottom,
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(self.list.hwnd, &mut point) };
        Some(point)
    }

    /// The paths of the selected folders (what opens in tabs).
    pub fn selected_folders(&self) -> Vec<String> {
        let mut folders = Vec::new();
        let mut row = -1isize;
        loop {
            row = self
                .list
                .send(LVM_GETNEXTITEM, row as usize, LVNI_SELECTED as isize);
            if row < 0 {
                break;
            }
            if let Some((path, true)) = self.path_of_row(row as usize) {
                folders.push(path);
            }
        }
        folders
    }

    /// The path of a row **on disk** and whether it is a folder; `None` for a
    /// deleted one. Every action on a file gets its paths here.
    pub fn path_of_row(&self, row: usize) -> Option<(String, bool)> {
        let (index, entry) = self.listing.disk_row(row)?;
        let name = String::from_utf16_lossy(self.listing.name(index));
        Some((model::join(&self.dir, &name), entry.is_dir()))
    }

    /// How many rows are selected, and their size when there are not too many
    /// to add up.
    fn selection(&self) -> (usize, Option<u64>) {
        let count = self.list.send(LVM_GETSELECTEDCOUNT, 0, 0).max(0) as usize;
        if count == 0 || count > SUM_LIMIT {
            return (count, None);
        }
        let (mut on_disk, mut total) = (0, 0u64);
        for row in self.selected_rows() {
            if let Some((_, entry)) = self.listing.disk_row(row) {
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
        self.listing.rows()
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

    /// The line the status bar shows.
    pub fn status(&self) -> String {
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
                return if self.listing.rows() == 0 {
                    format!("Reading the folder…{waiting}")
                } else {
                    format!(
                        "Reading… {} items so far{waiting}",
                        group_digits(self.listing.rows() as u64)
                    )
                };
            }
            State::Failed(error) => return format!("Cannot read this folder: {error}"),
            State::Done => {}
        }
        // What is deleted is counted apart.
        let (ghosts, all_ghosts) = self.listing.ghost_rows();
        let rows = self.listing.rows() - ghosts;
        let total = self.listing.total_rows() - all_ghosts;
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
        let hidden = self.listing.len() - self.listing.total_rows();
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
        if count > 0 {
            line += &format!(" · {} selected", group_digits(count as u64));
            if let Some(size) = size {
                line += &format!(" ({})", format_size(size));
            }
        }
        line
    }

    /// What the control tells its parent; `None` for what is not ours. The
    /// `LRESULT` is the answer to give back.
    pub fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Event>)> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.list.hwnd {
            return None;
        }
        let none = LRESULT(0);
        match header.code {
            NM_CUSTOMDRAW => Some((self.on_custom_draw(lparam), None)),
            LVN_GETDISPINFOW => {
                let listing = &self.listing;
                let (looks, dark, text) = (&self.folder_looks, self.dark, self.text_color);
                let theme = listimages::Theme { dark, text };
                let badged = self
                    .git
                    .as_ref()
                    .zip(self.badges.map(|look| listimages::Badges {
                        look,
                        theme,
                        window: rgba(colors(dark).0),
                    }));
                // Always answered, "none" included: a row may have just lost its
                // badge.
                let fade = self.deleted;
                let git_style = gitstyle::current();
                let priority = git_style.priority();
                FileList::on_dispinfo_overlay(lparam, listing, |index, entry| {
                    let cut = entry.ghost && fade == Some(DeletedFade::Windows);
                    let Some((git, badges)) = badged else {
                        return (0, cut);
                    };
                    let name = String::from_utf16_lossy(listing.name(index));
                    let overlay = git
                        .totals(&name, folder_on_disk(entry), git_style.folders)
                        .and_then(|totals| totals.badge(&priority))
                        // `shape="none"`: no badge at all.
                        .filter(|&state| git_style.symbol(state) != Symbol::Nothing)
                        .map_or(0, |state| {
                            listimages::overlay(badges, state, entry.is_dir())
                        });
                    (overlay, cut)
                });
                let style = looks::list_style();
                let (window, dir) = (self.list.hwnd, &self.dir);
                let own_icons = self.local && style.program_icons;
                let glyphs = style.icons == ListIcons::Glyphs;
                self.list.on_dispinfo(lparam, listing, |row, index, entry| {
                    let folder = entry.is_dir();
                    let name = String::from_utf16_lossy(listing.name(index));
                    // A deleted file has no icon of its own to read.
                    if entry.ghost {
                        let image =
                            listimages::of_row(&name, folder, None, entry.icon.max(0), theme);
                        return if fade == Some(DeletedFade::Own) {
                            listimages::faded(image)
                        } else {
                            image
                        };
                    }
                    if own_icons
                        && !folder
                        && fileicons::may_have_own_icon(&name)
                        && fileicons::is_here(entry.attributes)
                    {
                        let stamp = Stamp {
                            modified: entry.modified,
                            size: entry.size,
                        };
                        let path = || model::join(dir, &name);
                        // In glyph style, a type's Windows icon is not taken.
                        if let Some(picture) = filecache::ask(window, row, &name, stamp, path)
                            .filter(|picture| !(glyphs && picture.of_type))
                        {
                            return picture.slot;
                        }
                    }
                    let own = (folder && !looks.is_empty())
                        .then(|| looks.get(&name.to_ascii_lowercase()))
                        .flatten();
                    listimages::of_row(&name, folder, own, entry.icon.max(0), theme)
                });
                Some((none, None))
            }
            LVN_GETINFOTIPW => {
                self.on_info_tip(lparam);
                Some((none, None))
            }
            LVN_ODFINDITEMW => Some((LRESULT(FileList::on_find_item(lparam, &self.listing)), None)),
            LVN_COLUMNCLICK => {
                // SAFETY: the structure that goes with this code.
                let column = unsafe { &*(lparam.0 as *const NMLISTVIEW) }.iSubItem;
                let key = match column {
                    COLUMN_MODIFIED => SortKey::Modified,
                    COLUMN_SIZE => SortKey::Size,
                    COLUMN_GIT => SortKey::Git,
                    _ => SortKey::Name,
                };
                Some((none, Some(Event::Sort(key))))
            }
            LVN_ITEMACTIVATE => {
                // Ctrl+Enter opens tabs instead (see `Event::OpenInTabs`).
                if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 {
                    return Some((none, None));
                }
                // SAFETY: the structure that goes with this code.
                let row = unsafe { &*(lparam.0 as *const NMITEMACTIVATE) }.iItem;
                Some((none, usize::try_from(row).ok().map(Event::Open)))
            }
            LVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let key = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
                // SAFETY: reads the keyboard state of this thread.
                let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                // SAFETY: reads the keyboard state of this thread.
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let event = match key {
                    k if k == VK_BACK.0 => Some(Event::Up),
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
                    k if ctrl && k == u16::from(b'H') => Some(Event::ToggleHidden),
                    k if k == VK_ESCAPE.0 && !self.filter.is_empty() => Some(Event::ClearFilter),
                    _ => None,
                };
                Some((none, event))
            }
            LVN_BEGINDRAG => Some((none, Some(Event::Drag))),
            LVN_BEGINLABELEDITW => {
                // SAFETY: the structure that goes with this code.
                let row = unsafe { &*(lparam.0 as *const NMLVDISPINFOW) }.item.iItem;
                // A deleted row has no name to change, however it was asked.
                if usize::try_from(row).is_ok_and(|row| self.is_deleted_row(row)) {
                    return Some((LRESULT(1), None));
                }
                let edit = HWND(self.list.send(LVM_GETEDITCONTROL, 0, 0) as _);
                if let Ok(row) = usize::try_from(row)
                    && !edit.is_invalid()
                {
                    rename::install(edit, self.parent);
                    self.editing = Some((row, edit));
                }
                Some((none, None)) // allowed
            }
            LVN_ENDLABELEDITW => {
                let editing = self.editing.take();
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMLVDISPINFOW) };
                // Null text: the user cancelled.
                let event = match (editing, info.item.pszText.is_null()) {
                    (Some((row, _)), false) => {
                        // SAFETY: the NUL-terminated text of the edit box.
                        let typed = unsafe { info.item.pszText.to_string() }.unwrap_or_default();
                        let own = self.listing.row(row).map(|(index, _)| index);
                        let unchanged = own.is_some_and(|index| {
                            String::from_utf16_lossy(self.listing.name(index)) == typed
                        });
                        match names::clean_name(&typed, &|n| self.name_taken(n, Some(row))) {
                            Ok(name) if !unchanged => Some(Event::Renamed { row, name }),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // Answer 0: the list shows our names, not the edited text.
                Some((none, event))
            }
            LVN_ITEMCHANGED | LVN_ODSTATECHANGED => Some((none, Some(Event::Selection))),
            _ => None,
        }
    }
}

/// Whether `<git folders="no">` is about this row: a folder **that is
/// there**. A deleted one has only what was under it to say so, and keeps its
/// mark.
fn folder_on_disk(entry: &Entry) -> bool {
    entry.is_dir() && !entry.ghost
}

/// Names the entry of a row through a change of the rows.
enum Held {
    /// Its place among the entries, which those on disk keep.
    OnDisk(usize),
    Deleted(String),
}

/// The git column's width in words, in device-independent pixels.
const WORDS_WIDTH: i32 = 150;

/// A deleted row's text, in a dark and a light theme.
const DIMMED_DARK: u32 = 0x0080_8080;
const DIMMED_LIGHT: u32 = 0x008A_8A8A;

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
        filecache::show(self.list.hwnd, None);
        // SAFETY: the fonts are ours; the list is destroyed with its parent.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.struck.into());
        }
    }
}
