//! The window: the shared frame (title bar and tabs), the documents the tabs
//! stand for, the text of the active one, and a status bar.
//!
//! The window procedure is here; the rest is by job: `documents` (tabs,
//! opening, saving), `paint`, `input` (keys and mouse), `commands` (running
//! one), `files` (the dialogs, drops, reloading), `find` (search, replace, go
//! to line), `settings` (`y-dit.xml`), `menu` (the right-click menu),
//! `palette` (the command palette), `reading` (the preview pane), `status`
//! (the status bar), `zoom`, `access` (read-only, following a file), `tabs`
//! (a tab's menu, pinning, reopening), `tip` (the tabs' tooltip), `toolbar`
//! (the Markdown buttons).

use std::ffi::OsString;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    HTCLIENT, SC_KEYMENU, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_CONTEXTMENU, WM_COPYDATA, WM_CREATE, WM_DESTROY, WM_ENDSESSION,
    WM_DROPFILES,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_KEYUP, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SYSCHAR,
    WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_TIMER,
};
use y_core::frame::Frame;
use y_core::frame::tip::TabTip;
use y_core::paint::Gdi;
use y_core::window::{self, WindowHandler};
use y_editor::{Area, Editor};

use crate::location;
use crate::config::Config;
use crate::identity::{
    ANIM_TIMER, SC_EXIT, WM_FIND_ACTION, WM_FIND_KEY, WM_IMAGE_PICKED, WM_MENU_DONE, WM_OPEN_PICKED,
    WM_ASKED, WM_PALETTE_DONE, WM_RELOAD_CONFIRMED, WM_TABLE_CLOSE, WM_TABLE_PICKED, WM_SAVE_PICKED, WM_SEARCH, WM_ZOOM_CLOSE, WM_ZOOM_SET,
};
use crate::preview::{Page, Preview};
use crate::split::{Mode, Split, Viewing};
use closing::WM_CLOSE_ANSWER;
use reading::previewable;

mod access;
#[cfg_attr(not(feature = "bookmarks"), path = "app/bookmarks_none.rs")]
mod bookmarks;
mod clipboard;
mod closing;
mod commands;
mod documents;
mod files;
mod find;
mod instance;
mod input;
mod menu;
mod named;
mod paint;
mod palette;
mod reading;
mod recent;
mod session;
mod settings;
mod status;
mod tables;
mod tabs;
mod tip;
mod toolbar;
mod zoom;

/// The timer that refreshes the status bar while lines are being counted, and
/// the one that looks for the end of a save.
const INDEX_TIMER: usize = 2;
const INDEX_MS: u32 = 250;
const SAVE_TIMER: usize = 3;
const SAVE_MS: u32 = 150;
/// The preview is cut again this long after the last change, and its
/// renderer is given back when it has been idle for the time it asks.
const PREVIEW_TIMER: usize = 4;
const PREVIEW_MS: u32 = 200;
const IDLE_TIMER: usize = 5;
/// The caret's blinking, at the system's rate, while the window has the focus.
const BLINK_TIMER: usize = 6;
/// How often a followed file is looked at.
const FOLLOW_TIMER: usize = 7;
const FOLLOW_MS: u32 = 500;
/// The session is written this long after the last change.
const SESSION_TIMER: usize = 8;
const SESSION_MS: u32 = 2000;
/// The status bar's height, in device-independent pixels.
const STATUS_H: f32 = 24.0;

/// A document as its tab knows it.
struct Document {
    /// Which it is, whatever its tab's place.
    id: usize,
    title: String,
    closing: closing::Closing,
    /// Small, first, and not closed until unpinned.
    pinned: bool,
    /// What the tab's tooltip says: the file's path.
    path: String,
    view: Editor,
    page: Page,
    /// The editor, the preview or both.
    viewing: Viewing,
}

pub struct App {
    frame: Frame,
    documents: Vec<Document>,
    active: usize,
    tabs: tabs::State,
    /// The number the next new document is given ("Untitled 2").
    next_number: usize,
    bar: status::Bar,
    /// The Markdown toolbar.
    toolbar: toolbar::Row,
    /// The tabs' tooltip, once the window exists.
    tip: Option<TabTip>,
    split: Split,
    preview: Preview,
    config: Config,
    /// What a file dialog chose, until its message is handled.
    picked: Rc<RefCell<Vec<PathBuf>>>,
    /// The key just pressed ran a command: the character it types is not
    /// text.
    swallow_char: bool,
    /// The preview was clicked last, not the editor.
    preview_focus: bool,
    /// The link under the click that opened the preview's menu.
    menu_link: Option<String>,
    /// The picture that menu was opened on.
    menu_picture: Option<String>,
    /// The window composed with a picture over it, while one is enlarged.
    backdrop: Option<Gdi>,
    /// What the last command has to say, until the next key.
    notice: Option<String>,
    /// The text's size, in percent of the settings', and what the wheel has
    /// turned short of a step.
    zoom: u32,
    zoom_wheel: i32,
    /// The zoom's panel while it is open, and the area it was put over.
    zoom_panel: Option<HWND>,
    zoom_over: Option<Area>,
    /// A new table's grid, likewise.
    table_panel: Option<HWND>,
    table_over: Option<Area>,
    /// The id the next document is given.
    next_id: usize,
    /// The line and column the command line asked for, until the window is
    /// first painted.
    asked_line: Option<(u64, usize)>,
    /// What other starts of y-dit asked for, until it is done.
    asked: Vec<crate::instance::Request>,
    keeping: session::Keeping,
    /// The window is closing, a document at a time, and a question about one
    /// is on screen.
    quitting: bool,
    asking: bool,
    /// The window has the focus: the caret shows and blinks.
    focused: bool,
    /// The blink's phase: the caret is on.
    caret_on: bool,
    finding: find::Finding,
    picking: palette::Picking,
    clip: clipboard::Clip,
}

/// The hit-test code in a `WM_SETCURSOR`'s `lparam` (its low word).
fn hit_code(lparam: LPARAM) -> u16 {
    lparam.0 as u16
}

impl App {
    pub fn new(first: bool, argument: Option<OsString>) -> Self {
        let mut app = Self {
            frame: Frame::new(),
            documents: Vec::new(),
            active: 0,
            tabs: tabs::State::default(),
            next_number: 1,
            bar: status::Bar::default(),
            toolbar: toolbar::Row::default(),
            tip: None,
            split: Split::new(),
            preview: Preview::new(Default::default()),
            config: Config::default(),
            picked: Rc::default(),
            swallow_char: false,
            preview_focus: false,
            menu_link: None,
            menu_picture: None,
            backdrop: None,
            notice: None,
            focused: false,
            zoom: 100,
            zoom_wheel: 0,
            zoom_panel: None,
            zoom_over: None,
            table_panel: None,
            table_over: None,
            next_id: 0,
            asked_line: None,
            asked: Vec::new(),
            keeping: session::Keeping::new(first),
            quitting: false,
            asking: false,
            caret_on: true,
            finding: find::Finding::default(),
            picking: palette::Picking::default(),
            clip: clipboard::Clip::default(),
        };
        app.load_config();
        app.load_clipboard();
        app.restore_session();
        if let Some(argument) = argument {
            let is_file = |name: &str| Path::new(name).is_file();
            let (path, place) = location::read(argument, is_file);
            // Kept whole: the next start may be from another folder.
            let path = std::path::absolute(&path).unwrap_or(path);
            match app.tab_of(&path) {
                Some(index) => app.active = index,
                None => app.open(&path),
            }
            app.asked_line = place;
        }
        if app.documents.is_empty() {
            app.add_document();
        }
        app
    }

    /// Changes how the active document is looked at. Only Markdown has a
    /// preview.
    fn toggle_view(&mut self, hwnd: HWND, toggle: fn(&mut Viewing)) {
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        if !previewable(document.view.view()) {
            self.notice = Some("The preview is for Markdown documents".to_string());
            window::invalidate(hwnd, None);
            return;
        }
        toggle(&mut document.viewing);
        self.preview_focus = false;
        self.close_picture(hwnd);
        self.close_hidden_find(hwnd);
        self.session_changed(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The search's card is the editor's: it goes when the editor does.
    fn close_hidden_find(&mut self, hwnd: HWND) {
        if self.mode() == Mode::Preview {
            self.close_find(hwnd);
        }
    }

    /// Something changed in the active document: repaint, and show whether
    /// its tab says it was changed.
    fn changed(&mut self, hwnd: HWND) {
        if self.editor().is_some_and(|e| e.view_mut().take_refused()) {
            self.notice = Some("Too many carets: 10,000 at most".to_string());
        }
        // Its language may have changed to one the preview shows.
        self.close_hidden_find(hwnd);
        if self.mode() != Mode::Edit {
            window::set_timer(hwnd, PREVIEW_TIMER, PREVIEW_MS);
        }
        self.find_edited();
        self.session_changed(hwnd);
        self.sync_strip(hwnd);
        window::invalidate(hwnd, None);
    }

    /// A timer of the window fired. `false` if it is not one of ours.
    fn on_timer(&mut self, hwnd: HWND, id: usize) -> bool {
        match id {
            ANIM_TIMER => self.frame.animation_step(hwnd),
            INDEX_TIMER => {
                // The last refresh is the one that shows the count done.
                if !self.view_indexing() {
                    window::kill_timer(hwnd, INDEX_TIMER);
                }
                window::invalidate(hwnd, None);
            }
            PREVIEW_TIMER => {
                window::kill_timer(hwnd, PREVIEW_TIMER);
                if let Some(document) = self.documents.get_mut(self.active)
                    && self.preview.refresh(&mut document.page, &mut document.view)
                {
                    window::invalidate(hwnd, None);
                }
            }
            BLINK_TIMER => {
                self.caret_on = !self.caret_on;
                self.invalidate_caret(hwnd);
            }
            IDLE_TIMER => {
                window::kill_timer(hwnd, IDLE_TIMER);
                self.preview.idle();
            }
            SAVE_TIMER => self.poll_saves(hwnd),
            SESSION_TIMER => {
                window::kill_timer(hwnd, SESSION_TIMER);
                self.write_session();
            }
            FOLLOW_TIMER => self.poll_followed(hwnd),
            _ => return false,
        }
        true
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if let Some(result) = self.frame.handle(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        let handled = Some(LRESULT(0));
        match msg {
            WM_CREATE => {
                self.frame.attach(hwnd);
                self.tip = TabTip::new(hwnd);
                self.toolbar.tip = TabTip::new(hwnd);
                self.clip.tip = TabTip::new(hwnd);
                self.sync_strip(hwnd);
                self.start_counting_timer(hwnd);
                handled
            }
            WM_PAINT => {
                self.paint(hwnd);
                // Once the editor knows how many rows it shows.
                if let Some((number, column)) = self.asked_line.take() {
                    self.go_to_place(hwnd, number, column);
                }
                handled
            }
            // A "no" to the question leaves the window as it is.
            WM_CLOSE if self.may_close(hwnd) => None,
            WM_CLOSE => handled,
            WM_CLOSE_ANSWER => {
                self.on_close_answer(hwnd, wparam.0, lparam.0);
                handled
            }
            // Alt let go after a column was dragged would put the keyboard in
            // the system's menu, which there is no sign of. Alt+Space stays.
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == 0 => handled,
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_EXIT => {
                window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                handled
            }
            WM_MOUSEMOVE => {
                self.on_mouse_move(hwnd, lparam);
                self.relay_tip(hwnd, msg, wparam, lparam);
                self.relay_toolbar_tip(hwnd, msg, wparam, lparam);
                self.relay_panel_tip(hwnd, msg, wparam, lparam);
                handled
            }
            WM_MOUSELEAVE => {
                self.frame.mouse_leave(hwnd);
                self.leave_preview(hwnd);
                self.leave_status(hwnd);
                self.leave_toolbar(hwnd);
                self.hover_clipboard_panel(hwnd, -1, -1);
                handled
            }
            WM_LBUTTONDOWN => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                self.relay_toolbar_tip(hwnd, msg, wparam, lparam);
                self.relay_panel_tip(hwnd, msg, wparam, lparam);
                self.on_button_down(hwnd, lparam);
                handled
            }
            WM_LBUTTONUP => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                self.relay_toolbar_tip(hwnd, msg, wparam, lparam);
                self.relay_panel_tip(hwnd, msg, wparam, lparam);
                self.on_button_up(hwnd, lparam);
                handled
            }
            WM_MBUTTONUP => {
                self.on_middle_up(hwnd, lparam);
                handled
            }
            // So that the tabs' tooltip goes before their menu shows.
            WM_RBUTTONDOWN => {
                self.relay_tip(hwnd, msg, wparam, lparam);
                None
            }
            // On the text, the system turns it into WM_CONTEXTMENU.
            WM_RBUTTONUP => self.on_right_up(hwnd, lparam).then_some(LRESULT(0)),
            WM_MOUSEWHEEL => {
                self.on_wheel(hwnd, wparam, lparam);
                handled
            }
            WM_MOUSEHWHEEL => {
                self.on_tilt_wheel(hwnd, wparam, lparam);
                handled
            }
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
                self.frame.cancel_drag(hwnd);
                if !self.leave_clipboard_keys(hwnd) {
                    self.cancel_drag(hwnd);
                    if self.preview_focused() {
                        self.on_preview_key(hwnd, VK_ESCAPE.0, false, false);
                    } else {
                        self.close_find(hwnd);
                    }
                }
                handled
            }
            WM_KEYDOWN => {
                self.swallow_char = false;
                self.on_key(hwnd, wparam.0 as u16).then_some(LRESULT(0))
            }
            // Alt and a key: a command's, or else the system's (Alt+F4).
            WM_SYSKEYDOWN => {
                self.swallow_char = false;
                let key = wparam.0 as u16;
                let used = self.on_command_key(hwnd, key) || self.on_column_key(hwnd, key);
                used.then_some(LRESULT(0))
            }
            WM_SYSCHAR if self.swallow_char => handled,
            WM_KEYUP => {
                self.swallow_char = false;
                None
            }
            WM_CHAR => {
                self.on_char(hwnd, wparam.0 as u16);
                handled
            }
            WM_TIMER => self.on_timer(hwnd, wparam.0).then_some(LRESULT(0)),
            WM_SETCURSOR if u32::from(hit_code(lparam)) == HTCLIENT => self.on_set_cursor(hwnd),
            WM_CONTEXTMENU => {
                self.open_context_menu(hwnd, lparam);
                handled
            }
            WM_MENU_DONE => {
                self.on_menu_choice(hwnd, wparam.0 as u32);
                handled
            }
            WM_OPEN_PICKED => {
                self.on_open_picked(hwnd);
                handled
            }
            WM_SAVE_PICKED => {
                self.on_save_picked(hwnd, wparam.0);
                handled
            }
            WM_IMAGE_PICKED => {
                self.on_image_picked(hwnd);
                handled
            }
            WM_RELOAD_CONFIRMED => {
                self.reload_now(hwnd, wparam.0, lparam.0 as usize);
                handled
            }
            WM_SEARCH => {
                self.on_search(hwnd);
                handled
            }
            WM_FIND_ACTION => {
                self.on_find_action(hwnd, wparam.0);
                handled
            }
            WM_FIND_KEY => {
                let taken = self.on_find_key(hwnd, wparam.0 as u16, lparam.0 as usize);
                Some(LRESULT(isize::from(taken)))
            }
            WM_PALETTE_DONE => {
                self.on_palette_done(hwnd, wparam.0);
                handled
            }
            WM_TABLE_PICKED => {
                self.on_table_picked(hwnd, wparam.0, lparam.0 as usize);
                handled
            }
            WM_TABLE_CLOSE => {
                self.on_table_close(hwnd, wparam.0);
                handled
            }
            WM_ZOOM_SET => {
                self.zoom_to(hwnd, wparam.0 as u32);
                handled
            }
            WM_ZOOM_CLOSE => {
                self.on_zoom_close(hwnd, wparam.0);
                handled
            }
            WM_NOTIFY => self.on_tip_notify(lparam),
            WM_DROPFILES => {
                self.on_drop(hwnd, wparam.0);
                handled
            }
            // Back from another program, which may have changed the file.
            WM_ACTIVATE => {
                if wparam.0 & 0xFFFF != 0 {
                    self.check_disk(hwnd);
                    // Another program may have copied something.
                    self.import_system();
                    window::invalidate(hwnd, None);
                }
                None
            }
            WM_SETFOCUS => {
                self.focused = true;
                self.restart_blink(hwnd);
                window::invalidate(hwnd, None);
                None
            }
            WM_KILLFOCUS => {
                self.focused = false;
                window::kill_timer(hwnd, BLINK_TIMER);
                window::invalidate(hwnd, None);
                None
            }
            WM_CAPTURECHANGED => {
                self.on_capture_lost(hwnd, lparam);
                handled
            }
            WM_COPYDATA => self.on_copy_data(hwnd, lparam),
            WM_ASKED => {
                self.on_asked(hwnd);
                handled
            }
            // Windows is shutting down: nothing can be asked any more.
            WM_ENDSESSION if wparam.0 != 0 => {
                self.write_session();
                handled
            }
            WM_DESTROY => {
                window::quit(0);
                handled
            }
            _ => None,
        }
    }
}
