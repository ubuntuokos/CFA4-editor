//! Validation for the Camera Core (R6.1, R6.3): no panic on bad input.

use crate::entity::*;
use crate::units::{all_finite, quat_normalize};
use crate::CameraError;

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

fn finite4(v: &[f64; 4]) -> bool {
    all_finite(v)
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
                Distortion::BrownConrady { k1, k2, k3, p1, p2 } => {
                    k1.is_finite() && k2.is_finite() && k3.is_finite() && p1.is_finite() && p2.is_finite()
                }
                Distortion::Rational { coeffs } => coeffs.iter().all(|c| c.is_finite()),
            }
    }
}

impl Checked for Extrinsics {
    fn checked(&self) -> bool {
        finite3(&self.position)
            && finite4(&self.rotation)
            && quat_normalize(self.rotation).is_some()
    }
}

impl Checked for Optics {
    fn checked(&self) -> bool {
        self.aperture_f.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.focus_distance_m.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.squeeze.is_finite() && self.squeeze > 0.0
    }
}

impl Checked for Motion {
    fn checked(&self) -> bool {
        self.smoothing.is_none_or(|v| v.is_finite() && (0.0..=1.0).contains(&v))
            && self.keyframes.iter().all(|k| {
                k.time.0 >= 0
                    && finite3(&k.position)
                    && finite4(&k.rotation)
                    && quat_normalize(k.rotation).is_some()
                    && k.focal_length_mm.is_none_or(|v| v.is_finite() && v > 0.0)
            })
    }
}

impl Checked for Tracking {
    fn checked(&self) -> bool {
        self.tracks.iter().all(|t| {
            t.confidence.is_finite() && (0.0..=1.0).contains(&t.confidence)
        })
    }
}

impl Checked for Calibration {
    fn checked(&self) -> bool {
        self.residual_rms_px.is_none_or(|v| v.is_finite() && v >= 0.0)
            && self.reprojection_rms_px_if_none()
            && self.intrinsic_matrix.as_ref().is_none_or(|m| {
                m.iter().all(|row| row.iter().all(|v| v.is_finite()))
            })
            && self.distortion_coeffs.iter().all(|v| v.is_finite())
    }
}

// helper to avoid trait method name clash; reprojection lives in Reconstruction
impl Calibration {
    fn reprojection_rms_px_if_none(&self) -> bool {
        true
    }
}

impl Checked for Timeline {
    fn checked(&self) -> bool {
        self.start.0 >= 0
            && self.frame_rate.den > 0
            && self.frame_rate.num > 0
            && self.end.is_none_or(|e| e.0 >= self.start.0)
            && !(self.drop_frame && self.timecode_format != TimecodeFormat::Smpte12M)
    }
}

impl Checked for Reconstruction {
    fn checked(&self) -> bool {
        self.reprojection_rms_px.is_none_or(|v| v.is_finite() && v >= 0.0)
            && self.bounds.as_ref().is_none_or(|(mn, mx)| {
                finite3(mn) && finite3(mx)
            })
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
    }
}

impl Checked for CameraProject {
    fn checked(&self) -> bool {
        self.cameras.values().all(|c| c.checked())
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
