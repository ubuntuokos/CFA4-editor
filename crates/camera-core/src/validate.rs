//! Validation for the Camera Core (R6.1, R6.3): no panic on bad input.

use crate::CameraError;
use crate::entity::*;
use crate::ids::CameraId;
use crate::units::{all_finite, quat_is_unit};
use std::collections::BTreeSet;

pub trait Checked {
    fn checked(&self) -> bool;
}

impl Checked for f64 {
    fn checked(&self) -> bool {
        self.is_finite()
    }
}

fn finite3(v: &[f64; 3]) -> bool {
    all_finite(v)
}

fn tick_ok(t: cfa4_time::Tick) -> bool {
    t.0 >= 0
}

fn opt_tick_ok(t: Option<cfa4_time::Tick>) -> bool {
    t.is_none_or(tick_ok)
}

impl Checked for Intrinsics {
    fn checked(&self) -> bool {
        self.focal_length_mm > 0.0
            && self.focal_length_mm.is_finite()
            && self.sensor_width_mm > 0.0
            && self.sensor_width_mm.is_finite()
            && self.sensor_height_mm > 0.0
            && self.sensor_height_mm.is_finite()
            && self.principal_point_px[0].is_finite()
            && self.principal_point_px[1].is_finite()
            && self.skew.is_finite()
            && match &self.distortion {
                Distortion::None => true,
                Distortion::BrownConrady { k1, k2, k3, p1, p2 } => k1.is_finite() && k2.is_finite() && k3.is_finite() && p1.is_finite() && p2.is_finite(),
                Distortion::Rational { coeffs } => coeffs.iter().all(|c| c.is_finite()),
            }
    }
}

impl Checked for Extrinsics {
    fn checked(&self) -> bool {
        finite3(&self.position) && quat_is_unit(self.rotation)
    }
}

impl Checked for Optics {
    fn checked(&self) -> bool {
        self.aperture_f.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.focus_distance_m.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.squeeze.is_finite()
            && self.squeeze > 0.0
    }
}

impl Checked for Motion {
    fn checked(&self) -> bool {
        self.smoothing.is_none_or(|v| v.is_finite() && (0.0..=1.0).contains(&v))
            && self
                .keyframes
                .iter()
                .all(|k| tick_ok(k.time) && finite3(&k.position) && quat_is_unit(k.rotation) && k.focal_length_mm.is_none_or(|v| v.is_finite() && v > 0.0))
    }
}

impl Checked for Tracking {
    fn checked(&self) -> bool {
        opt_tick_ok(self.last_solve)
            && self
                .tracks
                .iter()
                .all(|t| t.confidence.is_finite() && (0.0..=1.0).contains(&t.confidence) && t.drift_px_per_frame.is_finite() && t.drift_px_per_frame >= 0.0)
    }
}

impl Checked for Calibration {
    fn checked(&self) -> bool {
        self.residual_rms_px.is_none_or(|v| v.is_finite() && v >= 0.0)
            && opt_tick_ok(self.calibrated_at)
            && self.intrinsic_matrix.as_ref().is_none_or(|m| m.iter().all(|row| row.iter().all(|v| v.is_finite())))
            && self.distortion_coeffs.iter().all(|v| v.is_finite())
    }
}

impl Checked for Timeline {
    fn checked(&self) -> bool {
        tick_ok(self.start)
            && self.frame_rate.den > 0
            && self.frame_rate.num > 0
            && self.frame_rate.normalized() == self.frame_rate
            && self.end.is_none_or(|e| tick_ok(e) && e.0 >= self.start.0)
            && !(self.drop_frame && self.timecode_format != TimecodeFormat::Smpte12M)
    }
}

impl Checked for Reconstruction {
    fn checked(&self) -> bool {
        opt_tick_ok(self.solved_at)
            && self.reprojection_rms_px.is_none_or(|v| v.is_finite() && v >= 0.0)
            && self.bounds.as_ref().is_none_or(|(mn, mx)| finite3(mn) && finite3(mx))
    }
}

impl Checked for Provenance {
    fn checked(&self) -> bool {
        self.derived.iter().all(|d| tick_ok(d.at))
    }
}

impl Checked for CameraEntity {
    fn checked(&self) -> bool {
        self.intrinsics.checked()
            && self.extrinsics.checked()
            && self.optics.checked()
            && self.motion.checked()
            && self.tracking.checked()
            && self.calibration.checked()
            && self.timeline.checked()
            && self.reconstruction.checked()
            && self.provenance.checked()
    }
}

fn parent_chain_ok(cameras: &std::collections::BTreeMap<CameraId, CameraEntity>, start: CameraId) -> bool {
    let mut seen = BTreeSet::new();
    let mut cur = Some(start);
    while let Some(id) = cur {
        if !seen.insert(id) {
            return false;
        }
        if seen.len() > cameras.len() {
            return false;
        }
        let Some(cam) = cameras.get(&id) else {
            return false;
        };
        cur = cam.extrinsics.parent;
        if cur == Some(id) {
            return false;
        }
    }
    true
}

impl Checked for CameraProject {
    fn checked(&self) -> bool {
        if let Some(active) = self.active_camera
            && !self.cameras.contains_key(&active)
        {
            return false;
        }
        for (key, cam) in &self.cameras {
            if *key != cam.id || !cam.checked() {
                return false;
            }
            if let Some(parent) = cam.extrinsics.parent
                && (parent == cam.id || !self.cameras.contains_key(&parent))
            {
                return false;
            }
            if !parent_chain_ok(&self.cameras, cam.id) {
                return false;
            }
        }
        let mut rig_ids = BTreeSet::new();
        for rig in &self.rigs {
            if rig.id.0 == 0 || !rig.checked() || !rig_ids.insert(rig.id) {
                return false;
            }
            if rig.cameras.iter().any(|id| !self.cameras.contains_key(id)) {
                return false;
            }
        }
        true
    }
}

/// Validate and return an error on the first problem.
pub fn validate_entity(e: &CameraEntity) -> Result<(), CameraError> {
    if !e.checked() {
        return Err(CameraError::Invalid("camera entity failed validation".into()));
    }
    Ok(())
}

pub fn validate_project(p: &CameraProject) -> Result<(), CameraError> {
    if !p.checked() {
        return Err(CameraError::Invalid("camera project failed validation".into()));
    }
    Ok(())
}
