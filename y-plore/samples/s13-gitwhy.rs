//! Spike S13 (GS2 of `docs/design/git-plan.md`): **why** a libgit2 status is
//! slow on a repository. It counts the files libgit2 **reads** to tell
//! whether they changed, and times the parts of a status apart. See
//! `docs/spikes.md`.
//!
//! ```text
//! s13-gitwhy <repository root> [--repeat N] [--update-index]
//! ```
//!
//! Read-only, unless `--update-index` is given: that one **writes
//! `.git/index`** (as a plain `git status` does), to see whether it is the
//! cure. Run it on a copy of the repository.
//!
//! The counts come from `git_status_list_get_perfdata`, which neither `git2`
//! nor `libgit2-sys` declares, so the status here is made with the raw calls.

use std::ffi::{CStr, CString, c_int, c_uint};
use std::time::Instant;

use libgit2_sys as raw;

/// `git_diff_perfdata` (`git2/sys/diff.h`).
#[repr(C)]
struct PerfData {
    version: c_uint,
    stat_calls: usize,
    oid_calculations: usize,
}

unsafe extern "C" {
    fn git_status_list_get_perfdata(out: *mut PerfData, list: *const raw::git_status_list)
    -> c_int;
}

/// What the last libgit2 call said went wrong.
fn last_error() -> String {
    // SAFETY: libgit2 returns null or a valid error of this thread.
    unsafe {
        let error = raw::git_error_last();
        if error.is_null() || (*error).message.is_null() {
            "unknown error".to_string()
        } else {
            CStr::from_ptr((*error).message)
                .to_string_lossy()
                .into_owned()
        }
    }
}

struct Repository(*mut raw::git_repository);

impl Repository {
    fn open(path: &str) -> Result<Self, String> {
        raw::init();
        let path = CString::new(path).map_err(|e| e.to_string())?;
        let mut repository = std::ptr::null_mut();
        // SAFETY: a NUL-terminated path and a valid out-pointer.
        if unsafe { raw::git_repository_open(&mut repository, path.as_ptr()) } < 0 {
            return Err(last_error());
        }
        Ok(Self(repository))
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        // SAFETY: opened above, freed once.
        unsafe { raw::git_repository_free(self.0) };
    }
}

struct Counted {
    milliseconds: f64,
    entries: usize,
    stats: usize,
    reads: usize,
}

fn status(
    repository: &Repository,
    show: raw::git_status_show_t,
    flags: u32,
) -> Result<Counted, String> {
    // SAFETY: a zeroed options struct is then filled by libgit2's own
    // initializer; the list is read and freed before returning.
    unsafe {
        let mut options: raw::git_status_options = std::mem::zeroed();
        if raw::git_status_init_options(&mut options, raw::GIT_STATUS_OPTIONS_VERSION) < 0 {
            return Err(last_error());
        }
        options.show = show;
        options.flags = flags as c_uint;
        let mut list = std::ptr::null_mut();
        let started = Instant::now();
        if raw::git_status_list_new(&mut list, repository.0, &options) < 0 {
            return Err(last_error());
        }
        let milliseconds = started.elapsed().as_secs_f64() * 1000.0;
        let mut perf = PerfData {
            version: 1,
            stat_calls: 0,
            oid_calculations: 0,
        };
        let counted = git_status_list_get_perfdata(&mut perf, list);
        let entries = raw::git_status_list_entrycount(list);
        raw::git_status_list_free(list);
        if counted < 0 {
            return Err(last_error());
        }
        Ok(Counted {
            milliseconds,
            entries,
            stats: perf.stat_calls,
            reads: perf.oid_calculations,
        })
    }
}

/// Every run is printed: an odd one among them says something too.
fn variant(root: &str, label: &str, show: raw::git_status_show_t, flags: u32, repeat: usize) {
    println!("\n{label}");
    // One handle for the runs, as an explorer would keep it.
    let repository = match Repository::open(root) {
        Ok(repository) => repository,
        Err(error) => {
            println!("  cannot open: {error}");
            return;
        }
    };
    for run in 1..=repeat {
        match status(&repository, show, flags) {
            Ok(c) => println!(
                "  run {run}: {:>9.1} ms · {} entries · {} stat calls · {} files read",
                c.milliseconds, c.entries, c.stats, c.reads
            ),
            Err(error) => {
                println!("  FAILED: {error}");
                return;
            }
        }
    }
}

/// What may explain the numbers.
fn facts(root: &str) -> Result<(), git2::Error> {
    let repository = git2::Repository::open(root)?;
    let index = repository.index()?;
    let submodules = index.iter().filter(|e| e.mode == 0o160_000).count();
    println!(
        "index: {} tracked entries, {submodules} of them submodules",
        index.len()
    );
    let config = repository.config()?.snapshot()?;
    for key in [
        "core.autocrlf",
        "core.eol",
        "core.filemode",
        "core.trustctime",
        "core.ignorecase",
        "core.fsmonitor",
        "core.untrackedcache",
    ] {
        println!("{key} = {}", config.get_str(key).unwrap_or("(not set)"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let repeat = args
        .iter()
        .position(|a| a == "--repeat")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse().ok())
        .unwrap_or(3usize)
        .max(1);
    let write = args.iter().any(|a| a == "--update-index");
    let Some(root) = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[*i - 1] != "--repeat"))
        .map(|(_, a)| a.clone())
    else {
        eprintln!("s13-gitwhy <repository root> [--repeat N] [--update-index]");
        std::process::exit(2);
    };
    println!("{root}");
    if let Err(error) = facts(&root) {
        println!("cannot read the repository: {}", error.message());
        return;
    }

    let renames =
        raw::GIT_STATUS_OPT_RENAMES_HEAD_TO_INDEX | raw::GIT_STATUS_OPT_RENAMES_INDEX_TO_WORKDIR;
    let full = (raw::GIT_STATUS_OPT_INCLUDE_UNTRACKED | renames) as u32;
    let both = raw::GIT_STATUS_SHOW_INDEX_AND_WORKDIR;
    variant(&root, "A. full status (as s7)", both, full, repeat);
    variant(
        &root,
        "B. without untracked files",
        both,
        renames as u32,
        repeat,
    );
    variant(
        &root,
        "C. without submodules",
        both,
        full | raw::GIT_STATUS_OPT_EXCLUDE_SUBMODULES as u32,
        repeat,
    );
    variant(
        &root,
        "D. last commit against the index only",
        raw::GIT_STATUS_SHOW_INDEX_ONLY,
        full,
        repeat,
    );
    variant(
        &root,
        "E. index against the files only",
        raw::GIT_STATUS_SHOW_WORKDIR_ONLY,
        full,
        repeat,
    );

    if write {
        println!("\n--update-index: .git/index is written now");
        variant(
            &root,
            "F. full status, updating the index",
            both,
            full | raw::GIT_STATUS_OPT_UPDATE_INDEX as u32,
            1,
        );
        variant(&root, "G. full status again, read-only", both, full, repeat);
        println!("\nnow run s7-git again: did git.exe get slower on this index?");
    }
}
