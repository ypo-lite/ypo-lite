//! Find, replace and go to line: what the card (`findbar`) asks, the search
//! on its worker (`search`), and what is done with its answers.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT, VK_TAB};
use y_core::keyboard;
use y_core::keys::Keys;
use y_core::window;
use y_editor::view::grouped;
use y_text::search::{Match, Query};

use super::App;
use crate::commands::{self, Command};
use crate::findbar::{Action, FIND_FIELD, FindBar, Hints, Kind, LINE_FIELD, WITH_FIELD};
use crate::identity::WM_SEARCH;
use crate::search::{self, Answer, Job, REPLACE_MAX, Search};
use crate::split::Mode;

/// A selection longer than this is not taken as what to look for.
const PREFILL_MAX: u64 = 200;

/// The state of the search.
#[derive(Default)]
pub(super) struct Finding {
    bar: Option<FindBar>,
    open: bool,
    search: Option<Search>,
    /// Where a search for new words starts: where the caret was, then the
    /// last match.
    origin: u64,
    /// The match that is selected: what *Replace* replaces.
    current: Option<(u64, u64)>,
    /// The selection "in selection" would search.
    picked: Option<(u64, u64)>,
    /// The text's revision the offsets above are of.
    revision: u64,
    wrapped: bool,
}

impl App {
    /// The revision of the text shown.
    fn text_revision(&mut self) -> u64 {
        self.editor().map_or(0, |e| e.view().revision())
    }

    pub(super) fn find_open(&self) -> bool {
        self.finding.open
    }

    /// Shows the card for `kind`, with the row of *Replace* if asked.
    pub(super) fn open_find(&mut self, hwnd: HWND, kind: Kind, replace: bool) {
        if !self.show_card(hwnd, kind, replace) {
            return;
        }
        match kind {
            Kind::Line => {
                self.finding.search = None;
                self.highlight(None);
                if let Some(bar) = &self.finding.bar {
                    bar.set_text(LINE_FIELD, "");
                }
                self.prepare_go_to();
            }
            Kind::Find => self.take_selection(hwnd),
        }
        if let Some(bar) = &self.finding.bar {
            bar.focus(match kind {
                Kind::Find => FIND_FIELD,
                Kind::Line => LINE_FIELD,
            });
        }
        window::invalidate(hwnd, None);
    }

    /// What *Go to* asks for in the document shown, and how far it goes.
    fn prepare_go_to(&mut self) {
        let Some(view) = self.editor().map(|e| e.view()) else {
            return;
        };
        let offsets = view.shows_bytes();
        let status = if offsets {
            format!("size {:X}", view.len())
        } else {
            format!("of {}", grouped(view.total_lines()))
        };
        if let Some(bar) = &self.finding.bar {
            bar.set_offsets(offsets);
            bar.set_status(status);
        }
    }

    /// Makes the card if need be and puts it on the editor. `false` if it
    /// cannot be shown.
    fn show_card(&mut self, hwnd: HWND, kind: Kind, replace: bool) -> bool {
        if self.mode() == Mode::Preview || self.enlarged() {
            self.notice = Some("Find works in the editor".to_string());
            return false;
        }
        if self.finding.bar.is_none() {
            match FindBar::new(hwnd, self.frame.palette()) {
                Ok(bar) => self.finding.bar = Some(bar),
                Err(error) => {
                    self.notice = Some(format!("Cannot open the search: {error}"));
                    return false;
                }
            }
        }
        let hint = |command| commands::hint(&self.config.keys, command);
        let hints = Hints {
            next: hint(Command::FindNext),
            previous: hint(Command::FindPrevious),
            replace: hint(Command::Replace),
        };
        if let Some(bar) = &mut self.finding.bar {
            bar.set_hints(hints);
            bar.set_kind(kind, replace);
        }
        self.preview_focus = false;
        self.finding.open = true;
        self.finding.current = None;
        self.finding.revision = self.text_revision();
        self.finding.origin = self.editor().map_or(0, |e| e.view().caret_offset());
        self.place_findbar(hwnd);
        true
    }

    /// What is selected when the card opens: a word to look for, or lines to
    /// look in.
    fn take_selection(&mut self, hwnd: HWND) {
        let Some(editor) = self.documents.get_mut(self.active).map(|d| &mut d.view) else {
            return;
        };
        let selection = editor.view().selection();
        let query = self.query();
        let Some(editor) = self.documents.get_mut(self.active).map(|d| &mut d.view) else {
            return;
        };
        let mut needle = None;
        let mut lines = false;
        if let Some((start, end)) = selection {
            self.finding.origin = start;
            let buffer = editor.view_mut().buffer_mut();
            lines = buffer.next_line_start(start) < end;
            if !lines && end - start <= PREFILL_MAX {
                let bytes = buffer.read(start, (end - start) as usize);
                // A match of the words already there: they stay as typed.
                let ours = query.is_some_and(|q| q.matches_in(&bytes) == [(0, bytes.len())]);
                needle = String::from_utf8(bytes)
                    .ok()
                    .filter(|text| !ours && !text.contains(['\n', '\r']));
            }
        }
        self.finding.picked = selection.filter(|_| lines);
        let Some(bar) = &self.finding.bar else { return };
        bar.set_in_selection(lines);
        match needle {
            // The box says it was typed, which searches.
            Some(text) => bar.set_text(FIND_FIELD, &text),
            None => self.search(hwnd, false),
        }
    }

    pub(super) fn close_find(&mut self, hwnd: HWND) {
        if !self.finding.open {
            return;
        }
        self.finding.open = false;
        self.finding.search = None;
        for document in &mut self.documents {
            document.view.view_mut().set_highlight(None);
        }
        if let Some(bar) = &mut self.finding.bar {
            bar.hide();
        }
        let main = hwnd.0 as isize;
        window::defer(move || window::focus(HWND(main as _)));
        window::invalidate(hwnd, None);
    }

    /// Keeps the card at the bottom centre of the editor.
    pub(super) fn place_findbar(&mut self, hwnd: HWND) {
        if !self.finding.open {
            return;
        }
        let area = self.editor_area(hwnd);
        let colors = self.frame.palette();
        let dpi = window::dpi(hwnd);
        if let Some(bar) = &mut self.finding.bar {
            match area {
                Some(area) => bar.place((area.left, area.right, area.bottom), colors, dpi),
                None => bar.hide(),
            }
        }
    }

    fn covered(&self) -> i32 {
        let scale = self.frame.scale();
        self.finding.bar.as_ref().map_or(0, |bar| bar.covered(scale))
    }

    fn highlight(&mut self, query: Option<Query>) {
        if let Some(editor) = self.editor() {
            editor.view_mut().set_highlight(query);
        }
    }

    fn query(&self) -> Option<Query> {
        let bar = self.finding.bar.as_ref()?;
        let (match_case, whole_word, _) = bar.options();
        Query::new(&bar.text(FIND_FIELD), match_case, whole_word)
    }

    fn scope(&self) -> Option<(u64, u64)> {
        let (_, _, in_selection) = self.finding.bar.as_ref()?.options();
        self.finding.picked.filter(|_| in_selection)
    }

    fn set_status(&self, status: impl Into<String>) {
        if let Some(bar) = &self.finding.bar {
            bar.set_status(status.into());
        }
    }

    /// Goes to a line and a column (from 1) of the active document.
    pub(super) fn go_to_place(&mut self, hwnd: HWND, number: u64, column: usize) {
        self.run_job(hwnd, Job::Line { number, column });
    }

    /// Starts `job` on a copy of the text.
    fn run_job(&mut self, hwnd: HWND, job: Job) {
        let Some(editor) = self.editor() else { return };
        let started = editor.view().snapshot().and_then(|text| {
            let main = hwnd.0 as isize;
            search::start(text, job, move || {
                window::post(HWND(main as _), WM_SEARCH, WPARAM(0), LPARAM(0));
            })
        });
        self.finding.revision = self.text_revision();
        match started {
            Ok(search) => self.finding.search = Some(search),
            Err(error) => self.notice = Some(format!("Cannot search: {error}")),
        }
    }

    /// Looks for what the card says, from the origin.
    fn search(&mut self, hwnd: HWND, backward: bool) {
        let query = self.query();
        self.highlight(query.clone());
        self.finding.current = None;
        match query {
            Some(query) => {
                self.set_status("\u{2026}");
                let job = Job::Find {
                    query,
                    scope: self.scope(),
                    from: self.finding.origin,
                    backward,
                };
                self.run_job(hwnd, job);
            }
            None => {
                self.finding.search = None;
                self.set_status("");
            }
        }
        window::invalidate(hwnd, None);
    }

    /// F3 and Shift+F3: the next or the previous match, the card shown if it
    /// is not.
    pub(super) fn find_again(&mut self, hwnd: HWND, backward: bool) {
        if !self.finding.open || self.finding.bar.as_ref().is_some_and(|b| b.kind() != Kind::Find) {
            let has_words = self.finding.bar.as_ref().is_some_and(|b| !b.text(FIND_FIELD).is_empty());
            if !has_words {
                self.open_find(hwnd, Kind::Find, false);
                return;
            }
            if !self.show_card(hwnd, Kind::Find, false) {
                return;
            }
            self.finding.picked = None;
        }
        let Some(editor) = self.editor() else { return };
        let caret = editor.view().caret_offset();
        let selection = editor.view().selection();
        self.finding.origin = match selection {
            Some((start, _)) if backward => start,
            Some((_, end)) => end,
            None => caret,
        };
        self.search(hwnd, backward);
    }

    /// The worker has answered.
    pub(super) fn on_search(&mut self, hwnd: HWND) {
        let answers: Vec<Answer> = match &self.finding.search {
            Some(search) => search.answers.try_iter().collect(),
            None => return,
        };
        let stale = self.text_revision() != self.finding.revision;
        for answer in answers {
            if stale {
                self.set_status("");
                if matches!(answer, Answer::All(_)) {
                    self.notice = Some("The text changed: nothing was replaced".to_string());
                }
                continue;
            }
            match answer {
                Answer::Found { found, wrapped } => self.show_found(found, wrapped),
                Answer::Counted { ordinal, total } => {
                    let round = if self.finding.wrapped { " \u{21BB}" } else { "" };
                    self.set_status(format!("{} of {}{round}", grouped(ordinal), grouped(total)));
                }
                Answer::Line { start, column } => {
                    self.close_find(hwnd);
                    let scale = self.frame.scale();
                    if let Some(editor) = self.editor() {
                        editor.go_to(start, column, 0, scale);
                    }
                    self.restart_blink(hwnd);
                }
                Answer::All(all) => self.apply_replace_all(hwnd, all),
            }
        }
        window::invalidate(hwnd, None);
    }

    fn show_found(&mut self, found: Option<(u64, u64)>, wrapped: bool) {
        self.finding.wrapped = wrapped;
        self.finding.current = found;
        let Some((start, end)) = found else {
            self.set_status("No matches");
            return;
        };
        self.finding.origin = start;
        let (covered, scale) = (self.covered(), self.frame.scale());
        if let Some(editor) = self.editor() {
            editor.show_match(start, end, covered, scale);
        }
    }

    /// Replaces the match that is selected, and goes to the next.
    fn replace_one(&mut self, hwnd: HWND) {
        let Some(with) = self.finding.bar.as_ref().map(|b| b.text(WITH_FIELD)) else {
            return;
        };
        let unchanged = self.text_revision() == self.finding.revision;
        let selection = self.editor().and_then(|e| e.view().selection());
        let current = self.finding.current.filter(|&m| unchanged && Some(m) == selection);
        let Some((start, end)) = current else {
            // Nothing is selected to replace: find it first.
            self.find_again(hwnd, false);
            return;
        };
        if !self.editor().is_some_and(|e| e.view_mut().replace_range(start, end, &with)) {
            self.notice = Some("Not replaced: a save is running".to_string());
            return;
        }
        let after = start + with.len() as u64;
        if let Some((_, last)) = &mut self.finding.picked {
            *last = (*last + after).saturating_sub(end);
        }
        self.finding.origin = after;
        self.finding.revision = self.text_revision();
        self.changed(hwnd);
        self.search(hwnd, false);
    }

    fn replace_all(&mut self, hwnd: HWND) {
        let Some(query) = self.query() else { return };
        self.set_status("\u{2026}");
        let job = Job::All {
            query,
            scope: self.scope(),
        };
        self.run_job(hwnd, job);
    }

    fn apply_replace_all(&mut self, hwnd: HWND, all: Option<Vec<Match>>) {
        self.set_status("");
        let Some(matches) = all else {
            self.notice = Some(format!(
                "More than {} matches: nothing was replaced",
                grouped(REPLACE_MAX as u64)
            ));
            return;
        };
        if matches.is_empty() {
            self.set_status("No matches");
            return;
        }
        let Some(with) = self.finding.bar.as_ref().map(|b| b.text(WITH_FIELD)) else {
            return;
        };
        if !self.editor().is_some_and(|e| e.view_mut().replace_all(&matches, &with)) {
            self.notice = Some("Not replaced: a save is running".to_string());
            return;
        }
        let taken: u64 = matches.iter().map(|m| m.end - m.start).sum();
        if let Some((_, last)) = &mut self.finding.picked {
            *last = (*last + (matches.len() * with.len()) as u64).saturating_sub(taken);
        }
        self.finding.current = None;
        self.finding.revision = self.text_revision();
        let count = grouped(matches.len() as u64);
        self.set_status(format!("{count} replaced"));
        self.notice = Some(format!("{count} replaced"));
        self.changed(hwnd);
    }

    /// `1200`, or `1200:15` for a column too; on bytes, an offset.
    fn go_to_line(&mut self, hwnd: HWND) {
        let asked = self.finding.bar.as_ref().map(|b| (b.text(LINE_FIELD), b.offsets()));
        let Some((typed, offsets)) = asked else {
            return;
        };
        if offsets {
            return self.go_to_offset(hwnd, &typed);
        }
        match parse_line(&typed) {
            Some((number, column)) => {
                self.set_status("\u{2026}");
                self.run_job(hwnd, Job::Line { number, column });
            }
            None => self.set_status("Not a line"),
        }
    }

    /// No worker: an offset is where it says.
    fn go_to_offset(&mut self, hwnd: HWND, typed: &str) {
        let Some(at) = parse_offset(typed) else {
            return self.set_status("Not an offset");
        };
        let scale = self.frame.scale();
        if !self.editor().is_some_and(|e| e.go_to_offset(at, 0, scale)) {
            return self.set_status("Past the end");
        }
        self.close_find(hwnd);
        self.restart_blink(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The text was changed by something else than the search: what it found
    /// is out of date.
    pub(super) fn find_edited(&mut self) {
        if !self.finding.open || self.text_revision() == self.finding.revision {
            return;
        }
        self.finding.revision = self.text_revision();
        self.finding.current = None;
        self.finding.picked = None;
        if let Some(bar) = &self.finding.bar
            && bar.kind() == Kind::Find
        {
            bar.set_in_selection(false);
            bar.set_status(String::new());
        }
    }

    /// Another document is shown: the card goes on with it.
    pub(super) fn find_retarget(&mut self) {
        if !self.finding.open {
            return;
        }
        for document in &mut self.documents {
            document.view.view_mut().set_highlight(None);
        }
        self.finding.search = None;
        self.finding.current = None;
        self.finding.picked = None;
        self.finding.revision = self.text_revision();
        self.finding.origin = self.editor().map_or(0, |e| e.view().caret_offset());
        if self.finding.bar.as_ref().is_some_and(|b| b.kind() == Kind::Line) {
            return self.prepare_go_to();
        }
        let query = self.query();
        self.highlight(query);
        if let Some(bar) = &self.finding.bar {
            bar.set_in_selection(false);
            bar.set_status(String::new());
        }
    }

    /// Something was asked on the card.
    pub(super) fn on_find_action(&mut self, hwnd: HWND, code: usize) {
        let Some(action) = Action::from_code(code) else {
            return;
        };
        if !self.finding.open {
            return;
        }
        self.notice = None;
        match action {
            Action::Typed => {
                if self.finding.bar.as_ref().is_some_and(|b| b.kind() == Kind::Find) {
                    self.search(hwnd, false);
                }
            }
            Action::Options => self.search(hwnd, false),
            Action::InSelection => self.toggle_in_selection(hwnd),
            Action::Previous => self.find_again(hwnd, true),
            Action::Next => self.find_again(hwnd, false),
            Action::ReplaceOne => self.replace_one(hwnd),
            Action::ReplaceAll => self.replace_all(hwnd),
            Action::Expand => {
                if let Some(bar) = &mut self.finding.bar {
                    let replace = !bar.replace_shown();
                    bar.set_kind(Kind::Find, replace);
                }
                self.place_findbar(hwnd);
                window::invalidate(hwnd, None);
            }
            Action::Close => self.close_find(hwnd),
        }
    }

    fn toggle_in_selection(&mut self, hwnd: HWND) {
        let Some(on) = self.finding.bar.as_ref().map(|b| !b.options().2) else {
            return;
        };
        if on && self.finding.picked.is_none() {
            // A selection made since the card opened, not a match of ours.
            let selection = self.editor().and_then(|e| e.view().selection());
            self.finding.picked = selection.filter(|&s| Some(s) != self.finding.current);
        }
        if on && self.finding.picked.is_none() {
            self.set_status("No selection");
            return;
        }
        if let Some(bar) = &self.finding.bar {
            bar.set_in_selection(on);
        }
        if let Some((start, _)) = self.finding.picked {
            self.finding.origin = start;
        }
        self.search(hwnd, false);
    }

    /// A key in a box of the card. `true` if it was taken.
    pub(super) fn on_find_key(&mut self, hwnd: HWND, key: u16, field: usize) -> bool {
        let ctrl = keyboard::is_down(VK_CONTROL);
        let alt = keyboard::is_down(VK_MENU);
        let shift = keyboard::is_down(VK_SHIFT);
        let Some((kind, replace)) = self.finding.bar.as_ref().map(|b| (b.kind(), b.replace_shown()))
        else {
            return false;
        };
        match key {
            k if k == VK_ESCAPE.0 => self.close_find(hwnd),
            k if k == VK_RETURN.0 => {
                if kind == Kind::Line {
                    self.go_to_line(hwnd);
                } else if field == WITH_FIELD && ctrl && alt {
                    self.replace_all(hwnd);
                } else if field == WITH_FIELD {
                    self.replace_one(hwnd);
                } else {
                    self.find_again(hwnd, shift);
                }
            }
            k if k == VK_TAB.0 && !ctrl => {
                if replace && let Some(bar) = &self.finding.bar {
                    bar.focus(if field == FIND_FIELD { WITH_FIELD } else { FIND_FIELD });
                }
            }
            _ => {
                // The window's own commands work from the boxes; the editing
                // ones are the box's.
                let pressed = Keys { ctrl, alt, shift, key };
                match self.config.keys.find(pressed) {
                    Some(command) if !matches!(command, Command::Edit(_)) => {
                        self.notice = None;
                        self.run_command(hwnd, command);
                    }
                    _ => return false,
                }
            }
        }
        true
    }
}

/// The line and column (from 1) `typed` asks for.
fn parse_line(typed: &str) -> Option<(u64, usize)> {
    let mut parts = typed.trim().splitn(2, [':', ',']);
    let line = parts.next()?.trim().parse().ok().filter(|&n| n > 0)?;
    let column = match parts.next().map(str::trim) {
        None | Some("") => 1,
        Some(column) => column.parse().ok()?,
    };
    Some((line, column))
}

/// The offset `typed` asks for: hexadecimal, as the rows show it, or decimal
/// after a `#`.
fn parse_offset(typed: &str) -> Option<u64> {
    let typed = typed.trim();
    let (digits, radix) = match typed.strip_prefix('#') {
        Some(decimal) => (decimal, 10),
        None => {
            let hex = typed.strip_prefix("0x").or_else(|| typed.strip_prefix("0X"));
            (hex.unwrap_or(typed), 16)
        }
    };
    // `from_str_radix` takes a sign.
    if digits.starts_with('+') {
        return None;
    }
    u64::from_str_radix(digits, radix).ok()
}

#[cfg(test)]
mod tests {
    use super::{parse_line, parse_offset};

    #[test]
    fn an_offset_is_hexadecimal_unless_it_says_decimal() {
        assert_eq!(parse_offset(" 1F4 "), Some(500));
        assert_eq!(parse_offset("0x1f4"), Some(500));
        assert_eq!(parse_offset("500"), Some(1280));
        assert_eq!(parse_offset("#500"), Some(500));
        for wrong in ["", "#", "0x", "12g", "-1", "+1", "#1F"] {
            assert_eq!(parse_offset(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_line_and_a_column_are_read() {
        assert_eq!(parse_line(" 12 "), Some((12, 1)));
        assert_eq!(parse_line("12:5"), Some((12, 5)));
        assert_eq!(parse_line("12, 5"), Some((12, 5)));
        assert_eq!(parse_line("12:"), Some((12, 1)));
        for wrong in ["", "0", "a", "12:b", "-3"] {
            assert_eq!(parse_line(wrong), None, "{wrong}");
        }
    }
}
