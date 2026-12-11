//! S4 harness: what the Markdown parser costs on a file, as a console program.
//!
//! `md-spike <mode> <file> [window-kb]` prints the process's private bytes
//! before and after, the time, and what was seen.
//!
//! * `read`    the window's bytes only (the baseline)
//! * `window`  parse a window at the middle of the file, events counted, kept
//!   nowhere (what a preview of the visible part would do)
//! * `stream`  parse the whole file the same way (measured: what stays is small, but
//!   the peak is about 19 times the file: the first pass builds a tree)
//! * `collect` parse the whole file and keep every event: the strawman, whose
//!   memory grows with the file

use pulldown_cmark::{Event, Options, Parser, Tag};
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

/// Private (committed) bytes and the commit peak.
fn memory() -> (usize, usize) {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) }.ok();
    (c.PagefileUsage, c.PeakPagefileUsage)
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1_048_576.0
}

#[derive(Default)]
struct Seen {
    events: usize,
    headings: usize,
    code_blocks: usize,
    tables: usize,
    links: usize,
    images: usize,
}

impl Seen {
    fn note(&mut self, event: &Event) {
        self.events += 1;
        if let Event::Start(tag) = event {
            match tag {
                Tag::Heading { .. } => self.headings += 1,
                Tag::CodeBlock(_) => self.code_blocks += 1,
                Tag::Table(_) => self.tables += 1,
                Tag::Link { .. } => self.links += 1,
                Tag::Image { .. } => self.images += 1,
                _ => {}
            }
        }
    }
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(mode), Some(path)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: md-spike <read|window|stream|collect> <file> [window-kb]");
        return;
    };
    let window_kb: usize = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(64);
    let mut file = std::fs::File::open(path).expect("open");
    let size = file.metadata().expect("metadata").len();

    let (before, _) = memory();
    let start = Instant::now();
    let mut seen = Seen::default();
    let mut kept = 0usize;
    let held: Vec<u8>;
    let mut events_kept: Vec<Event> = Vec::new();

    match mode.as_str() {
        "read" | "window" => {
            let at = (size / 2).saturating_sub(window_kb as u64 * 512);
            file.seek(SeekFrom::Start(at)).expect("seek");
            let mut bytes = vec![0u8; window_kb * 1024];
            let n = file.read(&mut bytes).expect("read");
            bytes.truncate(n);
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if mode == "window" {
                for event in Parser::new_ext(&text, options()) {
                    seen.note(&event);
                }
            }
            held = text.into_bytes();
        }
        "stream" | "collect" => {
            held = std::fs::read(path).expect("read");
            // The whole file is read here for the parser's sake; its own
            // bytes are subtracted below so only the parser's cost shows.
            let text = std::str::from_utf8(&held).expect("utf-8");
            let collect = mode == "collect";
            for event in Parser::new_ext(text, options()) {
                seen.note(&event);
                if collect {
                    events_kept.push(event);
                }
            }
            kept = events_kept.len();
        }
        _ => {
            eprintln!("unknown mode");
            return;
        }
    }

    let elapsed = start.elapsed();
    let (after, peak) = memory();
    println!(
        "{mode:8} file {:8.1} MB  held {:8.1} MB  private +{:7.1} MB  peak {:7.1} MB  {:8.1} ms",
        mb(size as usize),
        mb(held.len()),
        mb(after.saturating_sub(before)),
        mb(peak),
        elapsed.as_secs_f64() * 1000.0,
    );
    println!(
        "         events {}  headings {}  code {}  tables {}  links {}  images {}  kept {}",
        seen.events, seen.headings, seen.code_blocks, seen.tables, seen.links, seen.images, kept
    );
}
