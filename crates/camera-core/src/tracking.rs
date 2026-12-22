//! Camera tracking chain: confidence, drift, loss, rerun versioning.
//!
//! 2D point motion comes from a [`PointTrackBackend`]. The engine wires the existing
//! `cfa4-render` feature and correlation trackers; this module owns quality, loss
//! signalling and Camera Entity fill.

use crate::CameraError;
use crate::entity::{TrackRef, TrackStatus, Tracking};
use crate::image::GrayImage;
use cfa4_time::Tick;

/// Maximum frames in one tracking run.
pub const MAX_FRAMES: usize = 10_000;
/// Consecutive misses before a track is marked Lost.
pub const LOSS_PATIENCE: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct TrackSample {
    pub frame: usize,
    pub xy: Option<(f64, f64)>,
    pub confidence: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackRun {
    pub track_id: u64,
    pub method: String,
    pub samples: Vec<TrackSample>,
    pub status: TrackStatus,
    pub confidence: f64,
    pub drift_px_per_frame: f64,
    pub survival: f64,
}

/// Backend that follows 2D points. Implementations wrap existing trackers.
pub trait PointTrackBackend: Send + Sync {
    fn name(&self) -> &str;
    fn track_points(&self, prev: &GrayImage, next: &GrayImage, pts: &[(f64, f64)]) -> Vec<Option<(f64, f64)>>;
}

/// Nearest-neighbour intensity tracker used when no engine backend is supplied.
/// It follows a small patch by exhaustive search; it is the CPU fallback for
/// marker-less tests inside `camera-core` (L1 cannot depend on `render`).
pub struct PatchTracker {
    pub radius: i32,
}

impl Default for PatchTracker {
    fn default() -> Self {
        Self { radius: 6 }
    }
}

fn patch_score(img: &GrayImage, x: f64, y: f64, templ: &[f32], tw: i32) -> f64 {
    let mut acc = 0.0;
    let mut n = 0.0;
    let mut i = 0;
    for dy in -tw..=tw {
        for dx in -tw..=tw {
            let s = img.sample((x + f64::from(dx)) as f32, (y + f64::from(dy)) as f32);
            let t = templ.get(i).copied().unwrap_or(0.0);
            acc += f64::from((s - t) * (s - t));
            n += 1.0;
            i += 1;
        }
    }
    if n == 0.0 { f64::INFINITY } else { acc / n }
}

fn extract_patch(img: &GrayImage, x: f64, y: f64, tw: i32) -> Vec<f32> {
    let mut t = Vec::new();
    for dy in -tw..=tw {
        for dx in -tw..=tw {
            t.push(img.sample((x + f64::from(dx)) as f32, (y + f64::from(dy)) as f32));
        }
    }
    t
}

fn patch_variance(templ: &[f32]) -> f32 {
    if templ.is_empty() {
        return 0.0;
    }
    let n = templ.len() as f32;
    let mean = templ.iter().sum::<f32>() / n;
    templ.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n
}

impl PointTrackBackend for PatchTracker {
    fn name(&self) -> &str {
        "patch"
    }

    fn track_points(&self, prev: &GrayImage, next: &GrayImage, pts: &[(f64, f64)]) -> Vec<Option<(f64, f64)>> {
        let tw = 3;
        pts.iter()
            .map(|&(x, y)| {
                if !x.is_finite() || !y.is_finite() {
                    return None;
                }
                let templ = extract_patch(prev, x, y, tw);
                if patch_variance(&templ) < 1e-4 {
                    return None;
                }
                let mut best = (x, y, f64::INFINITY);
                for dy in -self.radius..=self.radius {
                    for dx in -self.radius..=self.radius {
                        let nx = x + f64::from(dx);
                        let ny = y + f64::from(dy);
                        let s = patch_score(next, nx, ny, &templ, tw);
                        let closer = (nx - x).hypot(ny - y) < (best.0 - x).hypot(best.1 - y);
                        if s < best.2 - 1e-12 || ((s - best.2).abs() <= 1e-12 && closer) {
                            best = (nx, ny, s);
                        }
                    }
                }
                let matched = extract_patch(next, best.0, best.1, tw);
                if best.2 > 0.02 || patch_variance(&matched) < 1e-4 { None } else { Some((best.0, best.1)) }
            })
            .collect()
    }
}

fn drift_of(samples: &[TrackSample]) -> f64 {
    let mut last: Option<(f64, f64)> = None;
    let mut acc = 0.0;
    let mut n = 0.0;
    for s in samples {
        if let Some(p) = s.xy {
            if let Some(q) = last {
                acc += (p.0 - q.0).hypot(p.1 - q.1);
                n += 1.0;
            }
            last = Some(p);
        }
    }
    if n == 0.0 { 0.0 } else { acc / n }
}

/// Follow seed points through a grayscale sequence.
pub fn run_point_tracks(backend: &dyn PointTrackBackend, frames: &[GrayImage], seeds: &[(f64, f64)], track_id0: u64) -> Result<Vec<TrackRun>, CameraError> {
    if frames.is_empty() {
        return Err(CameraError::Invalid("empty frame sequence".into()));
    }
    if frames.len() > MAX_FRAMES {
        return Err(CameraError::Invalid("frame sequence exceeds limit".into()));
    }
    if seeds.is_empty() {
        return Err(CameraError::Invalid("no track seeds".into()));
    }
    let w0 = frames[0].w;
    let h0 = frames[0].h;
    for f in frames {
        if f.w != w0 || f.h != h0 {
            return Err(CameraError::Invalid("frame size changed".into()));
        }
    }
    let mut runs = Vec::new();
    for (i, seed) in seeds.iter().enumerate() {
        if !seed.0.is_finite() || !seed.1.is_finite() {
            return Err(CameraError::Invalid("non-finite seed".into()));
        }
        let mut samples = vec![TrackSample { frame: 0, xy: Some(*seed), confidence: 1.0 }];
        let mut cur = *seed;
        let mut last_good = 0usize;
        let mut missed = 0usize;
        let mut status = TrackStatus::Active;
        let mut alive = 1usize;
        for fi in 1..frames.len() {
            if status == TrackStatus::Lost {
                samples.push(TrackSample { frame: fi, xy: None, confidence: 0.0 });
                continue;
            }
            let prev = frames.get(last_good).ok_or_else(|| CameraError::Invalid("missing frame".into()))?;
            let next = frames.get(fi).ok_or_else(|| CameraError::Invalid("missing frame".into()))?;
            let out = backend.track_points(prev, next, &[cur]);
            match out.first().copied().flatten() {
                Some(p) if p.0.is_finite() && p.1.is_finite() && p.0 >= 0.0 && p.1 >= 0.0 && p.0 < w0 as f64 && p.1 < h0 as f64 => {
                    missed = 0;
                    cur = p;
                    last_good = fi;
                    alive += 1;
                    samples.push(TrackSample { frame: fi, xy: Some(p), confidence: 1.0 });
                }
                _ => {
                    missed = missed.saturating_add(1);
                    samples.push(TrackSample { frame: fi, xy: None, confidence: 0.0 });
                    if missed >= LOSS_PATIENCE {
                        status = TrackStatus::Lost;
                    }
                }
            }
        }
        if status == TrackStatus::Active {
            status = TrackStatus::Finished;
        }
        let survival = alive as f64 / frames.len() as f64;
        let confidence = survival.clamp(0.0, 1.0);
        let drift = drift_of(&samples);
        runs.push(TrackRun {
            track_id: track_id0.saturating_add(i as u64),
            method: backend.name().to_string(),
            samples,
            status,
            confidence,
            drift_px_per_frame: drift,
            survival,
        });
    }
    Ok(runs)
}

/// Mean survival and drift across runs.
pub fn summarize(runs: &[TrackRun]) -> (f64, f64) {
    if runs.is_empty() {
        return (0.0, 0.0);
    }
    let mut s = 0.0;
    let mut d = 0.0;
    for r in runs {
        s += r.survival;
        d += r.drift_px_per_frame;
    }
    (s / runs.len() as f64, d / runs.len() as f64)
}

/// Write tracking results onto a Camera Entity `Tracking` section.
pub fn fill_tracking(dst: &mut Tracking, runs: &[TrackRun], at: Tick) {
    dst.tracks = runs
        .iter()
        .map(|r| TrackRef {
            track_id: r.track_id,
            method: r.method.clone(),
            confidence: r.confidence,
            status: r.status,
            drift_px_per_frame: r.drift_px_per_frame,
        })
        .collect();
    dst.last_solve = Some(at);
}

/// Ground-truth survival and drift against known positions.
pub fn score_against_gt(run: &TrackRun, gt: &[(f64, f64)], match_px: f64) -> (f64, f64) {
    let n = run.samples.len().min(gt.len());
    if n == 0 {
        return (0.0, f64::INFINITY);
    }
    let mut hit = 0usize;
    let mut err0 = None;
    let mut err_last = 0.0;
    for i in 0..n {
        let g = gt[i];
        if let Some(p) = run.samples.get(i).and_then(|s| s.xy) {
            let e = (p.0 - g.0).hypot(p.1 - g.1);
            if e <= match_px {
                hit += 1;
            }
            if err0.is_none() {
                err0 = Some(e);
            }
            err_last = e;
        }
    }
    let survival = hit as f64 / n as f64;
    let drift = (err_last - err0.unwrap_or(0.0)).max(0.0);
    (survival, drift)
}
