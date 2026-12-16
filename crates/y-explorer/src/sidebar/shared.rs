//! What every window's sidebar lists, read once per process on a worker
//! and kept here ([`SHARED`]): the places, the favourites, the shelf; and
//! the icons of the places, wherever they are shown.

use super::answers;
use super::*;

/// How old the places may be when a window comes to the front before they
/// are read again (the free space moves; a drive may have come or gone
/// without a broadcast, a network one mapped).
pub(super) const STALE: Duration = Duration::from_secs(30);

/// What every window lists, read once.
pub(super) struct Shared {
    /// What was read last, and the sections made of it.
    pub(super) found: Found,
    pub(super) sections: Vec<Section>,
    pub(super) read_at: Option<Instant>,
    /// The favourites, as the settings give them now.
    pub(super) favourites: Vec<Listed>,
    /// The groups' order and what is left out.
    pub(super) arrangement: Arrangement,
}

thread_local! {
    pub(super) static SHARED: RefCell<Shared> = const { RefCell::new(Shared {
        found: Found { favourites: Vec::new(), known: Vec::new(), drives: Vec::new(), wsl: Vec::new(), shelf: Vec::new(), icons: winicons::Icons::new() },
        sections: Vec::new(),
        read_at: None,
        favourites: Vec::new(),
        arrangement: Arrangement::new(),
    }) };
}

/// A worker is reading; another read was asked meanwhile.
static READING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

/// Reads the places again on a worker, which posts [`WM_PLACES`] to
/// `hwnd`. One read at a time: asked during one, another follows it.
pub fn refresh(hwnd: HWND) {
    if READING.swap(true, Ordering::AcqRel) {
        AGAIN.store(true, Ordering::Release);
        return;
    }
    let window = hwnd.0 as isize;
    let favourites = SHARED.with_borrow(|s| s.favourites.clone());
    let shelf = answers::shelf();
    let started = std::thread::Builder::new()
        .name("places".into())
        .spawn(move || {
            let found = places::gather(favourites, shelf);
            // The window is gone: the next refresh may read again.
            if post_box(HWND(window as _), WM_PLACES, WPARAM(0), found).is_err() {
                READING.store(false, Ordering::Release);
            }
        });
    if started.is_err() {
        READING.store(false, Ordering::Release);
    }
}

/// [`refresh`] if the places were never read, or not for [`STALE`].
pub fn refresh_if_stale(hwnd: HWND) {
    let stale = SHARED.with_borrow(|s| s.read_at.is_none_or(|at| at.elapsed() >= STALE));
    if stale {
        refresh(hwnd);
    }
}

/// [`WM_PLACES`] arrived at `hwnd`: the places are kept, and every window
/// is told ([`WM_PLACES`] with no `lParam`: lay out and repaint).
///
/// # Safety
/// `lparam` is the box [`refresh`] posted, taken once.
pub unsafe fn received(hwnd: HWND, lparam: LPARAM) {
    if lparam.0 == 0 {
        return;
    }
    // SAFETY: as the caller promises.
    let found = unsafe { take_box::<Found>(lparam) };
    SHARED.with_borrow_mut(|s| {
        s.found = *found;
        // The favourites and the shelf may have changed while they were read.
        s.found.favourites = answered(&s.favourites, &s.found.favourites);
        s.found.shelf = shelf_answered(&answers::shelf(), &s.found.shelf);
        s.sections = places::sections(&s.found, &s.arrangement);
        s.read_at = Some(Instant::now());
    });
    READING.store(false, Ordering::Release);
    if AGAIN.swap(false, Ordering::AcqRel) {
        refresh(hwnd);
    }
    for window in answers::windows() {
        y_core::window::post(window, WM_PLACES, WPARAM(0), LPARAM(0));
    }
}

/// The favourites the settings give now, at once:
/// what is known of each folder is kept, a new one is taken as there until
/// the next read says. Every window is told; the caller reads them again.
pub fn set_favourites(listed: Vec<Listed>) {
    let changed = SHARED.with_borrow_mut(|s| {
        if s.favourites == listed {
            return false;
        }
        s.found.favourites = answered(&listed, &s.found.favourites);
        s.favourites = listed;
        s.sections = places::sections(&s.found, &s.arrangement);
        true
    });
    if changed {
        for window in answers::windows() {
            y_core::window::post(window, WM_PLACES, WPARAM(0), LPARAM(0));
        }
    }
}

/// What the overlay of a hovered drive shows: its name as the row says it,
/// and what was read of it on the places worker (nothing is read now).
pub fn drive_info(root: &str) -> Option<(String, Drive)> {
    SHARED.with_borrow(|shared| {
        let drive = shared
            .found
            .drives
            .iter()
            .find(|d| same_folder(&d.root, root))?;
        Some((places::drive_name(drive), drive.clone()))
    })
}

/// The drives: (name, root), whether Places lists them or not.
pub fn drive_places() -> Vec<(String, String)> {
    SHARED.with_borrow(|shared| {
        shared
            .found
            .drives
            .iter()
            .map(|drive| (places::drive_name(drive), drive.root.clone()))
            .collect()
    })
}

/// The arrangement in use.
pub fn arrangement() -> Arrangement {
    SHARED.with_borrow(|s| s.arrangement)
}

/// Arranges the Places so, at once; every window is told.
pub fn set_arrangement(arrangement: Arrangement) {
    let changed = SHARED.with_borrow_mut(|s| {
        if s.arrangement == arrangement {
            return false;
        }
        s.arrangement = arrangement;
        s.sections = places::sections(&s.found, &s.arrangement);
        true
    });
    if changed {
        for window in answers::windows() {
            y_core::window::post(window, WM_PLACES, WPARAM(0), LPARAM(0));
        }
    }
}

/// The groups that have a heading now.
pub fn shown_groups() -> Vec<Group> {
    SHARED.with_borrow(|s| {
        s.sections
            .iter()
            .filter_map(|section| Group::ALL.into_iter().find(|g| g.title() == section.title))
            .collect()
    })
}

/// The entry of *This PC* that shows the folder `path`, if it is one that can
/// be left out on its own.
pub fn shown_entry(path: &str) -> Option<Entry> {
    SHARED.with_borrow(|s| {
        s.sections
            .iter()
            .flat_map(|section| section.places.iter())
            .filter(|place| same_folder(&place.path, path))
            .find_map(|place| match place.kind {
                Kind::Start => Some(Entry::StartPage),
                Kind::Home => Some(Entry::Home),
                Kind::Desktop => Some(Entry::Desktop),
                Kind::Documents => Some(Entry::Documents),
                Kind::Downloads => Some(Entry::Downloads),
                _ => None,
            })
    })
}

/// The shelf changed (a folder put on it, taken off, moved, a session
/// brought back): what is known of each folder is kept, a new one is taken
/// as there until the next read says. Every window is told; the caller reads
/// the places again (to check a new folder), `hwnd` being one of ours.
pub fn shelf_changed(hwnd: HWND) {
    shelf_reordered();
    refresh(hwnd);
}

/// The shelf's order changed (nothing to check again): every window is told.
pub fn shelf_reordered() {
    SHARED.with_borrow_mut(|s| {
        s.found.shelf = shelf_answered(&answers::shelf(), &s.found.shelf);
        s.sections = places::sections(&s.found, &s.arrangement);
    });
    for window in answers::windows() {
        y_core::window::post(window, WM_PLACES, WPARAM(0), LPARAM(0));
    }
}

/// `shelf` with what `known` says of each folder (a folder not in it is
/// taken as there).
pub(super) fn shelf_answered(shelf: &[String], known: &[(String, bool)]) -> Vec<(String, bool)> {
    shelf
        .iter()
        .map(|folder| {
            let there = known
                .iter()
                .find(|(k, _)| same_folder(k, folder))
                .is_none_or(|(_, there)| *there);
            (folder.clone(), there)
        })
        .collect()
}

/// `listed` with what `known` says of each folder (a folder not in it is
/// taken as there).
pub(super) fn answered(listed: &[Listed], known: &[(Listed, bool)]) -> Vec<(Listed, bool)> {
    listed
        .iter()
        .map(|l| {
            let there = known
                .iter()
                .find(|(k, _)| same_folder(&k.path, &l.path))
                .is_none_or(|(_, there)| *there);
            (l.clone(), there)
        })
        .collect()
}

/// What the folder `path` shows, wherever it does but in the file list: its
/// own `look`; else, in the Windows style, the icon of what it is (`glyph`
/// until it is read); else `glyph`. What it is comes from the places read
/// for the sidebar, whether a window shows it or not.
pub fn folder_icon(
    path: &str,
    glyph: &str,
    look: &Look,
    style: ListIcons,
    dark: bool,
    size: i32,
) -> looks::Drawn {
    // The start page is not a folder: the home glyph (its own look aside).
    let glyph = if crate::tab::is_start(path) {
        "\u{E80F}"
    } else {
        glyph
    };
    let mut drawn = looks::drawn(look, glyph, dark, size);
    if style == ListIcons::Windows && drawn.image.is_none() && !looks::gives_a_glyph(look) {
        // Asked in two steps: `looks` is asked outside the places' borrow.
        let wanted = SHARED.with_borrow(|s| {
            s.found
                .icons
                .of(path)
                .map(|(file, index)| (file.to_string(), index))
        });
        drawn.image = wanted.and_then(|(file, index)| looks::image(&file, index, size));
    }
    drawn
}

/// [`folder_icon`] for a place of the start page, as its row in the sidebar.
pub fn place_icon(path: &str, kind: Kind, dark: bool, size: i32) -> looks::Drawn {
    row_icon(path, kind, looks::folder_icons().places, dark, size)
}

/// Calls `f` with the sections as the sidebar has them and the drives read
/// (what y-plore's start page shows). Nothing is read here.
pub fn with_places<R>(f: impl FnOnce(&[Section], &[Drive]) -> R) -> R {
    SHARED.with_borrow(|s| f(&s.sections, &s.found.drives))
}

/// [`folder_icon`] for a row of the sidebar, with its `kind`'s glyph.
pub(super) fn row_icon(
    path: &str,
    kind: Kind,
    style: ListIcons,
    dark: bool,
    size: i32,
) -> looks::Drawn {
    let look = answers::look_for(path);
    folder_icon(path, glyph(kind), &look, style, dark, size)
}

/// The icon of a file shown in the tree: its type's Windows icon once read
/// (`windows` style), else the glyph of a page.
pub(super) fn file_icon(name: &str, style: ListIcons, size: i32) -> looks::Drawn {
    use std::collections::HashMap;

    thread_local! {
        /// Where the icon of a type is, by extension: asked of the shell once.
        static TYPES: RefCell<HashMap<String, Option<(String, i32)>>> = RefCell::default();
    }
    let image = (style == ListIcons::Windows)
        .then(|| {
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
            let place = TYPES.with_borrow_mut(|types| {
                types
                    .entry(extension)
                    .or_insert_with(|| crate::icons::system::type_icon_location(name, false))
                    .clone()
            });
            place.and_then(|(file, index)| looks::image(&file, index, size))
        })
        .flatten();
    looks::Drawn {
        glyph: "\u{E7C3}".to_string(),
        color: None,
        image,
    }
}

/// "Kind" → the glyph (Segoe Fluent Icons / MDL2 Assets).
pub(super) fn glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::Favourite => "\u{E734}",
        // An open folder: the word "pin" and its glyph stay for pinned tabs.
        Kind::Shelf => "\u{E838}",
        Kind::Start | Kind::Home => "\u{E80F}",
        Kind::Desktop => "\u{E7F4}",
        Kind::Documents => "\u{E8A5}",
        Kind::Downloads => "\u{E896}",
        Kind::Drive(DriveKind::Removable) => "\u{E88E}",
        Kind::Drive(DriveKind::Network) => "\u{E8CE}",
        Kind::Drive(DriveKind::Optical) => "\u{E958}",
        Kind::Drive(_) => "\u{EDA2}",
        Kind::Wsl => "\u{E756}",
        Kind::Folder => "\u{E8B7}",
    }
}
