//! `cfa4-cli ff`: the engine calls an ffmpeg-style command line stands for (FF-1, `docs/cli-ff.md`).
//!
//! `--dry-run` prints them as JSON. Running them is FF-2.

use crate::args::Args;
use crate::ff_args::FfJob;
use cfa4_time::Tick;
use serde_json::{Value, json};

/// Version of the `--dry-run` JSON, for scripts that read it (CFA4-FF-CLI-001 §8, NY-7): a change to its
/// shape is a new number and a new golden test.
pub const SCHEMA_VERSION: u32 = 1;

/// The engine command sequence for `job`. `"$import.items"` stands for the item ids `file.import` returns.
pub fn plan(job: &FfJob) -> Value {
    let mut export = json!({"path": job.output, "wait": true});
    if let Some(f) = &job.format {
        export["format"] = json!(f);
    }
    if let Some(p) = &job.preset {
        export["preset"] = json!(p);
    }
    if let Some(a) = job.audio_codec {
        export["audioCodec"] = json!(a);
    }
    if let Some(k) = job.bitrate_kbps {
        export["bitrateKbps"] = json!(k);
        export["bitrateMode"] = json!("vbr1Pass");
    }
    if let Some(c) = job.crf {
        export["bitrateMode"] = json!("crf");
        export["crf"] = json!(c);
    }
    if let Some((w, h)) = job.size {
        export["width"] = json!(w);
        export["height"] = json!(h);
    }
    if let Some((n, d)) = job.fps {
        // the engine takes a float frame rate; the exact N/D stays in `notes`
        export["fps"] = json!(f64::from(n) / f64::from(d));
    }
    if job.no_audio {
        export["audio"] = json!(false);
    }
    if job.start.is_some() || job.end.is_some() {
        export["range"] = json!("custom");
        if let Some(Tick(t)) = job.start {
            export["startTime"] = json!(t);
        }
        if let Some(Tick(t)) = job.end {
            export["endTime"] = json!(t);
        }
    }
    let mut notes: Vec<String> = Vec::new();
    if let Some((n, d)) = job.fps {
        notes.push(format!("-r {n}/{d} is passed to the engine as a float `fps`"));
    }
    if job.copy_video || job.copy_audio {
        notes.push("stream copy runs only where smart render / re-wrap can do it (FF-2)".to_string());
    }
    json!({
        "schema_version": SCHEMA_VERSION,
        "input": job.input,
        "output": job.output,
        "overwrite": match job.overwrite { Some(true) => "allow", Some(false) => "never", None => "error-if-exists" },
        "calls": [
            {"command": "file.import", "params": {"paths": [job.input]}},
            {"command": "file.newSequence", "params": {"name": "ff", "fromItems": "$import.items"}},
            {"command": "file.exportMedia", "params": export},
        ],
        "notes": notes,
    })
}

/// Why `job` cannot run, before the engine is touched: a usage error (exit 2) or a runtime error (exit 1).
pub enum Refusal {
    Usage(String),
    Failed(String),
}

/// Checks that need only the job and whether the files exist (FF-2).
pub fn preflight(job: &FfJob, input_exists: bool, output_exists: bool) -> Result<(), Refusal> {
    if job.copy_video || job.copy_audio {
        return Err(Refusal::Usage("stream copy (-c copy) is not supported yet: use a codec, or `cfa4-cli export` with smart render".into()));
    }
    if !input_exists {
        return Err(Refusal::Failed(format!("{}: no such file", job.input)));
    }
    if output_exists && job.overwrite != Some(true) {
        let why = if job.overwrite == Some(false) { "-n" } else { "no -y" };
        return Err(Refusal::Failed(format!("{}: file exists ({why}); pass -y to overwrite", job.output)));
    }
    Ok(())
}

/// Runs the job on the engine and returns the engine's export result.
pub async fn run(a: &Args, job: &FfJob) -> Result<Value, Refusal> {
    preflight(job, std::path::Path::new(&job.input).exists(), std::path::Path::new(&job.output).exists())?;
    let calls = plan(job);
    let calls = calls["calls"].as_array().cloned().unwrap_or_default();
    let param = |i: usize| calls.get(i).and_then(|c| c.get("params")).cloned().unwrap_or(json!({}));
    let mut b = crate::Backend::open(a);
    let imported = b.exec("file.import", param(0)).await.map_err(|e| Refusal::Failed(format!("import: {e}")))?;
    if let Some(e) = imported["errors"].as_array().and_then(|e| e.first()) {
        return Err(Refusal::Failed(format!("import: {e}")));
    }
    let items = imported["items"].clone();
    if items.as_array().is_none_or(Vec::is_empty) {
        return Err(Refusal::Failed(format!("{}: nothing could be imported", job.input)));
    }
    let mut seq = param(1);
    seq["fromItems"] = items;
    b.exec("file.newSequence", seq).await.map_err(|e| Refusal::Failed(format!("sequence: {e}")))?;
    b.exec("file.exportMedia", param(2)).await.map_err(|e| Refusal::Failed(format!("export: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ff_args::parse;

    fn dry(s: &str) -> Value {
        plan(&parse(&s.split_whitespace().map(str::to_string).collect::<Vec<_>>()).unwrap())
    }

    #[test]
    fn dry_run_golden() {
        let v = dry("-i in.mov -ss 1.5 -t 2 -c:v libx264 -crf 20 -s 1280x720 -r 25 -an -y out.mp4");
        let t = cfa4_time::TICKS_PER_SECOND;
        assert_eq!(
            v,
            json!({
                "schema_version": 1,
                "input": "in.mov", "output": "out.mp4", "overwrite": "allow",
                "calls": [
                    {"command": "file.import", "params": {"paths": ["in.mov"]}},
                    {"command": "file.newSequence", "params": {"name": "ff", "fromItems": "$import.items"}},
                    {"command": "file.exportMedia", "params": {
                        "path": "out.mp4", "wait": true, "format": "h264", "bitrateMode": "crf", "crf": 20,
                        "width": 1280, "height": 720, "fps": 25.0, "audio": false,
                        "range": "custom", "startTime": t * 3 / 2, "endTime": t * 7 / 2
                    }},
                ],
                "notes": ["-r 25/1 is passed to the engine as a float `fps`"],
            })
        );
    }

    #[test]
    fn preflight_refusals() {
        let job = |s: &str| parse(&s.split_whitespace().map(str::to_string).collect::<Vec<_>>()).unwrap();
        assert!(matches!(preflight(&job("-i a -c copy o.mp4"), true, false), Err(Refusal::Usage(_))));
        assert!(matches!(preflight(&job("-i a o.mp4"), false, false), Err(Refusal::Failed(_))));
        assert!(matches!(preflight(&job("-i a o.mp4"), true, true), Err(Refusal::Failed(_))));
        assert!(matches!(preflight(&job("-i a -n o.mp4"), true, true), Err(Refusal::Failed(_))));
        assert!(preflight(&job("-i a -y o.mp4"), true, true).is_ok());
        assert!(preflight(&job("-i a o.mp4"), true, false).is_ok());
    }

    #[test]
    fn ss_is_exact_ticks_not_float_seconds() {
        let v = dry("-i a -ss 0.333333333 o.mp4");
        assert_eq!(v["calls"][2]["params"]["startTime"], json!((i128::from(cfa4_time::TICKS_PER_SECOND) * 333_333_333 / 1_000_000_000) as i64));
        assert!(v["calls"][2]["params"].get("startSeconds").is_none());
    }
}
