//! *Properties* of several items at once: the shell's own dialog, with their
//! total size and shared attributes. One item goes through
//! `SHObjectProperties` instead (see the sidebar's commands).

use windows::Win32::UI::Shell::SHMultiFileProperties;

use super::dragdrop;

/// Opens the dialog for `paths`, which are in `dir`. It does not block: the
/// shell runs it on a thread of its own. The paths are parsed before that, on
/// this thread, as for a drag.
///
/// # Errors
///
/// What the shell says when the items cannot be parsed or the dialog opened.
pub fn of_several(dir: &str, paths: &[String]) -> Result<(), String> {
    let data = dragdrop::data_object(dir, paths)?;
    // SAFETY: a data object of the shell's, which keeps its own reference.
    unsafe { SHMultiFileProperties(&data, 0) }.map_err(|error| error.message())
}
