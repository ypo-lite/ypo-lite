//! Spike S1, headless part: how fast a folder is read, sorted and given
//! icons, and what it costs in memory. No window. See `docs/spikes.md`.
//!
//! ```text
//! s1-bench make <dir> <count>                     fill <dir> with <count> empty files
//! s1-bench list <dir> [--repeat N] [--per-file]   measure
//! ```

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::ImageList_GetImageCount;
use y_plore::icons::{IconIndex, system_image_list_small};
use y_plore::listing::{Collation, Method, SortKey, describe, list, natural_cmp};
use y_plore::metrics::{mb, memory};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("make") if args.len() == 3 => {
            make(Path::new(&args[1]), args[2].parse().expect("count"))
        }
        Some("list") if args.len() >= 2 => {
            let repeat = args
                .iter()
                .position(|a| a == "--repeat")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(5);
            let per_file = args.iter().any(|a| a == "--per-file");
            bench(&args[1], repeat, per_file);
        }
        _ => {
            eprintln!("s1-bench make <dir> <count>");
            eprintln!("s1-bench list <dir> [--repeat N] [--per-file]");
            std::process::exit(2);
        }
    }
}

/// Empty files with a realistic mix of extensions, and 1 % folders.
fn make(dir: &Path, count: usize) {
    const EXTENSIONS: &[&str] = &[
        "txt", "rs", "md", "json", "png", "jpg", "pdf", "docx", "xlsx", "zip", "exe", "dll", "lnk",
        "html", "css", "js", "ts", "log", "xml", "toml", "", "mp4", "ico", "py",
    ];
    std::fs::create_dir_all(dir).expect("create the folder");
    let started = Instant::now();
    for i in 0..count {
        if i % 100 == 0 {
            std::fs::create_dir_all(dir.join(format!("folder {i}"))).expect("create a folder");
            continue;
        }
        let extension = EXTENSIONS[i % EXTENSIONS.len()];
        let name = if extension.is_empty() {
            format!("file {i}")
        } else {
            format!("file {i}.{extension}")
        };
        std::fs::File::create(dir.join(name)).expect("create a file");
    }
    println!(
        "{count} entries in {} ({:.1} s)",
        dir.display(),
        started.elapsed().as_secs_f64()
    );
}

fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
}

fn bench(dir: &str, repeat: usize, per_file: bool) {
    let absolute = std::path::absolute(dir).expect("a usable path");
    let dir = absolute.to_string_lossy().into_owned();
    let dir = dir.as_str();
    let path: Vec<u16> = dir.encode_utf16().collect();
    let start = memory();
    println!("{dir}");
    println!("start: {}", start.summary());

    for method in [Method::FindFirstFile, Method::HandleInfo] {
        let mut times = Vec::new();
        let mut listing = None;
        for _ in 0..repeat.max(1) {
            let started = Instant::now();
            match list(&path, method) {
                Ok(result) => {
                    times.push(started.elapsed());
                    listing = Some(result);
                }
                Err(error) => {
                    println!("{}: {}", method.name(), describe(&error));
                    break;
                }
            }
        }
        let Some(mut listing) = listing else { continue };
        times.sort();
        println!(
            "\n{}: {} entries, min {}, median {}, max {} ({} runs; the first one may be cold)",
            method.name(),
            listing.len(),
            ms(times[0]),
            ms(times[times.len() / 2]),
            ms(times[times.len() - 1]),
            times.len()
        );

        let timed = |listing: &mut y_plore::listing::Listing,
                     sort: &dyn Fn(&mut y_plore::listing::Listing)| {
            let started = Instant::now();
            sort(listing);
            started.elapsed()
        };
        let shell = timed(&mut listing, &|l| {
            l.sort(SortKey::Name, false, Collation::Shell)
        });
        let shell_order = listing.order.clone();
        let fast = timed(&mut listing, &|l| {
            l.sort(SortKey::Name, false, Collation::Fast)
        });
        let differing = shell_order
            .iter()
            .zip(&listing.order)
            .filter(|(a, b)| a != b)
            .count();
        // Adjacent pairs in Explorer's order that the Rust order flips.
        let examples: Vec<String> = shell_order
            .windows(2)
            .filter(|pair| {
                let (a, b) = (pair[0] as usize, pair[1] as usize);
                listing.entry(a).is_dir() == listing.entry(b).is_dir()
                    && natural_cmp(listing.name(a), listing.name(b)) == std::cmp::Ordering::Greater
            })
            .take(6)
            .map(|pair| {
                let name = |i: u32| String::from_utf16_lossy(listing.name(i as usize));
                format!("{} < {}", name(pair[0]), name(pair[1]))
            })
            .collect();
        let ordinal = timed(&mut listing, &|l| l.sort_ordinal());
        println!(
            "  sort by name: StrCmpLogicalW {}, Rust natural {} ({differing} rows placed differently), ordinal {}",
            ms(shell),
            ms(fast),
            ms(ordinal)
        );
        if !examples.is_empty() {
            println!("    Explorer orders, Rust flips: {}", examples.join(" · "));
        }
        let size_shell = timed(&mut listing, &|l| {
            l.sort(SortKey::Size, true, Collation::Shell)
        });
        let size_fast = timed(&mut listing, &|l| {
            l.sort(SortKey::Size, true, Collation::Fast)
        });
        println!(
            "  sort by size (ties by name): StrCmpLogicalW {}, Rust natural {}",
            ms(size_shell),
            ms(size_fast)
        );
        let grown = listing.heap_bytes();
        listing.shrink();
        println!(
            "  store: {} as grown, {} shrunk ({:.1} bytes per entry, names included)",
            mb(grown),
            mb(listing.heap_bytes()),
            listing.heap_bytes() as f64 / listing.len().max(1) as f64
        );
        println!("  memory with the listing alive: {}", memory().summary());
    }

    // Icons, on a listing that stays alive, as a window would have it.
    let mut listing = list(&path, Method::HandleInfo).expect("list");
    // SAFETY: once, on this thread, before any shell call.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let before = memory();
    let images = system_image_list_small();
    // SAFETY: the system image list is valid for the process's lifetime.
    let images_before = unsafe { ImageList_GetImageCount(images) };
    let mut icons = IconIndex::new(per_file);
    let started = Instant::now();
    for index in 0..listing.len() {
        let name = listing.name(index).to_vec();
        let attributes = listing.entry(index).attributes;
        listing.entry_mut(index).icon = icons.index(&path, &name, attributes);
    }
    let elapsed = started.elapsed();
    let after = memory();
    // SAFETY: as above.
    let images_after = unsafe { ImageList_GetImageCount(images) };
    println!(
        "\nicons ({}): {} for {} entries; {} distinct, {} shell calls by extension, {} by file",
        if per_file {
            "per-file for .exe/.lnk/.ico/..."
        } else {
            "by extension only"
        },
        ms(elapsed),
        listing.len(),
        icons.distinct(),
        icons.extension_lookups,
        icons.file_lookups
    );
    println!("  system image list: {images_before} → {images_after} images");
    println!("  memory before icons: {}", before.summary());
    println!("  memory after icons:  {}", after.summary());
}
