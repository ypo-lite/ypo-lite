//! The command palette: what it lists, opening and closing its card, and
//! running what was chosen.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
use windows::core::w;
use y_core::window;
use y_editor::Area;

use super::App;
use crate::commands::{self, Command};
use crate::palette::{self, List, Look, Row};

/// How many of the commands run from the palette are kept, to list them first.
const RECENT: usize = 8;

/// The state of the palette.
#[derive(Default)]
pub(super) struct Picking {
    /// The recent files as last listed.
    pub(super) files: Vec<std::path::PathBuf>,
    pub(super) card: Option<HWND>,
    /// The area the card was put over: it closes if the window changes.
    over: Option<Area>,
    /// What was run from it, the latest first. Not kept from one run of the
    /// app to the next.
    recent: Vec<Command>,
    /// Where the bookmarks listed are, when the card lists them.
    #[cfg(feature = "bookmarks")]
    places: Vec<u64>,
}

impl Picking {
    /// `card`, over `area`, is the one open.
    pub(super) fn show_card(&mut self, card: HWND, area: Area) {
        (self.card, self.over) = (Some(card), Some(area));
    }
}

#[cfg(feature = "bookmarks")]
impl Picking {
    /// `card` lists the bookmarks at `places`, over `area`.
    pub(super) fn show(&mut self, card: HWND, area: Area, places: Vec<u64>) {
        (self.card, self.over, self.places) = (Some(card), Some(area), places);
    }

    /// Where the `n`th bookmark listed is.
    pub(super) fn place(&self, n: u32) -> Option<u64> {
        self.places.get(n as usize).copied()
    }
}

impl App {
    pub(super) fn open_palette(&mut self, hwnd: HWND) {
        if self.picking.card.is_some() {
            self.close_palette(hwnd);
            return;
        }
        let Some(context) = self.command_context() else {
            return;
        };
        let rows = commands::NAMES
            .iter()
            .map(|&(command, _)| command)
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
        let area = self.area(hwnd);
        let look = Look {
            left: area.left,
            right: area.right,
            top: area.top,
            dpi: window::dpi(hwnd),
            colors: self.frame.palette(),
            toggle: self.config.keys.keys_of(Command::Palette).collect(),
            cue: w!("Type a command"),
            none: "No command matches",
            typed: Default::default(),
        };
        match palette::open(hwnd, List::new(rows, self.picking.recent.clone()), look) {
            Ok(card) => {
                self.picking.card = Some(card);
                self.picking.over = Some(area);
            }
            Err(error) => self.notice = Some(format!("Cannot open the palette: {error}")),
        }
    }

    pub(super) fn close_palette(&mut self, hwnd: HWND) {
        if let Some(card) = self.picking.card.take() {
            self.dismiss_card(hwnd, card);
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
        if self.picking.card.is_some() && self.picking.over != Some(self.area(hwnd)) {
            self.close_palette(hwnd);
        }
    }

    /// The card is done, with the code of the command chosen (0: none).
    pub(super) fn on_palette_done(&mut self, hwnd: HWND, code: usize) {
        // A card already closed may still have had something to say.
        if self.picking.card.is_none() {
            return;
        }
        self.close_palette(hwnd);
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
        let recent = &mut self.picking.recent;
        recent.retain(|&c| c != command);
        recent.insert(0, command);
        recent.truncate(RECENT);
        self.notice = None;
        self.run_command(hwnd, command);
    }
}
