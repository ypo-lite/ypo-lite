//! Launching an `App` node.
//!
//! Three routes, chosen the same way PortAL's `launch.cpp` chose them:
//! `CreateProcessW` by default, `ShellExecuteExW` when `shell`/`elevate`
//! asks for it (elevation only works through the shell — `"runas"` as the
//! verb — never through `CreateProcessW` directly), and
//! `IApplicationActivationManager::ActivateApplication` for a Store/RT
//! `app_id` instead of an `exe`.
//!
//! A launch the user asked for is also **told to Windows** ([`Usage::Logged`]),
//! so it lands in the history search reads ([`crate::search::history`]) and in
//! the Start menu's own lists. A program gets there by
//! `SEE_MASK_FLAG_LOG_USAGE`, which only `ShellExecuteExW` has, so a logged
//! launch takes the shell route, and a Store app its `shell:AppsFolder` address
//! rather than the activation manager. A file gets there by
//! `y_core::recent::add_file`. An explicit `shell="false"` means the app wants
//! the direct route: it is respected, and so it is not recorded.
//!
//! `%clipboard%`/`%clipboards%` are expanded here, and only here — see
//! `y_pop::variables`'s module doc for why `y_pop::config` deliberately
//! leaves them untouched: the clipboard's contents at config-load time are
//! not what the user wants pasted when they actually pick the item, minutes
//! or hours later.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, IApplicationActivationManager,
};
use windows::core::{HSTRING, Result};

use y_core::{clipboard, com, shell};

use crate::model::App;
use crate::variables::{self, Variable};

/// Whether a launch goes into Windows's history.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Usage {
    /// Not something the user asked for just now (`start`/`exit` events),
    /// `history="false"`, or asked not to be recorded this once.
    Silent,
    /// Recorded, unless the app says `shell="false"`.
    Logged,
    /// Recorded whatever the app says, through the shell: the user asked for
    /// it, this once.
    Forced,
}

/// Extensions of what Windows does not list among recent files: programs, and
/// shortcuts, whose target it would have to be told about instead.
const NOT_DOCUMENTS: [&str; 6] = ["exe", "com", "bat", "cmd", "msc", "lnk"];

/// Starts `app`: through the shell when it asks for it, is elevated or is
/// recorded in Windows' history ([`Usage`]), through `CreateProcess` otherwise,
/// and a Store app by its id.
///
/// # Errors
///
/// Whatever Windows says: not found, access denied, the elevation refused.
pub fn launch(hwnd: HWND, app: &App, usage: Usage) -> Result<()> {
    let logged = logs(app, usage);
    if let Some(app_id) = &app.app_id {
        if logged {
            return open_item(hwnd, &format!(r"shell:AppsFolder\{app_id}"), false, true);
        }
        return launch_packaged(app_id);
    }

    let exe = expand_lazy(app.exe.as_deref().unwrap_or_default());
    let param = app.param.as_deref().map(expand_lazy);
    let path = app.path.as_deref().map(expand_lazy);

    if app.shell == Some(true) || app.elevate || logged {
        shell::execute(
            hwnd,
            &shell::Execute {
                target: &exe,
                arguments: param.as_deref(),
                directory: path.as_deref(),
                elevate: app.elevate,
                usage: shell_usage(logged),
            },
        )?;
    } else {
        shell::spawn(&exe, param.as_deref(), path.as_deref())?;
    }
    if logged && is_document(&exe) {
        y_core::recent::add_file(Path::new(&exe));
    }
    Ok(())
}

/// Whether launching `app` this way tells Windows.
fn logs(app: &App, usage: Usage) -> bool {
    match usage {
        Usage::Silent => false,
        Usage::Logged => app.shell != Some(false),
        Usage::Forced => true,
    }
}

/// Opens `target` (a path, or an address such as `shell:AppsFolder\…`) through
/// the shell, telling Windows if `logged`. For the items of the history, which
/// are no [`App`].
///
/// # Errors
///
/// Whatever Windows says: not found, access denied, the elevation refused.
pub fn open_item(hwnd: HWND, target: &str, elevate: bool, logged: bool) -> Result<()> {
    shell::execute(
        hwnd,
        &shell::Execute {
            target,
            arguments: None,
            directory: None,
            elevate,
            usage: shell_usage(logged),
        },
    )
}

fn shell_usage(logged: bool) -> shell::Usage {
    if logged {
        shell::Usage::Logged
    } else {
        shell::Usage::Unlogged
    }
}

/// Whether `file` is something Windows lists among recent files: not a
/// program, and not an address (`https://…`, `mailto:…`), which is no file.
fn is_document(file: &str) -> bool {
    let address = file
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme.len() > 1);
    !address
        && !Path::new(file).extension().is_some_and(|extension| {
            NOT_DOCUMENTS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// Expands `%clipboard%`/`%clipboards%` — the one pair of tokens
/// `y_pop::config` deliberately leaves untouched at load time; everything
/// else in `text` was already resolved when the tree was parsed. Reads the
/// clipboard only when a launch actually asks for it, not on every launch.
fn expand_lazy(text: &str) -> String {
    if !text.contains("%clipboard") {
        return text.to_owned();
    }
    let variables = [
        Variable {
            name: "clipboard".to_owned(),
            value: clipboard_text(false),
        },
        Variable {
            name: "clipboards".to_owned(),
            value: clipboard_text(true),
        },
    ];
    // Nothing else is left to resolve at launch time — everything but
    // %clipboard%/%clipboards% was already expanded when the tree was
    // parsed — so there is no builtins fallback to plug in here.
    variables::expand(text, &variables, &mut Vec::new())
}

/// The clipboard's text, or the path(s) of the file(s) on it — PortAL's own
/// behaviour (see `docs/portal-analysis.md`): a single path when
/// `all_files` is false (only the first, when several are copied), every
/// path space-separated when it is true. Empty on any failure — a launch
/// that can't read the clipboard should still happen, just without that
/// argument, rather than not happen at all.
fn clipboard_text(all_files: bool) -> String {
    let files = clipboard::files();
    if files.is_empty() {
        return clipboard::text().unwrap_or_default();
    }
    let take = if all_files { files.len() } else { 1 };
    files[..take]
        .iter()
        .map(|file| file.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Activates a Store/RT app by its `app_id`. The thread's COM apartment is
/// made by [`y_core::com::ensure_apartment`] and kept, as everywhere else.
fn launch_packaged(app_id: &str) -> Result<()> {
    com::ensure_apartment();
    // SAFETY: the class and interface are the shell's own; no pointers.
    let manager = unsafe {
        CoCreateInstance::<_, IApplicationActivationManager>(
            &ApplicationActivationManager,
            None,
            CLSCTX_LOCAL_SERVER,
        )?
    };
    // SAFETY: the strings live through the call.
    unsafe { manager.ActivateApplication(&HSTRING::from(app_id), &HSTRING::new(), AO_NONE) }?;
    Ok(())
}
