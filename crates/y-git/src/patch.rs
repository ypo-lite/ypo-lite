//! A smaller patch made of one git wrote: the chosen lines of it, for
//! `git apply`. The lines are counted as [`crate::diff::parse`] counts them,
//! and their bytes are passed as they are: whatever the encoding and the line
//! endings. No window, no disk.

/// One hunk being rebuilt.
struct Hunk {
    old: u64,
    new: u64,
    old_count: u64,
    new_count: u64,
    body: Vec<u8>,
    changed: bool,
}

/// The patch of the lines `chosen` of `raw`, to be applied forward, or with
/// `reverse` (`git apply --reverse`). `None` if nothing is chosen, or for a
/// file that is new, deleted, renamed or binary: only the whole of it can be
/// taken.
pub fn build(raw: &[u8], chosen: impl Fn(usize) -> bool, reverse: bool) -> Option<Vec<u8>> {
    let mut patch = Vec::new();
    let mut hunk: Option<Hunk> = None;
    let mut hunks = 0;
    // The line's place, as `parse` counts.
    let mut at = 0;
    // Whether the line before was put in: its "no newline" note goes with it.
    let mut kept = false;
    let flush = |hunk: Option<Hunk>, patch: &mut Vec<u8>, hunks: &mut usize| {
        if let Some(h) = hunk.filter(|h| h.changed) {
            let head = format!(
                "@@ -{},{} +{},{} @@\n",
                h.old, h.old_count, h.new, h.new_count
            );
            patch.extend_from_slice(head.as_bytes());
            patch.extend_from_slice(&h.body);
            *hunks += 1;
        }
    };
    for line in raw.split_inclusive(|&b| b == b'\n') {
        let sign = line.first().copied().unwrap_or(b'\n');
        if sign == b'@' {
            let (old, new) = starts(line)?;
            flush(hunk.take(), &mut patch, &mut hunks);
            // Applied backwards, the file holds the new side.
            let start = if reverse { new } else { old };
            hunk = Some(Hunk {
                old: start,
                new: start,
                old_count: 0,
                new_count: 0,
                body: Vec::new(),
                changed: false,
            });
            at += 1;
            continue;
        }
        let Some(h) = &mut hunk else {
            let whole: [&[u8]; 4] = [b"new file", b"deleted file", b"rename ", b"Binary "];
            if whole.iter().any(|word| line.starts_with(word)) {
                return None;
            }
            patch.extend_from_slice(line);
            continue;
        };
        if sign == b'\\' {
            if kept {
                h.body.extend_from_slice(line);
            }
            continue;
        }
        if !matches!(sign, b' ' | b'-' | b'+') {
            continue;
        }
        let picked = chosen(at);
        at += 1;
        // A line not chosen stays as it is in the file the patch is applied
        // to: context if that file has it, else nothing.
        let present = if reverse { b'+' } else { b'-' };
        let as_is = match sign {
            b' ' => Some(b' '),
            _ if picked => Some(sign),
            _ if sign == present => Some(b' '),
            _ => None,
        };
        kept = as_is.is_some();
        let Some(as_is) = as_is else {
            continue;
        };
        h.changed |= as_is != b' ';
        h.old_count += u64::from(as_is != b'+');
        h.new_count += u64::from(as_is != b'-');
        h.body.push(as_is);
        h.body.extend_from_slice(&line[1..]);
    }
    flush(hunk, &mut patch, &mut hunks);
    (hunks > 0).then_some(patch)
}

fn starts(line: &[u8]) -> Option<(u64, u64)> {
    let text = String::from_utf8_lossy(line.strip_prefix(b"@@ -")?);
    let (old, rest) = text.split_once(" +")?;
    let number = |range: &str| {
        let end = range.find([',', ' ']).unwrap_or(range.len());
        range[..end].parse().ok()
    };
    Some((number(old)?, number(rest)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &[u8] = b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";

    fn body(patch: Option<Vec<u8>>) -> String {
        let text = String::from_utf8(patch.expect("a patch")).unwrap();
        text.split_once("+++ b/x\n").unwrap().1.to_string()
    }

    #[test]
    fn what_is_not_chosen_stays_as_the_file_has_it() {
        // Lines: the hunk 0, a 1, -b 2, +B 3, c 4.
        let added = |at| at == 3;
        assert_eq!(
            body(build(RAW, added, false)),
            "@@ -1,3 +1,4 @@\n a\n b\n+B\n c\n"
        );
        assert_eq!(
            body(build(RAW, added, true)),
            "@@ -1,2 +1,3 @@\n a\n+B\n c\n"
        );
        assert_eq!(build(RAW, |_| false, false), None);
        assert_eq!(
            build(
                b"new file mode 100644\n@@ -0,0 +1 @@\n+a\n",
                |_| true,
                false
            ),
            None
        );
    }
}
