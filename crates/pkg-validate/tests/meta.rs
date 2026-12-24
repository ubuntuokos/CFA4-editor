//! PV-3: the metadata and subtitle rules (`PKG.META.*`, `PKG.SUB.*`) against a real, measurable
//! master (a small MP4 written in memory by CFA4's own encoders). Every rule has a matching and a
//! deviating fixture; whatever cannot be compared is `UNCHECKED`, never `PASS`.

#[path = "../../qc/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::PathBuf;

use cfa4_pkg_validate::rules::*;
use cfa4_pkg_validate::{MetaSpec, PackageProfile, Status, ValidationControl, ValidationReport, ValidationRequest, validate};
use cfa4_time::TICKS_PER_SECOND;

const META_RULES: [&str; 6] = [META_PRESENT, META_MASTER, META_DURATION, META_RESOLUTION, META_FRAME_RATE, META_AUDIO];
const SUB_RULES: [&str; 4] = [SUB_PRESENT, SUB_FORMAT, SUB_DURATION, SUB_LANGUAGE];

struct Pkg(PathBuf);

impl Pkg {
    fn new(tag: &str) -> Pkg {
        let d = std::env::temp_dir().join(format!("cfa4-pkgv-meta-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Pkg(d)
    }
    fn put(&self, rel: &str, data: &[u8]) {
        fs::write(self.0.join(rel), data).unwrap();
    }
    fn run(&self) -> ValidationReport {
        let mut p = PackageProfile::builtin("broadcast-master-archive").unwrap();
        p.qc = None; // these tests are about the metadata only
        validate(&ValidationRequest::new(&self.0, p), &ValidationControl::new()).unwrap()
    }
}

impl Drop for Pkg {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn status_of(r: &ValidationReport, rule: &str) -> Status {
    r.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).max().unwrap_or(Status::Unchecked)
}

fn meta_json(duration_ticks: i64, width: u32, height: u32, fps: u32, audio: &str, subtitles: &str) -> String {
    format!(
        r#"{{"format":"cfa4-pkg-meta/1","master":"show.mov","duration":{{"ticks":{duration_ticks}}},"width":{width},"height":{height},"frame_rate":{{"num":{fps},"den":1}},"audio":{audio},"subtitles":{subtitles}}}"#
    )
}

const SRT: &str = "1\n00:00:00,000 --> 00:00:00,800\nHello\n\n2\n00:00:00,800 --> 00:00:01,000\nWorld\n";

/// A one-second 64x64 24 fps MP4 with a stereo track, and metadata that tells the truth.
fn good(tag: &str) -> Pkg {
    let p = Pkg::new(tag);
    p.put("show.mov", &common::mp4(&common::Spec::default()));
    p.put(
        "show.cfa4meta.json",
        meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, r#"[{"file":"show.en.srt","language":"en","format":"srt"}]"#).as_bytes(),
    );
    p.put("show.en.srt", SRT.as_bytes());
    p
}

fn rewrite(p: &Pkg, json: String) {
    p.put("show.cfa4meta.json", json.as_bytes());
}

#[test]
fn truthful_metadata_and_subtitles_pass() {
    let r = good("good").run();
    for rule in META_RULES.iter().chain(SUB_RULES.iter()) {
        assert_eq!(status_of(&r, rule), Status::Pass, "{rule}: {:#?}", r.findings.iter().filter(|f| f.rule == *rule).collect::<Vec<_>>());
    }
}

#[test]
fn a_different_duration_fails_but_one_frame_is_tolerated() {
    let p = good("dur");
    rewrite(&p, meta_json(TICKS_PER_SECOND * 2, 64, 64, 24, r#"[{"channels":2}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_DURATION), Status::Fail);
    // one frame off is inside the profile's tolerance, two frames are not
    let frame = TICKS_PER_SECOND / 24;
    rewrite(&p, meta_json(TICKS_PER_SECOND + frame, 64, 64, 24, r#"[{"channels":2}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_DURATION), Status::Pass);
    rewrite(&p, meta_json(TICKS_PER_SECOND + 2 * frame, 64, 64, 24, r#"[{"channels":2}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_DURATION), Status::Fail);
}

#[test]
fn a_different_resolution_fails() {
    let p = good("res");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 1920, 1080, 24, r#"[{"channels":2}]"#, "[]"));
    let r = p.run();
    assert_eq!(status_of(&r, META_RESOLUTION), Status::Fail);
    assert_ne!(r.verdict, cfa4_pkg_validate::Verdict::Pass);
}

#[test]
fn a_different_frame_rate_fails_and_an_equal_fraction_passes() {
    let p = good("fps");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 25, r#"[{"channels":2}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_FRAME_RATE), Status::Fail);
    // 48/2 is the same rate as 24/1
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, "[]").replace(r#""num":24,"den":1"#, r#""num":48,"den":2"#));
    assert_eq!(status_of(&p.run(), META_FRAME_RATE), Status::Pass);
    // a zero denominator is never a rate
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, "[]").replace(r#""num":24,"den":1"#, r#""num":24,"den":0"#));
    assert_eq!(status_of(&p.run(), META_FRAME_RATE), Status::Fail);
}

#[test]
fn other_audio_streams_fail() {
    let p = good("aud");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":6}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_AUDIO), Status::Fail);
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2},{"channels":2}]"#, "[]"));
    assert_eq!(status_of(&p.run(), META_AUDIO), Status::Fail);
}

#[test]
fn a_missing_or_double_or_broken_metadata_file_fails_and_leaves_the_rest_unchecked() {
    let p = good("miss");
    fs::remove_file(p.0.join("show.cfa4meta.json")).unwrap();
    let r = p.run();
    assert_eq!(status_of(&r, META_PRESENT), Status::Fail);
    for rule in [META_MASTER, META_DURATION, META_RESOLUTION, META_FRAME_RATE, META_AUDIO] {
        assert_eq!(status_of(&r, rule), Status::Unchecked, "{rule}");
    }
    let p = good("dbl");
    p.put("other.cfa4meta.json", b"{}");
    assert_eq!(status_of(&p.run(), META_PRESENT), Status::Fail);
    let p = good("bad");
    p.put("show.cfa4meta.json", b"{ not json");
    let r = p.run();
    assert_eq!(status_of(&r, META_PRESENT), Status::Fail);
    assert_eq!(status_of(&r, META_DURATION), Status::Unchecked);
    // an unknown field and a wrong format tag are refused as well
    let p = good("unk");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, "[]", "[]").replace(r#""width""#, r#""extra":1,"width""#));
    assert_eq!(status_of(&p.run(), META_PRESENT), Status::Fail);
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, "[]", "[]").replace("cfa4-pkg-meta/1", "cfa4-pkg-meta/9"));
    assert_eq!(status_of(&p.run(), META_PRESENT), Status::Fail);
}

#[test]
fn a_master_that_is_not_in_the_package_fails_and_one_that_cannot_be_measured_is_unchecked() {
    let p = good("nomaster");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, "[]", "[]").replace("show.mov", "gone.mov"));
    let r = p.run();
    assert_eq!(status_of(&r, META_MASTER), Status::Fail);
    assert_eq!(status_of(&r, META_DURATION), Status::Unchecked);
    // a path that leaves the package is not a file of it
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, "[]", "[]").replace("show.mov", "../show.mov"));
    assert_eq!(status_of(&p.run(), META_MASTER), Status::Fail);
    // junk bytes are a file, but there is nothing to measure
    let p = good("junk");
    p.put("show.mov", b"this is not a media file at all");
    let r = p.run();
    assert_eq!(status_of(&r, META_MASTER), Status::Pass);
    for rule in [META_DURATION, META_RESOLUTION, META_FRAME_RATE, META_AUDIO] {
        assert_eq!(status_of(&r, rule), Status::Unchecked, "{rule}");
    }
}

#[test]
fn subtitle_rules_catch_each_deviation() {
    let subs = |file: &str, lang: &str, fmt: &str| format!(r#"[{{"file":"{file}","language":"{lang}","format":"{fmt}"}}]"#);
    // a declared file that is not in the package
    let p = good("sub-missing");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, &subs("no.srt", "en", "srt")));
    let r = p.run();
    assert_eq!(status_of(&r, SUB_PRESENT), Status::Fail);
    assert_eq!(status_of(&r, SUB_FORMAT), Status::Unchecked);
    // an empty file
    let p = good("sub-empty");
    p.put("show.en.srt", b"");
    assert_eq!(status_of(&p.run(), SUB_PRESENT), Status::Fail);
    // not a subtitle at all
    let p = good("sub-junk");
    p.put("show.en.srt", b"\x00\x01\x02 nothing like a subtitle");
    assert_eq!(status_of(&p.run(), SUB_FORMAT), Status::Fail);
    // the declared format differs from what the file is
    let p = good("sub-format");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, &subs("show.en.srt", "en", "webvtt")));
    assert_eq!(status_of(&p.run(), SUB_FORMAT), Status::Fail);
    // a cue that runs past the end of the one-second master
    let p = good("sub-long");
    p.put("show.en.srt", b"1\n00:00:00,000 --> 00:00:05,000\nToo long\n");
    assert_eq!(status_of(&p.run(), SUB_DURATION), Status::Fail);
    // bad language codes, and the same language twice
    let p = good("sub-lang");
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, &subs("show.en.srt", "english!", "srt")));
    assert_eq!(status_of(&p.run(), SUB_LANGUAGE), Status::Fail);
    let two = r#"[{"file":"show.en.srt","language":"en-GB","format":"srt"},{"file":"show.en.srt","language":"en-gb","format":"srt"}]"#;
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, two));
    assert_eq!(status_of(&p.run(), SUB_LANGUAGE), Status::Fail);
    // none declared: not applicable
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, r#"[{"channels":2}]"#, "[]"));
    let r = p.run();
    for rule in SUB_RULES {
        assert_eq!(status_of(&r, rule), Status::NotApplicable, "{rule}");
    }
}

#[test]
fn a_profile_without_a_metadata_spec_is_not_applicable() {
    let p = good("nometa");
    let mut prof = PackageProfile::builtin("broadcast-master-archive").unwrap();
    prof.qc = None;
    prof.meta = None;
    let r = validate(&ValidationRequest::new(&p.0, prof), &ValidationControl::new()).unwrap();
    for rule in META_RULES.iter().chain(SUB_RULES.iter()) {
        assert_eq!(status_of(&r, rule), Status::NotApplicable, "{rule}");
    }
}

#[test]
fn a_hostile_declaration_never_panics() {
    let p = good("hostile");
    // huge and negative numbers, zero denominators, many subtitles
    let json = meta_json(i64::MIN, u32::MAX, 0, 24, r#"[{"channels":4294967295}]"#, "[]")
        .replace(r#""num":24,"den":1"#, &format!(r#""num":{},"den":{}"#, i64::MIN, i64::MAX));
    rewrite(&p, json);
    let r = p.run();
    for rule in [META_DURATION, META_RESOLUTION, META_FRAME_RATE, META_AUDIO] {
        assert_eq!(status_of(&r, rule), Status::Fail, "{rule}");
    }
    let many: Vec<String> = (0..500).map(|i| format!(r#"{{"file":"s{i}.srt","language":"en"}}"#)).collect();
    rewrite(&p, meta_json(TICKS_PER_SECOND, 64, 64, 24, "[]", &format!("[{}]", many.join(","))));
    let r = p.run();
    assert_eq!(status_of(&r, SUB_PRESENT), Status::Fail);
}

#[test]
fn the_profile_round_trips_with_its_metadata_spec() {
    let p = PackageProfile::builtin("broadcast-master-archive").unwrap();
    assert_eq!(p.version, 3);
    let back = PackageProfile::from_json(&p.to_json()).unwrap();
    assert_eq!(back, p);
    assert_eq!(back.meta, Some(MetaSpec { file: "*.cfa4meta.json".into(), tolerance_frames: 1 }));
}
