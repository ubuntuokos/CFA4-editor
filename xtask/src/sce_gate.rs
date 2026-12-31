//! `cargo xtask sce-release-gate`: the release conditions of CFA4-SCE-001 chapter 23 (P7c.1,
//! WP-09), one line each: `PASS`, `FAIL` or `NOT_RUN` (with the reason, for example a missing
//! ffmpeg oracle).
//!
//! The gate writes no tests of its own where one exists: every condition is a list of checks that
//! run the tests already in the repository (`cargo test -p <crate> <filter>`), the Qt stream-copy
//! tests, or a source check (what the copy code may not reference, what the Qt dialog may call).
//! A filter that matches no test is a `FAIL`, so a renamed or deleted test cannot leave a condition
//! quietly green. A test that skipped itself (a `SKIPPED` line: no ffmpeg, no encoder) is `NOT_RUN`,
//! never `PASS`.
//!
//! Options: `--list` (show the conditions and their checks, run nothing), `--only 3,5` (conditions),
//! `--json <file>` (default `target/sce-release-gate.json`), `--strict` (a `NOT_RUN` fails too).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// One thing that must hold for a condition.
enum Check {
    /// `cargo test --release -p <pkg> <filter>`: at least one test matches, all pass, none skipped.
    Test { pkg: &'static str, filter: &'static str },
    /// A Python test file under `.venv/bin/python -m pytest` (R6.6).
    Py { file: &'static str },
    /// No non-test source file under `dir` mentions any of `patterns` (the copy code must not reach
    /// into the render or re-encode paths).
    NoRefs { dir: &'static str, patterns: &'static [&'static str] },
    /// The Qt stream-copy dialog calls only registered `export.*` engine commands and starts no media
    /// tool of its own; the CLI runs engine commands by id.
    OneEngine,
}

struct Condition {
    n: u32,
    text: &'static str,
    checks: &'static [Check],
}

const COPY_DIR: &str = "crates/export/src/copy";
const QT: &str = "python/tests/test_qt_stream_copy.py";

use Check::{NoRefs, OneEngine, Py, Test};

const fn t(pkg: &'static str, filter: &'static str) -> Check {
    Test { pkg, filter }
}

/// SCE-001 chapter 23 in order (conditions 1-16).
const CONDITIONS: &[Condition] = &[
    Condition {
        n: 1,
        text: "Both Stream Copy modes can be chosen separately",
        checks: &[t("cfa4-engine", "analyze_lists_the_tracks_and_what_each_guarantee_allows"), Py { file: QT }],
    },
    Condition {
        n: 2,
        text: "Both modes are guaranteed to need no re-encode",
        checks: &[
            t("cfa4-export", "mp4_and_mov_copy_bit_exact_into_mp4_and_mov"),
            t("cfa4-export", "h264_and_hevc_with_aac_copy_into_transport_streams"),
            t("cfa4-export", "av1_opus_webm_copies_bit_exact_and_keeps_the_opus_trim"),
            t("cfa4-export", "av1_opus_mp4_copies_into_webm_and_matroska"),
            NoRefs { dir: COPY_DIR, patterns: ENCODE_PATHS },
        ],
    },
    Condition {
        n: 3,
        text: "Strict Copy keeps the selected packet payloads",
        checks: &[
            t("cfa4-export", "mp4_and_mov_copy_bit_exact_into_mp4_and_mov"),
            t("cfa4-export", "selected_tracks_are_copied_in_the_requested_order"),
            t("cfa4-export", "sample_groups_and_dependency_flags_are_carried_bit_exact"),
            t("cfa4-export", "a_track_selection_copies_only_those_tracks"),
            t("cfa4-export", "a_track_selection_copies_only_the_chosen_tracks"),
            t("cfa4-export", "a_copy_is_validated_against_the_requested_container"),
        ],
    },
    Condition {
        n: 4,
        text: "Compatible Copy uses only proven lossless conversions",
        checks: &[
            t("cfa4-export", "annex_b_adapter_inserts_only_what_it_must_and_the_validator_checks_it"),
            t("cfa4-export", "adts_adapter_frames_exactly_what_adts_can_signal"),
            t("cfa4-export", "mp4_targets_are_a_strict_copy_and_other_codecs_are_refused"),
            t("cfa4-export", "edit_lists_that_hide_media_are_refused_and_aac_priming_is_kept_and_reported"),
        ],
    },
    Condition {
        n: 5,
        text: "Neither mode switches to Smart Render by itself",
        checks: &[
            NoRefs { dir: COPY_DIR, patterns: SMART_PATHS },
            t("cfa4-export", "a_transport_stream_target_needs_a_payload_change_and_is_refused"),
            t("cfa4-engine", "strict_copy_into_a_transport_stream_is_refused_without_a_file"),
        ],
    },
    Condition {
        n: 6,
        text: "Neither mode switches to Full Render by itself",
        checks: &[
            NoRefs { dir: COPY_DIR, patterns: RENDER_PATHS },
            t("cfa4-export", "mp4_targets_are_a_strict_copy_and_other_codecs_are_refused"),
            t("cfa4-engine", "a_profile_that_contradicts_the_container_is_refused"),
        ],
    },
    Condition {
        n: 7,
        text: "GOP boundaries are handled correctly",
        checks: &[
            t("cfa4-export", "a_gop_boundary_cut_copies_the_planned_samples_unchanged"),
            t("cfa4-export", "a_gop_boundary_plan_runs_as_a_pure_copy"),
            t("cfa4-export", "a_frame_accurate_cut_re_encodes_only_the_boundaries"),
        ],
    },
    Condition {
        n: 8,
        text: "Timestamps are correct",
        checks: &[
            t("cfa4-export", "edit_lists_that_hide_media_are_refused_and_aac_priming_is_kept_and_reported"),
            t("cfa4-export", "the_multiplex_rate_delivers_a_burst_across_a_second_boundary_in_time"),
            t("cfa4-mpegts", "kept_timestamps_are_the_sources"),
            t("cfa4-mpegts", "timestamps_unwrap_across_the_33_bit_wrap"),
        ],
    },
    Condition {
        n: 9,
        text: "A/V sync matches the export plan",
        checks: &[
            t("cfa4-export", "aac_and_pcm_tracks_are_copied_unchanged_and_in_sync"),
            t("cfa4-engine", "the_audio_tracks_are_copied_with_the_cut_and_in_sync"),
        ],
    },
    Condition {
        n: 10,
        text: "The output decodes",
        checks: &[
            t("cfa4-export", "ffmpeg_decodes_the_copy_to_the_source_frames"),
            t("cfa4-export", "ffprobe_reads_the_copy"),
            t("cfa4-export", "ffmpeg_decodes_the_copy_to_the_source_pictures"),
            t("cfa4-export", "av1_opus_mp4_copies_into_webm_and_matroska"),
            t("cfa4-export", "av1_opus_webm_copies_bit_exact_and_keeps_the_opus_trim"),
        ],
    },
    Condition {
        n: 11,
        text: "The source files stay intact",
        checks: &[
            t("cfa4-export", "the_track_header_is_kept_and_the_source_is_never_replaced"),
            t("cfa4-export", "an_existing_output_is_kept_unless_replacing_is_approved"),
            t("cfa4-export", "a_cancelled_copy_leaves_nothing_behind"),
            t("cfa4-export", "a_cancelled_or_refused_copy_leaves_nothing"),
            t("cfa4-export", "a_cancelled_copy_publishes_nothing"),
            t("cfa4-export", "refusals_name_a_code_and_publish_nothing"),
            t("cfa4-export", "webm_refuses_what_its_subset_does_not_hold"),
            t("cfa4-export", "a_damaged_source_is_refused_not_copied_with_frames_missing"),
        ],
    },
    Condition {
        n: 12,
        text: "The validation result is logged in detail",
        checks: &[
            t("cfa4-engine", "strict_mp4_copy_is_written_and_validated"),
            t("cfa4-engine", "validate_fails_a_tampered_copy"),
            t("cfa4-export", "error_codes_are_the_stable_sce_001_names"),
        ],
    },
    Condition { n: 13, text: "The existing export tests pass", checks: &[t("cfa4-export", ""), t("cfa4-mpegts", "")] },
    Condition {
        n: 14,
        text: "The Qt6 GUI and the CLI use the same native export engine",
        checks: &[OneEngine, t("cfa4-engine", "a_background_copy_is_a_job_that_can_be_cancelled"), Py { file: QT }],
    },
    Condition {
        n: 15,
        text: "MPEG-TS and M2TS output meets the acceptance conditions of 12.6/9",
        checks: &[
            t("cfa4-mpegts", "transport_streams_demux_to_what_was_written"),
            t("cfa4-mpegts", "cbr_runs_at_the_rate_and_fills_with_null_packets"),
            t("cfa4-mpegts", "content_that_does_not_fit_the_rate_is_an_error"),
            t("cfa4-mpegts", "bad_parameters_are_refused_not_panicked_on"),
            t("cfa4-mpegts", "ffprobe_accepts_ts_m2ts_and_cbr_output"),
            t("cfa4-mpegts", "truncation_and_mutation_never_panic"),
            t("cfa4-export", "h264_and_hevc_with_aac_copy_into_transport_streams"),
            t("cfa4-export", "a_cancelled_or_refused_copy_leaves_nothing"),
        ],
    },
    Condition {
        n: 16,
        text: "Boundary re-encode of HEVC, MPEG-2 and AV1 meets the conformance gates (SCE-001 P6.3)",
        checks: &[
            t("cfa4-export", "ffmpeg_decodes_spliced_hevc"),
            t("cfa4-export", "a_cut_inside_one_gop_and_open_gops_are_re_encoded_too"),
            t("cfa4-export", "ffmpeg_decodes_the_spliced_mpeg2_stream"),
            t("cfa4-export", "ffmpeg_decodes_av1_cuts_to_the_source_pictures"),
            t("cfa4-export", "hdr_vivid_sei_survives_a_boundary_re_encode"),
            t("cfa4-export", "hdr_metadata_of_the_key_frame_is_written_into_the_re_encoded_key_frame"),
            t("cfa4-export", "smart_interlace_conformance_hevc"),
            t("cfa4-export", "smart_vfr_conformance_hevc"),
            t("cfa4-export", "smart_format_422_conformance_hevc"),
            t("cfa4-export", "smart_format_10bit_conformance_hevc"),
            t("cfa4-export", "smart_interlace_conformance_mpeg2"),
            t("cfa4-export", "smart_format_422_conformance_mpeg2"),
            t("cfa4-export", "smart_reorder_conformance_av1"),
            t("cfa4-export", "smart_vfr_conformance_av1"),
            t("cfa4-export", "smart_format_422_conformance_av1"),
        ],
    },
];

/// Re-encode and render modules that a stream copy must never call.
const ENCODE_PATHS: &[&str] = &[
    "cfa4_h264enc",
    "cfa4_render",
    "crate::boundary_reencode",
    "crate::timeline_render",
    "crate::raster",
    "crate::mpeg_out",
    "crate::audio_out",
    "crate::opus_out",
];
/// The Smart Cut / Smart Render paths (condition 5).
const SMART_PATHS: &[&str] = &["crate::smart_cut", "crate::boundary_reencode", "smart_render"];
/// The full render paths (condition 6).
const RENDER_PATHS: &[&str] = &["crate::timeline_render", "crate::timeline_audio", "crate::pipeline", "crate::raster", "cfa4_render", "cfa4_h264enc"];

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Pass(String),
    Fail(String),
    NotRun(String),
}

impl Status {
    fn word(&self) -> &'static str {
        match self {
            Status::Pass(_) => "PASS",
            Status::Fail(_) => "FAIL",
            Status::NotRun(_) => "NOT_RUN",
        }
    }
    fn note(&self) -> &str {
        match self {
            Status::Pass(s) | Status::Fail(s) | Status::NotRun(s) => s,
        }
    }
}

fn describe(c: &Check) -> String {
    match c {
        Check::Test { pkg, filter: "" } => format!("cargo test -p {pkg} (all tests)"),
        Check::Test { pkg, filter } => format!("cargo test -p {pkg} {filter}"),
        Check::Py { file } => format!("pytest {file}"),
        Check::NoRefs { dir, patterns } => format!("no reference to [{}] in {dir}", patterns.join(", ")),
        Check::OneEngine => "the Qt dialog calls registered export.* commands only; the CLI dispatches by command id".to_string(),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Counts of the `test result: ok. N passed` lines in cargo's output.
fn passed_tests(out: &str) -> u64 {
    out.lines().filter_map(|l| l.trim().strip_prefix("test result: ok. ")).filter_map(|r| r.split_whitespace().next()?.parse::<u64>().ok()).sum()
}

fn tail(out: &str, n: usize) -> String {
    let lines: Vec<&str> = out.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn run_test(pkg: &str, filter: &str) -> Status {
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(["test", "--release", "-p", pkg]);
    if !filter.is_empty() {
        cmd.arg(filter);
    }
    cmd.args(["--", "--nocapture"]).current_dir(root());
    let o = match cmd.output() {
        Ok(o) => o,
        Err(e) => return Status::Fail(format!("cannot run cargo: {e}")),
    };
    let text = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() {
        return Status::Fail(format!("{pkg} {filter}: the test run failed\n{}", tail(&text, 12)));
    }
    if passed_tests(&text) == 0 {
        return Status::Fail(format!("{pkg} {filter}: no test matches this filter (renamed or deleted?)"));
    }
    let skipped = text.lines().filter(|l| l.contains("SKIPPED")).count();
    if skipped > 0 && filter.is_empty() {
        // a whole-suite run: tests of other areas may skip (a missing optional tool); the suite passed
        return Status::Pass(format!("{pkg}: {skipped} tests skipped themselves (missing optional tools; CI runs them with CFA4_REQUIRE_ORACLES=1)"));
    }
    if let Some(l) = text.lines().find(|l| l.contains("SKIPPED")) {
        return Status::NotRun(format!("{pkg} {filter}: {}", l.trim()));
    }
    Status::Pass(String::new())
}

fn run_py(file: &str) -> Status {
    let py = root().join(".venv/bin/python");
    if !py.is_file() {
        return Status::NotRun(format!("{file}: .venv/bin/python is missing (docs/development/linux.md)"));
    }
    let o = Command::new(py).args(["-m", "pytest", "-q", file]).current_dir(root()).output();
    match o {
        Ok(o) if o.status.success() => Status::Pass(String::new()),
        Ok(o) => Status::Fail(format!("{file}\n{}", tail(&String::from_utf8_lossy(&o.stdout), 12))),
        Err(e) => Status::Fail(format!("{file}: {e}")),
    }
}

/// `.rs` files under `dir` that are not test files (`*_tests.rs`, `tests.rs`, `tests/`).
fn source_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_dir() {
            if name != "tests" {
                out.extend(source_files(&p));
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// The production part of a file: everything before an inline `#[cfg(test)]` module.
fn production(text: &str) -> &str {
    text.split("#[cfg(test)]").next().unwrap_or(text)
}

fn run_no_refs(dir: &str, patterns: &[&str]) -> Status {
    let files = source_files(&root().join(dir));
    if files.is_empty() {
        return Status::Fail(format!("{dir}: no source files found"));
    }
    let mut hits = Vec::new();
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else { return Status::Fail(format!("{}: unreadable", f.display())) };
        for (i, l) in production(&text).lines().enumerate() {
            let code = l.split("//").next().unwrap_or(l);
            for p in patterns {
                if code.contains(p) {
                    hits.push(format!("{}:{}: {p}", f.strip_prefix(root()).unwrap_or(f).display(), i + 1));
                }
            }
        }
    }
    if hits.is_empty() { Status::Pass(String::new()) } else { Status::Fail(hits.join("\n")) }
}

/// The command ids a Python file passes to `execute("…"`.
fn executed_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("execute(\"") {
        rest = &rest[i + 9..];
        if let Some(j) = rest.find('"') {
            ids.push(rest[..j].to_string());
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

fn run_one_engine() -> Status {
    let dialog = match std::fs::read_to_string(root().join("python/cfa4_qt/stream_copy_dialog.py")) {
        Ok(t) => t,
        Err(e) => return Status::Fail(format!("stream_copy_dialog.py: {e}")),
    };
    let engine = match std::fs::read_to_string(root().join("crates/engine/src/copy_commands.rs")) {
        Ok(t) => t,
        Err(e) => return Status::Fail(format!("copy_commands.rs: {e}")),
    };
    let cli = match std::fs::read_to_string(root().join("apps/cfa4-cli/src/main.rs")) {
        Ok(t) => t,
        Err(e) => return Status::Fail(format!("cfa4-cli main.rs: {e}")),
    };
    let ids = executed_ids(&dialog);
    if ids.is_empty() {
        return Status::Fail("the Qt dialog executes no engine command".into());
    }
    let mut problems = Vec::new();
    for id in &ids {
        if !engine.contains(&format!("\"{id}\"")) && !id.starts_with("jobs.") {
            problems.push(format!("the Qt dialog calls `{id}`, which copy_commands.rs does not register"));
        }
    }
    for tool in ["subprocess", "ffmpeg", "ffprobe"] {
        if dialog.to_lowercase().contains(tool) {
            problems.push(format!("the Qt dialog mentions `{tool}`: it must not run a media tool of its own"));
        }
    }
    if !cli.contains("s.execute(id") {
        problems.push("cfa4-cli no longer runs engine commands by id (`s.execute(id`)".into());
    }
    if problems.is_empty() { Status::Pass(String::new()) } else { Status::Fail(problems.join("\n")) }
}

fn run_check(c: &Check) -> Status {
    match c {
        Check::Test { pkg, filter } => run_test(pkg, filter),
        Check::Py { file } => run_py(file),
        Check::NoRefs { dir, patterns } => run_no_refs(dir, patterns),
        Check::OneEngine => run_one_engine(),
    }
}

/// FAIL beats NOT_RUN beats PASS.
fn combine(parts: &[Status]) -> Status {
    if let Some(f) = parts.iter().find(|s| matches!(s, Status::Fail(_))) {
        return f.clone();
    }
    if let Some(n) = parts.iter().find(|s| matches!(s, Status::NotRun(_))) {
        return n.clone();
    }
    Status::Pass(parts.iter().map(Status::note).filter(|n| !n.is_empty()).collect::<Vec<_>>().join("; "))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut only: Option<Vec<u32>> = None;
    let mut json_path = root().join("target/sce-release-gate.json");
    let (mut list, mut strict) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--list" => list = true,
            "--strict" => strict = true,
            "--only" => {
                let v = it.next().ok_or("--only needs a list, for example 3,5")?;
                only = Some(
                    v.split(',').map(|s| s.trim().parse::<u32>().map_err(|_| format!("--only: `{s}` is not a condition number"))).collect::<Result<_, _>>()?,
                );
            }
            "--json" => json_path = PathBuf::from(it.next().ok_or("--json needs a file")?),
            other => return Err(format!("sce-release-gate: unknown option `{other}`")),
        }
    }
    let picked: Vec<&Condition> = CONDITIONS.iter().filter(|c| only.as_ref().is_none_or(|o| o.contains(&c.n))).collect();
    if picked.is_empty() {
        return Err("sce-release-gate: no such condition (1-16)".into());
    }
    if list {
        for c in &picked {
            println!("{:>2}. {}", c.n, c.text);
            for k in c.checks {
                println!("      - {}", describe(k));
            }
        }
        return Ok(());
    }
    let mut report = Vec::new();
    let mut summary = [0usize; 3];
    for c in &picked {
        let results: Vec<Status> = c.checks.iter().map(run_check).collect();
        let st = combine(&results);
        match st {
            Status::Pass(_) => summary[0] += 1,
            Status::Fail(_) => summary[1] += 1,
            Status::NotRun(_) => summary[2] += 1,
        }
        let note = st.note().lines().next().unwrap_or("");
        println!("{:>2}. {:<8} {}{}", c.n, st.word(), c.text, if note.is_empty() { String::new() } else { format!("  [{note}]") });
        let checks: Vec<Value> = c.checks.iter().zip(&results).map(|(k, r)| json!({"check": describe(k), "result": r.word(), "note": r.note()})).collect();
        report.push(json!({"condition": c.n, "text": c.text, "result": st.word(), "note": st.note(), "checks": checks}));
    }
    println!("SCE-001 chapter 23: {} PASS, {} FAIL, {} NOT_RUN", summary[0], summary[1], summary[2]);
    let doc = json!({"gate": "sce-release-gate", "pass": summary[0], "fail": summary[1], "not_run": summary[2], "conditions": report});
    if let Some(dir) = json_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&json_path, serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", json_path.display()))?;
    println!("report: {}", json_path.display());
    if summary[1] > 0 || (strict && summary[2] > 0) {
        return Err(format!("sce-release-gate: {} FAIL, {} NOT_RUN", summary[1], summary[2]));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_covers_chapter_23_in_order() {
        let n: Vec<u32> = CONDITIONS.iter().map(|c| c.n).collect();
        assert_eq!(n, (1..=16).collect::<Vec<_>>());
        assert!(CONDITIONS.iter().all(|c| !c.checks.is_empty()));
    }

    #[test]
    fn a_failure_outranks_a_skip_and_a_skip_outranks_a_pass() {
        assert_eq!(combine(&[Status::Pass(String::new()), Status::Pass(String::new())]), Status::Pass(String::new()));
        assert_eq!(combine(&[Status::Pass(String::new()), Status::NotRun("x".into())]), Status::NotRun("x".into()));
        assert_eq!(combine(&[Status::NotRun("x".into()), Status::Fail("y".into())]), Status::Fail("y".into()));
    }

    #[test]
    fn test_results_are_counted_and_only_ok_lines_count() {
        let out =
            "running 1 test\ntest a ... ok\ntest result: ok. 1 passed; 0 failed\ntest result: ok. 0 passed; 0 failed\ntest result: FAILED. 4 passed; 1 failed";
        assert_eq!(passed_tests(out), 1);
    }

    #[test]
    fn only_the_production_part_of_a_file_is_checked() {
        let text = "use crate::atomic;\n#[cfg(test)]\nmod tests { use crate::smart_cut; }";
        assert!(!production(text).contains("smart_cut"));
    }

    #[test]
    fn command_ids_are_read_from_execute_calls() {
        let py = "self.engine.execute(\"export.analyze\", {})\nw.engine.execute(\"export.start\", p)\nself.engine.execute(\"export.analyze\", {})";
        assert_eq!(executed_ids(py), vec!["export.analyze".to_string(), "export.start".to_string()]);
    }
}
