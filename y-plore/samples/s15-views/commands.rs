//! The menu, its keys, and what each does. The keys all hold `Ctrl`: the
//! letters alone are for type-ahead, which is one of the things to try.

use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{
    LVGF_STATE, LVGROUP, LVGS_COLLAPSED, LVM_GETGROUPSTATE, LVM_GETNEXTITEM, LVM_SETGROUPINFO,
    LVNI_FOCUSED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_NUMPAD0, VK_OEM_MINUS, VK_OEM_PLUS, VK_SUBTRACT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DrawMenuBar, HMENU, MB_OK, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MessageBoxW, SetMenu,
};
use windows::core::{HSTRING, PCWSTR, w};
use y_plore::ui::wide;

use crate::groups::Key;
use crate::options::{Layout, Way};
use crate::state::{Line, send, with};
use crate::{list, probe};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Layout(Layout),
    Bigger,
    Smaller,
    Density,
    Lines,
    Theme,
    Marks,
    Group(Key),
    NextGroup,
    Way(Way),
    NextWay,
    Fold,
    SelectAll,
    Report,
}

/// The menu's commands, in the order of their ids (from 1).
fn all() -> Vec<(usize, Command, String)> {
    let mut items: Vec<(usize, Command, String)> = Vec::new();
    for (at, layout) in Layout::ALL.into_iter().enumerate() {
        let label = format!("{}\tCtrl+{}", layout.name(), at + 1);
        items.push((0, Command::Layout(layout), label));
    }
    for (command, label) in [
        (Command::Bigger, "Bigger\tCtrl++"),
        (Command::Smaller, "Smaller\tCtrl+-"),
        (Command::Density, "Compact or normal\tCtrl+D"),
        (Command::Lines, "Grid: names on one or two lines\tCtrl+N"),
        (Command::Theme, "Light or dark\tCtrl+T"),
        (Command::Marks, "Made-up git badges and faded rows\tCtrl+B"),
    ] {
        items.push((0, command, label.to_string()));
    }
    for key in Key::ALL {
        items.push((1, Command::Group(key), key.name().to_string()));
    }
    items.push((1, Command::NextGroup, "Next\tCtrl+G".to_string()));
    items.push((
        1,
        Command::Fold,
        "Fold or unfold the focused section\tCtrl+K".to_string(),
    ));
    for way in Way::ALL {
        items.push((2, Command::Way(way), way.name().to_string()));
    }
    items.push((2, Command::NextWay, "Next\tCtrl+W".to_string()));
    items.push((3, Command::SelectAll, "Select all\tCtrl+A".to_string()));
    items.push((3, Command::Report, "Report\tCtrl+I".to_string()));
    items
}

/// The command of a menu id.
pub fn of_id(id: usize) -> Option<Command> {
    all().get(id.checked_sub(1)?).map(|item| item.1)
}

/// The command of a key pressed with `Ctrl`.
pub fn of_key(key: u16) -> Option<Command> {
    let digit = Layout::ALL.iter().enumerate().find(|(at, _)| {
        let at = *at as u16 + 1;
        key == u16::from(b'0') + at || key == VK_NUMPAD0.0 + at
    });
    if let Some((_, &layout)) = digit {
        return Some(Command::Layout(layout));
    }
    Some(match u8::try_from(key).ok() {
        _ if key == VK_OEM_PLUS.0 || key == VK_ADD.0 => Command::Bigger,
        _ if key == VK_OEM_MINUS.0 || key == VK_SUBTRACT.0 => Command::Smaller,
        Some(b'D') => Command::Density,
        Some(b'N') => Command::Lines,
        Some(b'T') => Command::Theme,
        Some(b'B') => Command::Marks,
        Some(b'G') => Command::NextGroup,
        Some(b'W') => Command::NextWay,
        Some(b'K') => Command::Fold,
        Some(b'A') => Command::SelectAll,
        Some(b'I') => Command::Report,
        _ => return None,
    })
}

pub fn make_menu(window: HWND) -> windows::core::Result<()> {
    // SAFETY: menus of our own, given to our own window, which frees them.
    unsafe {
        let bar: HMENU = CreateMenu()?;
        let popups = [
            (w!("&View"), CreatePopupMenu()?),
            (w!("&Group by"), CreatePopupMenu()?),
            (w!("&Way to group"), CreatePopupMenu()?),
            (w!("&Try"), CreatePopupMenu()?),
        ];
        for (at, (menu, command, label)) in all().into_iter().enumerate() {
            if matches!(
                command,
                Command::Bigger | Command::NextGroup | Command::NextWay
            ) {
                AppendMenuW(popups[menu].1, MF_SEPARATOR, 0, PCWSTR::null())?;
            }
            let label = wide(&label);
            AppendMenuW(popups[menu].1, MF_STRING, at + 1, PCWSTR(label.as_ptr()))?;
        }
        for (title, popup) in popups {
            AppendMenuW(bar, MF_POPUP, popup.0 as usize, title)?;
        }
        SetMenu(window, Some(bar))?;
        DrawMenuBar(window)?;
    }
    Ok(())
}

/// Folds or unfolds the section of the focused line.
fn fold() {
    let Some((list, way)) = with(|s| (s.list, s.options.grouped_by())) else {
        return;
    };
    let focused = send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
    let Ok(at) = usize::try_from(focused) else {
        return;
    };
    let section = with(|s| match s.lines.get(at) {
        Some(&Line::Heading(section)) => Some(section),
        Some(&Line::Item(row)) => {
            let place = s.sections.order.iter().position(|&r| r == row)?;
            s.sections.of(place)
        }
        None => None,
    })
    .flatten();
    let Some(section) = section else { return };
    match way {
        Some(Way::C) => {
            let kept = probe::keep();
            with(|s| {
                if !s.folded.remove(&section) {
                    s.folded.insert(section);
                }
                s.relines();
            });
            list::recount();
            probe::restore(&kept);
        }
        Some(_) => {
            let now = send(list, LVM_GETGROUPSTATE, section, LVGS_COLLAPSED.0 as isize);
            let folded = now as u32 & LVGS_COLLAPSED.0 != 0;
            let group = LVGROUP {
                cbSize: size_of::<LVGROUP>() as u32,
                mask: LVGF_STATE,
                state: if folded {
                    Default::default()
                } else {
                    LVGS_COLLAPSED
                },
                stateMask: LVGS_COLLAPSED,
                ..Default::default()
            };
            send(list, LVM_SETGROUPINFO, section, &group as *const _ as isize);
        }
        None => {}
    }
}

/// Changes the grouping or its way: a new control, with what was selected.
fn regroup(change: impl FnOnce(&mut crate::options::Options)) {
    let kept = probe::keep();
    with(|s| {
        change(&mut s.options);
        s.regroup();
    });
    list::rebuild();
    probe::restore(&kept);
}

/// Changes how the same items show: the same control.
fn relayout(change: impl FnOnce(&mut crate::options::Options)) {
    let kept = probe::keep();
    let started = Instant::now();
    with(|s| change(&mut s.options));
    list::apply_layout();
    probe::restore(&kept);
    with(|s| s.took = started.elapsed());
}

fn following<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let at = all.iter().position(|&one| one == now).unwrap_or(0);
    all[(at + 1) % all.len()]
}

pub fn run(window: HWND, command: Command) {
    match command {
        Command::Layout(layout) => relayout(|o| o.layout = layout),
        Command::Bigger => relayout(|o| o.resize(true)),
        Command::Smaller => relayout(|o| o.resize(false)),
        Command::Density => relayout(|o| o.compact = !o.compact),
        Command::Lines => relayout(|o| o.two_lines = !o.two_lines),
        Command::Theme => {
            with(|s| s.options.dark = !s.options.dark);
            list::apply_theme();
        }
        Command::Marks => relayout(|o| o.marks = !o.marks),
        Command::Group(key) => regroup(|o| o.grouping = key),
        Command::NextGroup => regroup(|o| o.grouping = following(&Key::ALL, o.grouping)),
        Command::Way(way) => regroup(|o| o.way = way),
        Command::NextWay => regroup(|o| o.way = following(&Way::ALL, o.way)),
        Command::Fold => fold(),
        Command::SelectAll => probe::select_all(),
        Command::Report => {
            let report = probe::report();
            // SAFETY: our own window; no state is borrowed while its loop runs.
            unsafe { MessageBoxW(Some(window), &HSTRING::from(report), w!("s15-views"), MB_OK) };
        }
    }
    crate::show_status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_entry_has_its_command_back() {
        for (at, (_, command, _)) in all().into_iter().enumerate() {
            assert_eq!(of_id(at + 1), Some(command));
        }
        assert_eq!(of_id(0), None);
        assert_eq!(of_key(u16::from(b'4')), Some(Command::Layout(Layout::Grid)));
        assert_eq!(of_key(u16::from(b'Z')), None);
    }
}
