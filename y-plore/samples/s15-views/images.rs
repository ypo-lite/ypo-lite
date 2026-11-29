//! The images at one size: types' icons put in a canvas that may be taller
//! than the icon (the way tried to set a row's height, since the control has no
//! setting for it), and two made-up git badges as overlays.
//!
//! Spike limits: icons above the small size are scaled from the system's large
//! ones, so the big ones are rough. Where sharp ones come from is spike S16.

use std::collections::HashMap;

use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Controls::{
    HIMAGELIST, ILC_COLOR32, ILC_MASK, ILD_TRANSPARENT, ImageList_Create, ImageList_Destroy,
    ImageList_GetIcon, ImageList_GetIconSize, ImageList_ReplaceIcon, ImageList_SetOverlayImage,
};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_LARGEICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};
use windows::core::w;
use y_core::icon::Icon;
use y_plore::icons::system_image_list_small;

/// The overlays' numbers.
pub const MODIFIED: u32 = 1;
pub const NEW: u32 = 2;

pub struct Images {
    pub list: HIMAGELIST,
    /// The picture's side, in pixels.
    pub side: i32,
    /// The canvas, in pixels.
    pub width: i32,
    pub height: i32,
    slots: HashMap<i32, i32>,
}

fn system_large() -> HIMAGELIST {
    let mut info = SHFILEINFOW::default();
    // SAFETY: a NUL-terminated literal and a buffer of the size given.
    let list = unsafe {
        SHGetFileInfoW(
            w!(".txt"),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    HIMAGELIST(list as _)
}

fn side_of(list: HIMAGELIST) -> i32 {
    let (mut width, mut height) = (16, 16);
    // SAFETY: a system list, its size asked.
    let _ = unsafe { ImageList_GetIconSize(list, Some(&mut width), Some(&mut height)) };
    width
}

/// `picture` (a square of `side`) in the middle of a clear canvas.
fn centred(picture: &[u32], side: i32, width: i32, height: i32) -> Vec<u32> {
    let mut canvas = vec![0u32; (width * height) as usize];
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    for row in 0..side {
        let from = (row * side) as usize;
        let to = ((top + row) * width + left) as usize;
        canvas[to..to + side as usize].copy_from_slice(&picture[from..from + side as usize]);
    }
    canvas
}

/// A disc in the lower right quarter of a picture of `side`, in `color`
/// (`0x00RRGGBB`).
fn badge(side: i32, color: u32) -> Vec<u32> {
    // Half the icon's side, and never more than 32 pixels: a badge that grows
    // with a 256 px picture would cover it.
    let size = (side / 2).clamp(6, 32);
    let radius = size as f32 / 2.0;
    let mut pixels = vec![0u32; (side * side) as usize];
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
            if dx * dx + dy * dy <= radius * radius {
                let at = (side - size + y) * side + side - size + x;
                pixels[at as usize] = 0xFF00_0000 | color;
            }
        }
    }
    pixels
}

impl Images {
    /// A list for pictures of `side` pixels in canvases of `width` by
    /// `height`.
    pub fn new(side: i32, width: i32, height: i32) -> Self {
        let (width, height) = (width.max(side), height.max(side));
        // SAFETY: a list of our own, destroyed by `Drop`.
        let list = unsafe { ImageList_Create(width, height, ILC_COLOR32 | ILC_MASK, 32, 32) };
        let mut images = Self {
            list,
            side,
            width,
            height,
            slots: HashMap::new(),
        };
        for (number, color) in [(MODIFIED, 0xE0_8000), (NEW, 0x20_A040)] {
            let slot = images.add(&badge(side, color));
            // SAFETY: an image of our own list.
            let _ = unsafe { ImageList_SetOverlayImage(list, slot, number as i32) };
        }
        images
    }

    /// Adds a square picture of `self.side`, centred in the canvas.
    fn add(&mut self, picture: &[u32]) -> i32 {
        let canvas = centred(picture, self.side, self.width, self.height);
        let Some(icon) = icon_of(&canvas, self.width, self.height) else {
            return 0;
        };
        // SAFETY: our own list and a live icon, which it copies.
        unsafe { ImageList_ReplaceIcon(self.list, -1, icon.handle()) }
    }

    /// The slot of a type's icon, by its number in the system list.
    pub fn slot(&mut self, system: i32) -> i32 {
        if let Some(&slot) = self.slots.get(&system) {
            return slot;
        }
        let small = system_image_list_small();
        let source = if self.side > side_of(small) {
            system_large()
        } else {
            small
        };
        // SAFETY: a system list; the icon made is ours to destroy.
        let icon = unsafe {
            let icon = ImageList_GetIcon(source, system, ILD_TRANSPARENT);
            (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
        };
        let slot = icon
            .and_then(|icon| icon.to_straight_pixels(self.side))
            .map_or(0, |pixels| self.add(&pixels));
        self.slots.insert(system, slot);
        slot
    }
}

/// An icon of a `width` by `height` picture of straight-alpha pixels.
fn icon_of(pixels: &[u32], width: i32, height: i32) -> Option<Icon> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
        DeleteObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a DIB section of as many words as `pixels` has; the icon copies
    // both bitmaps, which are freed here.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(color.into());
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        // The mask is not used with an alpha channel, but must be there: all
        // zero, one bit per pixel, rows of whole 16-bit words.
        let empty = vec![0u8; ((width + 15) / 16 * 2 * height) as usize];
        let mask = CreateBitmap(width, height, 1, 1, Some(empty.as_ptr().cast()));
        let made = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        Some(Icon::from_raw(made.ok()?.0 as isize))
    }
}

impl Drop for Images {
    fn drop(&mut self) {
        // SAFETY: our own list; the control has been given another one.
        let _ = unsafe { ImageList_Destroy(Some(self.list)) };
    }
}
