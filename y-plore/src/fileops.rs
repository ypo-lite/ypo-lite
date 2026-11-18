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
    FOF_ALLOWUNDO, FOF_NOCONFIRMMKDIR, FileOperation, IFileOperation,
    IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HRESULT, PCWSTR};

use crate::ui::wide;

/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: what the shell returns when the
/// user cancels in its dialogs.
const CANCELLED: HRESULT = HRESULT(0x800704C7_u32 as i32);

pub enum Job {
    Copy { items: Vec<String>, dest: String },
    Move { items: Vec<String>, dest: String },
    /// To the Recycle Bin (undoable).
    Recycle(Vec<String>),
    /// Permanently.
    Delete(Vec<String>),
    Rename { item: String, name: String },
    NewFolder { dir: String, name: String },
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
        }
    }

    fn count(&self) -> usize {
        match self {
            Job::Copy { items, .. } | Job::Move { items, .. } => items.len(),
            Job::Recycle(items) | Job::Delete(items) => items.len(),
            Job::Rename { .. } | Job::NewFolder { .. } => 1,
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
            Ok(false) => format!("{} of {} item(s): done in {ms:.0} ms", self.label, self.count),
            Ok(true) => format!("{}: cancelled or partly aborted after {ms:.0} ms", self.label),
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
                let outcome = Box::into_raw(Box::new(Outcome {
                    label: job.label(),
                    count: job.count(),
                    elapsed: started.elapsed(),
                    result,
                }));
                // SAFETY: posting to a window; if it is gone, take the box back.
                let posted = unsafe {
                    PostMessageW(
                        Some(HWND(window as _)),
                        message,
                        WPARAM(0),
                        LPARAM(outcome as isize),
                    )
                };
                if posted.is_err() {
                    // SAFETY: never delivered, so still ours.
                    drop(unsafe { Box::from_raw(outcome) });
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
    // SAFETY: by the contract above.
    unsafe { Box::from_raw(lparam.0 as *mut Outcome) }
}

fn item(path: &str) -> windows::core::Result<IShellItem> {
    let path = wide(path);
    // SAFETY: a NUL-terminated path.
    unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>) }
}

/// Runs one batch. `Ok(true)` if the user cancelled (reported by the shell
/// as an error or as "any operation aborted").
fn run(owner: HWND, job: &Job) -> windows::core::Result<bool> {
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
        }
        op.SetOperationFlags(flags)?;
        match op.PerformOperations() {
            Ok(()) => Ok(op.GetAnyOperationsAborted()?.as_bool()),
            Err(error) if error.code() == CANCELLED => Ok(true),
            Err(error) => Err(error),
        }
    }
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
