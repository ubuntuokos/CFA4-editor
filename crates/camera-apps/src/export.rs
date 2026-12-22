//! Camera Tracking Schema JSON + CSV export (CA5). USD/Alembic/FBX writers stay out.

use crate::CameraAppsError;
use crate::track::TrackResult;

/// Schema id written by `camera.track.export`.
pub const SCHEMA_ID: &str = "cfa4.camera.tracking";
/// Schema version for the CA5 JSON/CSV pair.
pub const SCHEMA_VERSION: u32 = 1;

/// Serialise a solved result as Camera Tracking Schema JSON.
pub fn export_json(result: &TrackResult) -> Result<String, CameraAppsError> {
    if result.poses.is_empty() {
        return Err(CameraAppsError::Invalid("no camera path to export".into()));
    }
    let doc = serde_json::json!({
        "schema": SCHEMA_ID,
        "version": SCHEMA_VERSION,
        "units": "metres",
        "up": "Y",
        "handedness": "right",
        "timebase": "tick",
        "id": result.id,
        "camera_id": result.camera_id,
        "provenance": result.provenance,
        "metrics": result.metrics,
        "cameras": result.poses,
        "points": result.points,
    });
    serde_json::to_string_pretty(&doc).map_err(|e| CameraAppsError::Invalid(e.to_string()))
}

/// Serialise camera poses and sparse points as CSV.
pub fn export_csv(result: &TrackResult) -> Result<String, CameraAppsError> {
    if result.poses.is_empty() {
        return Err(CameraAppsError::Invalid("no camera path to export".into()));
    }
    let mut out = String::from("kind,id,frame,time,x,y,z,qx,qy,qz,qw\n");
    for p in &result.poses {
        out.push_str(&format!(
            "camera,{},{},{},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9}\n",
            result.camera_id.unwrap_or(0),
            p.frame,
            p.time,
            p.position[0],
            p.position[1],
            p.position[2],
            p.rotation[0],
            p.rotation[1],
            p.rotation[2],
            p.rotation[3]
        ));
    }
    for pt in &result.points {
        out.push_str(&format!("point,{},,,{:.9},{:.9},{:.9},,,,\n", pt.id, pt.xyz[0], pt.xyz[1], pt.xyz[2]));
    }
    Ok(out)
}

/// Parse a JSON export back far enough to check a round-trip (no silent field loss).
pub fn json_round_trip_counts(text: &str) -> Result<(usize, usize), CameraAppsError> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| CameraAppsError::Invalid(e.to_string()))?;
    if v.get("schema").and_then(|s| s.as_str()) != Some(SCHEMA_ID) {
        return Err(CameraAppsError::Invalid("not a Camera Tracking Schema document".into()));
    }
    let cams = v.get("cameras").and_then(|c| c.as_array()).map(|a| a.len()).unwrap_or(0);
    let pts = v.get("points").and_then(|c| c.as_array()).map(|a| a.len()).unwrap_or(0);
    Ok((cams, pts))
}
