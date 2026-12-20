//! The words of the status bar.

/// `6000 × 4000 · 8.2 MB · 3 / 120` after the name, the place in the folder
/// once it is listed. The zoom is on the bar's button.
pub fn line(name: &str, natural: (u32, u32), bytes: u64, place: Option<(usize, usize)>) -> String {
    let mut line = format!(
        "{name}  \u{b7}  {} \u{d7} {}  \u{b7}  {}",
        natural.0,
        natural.1,
        size(bytes)
    );
    if let Some((at, of)) = place {
        line.push_str(&format!("  \u{b7}  {at} / {of}"));
    }
    line
}

fn size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes_f = bytes as f64;
    if bytes_f >= KB * KB {
        format!("{:.1} MB", bytes_f / (KB * KB))
    } else if bytes_f >= KB {
        format!("{:.0} KB", bytes_f / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_gives_pixels_and_size() {
        let line = line("a.jpg", (6000, 4000), 8_598_323, Some((3, 120)));
        assert_eq!(
            line,
            "a.jpg  \u{b7}  6000 \u{d7} 4000  \u{b7}  8.2 MB  \u{b7}  3 / 120"
        );
        assert_eq!(size(900), "900 B");
        assert_eq!(size(2048), "2 KB");
    }
}
