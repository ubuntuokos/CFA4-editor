//! Clip ▸ HDR Vivid Analysis… (H4, statistical mode): the per-frame HDR Vivid dynamic metadata of a
//! video clip, written to a sidecar JSON file.
//!
//! `clip.hdrVividAnalyze {clip?, path, filter=8, sensitivity=50, maxFrames=100000}` decodes every
//! sequence frame of the clip at reduced size, takes the maxRGB of each pixel in the PQ domain
//! ([`cfa4_hdrvivid::stats`]: minimum, average, 10-90 % spread, maximum), marks the scene changes
//! with the shot detector of Scene Edit Detection, filters the statistics over time (T/UWA
//! 005.1-2022 A.4) and writes, per frame, the statistics and the `itu_t_t35_payload()` bytes. The
//! file is an analysis result: nothing in the project changes, and the export does not read it yet
//! (the per-frame metadata path to the encoders is a separate plan).
//!
//! The pixels are read as the working colour space delivers them (linear light, 1.0 = 203 cd/m2)
//! and taken as BT.2020 primaries: no gamut conversion is applied, so for content of another
//! gamut the figures are an approximation (see the `cfa4-hdrvivid` README).

use cfa4_color::REFERENCE_WHITE_NITS;
use cfa4_hdrvivid::Framing;
use cfa4_hdrvivid::apply::pq_oetf;
use cfa4_hdrvivid::stats::{FrameStats, StatsAccumulator, TemporalFilter, statistical_dynamic};
use cfa4_project::TrackKind;
use cfa4_render::scene::{SceneDetector, SceneOptions};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, f64_p, has_seq, u64_p};
use crate::{EngineError, Result, Session};

/// Longest side of the frames analysed (speed; the statistics need no detail).
const ANALYSIS_WIDTH: f64 = 480.0;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "clip.hdrVividAnalyze",
        label: "HDR Vivid Analysis…",
        menu: &["Clip"],
        shortcut: None,
        params: r#"{"clip":id?,"path":string,"filter":1..64=8,"sensitivity":0..100=50,"maxFrames":n=100000}"#,
        enabled: has_video_clip,
        run: analyze,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

fn has_video_clip(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    let q = s.active_sequence().ok_or("no sequence is open")?;
    let any = s.state.selection.iter().any(|c| q.find_item(*c).is_some_and(|(t, _)| q.track(t).is_some_and(|t| t.kind == TrackKind::Video)));
    if any { Ok(()) } else { Err("select a video clip in the timeline".into()) }
}

/// The maxRGB statistics of one decoded frame: linear RGBA f32 (1.0 = reference white) to the
/// PQ-coded maxRGB of each pixel.
fn frame_stats(linear_rgba: &[f32]) -> FrameStats {
    let to_pq = |v: f32| pq_oetf((f64::from(v.max(0.0)) * REFERENCE_WHITE_NITS / 10_000.0).min(1.0));
    let mut acc = StatsAccumulator::new();
    for px in linear_rgba.chunks_exact(4) {
        let m = px.iter().take(3).fold(0.0_f32, |a, &v| if v.is_finite() { a.max(v) } else { a });
        acc.push_rgb([to_pq(m); 3]);
    }
    acc.finish()
}

fn analyze(s: &mut Session, p: &Value) -> Result<Value> {
    let path = p.get("path").and_then(Value::as_str).filter(|x| !x.trim().is_empty()).ok_or_else(|| bad("clip.hdrVividAnalyze", "path is required"))?;
    let filter = u64_p(p, "filter").unwrap_or(8).clamp(1, 64) as usize;
    let max_frames = u64_p(p, "maxFrames").unwrap_or(100_000).clamp(1, 1_000_000) as usize;
    let opts = SceneOptions { sensitivity: f64_p(p, "sensitivity").unwrap_or(50.0).clamp(0.0, 100.0) as f32, min_shot_frames: 6 };
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let fd = q.settings.frame_rate.frame_duration();
    let clip = crate::commands::clips_p(s, p)
        .into_iter()
        .find(|c| q.find_item(*c).is_some_and(|(t, _)| q.track(t).is_some_and(|t| t.kind == TrackKind::Video)))
        .ok_or_else(|| EngineError::Other("select a video clip in the timeline".into()))?;
    let (_, it) = q.find_item(clip).ok_or_else(|| EngineError::Other("the clip is not in the sequence".into()))?;
    let src = s.source(it.item).ok_or_else(|| EngineError::Other("the clip has no media to analyse".into()))?;
    let v = src.info().video.clone().ok_or_else(|| EngineError::Other("the clip has no video".into()))?;
    let n = ((it.duration.0 / fd.0.max(1)).max(1) as usize).min(max_frames);
    let scale = (ANALYSIS_WIDTH / f64::from(v.width.max(1))).min(1.0) as f32;
    let mut times = Vec::with_capacity(n);
    let mut raw = Vec::with_capacity(n);
    let mut det = SceneDetector::new();
    for j in 0..n {
        let t = it.start + cfa4_time::Tick(fd.0 * j as i64);
        let f = src
            .video_frame(cfa4_media::FrameRequest { time: it.source_time_at(t), scale })
            .map_err(|e| EngineError::Other(format!("can't decode frame {j}: {e}")))?;
        let (w, h, px) = f.to_linear_f32_decimated(1);
        det.push_rgba(&f.to_rgba8(), f.width as usize, f.height as usize);
        let _ = (w, h);
        times.push(t.0);
        raw.push(frame_stats(&px));
    }
    let cuts: std::collections::HashSet<usize> = det.cuts(&opts).into_iter().collect();
    let mut filt = TemporalFilter::new(filter);
    let mut frames = Vec::with_capacity(n);
    for (j, st) in raw.iter().enumerate() {
        let scene = cuts.contains(&j);
        let f = filt.push(*st, scene);
        let payload = statistical_dynamic(&f).write(Framing::T35).map_err(|e| EngineError::Other(format!("metadata of frame {j}: {e}")))?;
        let hex: String = payload.iter().map(|b| format!("{b:02x}")).collect();
        frames.push(json!({
            "time": times[j], "sceneChange": scene,
            "raw": stats_json(st), "filtered": stats_json(&f), "t35": hex,
        }));
    }
    let doc = json!({"format": "cfa4-hdrvivid-analysis", "version": 1, "mode": "statistical", "filter": filter, "frames": frames});
    let text = serde_json::to_string_pretty(&doc).map_err(|e| EngineError::Other(e.to_string()))?;
    std::fs::write(path, text).map_err(|e| EngineError::Other(format!("can't write {path}: {e}")))?;
    Ok(json!({"path": path, "frames": n, "sceneChanges": cuts.len()}))
}

fn stats_json(s: &FrameStats) -> Value {
    json!({"minimum": s.minimum, "average": s.average, "variance": s.variance, "maximum": s.maximum})
}
