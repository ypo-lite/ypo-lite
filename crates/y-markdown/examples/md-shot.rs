//! Renders `md-view`'s painting offscreen to a PNG, to look at it without a
//! window: `md-shot <file.md> <out.png> [scroll-px] [width] [height] [scale]
//! [gdi|dw|auto] [light|dark] [from:to] [x,y]`, where `from:to` are bytes of
//! the file, shown selected, and `x,y` a point the pointer is at. With a last
//! argument `click`, a picture there is shown enlarged.

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    SelectObject,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use y_core::paint::Gdi;
use y_markdown::render::{AutoSurface, GdiSurface, Place, Surface};
use y_markdown::{Ctx, Theme, View, dw};
use y_text::source::Source;

/// Private bytes and the commit peak, in MB.
fn memory() -> (f64, f64) {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: a valid out pointer and the size of its type.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) }.ok();
    (
        c.PagefileUsage as f64 / 1_048_576.0,
        c.PeakPagefileUsage as f64 / 1_048_576.0,
    )
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// An RGB PNG with stored (uncompressed) deflate blocks.
fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in rgb.chunks(width as usize * 3) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(*block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(file), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!(
            "usage: md-shot <file.md> <out.png> [scroll-px] [width] [height] [scale] [gdi|dw|auto] [light|dark] [from:to] [x,y]"
        );
        return;
    };
    let num = |i: usize, default: f32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let (scroll, w, h, scale) = (
        num(3, 0.0),
        num(4, 928.0) as i32,
        num(5, 470.0) as i32,
        num(6, 1.0),
    );

    let mut source = Source::open(std::path::Path::new(file)).expect("open");
    let mut view = View::new(&mut source);
    let doc = view.doc_mut();
    doc.set_base(std::path::Path::new(file).parent().map(Into::into));
    if args.get(8).is_some_and(|a| a == "dark") {
        doc.set_theme(Theme::dark());
    }
    if let Some((from, to)) = args.get(9).and_then(|a| a.split_once(':'))
        && let (Ok(from), Ok(to)) = (from.parse(), to.parse())
    {
        doc.select(from, to);
    }
    let mut surface: Box<dyn Surface> = match args.get(7).map(String::as_str) {
        Some("dw") => Box::new(dw::Dw::new().expect("DirectWrite")),
        Some("gdi") => Box::new(GdiSurface(Gdi::new())),
        _ => Box::new(AutoSurface::new()),
    };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a memory DC with a DIB section of w × h pixels selected into it.
    let (dc, pixels) = unsafe {
        let dc = CreateCompatibleDC(None);
        let bitmap =
            CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("dib");
        SelectObject(dc, bitmap.into());
        (dc, bits as *const u32)
    };
    let before = memory().0;
    let place = Place::whole(w, h);
    view.set_place(place, scale);
    let ctx = &mut Ctx {
        surface: &mut *surface,
        source: &mut source,
    };
    view.scroll_by(ctx, scroll);
    if let Some((x, y)) = args.get(10).and_then(|a| a.split_once(','))
        && let (Ok(x), Ok(y)) = (x.parse(), y.parse())
    {
        if args.get(11).is_some_and(|a| a == "click") {
            view.paint(ctx, dc, place, scale);
            view.mouse_down(ctx, x, y, false);
            view.mouse_up(ctx);
        } else {
            view.hover(ctx, x, y);
        }
    }
    view.paint(ctx, dc, place, scale);
    view.paint_picture(ctx, dc, place);
    let (after, peak) = memory();
    let name = surface.name();
    surface.idle();
    let (released, _) = memory();
    println!(
        "{name}: private {before:.1} MB before, {after:.1} after painting (peak {peak:.1}), \
         {released:.1} after letting go; d2d1 {}",
        if dw::d2d_mapped() {
            "still mapped"
        } else {
            "not mapped"
        }
    );
    // SAFETY: GDI is done drawing into the section.
    let pixels = unsafe {
        let _ = windows::Win32::Graphics::Gdi::GdiFlush();
        std::slice::from_raw_parts(pixels, (w * h) as usize)
    };
    let rgb: Vec<u8> = pixels
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    std::fs::write(out, png(w as u32, h as u32, &rgb)).expect("write");
}
