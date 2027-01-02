//! DECKLINK-001 F3.4.4: the AFD of a recording is read-only clip metadata (12.5 points 4–6).

use std::path::{Path, PathBuf};

use cfa4_afd::anc::{AfdPacket, to_packet};
use cfa4_afd::{Afd, AfdCode, AfdTrack, BarData};
use cfa4_anc::{AncLocation, AncPacket};
use serde_json::{Value, json};

use crate::Session;

fn packet(code: u8) -> AncPacket {
    let afd = Afd::new(AfdCode::new(code).unwrap(), true);
    to_packet(AfdPacket { afd, bars: BarData::None }, AncLocation { line: 9, ..Default::default() }).unwrap()
}

/// 10 (frames 0–249), 8 (250–399), no packet (400–449), 10 (450–999).
fn track() -> AfdTrack {
    let mut t = AfdTrack::new();
    for f in 0..1000u64 {
        match f {
            0..=249 | 450.. => t.push(f, [&packet(10)], None),
            250..=399 => t.push(f, [&packet(8)], None),
            _ => t.push(f, [], None),
        }
    }
    t
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-afd-clip-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn still(path: &Path) {
    image::RgbaImage::from_fn(4, 4, |x, y| image::Rgba([x as u8, y as u8, 9, 255])).save(path).unwrap();
}

fn import(s: &mut Session, file: &Path) -> u64 {
    let r = s.execute("file.import", json!({"paths": [file.to_string_lossy()]})).unwrap();
    r["items"][0].as_u64().unwrap()
}

fn field(s: &mut Session, item: u64, name: &str) -> Option<Value> {
    let r = s.execute("metadata.get", json!({"item": item})).unwrap();
    r["fields"].as_array().unwrap().iter().find(|f| f["name"] == name).cloned()
}

#[test]
fn side_file_sits_beside_the_media_with_the_recorder_name() {
    assert_eq!(crate::afd_clip::side_file("/rec/take1.mov"), PathBuf::from("/rec/take1.afd.json"));
}

#[test]
fn import_reads_the_side_file_into_a_read_only_field() {
    let d = dir("import");
    let media = d.join("take1.png");
    still(&media);
    std::fs::write(d.join("take1.afd.json"), track().to_json((25, 1))).unwrap();
    let mut s = Session::default();
    let item = import(&mut s, &media);
    let f = field(&mut s, item, "AFD").expect("AFD field");
    assert_eq!(f["value"], "10/8/10 · 16:9");
    assert_eq!(f["editable"], false);
    // the field is refused by metadata.set, alone or with other fields, and nothing changes
    for params in [
        json!({"item": item, "field": "AFD", "value": "x"}),
        json!({"item": item, "field": "afd", "value": ""}),
        json!({"item": item, "fields": {"Scene": "1", "AFD": "x"}}),
    ] {
        let e = s.execute("metadata.set", params).unwrap_err().to_string();
        assert!(e.contains("read-only"), "{e}");
    }
    assert!(field(&mut s, item, "Scene").is_some_and(|f| f["value"] == ""));
    // other fields stay editable
    s.execute("metadata.set", json!({"item": item, "field": "Scene", "value": "12"})).unwrap();
    assert_eq!(field(&mut s, item, "Scene").unwrap()["value"], "12");
    assert_eq!(field(&mut s, item, "AFD").unwrap()["value"], "10/8/10 · 16:9");
}

#[test]
fn the_field_survives_save_and_load() {
    let d = dir("save");
    let media = d.join("take2.png");
    still(&media);
    std::fs::write(d.join("take2.afd.json"), track().to_json((25, 1))).unwrap();
    let mut s = Session::default();
    let item = import(&mut s, &media);
    let json = serde_json::to_string(&s.project).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.item(cfa4_project::ItemId(item)).unwrap().metadata.get("AFD").map(String::as_str), Some("10/8/10 · 16:9"));
}

#[test]
fn no_side_file_no_packet_or_a_damaged_file_gives_no_field() {
    let d = dir("none");
    let plain = d.join("plain.png");
    still(&plain);
    let empty = d.join("empty.png");
    still(&empty);
    let mut none = AfdTrack::new();
    for f in 0..10 {
        none.push(f, [], None);
    }
    std::fs::write(d.join("empty.afd.json"), none.to_json((25, 1))).unwrap();
    let broken = d.join("broken.png");
    still(&broken);
    std::fs::write(d.join("broken.afd.json"), b"{\"schema\":\"cfa4-afd-track/99\"}").unwrap();
    let huge = d.join("huge.png");
    still(&huge);
    std::fs::write(d.join("huge.afd.json"), vec![b' '; 9 * 1024 * 1024]).unwrap();
    let mut s = Session::default();
    for m in [plain, empty, broken, huge] {
        let item = import(&mut s, &m);
        assert!(field(&mut s, item, "AFD").is_none(), "{m:?}");
        // the import itself is intact
        assert!(field(&mut s, item, "Name").is_some());
    }
}

#[test]
fn a_clip_without_the_field_refuses_it_too_and_edits_the_rest_as_before() {
    let d = dir("plain");
    let media = d.join("old.png");
    still(&media);
    let mut s = Session::default();
    let item = import(&mut s, &media);
    let e = s.execute("metadata.set", json!({"item": item, "field": "AFD", "value": "user text"})).unwrap_err().to_string();
    assert!(e.contains("read-only"), "{e}");
    assert_eq!(s.project.item(cfa4_project::ItemId(item)).unwrap().metadata.get("AFD"), None);
    s.execute("metadata.set", json!({"item": item, "field": "Scene", "value": "3"})).unwrap();
}
