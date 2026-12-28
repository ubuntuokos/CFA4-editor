//! R2-06: `export.analyze`, `export.plan` and `export.start` with a Matroska source (lossless GOP
//! copies with their audio, into Matroska and into MP4). FFmpeg is the fixture generator; the
//! tests skip without it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::Session;

#[derive(Default)]
struct MemoryFiles(Mutex<BTreeMap<String, Vec<u8>>>);

impl crate::Services for MemoryFiles {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.0.lock().unwrap().get(path).cloned().ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
    fn write_file(&self, path: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }
}

/// A 3 s, 25 fps H.264 + AC-3 Matroska clip with closed GOPs of 12 pictures.
fn fixture() -> Option<Vec<u8>> {
    let ff = cfa4_testkit::oracle::ffmpeg_or_skip("Smart Cut Matroska source (engine)")?;
    if !cfa4_testkit::encoders_or_skip("Smart Cut Matroska source (engine)", &ff, &["libx264", "ac3"]) {
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/engine-smart-cut-mkv");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join("source.mkv");
    let o = Command::new(&ff)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=128x96:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
        ])
        .args([
            "-t",
            "3",
            "-c:v",
            "libx264",
            "-bf",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-x264-params",
            "keyint=12:min-keyint=12:scenecut=0:log-level=error",
            "-c:a",
            "ac3",
        ])
        .arg(&file)
        .output()
        .ok()?;
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    std::fs::read(file).ok()
}

fn session(bytes: Vec<u8>) -> (Session, Arc<MemoryFiles>) {
    let files = Arc::new(MemoryFiles::default());
    files.0.lock().unwrap().insert("clip.mkv".into(), bytes);
    (Session::new(files.clone()), files)
}

#[test]
fn a_matroska_source_is_analyzed_planned_and_cut_into_matroska_and_mp4() {
    let Some(bytes) = fixture() else { return };
    let (mut s, files) = session(bytes);
    let a = s.execute("export.analyze", json!({"path": "clip.mkv"})).unwrap();
    assert_eq!(a["container"], "matroska");
    assert!(a["gops"].as_u64().unwrap() >= 5, "{a}");
    assert_eq!(a["accessPoints"][0]["mediaTime"], json!(0));
    let outputs = a["outputs"].as_array().unwrap();
    assert!(outputs.iter().any(|o| o["output"] == "mp4" && o["allowed"] == true), "{outputs:?}");

    // media times count from the first picture: the 2nd GOP to the 4th, on a GOP boundary (0.48 s to 1.44 s)
    let range = json!({"path": "clip.mkv", "in": json!({"frame": 12}), "out": json!({"frame": 36}), "mode": "gop-boundary"});
    for out in ["cut.mkv", "cut.mp4"] {
        let mut p = range.clone();
        p["output"] = json!(out);
        let plan: Value = s.execute("export.plan", p.clone()).unwrap();
        assert_eq!(plan["plan"]["executable"], true, "{plan}");
        assert_eq!(plan["audio"]["tracks"].as_array().unwrap().len(), 1, "{plan}");
        let r = s.execute("export.start", p).unwrap();
        assert_eq!(r["verified"], true, "{r}");
        assert_eq!(r["audio"]["tracks"][0]["codec"], "ac3", "{r}");
        assert!(files.0.lock().unwrap().get(out).is_some_and(|b| b.len() > 1000));
    }
    let mkv = files.0.lock().unwrap().get("cut.mkv").cloned().unwrap();
    assert_eq!(&mkv[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
    let mp4 = files.0.lock().unwrap().get("cut.mp4").cloned().unwrap();
    assert_eq!(&mp4[4..8], b"ftyp");
}

#[test]
fn a_frame_accurate_cut_of_a_matroska_source_is_re_encoded_at_its_boundaries_into_matroska() {
    let Some(bytes) = fixture() else { return };
    let (mut s, files) = session(bytes);
    let p = json!({"path": "clip.mkv", "in": json!({"frame": 5}), "out": json!({"frame": 30}), "mode": "frame-accurate", "output": "cut.mkv"});
    let plan = s.execute("export.plan", p.clone()).unwrap();
    assert_eq!(plan["boundaryReencode"]["ready"], true, "{plan}");
    assert_eq!(plan["audio"]["tracks"].as_array().unwrap().len(), 1, "{plan}");
    // nothing is re-encoded silently
    assert!(s.execute("export.start", p.clone()).is_err());
    let mut run = p;
    run["confirm"] = json!(true);
    let r = s.execute("export.start", run).unwrap();
    assert_eq!(r["verified"], true, "{r}");
    assert_eq!(r["summary"]["lossless"], false, "{r}");
    assert!(r["report"]["video"]["reencoded"].as_u64().unwrap() > 0, "{r}");
    assert_eq!(r["audio"]["tracks"][0]["codec"], "ac3", "{r}");
    let mkv = files.0.lock().unwrap().get("cut.mkv").cloned().unwrap();
    assert_eq!(&mkv[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
}

#[test]
fn a_frame_accurate_cut_of_a_matroska_source_into_mp4_is_refused() {
    let Some(bytes) = fixture() else { return };
    let (mut s, files) = session(bytes);
    let mut p = json!({"path": "clip.mkv", "in": json!({"frame": 5}), "out": json!({"frame": 30}), "mode": "frame-accurate", "output": "cut.mp4"});
    let plan = s.execute("export.plan", p.clone()).unwrap();
    assert_eq!(plan["boundaryReencode"]["ready"], false, "{plan}");
    p["confirm"] = json!(true);
    assert!(s.execute("export.start", p).is_err());
    assert!(files.0.lock().unwrap().get("cut.mp4").is_none());
}

#[test]
fn a_matroska_source_refuses_an_unknown_output_name() {
    let Some(bytes) = fixture() else { return };
    let (mut s, _) = session(bytes);
    let p = json!({"path": "clip.mkv", "in": json!({"frame": 0}), "out": json!({"frame": 12}), "output": "cut.avi"});
    assert!(s.execute("export.plan", p).is_err());
}
