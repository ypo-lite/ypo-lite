//! The shell's own context menu, "More options…", kept out of the explorer's
//! process (spike S5, decided in S10).
//!
//! Shell extensions load into whoever builds the menu: a crashing or slow
//! extension would take the explorer's window with it, and every extension
//! DLL would stay in its memory. So the menu is built in a **helper process**,
//! this same executable started with `--host` ([`run_host`]), which shows the
//! menu, runs the chosen command and exits when the command's windows are
//! gone.
//!
//! The explorer side is [`show_menu`]: it tracks our own internal menu
//! (`popmenu`) and starts the helper when "More options…" is highlighted, so
//! that by the time it is clicked the shell menu is usually built (about
//! 0.5 to 1 s of work, hidden behind the user's reading of the menu).
//!
//! `show_menu` is modal: start it through `y_core::window::defer`.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Ole::{OleFlushClipboard, OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DispatchMessageW, IsWindow, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, PostQuitMessage, TranslateMessage, WM_QUIT, WM_TIMER, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::Result;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_explorer::threads;

use crate::controls::popmenu::{self, Close, Controller, Item};
use crate::shell::pathlist;
use crate::shell::shellmenu::{self, Prepared};

use crate::msgs::{WM_HELPER_PREPARE, WM_HELPER_READY, WM_HELPER_SHOW};

/// The id of the internal menu's "More options…" entry: choosing it, or
/// highlighting it, concerns the helper.
pub const ID_MORE: u32 = 100;

const TIMER_LINGER: usize = 2;

/// What the helper needs to build the shell menu.
pub struct SpawnArgs {
    /// The explorer's window, told when the menu is ready.
    pub parent: isize,
    pub at: POINT,
    /// Shift was held: the extended verbs too.
    pub extended: bool,
    pub dir: String,
    /// The selected items; none means the folder's own background menu.
    pub paths: Vec<String>,
}

/// How a menu ended, for the window that asked for it.
#[derive(Debug, PartialEq, Eq)]
pub enum MenuResult {
    /// An entry of the internal menu was chosen (never [`ID_MORE`]).
    Chose(u32),
    /// The shell menu took over, or the menu was dismissed.
    Done,
    /// What went wrong, in words for the status line.
    Failed(String),
}

// ---- the explorer's side -------------------------------------------------

/// The helper process of one menu session: started, ready, shown or killed.
struct Session {
    args: SpawnArgs,
    child: Option<Child>,
    helper_hwnd: isize,
}

impl Session {
    fn new(args: SpawnArgs) -> Self {
        Self {
            args,
            child: None,
            helper_hwnd: 0,
        }
    }

    fn start(&mut self) {
        if self.child.is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut command = Command::new(exe);
        command
            .arg("--host")
            .arg(self.args.parent.to_string())
            .arg(self.args.at.x.to_string())
            .arg(self.args.at.y.to_string())
            .arg(u8::from(self.args.extended).to_string())
            .arg(&self.args.dir)
            .stdin(Stdio::piped());
        if let Ok(mut child) = command.spawn() {
            if let Some(mut input) = child.stdin.take() {
                let paths = pathlist::encode(&self.args.paths);
                // On its own thread: the menu does not wait for the helper to
                // read. Dropping `input` ends what it reads.
                let told = threads::spawn("menu-paths", move || {
                    // It fails only if the helper is gone.
                    let _ = input.write_all(paths.as_bytes());
                });
                if !told {
                    // It would take the selection for none, and show the
                    // folder's menu.
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
            }
            // SAFETY: lets the helper take the foreground for its menu.
            let _ = unsafe { AllowSetForegroundWindow(child.id()) };
            self.child = Some(child);
        }
    }

    /// `true` if `msg` was the helper's ready message.
    fn on_message(&mut self, msg: &MSG) -> bool {
        if msg.message != WM_HELPER_READY {
            return false;
        }
        self.helper_hwnd = msg.lParam.0;
        true
    }

    /// Pumps messages until the helper is ready (or `timeout`).
    fn wait_ready(&mut self, timeout: Duration) {
        let end = Instant::now() + timeout;
        while self.helper_hwnd == 0 && Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: the thread's own message loop.
            unsafe {
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        // For the outer loop: dispatching it would drop it.
                        PostQuitMessage(msg.wParam.0 as i32);
                        return;
                    }
                    if !self.on_message(&msg) {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }

    /// Tells a ready helper to show its menu; `false` if it never got ready.
    fn show(&mut self, at: POINT) -> bool {
        if self.helper_hwnd == 0 {
            return false;
        }
        // The right given when the helper started was cancelled by the user's
        // own click: give it again now, or the helper's menu gets no focus (and
        // so does not close on a click elsewhere).
        if let Some(child) = &self.child {
            // SAFETY: lets the helper take the foreground for its menu.
            let _ = unsafe { AllowSetForegroundWindow(child.id()) };
        }
        // SAFETY: a plain post to the helper's window.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(self.helper_hwnd as _)),
                WM_HELPER_SHOW,
                WPARAM(at.x as isize as usize),
                LPARAM(at.y as isize),
            )
        };
        posted.is_ok()
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The internal menu's [`Controller`]: starts the helper when "More
/// options…" is highlighted (mouse or keys), and listens for its ready
/// message.
struct Watching<'a> {
    session: &'a mut Session,
}

impl Controller for Watching<'_> {
    fn hover(&mut self, id: Option<u32>) {
        if id == Some(ID_MORE) {
            self.session.start();
        }
    }

    fn message(&mut self, msg: &MSG) -> bool {
        self.session.on_message(msg)
    }
}

/// Shows the internal menu `items` at `at` and returns how it ended. With
/// `args.extended` (Shift held) the internal menu is skipped and the shell
/// menu comes straight up. Modal: use it through `window::defer`.
pub fn show_menu(owner: HWND, items: &[Item], dark: bool, args: SpawnArgs) -> MenuResult {
    let at = args.at;
    let shell_only = args.extended;
    let mut session = Session::new(args);

    if shell_only {
        session.start();
        session.wait_ready(Duration::from_secs(5));
        if session.show(at) {
            return MenuResult::Done; // the helper owns itself now
        }
        session.kill();
        return MenuResult::Failed("The shell menu could not be prepared".into());
    }

    let mut watching = Watching {
        session: &mut session,
    };
    let outcome = match popmenu::track(owner, items, at, dark, &mut watching) {
        Ok(outcome) => outcome,
        Err(error) => {
            session.kill();
            return MenuResult::Failed(format!("The menu failed: {}", error.message()));
        }
    };
    match outcome.close {
        Close::Chose(ID_MORE) => {
            session.start(); // a no-op when it was started on hover
            session.wait_ready(Duration::from_secs(5));
            // The shell menu takes the internal menu's place, as in Explorer.
            if session.show(outcome.origin) {
                MenuResult::Done
            } else {
                session.kill();
                MenuResult::Failed("The shell menu could not be prepared".into())
            }
        }
        Close::Chose(id) => {
            session.kill();
            MenuResult::Chose(id)
        }
        Close::Dismissed(_) => {
            session.kill();
            MenuResult::Done
        }
    }
}

// ---- the helper itself ---------------------------------------------------

/// The helper's window: builds the shell menu as soon as it exists, tells the
/// explorer, then waits to be told where to show it (or to be killed).
struct Host {
    args: SpawnArgs,
    prepared: Option<Prepared>,
    /// When a command was chosen: from then on the helper only waits for it
    /// to finish.
    invoked_at: Option<Instant>,
}

/// Whether this process has a visible window on any thread: a dialog the
/// chosen command opened (Properties, a progress window...).
fn has_visible_windows() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;
    static FOUND: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn visit(hwnd: HWND, _: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: plain queries on a window handle EnumWindows gave us.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd).as_bool() {
                FOUND.store(true, Ordering::Relaxed);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    FOUND.store(false, Ordering::Relaxed);
    // SAFETY: the callback above only touches its static.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(0)) };
    FOUND.load(Ordering::Relaxed)
}

impl WindowHandler for Host {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if let Some(result) = shellmenu::forward(msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_HELPER_PREPARE => {
                match shellmenu::prepare(hwnd, &self.args.dir, &self.args.paths, self.args.extended)
                {
                    Ok(prepared) => {
                        self.prepared = Some(prepared);
                        y_core::window::post(
                            HWND(self.args.parent as _),
                            WM_HELPER_READY,
                            WPARAM(0),
                            LPARAM(hwnd.0 as isize),
                        );
                    }
                    Err(_) => window::quit(1),
                }
                Some(LRESULT(0))
            }
            WM_HELPER_SHOW => {
                if let Some(prepared) = self.prepared.take() {
                    let at = POINT {
                        x: wparam.0 as isize as i32,
                        y: lparam.0 as i32,
                    };
                    y_core::window::set_foreground(hwnd);
                    if let Ok(shown) = prepared.track(hwnd, at)
                        && shown.chosen.is_some()
                    {
                        // Most verbs finish on shell threads (Properties
                        // opens its dialog from one): stay until their
                        // windows are gone.
                        self.invoked_at = Some(Instant::now());
                        y_core::window::set_timer(hwnd, TIMER_LINGER, 500);
                        return Some(LRESULT(0));
                    }
                }
                window::quit(0);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TIMER_LINGER => {
                // Done once the command had time to start and shows no window.
                let waited = self.invoked_at.map_or(Duration::ZERO, |t| t.elapsed());
                if waited >= Duration::from_millis(1500) && !has_visible_windows() {
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            WM_TIMER => {
                // The explorer is gone: nobody will ask for the menu (unless a
                // command is already running).
                // SAFETY: a plain query.
                if self.invoked_at.is_none()
                    && !unsafe { IsWindow(Some(HWND(self.args.parent as _))) }.as_bool()
                {
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The helper process: `--host <parent hwnd> <x> <y> <extended> <folder>`, the
/// arguments after `--host`, and the selected paths on its standard input
/// ([`pathlist`]).
pub fn run_host(args: &[String]) -> Result<()> {
    let [parent, x, y, extended, dir] = args else {
        return Ok(());
    };
    let mut input = String::new();
    // A part of the selection must not pass for the whole of it.
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return Ok(());
    }
    // SAFETY: once, on this thread, before any window.
    unsafe { OleInitialize(None)? };
    let spec = WindowSpec::new("YpoLite.YPlore.MenuHost", "Y-Plore menu helper")
        .with_style(WS_POPUP, WS_EX_TOOLWINDOW)
        .with_bounds((0, 0), (0, 0));
    let host = Host {
        args: SpawnArgs {
            parent: parent.parse().unwrap_or(0),
            at: POINT {
                x: x.parse().unwrap_or(0),
                y: y.parse().unwrap_or(0),
            },
            extended: extended == "1",
            dir: dir.clone(),
            paths: pathlist::decode(&input),
        },
        prepared: None,
        invoked_at: None,
    };
    let hwnd = window::create(&spec, Box::new(host))?;
    y_core::window::set_timer(hwnd, 1, 1000);
    y_core::window::post(hwnd, WM_HELPER_PREPARE, WPARAM(0), LPARAM(0));
    let result = window::run_message_loop();
    // A Cut or Copy from the shell menu put a lazy data object on the clipboard
    // that only this process can serve: hand the data over before exiting.
    // SAFETY: balances OleInitialize.
    unsafe {
        let _ = OleFlushClipboard();
        OleUninitialize();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quit_met_while_waiting_is_still_there_after() {
        let mut session = Session::new(SpawnArgs {
            parent: 0,
            at: POINT::default(),
            extended: false,
            dir: String::new(),
            paths: Vec::new(),
        });
        let mut msg = MSG::default();
        // SAFETY: this test thread's own queue.
        let left = unsafe {
            PostQuitMessage(7);
            session.wait_ready(Duration::from_secs(5));
            PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool()
        };
        assert!(left && msg.message == WM_QUIT && msg.wParam.0 == 7);
    }
}
