//! What the sidebar lists (phase 4, `docs/design/sidebar-and-state.md`, D2): the
//! sections and their places, in order: *Favourites* (from `y-plore.xml`,
//! with their keys), *This PC* (home, Desktop,
//! Documents, Downloads, then the drives) and *WSL* (the distributions).
//! The *Shelf* (slice 7, D5: the session's folders) comes last. An empty
//! section is left out.
//!
//! [`gather`] reads what the sections are made of, on a worker (it may wait
//! on drives); [`sections`] makes them, with no window and no disk (unit
//! tested). One copy serves every window of the process.

pub mod drives;
pub mod winicons;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use y_core::known_folders::{KnownFolder, KnownFolders};

use super::arrange::{Arrangement, Entry, Group};
use crate::tab::{START, default_name, same_folder};
use crate::threads;
use crate::vcs::wsl;
use drives::{Drive, DriveKind};

/// What a place is, for its glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The start page: a location, not a folder.
    Start,
    Favourite,
    /// A folder of the shelf.
    Shelf,
    Home,
    Desktop,
    Documents,
    Downloads,
    Drive(DriveKind),
    Wsl,
    /// A plain folder: what the folder tree is made of.
    Folder,
}

/// One entry of the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    /// The folder it opens.
    pub path: String,
    pub kind: Kind,
    /// Shown dimmed at the right, if there is room: "120 GB free".
    pub detail: String,
    /// It did not answer (a drive without a disc, a server away): shown
    /// greyed; it can still be opened, and fails as a typed path would.
    pub greyed: bool,
}

/// A section: a heading and its places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub places: Vec<Place>,
}

/// What the sections are made of, as read by [`gather`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The favourites (name, path, its key as written), and whether each
    /// folder answered as one.
    pub favourites: Vec<(Listed, bool)>,
    /// The known folders found, in the order of This PC.
    pub known: Vec<(Kind, String)>,
    pub drives: Vec<Drive>,
    /// The WSL distributions: (name, version).
    pub wsl: Vec<(String, Option<u32>)>,
    /// The shelf's folders, in order, and whether each answered as a folder.
    pub shelf: Vec<(String, bool)>,
    /// Windows' icons for the sidebar: which folders have one of their own.
    pub icons: winicons::Icons,
}

/// A favourite as the sidebar lists it: its name, its folder, its key ("Alt+1",
/// or empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub path: String,
    pub key: String,
}

/// How long the drives are waited for.
pub const DRIVE_LIMIT: Duration = Duration::from_millis(2500);

/// Reads the known folders, the drives and the WSL distributions (the
/// registry: no `wsl.exe`), and checks that each favourite and each folder
/// of the shelf is a folder (meanwhile, within the same time). On a worker:
/// a drive may make it wait up to [`DRIVE_LIMIT`].
pub fn gather(favourites: Vec<Listed>, shelf: Vec<String>) -> Found {
    let paths: Vec<String> = favourites
        .iter()
        .map(|f| f.path.clone())
        .chain(shelf.iter().cloned())
        .collect();
    let count = paths.len();
    let probing = std::thread::Builder::new()
        .name("probe".into())
        .spawn(move || probe(&paths, DRIVE_LIMIT));
    let mut folders = KnownFolders::new();
    let known = [
        (Kind::Home, KnownFolder::Profile),
        (Kind::Desktop, KnownFolder::Desktop),
        (Kind::Documents, KnownFolder::Documents),
        (Kind::Downloads, KnownFolder::Downloads),
    ]
    .into_iter()
    .filter_map(|(kind, folder)| folders.get(folder).map(|path| (kind, path.to_string())))
    .collect();
    let drives = drives::read_all(&drives::roots(), DRIVE_LIMIT);
    let wsl: Vec<(String, Option<u32>)> = wsl::distributions()
        .into_iter()
        .map(|d| (d.name, d.version))
        .collect();
    let icons = winicons::read(&mut folders, &drives, &wsl);
    let answered = probing
        .ok()
        .and_then(|thread| thread.join().ok())
        .unwrap_or_else(|| vec![false; count]);
    let (for_favourites, for_shelf) = answered.split_at(favourites.len());
    let favourites = favourites
        .into_iter()
        .zip(for_favourites.iter().copied())
        .collect();
    let shelf = shelf.into_iter().zip(for_shelf.iter().copied()).collect();
    Found {
        favourites,
        known,
        drives,
        wsl,
        shelf,
        icons,
    }
}

/// Whether each of `paths` is a folder, each asked on a thread of its own,
/// waiting `limit` in all: one that has not answered by then is not.
pub fn probe(paths: &[String], limit: Duration) -> Vec<bool> {
    let (sender, receiver) = mpsc::channel::<(usize, bool)>();
    for (index, path) in paths.iter().enumerate() {
        let sender = sender.clone();
        let path = path.clone();
        threads::spawn("probe", move || {
            let _ = sender.send((index, std::path::Path::new(&path).is_dir()));
        });
    }
    drop(sender);
    let mut answers = vec![false; paths.len()];
    let deadline = Instant::now() + limit;
    for _ in 0..paths.len() {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok((index, is_dir)) => answers[index] = is_dir,
            Err(_) => break,
        }
    }
    answers
}

/// "120 GB", "3.4 GB", "512 MB", "1.2 TB": a size as Explorer rounds it.
pub fn size_text(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let gb = bytes as f64 / GB;
    if gb >= 1024.0 {
        format!("{:.1} TB", gb / 1024.0)
    } else if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// "120 GB free of 476 GB": what the overlay of a hovered drive says.
pub fn space_text(free: u64, total: u64) -> String {
    format!("{} free of {}", size_text(free), size_text(total))
}

/// What fraction of the volume is used, 0 to 1 (a volume of no size, or
/// more free than there is, is empty).
pub fn used_fraction(free: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (1.0 - free.min(total) as f64 / total as f64) as f32
}

/// A drive's name as Explorer gives it: "Windows (C:)", else by its kind,
/// "Local Disk (C:)", "Network (Z:)", …
pub fn drive_name(drive: &Drive) -> String {
    let letter = drive.root.trim_end_matches('\\');
    let label = if drive.label.is_empty() {
        match drive.kind {
            DriveKind::Fixed | DriveKind::Other => "Local Disk",
            DriveKind::Removable => "Removable",
            DriveKind::Network => "Network",
            DriveKind::Optical => "DVD Drive",
        }
    } else {
        &drive.label
    };
    format!("{label} ({letter})")
}

/// The sections, from what was found, as `arrangement` has them. A known
/// folder that is a favourite too is listed there only.
pub fn sections(found: &Found, arrangement: &Arrangement) -> Vec<Section> {
    let name = |kind: Kind| match kind {
        Kind::Home => "Home",
        Kind::Desktop => "Desktop",
        Kind::Documents => "Documents",
        Kind::Downloads => "Downloads",
        _ => "",
    };
    let favourite = |path: &str| {
        arrangement.shows_group(Group::Favourites)
            && found
                .favourites
                .iter()
                .any(|(listed, _)| same_folder(&listed.path, path))
    };
    let entry = |kind: Kind| match kind {
        Kind::Home => Some(Entry::Home),
        Kind::Desktop => Some(Entry::Desktop),
        Kind::Documents => Some(Entry::Documents),
        Kind::Downloads => Some(Entry::Downloads),
        _ => None,
    };
    let mut this_pc: Vec<Place> = found
        .known
        .iter()
        .filter(|(kind, path)| {
            entry(*kind).is_none_or(|e| arrangement.shows(e)) && !favourite(path)
        })
        .map(|(kind, path)| Place {
            name: name(*kind).to_string(),
            path: path.clone(),
            kind: *kind,
            detail: String::new(),
            greyed: false,
        })
        .collect();
    let drives = found
        .drives
        .iter()
        .filter(|_| arrangement.shows(Entry::Drives));
    this_pc.extend(drives.map(|drive| Place {
        name: drive_name(drive),
        path: drive.root.clone(),
        kind: Kind::Drive(drive.kind),
        // Its space is the overlay's (D15), not the row's.
        detail: String::new(),
        greyed: !drive.ready,
    }));
    // First of This PC, the way back to the start page; nothing to add it to
    // before the places are read.
    let read = !found.known.is_empty() || !found.drives.is_empty();
    if read && arrangement.shows(Entry::StartPage) {
        let start = Place {
            name: "Start page".to_string(),
            path: START.to_string(),
            kind: Kind::Start,
            detail: String::new(),
            greyed: false,
        };
        this_pc.insert(0, start);
    }
    let wsl: Vec<Place> = found
        .wsl
        .iter()
        .map(|(distribution, version)| Place {
            name: distribution.clone(),
            path: format!(r"\\wsl.localhost\{distribution}"),
            kind: Kind::Wsl,
            detail: version.map(|v| format!("WSL {v}")).unwrap_or_default(),
            greyed: false,
        })
        .collect();
    let favourites: Vec<Place> = found
        .favourites
        .iter()
        .map(|(listed, answered)| Place {
            name: listed.name.clone(),
            path: listed.path.clone(),
            kind: Kind::Favourite,
            detail: listed.key.clone(),
            greyed: !answered,
        })
        .collect();
    let shelf: Vec<Place> = found
        .shelf
        .iter()
        .map(|(path, answered)| Place {
            name: default_name(path),
            path: path.clone(),
            kind: Kind::Shelf,
            detail: String::new(),
            greyed: !answered,
        })
        .collect();
    let mut places = [favourites, this_pc, wsl, shelf];
    arrangement
        .order()
        .into_iter()
        .filter(|&group| arrangement.shows_group(group))
        .map(|group| Section {
            title: group.title(),
            places: std::mem::take(&mut places[group as usize]),
        })
        .filter(|section| !section.places.is_empty())
        .collect()
}

/// Type-ahead among `names`: the first, from `from` on (and around), whose
/// name starts with `prefix`, ignoring case.
pub fn find_prefix(names: &[&str], from: usize, prefix: &str) -> Option<usize> {
    let prefix = prefix.to_lowercase();
    if prefix.is_empty() || names.is_empty() {
        return None;
    }
    (0..names.len())
        .map(|i| (from + i) % names.len())
        .find(|&i| names[i].to_lowercase().starts_with(&prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found() -> Found {
        Found {
            favourites: Vec::new(),
            known: vec![
                (Kind::Home, r"C:\Users\me".into()),
                (Kind::Downloads, r"C:\Users\me\Downloads".into()),
            ],
            drives: vec![
                Drive {
                    root: r"C:\".into(),
                    kind: DriveKind::Fixed,
                    label: "Windows".into(),
                    free: Some(120 << 30),
                    total: Some(476 << 30),
                    fs: "NTFS".into(),
                    ready: true,
                },
                Drive {
                    root: r"D:\".into(),
                    kind: DriveKind::Optical,
                    label: String::new(),
                    free: None,
                    total: None,
                    fs: String::new(),
                    ready: false,
                },
                Drive {
                    root: r"Z:\".into(),
                    kind: DriveKind::Network,
                    label: String::new(),
                    free: None,
                    total: None,
                    fs: String::new(),
                    ready: false,
                },
            ],
            wsl: vec![("Ubuntu".into(), Some(2))],
            shelf: Vec::new(),
            icons: winicons::Icons::default(),
        }
    }

    #[test]
    fn a_favourite_is_not_listed_again_and_the_arrangement_is_followed() {
        let mut found = found();
        found.favourites = vec![(
            Listed {
                name: "Dl".into(),
                path: r"C:\Users\me\Downloads\".into(),
                key: String::new(),
            },
            true,
        )];
        let (arrangement, _) = Arrangement::parse("this-pc", "wsl, drives, start-page");
        let sections = sections(&found, &arrangement);
        let titles: Vec<&str> = sections.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["This PC", "Favourites"]);
        let names: Vec<&str> = sections[0].places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Home"]);
    }

    #[test]
    fn the_start_page_leads_this_pc() {
        let sections = sections(&found(), &Arrangement::new());
        let this_pc = sections.iter().find(|s| s.title == "This PC").unwrap();
        assert_eq!(this_pc.places[0].kind, Kind::Start);
        assert_eq!(this_pc.places[0].path, START);
    }

    #[test]
    fn this_pc_has_the_known_folders_then_the_drives_and_wsl_follows() {
        let sections = sections(&found(), &Arrangement::new());
        let titles: Vec<&str> = sections.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["This PC", "WSL"]);
        let names: Vec<&str> = sections[0].places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Start page",
                "Home",
                "Downloads",
                "Windows (C:)",
                "DVD Drive (D:)",
                "Network (Z:)"
            ]
        );
        assert_eq!(
            sections[0].places[2].detail, "",
            "the space is the overlay's, not the row's"
        );
        assert!(
            sections[0].places[4].greyed,
            "a network drive that did not answer"
        );
        assert_eq!(sections[1].places[0].path, r"\\wsl.localhost\Ubuntu");
        assert_eq!(sections[1].places[0].detail, "WSL 2");
    }

    #[test]
    fn favourites_come_first_with_their_keys_and_a_missing_one_greyed() {
        let mut found = found();
        let listed = |name: &str, key: &str| Listed {
            name: name.into(),
            path: format!(r"C:{name}"),
            key: key.into(),
        };
        found.favourites = vec![(listed("Dev", "Alt+1"), true), (listed("Gone", ""), false)];
        let sections = sections(&found, &Arrangement::new());
        assert_eq!(sections[0].title, "Favourites");
        assert_eq!(sections[0].places[0].detail, "Alt+1");
        assert!(!sections[0].places[0].greyed);
        assert!(sections[0].places[1].greyed);
        assert_eq!(sections[1].title, "This PC");
    }

    #[test]
    fn the_shelf_comes_last_named_by_its_folders_and_a_missing_one_greyed() {
        let mut found = found();
        found.shelf = vec![
            (r"C:\Dev\ypo-lite".into(), true),
            (r"D:\gone".into(), false),
        ];
        let sections = sections(&found, &Arrangement::new());
        let titles: Vec<&str> = sections.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["This PC", "WSL", "Shelf"]);
        let shelf = &sections[2].places;
        assert_eq!(shelf[0].name, "ypo-lite");
        assert_eq!(shelf[0].path, r"C:\Dev\ypo-lite");
        assert_eq!(shelf[0].kind, Kind::Shelf);
        assert!(!shelf[0].greyed);
        assert!(shelf[1].greyed);
        found.shelf.clear();
        assert_eq!(
            sections.len() - 1,
            super::sections(&found, &Arrangement::new()).len(),
            "empty: not shown"
        );
    }

    #[test]
    fn the_favourites_and_the_shelf_are_probed_together_and_told_apart() {
        let here = std::env::temp_dir().display().to_string();
        let nowhere = r"C:\surely\not\there".to_string();
        let listed = Listed {
            name: "t".into(),
            path: here.clone(),
            key: String::new(),
        };
        let found = gather(vec![listed], vec![nowhere.clone(), here.clone()]);
        assert!(found.favourites[0].1);
        assert_eq!(found.shelf, [(nowhere, false), (here, true)]);
    }

    #[test]
    fn a_folder_is_probed_and_what_is_not_one_is_not() {
        let here = std::env::temp_dir().display().to_string();
        let answers = probe(
            &[
                here,
                r"C:surely
othere"
                    .into(),
            ],
            Duration::from_secs(5),
        );
        assert_eq!(answers, [true, false]);
    }

    #[test]
    fn an_empty_section_is_left_out() {
        let mut nothing = found();
        nothing.wsl.clear();
        assert_eq!(sections(&nothing, &Arrangement::new()).len(), 1);
        assert!(sections(&Found::default(), &Arrangement::new()).is_empty());
    }

    #[test]
    fn sizes_read_as_explorer_rounds_them() {
        assert_eq!(size_text(120 << 30), "120 GB");
        assert_eq!(size_text((34 << 30) / 10), "3.4 GB");
        assert_eq!(size_text(512 << 20), "512 MB");
        assert_eq!(size_text(1_300 << 30), "1.3 TB");
        assert_eq!(space_text(120 << 30, 476 << 30), "120 GB free of 476 GB");
    }

    #[test]
    fn the_used_fraction_is_what_the_bar_shows() {
        assert!((used_fraction(120 << 30, 480 << 30) - 0.75).abs() < 1e-6);
        assert_eq!(used_fraction(0, 100), 1.0, "full");
        assert_eq!(used_fraction(100, 100), 0.0, "empty");
        assert_eq!(used_fraction(5, 0), 0.0, "no size");
        assert_eq!(used_fraction(200, 100), 0.0, "more free than there is");
    }

    #[test]
    fn type_ahead_finds_the_next_name_from_the_cursor_and_around() {
        let names = ["Home", "Desktop", "Documents", "Downloads", "Windows (C:)"];
        assert_eq!(find_prefix(&names, 0, "do"), Some(2));
        assert_eq!(find_prefix(&names, 3, "do"), Some(3));
        assert_eq!(find_prefix(&names, 4, "d"), Some(1), "around the end");
        assert_eq!(find_prefix(&names, 0, "x"), None);
        assert_eq!(find_prefix(&names, 0, "WIN"), Some(4), "ignoring case");
    }
}
