//! How git's states look, as `<git>` says (`docs/design/git-plan.md`, G1, G3,
//! G4 and G6): each state's symbol and colour, which states show, which one
//! wins where only one can, and the status column's words. No window, no disk.

use super::marks::{Shape, mark};
use super::status::{Priority, State};
use crate::look::Catalog;

/// What stands for a state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Symbol {
    /// A shape of ours.
    Shape(Shape),
    /// An icon of `<icons>`, by name: a glyph, which takes the state's
    /// colour, or a file's icon, shown as it is.
    Icon(String),
    /// `shape="none"`: nothing drawn.
    Nothing,
}

impl Symbol {
    /// The value of a `shape` setting.
    pub fn of_shape(text: &str) -> Option<Self> {
        if text == "none" {
            return Some(Self::Nothing);
        }
        Shape::parse(text).map(Self::Shape)
    }
}

/// What a `<state>` changes of one state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StateStyle {
    /// `shape` or `icon`.
    pub symbol: Option<Symbol>,
    /// A name of `<colors>`.
    pub color: Option<String>,
    /// `show="no"`: as if the state were not there, for the list's marks.
    pub hidden: bool,
}

/// The look of git in the file list and the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStyle {
    /// By state, in [`State::ALL`]'s order.
    states: [StateStyle; 7],
    /// `<git shape>`: every state's, unless its `<state>` says otherwise.
    pub shape: Option<Symbol>,
    /// `<git priority>`, nothing hidden: see [`GitStyle::priority`].
    pub order: Priority,
    /// `name-color`: the row's name takes its state's colour.
    pub name_color: bool,
    /// `status-text="words"`.
    pub words: bool,
    /// `column`: the status column.
    pub column: bool,
    /// `folders`: a folder shows the states under it.
    pub folders: bool,
}

impl Default for GitStyle {
    fn default() -> Self {
        Self {
            states: Default::default(),
            shape: None,
            order: Priority::default(),
            name_color: false,
            words: false,
            column: true,
            folders: true,
        }
    }
}

/// The grey of a state without a colour, in a light and a dark theme.
const GREY: [u32; 2] = [0x76_7676, 0x9A_9A9A];

/// A state by the name the settings give it.
pub fn state_named(name: &str) -> Option<State> {
    Some(match name {
        "conflict" => State::Conflict,
        "deleted" => State::Deleted,
        "modified" => State::Modified,
        "renamed" => State::Renamed,
        "staged" => State::Staged,
        "untracked" => State::Untracked,
        "ignored" => State::Ignored,
        _ => return None,
    })
}

fn place(state: State) -> usize {
    State::ALL.iter().position(|&s| s == state).unwrap_or(0)
}

impl GitStyle {
    pub fn of(&self, state: State) -> &StateStyle {
        &self.states[place(state)]
    }

    pub fn of_mut(&mut self, state: State) -> &mut StateStyle {
        &mut self.states[place(state)]
    }

    /// The state's own symbol, else the one all share, else the default.
    pub fn symbol(&self, state: State) -> Symbol {
        let own = self.of(state).symbol.as_ref();
        own.or(self.shape.as_ref())
            .cloned()
            .unwrap_or_else(|| Symbol::Shape(mark(state).0))
    }

    /// The colour of the state's symbol and name, as `0x00RRGGBB`: `text`
    /// (the list's) when `<colors>` does not have the one named.
    pub fn rgb(&self, state: State, catalog: &Catalog, dark: bool, text: u32) -> u32 {
        match self.of(state).color.as_deref().or(mark(state).1) {
            None => GREY[usize::from(dark)],
            Some(name) => catalog.color(name).map_or(text, |color| color.rgb(dark)),
        }
    }

    /// The order of urgency, without the states not to be shown.
    pub fn priority(&self) -> Priority {
        State::ALL
            .into_iter()
            .filter(|&state| self.of(state).hidden)
            .fold(self.order.clone(), Priority::hiding)
    }
}

/// What the status column says with `status-text="words"`: the staged side,
/// then the other.
pub fn words(states: [Option<State>; 2]) -> String {
    let word = |state| match state {
        State::Conflict => "Conflict",
        State::Deleted => "Deleted",
        State::Modified => "Modified",
        State::Renamed => "Renamed",
        State::Staged => "Staged",
        State::Untracked => "Untracked",
        State::Ignored => "Ignored",
    };
    let staged = |state| match state {
        State::Deleted => "Staged deletion",
        State::Renamed => "Staged rename",
        other => word(other),
    };
    match states {
        [None, None] => String::new(),
        [Some(state), None] => staged(state).to_string(),
        [None, Some(state)] => word(state).to_string(),
        [Some(State::Conflict), Some(State::Conflict)] => word(State::Conflict).to_string(),
        [Some(first), Some(second)] => {
            format!("{} · {}", staged(first), word(second).to_lowercase())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_s_symbol_is_its_own_else_the_shared_one_else_the_default() {
        let mut style = GitStyle::default();
        assert_eq!(
            style.symbol(State::Untracked),
            Symbol::Shape(Shape::Question)
        );
        style.shape = Symbol::of_shape("dot");
        assert_eq!(style.symbol(State::Untracked), Symbol::Shape(Shape::Dot));
        style.of_mut(State::Untracked).symbol = Some(Symbol::Icon("star".into()));
        assert_eq!(style.symbol(State::Untracked), Symbol::Icon("star".into()));
        assert_eq!(style.symbol(State::Staged), Symbol::Shape(Shape::Dot));
    }

    #[test]
    fn the_words_of_the_settings_are_read() {
        for (text, shape) in [
            ("dot", Shape::Dot),
            ("square", Shape::Square),
            ("ring", Shape::Ring),
            ("triangle", Shape::Triangle),
            ("plus", Shape::Plus),
            ("minus", Shape::Minus),
            ("check", Shape::Check),
            ("question", Shape::Question),
            ("diamond", Shape::Diamond),
            ("dotted", Shape::Dotted),
        ] {
            assert_eq!(Symbol::of_shape(text), Some(Symbol::Shape(shape)), "{text}");
        }
        assert_eq!(Symbol::of_shape("none"), Some(Symbol::Nothing));
        assert_eq!(Symbol::of_shape("Dot"), None);
        assert_eq!(Symbol::of_shape(""), None);
        for state in State::ALL {
            let name = format!("{state:?}").to_lowercase();
            assert_eq!(state_named(&name), Some(state));
        }
        assert_eq!(state_named("clean"), None);
    }

    #[test]
    fn a_state_s_colour_is_the_one_named_for_the_theme() {
        let mut style = GitStyle::default();
        let mut catalog = Catalog::default();
        let of = |style: &GitStyle, catalog: &Catalog, dark| {
            style.rgb(State::Staged, catalog, dark, 0x12_3456)
        };
        assert_ne!(of(&style, &catalog, false), of(&style, &catalog, true));
        assert_eq!(style.rgb(State::Ignored, &catalog, true, 1), GREY[1]);
        style.of_mut(State::Staged).color = Some("purple".into());
        let purple = catalog.color("purple").expect("a colour").rgb(false);
        assert_eq!(of(&style, &catalog, false), purple);
        catalog.colors.clear();
        assert_eq!(of(&style, &catalog, false), 0x12_3456);
    }

    #[test]
    fn a_hidden_state_leaves_its_place_to_the_next() {
        let mut style = GitStyle {
            order: Priority::new(&[State::Untracked, State::Modified]),
            ..GitStyle::default()
        };
        assert_eq!(style.priority().order()[0], State::Untracked);
        style.of_mut(State::Untracked).hidden = true;
        let shown: Vec<State> = style.priority().shown().collect();
        assert_eq!(shown[0], State::Modified);
        assert!(!shown.contains(&State::Untracked) && shown.len() == 6);
    }

    #[test]
    fn the_column_s_words_say_each_side() {
        use State::{Conflict, Deleted, Modified, Renamed, Staged, Untracked};
        for (states, said) in [
            ([None, None], ""),
            ([None, Some(Modified)], "Modified"),
            ([Some(Staged), None], "Staged"),
            ([Some(Staged), Some(Modified)], "Staged · modified"),
            ([Some(Deleted), None], "Staged deletion"),
            ([Some(Renamed), Some(Deleted)], "Staged rename · deleted"),
            ([None, Some(Untracked)], "Untracked"),
            ([Some(Conflict), Some(Conflict)], "Conflict"),
        ] {
            assert_eq!(words(states), said, "{states:?}");
        }
    }
}
