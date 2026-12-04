//! What the rows of the file list show: the listing, and what decides each
//! row's picture, badge, colour and tip.
//!
//! **This is how a list asks for what it paints.** The [`View`](super::View)
//! and its list share one [`SharedRows`], and the list reads it itself, never
//! through the app: so it can be asked while the app is busy (a menu or a drag
//! is open, a screen reader calls in) without a second borrow of the app.
//!
//! Two rules keep it so:
//!
//! * the view borrows it **mutably only around plain changes of data**, never
//!   across a call into Windows (many send messages, and the list reads the
//!   rows to answer them);
//! * a list reads it with `try_borrow`, and answers nothing if it cannot: a
//!   panic in a window procedure would end the process.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, HDC, HFONT};
use y_plore::fileicons;
use y_plore::imagecache::Stamp;
use y_plore::listing::{Entry, Listing};
use y_plore::look::{ListIcons, Look};
use y_plore::model;
use y_plore::ui::{COLUMN_MODIFIED, COLUMN_SIZE, push_size, push_time};
use y_plore::vcs::badge::{BadgeLook, DeletedFade};
use y_plore::vcs::marks::RowStates;
use y_plore::vcs::style::{Symbol, words};

use crate::ui::filecache;
use crate::ui::gitcolumn;
use crate::ui::gitstyle;
use crate::ui::listimages;
use crate::ui::looks;
use crate::ui::paint::Rgba;

/// A deleted row's text, in a dark and a light theme.
const DIMMED_DARK: u32 = 0x0080_8080;
const DIMMED_LIGHT: u32 = 0x008A_8A8A;

/// The rows, as the view and its list share them.
pub type SharedRows = Rc<RefCell<Rows>>;

pub struct Rows {
    pub listing: Listing,
    /// The folder listed.
    pub dir: String,
    /// The subfolders of `dir` that have a look of their own, by name in
    /// ASCII lower case.
    pub folder_looks: HashMap<String, Look>,
    /// Whether files' own icons are read in `dir`: not on the network.
    pub local: bool,
    /// How a look's glyph is drawn: the theme, and the list's text colour
    /// for one without a colour.
    pub dark: bool,
    pub text_color: Rgba,
    /// The git states of this folder's rows, in a repository that shows git:
    /// the git column is there with them.
    pub git: Option<RowStates>,
    /// The badges the icons take, in a list with git states.
    pub badges: Option<BadgeLook>,
    /// The rows of what was deleted, in a list with git states: how they are
    /// faded, or none.
    pub deleted: Option<DeletedFade>,
    /// The list's font, and the same struck through, for deleted names.
    pub font: HFONT,
    pub struck: HFONT,
    pub dpi: u32,
    /// The side of the pictures, in pixels: which of the image lists
    /// (`listimages`) the rows' images are in.
    pub pixels: i32,
}

/// How a row's text differs from the list's own, in a list with git states.
pub struct TextLook {
    pub color: Rgba,
    /// With the struck-through font.
    pub struck: bool,
}

/// The list's background and text colours.
pub fn colors(dark: bool) -> (COLORREF, COLORREF) {
    if dark {
        (COLORREF(0x0020_2020), COLORREF(0x00F0_F0F0))
    } else {
        // SAFETY: plain system colour queries.
        unsafe {
            (
                COLORREF(GetSysColor(COLOR_WINDOW)),
                COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
            )
        }
    }
}

/// A `COLORREF` as the painter's colour.
pub fn rgba(color: COLORREF) -> Rgba {
    let [red, green, blue, _] = color.0.to_le_bytes();
    Rgba(red, green, blue, 255)
}

/// The painter's colour as a `COLORREF`.
pub fn colorref(color: Rgba) -> COLORREF {
    let Rgba(red, green, blue, _) = color;
    COLORREF(u32::from_le_bytes([red, green, blue, 0]))
}

/// Whether `<git folders="no">` is about this row: a folder **that is
/// there**. A deleted one has only what was under it to say so, and keeps its
/// mark.
pub(super) fn folder_on_disk(entry: &Entry) -> bool {
    entry.is_dir() && !entry.ghost
}

impl Rows {
    pub fn name(&self, index: usize) -> String {
        String::from_utf16_lossy(self.listing.name(index))
    }

    /// Whether `row` is of something deleted.
    pub fn is_deleted_row(&self, row: usize) -> bool {
        self.listing.row(row).is_some_and(|(_, entry)| entry.ghost)
    }

    /// The path of a row **on disk** and whether it is a folder; `None` for a
    /// deleted one. Every action on a file gets its paths here.
    pub fn path_of_row(&self, row: usize) -> Option<(String, bool)> {
        let (index, entry) = self.listing.disk_row(row)?;
        Some((model::join(&self.dir, &self.name(index)), entry.is_dir()))
    }

    /// The badge on a row's icon, as an overlay of the list's images (0 for
    /// none), and whether the icon is faded the way Windows fades a cut file.
    pub fn badge(&self, index: usize, entry: &Entry) -> (u32, bool) {
        let cut = entry.ghost && self.deleted == Some(DeletedFade::Windows);
        let (Some(git), Some(look)) = (&self.git, self.badges) else {
            return (0, cut);
        };
        let theme = self.theme();
        let badges = listimages::Badges {
            look,
            theme,
            window: rgba(colors(self.dark).0),
        };
        let style = gitstyle::current();
        let overlay = git
            .totals(&self.name(index), folder_on_disk(entry), style.folders)
            .and_then(|totals| totals.badge(&style.priority()))
            // `shape="none"`: no badge at all.
            .filter(|&state| style.symbol(state) != Symbol::Nothing)
            .map_or(0, |state| {
                listimages::overlay(self.pixels, badges, state, entry.is_dir())
            });
        (overlay, cut)
    }

    /// A row's image in the list's images. A file's own icon that is not read
    /// yet is asked for, and `window` is told to repaint `row` when it comes.
    pub fn image(&self, window: HWND, row: usize, index: usize, entry: &Entry) -> i32 {
        let style = looks::list_style();
        let theme = self.theme();
        let folder = entry.is_dir();
        let name = self.name(index);
        // A deleted file has no icon of its own to read.
        if entry.ghost {
            let image = listimages::of_row(
                self.pixels,
                &name,
                folder,
                None,
                entry.icon.max(0),
                theme,
            );
            return if self.deleted == Some(DeletedFade::Own) {
                listimages::faded(self.pixels, image)
            } else {
                image
            };
        }
        if self.local
            && style.program_icons
            && !folder
            && fileicons::may_have_own_icon(&name)
            && fileicons::is_here(entry.attributes)
        {
            let stamp = Stamp {
                modified: entry.modified,
                size: entry.size,
            };
            let path = || model::join(&self.dir, &name);
            // In glyph style, a type's Windows icon is not taken.
            let glyphs = style.icons == ListIcons::Glyphs;
            if let Some(picture) = filecache::ask(window, row, &name, stamp, path)
                .filter(|picture| !(glyphs && picture.of_type))
            {
                return picture.slot;
            }
        }
        let own = (folder && !self.folder_looks.is_empty())
            .then(|| self.folder_looks.get(&name.to_ascii_lowercase()))
            .flatten();
        listimages::of_row(self.pixels, &name, folder, own, entry.icon.max(0), theme)
    }

    fn theme(&self) -> listimages::Theme {
        listimages::Theme {
            dark: self.dark,
            text: self.text_color,
        }
    }

    /// The look of `row`'s text, in its name cell or another; `None` when
    /// every cell of the list keeps its own. When one is given, it is given
    /// for every cell: a drawing context keeps what was said last.
    pub fn text_look(&self, row: usize, name_cell: bool) -> Option<TextLook> {
        let git = self.git.as_ref()?;
        let style = gitstyle::current();
        if !style.name_color && self.listing.ghosts().next().is_none() {
            return None;
        }
        let row = self.listing.row(row);
        let ghost = row.is_some_and(|(_, entry)| entry.ghost);
        let named = row
            .filter(|_| style.name_color && name_cell)
            .and_then(|(index, entry)| {
                let state = git
                    .totals(&self.name(index), folder_on_disk(entry), style.folders)?
                    .badge(&style.priority())?;
                let text = self.text_color.packed();
                let catalog = looks::catalog();
                Some(Rgba::rgb(style.rgb(state, &catalog, self.dark, text)))
            });
        let color = if ghost {
            rgba(COLORREF(if self.dark { DIMMED_DARK } else { DIMMED_LIGHT }))
        } else {
            named.unwrap_or(self.text_color)
        };
        Some(TextLook {
            color,
            struck: ghost && name_cell,
        })
    }

    /// Draws `row`'s git state in `cell`, symbols or words.
    pub fn draw_git(&self, dc: HDC, cell: RECT, row: usize) {
        let Some(git) = &self.git else { return };
        let Some((index, entry)) = self.listing.row(row) else {
            return;
        };
        let style = gitstyle::current();
        let totals = git.totals(&self.name(index), folder_on_disk(entry), style.folders);
        let states = RowStates::column(totals, &style.priority());
        if style.words {
            gitcolumn::draw_words(dc, cell, states, self.font, self.text_color, self.dpi);
        } else {
            let look = gitcolumn::Look {
                dpi: self.dpi,
                dark: self.dark,
                text: self.text_color,
            };
            gitcolumn::draw(dc, cell, states, look);
        }
    }

    /// Appends the text of `entry`'s cell in `column` (Modified or Size; the
    /// name is the listing's own). What is deleted has neither.
    pub fn push_cell(&self, entry: &Entry, column: i32, out: &mut Vec<u16>) {
        if entry.ghost {
            return;
        }
        match column {
            COLUMN_MODIFIED => push_time(out, entry.modified),
            COLUMN_SIZE if !entry.is_dir() => push_size(out, entry.size),
            _ => {}
        }
    }

    /// The git column's cell of the entry, **in words**: what a screen reader
    /// says of it ("Modified", "Staged, modified"…); empty if there is nothing.
    pub fn git_text(&self, entry: usize) -> String {
        let Some(git) = &self.git else {
            return String::new();
        };
        let style = gitstyle::current();
        let totals = git.totals(
            &self.name(entry),
            folder_on_disk(self.listing.entry(entry)),
            style.folders,
        );
        words(RowStates::column(totals, &style.priority())).to_string()
    }

    /// What `row`'s tip says beyond the name: what a renamed one was.
    pub fn tip_note(&self, row: usize) -> Option<String> {
        let git = self.git.as_ref()?;
        let (index, _) = self.listing.row(row)?;
        let original = git.original(&self.name(index))?;
        Some(format!("Renamed from {}", original.replace('/', "\\")))
    }
}
