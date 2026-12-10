//! How a folder's look is drawn (`docs/design/icons.md`, §1): the catalog
//! `y-plore.xml` gives, and the icons of files it names, **one set per
//! process** (every window runs on the one UI thread).
//!
//! A file's icon is read **when something first draws it**, on a thread of
//! its own (a share that does not answer holds up no other icon). Until it
//! arrives, and if it cannot be read, the folder glyph shows. What was read
//! is kept until the catalog changes: a few icons the user listed, at the
//! one or two sizes they are drawn at. A read that failed is tried again
//! when `y-plore.xml` is next read.
//!
//! This is the first, simple form of the loader: the icons of the files in
//! the list will have a cache that drops them (`icons.md`, §3).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, WPARAM};
use y_core::icon::Icon;
use y_core::window::post_box;
use y_plore::look::{Catalog, ListIcons, ListStyle, Look, Source, catalog};

use crate::ui::settings_watch;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba};

pub use y_plore::msgs::WM_ICON_LOADED;

/// A file's icon at a size, as the catalog writes the file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    path: String,
    index: i32,
    size: i32,
}

enum Image {
    Loading,
    Ready(Rc<Icon>),
    Failed,
}

#[derive(Default)]
struct State {
    catalog: Rc<Catalog>,
    /// How the file list draws its icons.
    list_style: Rc<ListStyle>,
    /// How the folders show elsewhere than in the file list.
    folder_icons: FolderIcons,
    /// The folder of `y-plore.xml`, which relative paths start from.
    base: PathBuf,
    images: HashMap<Key, Image>,
    /// Goes up when the images are forgotten: what a thread read for an
    /// older one is dropped.
    generation: u64,
    /// Goes up with each file's icon that arrives.
    arrivals: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// What a thread read, boxed in [`WM_ICON_LOADED`].
pub struct Loaded {
    key: Key,
    generation: u64,
    file: PathBuf,
    /// An [`Icon::into_raw`].
    icon: Option<isize>,
}

/// The catalog as the settings give it now.
pub fn catalog() -> Rc<Catalog> {
    STATE.with_borrow(|s| s.catalog.clone())
}

/// The settings were read: `new` is their catalog, `base` their folder.
/// Whether what is drawn may change, so the windows must repaint.
pub fn set_catalog(new: &Catalog, base: &Path) -> bool {
    STATE.with_borrow_mut(|s| {
        if *s.catalog != *new || s.base != base {
            s.catalog = Rc::new(new.clone());
            s.base = base.to_path_buf();
            s.images.clear();
            s.generation += 1;
            return true;
        }
        // The same lists: only what failed is tried again.
        let before = s.images.len();
        s.images.retain(|_, image| !matches!(image, Image::Failed));
        s.images.len() != before
    })
}

/// How the file list draws its icons, as the settings give it now.
pub fn list_style() -> Rc<ListStyle> {
    STATE.with_borrow(|s| s.list_style.clone())
}

/// The settings were read: `new` is their `<list>` and `<file-types>`.
/// Whether it changed, so the lists must repaint.
pub fn set_list_style(new: &ListStyle) -> bool {
    STATE.with_borrow_mut(|s| {
        let changed = *s.list_style != *new;
        if changed {
            s.list_style = Rc::new(new.clone());
        }
        changed
    })
}

/// How each part that shows folders draws them (the file list has its own,
/// [`list_style`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderIcons {
    /// The sidebar's Places.
    pub places: ListIcons,
    /// Its folder tree.
    pub tree: ListIcons,
    /// The tabs, and the one being dragged.
    pub tabs: ListIcons,
    /// The rows of quick jump.
    pub jump: ListIcons,
    /// The folders the go-to box suggests.
    pub path_bar: ListIcons,
}

pub fn folder_icons() -> FolderIcons {
    STATE.with_borrow(|s| s.folder_icons)
}

/// The settings were read. Whether a style changed, so the windows must
/// repaint.
pub fn set_folder_icons(new: FolderIcons) -> bool {
    STATE.with_borrow_mut(|s| std::mem::replace(&mut s.folder_icons, new) != new)
}

/// Whether `look` gives a folder a glyph of its own: a glyph of the catalog,
/// or a colour it has. (A file's icon is an image once read.)
pub fn gives_a_glyph(look: &Look) -> bool {
    let catalog = catalog();
    match look.icon_text().and_then(|name| catalog.icon(name)) {
        Some(Source::Glyph(_)) => true,
        Some(Source::File { .. }) => false,
        None => look
            .color_text()
            .is_some_and(|name| catalog.color(name).is_some()),
    }
}

/// Goes up when the catalog changes: what was made from the old one must be
/// made again.
pub fn generation() -> u64 {
    STATE.with_borrow(|s| s.generation)
}

/// Goes up with each icon read: what was drawn without it can be drawn again.
pub fn arrivals() -> u64 {
    STATE.with_borrow(|s| s.arrivals)
}

/// A file's icon at `size` pixels, if it has been read; the first call for
/// it starts reading it.
pub fn image(path: &str, index: i32, size: i32) -> Option<Rc<Icon>> {
    let key = Key {
        path: path.to_string(),
        index,
        size,
    };
    STATE.with_borrow_mut(|s| match s.images.get(&key) {
        Some(Image::Ready(icon)) => Some(icon.clone()),
        Some(Image::Loading | Image::Failed) => None,
        None => {
            read(key.clone(), s.base.clone(), s.generation);
            s.images.insert(key, Image::Loading);
            None
        }
    })
}

/// Reads the icon on a thread, which posts it to a window.
fn read(key: Key, base: PathBuf, generation: u64) {
    std::thread::spawn(move || {
        let file = catalog::resolve(&key.path, &base, |name| std::env::var(name).ok());
        let icon = Icon::extract(&file.to_string_lossy(), key.index, key.size).map(Icon::into_raw);
        let mut loaded = Loaded {
            key,
            generation,
            file,
            icon,
        };
        // The window that gets the settings; one closing just now is
        // replaced in a moment.
        for _ in 0..10 {
            let window: HWND = settings_watch::receiver();
            if !window.is_invalid() {
                match post_box(window, WM_ICON_LOADED, WPARAM(0), loaded) {
                    Ok(()) => return,
                    Err(back) => loaded = back,
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        drop(loaded.take_icon());
    });
}

impl Loaded {
    fn take_icon(&mut self) -> Option<Icon> {
        // SAFETY: made by `into_raw` in `read`, and taken out here, once.
        self.icon.take().map(|raw| unsafe { Icon::from_raw(raw) })
    }
}

/// Keeps what a thread read: the windows must then repaint. What to tell the
/// user if the file's icon could not be read.
pub fn received(mut loaded: Loaded) -> Option<String> {
    let icon = loaded.take_icon();
    STATE.with_borrow_mut(|s| {
        if loaded.generation != s.generation {
            return None;
        }
        let failed = icon.is_none();
        let image = icon.map_or(Image::Failed, |icon| Image::Ready(Rc::new(icon)));
        s.images.insert(loaded.key.clone(), image);
        s.arrivals += 1;
        failed.then(|| format!("Cannot read the icon of {}", loaded.file.display()))
    })
}

/// A look ready to draw: a glyph and maybe its colour, or a file's icon.
pub struct Drawn {
    /// What to write in the icon font where there is no `image`.
    pub glyph: String,
    /// The look's colour; none: the caller's own (the text's).
    pub color: Option<Rgba>,
    pub image: Option<Rc<Icon>>,
}

/// What to draw for a folder with `look`: `folder` is the glyph it has
/// without one, `size` the side in pixels a file's icon is drawn at. A name
/// the catalog does not have counts as none.
pub fn drawn(look: &Look, folder: &str, dark: bool, size: i32) -> Drawn {
    let catalog = catalog();
    let color = look
        .color_text()
        .and_then(|name| catalog.color(name))
        .map(|c| Rgba::rgb(c.rgb(dark)));
    let source = look.icon_text().and_then(|name| catalog.icon(name));
    let (glyph, image) = match source {
        Some(Source::Glyph(glyph)) => (glyph.to_string(), None),
        Some(Source::File { path, index }) => (folder.to_string(), image(path, *index, size)),
        None => (folder.to_string(), None),
    };
    Drawn {
        glyph,
        color,
        image,
    }
}

impl Drawn {
    /// Draws it centred in `area`: the image as it is, else the glyph at
    /// `glyph_size` in `color`. The size of the image is the one asked of
    /// [`drawn`].
    pub fn paint(&self, p: &mut Gdi, area: Rect, glyph_size: f32, image_size: i32, color: Rgba) {
        match &self.image {
            Some(icon) => p.icon(area, icon.handle(), image_size),
            None => p.text(
                area,
                &self.glyph,
                Font::Icon,
                glyph_size,
                color,
                Align::Center,
            ),
        }
    }
}
