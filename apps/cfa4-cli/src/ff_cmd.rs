//! `cfa4-cli ff`: the engine calls an ffmpeg-style command line stands for (FF-1, `docs/cli-ff.md`).
//!
//! `--dry-run` prints them as JSON. Running them is FF-2.

use crate::ff_args::FfJob;
use cfa4_time::Tick;
use serde_json::{Value, json};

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
    fn ss_is_exact_ticks_not_float_seconds() {
        let v = dry("-i a -ss 0.333333333 o.mp4");
        assert_eq!(v["calls"][2]["params"]["startTime"], json!((i128::from(cfa4_time::TICKS_PER_SECOND) * 333_333_333 / 1_000_000_000) as i64));
        assert!(v["calls"][2]["params"].get("startSeconds").is_none());
    }
}
