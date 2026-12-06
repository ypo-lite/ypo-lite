//! What the search box is doing: the text typed, the results for it and which
//! one is selected. Pure — the window turns key presses and mouse movement
//! into [`Event`]s, and acts on the [`Outcome`] each one returns.
//!
//! Splitting it this way keeps every key of spec §2 a unit test, and leaves
//! the window with the Win32 half only: reading the keyboard, the clipboard,
//! painting.
//!
//! This file is the state, the selection and the keys. `menu` holds the action
//! menu and the actions of a result, `browsing` the Miller columns and the
//! details pane, `listing` the rows built for what is typed.

use crate::model::{ActionId, ActionsConfig, MenusBrowse, ResultsLayout};

use super::actions::Available;
use super::columns::Columns;
use super::commands::{Command, Line, PREFIXES};
use super::files::Progress;
use super::hotkey::KeyCombo;
use super::index::{Field, Index, Kind, Source};
use super::input::Input;
use super::layout::RowKind;
use super::query::{Hit, Query, Scope, Searcher};
use super::results::Heading;
pub use super::sections::{Place, SectionRow};

mod browsing;
mod listing;
mod menu;

use listing::letter_of;

/// How many results `PgUp`/`PgDn` move over.
pub const PAGE: usize = 5;

pub use super::keys::{Chord, Key, Mods};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// A typed character.
    Char(char),
    /// Text pasted (the window read the clipboard after [`Outcome::Paste`]).
    Paste(String),
    Key(Key, Mods),
}

/// What the window does next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Nothing visible changed.
    Nothing,
    Redraw,
    /// Close the window without acting.
    Close,
    /// Do this action to this result (Enter, a click, a shortcut…).
    Activate(Hit, ActionId),
    /// Put this text on the clipboard.
    Copy(String),
    /// Read the clipboard and answer with [`Event::Paste`].
    Paste,
    /// Run this y-pop command (`>`).
    Command(Command),
    /// Enter on the answer of a key check (`#`): the window knows whether the key
    /// is free.
    CheckKey,
    /// A column opened on this browsed folder (an entry of the index): list it,
    /// and answer with [`State::column_listed`].
    ListFolder(u32),
}

/// One row of the list, in the order shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Header(Heading),
    /// The header of a letter of an A–Z list; `#` for what is not a letter.
    Letter(char),
    Result(Hit),
    /// A section of the empty box: Enter opens it as a chip.
    Section(SectionRow),
    /// A line of a prefixed list: a command, a prefix, the answer of a key check.
    Line(Line),
    /// The line of clickable prefixes under the sections.
    Prefixes,
}

impl Row {
    /// Whether the selection can rest on it: not a header, not the line of
    /// prefixes, not the note on how `/` is doing.
    pub fn selectable(&self) -> bool {
        !matches!(
            self,
            Self::Header(_) | Self::Letter(_) | Self::Prefixes | Self::Line(Line::Scan)
        )
    }
}

/// The action menu opened on a result: what it lists and which line is lit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ActionMenu {
    /// The row it belongs to, and hangs from.
    pub row: usize,
    /// The actions that apply to that result, in the configured order.
    pub items: Vec<Available>,
    pub selected: usize,
}

/// What the search box is doing: see the module doc.
pub struct State {
    input: Input,
    query: Query,
    /// The groups entered with Tab, outermost first: the chips in the box.
    /// A search looks only under the last.
    scopes: Vec<Place>,
    layout: ResultsLayout,
    searcher: Searcher,
    rows: Vec<Row>,
    /// Index into `rows`, always of a [`Row::Result`].
    selected: Option<usize>,
    /// Which actions exist, and the keys that reach them.
    actions: ActionsConfig,
    /// Open while the user chooses an action; the keys then belong to it.
    menu: Option<ActionMenu>,
    /// Whether the selected row shows buttons (`row-actions`).
    row_actions: bool,
    /// What Windows remembers, newest first. The empty box lists the first
    /// [`Self::recent_shown`]; [`Place::Recent`] lists them all.
    recent: Vec<Recent>,
    /// `<recent count>`.
    recent_shown: usize,
    /// The sections the empty box lists under Browse.
    sections: Vec<SectionRow>,
    /// The search hotkey, listed by `#`.
    search_hotkey: Option<KeyCombo>,
    /// What the typed combination is, when `#` asks whether it is free: the
    /// text after the prefix, for the window to probe.
    check: Option<String>,
    /// How the listing of `/` is going.
    scan: Progress,
    /// `collapsed="true"`: the list can be folded away, leaving the input row.
    collapsible: bool,
    /// Folded now: no rows, whatever the text. Only ever true when collapsible.
    folded: bool,
    /// `<menus browse>`: how [`Place::Menus`] opens.
    menus_browse: MenusBrowse,
    /// Open while inside [`Place::Menus`], with `browse="columns"`.
    columns: Option<Columns>,
    /// The letters of the A–Z list being shown, for its index.
    letters: Vec<char>,
}

/// One row of the history: what the empty box lists under **Recent**.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Recent {
    /// Position in [`Index::entries`].
    pub entry: u32,
    /// Position in [`super::history::Listing::items`].
    pub item: u32,
    /// Seconds since 1970.
    pub last: u64,
}

impl State {
    pub fn new(layout: ResultsLayout, actions: ActionsConfig) -> Self {
        Self {
            input: Input::new(),
            query: Query::default(),
            scopes: Vec::new(),
            layout,
            searcher: Searcher::new(),
            rows: Vec::new(),
            selected: None,
            actions,
            menu: None,
            row_actions: true,
            recent: Vec::new(),
            recent_shown: usize::MAX,
            sections: Vec::new(),
            search_hotkey: None,
            check: None,
            scan: Progress::default(),
            collapsible: false,
            folded: false,
            menus_browse: MenusBrowse::default(),
            columns: None,
            letters: Vec::new(),
        }
    }

    /// `<menus browse>`: how the tray menus section opens.
    pub fn with_menus_browse(mut self, browse: MenusBrowse) -> Self {
        self.menus_browse = browse;
        self
    }

    /// `<recent count>`: how many rows the empty box shows. A longer history
    /// is reached through a row that opens [`Place::Recent`].
    pub fn with_recent_shown(mut self, shown: usize) -> Self {
        self.recent_shown = shown;
        self
    }

    /// Sets what the history lists and what it adds to the scores, and shows
    /// the empty box. Called once, as the window opens.
    pub fn start(
        &mut self,
        index: &Index,
        recent: Vec<Recent>,
        sections: Vec<SectionRow>,
        bonuses: Vec<u32>,
    ) {
        self.recent = recent;
        self.sections = sections;
        self.searcher.set_bonuses(bonuses);
        self.refresh(index);
    }

    /// Whether `hit` is a row of the history.
    fn is_recent(&self, hit: Hit) -> bool {
        self.recent_row(hit).is_some()
    }

    /// The history's line for `hit`, if it is listed as such right now: on the
    /// empty box, or anywhere in [`Place::Recent`].
    pub fn recent_row(&self, hit: Hit) -> Option<Recent> {
        let on_empty_box =
            self.query.is_empty() && self.scopes.is_empty() && self.prefix().is_none();
        if !on_empty_box && self.scopes.last() != Some(&Place::Recent) {
            return None;
        }
        self.recent
            .iter()
            .find(|recent| recent.entry == hit.entry)
            .copied()
    }

    /// Takes the launch of `entry` off the Recent list (it was forgotten), the
    /// selection staying where it was.
    pub fn remove_recent(&mut self, index: &Index, entry: u32) {
        let at = self.selected;
        self.recent.retain(|recent| recent.entry != entry);
        self.refresh(index);
        if let Some(at) = at {
            let same_place =
                matches!(self.rows.get(at), Some(Row::Result(_) | Row::Section(_))).then_some(at);
            self.selected = same_place.or_else(|| {
                let last_recent = self
                    .rows
                    .iter()
                    .rposition(|row| matches!(row, Row::Result(_)));
                last_recent.or_else(|| self.first_selectable())
            });
        }
    }

    /// `collapsed="true"`: opens folded, as the input row alone (spec §2.4).
    /// `↓` or [`Self::unfold`] shows the list; `↑` on its first row, `Esc` with
    /// nothing typed, or erasing the text folds it again.
    pub fn with_collapsed(mut self, collapsed: bool) -> Self {
        self.collapsible = collapsed;
        self.folded = collapsed;
        self
    }

    /// Whether the list is folded away (the window is then one row high).
    pub fn folded(&self) -> bool {
        self.folded
    }

    /// Whether the window can fold at all, to draw the **⌄** that unfolds it.
    pub fn collapsible(&self) -> bool {
        self.collapsible
    }

    /// Shows the list again: Recent, or the group entered, first row selected.
    pub fn unfold(&mut self, index: &Index) -> Outcome {
        if !self.folded {
            return Outcome::Nothing;
        }
        self.folded = false;
        self.refresh(index);
        Outcome::Redraw
    }

    /// The first row of the unfolded empty box is selected (or there is none),
    /// so `↑` has nowhere to go but out of the list. Only when collapsible.
    fn at_top_of_empty_box(&self) -> bool {
        self.collapsible
            && !self.folded
            && self.query.is_empty()
            && self.scopes.is_empty()
            && self.prefix().is_none()
            && self.selected == self.first_selectable()
    }

    /// The first row a selection can rest on: not a header.
    fn first_selectable(&self) -> Option<usize> {
        self.rows.iter().position(Row::selectable)
    }

    fn fold(&mut self, index: &Index) -> Outcome {
        self.folded = true;
        self.refresh(index);
        Outcome::Redraw
    }

    /// After the text changed: typing unfolds, and erasing everything folds
    /// again — unless a group is entered, which is a place worth staying in.
    fn settle(&mut self, index: &Index) {
        if self.collapsible {
            self.folded = self.input.is_empty() && self.scopes.is_empty();
        }
        self.refresh(index);
    }

    /// `row-actions`: whether the selected row shows its action buttons.
    pub fn with_row_actions(mut self, row_actions: bool) -> Self {
        self.row_actions = row_actions;
        self
    }

    /// The actions shown as buttons on the selected row, in the configured
    /// order. Empty with `row-actions="false"`. The **⋯** that opens the menu
    /// is the window's to add, whenever [`Self::has_row_buttons`].
    pub fn row_buttons(&self, index: &Index) -> Vec<ActionId> {
        if !self.row_actions {
            return Vec::new();
        }
        self.available_actions(index)
            .into_iter()
            .filter(|action| action.button)
            .map(|action| action.id)
            .collect()
    }

    /// Whether the selected row has buttons at all: `row-actions` is on and
    /// some action applies to it.
    pub fn has_row_buttons(&self, index: &Index) -> bool {
        self.row_actions && !self.available_actions(index).is_empty()
    }

    /// A click on the `n`th of [`Self::row_buttons`]: does that action to the
    /// selected result.
    pub fn button_click(&mut self, index: &Index, n: usize) -> Outcome {
        match self.row_buttons(index).get(n) {
            Some(&id) => self.perform(index, id),
            None => Outcome::Nothing,
        }
    }

    /// The text box.
    pub fn input(&self) -> &Input {
        &self.input
    }

    /// The typed query, for emphasizing the matched letters of a name
    /// ([`Searcher::highlight`]).
    pub fn query(&self) -> &Query {
        &self.query
    }

    /// The rows shown now: headings, results, sections, lines.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The groups entered, outermost first — what the box shows as chips.
    pub fn scopes(&self) -> &[Place] {
        &self.scopes
    }

    fn scope(&self) -> Scope {
        self.scopes.last().map_or(Scope::All, |&place| match place {
            Place::Menus => Scope::Menus,
            Place::Group(group) => Scope::Within(group),
            // Everything, then narrowed to the history by `refresh`.
            Place::Recent => Scope::All,
        })
    }

    /// The rows as the layout wants to know them.
    pub fn row_kinds(&self) -> Vec<RowKind> {
        self.rows
            .iter()
            .map(|row| match row {
                Row::Header(_) | Row::Letter(_) => RowKind::Header,
                Row::Result(_) | Row::Section(_) | Row::Line(_) => RowKind::Item,
                Row::Prefixes => RowKind::Prefixes,
            })
            .collect()
    }

    /// The selected row's index, if any.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The selected result, if any.
    pub fn selected_hit(&self) -> Option<Hit> {
        match self.rows.get(self.selected?)? {
            Row::Result(hit) => Some(*hit),
            _ => None,
        }
    }

    /// The character positions of `hit`'s name that the typed words matched,
    /// for emphasizing them. For the rows on screen only: it allocates.
    pub fn highlight(&mut self, index: &Index, hit: Hit, positions: &mut Vec<usize>) {
        self.searcher
            .highlight(&index.entries()[hit.entry as usize], &self.query, positions);
    }

    /// Hover: selects the result at `row`. `false` if it is a header, out of
    /// range, or already selected.
    pub fn select_row(&mut self, row: usize) -> bool {
        // In the columns the selection decides what is shown to the right, so
        // it takes a click: the pointer passing over must not change that.
        if self.showing_columns() {
            return false;
        }
        match self.rows.get(row) {
            Some(selectable) if selectable.selectable() && self.selected != Some(row) => {
                self.selected = Some(row);
                true
            }
            _ => false,
        }
    }

    /// A click on `row`: selects it and, if it is a result, opens it the way
    /// Enter would.
    pub fn click_row(&mut self, index: &Index, row: usize) -> Outcome {
        if let Some(depth) = self.column_depth() {
            return self.column_click(index, depth, row);
        }
        match self.rows.get(row) {
            Some(Row::Result(_)) => {
                self.selected = Some(row);
                self.perform(index, ActionId::Open)
            }
            Some(Row::Section(section)) => {
                let place = section.place;
                self.selected = Some(row);
                self.enter(index, place)
            }
            Some(line @ Row::Line(_)) if line.selectable() => {
                self.selected = Some(row);
                self.activate_line(index)
            }
            _ => Outcome::Nothing,
        }
    }

    /// `row`'s place among the results, counting from 1 — the `n` of the
    /// `Alt+n` that picks it. `None` for a header or out of range.
    pub fn result_number(&self, row: usize) -> Option<usize> {
        matches!(self.rows.get(row), Some(Row::Result(_))).then(|| {
            1 + self.rows[..row]
                .iter()
                .filter(|row| matches!(row, Row::Result(_)))
                .count()
        })
    }

    /// Whether `Alt+1…9` pick results, and the rows say so.
    pub fn quick_pick(&self) -> bool {
        self.actions.quick_pick
    }

    /// Tab: enters the selected group, if it is one. The text typed to find
    /// it is cleared — it did its job.
    fn enter_selected(&mut self, index: &Index) -> Outcome {
        if self.showing_columns() {
            return self.column_in(index);
        }
        let Some(hit) = self.selected_hit() else {
            return Outcome::Nothing;
        };
        let entry = &index.entries()[hit.entry as usize];
        if entry.kind != Kind::Group {
            return Outcome::Nothing;
        }
        match entry.node() {
            Some(group) => self.enter(index, Place::Group(group)),
            None => Outcome::Nothing,
        }
    }

    /// Goes inside `place`: it becomes a chip, and the search looks only there.
    fn enter(&mut self, index: &Index, place: Place) -> Outcome {
        self.scopes.push(place);
        if place == Place::Menus && self.menus_browse == MenusBrowse::Columns {
            self.columns = Some(Columns::new(index));
        }
        self.input.clear();
        self.refresh(index);
        Outcome::Redraw
    }

    /// The shortcut of `id`, for the footer.
    pub fn key_of(&self, id: ActionId) -> Option<Chord> {
        self.actions
            .actions
            .iter()
            .find(|binding| binding.id == id)
            .and_then(|binding| binding.key)
    }

    /// The letters of the A–Z list being shown; empty when none is.
    pub fn letters(&self) -> &[char] {
        &self.letters
    }

    /// A click on the `n`th of [`Self::letters`]: the first row under that letter
    /// is selected. Gives the row of its header, for the list to start there.
    pub fn letter_click(&mut self, n: usize) -> Option<usize> {
        let letter = *self.letters.get(n)?;
        let header = self
            .rows
            .iter()
            .position(|row| *row == Row::Letter(letter))?;
        self.selected = Some(header + 1);
        Some(header)
    }

    /// `browse="a-z"`: every app of the tray menus by name, under its letter.
    fn list_a_to_z(&mut self, index: &Index) {
        let mut apps: Vec<(char, &str, u32)> = index
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                entry.source == Source::Menu && entry.kind == Kind::App && !entry.left_out
            })
            .map(|(position, entry)| (letter_of(entry.name()), entry.name(), position as u32))
            .collect();
        // Ties stay in file order: the position comes last.
        apps.sort_unstable();
        for (letter, _, entry) in apps {
            if self.letters.last() != Some(&letter) {
                self.letters.push(letter);
                self.rows.push(Row::Letter(letter));
            }
            self.rows.push(Row::Result(Hit {
                entry,
                score: 0,
                matched: Field::Name,
            }));
        }
    }

    /// Enter, `→` or `Tab` on a section row of the empty box.
    fn enter_section(&mut self, index: &Index) -> Outcome {
        match self.selected.and_then(|row| self.rows.get(row)) {
            Some(Row::Section(section)) => {
                let place = section.place;
                self.enter(index, place)
            }
            _ => Outcome::Nothing,
        }
    }

    /// Whether the selected row is a line of a prefixed list.
    fn on_line(&self) -> bool {
        matches!(
            self.selected.and_then(|row| self.rows.get(row)),
            Some(Row::Line(_))
        )
    }

    /// Enter or a click on the selected line.
    fn activate_line(&mut self, index: &Index) -> Outcome {
        match self.selected.and_then(|row| self.rows.get(row)) {
            Some(Row::Line(Line::Command(command))) => Outcome::Command(*command),
            Some(Row::Line(Line::Prefix(prefix))) => {
                let prefix = *prefix;
                self.type_prefix(index, prefix)
            }
            Some(Row::Line(Line::SearchHotkey)) => Outcome::Close,
            Some(Row::Line(Line::Check)) => Outcome::CheckKey,
            _ => Outcome::Nothing,
        }
    }

    /// Types a prefix into an empty box, the way a click on its chip does.
    pub fn type_prefix(&mut self, index: &Index, prefix: char) -> Outcome {
        self.input.set_text(&prefix.to_string());
        self.settle(index);
        Outcome::Redraw
    }

    /// A click on the `n`th chip of the line of prefixes.
    pub fn prefix_click(&mut self, index: &Index, n: usize) -> Outcome {
        match PREFIXES.get(n) {
            Some(info) => self.type_prefix(index, info.prefix),
            None => Outcome::Nothing,
        }
    }

    /// The search hotkey, to list under `#`.
    pub fn set_search_hotkey(&mut self, hotkey: Option<KeyCombo>) {
        self.search_hotkey = hotkey;
    }

    /// The combination `#` is being asked about, when nothing in the file uses
    /// it: the text the window should try to register.
    pub fn check(&self) -> Option<&str> {
        self.check.as_deref()
    }

    /// Whether `/` is in the box, so the folders should be listed.
    pub fn wants_files(&self) -> bool {
        self.prefix() == Some('/')
    }

    /// The listing of `/` got further: `index` has more entries, or `progress`
    /// has news. The new rows join without moving the selection, which stays on
    /// the same result (and an open action menu with it) wherever that lands.
    pub fn files_changed(&mut self, index: &Index, progress: Progress) {
        self.scan = progress;
        if !self.wants_files() {
            return;
        }
        let menu = self.menu.take();
        let kept = self.selected_hit();
        self.refresh(index);
        let row = kept.and_then(|kept| {
            self.rows
                .iter()
                .position(|row| matches!(row, Row::Result(hit) if hit.entry == kept.entry))
        });
        if let Some(row) = row {
            self.selected = Some(row);
            self.menu = menu.map(|menu| ActionMenu { row, ..menu });
        }
    }

    /// The prefix typed first, if it starts a list of its own. Only on the
    /// outermost box: inside a section or a group a `>` is text.
    fn prefix(&self) -> Option<char> {
        if !self.scopes.is_empty() {
            return None;
        }
        self.input
            .text()
            .chars()
            .next()
            .filter(|c| PREFIXES.iter().any(|info| info.prefix == *c))
    }

    /// Whether the selected row is a section of the empty box.
    fn on_section(&self) -> bool {
        matches!(
            self.selected.and_then(|row| self.rows.get(row)),
            Some(Row::Section(_))
        )
    }

    /// Back out of the innermost place. Back on the empty box, the section it
    /// was opened from is selected again.
    fn leave_scope(&mut self, index: &Index) -> Outcome {
        let Some(left) = self.scopes.pop() else {
            return Outcome::Nothing;
        };
        if left == Place::Menus {
            self.columns = None;
        }
        self.refresh(index);
        let row = self
            .rows
            .iter()
            .position(|row| matches!(row, Row::Section(section) if section.place == left));
        if row.is_some() {
            self.selected = row;
        }
        Outcome::Redraw
    }

    /// Applies one `event` and says what the window does next. An open action menu
    /// takes the keys; typing waits.
    pub fn handle(&mut self, index: &Index, event: Event) -> Outcome {
        // An open action menu takes the keys; typing waits.
        if self.menu.is_some() {
            return match event {
                Event::Key(key, mods) => self.menu_keypress(index, key, mods),
                Event::Char(_) | Event::Paste(_) => Outcome::Nothing,
            };
        }
        match event {
            Event::Char(c) => self.edited(index, |input| input.insert(c.encode_utf8(&mut [0; 4]))),
            Event::Paste(text) => self.edited(index, |input| input.insert(&text)),
            Event::Key(key, mods) => self.key(index, key, mods),
        }
    }

    fn key(&mut self, index: &Index, key: Key, mods: Mods) -> Outcome {
        let Mods { ctrl, shift, .. } = mods;

        if self.showing_columns()
            && let Some(outcome) = self.column_key(index, key, mods)
        {
            return outcome;
        }

        // On a line of a prefixed list Enter does what it says.
        if self.on_line() && mods == Mods::default() && key == Key::Enter {
            return self.activate_line(index);
        }

        // On a section of the empty box Enter, `→` and Tab go inside it.
        if self.on_section()
            && mods == Mods::default()
            && matches!(key, Key::Enter | Key::Right | Key::Tab)
        {
            return self.enter_section(index);
        }

        // What the configuration binds to a shortcut comes first. (A shortcut
        // that would clash with editing or the arrows cannot be configured.)
        let chord = Chord::new(key, mods);
        if key == Key::ContextMenu || chord == self.actions.menu_key {
            return self.open_menu(index);
        }
        if let Some(binding) = self.actions.actions.iter().find(|b| b.key == Some(chord)) {
            let id = binding.id;
            return self.perform(index, id);
        }

        match key {
            // The text first, then the groups entered, then the window.
            Key::Escape if !self.input.is_empty() => self.edited(index, Input::clear),
            Key::Escape if !self.scopes.is_empty() => self.leave_scope(index),
            Key::Escape if self.collapsible && !self.folded => self.fold(index),
            Key::Escape => Outcome::Close,

            Key::Digit(n) if mods.alt && self.actions.quick_pick => self.pick(index, n as usize),
            // Enter, digits and function keys do only what they are bound to.
            Key::Enter | Key::Digit(_) | Key::Function(_) | Key::ContextMenu => Outcome::Nothing,

            Key::Down | Key::PageDown if self.folded => self.unfold(index),
            Key::Up if self.at_top_of_empty_box() => self.fold(index),
            Key::Up => self.step(-1),
            Key::Down => self.step(1),
            Key::PageUp => self.step(-(PAGE as isize)),
            Key::PageDown => self.step(PAGE as isize),

            // `←` on an empty box comes back out of a section, like Backspace.
            Key::Left if self.input.is_empty() && !self.scopes.is_empty() => {
                self.leave_scope(index)
            }
            Key::Left => self.caret(|input| input.move_left(shift, ctrl)),
            Key::Right => self.caret(|input| input.move_right(shift, ctrl)),
            Key::Home => self.caret(|input| input.home(shift)),
            Key::End => self.caret(|input| input.end(shift)),

            // On an empty box, Backspace takes the last chip away.
            Key::Backspace if self.input.is_empty() => self.leave_scope(index),
            Key::Backspace if ctrl => self.edited(index, Input::backspace_word),
            Key::Backspace => self.edited(index, Input::backspace),
            Key::Delete if ctrl => self.edited(index, Input::delete_word),
            Key::Delete => self.edited(index, Input::delete),

            Key::Tab if shift => self.leave_scope(index),
            Key::Tab => self.enter_selected(index),

            Key::Letter('A') if ctrl => self.caret(Input::select_all),
            // Copying is text only; the path of a result is an action.
            Key::Letter('C') if ctrl && self.input.has_selection() => {
                Outcome::Copy(self.input.selected_text().to_owned())
            }
            Key::Letter('X') if ctrl => {
                let cut = self.input.cut();
                match cut {
                    Some(text) => {
                        self.settle(index);
                        // The window copies first, then redraws.
                        Outcome::Copy(text)
                    }
                    None => Outcome::Nothing,
                }
            }
            Key::Letter('V') if ctrl => Outcome::Paste,
            Key::Letter(_) => Outcome::Nothing,
        }
    }

    /// An edit of the text: searches again if it changed.
    fn edited(&mut self, index: &Index, edit: impl FnOnce(&mut Input) -> bool) -> Outcome {
        if edit(&mut self.input) {
            self.settle(index);
            Outcome::Redraw
        } else {
            Outcome::Nothing
        }
    }

    /// A caret move or a selection change: always worth a redraw.
    fn caret(&mut self, change: impl FnOnce(&mut Input)) -> Outcome {
        change(&mut self.input);
        Outcome::Redraw
    }

    /// Moves the selection `by` results, stopping at the first and the last
    /// (no wrapping), skipping headers.
    fn step(&mut self, by: isize) -> Outcome {
        let results: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, kind)| kind.selectable().then_some(row))
            .collect();
        let Some(&first) = results.first() else {
            return Outcome::Nothing;
        };
        let current = self
            .selected
            .and_then(|row| results.iter().position(|&candidate| candidate == row))
            .map_or(first, |position| {
                position.saturating_add_signed(by).min(results.len() - 1)
            });
        let moved = self.selected != Some(results[current]);
        self.selected = Some(results[current]);
        if moved {
            Outcome::Redraw
        } else {
            Outcome::Nothing
        }
    }
}

#[cfg(test)]
mod tests;
