//! y-plore Settings: a WinUI 3 settings app for y-plore's two files, built on
//! `windows-reactor` and the `ui-kit` toolkit (**read `crates/ui-kit/docs/
//! ui-toolkit.md` before adding or changing a screen**). The plan, and what is
//! built, is `docs/design/plan.md`; how the config apps are made,
//! `docs/design/config-apps.md`.
//!
//! Module map:
//! - [`edit`]: what the simple screens change in the settings, as data and
//!   one function, tested without a window.
//! - [`simple`]: General, Tabs, and Sidebar and navigation, and the helpers
//!   the other screens share.
//! - [`list_view`]: File list (`<list>`, `<file-types>`).
//! - [`marks_view`]: Cut and copy (`<marks>`).
//! - [`catalog_view`]: Icons and colours (`<icons>`, `<colors>`).
//! - [`git_view`]: Git (`<git>`, its `<state>`s).
//! - [`folders_view`]: Favourites, Folder looks, Git trust, written at once
//!   ([`folders_edit`]); a favourite's key in [`favourite_key`]; Missing
//!   folders, from the check of `y_plore::folders::check` on the thread pool.
//! - [`pickers`]: an icon or a colour chosen by name, by sight, and the
//!   pictures every screen draws them with.
//! - [`file_icons`]: the icons read from files, in the background.
//! - [`screens`]: the navigation pane's screens, their titles and ledes.
//! - [`watch`]: noticing that either file changed on disk.
//! - `ypo_ui::remembered`: the screen that was open, in `y-plore-config.ini` next to
//!   `y-plore.xml`, never in it.
//!
//! **Two files.** `y-plore.xml` holds the settings: only this app (or a
//! person) writes it, as a whole, with Save. `y-plore-folders.xml` holds what
//! concerns a folder (favourites, looks, git trust): y-plore writes it too, so
//! the folders screens change it at once and read it again whenever it
//! changes. y-plore watches both and applies a change by itself: there is no
//! reload request to send.
//!
//! State lives in [`ConfigApp`]: the [`Draft`] (the settings and what a save
//! keeps besides them), the folders as last read, and page-local UI state.
//! Every screen is a function of that state and a `Viewport`, and every [`Msg`]
//! is settled in [`ConfigApp::update`].
//!
//! **Nothing is lost silently.** The `Draft` keeps comments, unknown
//! attributes and the entries y-plore cannot use (as comments), so a save
//! rewrites the layout but not the content. What y-plore would warn about is
//! listed in a banner above every screen. A `y-plore.xml` changed by hand while
//! it is open is read again when nothing is pending, and otherwise asked about
//! (D2): Save never overwrites bytes it has not seen.
//!
//! **Undo.** One level: before an edit that takes something away (a file
//! type removed, a mark's parts replaced by a ready-made style) the whole
//! `Draft` is cloned into [`ConfigApp::undo`], and the bar offers it back.

#![windows_subsystem = "windows"]

mod catalog_view;
mod edit;
mod favourite_key;
mod file_icons;
mod folders_edit;
mod folders_view;
mod git_view;
mod keys_view;
mod list_view;
mod marks_view;
mod open_with_view;
mod pickers;
mod places_view;
mod problems;
mod screens;
mod simple;
mod watch;

use ui::shell;
use ypo_ui as ui;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use y_plore::folders::check::FolderState;

/// How long a drive or share gets to answer the folder check.
const CHECK_LIMIT: Duration = Duration::from_secs(5);

use windows_reactor::*;
use y_core::single_instance;
use y_plore::folders;
use y_plore::ipc::{self, ConfigArgs, Screen};
use y_plore::look::Source;
use y_plore::settings::Settings;
use y_plore::settings::edit::Draft;

use ui::prelude::*;
use ui::remembered;
use watch::{Files, Stamps};

/// Keeps the screen open, next to `y-plore.xml`.
const PREFS: &str = "y-plore-config.ini";

fn main() {
    // One editor at a time: two windows over one file would overwrite each
    // other's saves. A second launch (y-plore's *Settings…* chosen again)
    // brings the open one forward instead. Held until the process exits.
    let _instance = match single_instance::SingleInstance::acquire(ipc::CONFIG_INSTANCE) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            single_instance::bring_to_front(ipc::CONFIG_TITLE);
            return;
        }
        // Couldn't even create the mutex: open anyway. Losing the one-window
        // guarantee beats not opening at all.
        Err(_) => None,
    };
    App::run_component::<ConfigApp>(()).unwrap();
}

struct ConfigApp {
    files: Files,
    /// `Err` only for a `y-plore.xml` that can't be read at all or isn't XML
    /// (a save would lose it); a missing file is the shipped one, which Save
    /// will create.
    draft: Result<Draft, String>,
    /// `y-plore.xml`'s bytes as last read or written (`None`: no file). What
    /// Save and the watcher compare the disk with.
    disk: Option<String>,
    /// The file didn't exist when it was loaded.
    missing: bool,
    /// What y-plore would report about `y-plore.xml`.
    settings_warnings: Vec<String>,
    /// `y-plore-folders.xml` as last read: never held with changes, the
    /// folders screens write it at once.
    folders: folders::Loaded,
    /// The files' stamps when last looked at, for telling which one changed.
    stamps: Stamps,
    screen: Screen,
    /// Whether the settings changed since the last load or save.
    dirty: bool,
    save_error: Option<String>,
    /// Whether the user closed the load-warnings banner. Reset by Reload.
    warnings_dismissed: bool,
    /// After the last successful save: whether y-plore was running (and so
    /// applies it at once).
    saved: Option<bool>,
    /// Reload was pressed with unsaved changes: the bar asks first.
    confirming_reload: bool,
    /// `y-plore.xml` changed on disk while there were unsaved changes (D2):
    /// the bar offers *Reload* or *Keep mine*, and Save waits.
    changed_on_disk: bool,
    /// `y-plore.xml` changed on disk with nothing pending, and was read again.
    reread: bool,
    undo: Option<Undo>,
    /// The box being typed in, as typed (see [`edit::TextField`]).
    typing: edit::Typing,
    /// The pickers open on Icons and colours.
    catalog_ui: catalog_view::CatalogUi,
    /// The picker by name open on Tabs or File list.
    picking: Option<pickers::Pick>,
    /// The icons read from files, or being read.
    file_icons: file_icons::FileIcons,
    /// Whether Windows shows apps dark: the colours' swatches show that value.
    dark: bool,
    /// What y-plore would say about the settings being edited, by screen
    /// and line (recomputed after every change).
    problems: problems::Problems,
    /// The key dialog of a favourite, while open.
    key_edit: favourite_key::KeyEditUi,
    /// The Keys screen's dialog, while open.
    keys_ui: keys_view::KeysUi,
    /// An edit that gives git trust, waiting for the confirming sentence (D8).
    confirm_trust: Option<folders_edit::FolderEdit>,
    /// The folders screens: the line whose fields are open, by its folder.
    open_row: Option<String>,
    /// What the check found of each folder of the folders file
    /// (`folders_view::folder_key`).
    folder_states: HashMap<String, FolderState>,
    /// The folders being checked on the thread pool.
    checking: HashSet<String>,
    /// Missing folders: the entries selected for removal.
    missing_selected: HashSet<(folders_edit::FolderKind, String)>,
    /// Why the last change of `y-plore-folders.xml` (or its Undo) was not
    /// written.
    folder_error: Option<String>,
    /// Renders what is copied while the window is alive: see
    /// `y_core::shell::ClipboardFlusher`. Held only for its `Drop`.
    _clipboard: Option<y_core::shell::ClipboardFlusher>,
    /// The window's client width in DIPs, from `on_window_size`.
    window_width: f64,
}

/// What the last edit that can be undone was, and what to call it.
struct Undo {
    label: String,
    what: Undone,
}

enum Undone {
    /// The settings before an edit that took something away.
    Settings(Box<Draft>),
    /// A change of `y-plore-folders.xml`, already written.
    Folders(folders_edit::FolderUndo),
}

enum Msg {
    Navigated(Option<String>),
    WindowResized(WindowSize),
    WarningsDismissed,
    Save,
    Reload,
    ReloadConfirmed,
    ReloadCancelled,
    /// `y-plore.xml` changed on disk with edits pending: keep them, and let
    /// the next Save overwrite what is there now.
    KeepMine,
    Undo,
    /// Icons and colours: a picker opened or closed, a page, Browse….
    Catalog(catalog_view::CatalogMsg),
    /// Git: the file dialog for `git.exe`.
    BrowseGit,
    /// Open with: the file dialog for a program.
    BrowseProgram(open_with_view::ProgramBox),
    /// A folders screen's change, written at once (after the confirming
    /// sentence if it gives trust).
    Folder(folders_edit::FolderEdit),
    /// A favourite's name typed in the row at this place.
    FolderTyped(usize, folders_edit::FolderEdit),
    /// A choice of a picker by name on a folders screen.
    PickedFolder(folders_edit::FolderEdit),
    /// The folder dialog, to add a folder to a list.
    AddFolder(folders_view::FolderList),
    /// The folder dialog, to change a row's folder.
    ChangeFolder(folders_view::FolderList, String),
    /// The key dialog of a favourite.
    Key(favourite_key::KeyMsg),
    /// The Keys screen's dialog.
    Keys(keys_view::KeysMsg),
    /// The confirming sentence answered.
    ConfirmTrust(bool),
    /// Trusting a new folder: with its subfolders or not.
    TrustSubfolders(bool),
    /// A folders screen: open a line's fields (`Some`, by its folder), or
    /// close them.
    OpenRow(Option<String>),
    /// What the check found of these folders.
    FoldersChecked(Vec<(String, FolderState)>),
    /// Missing folders: forget what was found, and check again.
    CheckAgain,
    /// Missing folders: an entry selected or not.
    SelectMissing(folders_edit::FolderKind, String, bool),
    SelectNotFound,
    /// The selected entries removed, in one write.
    RemoveSelected,
    /// A picker by name opened (`Some`) or closed.
    Pick(Option<pickers::Pick>),
    /// A choice of a picker by name: the edit, then the picker closes.
    Picked(edit::Edit),
    /// An icon read from a file, on the thread pool.
    IconLoaded(file_icons::FileIcon, Option<Vec<u8>>),
    /// How many icons a file has, counted on the thread pool.
    IconsCounted(PathBuf, u32),
    /// A file's stamp changed (from [`watch::wait`]).
    FilesChanged(Stamps),
    OpenConfigFolder,
    EditConfigXml,
    /// A screen changed a value.
    Edit(edit::Edit),
    /// Nothing to do (a watch cancelled with the window).
    Ignored,
}

/// What reading `y-plore.xml` gave.
struct SettingsRead {
    draft: Result<Draft, String>,
    disk: Option<String>,
    missing: bool,
    warnings: Vec<String>,
}

/// Reads `y-plore.xml`. A missing file is not an error: the editor starts from
/// the shipped one, so the first Save writes a file with its explanations.
fn read_settings(path: &Path) -> SettingsRead {
    let (text, disk, missing) = match std::fs::read_to_string(path) {
        Ok(text) => (text.clone(), Some(text), false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (y_plore::settings::DEFAULT_XML.to_owned(), None, true)
        }
        Err(error) => {
            return SettingsRead {
                draft: Err(format!("Cannot read {}: {error}", path.display())),
                disk: None,
                missing: false,
                warnings: Vec::new(),
            };
        }
    };
    let mut loaded = Settings::parse(&text);
    let warnings = std::mem::take(&mut loaded.warnings);
    let draft = if loaded.malformed {
        Err(warnings.join("\n"))
    } else {
        Ok(Draft::from(loaded))
    };
    SettingsRead {
        draft,
        disk,
        missing,
        warnings,
    }
}

/// `y-plore.xml`'s bytes now (`None`: no file, or unreadable).
fn on_disk(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

impl Component for ConfigApp {
    type Input = ();
    type Message = Msg;

    fn create(_input: &(), context: &ComponentContext<Self>) -> Self {
        // `--config` and `--screen`, as y-plore launches it; alone, the files
        // y-plore would use.
        let args = ConfigArgs::parse(std::env::args().skip(1));
        let (settings, folders) = args.files();
        let mut app = ConfigApp::open(Files { settings, folders }, args.screen);
        app.dark = y_core::theme::is_dark();
        app.watch(context);
        app.request_icons(context);
        app
    }

    fn update(&mut self, message: Msg, context: &ComponentContext<Self>) {
        match message {
            Msg::FilesChanged(stamps) => {
                self.files_changed(stamps);
                self.watch(context);
            }
            message => self.settle(message),
        }
        // What the screen now shows may need icons read from files.
        self.request_icons(context);
        self.request_checks(context);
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
        let draft = match &self.draft {
            Ok(draft) => draft,
            // Nothing to edit if the file can't be read: say why, plainly,
            // and keep Reload within reach for when it's been fixed.
            Err(error) => {
                let screen = page("Couldn't load y-plore.xml", error, ypo_ui::layout::empty());
                let bar = self.bar("y-plore.xml couldn't be loaded", false, None, context);
                let app: View = Grid::new()
                    .rows([GridLength::STAR, GridLength::Auto])
                    .keyed_children(ypo_ui::layout::keyed_views([
                        ("page", cell(shell::page_frame(screen, layout), 0, 0)),
                        ("bar", bar),
                    ]))
                    .into();
                return shell::window_frame(ipc::CONFIG_TITLE, app);
            }
        };

        let screen = self.screen_view(draft, layout.content, context);

        // Above every screen, not just one: what y-plore would warn about can
        // be anywhere in either file.
        let warnings = self.warnings();
        let banner = (!warnings.is_empty() && !self.warnings_dismissed)
            .then(|| warnings_banner(&warnings, context.callback(|()| Msg::WarningsDismissed)));
        // What y-plore would say about this screen as edited, not on a line.
        let own = (!self.screen.is_folders())
            .then(|| self.problems.on_screen(self.screen))
            .filter(|found| !found.is_empty())
            .map(|found| screen_problems(&found));
        let screen: View = Stack::vertical(space::L)
            .maybe("warnings", banner)
            .maybe("problems", own)
            .child("screen", screen)
            .into();
        let page = shell::page_frame(screen, layout);

        let mut footer_view: Option<View> = None;
        let menu_items = self.nav_items();
        let content = page;
        // The paths only fit a labelled pane; on the icon rail they're in the
        // status tooltip instead.
        if layout.pane_expanded {
            let path =
                |path: &Path| text::caption(path.display().to_string()).opacity(emphasis::SUBTLE);
            let footer = Stack::vertical(space::XXS)
                .child("caption", text::caption("Settings from"))
                .child("settings", path(&self.files.settings))
                .child("folders-caption", text::caption("Folders from"))
                .child("folders", path(&self.files.folders));
            footer_view = Some(
                Border::new()
                    .padding(Thickness::uniform(space::M))
                    .content(footer)
                    .into(),
            );
        }

        let mut nav = shell::pane_mode(NavigationView::new(), layout)
            .on_selected_tag_changed(context.callback(|tag: Option<std::rc::Rc<str>>| {
                Msg::Navigated(tag.map(|tag| tag.to_string()))
            }))
            .grid_row(0)
            .keyed_menu_items(ypo_ui::layout::keyed_views(menu_items))
            .content(content);
        if let Some(footer) = footer_view {
            nav = nav.pane_footer(footer);
        }

        let (status, healthy) = self.status(draft);
        let bar = self.bar(&status, healthy, Some(draft), context);

        // Nav takes the height the bar doesn't (`Star` over `Auto`).
        let app: View = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .keyed_children(ypo_ui::layout::keyed_views([
                ("nav", View::from(nav)),
                ("bar", bar),
            ]))
            .into();
        // Always the same wrapper, the app always its first child: if the root
        // changed shape when a picker opens (later phases), the reactor would
        // rebuild the whole app under it and every scroll position would be lost.
        let window = Viewport::new(self.window_width);
        let modal = match &self.confirm_trust {
            Some(edit) => Some(folders_view::trust_modal(edit, window, context)),
            None => favourite_key::key_modal(
                &draft.key_table(),
                &self.folders.folders,
                &self.key_edit,
                window,
                context,
            )
            .or_else(|| {
                keys_view::keys_modal(draft, &self.folders.folders, &self.keys_ui, window, context)
            }),
        };
        let mut layers = vec![("app", app)];
        if let Some(modal) = modal {
            layers.push(("modal", modal));
        }
        let layers: View = Grid::new()
            .keyed_children(ypo_ui::layout::keyed_views(layers))
            .into();
        shell::window_frame(ipc::CONFIG_TITLE, layers)
    }
}

impl ConfigApp {
    /// Settles a message that needs no context: everything but a file
    /// change (which watches again). What the tests drive.
    fn settle(&mut self, message: Msg) {
        match message {
            Msg::WindowResized(size) => self.window_width = size.width,
            Msg::WarningsDismissed => self.warnings_dismissed = true,
            Msg::Navigated(tag) => {
                if let Some(screen) = tag.as_deref().and_then(Screen::parse) {
                    self.go(screen);
                }
            }

            Msg::Reload if self.dirty => self.confirming_reload = true,
            Msg::Reload | Msg::ReloadConfirmed => self.reload(),
            Msg::ReloadCancelled => self.confirming_reload = false,
            Msg::KeepMine => self.keep_mine(),
            Msg::Undo => self.undo(),
            Msg::Catalog(message) => self.catalog(message),
            Msg::Pick(pick) => self.picking = pick,
            Msg::BrowseGit => self.browse_git(),
            Msg::BrowseProgram(which) => self.browse_program(which),
            Msg::Folder(edit) if edit.trusts() => self.confirm_trust = Some(edit),
            Msg::Folder(edit) => self.write_folder(edit, None),
            Msg::FolderTyped(index, edit) => {
                self.write_folder(edit, Some(edit::TextField::FavouriteName(index)))
            }
            Msg::PickedFolder(edit) => {
                self.write_folder(edit, None);
                self.picking = None;
            }
            Msg::AddFolder(list) => self.add_folder(list),
            Msg::ChangeFolder(list, from) => self.change_folder(list, &from),
            Msg::Key(message) => {
                if let Some(edit) =
                    favourite_key::settle(&self.folders.folders, &mut self.key_edit, message)
                {
                    self.write_folder(edit, None);
                }
            }
            Msg::Keys(message) => {
                if let Some(edit) = keys_view::settle(&mut self.keys_ui, message) {
                    self.apply_edit(edit);
                }
            }
            Msg::ConfirmTrust(accepted) => {
                if let Some(edit) = self.confirm_trust.take()
                    && accepted
                {
                    self.write_folder(edit, None);
                }
            }
            Msg::TrustSubfolders(on) => {
                if let Some(folders_edit::FolderEdit::AddTrust(_, subfolders)) =
                    &mut self.confirm_trust
                {
                    *subfolders = on;
                }
            }
            Msg::FoldersChecked(found) => {
                for (path, state) in found {
                    let key = folders_view::folder_key(&path);
                    self.checking.remove(&key);
                    self.folder_states.insert(key, state);
                }
            }
            Msg::CheckAgain => self.folder_states.clear(),
            Msg::SelectMissing(kind, key, on) => {
                if on {
                    self.missing_selected.insert((kind, key));
                } else {
                    self.missing_selected.remove(&(kind, key));
                }
            }
            Msg::SelectNotFound => {
                let entries =
                    folders_view::missing_entries(&self.folders.folders, &self.folder_states);
                self.missing_selected.extend(
                    entries
                        .iter()
                        .filter(|e| e.state == FolderState::NotFound)
                        .map(folders_view::Missing::key),
                );
            }
            Msg::RemoveSelected => {
                let entries: Vec<_> =
                    folders_view::missing_entries(&self.folders.folders, &self.folder_states)
                        .into_iter()
                        .filter(|e| self.missing_selected.contains(&e.key()))
                        .map(|e| (e.kind, e.path))
                        .collect();
                self.missing_selected.clear();
                if !entries.is_empty() {
                    self.write_folder(folders_edit::FolderEdit::RemoveEntries(entries), None);
                }
            }
            Msg::OpenRow(path) => {
                self.typing = None;
                self.picking = None;
                self.open_row = path;
            }
            Msg::Picked(edit) => {
                self.apply_edit(edit);
                self.picking = None;
            }
            Msg::IconLoaded(icon, png) => self.file_icons.loaded(icon, png),
            Msg::IconsCounted(path, count) => self.file_icons.counted(path, count),

            Msg::Save => self.save(),

            // `update`'s: it needs the context.
            Msg::FilesChanged(_) => {}
            Msg::Edit(edit) => self.apply_edit(edit),
            Msg::Ignored => {}
            Msg::OpenConfigFolder => {
                if let Some(folder) = self.files.settings.parent().filter(|f| f.is_dir()) {
                    y_core::shell::open(folder);
                }
            }
            Msg::EditConfigXml => {
                if self.files.settings.is_file() {
                    y_core::shell::open(&self.files.settings);
                }
            }
        }
    }
}

impl ConfigApp {
    /// The app over `files`, read from them, on `screen` (else the one open
    /// last time). No window: what `create` and the tests share.
    fn open(files: Files, screen: Option<Screen>) -> ConfigApp {
        // Before reading, so that a change made while reading is seen.
        let stamps = files.stamps();
        let last = remembered::screen(&files.settings, PREFS)
            .and_then(|word| Screen::parse(&word))
            .unwrap_or(Screen::General);
        let read = read_settings(&files.settings);
        let folders = folders::load_from(&files.folders);
        ConfigApp {
            draft: read.draft,
            disk: read.disk,
            missing: read.missing,
            settings_warnings: read.warnings,
            folders,
            stamps,
            screen: screen.unwrap_or(last),
            files,
            dirty: false,
            save_error: None,
            warnings_dismissed: false,
            saved: None,
            confirming_reload: false,
            changed_on_disk: false,
            reread: false,
            undo: None,
            typing: None,
            catalog_ui: catalog_view::CatalogUi::default(),
            picking: None,
            file_icons: file_icons::FileIcons::default(),
            dark: false,
            problems: problems::Problems::default(),
            key_edit: favourite_key::KeyEditUi::default(),
            keys_ui: keys_view::KeysUi::default(),
            confirm_trust: None,
            open_row: None,
            folder_states: HashMap::new(),
            checking: HashSet::new(),
            missing_selected: HashSet::new(),
            folder_error: None,
            _clipboard: None,
            window_width: shell::INITIAL_WINDOW.0,
        }
        .with_clipboard()
        .with_problems()
    }

    /// The problem markers computed.
    fn with_problems(mut self) -> Self {
        self.refresh_problems();
        self
    }

    /// What y-plore would say about the settings as they are now.
    fn refresh_problems(&mut self) {
        self.problems = match &self.draft {
            Ok(draft) => problems::Problems::of(draft),
            Err(_) => problems::Problems::default(),
        };
    }

    /// The clipboard flusher, outside the tests (it needs a window station).
    fn with_clipboard(mut self) -> Self {
        if !cfg!(test) {
            self._clipboard = y_core::shell::ClipboardFlusher::start();
        }
        self
    }

    /// Waits, on the thread pool, for either file to change, and returns the
    /// new stamps as a [`Msg::FilesChanged`]; asked again after each one.
    fn watch(&self, context: &ComponentContext<Self>) {
        let files = self.files.clone();
        let seen = self.stamps;
        context.spawn_background(move |cancel| {
            match watch::wait(&files, seen, || cancel.is_cancelled()) {
                Some(stamps) => Msg::FilesChanged(stamps),
                None => Msg::Ignored,
            }
        });
    }

    /// A file's stamp changed. The folders file is read again, always: it is
    /// never held with changes. `y-plore.xml` only if its bytes are not the
    /// ones read or written last (our own save changes its stamp too); then
    /// at once when nothing is pending, else the bar asks (D2).
    fn files_changed(&mut self, stamps: Stamps) {
        if stamps.folders != self.stamps.folders {
            self.folders = folders::load_from(&self.files.folders);
            // A row may have moved: what is open on one closes.
            if self.screen.is_folders() {
                self.picking = None;
            }
        }
        if stamps.settings != self.stamps.settings && on_disk(&self.files.settings) != self.disk {
            if self.dirty {
                self.changed_on_disk = true;
            } else {
                self.reload();
                self.reread = true;
            }
        }
        self.stamps = stamps;
    }

    /// The page of the current screen.
    fn screen_view(&self, draft: &Draft, viewport: Viewport, context: &ViewContext<Self>) -> View {
        let settings = &draft.settings;
        match self.screen {
            Screen::General => {
                simple::general_view(settings, &self.files.settings, viewport, context)
            }
            Screen::Tabs => {
                simple::tabs_view(settings, self.picking, self.pictures(), viewport, context)
            }
            Screen::Sidebar => simple::sidebar_view(settings, viewport, context),
            Screen::FileList => list_view::file_list_view(
                settings,
                list_view::ListContext {
                    problems: &self.problems,
                    typing: &self.typing,
                    picking: self.picking,
                    pictures: self.pictures(),
                },
                viewport,
                context,
            ),
            Screen::Git => git_view::git_view(
                settings,
                git_view::GitContext {
                    problems: &self.problems,
                    typing: &self.typing,
                    picking: self.picking,
                    pictures: self.pictures(),
                },
                viewport,
                context,
            ),
            Screen::Catalog => catalog_view::catalog_view(
                draft,
                catalog_view::CatalogContext {
                    problems: &self.problems,
                    folders: &self.folders.folders,
                    typing: &self.typing,
                    ui: &self.catalog_ui,
                    pictures: self.pictures(),
                },
                viewport,
                context,
            ),
            Screen::OpenWith => open_with_view::open_with_view(
                settings,
                open_with_view::OpenWithContext {
                    problems: &self.problems,
                    typing: &self.typing,
                },
                viewport,
                context,
            ),
            Screen::Marks => marks_view::marks_view(settings, viewport, context),
            Screen::Keys => keys_view::keys_view(draft, &self.problems, viewport, context),
            Screen::Places => places_view::places_view(
                self.folders.folders.places,
                !self.folders.warnings.is_empty(),
                viewport,
                context,
            ),
            Screen::Favourites | Screen::Looks | Screen::GitTrust | Screen::Missing => {
                let with = folders_view::FoldersContext {
                    settings,
                    typing: &self.typing,
                    picking: self.picking,
                    pictures: self.pictures(),
                    open_row: self.open_row.as_deref(),
                    states: &self.folder_states,
                    checking: !self.checking.is_empty(),
                    selected: &self.missing_selected,
                    broken: !self.folders.warnings.is_empty(),
                };
                let folders = &self.folders.folders;
                match self.screen {
                    Screen::Favourites => {
                        folders_view::favourites_view(folders, with, viewport, context)
                    }
                    Screen::Looks => folders_view::looks_view(folders, with, viewport, context),
                    Screen::Missing => folders_view::missing_view(folders, with, viewport, context),
                    _ => folders_view::trust_view(folders, with, viewport, context),
                }
            }
        }
    }

    /// Writes an edit from a screen; only a value that changed makes the file
    /// dirty. What takes something away is kept for Undo first.
    fn apply_edit(&mut self, edit: edit::Edit) {
        let Ok(draft) = &mut self.draft else {
            return;
        };
        // The box being typed in keeps its text; a line that moves or goes
        // takes the box's place with it, and closes what is open on a line.
        let typed = edit.typed();
        let reshapes = edit.reshapes();
        let before = edit
            .undo_label(&draft.settings)
            .map(|label| (label, draft.clone()));
        if edit::apply(draft, edit) {
            self.problems = problems::Problems::of(draft);
            self.dirty = true;
            self.saved = None;
            self.reread = false;
            if let Some((label, draft)) = before {
                self.undo = Some(Undo {
                    label,
                    what: Undone::Settings(Box::new(draft)),
                });
            }
            if typed.is_none() {
                self.typing = None;
            }
        }
        if reshapes {
            self.typing = None;
            self.picking = None;
            self.catalog_ui = catalog_view::CatalogUi::default();
        } else if typed.is_some() {
            self.typing = typed;
        }
    }

    /// Gives back the settings kept by the last edit that took something
    /// away, or writes back the folders file as it was before the last change.
    fn undo(&mut self) {
        match self.undo.take().map(|undo| undo.what) {
            Some(Undone::Settings(draft)) => {
                self.draft = Ok(*draft);
                self.refresh_problems();
                self.dirty = true;
                self.saved = None;
            }
            Some(Undone::Folders(undo)) => {
                self.folder_error = undo.revert(&self.files.folders).err();
                self.folders = folders::load_from(&self.files.folders);
            }
            None => {}
        }
        self.close_editors();
    }

    /// Writes `edit` to `y-plore-folders.xml` at once, and reads the file
    /// again. Typed in `field` as the last write was, its Undo goes back to
    /// before the typing, not one letter.
    fn write_folder(&mut self, edit: folders_edit::FolderEdit, field: Option<edit::TextField>) {
        let same_box = field.is_some() && self.typing.as_ref().map(|(f, _)| *f) == field;
        match folders_edit::write(&self.files.folders, &edit) {
            Ok(Some(mut undo)) => {
                // The open line follows its new folder.
                if let folders_edit::FolderEdit::FavouritePath(from, to)
                | folders_edit::FolderEdit::LookPath(from, to) = &edit
                    && self.open_row.as_deref() == Some(from.as_str())
                {
                    self.open_row = Some(to.trim().replace('/', "\\"));
                }
                if same_box
                    && let Some(Undo {
                        what: Undone::Folders(last),
                        ..
                    }) = &self.undo
                {
                    undo.before = last.before.clone();
                }
                self.undo = Some(Undo {
                    label: edit.label(),
                    what: Undone::Folders(undo),
                });
                self.folder_error = None;
            }
            Ok(None) => self.folder_error = None,
            Err(error) => self.folder_error = Some(error),
        }
        self.folders = folders::load_from(&self.files.folders);
        self.typing = match (field, &edit) {
            (Some(field), folders_edit::FolderEdit::FavouriteName(_, text)) => {
                Some((field, text.clone()))
            }
            _ => None,
        };
    }

    /// The folder dialog; `None` when cancelled.
    fn pick_folder(&self, title: &str, start: Option<&str>) -> Option<String> {
        let start = start.map(Path::new).filter(|path| path.is_dir());
        let options = y_core::dialog::OpenOptions {
            title: Some(title),
            start_folder: start,
            pick_folders: true,
            ..Default::default()
        };
        // The window being clicked is the foreground one.
        let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let picked = y_core::dialog::open_files(Some(owner), &options).ok()?;
        picked
            .into_iter()
            .next()
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// A folder chosen and added to `list`; trusting it asks first.
    fn add_folder(&mut self, list: folders_view::FolderList) {
        use folders_edit::FolderEdit;
        use folders_view::FolderList;
        let title = match list {
            FolderList::Favourites => "Add a favourite",
            FolderList::Looks => "Give a folder a look",
            FolderList::Trust => "Let git run in a folder",
        };
        let Some(path) = self.pick_folder(title, None) else {
            return;
        };
        match list {
            FolderList::Favourites => self.write_folder(FolderEdit::AddFavourite(path), None),
            FolderList::Looks => {
                let look = match &self.draft {
                    Ok(draft) => folders_view::first_look(&draft.settings),
                    Err(_) => return,
                };
                self.write_folder(FolderEdit::AddLook(path, look), None);
            }
            FolderList::Trust => self.confirm_trust = Some(FolderEdit::AddTrust(path, false)),
        }
    }

    /// Another folder chosen for the row of `from`.
    fn change_folder(&mut self, list: folders_view::FolderList, from: &str) {
        use folders_edit::FolderEdit;
        use folders_view::FolderList;
        let Some(path) = self.pick_folder("Choose the folder", Some(from)) else {
            return;
        };
        let edit = match list {
            FolderList::Favourites => FolderEdit::FavouritePath(from.to_owned(), path),
            FolderList::Looks => FolderEdit::LookPath(from.to_owned(), path),
            FolderList::Trust => return,
        };
        self.write_folder(edit, None);
    }

    /// Closes what is open on a line or a field, and forgets what was typed.
    fn close_editors(&mut self) {
        self.typing = None;
        self.picking = None;
        self.catalog_ui = catalog_view::CatalogUi::default();
        self.key_edit = favourite_key::KeyEditUi::default();
        self.keys_ui = keys_view::KeysUi::default();
        self.confirm_trust = None;
        self.open_row = None;
        self.missing_selected.clear();
    }

    /// What draws icons and colours.
    fn pictures(&self) -> pickers::Pictures<'_> {
        pickers::Pictures {
            icons: &self.file_icons,
            base: self.base(),
            dark: self.dark,
        }
    }

    /// The folder relative paths of `y-plore.xml` start from.
    fn base(&self) -> &Path {
        self.files.settings.parent().unwrap_or(Path::new("."))
    }

    /// Settles a message of Icons and colours.
    fn catalog(&mut self, message: catalog_view::CatalogMsg) {
        use catalog_view::{CatalogMsg, ColorEdit, IconEdit};
        let Ok(draft) = &self.draft else {
            return;
        };
        let icons = &draft.settings.catalog.icons;
        match message {
            CatalogMsg::OpenColor(index, shade) => {
                if let Some(original) = draft.settings.catalog.colors.get(index) {
                    self.catalog_ui.color = Some(ColorEdit {
                        index,
                        shade,
                        original: original.clone(),
                    });
                }
            }
            CatalogMsg::CloseColor { revert } => {
                if let Some(open) = self.catalog_ui.color.take()
                    && revert
                {
                    self.apply_edit(edit::Edit::ColorDef(open.index, open.original));
                }
            }
            CatalogMsg::ToggleIcon(index) => {
                let open = self.catalog_ui.icon.is_some_and(|edit| edit.index == index);
                self.catalog_ui.icon = match icons.get(index) {
                    Some(icon) if !open => Some(IconEdit {
                        index,
                        page: match &icon.source {
                            Source::Glyph(glyph) => glyph_page_of(icon_font_glyphs(), Some(*glyph)),
                            Source::File { index, .. } => {
                                (*index).max(0) as usize / catalog_view::FILE_PAGE
                            }
                        },
                    }),
                    _ => None,
                };
            }
            CatalogMsg::Page(page) => {
                if let Some(edit) = &mut self.catalog_ui.icon {
                    edit.page = page;
                }
            }
            CatalogMsg::Browse(index) => {
                let options = y_core::dialog::OpenOptions {
                    title: Some("Choose a file holding icons"),
                    filters: &[
                        (
                            "Icons, programs and libraries",
                            "*.ico;*.exe;*.dll;*.icl;*.cpl",
                        ),
                        ("All files", "*.*"),
                    ],
                    ..Default::default()
                };
                // The window being clicked is the foreground one.
                let owner =
                    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
                if let Ok(picked) = y_core::dialog::open_files(Some(owner), &options)
                    && let Some(path) = picked.into_iter().next()
                {
                    self.apply_edit(edit::Edit::IconFile(
                        index,
                        path.to_string_lossy().into_owned(),
                    ));
                    self.apply_edit(edit::Edit::IconIndex(index, 0));
                    self.typing = None;
                    if let Some(edit) = &mut self.catalog_ui.icon {
                        edit.page = 0;
                    }
                }
            }
        }
    }

    /// Chooses `git.exe` with the file dialog.
    fn browse_git(&mut self) {
        let options = y_core::dialog::OpenOptions {
            title: Some("Choose git.exe"),
            filters: &[("git.exe", "git.exe"), ("Programs", "*.exe")],
            ..Default::default()
        };
        // The window being clicked is the foreground one.
        let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        if let Ok(picked) = y_core::dialog::open_files(Some(owner), &options)
            && let Some(path) = picked.into_iter().next()
        {
            self.apply_edit(edit::Edit::GitProgram(path.to_string_lossy().into_owned()));
            self.typing = None;
        }
    }

    /// Chooses the program of an Open with line or kind of file with the file
    /// dialog, opened in the folder of the one written.
    fn browse_program(&mut self, which: open_with_view::ProgramBox) {
        use open_with_view::ProgramBox;
        let Ok(draft) = &self.draft else {
            return;
        };
        let rules = &draft.settings.open_with;
        let current = match which {
            ProgramBox::Program(index) => rules.get(index),
            ProgramBox::Fallback(kind) => rules.iter().find(|rule| rule.target == kind.target()),
        }
        .map(|rule| rule.program.path.clone())
        .unwrap_or_default();
        let current = std::path::PathBuf::from(current.trim().trim_matches('"'));
        // Only a real path says where to start: a bare name such as y-dit
        // is looked for by Y-Plore, not here.
        let start = if current.is_dir() {
            Some(current)
        } else {
            current
                .parent()
                .filter(|parent| parent.is_dir())
                .map(std::path::Path::to_path_buf)
        };
        let options = y_core::dialog::OpenOptions {
            title: Some("Choose a program"),
            filters: &[
                ("Programs and shortcuts", "*.exe;*.lnk;*.bat;*.cmd"),
                ("All files", "*.*"),
            ],
            start_folder: start.as_deref(),
            ..Default::default()
        };
        // The window being clicked is the foreground one.
        let owner = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let Ok(picked) = y_core::dialog::open_files(Some(owner), &options) else {
            return;
        };
        let Some(path) = picked.into_iter().next() else {
            return;
        };
        let path = path.to_string_lossy().into_owned();
        self.apply_edit(match which {
            ProgramBox::Program(index) => edit::Edit::ProgramPath(index, path),
            ProgramBox::Fallback(kind) => edit::Edit::FallbackPath(kind, path),
        });
        self.typing = None;
    }

    /// Asks the thread pool whether the folders of the folders file that
    /// were never checked are there (each root once, a time limit each).
    fn request_checks(&mut self, context: &ComponentContext<Self>) {
        let folders = &self.folders.folders;
        let all = folders
            .favourites
            .iter()
            .map(|f| &f.path)
            .chain(folders.looks.list.iter().map(|(path, _)| path))
            .chain(folders.trust.0.iter().map(|entry| &entry.path));
        let mut paths: Vec<String> = Vec::new();
        for path in all {
            let key = folders_view::folder_key(path);
            if !self.folder_states.contains_key(&key) && self.checking.insert(key) {
                paths.push(path.clone());
            }
        }
        if paths.is_empty() {
            return;
        }
        context.spawn_background(move |_| {
            let states = folders::check::check(&paths, CHECK_LIMIT);
            Msg::FoldersChecked(paths.into_iter().zip(states).collect())
        });
    }

    /// Asks the thread pool for the icons the screens need that were never
    /// asked for: the catalog's file icons, and the page of the file the icon
    /// picker shows (its count first).
    fn request_icons(&mut self, context: &ComponentContext<Self>) {
        let Ok(draft) = &self.draft else {
            return;
        };
        let base = self.base().to_owned();
        let icons = &draft.settings.catalog.icons;
        let mut wanted: Vec<file_icons::FileIcon> = icons
            .iter()
            .filter_map(|icon| match &icon.source {
                Source::File { path, index } if !path.trim().is_empty() => {
                    Some(file_icons::FileIcon {
                        path: file_icons::resolve(path, &base),
                        index: *index,
                    })
                }
                _ => None,
            })
            .collect();
        let mut to_count = None;
        if self.screen == Screen::Catalog
            && let Some(edit) = self.catalog_ui.icon
            && let Some(Source::File { path, .. }) = icons.get(edit.index).map(|i| &i.source)
            && !path.trim().is_empty()
        {
            let path = file_icons::resolve(path, &base);
            match self.file_icons.count(&path) {
                Some(count) => {
                    let start = edit.page * catalog_view::FILE_PAGE;
                    let end = (start + catalog_view::FILE_PAGE).min(count as usize);
                    wanted.extend((start..end).map(|index| file_icons::FileIcon {
                        path: path.clone(),
                        index: index as i32,
                    }));
                }
                None => to_count = Some(path),
            }
        }
        for icon in wanted {
            if self.file_icons.ask(&icon) {
                context.spawn_background(move |_| {
                    let png = file_icons::load_png(&icon);
                    Msg::IconLoaded(icon, png)
                });
            }
        }
        if let Some(path) = to_count
            && self.file_icons.ask_count(&path)
        {
            context.spawn_background(move |_| {
                let count = file_icons::count(&path);
                Msg::IconsCounted(path, count)
            });
        }
    }

    /// Changes screen and remembers it for the next run.
    fn go(&mut self, screen: Screen) {
        self.close_editors();
        self.screen = screen;
        remembered::keep_screen(&self.files.settings, PREFS, screen.word());
    }

    /// Writes `y-plore.xml`, unless it changed on disk since it was read: then
    /// the bar asks first (D2).
    fn save(&mut self) {
        let Ok(draft) = &self.draft else {
            return;
        };
        if on_disk(&self.files.settings) != self.disk {
            self.changed_on_disk = true;
            return;
        }
        match draft.save(&self.files.settings) {
            Ok(()) => {
                self.disk = on_disk(&self.files.settings);
                self.dirty = false;
                self.missing = false;
                self.save_error = None;
                self.reread = false;
                // No reload request: y-plore watches the file (D3).
                self.saved = Some(ipc::is_running());
            }
            Err(error) => self.save_error = Some(error.to_string()),
        }
    }

    /// Keeps the edits over a `y-plore.xml` changed on disk: the next Save
    /// overwrites what is there now.
    fn keep_mine(&mut self) {
        self.disk = on_disk(&self.files.settings);
        self.changed_on_disk = false;
    }

    /// Reads both files again; what was pending is dropped.
    fn reload(&mut self) {
        let read = read_settings(&self.files.settings);
        self.draft = read.draft;
        self.disk = read.disk;
        self.missing = read.missing;
        self.settings_warnings = read.warnings;
        self.folders = folders::load_from(&self.files.folders);
        self.dirty = false;
        self.save_error = None;
        self.warnings_dismissed = false;
        self.saved = None;
        self.confirming_reload = false;
        self.changed_on_disk = false;
        self.reread = false;
        self.undo = None;
        self.close_editors();
        self.refresh_problems();
        // A file may have changed: its icons are read again.
        self.file_icons.clear();
    }

    /// What y-plore would report about either file.
    fn warnings(&self) -> Vec<String> {
        let mut all = self.settings_warnings.clone();
        all.extend(self.folders.warnings.iter().cloned());
        all
    }

    /// The navigation pane: the two groups, each with its screens in order.
    /// `NavigationView` has no header item in this version of
    /// `windows-reactor`, so a group is an expanded parent that doesn't select
    /// (as in `y-pop-config`); its tag reads as no screen.
    fn nav_items(&self) -> Vec<(String, View)> {
        screens::GROUPS
            .into_iter()
            .map(|(tag, title, symbol, folders)| {
                let children: Vec<(String, View)> = Screen::ALL
                    .into_iter()
                    .filter(|screen| screen.is_folders() == folders)
                    .map(|screen| (screen.word().to_owned(), self.nav_item(screen)))
                    .collect();
                let group: View = NavigationViewItem::new()
                    .tag(tag)
                    .selects_on_invoked(false)
                    .is_expanded(true)
                    .icon(symbol)
                    .content(text::body(title))
                    .keyed_menu_items(ypo_ui::layout::keyed_views(children))
                    .into();
                (tag.to_owned(), group)
            })
            .collect()
    }

    fn nav_item(&self, screen: Screen) -> View {
        NavigationViewItem::new()
            .tag(screen.word())
            .is_selected(screen == self.screen)
            .icon(screens::symbol(screen))
            .content(text::body(match self.problems.count(screen) {
                0 => screens::title(screen).to_owned(),
                _ => format!("{} ⚠", screens::title(screen)),
            }))
            .into()
    }

    fn status(&self, draft: &Draft) -> (String, bool) {
        match &self.save_error {
            Some(error) => (format!("Save failed: {error}"), false),
            None if self.screen.is_folders() && self.folder_error.is_some() => (
                format!(
                    "Not written: {}",
                    self.folder_error.as_deref().unwrap_or_default()
                ),
                false,
            ),
            None if self.changed_on_disk => (
                "y-plore.xml was changed outside the editor while you had unsaved changes"
                    .to_owned(),
                false,
            ),
            None if self.dirty => ("Unsaved changes".to_owned(), true),
            None => match self.saved {
                Some(true) => ("Saved: Y-Plore applies it at once".to_owned(), true),
                Some(false) => (
                    "Saved. Y-Plore isn't running; it'll use these settings when it starts"
                        .to_owned(),
                    true,
                ),
                None if self.reread => (
                    "y-plore.xml was changed on disk and read again".to_owned(),
                    true,
                ),
                None if self.missing => ("No y-plore.xml yet: Save creates it".to_owned(), true),
                None if self.screen.is_folders() => (
                    format!(
                        "Changes on this screen are written at once in {}",
                        folders::FILE_NAME
                    ),
                    true,
                ),
                None => (summary(draft, &self.folders.folders), true),
            },
        }
    }

    /// The bar along the bottom: status, an inline question beside the
    /// buttons, Reload, Save.
    fn bar(
        &self,
        status: &str,
        healthy: bool,
        draft: Option<&Draft>,
        context: &ViewContext<Self>,
    ) -> View {
        let ask = |question: &str, yes: (&str, fn() -> Msg), no: (&str, fn() -> Msg)| -> View {
            let ((yes_label, yes), (no_label, no)) = (yes, no);
            Stack::horizontal(space::S)
                .child("ask", text::body(question))
                .child(
                    "yes",
                    button(yes_label, true, true, context.callback(move |()| yes())),
                )
                .child(
                    "no",
                    button(no_label, false, true, context.callback(move |()| no())),
                )
                .into()
        };
        let extra: Option<View> = if self.changed_on_disk {
            Some(ask(
                "Read it again?",
                ("Reload", || Msg::ReloadConfirmed),
                ("Keep mine", || Msg::KeepMine),
            ))
        } else if self.confirming_reload {
            Some(ask(
                "Discard unsaved changes?",
                ("Discard", || Msg::ReloadConfirmed),
                ("Keep editing", || Msg::ReloadCancelled),
            ))
        } else {
            self.undo.as_ref().map(|undo| {
                Stack::horizontal(space::S)
                    .child("what", text::body(undo.label.clone()))
                    .child(
                        "undo",
                        button("Undo", false, true, context.callback(|()| Msg::Undo)),
                    )
                    .into()
            })
        };

        let detail = format!(
            "{status}\n{}\n{}",
            self.files.settings.display(),
            self.files.folders.display()
        );
        shell::action_bar(
            shell::BarStatus {
                text: status,
                detail: &detail,
                healthy,
                dirty: self.dirty && draft.is_some(),
                save_tooltip: "Rewrites y-plore.xml from these settings. Comments, unknown attributes and entries \
                               Y-Plore can't load are kept; only the layout is regenerated. The first save of a \
                               session keeps the old file as y-plore.xml.bak. The folders screens don't wait for \
                               Save: they write y-plore-folders.xml at once.",
                extra,
                tools: None,
            },
            context.callback(|()| Msg::Reload),
            context.callback(|()| Msg::Save),
        )
    }
}

/// "3 favourites · 2 folder looks · 1 git folder": the status line when
/// nothing's pending.
fn summary(_draft: &Draft, folders: &folders::Folders) -> String {
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!(
        "{} · {} · {}",
        count(folders.favourites.len(), "favourite", "favourites"),
        count(folders.looks.list.len(), "folder look", "folder looks"),
        count(folders.trust.0.len(), "git folder", "git folders"),
    )
}

/// What y-plore would say about the open screen's settings, as edited.
fn screen_problems(found: &[String]) -> View {
    let mut list = Stack::vertical(space::XS).child(
        "title",
        text::strong("Y-Plore would say about these settings"),
    );
    for (at, message) in found.iter().enumerate() {
        list = list.child(at.to_string(), text::caption(format!("⚠ {message}")));
    }
    card().content(list).into()
}

/// The load-warnings banner in y-plore's words: a save keeps what the warnings
/// describe (as comments, or as the attributes written back), so it says what
/// is *wrong*, not what will be lost.
fn warnings_banner(warnings: &[String], on_close: Callback<()>) -> View {
    let count = warnings.len();
    shell::warnings_banner(
        format!(
            "Y-Plore would report {count} problem{}",
            if count == 1 { "" } else { "s" }
        ),
        "Entries Y-Plore can't load are kept in the file as comments, and unknown attributes are written back, so \
         saving loses nothing, but those parts do nothing until they're fixed.",
        warnings,
        on_close,
    )
}

#[cfg(test)]
mod tests;
