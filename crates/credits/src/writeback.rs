//! Writing text edited on placed pages back into the credits table (C22c).
//!
//! A text layer comes from one block of the sheet; each of its lines is a cell of the block's
//! rows. A changed line is written back only when its old text is the whole (plain) text of
//! exactly one cell of those rows; anything else stays an edit on the timeline only.

use std::ops::Range;

use crate::markup::plain;

/// Most lines of one layer compared.
const MAX_LINES: usize = 1_000;
/// Longest cell written back (the reader's own limit).
const MAX_CELL_CHARS: usize = 20_000;

/// One cell to change: 0-based row and column, and its new text.
pub type CellEdit = (usize, usize, String);

/// The cell edits that turn the layer text `old` into `new` within `rows` (0-based, end
/// exclusive) of `table`. `None` when a changed line cannot be pinned to exactly one cell: the
/// line counts differ, the old line is empty, it is in no cell or in several, or two lines name
/// the same cell.
pub fn cell_edits(table: &[Vec<String>], rows: Range<usize>, old: &str, new: &str) -> Option<Vec<CellEdit>> {
    let o: Vec<&str> = old.lines().collect();
    let n: Vec<&str> = new.lines().collect();
    if o.len() != n.len() || o.len() > MAX_LINES {
        return None;
    }
    let mut out: Vec<CellEdit> = Vec::new();
    for (a, b) in o.iter().zip(&n) {
        if a == b {
            continue;
        }
        let (a, b) = (a.trim(), b.trim());
        if a.is_empty() || b.chars().count() > MAX_CELL_CHARS {
            return None;
        }
        let mut hit: Option<CellEdit> = None;
        for r in rows.clone() {
            let Some(row) = table.get(r) else { break };
            for (c, cell) in row.iter().enumerate() {
                if plain(cell).trim() == a && cell.matches(a).count() == 1 {
                    if hit.is_some() {
                        return None;
                    }
                    hit = Some((r, c, cell.replacen(a, b, 1)));
                }
            }
        }
        let h = hit?;
        if out.iter().any(|(r, c, _)| (*r, *c) == (h.0, h.1)) {
            return None;
        }
        out.push(h);
    }
    Some(out)
}

/// A table as delimited text (RFC 4180): a cell holding the delimiter, a quote, a line break
/// or space at either end is quoted; rows end with a line break.
pub fn to_text(rows: &[Vec<String>], delim: char) -> String {
    let mut s = String::new();
    for r in rows {
        let cells: Vec<String> = r
            .iter()
            .map(|c| {
                let quote = c.contains(delim) || c.contains(['"', '\n', '\r']) || c.starts_with(' ') || c.ends_with(' ');
                if quote { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() }
            })
            .collect();
        s.push_str(&cells.join(&delim.to_string()));
        s.push('\n');
    }
    s
}
