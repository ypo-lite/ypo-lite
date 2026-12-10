//! Text as the app shows it: wide strings, the message font at a DPI, times
//! and sizes for people. (Windows' virtual list view, `FileList`, was here
//! until the list of our own replaced it, 2026-12-05; the module was `list`.)

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Graphics::Gdi::{CreateFontIndirectW, HFONT, LOGFONTW};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging::{NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS};

use crate::model::civil_from_days;

pub use y_core::window::wide;

/// `value` device-independent pixels at `dpi`.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

/// The system's message font (what dialogs and Explorer's list use) at `dpi`.
/// The caller owns it and deletes it with `DeleteObject`.
pub fn message_font(dpi: u32) -> HFONT {
    // SAFETY: a valid LOGFONTW.
    unsafe { CreateFontIndirectW(&message_logfont(dpi)) }
}

/// The height of the message font at `dpi`, in pixels: the size to ask the
/// painter ([`Gdi`](crate::controls::paint::Gdi)) for text as large as the
/// system's.
pub fn message_font_height(dpi: u32) -> f32 {
    message_logfont(dpi).lfHeight.unsigned_abs().max(1) as f32
}

fn message_logfont(dpi: u32) -> LOGFONTW {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: `metrics` is a valid buffer of the announced size.
    let _ = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut _),
            0,
            dpi,
        )
    };
    metrics.lfMessageFont
}

/// A `FILETIME` (UTC) in local time, as minutes since 1601-01-01.
pub fn local_minutes(filetime: i64) -> Option<i64> {
    let utc = FILETIME {
        dwLowDateTime: filetime as u32,
        dwHighDateTime: (filetime >> 32) as u32,
    };
    let mut local = FILETIME::default();
    // SAFETY: both are valid FILETIMEs.
    unsafe { FileTimeToLocalFileTime(&utc, &mut local) }.ok()?;
    let ticks = ((local.dwHighDateTime as i64) << 32) | local.dwLowDateTime as i64;
    Some(ticks / 600_000_000)
}

/// Appends `2026-11-18 09:40` (local time) for a `FILETIME`.
pub fn push_time(out: &mut Vec<u16>, filetime: i64) {
    let Some(minutes) = local_minutes(filetime) else {
        return;
    };
    let (days, minute_of_day) = (minutes / 1440, minutes % 1440);
    let (year, month, day) = civil_from_days(days - 134_774); // 1601-01-01 → 1970-01-01
    let text = format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minute_of_day / 60,
        minute_of_day % 60
    );
    out.extend(text.encode_utf16());
}

/// Appends `12 KB` the way Explorer rounds (up, to the KB).
pub fn push_size(out: &mut Vec<u16>, bytes: u64) {
    let kb = bytes.div_ceil(1024);
    let digits = kb.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    out.extend(format!("{grouped} KB").encode_utf16());
}

/// `1234567` → `1 234 567` (thin no-break spaces between the groups of three).
pub fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    grouped
}

/// A size for people: `512 B`, `1.5 KB`, `12 MB`, `3.4 GB` (binary units, one
/// decimal below 10).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_three() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1\u{202F}000");
        assert_eq!(group_digits(1_234_567), "1\u{202F}234\u{202F}567");
    }

    #[test]
    fn sizes_use_binary_units_with_one_decimal_below_ten() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(12 * 1024 * 1024), "12 MB");
        assert_eq!(
            format_size(3 * 1024 * 1024 * 1024 + 400 * 1024 * 1024),
            "3.4 GB"
        );
    }
}
