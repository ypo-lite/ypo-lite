//! What the user did, as the list tells it: its notices, the keys the view
//! takes, a rename ended.

use super::*;

impl View {
    /// A `WM_NOTIFY` of the window: `None` if it is not the list's. The
    /// `LRESULT` is the answer to give back.
    pub fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Event>)> {
        let (answer, notice) = self.list.on_notify(lparam)?;
        Some((answer, notice.and_then(|notice| self.on_list(notice))))
    }

    /// What the list tells, as the app is to hear it.
    pub(super) fn on_list(&mut self, notice: Notice) -> Option<Event> {
        // SAFETY: reads the keyboard state of this thread.
        let held = |key: u16| unsafe { GetKeyState(i32::from(key)) } < 0;
        match notice {
            // Ctrl+Enter opens tabs instead (see `Event::OpenInTabs`).
            Notice::Activated(row) => (!held(VK_CONTROL.0)).then_some(Event::Open(row)),
            Notice::Entered(row) => (!held(VK_CONTROL.0)).then_some(Event::OpenSelection(row)),
            Notice::Key(key) => self.on_key(key, held(VK_CONTROL.0), held(VK_SHIFT.0)),
            Notice::HeaderClicked(key) => Some(Event::Sort(key)),
            Notice::HeaderMenu { column, at } => Some(Event::HeaderMenu { column, at }),
            Notice::SelectionChanged => Some(Event::Selection),
            Notice::DragStarted => Some(Event::Drag),
            Notice::Zoom(up) => Some(Event::Zoom(up)),
            Notice::EditEnded(typed) => self.on_edit_ended(typed),
        }
    }

    pub(super) fn on_key(&self, key: u16, ctrl: bool, shift: bool) -> Option<Event> {
        match key {
            k if k == VK_BACK.0 => Some(Event::Up),
            k if !ctrl && k == VK_TAB.0 => Some(Event::OtherPane),
            k if k == VK_F5.0 => Some(Event::Refresh),
            k if ctrl && k == VK_RETURN.0 => Some(Event::OpenInTabs { foreground: shift }),
            k if k == VK_F2.0 => Some(Event::Rename),
            k if ctrl && shift && k == u16::from(b'C') => Some(Event::CopyPath),
            k if ctrl && !shift && k == u16::from(b'C') => Some(Event::Copy { cut: false }),
            k if ctrl && !shift && k == u16::from(b'X') => Some(Event::Copy { cut: true }),
            k if ctrl && !shift && k == u16::from(b'V') => Some(Event::Paste),
            k if k == VK_DELETE.0 => Some(Event::Delete { permanent: shift }),
            k if ctrl && shift && k == u16::from(b'N') => Some(Event::NewFolder),
            k if k == VK_F9.0 => Some(Event::Trim),
            k if ctrl && (k == VK_OEM_PLUS.0 || k == VK_ADD.0) => Some(Event::Zoom(true)),
            k if ctrl && (k == VK_OEM_MINUS.0 || k == VK_SUBTRACT.0) => Some(Event::Zoom(false)),
            k if ctrl && k == u16::from(b'H') => Some(Event::ToggleHidden),
            k if k == VK_ESCAPE.0 && !self.filter.is_empty() => Some(Event::ClearFilter),
            k if k == VK_ESCAPE.0 => Some(Event::CancelCut),
            _ => None,
        }
    }

    /// The edit ended with `typed` (`None`: cancelled): the rename to do, if
    /// the name is valid and new.
    pub(super) fn on_edit_ended(&mut self, typed: Option<String>) -> Option<Event> {
        let (row, _) = self.editing.take()?;
        let typed = typed?;
        let unchanged = {
            let rows = self.model.borrow();
            rows.listing
                .row(row)
                .is_some_and(|(index, _)| rows.name(index) == typed)
        };
        match names::clean_name(&typed, &|n| self.name_taken(n, Some(row))) {
            Ok(name) if !unchanged => Some(Event::Renamed { row, name }),
            _ => None,
        }
    }
}
