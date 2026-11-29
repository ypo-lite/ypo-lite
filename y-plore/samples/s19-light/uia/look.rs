//! A first look, in windows never shown: what each list says of itself.
//! `cargo test -p y-plore --bin s19-light uia -- --ignored --nocapture`

use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT, TranslateMessage,
};

use super::client::{self, Task};
use crate::{Mode, list_of, load, make_window, options};

/// Runs the client on its own thread while this one, the list's, answers.
pub fn ask(list: HWND, task: Task) -> String {
    let handle = list.0 as isize;
    let worker = std::thread::spawn(move || {
        // SAFETY: once, on this new thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        client::run(HWND(handle as _), task)
    });
    let mut message = MSG::default();
    while !worker.is_finished() {
        // SAFETY: this thread's own queue.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        // Wakes as soon as there is a message, so that calls do not wait.
        // SAFETY: no handles; the queue and a time.
        unsafe { MsgWaitForMultipleObjects(None, false, 5, QS_ALLINPUT) };
    }
    worker.join().unwrap()
}

/// Not a check: the client's process, as the measured run starts it in tests.
#[test]
#[ignore = "started by the check below, with its settings"]
fn the_client_process() {
    let get = |name: &str| std::env::var(name).ok();
    let (Some(list), Some(task), Some(report)) =
        (get("S20_LIST"), get("S20_TASK"), get("S20_REPORT"))
    else {
        return;
    };
    client::run_process(
        list.parse().unwrap(),
        Task::of_name(&task).unwrap(),
        std::path::Path::new(&report),
    )
    .unwrap();
}

/// The whole measured run with its client processes, in windows never shown.
/// `S20_RESULTS=<file>` keeps the lines.
#[test]
#[ignore = "makes real windows (never shown), starts processes, takes seconds"]
fn a_reader_run_ends_and_writes_its_lines() {
    let kept = std::env::var_os("S20_RESULTS").map(std::path::PathBuf::from);
    let out = kept.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("s20-check-{}.txt", std::process::id()))
    });
    let _ = std::fs::remove_file(&out);
    let arguments = ["--light", "--rows", "2000"].map(String::from);
    let listing = Rc::new(load(&options(arguments.into_iter()).unwrap()).unwrap());
    for mode in [Mode::Today, Mode::LightUia] {
        let class = format!("YpoLite.YPlore.S20.Run.{}", mode.name());
        let window = make_window(&class, mode, listing.clone(), true).unwrap();
        crate::uia::run::start(crate::uia::run::Asked {
            window,
            list: list_of(window).hwnd(),
            mode: mode.name(),
            data: "made-up".to_string(),
            rows: 2000,
            out: out.clone(),
        });
        y_core::window::run_message_loop().unwrap();
    }
    let written = std::fs::read_to_string(&out).unwrap();
    println!("{written}");
    if kept.is_none() {
        let _ = std::fs::remove_file(&out);
    }
    let count = |kind: &str| written.lines().filter(|l| l.starts_with(kind)).count();
    assert_eq!(count("uia|"), 10);
    assert!(!written.contains("failed"));
}

#[test]
#[ignore = "makes real windows (never shown)"]
fn what_each_list_says() {
    let arguments = ["--light", "--rows", "2000"].map(String::from);
    let listing = Rc::new(load(&options(arguments.into_iter()).unwrap()).unwrap());
    for mode in [Mode::Today, Mode::LightUia] {
        let class = format!("YpoLite.YPlore.S20.Check.{}", mode.name());
        let window = make_window(&class, mode, listing.clone(), true).unwrap();
        let list = list_of(window).hwnd();
        crate::select_second(list_of(window));
        println!("===== {} =====", mode.name());
        println!("{}", ask(list, Task::Read));
        println!("{}", ask(list, Task::Walk));
        // SAFETY: our own window.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
