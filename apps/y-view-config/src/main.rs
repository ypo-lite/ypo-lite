//! Y-View Config: a WinUI 3 settings app for `y-view.xml`, built on
//! `windows-reactor` and the `ui-kit` toolkit (**read `crates/ui-kit/docs/
//! ui-toolkit.md` before adding or changing a screen**). The plan, and what is
//! built, is `docs/design/plan.md`.
//!
//! - [`edit`]: what a screen changes, as data and one function.
//! - [`simple`]: the screens that are forms.
//! - [`keys_view`]: what the Keys screen shows.
//! - `ypo_ui::remembered`: the screen that was open, in `y-view-config.ini`.
//!
//! **Save changes only what was edited**: the settings are compared with those
//! loaded, so the rest of the file, and what Y-View wrote meanwhile, stays. The
//! reading and writing are `y_view::config`'s; nothing here parses XML.

#![windows_subsystem = "windows"]

mod edit;
mod keys_view;
mod simple;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use ui::{remembered, shell};
use windows_reactor::*;
use y_core::single_instance;
use y_view::command::Command;
use y_view::config::{self, Config};
use y_view::ipc;
use ypo_ui as ui;
use ypo_ui::keys_screen::{self, KeysMsg, KeysUi};

use edit::Edit;
use ui::prelude::*;

/// Keeps the screen open, next to `y-view.xml`.
const PREFS: &str = "y-view-config.ini";

fn main() {
    // One editor at a time: a second launch brings the open one forward.
    let _instance = match single_instance::SingleInstance::acquire(ipc::CONFIG_INSTANCE) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            single_instance::bring_to_front(ipc::CONFIG_TITLE);
            return;
        }
        // No mutex: opening anyway beats not opening at all.
        Err(_) => None,
    };
    App::run_component::<ConfigApp>(()).unwrap();
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Screen {
    #[default]
    General,
    Browser,
    Picture,
    Memory,
    Mouse,
    Keys,
}

impl Screen {
    /// The navigation pane's order.
    const ALL: [Screen; 6] = [
        Screen::General,
        Screen::Browser,
        Screen::Picture,
        Screen::Memory,
        Screen::Mouse,
        Screen::Keys,
    ];

    /// The navigation item's tag, and what the preferences file says.
    pub fn tag(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Browser => "browser",
            Self::Picture => "picture",
            Self::Memory => "memory",
            Self::Mouse => "mouse",
            Self::Keys => "keys",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|screen| screen.tag() == tag.trim())
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Browser => "Browser",
            Self::Picture => "Picture",
            Self::Memory => "Memory",
            Self::Mouse => "Mouse",
            Self::Keys => "Keys",
        }
    }

    fn symbol(self) -> Symbol {
        match self {
            Self::General => Symbol::Setting,
            Self::Browser => Symbol::Folder,
            Self::Picture => Symbol::Pictures,
            Self::Memory => Symbol::Calculator,
            Self::Mouse => Symbol::TouchPointer,
            Self::Keys => Symbol::Keyboard,
        }
    }
}

/// The settings being edited.
struct Edited {
    config: Config,
    /// As the file said when it was read: what Save compares with.
    saved: Config,
    /// What Y-View would report of the file.
    warnings: Vec<String>,
}

/// The settings of the file at `path`, the defaults if there is none; why not
/// if it cannot be read or is not well formed, and is then never written.
fn load(path: &Path) -> Result<Edited, String> {
    let (config, warnings) = config::read(path)?;
    Ok(Edited {
        saved: config.clone(),
        config,
        warnings,
    })
}

struct ConfigApp {
    edited: Result<Edited, String>,
    path: PathBuf,
    /// The file didn't exist when it was loaded.
    missing: bool,
    screen: Screen,
    save_error: Option<String>,
    /// Whether the user closed the warnings banner. Reset by Reload.
    warnings_dismissed: bool,
    /// After the last save: whether a Y-View was open to be told.
    applied: Option<bool>,
    /// Reload was pressed with unsaved changes: the bar asks first.
    confirming_reload: bool,
    /// What is typed in the box of zoom sizes, until it is read anew.
    zoom_stops: Option<String>,
    /// What the Keys screen lists, and its dialog.
    keys: KeysUi<Command>,
    /// The state before the last edit that lost something.
    undo: Option<Undo>,
    /// The file of before the first save is kept once.
    backed_up: bool,
    /// Renders what is copied while the window is alive: see
    /// `y_core::shell::ClipboardFlusher`. Held only for its `Drop`.
    _clipboard: Option<y_core::shell::ClipboardFlusher>,
    /// The window's client width in DIPs.
    window_width: f64,
}

/// The settings before an edit, and what to call it.
struct Undo {
    label: &'static str,
    config: Config,
}

enum Msg {
    Navigated(Option<String>),
    WindowResized(WindowSize),
    WarningsDismissed,
    Save,
    Reload,
    ReloadConfirmed,
    ReloadCancelled,
    /// A screen changed a value.
    Edit(Edit),
    ZoomStopsTyped(String),
    Keys(KeysMsg<Command>),
    Undo,
    OpenConfigFolder,
    EditConfigXml,
    /// A control reported "nothing chosen": not an edit.
    Ignored,
}

impl Component for ConfigApp {
    type Input = ();
    type Message = Msg;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        let mut app = Self::over(config::path());
        app._clipboard = y_core::shell::ClipboardFlusher::start();
        app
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
            Msg::Reload if self.dirty() => self.confirming_reload = true,
            Msg::Reload | Msg::ReloadConfirmed => self.reload(),
            Msg::ReloadCancelled => self.confirming_reload = false,
            Msg::Save => self.save(),
            Msg::Edit(edit) => self.apply_edit(edit),
            Msg::ZoomStopsTyped(text) => self.type_zoom_stops(text),
            Msg::Undo => self.undo(),
            Msg::Keys(message) => {
                let new = keys_view::NEW_MODIFIERS;
                if let Some(edit) = keys_screen::settle(&mut self.keys, message, new) {
                    self.apply_edit(Edit::Key(edit));
                }
            }
            Msg::OpenConfigFolder => {
                if let Some(folder) = self.path.parent().filter(|folder| folder.is_dir()) {
                    y_core::shell::open(folder);
                }
            }
            Msg::EditConfigXml => {
                if self.path.is_file() {
                    y_core::shell::open(&self.path);
                }
            }
            Msg::Ignored => {}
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
        let edited = match &self.edited {
            Ok(edited) => edited,
            // Nothing to edit: say why, with Reload for when it is fixed.
            Err(error) => {
                let screen = page("Couldn't load y-view.xml", error, ui::layout::empty());
                let bar = self.bar("y-view.xml couldn't be loaded", false, context);
                let app: View = Grid::new()
                    .rows([GridLength::STAR, GridLength::Auto])
                    .keyed_children(ui::layout::keyed_views([
                        ("page", cell(shell::page_frame(screen, layout), 0, 0)),
                        ("bar", bar),
                    ]))
                    .into();
                return shell::window_frame(ipc::CONFIG_TITLE, app);
            }
        };

        let banner = (!edited.warnings.is_empty() && !self.warnings_dismissed).then(|| {
            warnings_banner(
                &edited.warnings,
                context.callback(|()| Msg::WarningsDismissed),
            )
        });
        let screen: View = Stack::vertical(space::L)
            .maybe("warnings", banner)
            .child(
                "screen",
                self.screen_view(&edited.config, layout.content, context),
            )
            .into();

        let nav = self.navigation(screen, layout, context);

        let (status, healthy) = self.status();
        let app: View = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .keyed_children(ui::layout::keyed_views([
                ("nav", View::from(nav)),
                ("bar", self.bar(&status, healthy, context)),
            ]))
            .into();
        // The key picker, over the whole window.
        let window = Viewport::new(self.window_width);
        let commands = keys_view::commands(&edited.config);
        let send = context.callback(Msg::Keys);
        let dialog = keys_screen::dialog(&commands, &self.keys, window, send);
        let mut layers = vec![("app", app)];
        layers.extend(dialog.map(|dialog| ("dialog", dialog)));
        let layers: View = Grid::new()
            .keyed_children(ui::layout::keyed_views(layers))
            .into();
        shell::window_frame(ipc::CONFIG_TITLE, layers)
    }
}

impl ConfigApp {
    /// The app over the file at `path`, with no window yet.
    fn over(path: PathBuf) -> Self {
        Self {
            edited: load(&path),
            missing: !path.exists(),
            screen: remembered::screen(&path, PREFS)
                .and_then(|tag| Screen::from_tag(&tag))
                .unwrap_or_default(),
            path,
            save_error: None,
            warnings_dismissed: false,
            applied: None,
            confirming_reload: false,
            zoom_stops: None,
            keys: KeysUi::default(),
            undo: None,
            backed_up: false,
            _clipboard: None,
            window_width: shell::INITIAL_WINDOW.0,
        }
    }

    /// Whether a value differs from what was loaded.
    fn dirty(&self) -> bool {
        self.edited
            .as_ref()
            .is_ok_and(|edited| edited.config != edited.saved)
    }

    /// Changes screen and remembers it for the next run.
    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        remembered::keep_screen(&self.path, PREFS, screen.tag());
    }

    /// The navigation pane around `screen`.
    fn navigation(
        &self,
        screen: View,
        layout: shell::ShellLayout,
        context: &ViewContext<Self>,
    ) -> NavigationView {
        let mut nav = shell::pane_mode(NavigationView::new(), layout)
            .on_selected_tag_changed(context.callback(|tag: Option<std::rc::Rc<str>>| {
                Msg::Navigated(tag.map(|tag| tag.to_string()))
            }))
            .grid_row(0)
            .keyed_menu_items(ui::layout::keyed_views(self.nav_items()))
            .content(shell::page_frame(screen, layout));
        // The file's path only fits a labelled pane; on the icon rail it is in
        // the status's tooltip.
        if layout.pane_expanded {
            let footer = Stack::vertical(space::XXS)
                .child("caption", text::caption("Loaded from"))
                .child(
                    "path",
                    text::caption(self.path.display().to_string()).opacity(emphasis::SUBTLE),
                );
            let footer: View = Border::new()
                .padding(Thickness::uniform(space::M))
                .content(footer)
                .into();
            nav = nav.pane_footer(footer);
        }
        nav
    }

    fn screen_view(
        &self,
        config: &Config,
        viewport: Viewport,
        context: &ViewContext<Self>,
    ) -> View {
        match self.screen {
            Screen::General => simple::general_view(config, &self.path, viewport, context),
            Screen::Browser => simple::browser_view(config, viewport, context),
            Screen::Picture => {
                simple::picture_view(config, self.zoom_stops.as_deref(), viewport, context)
            }
            Screen::Memory => simple::memory_view(config, viewport, context),
            Screen::Mouse => simple::mouse_view(config, viewport, context),
            Screen::Keys => {
                let commands = keys_view::commands(config);
                let send = context.callback(Msg::Keys);
                keys_screen::view(&commands, &self.keys, viewport, send)
            }
        }
    }

    /// Makes an edit; only a value that changed is one.
    fn apply_edit(&mut self, edit: Edit) {
        let Ok(edited) = &mut self.edited else {
            return;
        };
        let lost = edit.undo_label().map(|label| Undo {
            label,
            config: edited.config.clone(),
        });
        // The box says the list again, not what was typed.
        if edit == Edit::DefaultZoomStops {
            self.zoom_stops = None;
        }
        if edit::apply(&mut edited.config, edit) {
            self.applied = None;
            if lost.is_some() {
                self.undo = lost;
            }
        }
    }

    /// The box of zoom sizes: what reads as a list is taken as it is typed.
    fn type_zoom_stops(&mut self, text: String) {
        let Ok(edited) = &self.edited else {
            return;
        };
        // A box says its text when it is first set.
        let shown: Vec<String> = edited
            .config
            .zoom_stops
            .iter()
            .map(f64::to_string)
            .collect();
        if self.zoom_stops.is_none() && text == shown.join(" ") {
            return;
        }
        if let Some(stops) = config::percents(&text) {
            self.apply_edit(Edit::ZoomStops(stops));
        }
        self.zoom_stops = Some(text);
    }

    fn undo(&mut self) {
        let (Some(undo), Ok(edited)) = (self.undo.take(), &mut self.edited) else {
            return;
        };
        edited.config = undo.config;
        self.zoom_stops = None;
        self.applied = None;
    }

    fn save(&mut self) {
        let Ok(edited) = &self.edited else {
            return;
        };
        let existed = self.path.is_file();
        let written = config::save_changes(
            &self.path,
            &edited.saved,
            &edited.config,
            existed && !self.backed_up,
        );
        match written {
            Ok(()) => {
                self.backed_up |= existed;
                // Read back: with what Y-View wrote meanwhile.
                self.reload();
                self.applied = Some(ipc::request_reload());
            }
            Err(error) => self.save_error = Some(error.to_string()),
        }
    }

    fn reload(&mut self) {
        self.edited = load(&self.path);
        self.missing = !self.path.exists();
        self.save_error = None;
        self.warnings_dismissed = false;
        self.applied = None;
        self.confirming_reload = false;
        self.zoom_stops = None;
        self.keys.open = None;
        self.undo = None;
    }

    fn nav_items(&self) -> Vec<(String, View)> {
        Screen::ALL
            .into_iter()
            .map(|screen| {
                let item: View = NavigationViewItem::new()
                    .tag(screen.tag())
                    .is_selected(screen == self.screen)
                    .icon(screen.symbol())
                    .content(text::body(screen.title()))
                    .into();
                (screen.tag().to_owned(), item)
            })
            .collect()
    }

    /// The bar's words, and whether all is well.
    fn status(&self) -> (String, bool) {
        let text = match &self.save_error {
            Some(error) => return (format!("Save failed: {error}"), false),
            None if self.dirty() => "Unsaved changes",
            None => match self.applied {
                Some(true) => "Saved and applied: Y-View is reading it again",
                Some(false) => "Saved. Y-View isn't open; it'll use these settings when it starts",
                None if self.missing => "No y-view.xml yet: Save creates it",
                None => "No changes",
            },
        };
        (text.to_owned(), true)
    }

    /// The bar along the bottom: status, an inline question beside the buttons,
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
        // The question first; else the way back from what was just lost.
        let extra = question.or_else(|| {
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
                // A missing file can be written as it is.
                dirty: self.edited.is_ok() && (self.dirty() || self.missing),
                save_tooltip: "Writes the values changed here to y-view.xml; the rest of the file \
                               stays as it is. The first save keeps the old file as y-view.xml.bak.",
                extra,
                tools: None,
            },
            context.callback(|()| Msg::Reload),
            context.callback(|()| Msg::Save),
        )
    }
}

/// The warnings banner: Save changes only what is edited, so nothing is lost.
fn warnings_banner(warnings: &[String], on_close: Callback<()>) -> View {
    let count = warnings.len();
    shell::warnings_banner(
        format!(
            "Y-View would report {count} problem{} in y-view.xml",
            if count == 1 { "" } else { "s" }
        ),
        "What Y-View can't read does nothing until it is fixed. Saving leaves it in the file.",
        warnings,
        on_close,
    )
}
