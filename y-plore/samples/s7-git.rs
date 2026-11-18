//! Spike S7: what `git status` costs on one repository, for the git column's
//! refresh strategy. Read-only; nothing is created or modified. See
//! `docs/spikes.md`.
//!
//! ```text
//! s7-git <repository folder> [--repeat N] [--trust]
//! ```
//!
//! Times, as a child process of `git.exe`: the process start itself (`git
//! --version`), `status` with untracked files, and `status -uno`; reports the
//! counts parsed from the output, and how long finding the repository root
//! takes. `--trust` adds `-c safe.directory=*` (git refuses repositories owned
//! by someone else, which is what a `\\wsl.localhost` folder looks like).

use std::path::Path;
use std::time::{Duration, Instant};

use y_plore::gitstatus::{
    Run, find_root, git_status, git2_open, git2_status, git2_status_on, parse_porcelain_v2, run,
};
use y_plore::metrics::memory;

fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
}

/// `first` is the cold-ish one; min/median/max over all runs.
fn report(label: &str, runs: &[Run]) {
    if let Some(failed) = runs.iter().find(|r| !r.success) {
        println!(
            "{label}: FAILED after {}: {}",
            ms(failed.elapsed),
            failed.error.as_deref().unwrap_or("(no message)")
        );
        return;
    }
    let mut times: Vec<Duration> = runs.iter().map(|r| r.elapsed).collect();
    let first = times[0];
    times.sort();
    println!(
        "{label}: first {} · min {} · median {} · max {} ({} runs)",
        ms(first),
        ms(times[0]),
        ms(times[times.len() / 2]),
        ms(times[times.len() - 1]),
        times.len()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let repeat = args
        .iter()
        .position(|a| a == "--repeat")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse().ok())
        .unwrap_or(5usize)
        .max(1);
    let trust = args.iter().any(|a| a == "--trust");
    let Some(folder) = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[*i - 1] != "--repeat"))
        .map(|(_, a)| a.clone())
    else {
        eprintln!("s7-git <repository folder> [--repeat N] [--trust]");
        std::process::exit(2);
    };
    let folder = std::path::absolute(&folder).map_or(folder, |p| p.display().to_string());
    println!("{folder}  (read-only: git runs with --no-optional-locks)");

    let started = Instant::now();
    let root = find_root(Path::new(&folder));
    println!(
        "repository root: {} (found in {})",
        root.as_ref()
            .map_or("none".into(), |r| r.display().to_string()),
        ms(started.elapsed())
    );
    let Some(root) = root else { return };
    let root = root.display().to_string();

    let baseline: Vec<Run> = (0..repeat)
        .map(|_| {
            let mut command = std::process::Command::new("git.exe");
            command.arg("--version");
            run(command)
        })
        .collect();
    report("git --version (the process start alone)", &baseline);

    for (label, untracked) in [("status", true), ("status -uno", false)] {
        let runs: Vec<Run> = (0..repeat)
            .map(|_| run(git_status(&root, untracked, trust)))
            .collect();
        report(label, &runs);
        if let Some(last) = runs.last().filter(|r| r.success) {
            let summary = parse_porcelain_v2(&last.stdout);
            println!(
                "  {} bytes of output · {} on {}{} · {} changed · {} untracked · {} unmerged",
                last.stdout.len(),
                summary.head,
                summary.upstream.as_deref().unwrap_or("no upstream"),
                if summary.ahead + summary.behind > 0 {
                    format!(" (+{} -{})", summary.ahead, summary.behind)
                } else {
                    String::new()
                },
                summary.changed,
                summary.untracked,
                summary.unmerged
            );
        }
    }

    git2_section(&root, repeat, trust);
}

/// The same `status` by libgit2, in this process: the alternative to running
/// `git.exe`. Two ways: re-opening the repository every time (no state kept),
/// and keeping the handle (what a long-lived explorer would do), plus what it
/// costs in this process's memory, which `git.exe` pays in a child that exits.
fn git2_section(root: &str, repeat: usize, trust: bool) {
    println!("\n== libgit2 (git2 crate), in this process");
    println!("memory before: {}", memory().summary());
    for (label, untracked) in [("status", true), ("status -uno", false)] {
        // A: open + status every time.
        let mut totals = Vec::new();
        let mut last = None;
        for _ in 0..repeat {
            let started = Instant::now();
            match git2_status(root, untracked, trust) {
                Ok(result) => {
                    totals.push(started.elapsed());
                    last = Some(result);
                }
                Err(error) => {
                    println!("{label}, reopened: FAILED: {error}");
                    return;
                }
            }
        }
        println!(
            "{label}, reopened each time (open + status): {}",
            stats(&totals)
        );
        if let Some(last) = last {
            println!(
                "  last: open {} + status {} · {} on {} · {} changed · {} untracked · {} unmerged",
                ms(last.open),
                ms(last.status),
                last.summary.head,
                last.summary.upstream.as_deref().unwrap_or("-"),
                last.summary.changed,
                last.summary.untracked,
                last.summary.unmerged
            );
        }

        // B: one open, then statuses on the same handle.
        let Ok((open, repository)) = git2_open(root, trust) else {
            continue;
        };
        let mut times = Vec::new();
        for _ in 0..repeat {
            if let Ok(result) = git2_status_on(&repository, untracked) {
                times.push(result.status);
            }
        }
        if !times.is_empty() {
            println!(
                "{label}, handle kept (open once in {}, then status only): {}",
                ms(open),
                stats(&times)
            );
        }
    }
    println!("memory after:  {}", memory().summary());
    println!(
        "(libgit2 caches the index and objects in this process; compare with git.exe, whose memory is a child's)"
    );
}

fn stats(times: &[Duration]) -> String {
    let first = times[0];
    let mut sorted = times.to_vec();
    sorted.sort();
    format!(
        "first {} · min {} · median {} · max {} ({} runs)",
        ms(first),
        ms(sorted[0]),
        ms(sorted[sorted.len() / 2]),
        ms(sorted[sorted.len() - 1]),
        sorted.len()
    )
}
