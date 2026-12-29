//! `cfa4-cli render-worker`: the worker side of a sliced render (KDN-14, slice S2b of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! It is started by the process side (`cfa4_render_slices::ProcessWorker`), opens the project once
//! (`--project p.fcproj` or `--demo`), answers the render-contracts version handshake on standard
//! input and output, and then renders each slice job, a time range in ticks, into the file the job
//! names, with the export command (`file.exportMedia`, custom range). The export format comes from
//! `--preset name` or `--format f` (and `--settings json`), the same options as `export`.
//!
//! A refusal by the export command is not retryable (the same project and range refuse again); a
//! panic is caught by `serve` and is retryable.

use std::io::{BufReader, stdin, stdout};

use cfa4_render_slices::{SliceRun, serve};
use serde_json::{Value, json};

use crate::Backend;
use crate::args::Args;

/// Run until the input ends; the exit code is 0 after a clean end, 2 after a protocol failure.
pub fn run(a: &Args) -> i32 {
    let Backend::Local(mut session) = Backend::open(a) else {
        crate::usage("render-worker runs on its own project: use --project p.fcproj or --demo, not --bridge")
    };
    let preset = a.opt("--preset").map(str::to_string);
    let format = a.opt("--format").map(str::to_string);
    if preset.is_none() && format.is_none() {
        crate::usage("render-worker: give --preset or --format");
    }
    let settings: Option<Value> = a.opt("--settings").map(|s| serde_json::from_str(s).unwrap_or_else(|e| crate::usage(format!("--settings: {e}"))));
    let mut render = |job: &SliceRun| -> Result<u64, (String, bool)> {
        let mut p = json!({
            "path": job.output,
            "wait": true,
            "range": "custom",
            "startTime": job.start.0,
            "endTime": job.end.0,
        });
        if let Some(x) = &preset {
            p["preset"] = json!(x);
        }
        if let Some(x) = &format {
            p["format"] = json!(x);
        }
        if let Some(x) = &settings {
            p["settings"] = x.clone();
        }
        let rate = session.sequence_rate();
        match session.execute("file.exportMedia", p) {
            Ok(_) => Ok(u64::try_from(rate.frame_at(job.end) - rate.frame_at(job.start)).unwrap_or(0)),
            Err(e) => Err((e.to_string(), false)),
        }
    };
    match serve(BufReader::new(stdin().lock()), stdout().lock(), &mut render) {
        Ok(()) => 0,
        Err(e) => {
            crate::diag(format_args!("cfa4-cli: render-worker: {e}"));
            2
        }
    }
}
