//! Finding the icon of a file, a folder, a stock icon or a Store app,
//! synchronously, with a small cache.
//!
//! The icons are made the lean way (spikes S11, S12 and S21 of `apps/y-plore/docs/
//! spikes.md`, `crates/core/docs/design/icons.md`): the **place** of an icon
//! is read ([`super::locate`]) and [`Icon::extract`] draws it at the size
//! asked. That loads no DLL, takes no slot of the system image list and never
//! failed from several threads, which the shell calls that *make* an icon
//! (`SHGetFileInfoW(SHGFI_ICON)`, `SHGSI_ICON`) do: a `.lnk` cost 23 DLLs and
//! 1.4 MB, a stock icon a slot, and 75 % of them were lost from four threads.
//!
//! * **A program, library or icon file** (`.exe .dll .ico`, optionally one of
//!   several by index, the `,6` in PortAL's `ico="...,6"`) is extracted from
//!   the file. A negative index is a *resource id* (the `"shell32.dll,-41"`
//!   convention of a `.lnk`'s icon location, which survives a Windows that
//!   reordered a DLL's icons); nothing special-cases the sign.
//! * **A shortcut** shows what [`super::link::of_link`] reads from it, with
//!   the shell's arrow ([`super::link::link_arrow`]): its own icon, or its
//!   target's.
//! * **Any other file** shows the icon of its *type*, one shell lookup per
//!   extension: the type's `DefaultIcon` ([`super::load::of_type`]); for a type
//!   with none (its icon is a package resource, as Notepad's `.txt`; the 20 of
//!   68 common types of S21) the system image list by extension
//!   ([`super::load::of_type_by_shell`], the heavy one, only for these); and at
//!   the last our own plain document ([`super::load::fallback`]). The file need
//!   not exist.
//! * **A folder, a stock icon**: their places.
//! * **A Store app** has no file of its own: its logo is read from its package
//!   ([`super::package`]: manifest, best variant, own PNG reader), which loads
//!   no DLL; only a logo that way cannot give (one only in `resources.pri`)
//!   goes to the shell's image factory, retried (it costs some 45 DLLs and
//!   6 MB that stay: seen in y-pop at the first search).
//!
//! # Size
//!
//! [`IconCache::new`] serves the small icons a menu draws (`SM_CXSMICON`); a
//! cache made with [`IconCache::with_size`] serves icons drawn that large. The
//! icon is made **at that size**: the shell picks the frame closest to it (a
//! program's 48 and 256 px frames need no image factory), which at 20 and 24 px
//! is the frame Explorer shows, sharper than a 32 px icon scaled down (looked
//! at in S21). A cache holds one size, so its keys do not carry it. An icon is
//! still scaled to the exact size when drawn (`Icon::to_bitmap`).
//!
//! Synchronous only: reading a file (a program, a shortcut) can block on a
//! share or a removable disk. A loader that must not wait calls the functions
//! of [`super::load`], [`super::link`] and [`super::guard`] from its own
//! thread; this cache is the simple map over them.

use std::collections::HashMap;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SHSTOCKICONID,
    SIID_APPLICATION, SIID_AUDIOFILES, SIID_DELETE, SIID_DESKTOPPC, SIID_DOCNOASSOC, SIID_DRIVECD,
    SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVEREMOVE, SIID_ERROR, SIID_FIND, SIID_FOLDER,
    SIID_FOLDEROPEN, SIID_HELP, SIID_IMAGEFILES, SIID_INFO, SIID_KEY, SIID_LINK, SIID_LOCK,
    SIID_MYNETWORK, SIID_PRINTER, SIID_RECYCLER, SIID_SERVER, SIID_SETTINGS, SIID_SHARE,
    SIID_SHIELD, SIID_USERS, SIID_VIDEOFILES, SIID_WARNING, SIID_WORLD, SIID_ZIPFILE,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
use windows::core::{HSTRING, Interface};

use super::link::{LinkIcon, link_arrow, of_link};
use super::load::{fallback, folder, of_type, of_type_by_shell, stock};
use super::locate::extension_of;
use super::{Icon, icon_from_image};

/// Extensions that carry their own icon rather than sharing the shell's
/// generic one for their type.
fn has_its_own_icon(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "exe" | "dll" | "ico" | "lnk"
    )
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum CacheKey {
    /// A specific file, at a specific icon index — never shared: two
    /// different `.exe`s (or two different icons within the same one) are
    /// not interchangeable the way two `.txt` files are.
    File(String, i32),
    /// Shared by every file with this extension. `""` for an extensionless
    /// file — still one shared bucket, not one entry per such file.
    Extension(String),
    /// Shared by every directory, name aside.
    Directory,
    /// One of the shell's stock icons (see [`StockIcon`]).
    Stock(i32),
    /// The logo of a packaged app, by its AppUserModelID.
    Store(String),
}

/// A shell stock icon — for the menu entries that have no file to take an
/// icon from, and the built-in icons a config can ask for by name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StockIcon {
    /// The blue "i".
    Info,
    /// The red cross.
    Delete,
    /// The cog.
    Settings,
    Application,
    Audio,
    Computer,
    Drive,
    DriveOptical,
    DriveRemovable,
    /// The plain page: what a file of no known type is shown as.
    Document,
    Error,
    /// The closed folder.
    Folder,
    Find,
    FolderOpen,
    Help,
    Images,
    Key,
    Link,
    Lock,
    Network,
    NetworkDrive,
    Printer,
    RecycleBin,
    Server,
    Share,
    Shield,
    Users,
    Video,
    Warning,
    World,
    Zip,
}

impl StockIcon {
    pub(super) fn id(self) -> SHSTOCKICONID {
        match self {
            Self::Info => SIID_INFO,
            Self::Delete => SIID_DELETE,
            Self::Settings => SIID_SETTINGS,
            Self::Application => SIID_APPLICATION,
            Self::Audio => SIID_AUDIOFILES,
            Self::Computer => SIID_DESKTOPPC,
            Self::Drive => SIID_DRIVEFIXED,
            Self::DriveOptical => SIID_DRIVECD,
            Self::DriveRemovable => SIID_DRIVEREMOVE,
            Self::Document => SIID_DOCNOASSOC,
            Self::Folder => SIID_FOLDER,
            Self::Error => SIID_ERROR,
            Self::Find => SIID_FIND,
            Self::FolderOpen => SIID_FOLDEROPEN,
            Self::Help => SIID_HELP,
            Self::Images => SIID_IMAGEFILES,
            Self::Key => SIID_KEY,
            Self::Link => SIID_LINK,
            Self::Lock => SIID_LOCK,
            Self::Network => SIID_MYNETWORK,
            Self::NetworkDrive => SIID_DRIVENET,
            Self::Printer => SIID_PRINTER,
            Self::RecycleBin => SIID_RECYCLER,
            Self::Server => SIID_SERVER,
            Self::Share => SIID_SHARE,
            Self::Shield => SIID_SHIELD,
            Self::Users => SIID_USERS,
            Self::Video => SIID_VIDEOFILES,
            Self::Warning => SIID_WARNING,
            Self::World => SIID_WORLD,
            Self::Zip => SIID_ZIPFILE,
        }
    }
}

/// Resolves and caches icons — see the module doc for how each kind is made
/// and why it is cached the way it is.
///
/// Cheap to create and drop per use, same reasoning as
/// [`crate::known_folders::KnownFolders`]: nothing here needs to, or
/// should, outlive whatever one batch of icons it was built to load — one
/// popup's worth of menu items, say. Kept, it saves a lookup per extension.
#[derive(Default)]
pub struct IconCache {
    pub(super) cache: HashMap<CacheKey, Option<Icon>>,
    /// The size, in pixels, the icons are meant to be drawn at; `0` is
    /// "small" (`SM_CXSMICON`).
    size: i32,
}

impl IconCache {
    /// A cache of small icons, the size a menu draws.
    pub fn new() -> Self {
        Self::default()
    }

    /// A cache of icons meant to be drawn `size` pixels square.
    pub fn with_size(size: i32) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    /// The size icons are made at.
    fn pixels(&self) -> i32 {
        if self.size > 0 {
            self.size
        } else {
            // SAFETY: only reads a system metric.
            unsafe { GetSystemMetrics(SM_CXSMICON) }
        }
    }

    /// The icon for the file at `path` — its own, if it's one of the kinds
    /// that carries one (optionally the `index`-th of several; `None`
    /// defaults to the first), otherwise the icon of whatever type it is. `None`
    /// if Windows could not produce one (a program with no icon of its own,
    /// a file that cannot be read).
    pub fn for_file(&mut self, path: &str, index: Option<i32>) -> Option<Icon> {
        let extension = extension_of(path);
        let key = match extension {
            Some(extension) if has_its_own_icon(extension) => {
                CacheKey::File(path.to_ascii_lowercase(), index.unwrap_or(0))
            }
            Some(extension) => CacheKey::Extension(extension.to_ascii_lowercase()),
            None => CacheKey::Extension(String::new()),
        };
        // A shortcut with an index is asked for that icon of the link file.
        let shortcut = index.is_none() && extension.is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        let own = matches!(&key, CacheKey::File(..));
        let size = self.pixels();
        self.cache
            .entry(key)
            .or_insert_with(|| {
                if shortcut {
                    of_shortcut(path, size)
                } else if own {
                    Icon::extract(path, index.unwrap_or(0), size)
                } else {
                    of_kind(path, size)
                }
            })
            .as_ref()
            .and_then(Icon::duplicate)
    }

    /// A shell stock icon at this cache's size. `None` if Windows has none to
    /// give.
    pub fn for_stock(&mut self, wanted: StockIcon) -> Option<Icon> {
        let size = self.pixels();
        self.cache
            .entry(CacheKey::Stock(wanted.id().0))
            .or_insert_with(|| stock(wanted, size))
            .as_ref()
            .and_then(Icon::duplicate)
    }

    /// The logo of the packaged (Store) app `app_id` — its
    /// AppUserModelID, `Publisher.App_8wekyb3d8bbwe!App` — as the shell shows
    /// it. `None` if the app is not installed or has no logo to give.
    pub fn for_store_app(&mut self, app_id: &str) -> Option<Icon> {
        self.cache
            .entry(CacheKey::Store(app_id.to_owned()))
            .or_insert_with(|| store_logo(app_id))
            .as_ref()
            .and_then(Icon::duplicate)
    }

    /// The generic "closed folder" icon — not specific to any one
    /// directory, so takes no path.
    pub fn for_directory(&mut self) -> Option<Icon> {
        let size = self.pixels();
        self.cache
            .entry(CacheKey::Directory)
            .or_insert_with(|| folder(size))
            .as_ref()
            .and_then(Icon::duplicate)
    }
}

/// The icon of the type of `name`: its own place, else the system's list by
/// extension, else our plain document.
fn of_kind(name: &str, size: i32) -> Option<Icon> {
    of_type(name, size)
        .or_else(|| of_type_by_shell(name, size))
        .or_else(|| fallback(size))
}

/// A shortcut as the shell shows it: the icon it names or its target's, with
/// the arrow. A link that cannot be followed (broken, on a share) shows the
/// type of the `.lnk` file itself.
fn of_shortcut(path: &str, size: i32) -> Option<Icon> {
    let base = match of_link(path, size) {
        Some(LinkIcon::Own(icon)) => icon,
        Some(LinkIcon::OfTarget { attributes, .. }) if LinkIcon::is_folder(attributes) => {
            folder(size)?
        }
        Some(LinkIcon::OfTarget { target, .. }) => of_kind(&target, size)?,
        None => return of_kind(path, size),
    };
    Some(link_arrow(&base, size).unwrap_or(base))
}

/// Pixels asked of the shell for a Store logo; menus and lists scale it down.
const LOGO: i32 = 64;

/// How many times the shell is asked for a logo before giving up.
const LOGO_ATTEMPTS: u32 = 4;

/// The wait before the first retry; it doubles each time (250, 500, 1000 ms),
/// so a shell that is busy is given room rather than hammered.
const LOGO_RETRY_BASE_MS: u64 = 250;

/// The shell's image of the packaged app `app_id` (`shell:AppsFolder\<id>`),
/// turned into an icon so everything that draws an [`Icon`] works on it.
///
/// The shell extracts a packaged app's logo lazily and can answer `E_PENDING`
/// or a failed extraction while it is still resolving the package's resources
/// (seen live: the same app got its logo on one launch and not the next). So a
/// failure is retried a few times, with a fresh item and a short wait, first
/// icon-only and then letting the shell fall back to a thumbnail, before the
/// app is declared logo-less.
fn store_logo(app_id: &str) -> Option<Icon> {
    // Its own files first ([`super::package`]): the shell loads some 45 DLLs
    // that the process then keeps.
    if let Some(icon) = super::package::logo(app_id, LOGO) {
        return Some(icon);
    }
    let name = HSTRING::from(format!(r"{}\{app_id}", crate::apps_folder::FOLDER));
    for attempt in 0..LOGO_ATTEMPTS {
        if attempt > 0 {
            let wait = LOGO_RETRY_BASE_MS << (attempt - 1);
            std::thread::sleep(std::time::Duration::from_millis(wait));
        }
        if let Some(icon) = shell_image(&name, LOGO) {
            return Some(icon);
        }
    }
    None
}

/// The shell's image of the item `name` (a path, or `shell:AppsFolder\…`) at
/// `size` pixels, as an icon: first icon-only, then letting the shell fall
/// back to a thumbnail. One attempt.
fn shell_image(name: &HSTRING, size: i32) -> Option<Icon> {
    crate::com::ensure_apartment();

    let item = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(name, None) }.ok()?;
    let factory = item.cast::<IShellItemImageFactory>().ok()?;
    for flags in [SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, SIIGBF_BIGGERSIZEOK] {
        let Ok(image) = (unsafe { factory.GetImage(SIZE { cx: size, cy: size }, flags) }) else {
            continue;
        };
        let icon = icon_from_image(image);
        let _ = unsafe { DeleteObject(image.into()) };
        if icon.is_some() {
            return icon;
        }
    }
    None
}

/// How many icons the file at `path` holds (`.exe`, `.dll`, `.ico`…), 0 if
/// it has none or cannot be read. The positions `0..count` are what
/// [`IconCache::for_file`] takes as an index.
pub fn count_in_file(path: &str) -> u32 {
    let wide = HSTRING::from(path);
    // Index -1 with no buffers asks only for the count.
    unsafe { ExtractIconExW(&wide, -1, None, None, 0) }
}
