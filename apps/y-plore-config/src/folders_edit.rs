//! What the folders screens change in `y-plore-folders.xml` (plan, Phase 8).
//!
//! **Live, never held.** An edit is applied to the file at once, through
//! `y_plore::folders::update`, the function y-plore writes with: it reads the
//! file, applies the edit, and writes it whole unless it changed meanwhile
//! (then it starts again). So the editor never holds a copy that could
//! overwrite y-plore's last change. [`apply`] is the edit, pure, as `update`
//! runs it; its error says why nothing changed.
//!
//! An entry is named by its **path**, not its place: the file may have been
//! changed by y-plore between the drawing and the click, and a place would
//! then point at another folder.
//!
//! **Undo** is one level: what the file said before the edit and after it.
//! It is written back only if the file still says what the edit left, so an
//! Undo never takes back a change y-plore made since (see
//! [`FolderUndo::revert`]).

use std::path::Path;
use std::sync::Arc;

use y_plore::arrange::Arrangement;
use y_plore::folders::{self, Folders};
use y_plore::look::Look;
use y_plore::settings::edit::is_full_path;
use y_plore::settings::favourites::{Favourite, Keys, default_name, same_folder};
use y_plore::settings::git::Change;
use y_plore::vcs::trust::{Allowed, Entry};

/// One change of `y-plore-folders.xml`.
#[derive(Debug, Clone, PartialEq)]
pub enum FolderEdit {
    /// How the Places are arranged, whole.
    Places(Arrangement),
    AddFavourite(String),
    /// Its look stays the folder's (moved to Folder looks), as y-plore does.
    RemoveFavourite(String),
    /// One place later (`true`) or earlier.
    MoveFavourite(String, bool),
    /// The folder a favourite opens: from `.0` to `.1`.
    FavouritePath(String, String),
    /// Its name as typed; empty: the folder's own.
    FavouriteName(String, String),
    /// Its own key; `None`: `Alt+1`…`Alt+9` by its place, as y-plore gives.
    FavouriteKey(String, Option<Keys>),
    FavouriteIcon(String, Option<Arc<str>>),
    FavouriteColor(String, Option<Arc<str>>),
    /// A folder given a first look.
    AddLook(String, Look),
    RemoveLook(String),
    LookPath(String, String),
    /// Taking the icon and the colour both away takes the look away.
    LookIcon(String, Option<Arc<str>>),
    LookColor(String, Option<Arc<str>>),
    /// A folder git may run in: trusted, with its subfolders or not. Only
    /// after the confirming sentence (D8).
    AddTrust(String, bool),
    RemoveTrust(String),
    /// `trust`: yes, no, `None` as the folder above. `Some(true)` only after
    /// the confirming sentence.
    Trust(String, Option<bool>),
    Subfolders(String, bool),
    /// `show`: git shown there by default; `None` as the folder above.
    Show(String, Option<bool>),
    /// One accepted finding taken away: git stops there until it is asked
    /// again. The editor never adds one (D8).
    RemoveAllow(String, Allowed),
    /// The clean-up (Missing folders): these entries taken out, in one write
    /// (one Undo). A favourite goes with its look: its folder is gone.
    RemoveEntries(Vec<(FolderKind, String)>),
}

/// Which list of the file an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderKind {
    Favourite,
    Look,
    Trust,
}

impl FolderKind {
    pub fn title(self) -> &'static str {
        match self {
            FolderKind::Favourite => "Favourite",
            FolderKind::Look => "Folder look",
            FolderKind::Trust => "Git trust",
        }
    }
}

impl FolderEdit {
    /// Whether this edit gives trust, and so needs the confirming sentence.
    pub fn trusts(&self) -> bool {
        matches!(
            self,
            FolderEdit::AddTrust(..) | FolderEdit::Trust(_, Some(true))
        )
    }

    /// What the bar says beside Undo after this edit.
    pub fn label(&self) -> String {
        let name = |path: &str| default_name(path);
        match self {
            FolderEdit::Places(_) => "Changed the Places".to_owned(),
            FolderEdit::AddFavourite(path) => format!("Added the favourite {}", name(path)),
            FolderEdit::RemoveFavourite(path) => format!("Removed the favourite {}", name(path)),
            FolderEdit::MoveFavourite(path, _) => format!("Moved the favourite {}", name(path)),
            FolderEdit::FavouritePath(path, _) | FolderEdit::LookPath(path, _) => {
                format!("Changed the folder of {}", name(path))
            }
            FolderEdit::FavouriteName(path, _) => format!("Renamed the favourite {}", name(path)),
            FolderEdit::FavouriteKey(path, _) => format!("Changed the key of {}", name(path)),
            FolderEdit::FavouriteIcon(path, _)
            | FolderEdit::FavouriteColor(path, _)
            | FolderEdit::LookIcon(path, _)
            | FolderEdit::LookColor(path, _) => format!("Changed the look of {}", name(path)),
            FolderEdit::AddLook(path, _) => format!("Gave {} a look", name(path)),
            FolderEdit::RemoveLook(path) => format!("Removed the look of {}", name(path)),
            FolderEdit::AddTrust(path, _) => format!("Trusted {}", name(path)),
            FolderEdit::RemoveTrust(path) => format!("Removed the git entry of {}", name(path)),
            FolderEdit::Trust(path, _)
            | FolderEdit::Subfolders(path, _)
            | FolderEdit::Show(path, _) => format!("Changed git in {}", name(path)),
            FolderEdit::RemoveAllow(path, _) => {
                format!("Removed an accepted setting of {}", name(path))
            }
            FolderEdit::RemoveEntries(entries) => match entries.as_slice() {
                [(_, path)] => format!("Removed the entry of {}", name(path)),
                _ => format!("Removed {} entries", entries.len()),
            },
        }
    }
}

fn favourite<'a>(folders: &'a mut Folders, path: &str) -> Result<&'a mut Favourite, String> {
    folders
        .favourites
        .iter_mut()
        .find(|f| same_folder(&f.path, path))
        .ok_or_else(|| format!("{path} is no longer a favourite"))
}

fn trust_entry(folders: &Folders, path: &str) -> Result<Entry, String> {
    folders
        .trust
        .entry(path)
        .cloned()
        .ok_or_else(|| format!("{path} no longer has a git entry"))
}

fn look_of(folders: &Folders, path: &str) -> Result<Look, String> {
    folders
        .looks
        .get(path)
        .cloned()
        .ok_or_else(|| format!("{path} no longer has a look"))
}

/// A path as the file keeps one: trimmed, with `\`, full.
fn full(path: &str) -> Result<String, String> {
    let path = path.trim().replace('/', "\\");
    if is_full_path(&path) {
        Ok(path)
    } else {
        Err(format!("{path} is not a full path"))
    }
}

/// `edit` made to `folders`: what `folders::update` runs. The error says why
/// nothing changed.
pub fn apply(folders: &mut Folders, edit: &FolderEdit) -> Result<(), String> {
    match edit {
        FolderEdit::Places(arrangement) => {
            folders.places = *arrangement;
            Ok(())
        }
        FolderEdit::AddFavourite(path) => folders.add_favourite(&full(path)?),
        FolderEdit::RemoveFavourite(path) => folders.remove_favourite(path),
        FolderEdit::MoveFavourite(path, down) => {
            let list = &mut folders.favourites;
            let at = list
                .iter()
                .position(|f| same_folder(&f.path, path))
                .ok_or_else(|| format!("{path} is no longer a favourite"))?;
            let other = if *down { at + 1 } else { at.wrapping_sub(1) };
            if other < list.len() {
                list.swap(at, other);
            }
            Ok(())
        }
        FolderEdit::FavouritePath(path, new) => {
            let new = full(new)?;
            if same_folder(path, &new) {
                return Ok(());
            }
            if folders.favourite(&new).is_some() {
                return Err(format!("{new} is already a favourite"));
            }
            // The new folder's look, if it had one, becomes the favourite's.
            let old_look = folders.looks.get(&new).cloned();
            let favourite = favourite(folders, path)?;
            let named_by_folder = favourite.name == default_name(&favourite.path);
            favourite.path = new.clone();
            if named_by_folder {
                favourite.name = default_name(&new);
            }
            if let Some(look) = old_look {
                if favourite.look.is_default() {
                    favourite.look = look;
                }
                folders.looks.set(&new, Look::default());
            }
            Ok(())
        }
        FolderEdit::FavouriteName(path, name) => {
            let favourite = favourite(folders, path)?;
            let name = name.trim();
            favourite.name = if name.is_empty() {
                default_name(&favourite.path)
            } else {
                name.to_owned()
            };
            Ok(())
        }
        FolderEdit::FavouriteKey(path, key) => {
            favourite(folders, path)?.key = *key;
            Ok(())
        }
        FolderEdit::FavouriteIcon(path, icon) => {
            // `folder` is the folder's own icon: none.
            favourite(folders, path)?.look.icon = Look::parse(icon.as_deref(), None).icon;
            Ok(())
        }
        FolderEdit::FavouriteColor(path, color) => {
            favourite(folders, path)?.look.color = color.clone();
            Ok(())
        }
        FolderEdit::AddLook(path, look) => {
            let path = full(path)?;
            if folders.favourite(&path).is_some() {
                return Err(format!(
                    "{path} is a favourite: its look is on the Favourites screen"
                ));
            }
            if folders.looks.get(&path).is_some() {
                return Err(format!("{path} already has a look"));
            }
            folders.looks.set(&path, look.clone());
            Ok(())
        }
        FolderEdit::RemoveLook(path) => {
            look_of(folders, path)?;
            folders.looks.set(path, Look::default());
            Ok(())
        }
        FolderEdit::LookPath(path, new) => {
            let new = full(new)?;
            if same_folder(path, &new) {
                return Ok(());
            }
            if folders.favourite(&new).is_some() || folders.looks.get(&new).is_some() {
                return Err(format!("{new} already has a look"));
            }
            let at = folders
                .looks
                .list
                .iter()
                .position(|(f, _)| same_folder(f, path))
                .ok_or_else(|| format!("{path} no longer has a look"))?;
            folders.looks.list[at].0 = new;
            Ok(())
        }
        FolderEdit::LookIcon(path, icon) => {
            let mut look = look_of(folders, path)?;
            look.icon = Look::parse(icon.as_deref(), None).icon;
            folders.looks.set(path, look);
            Ok(())
        }
        FolderEdit::LookColor(path, color) => {
            let mut look = look_of(folders, path)?;
            look.color = color.clone();
            folders.looks.set(path, look);
            Ok(())
        }
        FolderEdit::AddTrust(path, subfolders) => {
            let path = full(path)?;
            if folders.trust.entry(&path).is_some() {
                return Err(format!("{path} already has a git entry"));
            }
            folders.change_trust(&[Change::Set(Entry {
                path,
                trust: Some(true),
                subfolders: *subfolders,
                show: None,
                allow: Vec::new(),
            })])
        }
        FolderEdit::RemoveTrust(path) => folders.change_trust(&[Change::Remove(path.clone())]),
        FolderEdit::Trust(path, trust) => {
            let mut entry = trust_entry(folders, path)?;
            entry.trust = *trust;
            folders.change_trust(&[Change::Set(entry)])
        }
        FolderEdit::Subfolders(path, on) => {
            let mut entry = trust_entry(folders, path)?;
            entry.subfolders = *on;
            folders.change_trust(&[Change::Set(entry)])
        }
        FolderEdit::Show(path, show) => {
            let mut entry = trust_entry(folders, path)?;
            entry.show = *show;
            folders.change_trust(&[Change::Set(entry)])
        }
        FolderEdit::RemoveEntries(entries) => {
            let mut removed = 0;
            for (kind, path) in entries {
                let before = (
                    folders.favourites.len(),
                    folders.looks.list.len(),
                    folders.trust.0.len(),
                );
                match kind {
                    FolderKind::Favourite => {
                        folders.favourites.retain(|f| !same_folder(&f.path, path))
                    }
                    FolderKind::Look => {
                        folders.looks.set(path, Look::default());
                    }
                    FolderKind::Trust => folders.trust.0.retain(|e| !same_folder(&e.path, path)),
                }
                let after = (
                    folders.favourites.len(),
                    folders.looks.list.len(),
                    folders.trust.0.len(),
                );
                if after != before {
                    removed += 1;
                }
            }
            if removed == 0 && !entries.is_empty() {
                return Err("those entries are no longer in the file".to_owned());
            }
            Ok(())
        }
        FolderEdit::RemoveAllow(path, allowed) => {
            let mut entry = trust_entry(folders, path)?;
            let before = entry.allow.len();
            entry.allow.retain(|a| a != allowed);
            if entry.allow.len() == before {
                return Err("that accepted setting is no longer there".to_owned());
            }
            folders.change_trust(&[Change::Set(entry)])
        }
    }
}

/// What the file said before an edit and what the edit left: what Undo
/// writes back.
#[derive(Debug, Clone)]
pub struct FolderUndo {
    pub before: Folders,
    pub after: Folders,
}

impl FolderUndo {
    /// The file back as it was before the edit, if it still says what the
    /// edit left; else nothing is written and the error says why.
    pub fn revert(&self, file: &Path) -> Result<(), String> {
        folders::update(file, |now| {
            if *now != self.after {
                return Err(format!(
                    "{} was changed since (by Y-Plore?): nothing is undone",
                    folders::FILE_NAME
                ));
            }
            *now = self.before.clone();
            Ok(())
        })
    }
}

/// `edit` written to the file at `file` at once. `Some` undo when the file
/// changed.
pub fn write(file: &Path, edit: &FolderEdit) -> Result<Option<FolderUndo>, String> {
    let (before, after) = folders::update(file, |now| {
        let before = now.clone();
        apply(now, edit)?;
        Ok((before, now.clone()))
    })?;
    Ok((before != after).then_some(FolderUndo { before, after }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "y-plore-config-folders-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(folders::FILE_NAME)
    }

    fn with(edits: &[FolderEdit]) -> Folders {
        let mut folders = Folders::default();
        for edit in edits {
            apply(&mut folders, edit).unwrap();
        }
        folders
    }

    #[test]
    fn a_favourite_is_named_by_its_folder_moved_and_keeps_its_look_when_removed() {
        let mut f = with(&[
            FolderEdit::AddFavourite(r"C:\Dev".into()),
            FolderEdit::AddFavourite("D:/Photos".into()),
            FolderEdit::FavouriteColor(r"C:\Dev".into(), Some("blue".into())),
        ]);
        assert_eq!(f.favourites[1].path, r"D:\Photos");
        apply(&mut f, &FolderEdit::MoveFavourite(r"c:\dev".into(), true)).unwrap();
        assert_eq!(f.favourites[0].name, "Photos");
        // The last cannot go further: nothing changes, no error.
        apply(&mut f, &FolderEdit::MoveFavourite(r"C:\Dev".into(), true)).unwrap();
        assert_eq!(f.favourites[1].name, "Dev");

        apply(
            &mut f,
            &FolderEdit::FavouriteName(r"C:\Dev".into(), "  ".into()),
        )
        .unwrap();
        assert_eq!(f.favourites[1].name, "Dev", "empty is the folder's name");
        apply(
            &mut f,
            &FolderEdit::FavouritePath(r"C:\Dev".into(), r"C:\Src".into()),
        )
        .unwrap();
        assert_eq!(
            f.favourites[1].name, "Src",
            "named by its folder, it follows"
        );

        apply(&mut f, &FolderEdit::RemoveFavourite(r"C:\Src".into())).unwrap();
        assert_eq!(
            f.looks.get(r"C:\Src").and_then(|l| l.color.as_deref()),
            Some("blue")
        );
        assert!(apply(&mut f, &FolderEdit::AddFavourite("Dev".into())).is_err());
        assert!(apply(&mut f, &FolderEdit::RemoveFavourite(r"C:\Src".into())).is_err());
    }

    #[test]
    fn an_icon_keeps_the_colour_and_a_look_without_either_goes() {
        let mut f = with(&[
            FolderEdit::AddFavourite(r"C:\Dev".into()),
            FolderEdit::FavouriteColor(r"C:\Dev".into(), Some("blue".into())),
            FolderEdit::FavouriteIcon(r"C:\Dev".into(), Some("code".into())),
        ]);
        assert_eq!(
            f.favourites[0].look,
            Look::parse(Some("code"), Some("blue"))
        );

        let look = Look::parse(Some("star"), None);
        apply(&mut f, &FolderEdit::AddLook(r"D:\Photos".into(), look)).unwrap();
        assert!(
            apply(
                &mut f,
                &FolderEdit::AddLook(r"C:\Dev".into(), Look::default())
            )
            .is_err(),
            "a favourite's look is its own"
        );
        apply(&mut f, &FolderEdit::LookIcon(r"D:\Photos".into(), None)).unwrap();
        assert!(f.looks.get(r"D:\Photos").is_none(), "nothing left: no look");
    }

    #[test]
    fn trust_is_added_changed_and_an_allow_removed() {
        let mut f = with(&[FolderEdit::AddTrust(r"C:\Dev".into(), true)]);
        assert!(FolderEdit::AddTrust(String::new(), false).trusts());
        assert!(FolderEdit::Trust(String::new(), Some(true)).trusts());
        assert!(!FolderEdit::Trust(String::new(), None).trusts());
        let entry = f.trust.entry(r"C:\Dev").unwrap().clone();
        assert_eq!((entry.trust, entry.subfolders), (Some(true), true));

        f.trust.0[0].allow.push(Allowed {
            file: ".git/config".into(),
            key: "core.fsmonitor".into(),
            value: "x".into(),
        });
        let allowed = f.trust.0[0].allow[0].clone();
        apply(
            &mut f,
            &FolderEdit::RemoveAllow(r"C:\Dev".into(), allowed.clone()),
        )
        .unwrap();
        assert!(apply(&mut f, &FolderEdit::RemoveAllow(r"C:\Dev".into(), allowed)).is_err());
        apply(&mut f, &FolderEdit::Trust(r"C:\Dev".into(), None)).unwrap();
        apply(&mut f, &FolderEdit::Show(r"C:\Dev".into(), Some(false))).unwrap();
        assert_eq!(f.trust.0[0].trust, None);
        assert!(apply(&mut f, &FolderEdit::AddTrust("relative".into(), false)).is_err());
        apply(&mut f, &FolderEdit::RemoveTrust(r"C:\Dev".into())).unwrap();
        assert!(f.trust.0.is_empty());
    }

    #[test]
    fn an_edit_is_written_at_once_and_undone_unless_the_file_changed_since() {
        let file = temp_file("undo");
        let undo = write(&file, &FolderEdit::AddFavourite(r"C:\Dev".into()))
            .unwrap()
            .expect("a change");
        assert_eq!(folders::load_from(&file).folders.favourites.len(), 1);
        assert!(
            write(&file, &FolderEdit::MoveFavourite(r"C:\Dev".into(), true))
                .unwrap()
                .is_none(),
            "no change, no undo"
        );
        undo.revert(&file).unwrap();
        assert!(folders::load_from(&file).folders.favourites.is_empty());

        // y-plore adds a favourite after ours: our Undo no longer applies.
        let undo = write(&file, &FolderEdit::AddFavourite(r"C:\Dev".into()))
            .unwrap()
            .unwrap();
        write(&file, &FolderEdit::AddFavourite(r"D:\Other".into())).unwrap();
        assert!(undo.revert(&file).is_err());
        assert_eq!(folders::load_from(&file).folders.favourites.len(), 2);

        // A file with a mistake is not written.
        std::fs::write(&file, "<y-plore-folders><nope/></y-plore-folders>").unwrap();
        assert!(write(&file, &FolderEdit::AddFavourite(r"E:\".into())).is_err());
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_clean_up_removes_several_entries_and_a_favourite_with_its_look() {
        let mut f = with(&[
            FolderEdit::AddFavourite(r"E:\Old".into()),
            FolderEdit::FavouriteColor(r"E:\Old".into(), Some("blue".into())),
            FolderEdit::AddLook(r"E:\Photos".into(), Look::parse(Some("star"), None)),
            FolderEdit::AddTrust(r"E:\Dev".into(), false),
            FolderEdit::AddFavourite(r"C:\Kept".into()),
        ]);
        let edit = FolderEdit::RemoveEntries(vec![
            (FolderKind::Favourite, r"e:\old".into()),
            (FolderKind::Look, r"E:\Photos".into()),
            (FolderKind::Trust, r"E:\Dev".into()),
        ]);
        assert_eq!(edit.label(), "Removed 3 entries");
        apply(&mut f, &edit).unwrap();
        assert_eq!(f.favourites.len(), 1);
        assert!(f.looks.list.is_empty(), "the favourite's look did not move");
        assert!(f.trust.0.is_empty());
        assert!(apply(&mut f, &edit).is_err(), "already gone");
    }
}
