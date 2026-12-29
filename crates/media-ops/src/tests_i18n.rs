// SPDX-License-Identifier: GPL-3.0-or-later
//! The language-independence tests of the plan's chapter "Nyelvi támogatás" (I18N-3, I18N-5, and the adapter side of
//! I18N-6), against a fake skill: no FFmpeg and no catalog needed. With `CFA4_FFMPEG_SKILL_DIR` and
//! `CFA4_FFMPEG_BIN` set, I18N-3 also runs the real skill (skipped otherwise, like the font tests).

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::outcome::Kind;
use crate::plan;
use crate::request::Request;
use crate::run::{RunOptions, run};
use crate::runtime::Runtime;

/// The scenario is the first line of the input file. `env` reports what the child sees; the others are hostile output.
const FAKE_SKILL: &str = r#"
import json, locale, os, sys
args = sys.argv[1:]
mode = open(args[0], "rb").read().decode("utf-8", "replace").split("\n")[0].strip()
out = next((a.split("=", 1)[1] for a in args if a.startswith("--output=")), None)
if out:
    open(out, "w").write("partial")
if mode == "env":
    print(json.dumps({"status": "completed", "env": dict(os.environ), "fsencoding": sys.getfilesystemencoding(),
                      "float": str(1 / 2), "formatted": locale.format_string("%.1f", 0.5), "argv": args}))
elif mode == "ok":
    print(json.dumps({"status": "completed", "output": out}))
elif mode == "cpus":
    print(json.dumps({"status": "completed", "cpus": len(os.sched_getaffinity(0))}))
elif mode == "home":
    import tempfile
    home = os.path.expanduser("~")
    open(os.path.join(home, "probe.txt"), "w").write("x")
    tmp = tempfile.NamedTemporaryFile(delete=False)
    tmp.write(b"x")
    tmp.close()
    print(json.dumps({"status": "completed", "home": home, "tmp": tmp.name, "cwd": os.getcwd()}))
elif mode == "long-message":
    print(json.dumps({"status": "failed", "error": {"kind": "ffmpeg", "message": "x" * 100000, "reason": "r" * 100000, "hint": "h"}}))
    sys.exit(1)
elif mode == "control-message":
    print(json.dumps({"status": "failed", "error": {"kind": "ffmpeg", "message": "a\x1b[31mb\x00c\u202ed\u0007", "reason": "line1\nline2"}}))
    sys.exit(1)
elif mode == "bad-encoding":
    sys.stdout.buffer.write(b'{"status": "failed", "error": {"kind": "ffmpeg", "message": "bad \xff\xfe bytes"}}')
    sys.stderr.buffer.write(b"\xff\xfe\x00 not utf-8 \x1b[2J" * 2000)
    sys.exit(1)
"#;

pub(crate) struct Env {
    pub(crate) root: PathBuf,
    pub(crate) rt: Runtime,
}

impl Env {
    pub(crate) fn new(tag: &str) -> Env {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-media-ops-i18n-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["work", "media", "skill/scripts", "bin"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for op in crate::catalog::OPERATIONS {
            std::fs::write(root.join("skill").join(op.script), FAKE_SKILL).unwrap();
        }
        std::fs::write(root.join("bin/ffmpeg"), "#!/bin/sh\necho 'ffmpeg version 4.2'\n").unwrap();
        std::fs::set_permissions(root.join("bin/ffmpeg"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let rt = Runtime { skill_dir: root.join("skill"), ffmpeg_bin: root.join("bin"), python: "/usr/bin/python3".into(), min_ffmpeg: (4, 2, 0) };
        Env { root, rt }
    }
    pub(crate) fn work(&self) -> PathBuf {
        self.root.join("work")
    }
    pub(crate) fn media(&self) -> PathBuf {
        self.root.join("media")
    }
    pub(crate) fn work_names(&self) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = std::fs::read_dir(self.work()).unwrap().map(|e| e.unwrap().file_name().as_bytes().to_vec()).collect();
        v.sort();
        v
    }
    /// `loudness` of `input` into `work/<out_name>`; `None` for the name means a measure-only call.
    pub(crate) fn go(&self, input: &Path, out_name: &str, tag: &str) -> Result<crate::run::Report, crate::Reject> {
        let req = json!({"operation": "loudness", "inputs": [input], "output": self.work().join(out_name), "readRoots": [self.media()], "workDir": self.work(), "timeoutSeconds": 30});
        let p = plan::build(&Request::parse(&req.to_string())?, &self.rt, tag)?;
        run(&p, &self.rt, &RunOptions { allow_unconfined: true, ..RunOptions::default() })
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// I18N-3: the same output whatever the user's language
// ---------------------------------------------------------------------------------------------------------------

/// What the adapter reports about one run of the `env` scenario, without the parts that differ between processes.
fn env_run_summary(env: &Env) -> Value {
    let input = env.media().join("clip.mov");
    std::fs::write(&input, "env\n").unwrap();
    let report = env.go(&input, "out.mov", "i18n3").unwrap();
    let mut result = report.outcome.result.clone().unwrap_or_default();
    // the argv carries this process's directories; everything else must be stable
    result["argv"] = Value::Null;
    for key in ["HOME", "PATH", "TMPDIR"] {
        result["env"][key] = Value::Null;
    }
    json!({"completed": report.outcome.completed, "kind": report.outcome.kind, "result": result, "ffmpeg": report.provenance.ffmpeg})
}

#[test]
fn i18n3_the_child_gets_a_fixed_language_free_environment() {
    let env = Env::new("env");
    let s = env_run_summary(&env);
    assert_eq!(s["completed"], true, "{s}");
    let vars = s["result"]["env"].as_object().unwrap();
    let mut keys: Vec<&str> = vars.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["HOME", "LANG", "LC_ALL", "PATH", "PYTHONDONTWRITEBYTECODE", "PYTHONNOUSERSITE", "TMPDIR"],
        "nothing of the parent's environment (LANGUAGE, LC_*, LANG) is inherited"
    );
    assert_eq!(vars["LANG"], "C.UTF-8");
    assert_eq!(vars["LC_ALL"], "C.UTF-8");
    assert_eq!(s["result"]["fsencoding"], "utf-8");
    assert_eq!(s["result"]["float"], "0.5", "a decimal point, never a comma");
    assert_eq!(s["result"]["formatted"], "0.5");
}

/// Run by `i18n3_the_result_is_the_same_under_hu_ja_and_c` as a child process with a changed `LANG`/`LC_ALL`;
/// does nothing in a normal test run.
#[test]
fn i18n3_worker() {
    let Some(out) = std::env::var_os("CFA4_I18N3_OUT") else { return };
    let env = Env::new("worker");
    let mut doc = json!({"fake": env_run_summary(&env), "real": Value::Null});
    if let (Some(skill), Some(bin), Some(clip)) =
        (std::env::var_os("CFA4_FFMPEG_SKILL_DIR"), std::env::var_os("CFA4_FFMPEG_BIN"), std::env::var_os("CFA4_I18N3_CLIP"))
    {
        let rt = Runtime { skill_dir: skill.into(), ffmpeg_bin: bin.into(), python: "/usr/bin/python3".into(), min_ffmpeg: (4, 2, 0) };
        let clip = PathBuf::from(clip);
        let dir = clip.parent().unwrap().to_path_buf();
        let req = json!({"operation": "probe", "inputs": [clip], "readRoots": [dir], "workDir": env.work()});
        let p = plan::build(&Request::parse(&req.to_string()).unwrap(), &rt, "i18n3real").unwrap();
        let opts = match std::env::var_os("CFA4_MEDIA_OPS_LAUNCHER") {
            Some(l) => RunOptions { launcher: Some(l.into()), ..RunOptions::default() },
            None => RunOptions { allow_unconfined: true, ..RunOptions::default() },
        };
        let r = run(&p, &rt, &opts).unwrap();
        let prov = serde_json::to_value(&r.provenance).unwrap();
        doc["real"] =
            json!({"outcome": r.outcome, "ffmpeg": prov["ffmpeg"], "ffprobe": prov["ffprobe"], "paramsSha256": prov["paramsSha256"], "inputs": prov["inputs"]});
    }
    std::fs::write(out, serde_json::to_vec(&doc).unwrap()).unwrap();
}

/// Runs `i18n3_worker` in a child process with the language `lang` (and `extra` environment variables) and
/// returns what it wrote to `out`.
pub(crate) fn spawn_worker(lang: &str, extra: &[(&str, &str)], out: &Path, clip: Option<&Path>) -> Value {
    let me = std::env::current_exe().unwrap();
    let mut cmd = std::process::Command::new(me);
    cmd.args(["--exact", "tests_i18n::i18n3_worker", "--test-threads=1"])
        .env("LANG", lang)
        .env("LC_ALL", lang)
        .env("LANGUAGE", lang)
        .env("CFA4_I18N3_OUT", out);
    for (k, v) in extra {
        cmd.env(k, v);
    }
    if let Some(clip) = clip {
        cmd.env("CFA4_I18N3_CLIP", clip);
    }
    let status = cmd.output().unwrap();
    assert!(status.status.success(), "{lang}: {}", String::from_utf8_lossy(&status.stdout));
    serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap()
}

#[test]
fn i18n3_the_result_is_the_same_under_hu_ja_and_c() {
    let scratch = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-media-ops-i18n3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();

    // the real skill and FFmpeg are optional: one clip, made once, is the input of every language
    let real = match (std::env::var_os("CFA4_FFMPEG_SKILL_DIR"), std::env::var_os("CFA4_FFMPEG_BIN")) {
        (Some(_), Some(bin)) => {
            let clip = scratch.join("clip.mkv");
            let made = std::process::Command::new(PathBuf::from(bin).join("ffmpeg"))
                .args([
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=d=2:s=160x90:r=25",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=f=440:d=2",
                    "-c:v",
                    "ffv1",
                    "-c:a",
                    "pcm_s16le",
                ])
                .arg(&clip)
                .status()
                .unwrap();
            assert!(made.success());
            Some(clip)
        }
        _ => {
            eprintln!("real skill part skipped: CFA4_FFMPEG_SKILL_DIR / CFA4_FFMPEG_BIN not set");
            None
        }
    };

    let mut docs: Vec<(String, Value)> = Vec::new();
    for (name, lang) in [("hu", "hu_HU.UTF-8"), ("ja", "ja_JP.UTF-8"), ("c", "C")] {
        let out = scratch.join(format!("{name}.json"));
        docs.push((lang.to_string(), spawn_worker(lang, &[], &out, real.as_deref())));
    }
    let (first_lang, first) = &docs[0];
    assert_eq!(first["fake"]["completed"], true, "{first}");
    for (lang, doc) in &docs[1..] {
        assert_eq!(doc["fake"], first["fake"], "{lang} differs from {first_lang}");
        assert_eq!(doc["real"], first["real"], "{lang} differs from {first_lang} (real skill)");
    }
    if real.is_some() {
        assert_eq!(first["real"]["outcome"]["completed"], true, "{first}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

// ---------------------------------------------------------------------------------------------------------------
// I18N-5: file names in any script
// ---------------------------------------------------------------------------------------------------------------

/// Names are used exactly as given (no NFC/NFD change, no ASCII-fication, no cutting).
fn names() -> Vec<String> {
    vec![
        "Árvíztűrő tükörfúrógép.mov".into(),
        "映画 クリップ（最終）.mov".into(),
        "Видео_файл №1.mov".into(),
        "გადაღება.mov".into(),
        "a  b   c.mov".into(),
        "e\u{301}.mov".into(), // NFD
        "\u{e9}.mov".into(),   // NFC: a different name
        "🎬 final.mov".into(),
        // 66 characters, 198 bytes: close to the 200-byte limit of an output name
        format!("{}.mov", "録".repeat(64)),
    ]
}

#[test]
fn i18n5_accented_cjk_cyrillic_and_spaced_names_run_end_to_end() {
    for (i, name) in names().iter().enumerate() {
        let env = Env::new(&format!("n{i}"));
        let input = env.media().join(name);
        std::fs::write(&input, "ok\n").unwrap();
        let report = env.go(&input, name, &format!("t{i}")).unwrap();
        assert!(report.outcome.completed, "{name}: {:?} {}", report.outcome, report.stderr_tail);
        // the output keeps the exact name, and so does its provenance sidecar
        let sidecar = format!("{name}.provenance.json");
        let mut want = vec![name.as_bytes().to_vec(), sidecar.as_bytes().to_vec()];
        want.sort();
        assert_eq!(env.work_names(), want, "{name}: no staging or private directory is left");
        let prov: Value = serde_json::from_slice(&std::fs::read(env.work().join(&sidecar)).unwrap()).unwrap();
        assert_eq!(prov["inputs"][0]["path"], input.display().to_string(), "{name}");
        assert_eq!(prov["inputs"][0]["sha256"].as_str().unwrap().len(), 64);
        assert_eq!(prov["outputs"][0]["path"], env.work().join(name).display().to_string(), "{name}");
        assert_eq!(prov["outputs"][0]["sha256"].as_str().unwrap().len(), 64);
    }
}

#[test]
fn i18n5_nfc_and_nfd_spellings_stay_two_different_files() {
    let env = Env::new("nfc");
    let (nfd, nfc) = ("e\u{301}.mov", "\u{e9}.mov");
    let input = env.media().join("in.mov");
    std::fs::write(&input, "ok\n").unwrap();
    assert!(env.go(&input, nfd, "a1").unwrap().outcome.completed);
    assert!(env.go(&input, nfc, "a2").unwrap().outcome.completed, "the other spelling is not 'already there'");
    assert!(env.work().join(nfd).is_file() && env.work().join(nfc).is_file());
}

#[test]
fn i18n5_a_name_that_is_not_utf8_is_refused_as_path_rejected() {
    let env = Env::new("raw");
    // a file whose name is not UTF-8 (Latin-1 "é" byte): it cannot be named in a JSON request…
    let raw = env.media().join(std::ffi::OsStr::from_bytes(b"caf\xe9.mov"));
    std::fs::write(&raw, "ok\n").unwrap();
    let lossy = format!("{}/caf\u{fffd}.mov", env.media().display());
    let req = json!({"operation": "loudness", "inputs": [lossy], "output": env.work().join("o.mov"), "readRoots": [env.media()], "workDir": env.work()});
    let err = plan::build(&Request::parse(&req.to_string()).unwrap(), &env.rt, "r1").unwrap_err();
    assert_eq!(err.kind(), "path_rejected", "{err}");

    // …and a lone surrogate escape, which is how a name that is not Unicode arrives from a UI, is the same refusal
    let text = format!(
        r#"{{"operation":"loudness","inputs":["{}/caf\udce9.mov"],"output":"{}/o.mov","readRoots":["{}"],"workDir":"{}"}}"#,
        env.media().display(),
        env.work().display(),
        env.media().display(),
        env.work().display()
    );
    let err = Request::parse(&text).and_then(|r| plan::build(&r, &env.rt, "r2")).unwrap_err();
    assert_eq!(err.kind(), "path_rejected", "{err}");
    assert!(env.work_names().is_empty(), "nothing was created");
}

// ---------------------------------------------------------------------------------------------------------------
// I18N-6 (adapter side): the skill's text is hostile and is never interpreted
// ---------------------------------------------------------------------------------------------------------------

fn failing_run(mode: &str) -> crate::run::Report {
    let env = Env::new(mode);
    let input = env.media().join("in.mov");
    std::fs::write(&input, format!("{mode}\n")).unwrap();
    let report = env.go(&input, "out.mov", "h1").unwrap();
    assert!(env.work_names().is_empty(), "{mode}: a failed run leaves nothing");
    report
}

#[test]
fn i18n6_a_huge_message_is_cut_and_the_run_still_ends_as_failed() {
    let r = failing_run("long-message");
    assert_eq!(r.outcome.kind, Some(Kind::Failed));
    assert!(r.outcome.message.chars().count() <= 2000, "message is {} characters", r.outcome.message.chars().count());
    assert!(r.outcome.skill_reason.as_ref().is_some_and(|s| s.chars().count() <= 2000));
    assert_eq!(r.outcome.skill_kind.as_deref(), Some("ffmpeg"), "only the kind is read as data");
}

#[test]
fn i18n6_control_characters_in_the_message_do_not_crash_and_arrive_as_text() {
    let r = failing_run("control-message");
    assert_eq!(r.outcome.kind, Some(Kind::Failed));
    assert!(r.outcome.message.contains('b'));
    // the adapter does not interpret the text; the panel's detail field shows it as plain text (checked with the panel)
    assert!(serde_json::to_string(&r.outcome).is_ok());
}

#[test]
fn i18n6_output_that_is_not_utf8_is_an_error_result_and_the_stderr_tail_is_lossy_and_bounded() {
    let r = failing_run("bad-encoding");
    assert!(!r.outcome.completed);
    assert!(r.outcome.kind.is_some(), "an error result, not a panic: {:?}", r.outcome);
    assert!(r.stderr_tail.len() <= 3 * 8 * 1024, "the stderr tail is bounded: {}", r.stderr_tail.len());
    assert!(serde_json::to_string(&r).is_ok(), "the report serialises");
}
