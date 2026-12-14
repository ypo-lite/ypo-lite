//! The screens the navigation pane lists.

use windows_reactor::*;

/// One screen per group of settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Screen {
    #[default]
    General,
    Editor,
    Languages,
    Colours,
    Themes,
    Tabs,
    Markdown,
    Clipboard,
    Keys,
}

impl Screen {
    /// The navigation pane's order.
    pub const ALL: [Screen; 9] = [
        Screen::General,
        Screen::Editor,
        Screen::Languages,
        Screen::Colours,
        Screen::Themes,
        Screen::Tabs,
        Screen::Markdown,
        Screen::Clipboard,
        Screen::Keys,
    ];

    /// `NavigationViewItem`'s tag, round-tripped by `on_selected_tag_changed`,
    /// and what the preferences file says.
    pub fn tag(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Editor => "editor",
            Self::Languages => "languages",
            Self::Colours => "colours",
            Self::Themes => "themes",
            Self::Tabs => "tabs",
            Self::Markdown => "markdown",
            Self::Clipboard => "clipboard",
            Self::Keys => "keys",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|screen| screen.tag() == tag.trim())
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Editor => "Editor",
            Self::Languages => "Languages",
            Self::Colours => "Colours",
            Self::Themes => "Themes",
            Self::Tabs => "Tabs",
            Self::Markdown => "Markdown",
            Self::Clipboard => "Clipboard",
            Self::Keys => "Keys",
        }
    }

    pub fn symbol(self) -> Symbol {
        match self {
            Self::General => Symbol::Setting,
            Self::Editor => Symbol::Edit,
            Self::Languages => Symbol::Globe,
            Self::Colours => Symbol::FontColor,
            Self::Themes => Symbol::Highlight,
            Self::Tabs => Symbol::NewWindow,
            Self::Markdown => Symbol::Document,
            Self::Clipboard => Symbol::Paste,
            Self::Keys => Symbol::Keyboard,
        }
    }
}
