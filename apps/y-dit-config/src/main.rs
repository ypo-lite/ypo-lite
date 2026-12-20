//! y-dit Config: a WinUI 3 settings app for `y-dit.xml` and y-dit's themes,
//! built on `windows-reactor` and the `ui-kit` toolkit (**read `crates/ui-kit/
//! docs/ui-toolkit.md` before adding or changing a screen**). How it is built,
//! and why, is `docs/design/architecture.md`.
//!
//! Module map:
//! - [`document`]: reading `y-dit.xml`, and what is wrong with it.
//! - [`screens`]: the navigation entries.
//! - [`simple`]: the General, Markdown, Clipboard and Tabs screens.
//! - [`editor_view`], [`languages`]: the Editor and Languages screens.
//! - [`widgets`]: the toolkit's controls bound to edits.
//! - [`preview`]: the sample drawn by y-dit's own painter.
//! - [`colours`], [`colours_view`]: the Colours screen.
//! - [`themes`], [`themes_view`]: the theme files and the Themes screen.
//! - [`icons`], [`icons_view`]: the tab icons, on Tabs.
//! - [`keys_view`]: what the Keys screen shows.
//! - [`edit`]: what the screens change, as data and one function, tested
//!   without a window.
//! - [`problems`]: what is marked as wrong, as it is edited.
//! - `ypo_ui::remembered`: the screen that was open, in `y-dit-config.ini` next to the
//!   XML, never in it.
//!
//! State lives in [`ConfigApp`]; every screen is a function of that state and
//! a `Viewport`, and every [`Msg`] is settled in [`ConfigApp::update`]. The
//! settings themselves are read and written by y-dit's library.

#![windows_subsystem = "windows"]

mod colours;
mod colours_view;
mod disk;
mod document;
mod edit;
mod editor_view;
mod icons;
mod icons_view;
mod keys_view;
mod languages;
mod preview;
mod problems;
mod screens;
mod simple;
#[cfg(test)]
mod tests;
mod themes;
mod themes_view;
mod widgets;

use ui::{remembered, shell};
use ypo_ui as ui;

use std::path::{Path, PathBuf};

use windows_reactor::*;
use y_core::keys::KeyEdit;
use y_core::paint::Rgba;
use y_core::single_instance;
use y_editor::commands::Command;
use y_editor::config::theme::{NAMES, painted};
use y_editor::config::{self, Settings, SettingsFile};
use y_editor::identity::names;
use y_editor::startup::ipc;

use screens::Screen;
use ui::keys_screen::{self, KeysMsg, KeysUi};
use ui::prelude::*;

/// Keeps the screen open, next to `y-dit.xml`.
const PREFS: &str = "y-dit-config.ini";

fn main() {
    // One editor at a time: two windows over one file would overwrite each
    // other's saves. A second launch (`Ctrl+,` again) brings the open one
    // forward instead. Held until the process exits.
    // Whose settings are edited: before anything reads or writes them.
    names::set(&y_dit::names::NAMES);
    let _instance = match single_instance::SingleInstance::acquire(names::get().config_instance) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            single_instance::bring_to_front(names::get().config_title);
            return;
        }
        // Couldn't even create the mutex: open anyway. Losing the one-window
        // guarantee beats not opening at all.
        Err(_) => None,
    };
    App::run_component::<ConfigApp>(()).unwrap();
}

struct ConfigApp {
    file: Result<SettingsFile, String>,
    /// What y-dit would report about the file and its themes.
    warnings: Vec<String>,
    path: PathBuf,
    /// The file didn't exist when it was loaded.
    missing: bool,
    screen: Screen,
    /// Whether anything has changed since the last load or save.
    dirty: bool,
    /// The files as they were last read or written.
    seen: u64,
    /// Save found them changed by something else: the bar asks first.
    confirming_overwrite: bool,
    save_error: Option<String>,
    /// Whether the user closed the load-warnings banner. Reset by Reload.
    warnings_dismissed: bool,
    /// After the last successful save: whether y-dit was asked to reload it
    /// (`Some(true)`), or no window of it was open (`Some(false)`).
    applied: Option<bool>,
    /// Reload was pressed with unsaved changes: the bar asks first.
    confirming_reload: bool,
    /// The language whose editor is open.
    editing: Option<languages::Editing>,
    /// The file before the last removal.
    undo: Option<Undo>,
    /// The installed monospaced fonts.
    faces: Vec<String>,
    preview: preview::Preview,
    /// Which colours the Colours screen changes.
    scope: colours::Scope,
    /// The themes, with what Save will write of them.
    themes: themes::Themes,
    themes_ui: themes_view::ThemesUi,
    /// What is typed in the open tab icon's editor, which may not be a rule's
    /// text yet.
    draft: String,
    /// What the Keys screen lists, and its dialog.
    keys_ui: KeysUi<Command>,
    /// Renders what is copied while the window is alive: see
    /// `y_core::shell::ClipboardFlusher`. Held only for its `Drop`.
    _clipboard: Option<y_core::shell::ClipboardFlusher>,
    /// The window's client width in DIPs, from `on_window_size`.
    window_width: f64,
}

/// The folder of the file at `path`, where its themes are.
fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// The state before the last destructive edit, and what to call it.
struct Undo {
    label: &'static str,
    file: SettingsFile,
    themes: themes::Themes,
}

enum Msg {
    Navigated(Option<String>),
    WindowResized(WindowSize),
    WarningsDismissed,
    Save,
    Reload,
    ReloadConfirmed,
    ReloadCancelled,
    SaveConfirmed,
    SaveCancelled,
    OpenConfigFolder,
    EditConfigXml,
    /// A screen changed a value.
    Edit(edit::Edit),
    AddLanguage,
    OpenEditor(usize),
    CloseEditor {
        keep: bool,
    },
    Undo,
    PreviewDark(bool),
    Scope(colours::Scope),
    /// What the colour picker says.
    Picked(Rgba),
    AddIcon,
    Draft(String),
    Keys(KeysMsg<Command>),
    Themes(themes_view::ThemesMsg),
    PreviewMarkdown(bool),
    /// A control reported "nothing chosen": not an edit.
    Ignored,
}

impl ConfigApp {
    /// Over the file at `path`, with no window yet.
    fn new(path: PathBuf) -> Self {
        let screen = remembered::screen(&path, PREFS)
            .and_then(|tag| Screen::from_tag(&tag))
            .unwrap_or_default();
        // Before reading: a change in between is then seen at Save.
        let seen = disk::fingerprint(&path);
        let loaded = document::load(&path);
        let themes = themes::Themes::load(folder_of(&path));
        Self {
            file: loaded.file,
            warnings: loaded.warnings,
            path,
            missing: loaded.missing,
            screen,
            dirty: false,
            seen,
            confirming_overwrite: false,
            save_error: None,
            warnings_dismissed: false,
            applied: None,
            confirming_reload: false,
            editing: None,
            undo: None,
            faces: Vec::new(),
            preview: preview::Preview::default(),
            scope: colours::Scope::default(),
            themes,
            themes_ui: themes_view::ThemesUi::default(),
            draft: String::new(),
            keys_ui: KeysUi::default(),
            _clipboard: None,
            window_width: shell::INITIAL_WINDOW.0,
        }
    }
}

impl Component for ConfigApp {
    type Input = ();
    type Message = Msg;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        Self {
            _clipboard: y_core::shell::ClipboardFlusher::start(),
            faces: y_core::font::monospaced_faces(),
            ..Self::new(config::path())
        }
    }

    fn update(&mut self, message: Msg, _context: &ComponentContext<Self>) {
        match message {
            Msg::WindowResized(size) => self.window_width = size.width,
            Msg::WarningsDismissed => self.warnings_dismissed = true,
            Msg::Navigated(tag) => {
                if let Some(screen) = tag.as_deref().and_then(Screen::from_tag) {
                    self.go(screen);
                }
            }
            Msg::Reload if self.dirty => self.confirming_reload = true,
            Msg::Reload | Msg::ReloadConfirmed => self.reload(),
            Msg::ReloadCancelled => self.confirming_reload = false,
            Msg::Save => self.save(),
            Msg::SaveConfirmed => self.write(),
            Msg::SaveCancelled => self.confirming_overwrite = false,
            Msg::Edit(edit) => self.apply_edit(edit),
            Msg::AddLanguage => self.add_language(),
            Msg::OpenEditor(at) => self.open_editor(at),
            Msg::CloseEditor { keep } => self.close_editor(keep),
            Msg::Undo => self.undo(),
            Msg::PreviewDark(dark) => self.preview.dark = dark,
            Msg::Scope(scope) => (self.scope, self.editing) = (scope, None),
            Msg::Picked(color) => self.picked(color),
            Msg::AddIcon => self.add_icon(),
            Msg::Draft(text) => self.typed(text),
            Msg::Keys(message) => {
                let new = keys_view::NEW_MODIFIERS;
                if let Some(edit) = keys_screen::settle(&mut self.keys_ui, message, new) {
                    self.apply_edit(edit::Edit::Key(edit));
                }
            }
            Msg::Themes(message) => self.themes_msg(message),
            Msg::PreviewMarkdown(markdown) => self.preview.markdown = markdown,
            Msg::Ignored => {}
            Msg::OpenConfigFolder => {
                if let Some(folder) = self.path.parent().filter(|folder| folder.is_dir()) {
                    y_core::shell::open(folder);
                }
            }
            Msg::EditConfigXml => {
                if self.path.is_file() {
                    edit_text(&self.path);
                }
            }
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        context.window_title(names::get().config_title);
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
        // Nothing to edit if the file can't be read: say why, plainly, and
        // keep Reload within reach for when it's been fixed.
        let file = match &self.file {
            Ok(file) => file,
            Err(error) => {
                let screen = page("Couldn't load y-dit.xml", error, ypo_ui::layout::empty());
                let bar = self.bar("y-dit.xml couldn't be loaded", false, context);
                let app: View = Grid::new()
                    .rows([GridLength::STAR, GridLength::Auto])
                    .keyed_children(ypo_ui::layout::keyed_views([
                        ("page", cell(shell::page_frame(screen, layout), 0, 0)),
                        ("bar", bar),
                    ]))
                    .into();
                return shell::window_frame(names::get().config_title, app);
            }
        };

        // Above every screen, not just one: what is wrong can be anywhere in
        // the file.
        let banner = (!self.warnings.is_empty() && !self.warnings_dismissed).then(|| {
            warnings_banner(
                &self.warnings,
                context.callback(|()| Msg::WarningsDismissed),
            )
        });
        let screen: View = Stack::vertical(space::L)
            .maybe("warnings", banner)
            .child(
                "screen",
                self.screen_view(&file.settings, layout.content, context),
            )
            .into();

        let mut nav = shell::pane_mode(NavigationView::new(), layout)
            .on_selected_tag_changed(context.callback(|tag: Option<std::rc::Rc<str>>| {
                Msg::Navigated(tag.map(|tag| tag.to_string()))
            }))
            .grid_row(0)
            .keyed_menu_items(ypo_ui::layout::keyed_views(self.nav_items()))
            .content(shell::page_frame(screen, layout));
        // The file path only fits a labelled pane; on the icon rail it's in the
        // status tooltip instead.
        if layout.pane_expanded {
            let footer = Stack::vertical(space::XXS)
                .child("caption", text::caption("Loaded from"))
                .child(
                    "path",
                    text::caption(self.path.display().to_string()).opacity(emphasis::SUBTLE),
                );
            nav = nav.pane_footer(
                Border::new()
                    .padding(Thickness::uniform(space::M))
                    .content(footer),
            );
        }

        let (status, healthy) = self.status();
        let bar = self.bar(&status, healthy, context);
        // Nav takes the height the bar doesn't (`Star` over `Auto`).
        let app: View = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .keyed_children(ypo_ui::layout::keyed_views([
                ("nav", View::from(nav)),
                ("bar", bar),
            ]))
            .into();
        // Always the same wrapper, the app always its first child: if the root
        // changed shape when a dialog opens (later phases), the reactor would
        // rebuild the whole app under it and every scroll position would be
        // lost.
        let mut layers = vec![("app", app)];
        let window = Viewport::new(self.window_width);
        let commands = keys_view::commands(&file.settings);
        let send = context.callback(Msg::Keys);
        if let Some(dialog) = keys_screen::dialog(&commands, &self.keys_ui, window, send) {
            layers.push(("dialog", dialog));
        }
        let layers: View = Grid::new()
            .keyed_children(ypo_ui::layout::keyed_views(layers))
            .into();
        shell::window_frame(names::get().config_title, layers)
    }
}

impl ConfigApp {
    fn screen_view(
        &self,
        settings: &Settings,
        viewport: Viewport,
        context: &ViewContext<Self>,
    ) -> View {
        match self.screen {
            Screen::General => simple::general_view(settings, &self.path, viewport, context),
            Screen::Markdown => simple::markdown_view(settings, viewport, context),
            Screen::Clipboard => simple::clipboard_view(settings, viewport, context),
            Screen::Tabs => {
                let shown = icons_view::Shown {
                    settings,
                    editing: self.editing.as_ref().map(|editing| editing.at),
                    draft: &self.draft,
                    dark: y_core::theme::is_dark(),
                };
                let icons = icons_view::view(&shown, viewport, context);
                simple::tabs_view(settings, icons, viewport, context)
            }
            Screen::Editor => {
                let preview = (&self.preview, self.themes.pair(settings));
                editor_view::view(settings, &self.faces, preview, viewport, context)
            }
            Screen::Themes => {
                let shown = themes_view::Shown {
                    settings,
                    themes: &self.themes,
                    ui: &self.themes_ui,
                    editing: self.editing.as_ref().map(|editing| editing.at),
                    preview: &self.preview,
                };
                themes_view::view(&shown, viewport, context)
            }
            Screen::Keys => {
                let commands = keys_view::commands(settings);
                let send = context.callback(Msg::Keys);
                keys_screen::view(&commands, &self.keys_ui, viewport, send)
            }
            Screen::Colours => {
                let shown = self.colours(settings);
                colours_view::view(&shown, viewport, context)
            }
            Screen::Languages => {
                let editing = self.editing.as_ref().map(|editing| editing.at);
                languages::view(settings, &self.faces, editing, viewport, context)
            }
        }
    }

    /// Writes an edit from a screen; only a value that changed makes the file
    /// dirty.
    fn apply_edit(&mut self, edit: edit::Edit) {
        let Ok(file) = &mut self.file else {
            return;
        };
        // What an edit removes is worth an Undo.
        let removed = match edit {
            edit::Edit::RemoveLanguage(_) => Some("Deleted a language's face"),
            edit::Edit::ClearColours(_) => Some("Took your colours away"),
            edit::Edit::RemoveIcon(_) => Some("Deleted a tab icon"),
            edit::Edit::Key(KeyEdit::Remove(..)) => Some("Removed a key"),
            edit::Edit::Key(KeyEdit::Reset(_)) => Some("Put a command's keys back"),
            _ => None,
        };
        let before = removed.map(|label| Undo {
            label,
            file: file.clone(),
            themes: self.themes.clone(),
        });
        // A rule made one for something else: type from what it has now.
        let retype = matches!(edit, edit::Edit::Icon(_, icons::IconChange::Kind(_)));
        if edit::apply(file, edit) {
            self.dirty = true;
            self.applied = None;
            if before.is_some() {
                self.undo = before;
                // The entries after it have moved.
                self.editing = None;
            }
        }
        if retype {
            self.start_typing();
        }
    }

    /// What the Colours screen shows.
    fn colours<'a>(&'a self, settings: &'a Settings) -> colours_view::Shown<'a> {
        colours_view::Shown {
            settings,
            scope: self.scope,
            editing: self.editing.as_ref().map(|editing| editing.at),
            themes: &self.themes,
            preview: &self.preview,
        }
    }

    /// The picker reports the colour it was given when it opens, which is not
    /// a choice.
    fn picked(&mut self, color: Rgba) {
        let (Ok(file), Some(editing)) = (&self.file, &self.editing) else {
            return;
        };
        let at = editing.at;
        if at >= NAMES.len() {
            return;
        }
        let change = colours::Change::Color(Some(color));
        if self.screen == Screen::Themes {
            let scope = colours::Scope {
                dark: None,
                language: self.themes_ui.language,
            };
            if let Some((name, now)) = self.theme_painted(&file.settings, at)
                && now != color
            {
                self.apply_theme_edit(themes::ThemeEdit::Colour(name, scope, at, change));
            }
        } else if painted(&self.colours(&file.settings).painted().1, at).0 != color {
            self.apply_edit(edit::Edit::Colour(self.scope, at, change));
        }
    }

    /// Adds a language and opens it: cancelling takes it away again.
    fn add_language(&mut self) {
        let Ok(file) = &self.file else {
            return;
        };
        let at = file.settings.editor.fonts.len();
        let editing = self.snapshot(at);
        self.apply_edit(edit::Edit::AddLanguage);
        self.editing = editing;
    }

    /// Adds a tab icon and opens it, like a language.
    fn add_icon(&mut self) {
        let Ok(file) = &self.file else {
            return;
        };
        let at = file.settings.icon_rules.len();
        let editing = self.snapshot(at);
        self.apply_edit(edit::Edit::AddIcon);
        if let Ok(file) = &self.file
            && file.settings.icon_rules.len() > at
        {
            self.editing = editing;
            self.draft.clear();
        }
    }

    /// Keeps what is typed, and gives the rule what of it can be its own.
    fn typed(&mut self, text: String) {
        self.draft.clone_from(&text);
        if let Some(at) = self.editing.as_ref().map(|editing| editing.at) {
            let change = icons::IconChange::Text(text);
            self.apply_edit(edit::Edit::Icon(at, change));
        }
    }

    /// The text of the open rule, to type from.
    fn start_typing(&mut self) {
        let (Ok(file), Some(editing)) = (&self.file, &self.editing) else {
            return;
        };
        if let Some(rule) = file.settings.icon_rules.get(editing.at) {
            self.draft = icons::text_of(rule);
        }
    }

    /// Opens a row's editor, or closes it if it is the open one.
    fn open_editor(&mut self, at: usize) {
        let open = self.editing.as_ref().map(|editing| editing.at);
        self.editing = None;
        if open != Some(at) {
            self.editing = self.snapshot(at);
        }
        if self.screen == Screen::Tabs {
            self.start_typing();
        }
    }

    /// What a row's editor goes back to if it is cancelled.
    fn snapshot(&self, at: usize) -> Option<languages::Editing> {
        let file = self.file.as_ref().ok()?;
        Some(languages::Editing {
            at,
            before: file.clone(),
            themes: self.themes.clone(),
            dirty: self.dirty,
        })
    }

    fn close_editor(&mut self, keep: bool) {
        if let Some(editing) = self.editing.take()
            && !keep
        {
            self.file = Ok(editing.before);
            self.themes = editing.themes;
            self.dirty = editing.dirty;
        }
    }

    fn undo(&mut self) {
        if let Some(undo) = self.undo.take() {
            self.file = Ok(undo.file);
            self.themes = undo.themes;
            self.editing = None;
            self.dirty = true;
            self.applied = None;
        }
    }

    /// Changes screen and remembers it for the next run.
    fn go(&mut self, screen: Screen) {
        self.editing = None;
        self.keys_ui.open = None;
        self.themes_ui.confirm = None;
        self.screen = screen;
        remembered::keep_screen(&self.path, PREFS, screen.tag());
    }

    /// Writes, unless the files were changed by something else: then it
    /// asks.
    fn save(&mut self) {
        if disk::fingerprint(&self.path) != self.seen {
            self.confirming_overwrite = true;
        } else {
            self.write();
        }
    }

    fn write(&mut self) {
        self.confirming_overwrite = false;
        let Ok(file) = &self.file else {
            return;
        };
        // What an open editor would cancel to is not what the files hold any
        // more. Once files are moved, what was there cannot be put back.
        self.editing = None;
        if self.themes.dirty() {
            self.undo = None;
        }
        // The themes first: the settings name them.
        let saved = self
            .themes
            .save(folder_of(&self.path))
            .and_then(|()| file.save_to(&self.path));
        match saved {
            Ok(()) => {
                self.seen = disk::fingerprint(&self.path);
                self.dirty = false;
                self.missing = false;
                self.save_error = None;
                // y-dit does not watch its file: tell it, so the change
                // applies now.
                self.applied = Some(ipc::request_reload());
            }
            Err(error) => self.save_error = Some(error.to_string()),
        }
    }

    fn reload(&mut self) {
        self.seen = disk::fingerprint(&self.path);
        self.confirming_overwrite = false;
        let loaded = document::load(&self.path);
        self.file = loaded.file;
        self.warnings = loaded.warnings;
        self.missing = loaded.missing;
        self.dirty = false;
        self.save_error = None;
        self.warnings_dismissed = false;
        self.applied = None;
        self.confirming_reload = false;
        self.editing = None;
        self.keys_ui.open = None;
        self.undo = None;
        self.preview.clear();
        self.themes = themes::Themes::load(folder_of(&self.path));
        self.themes_ui = themes_view::ThemesUi::default();
    }

    /// The navigation pane: one item per screen, in order.
    fn nav_items(&self) -> Vec<(String, View)> {
        Screen::ALL
            .into_iter()
            .map(|screen| {
                let item: View = NavigationViewItem::new()
                    .tag(screen.tag())
                    .is_selected(screen == self.screen)
                    .icon(screen.symbol())
                    .content(text::body(if self.marked(screen) {
                        format!("{} ⚠", screen.title())
                    } else {
                        screen.title().to_owned()
                    }))
                    .into();
                (screen.tag().to_owned(), item)
            })
            .collect()
    }

    /// Whether the screen's entry carries a ⚠.
    fn marked(&self, screen: Screen) -> bool {
        self.file
            .as_ref()
            .is_ok_and(|file| problems::on(screen, &file.settings, &self.themes, &self.faces))
    }

    /// The status line, and whether all is well.
    fn status(&self) -> (String, bool) {
        let said = |text: &str| (text.to_owned(), true);
        match &self.save_error {
            Some(error) => (format!("Save failed: {error}"), false),
            None if self.dirty => said("Unsaved changes"),
            None => match self.applied {
                Some(true) => said("Saved and applied: Y-Dit is reloading it"),
                Some(false) => {
                    said("Saved. Y-Dit isn't running; it'll use these settings when it starts")
                }
                None if self.missing => said("No y-dit.xml yet: Save creates it"),
                None => said("No unsaved changes"),
            },
        }
    }

    /// The bar along the bottom: status, an inline question or an Undo,
    /// Reload, Save.
    fn bar(&self, status: &str, healthy: bool, context: &ViewContext<Self>) -> View {
        let question: Option<View> = self.confirming_reload.then(|| {
            Stack::horizontal(space::S)
                .child("ask", text::body("Discard unsaved changes?"))
                .child(
                    "yes",
                    button(
                        "Discard",
                        true,
                        true,
                        context.callback(|()| Msg::ReloadConfirmed),
                    ),
                )
                .child(
                    "no",
                    button(
                        "Keep editing",
                        false,
                        true,
                        context.callback(|()| Msg::ReloadCancelled),
                    ),
                )
                .into()
        });
        let overwrite: Option<View> = self.confirming_overwrite.then(|| {
            Stack::horizontal(space::S)
                .child(
                    "ask",
                    text::body("Changed outside this window since it was read. Save over it?"),
                )
                .child(
                    "yes",
                    button(
                        "Save over",
                        true,
                        true,
                        context.callback(|()| Msg::SaveConfirmed),
                    ),
                )
                .child(
                    "no",
                    button(
                        "Cancel",
                        false,
                        true,
                        context.callback(|()| Msg::SaveCancelled),
                    ),
                )
                .into()
        });
        let extra = question.or(overwrite).or_else(|| {
            self.undo.as_ref().map(|undo| {
                Stack::horizontal(space::S)
                    .child("what", text::body(undo.label))
                    .child(
                        "undo",
                        button("Undo", false, true, context.callback(|()| Msg::Undo)),
                    )
                    .into()
            })
        });

        let detail = format!("{status}\n{}", self.path.display());
        shell::action_bar(
            shell::BarStatus {
                text: status,
                detail: &detail,
                healthy,
                // A file that isn't there yet can be saved as it is.
                dirty: (self.dirty || self.missing) && self.file.is_ok(),
                save_tooltip: "Writes the themes you changed and rewrites y-dit.xml from these settings. Comments, unknown attributes and entries \
                               Y-Dit can't use are kept; only the layout is regenerated. The first save of a \
                               session keeps the old file as y-dit.xml.bak.",
                extra,
                tools: None,
            },
            context.callback(|()| Msg::Reload),
            context.callback(|()| Msg::Save),
        )
    }
}

/// Opens the file as text: in the y-dit next to this app, else in whatever
/// takes `.xml`.
fn edit_text(path: &Path) {
    let editor = y_core::shell::beside_us("y-dit.exe");
    let started = editor.and_then(|editor| {
        let argument = format!("\"{}\"", path.display());
        y_core::shell::spawn(editor.to_str()?, Some(&argument), None).ok()
    });
    if started.is_none() {
        y_core::shell::open(path);
    }
}

/// The load-warnings banner: a save keeps what the warnings describe, so it
/// says what is *wrong*, not what will be lost.
fn warnings_banner(warnings: &[String], on_close: Callback<()>) -> View {
    let count = warnings.len();
    shell::warnings_banner(
        format!(
            "Y-Dit would report {count} problem{}",
            if count == 1 { "" } else { "s" }
        ),
        "What Y-Dit can't use is kept in y-dit.xml as comments, and unknown attributes are written back, so saving \
         loses nothing, but those parts do nothing until they're fixed.",
        warnings,
        on_close,
    )
}
