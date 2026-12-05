//! Git in a window (`docs/design/git-plan.md`): the look at the folder shown
//! (on a worker), what the status bar says of it, `Ctrl+G`, the menu's
//! entries and the trust dialog. What is decided is in `y_plore::vcs`
//! (`session`, `ask`); this asks and shows. While a repository is shown, it is
//! watched and read again after its changes, as `refresh` paces them. The git
//! panel ([`crate::ui::gitpanel`]) shows the same.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, KillTimer, PostMessageW, SetTimer};
use y_core::window::{self, client_size, post_box, take_box};
use y_plore::folders;
use y_plore::model::tabs::ViewMemory;
use y_plore::msgs::{
    WM_FAVOURITE_DONE, WM_GIT_ANSWER, WM_GIT_CHANGED, WM_GIT_LOCATED, WM_GIT_LOOKED,
    WM_GIT_PROPOSAL, WM_GIT_READING,
};
use y_plore::settings::git::Change;
use y_plore::shell::treewatch::TreeWatcher;
use y_plore::state::Pane;
use y_plore::vcs::ask::{self, Proposal};
use y_plore::vcs::marks::RowStates;
use y_plore::vcs::panel;
use y_plore::vcs::refresh::{self, Pace};
use y_plore::vcs::session::{self, Looked, Request, Seen, Toggle, Turns};

use crate::ui::contextmenu::GitMenu;
use crate::ui::gitdialog::{self, Answer};
use crate::ui::gitpanel::{self, GitPanel};
use crate::ui::toplevel;
use crate::ui::view::Event as ViewEvent;

use super::side::command_menu;
use super::{App, GIT_TIMER};

/// The least the file list keeps beside the panel, in device-independent
/// pixels: the panel gives way first.
const LIST_KEEPS: i32 = 240;
/// The sidebar menu's "Copy path", which the panel's menu uses.
const COPY_PATH: u32 = 7;

/// What a window keeps of git.
#[derive(Default)]
pub(super) struct GitPane {
    /// What git is in the folder shown, as far as known.
    seen: Seen,
    turns: Turns,
    /// The look running was asked for under settings since changed.
    stale: bool,
    /// A trust question is being prepared or asked: one at a time.
    asking: bool,
    /// How soon the repository is read again, and which one that is about.
    pace: Pace,
    paced: String,
    /// A repository's git folder when it is elsewhere: its root, the folder.
    elsewhere: Option<(String, PathBuf)>,
    watch: Option<Watch>,
    /// The panel, made when first shown; whether the user has it open, and
    /// the width wanted for it, in device-independent pixels.
    panel: Option<GitPanel>,
    open: bool,
    width: u16,
}

impl GitPane {
    /// With the panel as `pane` keeps it.
    pub(super) fn new(pane: Pane) -> Self {
        Self {
            open: pane.git_shown,
            width: pane.git_width,
            ..Self::default()
        }
    }

    /// `pane` with the panel as it is now.
    pub(super) fn kept(&self, pane: Pane) -> Pane {
        Pane {
            git_shown: self.open,
            git_width: self.width,
            ..pane
        }
    }

    /// Whether the repository shown is watched.
    pub(super) fn watching(&self) -> bool {
        self.watch.is_some()
    }
}

/// What is watched of the repository shown.
struct Watch {
    root: String,
    elsewhere: Option<PathBuf>,
    /// They watch until dropped.
    _watchers: Vec<TreeWatcher>,
}

impl Watch {
    /// Watches the repository at `root`, and its git folder if `elsewhere`:
    /// `window` is told with [`WM_GIT_CHANGED`].
    fn new(window: HWND, root: String, elsewhere: Option<PathBuf>) -> Self {
        let window = window.0 as isize;
        let start = |folder: &str, git_folder: bool| {
            TreeWatcher::start(
                folder,
                move |path, modified| refresh::wakes(path, modified, git_folder),
                move || {
                    // SAFETY: a post to our window; one gone takes nothing.
                    let _ = unsafe {
                        PostMessageW(
                            Some(HWND(window as _)),
                            WM_GIT_CHANGED,
                            WPARAM(0),
                            LPARAM(0),
                        )
                    };
                },
            )
        };
        let own = start(&root, false);
        let other = elsewhere
            .as_deref()
            .and_then(|folder| start(&folder.to_string_lossy(), true));
        Self {
            _watchers: own.into_iter().chain(other).collect(),
            root,
            elsewhere,
        }
    }
}

/// What a look's worker posts in [`WM_GIT_LOOKED`].
struct Answered {
    folder: String,
    looked: Looked,
}

/// What the dialog's closure posts in [`WM_GIT_ANSWER`].
struct Chosen {
    proposal: Proposal,
    parent: Option<String>,
    answer: Option<Answer>,
}

impl App {
    /// What the status bar adds.
    pub(super) fn git_text(&self) -> Option<String> {
        self.git.seen.status_text()
    }

    /// Looks again at git for the folder shown: after every listing asked
    /// for, a choice, or new settings. Returns at once.
    pub(super) fn git_look(&mut self, hwnd: HWND) {
        let folder = self.tabs.active().location();
        // What is known of this repository stays while it is read again.
        if !self.settings.git.enabled || !self.git.seen.covers(folder) {
            self.git.seen = Seen::Outside;
        }
        // The start page is in no repository: nothing is read.
        if y_plore::model::is_start(folder) {
            self.git_rows(hwnd);
            self.git_panel_show();
            return;
        }
        self.git_rows(hwnd);
        if self.settings.git.enabled && self.git.turns.want() {
            self.git_start(hwnd);
        }
        self.git_panel_show();
    }

    /// Gives the list what is known of its rows: only a status read has any;
    /// and the badges they take. After every change of what is seen, of the
    /// folder shown, or of the badges' settings. What is watched follows too.
    pub(super) fn git_rows(&mut self, hwnd: HWND) {
        self.git_watch(hwnd);
        let Some(view) = &mut self.view else { return };
        view.set_badges(self.settings.git.badges());
        view.set_deleted(self.settings.git.deleted_rows());
        let rows = match &self.git.seen {
            Seen::Ready { root, status } if self.settings.git.marks_the_list() => {
                RowStates::new(root, &view.dir(), status.clone())
            }
            _ => None,
        };
        view.set_git(rows);
        self.git_panel_show();
    }

    /// The settings of git changed: what was seen under the old ones goes (a
    /// status read before trust was removed must not stay), and a look under
    /// the new ones follows.
    pub(super) fn git_forget(&mut self, hwnd: HWND) {
        self.git.seen = Seen::Outside;
        self.git.stale = self.git.turns.busy();
        self.git_look(hwnd);
    }

    /// Watches the repository git is shown for, and nothing else.
    fn git_watch(&mut self, hwnd: HWND) {
        let root = match &self.git.seen {
            Seen::Reading { root } | Seen::Ready { root, .. } | Seen::Failed { root, .. } => root,
            _ => {
                self.git.watch = None;
                return;
            }
        };
        if self.git.paced != *root {
            self.git.paced = root.clone();
            self.git.pace = Pace::default();
        }
        let elsewhere = self
            .git
            .elsewhere
            .as_ref()
            .filter(|(of, _)| of == root)
            .map(|(_, folder)| folder.clone());
        let same = self
            .git
            .watch
            .as_ref()
            .is_some_and(|watch| watch.root == *root && watch.elsewhere == elsewhere);
        if !same {
            self.git.watch = Some(Watch::new(hwnd, root.clone(), elsewhere));
        }
    }

    /// [`WM_GIT_CHANGED`]: a read follows once the changes have stopped.
    pub(super) fn on_git_changed(&mut self, hwnd: HWND) {
        if self.git.watching() {
            self.git.pace.changed(Instant::now());
            self.git_schedule(hwnd);
        }
    }

    /// Sets the timer for the read the changes ask for, if any. While a look
    /// runs, its end does this.
    pub(super) fn git_schedule(&mut self, hwnd: HWND) {
        if self.git.turns.busy() || !self.git.watching() {
            return;
        }
        if let Some(wait) = self.git.pace.wait(Instant::now()) {
            let wait = wait.max(Duration::from_millis(10)).as_millis() as u32;
            // SAFETY: our own window and timer.
            let _ = unsafe { SetTimer(Some(hwnd), GIT_TIMER, wait, None) };
        }
    }

    pub(super) fn on_git_timer(&mut self, hwnd: HWND) {
        // SAFETY: our own window and timer.
        let _ = unsafe { KillTimer(Some(hwnd), GIT_TIMER) };
        // Nothing is read for a window nobody sees: restoring it does.
        // SAFETY: a query of our own window.
        if unsafe { IsIconic(hwnd) }.as_bool() || !self.git.watching() {
            return;
        }
        match self.git.pace.wait(Instant::now()) {
            Some(Duration::ZERO) => {
                if !self.git.turns.busy() && self.git.turns.want() {
                    self.git_start(hwnd);
                }
            }
            // More changed since the timer was set.
            _ => self.git_schedule(hwnd),
        }
    }

    /// The window was activated: what is seen of a repository is read again
    /// unless it just was (a change may have gone unwatched).
    pub(super) fn git_activated(&mut self, hwnd: HWND) {
        let seen = self.git.seen.root().is_some();
        if seen && !self.git.turns.busy() && self.git.pace.stale(Instant::now()) {
            self.git_look(hwnd);
        } else {
            self.git_schedule(hwnd);
        }
    }

    fn git_start(&mut self, hwnd: HWND) {
        self.git.pace.started();
        let request = Request {
            folder: self.tabs.active().location().to_string(),
            list: self.settings.git.folders.clone(),
            choices: toplevel::git_choices(),
            program: self.settings.git.program.clone(),
            engine: self.settings.git.engine,
            ignored: self.settings.git.ignored,
            timeout: Duration::from_secs(u64::from(self.settings.git.timeout)),
        };
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let folder = request.folder.clone();
            let looked = session::look(&request, |root| {
                let reading = (folder.clone(), root.to_string());
                let _ = post_box(HWND(window as _), WM_GIT_READING, WPARAM(0), reading);
            });
            let answered = Answered { folder, looked };
            let _ = post_box(HWND(window as _), WM_GIT_LOOKED, WPARAM(0), answered);
        });
    }

    /// git started to read: said, unless there is a status to keep showing.
    pub(super) fn on_git_reading(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by a look's worker for this message, taken once.
        let reading = unsafe { take_box::<(String, String)>(lparam) };
        let (folder, root) = *reading;
        let known = matches!(self.git.seen, Seen::Ready { .. }) && self.git.seen.covers(&folder);
        if self.settings.git.enabled && folder == self.tabs.active().location() && !known {
            self.git.seen = Seen::Reading { root };
            self.git_rows(hwnd);
            self.update_status(hwnd);
        }
    }

    pub(super) fn on_git_looked(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by a look's worker for this message, taken once.
        let answered = unsafe { take_box::<Answered>(lparam) };
        let Answered { folder, looked } = *answered;
        if let (Some(stats), Some(checked)) = (&self.stats, looked.checked) {
            let read = looked.read.map_or("not run".to_string(), |read| {
                format!("{:.1} ms", read.as_secs_f64() * 1000.0)
            });
            let by = match &looked.seen {
                Seen::Ready { status, .. } if status.fallback => " (libgit2)",
                _ => "",
            };
            stats.log(format!(
                "git: configuration checked in {:.1} ms, status {read}{by}, {folder}",
                checked.as_secs_f64() * 1000.0
            ));
        }
        // For a folder left meanwhile, or under settings since changed,
        // another look is waiting.
        let stale = std::mem::take(&mut self.git.stale);
        if !stale && self.settings.git.enabled && folder == self.tabs.active().location() {
            if let (Some(root), Some(elsewhere)) = (looked.seen.root(), looked.elsewhere) {
                self.git.elsewhere = Some((root.to_string(), elsewhere));
            }
            // The same status again: the one kept, so nothing moves.
            let same = matches!(
                (&self.git.seen, &looked.seen),
                (
                    Seen::Ready { root: old, status: before },
                    Seen::Ready { root: new, status: after },
                ) if old == new && before == after
            );
            if !same {
                self.git.seen = looked.seen;
            }
            self.git_rows(hwnd);
            self.update_status(hwnd);
        }
        let took = looked.checked.unwrap_or_default() + looked.read.unwrap_or_default();
        self.git.pace.ended(Instant::now(), took, looked.timed_out);
        if self.git.turns.ended() && self.settings.git.enabled {
            self.git_start(hwnd);
        } else {
            self.git_schedule(hwnd);
        }
        self.git_panel_show();
    }

    /// Gives the panel, if shown, what is seen of git.
    fn git_panel_show(&self) {
        if let Some(panel) = &self.git.panel
            && self.git.open
            && self.settings.git.has_panel()
        {
            panel.show(&self.git.seen, self.git.turns.busy());
        }
    }

    /// How wide the panel is in this window, in physical pixels: 0 when it is
    /// closed, off, or the window has no room for it.
    fn git_panel_width(&self, hwnd: HWND) -> i32 {
        if !self.git.open || !self.settings.git.has_panel() {
            return 0;
        }
        let (width, _) = client_size(hwnd);
        let scale = self.frame.scale();
        let side = self
            .sidebar
            .as_ref()
            .map_or(0, |sidebar| sidebar.width_for(width, scale));
        let pixels = |dip: i32| (dip as f32 * scale).round() as i32;
        let room = width - side - pixels(LIST_KEEPS);
        let wanted = pixels(i32::from(self.git.width)).min(room);
        if wanted < pixels(i32::from(gitpanel::MIN_WIDTH)) {
            0
        } else {
            wanted
        }
    }

    /// Makes the panel if it is to show and is not there, places it, and
    /// gives its width, which the file list leaves it.
    pub(super) fn place_git_panel(&mut self, hwnd: HWND, top: i32, height: i32) -> i32 {
        let width = self.git_panel_width(hwnd);
        if width > 0 && self.git.panel.is_none() {
            match GitPanel::new(hwnd, self.frame.dpi(), self.frame.palette()) {
                Ok(panel) => {
                    panel.apply_theme(&self.ux, self.frame.palette());
                    self.git.panel = Some(panel);
                    self.git_panel_show();
                }
                Err(error) => {
                    self.notice = Some(format!("Cannot make the git panel: {error}"));
                    self.git.open = false;
                }
            }
        }
        // About to be hidden with the keyboard in it: the list gets it.
        if width == 0 && self.git_panel_has_focus() {
            self.focus_list();
        }
        let Some(panel) = &self.git.panel else {
            return 0;
        };
        let (client, _) = client_size(hwnd);
        panel.place(client - width, top, width, height);
        width
    }

    pub(super) fn git_panel_visible(&self, hwnd: HWND) -> bool {
        self.git.panel.is_some() && self.git_panel_width(hwnd) > 0
    }

    pub(super) fn git_panel_has_focus(&self) -> bool {
        self.git.panel.as_ref().is_some_and(GitPanel::has_focus)
    }

    pub(super) fn focus_git_panel(&self) {
        if let Some(panel) = &self.git.panel {
            panel.focus();
        }
    }

    pub(super) fn git_panel_theme(&self) {
        if let Some(panel) = &self.git.panel {
            panel.apply_theme(&self.ux, self.frame.palette());
        }
    }

    pub(super) fn git_panel_dpi(&self, dpi: u32) {
        if let Some(panel) = &self.git.panel {
            panel.set_dpi(dpi);
        }
    }

    /// The colours of `<colors>` may have changed.
    pub(super) fn git_panel_repaint(&self) {
        if let Some(panel) = &self.git.panel {
            panel.repaint();
        }
    }

    /// `Ctrl+Shift+G`: the panel opened or closed.
    pub(super) fn git_panel_toggle(&mut self, hwnd: HWND) {
        if !self.settings.git.enabled {
            return self.git_say(hwnd, "git is off: <git enabled> in y-plore.xml");
        }
        if !self.settings.git.has_panel() {
            return self.git_say(hwnd, "no git panel: <git view> in y-plore.xml");
        }
        let had_keyboard = self.git_panel_has_focus();
        self.git.open = !self.git.open;
        self.git_panel_changed(hwnd, had_keyboard);
        if self.git.open && !self.git_panel_visible(hwnd) {
            self.git_say(hwnd, "git panel: the window is too narrow for it");
        }
    }

    fn git_panel_changed(&mut self, hwnd: HWND, had_keyboard: bool) {
        self.layout(hwnd);
        self.git_panel_show();
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        if had_keyboard && !self.git.open {
            self.focus_list();
        }
        self.session_changed(hwnd);
    }

    /// [`gitpanel::WM_GIT_PANEL`]: what the user asked of the panel.
    pub(super) fn on_git_panel(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by the panel for this message, taken once.
        let event = *unsafe { take_box::<gitpanel::Event>(lparam) };
        match event {
            gitpanel::Event::Open { root, relative } => {
                let window = hwnd.0 as isize;
                // Whether its folder is still there is the disk's to say.
                std::thread::spawn(move || {
                    let found = panel::locate(&root, &relative);
                    let _ = post_box(HWND(window as _), WM_GIT_LOCATED, WPARAM(0), found);
                });
            }
            gitpanel::Event::Menu { path, at } => {
                command_menu(hwnd, path, at, &[(COPY_PATH, "Copy path")]);
            }
            gitpanel::Event::Copy { path } => {
                self.on_sidebar_command(hwnd, COPY_PATH as usize, path);
            }
            gitpanel::Event::Refresh => self.on_event(hwnd, ViewEvent::Refresh),
            gitpanel::Event::Close => {
                let had_keyboard = self.git_panel_has_focus();
                self.git.open = false;
                self.git_panel_changed(hwnd, had_keyboard);
            }
            gitpanel::Event::Resize(pixels) => {
                let dip = (pixels.max(0) as f32 / self.frame.scale()).round() as u16;
                self.git.width = dip.clamp(gitpanel::MIN_WIDTH, gitpanel::MAX_WIDTH);
                self.layout(hwnd);
            }
            gitpanel::Event::Resized => self.session_changed(hwnd),
            gitpanel::Event::ToList => self.focus_list(),
        }
    }

    /// The folder of a line of the panel was found: the list goes there and
    /// selects what leads to the file.
    pub(super) fn on_git_located(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by the worker of `on_git_panel`, taken once.
        let (folder, name) = *unsafe { take_box::<(String, Option<String>)>(lparam) };
        let Some(view) = &mut self.view else { return };
        view.restore(
            &ViewMemory {
                selected: name.into_iter().collect(),
                top: None,
                filter: String::new(),
            },
            true,
        );
        if folder.eq_ignore_ascii_case(self.tabs.active().location()) {
            self.show(hwnd);
        } else {
            self.navigate(hwnd, &folder);
        }
        self.focus_list();
    }

    /// Whether git is shown here, as `Ctrl+G` would switch it; `None` where
    /// it switches nothing (git off, not a repository). For the view menu.
    pub(super) fn git_switch(&self) -> Option<bool> {
        match session::toggle(self.settings.git.enabled, &self.git.seen) {
            Toggle::Off | Toggle::NoRepository => None,
            Toggle::Ask(_) | Toggle::Show(_) => Some(false),
            Toggle::Hide(_) => Some(true),
        }
    }

    /// `Ctrl+G`, the context menu's "show" and "hide", the view menu's check
    /// box.
    pub(super) fn git_toggle(&mut self, hwnd: HWND) {
        match session::toggle(self.settings.git.enabled, &self.git.seen) {
            Toggle::Off => self.git_say(hwnd, "git is off: <git enabled> in y-plore.xml"),
            Toggle::NoRepository => self.git_say(hwnd, "not a local git repository"),
            Toggle::Ask(root) => self.git_propose(hwnd, root),
            Toggle::Show(root) => toplevel::set_git_choice(&root, Some(true)),
            Toggle::Hide(root) => toplevel::set_git_choice(&root, Some(false)),
        }
    }

    fn git_say(&mut self, hwnd: HWND, what: &str) {
        self.notice = Some(what.to_string());
        self.update_status(hwnd);
    }

    /// Looks at the configuration of the repository at `root`, then asks.
    fn git_propose(&mut self, hwnd: HWND, root: String) {
        if self.git.asking {
            return;
        }
        self.git.asking = true;
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let proposal = ask::propose(&root);
            let _ = post_box(HWND(window as _), WM_GIT_PROPOSAL, WPARAM(0), proposal);
        });
    }

    pub(super) fn on_git_proposal(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by `git_propose`'s worker, taken once.
        let proposal = *unsafe { take_box::<Proposal>(lparam) };
        // Gone elsewhere while it was looked at: no question out of nowhere.
        if !self.settings.git.enabled || self.git.seen.root() != Some(&proposal.root) {
            self.git.asking = false;
            return;
        }
        let question = ask::question(&self.settings.git.folders, &proposal);
        let window = hwnd.0 as isize;
        // The dialog is a modal loop: after this handler, never inside it.
        window::defer(move || {
            let hwnd = HWND(window as _);
            let chosen = Chosen {
                answer: gitdialog::ask(hwnd, &question),
                parent: question.parent.clone(),
                proposal,
            };
            let _ = post_box(hwnd, WM_GIT_ANSWER, WPARAM(0), chosen);
        });
    }

    pub(super) fn on_git_answer(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by the dialog's closure, taken once.
        let chosen = *unsafe { take_box::<Chosen>(lparam) };
        self.git.asking = false;
        let Some(answer) = chosen.answer else { return };
        let parent = chosen.parent.filter(|_| answer.parent);
        let changes = ask::trust_changes(
            &self.settings.git.folders,
            &chosen.proposal,
            parent.as_deref(),
            answer.show,
        );
        // Trusting shows it, whatever the default.
        toplevel::set_git_choice(&chosen.proposal.root, Some(true));
        self.git_write(hwnd, changes, "git: trust saved in y-plore-folders.xml");
    }

    /// Writes `changes` in `y-plore-folders.xml` on a worker; the settings' watcher
    /// then brings the file back to every window.
    fn git_write(&mut self, hwnd: HWND, changes: Vec<Change>, done: &'static str) {
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let said = match folders::update(&folders::path(), |f| f.change_trust(&changes)) {
                Ok(()) => done.to_string(),
                Err(error) => error,
            };
            let _ = post_box(HWND(window as _), WM_FAVOURITE_DONE, WPARAM(0), said);
        });
    }

    /// What the menu of the folder's background offers of git.
    pub(super) fn git_menu(&self) -> GitMenu {
        let mut menu = GitMenu::default();
        if !self.settings.git.enabled {
            return menu;
        }
        let list = &self.settings.git.folders;
        let by_default = |root: &str| Some(list.is_shown(root));
        match &self.git.seen {
            Seen::Outside => {}
            Seen::Untrusted { .. } => menu.ask = true,
            Seen::Blocked { .. } => {
                menu.ask = true;
                menu.untrust = true;
            }
            Seen::Hidden { root } => {
                menu.shown = Some(false);
                menu.by_default = by_default(root);
                menu.untrust = true;
            }
            Seen::Reading { root } | Seen::Ready { root, .. } | Seen::Failed { root, .. } => {
                menu.shown = Some(true);
                menu.by_default = by_default(root);
                menu.untrust = true;
            }
        }
        menu
    }

    /// The menu's "show (or hide) by default here".
    pub(super) fn git_toggle_default(&mut self, hwnd: HWND) {
        let Some(root) = self.git.seen.root().map(str::to_string) else {
            return;
        };
        let show = !self.settings.git.folders.is_shown(&root);
        let change = ask::show_change(&self.settings.git.folders, &root, show);
        // What is asked for by default is also what is wanted now.
        toplevel::set_git_choice(&root, Some(show));
        self.git_write(
            hwnd,
            vec![change],
            "git: default saved in y-plore-folders.xml",
        );
    }

    pub(super) fn git_untrust(&mut self, hwnd: HWND) {
        let Some(root) = self.git.seen.root().map(str::to_string) else {
            return;
        };
        match ask::untrust_change(&self.settings.git.folders, &root) {
            Some(change) => {
                toplevel::set_git_choice(&root, None);
                self.git_write(
                    hwnd,
                    vec![change],
                    "git: trust removed in y-plore-folders.xml",
                );
            }
            None => self.git_say(hwnd, "git: there is no trust to remove"),
        }
    }
}
