//! Finding the icon of a file, a folder, a stock icon or a Store app,
//! synchronously, with a small cache.
//!
//! Two shapes, matching what PortAL's own `iconManager.cpp` found (see
//! `y-pop`'s `docs/portal-analysis.md`) and confirmed by reading it:
//!
//! * `.exe`/`.dll`/`.ico`/`.lnk` carry their own icon (optionally one of
//!   several, by index — the `,6` in PortAL's `ico="...,6"`) and are
//!   extracted directly with `ExtractIconExW` — except a `.lnk` without an
//!   index, whose icon lives in the link itself and which only the shell
//!   (`SHGetFileInfoW` on the real file) resolves; it is still cached per
//!   file, not per extension. The index is passed to it
//!   exactly as given, deliberately including a negative one: Windows
//!   itself treats a negative `nIconIndex` as a *resource id* rather than a
//!   position — the same `"shell32.dll,-41"` convention a `.lnk`'s icon
//!   location string uses, chosen precisely because a resource id survives
//!   a Windows version where the DLL's icons got reordered and a positional
//!   index would not. Nothing here special-cases the sign; forwarding it
//!   unmodified is what makes that convention work at all.
//! * Everything else gets the shell's generic icon for its file type —
//!   `SHGetFileInfoW` returns the identical `HICON` for every file sharing
//!   an extension (every `.txt`, every `.pdf`, …) regardless of which one
//!   was actually asked about, and the same generic "closed folder" icon
//!   for every directory, name aside. [`IconCache`] caches on exactly that
//!   basis — one shell lookup per *extension* (or one for every directory,
//!   full stop), not one per file — which is where the real saving is:
//!   `SHGetFileInfoW` talks to the shell, `ExtractIconExW` reads the file
//!   directly, and neither is free to repeat for every one of what could be
//!   hundreds of listed files in a browsed folder.
//!
//! # Sizes
//!
//! [`IconCache::new`] serves the small icons a menu draws. A cache made with
//! [`IconCache::with_size`] serves icons meant to be drawn that large, from
//! the best source for the size (a cache holds one size, so its keys do not
//! carry it):
//!
//! * up to 16 px: the small slot (`SM_CXSMICON`);
//! * up to 32 px: the large slot, which `ExtractIconExW` and
//!   `SHGetFileInfoW` give at exactly the system's large icon size, so
//!   drawing it at 32 is 1:1 and at 20 is a downscale of a good source
//!   rather than an upscale of a small one;
//! * above 32 px: the shell's own image factory (`IShellItemImageFactory`,
//!   what Store logos already go through), which returns the file's icon at
//!   the size asked — the 48 px and 256 px frames an executable carries —
//!   where the large slot would stop at 32. It needs the file to exist and
//!   ignores an icon index, so those cases fall back to the large slot;
//!   stock icons and the generic folder icon stop at 32 for the same
//!   reason (no file to hand the factory).
//!
//! Chosen by reasoning about the sources, not by comparing renders: it
//! wants a look on the machine (a 👁 in `y-pop`'s `docs/search-plan.md`).
//!
//! Synchronous only — a slow shell lookup (a file on a network share or a
//! removable disk) blocks the caller here. An async, cached-and-refreshed
//! version is later work (see `y-pop`'s `docs/y-pop-plan.md`), not this
//! module's problem to solve on its own.
//!
//! `SHGFI_USEFILEATTRIBUTES` — the flag that lets `SHGetFileInfoW` answer
//! "what icon would a file like this get" without the path needing to name
//! a real file — is reliable for a directory (confirmed: this module uses
//! it for [`IconCache::for_directory`], which never touches a real path at
//! all) but not for a regular file: on this development machine it reports
//! success while still leaving `hIcon` invalid, a known quirk rather than a
//! logic bug (found by this module's own test suite, not assumed). So a
//! generic (shared-by-extension) file lookup requires `path` to name a file
//! that actually exists — the first request for a given extension has to be
//! real, same as PortAL's own `_loadIcon`; every later request for that
//! extension is served from the cache regardless of whether *that*
//! particular file exists, since only the first one is ever queried.

use std::collections::HashMap;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW,
    SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SHGSI_ICON,
    SHGSI_LARGEICON, SHGSI_SMALLICON, SHGetFileInfoW, SHGetStockIconInfo, SHSTOCKICONID,
    SHSTOCKICONINFO, SIID_APPLICATION, SIID_AUDIOFILES, SIID_DELETE, SIID_DESKTOPPC,
    SIID_DRIVEFIXED, SIID_DRIVENET, SIID_ERROR, SIID_FIND, SIID_FOLDEROPEN, SIID_HELP,
    SIID_IMAGEFILES, SIID_INFO, SIID_KEY, SIID_LINK, SIID_LOCK, SIID_MYNETWORK, SIID_PRINTER,
    SIID_RECYCLER, SIID_SERVER, SIID_SETTINGS, SIID_SHARE, SIID_SHIELD, SIID_USERS,
    SIID_VIDEOFILES, SIID_WARNING, SIID_WORLD, SIID_ZIPFILE, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{HSTRING, Interface};

use super::{Icon, icon_from_image};

/// Extensions that carry their own icon rather than sharing the shell's
/// generic one for their type.
fn has_its_own_icon(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "exe" | "dll" | "ico" | "lnk"
    )
}

fn is_shortcut(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("lnk")
}

fn extension_of(path: &str) -> Option<&str> {
    path.rsplit_once('.').map(|(_, extension)| extension)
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
    Error,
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
    fn id(self) -> SHSTOCKICONID {
        match self {
            Self::Info => SIID_INFO,
            Self::Delete => SIID_DELETE,
            Self::Settings => SIID_SETTINGS,
            Self::Application => SIID_APPLICATION,
            Self::Audio => SIID_AUDIOFILES,
            Self::Computer => SIID_DESKTOPPC,
            Self::Drive => SIID_DRIVEFIXED,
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

/// Resolves and caches icons — see the module doc for the two shapes and
/// why each is cached the way it is.
///
/// Cheap to create and drop per use, same reasoning as
/// [`crate::known_folders::KnownFolders`]: nothing here needs to, or
/// should, outlive whatever one batch of icons it was built to load — one
/// popup's worth of menu items, say.
#[derive(Default)]
pub struct IconCache {
    pub(super) cache: HashMap<CacheKey, Option<Icon>>,
    /// The size, in pixels, the icons are meant to be drawn at; `0` is
    /// "small". See the module doc's "Sizes".
    size: i32,
}

/// The largest size the small slot serves, and the large slot after it.
const SMALL_MAX: i32 = 16;
const LARGE_MAX: i32 = 32;

impl IconCache {
    /// A cache of small icons, the size a menu draws.
    pub fn new() -> Self {
        Self::default()
    }

    /// A cache of icons meant to be drawn `size` pixels square — see the
    /// module doc's "Sizes" for where each size comes from. An icon is still
    /// scaled to the exact size when drawn (`Icon::to_bitmap`).
    pub fn with_size(size: i32) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    fn large(&self) -> bool {
        self.size > SMALL_MAX
    }

    fn jumbo(&self) -> bool {
        self.size > LARGE_MAX
    }

    /// The icon for the file at `path` — its own, if it's one of the kinds
    /// that carries one (optionally the `index`-th of several; `None`
    /// defaults to the first), otherwise the shell's generic icon for
    /// whatever type it is. `None` if Windows could not produce one.
    pub fn for_file(&mut self, path: &str, index: Option<i32>) -> Option<Icon> {
        // A shortcut keeps its icon in the link, not in a resource
        // `ExtractIconExW` could read: only the shell resolves it (its own
        // `IconLocation`, else the target's). Still one entry per file.
        let through_shell = index.is_none() && extension_of(path).is_some_and(is_shortcut);
        let index = index.unwrap_or(0);
        let key = match extension_of(path) {
            Some(extension) if has_its_own_icon(extension) => {
                CacheKey::File(path.to_ascii_lowercase(), index)
            }
            Some(extension) => CacheKey::Extension(extension.to_ascii_lowercase()),
            None => CacheKey::Extension(String::new()),
        };

        // By reference: `key` still has to move into `.entry(key)` below.
        let owns_icon = matches!(&key, CacheKey::File(..));
        let (large, size) = (self.large(), self.size);
        // The image factory knows nothing of an icon index.
        let from_image = self.jumbo() && index == 0;
        self.cache
            .entry(key)
            .or_insert_with(|| {
                from_image
                    .then(|| shell_image(&HSTRING::from(path), size))
                    .flatten()
                    .or_else(|| {
                        if owns_icon && !through_shell {
                            extract_own_icon(path, index, large)
                        } else {
                            shell_icon(path, false, large)
                        }
                    })
            })
            .as_ref()
            .and_then(Icon::duplicate)
    }

    /// A shell stock icon, small or (for a cache above 16 px) large; never
    /// larger. `None` if Windows has none to give.
    pub fn for_stock(&mut self, stock: StockIcon) -> Option<Icon> {
        let which = if self.large() {
            SHGSI_LARGEICON
        } else {
            SHGSI_SMALLICON
        };
        self.cache
            .entry(CacheKey::Stock(stock.id().0))
            .or_insert_with(|| {
                let mut info = SHSTOCKICONINFO {
                    cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                    ..Default::default()
                };
                unsafe { SHGetStockIconInfo(stock.id(), SHGSI_ICON | which, &mut info) }
                    .ok()
                    .filter(|()| !info.hIcon.is_invalid())
                    .map(|()| Icon(info.hIcon))
            })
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
        let large = self.large();
        self.cache
            .entry(CacheKey::Directory)
            // A *non-empty* placeholder, not `""` — confirmed live, not
            // assumed: an empty `pszPath` with `SHGFI_USEFILEATTRIBUTES` |
            // `FILE_ATTRIBUTE_DIRECTORY` returns a real, valid `HICON` (so
            // the `Option` here doesn't catch it), just the wrong one — the
            // shell namespace's own drive/"This PC" icon, not a folder,
            // apparently because an empty name resolves to the desktop/root
            // namespace rather than "a nominally-named directory." Any
            // non-empty name works identically here (`SHGFI_USEFILEATTRIBUTES`
            // means the shell never touches the filesystem to check it
            // exists — see the module doc), so the literal text is
            // arbitrary; it exists only to not be empty.
            .or_insert_with(|| shell_icon("folder", true, large))
            .as_ref()
            .and_then(Icon::duplicate)
    }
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
    // S_FALSE and RPC_E_CHANGED_MODE both mean there is an apartment.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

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
fn extract_own_icon(path: &str, index: i32, large: bool) -> Option<Icon> {
    let wide = HSTRING::from(path);
    let mut icon = HICON::default();
    // The large slot is the first out-parameter, the small one the second.
    let (large_slot, small_slot) = if large {
        (Some(&mut icon as *mut HICON), None)
    } else {
        (None, Some(&mut icon as *mut HICON))
    };
    let extracted = unsafe { ExtractIconExW(&wide, index, large_slot, small_slot, 1) };
    (extracted > 0 && !icon.is_invalid()).then_some(Icon(icon))
}

/// Always passes `SHGFI_USEFILEATTRIBUTES`: this asks the shell for "the
/// icon a file named like this, with these attributes, would get" purely
/// from its name and the attributes given — it never touches the
/// filesystem or requires `path` to name a real file. That's exactly the
/// point of caching by extension (or, for a directory, not caching by path
/// at all) in the first place: the specific file was never going to matter
/// to the answer, so the lookup should not depend on it existing either.
fn shell_icon(path: &str, is_directory: bool, large: bool) -> Option<Icon> {
    let wide = HSTRING::from(path);
    let mut info = SHFILEINFOW::default();

    // See the module doc: USEFILEATTRIBUTES is reliable for a directory,
    // not for a regular file — so only the directory branch uses it.
    let size = if large {
        SHGFI_LARGEICON
    } else {
        SHGFI_SMALLICON
    };
    let (attributes, flags) = if is_directory {
        (
            FILE_ATTRIBUTE_DIRECTORY,
            SHGFI_ICON | size | SHGFI_USEFILEATTRIBUTES,
        )
    } else {
        (FILE_ATTRIBUTE_NORMAL, SHGFI_ICON | size)
    };

    let result = unsafe {
        SHGetFileInfoW(
            &wide,
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    (result != 0 && !info.hIcon.is_invalid()).then_some(Icon(info.hIcon))
}
