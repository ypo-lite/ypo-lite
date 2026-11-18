//! Spike S6: WSL from Windows. Is `\\wsl.localhost` fast enough as a plain
//! slow location (level 1), or is an agent inside the distribution needed
//! (level 2)? Read-only; nothing is created or modified. See `docs/spikes.md`.
//!
//! ```text
//! s6-wsl [folder under \\wsl.localhost\<distribution>\...] [--repeat N] [--trust]
//! ```
//!
//! Without a folder: the distributions from the registry (nothing is started)
//! and what `wsl.exe -l` costs. With a folder, the same folder is read three
//! ways and compared: over `\\wsl.localhost` by our own lister, inside the
//! distribution by `find -printf` and `ls -f` (what a no-binary agent could
//! do), plus `git status` by `git.exe` over `\\wsl.localhost` against `git`
//! run inside the distribution. **Passing a folder contacts that
//! distribution, and starts it if it is stopped**: the first `wsl.exe` run then
//! shows the cold start. `--trust`: see `s7-git`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use y_plore::gitstatus::{
    Run, find_root, git_status, git2_status, parse_porcelain_v2, run, wsl_git_status,
};
use y_plore::listing::{Method, describe, list};
use y_plore::wsl::{distributions, split_unc};

fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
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

fn report(label: &str, runs: &[Run]) {
    if let Some(failed) = runs.iter().find(|r| !r.success) {
        println!(
            "{label}: FAILED after {}: {}",
            ms(failed.elapsed),
            failed.error.as_deref().unwrap_or("(no message)")
        );
        return;
    }
    let times: Vec<Duration> = runs.iter().map(|r| r.elapsed).collect();
    let bytes = runs.last().map_or(0, |r| r.stdout.len());
    println!("{label}: {} · {bytes} bytes out", stats(&times));
}

fn repeated(repeat: usize, make: impl Fn() -> Command) -> Vec<Run> {
    (0..repeat).map(|_| run(make())).collect()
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
    let folder = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[*i - 1] != "--repeat"))
        .map(|(_, a)| a.clone());

    println!("== distributions (registry only: nothing is started)");
    let started = Instant::now();
    let found = distributions();
    println!("read in {}", ms(started.elapsed()));
    for distribution in &found {
        println!(
            "  {} · WSL {} · {}",
            distribution.name,
            distribution.version.map_or("?".into(), |v| v.to_string()),
            distribution.base_path
        );
    }
    report(
        "wsl.exe -l -q",
        &repeated(repeat, || {
            let mut command = Command::new("wsl.exe");
            command.args(["-l", "-q"]);
            command
        }),
    );

    let Some(folder) = folder else {
        println!(
            "\nPass a folder under \\\\wsl.localhost\\<distribution>\\… to compare the ways of reading it."
        );
        return;
    };
    let Some((distribution, linux)) = split_unc(&folder) else {
        eprintln!("{folder}: not a \\\\wsl.localhost\\<distribution>\\… folder");
        std::process::exit(2);
    };
    println!("\n== {folder}  →  {distribution}:{linux}  (read-only)");

    // The first of these starts the distribution if it was stopped.
    report(
        "wsl.exe -d <distribution> -- true (start-up of any wsl.exe call)",
        &repeated(repeat, || {
            let mut command = Command::new("wsl.exe");
            command.args(["-d", &distribution, "--", "true"]);
            command
        }),
    );

    println!("\n== listing the folder");
    let path: Vec<u16> = folder.encode_utf16().collect();
    for method in [Method::HandleInfo, Method::FindFirstFile] {
        let mut times = Vec::new();
        let mut entries = 0;
        for _ in 0..repeat {
            let started = Instant::now();
            match list(&path, method) {
                Ok(listing) => {
                    times.push(started.elapsed());
                    entries = listing.len();
                }
                Err(error) => {
                    println!(
                        "over \\\\wsl.localhost, {}: {}",
                        method.name(),
                        describe(&error)
                    );
                    break;
                }
            }
        }
        if !times.is_empty() {
            println!(
                "over \\\\wsl.localhost, {}: {entries} entries · {}",
                method.name(),
                stats(&times)
            );
        }
    }
    report(
        "inside, wsl.exe + find -printf (name, type, size, mtime)",
        &repeated(repeat, || {
            let mut command = Command::new("wsl.exe");
            command.args([
                "-d",
                &distribution,
                "--cd",
                &linux,
                "--",
                "find",
                ".",
                "-maxdepth",
                "1",
                "-printf",
                "%f\\t%y\\t%s\\t%T@\\n",
            ]);
            command
        }),
    );
    report(
        "inside, wsl.exe + ls -f (names only)",
        &repeated(repeat, || {
            let mut command = Command::new("wsl.exe");
            command.args(["-d", &distribution, "--cd", &linux, "--", "ls", "-f"]);
            command
        }),
    );

    println!("\n== git status");
    let Some(root) = find_root(Path::new(&folder)) else {
        println!("not inside a repository (no .git found going up from the folder)");
        return;
    };
    let root_text = root.display().to_string();
    let Some((_, linux_root)) = split_unc(&root_text) else {
        return;
    };
    println!("repository root {root_text}");
    let git_runs = repeat.min(3);
    for (label, untracked) in [("status", true), ("status -uno", false)] {
        let over = (0..git_runs)
            .map(|_| run(git_status(&root_text, untracked, trust)))
            .collect::<Vec<_>>();
        report(&format!("git.exe over \\\\wsl.localhost, {label}"), &over);
        if let Some(last) = over.last().filter(|r| r.success) {
            let summary = parse_porcelain_v2(&last.stdout);
            println!(
                "  {} changed · {} untracked · {} unmerged (compare with the inside counts below)",
                summary.changed, summary.untracked, summary.unmerged
            );
        }
        // libgit2 in this process, on the same \\wsl.localhost folder.
        let mut libgit2 = Vec::new();
        let mut last_libgit2 = None;
        let mut failure = None;
        for _ in 0..git_runs {
            let started = Instant::now();
            match git2_status(&root_text, untracked, trust) {
                Ok(result) => {
                    libgit2.push(started.elapsed());
                    last_libgit2 = Some(result.summary);
                }
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        match (failure, libgit2.is_empty()) {
            (Some(error), _) => {
                println!("libgit2 over \\\\wsl.localhost, {label}: FAILED: {error}")
            }
            (None, false) => {
                println!(
                    "libgit2 over \\\\wsl.localhost, {label} (open + status): {}",
                    stats(&libgit2)
                );
                if let Some(summary) = &last_libgit2 {
                    println!(
                        "  {} changed · {} untracked · {} unmerged",
                        summary.changed, summary.untracked, summary.unmerged
                    );
                }
            }
            _ => {}
        }
        let inside = (0..repeat)
            .map(|_| run(wsl_git_status(&distribution, &linux_root, untracked)))
            .collect::<Vec<_>>();
        report(&format!("wsl.exe + git inside, {label}"), &inside);
        if let Some(last) = inside.last().filter(|r| r.success) {
            let summary = parse_porcelain_v2(&last.stdout);
            println!(
                "  {} changed · {} untracked · {} on {}",
                summary.changed,
                summary.untracked,
                summary.head,
                summary.upstream.as_deref().unwrap_or("no upstream")
            );
        }
    }
}
