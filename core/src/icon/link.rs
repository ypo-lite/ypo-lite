//! The icon of a shortcut (`.lnk`), read as spike S11 found: the link's own
//! icon, else its target's if that is a program or an icon file, through
//! `IShellLinkW` and [`Icon::extract`] (4 DLLs and +0.25 MB, once; the
//! `SHGetFileInfoW` way loads 23 and takes a slot, S21).
//!
//! What [`of_link`] does **not** do is the shell's own look of a shortcut: a
//! target that is a folder or a document has no icon to extract, and the arrow
//! is not drawn. The first is the caller's to dress ([`LinkIcon::OfTarget`]
//! says what the target is); the second is [`link_arrow`], so a caller that
//! has its own picture of the type can put the arrow on that.
//!
//! These read files: for a thread that may wait, and not for a path on a
//! share or a file only online unless the caller wants that (see
//! [`super::guard`]). A shortcut whose icon or target is such a file is not
//! followed.

use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_LINK, ShellLink,
};
use windows::core::{HSTRING, Interface};

use super::Icon;
use super::guard::{is_here, is_remote};
use crate::text::expand_env;

/// What a shortcut shows.
pub enum LinkIcon {
    /// An icon to extract: the one the link names, or its target's, a program
    /// or an icon file.
    Own(Icon),
    /// The link names none and its target has none of its own (a folder or a
    /// document): it shows **its type's**. `attributes` are the target's, as
    /// `GetFileAttributesW` gives them (the folder bit says which kind).
    OfTarget { target: String, attributes: u32 },
}

impl LinkIcon {
    /// Whether the target is a folder.
    pub fn is_folder(attributes: u32) -> bool {
        attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }
}

/// The icon of the shortcut at `path`, `size` pixels. `None`: the link cannot
/// be read, has nothing to show, or points at what must not be read (a share,
/// a file only online). Makes sure the thread has a COM apartment.
pub fn of_link(path: &str, size: i32) -> Option<LinkIcon> {
    let link = read_link(path)?;
    if !link.icon.is_empty() {
        let file = usable(&link.icon)?.0;
        return Icon::extract(&file, link.index, size).map(LinkIcon::Own);
    }
    let (target, attributes) = usable(&link.target)?;
    if !LinkIcon::is_folder(attributes) && has_extension(&target, &["exe", "ico", "scr"]) {
        return Icon::extract(&target, 0, size).map(LinkIcon::Own);
    }
    Some(LinkIcon::OfTarget { target, attributes })
}

/// `base` with Windows' shortcut arrow on it, both `size` pixels. The arrow's
/// place is read from the shell, no icon is loaded for it but the arrow.
pub fn link_arrow(base: &Icon, size: i32) -> Option<Icon> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given; only where the icon is.
    unsafe { SHGetStockIconInfo(SIID_LINK, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let arrow = Icon::extract(&text(&info.szPath), info.iIcon, size)?;
    let pixels: Vec<u32> = base
        .to_straight_pixels(size)?
        .into_iter()
        .zip(arrow.to_straight_pixels(size)?)
        .map(|(under, over)| crate::color::over(under, over))
        .collect();
    Icon::from_pixels(size, &pixels)
}

fn has_extension(name: &str, among: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| among.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

/// The file a shortcut names, with `%VAR%` replaced, and its attributes, if
/// it is there to be read and not a share or a file only online.
fn usable(written: &str) -> Option<(String, u32)> {
    if written.is_empty() {
        return None;
    }
    let file = expand_env(written);
    if is_remote(&file) {
        return None;
    }
    // SAFETY: a NUL-terminated path; asks about the file without opening it.
    let attributes = unsafe { GetFileAttributesW(&HSTRING::from(file.as_str())) };
    (attributes != INVALID_FILE_ATTRIBUTES && is_here(attributes)).then_some((file, attributes))
}

/// What a `.lnk` says: either text may be empty.
struct Link {
    icon: String,
    index: i32,
    target: String,
}

fn read_link(path: &str) -> Option<Link> {
    crate::com::ensure_apartment();
    let mut icon = [0u16; 1024];
    let mut target = [0u16; 1024];
    let mut index = 0;
    // SAFETY: the thread is in an apartment; the buffers outlive the calls.
    // The link is read as it is: no search for a target that moved.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(path), STGM_READ)
            .ok()?;
        link.GetIconLocation(&mut icon, &mut index).ok()?;
        let mut data = WIN32_FIND_DATAW::default();
        // 4: SLGP_RAWPATH, the path as stored. A link to what is no file
        // (a control panel, a packaged app) has none.
        let _ = link.GetPath(&mut target, &mut data, 4);
    }
    Some(Link {
        icon: text(&icon),
        index,
        target: text(&target),
    })
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Shortcuts made in a folder of their own under the temporary one.
    struct Links {
        folder: PathBuf,
    }

    impl Links {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("y-core-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self { folder }
        }

        fn make(&self, name: &str, target: &str, icon: Option<(&str, i32)>) -> String {
            crate::com::ensure_apartment();
            let at = self.folder.join(name);
            // SAFETY: the thread is in an apartment; the strings outlive the calls.
            unsafe {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(&HSTRING::from(target)).unwrap();
                if let Some((file, index)) = icon {
                    link.SetIconLocation(&HSTRING::from(file), index).unwrap();
                }
                link.cast::<IPersistFile>()
                    .unwrap()
                    .Save(&HSTRING::from(at.as_path()), true)
                    .unwrap();
            }
            at.display().to_string()
        }
    }

    impl Drop for Links {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn windows() -> String {
        std::env::var("SystemRoot").unwrap()
    }

    #[test]
    fn a_shortcut_to_a_program_shows_the_programs_icon() {
        let links = Links::new("link-program");
        let explorer = format!(r"{}\explorer.exe", windows());
        let link = links.make("to-program.lnk", &explorer, None);
        assert!(matches!(of_link(&link, 16), Some(LinkIcon::Own(_))));
    }

    #[test]
    fn a_shortcut_with_an_icon_of_its_own_shows_that() {
        let links = Links::new("link-icon");
        let notepad = format!(r"{}\notepad.exe", windows());
        let imageres = format!(r"{}\System32\imageres.dll", windows());
        let link = links.make("own.lnk", &notepad, Some((&imageres, 3)));
        let Some(LinkIcon::Own(icon)) = of_link(&link, 16) else {
            panic!("an icon of its own");
        };
        let expected = Icon::extract(&imageres, 3, 16).unwrap();
        assert_eq!(icon.to_pixels(16), expected.to_pixels(16));
    }

    #[test]
    fn a_shortcut_to_a_folder_or_a_document_says_what_its_target_is() {
        let links = Links::new("link-target");
        let folder = links.make("to-folder.lnk", &windows(), None);
        let Some(LinkIcon::OfTarget { target, attributes }) = of_link(&folder, 16) else {
            panic!("a folder");
        };
        assert_eq!(target, windows());
        assert!(LinkIcon::is_folder(attributes));

        let text = links.folder.join("notes.txt");
        std::fs::write(&text, "x").unwrap();
        let document = links.make("to-text.lnk", &text.display().to_string(), None);
        let Some(LinkIcon::OfTarget { attributes, .. }) = of_link(&document, 16) else {
            panic!("a document");
        };
        assert!(!LinkIcon::is_folder(attributes));
    }

    #[test]
    fn a_broken_shortcut_or_a_file_that_is_not_one_shows_nothing() {
        let links = Links::new("link-broken");
        let broken = links.make("broken.lnk", r"C:\no\such\program.exe", None);
        assert!(of_link(&broken, 16).is_none());
        assert!(of_link(r"C:\no\such\link.lnk", 16).is_none());
    }

    #[test]
    fn the_arrow_is_drawn_over_the_icon_in_the_lower_left_quarter() {
        let explorer = format!(r"{}\explorer.exe", windows());
        let base = Icon::extract(&explorer, 0, 32).unwrap();
        let with = link_arrow(&base, 32).expect("an arrow");
        let (under, over) = (
            base.to_straight_pixels(32).unwrap(),
            with.to_straight_pixels(32).unwrap(),
        );
        // A round trip through premultiplied alpha moves a faint pixel by a
        // little: only a real change counts.
        let apart = |a: u32, b: u32| {
            a.to_le_bytes()
                .iter()
                .zip(b.to_le_bytes())
                .any(|(x, y)| x.abs_diff(y) > 8)
        };
        let changed: Vec<(usize, usize)> = (0..under.len())
            .filter(|&i| apart(under[i], over[i]))
            .map(|i| (i % 32, i / 32))
            .collect();
        let in_arrow = |&&(x, y): &&(usize, usize)| x < 16 && y >= 16;
        let arrow = changed.iter().filter(|p| in_arrow(p)).count();
        let elsewhere: Vec<_> = changed.iter().filter(|p| !in_arrow(p)).collect();
        assert!(arrow > 50, "the arrow shows: {changed:?}");
        // The round trip may still move a pixel or two of a soft edge.
        assert!(
            elsewhere.len() <= 4,
            "only the lower left quarter: {elsewhere:?}"
        );
    }

    #[test]
    fn only_programs_and_icon_files_carry_an_icon_to_extract() {
        for name in ["a.exe", "A.ICO", "x.scr"] {
            assert!(has_extension(name, &["exe", "ico", "scr"]), "{name}");
        }
        for name in ["a.txt", "exe", "a.exe.txt", ""] {
            assert!(!has_extension(name, &["exe", "ico", "scr"]), "{name}");
        }
    }
}
