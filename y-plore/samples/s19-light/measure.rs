//! `--measure`: the same steps for every mode, so that nothing is scrolled by
//! hand. Each step waits, notes the memory, then does the next thing:
//!
//! 1. the first paint;
//! 2. page by page to the end, each page painted before the next (timed);
//! 3. everything selected;
//! 4. the working set trimmed (`F9`);
//! 5. the whole window painted again: what it holds once at work again.
//!
//! One line per figure is added to the file of `--out`, fields split by `|`.
//! The window is then closed.

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, UpdateWindow,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetScrollInfo, KillTimer, SB_PAGEDOWN, SB_VERT, SCROLLINFO, SIF_POS,
    SendMessageW, SetTimer, WM_VSCROLL,
};
use y_core::window;
use y_plore::metrics;

use crate::{List, Mode};

pub const TIMER: usize = 2;
/// Before the first figure, and between steps.
const SETTLE_MS: u32 = 2000;
/// No list needs this many pages; a guard against one that never stops.
const MOST_PAGES: usize = 200_000;

struct Run {
    window: HWND,
    list: List,
    out: PathBuf,
    /// The first fields of every line: mode, data, rows, window.
    key: String,
    step: usize,
    lines: Vec<String>,
    /// Said to the one who runs it, at the end.
    problem: Option<String>,
}

thread_local! {
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
}

pub struct Asked {
    pub window: HWND,
    pub list: List,
    pub mode: Mode,
    pub data: String,
    pub rows: usize,
    pub maximized: bool,
    pub out: PathBuf,
}

fn timer(window: HWND) {
    // SAFETY: our own window.
    unsafe { SetTimer(Some(window), TIMER, SETTLE_MS, None) };
}

pub fn start(asked: Asked) {
    let size = if asked.maximized { "max" } else { "normal" };
    let key = format!("{}|{}|{}|{size}", asked.mode.name(), asked.data, asked.rows);
    RUN.set(Some(Run {
        window: asked.window,
        list: asked.list,
        out: asked.out,
        key,
        step: 0,
        lines: Vec::new(),
        problem: None,
    }));
    timer(asked.window);
}

/// The most the working set has been, since the process started.
fn peak_working_set() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: a structure of the size given.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    if ok.is_ok() {
        counters.PeakWorkingSetSize
    } else {
        0
    }
}

fn memory_line(key: &str, stage: &str) -> String {
    let m = metrics::memory();
    format!(
        "memory|{key}|{stage}|{}|{}|{}|{}",
        m.private_working_set,
        m.private_bytes,
        m.working_set,
        peak_working_set()
    )
}

fn position(list: HWND) -> i32 {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_POS,
        ..Default::default()
    };
    // SAFETY: a control of ours, a structure of the size given.
    let _ = unsafe { GetScrollInfo(list, SB_VERT, &mut info) };
    info.nPos
}

/// Page by page to the end; the time of each, scroll and paint.
pub fn scroll_through(list: HWND) -> Vec<f64> {
    let mut times = Vec::new();
    while times.len() < MOST_PAGES {
        let before = position(list);
        let started = Instant::now();
        // SAFETY: a control of ours; no pointer.
        unsafe {
            SendMessageW(
                list,
                WM_VSCROLL,
                Some(WPARAM(SB_PAGEDOWN.0 as usize)),
                Some(LPARAM(0)),
            );
            let _ = UpdateWindow(list);
        }
        if position(list) == before {
            break;
        }
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times
}

/// How many pages, the time of one on average, nearly the worst (99 in 100
/// are quicker) and the worst.
fn scroll_line(key: &str, mut times: Vec<f64>) -> String {
    let pages = times.len();
    if pages == 0 {
        return format!("scroll|{key}|0|0|0|0");
    }
    let mean = times.iter().sum::<f64>() / pages as f64;
    times.sort_by(f64::total_cmp);
    let high = times[(pages * 99 / 100).min(pages - 1)];
    format!(
        "scroll|{key}|{pages}|{mean:.3}|{high:.3}|{:.3}",
        times[pages - 1]
    )
}

fn paint_all(window: HWND) {
    // SAFETY: our own window.
    let _ = unsafe {
        RedrawWindow(
            Some(window),
            None,
            None,
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        )
    };
}

impl Run {
    /// One step; true when there is another.
    fn advance(&mut self) -> bool {
        let stage = ["first", "scrolled", "selected", "trimmed", "repainted"][self.step];
        self.lines.push(memory_line(&self.key, stage));
        let list = self.list.hwnd();
        match self.step {
            0 => {
                // SAFETY: our own window.
                let dpi = unsafe { GetDpiForWindow(self.window) };
                let (width, height) = window::client_size(list);
                self.lines.push(format!(
                    "view|{}|{dpi}|{width}|{height}|{}",
                    self.key,
                    self.list.rows_per_page()
                ));
                if !self.list.is_none() {
                    let times = scroll_through(list);
                    self.lines.push(scroll_line(&self.key, times));
                }
            }
            1 => {
                self.list.select_all();
                paint_all(self.window);
            }
            2 => {
                let wanted = if self.list.is_none() {
                    0
                } else {
                    self.key
                        .split('|')
                        .nth(2)
                        .and_then(|rows| rows.parse().ok())
                        .unwrap_or(0)
                };
                let got = self.list.selected();
                if got != wanted {
                    self.problem = Some(format!("{got} selected of {wanted}"));
                }
                metrics::trim();
            }
            3 => paint_all(self.window),
            _ => return false,
        }
        self.step += 1;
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
        if let Some(problem) = &self.problem {
            writeln!(file, "problem|{}|{problem}", self.key)?;
        }
        Ok(())
    }
}

/// The timer. The step runs with nothing borrowed from the window procedure:
/// it sends messages to the list, which come back to us.
pub fn on_timer(window: HWND) {
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(window), TIMER) };
    window::defer(move || {
        let Some(mut run) = RUN.take() else { return };
        if run.advance() {
            RUN.set(Some(run));
            timer(window);
            return;
        }
        let code = i32::from(run.write().is_err());
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(run.window) };
        if code != 0 {
            std::process::exit(code);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scroll_line_gives_the_mean_and_the_worst() {
        let times = vec![1.0, 3.0, 2.0];
        assert_eq!(scroll_line("k", times), "scroll|k|3|2.000|3.000|3.000");
        assert_eq!(scroll_line("k", Vec::new()), "scroll|k|0|0|0|0");
    }
}
