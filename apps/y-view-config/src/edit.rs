//! What a screen changes in the settings, as data and one function. **An
//! unchanged value is not an edit**: a control reports its value when it is
//! first set.

use y_core::keys::{KeyEdit, KeyList};
use y_view::command::Command;
use y_view::config::{
    Background, Config, FileStart, ReadAhead, SIDEBAR_WIDTH, StripSide, TabMode, Transparency,
    Underlay, WheelAction,
};
use y_view::decode::Depth;
use y_view::folder::{Kinds, SortKey};
use y_view::zoom;

/// Which of the wheel's three: alone, with Ctrl, with Shift.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    Nothing,
    Ctrl,
    Shift,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Edit {
    Background(Background),
    StatusBar(bool),
    OpenInTab(bool),
    Tabs(TabMode),
    ConfirmDelete(bool),
    ConfirmUnsaved(bool),
    RestoreSession(bool),
    WithFile(FileStart),
    Sidebar(bool),
    SidebarFolders(bool),
    SidebarWidth(u16),
    Show(Kinds),
    Hidden(bool),
    Names(Option<bool>),
    SortKey(SortKey),
    Descending(bool),
    DoubleClickNewTab(bool),
    MiddleClickNewTab(bool),
    Transparency(Transparency),
    Smooth(bool),
    KeepZoom(bool),
    ZoomStops(Vec<f64>),
    DefaultZoomStops,
    Strip(bool),
    StripSide(StripSide),
    Ahead(ReadAhead),
    Depth(Depth),
    Underlay(Underlay),
    Wheel(Held, WheelAction),
    /// A change of the Keys screen.
    Key(KeyEdit<Command>),
}

impl Edit {
    /// What to call it beside an Undo, if it loses something.
    pub fn undo_label(&self) -> Option<&'static str> {
        match self {
            Edit::DefaultZoomStops => Some("Zoom sizes back to the default"),
            // It may take the key from another command.
            Edit::Key(KeyEdit::Set(..)) => Some("Key changed"),
            Edit::Key(KeyEdit::Remove(..)) => Some("Key removed"),
            Edit::Key(KeyEdit::Reset(..)) => Some("Keys put back"),
            _ => None,
        }
    }
}

/// Applies `edit`; whether anything changed.
pub fn apply(config: &mut Config, edit: Edit) -> bool {
    let before = config.clone();
    match edit {
        Edit::Background(value) => config.background = value,
        Edit::StatusBar(value) => config.status_bar = value,
        Edit::OpenInTab(value) => config.open_in_tab = value,
        Edit::Tabs(value) => config.tabs = value,
        Edit::ConfirmDelete(value) => config.confirm_delete = value,
        Edit::ConfirmUnsaved(value) => config.confirm_unsaved = value,
        Edit::RestoreSession(value) => config.restore_session = value,
        Edit::WithFile(value) => config.with_file = value,
        Edit::Sidebar(value) => config.sidebar = value,
        Edit::SidebarFolders(value) => config.sidebar_folders = value,
        Edit::SidebarWidth(value) => {
            let (least, most) = SIDEBAR_WIDTH;
            // A control shows a width out of range clamped, and says so: the
            // file's is left alone until another is chosen.
            if value != config.sidebar_width.clamp(least, most) {
                config.sidebar_width = value.clamp(least, most);
            }
        }
        Edit::Show(value) => config.show.kinds = value,
        Edit::Hidden(value) => config.show.hidden = value,
        Edit::Names(value) => config.names = value,
        Edit::SortKey(value) => config.sort.key = value,
        Edit::Descending(value) => config.sort.descending = value,
        Edit::DoubleClickNewTab(value) => config.double_click_new_tab = value,
        Edit::MiddleClickNewTab(value) => config.middle_click_new_tab = value,
        Edit::Transparency(value) => config.transparency = value,
        Edit::Smooth(value) => config.smooth = value,
        Edit::KeepZoom(value) => config.keep_zoom = value,
        Edit::ZoomStops(value) => config.zoom_stops = value,
        Edit::DefaultZoomStops => config.zoom_stops = zoom::PERCENTS.to_vec(),
        Edit::Strip(value) => config.strip = value,
        Edit::StripSide(value) => config.strip_side = value,
        Edit::Ahead(value) => config.ahead = value,
        Edit::Depth(value) => config.depth = value,
        Edit::Underlay(value) => config.underlay = value,
        Edit::Wheel(held, action) => match held {
            Held::Nothing => config.wheel.plain = action,
            Held::Ctrl => config.wheel.ctrl = action,
            Held::Shift => config.wheel.shift = action,
        },
        Edit::Key(edit) => config.apply(edit),
    }
    *config != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_value_is_an_edit() {
        let mut config = Config::default();
        assert!(!apply(&mut config, Edit::StatusBar(true)));
        assert!(apply(&mut config, Edit::StatusBar(false)));
        assert!(apply(
            &mut config,
            Edit::Wheel(Held::Ctrl, WheelAction::None)
        ));
        assert_eq!(config.wheel.ctrl, WheelAction::None);
    }

    #[test]
    fn a_width_out_of_range_is_not_an_edit_by_being_shown() {
        let mut config = Config {
            sidebar_width: 1000,
            ..Config::default()
        };
        assert!(!apply(&mut config, Edit::SidebarWidth(SIDEBAR_WIDTH.1)));
        assert_eq!(config.sidebar_width, 1000);
        assert!(apply(&mut config, Edit::SidebarWidth(300)));
        assert_eq!(config.sidebar_width, 300);
    }
}
