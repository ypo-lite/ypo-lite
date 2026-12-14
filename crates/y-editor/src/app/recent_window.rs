//! Opening a file again, long after it was closed: the recent files, in the
//! app's menu and on a card to type in.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use windows::core::w;
use y_core::window;

use super::App;
use super::palette_window::Card;
use super::settings::same_file;
use crate::commands::{self, Command};
use crate::palette::{List, Row};
use crate::session::recent;

impl App {
    /// A file was opened or closed.
    pub(super) fn note_recent(&mut self, path: &Path) {
        let most = self.config.recent_files;
        if most == 0 {
            return;
        }
        let file = recent::file();
        let mut list = recent::load(&file);
        recent::put_first(&mut list, path, most, |p| same_file(p, path));
        self.save_recent(&list);
    }

    pub(super) fn save_recent(&mut self, list: &[PathBuf]) {
        if let Err(error) = recent::save(&recent::file(), list) {
            self.notice = Some(format!("Recent files not written: {error}"));
        }
    }

    /// Those no tab has, which the menu and the card offer. Kept until one is
    /// chosen, by its place.
    pub(super) fn list_recent(&mut self) -> &[PathBuf] {
        let mut list = recent::load(&recent::file());
        list.truncate(self.config.recent_files);
        list.retain(|p| self.tab_of(p).is_none());
        self.cards.files = list;
        &self.cards.files
    }

    pub(super) fn clear_recent(&mut self, hwnd: HWND) {
        self.save_recent(&[]);
        self.notice
            .get_or_insert_with(|| "Recent files cleared".to_string());
        window::invalidate(hwnd, None);
    }

    /// `recent-files`: the card listing them.
    pub(super) fn open_recent_card(&mut self, hwnd: HWND) {
        if self.cards.card.is_some() {
            self.close_palette(hwnd);
            return;
        }
        let rows: Vec<Row> = self
            .list_recent()
            .iter()
            .enumerate()
            .map(|(n, path)| Row::new(Command::RecentPick(n as u32), path_title(path)))
            .collect();
        let card = Card {
            opener: Some(Command::Recent),
            cue: w!("Open a recent file"),
            none: "No recent file matches",
            typed: Default::default(),
        };
        if let Err(error) = self.open_card(hwnd, List::new(rows, Vec::new()), card) {
            self.notice = Some(format!("Cannot list the recent files: {error}"));
        }
    }

    /// Opens the `n`th of the files listed; one that is gone leaves the list.
    pub(super) fn open_recent(&mut self, hwnd: HWND, n: u32) {
        let Some(path) = self.cards.files.get(n as usize).cloned() else {
            return;
        };
        if path.try_exists().is_ok_and(|there| !there) {
            let mut list = recent::load(&recent::file());
            list.retain(|p| !same_file(p, &path));
            self.save_recent(&list);
            self.notice = Some(format!("{} is not there any more", path.display()));
        } else {
            self.show_file(hwnd, &path);
        }
        window::invalidate(hwnd, None);
    }

    /// The commands of the recent files. `false` for any other.
    pub(super) fn run_recent(&mut self, hwnd: HWND, command: commands::Command) -> bool {
        match command {
            Command::Recent => self.open_recent_card(hwnd),
            Command::RecentPick(n) => self.open_recent(hwnd, n),
            Command::ClearRecent => self.clear_recent(hwnd),
            _ => return false,
        }
        true
    }
}

/// "notes.md - C:\work": the name leads, to be typed and seen.
pub(super) fn path_title(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy());
    match (name, path.parent()) {
        (Some(name), Some(folder)) => format!("{name} \u{2014} {}", folder.display()),
        _ => path.display().to_string(),
    }
}
