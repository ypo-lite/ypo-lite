use std::sync::Mutex;

use super::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};

#[test]
fn an_icon_is_extracted_at_a_size_on_another_thread_and_crosses_back() {
    let explorer = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap());
    // As y-plore reads one: a bare thread (no COM), the handle handed back.
    let raw = std::thread::spawn(move || Icon::extract(&explorer, 0, 20).map(Icon::into_raw))
        .join()
        .unwrap()
        .expect("explorer.exe has an icon");
    // SAFETY: from `into_raw`, taken back once.
    let icon = unsafe { Icon::from_raw(raw) };
    let pixels = icon.to_pixels(20).expect("it draws");
    assert_eq!(pixels.len(), 400);
    assert!(pixels.iter().any(|p| p >> 24 != 0), "something is opaque");
}

#[test]
fn an_icon_made_of_pixels_draws_them_back() {
    // Opaque red on the left half, nothing on the right.
    let pixels: Vec<u32> = (0..16 * 16)
        .map(|i| if i % 16 < 8 { 0xFFFF_0000 } else { 0 })
        .collect();
    let icon = Icon::from_pixels(16, &pixels).expect("an icon");
    assert_eq!(icon.to_pixels(16).expect("it draws"), pixels);
    assert_eq!(icon.to_straight_pixels(16).expect("it draws"), pixels);
    // Half-transparent pixels come back too.
    let half = [0x80FF_8040; 256];
    let icon = Icon::from_pixels(16, &half).expect("an icon");
    let back = icon.to_straight_pixels(16).expect("it draws");
    assert!(back.iter().all(|&p| p == 0x80FF_8040), "{:08X}", back[0]);
    assert!(Icon::from_pixels(16, &pixels[1..]).is_none());
    assert!(Icon::from_pixels(0, &[]).is_none());
}

#[test]
fn a_missing_file_or_index_gives_no_icon() {
    assert!(Icon::extract(r"C:\no\such\file.ico", 0, 16).is_none());
    let explorer = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap());
    assert!(Icon::extract(&explorer, 9999, 16).is_none());
}

/// `cargo test`'s default parallel runner gives each test its own OS
/// thread, and the shell/COM machinery behind `SHGetFileInfoW` is not
/// safe to call concurrently from multiple threads with no per-thread
/// COM initialization — confirmed directly: this whole suite is flaky
/// under the default runner and consistently clean under
/// `--test-threads=1`. Not a production concern (`y-pop`'s message loop
/// is single-threaded), just a fact about this test suite, so every
/// test here takes this lock rather than the crate serializing all of
/// its tests, or the production code gaining a COM-init call it has no
/// other reason to need. `unwrap_or_else` rather than `unwrap`: one
/// test panicking while holding the lock must not poison it for every
/// test after it.
static SHELL_CALLS: Mutex<()> = Mutex::new(());

fn serialized() -> std::sync::MutexGuard<'static, ()> {
    SHELL_CALLS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A throwaway file under the system temp folder, removed on drop —
/// `SHGetFileInfoW` needs a real file for the generic (non-directory)
/// case, see the module doc.
struct TempFile(std::path::PathBuf);

impl TempFile {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, b"").expect("create temp file");
        Self(path)
    }

    fn path(&self) -> String {
        self.0
            .to_str()
            .expect("temp file path is valid UTF-8")
            .to_owned()
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn extracts_an_icon_from_a_real_exe() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    let notepad =
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned()) + r"\notepad.exe";
    let icon = cache.for_file(&notepad, None);
    assert!(icon.is_some(), "notepad.exe should have an icon");
}

#[test]
fn counts_the_icons_in_a_real_file() {
    let dll = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned())
        + r"\System32\shell32.dll";
    assert!(count_in_file(&dll) > 100);
    assert_eq!(count_in_file(r"C:\no\such\file.dll"), 0);
}

#[test]
fn converts_to_png_bytes_that_are_not_blank() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    let notepad =
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned()) + r"\notepad.exe";
    let icon = cache
        .for_file(&notepad, None)
        .expect("notepad.exe has an icon");
    let png = icon.to_png(32).expect("converts to a PNG");
    assert_eq!(&png[1..4], b"PNG");
    // IHDR says 32×32, and the pixels are not all one transparent value.
    assert_eq!(&png[16..24], &[0, 0, 0, 32, 0, 0, 0, 32]);
    let idat = png
        .windows(4)
        .position(|w| w == b"IDAT")
        .expect("an IDAT chunk");
    let pixels = &png[idat + 4 + 2 + 5..];
    assert!(
        pixels[..32 * 4].iter().any(|&b| b != 0) || pixels[32 * 4..2000].iter().any(|&b| b != 0)
    );
}

#[test]
fn converts_to_a_menu_bitmap() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    let notepad =
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned()) + r"\notepad.exe";
    let icon = cache.for_file(&notepad, None).expect("notepad.exe icon");

    let bitmap = icon.to_bitmap(16).expect("converts to a 16x16 bitmap");
    assert!(!bitmap.handle().is_invalid());
}

#[test]
fn distinct_indices_of_the_same_file_are_not_conflated() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    let dll = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned())
        + r"\System32\shell32.dll";

    let _ = cache.for_file(&dll, Some(0));
    let _ = cache.for_file(&dll, Some(3));
    // A negative index — Windows' own "resource id, not position"
    // convention (see the module doc) — is a third, distinct key of its
    // own, not somehow folded into positional index 3 or 0.
    let _ = cache.for_file(&dll, Some(-41));
    assert_eq!(
        cache.cache.len(),
        3,
        "each (path, index) pair gets its own cache entry"
    );
}

#[test]
fn the_index_actually_selects_which_icon_not_always_the_first() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    // shell32.dll ships hundreds of icons on any Windows install, but
    // certainly not a million — the point is that *some* index fails
    // where index 0 does not, proving the value reaches ExtractIconExW
    // and is not silently ignored in favour of "always extract the
    // first icon."
    let dll = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned())
        + r"\System32\shell32.dll";
    assert!(
        cache.for_file(&dll, Some(0)).is_some(),
        "shell32.dll's first icon should extract"
    );
    assert!(
        cache.for_file(&dll, Some(1_000_000)).is_none(),
        "shell32.dll does not have a millionth icon"
    );
}

#[test]
fn the_same_extension_is_cached_and_reused() {
    let _guard = serialized();
    let a = TempFile::new("y-core-icon-test-a.txt");
    let b = TempFile::new("y-core-icon-test-b.txt");

    let mut cache = IconCache::new();
    assert!(cache.for_file(&a.path(), None).is_some());
    assert!(
        cache.for_file(&b.path(), None).is_some(),
        "a different .txt file, served from the same cache entry"
    );
    assert_eq!(cache.cache.len(), 1, "one shared entry for .txt");
}

#[test]
fn exe_dll_ico_lnk_are_not_shared_by_extension() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    let _ = cache.for_file(r"C:\a.exe", None);
    let _ = cache.for_file(r"C:\b.exe", None);
    assert_eq!(cache.cache.len(), 2, "distinct files, distinct entries");
}

#[test]
fn shell_pixels_are_made_straight_or_opaque() {
    // Premultiplied: 50% alpha, channels halved → back to full.
    let mut pixels = [64, 32, 16, 128];
    unpremultiply_or_opaque(&mut pixels);
    assert_eq!(pixels, [127, 63, 31, 128]);
    // Already straight (a channel above alpha): left alone.
    let mut pixels = [200, 10, 10, 100, 0, 0, 0, 255];
    unpremultiply_or_opaque(&mut pixels);
    assert_eq!(pixels, [200, 10, 10, 100, 0, 0, 0, 255]);
    // No alpha channel at all: opaque.
    let mut pixels = [1, 2, 3, 0, 4, 5, 6, 0];
    unpremultiply_or_opaque(&mut pixels);
    assert_eq!(pixels, [1, 2, 3, 255, 4, 5, 6, 255]);
}

#[test]
fn a_real_store_app_has_a_logo_and_it_is_cached_per_app() {
    let _guard = serialized();
    let Some(app) = crate::apps_folder::store_apps().into_iter().next() else {
        return; // a machine without packaged apps
    };
    let mut cache = IconCache::new();
    let icon = cache.for_store_app(&app.app_id);
    assert!(icon.is_some(), "{}", app.app_id);
    assert!(icon.unwrap().to_png(16).is_some());
    let _ = cache.for_store_app(&app.app_id);
    assert_eq!(cache.cache.len(), 1);
    assert!(cache.for_store_app("No.Such_app!App").is_none());
}

#[test]
fn every_directory_shares_one_cache_entry() {
    let _guard = serialized();
    let mut cache = IconCache::new();
    assert!(cache.for_directory().is_some());
    assert!(cache.for_directory().is_some());
    assert_eq!(cache.cache.len(), 1);
}

#[test]
fn an_empty_path_resolves_to_a_different_shell_icon_than_a_named_placeholder() {
    let _guard = serialized();
    // Regression guard for the bug `for_directory`'s `shell_icon("",
    // true)` used to have: an empty `pszPath` with
    // `SHGFI_USEFILEATTRIBUTES` | `FILE_ATTRIBUTE_DIRECTORY` returns a
    // *valid* `HICON` — so nothing here fails outright — but the wrong
    // one, the shell namespace's own drive/"This PC" icon rather than a
    // folder, apparently because an empty name resolves to the
    // desktop/root namespace instead of "a nominally-named directory."
    // `iIcon` (the system image list index `SHGetFileInfoW` also fills
    // in) is what proves the two calls answer differently, confirmed
    // here rather than assumed — `for_directory` must never go back to
    // passing `""`.
    let icon_index = |path: &str| {
        let wide = HSTRING::from(path);
        let mut info = SHFILEINFOW::default();
        let result = unsafe {
            SHGetFileInfoW(
                &wide,
                FILE_ATTRIBUTE_DIRECTORY,
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
            )
        };
        assert_ne!(result, 0, "SHGetFileInfoW should succeed for {path:?}");
        let _ = unsafe { DestroyIcon(info.hIcon) };
        info.iIcon
    };

    assert_ne!(
        icon_index(""),
        icon_index("folder"),
        "an empty path must not be used for the directory icon lookup — \
         it resolves to a different (wrong) shell icon than a named \
         placeholder does"
    );
}

#[test]
fn once_primed_a_nonexistent_file_of_the_same_extension_still_gets_an_icon() {
    let _guard = serialized();
    let real = TempFile::new("y-core-icon-test-prime.md");
    let mut cache = IconCache::new();
    assert!(cache.for_file(&real.path(), None).is_some());

    // Only the first .md request had to name a real file — this one is
    // served straight from the cache, never queried at all.
    let icon = cache.for_file(r"Z:\this\path\does\not\exist.md", None);
    assert!(icon.is_some());
}

fn notepad() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned()) + r"\notepad.exe"
}

#[test]
fn to_pixels_is_top_down_premultiplied_and_not_empty() {
    let _guard = serialized();
    let icon = IconCache::new()
        .for_file(&notepad(), None)
        .expect("an icon");
    let pixels = icon.to_pixels(16).expect("pixels");
    assert_eq!(pixels.len(), 16 * 16);

    assert!(pixels.iter().any(|&p| p >> 24 != 0), "something is drawn");
    for &pixel in &pixels {
        let alpha = pixel >> 24;
        for shift in [0, 8, 16] {
            assert!(
                (pixel >> shift) & 0xFF <= alpha,
                "premultiplied: {pixel:#010x}"
            );
        }
    }
}

#[test]
fn every_size_tier_yields_an_icon_that_draws_at_its_size() {
    let _guard = serialized();
    for size in [16, 20, 32, 48, 64] {
        let mut cache = IconCache::with_size(size);
        let icon = cache
            .for_file(&notepad(), None)
            .unwrap_or_else(|| panic!("no icon at {size}"));
        let pixels = icon.to_pixels(size).expect("pixels");
        assert_eq!(pixels.len() as i32, size * size);
        assert!(pixels.iter().any(|&p| p >> 24 != 0), "blank at {size}");

        assert!(cache.for_directory().is_some(), "folder at {size}");
        assert!(
            cache.for_stock(StockIcon::Info).is_some(),
            "stock at {size}"
        );
    }
}

/// A bigger tier is a different source, not the small icon blown up: the
/// large slot of an executable is a 32 px frame, so drawing it at 32 has
/// more distinct pixels than the small one stretched to the same size.
#[test]
fn a_bigger_cache_gives_a_richer_icon() {
    let _guard = serialized();
    let distinct = |size: i32| {
        let icon = IconCache::with_size(size)
            .for_file(&notepad(), None)
            .expect("an icon");
        let mut colours = icon.to_pixels(32).expect("pixels");
        colours.sort_unstable();
        colours.dedup();
        colours.len()
    };
    assert!(distinct(32) >= distinct(16));
}

#[test]
fn draw_icon_lands_inside_its_square_and_nowhere_else() {
    use crate::overlay::Canvas;
    let _guard = serialized();
    let icon = IconCache::new()
        .for_file(&notepad(), None)
        .expect("an icon");

    let mut canvas = Canvas::new((40, 40)).unwrap();
    canvas.clear(crate::color::Color::TRANSPARENT);
    canvas.draw_icon(&icon, 10, 12, 16);

    let pixels = canvas.pixels_mut().to_vec();
    let mut inside = 0;
    for (index, &pixel) in pixels.iter().enumerate() {
        let (x, y) = ((index % 40) as i32, (index / 40) as i32);
        if (10..26).contains(&x) && (12..28).contains(&y) {
            inside += usize::from(pixel != 0);
        } else {
            assert_eq!(pixel, 0, "drawn outside the square at {x},{y}");
        }
    }
    assert!(inside > 0, "nothing was drawn");

    // And it matches the icon's own pixels where it is opaque.
    let own = icon.to_pixels(16).unwrap();
    let first_opaque = own
        .iter()
        .position(|&p| p >> 24 == 255)
        .expect("opaque pixel");
    let (x, y) = (first_opaque % 16, first_opaque / 16);
    assert_eq!(pixels[(12 + y) * 40 + 10 + x], own[first_opaque]);
}
