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
    let (work, media) = setup("run_tag");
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

#[test]
fn every_failed_or_warned_check_has_a_known_code_and_a_passed_one_has_none() {
    let missing =
        Runtime { skill_dir: "/nonexistent/skill".into(), ffmpeg_bin: "/usr/bin".into(), python: "/nonexistent/python3".into(), min_ffmpeg: (99, 0, 0) };
    let d = runtime::doctor(&missing);
    let mut seen = Vec::new();
    for c in &d.checks {
        match (c.status, c.code) {
            (runtime::Status::Ok, code) => assert!(code.is_none(), "{}", c.id),
            (_, Some(code)) => {
                assert!(runtime::CHECK_CODES.contains(&code), "{code}");
                seen.push(code);
            }
            (_, None) => panic!("{} has no code", c.id),
        }
    }
    for code in ["skill_dir_missing", "skill_pin_mismatch", "skill_scripts_missing", "ffmpeg_is_system", "python_unreadable"] {
        assert!(seen.contains(&code), "{code}");
    }
    // the code is part of the JSON, the free text stays as it was
    let json = serde_json::to_value(&d).unwrap();
    assert!(json["checks"].as_array().unwrap().iter().all(|c| c["detail"].is_string() && c["code"].is_string() == (c["status"] != "ok")));
    // codes are unique, snake_case and stable
    let mut sorted = runtime::CHECK_CODES.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), runtime::CHECK_CODES.len());
    assert!(runtime::CHECK_CODES.iter().all(|c| c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')));
}

#[test]
fn an_old_ffmpeg_and_a_passed_check_get_their_codes() {
    let root = Dir::new("doctor-codes");
    let skill = root.0.join("skill");
    std::fs::create_dir_all(skill.join("scripts")).unwrap();
    std::fs::write(skill.join("CFA4-PIN"), format!("version={}\ncommit={}\n", runtime::PINNED_VERSION, runtime::PINNED_COMMIT)).unwrap();
    for o in OPERATIONS {
        std::fs::write(skill.join(o.script), "").unwrap();
    }
    let bin = root.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("ffmpeg"), "#!/bin/sh\necho 'ffmpeg version 4.2 configuration: --enable-gpl'\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("ffmpeg"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let py = bin.join("python3");
    std::fs::write(&py, "#!/bin/sh\necho 'Python 3.8.1'\n").unwrap();
    std::fs::set_permissions(&py, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rt = Runtime { skill_dir: skill, ffmpeg_bin: bin, python: py, min_ffmpeg: (99, 0, 0) };
    let d = runtime::doctor(&rt);
    let code = |id: &str| d.checks.iter().find(|c| c.id == id).and_then(|c| c.code);
    assert_eq!(code("ffmpeg.version"), Some("ffmpeg_too_old"));
    assert_eq!(code("python.version"), Some("python_too_old"));
    assert_eq!(code("ffprobe.present"), Some("ffprobe_missing"));
    assert_eq!(code("skill.dir"), None);
    assert_eq!(code("ffmpeg.license"), None);
}

mod contract {
    use super::*;
    use serde_json::Value;

    fn snapshot() -> Value {
        serde_json::from_str(include_str!("../../../docs/plans/CFA4-FFMPEG-SKILL-PLAN-001/contract-2.22.1.json")).unwrap()
    }

    #[test]
    fn the_snapshot_is_the_pinned_release() {
        let s = snapshot();
        assert_eq!(s["skill"]["version"], runtime::PINNED_VERSION);
        assert_eq!(s["tools"].as_array().unwrap().len(), OPERATIONS.len());
    }

    /// AC-02 / contract diff: every flag, every fixed argument and every choice of the catalog exists in
    /// the pinned release's contract (the quarterly review runs this against the new snapshot).
    #[test]
    fn every_catalog_flag_and_choice_exists_in_the_contract() {
        let s = snapshot();
        for op in OPERATIONS {
            let tool = s["tools"].as_array().unwrap().iter().find(|t| t["name"] == op.name).unwrap_or_else(|| panic!("{} missing in the contract", op.name));
            assert_eq!(tool["script"], op.script, "{}", op.name);
            let props = tool["properties"].as_object().unwrap();
            let flag_known = |flag: &str| props.values().any(|p| p["cli"].as_array().is_some_and(|c| c.iter().any(|f| f == flag)));
            for p in op.params {
                assert!(flag_known(p.flag), "{}: {} is not in the contract", op.name, p.flag);
                if let catalog::Kind::Choice(list) = p.kind {
                    let prop = props.values().find(|v| v["cli"].as_array().is_some_and(|c| c.iter().any(|f| f == p.flag))).unwrap();
                    let allowed: Vec<&str> = prop["enum"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                    for choice in list {
                        assert!(allowed.contains(choice), "{}: {choice} is not a choice of {}", op.name, p.flag);
                    }
                }
            }
            for fixed in op.fixed {
                let flag = fixed.split('=').next().unwrap();
                assert!(flag_known(flag), "{}: fixed {fixed} is not in the contract", op.name);
            }
            for common in ["--json", "--timeout"] {
                assert!(flag_known(common), "{}: {common}", op.name);
            }
        }
    }
}

mod outcomes {
    use crate::outcome::{Exit, Kind, MAX_STDOUT_BYTES, classify};

    #[test]
    fn a_completed_run_may_be_committed() {
        let o = classify(Exit::Code(0), br#"{"status":"completed","output":"/w/o.mov"}"#, false);
        assert!(o.completed && o.kind.is_none() && o.result.is_some());
    }

    #[test]
    fn skill_error_kinds_map_to_cfa4_kinds() {
        let cases = [
            ("input", Kind::Failed),
            ("ffmpeg", Kind::Failed),
            ("output", Kind::Failed),
            ("verification", Kind::VerificationFailed),
            ("timeout", Kind::Timeout),
            ("interrupted", Kind::Cancelled),
            ("missing_tool", Kind::MissingTool),
            ("future-kind", Kind::Failed),
        ];
        for (skill, want) in cases {
            let doc = format!(r#"{{"status":"failed","error":{{"kind":"{skill}","message":"m","reason":"r"}}}}"#);
            let o = classify(Exit::Code(1), doc.as_bytes(), false);
            assert!(!o.completed, "{skill}");
            assert_eq!(o.kind, Some(want), "{skill}");
            assert_eq!(o.skill_kind.as_deref(), Some(skill));
            assert_eq!(o.message, "m");
        }
    }

    #[test]
    fn a_verification_failure_still_carries_its_rows() {
        let o = classify(Exit::Code(1), br#"{"status":"failed","error":{"kind":"verification","message":"loudness"},"checks":[1]}"#, false);
        assert_eq!(o.kind, Some(Kind::VerificationFailed));
        assert!(o.result.is_some_and(|r| r["checks"].is_array()));
    }

    #[test]
    fn probe_prints_a_bare_measurement() {
        assert!(classify(Exit::Code(0), br#"{"file":"a","duration":1.0}"#, true).completed);
        assert!(!classify(Exit::Code(0), br#"{"file":"a"}"#, false).completed, "other operations must say status: completed");
        assert!(!classify(Exit::Code(0), b"[1]", true).completed);
    }

    #[test]
    fn contradictions_and_garbage_are_never_completed() {
        // `completed` next to a non-zero code
        assert!(!classify(Exit::Code(1), br#"{"status":"completed"}"#, false).completed);
        // exit 0 without a completed document
        assert_eq!(classify(Exit::Code(0), b"", false).kind, Some(Kind::MalformedOutput));
        assert_eq!(classify(Exit::Code(0), b"not json", false).kind, Some(Kind::MalformedOutput));
        assert_eq!(classify(Exit::Code(0), br#"{"status":"failed"}"#, false).kind, Some(Kind::MalformedOutput));
        // oversized
        assert_eq!(classify(Exit::Code(0), &vec![b' '; MAX_STDOUT_BYTES + 1], false).kind, Some(Kind::MalformedOutput));
    }

    #[test]
    fn exit_codes_without_a_document_and_runner_stops() {
        assert_eq!(classify(Exit::Code(127), b"", false).kind, Some(Kind::MissingTool));
        assert_eq!(classify(Exit::Code(124), b"", false).kind, Some(Kind::Timeout));
        assert_eq!(classify(Exit::Code(130), b"", false).kind, Some(Kind::Cancelled));
        assert_eq!(classify(Exit::Code(143), b"", false).kind, Some(Kind::Cancelled));
        assert_eq!(classify(Exit::Code(2), b"", false).kind, Some(Kind::Failed));
        assert_eq!(classify(Exit::TimedOut, b"", false).kind, Some(Kind::Timeout));
        assert_eq!(classify(Exit::Cancelled, b"", false).kind, Some(Kind::Cancelled));
        assert_eq!(classify(Exit::Signal, b"", false).kind, Some(Kind::Cancelled));
    }
}

#[test]
fn track_selection_keys_are_checked_per_operation() {
    let (work, media) = setup("trk");
    let mut v = base(&work, &media, "loudness");
    v["output"] = json!(work.s("out.mov"));
    v["params"] = json!({"audioTracks": [1, 0], "dropTracks": [2]});
    let p = plan::build(&request(v.clone()), &rt(), "n1").unwrap();
    assert_eq!(p.tracks.audio, Some(vec![0, 1]));
    assert_eq!(p.tracks.drop, vec![2]);
    assert!(!p.args.iter().any(|a| a.contains("Tracks")), "the adapter's keys never reach the skill");

    // a track both processed and dropped, a repeated track, a huge number and a non-list are refused
    for params in [json!({"audioTracks": [1], "dropTracks": [1]}), json!({"audioTracks": [1, 1]}), json!({"dropTracks": [9999]}), json!({"dropTracks": 1})] {
        v["params"] = params;
        assert!(matches!(rejected(plan::build(&request(v.clone()), &rt(), "n1")), Reject::BadParam { .. }));
    }

    // `audioTracks` belongs to loudness only; probe takes neither key
    let mut c = base(&work, &media, "cut");
    c["output"] = json!(work.s("cut.mov"));
    c["params"] = json!({"start": 0, "end": 1, "audioTracks": [0]});
    assert!(matches!(rejected(plan::build(&request(c.clone()), &rt(), "n1")), Reject::UnknownParam { .. }));
    let mut p0 = base(&work, &media, "probe");
    p0["params"] = json!({"dropTracks": [0]});
    assert!(matches!(rejected(plan::build(&request(p0), &rt(), "n1")), Reject::UnknownParam { .. }));
}
