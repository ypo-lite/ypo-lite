//! The menu, its keys (all with `Ctrl`: letters alone are type-ahead), and
//! what each command does.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ADD, VK_OEM_MINUS, VK_OEM_PLUS, VK_SUBTRACT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DrawMenuBar, HMENU, MB_OK, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MessageBoxW, SetMenu,
};
use windows::core::{HSTRING, PCWSTR, w};
use y_plore::ui::wide;

use crate::control::{self, with};
use crate::groups::Key;
use crate::order::{Folders, SortKey};
use crate::report;
use crate::settings::Layout;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Layout(Layout),
    Bigger,
    Smaller,
    Density,
    Theme,
    Sort(SortKey),
    Direction,
    Folders(Folders),
    NextFolders,
    Group(Key),
    NextGroup,
    FoldAll,
    UnfoldAll,
    SelectAll,
    Rename,
    Report,
}

const TITLES: [&str; 4] = ["&View", "&Sort", "&Group by", "&Try"];

/// Each entry: its menu, its command, its label. The id is the place, from 1.
fn entries() -> Vec<(usize, Command, String)> {
    let mut entries: Vec<(usize, Command, &str)> = vec![
        (0, Command::Layout(Layout::Details), "Details\tCtrl+1"),
        (0, Command::Layout(Layout::Content), "Content\tCtrl+2"),
        (0, Command::Layout(Layout::Grid), "Grid\tCtrl+3"),
        (0, Command::Layout(Layout::List), "List\tCtrl+4"),
        (0, Command::Bigger, "Bigger\tCtrl++"),
        (0, Command::Smaller, "Smaller\tCtrl+-"),
        (0, Command::Density, "Compact or normal\tCtrl+D"),
        (0, Command::Theme, "Light or dark\tCtrl+T"),
        (1, Command::Sort(SortKey::Name), "Name"),
        (1, Command::Sort(SortKey::Modified), "Date modified"),
        (1, Command::Sort(SortKey::Type), "Type"),
        (1, Command::Sort(SortKey::Size), "Size"),
        (1, Command::Direction, "The other direction"),
    ];
    entries.extend(
        Folders::ALL
            .into_iter()
            .map(|f| (1, Command::Folders(f), f.name())),
    );
    entries.push((1, Command::NextFolders, "Folders: next setting\tCtrl+O"));
    entries.extend(
        Key::ALL
            .into_iter()
            .map(|key| (2, Command::Group(key), key.name())),
    );
    entries.extend([
        (2, Command::NextGroup, "Next\tCtrl+G"),
        (2, Command::FoldAll, "Fold all"),
        (2, Command::UnfoldAll, "Unfold all"),
        (3, Command::SelectAll, "Select all\tCtrl+A"),
        (3, Command::Rename, "Rename box\tF2"),
        (3, Command::Report, "Report\tCtrl+I"),
    ]);
    entries
        .into_iter()
        .map(|(menu, command, label)| (menu, command, label.to_string()))
        .collect()
}

pub fn of_id(id: usize) -> Option<Command> {
    entries().get(id.checked_sub(1)?).map(|entry| entry.1)
}

/// The command of a key pressed with `Ctrl`.
pub fn of_key(key: u16) -> Option<Command> {
    Some(match u8::try_from(key).ok() {
        _ if key == VK_OEM_PLUS.0 || key == VK_ADD.0 => Command::Bigger,
        _ if key == VK_OEM_MINUS.0 || key == VK_SUBTRACT.0 => Command::Smaller,
        Some(b'1') => Command::Layout(Layout::Details),
        Some(b'2') => Command::Layout(Layout::Content),
        Some(b'3') => Command::Layout(Layout::Grid),
        Some(b'4') => Command::Layout(Layout::List),
        Some(b'D') => Command::Density,
        Some(b'T') => Command::Theme,
        Some(b'O') => Command::NextFolders,
        Some(b'G') => Command::NextGroup,
        Some(b'A') => Command::SelectAll,
        Some(b'I') => Command::Report,
        _ => return None,
    })
}

pub fn make(window: HWND) -> windows::core::Result<()> {
    // SAFETY: menus of our own, given to our own window, which frees them.
    unsafe {
        let bar: HMENU = CreateMenu()?;
        let mut popups = Vec::new();
        for _ in TITLES {
            popups.push(CreatePopupMenu()?);
        }
        for (at, (menu, command, label)) in entries().into_iter().enumerate() {
            if matches!(
                command,
                Command::Bigger | Command::Direction | Command::NextGroup
            ) || command == Command::Folders(Folders::First)
            {
                AppendMenuW(popups[menu], MF_SEPARATOR, 0, PCWSTR::null())?;
            }
            let label = wide(&label);
            AppendMenuW(popups[menu], MF_STRING, at + 1, PCWSTR(label.as_ptr()))?;
        }
        for (title, popup) in TITLES.into_iter().zip(popups) {
            let title = wide(title);
            AppendMenuW(bar, MF_POPUP, popup.0 as usize, PCWSTR(title.as_ptr()))?;
        }
        SetMenu(window, Some(bar))?;
        DrawMenuBar(window)?;
    }
    Ok(())
}

fn following<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let at = all.iter().position(|&one| one == now).unwrap_or(0);
    all[(at + 1) % all.len()]
}

pub fn run(window: HWND, command: Command) {
    match command {
        Command::Layout(layout) => control::apply(|s| s.layout = layout),
        Command::Bigger => control::apply(|s| s.resize(true)),
        Command::Smaller => control::apply(|s| s.resize(false)),
        Command::Density => control::apply(|s| s.compact = !s.compact),
        Command::Theme => {
            control::apply(|s| s.dark = !s.dark);
            if let Some(dark) = with(|l| l.settings.dark) {
                crate::caption::set_dark(window, dark);
            }
        }
        Command::Sort(key) => control::rearrange(|s| {
            if s.sort != key {
                s.sort_by(key);
            }
        }),
        Command::Direction => control::rearrange(|s| s.descending = !s.descending),
        Command::Folders(folders) => control::rearrange(|s| s.folders = folders),
        Command::NextFolders => {
            control::rearrange(|s| s.folders = following(&Folders::ALL, s.folders));
        }
        Command::Group(key) => control::rearrange(|s| s.grouping = key),
        Command::NextGroup => {
            control::rearrange(|s| s.grouping = following(&Key::ALL, s.grouping));
        }
        Command::FoldAll => control::fold_all(true),
        Command::UnfoldAll => control::fold_all(false),
        Command::SelectAll => control::select_all(),
        Command::Rename => control::start_rename(),
        Command::Report => {
            let text = report::text();
            // SAFETY: our own window; no state is borrowed while its loop runs.
            unsafe { MessageBoxW(Some(window), &HSTRING::from(text), w!("s18-owngrid"), MB_OK) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_entry_has_its_command_back() {
        for (at, (menu, command, _)) in entries().into_iter().enumerate() {
            assert!(menu < TITLES.len());
            assert_eq!(of_id(at + 1), Some(command));
        }
        assert_eq!(of_id(0), None);
        assert_eq!(of_key(u16::from(b'Z')), None);
    }
}
