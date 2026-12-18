//! The list and its files: the list's events, file operations and their
//! outcome, the context menu, the watcher of the folder shown, type-to-filter.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Controls::{NMHDR, TTN_GETDISPINFOW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_ESCAPE, VK_SHIFT};
use y_core::dialog::{self, OpenChoice};
use y_core::monitor::cursor_position;
use y_core::window::{self, lparam_point, post_box, take_box};
use y_plore::controls::popmenu::{self, Close, Controller, Outcome};
use y_plore::listing::lister;
use y_plore::msgs::{WM_DRAGDONE, WM_FILEOP, WM_MENU_DONE};
use y_plore::shell::fileops::{self, FileOps, Job};
use y_plore::shell::menuhost::{self, MenuResult, SpawnArgs};
use y_plore::settings::Program;
use y_plore::settings::open_with::{self, Way};
use y_plore::shell::properties;
use y_plore::shell::watch::Watcher;
use y_plore::shell::{clipfiles, dragdrop};

use crate::ui::clipmarks::{self, Refresh};
use crate::ui::contextmenu::{self as menu, items as menu_items};
use crate::ui::filecache;
use crate::ui::gitstyle;
use crate::ui::navbar::NavBar;
use crate::ui::settings_app;
use crate::ui::sidebar;
use crate::ui::startpage::TileMenu;
use crate::ui::toplevel;
use crate::ui::view::control::Column;
use crate::ui::view::{Event, View};
use y_plore::model::Tab;

use super::pane::Side;
use super::{App, CLIP_TIMER, STATUS_TIMER, count};

/// A quiet re-reading of the folder waits this long after the last turn of the
/// wheel.
const WHEEL_QUIET: std::time::Duration = std::time::Duration::from_millis(1000);

/// The header's menu needs nothing of the menu while it is open.
struct Plain;

impl Controller for Plain {}

impl App {
    /// Hands a job to the file-operations thread (started on first use).
    pub(super) fn submit(&mut self, hwnd: HWND, job: Job) {
        self.ops
            .get_or_insert_with(|| FileOps::new(hwnd, WM_FILEOP))
            .submit(job);
    }

    /// A job ended: say if it failed, read the folder again (the list shows
    /// what the shell did), and select what was created or renamed, or what a
    /// copy or a move (a paste, a drop) put in the folder shown.
    pub(super) fn on_file_op(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by `FileOps` for this message, taken once.
        let outcome = unsafe { fileops::take(lparam) };
        if let Some(ops) = &mut self.ops {
            ops.finished();
        }
        let failed = outcome.result.is_err();
        let mut second_waits = false;
        for side in [Side::Main, Side::Second] {
            let Some(view) = self.view_of_mut(side) else {
                continue;
            };
            // What arrived is selected even if the rest was cancelled or
            // failed; what was waited for (a rename, a new folder) is not, if
            // the job was cancelled or failed.
            let arrived = view.select_arrived(&outcome.made);
            if !arrived && (failed || outcome.result == Ok(true)) {
                view.forget_pending();
            }
            if side == Side::Second {
                second_waits = view.has_pending();
            }
        }
        if let Err(error) = &outcome.result {
            self.notice = Some(format!("{} failed: {error}", outcome.label));
        }
        self.settled = None;
        self.show(hwnd);
        // The second pane reads its folder now too, if it waits for a row of
        // it (else its watcher will).
        if second_waits && self.divider.is_some() {
            let sort = self
                .tab_of(Side::Second)
                .map(|tab| (tab.sort(), tab.folders_first()));
            if let (Some(view), Some((sort, folders_first))) =
                (self.view_of_mut(Side::Second), sort)
            {
                let dir = view.dir().to_string();
                view.set_folders_first(folders_first);
                view.show(&dir, sort);
            }
        }
        self.close_if_done(hwnd);
    }

    /// The changes stopped coming in pane `side`'s folder: read it again,
    /// keeping the selection and the place in the list, unless that would
    /// disturb the user (a name is being edited, a listing is under way):
    /// then later.
    pub(super) fn on_watch_timer(&mut self, hwnd: HWND, side: Side) {
        let timer = side.watch_timer();
        let Some(pane) = self.pane_mut(side) else {
            window::kill_timer(hwnd, timer);
            return;
        };
        let (Some(view), Some(since)) = (&mut pane.view, pane.dirty) else {
            window::kill_timer(hwnd, timer);
            return;
        };
        // Nor while the wheel is turning: the list would jump under the hand.
        if view.is_loading()
            || view.is_editing()
            || y_explorer::list::control::wheeled_within(WHEEL_QUIET)
        {
            return; // the timer fires again
        }
        window::kill_timer(hwnd, timer);
        pane.dirty = None;
        // Only writes to files the list does not show (hidden ones, those the
        // filter leaves out): nothing it shows can be different.
        let changes = pane.watcher.as_mut().map(Watcher::take);
        if changes.is_some_and(|changes| !changes.matter(|name| view.shows_name(name))) {
            return;
        }
        // A listing that began after the change already shows it.
        if view.requested() > since {
            return;
        }
        match side {
            Side::Main => {
                view.remember_selection();
                self.show_folder(hwnd, true);
            }
            // The second pane's folder is not the window's: no bar or
            // sidebar to follow. A watched repository sees the change itself.
            Side::Second => {
                view.reread();
                if !self.git.watching(Side::Second) {
                    self.git_look(hwnd, Side::Second);
                }
            }
        }
    }

    /// A listing of the second pane's folder went on (`WM_LISTED_SECOND`).
    pub(super) fn on_second_listed(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        match self.second.as_mut().and_then(|pane| pane.view.as_mut()) {
            Some(view) => {
                if view.on_listed(wparam, lparam) {
                    view.apply_pending();
                    self.update_status(hwnd);
                }
            }
            // SAFETY: posted by a lister for this message, taken once; its
            // pane is gone, so is the reason to read it.
            None => drop(unsafe { lister::take(lparam) }),
        }
    }

    /// Right-click, Shift+F10 or the menu key on the list: our own menu (the
    /// shell's behind "More options…"). It is a modal loop, so it starts once
    /// this handler has returned (`window::defer`) and tells us how it ended
    /// with `WM_MENU_DONE`.
    pub(super) fn on_context_menu(&mut self, hwnd: HWND, side: Side, lparam: LPARAM) {
        self.menu_side = side;
        let Some(view) = self.view_of_mut(side) else {
            return;
        };
        let keyboard = lparam.0 == -1;
        let at = if keyboard {
            view.focused_point()
                .unwrap_or_else(|| cursor_position().unwrap_or_default())
        } else {
            POINT {
                x: lparam_point(lparam).0,
                y: lparam_point(lparam).1,
            }
        };
        // A click on the empty part of the list is about the folder.
        if !keyboard && view.row_at(at).is_none() {
            view.clear_selection();
        }
        let Some(view) = self.view_of(side) else {
            return;
        };
        let paths = view.selected_paths();
        let dir = view.dir().to_string();
        // The folder the menu is about: the one selected, or this one.
        let about = if paths.is_empty() {
            Some(dir.as_str())
        } else {
            paths.first().map(String::as_str)
        };
        let favourite = about.is_some_and(|folder| self.is_favourite(folder));
        // Deleted rows alone are not on disk: no folder's menu, no shell's.
        let deleted = view.only_deleted_selected();
        let items = if deleted {
            menu::deleted_items()
        } else {
            menu_items(
                paths.len(),
                paths.len() == 1 && view.first_selected_is_dir(),
                clipfiles::has_files(),
                favourite,
                about.is_some_and(toplevel::is_shelved),
                self.git_menu(side),
            )
        };
        let mut items = items;
        if !self.settings.second_pane_enabled {
            items.retain(|item| !matches!(item, y_plore::controls::popmenu::Item::Entry(entry) if entry.id == menu::ID_OPEN_SECOND));
        }
        if !deleted && !paths.is_empty() && self.shows_folder(side.other()) {
            menu::add_other_pane(&mut items);
        }
        if !deleted && !view.first_selected_is_dir() && self.has_own_program(paths.first()) {
            menu::add_open_system(&mut items);
        }
        let dark = self.frame.is_dark();
        // Shift with a mouse click goes straight to the shell menu; Shift+F10
        // is only the keyboard way to the same menu as the menu key.
        // SAFETY: reads the keyboard state of this thread.
        let extended = !deleted && !keyboard && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let result = menuhost::show_menu(
                hwnd,
                &items,
                dark,
                SpawnArgs {
                    parent: window,
                    at,
                    extended,
                    dir,
                    paths,
                },
            );
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// A right click on the list's header: its own menu (own list plan, N2),
    /// about `column` if one was under the pointer. A modal loop: it starts
    /// once this handler has returned, and its choice comes back as
    /// `WM_MENU_DONE`.
    fn on_header_menu(&mut self, hwnd: HWND, side: Side, column: Option<Column>, at: (i32, i32)) {
        self.menu_side = side;
        let Some(columns) = self.view_of(side).map(View::optional_columns) else {
            return;
        };
        self.header_column = column;
        let style = gitstyle::current();
        let has_git = columns.iter().any(|&(c, _)| c == Column::Git);
        let git = menu::HeaderGit {
            menu: self.git_menu(side),
            off: !self.settings.git.enabled,
            words: has_git.then_some(style.words),
        };
        let items = menu::header_items(&columns, column, git);
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let at = POINT { x: at.0, y: at.1 };
            let result = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome {
                    close: Close::Chose(id),
                    ..
                }) => MenuResult::Chose(id),
                Ok(_) => MenuResult::Done,
                Err(error) => MenuResult::Failed(format!("The menu failed: {}", error.message())),
            };
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// An entry of the header's menu; false if `id` is not one.
    fn on_header_choice(&mut self, id: u32) -> bool {
        if let Some(column) = menu::id_column(id) {
            // The choice is the process's (the state file's): every window
            // follows, here too, through `WM_LOOKS`.
            let word = column.key().to_string();
            let mut hidden = toplevel::hidden_columns();
            if hidden.contains(&word) {
                hidden.retain(|w| *w != word);
            } else if column != Column::Name {
                hidden.push(word);
            }
            toplevel::set_hidden_columns(hidden);
            return true;
        }
        let side = self.menu_side;
        let column = self.header_column;
        let Some(view) = self.view_of_mut(side) else {
            return false;
        };
        match id {
            menu::ID_GIT_WORDS => {
                // For this session: `y-plore.xml` read again gives its own.
                let mut style = (*gitstyle::current()).clone();
                style.words = !style.words;
                if gitstyle::set(&style) {
                    toplevel::looks_changed();
                }
            }
            menu::ID_FIT => {
                if let Some(column) = column {
                    view.fit_column(column);
                }
            }
            menu::ID_FIT_ALL => {
                let shown = view.optional_columns();
                view.fit_column(Column::Name);
                for (column, _) in shown.into_iter().filter(|&(_, shown)| shown) {
                    view.fit_column(column);
                }
            }
            menu::ID_RESET_COLUMNS => {
                view.reset_columns();
                toplevel::set_hidden_columns(Vec::new());
            }
            _ => return false,
        }
        true
    }

    /// The columns hidden in the state file, on this window's list.
    pub(super) fn apply_hidden_columns(&mut self) {
        let hidden: Vec<Column> = toplevel::hidden_columns()
            .iter()
            .filter_map(|word| Column::of_word(word))
            .collect();
        for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
            if let Some(view) = &mut pane.view {
                view.set_hidden_columns(&hidden);
            }
        }
    }

    /// The menu of a start page's tile (`WM_START_MENU`): as the header's, a
    /// modal loop once this handler has returned.
    pub(super) fn on_start_menu(&mut self, hwnd: HWND, menu: TileMenu) {
        self.start_menu = Some(menu.path);
        let items = menu::start_items(menu.recent && toplevel::remembers_folders());
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        let at = menu.at;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let at = POINT { x: at.0, y: at.1 };
            let result = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome {
                    close: Close::Chose(id),
                    ..
                }) => MenuResult::Chose(id),
                Ok(_) => MenuResult::Done,
                Err(error) => MenuResult::Failed(format!("The menu failed: {}", error.message())),
            };
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// An entry of a start page tile's menu; false if `id` is not one.
    fn on_start_choice(&mut self, hwnd: HWND, id: u32) -> bool {
        let Some(path) = self.start_menu.clone() else {
            return false;
        };
        match id {
            menu::ID_START_OPEN if self.start_menu_second => self.navigate_second(hwnd, &path),
            menu::ID_START_OPEN => self.navigate_main(hwnd, &path),
            menu::ID_START_OPEN_TAB => self.open_in_tab(hwnd, &path, false),
            menu::ID_RECENT_REMOVE => {
                toplevel::forget_recent(&path);
                self.notice = Some(format!("{path} removed from the recent folders"));
                self.update_status(hwnd);
            }
            menu::ID_RECENT_CLEAR => {
                toplevel::clear_recent();
                self.notice = Some("The recent folders are cleared".to_string());
                self.update_status(hwnd);
            }
            menu::ID_RECENT_OFF => self.stop_remembering(hwnd),
            _ => return false,
        }
        true
    }

    /// "Stop remembering folders…": a setting, `<recent keep>` of
    /// `y-plore.xml`, which y-plore never writes: the settings app opens on
    /// it. Once saved there as 0, the watcher brings it back and the recent
    /// folders are forgotten in every window.
    fn stop_remembering(&mut self, hwnd: HWND) {
        self.open_settings(hwnd, settings_app::Screen::General, "<recent keep=\"0\">");
    }

    /// The settings app on `screen` (*Settings…*, `Ctrl+,`, the sidebar's
    /// *Manage…* items), what happened said in the status bar.
    pub(super) fn open_settings(&mut self, hwnd: HWND, screen: settings_app::Screen, hint: &str) {
        let said = settings_app::open(screen, hint);
        self.notice = Some(said);
        self.update_status(hwnd);
    }

    /// An entry of our menu was chosen: the same as the key that does it.
    pub(super) fn on_menu_choice(&mut self, hwnd: HWND, id: u32) {
        if self.on_header_choice(id) || self.on_start_choice(hwnd, id) {
            return;
        }
        let side = self.menu_side;
        let event = match id {
            menu::ID_CUT => Event::Copy { cut: true },
            menu::ID_COPY => Event::Copy { cut: false },
            menu::ID_PASTE => Event::Paste,
            menu::ID_RENAME => Event::Rename,
            menu::ID_DELETE => Event::Delete { permanent: false },
            menu::ID_DELETE_PERMANENT => Event::Delete { permanent: true },
            menu::ID_COPY_PATH => Event::CopyPath,
            menu::ID_NEW_FOLDER => Event::NewFolder,
            menu::ID_REFRESH => Event::Refresh,
            menu::ID_FAVOURITE => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                let folder = view
                    .selected_folders()
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| view.dir().to_string());
                self.toggle_favourite(hwnd, &folder);
                return;
            }
            menu::ID_SHELF => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                let folder = view
                    .selected_folders()
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| view.dir().to_string());
                self.toggle_shelf(hwnd, &folder);
                return;
            }
            menu::ID_PROPERTIES => {
                self.selection_properties(hwnd, side);
                return;
            }
            menu::ID_GIT_TRUST | menu::ID_GIT_TOGGLE => {
                self.git_toggle(hwnd, self.menu_side);
                return;
            }
            menu::ID_GIT_DEFAULT => {
                self.git_toggle_default(hwnd, self.menu_side);
                return;
            }
            menu::ID_GIT_UNTRUST => {
                self.git_untrust(hwnd, self.menu_side);
                return;
            }
            menu::ID_OPEN_TAB => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                let folders = view.selected_folders();
                self.open_folders_in_tabs(hwnd, &folders, false);
                return;
            }
            menu::ID_COPY_OTHER | menu::ID_MOVE_OTHER => {
                self.send_to_other_pane(hwnd, side, id == menu::ID_MOVE_OTHER);
                return;
            }
            menu::ID_OPEN_SYSTEM => {
                let Some(path) = self
                    .view_of(side)
                    .and_then(|view| view.selected_paths().into_iter().next())
                else {
                    return;
                };
                y_core::shell::open(Path::new(&path));
                return;
            }
            menu::ID_OPEN_SECOND => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                if let Some(folder) = view.selected_folders().into_iter().next() {
                    self.open_in_second(hwnd, &folder);
                }
                return;
            }
            menu::ID_OPEN => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                let Some(path) = view.selected_paths().into_iter().next() else {
                    return;
                };
                if !view.first_selected_is_dir() {
                    self.open_file(hwnd, &path);
                } else if side == Side::Second {
                    self.navigate_second(hwnd, &path);
                } else {
                    self.navigate_main(hwnd, &path);
                }
                return;
            }
            _ => return,
        };
        self.on_event(hwnd, side, event);
    }

    /// Whether `event` is about what is selected (or the row it names) and
    /// that is deleted: there is nothing on disk to act on, which is said.
    fn refused_as_deleted(&mut self, hwnd: HWND, side: Side, event: &Event) -> bool {
        let Some(view) = self.view_of(side) else {
            return false;
        };
        let refused = match event {
            Event::Open(row) => view.is_deleted_row(*row),
            Event::Copy { .. }
            | Event::Delete { .. }
            | Event::Rename
            | Event::OpenInTabs { .. } => view.only_deleted_selected(),
            _ => false,
        };
        if refused {
            self.notice = Some("Deleted: it is not on disk".to_string());
            self.update_status(hwnd);
        }
        refused
    }

    /// An event of pane `side`'s list (or of our menu, opened on it): it acts
    /// on that pane, the folder of its own tab.
    pub(super) fn on_event(&mut self, hwnd: HWND, side: Side, event: Event) {
        if self.refused_as_deleted(hwnd, side, &event) {
            return;
        }
        match event {
            Event::HeaderMenu { column, at } => self.on_header_menu(hwnd, side, column, at),
            Event::Open(row) => self.open_row(hwnd, side, row),
            Event::Up if side == Side::Second => self.second_moves(hwnd, Tab::up),
            Event::Up => self.go_up_main(hwnd),
            Event::Refresh if side == Side::Second => {
                if let Some(view) = self.view_of(side) {
                    view.reload_icons();
                }
                self.show_second(hwnd, false);
            }
            Event::Refresh => self.refresh_main(hwnd),
            Event::ToggleHidden => {
                if let Some(view) = self.view_of_mut(side) {
                    view.toggle_hidden();
                }
                self.update_status(hwnd);
            }
            Event::CancelCut => {
                if clipmarks::cancel_cut(hwnd) {
                    self.notice = Some("Cut cancelled: nothing will move".to_string());
                    self.update_status(hwnd);
                    // The other windows hear of the emptied clipboard.
                    self.repaint_views();
                }
            }
            Event::OtherPane => self.other_pane(hwnd),
            Event::ClearFilter => {
                // The box is emptied; its change reaches the list as the
                // typed ones do.
                if let Some(navbar) = &mut self.navbar {
                    navbar.set_filter_text("");
                }
            }
            Event::Trim => self.log_trim(hwnd),
            Event::Sort(key) => {
                let Some(tab) = self.tab_of_mut(side) else {
                    return;
                };
                tab.sort_by(key);
                let sort = tab.sort();
                if let Some(view) = self.view_of_mut(side) {
                    view.set_sort(sort);
                }
            }
            Event::Zoom(up) => self.zoom(hwnd, side, up),
            Event::Selection => {
                window::set_timer(hwnd, STATUS_TIMER, 60);
            }
            Event::Rename => {
                if let Some(view) = self.view_of_mut(side) {
                    view.begin_rename();
                }
            }
            Event::NewFolder => self.new_folder(hwnd, side),
            Event::Copy { cut } => self.copy_selection(hwnd, side, cut),
            Event::CopyPath => self.copy_paths(hwnd, side),
            Event::Paste => self.paste(hwnd, side),
            Event::OpenInTabs { foreground } => {
                let Some(view) = self.view_of(side) else {
                    return;
                };
                let folders = view.selected_folders();
                self.open_folders_in_tabs(hwnd, &folders, foreground);
            }
            Event::Drag => self.drag_selection(hwnd, side),
            Event::Delete { permanent } => self.delete_selection(hwnd, side, permanent),
            Event::Renamed { row, name } => self.on_renamed(hwnd, side, row, name),
        }
    }

    /// Opens row `row`: a file with its program, a folder in the pane.
    fn open_row(&mut self, hwnd: HWND, side: Side, row: usize) {
        let Some((path, is_dir)) = self.view_of(side).and_then(|v| v.path_of_row(row)) else {
            return;
        };
        if !is_dir {
            self.open_file(hwnd, &path);
        } else if side == Side::Second {
            self.navigate_second(hwnd, &path);
        } else {
            self.navigate_main(hwnd, &path);
        }
    }

    /// How the file at `path` opens under `<open-with>`.
    fn way_of(&self, path: &str) -> Way<'_> {
        let name = Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        open_with::resolve(
            &self.settings.open_with,
            &name,
            y_core::shell::has_association,
        )
    }

    /// Whether `<open-with>` opens the file `path` with a program of its own
    /// (the menu then offers the system's too).
    fn has_own_program(&self, path: Option<&String>) -> bool {
        path.is_some_and(|path| self.way_of(path) != Way::System)
    }

    /// Opens the file at `path`: with the program `<open-with>` gives it
    /// (after asking, if it says so), or as Windows says.
    fn open_file(&mut self, hwnd: HWND, path: &str) {
        let file = Path::new(path);
        let Way::Program { program, confirm } = self.way_of(path) else {
            y_core::shell::open(file);
            return;
        };
        let program = program.clone();
        if !confirm {
            run_program(hwnd, &program, file);
            return;
        }
        let (window, file) = (hwnd.0 as isize, file.to_path_buf());
        window::defer(move || {
            let hwnd = HWND(window as _);
            let name = file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let question = format!("Open {name} with {}?", program_name(&program));
            match dialog::ask_open_with(hwnd, &question, "Y-Plore") {
                OpenChoice::Open => run_program(hwnd, &program, &file),
                OpenChoice::Choose => y_core::shell::choose_program(&file),
                OpenChoice::Cancel => {}
            }
        });
    }

    /// F5 in the main pane: the folder, its icons and the tree read again.
    fn refresh_main(&mut self, hwnd: HWND) {
        // Reading the same folder again: a failure stays here, with
        // its error in the list's place (nothing to go back to).
        self.settled = None;
        self.notice = None;
        // The tree is verified too, once the list has read.
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.start_verify();
        }
        if let Some(view) = &self.main.view {
            view.reload_icons();
        }
        self.show(hwnd);
    }

    /// `--stats`: the caches trimmed, and the memory before and after logged.
    fn log_trim(&mut self, hwnd: HWND) {
        if let Some(stats) = &self.stats {
            stats.log(sidebar::tree_cache_text());
            sidebar::trim_tree_cache();
            stats.log(sidebar::tree_cache_text());
            stats.log(filecache::stats_text());
            filecache::trim();
            stats.log(filecache::stats_text());
            stats.log(stats.trim_line());
            self.update_status(hwnd);
        }
    }

    /// A new folder in pane `side`'s folder, selected and renamed once listed.
    fn new_folder(&mut self, hwnd: HWND, side: Side) {
        let Some(view) = self.view_of_mut(side) else {
            return;
        };
        let name = view.unused_name("New folder");
        let dir = view.dir().to_string();
        view.select_when_listed(&name, true);
        self.notice = None;
        self.submit(hwnd, Job::NewFolder { dir, name });
    }

    /// The selection on the clipboard, to be copied or (`cut`) moved.
    fn copy_selection(&mut self, hwnd: HWND, side: Side, cut: bool) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        let items = view.selected_paths();
        if !items.is_empty() && clipfiles::put(hwnd, &items, cut) {
            self.notice = Some(format!(
                "{} on the clipboard to {}",
                count(items.len()),
                if cut { "move" } else { "copy" }
            ));
            self.update_status(hwnd);
        }
    }

    /// The selection's paths (or the folder's) on the clipboard as text.
    fn copy_paths(&mut self, hwnd: HWND, side: Side) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        // Text only, so a deleted row's path can be among them.
        let mut items = view.selected_path_texts();
        if items.is_empty() {
            items.push(view.dir().to_string());
        }
        if y_core::clipboard::set_text(hwnd, &items.join("\r\n")) {
            self.notice = Some(if items.len() == 1 {
                "Path copied as text".to_string()
            } else {
                format!("{} paths copied as text", items.len())
            });
            self.update_status(hwnd);
        }
    }

    /// What the clipboard holds, copied or moved into pane `side`'s folder.
    fn paste(&mut self, hwnd: HWND, side: Side) {
        let Some(dest) = self.view_of(side).map(|v| v.dir().to_string()) else {
            return;
        };
        let Some((items, cut)) = clipfiles::get() else {
            self.notice = Some("Nothing to paste".to_string());
            self.update_status(hwnd);
            return;
        };
        self.notice = None;
        if cut {
            // What was cut moves once: a second paste has nothing.
            clipfiles::clear(hwnd);
            self.submit(hwnd, Job::Move { items, dest });
        } else {
            self.submit(hwnd, Job::Copy { items, dest });
        }
    }

    /// `Alt+Enter`: *Properties* in the focus pane; nothing on the start page,
    /// nor when only deleted rows are selected (they are not on disk).
    pub(super) fn properties_key(&mut self, hwnd: HWND) {
        let side = self.focus_side();
        let on_disk = self.pane(side).is_some_and(|pane| {
            pane.shown_start().is_none()
                && pane
                    .view
                    .as_ref()
                    .is_some_and(|view| !view.only_deleted_selected())
        });
        if on_disk {
            self.selection_properties(hwnd, side);
        }
    }

    /// *Properties* of the selection, or of the folder when nothing is
    /// selected: the shell's own dialog.
    fn selection_properties(&mut self, hwnd: HWND, side: Side) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        let items = view.selected_paths();
        let dir = view.dir().to_string();
        match items.as_slice() {
            [] => self.show_properties(hwnd, &dir),
            [one] => self.show_properties(hwnd, one),
            several => {
                if let Err(error) = properties::of_several(&dir, several) {
                    self.notice = Some(format!("Properties failed: {error}"));
                    self.update_status(hwnd);
                }
            }
        }
    }

    /// The selection dragged out of the list (after this handler returns).
    fn drag_selection(&mut self, hwnd: HWND, side: Side) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        let items = view.selected_paths();
        if items.is_empty() {
            return;
        }
        let dir = view.dir().to_string();
        let window = hwnd.0 as isize;
        // The drag is a modal loop: it starts once this handler has
        // returned, never inside it (`window::defer`).
        window::defer(move || {
            let hwnd = HWND(window as _);
            let effect = match dragdrop::drag_out(hwnd, &dir, &items) {
                Ok(effect) => effect as usize,
                Err(_) => usize::MAX,
            };
            y_core::window::post(hwnd, WM_DRAGDONE, WPARAM(effect), LPARAM(0));
        });
    }

    /// The selection deleted (`permanent`) or recycled, asked first as set.
    fn delete_selection(&mut self, hwnd: HWND, side: Side, permanent: bool) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        let items = view.selected_paths();
        if items.is_empty() {
            return;
        }
        let (job, ask) = if permanent {
            (Job::Delete(items), self.settings.confirm_permanent_delete)
        } else {
            (Job::Recycle(items), self.settings.confirm_delete)
        };
        self.notice = None;
        self.submit(
            hwnd,
            Job::Prompt {
                job: Box::new(job),
                ask,
            },
        );
    }

    /// Row `row` renamed `name` in place.
    fn on_renamed(&mut self, hwnd: HWND, side: Side, row: usize, name: String) {
        let Some(view) = self.view_of_mut(side) else {
            return;
        };
        let Some((item, _)) = view.path_of_row(row) else {
            return;
        };
        view.select_when_listed(&name, false);
        self.notice = None;
        self.submit(hwnd, Job::Rename { item, name });
    }

    /// The filter box's text changed: the list shows the names that contain it.
    pub(super) fn on_filter_changed(&mut self, hwnd: HWND) {
        let Some(text) = self.navbar.as_ref().map(NavBar::filter_text) else {
            return;
        };
        let side = self.focus_side();
        if self
            .pane_mut(side)
            .and_then(|pane| pane.view.as_mut())
            .is_some_and(|view| view.set_filter(&text))
        {
            self.update_status(hwnd);
        }
    }

    /// The clipboard changed (or is read at the start): the marks of the files
    /// cut or copied follow it. Busy (another program has it open): read again
    /// in a moment.
    pub(super) fn on_clipboard(&mut self, hwnd: HWND) {
        match clipmarks::refresh() {
            Refresh::Busy => {
                window::set_timer(hwnd, CLIP_TIMER, 100);
            }
            Refresh::Done => self.repaint_views(),
        }
    }

    /// A key of the filter box: Esc clears the text (and, when there is none,
    /// gives the focus back to the list); Enter, Down and Tab go to the list.
    pub(super) fn on_filter_key(&mut self, key: u16) {
        let Some(navbar) = &mut self.navbar else {
            return;
        };
        if key == VK_ESCAPE.0 && !navbar.filter_text().is_empty() {
            navbar.set_filter_text("");
        } else {
            self.focus_list();
        }
    }

    /// The box shows the filter the list has (a tab was shown, a folder was
    /// left).
    pub(super) fn sync_filter_box(&mut self) {
        let side = self.focus_side();
        let filter = self
            .pane(side)
            .and_then(|pane| pane.view.as_ref())
            .map(|view| view.filter().to_string());
        if let (Some(navbar), Some(filter)) = (&mut self.navbar, filter) {
            navbar.set_filter_text(&filter);
        }
    }

    /// `WM_LIST_MIDDLE`: a middle click on a folder of list `lparam` (row
    /// `wparam`) opens it in a background tab.
    pub(super) fn on_list_middle(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        // A middle click on a folder opens it in a background tab.
        let path = self
            .side_of_list(HWND(lparam.0 as _))
            .and_then(|side| self.pane(side))
            .and_then(|pane| pane.view.as_ref())
            .and_then(|v| v.path_of_row(wparam.0));
        if let Some((path, true)) = path {
            // From the list: shown as this tab is.
            self.open_folders_in_tabs(hwnd, &[path], false);
        }
    }

    /// `WM_MENU_DONE`: what the context menu ended with.
    pub(super) fn on_menu_done(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by the menu's closure for this message, taken once.
        let result = unsafe { take_box::<MenuResult>(lparam) };
        match *result {
            MenuResult::Chose(id) => self.on_menu_choice(hwnd, id),
            MenuResult::Failed(error) => {
                self.notice = Some(error);
                self.update_status(hwnd);
            }
            MenuResult::Done => {}
        }
    }

    /// `WM_NOTIFY`: the tabs' tooltip, or a list's notification.
    pub(super) fn on_notify(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if let Some(tip) = &self.tip
            && tip.is(header.hwndFrom)
        {
            if header.code == TTN_GETDISPINFOW {
                // SAFETY: the structure that goes with this code.
                unsafe { tip.answer(lparam) };
            }
            return Some(LRESULT(0));
        }
        let side = self.side_of_list(header.hwndFrom)?;
        let view = self.pane_mut(side)?.view.as_mut()?;
        let (result, event) = view.on_notify(lparam)?;
        if let Some(event) = event {
            self.on_event(hwnd, side, event);
        }
        Some(result)
    }
}

/// What to call `program` in a question: its file's name, without the
/// folder and the `.exe`.
fn program_name(program: &Program) -> String {
    let name = program.path.rsplit(['\\', '/']).next().unwrap_or_default();
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// Starts `program` on `file`. A program that cannot be started leaves the
/// file to Windows rather than doing nothing.
fn run_program(hwnd: HWND, program: &Program, file: &Path) {
    let (target, arguments) = program.command(file);
    let started = y_core::shell::execute(
        hwnd,
        &y_core::shell::Execute {
            target: &target,
            arguments: Some(&arguments),
            directory: None,
            elevate: false,
            usage: y_core::shell::Usage::Logged,
        },
    );
    if started.is_err() {
        y_core::shell::open(file);
    }
}
