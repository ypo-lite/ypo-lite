//! Quick jump (slice 9) in the bar's popup: its rows, the keys that move
//! in it, the choice.

use super::*;

impl NavBar {
    /// Opens quick jump over `items` (the box takes the go-to box's place):
    /// the first rows are shown for an empty query.
    /// `words`: a picker's own (the cue in the empty box, the header over
    /// the rows), instead of quick jump's.
    pub fn open_jump(
        &mut self,
        items: Vec<JumpItem>,
        settings: QuickJump,
        words: Option<(&str, &str)>,
    ) {
        self.session += 1;
        self.go = None;
        self.pending_check = None;
        let mut jump = Jump::new(items);
        let hits = jump.search("", settings.max);
        self.jump = Some(JumpBox {
            jump,
            query: String::new(),
            hits,
            selected: 0,
            max: settings.max,
            header: words.map(|(_, header)| header.to_string()),
        });
        let cue = wide(words.map_or("Jump to a tab, a folder, a favourite…", |(cue, _)| cue));
        // SAFETY: our own child; a NUL-terminated text that outlives the call.
        unsafe {
            let _ = ShowWindow(self.edit, SW_SHOW);
            let _ = SetFocus(Some(self.edit));
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
        self.set_text("");
        self.update_jump_popup(true);
        self.invalidate();
    }

    /// What quick jump chose (and whether Alt was held), once.
    pub fn take_choice(&mut self) -> Option<(JumpItem, bool)> {
        self.chosen.take()
    }

    /// What the open suggestions draw may have changed (an icon arrived).
    pub fn repaint_popup(&self) {
        if let Some(popup) = &self.popup {
            popup.repaint();
        }
    }

    /// The glyph a row of `source` has when nothing else draws it.
    pub(super) fn source_glyph(source: Source) -> &'static str {
        match source {
            Source::Tab => "\u{E8B7}",
            Source::Favourite => "\u{E734}",
            Source::Shelf => "\u{E838}",
            Source::Recent => "\u{E823}",
            Source::Drive => "\u{EDA2}",
            Source::ClosedTab | Source::ClosedWindow => "\u{E7A7}",
            Source::Session => "\u{E81C}",
        }
    }

    pub(super) fn update_jump_popup(&mut self, reset_scroll: bool) {
        let boxed = self.crumb_box();
        let dark = self.colors.dark;
        let (Some(jump), Some(popup)) = (&self.jump, &self.popup) else {
            return;
        };
        {
            let mut rows = popup.rows.borrow_mut();
            rows.dpi = self.dpi;
            rows.dark = dark;
            rows.style = crate::ui::looks::folder_icons().jump;
            rows.rows = jump
                .hits
                .iter()
                .map(|hit| {
                    let item = &jump.jump.items()[hit.item];
                    // A closed window's and a session's `folder` is a
                    // summary, not one.
                    let folder = !matches!(item.source, Source::ClosedWindow | Source::Session);
                    Row {
                        name: item.name.clone(),
                        glyph: Self::source_glyph(item.source).to_string(),
                        folder: folder.then(|| item.folder.clone()),
                        detail: item.folder.clone(),
                        tag: item.source.tag().to_string(),
                        marks: hit.name_positions.clone(),
                        ..Row::default()
                    }
                })
                .collect();
            rows.selected = (!jump.hits.is_empty()).then_some(jump.selected);
            if reset_scroll {
                rows.top = 0;
            }
            rows.follow_selection();
            rows.header = if jump.hits.is_empty() {
                "No match".to_string()
            } else {
                let recent = jump
                    .hits
                    .get(jump.selected)
                    .is_some_and(|hit| jump.jump.items()[hit.item].source == Source::Recent);
                if let Some(header) = &jump.header {
                    header.clone()
                } else if recent {
                    "Jump to   ·   Enter: go   ·   Shift+Del: remove from recent".to_string()
                } else {
                    "Jump to   ·   Enter: go   ·   Alt+Enter: in a new tab".to_string()
                }
            };
        }
        let mut origin = POINT {
            x: boxed.x as i32,
            y: self.top + (boxed.y + boxed.h) as i32 + 2,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(self.parent, &mut origin) };
        popup.show(
            origin.x,
            origin.y,
            (boxed.w as i32).min(self.s(760.0) as i32),
        );
    }

    /// The box's text changed while jumping: the rows are searched again.
    pub(super) fn retype_jump(&mut self) {
        let text = self.box_text();
        if let Some(jump) = &mut self.jump
            && jump.query != text
        {
            jump.hits = jump.jump.search(&text, jump.max);
            jump.query = text;
            jump.selected = 0;
        }
        self.update_jump_popup(true);
    }

    pub(super) fn step_jump(&mut self, step: isize) {
        if let Some(jump) = &mut self.jump
            && !jump.hits.is_empty()
        {
            jump.selected = jump
                .selected
                .saturating_add_signed(step)
                .min(jump.hits.len() - 1);
        }
        self.update_jump_popup(false);
    }

    /// Enter (or a click on a row): the selected row is chosen, the box
    /// closes and the window is told. Nothing selected: the box stays.
    pub(super) fn confirm_jump(&mut self, alt: bool) {
        let Some(jump) = &self.jump else { return };
        let Some(hit) = jump.hits.get(jump.selected) else {
            return;
        };
        self.chosen = Some((jump.jump.items()[hit.item].clone(), alt));
        self.close_box(false);
        // SAFETY: posting to our own window.
        let _ = unsafe { PostMessageW(Some(self.parent), WM_NAV_JUMP, WPARAM(0), LPARAM(0)) };
    }

    /// A key from the edit while jumping; whether it was handled here.
    pub(super) fn on_jump_key(&mut self, key: usize, is_char: bool) -> bool {
        if is_char {
            // Tab, Enter and Esc are commands here, never text.
            return matches!(char::from_u32(key as u32), Some('\t' | '\r' | '\u{1b}'));
        }
        match key as u16 {
            k if k == VK_TAB.0 => {}
            k if k == VK_DOWN.0 => self.step_jump(1),
            k if k == VK_UP.0 => self.step_jump(-1),
            k if k == VK_NEXT.0 => self.step_jump(VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.step_jump(-(VISIBLE as isize)),
            k if k == VK_RETURN.0 => self.confirm_jump(key_down(VK_MENU.0)),
            k if k == VK_ESCAPE.0 => self.close_box(true),
            // A recent folder taken away (as in a browser's address bar);
            // plain Delete stays the edit's.
            k if k == VK_DELETE.0 && key_down(VK_SHIFT.0) => return self.forget_jump_row(),
            _ => return false,
        }
        true
    }

    /// `Shift+Delete` on a recent folder's row: it leaves the recent folders
    /// (every window's) and the box. Whether that was such a row.
    pub(super) fn forget_jump_row(&mut self) -> bool {
        let Some(jump) = &mut self.jump else {
            return false;
        };
        let Some(hit) = jump.hits.get(jump.selected) else {
            return false;
        };
        let item = hit.item;
        if jump.jump.items()[item].source != Source::Recent {
            return false;
        }
        let Some(removed) = jump.jump.remove(item) else {
            return false;
        };
        crate::ui::toplevel::forget_recent(&removed.folder);
        jump.hits = jump.jump.search(&jump.query, jump.max);
        jump.selected = jump.selected.min(jump.hits.len().saturating_sub(1));
        self.update_jump_popup(false);
        true
    }
}
