//! Versioned Camera Tracking Exchange document (CFA4-CAMERA-INTELLIGENCE-001 F5).

use crate::entity::CameraEntity;
use crate::ids::CameraId;
use crate::units::Rational;
use cfa4_time::TICKS_PER_SECOND;
use serde::{Deserialize, Serialize};

/// Document magic. Readers refuse anything else.
pub const SCHEMA_NAME: &str = "cfa4.camera.tracking";
/// Current exchange schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Hard cap on an exchange document (R2.4).
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// Hard cap on cameras in one document.
pub const MAX_CAMERAS: usize = 10_000;
/// Hard cap on motion keyframes per camera.
pub const MAX_KEYFRAMES: usize = 100_000;
/// Hard cap on CSV rows (all sections).
pub const MAX_CSV_ROWS: usize = 1_000_000;
/// Hard cap on a single string field.
pub const MAX_STRING_LEN: usize = 4_096;

/// Native CFA4 Camera Core conventions (F1).
pub const NATIVE_HANDEDNESS: Handedness = Handedness::Right;
pub const NATIVE_UP_AXIS: UpAxis = UpAxis::Y;
pub const NATIVE_FORWARD_AXIS: ForwardAxis = ForwardAxis::NegZ;
pub const NATIVE_LENGTH: LengthUnit = LengthUnit::Metre;
pub const NATIVE_FOCAL: FocalUnit = FocalUnit::Millimetre;
pub const NATIVE_SENSOR: FocalUnit = FocalUnit::Millimetre;
pub const NATIVE_ANGLE: AngleUnit = AngleUnit::Quaternion;
pub const NATIVE_TIME: TimeUnit = TimeUnit::Tick;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handedness {
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpAxis {
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForwardAxis {
    #[serde(rename = "-Z")]
    NegZ,
    #[serde(rename = "+Z")]
    PosZ,
    #[serde(rename = "-Y")]
    NegY,
    #[serde(rename = "+Y")]
    PosY,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthUnit {
    Metre,
    Millimetre,
    Centimetre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocalUnit {
    Millimetre,
    Metre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AngleUnit {
    /// Stored rotations are unit quaternions (w, x, y, z).
    Quaternion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeUnit {
    Tick,
    Frame,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinateSystem {
    pub handedness: Handedness,
    pub up_axis: UpAxis,
    pub forward_axis: ForwardAxis,
}

impl CoordinateSystem {
    pub fn native() -> Self {
        Self { handedness: NATIVE_HANDEDNESS, up_axis: NATIVE_UP_AXIS, forward_axis: NATIVE_FORWARD_AXIS }
    }

    pub fn is_native(&self) -> bool {
        self.handedness == Handedness::Right && self.up_axis == UpAxis::Y && self.forward_axis == ForwardAxis::NegZ
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeUnits {
    pub length: LengthUnit,
    pub focal_length: FocalUnit,
    pub sensor: FocalUnit,
    pub angle: AngleUnit,
    pub time: TimeUnit,
}

impl ExchangeUnits {
    pub fn native() -> Self {
        Self { length: NATIVE_LENGTH, focal_length: NATIVE_FOCAL, sensor: NATIVE_SENSOR, angle: NATIVE_ANGLE, time: NATIVE_TIME }
    }

    pub fn is_native(&self) -> bool {
        self.length == LengthUnit::Metre
            && self.focal_length == FocalUnit::Millimetre
            && self.sensor == FocalUnit::Millimetre
            && self.angle == AngleUnit::Quaternion
            && self.time == TimeUnit::Tick
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timebase {
    pub ticks_per_second: i64,
    pub default_frame_rate: Rational,
}

impl Timebase {
    pub fn native() -> Self {
        Self { ticks_per_second: TICKS_PER_SECOND, default_frame_rate: Rational { num: 24, den: 1 } }
    }
}

/// One versioned tracking-exchange document. Camera bodies use the F1 [`CameraEntity`] schema.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackingExchange {
    pub schema: String,
    pub schema_version: u32,
    pub coordinate_system: CoordinateSystem,
    pub units: ExchangeUnits,
    pub timebase: Timebase,
    #[serde(default)]
    pub cameras: Vec<CameraEntity>,
    #[serde(default)]
    pub active_camera: Option<CameraId>,
}

impl TrackingExchange {
    pub fn native_empty() -> Self {
        Self {
            schema: SCHEMA_NAME.to_string(),
            schema_version: SCHEMA_VERSION,
            coordinate_system: CoordinateSystem::native(),
            units: ExchangeUnits::native(),
            timebase: Timebase::native(),
            cameras: Vec::new(),
            active_camera: None,
        }
    }
}

/// Formats F5 knows about. JSON and CSV are implemented; the rest are reported, never faked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExchangeFormat {
    Json,
    Csv,
    Usd,
    Alembic,
    Fbx,
    Blender,
    Nuke,
}

impl ExchangeFormat {
    pub const ALL: [ExchangeFormat; 7] = [Self::Json, Self::Csv, Self::Usd, Self::Alembic, Self::Fbx, Self::Blender, Self::Nuke];

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "json" | "cfa4-json" | "cfa4.camera.tracking.json" => Some(Self::Json),
            "csv" | "cfa4-csv" => Some(Self::Csv),
            "usd" | "usda" | "usdc" | "usdz" => Some(Self::Usd),
            "abc" | "alembic" => Some(Self::Alembic),
            "fbx" => Some(Self::Fbx),
            "blend" | "blender" => Some(Self::Blender),
            "nk" | "nuke" => Some(Self::Nuke),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Usd => "usd",
            Self::Alembic => "alembic",
            Self::Fbx => "fbx",
            Self::Blender => "blender",
            Self::Nuke => "nuke",
        }
    }

    /// JSON and CSV are implemented in this crate. The others need a validated worker or code.
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Json | Self::Csv)
    }

    pub fn unsupported_reason(self) -> &'static str {
        match self {
            Self::Json | Self::Csv => "",
            Self::Usd => "USD camera export/import is not implemented: no validated camera-tracking worker or in-crate USD writer exists for this schema",
            Self::Alembic => "Alembic camera exchange is not implemented: no validated Alembic worker or in-crate writer exists",
            Self::Fbx => "FBX camera exchange is not implemented: no validated FBX worker or in-crate writer exists",
            Self::Blender => "Blender camera exchange is not implemented: no validated Blender worker exists",
            Self::Nuke => "Nuke camera exchange is not implemented: no validated Nuke writer exists (tracksperanto is a format reference only)",
        }
    }
}
