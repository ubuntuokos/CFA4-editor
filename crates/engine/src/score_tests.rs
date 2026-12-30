//! `score.*`: the musical score of a sequence.

use serde_json::json;

use crate::Session;

const QUARTER: i64 = cfa4_time::TICKS_PER_SECOND / 2;

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cfa4-score-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn with_score() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("score.new", json!({"title": "Főtéma"})).unwrap();
    s.execute("score.track.add", json!({"name": "Vonósok"})).unwrap();
    s.execute("score.note.add", json!({"track": 0, "pitch": 60, "start": 0, "duration": QUARTER})).unwrap();
    s
}

fn notes(s: &mut Session) -> serde_json::Value {
    s.execute("score.get", json!({})).unwrap()["score"]["tracks"][0]["notes"].clone()
}

#[test]
fn edits_are_undoable() {
    let mut s = with_score();
    s.execute("score.note.edit", json!({"track": 0, "index": 0, "pitch": 62})).unwrap();
    s.execute("score.transpose", json!({"semitones": 2})).unwrap();
    assert_eq!(notes(&mut s)[0]["pitch"], 64);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(notes(&mut s)[0]["pitch"], 62);
    s.execute("score.note.delete", json!({"track": 0, "index": 0})).unwrap();
    assert_eq!(notes(&mut s), json!([]));
}

#[test]
fn bad_values_are_refused_and_change_nothing() {
    let mut s = with_score();
    let before = notes(&mut s);
    for (cmd, p) in [
        ("score.note.add", json!({"track": 0, "pitch": 300, "start": 0, "duration": 1})),
        ("score.note.add", json!({"track": 0, "pitch": 60.5, "start": 0, "duration": 1})),
        ("score.note.add", json!({"track": 9, "pitch": 60, "start": 0, "duration": 1})),
        ("score.note.add", json!({"track": 0, "pitch": 60, "start": -1, "duration": 1})),
        ("score.note.edit", json!({"track": 0, "index": 5})),
        ("score.quantize", json!({"grid": 0})),
        ("score.setTempo", json!({"bpm": 0})),
        ("score.hitPoint.add", json!({"id": "a", "video": 0, "bar": 0})),
        ("score.new", json!({})),
        ("score.import", json!({"path": "/dev/null"})),
        ("score.export", json!({"path": "x.wav"})),
    ] {
        assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p}");
    }
    assert_eq!(notes(&mut s), before);
}

#[test]
fn midi_and_musicxml_round_trip_through_files() {
    let dir = TempDir::new();
    for name in ["a.mid", "a.musicxml"] {
        let mut s = with_score();
        let path = dir.0.join(name);
        s.execute("score.export", json!({"path": path})).unwrap();
        s.execute("score.delete", json!({})).unwrap();
        s.execute("score.import", json!({"path": path})).unwrap();
        let score = s.execute("score.get", json!({})).unwrap()["score"].clone();
        let pitches: Vec<_> = score["tracks"].as_array().unwrap().iter().flat_map(|t| t["notes"].as_array().unwrap()).map(|n| n["pitch"].clone()).collect();
        assert_eq!(pitches, vec![json!(60)], "{name}");
    }
}

#[test]
fn the_score_survives_saving_the_project() {
    let dir = TempDir::new();
    let path = dir.0.join("p.fcproj");
    let mut s = with_score();
    s.execute("score.hitPoint.add", json!({"id": "vágás", "video": QUARTER, "bar": 2})).unwrap();
    let before = s.execute("score.get", json!({})).unwrap()["score"].clone();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let mut other = Session::default();
    other.execute("file.open", json!({"path": path})).unwrap();
    assert_eq!(other.execute("score.get", json!({})).unwrap()["score"], before);
}

#[test]
fn the_score_renders_to_a_wav_file() {
    let dir = TempDir::new();
    let mut s = with_score();
    let path = dir.0.join("score.wav");
    let r = s.execute("score.render", json!({"path": path})).unwrap();
    assert_eq!(r["sampleRate"], 48_000);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(bytes.len() as u64, 44 + r["frames"].as_u64().unwrap() * 8);
    assert!(bytes[44..].iter().any(|b| *b != 0), "not silent");
    for p in [json!({"path": dir.0.join("score.mp3")}), json!({"path": dir.0.join("x.wav"), "instrument": dir.0.join("missing.sf2")})] {
        assert!(s.execute("score.render", p.clone()).is_err(), "{p}");
    }
    assert!(!dir.0.join("x.wav").exists());
}

#[test]
fn hit_points_move_align_and_go() {
    let mut s = with_score();
    s.execute("score.hitPoint.add", json!({"id": "a", "video": 0, "bar": 1})).unwrap();
    assert!(s.execute("score.hitPoint.align", json!({})).is_err(), "one hit-point gives no tempo");
    s.execute("score.hitPoint.add", json!({"id": "b", "video": 2 * QUARTER, "bar": 2})).unwrap();
    s.execute("score.hitPoint.move", json!({"id": "b", "video": 8 * QUARTER})).unwrap();
    s.execute("score.hitPoint.align", json!({})).unwrap();
    let map = s.execute("score.get", json!({})).unwrap()["score"]["tempo_map"].clone();
    // four beats in four seconds: 60 BPM, as the only event at the origin
    assert_eq!(map["tempos"], json!([{"at": 0, "microseconds_per_quarter": 1_000_000}]));
    assert!(s.execute("score.hitPoint.move", json!({"id": "x", "video": 0})).is_err());
    s.execute("score.hitPoint.remove", json!({"id": "a"})).unwrap();
    assert!(s.execute("score.hitPoint.remove", json!({"id": "a"})).is_err());
    let left = s.execute("score.get", json!({})).unwrap()["score"]["tempo_map"]["hit_points"].clone();
    assert_eq!(left.as_array().map(Vec::len), Some(1));
}

#[test]
fn a_recorded_take_becomes_notes() {
    let mut s = with_score();
    let take = json!({"track": 0, "at": QUARTER, "end": 1_000_000_000u64, "events": [[0, 0x90, 67, 100], [500_000_000u64, 0x80, 67, 0]]});
    assert_eq!(s.execute("score.recordTake", take).unwrap()["added"], 1);
    assert_eq!(notes(&mut s)[1], json!({"pitch": 67, "velocity": 100, "start": QUARTER, "duration": QUARTER, "channel": 0}));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(notes(&mut s).as_array().map(Vec::len), Some(1));
    for bad in [
        json!({"track": 0, "at": 0, "end": 1, "events": []}),
        json!({"track": 9, "at": 0, "end": 1, "events": [[0, 0x90, 1, 1]]}),
        json!({"track": 0, "at": 0, "end": 1, "events": [[0, 999, 1, 1]]}),
        json!({"track": 0, "at": 0, "end": 1, "events": [[0, 0x90, 1, 1]], "sequence": 999_999}),
    ] {
        assert!(s.execute("score.recordTake", bad).is_err());
    }
}

#[test]
fn events_are_edited_humanized_and_survive_midi() {
    let dir = TempDir::new();
    let mut s = with_score();
    for event in [
        json!({"track": 0, "kind": "cc", "at": 0, "controller": 64, "value": 127}),
        json!({"track": 0, "kind": "bend", "at": QUARTER, "value": -8192}),
        json!({"track": 0, "kind": "pressure", "at": QUARTER, "value": 90}),
        json!({"track": 0, "kind": "pressure", "at": QUARTER, "key": 60, "value": 70}),
    ] {
        s.execute("score.event.add", event).unwrap();
    }
    s.execute("score.event.edit", json!({"track": 0, "kind": "cc", "index": 0, "value": 0, "at": QUARTER})).unwrap();
    let path = dir.0.join("take.mid");
    s.execute("score.export", json!({"path": path})).unwrap();
    s.execute("score.import", json!({"path": path})).unwrap();
    let track = s.execute("score.get", json!({})).unwrap()["score"]["tracks"].clone();
    let track = track.as_array().and_then(|t| t.iter().find(|t| t["bends"].is_array())).cloned().unwrap();
    assert_eq!((&track["controls"][0]["value"], &track["controls"][0]["at"]), (&json!(0), &json!(QUARTER)));
    assert_eq!(track["bends"][0]["value"], -8192);
    assert_eq!(track["pressures"].as_array().map(Vec::len), Some(2));

    let mut s = with_score();
    let loosen = json!({"track": 0, "timing": 1000, "velocity": 20, "seed": 7});
    s.execute("score.humanize", loosen.clone()).unwrap();
    let first = notes(&mut s);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("score.humanize", loosen).unwrap();
    assert_eq!(notes(&mut s), first, "the same seed, the same result");
    assert!(first[0]["start"].as_i64().unwrap() <= 1000);
    for bad in [
        json!({"track": 0, "kind": "bend", "at": 0, "value": 9000}),
        json!({"track": 0, "kind": "cc", "at": -1, "controller": 1, "value": 1}),
        json!({"track": 0, "kind": "nope", "at": 0, "value": 1}),
    ] {
        assert!(s.execute("score.event.add", bad).is_err());
    }
    assert!(s.execute("score.event.delete", json!({"track": 0, "kind": "cc", "index": 0})).is_err());
}
