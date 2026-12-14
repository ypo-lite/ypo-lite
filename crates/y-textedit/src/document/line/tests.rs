use super::*;

const CELLS: Cells = Cells {
    tab: 4,
    shown: Shown {
        whitespace: false,
        eol: false,
        control: false,
    },
};

fn text(content: &str) -> (Buffer, Line) {
    let mut buffer = Buffer::empty();
    buffer.insert(0, content.as_bytes());
    let line = Line {
        start: 0,
        end: content.len() as u64,
    };
    (buffer, line)
}

/// The rows of `content`, as text.
fn wrapped(content: &str, width: usize, indent: bool) -> Vec<String> {
    let (mut buffer, line) = text(content);
    let rows = Cache::default().rows(&mut buffer, line, CELLS, Wrap { width, indent });
    let ends = rows.starts.iter().skip(1).map(|s| s.0 as usize);
    rows.starts
        .iter()
        .zip(ends.chain([content.len()]))
        .map(|(start, end)| content[start.0 as usize..end].to_string())
        .collect()
}

#[test]
fn a_line_breaks_between_words() {
    assert_eq!(
        wrapped("the quick brown foxes", 16, false),
        ["the quick brown ", "foxes"]
    );
    // The space after a word that ends at the edge hangs past it.
    assert_eq!(
        wrapped("the quick brown foxes", 15, false),
        ["the quick brown ", "foxes"]
    );
    assert_eq!(
        wrapped("the quick brown foxes", 14, false),
        ["the quick ", "brown foxes"]
    );
}

#[test]
fn what_has_no_blank_breaks_at_the_edge() {
    assert_eq!(wrapped("abcdefghij", 4, false), ["abcd", "efgh", "ij"]);
    assert_eq!(wrapped("ab cdefghij", 4, false), ["ab ", "cdef", "ghij"]);
    assert_eq!(wrapped("a😀😀b", 3, false), ["a😀", "😀b"]);
    assert_eq!(wrapped("", 4, false), [""]);
    assert_eq!(wrapped("a      b", 3, false), ["a  ", "   ", " b"]);
}

#[test]
fn the_rows_after_the_first_may_start_under_the_indent() {
    assert_eq!(
        wrapped("    one two three", 12, true),
        ["    one two ", "three"]
    );
    // Eight cells are left after the indent of four.
    assert_eq!(
        wrapped("    aaaa bbbb cccc", 12, true),
        ["    aaaa ", "bbbb ", "cccc"]
    );
    assert_eq!(
        wrapped("    aaaa bbbb cccc", 12, false),
        ["    aaaa ", "bbbb cccc"]
    );
    let (mut buffer, line) = text("\t\t\t\tdeep");
    let rows = Cache::default().rows(
        &mut buffer,
        line,
        CELLS,
        Wrap {
            width: 10,
            indent: true,
        },
    );
    assert_eq!(rows.indent, 5, "half the row at most");
}

#[test]
fn columns_and_bytes_are_found_in_a_long_line() {
    // Past the chunk and the checkpoints, with characters of two bytes.
    let content = "é\t".repeat(40_000);
    let (mut buffer, line) = text(&content);
    let mut cache = Cache::default();
    let at = 30_000 * 3;
    assert_eq!(cache.column(&mut buffer, line, CELLS, at), 30_000 * 5);
    assert_eq!(cache.byte_near(&mut buffer, line, CELLS, 30_000 * 5), at);
    assert_eq!(
        cache.step_over(&mut buffer, line, CELLS, 30_000 * 5 + 2),
        (at + 2, 30_000 * 5 + 1)
    );
    assert_eq!(cache.column(&mut buffer, line, CELLS, line.end), 200_000);
    let rows = cache.rows(
        &mut buffer,
        line,
        CELLS,
        Wrap {
            width: 80,
            indent: false,
        },
    );
    assert_eq!(rows.starts.len(), 2500);
    // An edit is measured again.
    buffer.insert(0, b"xx");
    let longer = Line {
        start: 0,
        end: line.end + 2,
    };
    assert_eq!(
        cache.column(&mut buffer, longer, CELLS, at + 2),
        30_000 * 5 + 2
    );
}

#[test]
fn a_column_is_found_near_a_click() {
    let (mut buffer, line) = text("\tx");
    let mut cache = Cache::default();
    // In the first half of a tab: before it; in the second: after it.
    assert_eq!(cache.byte_near(&mut buffer, line, CELLS, 1), 0);
    assert_eq!(cache.byte_near(&mut buffer, line, CELLS, 3), 1);
    assert_eq!(cache.byte_near(&mut buffer, line, CELLS, 99), 2);
    assert_eq!(cache.column(&mut buffer, line, CELLS, 1), 4);
}
