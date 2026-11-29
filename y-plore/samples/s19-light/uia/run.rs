//! `--reader --out <file>`: what a screen reader costs a list. The client is
//! **a process of its own**; this one notes its own memory:
//!
//! | Stage | When |
//! | --- | --- |
//! | `alone` | Before any client |
//! | `read` | A client has read the first rows and listened, and is still there |
//! | `walking` | The most seen while a client goes through every row |
//! | `walked` | It has gone through them, and is still there |
//! | `gone` | A few seconds after the last client ended |
//!
//! Lines go to the file: `uia|mode|data|rows|stage|private WS|private bytes`,
//! and `said|mode|data|rows|task|<what the client said>`.

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, KillTimer, SetTimer};
use y_core::window;
use y_plore::metrics;

use super::client::Task;

pub const TIMER: usize = 3;
const TICK_MS: u32 = 100;
/// Before the first figure, and after the last client.
const SETTLE: Duration = Duration::from_secs(3);
/// A client that says nothing for this long is ended.
const PATIENCE: Duration = Duration::from_secs(240);

enum Step {
    /// Nothing runs yet: until then.
    Settle(Instant),
    /// A client works; its report is not there yet.
    Working(Task, Child, Instant),
    /// It has reported, and is about to end.
    Leaving(Task, Child),
    /// The last one ended: until then.
    After(Instant),
}

struct Run {
    window: HWND,
    list: HWND,
    out: PathBuf,
    key: String,
    step: Step,
    /// The most private working set seen while walking, and the private
    /// bytes then.
    most: (usize, usize),
    lines: Vec<String>,
}

thread_local! {
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
}

pub struct Asked {
    pub window: HWND,
    pub list: HWND,
    pub mode: &'static str,
    pub data: String,
    pub rows: usize,
    pub out: PathBuf,
}

pub fn start(asked: Asked) {
    RUN.set(Some(Run {
        window: asked.window,
        list: asked.list,
        out: asked.out,
        key: format!("{}|{}|{}", asked.mode, asked.data, asked.rows),
        step: Step::Settle(Instant::now() + SETTLE),
        most: (0, 0),
        lines: Vec::new(),
    }));
    // SAFETY: our own window.
    unsafe { SetTimer(Some(asked.window), TIMER, TICK_MS, None) };
}

/// This program again, as the client.
#[cfg(not(test))]
fn client_command(list: HWND, task: Task, report: &Path) -> std::io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("--client")
        .arg((list.0 as isize).to_string())
        .arg(task.name())
        .arg(report);
    Ok(command)
}

/// In the checks this program is the test one: it is asked for the test that
/// is the client.
#[cfg(test)]
fn client_command(list: HWND, task: Task, report: &Path) -> std::io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["uia::look::the_client_process", "--exact", "--ignored"])
        .env("S20_LIST", (list.0 as isize).to_string())
        .env("S20_TASK", task.name())
        .env("S20_REPORT", report)
        .stdout(std::process::Stdio::null());
    Ok(command)
}

impl Run {
    fn note(&mut self, stage: &str, private_ws: usize, private_bytes: usize) {
        self.lines.push(format!(
            "uia|{}|{stage}|{private_ws}|{private_bytes}",
            self.key
        ));
    }

    fn note_now(&mut self, stage: &str) {
        let m = metrics::memory();
        self.note(stage, m.private_working_set, m.private_bytes);
    }

    fn said(&mut self, task: Task, line: &str) {
        self.lines
            .push(format!("said|{}|{}|{line}", self.key, task.name()));
    }

    fn report_of(&self, task: Task) -> PathBuf {
        self.out.with_extension(format!("{}.report", task.name()))
    }

    /// Starts the client for `task`, or says why not.
    fn client(&mut self, task: Task) -> Step {
        let report = self.report_of(task);
        let _ = std::fs::remove_file(&report);
        match client_command(self.list, task, &report).and_then(|mut c| c.spawn()) {
            Ok(child) => Step::Working(task, child, Instant::now()),
            Err(error) => {
                self.said(task, &format!("failed: {error}"));
                Step::After(Instant::now())
            }
        }
    }

    fn working(&mut self, task: Task, mut child: Child, since: Instant) -> Step {
        if task == Task::Walk {
            let m = metrics::memory();
            if m.private_working_set > self.most.0 {
                self.most = (m.private_working_set, m.private_bytes);
            }
        }
        let report = self.report_of(task);
        let ended = !matches!(child.try_wait(), Ok(None));
        if let Ok(said) = std::fs::read_to_string(&report) {
            if task == Task::Walk {
                self.note("walking", self.most.0, self.most.1);
                self.note_now("walked");
            } else {
                self.note_now("read");
            }
            for line in said.lines() {
                self.said(task, line);
            }
            let _ = std::fs::remove_file(&report);
        } else if ended || since.elapsed() > PATIENCE {
            let _ = child.kill();
            self.said(task, "failed: no report from the client");
        } else {
            return Step::Working(task, child, since);
        }
        Step::Leaving(task, child)
    }

    /// One tick; false when all is done.
    fn tick(&mut self) -> bool {
        let step = std::mem::replace(&mut self.step, Step::After(Instant::now()));
        self.step = match step {
            Step::Settle(until) if Instant::now() < until => Step::Settle(until),
            Step::Settle(_) => {
                self.note_now("alone");
                self.client(Task::Read)
            }
            Step::Working(task, child, since) => self.working(task, child, since),
            Step::Leaving(task, mut child) => match child.try_wait() {
                Ok(None) => Step::Leaving(task, child),
                _ if task == Task::Read => self.client(Task::Walk),
                _ => Step::After(Instant::now() + SETTLE),
            },
            Step::After(until) if Instant::now() < until => Step::After(until),
            Step::After(_) => {
                self.note_now("gone");
                return false;
            }
        };
        true
    }

    fn write(&self) -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.out)?;
        for line in &self.lines {
            writeln!(file, "{line}")?;
        }
        Ok(())
    }
}

pub fn on_timer(window: HWND) {
    // Taken out for the tick: nothing stays borrowed if a message comes in.
    let Some(mut run) = RUN.take() else { return };
    if run.tick() {
        RUN.set(Some(run));
        return;
    }
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(window), TIMER) };
    window::defer(move || {
        let failed = run.write().is_err();
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(run.window) };
        if failed {
            std::process::exit(1);
        }
    });
}
