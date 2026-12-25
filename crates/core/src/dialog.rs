//! The common "Open" and "Save As" file dialogs, each as one blocking call
//! ([`open_files`], [`save_file`]), the yes/no question ([`confirm_warning`]) and the one before closing
//! ([`ask_save`]).
//!
//! ```ignore
//! let picked = open_files(Some(hwnd), &OpenOptions {
//!     title: Some("Choose a program"),
//!     filters: &[("Programs", "*.exe;*.lnk"), ("All files", "*.*")],
//!     multiple: true,
//!     ..Default::default()
//! })?;
//! ```
//!
//! Cancelling is not an error: it returns an empty list. The call runs a
//! modal loop on the calling thread, so it belongs on the UI thread, which
//! must already be in a COM apartment (a WinUI or Win32 GUI thread is); if
//! it is not, one is entered here.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_WARNING_ICON, TDCBF_CANCEL_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDNO, IDOK, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MB_YESNO,
    MB_YESNOCANCEL, MessageBoxW,
};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, Result, s, w};

/// `TaskDialogIndirect`'s signature.
pub type TaskDialog =
    unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

/// `TaskDialogIndirect`, looked up when needed rather than imported: only the
/// common controls the app's manifest asks for have it, and a program without
/// that manifest (a test's) would not even start with the import.
pub fn task_dialog() -> Option<TaskDialog> {
    // SAFETY: a system library, and a function of this signature.
    unsafe {
        let library = LoadLibraryW(w!("comctl32.dll")).ok()?;
        let function = GetProcAddress(library, s!("TaskDialogIndirect"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            TaskDialog,
        >(function))
    }
}

/// The answer to [`ask_save`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveChoice {
    Save,
    Discard,
    Cancel,
}

/// Asks whether to save before closing: **Save** (the default), **Don't
/// save** or **Cancel** (also Escape). A modal loop: call it from
/// [`crate::window::defer`]. Without the task dialog, a Yes/No/Cancel box.
pub fn ask_save(owner: HWND, question: &str, title: &str) -> SaveChoice {
    let (question, title) = (HSTRING::from(question), HSTRING::from(title));
    let answer = task_dialog().and_then(|dialog| {
        const SAVE: i32 = 100;
        const DISCARD: i32 = 101;
        let buttons = [
            TASKDIALOG_BUTTON {
                nButtonID: SAVE,
                pszButtonText: w!("&Save"),
            },
            TASKDIALOG_BUTTON {
                nButtonID: DISCARD,
                pszButtonText: w!("Do&n't save"),
            },
        ];
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: owner,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
            dwCommonButtons: TDCBF_CANCEL_BUTTON,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            Anonymous1: TASKDIALOGCONFIG_0 {
                pszMainIcon: TD_WARNING_ICON,
            },
            pszMainInstruction: PCWSTR(question.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: SAVE,
            ..Default::default()
        };
        let mut button = 0;
        // SAFETY: every pointer of the configuration lives until it returns.
        let shown = unsafe {
            dialog(
                &config,
                &mut button,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        shown.is_ok().then_some(match button {
            SAVE => SaveChoice::Save,
            DISCARD => SaveChoice::Discard,
            _ => SaveChoice::Cancel,
        })
    });
    answer.unwrap_or_else(|| {
        // SAFETY: the strings outlive the call.
        let box_answer = unsafe {
            MessageBoxW(
                Some(owner),
                &question,
                &title,
                MB_YESNOCANCEL | MB_ICONWARNING,
            )
        };
        match box_answer {
            IDYES => SaveChoice::Save,
            IDNO => SaveChoice::Discard,
            IDCANCEL => SaveChoice::Cancel,
            _ => SaveChoice::Cancel,
        }
    })
}

/// Asks a yes/no question in a modal message box over `owner`, with the
/// warning icon and **No** as the default button (it guards a loss). `true`
/// on Yes. The box runs its own message loop on this thread.
pub fn confirm_warning(owner: HWND, text: &str, title: &str) -> bool {
    let (text, title) = (HSTRING::from(text), HSTRING::from(title));
    // SAFETY: the strings outlive the call; a modal box over a window of ours.
    let answer = unsafe {
        MessageBoxW(
            Some(owner),
            &text,
            &title,
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    answer == IDYES
}

/// The answer to [`ask_open_with`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenChoice {
    /// Open it with the program proposed.
    Open,
    /// Let the user pick the program (Windows' own chooser).
    Choose,
    Cancel,
}

/// Asks whether to open a file with the program proposed: **Open** (the
/// default), **Choose program…** (with `choose`: the chooser takes one file) or
/// **Cancel** (also Escape). A modal loop:
/// call it from [`crate::window::defer`]. Without the task dialog, a
/// Yes/No/Cancel box (Yes opens, No chooses).
pub fn ask_open_with(owner: HWND, question: &str, title: &str, choose: bool) -> OpenChoice {
    let (question, title) = (HSTRING::from(question), HSTRING::from(title));
    let answer = task_dialog().and_then(|dialog| {
        const OPEN: i32 = 100;
        const CHOOSE: i32 = 101;
        let buttons = [
            TASKDIALOG_BUTTON {
                nButtonID: OPEN,
                pszButtonText: w!("&Open"),
            },
            TASKDIALOG_BUTTON {
                nButtonID: CHOOSE,
                pszButtonText: w!("&Choose program…"),
            },
        ];
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: owner,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
            dwCommonButtons: TDCBF_CANCEL_BUTTON,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            pszMainInstruction: PCWSTR(question.as_ptr()),
            cButtons: if choose { 2 } else { 1 },
            pButtons: buttons.as_ptr(),
            nDefaultButton: OPEN,
            ..Default::default()
        };
        let mut button = 0;
        // SAFETY: every pointer of the configuration lives until it returns.
        let shown = unsafe {
            dialog(
                &config,
                &mut button,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        shown.is_ok().then_some(match button {
            OPEN => OpenChoice::Open,
            CHOOSE => OpenChoice::Choose,
            _ => OpenChoice::Cancel,
        })
    });
    answer.unwrap_or_else(|| {
        // SAFETY: the strings outlive the call.
        let box_answer = unsafe {
            MessageBoxW(
                Some(owner),
                &question,
                &title,
                if choose { MB_YESNOCANCEL } else { MB_OKCANCEL },
            )
        };
        match box_answer {
            IDYES | IDOK => OpenChoice::Open,
            IDNO => OpenChoice::Choose,
            _ => OpenChoice::Cancel,
        }
    })
}

/// What to ask for. All optional.
#[derive(Default)]
pub struct OpenOptions<'a> {
    pub title: Option<&'a str>,
    /// `(label, pattern)` pairs, e.g. `("Programs", "*.exe;*.lnk")`. The
    /// first is the one selected. Empty: the dialog's own "All files".
    pub filters: &'a [(&'a str, &'a str)],
    /// The folder it opens in, if it exists.
    pub start_folder: Option<&'a Path>,
    pub multiple: bool,
    /// Choose folders instead of files (`filters` do not apply).
    pub pick_folders: bool,
}

/// Shows the dialog and returns the chosen paths, in the order the dialog
/// lists them; empty when cancelled.
pub fn open_files(owner: Option<HWND>, options: &OpenOptions<'_>) -> Result<Vec<PathBuf>> {
    crate::com::ensure_apartment();

    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };

    let mut flags = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST;
    if options.pick_folders {
        flags = (flags & !FOS_FILEMUSTEXIST) | FOS_PICKFOLDERS;
    }
    if options.multiple {
        flags |= FOS_ALLOWMULTISELECT;
    }
    unsafe { dialog.SetOptions(flags)? };

    if let Some(title) = options.title {
        unsafe { dialog.SetTitle(&HSTRING::from(title))? };
    }

    // The strings must outlive `Show`; the spec array only borrows them.
    let names: Vec<HSTRING> = options
        .filters
        .iter()
        .map(|(name, _)| HSTRING::from(*name))
        .collect();
    let patterns: Vec<HSTRING> = options
        .filters
        .iter()
        .map(|(_, pattern)| HSTRING::from(*pattern))
        .collect();
    if !names.is_empty() && !options.pick_folders {
        let specs: Vec<COMDLG_FILTERSPEC> = names
            .iter()
            .zip(&patterns)
            .map(|(name, pattern)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            })
            .collect();
        unsafe {
            dialog.SetFileTypes(&specs)?;
            dialog.SetFileTypeIndex(1)?;
        }
    }

    if let Some(folder) = options.start_folder.filter(|folder| folder.is_dir()) {
        let item: Result<IShellItem> =
            unsafe { SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None) };
        if let Ok(item) = item {
            unsafe { dialog.SetFolder(&item)? };
        }
    }

    match unsafe { dialog.Show(owner) } {
        Ok(()) => {}
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    }

    let results = unsafe { dialog.GetResults()? };
    let count = unsafe { results.GetCount()? };
    let mut paths = Vec::with_capacity(count as usize);
    for index in 0..count {
        let item = unsafe { results.GetItemAt(index)? };
        let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
        paths.push(PathBuf::from(
            unsafe { name.to_string() }.unwrap_or_default(),
        ));
        unsafe { CoTaskMemFree(Some(name.0.cast())) };
    }
    Ok(paths)
}

/// Shows the "Save As" dialog, which asks before an existing file is chosen,
/// with `name` proposed in `folder`. `None` when cancelled.
pub fn save_file(
    owner: Option<HWND>,
    folder: Option<&Path>,
    name: &str,
) -> Result<Option<PathBuf>> {
    save(owner, folder, name, None)
}

/// As [`save_file`], for one type of file: `(label, extension)`, the extension
/// without its dot, which is added to a name typed without one.
///
/// # Errors
///
/// The dialog cannot be shown.
pub fn save_file_of_type(
    owner: Option<HWND>,
    folder: Option<&Path>,
    name: &str,
    kind: (&str, &str),
) -> Result<Option<PathBuf>> {
    save(owner, folder, name, Some(kind))
}

fn save(
    owner: Option<HWND>,
    folder: Option<&Path>,
    name: &str,
    kind: Option<(&str, &str)>,
) -> Result<Option<PathBuf>> {
    crate::com::ensure_apartment();

    // SAFETY: the dialog is used on this thread only; the strings outlive the
    // calls, and the name returned is freed here.
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetFileName(&HSTRING::from(name))?;
        if let Some((label, extension)) = kind {
            let label = HSTRING::from(label);
            let pattern = HSTRING::from(format!("*.{extension}"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(label.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            }])?;
            dialog.SetDefaultExtension(&HSTRING::from(extension))?;
        }
        if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
            let item: Result<IShellItem> =
                SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None);
            if let Ok(item) = item {
                dialog.SetFolder(&item)?;
            }
        }
        match dialog.Show(owner) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(error) => return Err(error),
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(name.to_string().unwrap_or_default());
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(path))
    }
}
