//! Tables. Pure. They are written compact (`|a|b|`): padding cannot stay
//! lined up while the cells are typed in. A table's rows and columns are
//! added, taken out and moved leaving what is in the other cells as it is;
//! only [`align`] pads.

/// What is done to the rows and columns at the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellEdit {
    RowAbove,
    RowBelow,
    RowDelete,
    RowUp,
    RowDown,
    ColumnLeft,
    ColumnRight,
    ColumnDelete,
    ColumnMoveLeft,
    ColumnMoveRight,
}

/// The first title of [`new`]: where it starts, and its length.
pub(super) const FIRST_TITLE: (usize, usize) = (1, 8);

/// A table of `columns` and `rows` (the titles' among them), with no break at
/// its end.
pub(super) fn new(columns: usize, rows: usize, breaks: &str) -> String {
    let columns = columns.max(1);
    let titles: String = (1..=columns).map(|n| format!("Column {n}|")).collect();
    let mut lines = vec![format!("|{titles}"), format!("|{}", "---|".repeat(columns))];
    let empty = "|".repeat(columns + 1);
    lines.extend(std::iter::repeat_n(empty, rows.saturating_sub(1)));
    lines.join(breaks)
}

/// Where the bars that part cells are: not those written `\|` or in code.
fn bars(line: &str) -> Vec<usize> {
    let (mut found, mut escaped, mut code) = (Vec::new(), false, false);
    for (at, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '`' => code = !code,
            '|' if !code => found.push(at),
            _ => {}
        }
    }
    found
}

/// A line of a table: what is before its first bar, and what is between bars.
struct Line {
    lead: String,
    /// Each cell as written, its spaces included.
    cells: Vec<String>,
    /// It starts and ends with a bar.
    open: bool,
    close: bool,
}

impl Line {
    fn read(line: &str) -> Self {
        let lead = &line[..line.len() - line.trim_start().len()];
        let text = &line[lead.len()..];
        let mut cells = Vec::new();
        let mut from = 0;
        for bar in bars(text) {
            cells.push(text[from..bar].to_string());
            from = bar + 1;
        }
        cells.push(text[from..].to_string());
        let open = text.starts_with('|');
        if open {
            cells.remove(0);
        }
        let close =
            cells.last().is_some_and(|c| c.trim().is_empty()) && from == text.trim_end().len();
        if close {
            cells.pop();
        }
        Self {
            lead: lead.to_string(),
            cells,
            open,
            close,
        }
    }

    fn write(&self) -> String {
        let open = if self.open { "|" } else { "" };
        let close = if self.close { "|" } else { "" };
        format!("{}{open}{}{close}", self.lead, self.cells.join("|"))
    }

    /// The offset in [`Line::write`] where cell `at` starts.
    fn start_of(&self, at: usize) -> usize {
        let before: usize = self.cells.iter().take(at).map(|c| c.len() + 1).sum();
        self.lead.len() + usize::from(self.open) + before
    }

    /// The cell that holds the offset `at` of the line, and how far into it.
    fn cell_at(&self, at: usize) -> (usize, usize) {
        let cell = (0..self.cells.len())
            .rev()
            .find(|&c| self.start_of(c) <= at)
            .unwrap_or(0);
        let into = at.saturating_sub(self.start_of(cell));
        (cell, into.min(self.cells.get(cell).map_or(0, String::len)))
    }
}

/// An empty cell as wide as `like`, if `like` is padded; else empty.
fn blank(like: Option<&String>) -> String {
    match like {
        Some(cell) if cell.starts_with(' ') => " ".repeat(cell.chars().count()),
        _ => String::new(),
    }
}

/// The lines of `text` without their breaks.
fn bodies(text: &str) -> Vec<&str> {
    text.split_inclusive('\n')
        .map(|line| line.trim_end_matches(['\n', '\r']))
        .collect()
}

/// Whether `text` is a table: its second line rules it.
pub(super) fn is_table(text: &str) -> bool {
    bodies(text).get(1).is_some_and(|line| {
        let cells = Line::read(line).cells;
        !cells.is_empty() && cells.iter().all(|cell| side(cell.trim()).is_some())
    })
}

/// The table `text` with `edit` done at the offset `caret`, and where the
/// caret then is. `None` if it is not a table, or there is nothing to do:
/// the titles and their rule are not moved or taken out, nor the last column.
pub(super) fn edit(
    text: &str,
    caret: usize,
    edit: CellEdit,
    breaks: &str,
) -> Option<(String, usize)> {
    use CellEdit::*;
    if !is_table(text) {
        return None;
    }
    let mut lines: Vec<Line> = bodies(text).into_iter().map(Line::read).collect();
    // The caret's row, its cell, and how far into it.
    let (mut row, mut start) = (0, 0);
    for (n, line) in text.split_inclusive('\n').enumerate() {
        if caret >= start {
            row = n;
        }
        start += line.len();
    }
    let before: usize = text.split_inclusive('\n').take(row).map(str::len).sum();
    let (mut cell, mut into) = lines[row].cell_at(caret - before);
    let columns = lines.iter().map(|l| l.cells.len()).max()?;
    match edit {
        RowAbove | RowBelow => {
            let at = match edit {
                RowAbove => row,
                _ => row + 1,
            };
            // Never between the titles and their rule.
            row = at.max(2);
            let cells: Vec<String> = (0..columns).map(|c| blank(lines[0].cells.get(c))).collect();
            let lead = lines[0].lead.clone();
            lines.insert(
                row,
                Line {
                    lead,
                    cells,
                    open: true,
                    close: true,
                },
            );
            into = usize::from(lines[row].cells.get(cell).is_some_and(|c| !c.is_empty()));
        }
        RowDelete if row >= 2 => {
            lines.remove(row);
            row = row.min(lines.len() - 1);
            if row == 1 {
                row = 0;
            }
            into = usize::MAX;
        }
        RowUp if row >= 3 => {
            lines.swap(row, row - 1);
            row -= 1;
        }
        RowDown if row >= 2 && row + 1 < lines.len() => {
            lines.swap(row, row + 1);
            row += 1;
        }
        RowDelete | RowUp | RowDown => return None,
        ColumnLeft | ColumnRight | ColumnDelete | ColumnMoveLeft | ColumnMoveRight => {
            let other = match edit {
                ColumnDelete if columns == 1 => return None,
                ColumnMoveLeft => Some(cell.checked_sub(1)?),
                ColumnMoveRight => Some(cell + 1).filter(|&c| c < columns).map(Some)?,
                _ => None,
            };
            let at = if edit == ColumnRight { cell + 1 } else { cell };
            for (n, line) in lines.iter_mut().enumerate() {
                // A short row gets the cells it lacks.
                while line.cells.len() < columns {
                    line.cells.push(blank(line.cells.last()));
                }
                (line.open, line.close) = (true, true);
                match (edit, other) {
                    (ColumnDelete, _) => {
                        line.cells.remove(cell);
                    }
                    (_, Some(other)) => line.cells.swap(cell, other),
                    _ => {
                        let like = line.cells.get(cell);
                        let new = match n {
                            1 if like.is_some_and(|c| c.starts_with(' ')) => " --- ".to_string(),
                            1 => "---".to_string(),
                            _ => blank(like),
                        };
                        line.cells.insert(at, new);
                    }
                }
            }
            match (edit, other) {
                (ColumnDelete, _) => {
                    cell = cell.min(columns - 2);
                    into = usize::MAX;
                }
                (_, Some(other)) => cell = other,
                _ => {
                    cell = at;
                    into = usize::from(lines[row].cells.get(cell).is_some_and(|c| !c.is_empty()));
                }
            }
        }
    }
    let written: Vec<String> = lines.iter().map(Line::write).collect();
    let line = &lines[row];
    let cell = cell.min(line.cells.len().saturating_sub(1));
    let words = line.cells.get(cell).map_or("", String::as_str);
    // Past the words: after their last letter.
    let into = if into > words.len() {
        words.trim_end().len()
    } else {
        into
    };
    let offset: usize = written
        .iter()
        .take(row)
        .map(|l| l.len() + breaks.len())
        .sum();
    let place = offset + line.start_of(cell) + into;
    let mut new = written.join(breaks);
    if text.ends_with('\n') {
        new.push_str(breaks);
    }
    Some((new, place))
}

/// A cell: its words, and where they start in the line.
struct Cell<'a> {
    words: &'a str,
    at: usize,
}

/// The cells of a line, without the outer bars.
fn cells(line: &str) -> Vec<Cell<'_>> {
    let mut edges = vec![0];
    for bar in bars(line) {
        edges.push(bar);
        edges.push(bar + 1);
    }
    edges.push(line.len());
    let mut cells: Vec<Cell<'_>> = edges
        .chunks(2)
        .map(|pair| {
            let text = &line[pair[0]..pair[1]];
            let words = text.trim();
            let at = match words.is_empty() {
                true => pair[0] + text.len().min(1),
                false => pair[0] + text.len() - text.trim_start().len(),
            };
            Cell { words, at }
        })
        .collect();
    let trimmed = line.trim();
    if trimmed.starts_with('|') && !cells.is_empty() {
        cells.remove(0);
    }
    if trimmed.ends_with('|') && !trimmed.ends_with("\\|") {
        cells.pop();
    }
    cells
}

/// How a column is aligned, from its cell of the second line.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Plain,
    Left,
    Center,
    Right,
}

fn side(cell: &str) -> Option<Side> {
    let dashes = cell.trim_start_matches(':').trim_end_matches(':');
    if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => Side::Center,
        (true, false) => Side::Left,
        (false, true) => Side::Right,
        (false, false) => Side::Plain,
    })
}

fn rule(side: Side, width: usize) -> String {
    match side {
        Side::Plain => "-".repeat(width),
        Side::Left => format!(":{}", "-".repeat(width - 1)),
        Side::Center => format!(":{}:", "-".repeat(width - 2)),
        Side::Right => format!("{}:", "-".repeat(width - 1)),
    }
}

/// The table `text` with its bars lined up, and where the offset `caret` of
/// `text` is in it. `None` if the second line is not a table's.
pub(super) fn align(text: &str, caret: usize) -> Option<(String, usize)> {
    let lines: Vec<(&str, &str)> = text
        .split_inclusive('\n')
        .map(|line| {
            let body = line.trim_end_matches(['\n', '\r']);
            (body, &line[body.len()..])
        })
        .collect();
    let rows: Vec<Vec<Cell<'_>>> = lines.iter().map(|(body, _)| cells(body)).collect();
    let sides: Vec<Side> = rows
        .get(1)?
        .iter()
        .map(|cell| side(cell.words))
        .collect::<Option<_>>()?;
    let columns = rows.iter().map(Vec::len).max()?;
    if sides.is_empty() {
        return None;
    }
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .enumerate()
                .filter(|&(row, _)| row != 1)
                .filter_map(|(_, cells)| cells.get(column))
                .map(|cell| cell.words.chars().count())
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    let first = lines[0].0;
    let lead = &first[..first.len() - first.trim_start().len()];
    let (mut out, mut offset, mut place) = (String::new(), 0, 0);
    for (row, ((body, end), cells)) in lines.iter().zip(&rows).enumerate() {
        // The caret's line: in which cell, and how far into its words.
        let here = caret >= offset && caret < offset + body.len() + end.len().max(1);
        let cursor = here.then(|| {
            let at = caret - offset;
            let cell = cells.iter().rposition(|c| c.at <= at).unwrap_or(0);
            let into = cells
                .get(cell)
                .map_or(0, |c| at.saturating_sub(c.at).min(c.words.len()));
            (cell, into)
        });
        offset += body.len() + end.len();
        out.push_str(lead);
        out.push('|');
        for (column, &width) in widths.iter().enumerate() {
            let words = cells.get(column).map_or("", |c| c.words);
            let side = sides.get(column).copied().unwrap_or(Side::Plain);
            let spare = width.saturating_sub(words.chars().count());
            let (left, right) = match side {
                Side::Right => (spare, 0),
                Side::Center => (spare / 2, spare - spare / 2),
                Side::Plain | Side::Left => (0, spare),
            };
            out.push(' ');
            if row == 1 {
                out.push_str(&rule(side, width));
            } else {
                out.push_str(&" ".repeat(left));
                if let Some((cell, into)) = cursor
                    && cell == column
                {
                    place = out.len() + into;
                }
                out.push_str(words);
                out.push_str(&" ".repeat(right));
            }
            out.push_str(" |");
        }
        if row == 1 && cursor.is_some() {
            place = out.len();
        }
        out.push_str(end);
    }
    Some((out, place))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "|a|b|\n|---|:-:|\n|1|2|\n|3|4|";

    /// `TABLE` edited with the caret before `at`, the new caret shown as `^`.
    fn done(at: &str, what: CellEdit) -> Option<String> {
        let caret = TABLE.find(at).unwrap();
        edit(TABLE, caret, what, "\n").map(|(mut new, place)| {
            new.insert(place, '^');
            new
        })
    }

    #[test]
    fn a_new_table_is_compact_and_of_the_size_asked_for() {
        assert_eq!(new(2, 2, "\n"), "|Column 1|Column 2|\n|---|---|\n|||");
        assert_eq!(new(1, 1, "\n"), "|Column 1|\n|---|");
    }

    #[test]
    fn rows_are_added_taken_out_and_moved_under_the_titles() {
        use CellEdit::*;
        assert_eq!(
            done("2", RowBelow).unwrap(),
            "|a|b|\n|---|:-:|\n|1|2|\n||^|\n|3|4|"
        );
        assert_eq!(
            done("a", RowAbove).unwrap(),
            "|a|b|\n|---|:-:|\n|^||\n|1|2|\n|3|4|"
        );
        assert_eq!(done("1", RowDelete).unwrap(), "|a|b|\n|---|:-:|\n|3^|4|");
        assert_eq!(done("4", RowUp).unwrap(), "|a|b|\n|---|:-:|\n|3|^4|\n|1|2|");
        assert_eq!(done("a", RowDelete), None);
        assert_eq!(done("1", RowUp), None, "not above the rule");
        assert_eq!(done("3", RowDown), None);
    }

    #[test]
    fn columns_are_added_taken_out_and_moved() {
        use CellEdit::*;
        assert_eq!(
            done("a", ColumnRight).unwrap(),
            "|a|^|b|\n|---|---|:-:|\n|1||2|\n|3||4|"
        );
        assert_eq!(done("2", ColumnDelete).unwrap(), "|a|\n|---|\n|1^|\n|3|");
        assert_eq!(
            done("2", ColumnMoveLeft).unwrap(),
            "|b|a|\n|:-:|---|\n|^2|1|\n|4|3|"
        );
        assert_eq!(done("a", ColumnMoveLeft), None);
        assert_eq!(done("b", ColumnMoveRight), None);
    }

    #[test]
    fn padding_and_short_rows_are_respected() {
        let padded = "| name | size |\n| ---- | ---- |\n| x |\n";
        let (new, _) = edit(padded, 2, CellEdit::ColumnRight, "\n").unwrap();
        assert_eq!(
            new,
            "| name |      | size |\n| ---- | --- | ---- |\n| x |   |   |\n"
        );
    }

    #[test]
    fn prose_with_a_bar_is_no_table() {
        assert!(!is_table("a | b\nc | d"));
        assert!(is_table(TABLE));
        assert_eq!(edit("a | b", 0, CellEdit::RowBelow, "\n"), None);
    }
}
