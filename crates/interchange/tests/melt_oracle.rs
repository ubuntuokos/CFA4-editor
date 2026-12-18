//! KDN-25 / SC-5: `melt` as a test oracle for the MLT importer (never a product dependency, E11).
//!
//! Each document is generated here from colour producers, so it needs no media. `melt` (MLT, the pinned
//! build of `packaging/melt-version.env`) plays it out as XML; the length it reports is compared with the
//! length of the sequence the importer made, frame by frame. The tests skip when `CFA4_MELT` is not set to
//! a `melt` binary (a hard failure with `CFA4_REQUIRE_ORACLES=1`); the label-gated workflow
//! `cfa4-melt-oracle.yml` builds the pinned `melt` and sets it.

use cfa4_interchange::{Format, import};
use cfa4_time::FrameRate;
use std::path::PathBuf;
use std::process::Command;

/// The `melt` binary, or `None` after printing why the test is skipped.
fn melt() -> Option<PathBuf> {
    match std::env::var_os("CFA4_MELT").map(PathBuf::from).filter(|p| p.is_file()) {
        Some(p) => Some(p),
        None => {
            assert!(std::env::var_os("CFA4_REQUIRE_ORACLES").is_none_or(|v| v != "1"), "melt oracle required: set CFA4_MELT to a melt binary");
            eprintln!("SKIPPED: melt oracle: CFA4_MELT is not set to a melt binary");
            None
        }
    }
}

/// The length in frames `melt` gives the document (the `out` of the top producer it writes, plus one).
fn melt_frames(melt: &std::path::Path, name: &str, doc: &str) -> i64 {
    let dir = std::env::temp_dir().join(format!("cfa4-melt-oracle-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("doc.mlt");
    std::fs::write(&file, doc).expect("write doc");
    let out = Command::new(melt).arg(&file).args(["-consumer", "xml"]).output().expect("run melt");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{name}: melt failed: {}", String::from_utf8_lossy(&out.stderr));
    let xml = String::from_utf8_lossy(&out.stdout);
    let tag = xml.lines().find(|l| l.trim_start().starts_with("<producer ")).unwrap_or_else(|| panic!("{name}: no producer in melt's output:\n{xml}"));
    let out_attr = tag.split("out=\"").nth(1).and_then(|r| r.split('"').next()).and_then(|n| n.parse::<i64>().ok());
    out_attr.unwrap_or_else(|| panic!("{name}: no out= in {tag}")) + 1
}

/// The length in frames the importer gives the document's sequence.
fn cfa4_frames(name: &str, doc: &str) -> i64 {
    let (imp, rep) = import(doc.as_bytes(), Format::Mlt, Some("/proj")).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(imp.sequences.len(), 1, "{name}: expected one top-level sequence");
    let seq = imp.project.sequence(imp.sequences[0]).expect("sequence");
    let frames = FrameRate::new(25, 1).frame_at(seq.duration());
    assert!(!rep.has_warnings(), "{name}: the importer reported something: {rep}");
    frames
}

fn compare(name: &str, doc: &str) {
    let Some(melt) = melt() else { return };
    assert_eq!(cfa4_frames(name, doc), melt_frames(&melt, name, doc), "{name}: CFA4 and melt disagree on the length");
}

const PROFILE: &str = r#"<profile width="320" height="180" frame_rate_num="25" frame_rate_den="1" progressive="1" sample_aspect_num="1" sample_aspect_den="1" display_aspect_num="16" display_aspect_den="9"/>"#;

#[test]
fn trimmed_entries_and_blanks_have_the_same_length() {
    let doc = format!(
        r#"<mlt LC_NUMERIC="C" version="7.0.0">{PROFILE}
 <producer id="c1" in="0" out="249"><property name="mlt_service">color</property><property name="resource">red</property></producer>
 <playlist id="v1"><entry producer="c1" in="10" out="59"/><blank length="25"/><entry producer="c1" in="0" out="24"/></playlist>
 <tractor id="seq"><track producer="v1"/></tractor></mlt>"#
    );
    compare("trim", &doc);
}

#[test]
fn the_longest_track_decides_the_length() {
    let doc = format!(
        r#"<mlt LC_NUMERIC="C" version="7.0.0">{PROFILE}
 <producer id="c1" in="0" out="249"><property name="mlt_service">color</property><property name="resource">blue</property></producer>
 <playlist id="v1"><entry producer="c1" in="0" out="49"/></playlist>
 <playlist id="v2"><blank length="30"/><entry producer="c1" in="5" out="104"/></playlist>
 <tractor id="seq"><track producer="v1"/><track producer="v2"/></tractor></mlt>"#
    );
    compare("tracks", &doc);
}

#[test]
fn a_trailing_blank_is_not_content_for_the_importer_but_is_for_melt() {
    let doc = format!(
        r#"<mlt LC_NUMERIC="C" version="7.0.0">{PROFILE}
 <producer id="c1" in="0" out="249"><property name="mlt_service">color</property><property name="resource">green</property></producer>
 <playlist id="v1"><property name="kdenlive:track_name">V1</property><entry producer="c1" in="0" out="74"/><blank length="40"/></playlist>
 <tractor id="seq"><track producer="v1"/></tractor></mlt>"#
    );
    // A trailing blank is not content (owner decision 2026-12-12): the importer stops at the last clip, while
    // melt counts the whole playlist, blank included. The two differ by exactly the blank (40 frames).
    let Some(melt) = melt() else { return };
    assert_eq!(cfa4_frames("kdenlive-blank", &doc), 75, "the importer stops at the last clip");
    assert_eq!(melt_frames(&melt, "kdenlive-blank", &doc), 75 + 40, "melt counts the trailing blank");
}

/// A Kdenlive sample project (CC0, Kdenlive's own dataset, `tests/data/kdenlive-mlt`) that melt and the
/// importer measure alike. The other colour samples do not compare on length, each for a known reason, so they
/// are not asserted here:
/// - `test-mix`, `av`: melt counts Kdenlive's `black` background track (a producer as long as the project
///   file's bin), which is not content;
/// - `test-missing`: melt takes the top tractor's own `out` (16.2 s, 406 frames), the importer the end of the
///   last clip (405);
/// - `test-nesting`: the clips sit in a bin sequence that the importer does not take as the timeline.
#[test]
fn the_kdenlive_keyframes_sample_has_the_same_length() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/kdenlive-mlt");
    let path = dir.join("test-keyframes.kdenlive");
    let doc = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let Some(melt) = melt() else { return };
    let (imp, _rep) = import(doc.as_bytes(), Format::Mlt, Some("/proj")).unwrap_or_else(|e| panic!("keyframes: {e}"));
    let seq = imp.sequences.first().and_then(|id| imp.project.sequence(*id)).expect("a sequence");
    assert_eq!(FrameRate::new(25, 1).frame_at(seq.duration()), melt_frames(&melt, "keyframes", &doc), "CFA4 and melt disagree on the length");
}
