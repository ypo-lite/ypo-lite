//! The command palette: what it lists, opening and closing its card, and
//! running what was chosen.

use super::Popup;
use crate::app::contextmenu::Context;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
use windows::core::{PCWSTR, w};
use y_core::window;
use y_textedit::Area;

use super::App;
use super::focus::Focus;
use crate::commands::{self, Command};
use crate::palette::{self, List, Look, Row};

/// How many of the commands run from the palette are kept, to list them first.
const RECENT: usize = 8;

/// The state of the palette.
#[derive(Default)]
pub(super) struct Cards {
    /// The recent files as last listed.
    pub(super) files: Vec<std::path::PathBuf>,
    pub(super) card: Option<Popup>,
    /// The card still to be filled with the host's files.
    awaiting: Option<HWND>,
    /// What was run from it, the latest first. Not kept from one run of the
    /// app to the next.
    recent: Vec<Command>,
    /// Where the bookmarks listed are, when the card lists them.
    #[cfg(feature = "bookmarks")]
    pub(super) places: Vec<u64>,
}

/// What sets a card apart from the others.
pub(super) struct Card {
    /// The command that opened it, whose keys close it.
    pub(super) opener: Option<Command>,
    /// What the empty box says, and the list when nothing matches.
    pub(super) cue: PCWSTR,
    pub(super) none: &'static str,
    /// Where what was typed is left, for a row that offers it.
    pub(super) typed: Rc<RefCell<String>>,
}

impl Cards {
    /// `card`, over `area`, is the one open.
    fn show_card(&mut self, card: HWND, area: Area) {
        self.card = Some(Popup {
            window: card,
            over: area,
        });
    }
}

/// "main.rs - src\app": the name leads, to be typed and seen.
fn file_title(file: &str) -> String {
    match file.rsplit_once('\\') {
        Some((folder, name)) => format!("{name} \u{2014} {folder}"),
        None => file.to_string(),
    }
}

#[cfg(feature = "bookmarks")]
impl Cards {
    /// Where the `n`th bookmark listed is.
    pub(super) fn place(&self, n: u32) -> Option<u64> {
        self.places.get(n as usize).copied()
    }
}

impl App {
    pub(super) fn open_palette(&mut self, hwnd: HWND) {
        if self.cards.card.is_some() {
            self.close_palette(hwnd);
            return;
        }
        let host_off = self.host_commands_off();
        let context = Context {
            host_off: &host_off,
            ..self.command_context()
        };
        let rows = commands::all()
            .filter(|command| !matches!(command, Command::Menu | Command::Palette))
            .map(|command| {
                let (group, label) = command.title();
                Row {
                    command,
                    title: format!("{group}: {label}"),
                    hint: commands::hint(&self.config.keys, command),
                    enabled: context.allows(command),
                }
            })
            .collect();
        let card = Card {
            opener: Some(Command::Palette),
            cue: w!("Type a command"),
            none: "No command matches",
            typed: Default::default(),
        };
        let list = List::new(rows, self.cards.recent.clone());
        if let Err(error) = self.open_card(hwnd, list, card) {
            self.notice = Some(format!("Cannot open the palette: {error}"));
        }
    }

    /// The card of the host's files, before they are known.
    pub(super) fn open_file_card(&mut self, hwnd: HWND, opener: u16) {
        if self.cards.card.is_some() {
            self.close_palette(hwnd);
        }
        // The file chosen is to have the keys, not a panel that had them.
        self.leave_focus(Focus::HostPanel);
        let card = Card {
            opener: Some(Command::Host(opener)),
            cue: w!("Go to a file"),
            none: "Reading the files\u{2026}",
            typed: Default::default(),
        };
        match self.open_card(hwnd, List::new(Vec::new(), Vec::new()), card) {
            Ok(()) => self.cards.awaiting = self.cards.card.map(|popup| popup.window),
            Err(error) => self.notice = Some(format!("Cannot list the files: {error}")),
        }
    }

    /// Lists `files`, paths from `root`, on the card that waits for them.
    pub(super) fn fill_file_card(&mut self, root: &Path, files: Vec<String>) {
        let awaiting = self.cards.awaiting.take();
        let Some(card) = self.cards.card.map(|popup| popup.window) else {
            return;
        };
        // Another card took its place meanwhile.
        if awaiting != Some(card) {
            return;
        }
        let rows = files
            .iter()
            .enumerate()
            .map(|(n, file)| Row::new(Command::RecentPick(n as u32), file_title(file)))
            .collect();
        self.cards.files = files.iter().map(|file| root.join(file)).collect();
        palette::fill(card, List::new(rows, Vec::new()), "No file matches");
    }

    /// Puts a card listing `list` over the text.
    ///
    /// # Errors
    ///
    /// Its windows cannot be made.
    pub(super) fn open_card(
        &mut self,
        hwnd: HWND,
        list: List,
        card: Card,
    ) -> windows::core::Result<()> {
        let area = self.area(hwnd);
        let toggle = card
            .opener
            .map(|command| self.config.keys.keys_of(command).collect())
            .unwrap_or_default();
        let look = Look {
            left: area.left,
            right: area.right,
            top: area.top,
            dpi: window::dpi(hwnd),
            colors: self.frame.palette(),
            toggle,
            cue: card.cue,
            none: card.none,
            typed: card.typed,
        };
        let card = palette::open(hwnd, list, look)?;
        self.cards.show_card(card, area);
        Ok(())
    }

    pub(super) fn close_palette(&mut self, hwnd: HWND) {
        if let Some(popup) = self.cards.card.take() {
            self.dismiss_card(hwnd, popup.window);
        }
    }

    /// Destroys a card of ours, the keyboard going back to the window.
    pub(super) fn dismiss_card(&mut self, hwnd: HWND, card: HWND) {
        let (main, card) = (hwnd.0 as isize, card.0 as isize);
        // Once this message is done: both calls send messages back here.
        window::defer(move || {
            let main = HWND(main as _);
            // Not to take the keyboard from another program.
            if window::is_foreground(main) {
                window::focus(main);
            }
            // SAFETY: our own child window.
            let _ = unsafe { DestroyWindow(HWND(card as _)) };
        });
    }

    /// Closes the palette if the window is no longer what it was put over.
    pub(super) fn check_palette(&mut self, hwnd: HWND) {
        if self.cards.card.is_some_and(|c| c.over != self.area(hwnd)) {
            self.close_palette(hwnd);
        }
    }

    /// The card is done, with the code of the command chosen (0: none).
    pub(super) fn on_palette_done(&mut self, hwnd: HWND, code: usize) {
        // A card already closed may still have had something to say.
        if self.cards.card.is_none() {
            return;
        }
        self.close_palette(hwnd);
        self.run_chosen(hwnd, code);
        // What the card listed is of no use any more: a project's files can
        // be many.
        self.cards.files = Vec::new();
    }

    fn run_chosen(&mut self, hwnd: HWND, code: usize) {
        let Some(command) = Command::from_code(code) else {
            window::invalidate(hwnd, None);
            return;
        };
        if matches!(command, Command::RecentPick(_)) {
            self.run_command(hwnd, command);
            return;
        }
        if let Command::Jump(n) = command {
            self.jump(hwnd, n);
            return;
        }
        if let Command::SessionPick(n) = command {
            self.on_session_pick(hwnd, n);
            return;
        }
        let recent = &mut self.cards.recent;
        recent.retain(|&c| c != command);
        recent.insert(0, command);
        recent.truncate(RECENT);
        self.notice = None;
        self.run_command(hwnd, command);
    }
}
