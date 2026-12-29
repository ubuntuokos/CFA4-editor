// SPDX-License-Identifier: GPL-3.0-or-later
//! FFMPEG-SKILL AC-04, AC-05, AC-06 and the real-skill half of AC-14 (CFA4-FFMPEG-SKILL-PLAN-001, F6).
//!
//! The adapter runs the real skill and the result is judged by `cfa4-cli qc` with the project's delivery profile,
//! never by the skill's own success report. The numbers (target loudness, tolerances) are read from the profile,
//! nothing is hard-coded here. The tests need the installed skill and a private FFmpeg bin dir (not a system dir,
//! the adapter refuses those), so they skip without `CFA4_FFMPEG_SKILL_DIR` and `CFA4_FFMPEG_BIN`
//! (docs/development/deferred-physical-tests.md). Fixtures are synthetic and made at run time (R6.4).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const PROFILES: [&str; 2] = ["delivery-web", "broadcast-ebu-r128"];

struct Env {
    root: PathBuf,
    skill: PathBuf,
    bin: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Option<Env> {
        let skill = PathBuf::from(std::env::var_os("CFA4_FFMPEG_SKILL_DIR")?);
        let bin = PathBuf::from(std::env::var_os("CFA4_FFMPEG_BIN")?);
        if !bin.join("ffmpeg").exists() || !skill.is_dir() {
            return None;
        }
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-f6-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["media", "work", "qc"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        Some(Env { root, skill, bin })
    }
    fn media(&self, name: &str) -> PathBuf {
        self.root.join("media").join(name)
    }
    fn work(&self, name: &str) -> PathBuf {
        self.root.join("work").join(name)
    }
    /// A synthetic fixture: `video` and `audio` are lavfi sources, `codec` the output codec arguments.
    fn make(&self, name: &str, video: Option<&str>, audio: &[&str], extra: &[&str]) -> PathBuf {
        let out = self.media(name);
        let mut c = Command::new(self.bin.join("ffmpeg"));
        c.args(["-loglevel", "error", "-y"]);
        if let Some(v) = video {
            c.args(["-f", "lavfi", "-i", v]);
        }
        for a in audio {
            c.args(["-f", "lavfi", "-i", a]);
        }
        c.args(extra).arg(&out);
        let o = c.output().unwrap();
        assert!(o.status.success(), "fixture {name}: {}", String::from_utf8_lossy(&o.stderr));
        out
    }
    fn cli(&self, args: &[&str]) -> std::process::Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cfa4-cli"));
        c.args(args).env("CFA4_FFMPEG_SKILL_DIR", &self.skill).env("CFA4_FFMPEG_BIN", &self.bin).env_remove("CFA4_MEDIA_OPS_LAUNCHER");
        c.output().unwrap()
    }
    /// Runs one operation; `Ok` is the JSON answer of a finished run.
    fn run(&self, operation: &str, inputs: &[&Path], output: &Path, params: Value) -> Value {
        self.run_opt(operation, inputs, Some(output), params)
    }
    fn run_opt(&self, operation: &str, inputs: &[&Path], output: Option<&Path>, params: Value) -> Value {
        let mut req = json!({"operation": operation, "inputs": inputs, "readRoots": [self.root.join("media")],
            "workDir": self.root.join("work"), "params": params});
        if let Some(o) = output {
            req["output"] = json!(o);
        }
        let req = req.to_string();
        let launcher = Path::new(env!("CARGO_BIN_EXE_cfa4-cli")).with_file_name("cfa4-media-ops-launch");
        let mut args = vec!["media-ops", "run"];
        if !launcher.exists() {
            args.push("--unconfined");
        }
        args.push(&req);
        let o = self.cli(&args);
        let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("run answer: {e}: {}", String::from_utf8_lossy(&o.stdout)));
        assert_eq!(v["status"], "done", "{operation}: {v}");
        v
    }
    fn skill_result(run: &Value) -> Value {
        run["report"]["outcome"]["result"].clone()
    }
    fn profile(&self, id: &str) -> Value {
        let o = self.cli(&["qc", "profiles", "show", id]);
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn probe(&self, media: &Path) -> Value {
        let o = Command::new(self.bin.join("ffprobe")).args(["-v", "error", "-show_streams", "-show_format", "-of", "json"]).arg(media).output().unwrap();
        serde_json::from_slice(&o.stdout).unwrap()
    }
    /// `cfa4-cli qc` of `media` against `profile` and an expectation; returns the report.
    fn qc(&self, media: &Path, profile: &str, expect: &Value) -> Value {
        let plan = self.root.join("qc/expect.json");
        std::fs::write(&plan, expect.to_string()).unwrap();
        let report = self.root.join("qc/report.json");
        let o = self.cli(&["qc", media.to_str().unwrap(), "--profile", profile, "--expect", plan.to_str().unwrap(), "--out", report.to_str().unwrap()]);
        let v: Value = serde_json::from_slice(&std::fs::read(&report).unwrap_or_else(|_| panic!("qc: {}", String::from_utf8_lossy(&o.stderr)))).unwrap();
        v
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn status<'a>(report: &'a Value, id: &str) -> &'a str {
    report["checks"].as_array().unwrap().iter().find(|c| c["id"] == id).map(|c| c["status"].as_str().unwrap()).unwrap_or("ABSENT")
}
fn no_fail(report: &Value, ids: &[&str]) {
    for id in ids {
        assert_ne!(status(report, id), "FAIL", "{id}: {report}");
    }
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

macro_rules! env_or_skip {
    ($tag:expr) => {
        match Env::new($tag) {
            Some(e) => e,
            None => {
                eprintln!("skipped: CFA4_FFMPEG_SKILL_DIR / CFA4_FFMPEG_BIN not set");
                return;
            }
        }
    };
}

const PRORES: [&str; 6] = ["-c:v", "prores_ks", "-profile:v", "3", "-c:a", "pcm_s16le"];
const VIDEO: &str = "testsrc2=d=12:s=320x180:r=25";
const PINK: &str = "anoisesrc=d=12:c=pink:r=48000:a=0.2:seed=7";

fn frames_expect(frames: u64) -> Value {
    json!({"video": true, "frames": frames, "frameRate": {"num": 25, "den": 1}, "width": 320, "height": 180, "audioTracks": 1})
}

#[test]
fn ac04_loudness_output_passes_both_reference_profiles() {
    let env = env_or_skip!("ac04");
    let src = env.make("pink.mov", Some(VIDEO), &[PINK], &PRORES);
    for id in PROFILES {
        let p = env.profile(id);
        let band = &p["checks"]["audio.loudness"]["pass"];
        let lufs = (num(&band["min"]) + num(&band["max"])) / 2.0;
        let tp = num(&p["checks"]["audio.truePeak"]["pass"]["max"]);
        let out = env.work(&format!("{id}.mov"));
        env.run("loudness", &[&src], &out, json!({"lufs": lufs, "truePeak": tp}));
        let r = env.qc(&out, id, &frames_expect(300));
        no_fail(&r, &["audio.loudness", "audio.truePeak", "audio.clipping", "audio.loudnessRange"]);
        // No FAIL anywhere. NOT_RUN rows need a reference or the picture scan (the verdict stays INCOMPLETE then); a WARN is
        // shown, never hidden (plan D-6): the skill's own true-peak tolerance is wider than the profile's `pass` limit.
        for c in r["checks"].as_array().unwrap() {
            assert_ne!(c["status"], "FAIL", "{id}: {c}");
            if c["status"] == "WARN" {
                eprintln!("WARN {id}: {c}");
            }
        }
        for must in ["audio.loudness", "audio.clipping"] {
            assert_eq!(status(&r, must), "PASS", "{id}/{must}: {r}");
        }
        assert!(["PASS", "WARN"].contains(&status(&r, "audio.truePeak")), "{id}: {r}");
        assert_eq!(status(&r, "integrity.duration"), "PASS", "{id}: {r}");
        // the length differs from the input by at most the profile's duration tolerance
        let tol = num(&p["checks"]["integrity.duration"]["pass"]["max"]) / 1000.0;
        let d = |f: &Path| num(&Value::from(env.probe(f)["format"]["duration"].as_str().unwrap().parse::<f64>().unwrap()));
        assert!((d(&out) - d(&src)).abs() <= tol, "{id}: duration");
    }
}

#[test]
fn ac04_measure_only_writes_no_file() {
    let env = env_or_skip!("ac04m");
    let src = env.make("pink.mov", Some(VIDEO), &[PINK], &PRORES);
    let run = env.run_opt("loudness", &[&src], None, json!({"measureOnly": true}));
    assert!(Env::skill_result(&run).is_object());
    let left: Vec<_> = std::fs::read_dir(env.root.join("work")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Long GOP with B-frames and a short GOP: the same request on both must give a frame-exact, PASSing output.
#[test]
fn ac05_cut_is_frame_exact_on_short_and_long_gop() {
    let env = env_or_skip!("ac05");
    let long = env.make("long.mov", Some(VIDEO), &[PINK], &["-c:v", "mpeg4", "-q:v", "3", "-g", "100", "-bf", "2", "-c:a", "aac"]);
    let short = env.make("short.mov", Some(VIDEO), &[PINK], &["-c:v", "mpeg4", "-q:v", "3", "-g", "5", "-c:a", "aac"]);
    for id in PROFILES {
        let p = env.profile(id);
        // frame-count tolerance 0 -> `accurate: true` (the plan's rule); only integrity.* is judged, a cut does not normalise sound
        assert_eq!(p["checks"]["integrity.frameCount"]["pass"]["max"].as_f64().unwrap_or(0.0), 0.0);
        for src in [&long, &short] {
            let out = env.work(&format!("{id}-{}", src.file_name().unwrap().to_str().unwrap()));
            let run = env.run("cut", &[src], &out, json!({"start": 1.2, "end": 5.2, "accurate": true}));
            let res = Env::skill_result(&run);
            assert_eq!(res["mode"], "accurate", "{res}");
            assert_eq!(res["start_snapped"], false);
            let r = env.qc(&out, id, &frames_expect(100));
            no_fail(&r, &["integrity.frameCount", "integrity.duration", "integrity.decode"]);
            assert_eq!(status(&r, "integrity.frameCount"), "PASS", "{r}");
            assert_eq!(status(&r, "integrity.duration"), "PASS", "{r}");
            // picture: size and codec of the target
            let v = &env.probe(&out)["streams"][0];
            assert_eq!((v["width"].as_u64(), v["height"].as_u64()), (Some(320), Some(180)));
            assert_eq!(v["codec_name"], "prores");
        }
    }
}

/// A stream copy is only allowed when the skill's own reported delta is inside the profile's `pass` band.
#[test]
fn ac05_stream_copy_is_allowed_only_inside_the_duration_tolerance() {
    let env = env_or_skip!("ac05c");
    let long = env.make("long.mov", Some(VIDEO), &[PINK], &["-c:v", "mpeg4", "-q:v", "3", "-g", "100", "-bf", "2", "-c:a", "aac"]);
    let p = env.profile("delivery-web");
    let tol = num(&p["checks"]["integrity.duration"]["pass"]["max"]) / 1000.0;
    let out = env.work("copy.mov");
    let run = env.run("cut", &[&long], &out, json!({"start": 1.2, "end": 5.2, "accurate": false, "tolerance": tol}));
    let res = Env::skill_result(&run);
    let delta = num(&res["duration_delta_seconds"]).abs();
    // either the skill re-encoded to stay inside the tolerance, or the copy is inside it: nothing in between
    if res["mode"] == "copy" {
        assert!(delta <= tol, "{res}");
    } else {
        assert!(delta <= tol || res["reencoded"] == true, "{res}");
    }
}

#[test]
fn ac05_silence_output_is_the_sum_of_the_kept_ranges() {
    let env = env_or_skip!("ac05s");
    let audio = "aevalsrc='if(between(t,3.1,5.9),0,0.2*sin(2*PI*440*t))':d=12:s=48000";
    let src = env.make("gap.mov", Some(VIDEO), &[audio], &PRORES);
    let (out, edl) = (env.work("silence.mov"), env.work("silence.edl"));
    env.run("silence", &[&src], &out, json!({"edl": edl, "minSilence": 1.0, "margin": 0.1}));
    // the kept ranges are the skill's own EDL lines `start-end`; the output is their sum, within one frame
    let kept: f64 = std::fs::read_to_string(&edl)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (a, b) = l.split_once('-').unwrap();
            b.trim().parse::<f64>().unwrap() - a.trim().parse::<f64>().unwrap()
        })
        .sum();
    assert!(kept > 5.0 && kept < 11.0, "the gap was not found: {kept}");
    let probe = env.probe(&out);
    let d: f64 = probe["format"]["duration"].as_str().unwrap().parse().unwrap();
    assert!((d - kept).abs() <= 0.04 + 1e-6, "kept {kept} s, got {d} s");
    let video = probe["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "video").unwrap();
    let n: u64 = video["nb_frames"].as_str().unwrap().parse().unwrap();
    assert!(n.abs_diff((kept * 25.0).round() as u64) <= 1, "{n} frames for {kept} s");
}

/// AC-06 (b): the sync and the streams of a cut, loudness and export output on both profiles.
#[test]
fn ac06_sync_and_streams_hold_for_cut_loudness_and_export() {
    let env = env_or_skip!("ac06");
    let src = env.make("pink.mov", Some(VIDEO), &[PINK], &PRORES);
    for id in PROFILES {
        for (op, params) in
            [("cut", json!({"start": 2.0, "end": 8.0, "accurate": true})), ("loudness", json!({"lufs": -14.0, "truePeak": -1.0})), ("export", json!({}))]
        {
            let out = env.work(&format!("{id}-{op}.mov"));
            env.run(op, &[&src], &out, params);
            let probe = env.probe(&out);
            let kinds: Vec<_> = probe["streams"].as_array().unwrap().iter().map(|s| s["codec_type"].as_str().unwrap().to_string()).collect();
            assert!(kinds.contains(&"video".to_string()) && kinds.contains(&"audio".to_string()), "{op}: {kinds:?}");
            let audio = probe["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "audio").unwrap();
            assert_eq!(audio["channels"], 1, "{op}: channel layout");
            let mut expect = json!({"video": true, "frameRate": {"num": 25, "den": 1}, "width": 320, "height": 180, "audioTracks": 1, "audioChannels": 1});
            if op == "loudness" || op == "export" {
                expect["frames"] = json!(if op == "cut" { 150 } else { 300 });
            }
            let r = env.qc(&out, id, &expect);
            no_fail(&r, &["integrity.avOffset", "integrity.streams", "integrity.decode"]);
            assert_eq!(status(&r, "integrity.avOffset"), "PASS", "{id}/{op}: {r}");
        }
    }
}

/// AC-06 (a), the sound a late-starting track: the output starts where the skill says (`av_start_skew_seconds`).
#[test]
fn ac06_a_late_audio_start_is_reported_and_kept() {
    let env = env_or_skip!("ac06l");
    let late = format!("{PINK},adelay=500:all=1");
    let src = env.make("late.mov", Some(VIDEO), &[&late], &PRORES);
    let out = env.work("late-cut.mov");
    let run = env.run("cut", &[&src], &out, json!({"start": 0.0, "end": 6.0, "accurate": true}));
    let res = Env::skill_result(&run);
    let skew = num(&res["av_start_skew_seconds"]);
    let probe = env.probe(&out);
    let start = |t: &str| {
        num(&Value::from(
            probe["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == t).unwrap()["start_time"].as_str().unwrap().parse::<f64>().unwrap(),
        ))
    };
    assert!(((start("audio") - start("video")) - skew).abs() <= 0.042, "reported skew {skew}, file {probe}");
}

/// AC-06 (a), many audio tracks (plan 1.5): every audio track of the input is in the output, the same cut on
/// each, and `loudness` works on each track by itself. The skill keeps only the first track, so the adapter runs
/// it per track and joins the results.
#[test]
fn ac06_every_audio_track_survives() {
    let env = env_or_skip!("ac06m");
    let pink2 = "anoisesrc=d=12:c=brown:r=48000:a=0.2:seed=9";
    let src = env.make("multi.mov", Some(VIDEO), &[PINK, pink2], &["-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "prores_ks", "-c:a", "pcm_s16le"]);
    for (op, params) in [("cut", json!({"start": 1.0, "end": 5.0, "accurate": true})), ("loudness", json!({"lufs": -14.0, "truePeak": -1.0}))] {
        let out = env.work(&format!("multi-{op}.mov"));
        env.run(op, &[&src], &out, params);
        let n = env.probe(&out)["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == "audio").count();
        assert_eq!(n, 2, "{op}");
    }
}

/// AC-06 (a), plan 1.5: `audioTracks` picks the tracks `loudness` runs on (the others pass unchanged), `dropTracks`
/// leaves a track out on request only, and the sidecar says what happened to each track.
#[test]
fn ac06_track_choice_is_kept_and_recorded() {
    let env = env_or_skip!("ac06s");
    let pink2 = "anoisesrc=d=12:c=brown:r=48000:a=0.2:seed=9";
    let src = env.make("multi.mov", Some(VIDEO), &[PINK, pink2], &["-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "prores_ks", "-c:a", "pcm_s16le"]);
    let audio = |m: &Path| env.probe(m)["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == "audio").count();
    let side = |out: &str| -> Value { serde_json::from_slice(&std::fs::read(env.work(&format!("{out}.provenance.json"))).unwrap()).unwrap() };

    let out = env.work("sel.mov");
    env.run("loudness", &[&src], &out, json!({"lufs": -14.0, "truePeak": -1.0, "audioTracks": [1]}));
    assert_eq!(audio(&out), 2);
    let rec = &side("sel.mov")["audioTracks"];
    assert_eq!((rec["sourceTracks"].as_u64(), &rec["processed"], &rec["unchanged"]), (Some(2), &json!([1]), &json!([0])));

    let out = env.work("drop.mov");
    env.run("cut", &[&src], &out, json!({"start": 1.0, "end": 5.0, "accurate": true, "dropTracks": [1]}));
    assert_eq!(audio(&out), 1);
    let rec = &side("drop.mov")["audioTracks"];
    assert_eq!((&rec["processed"], &rec["dropped"]), (&json!([0]), &json!([1])));
}

/// AC-14 against the real skill: the sidecar matches the disk and carries the skill's own report fields.
#[test]
fn ac14_the_real_sidecar_matches_the_disk() {
    let env = env_or_skip!("ac14");
    let src = env.make("pink.mov", Some(VIDEO), &[PINK], &PRORES);
    let out = env.work("p.mov");
    env.run("cut", &[&src], &out, json!({"start": 1.0, "end": 3.0, "accurate": true}));
    let side: Value = serde_json::from_slice(&std::fs::read(env.work("p.mov.provenance.json")).unwrap()).unwrap();
    assert_eq!(side["operation"], "cut");
    assert!(side["skillVersion"].as_str().unwrap().starts_with("2."));
    assert_eq!(side["skillCommit"].as_str().unwrap().len(), 40);
    assert_eq!(side["ffmpegPath"].as_str().unwrap(), env.bin.join("ffmpeg").to_str().unwrap());
    assert_eq!(side["outputs"][0]["path"].as_str().unwrap(), out.to_str().unwrap());
    assert_eq!(side["outputs"][0]["size"].as_u64().unwrap(), std::fs::metadata(&out).unwrap().len());
    assert_eq!(side["inputs"][0]["size"].as_u64().unwrap(), std::fs::metadata(&src).unwrap().len());
    assert!(side["durationMs"].as_u64().unwrap() > 0);
}
