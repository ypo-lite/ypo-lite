//! y-snap Config — a WinUI 3 settings app for `y-snap.xml`, built on
//! `windows-reactor`.
//!
//! Module map:
//! - [`ui`] — the app-agnostic toolkit every screen is built from (tokens,
//!   [`ui::viewport::Viewport`], layout primitives, controls, table,
//!   editor shell). **Read `crates/ui-kit/docs/ui-toolkit.md` before
//!   adding or changing a screen.**
//! - [`shell`] — the window frame (nav pane, page scroller, Save bar) and
//!   the content [`ui::viewport::Viewport`] it leaves for screens.
//! - [`keys`] / [`ui::key_picker`] — the key catalog and the picker built on it;
//!   [`icons`] / [`icon_picker`] — the same for tile icons.
//! - one module per screen: [`hotkeys`], [`mouse`], [`overlay`], [`min_button`].
//!
//! State lives here, in one place: `ConfigApp` owns the loaded `Settings`
//! plus page-local UI state, every screen is a pure function of that state
//! and a `Viewport`, and every [`Msg`] is settled in [`ConfigApp::update`]
//! — one match arm per message, next to the one `Settings` they all edit.
//!
//! **Editing model.** Edits commit to `settings` as they happen, so the
//! table row and the live preview update while an editor is still open.
//! At most one inline editor is open at a time ([`Editing`]); opening one
//! snapshots what it edits, Cancel restores that snapshot, Done keeps the
//! edits. Opening another editor, deleting a row, or reloading closes the
//! current one first (keeping its edits) — row indices can't go stale
//! under an open editor.

#![windows_subsystem = "windows"]

mod finder;
mod hotkeys;
mod icon_picker;
mod icons;
mod min_button;
mod mouse;
mod mouse_shortcuts;
mod overlay;
mod reorder;

use ui::shell;
use ypo_ui as ui;
use ypo_ui::keys;

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, VIRTUAL_KEY};
use windows_reactor::*;
use y_core::hotkey::Hotkey;
use y_core::overlay::Color as CoreColor;
use y_core::single_instance;
use y_snap::action::{Action, Target};
use y_snap::config::{
    Binding, Button as MouseButton, Gesture, Group, Item, LoadError, Look, MouseShortcut,
    MouseTrigger, QuickAction, Settings, Shake, Style, Tap, TapKey, Theme,
};
use y_snap::ipc;

use finder::{LookEdit, LookTarget, ShakeEdit, TapEdit};

use icon_picker::IconPickerUi;
use icons::IconCategory;
use keys::KeyCategory;
use mouse::GestureKind;
use overlay::OverlaySection;
use overlay::palette::PaletteField;
use ui::key_picker::{KeyPickerEvents, KeyPickerUi};
use ui::prelude::*;

fn main() {
    // One editor at a time: two windows over one file would overwrite each
    // other's saves. A second launch (the tray's "Settings…" clicked again)
    // brings the open one forward instead. Held until the process exits.
    let _instance = match single_instance::SingleInstance::acquire(ipc::CONFIG_INSTANCE) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            single_instance::bring_to_front(ipc::CONFIG_TITLE);
            return;
        }
        // Couldn't even create the mutex: open anyway — losing the
        // one-window guarantee beats not opening at all.
        Err(_) => None,
    };
    App::run_component::<ConfigApp>(()).unwrap();
}

/// The key picker's callbacks, wired to this app's messages.
fn key_events(context: &ViewContext<ConfigApp>) -> KeyPickerEvents {
    KeyPickerEvents {
        on_key: context.callback(Msg::KeyPicked),
        on_modifier: context.callback(Msg::ModifierToggled),
        on_category: context.callback(Msg::KeyCategorySelected),
        on_search_changed: context.callback(Msg::KeySearchChanged),
        on_search_chosen: context.callback(Msg::KeySearchChosen),
    }
}

struct ConfigApp {
    settings: Result<Settings, LoadError>,
    /// Whether there was no file to load: `settings` is then empty, and Save
    /// creates the file.
    missing: bool,
    section: Section,
    /// Whether anything has changed since the last load or save.
    dirty: bool,
    save_error: Option<String>,
    /// Whether the user closed the load-warnings banner. Reset by Reload;
    /// the warnings themselves live in `Settings::warnings`.
    warnings_dismissed: bool,
    /// After the last successful save: whether a running y-snap was asked to
    /// reload it (`Some(true)`), or none was running (`Some(false)`).
    applied: Option<bool>,
    /// The list whose rows currently show ↑/↓ instead of their actions.
    reordering: Option<ListKind>,
    /// The one open inline editor, if any, with its Cancel snapshot.
    editing: Option<Editing>,
    /// The key picker's own state (category tab, search text) — shared by
    /// whichever editor is showing a picker, since only one ever is.
    key_picker: KeyPickerUi,
    /// The icon picker inside the open tile editor (Overlay or Minimize
    /// button) — closed whenever a new editor opens.
    icon_picker: IconPickerUi,
    overlay_section: OverlaySection,
    /// The application name typed in the finder's exclude box, not added yet.
    finder_exclude: String,
    /// Whether the open finder editor shows its colour picker (closed by
    /// default: it is tall).
    finder_color_open: bool,
    /// Renders what is copied while the window is alive — see
    /// `y_core::shell::ClipboardFlusher`. Held only for its `Drop`.
    _clipboard: Option<y_core::shell::ClipboardFlusher>,
    /// The window's client width in DIPs, from `on_window_size`. Starts at
    /// the initial window width; the first delivery corrects it.
    window_width: f64,
}

/// What the open inline editor edits, and the value to restore on Cancel.
#[derive(Clone, Debug)]
enum Editing {
    Hotkey {
        index: usize,
        original: Hotkey,
    },
    Tile {
        index: usize,
        original: Item,
    },
    QuickAction {
        index: usize,
        original: QuickAction,
    },
    Palette {
        field: PaletteField,
        original: CoreColor,
    },
    MouseShortcut {
        index: usize,
        original: MouseShortcut,
    },
    /// The finder's default look.
    FinderBase {
        original: Look,
    },
    FinderStyle {
        index: usize,
        original: Style,
    },
}

/// A reorderable list — what [`Msg::ReorderToggled`] and [`Msg::Moved`] are
/// about. Order is meaningful in all five: tiles and groups are laid out in
/// file order in their popups; hotkeys only for reading the file, but
/// that's still the user's to arrange.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListKind {
    Hotkeys,
    OverlayGroups,
    OverlayTiles,
    PopupTiles,
    FinderStyles,
}

/// One entry in the navigation pane, in the order shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section {
    Hotkeys,
    Mouse,
    MouseShortcuts,
    Finder,
    Overlay,
    MinButton,
}

impl Section {
    const ALL: [Self; 6] = [
        Self::Hotkeys,
        Self::Mouse,
        Self::MouseShortcuts,
        Self::Finder,
        Self::Overlay,
        Self::MinButton,
    ];

    /// `NavigationViewItem`'s tag, round-tripped by `on_selected_tag_changed`.
    fn tag(self) -> &'static str {
        match self {
            Self::Hotkeys => "hotkeys",
            Self::Mouse => "mouse",
            Self::MouseShortcuts => "mouse-shortcuts",
            Self::Finder => "finder",
            Self::Overlay => "overlay",
            Self::MinButton => "minbutton",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.tag() == tag)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Hotkeys => "Hotkeys",
            Self::Mouse => "Mouse gestures",
            Self::MouseShortcuts => "Mouse shortcuts",
            Self::Finder => "Mouse finder",
            Self::Overlay => "Action overlay",
            Self::MinButton => "Minimize button",
        }
    }

    fn icon(self) -> Symbol {
        match self {
            Self::Hotkeys => Symbol::Keyboard,
            Self::Mouse => Symbol::TouchPointer,
            Self::MouseShortcuts => Symbol::Switch,
            Self::Finder => Symbol::Find,
            Self::Overlay => Symbol::ViewAll,
            Self::MinButton => Symbol::BackToWindow,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EditorClose {
    /// Done: keep what was edited.
    Keep,
    /// Cancel: restore the snapshot taken on open.
    Revert,
}

enum Msg {
    SelectSection(Section),
    WindowResized(WindowSize),
    OverlaySectionSelected(OverlaySection),
    Save,
    StartupToggled(bool),
    WarningsDismissed,
    ReorderToggled(ListKind),
    /// Swap row `index` with its neighbour above (`up`) or below.
    Moved {
        list: ListKind,
        index: usize,
        up: bool,
    },
    Reload,

    // The inline editor and the key picker inside it.
    EditHotkey(usize),
    EditTile(usize),
    EditPalette(PaletteField),
    EditorClosed(EditorClose),
    KeyPicked(VIRTUAL_KEY),
    ModifierToggled(HOT_KEY_MODIFIERS),
    KeyCategorySelected(KeyCategory),
    KeySearchChanged(String),
    KeySearchChosen(String),
    IconPickerToggled,
    IconCategorySelected(IconCategory),
    IconSearchChanged(String),
    IconPicked(&'static str),

    HotkeyActionChanged(usize, Option<usize>),
    /// A choice of `finder::style_combo`.
    HotkeyStyleChanged(usize, Option<usize>),
    HotkeyTargetChanged(usize, Option<usize>),
    HotkeyDesktopChanged(usize, Option<f64>),
    HotkeyStealToggled(usize, bool),
    HotkeyDeleted(usize),
    HotkeyAdded,

    GestureToggled(GestureKind, bool),
    AllowMaximizedToggled(bool),
    GestureButtonChanged(GestureKind, Option<usize>),
    GestureModifierToggled(GestureKind, HOT_KEY_MODIFIERS),

    EditMouseShortcut(usize),
    MouseShortcutAdded,
    MouseShortcutDeleted(usize),
    MouseShortcutTriggerChanged(usize, MouseTrigger),
    MouseShortcutModifierToggled(usize, HOT_KEY_MODIFIERS),
    MouseShortcutActionChanged(usize, Option<usize>),
    MouseShortcutStyleChanged(usize, Option<usize>),
    MouseShortcutTargetChanged(usize, Option<usize>),
    MouseShortcutDesktopChanged(usize, Option<f64>),

    // The mouse finder: its look, styles and triggers.
    EditFinderBase,
    EditFinderStyle(usize),
    FinderColorToggled,
    /// Plays a look in the running y-snap, as it is now.
    FinderTest(LookTarget),
    FinderGuardToggled(bool),
    FinderExcludeDraft(String),
    FinderExcludeAdded,
    FinderExcludeRemoved(usize),
    FinderStyleAdded,
    FinderStyleDeleted(usize),
    FinderStyleDefault(usize),
    FinderStyleName(usize, String),
    FinderLook(LookTarget, LookEdit),
    FinderTapAdded(usize),
    FinderTapDeleted(usize, usize),
    FinderTap(usize, usize, TapEdit),
    FinderShakeAdded(usize),
    FinderShakeDeleted(usize, usize),
    FinderShake(usize, usize, ShakeEdit),

    OverlayColumnsChanged(Option<f64>),
    OverlayTileWidthChanged(Option<f64>),
    OverlayTileHeightChanged(Option<f64>),
    OverlayCornerRadiusChanged(Option<f64>),
    OverlayBorderWidthChanged(Option<f64>),
    OverlayAlphaChanged(Option<f64>),
    OverlayFocusBorderToggled(bool),
    OverlayEmojiHelperToggled(bool),
    OverlayPaletteColorChanged(Color),
    OverlayThemeChanged(Option<usize>),
    OverlayPaletteReset,
    OverlayGroupAdded,
    OverlayGroupDeleted(usize),
    OverlayGroupColumnsChanged(usize, Option<f64>),
    OverlayGroupTileWidthChanged(usize, Option<f64>),
    OverlayGroupTileHeightChanged(usize, Option<f64>),
    OverlayItemActionChanged(usize, Option<usize>),
    OverlayItemLabelChanged(usize, String),
    OverlayItemIconChanged(usize, String),
    OverlayItemGroupChanged(usize, Option<usize>),
    OverlayItemDesktopChanged(usize, Option<f64>),
    OverlayItemDeleted(usize),
    OverlayItemAdded,

    MinButtonDelayChanged(Option<f64>),
    MinButtonColumnsChanged(Option<f64>),
    MinButtonRightClickChanged(Option<usize>),
    EditQuickAction(usize),
    QuickActionActionChanged(usize, Option<usize>),
    QuickActionLabelChanged(usize, String),
    QuickActionIconChanged(usize, String),
    QuickActionDeleted(usize),
    QuickActionAdded,
}

/// Reads y-snap.xml. A missing file is not a failure here: it is an empty
/// [`Settings`], and whether that is the case comes back alongside it.
fn load() -> (Result<Settings, LoadError>, bool) {
    match Settings::load() {
        Err(LoadError::Missing(path)) => (Ok(Settings::empty(path)), true),
        loaded => (loaded, false),
    }
}

impl Component for ConfigApp {
    type Input = ();
    type Message = Msg;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        let (settings, missing) = load();
        Self {
            settings,
            missing,
            section: Section::Hotkeys,
            dirty: false,
            save_error: None,
            warnings_dismissed: false,
            applied: None,
            reordering: None,
            editing: None,
            key_picker: KeyPickerUi::default(),
            icon_picker: IconPickerUi::default(),
            overlay_section: OverlaySection::Layout,
            finder_exclude: String::new(),
            finder_color_open: false,
            _clipboard: y_core::shell::ClipboardFlusher::start(),
            window_width: shell::INITIAL_WINDOW.0,
        }
    }

    fn update(&mut self, message: Msg, _context: &ComponentContext<Self>) {
        match message {
            Msg::SelectSection(section) => self.section = section,
            Msg::OverlaySectionSelected(section) => self.overlay_section = section,
            Msg::WindowResized(size) => self.window_width = size.width,
            Msg::KeyCategorySelected(category) => self.key_picker.category = category,
            Msg::KeySearchChanged(text) => self.key_picker.search = text,
            Msg::IconCategorySelected(category) => self.icon_picker.category = category,
            Msg::IconSearchChanged(text) => self.icon_picker.search = text,
            Msg::WarningsDismissed => self.warnings_dismissed = true,
            // Takes effect at once and is not part of y-snap.xml, so it
            // neither dirties the settings nor waits for Save. The bar reads
            // the registry again on the redraw, so a failure leaves the
            // switch where it was.
            Msg::StartupToggled(on) => {
                if let Err(error) = y_core::startup::set_enabled(ipc::STARTUP_NAME, on) {
                    y_core::log::line(format_args!("start with Windows: {error}"));
                }
            }
            Msg::Reload => {
                self.editing = None;
                (self.settings, self.missing) = load();
                self.dirty = false;
                self.save_error = None;
                self.warnings_dismissed = false;
                self.applied = None;
                self.reordering = None;
            }
            message => self.edit(message),
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        context.window_title(ipc::CONFIG_TITLE);
        let (width, height) = shell::INITIAL_WINDOW;
        let (min_width, min_height) = shell::MIN_WINDOW;
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .client_size(width, height)
                .constraints(WindowConstraints {
                    min_width: Some(min_width),
                    min_height: Some(min_height),
                    ..Default::default()
                }),
        );
        context.on_window_size(context.callback(Msg::WindowResized));

        let layout = shell::layout(self.window_width);
        let settings = match &self.settings {
            Ok(settings) => settings,
            // Nothing to edit if the file can't be read — say why, plainly.
            Err(error) => {
                let screen = page(
                    "Couldn't load y-snap.xml",
                    &error.to_string(),
                    ypo_ui::layout::empty(),
                );
                return shell::window_frame(ipc::CONFIG_TITLE, shell::page_frame(screen, layout));
            }
        };

        let viewport = layout.content;
        let screen = match self.section {
            Section::Hotkeys => {
                let editing = match self.editing {
                    Some(Editing::Hotkey { index, .. }) => Some(index),
                    _ => None,
                };
                let reordering = self.reordering == Some(ListKind::Hotkeys);
                hotkeys::hotkeys_view(
                    &settings.hotkeys,
                    &settings.finder,
                    editing,
                    reordering,
                    &self.key_picker,
                    viewport,
                    context,
                )
            }
            Section::Mouse => mouse::mouse_view(&settings.mouse, viewport, context),
            Section::MouseShortcuts => {
                let editing = match self.editing {
                    Some(Editing::MouseShortcut { index, .. }) => Some(index),
                    _ => None,
                };
                mouse_shortcuts::mouse_shortcuts_view(settings, editing, viewport, context)
            }
            Section::Finder => {
                let open = match self.editing {
                    Some(Editing::FinderBase { .. }) => finder::Open::Base,
                    Some(Editing::FinderStyle { index, .. }) => finder::Open::Style(index),
                    _ => finder::Open::Nothing,
                };
                finder::finder_view(
                    &settings.finder,
                    open,
                    self.reordering == Some(ListKind::FinderStyles),
                    self.finder_color_open,
                    &self.finder_exclude,
                    viewport,
                    context,
                )
            }
            Section::Overlay => {
                let (tile, palette) = match self.editing {
                    Some(Editing::Tile { index, .. }) => (Some(index), None),
                    Some(Editing::Palette { field, .. }) => (None, Some(field)),
                    _ => (None, None),
                };
                overlay::overlay_view(
                    &settings.overlay,
                    overlay::OverlayState {
                        section: self.overlay_section,
                        editing_tile: tile,
                        editing_palette: palette,
                        reordering_groups: self.reordering == Some(ListKind::OverlayGroups),
                        reordering_tiles: self.reordering == Some(ListKind::OverlayTiles),
                    },
                    &self.key_picker,
                    &self.icon_picker,
                    viewport,
                    context,
                )
            }
            Section::MinButton => {
                let editing = match self.editing {
                    Some(Editing::QuickAction { index, .. }) => Some(index),
                    _ => None,
                };
                min_button::min_button_view(
                    &settings.min_button,
                    &settings.overlay,
                    editing,
                    self.reordering == Some(ListKind::PopupTiles),
                    &self.icon_picker,
                    viewport,
                    context,
                )
            }
        };
        // Above every screen, not just one: what was skipped can be in any
        // section, and Save drops it whichever screen it's pressed from.
        let banner = (!settings.warnings.is_empty() && !self.warnings_dismissed).then(|| {
            warnings_banner(
                &settings.warnings,
                context.callback(|()| Msg::WarningsDismissed),
            )
        });
        let screen: View = Stack::vertical(space::L)
            .maybe("warnings", banner)
            .child("screen", screen)
            .into();

        let current = self.section;
        let items = Section::ALL.map(|section| {
            let view: View = NavigationViewItem::new()
                .tag(section.tag())
                .is_selected(section == current)
                .icon(section.icon())
                .content(section.title())
                .into();
            (section.tag(), view)
        });

        let mut footer_view: Option<View> = None;
        let menu_items = items;
        let content = shell::page_frame(screen, layout);
        // The file path only fits a labelled pane; on the icon rail it's in
        // the status tooltip instead.
        if layout.pane_expanded {
            let footer = Stack::vertical(space::XXS)
                .child("caption", text::caption("Loaded from"))
                .child(
                    "path",
                    text::caption(settings.path.display().to_string()).opacity(emphasis::SUBTLE),
                );
            footer_view = Some(
                Border::new()
                    .padding(Thickness::uniform(space::M))
                    .content(footer)
                    .into(),
            );
        }

        let mut nav = shell::pane_mode(NavigationView::new(), layout)
            .on_selected_tag_changed(context.callback(move |tag: Option<std::rc::Rc<str>>| {
                Msg::SelectSection(
                    tag.as_deref()
                        .and_then(Section::from_tag)
                        .unwrap_or(current),
                )
            }))
            .grid_row(0)
            .keyed_menu_items(ypo_ui::layout::keyed_views(menu_items))
            .content(content);
        if let Some(footer) = footer_view {
            nav = nav.pane_footer(footer);
        }

        let dropped = settings.warnings.len();
        let (status, healthy) = match &self.save_error {
            Some(error) => (format!("Save failed: {error}"), false),
            None if self.dirty && dropped > 0 => (
                format!(
                    "Unsaved changes — saving drops what couldn't be read ({dropped} problem{})",
                    if dropped == 1 { "" } else { "s" }
                ),
                false,
            ),
            None if self.dirty => ("Unsaved changes".to_owned(), true),
            None => match self.applied {
                Some(true) => (
                    "Saved and applied — y-snap is reloading it".to_owned(),
                    true,
                ),
                Some(false) => (
                    "Saved — y-snap isn't running; it'll use these settings when it starts"
                        .to_owned(),
                    true,
                ),
                None if self.missing => ("No y-snap.xml yet — Save creates it".to_owned(), true),
                None => (summary(settings), true),
            },
        };
        let detail = format!("{status}\n{}", settings.path.display());
        let bar = shell::action_bar(
            shell::BarStatus {
                text: &status,
                detail: &detail,
                healthy,
                dirty: self.dirty,
                save_tooltip: "Rewrites y-snap.xml from these settings. Comments and hand formatting in the file \
                               aren't kept.",
                extra: None,
                tools: Some(shell::startup_toggle(
                    y_core::startup::is_enabled(ipc::STARTUP_NAME),
                    context.callback(Msg::StartupToggled),
                )),
            },
            context.callback(|()| Msg::Reload),
            context.callback(|()| Msg::Save),
        );

        // Nav takes the height the bar doesn't (`Star` over `Auto`).
        let app: View = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .keyed_children(ypo_ui::layout::keyed_views([
                ("nav", View::from(nav)),
                ("bar", bar),
            ]))
            .into();
        shell::window_frame(ipc::CONFIG_TITLE, app)
    }
}

/// The load-warnings banner in y-snap's words: what was skipped isn't in
/// `Settings`, so a save leaves it out of the file.
fn warnings_banner(warnings: &[String], on_close: Callback<()>) -> View {
    let count = warnings.len();
    shell::warnings_banner(
        format!(
            "{count} part{} of y-snap.xml couldn't be read",
            if count == 1 { "" } else { "s" }
        ),
        "They were skipped, and saving will leave them out of the file — fix them in the file first if you need \
         them, then Reload.",
        warnings,
        on_close,
    )
}

/// "5 hotkeys · 16 overlay tiles" — the status line when nothing's pending.
fn summary(settings: &Settings) -> String {
    format!(
        "Saved — {} hotkeys · {} overlay tiles",
        settings.hotkeys.len(),
        settings.overlay.items.len()
    )
}

impl ConfigApp {
    /// Settles every message [`Component::update`] doesn't: all of them
    /// edit the loaded `Settings` (or the editor over it). Does nothing if
    /// the file failed to load.
    fn edit(&mut self, message: Msg) {
        let Ok(settings) = &mut self.settings else {
            return;
        };

        match message {
            Msg::SelectSection(_)
            | Msg::OverlaySectionSelected(_)
            | Msg::WindowResized(_)
            | Msg::KeyCategorySelected(_)
            | Msg::KeySearchChanged(_)
            | Msg::IconCategorySelected(_)
            | Msg::IconSearchChanged(_)
            | Msg::WarningsDismissed
            | Msg::StartupToggled(_)
            | Msg::Reload => unreachable!("settled by Component::update"),

            Msg::EditHotkey(index) => {
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::Hotkey { index: open, .. }) if open == index);
                self.editing = None;
                if reopen {
                    let original = settings.hotkeys[index].hotkey;
                    self.key_picker = KeyPickerUi::opening_on(Some(original.key));
                    self.editing = Some(Editing::Hotkey { index, original });
                }
            }
            Msg::EditTile(index) => {
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::Tile { index: open, .. }) if open == index);
                self.editing = None;
                if reopen {
                    let original = settings.overlay.items[index].clone();
                    self.key_picker = KeyPickerUi::opening_on(original.key);
                    self.icon_picker = IconPickerUi::default();
                    self.editing = Some(Editing::Tile { index, original });
                }
            }
            Msg::EditPalette(field) => {
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::Palette { field: open, .. }) if open == field);
                self.editing = None;
                if reopen {
                    let original = field.get(&settings.overlay.palette);
                    self.editing = Some(Editing::Palette { field, original });
                }
            }
            Msg::EditorClosed(close) => {
                // Done is disabled while the shortcut being edited has a
                // problem; a stale click must not close it anyway.
                if close == EditorClose::Keep
                    && let Some(Editing::MouseShortcut { index, .. }) = self.editing
                    && mouse_shortcuts::problem_at(settings, index).is_some()
                {
                    return;
                }
                // Same for a style with no name, or one another already has.
                if close == EditorClose::Keep
                    && let Some(Editing::FinderStyle { index, .. }) = self.editing
                    && finder::style_problem(&settings.finder, index).is_some()
                {
                    return;
                }
                if let (Some(editing), EditorClose::Revert) = (self.editing.take(), close) {
                    match editing {
                        Editing::MouseShortcut { index, original } => {
                            settings.mouse_shortcuts[index] = original
                        }
                        Editing::Hotkey { index, original } => {
                            settings.hotkeys[index].hotkey = original
                        }
                        Editing::Tile { index, original } => {
                            settings.overlay.items[index] = original
                        }
                        Editing::QuickAction { index, original } => {
                            settings.min_button.items[index] = original
                        }
                        Editing::Palette { field, original } => {
                            *field.get_mut(&mut settings.overlay.palette) = original
                        }
                        Editing::FinderBase { original } => settings.finder.look = original,
                        Editing::FinderStyle { index, original } => {
                            settings.finder.styles[index] = original
                        }
                    }
                }
            }
            Msg::KeyPicked(key) => match self.editing {
                Some(Editing::Hotkey { index, .. }) => {
                    settings.hotkeys[index].hotkey = settings.hotkeys[index].hotkey.with_key(key);
                    self.dirty = true;
                }
                Some(Editing::Tile { index, .. }) => {
                    settings.overlay.items[index].key = Some(key);
                    self.dirty = true;
                }
                _ => {}
            },
            Msg::KeySearchChosen(suggestion) => {
                if let Some(key) = keys::from_suggestion(&suggestion) {
                    self.key_picker = KeyPickerUi::opening_on(Some(key));
                    self.edit(Msg::KeyPicked(key));
                }
            }
            Msg::ModifierToggled(modifier) => {
                if let Some(Editing::Hotkey { index, .. }) = self.editing {
                    settings.hotkeys[index].hotkey =
                        settings.hotkeys[index].hotkey.toggled(modifier);
                    self.dirty = true;
                }
            }

            Msg::HotkeyActionChanged(index, Some(choice)) => {
                let binding = &mut settings.hotkeys[index];
                binding.action = hotkeys::ACTIONS[choice];
                // Only `find-mouse` has a style; y-snap warns about one
                // anywhere else.
                if binding.action != Action::FindMouse {
                    binding.style = None;
                }
                self.dirty = true;
            }
            Msg::HotkeyStyleChanged(index, Some(choice)) => {
                let style = finder::style_from_choice(choice);
                if settings.hotkeys[index].style != style {
                    settings.hotkeys[index].style = style;
                    self.dirty = true;
                }
            }
            Msg::HotkeyTargetChanged(index, Some(choice)) => {
                settings.hotkeys[index].target = hotkeys::TARGETS[choice];
                self.dirty = true;
            }
            Msg::HotkeyDesktopChanged(index, Some(desktop)) => {
                settings.hotkeys[index].desktop = desktop.max(1.0) as u32;
                self.dirty = true;
            }
            Msg::HotkeyStealToggled(index, steal) => {
                settings.hotkeys[index].steal = steal;
                self.dirty = true;
            }
            Msg::HotkeyDeleted(index) => {
                self.editing = None;
                settings.hotkeys.remove(index);
                self.dirty = true;
            }
            Msg::HotkeyAdded => {
                self.reordering = None;
                // A harmless, unlikely-to-collide starting point, opened
                // straight into the key picker — picking the real combo is
                // the first thing anyone adding a hotkey does.
                let hotkey = Hotkey::parse("Ctrl+Alt+F13").expect("valid placeholder combo");
                settings.hotkeys.push(Binding {
                    hotkey,
                    action: Action::Minimize,
                    target: Target::Focused,
                    desktop: 0,
                    style: None,
                    steal: false,
                });
                self.dirty = true;
                self.editing = None;
                let index = settings.hotkeys.len() - 1;
                self.edit(Msg::EditHotkey(index));
            }

            Msg::GestureToggled(kind, on) => {
                *kind.get_mut(&mut settings.mouse) = on.then_some(Gesture {
                    button: MouseButton::Left,
                    modifiers: HOT_KEY_MODIFIERS(0),
                });
                self.dirty = true;
            }
            Msg::AllowMaximizedToggled(allow) => {
                settings.mouse.allow_maximized = allow;
                self.dirty = true;
            }
            Msg::GestureButtonChanged(kind, Some(choice)) => {
                if let Some(gesture) = kind.get_mut(&mut settings.mouse) {
                    gesture.button = mouse::BUTTONS[choice];
                    self.dirty = true;
                }
            }
            Msg::GestureModifierToggled(kind, modifier) => {
                if let Some(gesture) = kind.get_mut(&mut settings.mouse) {
                    gesture.modifiers.0 ^= modifier.0;
                    self.dirty = true;
                }
            }

            Msg::EditMouseShortcut(index) => {
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::MouseShortcut { index: open, .. }) if open == index);
                self.editing = None;
                if reopen {
                    let original = settings.mouse_shortcuts[index];
                    self.editing = Some(Editing::MouseShortcut { index, original });
                }
            }
            Msg::MouseShortcutAdded => {
                self.reordering = None;
                // `Win`+middle if free, else the next free combination;
                // opened straight into its editor, as a new hotkey is.
                if let Some(shortcut) =
                    mouse_shortcuts::first_free(&settings.mouse_shortcuts, &settings.mouse)
                {
                    settings.mouse_shortcuts.push(shortcut);
                    self.dirty = true;
                    self.editing = None;
                    let index = settings.mouse_shortcuts.len() - 1;
                    self.edit(Msg::EditMouseShortcut(index));
                }
            }
            Msg::MouseShortcutDeleted(index) => {
                self.editing = None;
                settings.mouse_shortcuts.remove(index);
                self.dirty = true;
            }
            Msg::MouseShortcutTriggerChanged(index, trigger) => {
                let shortcut = &mut settings.mouse_shortcuts[index];
                if shortcut.trigger != trigger {
                    shortcut.trigger = trigger;
                    self.dirty = true;
                }
            }
            Msg::MouseShortcutModifierToggled(index, modifier) => {
                settings.mouse_shortcuts[index].modifiers.0 ^= modifier.0;
                self.dirty = true;
            }
            Msg::MouseShortcutActionChanged(index, Some(choice)) => {
                let action = hotkeys::ACTIONS[choice];
                let shortcut = &mut settings.mouse_shortcuts[index];
                if shortcut.action != action {
                    shortcut.action = action;
                    if action != Action::FindMouse {
                        shortcut.style = None;
                    }
                    self.dirty = true;
                }
            }
            Msg::MouseShortcutStyleChanged(index, Some(choice)) => {
                let style = finder::style_from_choice(choice);
                if settings.mouse_shortcuts[index].style != style {
                    settings.mouse_shortcuts[index].style = style;
                    self.dirty = true;
                }
            }
            Msg::MouseShortcutTargetChanged(index, Some(choice)) => {
                let target = hotkeys::TARGETS[choice];
                let shortcut = &mut settings.mouse_shortcuts[index];
                if shortcut.target != target {
                    shortcut.target = target;
                    self.dirty = true;
                }
            }
            Msg::MouseShortcutDesktopChanged(index, Some(desktop)) => {
                let desktop = desktop.max(1.0) as u32;
                let shortcut = &mut settings.mouse_shortcuts[index];
                if shortcut.desktop != desktop {
                    shortcut.desktop = desktop;
                    self.dirty = true;
                }
            }

            Msg::FinderColorToggled => self.finder_color_open = !self.finder_color_open,
            Msg::FinderTest(target) => {
                let look = match target {
                    LookTarget::Base => settings.finder.look,
                    LookTarget::Style(index) => settings.finder.styles[index].look,
                };
                ipc::request_finder_test(&look);
            }
            Msg::EditFinderBase => {
                self.finder_color_open = false;
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::FinderBase { .. }));
                self.editing = None;
                if reopen {
                    let original = settings.finder.look;
                    self.editing = Some(Editing::FinderBase { original });
                }
            }
            Msg::EditFinderStyle(index) => {
                self.finder_color_open = false;
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::FinderStyle { index: open, .. }) if open == index);
                self.editing = None;
                if reopen {
                    let original = settings.finder.styles[index].clone();
                    self.editing = Some(Editing::FinderStyle { index, original });
                }
            }
            Msg::FinderGuardToggled(on) => {
                if settings.finder.guard != on {
                    settings.finder.guard = on;
                    self.dirty = true;
                }
            }
            Msg::FinderExcludeDraft(text) => self.finder_exclude = text,
            Msg::FinderExcludeAdded => {
                if finder::add_exclude(&mut settings.finder, &self.finder_exclude) {
                    self.finder_exclude.clear();
                    self.dirty = true;
                }
            }
            Msg::FinderExcludeRemoved(index) => {
                if index < settings.finder.exclude.len() {
                    settings.finder.exclude.remove(index);
                    self.dirty = true;
                }
            }
            Msg::FinderStyleAdded => {
                let index = finder::add_style(&mut settings.finder);
                self.dirty = true;
                self.editing = None;
                self.edit(Msg::EditFinderStyle(index));
            }
            Msg::FinderStyleDeleted(index) => {
                self.editing = None;
                finder::delete_style(settings, index);
                self.dirty = true;
            }
            Msg::FinderStyleDefault(index) => {
                if settings.finder.default_style != index {
                    settings.finder.default_style = index;
                    self.dirty = true;
                }
            }
            Msg::FinderStyleName(index, name) => {
                let style = &mut settings.finder.styles[index];
                if style.name != name {
                    style.name = name;
                    self.dirty = true;
                }
            }
            Msg::FinderLook(target, edit) => {
                let look = match target {
                    LookTarget::Base => &mut settings.finder.look,
                    LookTarget::Style(index) => &mut settings.finder.styles[index].look,
                };
                if finder::apply_look(look, edit) {
                    self.dirty = true;
                }
            }
            Msg::FinderTapAdded(index) => {
                settings.finder.styles[index]
                    .taps
                    .push(Tap::new(TapKey::Ctrl));
                self.dirty = true;
            }
            Msg::FinderTapDeleted(index, tap) => {
                let taps = &mut settings.finder.styles[index].taps;
                if tap < taps.len() {
                    taps.remove(tap);
                    self.dirty = true;
                }
            }
            Msg::FinderTap(index, tap, edit) => {
                if let Some(tap) = settings.finder.styles[index].taps.get_mut(tap)
                    && finder::apply_tap(tap, edit)
                {
                    self.dirty = true;
                }
            }
            Msg::FinderShakeAdded(index) => {
                let shake = Shake::new(HOT_KEY_MODIFIERS(0));
                settings.finder.styles[index].shakes.push(shake);
                self.dirty = true;
            }
            Msg::FinderShakeDeleted(index, shake) => {
                let shakes = &mut settings.finder.styles[index].shakes;
                if shake < shakes.len() {
                    shakes.remove(shake);
                    self.dirty = true;
                }
            }
            Msg::FinderShake(index, shake, edit) => {
                if let Some(shake) = settings.finder.styles[index].shakes.get_mut(shake)
                    && finder::apply_shake(shake, edit)
                {
                    self.dirty = true;
                }
            }

            // An empty `NumberBox` reports `None` while being cleared to
            // type a fresh value — "leave it", not "zero it".
            Msg::OverlayColumnsChanged(Some(columns)) => {
                settings.overlay.columns = columns.max(1.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayTileWidthChanged(Some(width)) => {
                settings.overlay.tile.0 = width.max(1.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayTileHeightChanged(Some(height)) => {
                settings.overlay.tile.1 = height.max(1.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayCornerRadiusChanged(Some(radius)) => {
                settings.overlay.corner_radius = radius.max(0.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayBorderWidthChanged(Some(width)) => {
                settings.overlay.border_width = width.max(0.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayAlphaChanged(Some(alpha)) => {
                settings.overlay.alpha = alpha.clamp(0.0, 255.0) as u8;
                self.dirty = true;
            }
            Msg::OverlayFocusBorderToggled(on) => {
                settings.overlay.focus_border = on;
                self.dirty = true;
            }
            Msg::OverlayEmojiHelperToggled(on) => {
                settings.overlay.emoji_helper = on;
                self.dirty = true;
            }
            Msg::OverlayThemeChanged(Some(choice)) => {
                let theme = Theme::ALL[choice];
                // Also fires on first render; only an actual switch resets
                // the colours.
                if theme != settings.overlay.theme {
                    // A colour editor's snapshot would restore a colour of
                    // the old theme — close it rather than let Cancel do that.
                    if matches!(self.editing, Some(Editing::Palette { .. })) {
                        self.editing = None;
                    }
                    let overlay = &mut settings.overlay;
                    overlay.theme = theme;
                    overlay.theme_palette = theme.palette();
                    overlay.palette = overlay.theme_palette;
                    self.dirty = true;
                }
            }
            Msg::OverlayPaletteReset => {
                if matches!(self.editing, Some(Editing::Palette { .. })) {
                    self.editing = None;
                }
                settings.overlay.palette = settings.overlay.theme_palette;
                self.dirty = true;
            }
            Msg::OverlayPaletteColorChanged(color) => {
                if let Some(Editing::Palette { field, .. }) = self.editing {
                    *field.get_mut(&mut settings.overlay.palette) =
                        overlay::palette::from_ui_color(color);
                    self.dirty = true;
                }
            }
            Msg::OverlayGroupAdded => {
                self.reordering = None;
                settings.overlay.groups.push(Group {
                    id: overlay::groups::next_group_id(&settings.overlay.groups),
                    columns: None,
                    tile_width: None,
                    tile_height: None,
                });
                self.dirty = true;
            }
            Msg::OverlayGroupDeleted(index) => {
                // Tiles in the deleted group fall back into the main grid
                // rather than pointing at a group that no longer exists.
                self.editing = None;
                let id = settings.overlay.groups.remove(index).id;
                for item in &mut settings.overlay.items {
                    if item.group.as_deref() == Some(id.as_str()) {
                        item.group = None;
                    }
                }
                self.dirty = true;
            }
            // `None` is meaningful here: it clears the override, so the
            // group falls back to the overlay's own value.
            Msg::OverlayGroupColumnsChanged(index, columns) => {
                settings.overlay.groups[index].columns = columns.map(|value| value.max(1.0) as u32);
                self.dirty = true;
            }
            Msg::OverlayGroupTileWidthChanged(index, width) => {
                settings.overlay.groups[index].tile_width =
                    width.map(|value| value.max(1.0) as u32);
                self.dirty = true;
            }
            Msg::OverlayGroupTileHeightChanged(index, height) => {
                settings.overlay.groups[index].tile_height =
                    height.map(|value| value.max(1.0) as u32);
                self.dirty = true;
            }
            Msg::OverlayItemActionChanged(index, Some(choice)) => {
                let action = overlay::OVERLAY_ACTIONS[choice];
                let item = &mut settings.overlay.items[index];
                item.icon = icons::after_action_change(item.icon.as_deref(), item.action, action);
                item.action = action;
                // `desktop-list` expands into per-desktop tiles that carry
                // their own keys; a key on the placeholder would be dead data.
                if action.is_desktop_list() {
                    item.key = None;
                }
                self.dirty = true;
            }
            Msg::OverlayItemLabelChanged(index, text) => {
                settings.overlay.items[index].label = (!text.trim().is_empty()).then_some(text);
                self.dirty = true;
            }
            Msg::OverlayItemIconChanged(index, text) => {
                settings.overlay.items[index].icon = (!text.trim().is_empty()).then_some(text);
                self.dirty = true;
            }
            Msg::OverlayItemGroupChanged(index, Some(choice)) => {
                // Choice 0 is always "(none)" — see `overlay::tiles`.
                settings.overlay.items[index].group = choice
                    .checked_sub(1)
                    .map(|group| settings.overlay.groups[group].id.clone());
                self.dirty = true;
            }
            Msg::OverlayItemDesktopChanged(index, Some(desktop)) => {
                settings.overlay.items[index].desktop = desktop.max(1.0) as u32;
                self.dirty = true;
            }
            Msg::OverlayItemDeleted(index) => {
                self.editing = None;
                settings.overlay.items.remove(index);
                self.dirty = true;
            }
            Msg::OverlayItemAdded => {
                self.reordering = None;
                settings.overlay.items.push(Item {
                    key: None,
                    action: Action::Minimize,
                    label: Some("New tile".to_owned()),
                    label_on: None,
                    icon: Some(icons::default_for(Action::Minimize).to_owned()),
                    group: None,
                    desktop: 0,
                });
                self.dirty = true;
                self.editing = None;
                let index = settings.overlay.items.len() - 1;
                self.edit(Msg::EditTile(index));
            }

            Msg::IconPickerToggled => {
                if self.icon_picker.open {
                    self.icon_picker.open = false;
                } else {
                    let current = match self.editing {
                        Some(Editing::Tile { index, .. }) => {
                            settings.overlay.items[index].icon.as_deref()
                        }
                        Some(Editing::QuickAction { index, .. }) => {
                            settings.min_button.items[index].icon.as_deref()
                        }
                        _ => None,
                    };
                    self.icon_picker = IconPickerUi::opening_on(current);
                }
            }
            Msg::IconPicked(icon) => {
                let target = match self.editing {
                    Some(Editing::Tile { index, .. }) => {
                        Some(&mut settings.overlay.items[index].icon)
                    }
                    Some(Editing::QuickAction { index, .. }) => {
                        Some(&mut settings.min_button.items[index].icon)
                    }
                    _ => None,
                };
                if let Some(target) = target {
                    *target = Some(icon.to_owned());
                    self.dirty = true;
                }
                self.icon_picker = IconPickerUi::default();
            }

            // WinUI's `Slider`/`NumberBox` report a value on first render,
            // not only on user input — an unchanged value isn't an edit.
            Msg::MinButtonDelayChanged(Some(delay)) => {
                let delay = delay.max(0.0).round() as u32;
                if delay != settings.min_button.hover_delay_ms {
                    settings.min_button.hover_delay_ms = delay;
                    self.dirty = true;
                }
            }
            Msg::MinButtonColumnsChanged(Some(columns)) => {
                let columns = columns.max(0.0).round() as u32;
                if columns != settings.min_button.columns {
                    settings.min_button.columns = columns;
                    self.dirty = true;
                }
            }
            Msg::MinButtonRightClickChanged(Some(choice)) => {
                // Choice 0 is "(off)" — see `min_button::settings`.
                let action = choice
                    .checked_sub(1)
                    .map(|index| min_button::actions()[index]);
                if action != settings.min_button.right_click_action {
                    settings.min_button.right_click_action = action;
                    self.dirty = true;
                }
            }
            Msg::EditQuickAction(index) => {
                self.reordering = None;
                let reopen = !matches!(self.editing, Some(Editing::QuickAction { index: open, .. }) if open == index);
                self.editing = None;
                if reopen {
                    let original = settings.min_button.items[index].clone();
                    self.icon_picker = IconPickerUi::default();
                    self.editing = Some(Editing::QuickAction { index, original });
                }
            }
            Msg::QuickActionActionChanged(index, Some(choice)) => {
                let action = min_button::actions()[choice];
                let item = &mut settings.min_button.items[index];
                item.icon = icons::after_action_change(item.icon.as_deref(), item.action, action);
                item.action = action;
                self.dirty = true;
            }
            Msg::QuickActionLabelChanged(index, text) => {
                settings.min_button.items[index].label = (!text.trim().is_empty()).then_some(text);
                self.dirty = true;
            }
            Msg::QuickActionIconChanged(index, text) => {
                settings.min_button.items[index].icon = (!text.trim().is_empty()).then_some(text);
                self.dirty = true;
            }
            Msg::QuickActionDeleted(index) => {
                self.editing = None;
                settings.min_button.items.remove(index);
                self.dirty = true;
            }
            Msg::QuickActionAdded => {
                self.reordering = None;
                settings.min_button.items.push(QuickAction {
                    action: Action::Minimize,
                    label: Some("New tile".to_owned()),
                    icon: Some(icons::default_for(Action::Minimize).to_owned()),
                });
                self.dirty = true;
                self.editing = None;
                let index = settings.min_button.items.len() - 1;
                self.edit(Msg::EditQuickAction(index));
            }

            Msg::ReorderToggled(list) => {
                // An editor's index would go stale as rows move; reordering
                // and editing are separate modes.
                self.editing = None;
                self.reordering = if self.reordering == Some(list) {
                    None
                } else {
                    Some(list)
                };
            }
            Msg::Moved { list, index, up } => {
                let swapped = match list {
                    ListKind::Hotkeys => swap_neighbour(&mut settings.hotkeys, index, up),
                    ListKind::OverlayGroups => {
                        swap_neighbour(&mut settings.overlay.groups, index, up)
                    }
                    ListKind::OverlayTiles => {
                        swap_neighbour(&mut settings.overlay.items, index, up)
                    }
                    ListKind::PopupTiles => {
                        swap_neighbour(&mut settings.min_button.items, index, up)
                    }
                    // Keeps the default style and the bindings' `style`
                    // pointing at the same style.
                    ListKind::FinderStyles => finder::move_style(settings, index, up),
                };
                if swapped {
                    self.dirty = true;
                }
            }

            Msg::Save
                if matches!(self.editing, Some(Editing::MouseShortcut { index, .. })
                    if mouse_shortcuts::problem_at(settings, index).is_some()) =>
            {
                self.save_error = Some(
                    "the open mouse shortcut has a problem — fix or cancel it first".to_owned(),
                );
            }
            Msg::Save
                if matches!(self.editing, Some(Editing::FinderStyle { index, .. })
                    if finder::style_problem(&settings.finder, index).is_some()) =>
            {
                self.save_error =
                    Some("the open finder style has a problem — fix or cancel it first".to_owned());
            }
            Msg::Save => match settings.save() {
                Ok(()) => {
                    self.dirty = false;
                    self.missing = false;
                    self.save_error = None;
                    // What they described is no longer in the file.
                    settings.warnings.clear();
                    // No file watching in y-snap: tell it, so the change
                    // applies now rather than at the next tray "Reload".
                    self.applied = Some(ipc::request_reload());
                }
                Err(error) => self.save_error = Some(error.to_string()),
            },

            // A control reporting "nothing selected"/"empty" leaves the
            // value as it was.
            Msg::HotkeyActionChanged(_, None)
            | Msg::HotkeyStyleChanged(_, None)
            | Msg::MouseShortcutStyleChanged(_, None)
            | Msg::HotkeyTargetChanged(_, None)
            | Msg::HotkeyDesktopChanged(_, None)
            | Msg::GestureButtonChanged(_, None)
            | Msg::MouseShortcutActionChanged(_, None)
            | Msg::MouseShortcutTargetChanged(_, None)
            | Msg::MouseShortcutDesktopChanged(_, None)
            | Msg::OverlayColumnsChanged(None)
            | Msg::OverlayTileWidthChanged(None)
            | Msg::OverlayTileHeightChanged(None)
            | Msg::OverlayCornerRadiusChanged(None)
            | Msg::OverlayBorderWidthChanged(None)
            | Msg::OverlayAlphaChanged(None)
            | Msg::OverlayItemActionChanged(_, None)
            | Msg::OverlayItemGroupChanged(_, None)
            | Msg::OverlayItemDesktopChanged(_, None)
            | Msg::MinButtonDelayChanged(None)
            | Msg::MinButtonColumnsChanged(None)
            | Msg::MinButtonRightClickChanged(None)
            | Msg::QuickActionActionChanged(_, None)
            | Msg::OverlayThemeChanged(None) => {}
        }
    }
}

/// Swaps `items[index]` with the item above (`up`) or below it. `false`,
/// and nothing changes, when there's no neighbour that way — a stale click
/// on a button that should already have been disabled.
fn swap_neighbour<T>(items: &mut [T], index: usize, up: bool) -> bool {
    let other = if up {
        index.checked_sub(1)
    } else {
        index.checked_add(1)
    };
    match other {
        Some(other) if index < items.len() && other < items.len() => {
            items.swap(index, other);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::swap_neighbour;

    #[test]
    fn swap_neighbour_moves_one_step_and_refuses_the_ends() {
        let mut items = vec!['a', 'b', 'c'];
        assert!(swap_neighbour(&mut items, 1, true));
        assert_eq!(items, ['b', 'a', 'c']);
        assert!(swap_neighbour(&mut items, 1, false));
        assert_eq!(items, ['b', 'c', 'a']);
        assert!(!swap_neighbour(&mut items, 0, true));
        assert!(!swap_neighbour(&mut items, 2, false));
        assert!(!swap_neighbour(&mut items, 7, true));
        assert_eq!(items, ['b', 'c', 'a']);
    }
}
