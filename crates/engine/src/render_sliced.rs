// SPDX-License-Identifier: GPL-3.0-or-later
//! `render.sliced`: render the project in slices by separate worker processes and join them
//! (KDN-14, slice S6 of `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! The pieces are the earlier slices: the range is cut into frame-aligned slices, the number of
//! workers comes from [`cfa4_tasks::choose_workers`] (S4), each slice is rendered by a worker
//! process (`cfa4-cli render-worker`, S2b) and the slice files are joined and read back
//! ([`cfa4_render_slices::join_slices`], S3).
//!
//! **Safety:** the command never takes a program from its parameters. The worker program is the
//! one the host set at startup ([`set_worker_program`]; the CLI sets itself), the arguments are
//! built here, there is no shell. The project must be saved and unchanged, because the workers
//! open the file on disk.
//!
//! The result is MP4 or MOV: those are the containers the join can read back. Another extension
//! is refused, not rendered in one piece behind the caller's back.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cfa4_isobmff::Brand;
use cfa4_render_slices::{ProcessWorker, SliceRange, join_slices};
use cfa4_tasks::slice_run::{RunPolicy, SliceJob, run_slices};
use cfa4_tasks::{MAX_WORKERS, WorkerNeed, choose_workers};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::export_tools::{range_with_warnings, sequence_param};
use crate::{EngineError, Result, Session};

/// The most slices one call may ask for.
pub const MAX_SLICES: u64 = 512;
const DEFAULT_WORKERS_CAP: u64 = 4;
const MAX_SETTINGS_BYTES: usize = 8 * 1024;
const MAX_NAME_BYTES: usize = 256;

static WORKER_PROGRAM: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The program that renders slices (an absolute path of a `cfa4-cli`); set once by the host.
pub fn set_worker_program(program: PathBuf) {
    if let Ok(mut g) = WORKER_PROGRAM.lock() {
        *g = Some(program);
    }
}

fn worker_program() -> Option<PathBuf> {
    WORKER_PROGRAM.lock().ok().and_then(|g| g.clone())
}

/// The slice boundaries: `n` frame-aligned ranges that cover `[start, start + duration)` exactly,
/// with no gap and no overlap. Fewer than `n` when there are fewer frames; empty for no frames.
pub fn split_range(rate: cfa4_time::FrameRate, start: Tick, duration: Tick, n: u64) -> Vec<SliceRange> {
    let f0 = rate.frame_at(start);
    let f1 = rate.frame_at(start + duration);
    let total = f1.saturating_sub(f0);
    if total <= 0 || n == 0 {
        return Vec::new();
    }
    let n = i64::try_from(n).unwrap_or(i64::MAX).min(total);
    let cut = |i: i64| -> i64 { f0 + i128_div(total, i, n) };
    (0..n).map(|i| SliceRange { start: tick_at(rate, start, f0, cut(i)), end: tick_at(rate, start + duration, f1, cut(i + 1)) }).collect()
}

/// `total * i / n` without overflow.
fn i128_div(total: i64, i: i64, n: i64) -> i64 {
    i64::try_from(i128::from(total) * i128::from(i) / i128::from(n.max(1))).unwrap_or(total)
}

/// The tick of frame `f`; the exact edge (`edge`, at frame `edge_frame`) when `f` is that frame, so
/// the first slice starts and the last one ends exactly where the range does.
fn tick_at(rate: cfa4_time::FrameRate, edge: Tick, edge_frame: i64, f: i64) -> Tick {
    if f == edge_frame { edge } else { rate.tick_of(f) }
}

fn render(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "render.sliced";
    let out = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?.to_string();
    let program = worker_program().ok_or_else(|| bad(cmd, "this host has no render worker program"))?;
    if !program.is_absolute() {
        return Err(bad(cmd, "the render worker program must be an absolute path"));
    }
    let project_path = s.path.clone().ok_or_else(|| bad(cmd, "save the project first: the workers open the file"))?;
    if s.saved_revision != s.revision {
        return Err(bad(cmd, "the project has unsaved changes: save it first, the workers open the file"));
    }
    let out_path = PathBuf::from(&out);
    let ext = out_path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    let brand = match ext.as_str() {
        "mp4" => Brand::Mp4,
        "mov" => Brand::Mov,
        _ => return Err(bad(cmd, "a sliced render joins MP4 or MOV files: give a `path` ending in .mp4 or .mov")),
    };
    let mut args = vec!["--project".to_string(), project_path, "render-worker".to_string()];
    for (key, flag) in [("preset", "--preset"), ("format", "--format")] {
        if let Some(v) = str_p(p, key) {
            if v.len() > MAX_NAME_BYTES || v.contains('\0') {
                return Err(bad(cmd, format!("`{key}` is too long or contains a NUL")));
            }
            args.push(flag.to_string());
            args.push(v.to_string());
        }
    }
    if args.len() == 3 {
        return Err(bad(cmd, "need `preset` or `format`"));
    }
    if let Some(v) = p.get("settings").filter(|v| !v.is_null()) {
        let text = v.to_string();
        if text.len() > MAX_SETTINGS_BYTES {
            return Err(bad(cmd, "`settings` is too large"));
        }
        args.push("--settings".to_string());
        args.push(text);
    }
    let seq = sequence_param(s, p, cmd)?;
    let project = s.project.clone();
    let (range, _warnings) = range_with_warnings(s, &project, seq, p.get("range"), p, cmd)?;
    let rate = s.sequence_rate();
    let range = match range {
        Some(r) => r,
        // the same default as `file.exportMedia`: the In and Out marks, else the whole sequence
        None => cfa4_export::export_range(&project, seq, &cfa4_export::ExportSettings::default()).map_err(|e| bad(cmd, e.to_string()))?,
    };
    let cap = u64_p(p, "maxWorkers").unwrap_or(DEFAULT_WORKERS_CAP).clamp(1, MAX_WORKERS as u64);
    let choice = choose_workers(&cfa4_tasks::sample(), &WorkerNeed { cap: usize::try_from(cap).unwrap_or(1), ..WorkerNeed::default() });
    let workers = choice.workers.len();
    let want = u64_p(p, "slices").unwrap_or((workers as u64).saturating_mul(2));
    if want == 0 || want > MAX_SLICES {
        return Err(bad(cmd, format!("`slices` must be 1 to {MAX_SLICES}")));
    }
    let ranges = split_range(rate, range.start, range.duration, want);
    if ranges.is_empty() {
        return Err(bad(cmd, "the range has no frames"));
    }
    let timeout = Duration::from_secs(u64_p(p, "timeoutSeconds").unwrap_or(3600).clamp(1, 86_400));
    let parent = out_path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let work = parent.join(format!(
        ".render-slices-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
    ));
    std::fs::create_dir(&work).map_err(|e| EngineError::Other(format!("cannot create the slice folder {}: {e}", work.display())))?;
    let result = run_and_join(&program, args, &work, &ext, ranges, workers, timeout, &out_path, brand);
    let _ = std::fs::remove_dir_all(&work);
    let (report, attempts, slices) = result.map_err(|e| EngineError::Other(format!("render.sliced: {e}")))?;
    Ok(json!({
        "path": report.path.to_string_lossy(),
        "bytes": report.bytes,
        "slices": slices,
        "workers": workers,
        "attempts": attempts,
        "samples": report.samples,
        "limitedBy": choice.limited_by.iter().map(|l| format!("{l:?}")).collect::<Vec<_>>(),
        "gpuFallback": choice.gpu_fallback,
    }))
}

#[allow(clippy::too_many_arguments)]
fn run_and_join(
    program: &Path,
    args: Vec<String>,
    work: &Path,
    ext: &str,
    ranges: Vec<SliceRange>,
    workers: usize,
    timeout: Duration,
    out: &Path,
    brand: Brand,
) -> std::result::Result<(cfa4_render_slices::JoinReport, Vec<u32>, usize), String> {
    let n = ranges.len();
    let worker = ProcessWorker { program: program.to_path_buf(), args, output_dir: work.to_path_buf(), extension: ext.to_string(), ranges, timeout };
    let jobs: Vec<SliceJob> = (0..n)
        .map(|i| SliceJob { index: u32::try_from(i).unwrap_or(u32::MAX), first_segment: u32::try_from(i).unwrap_or(u32::MAX), segment_count: 1 })
        .collect();
    let run = run_slices(&worker, &jobs, &RunPolicy { workers, max_attempts: 2 }, &AtomicBool::new(false)).map_err(|e| e.to_string())?;
    let files: Vec<PathBuf> = run.outputs.iter().map(|o| o.path.clone()).collect();
    let report = join_slices(&files, out, brand).map_err(|e| e.to_string())?;
    Ok((report, run.attempts, n))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "render.sliced",
        label: "Sliced Render",
        menu: &[],
        shortcut: None,
        params: r#"{"path":str,"preset":str,"format":str,"settings":obj,"range":str,"slices":int,"maxWorkers":int,"timeoutSeconds":int}"#,
        enabled: always,
        run: render,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_time::FrameRate;

    fn rate() -> FrameRate {
        FrameRate::new(25, 1)
    }

    #[test]
    fn slices_cover_the_range_exactly_without_gap_or_overlap() {
        let r = rate();
        let start = r.tick_of(10);
        let dur = r.tick_of(110) - start;
        for n in [1, 2, 3, 7, 100, 101, 500] {
            let s = split_range(r, start, dur, n);
            assert_eq!(s.len() as u64, n.min(100), "n = {n}");
            assert_eq!(s[0].start, start);
            assert_eq!(s.last().map(|x| x.end), Some(start + dur));
            for w in s.windows(2) {
                assert_eq!(w[0].end, w[1].start, "no gap, no overlap");
            }
            assert!(s.iter().all(|x| x.end > x.start), "no empty slice");
        }
    }

    #[test]
    fn nothing_to_split_is_empty_not_a_panic() {
        let r = rate();
        assert!(split_range(r, Tick::ZERO, Tick::ZERO, 4).is_empty());
        assert!(split_range(r, Tick::ZERO, r.tick_of(10), 0).is_empty());
        assert_eq!(split_range(r, Tick::ZERO, r.tick_of(1), u64::MAX).len(), 1);
    }
}
