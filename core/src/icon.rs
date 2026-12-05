//! An icon this process owns ([`Icon`]): extracted from a file, made from
//! pixels, or copied from another application's window, and turned into
//! what a menu, an overlay or a settings app draws (a bitmap, pixels, PNG
//! bytes). Finding *which* icon a file, folder or app gets is [`cache`]'s
//! job, re-exported here.

use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_TIMEOUT, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW,
    HBITMAP, ReleaseDC, SelectObject,
};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateIconIndirect, DI_MASK, DI_NORMAL, DestroyIcon, DrawIconEx, GCLP_HICONSM,
    GetClassLongPtrW, HICON, ICONINFO, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
};
use windows::core::HSTRING;

pub mod cache;

pub use cache::{IconCache, StockIcon, count_in_file};

/// An icon this process extracted — [`Drop`] destroys the underlying
/// `HICON`, the same RAII shape as [`crate::tray::TrayIcon`].
pub struct Icon(HICON);

impl Icon {
    pub fn handle(&self) -> HICON {
        self.0
    }

    /// The icon `index` of the file at `path` (an `.ico`, `.exe` or `.dll`),
    /// at `size` pixels: from the file's frame nearest that size, or `None`
    /// if the file cannot be read or has no such icon. A negative `index` is
    /// a resource id (see [`cache`]). Reads the file: not
    /// for a thread that must not wait.
    pub fn extract(path: &str, index: i32, size: i32) -> Option<Icon> {
        let mut large = HICON::default();
        let size = size.clamp(1, 256) as u32;
        // SAFETY: a NUL-terminated path, and one handle asked for, which is
        // a local that receives it.
        let result = unsafe {
            SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut large), None, size)
        };
        // `S_FALSE` (no icon there) leaves the handle null.
        (result.is_ok() && !large.is_invalid()).then_some(Icon(large))
    }

    /// An icon of `size`×`size` pixels drawn by the caller: `0xAARRGGBB`
    /// words with **straight** alpha (not premultiplied), top row first.
    /// `None` if there are not `size`×`size` of them or Windows refuses.
    pub fn from_pixels(size: i32, pixels: &[u32]) -> Option<Icon> {
        let side = usize::try_from(size).ok()?;
        if side == 0 || pixels.len() != side * side {
            return None;
        }
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        icon_of_bgra(size, size, &bytes)
    }

    /// The handle, given up: the caller owns it, to give it back to
    /// [`Icon::from_raw`] (how an icon crosses to another thread, which an
    /// `Icon` does not).
    pub fn into_raw(self) -> isize {
        std::mem::ManuallyDrop::new(self).0.0 as isize
    }

    /// Takes back what [`Icon::into_raw`] gave.
    ///
    /// # Safety
    ///
    /// `raw` must come from `into_raw`, and be taken back once.
    pub unsafe fn from_raw(raw: isize) -> Icon {
        Icon(HICON(raw as _))
    }

    /// A second, independently-owned handle to the same image. [`IconCache`]
    /// keeps one master `Icon` per cache entry and hands out a duplicate to
    /// every caller, so each one can drop its own copy — a menu item
    /// removed, a tray icon replaced — without disturbing the cache's own
    /// copy or any other caller's. `None` if Windows can't duplicate it,
    /// which should not happen for a handle this process itself created,
    /// but is not worth a panic if it ever does.
    fn duplicate(&self) -> Option<Icon> {
        unsafe { CopyIcon(self.0) }.ok().map(Icon)
    }

    /// A private copy of the small icon of another application's `window`,
    /// or `None` if it has none to give.
    ///
    /// Asks the window (`WM_GETICON`), then falls back to its class. The ask
    /// is bounded to 250 ms and gives up on a hung window, so a stuck
    /// application cannot freeze the caller's message loop. The handle the
    /// window hands back belongs to *it* and can vanish when it does, so what
    /// is returned is a copy, owned — and destroyed — here.
    pub fn of_window(window: HWND) -> Option<Icon> {
        // ICON_SMALL2 (the size the shell uses for its own lists), ICON_SMALL,
        // then ICON_BIG, which the system scales when drawn.
        const WHICH: [usize; 3] = [2, 0, 1];

        let mut found = 0usize;
        for which in WHICH {
            let mut reply = 0usize;
            let sent = unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_GETICON,
                    WPARAM(which),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    250,
                    Some(&mut reply),
                )
            };
            if sent.0 == 0 {
                // Timed out or hung: asking again would only wait again.
                if unsafe { GetLastError() } == ERROR_TIMEOUT {
                    break;
                }
                continue;
            }
            if reply != 0 {
                found = reply;
                break;
            }
        }
        if found == 0 {
            found = unsafe { GetClassLongPtrW(window, GCLP_HICONSM) } as usize;
        }
        if found == 0 {
            return None;
        }

        unsafe { CopyIcon(HICON(found as *mut c_void)) }
            .ok()
            .map(Icon)
    }

    /// Renders this icon into a `size`×`size` 32-bit ARGB bitmap suitable
    /// for a menu item's `hbmpItem` (`MIIM_BITMAP`, see
    /// [`crate::menu::PopupMenu::set_item_icon`]) — a menu wants a bitmap,
    /// not an icon, and per-pixel alpha is what lets Windows blend it
    /// properly against a themed or highlighted row instead of showing a
    /// hard-edged square. `DrawIconEx` is what actually draws the icon
    /// (mask and image both, `DI_NORMAL`) into a freshly created DIB
    /// section; the section starts as whatever memory `CreateDIBSection`
    /// handed back, so it is explicitly zeroed first — otherwise the
    /// icon's own transparent pixels would show that leftover memory
    /// through instead of coming out fully transparent.
    pub fn to_bitmap(&self, size: i32) -> Option<Bitmap> {
        let (bitmap, bits) = self.drawn(size)?;
        // SAFETY: the pixels of `bitmap`, which lives and is not shared.
        let pixels = unsafe { std::slice::from_raw_parts_mut(bits, byte_count(size)) };
        // Premultiplied as `to_bitmap`'s callers have had it.
        for pixel in pixels.chunks_exact_mut(4) {
            let a = pixel[3] as u32;
            pixel[0] = ((pixel[0] as u32 * a) / 255) as u8; // B
            pixel[1] = ((pixel[1] as u32 * a) / 255) as u8; // G
            pixel[2] = ((pixel[2] as u32 * a) / 255) as u8; // R
        }
        Some(bitmap)
    }

    /// This icon drawn at `size`×`size` as `0xAARRGGBB` words with
    /// **straight** alpha, top row first: what [`Icon::from_pixels`] takes,
    /// to change an icon and make one again.
    ///
    /// `DrawIconEx` on the cleared bitmap leaves an icon that has alpha
    /// **premultiplied** (a half-transparent `FF8040` comes out `804020`),
    /// which is undone here. ([`Icon::to_bitmap`] multiplies once more: its
    /// half-transparent pixels are darker than the icon's.)
    pub fn to_straight_pixels(&self, size: i32) -> Option<Vec<u32>> {
        // An icon with no alpha channel is told by its pixels before the
        // mask gives them one: those are straight already.
        let (bitmap, bits) = self.drawn(size)?;
        // SAFETY: the pixels of `bitmap`, which outlives this view of them.
        let pixels = unsafe { std::slice::from_raw_parts(bits, byte_count(size)) };
        let masked = pixels.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255);
        let row = size as usize * 4;
        let mut straight = Vec::with_capacity(pixels.len() / 4);
        // The bitmap is bottom-up.
        for line in pixels.chunks_exact(row).rev() {
            for p in line.chunks_exact(4) {
                let alpha = u32::from(p[3]);
                let channel = |value: u8| match alpha {
                    0 => 0,
                    _ if masked => u32::from(value),
                    _ => ((u32::from(value) * 255 + alpha / 2) / alpha).min(255),
                };
                straight
                    .push(alpha << 24 | channel(p[2]) << 16 | channel(p[1]) << 8 | channel(p[0]));
            }
        }
        drop(bitmap);
        Some(straight)
    }

    /// This icon drawn into a bitmap of its own, with the alpha of its mask
    /// if it has none: the bitmap and where its pixels are ([`byte_count`]
    /// bytes, BGRA, bottom row first), which live as long as it does.
    fn drawn(&self, size: i32) -> Option<(Bitmap, *mut u8)> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: size, // positive: bottom-up: the conventional, most widely supported orientation
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let info = BITMAPINFO {
            bmiHeader: header,
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        if bits.is_null() {
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return None;
        }
        unsafe {
            std::ptr::write_bytes(bits.cast::<u8>(), 0, (size as usize) * (size as usize) * 4)
        };

        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return None;
        }
        let previous = unsafe { SelectObject(dc, bitmap.into()) };
        let drawn = unsafe { DrawIconEx(dc, 0, 0, self.0, size, size, 0, None, DI_NORMAL) };
        unsafe { SelectObject(dc, previous) };
        let _ = unsafe { DeleteDC(dc) };

        if drawn.is_err() {
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return None;
        }

        // SAFETY: the DIB section's own pixels, drawn; the view ends here.
        let pixels = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_count(size)) };

        // A classic icon (PuTTY's, Pageant's: 4/8-bit colour plus an AND
        // mask) has no alpha channel, so GDI draws its colours into the DIB
        // and leaves every alpha byte at 0 — premultiplied below, that is a
        // fully invisible icon. Rebuild the alpha from the icon's mask.
        if pixels.chunks_exact(4).all(|pixel| pixel[3] == 0)
            && let Some(mask) = self.mask(size)
        {
            for (pixel, covered) in pixels.chunks_exact_mut(4).zip(mask) {
                pixel[3] = if covered { 255 } else { 0 };
            }
        }

        Some((Bitmap(bitmap), bits.cast()))
    }

    /// This icon drawn at `size`×`size` as `0xAARRGGBB` words, premultiplied
    /// and top row first — the layout of `overlay::Canvas`'s pixels, so
    /// `Canvas::blit` can composite it. Goes through [`Icon::to_bitmap`], so
    /// it draws and handles masks the same way; `None` if that fails.
    pub fn to_pixels(&self, size: i32) -> Option<Vec<u32>> {
        let bgra = self.to_bitmap(size)?.pixels(size)?;
        let row = size as usize * 4;
        // The bitmap is bottom-up.
        let mut pixels = Vec::with_capacity(bgra.len() / 4);
        for line in bgra.chunks_exact(row).rev() {
            pixels.extend(
                line.chunks_exact(4)
                    .map(|bgra| u32::from_le_bytes([bgra[0], bgra[1], bgra[2], bgra[3]])),
            );
        }
        Some(pixels)
    }

    /// This icon as PNG bytes, `size`×`size` with straight alpha — what a UI
    /// toolkit that loads images from encoded data wants (`windows-reactor`'s
    /// `Image::source_data`). Goes through [`Icon::to_bitmap`], so it draws
    /// and handles masks the same way; `None` if that fails.
    pub fn to_png(&self, size: i32) -> Option<Vec<u8>> {
        let bgra = self.to_bitmap(size)?.pixels(size)?;
        let row = size as usize * 4;
        let mut rgba = Vec::with_capacity(bgra.len());
        // The bitmap is bottom-up and premultiplied; a PNG is top-down and straight.
        for line in bgra.chunks_exact(row).rev() {
            for pixel in line.chunks_exact(4) {
                let alpha = pixel[3] as u32;
                let straight = |channel: u8| {
                    (channel as u32 * 255)
                        .checked_div(alpha)
                        .map_or(0, |value| value.min(255) as u8)
                };
                rgba.extend_from_slice(&[
                    straight(pixel[2]),
                    straight(pixel[1]),
                    straight(pixel[0]),
                    pixel[3],
                ]);
            }
        }
        let png = crate::png::encode_rgba(size as u32, size as u32, &rgba);
        (!png.is_empty()).then_some(png)
    }

    /// Which pixels of this icon are opaque, per its AND mask (`DI_MASK`
    /// draws black where the icon covers the pixel, white where it lets the
    /// background through). Row order is the DIB's own (bottom-up), the same
    /// as [`Icon::to_bitmap`]'s, so the two line up pixel for pixel. `None`
    /// if the scratch bitmap cannot be made.
    fn mask(&self, size: i32) -> Option<Vec<bool>> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        if bits.is_null() {
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return None;
        }
        let len = (size as usize) * (size as usize) * 4;
        // White first: anything the mask does not paint black is transparent.
        unsafe { std::ptr::write_bytes(bits.cast::<u8>(), 0xFF, len) };

        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return None;
        }
        let previous = unsafe { SelectObject(dc, bitmap.into()) };
        let drawn = unsafe { DrawIconEx(dc, 0, 0, self.0, size, size, 0, None, DI_MASK) };
        unsafe { SelectObject(dc, previous) };
        let _ = unsafe { DeleteDC(dc) };

        let mask = drawn.is_ok().then(|| {
            let pixels = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), len) };
            pixels.chunks_exact(4).map(|pixel| pixel[0] == 0).collect()
        });
        let _ = unsafe { DeleteObject(bitmap.into()) };
        mask
    }
}

/// The bytes of a `size`×`size` 32-bit bitmap.
fn byte_count(size: i32) -> usize {
    (size as usize) * (size as usize) * 4
}

impl Drop for Icon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// A bitmap this process created for a menu item's `hbmpItem` — [`Drop`]
/// destroys the underlying `HBITMAP`. Unlike an [`Icon`]'s `HICON`, which
/// the shell/GDI subsystem tracks on this process's behalf, Windows does
/// *not* free a custom `hbmpItem` when the item or menu holding it is
/// destroyed — for as long as it's referenced, keeping it alive (and
/// eventually dropping it) is entirely this process's own job.
pub struct Bitmap(HBITMAP);

impl Bitmap {
    pub fn handle(&self) -> HBITMAP {
        self.0
    }

    /// A copy of the pixels of a `size`×`size` 32-bit DIB section (what
    /// [`Icon::to_bitmap`] makes): BGRA, bottom row first. `None` for a
    /// bitmap that is not one.
    fn pixels(&self, size: i32) -> Option<Vec<u8>> {
        let mut info = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                self.0.into(),
                size_of::<BITMAP>() as i32,
                Some((&mut info as *mut BITMAP).cast::<c_void>()),
            )
        };
        let len = size as usize * size as usize * 4;
        if got == 0 || info.bmBits.is_null() || info.bmWidth != size || info.bmHeight != size {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(info.bmBits.cast::<u8>(), len) }.to_vec())
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// An icon with the pixels of `image`, a 32-bit bitmap from the shell.
///
/// The pixels are read top-down and, whether the shell gave them
/// premultiplied (a channel never above alpha is taken as that) or straight,
/// handed to `CreateIconIndirect` straight, as an icon file's are: the same
/// convention every other [`Icon`] here has, so `to_bitmap` treats them alike.
fn icon_from_image(image: HBITMAP) -> Option<Icon> {
    let mut info = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            image.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut info as *mut BITMAP).cast::<c_void>()),
        )
    };
    let (width, height) = (info.bmWidth, info.bmHeight);
    if got == 0 || width <= 0 || height <= 0 {
        return None;
    }

    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let screen = unsafe { GetDC(None) };
    let read = unsafe {
        GetDIBits(
            screen,
            image,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    unsafe { ReleaseDC(None, screen) };
    if read == 0 {
        return None;
    }

    unpremultiply_or_opaque(&mut pixels);
    icon_of_bgra(width, height, &pixels)
}

/// An icon of straight-alpha BGRA bytes, top row first: `width`×`height`×4.
fn icon_of_bgra(width: i32, height: i32, pixels: &[u8]) -> Option<Icon> {
    // The callers give exactly the rows of the size.
    let color =
        unsafe { CreateBitmap(width, height, 1, 32, Some(pixels.as_ptr().cast::<c_void>())) };
    // The mask is ignored by a 32-bit colour bitmap with alpha, but must exist.
    let mask = unsafe { CreateBitmap(width, height, 1, 1, None) };
    let made = unsafe {
        CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        })
    };
    let _ = unsafe { DeleteObject(color.into()) };
    let _ = unsafe { DeleteObject(mask.into()) };
    made.ok().map(Icon)
}

/// BGRA pixels made straight. Premultiplied ones (no channel above alpha) are
/// divided by it; a bitmap with no alpha at all (every byte 0) becomes opaque.
fn unpremultiply_or_opaque(pixels: &mut [u8]) {
    if pixels.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        return;
    }
    let premultiplied = pixels
        .chunks_exact(4)
        .all(|pixel| pixel[..3].iter().all(|&channel| channel <= pixel[3]));
    if !premultiplied {
        return;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha != 0 && alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * 255) / alpha).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests;
