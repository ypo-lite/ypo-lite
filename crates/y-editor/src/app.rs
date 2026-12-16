//! The window: the shared frame (title bar and tabs), the documents the tabs
//! stand for, the text of the active one, and a status bar.
//!
//! The window procedure is here; the rest is by job, one file of `app/` each.
//! A feature's window part is `<feature>_window`; what needs no window is in
//! the module of the feature at the root of the crate (`clipboard`, `session`,
//! `find`, …) or, for `host`, the public interface:
//!
//! - the documents: `content` (what a tab shows), `documents` (tabs, opening,
//!   saving), `dialogs` (open and save, drops), `watch` (reloading, a changed
//!   file), `access` (read-only, following a file), `closing` (unsaved
//!   changes), `tabs_window` (a tab's menu, pinning, reopening), `moving` (a
//!   tab to another window);
//! - what is asked for: `input` (keys and mouse), `commands_window` (running
//!   one), `menu` and `contextmenu` (the right-click menu), `palette_window`
//!   (the command palette), `messages` (what dialogs, cards and workers post
//!   back), `focus` (who has the keys, who holds the mouse);
//! - what is drawn or shown over the text: `paint`, `status` (the status bar),
//!   `toolbar` (the Markdown buttons), `tip` (the tabs' tooltip),
//!   `zoom_window`, `preview_window` (the preview pane);
//! - features: `find_window` (search, replace, go to line), `bookmarks_window`,
//!   `clipboard_window` (the internal one), `table_picker_window` (of
//!   Markdown), `recent_window` (files), `session_window` (the last one),
//!   `named_sessions` (sessions saved under a name);
//! - around the editor: `settings` (the settings file), `instance_window` (a
//!   second start), `host_window` (calling the application that adds to the
//!   editor), `host_input` (its share of the mouse).

use crate::host::Host;
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::WM_QUERYENDSESSION;
use windows::Win32::UI::WindowsAndMessaging::{
    HTCLIENT, SC_KEYMENU, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_CONTEXTMENU,
    WM_COPYDATA, WM_CREATE, WM_DESTROY, WM_DROPFILES, WM_ENDSESSION, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS,
    WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_TIMER,
};
use y_core::frame::Frame;
use y_core::frame::tip::TabTip;
use y_core::window::{self, WindowHandler};
use y_textedit::Area;

use crate::config::Config;
use crate::identity::{
    ANIM_TIMER, HOST_MESSAGES, HOST_TIMERS, SC_EXIT, SHARED_MESSAGES, WM_CHILD_KEY,
};
use crate::preview::split::{Mode, Viewing};
use crate::startup::location;
use closing::shutdown_allowed;
use content::Document;
use content::text_at_mut;
use focus::{Focus, Grab};
use preview_window::previewable;
use timers::{
    BLINK_TIMER, FOLLOW_MS, FOLLOW_TIMER, IDLE_TIMER, INDEX_MS, INDEX_TIMER, MOVE_MS, MOVE_TIMER,
    PREVIEW_MS, PREVIEW_TIMER, RELEASE_MS, RELEASE_TIMER, SAVE_MS, SAVE_TIMER, SESSION_DONE_TIMER,
    SESSION_MAX_TIMER, SESSION_TIMER,
};

mod access;
mod adopt;
mod away;
#[cfg_attr(not(feature = "bookmarks"), path = "app/bookmarks_window/off.rs")]
mod bookmarks_window;
mod clipboard_window;
mod closing;
mod commands_window;
mod content;
pub(crate) mod contextmenu;
mod dialogs;
mod documents;
mod find_window;
mod fixed_tab;
mod focus;
mod host_input;
mod host_window;
mod input;
mod instance_window;
mod menu;
mod messages;
mod moving;
mod named_sessions;
mod paint;
mod palette_window;
mod preview_window;
mod recent_window;
mod session_window;
mod settings;
mod status;
mod table_picker_window;
mod tabs_window;
mod timers;
mod tip;
mod toolbar;
mod watch;
mod zoom_window;

/// The status bar's height, in device-independent pixels.
const STATUS_H: f32 = 24.0;

/// A small window of our own over the text: it closes if the area it was put
/// over changes.
#[derive(Clone, Copy)]
struct Popup {
    window: HWND,
    over: Area,
}

pub(crate) struct App {
    frame: Frame,
    documents: Vec<Document>,
    active: usize,
    tabs: tabs_window::State,
    /// The id the next document is given,
    next_id: usize,
    /// and the number of the next new one ("Untitled 2").
    next_number: usize,
    config: Config,
    host: host_input::Hosting,
    /// The tab of the host's whose child windows are shown.
    shown_tab: Option<host_window::ShownTab>,
    preview_pane: preview_window::PreviewPane,
    bar: status::Bar,
    /// The Markdown toolbar.
    toolbar: toolbar::Row,
    /// The tabs' tooltip, once the window exists.
    tip: Option<TabTip>,
    zoom: zoom_window::Zoom,
    /// A new table's grid, while it is open.
    table: Option<Popup>,
    find: find_window::Finding,
    cards: palette_window::Cards,
    clipboard: clipboard_window::Clipboard,
    sessions: session_window::Sessions,
    /// A stretch to select in a document at its next paint.
    selecting: Option<(usize, (u64, u64))>,
    /// The id of the document last painted.
    painted: usize,
    asked: instance_window::Asked,
    quit: closing::Quit,
    /// A tab given to a window that is starting.
    moving: Option<moving::Pending>,
    /// What a file dialog chose, until its message is handled.
    picked: Rc<RefCell<Vec<PathBuf>>>,
    /// What the last command has to say, until the next key.
    notice: Option<String>,
    caret: input::Caret,
    focus: Focus,
    /// What the held left button drags.
    grab: Option<Grab>,
    /// The key just pressed ran a command: the character it types is not
    /// text.
    swallow_char: bool,
}

/// The hit-test code in a `WM_SETCURSOR`'s `lparam` (its low word).
fn hit_code(lparam: LPARAM) -> u16 {
    lparam.0 as u16
}

impl App {
    pub(crate) fn new(first: bool, argument: Option<OsString>, host: Box<dyn Host>) -> Self {
        let mut app = Self {
            frame: Frame::new(),
            documents: Vec::new(),
            active: 0,
            tabs: tabs_window::State::default(),
            next_id: 0,
            next_number: 1,
            config: Config::default(),
            host: host_input::Hosting::new(host),
            shown_tab: None,
            preview_pane: Default::default(),
            bar: status::Bar::default(),
            toolbar: toolbar::Row::default(),
            tip: None,
            zoom: Default::default(),
            table: None,
            find: find_window::Finding::default(),
            cards: palette_window::Cards::default(),
            clipboard: clipboard_window::Clipboard::default(),
            sessions: session_window::Sessions::new(first),
            selecting: None,
            painted: 0,
            asked: Default::default(),
            quit: Default::default(),
            moving: None,
            picked: Rc::default(),
            notice: None,
            caret: Default::default(),
            focus: Focus::Document,
            grab: None,
            swallow_char: false,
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
            app.asked.line = place;
        }
        if app.documents.is_empty() {
            app.add_document();
        }
        app
    }

    /// Changes how the active document is looked at. Only Markdown has a
    /// preview.
    fn toggle_view(&mut self, hwnd: HWND, toggle: fn(&mut Viewing)) {
        let Some(text) = text_at_mut(&mut self.documents, self.active) else {
            return;
        };
        if !previewable(text.view.view()) {
            self.notice = Some("The preview is for Markdown documents".to_string());
            window::invalidate(hwnd, None);
            return;
        }
        toggle(&mut text.viewing);
        self.preview_pane.clicked_last = false;
        self.close_picture(hwnd);
        self.close_hidden_find(hwnd);
        self.session_changed(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The search's card is the editor's: it goes when no editor is shown (the
    /// preview alone, or a tab of the host's).
    fn close_hidden_find(&mut self, hwnd: HWND) {
        if self.mode() == Mode::Preview || self.on_host_tab() {
            self.close_find(hwnd);
        }
    }

    /// Something changed in the active document: repaint, and show whether
    /// its tab says it was changed.
    fn changed(&mut self, hwnd: HWND) {
        self.keep_edited_preview(hwnd);
        if let Some(why) = self.editor().and_then(|e| e.view_mut().take_refused()) {
            self.notice = Some(why.to_string());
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
                if let Some(text) = text_at_mut(&mut self.documents, self.active)
                    && self
                        .preview_pane
                        .preview
                        .refresh(&mut text.page, &mut text.view)
                {
                    window::invalidate(hwnd, None);
                }
            }
            BLINK_TIMER => {
                self.caret.on = !self.caret.on;
                self.invalidate_caret(hwnd);
            }
            IDLE_TIMER => {
                window::kill_timer(hwnd, IDLE_TIMER);
                self.preview_pane.preview.idle();
            }
            SAVE_TIMER => self.poll_saves(hwnd),
            RELEASE_TIMER => self.release_find(hwnd),
            SESSION_TIMER | SESSION_MAX_TIMER => self.write_session_later(hwnd),
            SESSION_DONE_TIMER => self.check_written(hwnd),
            FOLLOW_TIMER => self.poll_followed(hwnd),
            MOVE_TIMER => self.check_moving(hwnd),
            id if HOST_TIMERS.contains(&id) => self.with_host(hwnd, |host, cx| host.timer(cx, id)),
            _ => return false,
        }
        true
    }
}

impl App {
    /// The window is there: the frame and the tooltips are put in it.
    fn on_created(&mut self, hwnd: HWND) {
        self.frame.attach(hwnd);
        self.tip = TabTip::new(hwnd);
        self.toolbar.tip = TabTip::new(hwnd);
        self.clipboard.tip = TabTip::new(hwnd);
        self.sync_strip(hwnd);
        self.start_counting_timer(hwnd);
        let sections = self.config.host.clone();
        self.with_host(hwnd, |host, cx| {
            host.settings(cx, &sections);
            host.created(cx);
        });
    }
}

impl WindowHandler for App {
    #[allow(clippy::too_many_lines)] // flat dispatch: a short arm per message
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
                self.on_created(hwnd);
                handled
            }
            WM_PAINT => {
                self.sync_host_tab(hwnd);
                self.paint(hwnd);
                // Once the editor knows how many rows it shows.
                if let Some((number, column)) = self.asked.line.take() {
                    self.go_to_place(hwnd, number, column);
                }
                handled
            }
            // A "no" to the question leaves the window as it is.
            WM_CLOSE if self.may_close(hwnd) => None,
            WM_CLOSE => handled,
            // Alt let go after a column was dragged would put the keyboard in
            // the system's menu, which there is no sign of. Alt+Space stays.
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == 0 => handled,
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_EXIT => {
                window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                handled
            }
            WM_MOUSEMOVE => {
                self.on_mouse_move(hwnd, lparam);
                self.relay_tips(hwnd, msg, wparam, lparam);
                handled
            }
            WM_MOUSELEAVE => {
                self.frame.mouse_leave(hwnd);
                self.leave_preview(hwnd);
                self.leave_status(hwnd);
                self.leave_toolbar(hwnd);
                self.hover_clipboard_panel(hwnd, -1, -1);
                self.leave_host(hwnd);
                handled
            }
            WM_LBUTTONDOWN => {
                self.relay_tips(hwnd, msg, wparam, lparam);
                self.on_button_down(hwnd, lparam);
                handled
            }
            WM_LBUTTONUP => {
                self.relay_tips(hwnd, msg, wparam, lparam);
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
                self.on_escape(hwnd);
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
                if !self.child_menu(hwnd, wparam, lparam) {
                    self.open_context_menu(hwnd, lparam);
                }
                handled
            }
            WM_NOTIFY => self
                .on_tip_notify(lparam)
                .or_else(|| self.notify_host_tabs(hwnd, lparam)),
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
                self.caret.focused = true;
                self.restart_blink(hwnd);
                window::invalidate(hwnd, None);
                self.focus_host_tab(hwnd);
                None
            }
            WM_KILLFOCUS => {
                self.caret.focused = false;
                window::kill_timer(hwnd, BLINK_TIMER);
                window::invalidate(hwnd, None);
                None
            }
            WM_CAPTURECHANGED => {
                self.on_capture_lost(hwnd, lparam);
                handled
            }
            WM_COPYDATA => self.on_copy_data(hwnd, lparam),
            // The settings app has saved.
            m if m == crate::startup::ipc::reload_message() => {
                self.reload_config(hwnd);
                handled
            }
            WM_CHILD_KEY => Some(LRESULT(isize::from(
                self.on_child_key(hwnd, wparam.0 as u16),
            ))),
            m if HOST_MESSAGES.contains(&m) || SHARED_MESSAGES.contains(&m) => {
                self.with_host(hwnd, |host, cx| host.message(cx, m, wparam.0, lparam.0));
                handled
            }
            // Windows asks before shutting down: unsaved text that no backup
            // holds refuses it, and Windows shows why.
            WM_QUERYENDSESSION => Some(LRESULT(isize::from(self.may_end_session(hwnd)))),
            WM_ENDSESSION if wparam.0 == 0 => {
                shutdown_allowed(hwnd);
                handled
            }
            // Windows is shutting down: nothing can be asked any more.
            WM_ENDSESSION if wparam.0 != 0 => {
                self.write_session();
                self.close_host();
                handled
            }
            WM_DESTROY => {
                self.close_host();
                window::quit(0);
                handled
            }
            _ => self.on_own_message(hwnd, msg, wparam, lparam),
        }
    }
}
