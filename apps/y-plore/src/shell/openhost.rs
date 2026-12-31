//! Files opened in a **helper process**: this same executable started with
//! [`ARG`] (with `CreateProcess`), what to launch on its standard input. The
//! shell's launch machinery and extensions load in the helper and leave with
//! it, not in the resident explorer, which does not wait either.

use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, DispatchMessageW, EnumWindows, GetWindowThreadProcessId,
    IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};
use y_explorer::threads;
use windows::core::BOOL;
use y_core::shell::{Execute, Usage};

use crate::shell::{pathlist, shellmenu};

/// The argument that makes this executable the helper.
pub const ARG: &str = "--open";

/// How long the helper stays once the launch is made: some hand-overs finish
/// after the call. It stays longer while it shows a window.
const LINGER: Duration = Duration::from_secs(5);

const FILE: &str = "file";
const CHOOSE: &str = "choose";
const PROGRAM: &str = "program";

/// What a helper is asked to launch.
pub enum Launch<'a> {
    /// Several files of one folder, opened as Explorer does
    /// ([`shellmenu::open_together`]).
    Together(&'a [String]),
    /// One file, with what Windows has for it.
    File(&'a str),
    /// Windows' chooser for one file.
    Choose(&'a str),
    /// A program, started once per command line of `starts`, up to the first
    /// that fails.
    Program {
        target: &'a str,
        starts: &'a [String],
    },
}

impl Launch<'_> {
    /// The argument after [`ARG`] that says which launch this is.
    fn kind(&self) -> Option<&'static str> {
        match self {
            Self::Together(_) => None,
            Self::File(_) => Some(FILE),
            Self::Choose(_) => Some(CHOOSE),
            Self::Program { .. } => Some(PROGRAM),
        }
    }

    /// The helper's standard input.
    fn input(&self) -> String {
        match self {
            Self::Together(paths) => pathlist::encode(paths),
            Self::File(path) | Self::Choose(path) => (*path).to_string(),
            // Neither a path nor its quoted name holds a line break.
            Self::Program { target, starts } => format!("{target}\n{}", starts.join("\n")),
        }
    }
}

/// Makes `launch` in a helper. `failed` is called, on another thread, with what
/// went wrong if the helper could not.
///
/// # Errors
///
/// The helper could not be started or told what to launch.
pub fn launch_apart(
    launch: &Launch<'_>,
    failed: impl FnOnce(String) + Send + 'static,
) -> std::io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(std::env::current_exe()?)
        .arg(ARG)
        .args(launch.kind())
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    // SAFETY: lets the helper, and through it what it starts, come to the front.
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    if let Some(mut input) = child.stdin.take() {
        // Dropped at the end of the block: the helper reads to the end.
        input.write_all(launch.input().as_bytes())?;
    }
    // Without it the files still open; only a failure goes unsaid (logged).
    threads::spawn("open-wait", move || match child.wait_with_output() {
        Ok(output) if !output.status.success() => {
            failed(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        _ => {}
    });
    Ok(())
}

/// The helper: reads what to launch, launches it, and returns the exit code.
/// `args` are those after [`ARG`].
pub fn run(args: &[String]) -> i32 {
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("{error}");
        return 1;
    }
    // SAFETY: once, on this thread; balanced below.
    if let Err(error) = unsafe { OleInitialize(None) } {
        eprintln!("{}", error.message());
        return 1;
    }
    // SAFETY: passes on to what is started the right the explorer gave us.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let code = match make(args.first().map(String::as_str), &input) {
        Ok(()) => {
            pump(LINGER);
            0
        }
        Err(error) => {
            eprintln!("{}", error.message());
            1
        }
    };
    // SAFETY: balances OleInitialize.
    unsafe { OleUninitialize() };
    code
}

/// Makes the launch of `kind` that `input` describes.
fn make(kind: Option<&str>, input: &str) -> windows::core::Result<()> {
    match kind {
        None => shellmenu::open_together(HWND::default(), &pathlist::decode(input))?,
        Some(FILE) => y_core::shell::open(Path::new(input)),
        Some(CHOOSE) => y_core::shell::choose_program(Path::new(input)),
        Some(PROGRAM) => {
            let mut lines = input.split('\n');
            let target = lines.next().unwrap_or_default();
            for arguments in lines {
                let request = Execute {
                    target,
                    arguments: Some(arguments),
                    directory: None,
                    elevate: false,
                    usage: Usage::Logged,
                };
                y_core::shell::execute(HWND::default(), &request)?;
            }
        }
        // Only `launch_apart` starts a helper.
        Some(_) => return Err(windows::Win32::Foundation::E_INVALIDARG.into()),
    }
    Ok(())
}

/// Runs the message loop for `time`, then while the helper shows a window (the
/// chooser, an error of the shell's).
fn pump(time: Duration) {
    let until = Instant::now() + time;
    let mut message = MSG::default();
    while Instant::now() < until || shows_a_window() {
        // SAFETY: a valid MSG, this thread's messages.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether a window of this process, on any thread, is on screen.
fn shows_a_window() -> bool {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: plain queries; `found` is the flag of the caller below, which
        // outlives the enumeration.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() && IsWindowVisible(window).as_bool() {
                *(found.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut found = false;
    // SAFETY: the callback only writes `found`. An error is its early stop.
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found
}
