//! SC-5.6 (c) and the engine side of SC-5.5: a Shotcut `.mlt` imported through `file.import` is one
//! undo step (undo gives back a project that is equal byte for byte), survives save and reopen, is
//! not applied twice by a redo, and its answer carries the structured report the GUI shows.

use serde_json::json;

use crate::Session;
use crate::media_test_util::tmp_dir;

const MLT: &str = r#"<?xml version="1.0"?><mlt version="7.22.0" title="Shotcut version 26.2.16" producer="main_bin">
<profile width="320" height="180" progressive="1" frame_rate_num="25" frame_rate_den="1"/>
<playlist id="main_bin"><property name="xml_retain">1</property></playlist>
<producer id="black" in="0" out="99"><property name="mlt_service">color</property><property name="resource">0</property></producer>
<playlist id="background"><entry producer="black" in="0" out="99"/></playlist>
<chain id="c0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">missing-a.mp4</property>
<filter><property name="mlt_service">frei0r.nonexistent</property><property name="shotcut:filter">unknownThing</property></filter></chain>
<tractor id="mix0" in="0" out="9"><property name="shotcut:transition">lumaMix</property>
<track producer="c0" in="40" out="49"/><track producer="c0" in="0" out="9"/>
<transition><property name="mlt_service">luma</property></transition></tractor>
<playlist id="playlist0"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property>
<entry producer="c0" in="0" out="39"/><entry producer="mix0" in="0" out="9"/><entry producer="c0" in="10" out="49"/></playlist>
<tractor id="tractor0"><property name="shotcut">1</property><track producer="background"/><track producer="playlist0"/></tractor></mlt>"#;

#[test]
fn a_shotcut_import_is_one_undo_step_and_survives_save_and_reopen() {
    let d = tmp_dir("sc5-shotcut");
    let doc = d.join("cut.mlt");
    std::fs::write(&doc, MLT).unwrap();
    let mut s = Session::default();
    let before = s.project.clone();
    let r = s.execute("file.import", json!({"paths": [doc.to_string_lossy()]})).unwrap();
    let imported = &r["documents"][0];
    assert_eq!(imported["format"], "MLT XML (Kdenlive, Shotcut)", "{r}");
    // the structured report: the unknown filter is a located, classified entry
    let entries = imported["reportEntries"].as_array().unwrap_or_else(|| panic!("{r}"));
    let unknown = entries.iter().find(|e| e["message"].as_str().is_some_and(|m| m.contains("unknownThing"))).unwrap_or_else(|| panic!("{r}"));
    assert_eq!(unknown["class"], "unsupported");
    assert!(unknown["location"].as_str().is_some_and(|l| l.contains("video track 1")), "{unknown}");
    let target = &unknown["target"];
    assert_eq!(target["sequence"], imported["sequences"][0], "{unknown}");
    assert_eq!(target["kind"], "video", "{unknown}");
    assert_eq!(target["track"], 0, "{unknown}");
    assert!(target["time"].is_i64() || target["time"].is_u64(), "{unknown}");
    let imported_project = s.project.clone();
    assert_ne!(*imported_project, *before);
    // one undo step: the project is the one before the import, byte for byte
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(cfa4_format::encode(&s.project, false), cfa4_format::encode(&before, false));
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(*s.project, *imported_project);
    // save and reopen: the sequence is the same
    let path = d.join("p.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path})).unwrap();
    // (the media is offline, so the anchor is still "auto", which is not equal to itself as a number)
    assert_eq!(cfa4_format::encode(&t.project, false), cfa4_format::encode(&s.project, false));
    let _ = std::fs::remove_dir_all(&d);
}
