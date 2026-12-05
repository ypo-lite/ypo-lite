//! The file list's **own** image lists (`docs/design/icons.md`, §2), in place
//! of the system's: **one per size in use, per process** (every window runs on
//! the one UI thread). The small one, the system's size, always exists; a
//! larger one (`docs/design/display-plan.md`, step 3) is made when a list first
//! shows that size ([`hold`]) and freed with its images when none shows it any
//! more ([`let_go`]). Every function takes the size, in pixels, of the list it
//! is about.
//!
//! It holds, each added when a row first shows it:
//!
//! * **the types' images**: copies of the system list's, whose index the
//!   lister put in the entry;
//! * **the looks'**, a folder's own or, in glyph style, a file type's: a
//!   glyph of the catalog drawn here, or a file's icon ([`looks::image`]);
//! * **the files' own**, which the cache of them adds and frees
//!   (`filecache`);
//! * **git's badges**, the list's overlays: fourteen slots, taken when a
//!   badge is first shown, and drawn again in place when what they are made
//!   from changes.
//!
//! The small size is the system list's, so the list looks as it did with that
//! one; a display size is scaled as it is ([`pixels`]). As then, it does not
//! follow a window on a monitor of another DPI. A type's image at a larger
//! size is the system's 32 or 48 px one, shrunk here by averaging.
//!
//! Removing one image would move those after it. A slot freed is **used
//! again** by the next image, and the free slots at the end are cut off,
//! which gives their memory back (about 1 KB each at 16 px, spike S11).
//! The looks' images are freed when the catalog changes, the rows then asking
//! again; the types' stay, bounded by the types seen.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, GdiFlush, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    HIMAGELIST, ILC_COLOR32, ILC_MASK, ILD_TRANSPARENT, ImageList_Create, ImageList_Destroy,
    ImageList_GetIcon, ImageList_GetIconSize, ImageList_ReplaceIcon, ImageList_SetImageCount,
    ImageList_SetOverlayImage,
};
use windows::core::PCWSTR;
use y_core::icon::Icon;
use y_plore::listing::icons::{self, Larger, system_image_list, system_image_list_small};
use y_plore::look::{ListIcons, Look, Source};
use y_plore::vcs::badge::{self, BadgeLook};
use y_plore::vcs::status::State;

use crate::ui::{gitcolumn, gitstyle, looks};
use y_plore::controls::paint::{Rgba, icon_face};

/// The glyphs of a folder and of a file that nothing else is said of.
const FOLDER_SHAPE: char = '\u{E8B7}';
const FILE_SHAPE: char = '\u{E7C3}';

/// What `iImage` is told when there is no image to give (`I_IMAGENONE`).
const NO_IMAGE: i32 = -2;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    /// By the index in the system list.
    Type(i32),
    /// A glyph in a colour (`0x00RRGGBB`).
    Glyph(char, u32),
    /// A file's icon, as the catalog writes the file.
    File(String, i32),
    /// Another slot's image, let through: a deleted row's.
    Faded(i32),
}

struct Images {
    list: HIMAGELIST,
    size: i32,
    slots: HashMap<Key, i32>,
    /// How many slots the list has, and those of them free.
    count: i32,
    free: BTreeSet<i32>,
    /// The catalog's ([`looks::generation`]) the slots were made with.
    generation: u64,
    /// The overlays' slots, in the order of [`badge::all`]; none before the
    /// first badge. They are never freed.
    overlays: Vec<i32>,
    /// What the overlays are drawn from now: with the catalog's generation,
    /// the git style's, and how many files' icons have arrived.
    drawn: Option<(Badges, u64, u64, u64)>,
}

impl Drop for Images {
    fn drop(&mut self) {
        // SAFETY: our own list; no list view holds it (ours draws from it
        // while painting only, and Windows' list view uses the small one, never
        // dropped).
        let _ = unsafe { ImageList_Destroy(Some(self.list)) };
    }
}

impl Images {
    fn new(size: i32) -> Self {
        // SAFETY: a list of our own, destroyed with this.
        let list = unsafe { ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, 32, 32) };
        Images {
            list,
            size,
            slots: HashMap::new(),
            count: 0,
            free: BTreeSet::new(),
            generation: looks::generation(),
            overlays: Vec::new(),
            drawn: None,
        }
    }

    /// Frees the looks' images if the catalog is not the one they were made
    /// from.
    fn current(&mut self) {
        let generation = looks::generation();
        if self.generation != generation {
            self.generation = generation;
            let mut stale = Vec::new();
            self.slots.retain(|key, &mut slot| {
                let kept = matches!(key, Key::Type(_));
                if !kept {
                    stale.push(slot);
                }
                kept
            });
            for slot in stale {
                self.release(slot);
            }
        }
    }

    /// Puts `icon` in a free slot, or a new one (the list copies it).
    fn add(&mut self, icon: &Icon) -> Option<i32> {
        // -1 adds at the end.
        let at = self.free.first().copied().unwrap_or(-1);
        // SAFETY: our own list and a live icon.
        let slot = unsafe { ImageList_ReplaceIcon(self.list, at, icon.handle()) };
        if slot < 0 {
            return None;
        }
        self.free.remove(&slot);
        self.count = self.count.max(slot + 1);
        Some(slot)
    }

    fn release(&mut self, slot: i32) {
        self.free.insert(slot);
        let count = without_free_tail(self.count, &mut self.free);
        if count != self.count {
            self.count = count;
            // SAFETY: our own list; only free slots are cut off.
            let _ = unsafe { ImageList_SetImageCount(self.list, count as u32) };
        }
    }

    /// Draws the overlays for `badges`, unless they are so already. False if
    /// one could not be made.
    fn draw_badges(&mut self, badges: Badges) -> bool {
        let wanted = (
            badges,
            self.generation,
            gitstyle::generation(),
            looks::arrivals(),
        );
        if self.drawn == Some(wanted) {
            return true;
        }
        self.drawn = None;
        let catalog = looks::catalog();
        let Badges {
            look,
            theme,
            window,
        } = badges;
        for (at, (state, folder)) in badge::all().enumerate() {
            let side = badge::symbol_side(&look, self.size, folder);
            let mut pixels = gitcolumn::picture(state, side, theme.dark, theme.text, &catalog)
                .map_or_else(
                    || vec![0; (self.size * self.size) as usize],
                    |symbol| badge::image(symbol, folder, &look, self.size, window.packed()),
                );
            // An icon with no alpha anywhere would show as a black square:
            // one pixel, not seen, keeps an empty one empty.
            if pixels.iter().all(|pixel| pixel >> 24 == 0)
                && let Some(first) = pixels.first_mut()
            {
                *first = 0x0100_0000;
            }
            let Some(icon) = Icon::from_pixels(self.size, &pixels) else {
                return false;
            };
            match self.overlays.get(at) {
                // SAFETY: a slot of our own list, kept for this badge.
                Some(&slot) => {
                    if unsafe { ImageList_ReplaceIcon(self.list, slot, icon.handle()) } < 0 {
                        return false;
                    }
                }
                None => {
                    let Some(slot) = self.add(&icon) else {
                        return false;
                    };
                    let number = badge::overlay_number(state, folder) as i32;
                    // SAFETY: an image of our own list, just added.
                    let set = unsafe { ImageList_SetOverlayImage(self.list, slot, number) };
                    if !set.as_bool() {
                        self.release(slot);
                        return false;
                    }
                    self.overlays.push(slot);
                }
            }
        }
        self.drawn = Some(wanted);
        true
    }

    /// The slot of `key`, which `make` gives the icon of the first time (the
    /// list copies it).
    fn slot(&mut self, key: Key, make: impl FnOnce(i32) -> Option<Rc<Icon>>) -> Option<i32> {
        if let Some(&slot) = self.slots.get(&key) {
            return Some(slot);
        }
        let icon = make(self.size)?;
        let slot = self.add(&icon)?;
        self.slots.insert(key, slot);
        Some(slot)
    }
}

/// How many slots are left once the `free` ones at the end of `count` are
/// cut off (and taken out of `free`).
fn without_free_tail(mut count: i32, free: &mut BTreeSet<i32>) -> i32 {
    while count > 0 && free.remove(&(count - 1)) {
        count -= 1;
    }
    count
}

thread_local! {
    /// The lists, by the side of their images.
    static IMAGES: RefCell<HashMap<i32, Images>> = RefCell::new(HashMap::new());
    /// How many lists show each size ([`hold`]).
    static HELD: RefCell<HashMap<i32, usize>> = RefCell::new(HashMap::new());
    /// The system's small size, once asked.
    static BASE: Cell<i32> = const { Cell::new(0) };
}

/// Works on the list of `size`, made if there is none.
fn with<T>(size: i32, work: impl FnOnce(&mut Images) -> T) -> T {
    IMAGES.with_borrow_mut(|lists| {
        let images = lists.entry(size).or_insert_with(|| Images::new(size));
        images.current();
        work(images)
    })
}

/// The side of the system's small images, in pixels: the small list's.
pub fn base() -> i32 {
    if BASE.get() == 0 {
        let (mut width, mut height) = (16, 16);
        // SAFETY: a plain query on the system's list.
        let _ = unsafe {
            ImageList_GetIconSize(
                system_image_list_small(),
                Some(&mut width),
                Some(&mut height),
            )
        };
        BASE.set(width.max(1));
    }
    BASE.get()
}

/// The side in pixels of a display size given at 100 % (16, 20, 24, 32,
/// 48): scaled as the system's small images are, 16 being exactly theirs.
pub fn pixels(size: i32) -> i32 {
    scaled(size, base())
}

fn scaled(size: i32, base: i32) -> i32 {
    if size == 16 {
        base
    } else {
        (size * base + 8) / 16
    }
}

/// A list shows images of `size` pixels from now on, until [`let_go`].
pub fn hold(size: i32) {
    HELD.with_borrow_mut(|held| *held.entry(size).or_default() += 1);
}

/// A list no longer shows `size`: the last one gone, the list of that size
/// and its images are freed (the small one stays: it is never large), and so
/// are the files' own icons cached at that size.
pub fn let_go(size: i32) {
    let unused = HELD.with_borrow_mut(|held| {
        let Some(count) = held.get_mut(&size) else {
            return false;
        };
        *count -= 1;
        if *count > 0 {
            return false;
        }
        held.remove(&size);
        true
    });
    if unused && size != base() {
        crate::ui::filecache::drop_size(size);
        IMAGES.with_borrow_mut(|lists| lists.remove(&size));
    }
}

/// The sizes that have a list now, smallest first.
#[cfg(test)]
pub fn alive_sizes() -> Vec<i32> {
    let mut sizes: Vec<i32> = IMAGES.with_borrow(|lists| lists.keys().copied().collect());
    sizes.sort_unstable();
    sizes
}

/// Whether a list shows `size` now.
pub fn is_held(size: i32) -> bool {
    size == base() || HELD.with_borrow(|held| held.contains_key(&size))
}

/// The list of `size`, to draw from (or, the small one, to give to a list view
/// with `LVS_SHAREIMAGELISTS`).
pub fn handle(size: i32) -> HIMAGELIST {
    with(size, |images| images.list)
}

/// How much of a faded image shows, in hundredths.
const FADED: u32 = 45;

/// Where the faded copy of the image in `slot` is (`slot` itself if it cannot
/// be made). Not for a file's own icon, whose slot is freed on its own.
pub fn faded(size: i32, slot: i32) -> i32 {
    with(size, |images| {
        let list = images.list;
        images
            .slot(Key::Faded(slot), |size| {
                // SAFETY: our own list; the icon made is ours to destroy.
                let icon = unsafe {
                    let icon = ImageList_GetIcon(list, slot, ILD_TRANSPARENT);
                    (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
                }?;
                let mut pixels = icon.to_straight_pixels(size)?;
                fade(&mut pixels);
                Icon::from_pixels(size, &pixels).map(Rc::new)
            })
            .unwrap_or(slot)
    })
}

/// Lets what is under show through `pixels` (straight alpha).
fn fade(pixels: &mut [u32]) {
    for pixel in pixels {
        *pixel = ((*pixel >> 24) * FADED / 100) << 24 | *pixel & 0x00FF_FFFF;
    }
}

/// A file's own icon put in the list of `size`; its slot, to [`release`].
pub fn add(size: i32, icon: &Icon) -> Option<i32> {
    with(size, |images| images.add(icon))
}

/// Frees a slot [`add`] gave; nothing if the list of `size` is gone already.
pub fn release(size: i32, slot: i32) {
    IMAGES.with_borrow_mut(|lists| {
        if let Some(images) = lists.get_mut(&size) {
            images.release(slot);
        }
    });
}

/// How many slots the lists have together, free ones included.
pub fn count() -> i32 {
    IMAGES.with_borrow(|lists| lists.values().map(|images| images.count).sum())
}

/// Where the image of a type is: `system` is its index in the system list,
/// `name` and `folder` the item's (only its extension counts), to find where
/// the type's icon comes from.
///
/// Above the small size the picture is **loaded from that place at the size
/// wanted**, and freed with our list; the system's larger lists are only for
/// a type whose icon has no such place, as they keep what they were asked for
/// as long as the process lives.
pub fn of_type(size: i32, system: i32, name: &str, folder: bool) -> i32 {
    with(size, |images| {
        images
            .slot(Key::Type(system), |size| {
                loaded_type(name, folder, size)
                    .or_else(|| copy_of_system(system, size))
                    .map(Rc::new)
            })
            .unwrap_or(NO_IMAGE)
    })
}

/// A system list and the side of its images.
type SystemList = (HIMAGELIST, i32);

thread_local! {
    /// The system's larger lists, once asked (`None` inside: not given).
    static LARGER: RefCell<Vec<(Larger, Option<SystemList>)>> = const { RefCell::new(Vec::new()) };
}

fn larger(which: Larger) -> Option<SystemList> {
    LARGER.with_borrow_mut(|known| {
        if let Some((_, found)) = known.iter().find(|(w, _)| *w == which) {
            return *found;
        }
        let found = system_image_list(which);
        known.push((which, found));
        found
    })
}

/// The system's image `index` at `size` pixels: the small list's as it is;
/// else taken from the smallest of the larger lists that is not smaller
/// (the largest if none), shrunk to `size` by averaging.
///
/// A type with no image as large as the jumbo list's has its smaller one in
/// that list's top left corner: it is drawn **at its own size, in the middle**
/// (as Explorer does), not stretched to a blur.
fn copy_of_system(index: i32, size: i32) -> Option<Icon> {
    let (list, native) = if size == base() {
        (system_image_list_small(), size)
    } else {
        let lists = [Larger::Large, Larger::ExtraLarge, Larger::Jumbo].map(larger);
        lists
            .iter()
            .flatten()
            .find(|(_, native)| *native >= size)
            .or(lists.iter().flatten().last())
            .copied()
            .unwrap_or((system_image_list_small(), base()))
    };
    // SAFETY: the system's list; the icon made is ours to destroy.
    let icon = unsafe {
        let icon = ImageList_GetIcon(list, index, ILD_TRANSPARENT);
        (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
    }?;
    let pixels = icon.to_straight_pixels(native)?;
    let jumbo = larger(Larger::Jumbo).is_some_and(|(jumbo, _)| jumbo == list);
    if jumbo
        && let Some((_, small)) = larger(Larger::ExtraLarge)
        && small < native
        && in_corner(&pixels, native as usize, small as usize)
    {
        let small_icon = copy_of_system(index, small.min(size))?;
        if small >= size {
            return Some(small_icon);
        }
        let inner = small_icon.to_straight_pixels(small)?;
        return Icon::from_pixels(size, &centred(&inner, small as usize, size as usize));
    }
    if native == size {
        return Some(icon);
    }
    Icon::from_pixels(size, &resize(&pixels, native as usize, size as usize))
}

/// A type's icon at `size`, loaded from where the type says it is; `None`
/// for the small size (the system's small list is the one every part of the
/// window uses already) or a type with no such place.
fn loaded_type(name: &str, folder: bool, size: i32) -> Option<Icon> {
    if size == base() {
        return None;
    }
    let (file, index) = icons::type_icon_location(name, folder)?;
    Icon::extract(&file, index, size)
}

/// Whether a picture of `side`² pixels shows nothing outside its top left
/// `corner`² (the jumbo list's way of holding a smaller image).
fn in_corner(pixels: &[u32], side: usize, corner: usize) -> bool {
    pixels.chunks(side).enumerate().all(|(y, line)| {
        line.iter()
            .enumerate()
            .all(|(x, p)| (x < corner && y < corner) || p >> 24 == 0)
    })
}

/// A picture of `from`² pixels in the middle of an empty one of `to`².
fn centred(pixels: &[u32], from: usize, to: usize) -> Vec<u32> {
    let mut out = vec![0; to * to];
    let at = (to - from) / 2;
    for (y, line) in pixels.chunks(from).enumerate() {
        out[(at + y) * to + at..(at + y) * to + at + from].copy_from_slice(line);
    }
    out
}

/// A square picture of `from`² pixels (straight alpha, `0xAARRGGBB`) at
/// `to`²: each new pixel is the average of the old ones it covers, weighed by
/// how much of each it covers and by their alpha, so that the edges of a
/// shape do not darken. Larger is done the same way (each new pixel within
/// one old one).
pub fn resize(pixels: &[u32], from: usize, to: usize) -> Vec<u32> {
    if from == to || from == 0 || to == 0 {
        return pixels.to_vec();
    }
    let ratio = from as f64 / to as f64;
    // For each new column (or row), the old ones it covers and how much.
    let spans: Vec<Vec<(usize, f64)>> = (0..to)
        .map(|n| {
            let (start, end) = (n as f64 * ratio, (n + 1) as f64 * ratio);
            let mut span = Vec::new();
            let mut at = start.floor() as usize;
            while (at as f64) < end && at < from {
                let part = (end.min(at as f64 + 1.0) - start.max(at as f64)).max(0.0);
                if part > 0.0 {
                    span.push((at, part));
                }
                at += 1;
            }
            span
        })
        .collect();
    let mut out = Vec::with_capacity(to * to);
    for rows in &spans {
        for columns in &spans {
            let (mut a, mut r, mut g, mut b, mut area) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for &(y, wy) in rows {
                for &(x, wx) in columns {
                    let pixel = pixels[y * from + x];
                    let weight = wx * wy;
                    let alpha = f64::from(pixel >> 24) * weight;
                    a += alpha;
                    r += f64::from((pixel >> 16) & 0xFF) * alpha;
                    g += f64::from((pixel >> 8) & 0xFF) * alpha;
                    b += f64::from(pixel & 0xFF) * alpha;
                    area += weight;
                }
            }
            if a <= 0.0 {
                out.push(0);
                continue;
            }
            let channel = |c: f64| (c / a).round().clamp(0.0, 255.0) as u32;
            let alpha = (a / area).round().clamp(0.0, 255.0) as u32;
            out.push(alpha << 24 | channel(r) << 16 | channel(g) << 8 | channel(b));
        }
    }
    out
}

/// How a glyph is drawn: the theme, and the colour of one that has none
/// (the list's text).
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub text: Rgba,
}

/// What git's badges are drawn from.
#[derive(Clone, Copy, PartialEq)]
pub struct Badges {
    pub look: BadgeLook,
    pub theme: Theme,
    /// The list's background.
    pub window: Rgba,
}

/// The overlay's number for a row in `state`, its images drawn as `badges`
/// says; 0, no overlay, if they cannot be.
pub fn overlay(size: i32, badges: Badges, state: State, folder: bool) -> u32 {
    with(size, |images| {
        if images.draw_badges(badges) {
            badge::overlay_number(state, folder)
        } else {
            0
        }
    })
}

/// The image of a row called `name`: `own` is the look of its folder, if it
/// has one, and `system` the index of its type's image in the system list.
///
/// In the Windows style, a folder's look, else the type's image. In glyph
/// style ([`ListIcons::Glyphs`]), a glyph or an icon of the catalog: what the
/// catalog does not have, or a file's icon not there (yet), leaves the plain
/// glyph of a folder or a file.
pub fn of_row(
    size: i32,
    name: &str,
    folder: bool,
    own: Option<&Look>,
    system: i32,
    theme: Theme,
) -> i32 {
    if let Some(image) = own.and_then(|look| of_look(size, look, FOLDER_SHAPE, theme)) {
        return image;
    }
    let style = looks::list_style();
    if style.icons == ListIcons::Windows {
        return of_type(size, system, name, folder);
    }
    let (bare, look) = if folder {
        (FOLDER_SHAPE, Some(&style.folder))
    } else {
        (FILE_SHAPE, style.of_file(name))
    };
    look.and_then(|look| {
        of_look(size, look, bare, theme).or_else(|| {
            // A file's icon that is not there: the rule's colour stays.
            let colour_alone = Look {
                icon: None,
                color: look.color.clone(),
            };
            of_look(size, &colour_alone, bare, theme)
        })
    })
    .or_else(|| of_glyph(size, bare, theme.text))
    .unwrap_or_else(|| of_type(size, system, name, folder))
}

/// Where the image of `look` is; `bare` is the glyph of a look that is a
/// colour alone. `None`: the catalog has neither of the look's names, or a
/// file's icon is not read yet (the first call asks for it) or cannot be.
fn of_look(size: i32, look: &Look, bare: char, theme: Theme) -> Option<i32> {
    let catalog = looks::catalog();
    let color = look
        .color_text()
        .and_then(|name| catalog.color(name))
        .map(|c| Rgba::rgb(c.rgb(theme.dark)));
    let shape = match look.icon_text().and_then(|name| catalog.icon(name)) {
        Some(Source::File { path, index }) => {
            return with(size, |images| {
                let key = Key::File(path.clone(), *index);
                images.slot(key, |size| looks::image(path, *index, size))
            });
        }
        Some(Source::Glyph(shape)) => *shape,
        // A colour alone.
        None => {
            color?;
            bare
        }
    };
    of_glyph(size, shape, color.unwrap_or(theme.text))
}

/// Where the image of the glyph `shape` in `color` is.
fn of_glyph(size: i32, shape: char, color: Rgba) -> Option<i32> {
    let Rgba(red, green, blue, _) = color;
    let rgb = u32::from_be_bytes([0, red, green, blue]);
    with(size, |images| {
        images.slot(Key::Glyph(shape, rgb), |size| {
            Icon::from_pixels(size, &tinted(&coverage(shape, size)?, rgb)).map(Rc::new)
        })
    })
}

/// How much of each pixel of a `size`×`size` picture the glyph covers, 0 to
/// 255.
pub fn glyph_alpha(glyph: char, size: i32) -> Option<Vec<u8>> {
    // `coverage` is white on black: any channel says how much.
    Some(
        coverage(glyph, size)?
            .iter()
            .map(|p| (p >> 8) as u8)
            .collect(),
    )
}

/// How much of each pixel `shape` covers, drawn `size` high in the icon font:
/// white on black, in greys (ClearType's colours would not do for a mask).
/// `BGRX` words, top row first.
fn coverage(shape: char, size: i32) -> Option<Vec<u32>> {
    let side = usize::try_from(size).ok().filter(|&side| side > 0)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let face: Vec<u16> = icon_face().encode_utf16().chain(Some(0)).collect();
    let mut text: Vec<u16> = shape.encode_utf16(&mut [0; 2]).to_vec();
    let mut area = RECT {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };
    // SAFETY: a DIB section of `side`² pixels, which starts black, with a DC
    // and a font of ours; read after a flush, and all freed here.
    unsafe {
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            FONT_CHARSET(1),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            ANTIALIASED_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        );
        let old_bitmap = SelectObject(dc, bitmap.into());
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP,
        );
        let _ = GdiFlush();
        let pixels = (!bits.is_null())
            .then(|| std::slice::from_raw_parts(bits.cast::<u32>(), side * side).to_vec());
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

/// The colour `rgb` where `coverage` is white: straight alpha, as
/// [`Icon::from_pixels`] takes it.
fn tinted(coverage: &[u32], rgb: u32) -> Vec<u32> {
    coverage
        .iter()
        .map(|pixel| {
            // The three channels are equal in grey; green, in case.
            let alpha = (pixel >> 8) & 0xFF;
            if alpha == 0 { 0 } else { alpha << 24 | rgb }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_free_slots_at_the_end_are_cut_off() {
        let mut free = BTreeSet::from([1, 3, 4]);
        assert_eq!(without_free_tail(5, &mut free), 3);
        assert_eq!(free, BTreeSet::from([1]));
        free.extend([0, 2]);
        assert_eq!(without_free_tail(3, &mut free), 0);
        assert!(free.is_empty());
    }

    #[test]
    fn a_display_size_is_scaled_as_the_small_images_are() {
        assert_eq!(scaled(16, 16), 16);
        assert_eq!(scaled(32, 16), 32);
        assert_eq!(scaled(16, 24), 24, "150 %: the system's own");
        assert_eq!(scaled(20, 24), 30);
        assert_eq!(scaled(48, 32), 96, "200 %");
    }

    #[test]
    fn a_picture_shrunk_keeps_its_colours_and_averages_its_edges() {
        // A red square: red at any size.
        let red = vec![0xFFFF_0000; 32 * 32];
        assert!(resize(&red, 32, 24).iter().all(|&p| p == 0xFFFF_0000));
        // Half opaque white, half empty: half covered, still white.
        let half: Vec<u32> = (0..4)
            .map(|n| if n % 2 == 0 { 0xFFFF_FFFF } else { 0 })
            .collect();
        assert_eq!(resize(&half, 2, 1), [0x80FF_FFFF]);
        // 3 to 2: the middle pixel is shared, by halves.
        let line: Vec<u32> = (0..9)
            .map(|n| if n % 3 == 1 { 0xFF00_00FF } else { 0xFF00_0000 })
            .collect();
        let two = resize(&line, 3, 2);
        assert_eq!(two.len(), 4);
        assert!(
            two.iter()
                .all(|&p| p >> 24 == 0xFF && p & 0xFF > 0 && p & 0xFF < 0xFF)
        );
        assert_eq!(resize(&red, 32, 32), red);
    }

    #[test]
    fn the_larger_system_lists_give_their_images_at_any_size() {
        let (_, large) = larger(Larger::Large).expect("the 32 px list");
        let (_, extra) = larger(Larger::ExtraLarge).expect("the 48 px list");
        let (_, jumbo) = larger(Larger::Jumbo).expect("the 256 px list");
        assert!(
            large >= 32 && extra >= large && jumbo >= 256,
            "{large} {extra} {jumbo}"
        );
        // Image 0 of the system lists is always there (a document's).
        for size in [20, 24, 32, 48, 72, 96, 128, 256] {
            let icon = copy_of_system(0, size).expect("copied");
            let pixels = icon.to_straight_pixels(size).expect("drawn");
            assert!(
                pixels.iter().any(|p| p >> 24 != 0),
                "something shows at {size}"
            );
        }
    }

    /// A probe (run alone, `--nocapture`): the types' images at every size,
    /// each size let go after, three times; the memory after each round.
    #[test]
    #[ignore = "a probe of memory: run alone"]
    fn probe_memory_of_the_types_through_the_sizes() {
        use y_plore::listing::icons::IconIndex;
        let kinds = [
            "txt", "rs", "png", "pdf", "zip", "md", "toml", "json", "html", "css", "js", "jpg",
            "gif", "mp3", "mp4", "doc", "docx", "xls", "xlsx", "ppt", "csv", "xml", "bat", "ps1",
            "py", "c", "h", "cpp", "ini", "log", "svg", "wav", "7z", "iso", "msi", "dll",
        ];
        let mut index = IconIndex::new(false);
        let systems: Vec<i32> = kinds
            .iter()
            .map(|k| {
                let name: Vec<u16> = format!("file.{k}").encode_utf16().collect();
                index.index(&[], &name, 0x80)
            })
            .collect();
        let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
        let now = || y_plore::metrics::memory().private_bytes;
        eprintln!("start: {:.1} MB, {} types", mb(now()), index.distinct());
        let located: Vec<_> = kinds
            .iter()
            .map(|k| icons::type_icon_location(&format!("file.{k}"), false))
            .collect();
        eprintln!(
            "located: {} of {}; {:?}",
            located.iter().flatten().count(),
            kinds.len(),
            located.iter().take(6).collect::<Vec<_>>()
        );
        for round in 1..=3 {
            for size in [20, 24, 32, 48, 64, 96, 128, 256] {
                hold(size);
                for (&system, kind) in systems.iter().zip(kinds) {
                    of_type(size, system, &format!("file.{kind}"), false);
                }
                let held = mb(now());
                let_go(size);
                eprintln!(
                    "  round {round} at {size}: {held:.1} MB, then {:.1} MB",
                    mb(now())
                );
            }
            eprintln!(
                "round {round}: {:.1} MB, lists {:?}",
                mb(now()),
                alive_sizes()
            );
        }
    }

    #[test]
    fn a_small_image_in_the_corner_is_found_and_centred() {
        let mut pixels = vec![0u32; 16];
        pixels[0] = 0xFF00_0000;
        pixels[5] = 0xFF00_0000;
        assert!(in_corner(&pixels, 4, 2));
        pixels[15] = 0x0100_0000;
        assert!(!in_corner(&pixels, 4, 2), "a pixel outside shows");
        let out = centred(&[1, 2, 3, 4], 2, 4);
        assert_eq!(out, [0, 0, 0, 0, 0, 1, 2, 0, 0, 3, 4, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn fading_lowers_the_alpha_and_keeps_the_colour() {
        let mut pixels = [0xFF12_3456, 0x0000_0000];
        fade(&mut pixels);
        assert_eq!(pixels, [0x7212_3456, 0]);
    }

    #[test]
    fn coverage_becomes_the_alpha_of_one_colour() {
        assert_eq!(
            tinted(&[0, 0x00FF_FFFF, 0x0080_8080], 0x0012_3456),
            [0, 0xFF12_3456, 0x8012_3456]
        );
    }

    #[test]
    fn a_glyph_covers_part_of_its_square() {
        let folder = FOLDER_SHAPE;
        let pixels = coverage(folder, 16).expect("it draws");
        assert_eq!(pixels.len(), 256);
        let covered = pixels.iter().filter(|p| **p & 0xFF00 != 0).count();
        assert!(covered > 20 && covered < 256, "{covered} pixels");
        assert!(coverage(folder, 0).is_none());
    }
}
