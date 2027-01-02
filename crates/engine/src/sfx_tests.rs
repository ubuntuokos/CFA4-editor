//! F7: the `sfx.*` commands.

use std::path::Path;

use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn wav(seconds: f32) -> Vec<u8> {
    crate::voiceover::write_wav_f32(&vec![0.0; (48_000.0 * seconds) as usize], 48_000)
}

/// The SHA-256 of `b`, through the catalogue crate's own file hash.
fn hex(b: &[u8]) -> String {
    let f = tmp_dir("sfx-hash").join("h.bin");
    std::fs::write(&f, b).unwrap();
    cfa4_sfx::hash_file(&f).unwrap()
}

fn entry(id: &str, file: &str, bytes: &[u8], spdx: &str, attribution: Option<&str>) -> Value {
    json!({"id": id, "name": format!("Sound {id}"), "tags": ["whoosh"], "file": file, "sha256": hex(bytes),
           "license": {"spdx": spdx, "source": "https://example.org/s", "attribution": attribution}})
}

fn catalogue(dir: &Path) -> Vec<u8> {
    let w = wav(0.5);
    for f in ["a.wav", "b.wav", "c.wav", "d.wav"] {
        std::fs::write(dir.join(f), &w).unwrap();
    }
    let m = json!({"schema_version": 1, "name": "Mine", "entries": [
        entry("free", "a.wav", &w, "CC0-1.0", None),
        entry("credited", "b.wav", &w, "CC-BY-4.0", Some("\"Whoosh\" by A. Person, CC BY 4.0")),
        entry("uncredited", "c.wav", &w, "CC-BY-4.0", None),
        entry("closed", "d.wav", &w, "LicenseRef-Proprietary", None),
    ]});
    std::fs::write(dir.join("sfx.json"), m.to_string()).unwrap();
    w
}

fn audio_clips(s: &Session) -> usize {
    s.active_sequence().unwrap().audio_tracks.iter().map(|t| t.items.len()).sum()
}

#[test]
fn only_open_licensed_and_credited_sounds_enter_the_catalogue() {
    let d = tmp_dir("sfx-load");
    catalogue(&d);
    let mut s = demo();
    assert!(s.execute("sfx.search", json!({})).is_err(), "no catalogue yet");
    let r = s.execute("sfx.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    assert_eq!(r["sounds"], 2);
    let rej = r["rejected"].as_array().unwrap();
    assert_eq!(rej.len(), 2);
    assert!(rej.iter().any(|x| x["id"] == "closed" && x["reason"].as_str().unwrap().contains("open list")));
    assert!(rej.iter().any(|x| x["id"] == "uncredited" && x["reason"].as_str().unwrap().contains("credit")));
    let hits = s.execute("sfx.search", json!({"query": "whoosh", "tag": "whoosh"})).unwrap();
    assert_eq!(hits["total"], 2);
    let g = s.execute("sfx.get", json!({"sfx": "credited"})).unwrap();
    assert_eq!(g["license"]["spdx"], "CC-BY-4.0");
    assert!(s.execute("sfx.get", json!({"sfx": "closed"})).is_err());
}

#[test]
fn a_failed_load_keeps_the_previous_catalogue() {
    let d = tmp_dir("sfx-keep");
    catalogue(&d);
    let mut s = demo();
    s.execute("sfx.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    assert!(s.execute("sfx.loadDir", json!({"path": d.join("nowhere").to_string_lossy()})).is_err());
    assert_eq!(s.execute("sfx.search", json!({})).unwrap()["total"], 2);
}

#[test]
fn placing_a_sound_is_one_undo_step_and_records_its_licence() {
    let d = tmp_dir("sfx-place");
    catalogue(&d);
    let mut s = demo();
    s.execute("sfx.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    let before = audio_clips(&s);
    let r = s.execute("sfx.place", json!({"sfx": "credited", "seconds": 1.0})).unwrap();
    // placing over a clip overwrites it (the clip under it is cut), so the count can grow by the cut
    assert!(s.active_sequence().unwrap().audio_tracks.iter().any(|t| t.items.iter().any(|c| c.id.0 == r["clips"][0].as_u64().unwrap())));
    assert!(audio_clips(&s) > before);
    let item = r["item"].as_u64().unwrap();
    let it = s.project.item(cfa4_project::ItemId(item)).unwrap();
    assert_eq!(it.metadata.get("sfx.id").map(String::as_str), Some("credited"));
    assert_eq!(it.metadata.get("sfx.license").map(String::as_str), Some("CC-BY-4.0"));
    let a = s.execute("sfx.attribution", json!({})).unwrap();
    assert_eq!(a["credits"], json!(["\"Whoosh\" by A. Person, CC BY 4.0"]));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(audio_clips(&s), before, "one undo takes the clip back");
}

#[test]
fn a_file_changed_after_the_load_is_refused() {
    let d = tmp_dir("sfx-changed");
    catalogue(&d);
    let mut s = demo();
    s.execute("sfx.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    std::fs::write(d.join("a.wav"), wav(0.25)).unwrap();
    let before = audio_clips(&s);
    let e = s.execute("sfx.place", json!({"sfx": "free"})).unwrap_err();
    assert!(e.to_string().contains("sha256"), "{e}");
    assert_eq!(audio_clips(&s), before);
}

/// A mono 48 kHz tone as a float WAV.
fn tone(hz: f32) -> Vec<u8> {
    let s: Vec<f32> = (0..24_000).map(|i| 0.5 * (i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin()).collect();
    crate::voiceover::write_wav_f32(&s, 48_000)
}

#[test]
fn similar_sounds_are_ranked_and_a_changed_file_is_not_analysed() {
    let d = tmp_dir("sfx-similar");
    let sounds = [("low", tone(200.0)), ("near", tone(240.0)), ("high", tone(6_000.0)), ("changed", tone(210.0))];
    let entries: Vec<Value> = sounds
        .iter()
        .map(|(id, bytes)| {
            std::fs::write(d.join(format!("{id}.wav")), bytes).unwrap();
            entry(id, &format!("{id}.wav"), bytes, "CC0-1.0", None)
        })
        .collect();
    std::fs::write(d.join("sfx.json"), json!({"schema_version": 1, "name": "Tones", "entries": entries}).to_string()).unwrap();
    let mut s = demo();
    assert!(s.execute("sfx.similar", json!({"sfx": "low"})).is_err(), "no catalogue yet");
    s.execute("sfx.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    std::fs::write(d.join("changed.wav"), tone(900.0)).unwrap();
    let r = s.execute("sfx.similar", json!({"sfx": "low"})).unwrap();
    let ids: Vec<&str> = r["sounds"].as_array().unwrap().iter().filter_map(|x| x["id"].as_str()).collect();
    assert_eq!(ids, vec!["near", "high"]);
    assert_eq!((r["pending"].as_u64(), r["failed"].as_u64()), (Some(0), Some(1)));
    assert_eq!(s.execute("sfx.similar", json!({"sfx": "low", "limit": 1})).unwrap()["sounds"].as_array().unwrap().len(), 1);
    assert!(s.execute("sfx.similar", json!({"sfx": "changed"})).is_err());
    assert!(s.execute("sfx.similar", json!({"sfx": "nothing"})).is_err());
}
