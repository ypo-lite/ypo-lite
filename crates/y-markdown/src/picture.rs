//! Local pictures: found next to the text, sized without being decoded, and
//! decoded by Windows (WIC) at the size shown, only while shown.
//!
//! Nothing is fetched: an address with a scheme, a network path or an
//! absolute one is not a picture here, so a preview never reaches out to a
//! server because a document says so.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, AlphaBlend, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameDecode,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Result};

use crate::layout::Pictures;

/// A file bigger than this, or a picture with a side longer than this, is
/// not decoded.
const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 10_000;
/// The most pixels decoded at once, for the enlarged picture or a copy: four
/// bytes each. A larger picture is scaled down to it.
const MAX_PIXELS: f64 = 24_000_000.0;

/// The file `src` names next to the text in `base`, if it is one that may be
/// read: a relative path on this machine, not an address, a network path or
/// an absolute one. A host follows links between files with it.
pub fn local_path(base: &Path, src: &str) -> Option<PathBuf> {
    let src = src.split(['#', '?']).next().unwrap_or("");
    let src = decode_percent(src).replace('/', "\\");
    if src.is_empty() || src.contains(':') || src.starts_with('\\') {
        return None;
    }
    let relative = Path::new(&src);
    relative
        .components()
        .all(|c| {
            matches!(
                c,
                Component::Normal(_) | Component::ParentDir | Component::CurDir
            )
        })
        .then(|| base.join(relative))
}

/// `%20` and its like, as links in Markdown write spaces.
fn decode_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A picture decoded at the size it is shown: premultiplied BGRA rows.
struct Decoded {
    w: i32,
    h: i32,
    pixels: Vec<u8>,
}

/// A picture that is shown, in the bitmap it is drawn from at every band.
struct Shown {
    held: Held,
    /// Drawn since the last [`Store::drop_unused`].
    used: bool,
}

/// The pictures of one document.
#[derive(Default)]
pub(crate) struct Store {
    base: Option<PathBuf>,
    /// The size of each picture asked about; `None` if it cannot be shown.
    sizes: HashMap<String, Option<(u32, u32)>>,
    decoded: HashMap<(String, i32, i32), Option<Shown>>,
}

impl Pictures for Store {
    fn picture_size(&mut self, src: &str) -> Option<(u32, u32)> {
        if let Some(size) = self.sizes.get(src) {
            return *size;
        }
        let size = self.path(src).and_then(|path| {
            let factory = factory().ok()?;
            let frame = frame(&factory, &path).ok()?;
            let (mut w, mut h) = (0, 0);
            // SAFETY: two out values of the right type.
            unsafe { frame.GetSize(&mut w, &mut h) }.ok()?;
            (w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE).then_some((w, h))
        });
        self.sizes.insert(src.to_string(), size);
        size
    }
}

impl Store {
    /// The folder of the text; pictures are relative to it.
    pub fn set_base(&mut self, base: Option<PathBuf>) {
        self.base = base;
        self.sizes.clear();
        self.decoded.clear();
    }

    fn path(&self, src: &str) -> Option<PathBuf> {
        let path = local_path(self.base.as_deref()?, src)?;
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() <= MAX_FILE).then_some(path)
    }

    /// Gives back every decoded picture.
    pub fn release(&mut self) {
        self.decoded = HashMap::new();
    }

    /// Gives back the pictures that were not drawn since the last call.
    pub fn drop_unused(&mut self) {
        self.decoded
            .retain(|_, decoded| decoded.as_ref().is_none_or(|d| d.used));
        for decoded in self.decoded.values_mut().flatten() {
            decoded.used = false;
        }
    }

    /// The picture `src` decoded at (up to) `w` by `h`, in a bitmap the
    /// caller keeps.
    pub fn load(&self, src: &str, (w, h): (i32, i32)) -> Option<Held> {
        // Decoded smaller, and stretched when drawn, if that is too many
        // pixels to hold.
        let (held_w, held_h) = within(w, h);
        let decoded = decode(&self.path(src)?, held_w, held_h).ok()?;
        let mut held = Held::new(HDC::default(), &decoded)?;
        held.asked = (w, h);
        Some(held)
    }

    /// The file of `src` as it is, if it is a PNG.
    pub fn png(&self, src: &str) -> Option<Vec<u8>> {
        let bytes = std::fs::read(self.path(src)?).ok()?;
        bytes.starts_with(b"\x89PNG\r\n\x1a\n").then_some(bytes)
    }

    /// The pixels of `src` at its own size: width, height, rows from the top
    /// in premultiplied BGRA.
    pub fn pixels(&mut self, src: &str) -> Option<(u32, u32, Vec<u8>)> {
        let (w, h) = self.picture_size(src)?;
        let (w, h) = within(w as i32, h as i32);
        let decoded = decode(&self.path(src)?, w, h).ok()?;
        Some((w as u32, h as u32, decoded.pixels))
    }

    /// Blends the picture `src` over `hdc` at (`x`, `y`), `w` by `h`.
    pub fn draw(&mut self, hdc: HDC, src: &str, (x, y, w, h): (i32, i32, i32, i32)) {
        let key = (src.to_string(), w, h);
        if !self.decoded.contains_key(&key) {
            let shown = self
                .path(src)
                .and_then(|path| decode(&path, w, h).ok())
                .and_then(|decoded| Held::new(hdc, &decoded))
                .map(|held| Shown { held, used: false });
            self.decoded.insert(key.clone(), shown);
        }
        if let Some(Some(shown)) = self.decoded.get_mut(&key) {
            shown.used = true;
            shown.held.draw(hdc, x, y);
        }
    }
}

fn factory() -> Result<IWICImagingFactory> {
    y_core::com::ensure_apartment();
    // SAFETY: a system class, in this process.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn frame(factory: &IWICImagingFactory, path: &Path) -> Result<IWICBitmapFrameDecode> {
    let name = HSTRING::from(path);
    // SAFETY: a NUL-terminated name that outlives the call.
    unsafe {
        let decoder = factory.CreateDecoderFromFilename(
            &name,
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        decoder.GetFrame(0)
    }
}

/// The first frame of `path`, scaled to `w` by `h`.
fn decode(path: &Path, w: i32, h: i32) -> Result<Decoded> {
    let factory = factory()?;
    let frame = frame(&factory, path)?;
    let stride = w as u32 * 4;
    let mut pixels = vec![0u8; stride as usize * h as usize];
    // SAFETY: the buffer is `h` rows of `stride` bytes, the size asked of the
    // scaler.
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        converter.CopyPixels(std::ptr::null(), stride, &mut pixels)?;
    }
    Ok(Decoded { w, h, pixels })
}

/// A decoded picture in a bitmap of its own, to be drawn again and again.
pub(crate) struct Held {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    size: (i32, i32),
    /// The size asked for, when the picture was to be smaller than that.
    asked: (i32, i32),
}

impl Held {
    /// `picture` in a bitmap made for a DC like `like`.
    fn new(like: HDC, picture: &Decoded) -> Option<Held> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: picture.w,
                biHeight: -picture.h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: a DIB section of the picture's size, filled with exactly its
        // pixels and selected into a DC of its own, both freed on drop.
        unsafe {
            let dc = CreateCompatibleDC(Some(like));
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(
                    picture.pixels.as_ptr(),
                    bits.cast::<u8>(),
                    picture.pixels.len(),
                );
            }
            let old = SelectObject(dc, bitmap.into());
            let size = (picture.w, picture.h);
            Some(Held {
                dc,
                bitmap,
                old,
                size,
                asked: size,
            })
        }
    }

    /// The size it was asked at.
    pub fn asked(&self) -> (i32, i32) {
        self.asked
    }

    /// Blends the picture over `hdc` with its left top corner at (`x`, `y`).
    pub fn draw(&self, hdc: HDC, x: i32, y: i32) {
        let blending = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let ((w, h), (to_w, to_h)) = (self.size, self.asked);
        // SAFETY: the whole of our bitmap, onto the caller's DC.
        let _ = unsafe { AlphaBlend(hdc, x, y, to_w, to_h, self.dc, 0, 0, w, h, blending) };
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: created in `new`, freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// `w` by `h`, scaled down if it holds more than [`MAX_PIXELS`].
fn within(w: i32, h: i32) -> (i32, i32) {
    let factor = (MAX_PIXELS / (f64::from(w) * f64::from(h))).sqrt().min(1.0);
    let side = |n: i32| ((f64::from(n) * factor) as i32).max(1);
    (side(w), side(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_relative_local_files_are_pictures() {
        let base = Path::new(r"C:\docs");
        assert_eq!(local_path(base, "a.png"), Some(base.join("a.png")));
        assert_eq!(
            local_path(base, "img/my%20shot.png?raw=true"),
            Some(base.join(r"img\my shot.png"))
        );
        assert_eq!(
            local_path(base, "../logo.png"),
            Some(base.join(r"..\logo.png"))
        );
        for src in [
            "https://example.com/a.png",
            "data:image/png;base64,AAAA",
            r"C:\secret.png",
            r"\\server\share\a.png",
            "//server/share/a.png",
            "%5C%5Cserver%5Cshare%5Ca.png",
            "/etc/a.png",
            "",
        ] {
            assert_eq!(local_path(base, src), None, "{src}");
        }
    }
}
