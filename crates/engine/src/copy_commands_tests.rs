//! Stream Copy commands (CFA4-SCE-001 P7a): `scope: "copy"` of `export.analyze/plan/start`, and
//! `export.cancel` and `export.validate`.

use serde_json::{Value, json};

use crate::Session;
use crate::smart_cut_tests::source_mp4;

fn setup(name: &str) -> (Session, std::path::PathBuf, std::path::PathBuf) {
    let dir = crate::media_test_util::tmp_dir(name);
    let src = dir.join("clip.mp4");
    std::fs::write(&src, source_mp4()).unwrap();
    (Session::default(), src, dir)
}

fn copy(src: &std::path::Path, out: &std::path::Path, extra: Value) -> Value {
    let mut p = json!({"scope": "copy", "path": src.to_str().unwrap(), "output": out.to_str().unwrap(), "wait": true});
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

#[test]
fn analyze_lists_the_tracks_and_what_each_guarantee_allows() {
    let (mut s, src, _) = setup("copy-analyze");
    let r = s.execute("export.analyze", json!({"scope": "copy", "path": src.to_str().unwrap()})).unwrap();
    assert_eq!(r["tracks"][0]["kind"], "video");
    let target = |g: &str, c: &str| r["targets"].as_array().unwrap().iter().find(|t| t["guarantee"] == g && t["container"] == c).cloned().unwrap();
    assert_eq!(target("bit-exact", "mp4")["allowed"], true);
    let ts = target("bit-exact", "ts");
    assert_eq!(ts["allowed"], false);
    assert_eq!(ts["code"], "COPY_PAYLOAD_MODIFICATION_REQUIRED");
    assert_eq!(target("compatible", "ts")["allowed"], true);
    assert_eq!(target("compatible", "m2ts")["allowed"], true);
}

/// The target matrix of an MP4 source answers for the selected tracks, as a Matroska source's does.
#[test]
fn analyze_of_an_mp4_source_answers_for_the_selected_tracks() {
    let (mut s, src, _) = setup("copy-analyze-selected");
    let path = src.to_str().unwrap();
    let r = s.execute("export.analyze", json!({"scope": "copy", "path": path, "tracks": [0]})).unwrap();
    let ts = r["targets"].as_array().unwrap().iter().find(|t| t["guarantee"] == "compatible" && t["container"] == "ts").cloned().unwrap();
    assert_eq!(ts["allowed"], true);
    let e = s.execute("export.analyze", json!({"scope": "copy", "path": path, "tracks": [99]})).unwrap_err().to_string();
    assert!(e.contains("no track 99"), "{e}");
    // an empty list names nothing to copy: refused up front, not planned as executable
    let e = s.execute("export.analyze", json!({"scope": "copy", "path": path, "tracks": []})).unwrap();
    assert_eq!(e["tracks"][0]["kind"], "video", "an empty list in analyze means every track");
    let out = src.with_file_name("empty-tracks.mp4");
    let e = s.execute("export.plan", copy(&src, &out, json!({"tracks": []}))).unwrap_err().to_string();
    assert!(e.contains("names no track"), "{e}");
}

#[test]
fn strict_mp4_copy_is_written_and_validated() {
    let (mut s, src, dir) = setup("copy-strict");
    let out = dir.join("copy.mp4");
    let plan = s.execute("export.plan", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(plan["executable"], true);
    assert!(!out.exists(), "the plan writes nothing");
    let r = s.execute("export.start", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(r["report"]["validation"]["result"], "PAYLOAD_BIT_EXACT: PASS");
    assert!(out.is_file());
    let v = s.execute("export.validate", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(v["passed"], true);
}

/// An MP4 source copies into Matroska through the same commands (SCE-001 P6.1), and the analysis offers it.
#[test]
fn an_mp4_source_is_copied_into_matroska_and_validated() {
    let (mut s, src, dir) = setup("copy-mp4-mkv");
    let a = s.execute("export.analyze", json!({"scope": "copy", "path": src.to_str().unwrap()})).unwrap();
    let mkv = a["targets"].as_array().unwrap().iter().find(|t| t["guarantee"] == "bit-exact" && t["container"] == "mkv").cloned().unwrap();
    assert_eq!(mkv["allowed"], true, "{mkv}");
    let out = dir.join("copy.mkv");
    let p = copy(&src, &out, json!({}));
    let r = s.execute("export.start", p.clone()).unwrap();
    assert_eq!(r["report"]["validation"]["result"], "PAYLOAD_BIT_EXACT: PASS");
    assert!(out.is_file());
    let v = s.execute("export.validate", p).unwrap();
    assert_eq!(v["passed"], true, "{v}");
}

#[test]
fn strict_copy_into_a_transport_stream_is_refused_without_a_file() {
    let (mut s, src, dir) = setup("copy-strict-ts");
    let out = dir.join("copy.ts");
    let plan = s.execute("export.plan", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(plan["executable"], false);
    assert_eq!(plan["blockers"][0]["code"], "COPY_PAYLOAD_MODIFICATION_REQUIRED");
    let e = s.execute("export.start", copy(&src, &out, json!({}))).unwrap_err().to_string();
    assert!(e.contains("COPY_PAYLOAD_MODIFICATION_REQUIRED"), "{e}");
    assert!(!out.exists());
}

#[test]
fn compatible_copy_writes_ts_and_m2ts_with_a_profile() {
    let (mut s, src, dir) = setup("copy-compatible");
    let ts = dir.join("copy.ts");
    let r = s.execute("export.start", copy(&src, &ts, json!({"guarantee": "compatible"}))).unwrap();
    assert_eq!(r["report"]["mode"], "stream_copy_compatible");
    assert_eq!(std::fs::metadata(&ts).unwrap().len() % 188, 0);
    let v = s.execute("export.validate", copy(&src, &ts, json!({"guarantee": "compatible"}))).unwrap();
    assert_eq!(v["passed"], true, "{v}");
    let m2ts = dir.join("copy.m2ts");
    let profile = json!({"output": "m2ts192", "mux": {"mode": "vbr"}, "serviceName": "News"});
    s.execute("export.start", copy(&src, &m2ts, json!({"guarantee": "compatible", "tsProfile": profile}))).unwrap();
    assert_eq!(std::fs::metadata(&m2ts).unwrap().len() % 192, 0);
}

#[test]
fn a_profile_that_contradicts_the_container_is_refused() {
    let (mut s, src, dir) = setup("copy-profile-clash");
    let e = s
        .execute("export.start", copy(&src, &dir.join("x.ts"), json!({"guarantee": "compatible", "tsProfile": {"output": "m2ts192"}})))
        .unwrap_err()
        .to_string();
    assert!(e.contains("tsProfile"), "{e}");
    assert!(!dir.join("x.ts").exists());
}

#[test]
fn validate_fails_a_tampered_copy() {
    let (mut s, src, dir) = setup("copy-tamper");
    let out = dir.join("copy.mp4");
    s.execute("export.start", copy(&src, &out, json!({}))).unwrap();
    let mut bytes = std::fs::read(&out).unwrap();
    // flip a byte inside the media data (the `mdat` payload follows its header)
    let at = bytes.windows(4).position(|w| w == b"mdat").unwrap() + 40;
    bytes[at] ^= 0xFF;
    std::fs::write(&out, bytes).unwrap();
    let v = s.execute("export.validate", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(v["passed"], false, "{v}");
    assert_eq!(v["code"], "COPY_STRICT_VALIDATION_FAILED");
}

#[test]
fn hostile_parameters_are_errors_not_panics() {
    let (mut s, src, dir) = setup("copy-hostile");
    let out = dir.join("o.mp4");
    for extra in [
        json!({"tracks": [99]}),
        json!({"tracks": "x"}),
        json!({"tracks": vec![0; 1000]}),
        json!({"container": "avi"}),
        json!({"guarantee": "maybe"}),
        json!({"tsProfile": {"mux": {"mode": "cbr", "muxRate": 0}}, "container": "ts", "guarantee": "compatible"}),
    ] {
        assert!(s.execute("export.start", copy(&src, &out, extra.clone())).is_err(), "accepted {extra}");
        let _ = s.execute("export.plan", copy(&src, &out, extra));
    }
    assert!(s.execute("export.start", copy(&src, &src, json!({}))).is_err(), "the output must not replace the source");
    let missing = dir.join("none.mp4");
    assert!(s.execute("export.start", copy(&missing, &out, json!({}))).is_err());
    assert!(s.execute("export.validate", copy(&src, &missing, json!({}))).is_err());
    assert!(s.execute("export.cancel", json!({"job": 99})).is_err());
    assert!(!out.exists());
}

#[test]
fn a_background_copy_is_a_job_that_can_be_cancelled() {
    let (mut s, src, dir) = setup("copy-job");
    let out = dir.join("job.mp4");
    let mut p = copy(&src, &out, json!({}));
    p["wait"] = json!(false);
    let r = s.execute("export.start", p).unwrap();
    let job = r["job"].as_u64().unwrap();
    s.execute("export.cancel", json!({"job": job})).unwrap();
    // the job settles either way: finished with a file, or cancelled with none
    for _ in 0..2000 {
        let list = s.execute("jobs.list", json!({})).unwrap();
        let j = list.as_array().unwrap().iter().find(|j| j["id"] == job).cloned().unwrap();
        if j["finished"] == true {
            if j["result"].get("error").is_some() {
                assert!(!out.exists(), "a cancelled copy leaves no file");
            } else {
                assert!(out.is_file());
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the copy job did not settle");
}

#[test]
fn validate_refuses_a_guarantee_the_container_cannot_have_and_the_source_itself() {
    let (mut s, src, dir) = setup("copy-validate-gate");
    let ts = dir.join("c.ts");
    s.execute("export.start", copy(&src, &ts, json!({"guarantee": "compatible"}))).unwrap();
    let e = s.execute("export.validate", copy(&src, &ts, json!({"guarantee": "bit-exact"}))).unwrap_err().to_string();
    assert!(e.contains("COPY_PAYLOAD_MODIFICATION_REQUIRED"), "{e}");
    assert!(s.execute("export.validate", copy(&src, &src, json!({}))).is_err(), "the source is not a copy of itself");
}

#[test]
fn an_explicit_track_list_is_checked_like_the_copy_checks_it() {
    let (mut s, src, dir) = setup("copy-tracks");
    let out = dir.join("t.mp4");
    for list in [json!([0, 0]), json!([7])] {
        assert!(s.execute("export.plan", copy(&src, &out, json!({"tracks": list.clone()}))).is_err(), "planned {list}");
        assert!(s.execute("export.start", copy(&src, &out, json!({"tracks": list}))).is_err());
    }
    assert_eq!(s.execute("export.plan", copy(&src, &out, json!({"tracks": [0]}))).unwrap()["executable"], true);
}

/// A 1 s H.264 + AAC Matroska file made by ffmpeg, or `None` without it.
fn mkv_source(name: &str) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let ffmpeg = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy")?;
    let args = ["-c:v", "libx264", "-c:a", "aac"];
    if !cfa4_testkit::fixture_encoders_or_skip("Matroska Stream Copy", &ffmpeg, &args) {
        return None;
    }
    let dir = crate::media_test_util::tmp_dir(name);
    let src = dir.join("clip.mkv");
    let st = std::process::Command::new(ffmpeg)
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=128x96:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "1",
        ])
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&src)
        .stdin(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    Some((src, dir))
}

#[test]
fn a_matroska_source_is_analysed_planned_copied_and_validated() {
    let Some((src, dir)) = mkv_source("copy-mkv") else { return };
    let mut s = Session::default();
    let r = s.execute("export.analyze", json!({"scope": "copy", "path": src.to_str().unwrap()})).unwrap();
    assert_eq!(r["tracks"][0]["kind"], "video");
    assert_eq!(r["tracks"][1]["kind"], "audio");
    let target = |g: &str, c: &str| r["targets"].as_array().unwrap().iter().find(|t| t["guarantee"] == g && t["container"] == c).cloned().unwrap();
    assert_eq!(target("bit-exact", "mkv")["allowed"], true);
    // H.264 and AAC are not WebM codecs; the cross-container copy is Smart Cut's; Compatible reads MP4
    assert_eq!(target("bit-exact", "webm")["allowed"], false);
    assert_eq!(target("bit-exact", "mp4")["allowed"], false);
    assert!(target("bit-exact", "mp4")["reason"].as_str().unwrap().contains("Smart Cut"));
    assert_eq!(target("compatible", "mkv")["allowed"], false);

    // the matrix answers for the selected tracks: a bad selection refuses every target
    let bad = s.execute("export.analyze", json!({"scope": "copy", "path": src.to_str().unwrap(), "tracks": [7]})).unwrap();
    let row = bad["targets"].as_array().unwrap().iter().find(|t| t["guarantee"] == "bit-exact" && t["container"] == "mkv").unwrap();
    assert_eq!(row["allowed"], false);
    let one = s.execute("export.analyze", json!({"scope": "copy", "path": src.to_str().unwrap(), "tracks": [1]})).unwrap();
    assert!(one["targets"].as_array().unwrap().iter().any(|t| t["guarantee"] == "bit-exact" && t["container"] == "mkv" && t["allowed"] == true));

    let out = dir.join("copy.mkv");
    let plan = s.execute("export.plan", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(plan["executable"], true);
    assert_eq!(plan["tracks"], json!([0, 1]));
    assert!(!out.exists(), "the plan writes nothing");
    let r = s.execute("export.start", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(r["report"]["validation"]["result"], "PAYLOAD_BIT_EXACT: PASS");
    assert_eq!(r["report"]["container"], "matroska");
    assert!(out.is_file());
    let v = s.execute("export.validate", copy(&src, &out, json!({}))).unwrap();
    assert_eq!(v["passed"], true);

    // an audio-only selection, and a refusal that writes no file
    let audio = dir.join("audio.mkv");
    let r = s.execute("export.start", copy(&src, &audio, json!({"tracks": [1]}))).unwrap();
    assert_eq!(r["report"]["tracks"].as_array().unwrap().len(), 1);
    let webm = dir.join("copy.webm");
    let plan = s.execute("export.plan", copy(&src, &webm, json!({}))).unwrap();
    assert_eq!(plan["executable"], false);
    assert_eq!(plan["blockers"][0]["code"], "COPY_CONTAINER_UNSUPPORTED");
    let e = s.execute("export.start", copy(&src, &webm, json!({}))).unwrap_err().to_string();
    assert!(e.contains("COPY_CONTAINER_UNSUPPORTED"), "{e}");
    assert!(!webm.exists());
}

#[test]
fn validate_fails_a_tampered_matroska_copy() {
    let Some((src, dir)) = mkv_source("copy-mkv-tamper") else { return };
    let mut s = Session::default();
    let out = dir.join("copy.mkv");
    s.execute("export.start", copy(&src, &out, json!({}))).unwrap();
    let mut bytes = std::fs::read(&out).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 0xFF;
    std::fs::write(&out, bytes).unwrap();
    let v = s.execute("export.validate", copy(&src, &out, json!({})));
    // either the damage is read as a changed payload (a failed check) or the file no longer opens (an error)
    if let Ok(v) = v {
        assert_eq!(v["passed"], false);
    }
}

/// TASK-CONTROL-CENTER T1: a background Stream Copy waits for its turn.
#[test]
fn a_stream_copy_waits_for_the_task_queue() {
    let (mut s, src, dir) = setup("copy-queued");
    let mut p = copy(&src, &dir.join("q.mp4"), json!({}));
    p["wait"] = json!(false);
    crate::background::starved::waits_cancels_and_runs(&mut s, "export.start", p);
}
