//! Decoding with Windows' codecs. A JPEG is shrunk by the scaler as it is
//! read, so the full picture is never held (spike S2); other formats are
//! converted first, so that transparent edges are scaled premultiplied.

use std::path::Path;

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatTiff,
    GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt16WithDefault};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use crate::orientation::Orientation;
use crate::view::{self, Rect};

use super::{Depth, Setting, pack};

/// The largest room that is taken for a thumbnail's.
const THUMBNAIL: u32 = 320;

/// The pixels of a decoded file.
pub(super) struct Decoded {
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
    pub natural: (u32, u32),
    pub rect: Rect,
}

pub(super) fn factory() -> Result<IWICImagingFactory> {
    y_core::com::ensure_apartment();
    // SAFETY: a system class, in this process.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// The first frame of `file`, upright and turned as `setting` says: whole and
/// fitted in its room, or the part it names.
pub(super) fn decode(
    factory: &IWICImagingFactory,
    file: &Path,
    setting: Setting,
) -> Result<Decoded> {
    let Setting {
        room,
        backdrop,
        depth,
        turn,
        part,
    } = setting;
    let name = HSTRING::from(file);
    // SAFETY: a NUL-terminated name that outlives the call.
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(
            &name,
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?
    };
    // SAFETY: a decoder just made, and its frame.
    let (container, frame) = unsafe { (decoder.GetContainerFormat()?, decoder.GetFrame(0)?) };
    let is_jpeg = container == GUID_ContainerFormatJpeg;
    // The other codecs that store an orientation turn the picture themselves.
    let stated = match () {
        () if is_jpeg => orientation(&frame, w!("/app1/ifd/{ushort=274}")),
        () if container == GUID_ContainerFormatTiff => orientation(&frame, w!("/ifd/{ushort=274}")),
        () => Orientation::default(),
    };
    let total = stated.then(turn);
    let mut stored = (0, 0);
    // SAFETY: two out values.
    unsafe { frame.GetSize(&mut stored.0, &mut stored.1)? };
    let natural = total.turned(stored);
    let mut source: IWICBitmapSource = frame.cast()?;
    let (rect, size) = match part {
        None => (Rect::whole(natural), view::fitted(natural, room)),
        Some(part) => {
            // The file may have been written since the part was chosen.
            let x = part.rect.x.min(natural.0.saturating_sub(1));
            let y = part.rect.y.min(natural.1.saturating_sub(1));
            let rect = Rect {
                x,
                y,
                w: part.rect.w.clamp(1, natural.0 - x),
                h: part.rect.h.clamp(1, natural.1 - y),
            };
            source = clipped(factory, &source, total.inverse().rect(rect, natural))?;
            (rect, part.out)
        }
    };
    let scaled_to = total.turned(size);
    if part.is_none()
        && room.0.max(room.1) <= THUMBNAIL
        && let Some(preview) = preview(&frame, stored, scaled_to)
    {
        source = preview;
    }
    let mut pixels = scaled(factory, &source, scaled_to, is_jpeg)?;
    backdrop.put_under(&mut pixels, scaled_to.0);
    let mut pixels = total.apply(pixels, scaled_to);
    if depth == Depth::Bits24 {
        pack::pack_bgr(&mut pixels, size);
    }
    Ok(Decoded {
        pixels,
        size,
        natural,
        rect,
    })
}

/// The preview stored in the file, if it is as large as `needed` and of the
/// picture's shape (some are padded with black bars).
fn preview(
    frame: &IWICBitmapFrameDecode,
    stored: (u32, u32),
    needed: (u32, u32),
) -> Option<IWICBitmapSource> {
    // SAFETY: a frame just read, and two out values.
    let (preview, w, h) = unsafe {
        let preview = frame.GetThumbnail().ok()?;
        let (mut w, mut h) = (0, 0);
        preview.GetSize(&mut w, &mut h).ok()?;
        (preview, w, h)
    };
    let shape = |w: u32, h: u32| f64::from(w) / f64::from(h.max(1));
    let alike = (shape(w, h) / shape(stored.0, stored.1) - 1.0).abs() < 0.02;
    (alike && w >= needed.0 && h >= needed.1).then_some(preview)
}

/// `rect` of `source`.
fn clipped(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    rect: Rect,
) -> Result<IWICBitmapSource> {
    let area = WICRect {
        X: rect.x as i32,
        Y: rect.y as i32,
        Width: rect.w as i32,
        Height: rect.h as i32,
    };
    // SAFETY: a source just made; the rectangle is read during the call.
    unsafe {
        let clipper = factory.CreateBitmapClipper()?;
        clipper.Initialize(source, &area)?;
        clipper.cast()
    }
}

/// The orientation the file states at `query`; upright if it states none.
fn orientation(frame: &IWICBitmapFrameDecode, query: PCWSTR) -> Orientation {
    let mut value = PROPVARIANT::default();
    // SAFETY: a frame just read, a NUL-terminated query and an out value.
    let read = unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|reader| reader.GetMetadataByName(query, &mut value))
    };
    match read {
        // SAFETY: the value just read.
        Ok(()) => Orientation::from_exif(unsafe { PropVariantToUInt16WithDefault(&value, 1) }),
        Err(_) => Orientation::default(),
    }
}

/// `source` at `size`, as premultiplied BGRA rows.
fn scaled(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    (w, h): (u32, u32),
    scale_first: bool,
) -> Result<Vec<u8>> {
    let stride = w * 4;
    let mut pixels = vec![0; stride as usize * h as usize];
    // SAFETY: each step reads the one before; the buffer is `h` rows of
    // `stride` bytes, the size asked of the scaler.
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        let converter = factory.CreateFormatConverter()?;
        let scale =
            |from: &IWICBitmapSource| scaler.Initialize(from, w, h, WICBitmapInterpolationModeFant);
        let convert = |from: &IWICBitmapSource| {
            converter.Initialize(
                from,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
        };
        let last: IWICBitmapSource = if scale_first {
            scale(source)?;
            convert(&scaler.cast()?)?;
            converter.cast()?
        } else {
            convert(source)?;
            scale(&converter.cast()?)?;
            scaler.cast()?
        };
        last.CopyPixels(std::ptr::null(), stride, &mut pixels)?;
    }
    Ok(pixels)
}

#[cfg(test)]
mod tests;
