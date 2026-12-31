//! Asking the shell to open something — the `ShellExecute` calls the
//! applications need for "open this file/folder/program", and starting a
//! program with its own arguments, kept here so an application crate that
//! forbids `unsafe` (the config apps) can still do it.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    STARTUPINFOW,
};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_COMMAND, ASSOCSTR_DDECOMMAND, ASSOCSTR_DELEGATEEXECUTE,
    ASSOCSTR_EXECUTABLE, AssocQueryStringW, SEE_MASK_FLAG_LOG_USAGE, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::Shell::{
    OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SHOP_FILEPATH, SHObjectProperties,
    SHOpenWithDialog,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

/// `ShellExecute`'s "open" on `path`: runs an executable, opens a folder in
/// Explorer, or opens a file with whatever is registered for it. Fire and
/// forget — if nothing can open it, the shell shows its own message.
pub fn open(path: &Path) {
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: every argument is a valid, NUL-terminated wide string or null,
    // and the call does not retain any of them.
    unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
}

/// Windows' *Open with* dialog for the file `path`, over `owner`: it opens the
/// file with what is chosen. Modal, with its own message loop: not to be
/// called from inside a message.
///
/// # Errors
///
/// The shell's error; the dialog closed with nothing chosen is one too.
pub fn open_with(owner: HWND, path: &Path) -> Result<()> {
    let file = HSTRING::from(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION,
    };
    // SAFETY: the structure and its name live through the call.
    unsafe { SHOpenWithDialog(Some(owner), &info) }
}

/// The shell's *Properties* dialog for the file or folder `path`, over `owner`.
/// It does not block: the shell runs it on a thread of its own, and resolves
/// the path there (a share that is away does not hold the window up). The
/// shell's property pages, other programs' among them, are loaded in this
/// process and stay.
pub fn properties(owner: HWND, path: &Path) {
    crate::com::ensure_apartment();
    let path = HSTRING::from(path);
    // SAFETY: a NUL-terminated path the shell copies before returning. On
    // failure the shell has nothing to show and there is nothing to do.
    let _ = unsafe { SHObjectProperties(Some(owner), SHOP_FILEPATH, &path, None) };
}

/// Opens Explorer on the folder holding `path`, with `path` selected — "show
/// me where this is". Fire and forget, like [`open`].
pub fn reveal(path: &Path) {
    let argument = HSTRING::from(format!("/select,\"{}\"", path.display()));
    // SAFETY: as in `open`.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            &argument,
            None,
            SW_SHOWNORMAL,
        )
    };
}

/// Shows Windows' own "How do you want to open this file?" chooser for
/// `path` (the `openas` verb). Fire and forget, like [`open`].
pub fn choose_program(path: &Path) {
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: as in `open`.
    unsafe { ShellExecuteW(None, w!("openas"), &file, None, None, SW_SHOWNORMAL) };
}

/// Whether Windows has a program registered for the extension `extension`
/// (written without its dot): what `open` would run rather than ask about.
pub fn has_association(extension: &str) -> bool {
    let name = HSTRING::from(format!(".{extension}"));
    let mut length = 0u32;
    // SAFETY: only the length is asked for (no buffer); `name` is a valid,
    // NUL-terminated wide string.
    let sized = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_EXECUTABLE,
            &name,
            PCWSTR::null(),
            None,
            &mut length,
        )
    };
    // Without the flag Windows answers `OpenWith.exe` (its chooser) for an
    // extension it has no program for. S_FALSE is "this is the length
    // needed"; an error is no association.
    sized.is_ok() && length > 1
}

/// A part of what Windows has registered to open an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Association {
    /// The command line, `%1` and the like not replaced.
    Command,
    /// The COM handler the shell calls instead of the command line.
    DelegateExecute,
    /// What is sent to a running program through DDE.
    Dde,
}

/// What Windows has for "open" on the extension `extension` (written without
/// its dot), if anything.
pub fn association(extension: &str, kind: Association) -> Option<String> {
    let name = HSTRING::from(format!(".{extension}"));
    let kind = match kind {
        Association::Command => ASSOCSTR_COMMAND,
        Association::DelegateExecute => ASSOCSTR_DELEGATEEXECUTE,
        Association::Dde => ASSOCSTR_DDECOMMAND,
    };
    let mut buffer = [0u16; 2048];
    let mut length = buffer.len() as u32;
    // SAFETY: `name` is a valid wide string; the buffer's length goes with it.
    let done = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            kind,
            &name,
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
    };
    // `length` counts the NUL; a longer answer is an error.
    (done.is_ok() && length > 1).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}

/// Whether Windows is told that the user started a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// Counted in Windows' own lists (the Start menu's frequent programs,
    /// the "recent" lists).
    Logged,
    /// Not counted: a launch the user did not ask for.
    Unlogged,
}

/// How [`execute`] runs a program.
#[derive(Clone, Copy, Debug)]
pub struct Execute<'a> {
    /// The program, document or folder to open.
    pub target: &'a str,
    /// The command line after the program, if any.
    pub arguments: Option<&'a str>,
    /// The working directory, if not the caller's.
    pub directory: Option<&'a str>,
    /// Ask for administrator rights (the shell shows the UAC prompt).
    pub elevate: bool,
    /// Whether Windows is told about the launch.
    pub usage: Usage,
}

/// Runs `request` through `ShellExecuteEx` and returns once it has started.
///
/// # Errors
///
/// The shell's error: not found, access denied, the UAC prompt refused.
pub fn execute(owner: HWND, request: &Execute<'_>) -> Result<()> {
    let target = HSTRING::from(request.target);
    let arguments = request.arguments.map(HSTRING::from);
    let directory = request.directory.map(HSTRING::from);
    let verb = request.elevate.then(|| HSTRING::from("runas"));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Gives us the process handle so we can close it: without this flag
        // the shell closes it itself and `info.hProcess` is unusable.
        fMask: match request.usage {
            Usage::Logged => SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_LOG_USAGE,
            Usage::Unlogged => SEE_MASK_NOCLOSEPROCESS,
        },
        hwnd: owner,
        lpVerb: pcwstr(verb.as_ref()),
        lpFile: PCWSTR(target.as_ptr()),
        lpParameters: pcwstr(arguments.as_ref()),
        lpDirectory: pcwstr(directory.as_ref()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    // SAFETY: `info` and the strings it points to outlive the call.
    unsafe { ShellExecuteExW(&mut info) }?;
    if !info.hProcess.is_invalid() {
        let _ = unsafe { CloseHandle(info.hProcess) };
    }
    Ok(())
}

/// Starts `program` with `CreateProcess`: no shell, so no verbs, no file
/// associations and no UAC prompt; `program` is an executable path.
///
/// # Errors
///
/// `CreateProcess`'s error: not found, not an executable, access denied.
pub fn spawn(program: &str, arguments: Option<&str>, directory: Option<&str>) -> Result<()> {
    let mut command_line = format!("\"{program}\"");
    if let Some(arguments) = arguments {
        command_line.push(' ');
        command_line.push_str(arguments);
    }
    spawn_line(crate::text::wide(&command_line), directory)
}

/// [`spawn`] with the command line already built (wide, NUL-terminated).
pub(crate) fn spawn_line(mut command_line: Vec<u16>, directory: Option<&str>) -> Result<()> {
    // CreateProcessW may write into this buffer (it can rewrite argv[0] in
    // place), so it has to be an owned, mutable buffer, not a borrowed HSTRING.
    let directory = directory.map(HSTRING::from);
    let startup_info = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process_info = PROCESS_INFORMATION::default();

    // SAFETY: the buffer, the directory and both structures outlive the call.
    unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(CREATE_UNICODE_ENVIRONMENT.0),
            None,
            pcwstr(directory.as_ref()),
            &startup_info,
            &mut process_info,
        )?;
    }
    let _ = unsafe { CloseHandle(process_info.hProcess) };
    let _ = unsafe { CloseHandle(process_info.hThread) };
    Ok(())
}

fn pcwstr(value: Option<&HSTRING>) -> PCWSTR {
    value.map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr()))
}

/// The file `name` in the running program's folder, if it is there: an
/// application's settings app, which ships beside it.
pub fn beside_us(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(name)).filter(|file| file.is_file())
}

/// Where the program called `name` (`notepad.exe`, `services.msc`) is, found
/// the way a launch would: the application's folder, the system folders, then
/// `PATH`. `None` if it is not found, or if `name` is too long for a path.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let name = HSTRING::from(name);
    let mut buffer = [0u16; 520];
    // SAFETY: `name` is a valid wide string; the buffer is ours and its length
    // is passed with it.
    let length = unsafe {
        SearchPathW(
            PCWSTR::null(),
            &name,
            PCWSTR::null(),
            Some(&mut buffer),
            None,
        )
    } as usize;
    (length > 0 && length < buffer.len())
        .then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// Keeps what the user copies from outliving a WinUI window the wrong way.
///
/// A WinUI `TextBox` copies lazily: the clipboard holds a data object that
/// calls back into the application when something pastes. If the process
/// ends while it is still there, the callback has nowhere to land — the
/// process stalls for some seconds after its window closes and then ends
/// with an access violation (`0xc0000005`). Flushing at exit does not help:
/// by then the runtime that would answer the callback is already gone, and
/// the flush is what stalls.
///
/// So the data is rendered *when it is copied*, while the window is alive:
/// this subscribes to the clipboard's change event and calls
/// `Clipboard.Flush` from it. Nothing lazy is left at exit. Dropping the
/// value unsubscribes.
///
/// Create it once the UI runtime is up — in the main component's `create`.
pub struct ClipboardFlusher {
    token: i64,
}

impl ClipboardFlusher {
    /// `None` if the clipboard events can't be subscribed to (no runtime
    /// yet, say): the application still works, and only keeps the old
    /// behaviour at exit.
    pub fn start() -> Option<Self> {
        use windows::ApplicationModel::DataTransfer::Clipboard;
        use windows::Foundation::EventHandler;

        let handler = EventHandler::<windows::core::IInspectable>::new(|_, _| {
            // Fails, harmlessly, when the change was another program's.
            let _ = Clipboard::Flush();
            Ok(())
        });
        Clipboard::ContentChanged(&handler)
            .ok()
            .map(|token| Self { token })
    }
}

impl Drop for ClipboardFlusher {
    fn drop(&mut self) {
        use windows::ApplicationModel::DataTransfer::Clipboard;
        let _ = Clipboard::RemoveContentChanged(self.token);
    }
}

#[cfg(test)]
mod tests {
    use super::find_program;

    #[test]
    fn a_system_program_is_found_by_its_bare_name() {
        let found = find_program("notepad.exe").expect("notepad is on every Windows");
        assert!(found.is_absolute(), "{found:?}");
        assert!(found.ends_with("notepad.exe"), "{found:?}");
        assert!(found.is_file());
    }

    #[test]
    fn a_program_that_does_not_exist_is_not_found() {
        assert_eq!(find_program("no-such-program-ypo-lite.exe"), None);
    }
}

#[cfg(test)]
mod association_tests {
    use super::has_association;

    #[test]
    fn windows_has_a_program_for_txt_and_none_for_an_invented_extension() {
        assert!(has_association("txt"));
        assert!(!has_association("no-such-extension-ypo-lite"));
    }
}
