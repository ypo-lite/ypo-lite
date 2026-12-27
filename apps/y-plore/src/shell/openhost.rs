//! Several files of Windows' own programs opened as Explorer does
//! ([`shellmenu::open_together`]), in a **helper process**: this same
//! executable started with [`ARG`], the paths on its standard input
//! ([`pathlist`]). As for the shell menu (`menuhost.rs`), the
//! shell's extensions stay out of the explorer, and it does not wait.

use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};
use y_explorer::threads;

use crate::shell::{pathlist, shellmenu};

/// The argument that makes this executable the helper.
pub const ARG: &str = "--open";

/// How long the helper stays once the command is invoked: some hand-overs
/// finish after the call.
const LINGER: Duration = Duration::from_secs(5);

/// Opens `paths` (all of one folder) in a helper. `failed` is called, on
/// another thread, with what went wrong if the helper could not open them.
///
/// # Errors
///
/// The helper could not be started or told what to open.
pub fn open_apart(
    paths: &[String],
    failed: impl FnOnce(String) + Send + 'static,
) -> std::io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(std::env::current_exe()?)
        .arg(ARG)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    // SAFETY: lets what the helper starts come to the front.
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    if let Some(mut input) = child.stdin.take() {
        // Dropped at the end of the block: the helper reads to the end.
        input.write_all(pathlist::encode(paths).as_bytes())?;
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

/// The helper: reads the paths, opens them, and returns the exit code.
pub fn run() -> i32 {
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("{error}");
        return 1;
    }
    let paths = pathlist::decode(&input);
    // SAFETY: once, on this thread; balanced below.
    if let Err(error) = unsafe { OleInitialize(None) } {
        eprintln!("{}", error.message());
        return 1;
    }
    let code = match shellmenu::open_together(HWND::default(), &paths) {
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

/// Runs the message loop for `time`.
fn pump(time: Duration) {
    let until = Instant::now() + time;
    let mut message = MSG::default();
    while Instant::now() < until {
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
