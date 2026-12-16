//! One process (phase 4, slice 3, D8): a second `y-plore [folder]` finds a
//! running y-plore of the same executable (a window of our class, whose
//! process runs the same file: a portable copy and an installed one, or a
//! debug and a release build, stay apart), hands it the folder as
//! `WM_COPYDATA` and exits. The running process opens it where
//! `<instance open>` says ([`where_to`]); the window that gets it comes to
//! the front.
//!
//! `--stats` and `--config` keep a process of their own: the first measures
//! its own process, the second asks for another configuration. If the
//! running process does not answer (hung, or of a higher integrity level,
//! which blocks the message), the second start runs on its own.

use windows::Win32::Foundation::LPARAM;
use y_core::single_instance;
use y_plore::settings::InstanceOpen;

use crate::ui::toplevel::CLASS;

/// `COPYDATASTRUCT::dwData` of a folder handed over ("YPLO"); the data is
/// the folder in UTF-8, empty for none.
const OPEN_MAGIC: usize = 0x5950_4C4F;
/// How long the second start waits for the running process.
const SEND_TIMEOUT_MS: u32 = 3000;

/// Where a folder handed over opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// A new tab of the most recently active window.
    NewTab,
    /// A new window (beside the most recently active one).
    NewWindow,
}

/// Where a second start's folder opens, by `<instance open>` and the
/// windows open; a start without a folder opens a window, as Ctrl+N.
pub fn where_to(open: InstanceOpen, windows: usize, folder_given: bool) -> Where {
    match (folder_given, open) {
        (false, _) | (true, InstanceOpen::Window) => Where::NewWindow,
        (true, InstanceOpen::Tab) => Where::NewTab,
        (true, InstanceOpen::Auto) if windows <= 1 => Where::NewTab,
        (true, InstanceOpen::Auto) => Where::NewWindow,
    }
}

/// Whether this start keeps a process of its own whatever runs already.
pub fn own_process() -> bool {
    std::env::args().skip(1).any(|a| {
        ["--stats", "--config"]
            .iter()
            .any(|own| a.eq_ignore_ascii_case(own))
    })
}

/// Hands `folder` (or none) to a running y-plore: whether it took it (this
/// process then has nothing left to do).
pub fn hand_over(folder: Option<&str>) -> bool {
    single_instance::window_of_this_program(CLASS).is_some_and(|target| {
        let text = folder.unwrap_or("");
        single_instance::send_data(target, OPEN_MAGIC, text.as_bytes(), SEND_TIMEOUT_MS)
    })
}

/// The folder handed over by a second start, if this `WM_COPYDATA` is one:
/// `Some(None)` for a start without a folder.
///
/// # Safety
/// `lparam` is the `lParam` of a `WM_COPYDATA` being handled.
pub unsafe fn received(lparam: LPARAM) -> Option<Option<String>> {
    // SAFETY: as the caller says.
    let bytes = unsafe { single_instance::received_data(lparam, OPEN_MAGIC) }?;
    Some(
        String::from_utf8(bytes)
            .ok()
            .filter(|folder| !folder.is_empty()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;

    #[test]
    fn auto_opens_a_tab_in_a_lone_window_and_a_window_beside_several() {
        assert_eq!(where_to(InstanceOpen::Auto, 1, true), Where::NewTab);
        assert_eq!(where_to(InstanceOpen::Auto, 3, true), Where::NewWindow);
        assert_eq!(where_to(InstanceOpen::Tab, 3, true), Where::NewTab);
        assert_eq!(where_to(InstanceOpen::Window, 1, true), Where::NewWindow);
    }

    #[test]
    fn a_start_without_a_folder_opens_a_window() {
        for open in [InstanceOpen::Auto, InstanceOpen::Tab, InstanceOpen::Window] {
            assert_eq!(where_to(open, 1, false), Where::NewWindow);
        }
    }

    #[test]
    fn a_folder_survives_the_trip_through_copydata() {
        let text = r"C:\Dev\R&D é";
        let data = COPYDATASTRUCT {
            dwData: OPEN_MAGIC,
            cbData: text.len() as u32,
            lpData: text.as_ptr() as _,
        };
        let lparam = LPARAM(&data as *const COPYDATASTRUCT as isize);
        // SAFETY: a COPYDATASTRUCT of ours, alive for the call.
        assert_eq!(unsafe { received(lparam) }, Some(Some(text.to_string())));
        let empty = COPYDATASTRUCT {
            dwData: OPEN_MAGIC,
            cbData: 0,
            lpData: std::ptr::null_mut(),
        };
        let lparam = LPARAM(&empty as *const COPYDATASTRUCT as isize);
        // SAFETY: as above.
        assert_eq!(unsafe { received(lparam) }, Some(None));
        let other = COPYDATASTRUCT {
            dwData: 1,
            cbData: 0,
            lpData: std::ptr::null_mut(),
        };
        let lparam = LPARAM(&other as *const COPYDATASTRUCT as isize);
        // SAFETY: as above.
        assert_eq!(
            unsafe { received(lparam) },
            None,
            "not ours: carried tabs, say"
        );
    }
}
