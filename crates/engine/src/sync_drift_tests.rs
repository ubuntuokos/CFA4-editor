//! Audio sync report (`dryRun`) and clock drift correction.

use serde_json::{Value, json};

use crate::Session;

const RATE: u32 = 16_000;
const SECONDS: u32 = 600;

fn noise(i: i64) -> f32 {
    let mut x = (i as u64).wrapping_add(7).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x >> 40) as f32 / (1u64 << 24) as f32) - 0.5
}

/// A 16-bit mono WAV of the event from `from` seconds, recorded by a clock `ppm` fast.
fn wav(path: &std::path::Path, from: f64, ppm: f64) {
    let frames = RATE * SECONDS;
    let data = frames * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for n in 0..frames {
        let t = f64::from(n) / (1.0 + ppm * 1e-6) + from * f64::from(RATE);
        let i = t.floor() as i64;
        let f = (t - t.floor()) as f32;
        let v = noise(i) * (1.0 - f) + noise(i + 1) * f;
        out.extend_from_slice(&((v * 20_000.0) as i16).to_le_bytes());
    }
    std::fs::write(path, out).unwrap();
}

#[test]
fn a_dry_run_reports_drift_and_correction_is_opt_in() {
    let dir = std::env::temp_dir().join(format!("cfa4-sync-drift-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("ref.wav"), dir.join("fast.wav"));
    wav(&a, 0.0, 0.0);
    wav(&b, 2.0, 100.0);
    let mut s = Session::default();
    let r = s.execute("file.import", json!({"paths": [a.to_str().unwrap(), b.to_str().unwrap()]})).unwrap();
    let items = r["items"].clone();
    let items_before = s.project.root.children.len();

    let dry = s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "dryRun": true})).unwrap();
    assert_eq!(s.project.root.children.len(), items_before, "a dry run changes nothing");
    let d = &dry["clips"][1]["drift"];
    assert_eq!(dry["clips"][1]["audio"]["reliable"], true, "{dry}");
    assert!((d["ppm"].as_f64().unwrap() - 100.0).abs() < 5.0, "{d}");
    assert_eq!((d["correctable"].clone(), d["speed"].clone()), (Value::Bool(true), json!(1.0)), "{d}");

    let plain = s.execute("clip.mergeClips", json!({"items": items, "method": "audio"})).unwrap();
    let fixed = s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "correctDrift": true})).unwrap();
    let speed_of = |s: &Session, r: &Value| {
        let q = s.project.sequence(cfa4_project::ItemId(r["item"].as_u64().unwrap())).unwrap();
        q.audio_tracks[0].items[0].speed
    };
    assert_eq!(speed_of(&s, &plain), 1.0, "off by default");

    // the analysis as a background job: nothing changes, its report is the same, and applying it
    // uses what it measured
    let job = s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "dryRun": true, "background": true})).unwrap()["job"].as_u64().unwrap();
    let t0 = web_time::Instant::now();
    while !s.jobs.iter().any(|j| j.id == job && j.result.lock().unwrap().is_some()) {
        assert!(t0.elapsed().as_secs() < 120, "the job does not finish");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let listed = s.execute("jobs.list", json!({})).unwrap();
    assert!(listed.as_array().unwrap().iter().any(|j| j["id"] == job), "{listed}");
    let again = s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "dryRun": true, "job": job})).unwrap();
    assert_eq!(again["clips"], dry["clips"]);
    let applied = s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "correctDrift": true, "job": job})).unwrap();
    assert!((speed_of(&s, &applied) - 1.0001).abs() < 5e-6, "{}", speed_of(&s, &applied));
    assert!(s.execute("clip.mergeClips", json!({"items": items, "method": "audio", "job": job})).is_err(), "applied once");
    assert!(s.execute("clip.mergeClips", json!({"items": items, "method": "in", "background": true})).is_err());
    assert!((speed_of(&s, &fixed) - 1.0001).abs() < 5e-6, "{}", speed_of(&s, &fixed));
    let _ = std::fs::remove_dir_all(&dir);
}
