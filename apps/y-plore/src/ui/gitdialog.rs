//! The dialog that asks to trust a repository: a Windows task dialog saying
//! what `y_plore::vcs::ask` wrote. **Cancel is the default button**, so Enter
//! never trusts. A modal loop: call it from `window::defer`.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_WARNING_ICON, TDCBF_CANCEL_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW, TDF_SIZE_TO_CONTENT,
    TDF_VERIFICATION_FLAG_CHECKED,
};
use windows::Win32::UI::WindowsAndMessaging::IDCANCEL;
use windows::core::{BOOL, HRESULT, PCWSTR, s, w};
use y_core::window::wide;
use y_plore::vcs::ask::Question;

const TRUST: i32 = 100;
const THIS_ONLY: i32 = 200;
const WITH_PARENT: i32 = 201;

/// The user said yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// The parent folder offered, with all under it, was chosen.
    pub parent: bool,
    /// Show git there by default.
    pub show: bool,
}

type TaskDialog =
    unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

/// `TaskDialogIndirect`, looked up when needed rather than imported: only the
/// common controls the app's manifest asks for have it, and a program without
/// that manifest (a test's) would not even start with the import.
fn task_dialog() -> Option<TaskDialog> {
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

/// Asks. `None`: no (or the dialog could not be shown).
pub fn ask(owner: HWND, question: &Question) -> Option<Answer> {
    let dialog = task_dialog()?;
    let heading = wide(&question.heading);
    let text = wide(&question.text);
    let trust = wide("Trust");
    let this_only = wide("This repository only");
    let parent = question
        .parent
        .as_ref()
        .map(|parent| wide(&format!("{parent} and all its subfolders")));
    let buttons = [TASKDIALOG_BUTTON {
        nButtonID: TRUST,
        pszButtonText: PCWSTR(trust.as_ptr()),
    }];
    let mut radios = vec![TASKDIALOG_BUTTON {
        nButtonID: THIS_ONLY,
        pszButtonText: PCWSTR(this_only.as_ptr()),
    }];
    if let Some(parent) = &parent {
        radios.push(TASKDIALOG_BUTTON {
            nButtonID: WITH_PARENT,
            pszButtonText: PCWSTR(parent.as_ptr()),
        });
    }

    // Decided here: the structure is packed, so a field of it cannot be
    // changed in place afterwards.
    let mut flags =
        TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW | TDF_SIZE_TO_CONTENT;
    if question.can_trust {
        flags |= TDF_VERIFICATION_FLAG_CHECKED;
    }

    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: flags,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: w!("y-plore — Git"),
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: TD_WARNING_ICON,
        },
        pszMainInstruction: PCWSTR(heading.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        nDefaultButton: IDCANCEL.0,
        ..Default::default()
    };
    if question.can_trust {
        config.cButtons = buttons.len() as u32;
        config.pButtons = buttons.as_ptr();
        config.cRadioButtons = radios.len() as u32;
        config.pRadioButtons = radios.as_ptr();
        config.nDefaultRadioButton = THIS_ONLY;
        config.pszVerificationText = w!("Show Git here by default");
    }

    let (mut button, mut radio, mut checked) = (0, 0, BOOL(0));
    // SAFETY: every pointer of the configuration lives until it returns.
    let result = unsafe { dialog(&config, &mut button, &mut radio, &mut checked) };
    (result.is_ok() && question.can_trust && button == TRUST).then(|| Answer {
        parent: radio == WITH_PARENT,
        show: checked.as_bool(),
    })
}
