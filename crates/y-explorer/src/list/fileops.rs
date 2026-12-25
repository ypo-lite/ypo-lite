//! File operations through `IFileOperation`, on one dedicated STA thread
//! (spike S4).
//!
//! The shell does the real work: conflict dialog, progress, Recycle Bin,
//! long paths, undo (Explorer's own undo stack). The thread takes [`Job`]s
//! from a channel, runs each as one `IFileOperation` batch, and posts an
//! [`Outcome`] to the window, which then refreshes its list (a copy or a move
//! says what it made, so that the list can select it). The window never
//! blocks on a copy: the shell's dialogs have their own message pump on the
//! worker.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    COPYENGINE_S_NOT_HANDLED, COPYENGINE_S_USER_IGNORED, FILEOPERATION_FLAGS, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_WANTNUKEWARNING, FileOperation, IFileOperation,
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, PCWSTR, Ref, Result};
use windows_core::implement;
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
    pub result: std::result::Result<bool, String>,
    /// A copy or a move: the paths of what it made, with the names the shell
    /// gave them (`a (2).txt` when the user kept both), cancelled or not.
    /// Empty for the other jobs.
    pub made: Vec<String>,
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
    /// Jobs submitted whose [`Outcome`] the window has not taken yet.
    pending: usize,
}

impl FileOps {
    /// Starts the thread; each result arrives at `window` as `message`, a
    /// `Box<Outcome>` in `LPARAM` (take it back with [`take`]).
    pub fn new(window: HWND, message: u32) -> Self {
        let (sender, receiver) = channel::<Job>();
        let window = window.0 as isize;
        std::thread::spawn(move || {
            y_core::com::ensure_apartment();
            while let Ok(job) = receiver.recv() {
                let started = Instant::now();
                let (sink, made) = Made::create();
                let result = run(HWND(window as _), &job, &sink).map_err(|e| e.message());
                drop(sink);
                let outcome = Outcome {
                    label: job.label(),
                    count: job.count(),
                    elapsed: started.elapsed(),
                    result,
                    made: made
                        .lock()
                        .map(|mut made| std::mem::take(&mut *made))
                        .unwrap_or_default(),
                };
                // The window is gone: so is the reason to go on.
                if post_box(HWND(window as _), message, WPARAM(0), outcome).is_err() {
                    break;
                }
            }
        });
        Self { sender, pending: 0 }
    }

    pub fn submit(&mut self, job: Job) {
        if self.sender.send(job).is_ok() {
            self.pending += 1;
        }
    }

    /// The window took one [`Outcome`].
    pub fn finished(&mut self) {
        self.pending = self.pending.saturating_sub(1);
    }

    /// Whether a job is running or waiting: the window must then stay, as the
    /// thread and the shell's dialogs depend on it.
    pub fn busy(&self) -> bool {
        self.pending > 0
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

fn item(path: &str) -> Result<IShellItem> {
    let path = wide(path);
    // SAFETY: a NUL-terminated path.
    unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>) }
}

/// The path of a file-system item.
fn path_of(item: &IShellItem) -> Option<String> {
    // SAFETY: a valid item; the string is the shell's, freed once read.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

/// Told by the shell of each item copied or moved: keeps what was made.
/// Lives on the operations thread, called from inside `PerformOperations`.
#[implement(IFileOperationProgressSink)]
struct Made {
    paths: Arc<Mutex<Vec<String>>>,
}

impl Made {
    /// The sink, and where it keeps what was made.
    fn create() -> (IFileOperationProgressSink, Arc<Mutex<Vec<String>>>) {
        let paths = Arc::new(Mutex::new(Vec::new()));
        let sink = Made {
            paths: paths.clone(),
        }
        .into();
        (sink, paths)
    }

    fn keep(&self, result: HRESULT, made: Ref<'_, IShellItem>) {
        // Skipped by the user, or left to another handler: nothing was made.
        if result.is_err()
            || result == COPYENGINE_S_USER_IGNORED
            || result == COPYENGINE_S_NOT_HANDLED
        {
            return;
        }
        if let (Some(path), Ok(mut paths)) = (made.as_ref().and_then(path_of), self.paths.lock()) {
            paths.push(path);
        }
    }
}

impl IFileOperationProgressSink_Impl for Made_Impl {
    fn PostCopyItem(
        &self,
        _flags: u32,
        _item: Ref<'_, IShellItem>,
        _dest: Ref<'_, IShellItem>,
        _name: &PCWSTR,
        result: HRESULT,
        made: Ref<'_, IShellItem>,
    ) -> Result<()> {
        self.keep(result, made);
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _flags: u32,
        _item: Ref<'_, IShellItem>,
        _dest: Ref<'_, IShellItem>,
        _name: &PCWSTR,
        result: HRESULT,
        made: Ref<'_, IShellItem>,
    ) -> Result<()> {
        self.keep(result, made);
        Ok(())
    }

    // The rest is not listened to.
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _result: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<'_, IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Runs one batch. `Ok(true)` if the user cancelled (reported by the shell
/// as an error or as "any operation aborted"). A copy or a move tells `made`
/// what it made.
fn run(owner: HWND, job: &Job, made: &IFileOperationProgressSink) -> Result<bool> {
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
        match job {
            Job::Copy { items, dest } => {
                let dest = item(dest)?;
                for path in items {
                    op.CopyItem(&item(path)?, &dest, PCWSTR::null(), made)?;
                }
            }
            Job::Move { items, dest } => {
                let dest = item(dest)?;
                for path in items {
                    op.MoveItem(&item(path)?, &dest, PCWSTR::null(), made)?;
                }
            }
            Job::Recycle(items) => {
                for path in items {
                    op.DeleteItem(&item(path)?, none)?;
                }
            }
            Job::Delete(items) => {
                for path in items {
                    op.DeleteItem(&item(path)?, none)?;
                }
            }
            Job::Rename { item: path, name } => {
                let name = wide(name);
                op.RenameItem(&item(path)?, PCWSTR(name.as_ptr()), none)?;
            }
            Job::NewFolder { dir, name } => {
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
        op.SetOperationFlags(flags_for(job, quiet))?;
        match op.PerformOperations() {
            Ok(()) => Ok(op.GetAnyOperationsAborted()?.as_bool()),
            Err(error) if error.code() == CANCELLED => Ok(true),
            Err(error) => Err(error),
        }
    }
}

/// The shell's flags for `job`; `quiet`: it is not to ask for confirmation.
///
/// A recycle keeps the shell's warning for what it cannot recycle (a network
/// share, many removable drives, an item larger than the bin): without it,
/// a quiet operation deletes such an item for good.
fn flags_for(job: &Job, quiet: bool) -> FILEOPERATION_FLAGS {
    let mut flags = match job {
        Job::Delete(_) => FILEOPERATION_FLAGS::default(),
        Job::NewFolder { .. } => FOF_NOCONFIRMMKDIR,
        Job::Recycle(_) => FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
        _ => FOF_ALLOWUNDO,
    };
    if quiet {
        flags |= FOF_NOCONFIRMATION;
    }
    flags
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
    let title = if permanent {
        "Delete permanently"
    } else {
        "Delete"
    };
    y_core::dialog::confirm_warning(owner, &confirmation(items, permanent), title)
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
    fn a_recycle_keeps_the_warning_for_what_cannot_be_recycled() {
        let recycle = flags_for(&Job::Recycle(Vec::new()), true);
        for flag in [FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING] {
            assert!(recycle.contains(flag));
        }
        // A permanent delete has been asked about already, or is not to be.
        let delete = flags_for(&Job::Delete(Vec::new()), true);
        assert_eq!(delete, FOF_NOCONFIRMATION);
    }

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
