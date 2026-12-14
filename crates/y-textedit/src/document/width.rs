//! How many cells of the monospaced grid a character takes: most take one,
//! emoji and East Asian wide characters two, the joiners and marks that
//! attach to the character before none. The caret, the clicks, the selection
//! and the painting all count in cells, so they agree.

/// How many bytes are looked at to find the end of a cluster: a family of
/// emoji is 25, the longest flag or keycap sequences less.
pub const CLUSTER_WINDOW: usize = 64;

/// Ranges of characters drawn two cells wide (emoji, CJK, full width forms).
const WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F),
    (0x231A, 0x231B),
    (0x23E9, 0x23EC),
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2648, 0x2653),
    (0x267F, 0x267F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x2E80, 0xA4CF),
    (0xAC00, 0xD7A3),
    (0xF900, 0xFAFF),
    (0xFE30, 0xFE6F),
    (0xFF00, 0xFF60),
    (0xFFE0, 0xFFE6),
    (0x1F004, 0x1F004),
    (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F200, 0x1F64F),
    (0x1F680, 0x1F6FF),
    (0x1F7E0, 0x1F7EB),
    (0x1F90C, 0x1F9FF),
    (0x1FA70, 0x1FAFF),
    (0x20000, 0x3FFFD),
];

/// The cells `c` takes (not a tab: the view shows it as spaces already).
pub fn cell_width(c: char) -> usize {
    let n = c as u32;
    match n {
        0..=0x2FF => 1,
        // Combining marks, the joiner, the variation selectors, the
        // skin-tone modifiers: part of the character before.
        0x300..=0x36F
        | 0x483..=0x489
        | 0x591..=0x5BD
        | 0x5BF
        | 0x5C1..=0x5C2
        | 0x5C4..=0x5C5
        | 0x5C7
        | 0x610..=0x61A
        | 0x64B..=0x65F
        | 0x670
        | 0x6D6..=0x6DC
        | 0x6DF..=0x6E4
        | 0x6E7..=0x6E8
        | 0x6EA..=0x6ED
        | 0xE31
        | 0xE34..=0xE3A
        | 0xE47..=0xE4E
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF
        | 0xFE20..=0xFE2F
        | 0x200B..=0x200D
        | 0xFE00..=0xFE0F
        | 0x1F3FB..=0x1F3FF
        | 0xE0020..=0xE007F => 0,
        _ if WIDE.iter().any(|&(from, to)| (from..=to).contains(&n)) => 2,
        _ => 1,
    }
}

fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// The first cluster of `text` (not empty): how many bytes it is, and how
/// many cells. A cluster is a character with what attaches to it: marks, a
/// variation selector, a skin tone, the characters a joiner links (a family
/// of emoji), or the two letters of a flag. It is drawn and stepped over as
/// one. Text-style symbols that a variation selector makes emoji, flags and
/// joined sequences take two cells.
pub fn cluster(text: &str) -> (usize, usize) {
    let mut chars = text.char_indices().peekable();
    let Some((_, first)) = chars.next() else {
        return (0, 0);
    };
    let mut end = first.len_utf8();
    if is_regional(first)
        && let Some(&(i, c)) = chars.peek()
        && is_regional(c)
    {
        return (i + c.len_utf8(), 2);
    }
    let (mut wide, mut after_joiner) = (false, false);
    while let Some(&(i, c)) = chars.peek() {
        if cell_width(c) != 0 && !after_joiner {
            break;
        }
        wide |= c == '\u{FE0F}' || c == '\u{200D}';
        after_joiner = c == '\u{200D}';
        end = i + c.len_utf8();
        chars.next();
    }
    (
        end,
        if wide {
            cell_width(first).max(2)
        } else {
            cell_width(first)
        },
    )
}

/// The first cluster of `bytes`, which may be cut in the middle of a
/// character or hold stray bytes (one byte, one cell).
pub fn cluster_of_bytes(bytes: &[u8]) -> (usize, usize) {
    let bytes = &bytes[..bytes.len().min(CLUSTER_WINDOW)];
    let valid = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or(""),
    };
    if valid.is_empty() {
        (1, 1)
    } else {
        cluster(valid)
    }
}

/// The clusters of `text`: where each starts and ends, and its cells.
pub fn clusters(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= text.len() {
            return None;
        }
        let (len, cells) = cluster(&text[at..]);
        let start = at;
        at += len.max(1);
        Some((start, at, cells))
    })
}

/// Whether a cluster is drawn alone in its cells. Emoji and wide characters
/// are; so is whatever is not plain Latin, since a fallback font gives it a
/// width of its own, and a script the system reorders or reshapes (Arabic
/// joins its letters, Hebrew runs right to left) would move what follows. The
/// caret and the clicks count on the grid, so the text must stay on it.
pub fn is_own_cell(cluster: &str, cells: usize) -> bool {
    cells == 2 || cluster.chars().next().is_some_and(|c| c as u32 >= 0x370)
}

/// The cells `text` takes.
pub fn cells(text: &str) -> usize {
    clusters(text).map(|(_, _, cells)| cells).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_one_cell_emoji_two_and_joiners_none() {
        assert_eq!(cell_width('a'), 1);
        assert_eq!(cell_width('é'), 1);
        assert_eq!(cell_width('€'), 1);
        assert_eq!(cell_width('😀'), 2);
        assert_eq!(cell_width('✅'), 2);
        assert_eq!(cell_width('中'), 2);
        assert_eq!(cell_width('\u{200D}'), 0);
        assert_eq!(cell_width('\u{FE0F}'), 0);
        assert_eq!(cells("a😀b"), 4);
    }

    #[test]
    fn what_attaches_to_a_character_is_one_cluster() {
        // A heart in text style, made emoji by the selector: two cells.
        assert_eq!(cluster("❤\u{FE0F}x"), (6, 2));
        // A flag: two regional letters, two cells.
        assert_eq!(cluster("🇫🇷x"), (8, 2));
        // A family: three people joined, one cluster.
        let family = "👨\u{200D}👩\u{200D}👧";
        assert_eq!(cluster(family), (family.len(), 2));
        // A letter and its accent.
        assert_eq!(cluster("e\u{301}x"), (3, 1));
        // A thumb with a skin tone.
        assert_eq!(cluster("👍🏽x"), (8, 2));
        assert_eq!(cells("a❤\u{FE0F}b"), 4);
        assert_eq!(cluster_of_bytes(b"\xFFa"), (1, 1));
    }

    #[test]
    fn symbols_and_other_scripts_are_drawn_alone_but_latin_in_runs() {
        assert!(!is_own_cell("é", 1));
        assert!(is_own_cell("⚠", 1));
        assert!(is_own_cell("Ж", 1));
        assert!(is_own_cell("日", 2));
    }
}
