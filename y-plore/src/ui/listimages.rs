//! The file list's **own** small image list (`docs/design/icons.md`, §2), in
//! place of the system's: **one per process** (every window runs on the one UI
//! thread, and the images are the same size in all of them).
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
//! The size is the system list's, so the list looks as it did with that one.
//! As then, it does not follow a window on a monitor of another DPI.
//!
//! Removing one image would move those after it. A slot freed is **used
//! again** by the next image, and the free slots at the end are cut off,
//! which gives their memory back (about 1 KB each at 16 px, spike S11).
//! The looks' images are freed when the catalog changes, the rows then asking
//! again; the types' stay, bounded by the types seen.

use std::cell::RefCell;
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
    HIMAGELIST, ILC_COLOR32, ILC_MASK, ILD_TRANSPARENT, ImageList_Create, ImageList_GetIcon,
    ImageList_GetIconSize, ImageList_ReplaceIcon, ImageList_SetImageCount,
    ImageList_SetOverlayImage,
};
use windows::core::PCWSTR;
use y_core::icon::Icon;
use y_plore::icons::system_image_list_small;
use y_plore::look::{ListIcons, Look, Source};
use y_plore::vcs::badge::{self, BadgeLook};
use y_plore::vcs::status::State;

use crate::ui::paint::{Rgba, icon_face};
use crate::ui::{gitcolumn, gitstyle, looks};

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

impl Images {
    fn new() -> Self {
        let (mut width, mut height) = (16, 16);
        // SAFETY: the system's list; then one of our own, which lives as long
        // as the process.
        let list = unsafe {
            let _ = ImageList_GetIconSize(
                system_image_list_small(),
                Some(&mut width),
                Some(&mut height),
            );
            ImageList_Create(width, height, ILC_COLOR32 | ILC_MASK, 32, 32)
        };
        Images {
            list,
            size: width,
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
    static IMAGES: RefCell<Option<Images>> = const { RefCell::new(None) };
}

fn with<T>(work: impl FnOnce(&mut Images) -> T) -> T {
    IMAGES.with_borrow_mut(|images| {
        let images = images.get_or_insert_with(Images::new);
        images.current();
        work(images)
    })
}

/// The list, to give to a list view with `LVS_SHAREIMAGELISTS`.
pub fn handle() -> HIMAGELIST {
    with(|images| images.list)
}

/// The side of the images, in pixels.
pub fn size() -> i32 {
    with(|images| images.size)
}

/// How much of a faded image shows, in hundredths.
const FADED: u32 = 45;

/// Where the faded copy of the image in `slot` is (`slot` itself if it cannot
/// be made). Not for a file's own icon, whose slot is freed on its own.
pub fn faded(slot: i32) -> i32 {
    with(|images| {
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

/// A file's own icon put in the list; its slot, to [`release`].
pub fn add(icon: &Icon) -> Option<i32> {
    with(|images| images.add(icon))
}

/// Frees a slot [`add`] gave.
pub fn release(slot: i32) {
    with(|images| images.release(slot));
}

/// How many slots the list has, free ones included.
pub fn count() -> i32 {
    with(|images| images.count)
}

/// Where the image of a type is: `system` is its index in the system list.
pub fn of_type(system: i32) -> i32 {
    with(|images| {
        images
            .slot(Key::Type(system), |_| copy_of_system(system).map(Rc::new))
            .unwrap_or(NO_IMAGE)
    })
}

fn copy_of_system(index: i32) -> Option<Icon> {
    // SAFETY: the system's list; the icon made is ours to destroy.
    unsafe {
        let icon = ImageList_GetIcon(system_image_list_small(), index, ILD_TRANSPARENT);
        (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
    }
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
pub fn overlay(badges: Badges, state: State, folder: bool) -> u32 {
    with(|images| {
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
pub fn of_row(name: &str, folder: bool, own: Option<&Look>, system: i32, theme: Theme) -> i32 {
    if let Some(image) = own.and_then(|look| of_look(look, FOLDER_SHAPE, theme)) {
        return image;
    }
    let style = looks::list_style();
    if style.icons == ListIcons::Windows {
        return of_type(system);
    }
    let (bare, look) = if folder {
        (FOLDER_SHAPE, Some(&style.folder))
    } else {
        (FILE_SHAPE, style.of_file(name))
    };
    look.and_then(|look| {
        of_look(look, bare, theme).or_else(|| {
            // A file's icon that is not there: the rule's colour stays.
            let colour_alone = Look {
                icon: None,
                color: look.color.clone(),
            };
            of_look(&colour_alone, bare, theme)
        })
    })
    .or_else(|| of_glyph(bare, theme.text))
    .unwrap_or_else(|| of_type(system))
}

/// Where the image of `look` is; `bare` is the glyph of a look that is a
/// colour alone. `None`: the catalog has neither of the look's names, or a
/// file's icon is not read yet (the first call asks for it) or cannot be.
fn of_look(look: &Look, bare: char, theme: Theme) -> Option<i32> {
    let catalog = looks::catalog();
    let color = look
        .color_text()
        .and_then(|name| catalog.color(name))
        .map(|c| Rgba::rgb(c.rgb(theme.dark)));
    let shape = match look.icon_text().and_then(|name| catalog.icon(name)) {
        Some(Source::File { path, index }) => {
            return with(|images| {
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
    of_glyph(shape, color.unwrap_or(theme.text))
}

/// Where the image of the glyph `shape` in `color` is.
fn of_glyph(shape: char, color: Rgba) -> Option<i32> {
    let Rgba(red, green, blue, _) = color;
    let rgb = u32::from_be_bytes([0, red, green, blue]);
    with(|images| {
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
