//! Find, replace and go to line: what the card (`find`) asks, the search
//! on its worker (`search`), and what is done with its answers.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT, VK_TAB,
};
use y_core::keyboard;
use y_core::keys::Keys;
use y_core::memory;
use y_core::window;
use y_text::search::{Match, Query};
use y_textedit::document::grouped;

use super::content::text_at_mut;
use super::input::focus_later;
use super::{App, Document, RELEASE_MS, RELEASE_TIMER};
use crate::commands::{self, Command};
use crate::find::search::{self, Answer, Job, REPLACE_MAX, Search};
use crate::find::{Action, FIND_FIELD, FindBar, Hints, Kept, Kind, LINE_FIELD, WITH_FIELD};
use crate::identity::WM_SEARCH;
use crate::preview::split::Mode;

/// A selection longer than this is not taken as what to look for.
const PREFILL_MAX: u64 = 200;

/// The state of the search.
#[derive(Default)]
pub(super) struct Finding {
    /// Made when first asked for, and dropped a moment after it is closed.
    bar: Option<FindBar>,
    /// What the card dropped had.
    kept: Kept,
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
        self.find.open
    }

    /// Shows the card for `kind`, with the row of *Replace* if asked.
    pub(super) fn open_find(&mut self, hwnd: HWND, kind: Kind, replace: bool) {
        if !self.show_card(hwnd, kind, replace) {
            return;
        }
        match kind {
            Kind::Line => {
                self.find.search = None;
                self.highlight(None);
                if let Some(bar) = &self.find.bar {
                    bar.set_text(LINE_FIELD, "");
                }
                self.prepare_go_to();
            }
            Kind::Find => self.take_selection(hwnd),
        }
        if let Some(bar) = &self.find.bar {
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
        if let Some(bar) = &self.find.bar {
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
        if self.find.bar.is_none() {
            match FindBar::new(hwnd, self.frame.palette()) {
                Ok(bar) => {
                    bar.restore(&self.find.kept);
                    self.find.bar = Some(bar);
                }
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
        if let Some(bar) = &mut self.find.bar {
            bar.set_hints(hints);
            bar.set_kind(kind, replace);
        }
        self.preview_pane.clicked_last = false;
        self.find.open = true;
        self.find.current = None;
        self.find.revision = self.text_revision();
        self.find.origin = self.editor().map_or(0, |e| e.view().caret_offset());
        self.place_findbar(hwnd);
        true
    }

    /// What is selected when the card opens: a word to look for, or lines to
    /// look in.
    fn take_selection(&mut self, hwnd: HWND) {
        let Some(editor) = self.editor() else {
            return;
        };
        let selection = editor.view().selection();
        let query = self.query().ok().flatten();
        let text = text_at_mut(&mut self.documents, self.active);
        let Some(editor) = text.map(|text| &mut text.view) else {
            return;
        };
        let mut needle = None;
        let mut lines = false;
        if let Some((start, end)) = selection {
            self.find.origin = start;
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
        self.find.picked = selection.filter(|_| lines);
        let Some(bar) = &self.find.bar else { return };
        bar.set_in_selection(lines);
        match needle {
            // The box says it was typed, which searches.
            Some(text) => {
                // Selected text is looked for as it is.
                #[cfg(feature = "regex")]
                let text = if bar.regex() {
                    y_text::search::escape(&text)
                } else {
                    text
                };
                bar.set_text(FIND_FIELD, &text);
            }
            None => self.search(hwnd, false),
        }
    }

    pub(super) fn close_find(&mut self, hwnd: HWND) {
        if !self.find.open {
            return;
        }
        self.find.open = false;
        self.find.search = None;
        for view in self.documents.iter_mut().filter_map(Document::view_mut) {
            view.set_highlight(None);
        }
        if let Some(bar) = &mut self.find.bar {
            bar.hide();
        }
        focus_later(hwnd);
        window::set_timer(hwnd, RELEASE_TIMER, RELEASE_MS);
        window::invalidate(hwnd, None);
    }

    /// A moment after the card was closed (never from a key of its own, and
    /// the worker done): it goes, and the memory it and the search took.
    pub(super) fn release_find(&mut self, hwnd: HWND) {
        window::kill_timer(hwnd, RELEASE_TIMER);
        if self.find.open {
            return;
        }
        if let Some(bar) = self.find.bar.take() {
            self.find.kept = bar.kept();
        }
        // Only the figure in Task Manager is at stake if it fails.
        let _ = memory::release_free_memory();
    }

    /// Keeps the card at the bottom centre of the editor.
    pub(super) fn place_findbar(&mut self, hwnd: HWND) {
        if !self.find.open {
            return;
        }
        let area = self.editor_area(hwnd);
        let colors = self.frame.palette();
        let dpi = window::dpi(hwnd);
        if let Some(bar) = &mut self.find.bar {
            match area {
                Some(area) => bar.place((area.left, area.right, area.bottom), colors, dpi),
                None => bar.hide(),
            }
        }
    }

    fn covered(&self) -> i32 {
        let scale = self.frame.scale();
        self.find.bar.as_ref().map_or(0, |bar| bar.covered(scale))
    }

    fn highlight(&mut self, query: Option<Query>) {
        if let Some(editor) = self.editor() {
            editor.view_mut().set_highlight(query);
        }
    }

    /// What the card says to look for; an error for a pattern that is not
    /// one.
    fn query(&self) -> Result<Option<Query>, String> {
        let Some(bar) = self.find.bar.as_ref() else {
            return Ok(None);
        };
        let (match_case, whole_word, _) = bar.options();
        let text = bar.text(FIND_FIELD);
        #[cfg(feature = "regex")]
        if bar.regex() {
            return Query::regex(&text, match_case, whole_word);
        }
        Ok(Query::new(&text, match_case, whole_word))
    }

    /// Stops what ran: the pattern cannot be looked for.
    fn bad_pattern(&mut self, why: String) {
        self.highlight(None);
        self.find.search = None;
        self.find.current = None;
        self.set_status("Bad pattern");
        self.notice = Some(format!("Bad pattern: {why}"));
    }

    fn scope(&self) -> Option<(u64, u64)> {
        let (_, _, in_selection) = self.find.bar.as_ref()?.options();
        self.find.picked.filter(|_| in_selection)
    }

    fn set_status(&self, status: impl Into<String>) {
        if let Some(bar) = &self.find.bar {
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
        self.find.revision = self.text_revision();
        match started {
            Ok(search) => self.find.search = Some(search),
            Err(error) => self.notice = Some(format!("Cannot search: {error}")),
        }
    }

    /// Looks for what the card says, from the origin.
    fn search(&mut self, hwnd: HWND, backward: bool) {
        let query = match self.query() {
            Ok(query) => query,
            Err(why) => {
                self.bad_pattern(why);
                return window::invalidate(hwnd, None);
            }
        };
        self.highlight(query.clone());
        self.find.current = None;
        match query {
            Some(query) => {
                self.set_status("\u{2026}");
                let job = Job::Find {
                    query,
                    scope: self.scope(),
                    from: self.find.origin,
                    backward,
                };
                self.run_job(hwnd, job);
            }
            None => {
                self.find.search = None;
                self.set_status("");
            }
        }
        window::invalidate(hwnd, None);
    }

    /// F3 and Shift+F3: the next or the previous match, the card shown if it
    /// is not.
    pub(super) fn find_again(&mut self, hwnd: HWND, backward: bool) {
        if !self.find.open
            || self
                .find
                .bar
                .as_ref()
                .is_some_and(|b| b.kind() != Kind::Find)
        {
            let has_words = match &self.find.bar {
                Some(bar) => !bar.text(FIND_FIELD).is_empty(),
                None => !self.find.kept.find.is_empty(),
            };
            if !has_words {
                self.open_find(hwnd, Kind::Find, false);
                return;
            }
            if !self.show_card(hwnd, Kind::Find, false) {
                return;
            }
            self.find.picked = None;
        }
        let Some(editor) = self.editor() else { return };
        let caret = editor.view().caret_offset();
        let selection = editor.view().selection();
        self.find.origin = match selection {
            Some((start, _)) if backward => start,
            Some((_, end)) => end,
            // Past an empty match, or it is found again.
            None if !backward && self.find.current == Some((caret, caret)) => caret + 1,
            None => caret,
        };
        self.search(hwnd, backward);
    }

    /// The worker has answered.
    pub(super) fn on_search(&mut self, hwnd: HWND) {
        let answers: Vec<Answer> = match &self.find.search {
            Some(search) => search.answers.try_iter().collect(),
            None => return,
        };
        let stale = self.text_revision() != self.find.revision;
        for answer in answers {
            if stale {
                self.set_status("");
                if matches!(answer, Answer::All(_) | Answer::Each(_)) {
                    self.notice = Some("The text changed: nothing was replaced".to_string());
                }
                continue;
            }
            match answer {
                Answer::Found { found, wrapped } => self.show_found(found, wrapped),
                Answer::Counted { ordinal, total } => {
                    let round = if self.find.wrapped { " \u{21BB}" } else { "" };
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
                Answer::Each(edits) => self.apply_replace_each(hwnd, edits),
            }
        }
        window::invalidate(hwnd, None);
    }

    fn show_found(&mut self, found: Option<(u64, u64)>, wrapped: bool) {
        self.find.wrapped = wrapped;
        self.find.current = found;
        let Some((start, end)) = found else {
            self.set_status("No matches");
            return;
        };
        self.find.origin = start;
        let (covered, scale) = (self.covered(), self.frame.scale());
        if let Some(editor) = self.editor() {
            editor.show_match(start, end, covered, scale);
        }
    }

    /// The line break of the text shown: what `\n` writes.
    fn newline(&mut self) -> &'static str {
        self.editor().map_or("\n", |e| e.view().typed_break())
    }

    /// Replaces the match that is selected, and goes to the next.
    fn replace_one(&mut self, hwnd: HWND) {
        let Some(with) = self.find.bar.as_ref().map(|b| b.text(WITH_FIELD)) else {
            return;
        };
        let unchanged = self.text_revision() == self.find.revision;
        let selection = self.editor().map(|e| {
            let view = e.view();
            // An empty match is the caret.
            view.selection()
                .unwrap_or((view.caret_offset(), view.caret_offset()))
        });
        let current = self
            .find
            .current
            .filter(|&m| unchanged && Some(m) == selection);
        let (Some((start, end)), Ok(Some(query))) = (current, self.query()) else {
            // Nothing is selected to replace: find it first.
            self.find_again(hwnd, false);
            return;
        };
        let newline = self.newline();
        let Some(editor) = self.editor() else { return };
        let with = if query.is_regex() {
            let text = editor.view_mut().buffer_mut();
            match query.replacement_for(text, (start, end), (&with, newline)) {
                Some(new) => new,
                None => return self.find_again(hwnd, false),
            }
        } else {
            with.into_bytes()
        };
        if !editor.view_mut().replace_range(start, end, &with) {
            self.notice = Some("Not replaced: a save is running".to_string());
            return;
        }
        let after = start + with.len() as u64;
        if let Some((_, last)) = &mut self.find.picked {
            *last = (*last + after).saturating_sub(end);
        }
        // After an empty match, the same place would match again.
        self.find.origin = after + u64::from(start == end);
        self.find.revision = self.text_revision();
        self.changed(hwnd);
        self.search(hwnd, false);
    }

    fn replace_all(&mut self, hwnd: HWND) {
        let query = match self.query() {
            Ok(Some(query)) => query,
            Ok(None) => return,
            Err(why) => return self.bad_pattern(why),
        };
        self.set_status("\u{2026}");
        let scope = self.scope();
        let job = if query.is_regex() {
            let Some(with) = self.find.bar.as_ref().map(|b| b.text(WITH_FIELD)) else {
                return;
            };
            Job::Each {
                query,
                scope,
                with,
                newline: self.newline(),
            }
        } else {
            Job::All { query, scope }
        };
        self.run_job(hwnd, job);
    }

    fn apply_replace_all(&mut self, hwnd: HWND, all: Option<Vec<Match>>) {
        let Some(matches) = self.found_to_replace(all) else {
            return;
        };
        let Some(with) = self.find.bar.as_ref().map(|b| b.text(WITH_FIELD)) else {
            return;
        };
        let taken = matches.iter().map(|m| m.end - m.start).sum();
        let written = (matches.len() * with.len()) as u64;
        let done = self
            .editor()
            .is_some_and(|e| e.view_mut().replace_all(&matches, &with));
        self.replaced(hwnd, done, matches.len(), (taken, written));
    }

    fn apply_replace_each(&mut self, hwnd: HWND, each: Option<Vec<(u64, u64, Vec<u8>)>>) {
        let Some(edits) = self.found_to_replace(each) else {
            return;
        };
        let taken = edits.iter().map(|(from, to, _)| to - from).sum();
        let written = edits.iter().map(|(_, _, new)| new.len() as u64).sum();
        let done = self
            .editor()
            .is_some_and(|e| e.view_mut().replace_each(&edits));
        self.replaced(hwnd, done, edits.len(), (taken, written));
    }

    /// What the worker found to replace, if there is something to do.
    fn found_to_replace<T>(&mut self, all: Option<Vec<T>>) -> Option<Vec<T>> {
        self.set_status("");
        match all {
            None => {
                self.notice = Some(format!(
                    "Too much to replace at once (more than {} matches): nothing was replaced",
                    grouped(REPLACE_MAX as u64)
                ));
                None
            }
            Some(all) if all.is_empty() => {
                self.set_status("No matches");
                None
            }
            all => all,
        }
    }

    /// After *Replace all*: `taken` bytes are now `written` ones.
    fn replaced(&mut self, hwnd: HWND, done: bool, count: usize, (taken, written): (u64, u64)) {
        if !done {
            self.notice = Some("Not replaced: a save is running".to_string());
            return;
        }
        if let Some((_, last)) = &mut self.find.picked {
            *last = (*last + written).saturating_sub(taken);
        }
        self.find.current = None;
        self.find.revision = self.text_revision();
        let count = grouped(count as u64);
        self.set_status(format!("{count} replaced"));
        self.notice = Some(format!("{count} replaced"));
        self.changed(hwnd);
    }

    /// `1200`, or `1200:15` for a column too; on bytes, an offset.
    fn go_to_line(&mut self, hwnd: HWND) {
        let asked = self
            .find
            .bar
            .as_ref()
            .map(|b| (b.text(LINE_FIELD), b.offsets()));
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
        if !self.find.open || self.text_revision() == self.find.revision {
            return;
        }
        self.find.revision = self.text_revision();
        self.find.current = None;
        self.find.picked = None;
        if let Some(bar) = &self.find.bar
            && bar.kind() == Kind::Find
        {
            bar.set_in_selection(false);
            bar.set_status(String::new());
        }
    }

    /// Another document is shown: the card goes on with it.
    pub(super) fn find_retarget(&mut self) {
        if !self.find.open {
            return;
        }
        for view in self.documents.iter_mut().filter_map(Document::view_mut) {
            view.set_highlight(None);
        }
        self.find.search = None;
        self.find.current = None;
        self.find.picked = None;
        self.find.revision = self.text_revision();
        self.find.origin = self.editor().map_or(0, |e| e.view().caret_offset());
        if self
            .find
            .bar
            .as_ref()
            .is_some_and(|b| b.kind() == Kind::Line)
        {
            return self.prepare_go_to();
        }
        let query = self.query().ok().flatten();
        self.highlight(query);
        if let Some(bar) = &self.find.bar {
            bar.set_in_selection(false);
            bar.set_status(String::new());
        }
    }

    /// Something was asked on the card.
    pub(super) fn on_find_action(&mut self, hwnd: HWND, code: usize) {
        let Some(action) = Action::from_code(code) else {
            return;
        };
        if !self.find.open {
            return;
        }
        self.notice = None;
        match action {
            Action::Typed => {
                if self
                    .find
                    .bar
                    .as_ref()
                    .is_some_and(|b| b.kind() == Kind::Find)
                {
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
                if let Some(bar) = &mut self.find.bar {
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
        let Some(on) = self.find.bar.as_ref().map(|b| !b.options().2) else {
            return;
        };
        if on && self.find.picked.is_none() {
            // A selection made since the card opened, not a match of ours.
            let selection = self.editor().and_then(|e| e.view().selection());
            self.find.picked = selection.filter(|&s| Some(s) != self.find.current);
        }
        if on && self.find.picked.is_none() {
            self.set_status("No selection");
            return;
        }
        if let Some(bar) = &self.find.bar {
            bar.set_in_selection(on);
        }
        if let Some((start, _)) = self.find.picked {
            self.find.origin = start;
        }
        self.search(hwnd, false);
    }

    /// A key in a box of the card. `true` if it was taken.
    pub(super) fn on_find_key(&mut self, hwnd: HWND, key: u16, field: usize) -> bool {
        let ctrl = keyboard::is_down(VK_CONTROL);
        let alt = keyboard::is_down(VK_MENU);
        let shift = keyboard::is_down(VK_SHIFT);
        let Some((kind, replace)) = self
            .find
            .bar
            .as_ref()
            .map(|b| (b.kind(), b.replace_shown()))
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
                if replace && let Some(bar) = &self.find.bar {
                    bar.focus(if field == FIND_FIELD {
                        WITH_FIELD
                    } else {
                        FIND_FIELD
                    });
                }
            }
            _ => {
                // The window's own commands work from the boxes; the editing
                // ones are the box's.
                let pressed = Keys {
                    ctrl,
                    alt,
                    shift,
                    key,
                };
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
            let hex = typed
                .strip_prefix("0x")
                .or_else(|| typed.strip_prefix("0X"));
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
