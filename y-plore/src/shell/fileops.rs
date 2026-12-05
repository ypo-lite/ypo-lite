//! File operations through `IFileOperation`, on one dedicated STA thread
//! (spike S4).
//!
//! The shell does the real work: conflict dialog, progress, Recycle Bin,
//! long paths, undo (Explorer's own undo stack). The thread takes [`Job`]s
//! from a channel, runs each as one `IFileOperation` batch, and posts an
//! [`Outcome`] to the window, which then refreshes its list. The window never
//! blocks on a copy: the shell's dialogs have their own message pump on the
//! worker.

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    IBindCtx,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FileOperation, IFileOperation,
    IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
};
use windows::core::{HRESULT, PCWSTR};
use y_core::window::{post_box, take_box};

use crate::controls::text::wide;

/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: what the shell returns when the
/// user cancels in its dialogs.
const CANCELLED: HRESULT = HRESULT(0x800704C7_u32 as i32);

pub enum Job {
    Copy {
        items: Vec<String>,
        dest: String,
    },
    Move {
        items: Vec<String>,
        dest: String,
    },
    /// To the Recycle Bin (undoable).
    Recycle(Vec<String>),
    /// Permanently.
    Delete(Vec<String>),
    Rename {
        item: String,
        name: String,
    },
    NewFolder {
        dir: String,
        name: String,
    },
    /// A delete the shell is not to ask about, because we do (`ask`: our own
    /// confirmation comes first, on this thread, modal to the owner window
    /// only) or because the user turned the question off.
    Prompt {
        job: Box<Job>,
        ask: bool,
    },
}

impl Job {
    pub fn label(&self) -> &'static str {
        match self {
            Job::Copy { .. } => "copy",
            Job::Move { .. } => "move",
            Job::Recycle(_) => "recycle",
            Job::Delete(_) => "delete",
            Job::Rename { .. } => "rename",
            Job::NewFolder { .. } => "new folder",
            Job::Prompt { job, .. } => job.label(),
        }
    }

    fn count(&self) -> usize {
        match self {
            Job::Copy { items, .. } | Job::Move { items, .. } => items.len(),
            Job::Recycle(items) | Job::Delete(items) => items.len(),
            Job::Rename { .. } | Job::NewFolder { .. } => 1,
            Job::Prompt { job, .. } => job.count(),
        }
    }
}

/// What the thread posts, boxed, in the message's `LPARAM`.
pub struct Outcome {
    pub label: &'static str,
    pub count: usize,
    /// From the request taken off the queue to `PerformOperations` returning,
    /// dialogs included.
    pub elapsed: Duration,
    /// `Ok(false)`: done; `Ok(true)`: the user cancelled somewhere.
    pub result: Result<bool, String>,
}

impl Outcome {
    pub fn describe(&self) -> String {
        let ms = self.elapsed.as_secs_f64() * 1000.0;
        match &self.result {
            Ok(false) => format!(
                "{} of {} item(s): done in {ms:.0} ms",
                self.label, self.count
            ),
            Ok(true) => format!(
                "{}: cancelled or partly aborted after {ms:.0} ms",
                self.label
            ),
            Err(error) => format!("{} failed: {error} ({ms:.0} ms)", self.label),
        }
    }
}

pub struct FileOps {
    sender: Sender<Job>,
}

impl FileOps {
    /// Starts the thread; each result arrives at `window` as `message`, a
    /// `Box<Outcome>` in `LPARAM` (take it back with [`take`]).
    pub fn new(window: HWND, message: u32) -> Self {
        let (sender, receiver) = channel::<Job>();
        let window = window.0 as isize;
        std::thread::spawn(move || {
            // SAFETY: once, on this thread, before any shell call.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            while let Ok(job) = receiver.recv() {
                let started = Instant::now();
                let result = run(HWND(window as _), &job).map_err(|e| e.message());
                let outcome = Outcome {
                    label: job.label(),
                    count: job.count(),
                    elapsed: started.elapsed(),
                    result,
                };
                // The window is gone: so is the reason to go on.
                if post_box(HWND(window as _), message, WPARAM(0), outcome).is_err() {
                    break;
                }
            }
            // SAFETY: balances the initialisation above.
            unsafe { CoUninitialize() };
        });
        Self { sender }
    }

    pub fn submit(&self, job: Job) {
        let _ = self.sender.send(job);
    }
}

/// Takes back the box posted in a message's `LPARAM`.
///
/// # Safety
/// `lparam` must come from a message posted by [`FileOps`], taken once.
pub unsafe fn take(lparam: LPARAM) -> Box<Outcome> {
    // SAFETY: by the contract above; posted with `post_box`.
    unsafe { take_box(lparam) }
}

fn item(path: &str) -> windows::core::Result<IShellItem> {
    let path = wide(path);
    // SAFETY: a NUL-terminated path.
    unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>) }
}

/// Runs one batch. `Ok(true)` if the user cancelled (reported by the shell
/// as an error or as "any operation aborted").
fn run(owner: HWND, job: &Job) -> windows::core::Result<bool> {
    // A delete we ask about ourselves (or deliberately do not): the shell
    // stays quiet, so our setting is the one that counts.
    let (job, quiet) = match job {
        Job::Prompt { job, ask } => {
            if *ask && !confirmed(owner, job) {
                return Ok(true);
            }
            (&**job, true)
        }
        other => (other, false),
    };
    let none = None::<&IFileOperationProgressSink>;
    // SAFETY: COM calls on this STA thread with valid, owned interfaces.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        let mut flags = FOF_ALLOWUNDO;
        match job {
            Job::Copy { items, dest } => {
                let dest = item(dest)?;
                for path in items {
                    op.CopyItem(&item(path)?, &dest, PCWSTR::null(), none)?;
                }
            }
            Job::Move { items, dest } => {
                let dest = item(dest)?;
                for path in items {
                    op.MoveItem(&item(path)?, &dest, PCWSTR::null(), none)?;
                }
            }
            Job::Recycle(items) => {
                for path in items {
                    op.DeleteItem(&item(path)?, none)?;
                }
            }
            Job::Delete(items) => {
                flags = Default::default();
                for path in items {
                    op.DeleteItem(&item(path)?, none)?;
                }
            }
            Job::Rename { item: path, name } => {
                let name = wide(name);
                op.RenameItem(&item(path)?, PCWSTR(name.as_ptr()), none)?;
            }
            Job::NewFolder { dir, name } => {
                flags = FOF_NOCONFIRMMKDIR;
                let name = wide(name);
                op.NewItem(
                    &item(dir)?,
                    FILE_ATTRIBUTE_DIRECTORY.0,
                    PCWSTR(name.as_ptr()),
                    PCWSTR::null(),
                    none,
                )?;
            }
            Job::Prompt { .. } => {}
        }
        if quiet {
            flags |= FOF_NOCONFIRMATION;
        }
        op.SetOperationFlags(flags)?;
        match op.PerformOperations() {
            Ok(()) => Ok(op.GetAnyOperationsAborted()?.as_bool()),
            Err(error) if error.code() == CANCELLED => Ok(true),
            Err(error) => Err(error),
        }
    }
}

/// The words of the confirmation for deleting `items`: a name or a count,
/// and what happens to them.
pub fn confirmation(items: &[String], permanent: bool) -> String {
    let what = match items {
        [one] => format!("\"{}\"", one.rsplit('\\').next().unwrap_or(one)),
        many => format!("these {} items", many.len()),
    };
    if permanent {
        format!("Permanently delete {what}?\n\nThis cannot be undone.")
    } else {
        format!("Move {what} to the Recycle Bin?")
    }
}

/// Asks the user, with a message box owned by `owner`; true on Yes. The
/// default button is No.
fn confirmed(owner: HWND, job: &Job) -> bool {
    let (items, permanent) = match job {
        Job::Recycle(items) => (items, false),
        Job::Delete(items) => (items, true),
        _ => return true,
    };
    let text = wide(&confirmation(items, permanent));
    let title = wide(if permanent {
        "Delete permanently"
    } else {
        "Delete"
    });
    // SAFETY: NUL-terminated texts; a modal box on this thread, which runs its
    // own message loop for it.
    let answer = unsafe {
        MessageBoxW(
            Some(owner),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    answer == IDYES
}

/// `New folder`, `New folder (2)`... the first name not taken in `dir`.
pub fn unused_name(dir: &str, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while std::path::Path::new(dir).join(&candidate).exists() {
        candidate = format!("{base} ({n})");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_confirmation_names_one_item_and_counts_several() {
        let one = vec![r"C:\Dev\notes.txt".to_string()];
        assert_eq!(
            confirmation(&one, false),
            "Move \"notes.txt\" to the Recycle Bin?"
        );
        let two = vec![r"C:\a".to_string(), r"C:\b".to_string()];
        assert_eq!(
            confirmation(&two, false),
            "Move these 2 items to the Recycle Bin?"
        );
        assert!(confirmation(&one, true).starts_with("Permanently delete \"notes.txt\"?"));
        assert!(confirmation(&one, true).ends_with("cannot be undone."));
    }
}
