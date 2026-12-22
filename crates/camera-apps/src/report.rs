//! CAM-MARK PDF text, CSV already lives in [`crate::csv`], and animatics manifests.

use cfa4_camera_core::CameraProject;

use crate::CameraAppsError;
use crate::checks::run_checks;
use crate::csv::export_csv;
use crate::mark::CameraMarkProject;
use crate::pdf::write_pdf;
use crate::viewfinder::{PreviewRequest, preview};

/// Build the CAM-MARK PDF (shot list, camera/lens specs, plan metadata, checks).
pub fn export_pdf(mark: &CameraMarkProject) -> Result<Vec<u8>, CameraAppsError> {
    mark.validate()?;
    let mut lines = Vec::new();
    lines.push("Plan metadata".into());
    lines.push(format!("display_unit={:?}", mark.display_unit));
    lines.push(format!("plans={} cameras={} markers={} shots={}", mark.plans.len(), mark.cameras.len(), mark.markers.len(), mark.shots.len()));
    for p in &mark.plans {
        lines.push(format!("plan {} {} grid={} size={}x{} m", p.id, p.name, p.grid_m, p.width_m, p.height_m));
    }
    lines.push(String::new());
    lines.push("Camera and lens specs".into());
    for c in &mark.cameras {
        lines.push(format!(
            "camera {} {} entity={} focal={} mm sensor={}x{} mm pose=({}, {}) heading={}",
            c.id, c.name, c.camera_id, c.focal_length_mm, c.sensor_width_mm, c.sensor_height_mm, c.x_m, c.y_m, c.heading_deg
        ));
    }
    lines.push(String::new());
    lines.push("Shot list".into());
    let mut shots = mark.shots.clone();
    shots.sort_by_key(|s| (s.order, s.id));
    for s in &shots {
        lines.push(format!(
            "shot {} order={} name={} camera={} lens={} mm duration={} fps={} aspect={}:{} notes={}",
            s.id, s.order, s.name, s.camera_id, s.focal_length_mm, s.duration.0, s.fps, s.aspect_w, s.aspect_h, s.notes
        ));
    }
    lines.push(String::new());
    lines.push("Continuity check summaries".into());
    let findings = run_checks(mark)?;
    if findings.is_empty() {
        lines.push("no continuity findings".into());
    } else {
        for f in findings {
            lines.push(format!("{} {} {}", f.rule_id, f.severity, f.reason));
        }
    }
    write_pdf("CFA4 CAM-MARK", &lines)
}

/// Deterministic animatics: one PNG per shot (or per camera) plus a manifest for the export path.
pub fn animatics_manifest(mark: &CameraMarkProject, cameras: &CameraProject) -> Result<AnimaticsManifest, CameraAppsError> {
    mark.validate()?;
    let mut frames = Vec::new();
    let mut shots = mark.shots.clone();
    shots.sort_by_key(|s| (s.order, s.id));
    if shots.is_empty() {
        for cam in &mark.cameras {
            frames.push(render_frame(mark, cameras, cam.id, 0, format!("camera-{}", cam.id))?);
        }
    } else {
        for s in &shots {
            let cam_id = if s.camera_id != 0 { s.camera_id } else { mark.cameras.first().map(|c| c.id).unwrap_or(0) };
            frames.push(render_frame(mark, cameras, cam_id, s.id, s.name.clone())?);
        }
    }
    if frames.is_empty() {
        return Err(CameraAppsError::Invalid("no camera_mark camera or shot for animatics".into()));
    }
    Ok(AnimaticsManifest { fps: mark.shots.first().map(|s| s.fps).unwrap_or(24.0), frames, export_format: "png_sequence".into() })
}

fn render_frame(mark: &CameraMarkProject, cameras: &CameraProject, camera_id: u64, shot_id: u64, name: String) -> Result<AnimaticsFrame, CameraAppsError> {
    let req = PreviewRequest { camera_mark_id: camera_id, include_png: true, width: Some(320), height: Some(180), ..PreviewRequest::default() };
    let preview = preview(mark, cameras, &req)?;
    let png = crate::viewfinder::base64_decode(&preview.png_base64)?;
    if !crate::png::looks_like_png(&png) {
        return Err(CameraAppsError::Invalid("animatics frame is not a PNG".into()));
    }
    Ok(AnimaticsFrame { shot_id, camera_id, name, width: preview.width, height: preview.height, png_base64: preview.png_base64 })
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AnimaticsFrame {
    pub shot_id: u64,
    pub camera_id: u64,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AnimaticsManifest {
    pub fps: f64,
    pub export_format: String,
    pub frames: Vec<AnimaticsFrame>,
}

/// Round-trip helper: CSV text of the current mark section.
pub fn csv_text(mark: &CameraMarkProject) -> Result<String, CameraAppsError> {
    export_csv(mark)
}
