//! `markers.importCsv`, `markers.importEdl` and `markers.exportEdl` (K6 of
//! CFA4-LOSSLESS-MEDIA-TOOLS-001): the range markers of a media item go out and come back whole,
//! and a file written at another frame rate is refused.

use std::sync::Arc;

use cfa4_project::{ItemId, Label, Marker, MarkerId, MarkerKind};
use cfa4_time::{FrameRate, Tick};
use serde_json::json;

use crate::Session;
use crate::smart_cut_tests::source_mp4;

const RATE: FrameRate = FrameRate { num: 25, den: 1 };

fn marker(id: u64, from: i64, frames: i64, name: &str) -> Marker {
    Marker {
        url: String::new(),
        author: String::new(),
        custom_color: None,
        shot_ref: None,
        id: MarkerId(id),
        start: RATE.tick_of(from),
        duration: RATE.tick_of(frames),
        name: name.into(),
        comment: "line one\r\nsay \"hi\", ok".into(),
        kind: MarkerKind::Chapter,
        color: Label::Iris,
    }
}

fn session(tag: &str, markers: Vec<Marker>) -> (Session, ItemId, std::path::PathBuf) {
    let dir = crate::media_test_util::tmp_dir(tag);
    let path = dir.join("clip.mp4");
    std::fs::write(&path, source_mp4()).unwrap();
    let (mut s, items, _) = crate::media_test_util::session_with(&[path.as_path()]);
    let item = items[0];
    let mut p = (*s.project).clone();
    if let Some(cfa4_project::ItemKind::Media(m)) = p.item_mut(item).map(|i| &mut i.kind) {
        m.markers = markers;
    }
    s.project = Arc::new(p);
    (s, item, dir)
}

fn markers_of(s: &Session, item: ItemId) -> Vec<Marker> {
    crate::clip_ops::source_view(s, item).unwrap().markers
}

/// A `markers.exportCsv`-shaped file for `rate_field`.
fn csv(rows: &[(&str, &str, &str, i64, i64)], rate_field: &str) -> String {
    let mut t =
        String::from("Sequence,Marker ID,Name,Comment,Kind,Color,Start Timecode,End Timecode,Duration Frames,Start Ticks,Duration Ticks,Frame Rate\r\n");
    for (name, comment, kind, start, dur) in rows {
        let (name, comment) = (name.replace('"', "\"\""), comment.replace('"', "\"\""));
        t.push_str(&format!(
            "\"S\",\"1\",\"{name}\",\"{comment}\",\"{kind}\",\"Iris\",\"00:00:00:00\",\"00:00:00:00\",\"0\",\"{start}\",\"{dur}\",\"{rate_field}\"\r\n"
        ));
    }
    t
}

#[test]
fn csv_rows_become_markers_of_the_media_with_exact_ticks_and_text() {
    let (mut s, item, dir) = session("sio-csv", vec![]);
    let file = dir.join("m.csv");
    let a = RATE.tick_of(5).0;
    let d = RATE.tick_of(10).0;
    std::fs::write(&file, csv(&[("intro, \"A\"", "=2+2 note", "Chapter", a, d), ("point", "", "Comment", RATE.tick_of(1).0, 0)], "25/1")).unwrap();
    let r = s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap();
    assert_eq!(r["markers"].as_array().unwrap().len(), 2);
    let m = markers_of(&s, item);
    assert_eq!(m.len(), 2);
    let seg = m.iter().find(|x| x.duration.0 > 0).unwrap();
    assert_eq!((seg.start.0, seg.duration.0), (a, d));
    assert_eq!(seg.name, "intro, \"A\"");
    assert_eq!(seg.kind, MarkerKind::Chapter);
    // one undo step takes both back
    s.execute("edit.undo", json!({})).unwrap();
    assert!(markers_of(&s, item).is_empty());
    // the same file again adds nothing twice
    s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap();
    let again = s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap();
    assert_eq!(again["skipped"], 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn csv_written_at_another_frame_rate_is_refused_and_changes_nothing() {
    let (mut s, item, dir) = session("sio-csv-rate", vec![]);
    let file = dir.join("m.csv");
    std::fs::write(&file, csv(&[("a", "", "Comment", 0, RATE.tick_of(5).0)], "30000/1001")).unwrap();
    let e = s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains("not converted"), "{e}");
    assert!(markers_of(&s, item).is_empty());
    // a file that is not a marker CSV, and a marker beyond the media, are refused too
    std::fs::write(&file, "a,b\r\n1,2\r\n").unwrap();
    assert!(s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).is_err());
    std::fs::write(&file, csv(&[("a", "", "Comment", 0, i64::MAX / 2)], "25/1")).unwrap();
    assert!(s.execute("markers.importCsv", json!({"item": item.0, "path": file.to_string_lossy()})).is_err());
    assert!(markers_of(&s, item).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn segments_go_out_as_an_edl_and_come_back_unchanged() {
    let segs = vec![marker(900, 0, 10, "intro"), marker(901, 7, 0, "point"), marker(902, 20, 12, "main")];
    let (mut s, item, dir) = session("sio-edl", segs);
    let file = dir.join("seg.edl");
    let r = s.execute("markers.exportEdl", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap();
    assert_eq!(r["events"], 2);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("FCM: NON-DROP FRAME") && text.contains("* FROM CLIP NAME: main"), "{text}");
    // import into a second session with the same media and no markers
    let (mut t, item2, dir2) = session("sio-edl-back", vec![]);
    t.execute("markers.importEdl", json!({"item": item2.0, "path": file.to_string_lossy()})).unwrap();
    let back: Vec<(Tick, Tick, String)> = markers_of(&t, item2).into_iter().map(|m| (m.start, m.duration, m.name)).collect();
    assert_eq!(back, vec![(RATE.tick_of(0), RATE.tick_of(10), "intro".into()), (RATE.tick_of(20), RATE.tick_of(12), "main".into())]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn an_edl_written_at_another_frame_rate_is_refused() {
    let (mut s, item, dir) = session("sio-edl-rate", vec![]);
    let file = dir.join("bad.edl");
    // frame field 29 cannot exist at 25 fps
    std::fs::write(&file, "TITLE: x\r\nFCM: NON-DROP FRAME\r\n\r\n001  AX       V     C        00:00:00:29 00:00:01:00 01:00:00:00 01:00:00:01\r\n").unwrap();
    let e = s.execute("markers.importEdl", json!({"item": item.0, "path": file.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains("another frame rate"), "{e}");
    assert!(markers_of(&s, item).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_media_without_segments_cannot_be_exported_as_an_edl() {
    let (mut s, item, dir) = session("sio-edl-none", vec![marker(900, 3, 0, "point")]);
    let file = dir.join("none.edl");
    assert!(s.execute("markers.exportEdl", json!({"item": item.0, "path": file.to_string_lossy()})).is_err());
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
