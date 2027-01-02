//! Camera Entity data model (CFA4-CAMERA-INTELLIGENCE-001 F1, §4).

use crate::ids::CameraId;
use crate::units::{Quat, Rational};
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraProject {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub cameras: std::collections::BTreeMap<CameraId, CameraEntity>,
    #[serde(default)]
    pub active_camera: Option<CameraId>,
}

fn default_schema_version() -> u32 {
    1
}

impl CameraProject {
    pub fn is_empty(&self) -> bool {
        self.cameras.is_empty() && self.active_camera.is_none()
    }
}

impl Default for CameraProject {
    fn default() -> Self {
        Self { schema_version: 1, cameras: std::collections::BTreeMap::new(), active_camera: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraEntity {
    /// Optional in JSON: omitted or `0` means a new camera (`camera.set` allocates via `alloc_id`).
    #[serde(default)]
    pub id: CameraId,
    #[serde(default)]
    pub identity: Identity,
    #[serde(default)]
    pub intrinsics: Intrinsics,
    #[serde(default)]
    pub extrinsics: Extrinsics,
    #[serde(default)]
    pub optics: Optics,
    #[serde(default)]
    pub motion: Motion,
    #[serde(default)]
    pub tracking: Tracking,
    #[serde(default)]
    pub calibration: Calibration,
    #[serde(default)]
    pub timeline: Timeline,
    #[serde(default)]
    pub reconstruction: Reconstruction,
    #[serde(default)]
    pub equipment: Equipment,
    #[serde(default)]
    pub provenance: Provenance,
}

impl Default for CameraEntity {
    fn default() -> Self {
        Self::new(CameraId(0))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source: CameraSource,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum CameraSource {
    Dng {
        make: String,
        model: String,
    },
    Imported {
        format: String,
        path_hash: Option<String>,
    },
    #[default]
    Manual,
    Virtual,
}

impl CameraSource {
    /// The variant name without its data (`CameraSummary::source_kind`).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Dng { .. } => "Dng",
            Self::Imported { .. } => "Imported",
            Self::Manual => "Manual",
            Self::Virtual => "Virtual",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Intrinsics {
    pub focal_length_mm: f64,
    pub sensor_width_mm: f64,
    pub sensor_height_mm: f64,
    #[serde(default)]
    pub principal_point_px: [f64; 2],
    #[serde(default)]
    pub distortion: Distortion,
    #[serde(default)]
    pub skew: f64,
}

impl Intrinsics {
    /// Horizontal angle of view in radians (F1 §4.2). Derived, never stored.
    /// `None` when the focal length or the sensor width is not a positive finite number.
    pub fn fov_h_rad(&self) -> Option<f64> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        (ok(self.focal_length_mm) && ok(self.sensor_width_mm)).then(|| 2.0 * (self.sensor_width_mm / (2.0 * self.focal_length_mm)).atan())
    }
}

impl Default for Intrinsics {
    fn default() -> Self {
        Self { focal_length_mm: 50.0, sensor_width_mm: 36.0, sensor_height_mm: 24.0, principal_point_px: [0.0, 0.0], distortion: Distortion::None, skew: 0.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Distortion {
    #[default]
    None,
    BrownConrady {
        k1: f64,
        k2: f64,
        k3: f64,
        p1: f64,
        p2: f64,
    },
    Rational {
        coeffs: Vec<f64>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extrinsics {
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default = "default_quat")]
    pub rotation: Quat,
    #[serde(default)]
    pub parent: Option<CameraId>,
}

fn default_quat() -> Quat {
    [1.0, 0.0, 0.0, 0.0]
}

impl Default for Extrinsics {
    fn default() -> Self {
        Self { position: [0.0, 0.0, 0.0], rotation: [1.0, 0.0, 0.0, 0.0], parent: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Optics {
    #[serde(default)]
    pub aperture_f: Option<f64>,
    #[serde(default)]
    pub focus_distance_m: Option<f64>,
    #[serde(default)]
    pub lens_model: Option<String>,
    #[serde(default)]
    pub anamorphic: bool,
    #[serde(default = "default_one")]
    pub squeeze: f64,
}

fn default_one() -> f64 {
    1.0
}

impl Default for Optics {
    fn default() -> Self {
        Self { aperture_f: None, focus_distance_m: None, lens_model: None, anamorphic: false, squeeze: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    #[serde(default)]
    pub keyframes: Vec<MotionKeyframe>,
    #[serde(default)]
    pub interpolation: Interpolation,
    #[serde(default)]
    pub smoothing: Option<f64>,
}

impl Default for Motion {
    fn default() -> Self {
        Self { keyframes: Vec::new(), interpolation: Interpolation::Linear, smoothing: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionKeyframe {
    pub time: Tick,
    pub position: [f64; 3],
    pub rotation: Quat,
    #[serde(default)]
    pub focal_length_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interpolation {
    #[default]
    Linear,
    Cubic,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tracking {
    #[serde(default)]
    pub tracks: Vec<TrackRef>,
    #[serde(default)]
    pub last_solve: Option<Tick>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackRef {
    pub track_id: u64,
    pub method: String,
    pub confidence: f64,
    pub status: TrackStatus,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackStatus {
    #[default]
    Active,
    Lost,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    #[serde(default)]
    pub method: CalibrationMethod,
    #[serde(default)]
    pub intrinsic_matrix: Option<[[f64; 3]; 3]>,
    #[serde(default)]
    pub distortion_coeffs: Vec<f64>,
    #[serde(default)]
    pub residual_rms_px: Option<f64>,
    #[serde(default)]
    pub calibrated_at: Option<Tick>,
    #[serde(default)]
    pub source: CalibrationSource,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            method: CalibrationMethod::Manual,
            intrinsic_matrix: None,
            distortion_coeffs: Vec::new(),
            residual_rms_px: None,
            calibrated_at: None,
            source: CalibrationSource::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalibrationMethod {
    #[default]
    Manual,
    Checkerboard,
    Charuco,
    AprilTag,
    Imported,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationSource {
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    #[serde(default)]
    pub start: Tick,
    #[serde(default)]
    pub end: Option<Tick>,
    #[serde(default = "default_frame_rate")]
    pub frame_rate: Rational,
    #[serde(default)]
    pub timecode_format: TimecodeFormat,
    #[serde(default)]
    pub drop_frame: bool,
}

fn default_frame_rate() -> Rational {
    Rational { num: 24, den: 1 }
}

impl Default for Timeline {
    fn default() -> Self {
        Self { start: Tick(0), end: None, frame_rate: Rational { num: 24, den: 1 }, timecode_format: TimecodeFormat::Unknown, drop_frame: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimecodeFormat {
    #[default]
    Unknown,
    Smpte12M,
    Atsc,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reconstruction {
    #[serde(default)]
    pub solver: Option<String>,
    #[serde(default)]
    pub solved_at: Option<Tick>,
    #[serde(default)]
    pub reprojection_rms_px: Option<f64>,
    #[serde(default)]
    pub point_count: u64,
    #[serde(default)]
    pub point_cloud: Option<PointCloudRef>,
    #[serde(default)]
    pub bounds: Option<([f64; 3], [f64; 3])>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointCloudRef {
    pub path: String,
    #[serde(default)]
    pub sha256: Option<String>,
    pub count: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    #[serde(default)]
    pub rig_id: Option<String>,
    #[serde(default)]
    pub mount: Option<String>,
    #[serde(default)]
    pub sensor_id: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub source: SourceRef,
    #[serde(default)]
    pub derived: Vec<Derivation>,
    #[serde(default)]
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceRef {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub importer_version: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Derivation {
    pub op: String,
    #[serde(default)]
    pub inputs: Vec<String>,
    pub at: Tick,
}

// CameraEntity constructor helper
impl CameraEntity {
    pub fn new(id: CameraId) -> Self {
        Self {
            id,
            identity: Identity { name: String::new(), source: CameraSource::Manual },
            intrinsics: Intrinsics::default(),
            extrinsics: Extrinsics::default(),
            optics: Optics::default(),
            motion: Motion::default(),
            tracking: Tracking::default(),
            calibration: Calibration::default(),
            timeline: Timeline::default(),
            reconstruction: Reconstruction::default(),
            equipment: Equipment::default(),
            provenance: Provenance::default(),
        }
    }
}
