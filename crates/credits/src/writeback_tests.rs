use crate::table::{Limits, read_table};
use crate::writeback::{cell_edits, to_text};

fn t(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
}

#[test]
fn a_changed_line_goes_to_its_one_cell() {
    let table = t(&[&["Head", "Body"], &["Cast", "Ann Smith"], &["", "Bob Jones"], &["Crew", "Bob Jones"]]);
    // the Cast block is rows 1..3: Bob of the crew is not looked at
    let e = cell_edits(&table, 1..3, "Ann Smith\nBob Jones", "Ann Smith\nRobert Jones").unwrap();
    assert_eq!(e, vec![(2, 1, "Robert Jones".to_string())]);
    // a heading, with the cell's markup kept
    let table = t(&[&["Head", "Body"], &["{{Style Bold}}Cast", "Ann"]]);
    let e = cell_edits(&table, 1..2, "Cast", "Szereplők").unwrap();
    assert_eq!(e, vec![(1, 0, "{{Style Bold}}Szereplők".to_string())]);
    // nothing changed: nothing to write
    assert_eq!(cell_edits(&table, 1..2, "Cast", "Cast").unwrap(), vec![]);
}

#[test]
fn what_cannot_be_pinned_to_one_cell_is_refused() {
    let table = t(&[&["Head", "Body"], &["Cast", "Ann"], &["", "Ann"]]);
    // in two cells
    assert!(cell_edits(&table, 1..3, "Ann\nAnn", "Ann\nAnna").is_none());
    // a line added or removed
    assert!(cell_edits(&table, 1..3, "Cast", "Cast\nmore").is_none());
    // in no cell of the block, or the block is past the table's end
    assert!(cell_edits(&table, 1..3, "Bob", "Rob").is_none());
    assert!(cell_edits(&table, 9..12, "Ann", "Anna").is_none());
    // part of a cell only
    let table = t(&[&["Body"], &["Ann Smith"]]);
    assert!(cell_edits(&table, 1..2, "Ann", "Anna").is_none());
    // hostile: no panic on an inverted range or a huge text
    let (from, to) = (5, 1);
    assert!(cell_edits(&table, from..to, "Ann Smith", "x").is_none());
    assert!(cell_edits(&table, 1..2, "Ann Smith", &"x".repeat(30_000)).is_none());
}

#[test]
fn a_written_table_reads_back_the_same() {
    let rows = t(&[&["Head", "Body"], &["Cast, main", "Ann \"Nan\" Smith"], &["", "two\nlines"], &[" padded ", ""]]);
    for d in [',', ';', '\t'] {
        assert_eq!(read_table(to_text(&rows, d).as_bytes(), Limits::default()).unwrap(), rows, "delimiter {d:?}");
    }
}
