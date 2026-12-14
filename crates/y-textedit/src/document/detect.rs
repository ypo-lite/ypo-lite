//! How a file of code is indented, told from its start: tabs, or spaces and
//! how many. A file that does not say leaves it to the settings.

use super::TextView;

/// What is read of the file.
const LOOKED_AT: usize = 64 * 1024;
/// Fewer indented lines than this say nothing.
const ENOUGH: usize = 3;
/// The widest step of an indent in spaces.
const WIDEST: usize = 8;

/// Spaces or tabs, and the cells of one indent in spaces.
pub(super) type Indent = (bool, Option<usize>);

fn detect(text: &[u8]) -> Option<Indent> {
    let (mut tabs, mut spaces, mut last) = (0, 0, 0);
    let mut steps = [0usize; WIDEST + 1];
    for line in text.split(|&b| b == b'\n') {
        let indent = line.iter().take_while(|&&b| b == b' ').count();
        match line.get(indent) {
            None | Some(b'\r') => continue,
            Some(b'\t') if indent == 0 => tabs += 1,
            // The ` *` lines of a block comment are not indented by one.
            Some(b'*') if indent % 2 == 1 => continue,
            Some(_) => {
                spaces += usize::from(indent >= 2);
                if let Some(step) = indent
                    .checked_sub(last)
                    .filter(|s| (2..=WIDEST).contains(s))
                {
                    steps[step] += 1;
                }
                last = indent;
            }
        }
    }
    if tabs + spaces < ENOUGH {
        return None;
    }
    if tabs >= spaces {
        return Some((false, None));
    }
    // The most frequent step, the smallest of equals.
    let width = (2..=WIDEST)
        .filter(|&w| steps[w] > 0)
        .max_by_key(|&w| (steps[w], WIDEST - w));
    Some((true, width))
}

impl TextView {
    /// What the start of the text says of its indentation: nothing for prose.
    pub(super) fn detect_indent(&mut self) -> Option<Indent> {
        if !self.language().is_code() {
            return None;
        }
        detect(&self.buffer.read(0, LOOKED_AT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_or_spaces_and_their_width() {
        assert_eq!(detect(b"a\n\tb\n\tc\n\t\td\n"), Some((false, None)));
        assert_eq!(
            detect(b"a\n  b\n    c\n  d\ne\n  f\n"),
            Some((true, Some(2)))
        );
        let comment = b"/*\n * x\n * y\n */\nf {\n    a\n    b\n    c\n}\n";
        assert_eq!(detect(comment), Some((true, Some(4))));
        assert_eq!(detect(b"a\n  b\n"), None, "too little to tell");
    }
}
