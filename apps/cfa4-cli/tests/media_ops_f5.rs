// SPDX-License-Identifier: GPL-3.0-or-later
//! FFMPEG-SKILL F5, the first P1 operation `metadata` (CFA4-FFMPEG-SKILL-PLAN-001, chapter "F5"): the real skill writes
//! chapters and tags, and the result is judged by CFA4's own reading of the file (`ffprobe`, stream hashes), never by
//! the skill's success report. Covers the M2 (runs on the base build: stream copy only) and M3 (closed parameters,
//! AC-02/03/15) measurements and prints the M4 timings (informational on a cloud machine, the reference machine
//! decides; deferred-physical-tests.md).
//!
//! Like the F6 tests they need the installed skill and a private FFmpeg bin dir, so they skip without
//! `CFA4_FFMPEG_SKILL_DIR` and `CFA4_FFMPEG_BIN`. Fixtures are synthetic and made at run time (R6.4).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::{Value, json};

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
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cfa4-f5-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["media", "work"] {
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
    /// A synthetic 12 s fixture (video and pink noise) with the given codec arguments.
    fn make(&self, name: &str, codec: &[&str]) -> PathBuf {
        let out = self.media(name);
        let o = Command::new(self.bin.join("ffmpeg"))
            .args([
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=d=12:s=320x180:r=25",
                "-f",
                "lavfi",
                "-i",
                "anoisesrc=d=12:c=pink:r=48000:a=0.2:seed=7",
            ])
            .args(codec)
            .arg(&out)
            .output()
            .unwrap();
        assert!(o.status.success(), "fixture {name}: {}", String::from_utf8_lossy(&o.stderr));
        out
    }
    fn chapters_file(&self, text: &str) -> PathBuf {
        let p = self.media("chapters.txt");
        std::fs::write(&p, text).unwrap();
        p
    }
    fn cli(&self, args: &[&str]) -> std::process::Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cfa4-cli"));
        c.args(args).env("CFA4_FFMPEG_SKILL_DIR", &self.skill).env("CFA4_FFMPEG_BIN", &self.bin).env_remove("CFA4_MEDIA_OPS_LAUNCHER");
        c.output().unwrap()
    }
    /// The whole answer of `media-ops run` and its exit code.
    fn run_raw(&self, inputs: &[&Path], output: &Path, params: Value) -> (i32, Value) {
        let req = json!({"operation": "metadata", "inputs": inputs, "output": output, "readRoots": [self.root.join("media")],
            "workDir": self.root.join("work"), "params": params})
        .to_string();
        let launcher = Path::new(env!("CARGO_BIN_EXE_cfa4-cli")).with_file_name("cfa4-media-ops-launch");
        let mut args = vec!["media-ops", "run"];
        if !launcher.exists() {
            args.push("--unconfined");
        }
        args.push(&req);
        let o = self.cli(&args);
        let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("run answer: {e}: {}", String::from_utf8_lossy(&o.stdout)));
        (o.status.code().unwrap_or(-1), v)
    }
    fn run_ok(&self, input: &Path, output: &Path, params: Value) -> Value {
        let (code, v) = self.run_raw(&[input], output, params);
        assert_eq!((code, v["status"].as_str()), (0, Some("done")), "{v}");
        v
    }
    fn probe(&self, media: &Path) -> Value {
        let o = Command::new(self.bin.join("ffprobe"))
            .args(["-v", "error", "-show_format", "-show_streams", "-show_chapters", "-of", "json"])
            .arg(media)
            .output()
            .unwrap();
        serde_json::from_slice(&o.stdout).unwrap()
    }
    /// One line per picture, sound and subtitle stream: the MD5 of its packets (`-c copy`), so equal lines mean
    /// bit-identical streams. Data streams are left out on purpose: MP4 and MOV keep chapters as a text track that the
    /// muxer adds (`d`), which is the chapter list itself and not a stream of the source.
    fn stream_hashes(&self, media: &Path) -> Vec<String> {
        let o = Command::new(self.bin.join("ffmpeg"))
            .args(["-v", "error", "-i"])
            .arg(media)
            .args(["-map", "0", "-c", "copy", "-f", "streamhash", "-hash", "md5", "-"])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let mut lines: Vec<String> =
            String::from_utf8(o.stdout).unwrap().lines().filter(|l| !l.starts_with('#') && !l.contains(",d,")).map(str::to_string).collect();
        lines.sort();
        lines
    }
    fn files_in_work(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.root.join("work")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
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
const MPEG4_AAC: [&str; 4] = ["-c:v", "mpeg4", "-c:a", "aac"];
const CHAPTERS: &str = "# comment\n0:00 Intro\n0:04.5 Middle = part; one\n0:08 Ünïcode – 日本語\n";

fn chapter_titles(probe: &Value) -> Vec<String> {
    probe["chapters"].as_array().unwrap().iter().map(|c| c["tags"]["title"].as_str().unwrap().to_string()).collect()
}

/// M2 and the core claim: chapters and tags come in, every stream stays bit for bit, the source is untouched.
#[test]
fn chapters_and_tags_are_written_and_the_streams_are_bit_identical() {
    let env = env_or_skip!("write");
    for (name, codec, out_ext) in [("a.mov", &PRORES[..], "mov"), ("b.mp4", &MPEG4_AAC[..], "mp4"), ("c.mkv", &MPEG4_AAC[..], "mkv")] {
        let src = env.make(name, codec);
        let before = std::fs::read(&src).unwrap();
        let chapters = env.chapters_file(CHAPTERS);
        let out = env.work(&format!("out-{name}.{out_ext}"));
        let run = env.run_ok(
            &src,
            &out,
            json!({"chapters": chapters, "title": "Episode 12 – Ünï", "artist": "Studio", "album": "Season 1", "comment": "final cut", "date": "2027", "genre": "Doc"}),
        );
        assert_eq!(std::fs::read(&src).unwrap(), before, "{name}: the source is untouched (AC-03)");
        assert_eq!(env.stream_hashes(&out), env.stream_hashes(&src), "{name}: every stream is bit-identical");
        let probe = env.probe(&out);
        assert_eq!(chapter_titles(&probe), ["Intro", "Middle = part; one", "Ünïcode – 日本語"], "{name}");
        let starts: Vec<f64> = probe["chapters"].as_array().unwrap().iter().map(|c| c["start_time"].as_str().unwrap().parse().unwrap()).collect();
        assert_eq!(starts, [0.0, 4.5, 8.0], "{name}");
        // the container keeps tags under its own spelling (mov/mp4: lower case, mkv: upper case)
        let tag = |k: &str| {
            probe["format"]["tags"].as_object().unwrap().iter().find(|(key, _)| key.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str().unwrap().to_string())
        };
        assert_eq!(tag("title").as_deref(), Some("Episode 12 – Ünï"), "{name}");
        assert_eq!(tag("artist").as_deref(), Some("Studio"), "{name}");
        assert_eq!(tag("comment").as_deref(), Some("final cut"), "{name}");
        assert_eq!(run["report"]["outcome"]["result"]["streams_copied"], true, "{name}");
        // AC-14: the chapters file is a hashed input of the run, listed in the sidecar
        let side: Value = serde_json::from_slice(&std::fs::read(format!("{}.provenance.json", out.display())).unwrap()).unwrap();
        let listed: Vec<&str> = side["inputs"].as_array().unwrap().iter().map(|i| i["path"].as_str().unwrap()).collect();
        assert_eq!(listed, [src.to_str().unwrap(), chapters.to_str().unwrap()], "{name}");
        assert!(side["inputs"][1]["sha256"].as_str().unwrap().len() == 64, "{name}");
    }
}

#[test]
fn chapters_are_cleared_and_an_empty_tag_clears_it() {
    let env = env_or_skip!("clear");
    let src = env.make("a.mkv", &MPEG4_AAC);
    let with = env.work("with.mkv");
    env.run_ok(&src, &with, json!({"chapters": env.chapters_file(CHAPTERS), "title": "T", "comment": "c"}));
    assert_eq!(chapter_titles(&env.probe(&with)).len(), 3);
    // the output of the first run is a legal input of the second (it is in the work directory, which is a read root)
    let cleared = env.work("cleared.mkv");
    env.run_ok(&with, &cleared, json!({"clearChapters": true, "comment": ""}));
    let probe = env.probe(&cleared);
    assert!(probe["chapters"].as_array().unwrap().is_empty(), "{probe}");
    let tag = |k: &str| {
        probe["format"]["tags"].as_object().and_then(|t| t.iter().find(|(key, _)| key.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str().unwrap().to_string()))
    };
    assert_eq!(tag("title").as_deref(), Some("T"), "a tag that is not named is kept");
    assert_eq!(tag("comment"), None, "an empty value clears the tag: {probe}");
    assert_eq!(env.stream_hashes(&cleared), env.stream_hashes(&src));
}

/// M2 finding (FFmpeg 6.1, skill 2.22.1): a `.mov` that already carries a QuickTime chapter track cannot be
/// processed again, because `-map 0` copies that text track as a stream and the muxer refuses it. The run must then
/// fail cleanly (AC-15): no output, no staging file. With an FFmpeg that accepts it the run may also succeed.
#[test]
fn a_mov_with_a_chapter_track_either_works_or_fails_cleanly() {
    let env = env_or_skip!("movtwice");
    let src = env.make("a.mov", &PRORES);
    let first = env.work("first.mov");
    env.run_ok(&src, &first, json!({"chapters": env.chapters_file(CHAPTERS)}));
    let (code, v) = env.run_raw(&[&first], &env.work("second.mov"), json!({"title": "again"}));
    match (code, v["status"].as_str()) {
        (0, Some("done")) => assert!(env.work("second.mov").exists()),
        (1, Some("failed")) => {
            assert!(!env.work("second.mov").exists() && env.files_in_work().iter().all(|f| f.starts_with("first.mov")), "{:?}", env.files_in_work())
        }
        other => panic!("{other:?}: {v}"),
    }
}

/// AC-02: everything the catalog does not allow is refused before anything runs (exit 2, no file).
#[test]
fn refused_requests_start_nothing() {
    let env = env_or_skip!("refuse");
    let src = env.make("a.mov", &PRORES);
    let chapters = env.chapters_file(CHAPTERS);
    let dash = env.media("-c.txt");
    std::fs::write(&dash, CHAPTERS).unwrap();
    let cases: Vec<(&str, PathBuf, Value)> = vec![
        ("a container without chapters", env.work("o.wav"), json!({"title": "t"})),
        ("tags in .mp3", env.work("o.mp3"), json!({"title": "t"})),
        ("auto chapters", env.work("o.mov"), json!({"autoChapters": true})),
        ("chaptersOut", env.work("o.mov"), json!({"title": "t", "chaptersOut": env.work("c.txt")})),
        ("nothing to write", env.work("o.mov"), json!({})),
        ("both chapter options", env.work("o.mov"), json!({"chapters": chapters, "clearChapters": true})),
        ("a control character", env.work("o.mov"), json!({"title": "a\nb"})),
        ("a dash name", env.work("o.mov"), json!({"chapters": dash})),
        ("a relative chapters path", env.work("o.mov"), json!({"chapters": "chapters.txt"})),
    ];
    for (what, out, params) in cases {
        let (code, v) = env.run_raw(&[&src], &out, params);
        assert_eq!((code, v["status"].as_str()), (2, Some("rejected")), "{what}: {v}");
    }
    assert!(env.files_in_work().is_empty(), "nothing was created: {:?}", env.files_in_work());
}

/// AC-15: a failure of the skill itself leaves no output and no staging file.
#[test]
fn a_chapter_past_the_end_fails_and_leaves_nothing() {
    let env = env_or_skip!("fail");
    let src = env.make("a.mov", &PRORES);
    let (code, v) = env.run_raw(&[&src], &env.work("o.mov"), json!({"chapters": env.chapters_file("0:00 A\n1:00 far past the end of a 12 s file\n")}));
    assert_eq!((code, v["status"].as_str()), (1, Some("failed")), "{v}");
    assert!(env.files_in_work().is_empty(), "{:?}", env.files_in_work());
}

/// M4 (informational here): the adapter run against the direct skill call on the same file. The hash time of the
/// inputs is part of the adapter and is reported separately; the reference machine decides (R1.15).
#[test]
fn m4_timing_against_the_direct_skill_call() {
    let env = env_or_skip!("m4");
    let src = env.make("a.mov", &PRORES);
    let chapters = env.chapters_file(CHAPTERS);
    let t = Instant::now();
    env.run_ok(&src, &env.work("adapter.mov"), json!({"chapters": chapters, "title": "T"}));
    let adapter = t.elapsed();
    let python = std::env::var("CFA4_MEDIA_OPS_PYTHON").unwrap_or_else(|_| "/usr/bin/python3".into());
    let t = Instant::now();
    let o = Command::new(python)
        .args(["-B", "-s"])
        .arg(env.skill.join("scripts/metadata.py"))
        .arg(&src)
        .arg(format!("--chapters={}", chapters.display()))
        .arg("--title=T")
        .arg(format!("--output={}", env.work("direct.mov").display()))
        .env("PATH", format!("{}:/usr/bin:/bin", env.bin.display()))
        .output()
        .unwrap();
    let direct = t.elapsed();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    eprintln!("M4 metadata: adapter {adapter:?}, direct {direct:?}, source {} bytes", std::fs::metadata(&src).unwrap().len());
}
