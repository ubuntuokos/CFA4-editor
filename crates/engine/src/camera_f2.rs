//! F2 tracking adapters: wire the existing `cfa4-render` 2D trackers and `cfa4-objtrack`
//! SORT into the Camera Core tracking chain. No new `camera.track.*` commands (those
//! belong to CFA4-CAMERA-APPS-001).

use cfa4_camera_core::{GrayImage, PointTrackBackend, TrackRun, run_point_tracks};
use cfa4_geom::Vec2;
use cfa4_render::cftrack::{CorrTracker, LOST_PSR};
use cfa4_render::track::{Gray, Prepared, features, track_points};

fn to_render_gray(img: &GrayImage) -> Option<Gray> {
    if img.px.len() != img.w.checked_mul(img.h)? {
        return None;
    }
    Some(Gray { w: img.w, h: img.h, px: img.px.clone() })
}

/// Shi–Tomasi + Lucas–Kanade backend wrapping `cfa4_render::track`.
pub struct RenderPointTracker;

impl PointTrackBackend for RenderPointTracker {
    fn name(&self) -> &str {
        "shi-tomasi-lk"
    }

    fn track_points(&self, prev: &GrayImage, next: &GrayImage, pts: &[(f64, f64)]) -> Vec<Option<(f64, f64)>> {
        let (Some(a), Some(b)) = (to_render_gray(prev), to_render_gray(next)) else {
            return vec![None; pts.len()];
        };
        let pa = Prepared::new(a);
        let pb = Prepared::new(b);
        let vp: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.0, p.1)).collect();
        track_points(&pa, &pb, &vp).into_iter().map(|o| o.map(|p| (p.x, p.y))).collect()
    }
}

/// Detect features with the existing render tracker, then run the Camera Core chain.
pub fn track_features(frames: &[GrayImage], max_features: usize) -> Result<Vec<TrackRun>, String> {
    let first = frames.first().ok_or_else(|| "empty frame sequence".to_string())?;
    let g = to_render_gray(first).ok_or_else(|| "bad first frame".to_string())?;
    let region = [
        Vec2::new(1.0, 1.0),
        Vec2::new(first.w as f64 - 2.0, 1.0),
        Vec2::new(first.w as f64 - 2.0, first.h as f64 - 2.0),
        Vec2::new(1.0, first.h as f64 - 2.0),
    ];
    let feats = features(&g, &region, max_features.max(1), 5.0);
    if feats.is_empty() {
        return Err("no features".into());
    }
    let seeds: Vec<(f64, f64)> = feats.into_iter().map(|p| (f64::from(p[0]), f64::from(p[1]))).collect();
    run_point_tracks(&RenderPointTracker, frames, &seeds, 1).map_err(|e| e.to_string())
}

/// Correlation-filter track of one box, wrapping `cfa4_render::cftrack`.
pub fn track_correlation(frames: &[GrayImage], region: &[(f64, f64)]) -> Result<TrackRun, String> {
    if frames.len() < 2 {
        return Err("need at least 2 frames".into());
    }
    let first = to_render_gray(&frames[0]).ok_or_else(|| "bad first frame".to_string())?;
    let poly: Vec<Vec2> = region.iter().map(|p| Vec2::new(p.0, p.1)).collect();
    let mut tracker = CorrTracker::new(&first, &poly, false).ok_or_else(|| "correlation tracker init failed".to_string())?;
    let mut samples = Vec::new();
    let (cx, cy) = box_center(region).ok_or_else(|| "bad region".to_string())?;
    samples.push(cfa4_camera_core::TrackSample { frame: 0, xy: Some((cx, cy)), confidence: 1.0 });
    let mut status = cfa4_camera_core::TrackStatus::Active;
    let mut alive = 1usize;
    let mut last = (cx, cy);
    for (i, frame) in frames.iter().enumerate().skip(1) {
        let g = to_render_gray(frame).ok_or_else(|| "bad frame".to_string())?;
        match tracker.update(&g) {
            Some(step) if step.confidence >= LOST_PSR => {
                let p = step.transform.apply(Vec2::new(last.0, last.1));
                last = (p.x, p.y);
                alive += 1;
                let conf = (f64::from(step.confidence) / 20.0).clamp(0.0, 1.0);
                samples.push(cfa4_camera_core::TrackSample { frame: i, xy: Some(last), confidence: conf });
            }
            _ => {
                status = cfa4_camera_core::TrackStatus::Lost;
                samples.push(cfa4_camera_core::TrackSample { frame: i, xy: None, confidence: 0.0 });
            }
        }
    }
    if status == cfa4_camera_core::TrackStatus::Active {
        status = cfa4_camera_core::TrackStatus::Finished;
    }
    let survival = alive as f64 / frames.len() as f64;
    Ok(TrackRun { track_id: 1, method: "correlation".into(), samples, status, confidence: survival.clamp(0.0, 1.0), drift_px_per_frame: 0.0, survival })
}

fn box_center(region: &[(f64, f64)]) -> Option<(f64, f64)> {
    if region.is_empty() {
        return None;
    }
    let mut x = 0.0;
    let mut y = 0.0;
    for p in region {
        x += p.0;
        y += p.1;
    }
    let n = region.len() as f64;
    Some((x / n, y / n))
}

/// Multi-object association using the existing SORT tracker (`cfa4-objtrack`).
pub fn associate_boxes(frames_boxes: &[Vec<cfa4_geom::Rect>]) -> Vec<Vec<cfa4_objtrack::sort::TrackedBox>> {
    let mut sort = cfa4_objtrack::sort::Sort::new(cfa4_objtrack::sort::SortConfig::default());
    let mut out = Vec::new();
    for boxes in frames_boxes {
        let dets: Vec<cfa4_objtrack::sort::Detection> = boxes.iter().copied().map(|bbox| cfa4_objtrack::sort::Detection { bbox, score: 1.0 }).collect();
        out.push(sort.update(&dets));
    }
    out
}
