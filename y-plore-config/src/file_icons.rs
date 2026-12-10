//! The icons of the catalog that come from a file (`<icon file index>`), and
//! the icons of a file the picker shows, drawn from the real files.
//!
//! **Never read while drawing.** A path may be on a network share or a
//! sleeping disk: `ConfigApp::request_icons` (after every message) lists what
//! the screen needs that nobody has asked for, and each is read on the thread
//! pool, as PNG bytes (an icon) or a number (how many icons a file has). Until
//! it comes, and for good if there is none, a symbol stands in its place, in a
//! box of the same size, so a row does not move.
//!
//! A path is used as y-plore uses it: `%VARIABLES%` replaced, a relative path
//! taken from the folder of `y-plore.xml` (`y_plore::look::catalog::resolve`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_reactor::*;
use y_core::icon::IconCache;

/// Pixels read; drawn at up to 32 DIPs.
const LOADED: i32 = 32;

/// One icon of one file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileIcon {
    pub path: PathBuf,
    pub index: i32,
}

enum State {
    Loading,
    Ready(EncodedImage),
    /// Asked for and nothing came: the symbol stays.
    Missing,
}

/// The file's path as y-plore reads it, from `written` in `y-plore.xml`,
/// whose folder is `base`.
pub fn resolve(written: &str, base: &Path) -> PathBuf {
    y_plore::look::catalog::resolve(written, base, |name| std::env::var(name).ok())
}

/// What has been read, or asked for.
#[derive(Default)]
pub struct FileIcons {
    icons: HashMap<FileIcon, State>,
    /// How many icons each file has; `None` while it is being counted.
    counts: HashMap<PathBuf, Option<u32>>,
}

impl FileIcons {
    /// Marks `icon` as asked for: whether it has to be read (it never was).
    pub fn ask(&mut self, icon: &FileIcon) -> bool {
        if self.icons.contains_key(icon) {
            return false;
        }
        self.icons.insert(icon.clone(), State::Loading);
        true
    }

    /// Marks the count of `path` as asked for: whether it has to be counted.
    pub fn ask_count(&mut self, path: &Path) -> bool {
        if self.counts.contains_key(path) {
            return false;
        }
        self.counts.insert(path.to_owned(), None);
        true
    }

    pub fn loaded(&mut self, icon: FileIcon, png: Option<Vec<u8>>) {
        let state = match png {
            Some(bytes) => State::Ready(EncodedImage::new(bytes)),
            None => State::Missing,
        };
        self.icons.insert(icon, state);
    }

    pub fn counted(&mut self, path: PathBuf, count: u32) {
        self.counts.insert(path, Some(count));
    }

    /// How many icons `path` has, once counted.
    pub fn count(&self, path: &Path) -> Option<u32> {
        self.counts.get(path).copied().flatten()
    }

    /// Whether `icon` was read and there is none.
    pub fn is_missing(&self, icon: &FileIcon) -> bool {
        matches!(self.icons.get(icon), Some(State::Missing))
    }

    /// `icon` at `size` DIPs, or `None` while it is read and when there is
    /// none.
    pub fn image(&self, icon: &FileIcon, size: f64) -> Option<View> {
        match self.icons.get(icon)? {
            State::Ready(data) => Some(
                Image::new()
                    .source_data(data.clone())
                    .stretch(Stretch::Uniform)
                    .width(size)
                    .height(size)
                    .into(),
            ),
            State::Loading | State::Missing => None,
        }
    }

    /// Forgets what was read: a file may have changed (Reload).
    pub fn clear(&mut self) {
        self.icons.clear();
        self.counts.clear();
    }
}

/// Reads `icon` as PNG bytes. On a pool thread: it may block.
pub fn load_png(icon: &FileIcon) -> Option<Vec<u8>> {
    // The shell wants COM on the calling thread; a pool thread has none yet.
    let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let png = IconCache::new()
        .for_file(&icon.path.to_string_lossy(), Some(icon.index))
        .and_then(|loaded| loaded.to_png(LOADED));
    if entered {
        unsafe { CoUninitialize() };
    }
    png
}

/// How many icons the file `path` has. On a pool thread: it may block.
pub fn count(path: &Path) -> u32 {
    y_core::icon::count_in_file(&path.to_string_lossy())
}

/// `image`, or `symbol` while there is none, in a `size` box.
pub fn picture_or(image: Option<View>, symbol: Symbol, size: f64) -> View {
    let inner: View = image.unwrap_or_else(|| SymbolIcon::new().symbol(symbol).into());
    Border::new()
        .width(size)
        .height(size)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(inner)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_asked_for_once_and_a_path_is_read_as_y_plore_reads_it() {
        let mut icons = FileIcons::default();
        let icon = FileIcon {
            path: PathBuf::from(r"C:\x.ico"),
            index: 0,
        };
        assert!(icons.ask(&icon));
        assert!(!icons.ask(&icon));
        assert!(icons.image(&icon, 16.0).is_none());
        icons.loaded(icon.clone(), None);
        assert!(icons.is_missing(&icon));
        assert!(icons.ask_count(Path::new(r"C:\x.ico")));
        assert_eq!(icons.count(Path::new(r"C:\x.ico")), None);
        icons.counted(PathBuf::from(r"C:\x.ico"), 3);
        assert_eq!(icons.count(Path::new(r"C:\x.ico")), Some(3));

        let base = Path::new(r"C:\Tools");
        assert_eq!(
            resolve(r"icons\a.ico", base),
            PathBuf::from(r"C:\Tools\icons\a.ico")
        );
        assert_eq!(resolve(r"D:\a.ico", base), PathBuf::from(r"D:\a.ico"));
    }
}
