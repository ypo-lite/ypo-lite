//! The main window: its state and its messages. No codec is loaded before a
//! picture is asked for, so that an empty window stays small.

use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, SW_SHOW, WM_APPCOMMAND, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_CONTEXTMENU,
    WM_DESTROY, WM_DROPFILES, WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETFOCUS,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WS_CLIPCHILDREN, WS_EX_ACCEPTFILES,
    WS_OVERLAPPEDWINDOW,
};
use y_core::frame::Frame;
use y_core::frame::tip::TabTip;
use y_core::keys::KeyTable;
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::window::{self, WindowHandler, WindowIcons, WindowSpec};
use y_core::{clipboard, font, memory, theme};
use y_explorer::list::control::Typed;
use y_explorer::sidebar::Sidebar;
use y_explorer::startpage::TileMenu;
use y_explorer::win_msgs::{WM_START_MENU, WM_START_OPEN};
use y_view::backdrop::Backdrop;
use y_view::command::{self, Command};
use y_view::config::{self, Background, Config, TabMode, Transparency};
use y_view::current::CurrentTab;
use y_view::decode::{Reply, Setting};
use y_view::folder::{Kinds, Show, Sort};
use y_view::ipc::{self, CLASS};
use y_view::orientation::Orientation;
use y_view::pages::{Page, Pages};
use y_view::status;
use y_view::view::View;
use y_view::walk::Step;

use super::chrome;
use super::files::Files;
use super::fullscreen::Before;
use super::gallery::Gallery;
use super::looking::Pointer;
use super::menu::{self, Checked};
use super::messages::{
    WM_CHOSEN, WM_DECODED, WM_FOLDER_CHANGED, WM_GO_FOLDER, WM_LISTED, WM_OPEN_FIRST, WM_PATH_KIND,
    WM_RESTORE, WM_SIDE_OPEN_TAB, WM_TAB_CHOSEN, WM_TAKE_TAB, WM_THUMB, WM_VIEW_CHOSEN,
    WM_VIEW_CLOSED, WM_ZOOM_CHOSEN,
};
use super::paint::{self, Placed, Scene};
use super::pasting::Pasting;
use super::probe::{Answer, Probe, Then};
use super::reading::{FOLDER_TIMER, Reading};
use super::renaming::Renaming;
use super::session::Keeping;
use super::shown::Shown;
use super::side::folder_menu;
use super::start::Start as StartShown;
use super::toolbar::Toolbar;
use super::viewing::{ViewButton, ViewChoices};
use super::zooming::ZoomChoices;
use y_view::pasted::{self, Held};
use y_view::session::{Folders, Keeper, Restored};

pub(super) const TITLE: &str = "Y-View";
/// Side of a square of the checkerboard, at 96 DPI.
const SQUARE: i32 = 8;

/// What the program was started for.
pub enum Start {
    Empty,
    Open(PathBuf),
    /// A tab moved out of another window, and where to put this one: left,
    /// top, width, height.
    Tab(Box<Page>, [i32; 4]),
}

impl Start {
    pub fn from_args(args: impl Iterator<Item = OsString>) -> Start {
        let args: Vec<OsString> = args.collect();
        match args.as_slice() {
            [] => Start::Empty,
            [flag, tab, place @ ..] if flag == "--tab" => {
                let number = |i: usize| place.get(i)?.to_str()?.parse().ok();
                let page = tab.to_str().and_then(Page::decode).unwrap_or_default();
                let area = (|| Some([number(0)?, number(1)?, number(2)?, number(3)?]))();
                let area = area.unwrap_or([CW_USEDEFAULT, CW_USEDEFAULT, 1100, 720]);
                Start::Tab(Box::new(page), area)
            }
            [file, ..] => Start::Open(file.into()),
        }
    }
}

pub(super) struct App {
    pub(super) config: Config,
    pub(super) dark: bool,
    pub(super) shown: Shown,
    /// The tab shown.
    pub(super) tab: CurrentTab,
    /// The folder of the current file, read and followed.
    pub(super) reading: Reading,
    /// What went wrong with the settings.
    pub(super) warnings: Vec<String>,
    /// The window is being moved or resized by hand.
    sizing: bool,
    pub(super) pointer: Pointer,
    /// While the window covers the screen: where it was.
    pub(super) full: Option<Before>,
    pub(super) gallery: Gallery,
    /// The title bar, with its tabs.
    pub(super) frame: Frame,
    pub(super) pages: Pages,
    pub(super) tip: Option<TabTip>,
    /// Beside the grid, from the first time it shows one.
    pub(super) side: Option<Sidebar>,
    /// The page of places of a tab on no folder.
    pub(super) start: StartShown,
    pub(super) toolbar: Toolbar,
    /// Deleting, renaming, copying.
    pub(super) files: Files,
    /// Pictures from the clipboard, not saved yet.
    pub(super) pasting: Pasting,
    /// The box of F2, while it is open.
    pub(super) renaming: Option<Renaming>,
    /// The session: what the window keeps on disk.
    pub(super) keeping: Keeping,
    /// Paths the disk is being asked about.
    pub(super) probe: Probe,
    /// In the status bar, while browsing.
    pub(super) view_button: ViewButton,
    /// The letters typed to jump to a name of the grid.
    pub(super) typed: Typed,
    pub(super) keys: Rc<KeyTable<Command>>,
}

/// Opens the window for `start`, until it is closed; or hands the file to the
/// window already open, if the settings say so.
///
/// # Errors
///
/// The window cannot be made, or its message loop fails.
pub fn run(start: Start) -> windows::core::Result<()> {
    let (config, warnings) = config::load();
    if let Start::Open(path) = &start
        && config.open_in_tab
        && chrome::hand_over(path)
    {
        return Ok(());
    }
    let mut start = start;
    // Before there is a window: the one giving the tab waits until this process
    // says it has the picture, or ends. A window without it would keep it
    // waiting.
    let folders = Folders::ours();
    let held = match &mut start {
        Start::Tab(page, _) => match pasted::copy_for(&folders.pictures(), page) {
            Ok(held) => held,
            Err(_) => return Ok(()),
        },
        _ => None,
    };
    let restored = restored(&start, &config, &folders);
    let waiting = !matches!(start, Start::Empty) || !restored.tabs.is_empty();
    chrome::init();
    let app = App {
        tab: CurrentTab::new(config.sort),
        reading: Reading::default(),
        dark: is_dark(config.background),
        frame: Frame::new(),
        pages: Pages::default(),
        tip: None,
        side: None,
        start: StartShown::waiting(waiting),
        toolbar: Toolbar::default(),
        view_button: ViewButton::default(),
        files: Files::default(),
        pasting: Pasting::default(),
        renaming: None,
        keeping: Keeping::new(folders),
        probe: Probe::default(),
        typed: Typed::default(),
        keys: Rc::new(command::key_table(&config.keys).0),
        config,
        shown: Shown::default(),
        warnings,
        sizing: false,
        pointer: Pointer::default(),
        full: None,
        gallery: Gallery::default(),
    };
    let (position, size) = match &start {
        Start::Tab(_, [x, y, w, h]) => ((*x, *y), (*w, *h)),
        _ => ((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 720)),
    };
    let spec = WindowSpec::new(CLASS, TITLE)
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WS_EX_ACCEPTFILES)
        .with_icons(WindowIcons {
            large: Some(app_icon_or_stock(IconSize::Large)),
            small: Some(app_icon_or_stock(IconSize::Small)),
        })
        .with_bounds(position, size);
    let hwnd = window::create(&spec, Box::new(app))?;
    window::show(hwnd, SW_SHOW);
    // Once the window has its size. The session first: what follows is added
    // to its tabs.
    let _ = window::post_box(hwnd, WM_RESTORE, WPARAM(0), restored);
    match start {
        Start::Empty => {}
        Start::Open(file) => {
            let _ = window::post_box(hwnd, WM_OPEN_FIRST, WPARAM(0), file);
        }
        Start::Tab(page, _) => {
            let _ = window::post_box(hwnd, WM_TAKE_TAB, WPARAM(0), (*page, held));
        }
    }
    // Once, as `y_core::app` does: the pages of start-up are not read again.
    // A failure only leaves them resident.
    let _ = memory::trim_working_set();
    window::run_message_loop()
}

/// What the window has from the session: a tab moved out of another window
/// has none.
fn restored(start: &Start, config: &Config, folders: &Folders) -> Restored {
    let with_file = match start {
        Start::Tab(..) => {
            return Restored {
                keeper: Keeper::other(folders.clone()),
                tabs: Vec::new(),
                active: 0,
                warning: None,
            };
        }
        Start::Open(_) => Some(config.with_file),
        Start::Empty => None,
    };
    Keeper::start(folders.clone(), config.restore_session, with_file)
}

fn is_dark(background: Background) -> bool {
    match background {
        Background::System => theme::is_dark(),
        Background::Dark => true,
        Background::Light => false,
    }
}

impl App {
    /// The status bar is part of the frame a full screen is without.
    pub(super) fn bar(&self) -> bool {
        self.config.status_bar && self.full.is_none()
    }

    /// The pixels there are for a picture.
    pub(super) fn room(&self, hwnd: HWND) -> (u32, u32) {
        let (width, height) = paint::room(hwnd, self.top(), self.bar());
        let (left, right, bottom) = self.strip_insets(hwnd);
        (
            width.saturating_sub((left + right) as u32),
            height.saturating_sub(bottom as u32),
        )
    }

    /// What a picture fitted in the window is decoded for.
    pub(super) fn setting(&self, hwnd: HWND) -> Setting {
        let backdrop = match self.config.transparency {
            Transparency::Checkerboard => {
                Backdrop::Checkerboard(font::scale(SQUARE, window::dpi(hwnd)) as u32)
            }
            Transparency::Plain => Backdrop::Plain(paint::greys(self.dark).back),
        };
        Setting {
            room: self.room(hwnd),
            backdrop,
            depth: self.config.depth,
            turn: Orientation::default(),
            part: None,
        }
    }

    /// The picture on screen and where it goes: as it is looked at once it
    /// is the one asked for, else fitted.
    fn placed(&self, hwnd: HWND) -> Option<Placed<'_>> {
        let picture = self.shown.ahead.picture.as_deref()?;
        let current = self.tab.walk.current() == Some(picture.file.as_path());
        let view = if current && picture.turn == self.tab.turn {
            self.tab.view
        } else {
            View::default()
        };
        // Only a zoomed picture has one: the current one, with a part asked.
        let under = self
            .tab
            .part
            .filter(|_| current)
            .and_then(|_| self.under(self.setting(hwnd)))
            .and_then(|under| self.shown.ahead.held(&picture.file, under));
        Some(Placed {
            picture,
            under,
            layout: view.layout(picture.natural, self.room(hwnd)),
            smooth: self.config.smooth,
        })
    }

    fn draw(&mut self, hwnd: HWND, hdc: HDC) {
        if self.full.is_none() {
            let (width, _) = window::client_size(hwnd);
            self.frame.paint_strip(hwnd, hdc, width);
        }
        let mut lines = vec![match &self.shown.ahead.error {
            Some(error) => error.clone(),
            None if self.tab.browsing && !self.tab.walk.filter().is_empty() => {
                "No name matches the filter".to_string()
            }
            None if self.tab.browsing && self.config.show.kinds == Kinds::Pictures => {
                "No pictures in this folder".to_string()
            }
            None if self.tab.browsing => "Nothing in this folder".to_string(),
            None if self.tab.walk.current().is_some() => "Reading\u{2026}".to_string(),
            // The start page has the room.
            None => String::new(),
        }];
        lines.extend(self.warnings.iter().cloned());
        let status = self.bar().then(|| self.status(hwnd));
        let scene = Scene {
            dark: self.dark,
            picture: self.placed(hwnd),
            shelf: self.shelf(hwnd),
            beside: {
                let (left, right, _) = self.strip_insets(hwnd);
                (left, right)
            },
            lines: &lines,
            status: status.as_deref(),
            status_taken: self
                .view_button_area(hwnd)
                .map_or(0, |area| area.right - area.left),
        };
        let left = self.side_width(hwnd);
        paint::draw(hwnd, hdc, (left, self.top()), &scene);
        self.paint_view_button(hwnd, hdc);
        self.paint_toolbar(hwnd, hdc);
        if let Some(side) = self.side.as_mut().filter(|_| left > 0) {
            side.paint(hdc);
        }
    }

    fn status(&self, hwnd: HWND) -> String {
        // The start page hides the lines that would say it.
        if self.start_wanted() {
            return self.warnings.join("  \u{b7}  ");
        }
        let place = self.tab.walk.position();
        if self.tab.browsing {
            let name = self.tab.walk.name();
            return place.map_or_else(
                || name.clone(),
                |(at, of)| format!("{name}  \u{b7}  {at} / {of}"),
            );
        }
        let Some(placed) = self.placed(hwnd) else {
            return place.map_or_else(String::new, |(at, of)| format!("{at} / {of}"));
        };
        let picture = placed.picture;
        // The picture shown may still be the one before the current file.
        let name = picture.file.file_name().unwrap_or_default();
        let name = match self.tab.walk.unsaved_name() {
            Some(unsaved) if self.tab.walk.current() == Some(picture.file.as_path()) => {
                unsaved.into()
            }
            _ => name.to_string_lossy(),
        };
        let mut line = status::line(&name, picture.natural, picture.bytes, place);
        if let Some(warning) = self.warnings.first() {
            line = format!("{line}  \u{b7}  {warning}");
        }
        line
    }

    pub(super) fn run_command(&mut self, hwnd: HWND, command: Command) {
        match command {
            Command::Start => self.go_start(hwnd),
            Command::Go(step) if self.tab.browsing => self.select_step(hwnd, step),
            Command::Go(step) => self.go(hwnd, step),
            Command::GoBack => self.go_back(hwnd),
            Command::GoForward => self.go_forward(hwnd),
            Command::GoUp => self.go_up(hwnd),
            Command::Show(kinds) => {
                let show = self.config.show;
                self.set_show(hwnd, Show { kinds, ..show });
            }
            Command::HiddenFiles => {
                let mut show = self.config.show;
                show.hidden = !show.hidden;
                self.set_show(hwnd, show);
            }
            Command::Arrow(dx, dy) => self.arrow(hwnd, (dx, dy)),
            Command::ZoomIn => self.zoom_step(hwnd, true, None),
            Command::ZoomOut => self.zoom_step(hwnd, false, None),
            Command::Look(mode) => self.set_mode(hwnd, mode),
            Command::KeepZoom => {
                self.remember(hwnd, |config| config.keep_zoom = !config.keep_zoom);
            }
            Command::Smooth => {
                self.remember(hwnd, |config| config.smooth = !config.smooth);
            }
            Command::Turn(by) => self.turn(hwnd, by),
            Command::FullScreen => self.toggle_full_screen(hwnd),
            Command::Browse => self.toggle_browse(hwnd),
            Command::Open if self.tab.browsing => self.open_selected(hwnd, false),
            Command::Open => self.toggle_browse(hwnd),
            Command::OpenNewTab => self.open_selected(hwnd, true),
            Command::StripSide(side) => self.set_strip_side(hwnd, side),
            Command::PinTab => self.toggle_pin(hwnd, self.pages.active()),
            Command::ViewMenu => self.open_view_popup(hwnd, true),
            Command::Filter => self.focus_filter(hwnd),
            Command::TypePath => self.type_path(hwnd),
            Command::Names => self.set_names(hwnd, !self.names_shown()),
            Command::Delete => self.delete(hwnd, false),
            Command::DeletePermanently => self.delete(hwnd, true),
            Command::Rename => self.begin_rename(hwnd),
            Command::Copy => self.copy_file(hwnd),
            Command::CopyPicture => self.copy_picture(hwnd),
            Command::CopyPath => self.copy_path(hwnd),
            Command::PastePicture => self.paste_picture(hwnd),
            Command::SavePicture => self.save_picture(hwnd),
            Command::ShowInExplorer => self.show_in_explorer(),
            Command::ShowInPlore => self.show_in_plore(hwnd),
            Command::OpenWith => self.open_with(hwnd),
            Command::Properties => self.properties(hwnd),
            Command::Strip => {
                self.remember(hwnd, |config| config.strip = !config.strip);
                self.follow(hwnd);
                self.request_thumbs(hwnd);
            }
            Command::Page(by) if self.tab.browsing => self.select_page(hwnd, by),
            Command::Page(by) => {
                let step = if by < 0 { Step::Previous } else { Step::Next };
                self.go(hwnd, step);
            }
            Command::Escape if self.one_browser() && self.tab.browsing => {
                if !self.back_to_picture(hwnd) {
                    self.close_tab(hwnd, self.pages.active());
                }
            }
            Command::Escape if self.tab.browsing && self.tab.walk.picture().is_some() => {
                self.toggle_browse(hwnd);
            }
            Command::Escape if self.full.is_some() => self.toggle_full_screen(hwnd),
            // Then the tab; the window goes with the last one.
            Command::Escape => self.close_tab(hwnd, self.pages.active()),
            Command::SortBy(key) => {
                let sort = self.tab.walk.sort();
                self.resort(hwnd, Sort { key, ..sort });
            }
            Command::Descending => {
                let mut sort = self.tab.walk.sort();
                sort.descending = !sort.descending;
                self.resort(hwnd, sort);
            }
            Command::ReadAhead(ahead) => self.set_read_ahead(hwnd, ahead),
            Command::Depth(depth) => self.set_depth(hwnd, depth),
            Command::Underlay(underlay) => self.set_underlay(hwnd, underlay),
            Command::StatusBar => {
                self.remember(hwnd, |config| config.status_bar = !config.status_bar);
            }
            Command::Sidebar => {
                // It is only beside the grid: nothing to see elsewhere.
                if self.tab.browsing || self.start_wanted() {
                    self.remember(hwnd, |config| config.sidebar = !config.sidebar);
                    self.follow(hwnd);
                    self.request_thumbs(hwnd);
                }
            }
            Command::Settings => self.open_settings(hwnd),
            Command::NewTab => self.new_tab(hwnd),
            Command::CloseTab => self.close_tab(hwnd, self.pages.active()),
            Command::NextTab(by) => self.next_tab(hwnd, by),
            Command::OneBrowser => {
                let tabs = match self.config.tabs {
                    TabMode::Browsers => TabMode::OneBrowser,
                    TabMode::OneBrowser => TabMode::Browsers,
                };
                self.remember(hwnd, |config| config.tabs = tabs);
            }
            Command::OpenInTab => {
                self.remember(hwnd, |config| config.open_in_tab = !config.open_in_tab);
            }
            // Asked, not destroyed: a file operation may refuse.
            Command::Close => window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)),
        }
    }

    fn context_menu(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = window::lparam_point(lparam);
        // (-1, -1) is the menu key: no pointer to open at.
        let at = if (x, y) == (-1, -1) {
            window::to_screen(hwnd, POINT::default())
        } else {
            let at = POINT { x, y };
            self.choose_under(hwnd, at);
            at
        };
        self.menu_at(hwnd, at);
    }

    /// What the menus show as chosen.
    pub(super) fn checked(&self, hwnd: HWND) -> Checked {
        Checked {
            dark: self.dark,
            show: self.config.show,
            keys: Rc::clone(&self.keys),
            sidebar: self.config.sidebar,
            sort: self.tab.walk.sort(),
            ahead: self.config.ahead,
            depth: self.config.depth,
            mode: self.tab.view.mode,
            picture: self.natural().map(|natural| (natural, self.room(hwnd))),
            keep_zoom: self.config.keep_zoom,
            smooth: self.config.smooth,
            underlay: self.config.underlay,
            full: self.full.is_some(),
            status_bar: self.config.status_bar,
            names: self.names_shown(),
            plore: super::files::plore().is_some(),
            strip: self.config.strip,
            browsing: self.tab.browsing,
            one_browser: self.one_browser(),
            strip_side: self.config.strip_side,
            pinned: self
                .pages
                .get(self.pages.active())
                .is_some_and(|page| page.pinned),
            open_in_tab: self.config.open_in_tab,
        }
    }

    /// The menu, at a point of the screen.
    pub(super) fn menu_at(&self, hwnd: HWND, at: POINT) {
        let checked = self.checked(hwnd);
        window::defer(move || {
            if let Some(command) = menu::track(hwnd, at, checked) {
                let id = menu::id(command) as usize;
                window::post(hwnd, WM_CHOSEN, WPARAM(id), LPARAM(0));
            }
        });
    }

    pub(super) fn follow_system_theme(&mut self, hwnd: HWND) {
        let dark = is_dark(self.config.background);
        // The frame has taken Windows' look: ours may be another.
        self.frame.set_dark(hwnd, dark);
        self.recolour_side();
        self.recolour_start();
        self.recolour_filter();
        self.recolour_path();
        if dark != self.dark {
            self.dark = dark;
            // What shows through a picture may have changed with it.
            self.request(hwnd);
            window::invalidate(hwnd, None);
        }
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if let Some(result) = self.rename_message(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        if let Some(result) = self.files_message(hwnd, msg, lparam) {
            return Some(result);
        }
        // The files' messages come first: a running file operation refuses a close
        // before any question is asked.
        if let Some(result) = self.pasting_message(hwnd, msg, lparam) {
            return Some(result);
        }
        if let Some(result) = self.session_message(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        // Before the filter box, which takes any edit's colours.
        if let Some(result) = self.path_message(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        if let Some(result) = self.filter_message(hwnd, msg, wparam) {
            return Some(result);
        }
        if let Some(result) = self.view_button_message(hwnd, msg, lparam) {
            return Some(result);
        }
        if let Some(result) = self.toolbar_message(hwnd, msg, lparam) {
            return Some(result);
        }
        if let Some(result) = self.side_message(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        if let Some(result) = self.chrome_message(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_PAINT => window::paint(hwnd, |hdc| self.draw(hwnd, hdc)),
            // All of it is painted: erasing first would blink.
            WM_ERASEBKGND => return Some(LRESULT(1)),
            // While sized by hand the picture is only stretched.
            WM_SIZE if self.sizing => {
                self.sync_panes(hwnd);
                window::invalidate(hwnd, None);
            }
            WM_SIZE => {
                self.request(hwnd);
                window::invalidate(hwnd, None);
            }
            WM_ENTERSIZEMOVE => self.sizing = true,
            WM_EXITSIZEMOVE => {
                self.sizing = false;
                self.request(hwnd);
            }
            // The start page takes the keys back from the window.
            WM_SETFOCUS => self.focus_start(),
            WM_START_OPEN => {
                // SAFETY: posted by the start page with a `String`, taken once.
                let path = unsafe { window::take_box::<String>(lparam) };
                if wparam.0 & 1 == 0 {
                    self.open_place(hwnd, &path);
                } else {
                    self.open_folder_tab(hwnd, *path);
                }
            }
            WM_START_MENU => {
                // SAFETY: posted by the start page with a `TileMenu`, taken once.
                let tile = unsafe { window::take_box::<TileMenu>(lparam) };
                let at = POINT {
                    x: tile.at.0,
                    y: tile.at.1,
                };
                folder_menu(hwnd, tile.path, at, self.dark);
            }
            WM_SETTINGCHANGE => self.follow_system_theme(hwnd),
            // A letter of a name: `WM_CHAR` follows.
            WM_KEYDOWN if self.is_typing(wparam.0 as u16) => return None,
            WM_CHAR => self.type_ahead(hwnd, wparam.0),
            WM_KEYDOWN => {
                let command = menu::of_key(&self.keys, wparam.0 as u16)?;
                let on_side = self.side.as_ref().is_some_and(Sidebar::is_active);
                if on_side
                    && matches!(
                        command,
                        Command::Delete | Command::DeletePermanently | Command::Rename
                    )
                {
                    return None;
                }
                self.run_command(hwnd, command);
            }
            // A key with Alt: ours only if `<keys>` gives it to a command.
            WM_SYSKEYDOWN => {
                let command = menu::of_key(&self.keys, wparam.0 as u16)?;
                self.run_command(hwnd, command);
            }
            WM_CONTEXTMENU => self.context_menu(hwnd, lparam),
            WM_MOUSEWHEEL => self.wheel(hwnd, wparam, lparam),
            WM_LBUTTONDOWN => self.button_down(hwnd, lparam),
            WM_MOUSEMOVE => self.mouse_move(hwnd, lparam),
            WM_LBUTTONUP => self.button_up(hwnd),
            WM_CAPTURECHANGED => self.capture_lost(hwnd),
            WM_MOUSELEAVE => {
                self.leave_bar(hwnd);
                self.leave_toolbar(hwnd);
                self.leave_view_button(hwnd);
            }
            // The mouse's back and forward buttons.
            WM_APPCOMMAND => {
                match window::hiword(lparam.0 as usize) & 0x0FFF {
                    1 => self.go_back(hwnd),
                    2 => self.go_forward(hwnd),
                    _ => return None,
                }
                return Some(LRESULT(1));
            }
            WM_VIEW_CHOSEN => {
                // SAFETY: posted by the View popup with a `ViewChoices`.
                let chosen = unsafe { window::take_box::<ViewChoices>(lparam) };
                self.apply_view(hwnd, *chosen);
            }
            WM_ZOOM_CHOSEN => {
                // SAFETY: posted by the zoom popup with a `ZoomChoices`.
                let chosen = unsafe { window::take_box::<ZoomChoices>(lparam) };
                self.apply_zoom(hwnd, *chosen);
            }
            WM_VIEW_CLOSED => self.view_popup_closed(hwnd),
            WM_GO_FOLDER => {
                // SAFETY: posted by the toolbar's menu with a `PathBuf`.
                let folder = unsafe { window::take_box::<PathBuf>(lparam) };
                self.open_dir(hwnd, &folder);
            }
            WM_CHOSEN => {
                self.run_command(hwnd, menu::of_id(wparam.0 as u32)?);
            }
            WM_DROPFILES => {
                let files = clipboard::dropped_files(wparam.0);
                self.open_files(hwnd, &files);
            }
            WM_TAB_CHOSEN => self.tab_chosen(hwnd, wparam.0),
            WM_SIDE_OPEN_TAB => {
                // SAFETY: posted by the sidebar's menu with a `String`.
                let path = unsafe { window::take_box::<String>(lparam) };
                self.open_folder_tab(hwnd, *path);
            }
            WM_TAKE_TAB => {
                // SAFETY: posted by `run` with a `Page` and its file, taken
                // once.
                let tab = unsafe { window::take_box::<(Page, Option<Held>)>(lparam) };
                self.start.arrived();
                let (page, held) = *tab;
                self.take_page(hwnd, page, held);
            }
            WM_OPEN_FIRST => {
                // SAFETY: posted by `run` with a `PathBuf`, taken once.
                let file = unsafe { window::take_box::<PathBuf>(lparam) };
                // The start page stays away until the answer is here.
                self.ask_disk(hwnd, *file, Then::InTab);
            }
            WM_PATH_KIND => {
                // SAFETY: posted by `ask_disk`'s thread with an `Answer`.
                let answer = unsafe { window::take_box::<Answer>(lparam) };
                self.disk_answered(hwnd, *answer);
            }
            WM_DECODED => {
                // SAFETY: posted by the decoder with a `Reply`, taken once.
                let reply = unsafe { window::take_box::<Reply>(lparam) };
                if self.shown.ahead.receive(*reply) {
                    // Its size is known now: a kept zoom can be asked for.
                    self.request(hwnd);
                }
            }
            WM_THUMB => {
                // SAFETY: posted by the thumbnails' decoder, taken once.
                let reply = unsafe { window::take_box::<Reply>(lparam) };
                self.thumb_read(hwnd, *reply);
            }
            WM_LISTED => self.listed(hwnd, wparam, lparam),
            WM_FOLDER_CHANGED => self.folder_changed(hwnd),
            WM_TIMER if wparam.0 == FOLDER_TIMER => self.reread(hwnd),
            WM_DESTROY => window::quit(0),
            // The settings app has saved.
            m if m == ipc::reload_message() => self.reload_settings(hwnd),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
