// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Reject;
use crate::catalog::{self, OPERATIONS};
use crate::plan;
use crate::request::Request;
use crate::runtime::{self, Runtime};

/// A fresh canonical directory under the system temp dir (removed on drop).
struct Dir(PathBuf);
impl Dir {
    fn new(tag: &str) -> Dir {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let p = base.join(format!("cfa4-media-ops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
    fn file(&self, name: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, b"x").unwrap();
        p
    }
    fn s(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn rt() -> Runtime {
    Runtime { skill_dir: "/skill".into(), ffmpeg_bin: "/opt/cfa4/ffmpeg/bin".into(), python: "/usr/bin/python3".into(), min_ffmpeg: (4, 2, 0) }
}

fn request(v: serde_json::Value) -> Request {
    Request::parse(&v.to_string()).unwrap()
}

/// A work dir with `in.mkv` inside and a separate media dir with `clip.mov`.
fn setup(tag: &str) -> (Dir, Dir) {
    let work = Dir::new(&format!("{tag}-w"));
    let media = Dir::new(&format!("{tag}-m"));
    media.file("clip.mov");
    (work, media)
}

fn base(work: &Dir, media: &Dir, op: &str) -> serde_json::Value {
    json!({"operation": op, "inputs": [media.s("clip.mov")], "readRoots": [media.0.display().to_string()], "workDir": work.0.display().to_string()})
}

fn rejected(r: Result<plan::Plan, Reject>) -> Reject {
    r.expect_err("must be rejected")
}

#[test]
fn catalog_is_the_nine_operations_without_proxy_or_render() {
    let names: Vec<&str> = OPERATIONS.iter().map(|o| o.name).collect();
    assert_eq!(names, ["probe", "check", "scenes", "cropdetect", "look", "loudness", "cut", "silence", "export"]);
    for banned in ["proxy", "render", "batch", "caption", "verify"] {
        assert!(catalog::find(banned).is_none());
    }
    for o in OPERATIONS {
        let mut keys: Vec<&str> = o.params.iter().map(|p| p.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), o.params.len(), "{}: duplicate key", o.name);
        for p in o.params {
            assert!(p.flag.starts_with("--"), "{}.{}", o.name, p.key);
            for banned in ["--transcribe", "--model", "--engine", "--words", "--hw", "--no-hw", "--overwrite", "--plan", "--json", "--timeout", "--dry-run"] {
                assert_ne!(p.flag, banned, "{}.{} exposes {banned}", o.name, p.key);
            }
        }
    }
}

#[test]
fn request_rejects_unknown_keys_and_huge_input() {
    assert!(matches!(Request::parse(r#"{"operation":"probe","workDir":"/x","shell":"rm -rf /"}"#), Err(Reject::Malformed(_))));
    assert!(matches!(Request::parse("not json"), Err(Reject::Malformed(_))));
    let huge = format!(r#"{{"operation":"probe","workDir":"/x","params":{{"a":"{}"}}}}"#, "x".repeat(70_000));
    assert!(matches!(Request::parse(&huge), Err(Reject::Limit(_))));
}

#[test]
fn timeout_is_bounded_and_never_unlimited() {
    let mut r = request(json!({"operation":"probe","workDir":"/x"}));
    assert_eq!(r.timeout(), Ok(1800));
    for bad in [0, 6 * 3600 + 1] {
        r.timeout_seconds = Some(bad);
        assert!(r.timeout().is_err());
    }
    r.timeout_seconds = Some(6 * 3600);
    assert_eq!(r.timeout(), Ok(21_600));
}

#[test]
fn a_probe_plan_has_a_clean_environment_and_no_shell() {
    let (work, media) = setup("probe");
    let p = plan::build(&request(base(&work, &media, "probe")), &rt(), "n1").unwrap();
    assert_eq!(p.program, Path::new("/usr/bin/python3"));
    assert_eq!(&p.args[..3], ["-B", "-s", "/skill/scripts/probe.py"]);
    assert_eq!(p.args[3], media.s("clip.mov"));
    assert!(p.args.contains(&"--json".to_string()) && p.args.contains(&"--timeout=1800".to_string()));
    let env: std::collections::BTreeMap<_, _> = p.env.iter().cloned().collect();
    assert_eq!(env["PATH"], "/opt/cfa4/ffmpeg/bin", "CFA4's FFmpeg is the whole PATH");
    assert!(env["HOME"].starts_with(&work.0.display().to_string()));
    assert!(!env.contains_key("PYTHONPATH") && !env.contains_key("LD_PRELOAD"));
    assert!(p.commits.is_empty());
}

#[test]
fn a_loudness_plan_writes_a_staging_file_and_commits_to_the_final_name() {
    let (work, media) = setup("loud");
    let mut v = base(&work, &media, "loudness");
    v["output"] = json!(work.s("out.mov"));
    v["params"] = json!({"lufs": -23.0, "truePeak": -1.0});
    let p = plan::build(&request(v), &rt(), "n2").unwrap();
    assert_eq!(p.commits.len(), 1);
    assert_eq!(p.commits[0].final_path, work.0.join("out.mov"));
    assert_eq!(p.commits[0].staging, work.0.join(".cfa4-mediaops-n2-out.mov"));
    assert!(p.args.contains(&format!("--output={}", p.commits[0].staging.display())));
    assert!(p.args.contains(&"--lufs=-23".to_string()) && p.args.contains(&"--tp=-1".to_string()));
    assert!(!p.args.iter().any(|a| a.contains("overwrite")), "the adapter never lets the skill overwrite");
}

#[test]
fn measure_only_needs_no_output_and_refuses_one() {
    let (work, media) = setup("measure");
    let mut v = base(&work, &media, "loudness");
    v["params"] = json!({"measureOnly": true});
    assert!(plan::build(&request(v.clone()), &rt(), "n3").is_ok());
    v["output"] = json!(work.s("out.mov"));
    assert!(matches!(rejected(plan::build(&request(v), &rt(), "n3")), Reject::Limit(_)));
    // without measureOnly the output is required
    assert!(matches!(rejected(plan::build(&request(base(&work, &media, "loudness")), &rt(), "n3")), Reject::Limit(_)));
}

#[test]
fn cut_and_export_fix_prores() {
    let (work, media) = setup("cut");
    let mut v = base(&work, &media, "cut");
    v["output"] = json!(work.s("c.mov"));
    v["params"] = json!({"start": "0:05", "end": 12.5, "accurate": true});
    let p = plan::build(&request(v.clone()), &rt(), "n4").unwrap();
    assert!(p.args.contains(&"--codec=prores".to_string()));
    assert!(p.args.contains(&"--start=0:05".to_string()) && p.args.contains(&"--end=12.5".to_string()) && p.args.contains(&"--accurate".to_string()));
    v["output"] = json!(work.s("c.mp4"));
    assert!(matches!(rejected(plan::build(&request(v), &rt(), "n4")), Reject::Path { .. }), "an mp4 cannot hold ProRes here");
    let mut e = base(&work, &media, "export");
    e["output"] = json!(work.s("e.mov"));
    assert!(plan::build(&request(e.clone()), &rt(), "n5").unwrap().args.contains(&"--preset=prores".to_string()));
    e["params"] = json!({"preset": "youtube"});
    assert!(matches!(rejected(plan::build(&request(e), &rt(), "n5")), Reject::UnknownParam { .. }), "no choice of preset");
}

#[test]
fn look_and_scenes_never_burn_a_timecode() {
    let (work, media) = setup("look");
    let mut v = base(&work, &media, "look");
    v["output"] = json!(work.s("sheet.png"));
    v["params"] = json!({"tiles": "4x3", "width": 1280});
    let p = plan::build(&request(v), &rt(), "n6").unwrap();
    assert!(p.args.contains(&"--no-timecode".to_string()) && p.args.contains(&"--tiles=4x3".to_string()));
    let mut s = base(&work, &media, "scenes");
    s["params"] = json!({"sheet": work.s("s.png"), "edl": work.s("s.edl")});
    let p = plan::build(&request(s), &rt(), "n7").unwrap();
    assert_eq!(p.commits.len(), 2);
    assert!(p.args.contains(&"--no-timecode".to_string()));
}

#[test]
fn unlisted_and_dangerous_parameters_are_refused() {
    let (work, media) = setup("params");
    for key in ["transcribe", "model", "engine", "words", "hw", "overwrite", "plan", "json", "timeout", "dryRun", "argv", "raw", "filler"] {
        let mut v = base(&work, &media, "silence");
        v["params"] = json!({ key: true });
        assert!(matches!(rejected(plan::build(&request(v), &rt(), "n8")), Reject::UnknownParam { .. }), "{key}");
    }
    assert!(matches!(rejected(plan::build(&request(json!({"operation":"proxy","workDir":work.s("")})), &rt(), "n8")), Reject::UnknownOperation(_)));
}

#[test]
fn parameter_values_are_checked() {
    let (work, media) = setup("values");
    let cases = [
        ("probe", json!({"analyze": "yes"})),
        ("scenes", json!({"threshold": 101})),
        ("scenes", json!({"threshold": "8"})),
        ("scenes", json!({"highlights": 1.5})),
        ("scenes", json!({"rankBy": "random"})),
        ("cropdetect", json!({"round": 0})),
        ("look", json!({"tiles": "100x3"})),
        ("check", json!({"platform": "../../etc"})),
        ("silence", json!({"threshold": 5})),
    ];
    for (op, params) in cases {
        let mut v = base(&work, &media, op);
        v["params"] = params.clone();
        if op == "look" {
            v["output"] = json!(work.s("l.png"));
        }
        assert!(matches!(rejected(plan::build(&request(v), &rt(), "n9")), Reject::BadParam { .. }), "{op} {params}");
    }
    let mut v = base(&work, &media, "cut");
    v["output"] = json!(work.s("c.mov"));
    for t in ["5; rm -rf /", "$(id)", "-5", "1 2"] {
        v["params"] = json!({ "start": t });
        assert!(matches!(rejected(plan::build(&request(v.clone()), &rt(), "n9")), Reject::BadParam { .. }), "{t}");
    }
}

#[test]
fn input_paths_follow_the_rules() {
    let (work, media) = setup("inputs");
    let outside = Dir::new("inputs-o");
    outside.file("o.mov");
    std::os::unix::fs::symlink(media.0.join("clip.mov"), media.0.join("link.mov")).unwrap();
    std::fs::create_dir(media.0.join("sub")).unwrap();
    media.file("-dash.mov");
    let cases: Vec<(String, &str)> = vec![
        ("clip.mov".into(), "relative"),
        (media.s("../clip.mov"), "dotdot"),
        (media.s("link.mov"), "symlink"),
        (media.s("missing.mov"), "missing"),
        (media.s("sub"), "directory"),
        (media.s("-dash.mov"), "leading dash"),
        (outside.s("o.mov"), "outside the roots"),
        ("https://example.com/a.mov".into(), "url"),
        ("/dev/null".into(), "device"),
        (format!("{}\n", media.s("clip.mov")), "control char"),
        (String::new(), "empty"),
    ];
    for (input, why) in cases {
        let mut v = base(&work, &media, "probe");
        v["inputs"] = json!([input]);
        assert!(matches!(rejected(plan::build(&request(v), &rt(), "n10")), Reject::Path { .. }), "{why}");
    }
    // an input in the work directory is fine (a previous result)
    work.file("prev.mov");
    let mut v = base(&work, &media, "probe");
    v["inputs"] = json!([work.s("prev.mov")]);
    assert!(plan::build(&request(v), &rt(), "n10").is_ok());
}

#[test]
fn output_paths_follow_the_rules() {
    let (work, media) = setup("outputs");
    let outside = Dir::new("outputs-o");
    work.file("exists.mov");
    std::fs::create_dir(work.0.join("sub")).unwrap();
    let cases: Vec<(String, &str)> = vec![
        (outside.s("o.mov"), "other directory"),
        (work.s("sub/o.mov"), "subdirectory"),
        (work.s("exists.mov"), "exists"),
        (work.s(".hidden.mov"), "hidden"),
        (work.s("-x.mov"), "dash"),
        (work.s("o.wav"), "extension"),
        (work.s("../o.mov"), "dotdot"),
        ("o.mov".into(), "relative"),
    ];
    for (output, why) in cases {
        let mut v = base(&work, &media, "cut");
        v["output"] = json!(output);
        assert!(matches!(rejected(plan::build(&request(v), &rt(), "n11")), Reject::Path { .. }), "{why}");
    }
    let mut v = base(&work, &media, "cut");
    v["output"] = json!(work.s("clip.mov"));
    v["inputs"] = json!([work.s("exists.mov")]);
    assert!(plan::build(&request(v.clone()), &rt(), "n11").is_ok());
    // an output may not be the input
    v["output"] = json!(work.s("exists.mov"));
    assert!(matches!(rejected(plan::build(&request(v), &rt(), "n11")), Reject::Path { .. }));
}

#[test]
fn a_symlinked_work_dir_and_clashing_outputs_are_refused() {
    let (work, media) = setup("link");
    let alias = work.0.with_extension("alias");
    let _ = std::fs::remove_file(&alias);
    std::os::unix::fs::symlink(&work.0, &alias).unwrap();
    let mut v = base(&work, &media, "probe");
    v["workDir"] = json!(alias.display().to_string());
    assert!(matches!(rejected(plan::build(&request(v), &rt(), "n12")), Reject::Path { .. }));
    let _ = std::fs::remove_file(&alias);
    let mut s = base(&work, &media, "scenes");
    s["params"] = json!({"edl": work.s("same.txt"), "sheet": work.s("same.txt")});
    assert!(matches!(rejected(plan::build(&request(s), &rt(), "n12")), Reject::Path { .. }), "one file cannot be both an EDL and a PNG");
}

#[test]
fn input_count_is_checked() {
    let (work, media) = setup("count");
    let mut v = base(&work, &media, "probe");
    v["inputs"] = json!([]);
    assert!(matches!(rejected(plan::build(&request(v.clone()), &rt(), "n13")), Reject::Limit(_)));
    v["inputs"] = json!((0..17).map(|_| media.s("clip.mov")).collect::<Vec<_>>());
    assert!(matches!(rejected(plan::build(&request(v), &rt(), "n13")), Reject::Limit(_)));
    let mut c = base(&work, &media, "cut");
    c["inputs"] = json!([media.s("clip.mov"), media.s("clip.mov")]);
    c["output"] = json!(work.s("c.mov"));
    assert!(matches!(rejected(plan::build(&request(c), &rt(), "n13")), Reject::Limit(_)));
}

#[test]
fn the_nonce_is_checked() {
    let (work, media) = setup("nonce");
    for bad in ["", "a/b", "..", "a b"] {
        assert!(matches!(rejected(plan::build(&request(base(&work, &media, "probe")), &rt(), bad)), Reject::Limit(_)), "{bad:?}");
    }
}

#[test]
fn versions_are_parsed() {
    assert_eq!(runtime::parse_version("ffmpeg version 4.2 Copyright", "ffmpeg version"), Some((4, 2, 0)));
    assert_eq!(runtime::parse_version("ffmpeg version n4.2.7-5-gabc", "ffmpeg version"), Some((4, 2, 7)));
    assert_eq!(runtime::parse_version("Python 3.13.17\n", "Python"), Some((3, 13, 17)));
    assert_eq!(runtime::parse_version("ffmpeg version N-1234-gabc", "ffmpeg version"), None);
    assert_eq!(runtime::parse_version("nothing", "Python"), None);
}

#[test]
fn doctor_reports_a_missing_installation_without_crashing() {
    let missing =
        Runtime { skill_dir: "/nonexistent/skill".into(), ffmpeg_bin: "/usr/bin".into(), python: "/nonexistent/python3".into(), min_ffmpeg: (99, 0, 0) };
    let d = runtime::doctor(&missing);
    assert!(!d.ok);
    for id in ["skill.dir", "skill.pin", "skill.scripts", "ffmpeg.own", "ffmpeg.version", "python.version"] {
        assert!(d.checks.iter().any(|c| c.id == id && c.status == runtime::Status::Fail), "{id}");
    }
    assert_eq!(d.pin_version, "2.22.1");
    assert!(serde_json::to_string(&d).is_ok());
}

#[test]
fn doctor_accepts_a_complete_fake_installation() {
    let root = Dir::new("doctor");
    let skill = root.0.join("skill");
    std::fs::create_dir_all(skill.join("scripts")).unwrap();
    std::fs::write(skill.join("CFA4-PIN"), format!("version={}\ncommit={}\n", runtime::PINNED_VERSION, runtime::PINNED_COMMIT)).unwrap();
    for o in OPERATIONS {
        std::fs::write(skill.join(o.script), "").unwrap();
    }
    let bin = root.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = "#!/bin/sh\necho 'ffmpeg version 4.2 configuration: --enable-gpl --enable-version3'\n";
    std::fs::write(bin.join("ffprobe"), "").unwrap();
    std::fs::write(bin.join("ffmpeg"), fake).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("ffmpeg"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let py = bin.join("python3");
    std::fs::write(&py, "#!/bin/sh\necho 'Python 3.13.1'\n").unwrap();
    std::fs::set_permissions(&py, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rt = Runtime { skill_dir: skill, ffmpeg_bin: bin, python: py, min_ffmpeg: (4, 2, 0) };
    let d = runtime::doctor(&rt);
    let failed: Vec<_> = d.checks.iter().filter(|c| c.status == runtime::Status::Fail).collect();
    assert!(d.ok, "{failed:?}");
    let old = Runtime { min_ffmpeg: (99, 0, 0), ..rt };
    assert!(runtime::doctor(&old).checks.iter().any(|c| c.id == "ffmpeg.version" && c.status == runtime::Status::Fail));
}
