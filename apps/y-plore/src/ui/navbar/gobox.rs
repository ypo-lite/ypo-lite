//! The go-to box: opened over the breadcrumb, its completion, the
//! suggestion popup, its keys.

use super::*;

impl NavBar {
    /// The folder a name typed in the box is taken from: the tab's, or the
    /// home folder on the start page, which is none.
    fn typed_from(&self) -> String {
        if y_plore::model::is_start(&self.location) {
            std::env::var("USERPROFILE").unwrap_or_default()
        } else {
            self.location.clone()
        }
    }

    /// Opens the box on the tab's folder.
    pub fn open_from_location(&mut self) {
        // The start page has no path: the box opens empty.
        if y_plore::model::is_start(&self.location) {
            self.open_box("");
            return;
        }
        let text = format!("{}\\", self.location.trim_end_matches('\\'));
        self.open_box(&text);
    }

    /// Opens the box on `text` (a folder ending with `\`).
    pub(super) fn open_box(&mut self, text: &str) {
        self.session += 1;
        self.jump = None;
        self.go = Some(GoBox::new());
        self.pending_check = None;
        // SAFETY: our own child.
        unsafe {
            y_core::window::show(self.edit, SW_SHOW);
            y_core::window::focus(self.edit);
            // No cue: the box shows the folder.
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(w!("").as_ptr() as isize)),
            );
        }
        self.set_text(text);
        self.retype(text);
        self.invalidate();
    }

    /// Closes the box; `refocus` gives the focus back to the list (not when
    /// the focus already went elsewhere).
    pub fn close_box(&mut self, refocus: bool) {
        let (was_go, was_jump) = (self.go.take().is_some(), self.jump.take().is_some());
        if !was_go && !was_jump {
            return;
        }
        self.pending_check = None;
        if let Some(popup) = &self.popup {
            popup.hide();
        }
        y_core::window::show(self.edit, SW_HIDE);
        if refocus && !self.refocus.is_invalid() {
            y_core::window::focus(self.refocus);
        }
        self.invalidate();
    }

    pub(super) fn set_text(&self, text: &str) {
        y_core::window::set_text(self.edit, text);
        // SAFETY: our own child.
        unsafe {
            let length = GetWindowTextLengthW(self.edit) as usize;
            SendMessageW(
                self.edit,
                EM_SETSEL,
                Some(WPARAM(length)),
                Some(LPARAM(length as isize)),
            );
        }
    }

    pub(super) fn box_text(&self) -> String {
        y_core::window::text(self.edit)
    }

    /// `text` is the box's text, now to be taken as typed: filter, and list
    /// its folder if that is new.
    pub(super) fn retype(&mut self, text: &str) {
        let current = self.typed_from();
        let Some(go) = &mut self.go else { return };
        if let Some(base) = go.type_text(text, &current) {
            self.spawn(Job::List(base));
        }
        self.update_popup(true);
    }

    /// The edit notified a change (posted as [`WM_NAV_CHANGED`]).
    pub fn on_changed(&mut self) {
        if self.jump.is_some() {
            self.retype_jump();
            return;
        }
        let text = self.box_text();
        if self.go.as_ref().is_some_and(|go| go.shown() != text) {
            self.retype(&text);
        }
    }

    pub(super) fn update_popup(&mut self, reset_scroll: bool) {
        let boxed = self.crumb_box();
        let dark = self.colors.dark;
        let (Some(go), Some(popup)) = (&self.go, &self.popup) else {
            return;
        };
        {
            let mut rows = popup.rows.borrow_mut();
            rows.dpi = self.dpi;
            rows.dark = dark;
            rows.style = crate::ui::looks::folder_icons().path_bar;
            let base = go.base();
            rows.rows = go
                .rows()
                .into_iter()
                .map(|(name, hidden)| Row {
                    name: name.to_string(),
                    hidden,
                    folder: Some(y_plore::model::join(base, name)),
                    ..Row::default()
                })
                .collect();
            rows.selected = go.selected();
            if reset_scroll {
                rows.top = 0;
            }
            rows.follow_selection();
            rows.header = go.header();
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
            (boxed.w as i32).min(self.s(520.0) as i32),
        );
    }

    /// A click on a suggestion goes into that folder.
    pub fn on_pick(&mut self, row: usize) {
        if let Some(jump) = &mut self.jump {
            jump.selected = row.min(jump.hits.len().saturating_sub(1));
            self.confirm_jump(false);
            return;
        }
        if let Some(text) = self.go.as_ref().and_then(|go| go.accept(Some(row))) {
            self.set_text(&text);
            self.retype(&text);
            y_core::window::focus(self.edit);
        }
    }

    pub(super) fn step(&mut self, step: isize) {
        let Some(go) = &mut self.go else { return };
        if let Some(text) = go.select(step) {
            self.set_text(&text);
        }
        self.update_popup(false);
    }

    pub(super) fn accept(&mut self) -> bool {
        let Some(text) = self.go.as_ref().and_then(|go| go.accept(None)) else {
            return false;
        };
        self.set_text(&text);
        self.retype(&text);
        true
    }

    pub(super) fn drop_selection(&mut self) {
        let Some(go) = &mut self.go else { return };
        let text = go.drop_selection();
        self.set_text(&text);
        self.update_popup(false);
    }

    pub(super) fn tab(&mut self, back: bool) {
        let Some(go) = &mut self.go else { return };
        match go.tab(back) {
            TabAction::Nothing => {}
            TabAction::Show(text) => {
                self.set_text(&text);
                self.update_popup(false);
            }
            TabAction::Complete(text) => {
                self.set_text(&text);
                self.retype(&text);
            }
        }
    }

    /// Enter: ask a worker whether the target is a folder; the answer comes
    /// back as [`WM_NAV_RESULT`].
    pub(super) fn confirm(&mut self) {
        let text = self.box_text();
        // Nothing typed on the start page: there is nowhere to go.
        if text.trim().is_empty() && y_plore::model::is_start(&self.location) {
            self.close_box(true);
            return;
        }
        let from = self.typed_from();
        let Some(go) = &self.go else { return };
        let target = go.target(&text, &from);
        self.pending_check = Some(target.clone());
        self.spawn(Job::Check(target));
    }

    /// A key from the box ([`WM_NAV_KEY`]); whether it was handled here.
    pub fn on_key(&mut self, key: usize, is_char: bool) -> bool {
        if self.jump.is_some() {
            return self.on_jump_key(key, is_char);
        }
        let Some(go) = &self.go else { return false };
        let selected = go.is_selected();
        if is_char {
            // Space is never a command: folder names contain spaces.
            return match char::from_u32(key as u32) {
                Some('\t' | '\r' | '\u{1b}') => true,
                Some('\\' | '/') if selected => self.accept(),
                _ => false,
            };
        }
        // Alt with a key is not the box's (Alt+Enter is quick jump's).
        if key_down(VK_MENU.0) {
            return false;
        }
        let shift = key_down(VK_SHIFT.0);
        match key as u16 {
            k if k == VK_TAB.0 => self.tab(shift),
            k if k == VK_DOWN.0 => self.step(1),
            k if k == VK_UP.0 => self.step(-1),
            k if k == VK_NEXT.0 => self.step(VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.step(-(VISIBLE as isize)),
            k if k == VK_RIGHT.0 && selected => {
                self.accept();
            }
            k if k == VK_RETURN.0 => self.confirm(),
            k if k == VK_ESCAPE.0 => {
                if selected {
                    self.drop_selection();
                } else {
                    self.close_box(true);
                }
            }
            // Ctrl+Backspace goes up a folder, keeping the `\` it lands on.
            // Backspace is a character: on a selected suggestion the
            // suggestion first becomes the typed text.
            k if k == VK_BACK.0 => {
                let ctrl = key_down(VK_CONTROL.0);
                if !ctrl && !selected {
                    return false;
                }
                let mut text = self.box_text();
                let new = if ctrl {
                    let unified = text.replace('/', "\\");
                    match complete::parent(&unified) {
                        Some(parent) => parent,
                        // A root: nowhere to go. Text with no `\` at all goes.
                        None if !unified.contains('\\') => String::new(),
                        None => return true,
                    }
                } else {
                    text.pop();
                    text
                };
                self.set_text(&new);
                self.retype(&new);
            }
            _ => return false,
        }
        true
    }
}
