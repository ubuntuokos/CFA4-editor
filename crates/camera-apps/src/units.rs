//! Display-unit conversion. Storage is always metres (plan §3.5); this is the only conversion point.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;

/// International foot, exact.
pub const METRES_PER_FOOT: f64 = 0.3048;

/// How lengths are shown. Stored geometry stays in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayUnit {
    #[default]
    Metres,
    Feet,
}

/// Metres → feet. Non-finite input is rejected.
pub fn metres_to_feet(metres: f64) -> Result<f64, CameraAppsError> {
    if !metres.is_finite() {
        return Err(CameraAppsError::Invalid("length is not finite".into()));
    }
    Ok(metres / METRES_PER_FOOT)
}

/// Feet → metres. Non-finite input is rejected.
pub fn feet_to_metres(feet: f64) -> Result<f64, CameraAppsError> {
    if !feet.is_finite() {
        return Err(CameraAppsError::Invalid("length is not finite".into()));
    }
    Ok(feet * METRES_PER_FOOT)
}
