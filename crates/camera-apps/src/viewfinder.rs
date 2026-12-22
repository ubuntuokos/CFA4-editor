//! Viewfinder framing: FOV, aspect frame, projected markers, deterministic raster preview.

use cfa4_camera_core::{CameraEntity, CameraId, CameraProject};
use serde::{Deserialize, Serialize};

use crate::CameraAppsError;
use crate::mark::{CameraMarkProject, MarkCamera, fov_degrees};
use crate::png::encode_rgba;

const DEFAULT_W: u32 = 320;
const DEFAULT_H: u32 = 180;
const MAX_EDGE: u32 = 1280;

/// Location colour presets (simple sketch; no solar calculation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewLocation {
    #[default]
    Grid,
    City,
    Park,
    Downtown,
    SuburbsClassic,
    SuburbsNew,
    Countryside,
    Beach,
    Mountains,
    Plain,
    Ocean,
}

impl ViewLocation {
    pub fn parse(name: &str) -> Result<Self, CameraAppsError> {
        match name {
            "grid" | "" => Ok(Self::Grid),
            "city" => Ok(Self::City),
            "park" => Ok(Self::Park),
            "downtown" => Ok(Self::Downtown),
            "suburbs_classic" | "suburbs (classic)" => Ok(Self::SuburbsClassic),
            "suburbs_new" | "suburbs (new development)" => Ok(Self::SuburbsNew),
            "countryside" => Ok(Self::Countryside),
            "beach" => Ok(Self::Beach),
            "mountains" => Ok(Self::Mountains),
            "plain" => Ok(Self::Plain),
            "ocean" => Ok(Self::Ocean),
            other => Err(CameraAppsError::Invalid(format!("unknown viewfinder location {other}"))),
        }
    }

    fn sky(self, time: ViewTime) -> [u8; 3] {
        let base = match self {
            Self::City | Self::Downtown => [90, 100, 120],
            Self::Park | Self::Countryside | Self::Plain => [70, 120, 80],
            Self::Beach | Self::Ocean => [50, 90, 140],
            Self::Mountains => [80, 90, 110],
            Self::SuburbsClassic | Self::SuburbsNew => [100, 110, 90],
            Self::Grid => [40, 44, 52],
        };
        match time {
            ViewTime::Day => base,
            ViewTime::GoldenHour => [base[0].saturating_add(40), base[1].saturating_add(10), base[2].saturating_sub(10)],
            ViewTime::Night => [base[0] / 4, base[1] / 4, base[2] / 3],
        }
    }
}

/// Time-of-day colour presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewTime {
    #[default]
    Day,
    GoldenHour,
    Night,
}

impl ViewTime {
    pub fn parse(name: &str) -> Result<Self, CameraAppsError> {
        match name {
            "day" | "" => Ok(Self::Day),
            "golden_hour" | "golden hour" => Ok(Self::GoldenHour),
            "night" => Ok(Self::Night),
            other => Err(CameraAppsError::Invalid(format!("unknown viewfinder time {other}"))),
        }
    }
}

/// One projected subject in the viewfinder frame (normalised 0..1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectedMarker {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub u: f64,
    pub v: f64,
    pub depth_m: f64,
    pub in_frame: bool,
}

/// Deterministic viewfinder preview payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewfinderPreview {
    pub camera_mark_id: u64,
    pub camera_entity_id: u64,
    pub focal_length_mm: f64,
    pub sensor_width_mm: f64,
    pub sensor_height_mm: f64,
    pub hfov_deg: f64,
    pub vfov_deg: f64,
    pub aspect_w: f64,
    pub aspect_h: f64,
    pub heading_deg: f64,
    pub pitch_deg: f64,
    pub location: ViewLocation,
    pub time: ViewTime,
    pub frame_x: f64,
    pub frame_y: f64,
    pub frame_w: f64,
    pub frame_h: f64,
    pub markers: Vec<ProjectedMarker>,
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
}

/// Optional overrides for a preview request.
#[derive(Clone, Debug, Default)]
pub struct PreviewRequest {
    pub camera_mark_id: u64,
    pub camera_entity_id: u64,
    pub aspect_w: Option<f64>,
    pub aspect_h: Option<f64>,
    pub location: Option<ViewLocation>,
    pub time: Option<ViewTime>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub include_png: bool,
}

/// Build a viewfinder preview, syncing lens/pose from the linked Camera Entity when present.
pub fn preview(mark: &CameraMarkProject, cameras: &CameraProject, req: &PreviewRequest) -> Result<ViewfinderPreview, CameraAppsError> {
    mark.validate()?;
    let camera = resolve_camera(mark, req)?;
    let (focal, sensor_w, sensor_h, x, y, z, heading, pitch, entity_id) = synced_pose(camera, cameras, req.camera_entity_id)?;
    let (hfov, vfov) = fov_degrees(focal, sensor_w, sensor_h)?;
    let aspect_w = req.aspect_w.unwrap_or(sensor_w);
    let aspect_h = req.aspect_h.unwrap_or(sensor_h);
    if !aspect_w.is_finite() || !aspect_h.is_finite() || aspect_w <= 0.0 || aspect_h <= 0.0 {
        return Err(CameraAppsError::Invalid("viewfinder aspect ratio is invalid".into()));
    }
    let location = req.location.unwrap_or(mark.viewfinder.location);
    let time = req.time.unwrap_or(mark.viewfinder.time);
    let width = req.width.unwrap_or(DEFAULT_W).clamp(16, MAX_EDGE);
    let height = req.height.unwrap_or(DEFAULT_H).clamp(16, MAX_EDGE);
    let sensor_aspect = sensor_w / sensor_h;
    let frame_aspect = aspect_w / aspect_h;
    let (frame_x, frame_y, frame_w, frame_h) = if frame_aspect > sensor_aspect {
        let h = sensor_aspect / frame_aspect;
        (0.0, (1.0 - h) * 0.5, 1.0, h)
    } else {
        let w = frame_aspect / sensor_aspect;
        ((1.0 - w) * 0.5, 0.0, w, 1.0)
    };
    let mut markers = Vec::new();
    for m in &mark.markers {
        if camera.plan_id != 0 && m.plan_id != 0 && m.plan_id != camera.plan_id {
            continue;
        }
        markers.push(project_marker(m.id, &m.name, marker_kind(m.kind), m.x_m, m.y_m, 0.0, x, y, z, heading, pitch, hfov, vfov));
    }
    let rgba = raster(width, height, location, time, frame_x, frame_y, frame_w, frame_h, &markers)?;
    let png_base64 = if req.include_png { base64_encode(&encode_rgba(width, height, &rgba)?) } else { String::new() };
    Ok(ViewfinderPreview {
        camera_mark_id: camera.id,
        camera_entity_id: entity_id,
        focal_length_mm: focal,
        sensor_width_mm: sensor_w,
        sensor_height_mm: sensor_h,
        hfov_deg: hfov,
        vfov_deg: vfov,
        aspect_w,
        aspect_h,
        heading_deg: heading,
        pitch_deg: pitch,
        location,
        time,
        frame_x,
        frame_y,
        frame_w,
        frame_h,
        markers,
        width,
        height,
        png_base64,
    })
}

/// Same preview plus the RGBA8 raster (engine export path).
pub fn preview_rgba(mark: &CameraMarkProject, cameras: &CameraProject, req: &PreviewRequest) -> Result<(ViewfinderPreview, Vec<u8>), CameraAppsError> {
    let mut preview = preview(mark, cameras, &PreviewRequest { include_png: true, ..req.clone() })?;
    let rgba = raster(
        preview.width,
        preview.height,
        preview.location,
        preview.time,
        preview.frame_x,
        preview.frame_y,
        preview.frame_w,
        preview.frame_h,
        &preview.markers,
    )?;
    if preview.png_base64.is_empty() {
        preview.png_base64 = base64_encode(&encode_rgba(preview.width, preview.height, &rgba)?);
    }
    Ok((preview, rgba))
}

fn resolve_camera<'a>(mark: &'a CameraMarkProject, req: &PreviewRequest) -> Result<&'a MarkCamera, CameraAppsError> {
    if req.camera_mark_id != 0 {
        return mark.cameras.iter().find(|c| c.id == req.camera_mark_id).ok_or_else(|| CameraAppsError::Invalid("unknown camera_mark camera id".into()));
    }
    if req.camera_entity_id != 0
        && let Some(c) = mark.cameras.iter().find(|c| c.camera_id == req.camera_entity_id)
    {
        return Ok(c);
    }
    mark.cameras.first().ok_or_else(|| CameraAppsError::Invalid("no camera_mark camera for the viewfinder".into()))
}

fn synced_pose(camera: &MarkCamera, cameras: &CameraProject, requested_entity: u64) -> Result<(f64, f64, f64, f64, f64, f64, f64, f64, u64), CameraAppsError> {
    let entity_id = if requested_entity != 0 { requested_entity } else { camera.camera_id };
    if entity_id != 0 {
        if let Some(entity) = cameras.cameras.get(&CameraId(entity_id)) {
            return pose_from_entity(entity, camera);
        }
        if requested_entity != 0 {
            return Err(CameraAppsError::Invalid("unknown camera entity id".into()));
        }
    }
    Ok((
        camera.focal_length_mm,
        camera.sensor_width_mm,
        camera.sensor_height_mm,
        camera.x_m,
        camera.y_m,
        camera.z_m,
        camera.heading_deg,
        camera.pitch_deg,
        camera.camera_id,
    ))
}

fn pose_from_entity(entity: &CameraEntity, fallback: &MarkCamera) -> Result<(f64, f64, f64, f64, f64, f64, f64, f64, u64), CameraAppsError> {
    let focal = if entity.intrinsics.focal_length_mm > 0.0 { entity.intrinsics.focal_length_mm } else { fallback.focal_length_mm };
    let sw = if entity.intrinsics.sensor_width_mm > 0.0 { entity.intrinsics.sensor_width_mm } else { fallback.sensor_width_mm };
    let sh = if entity.intrinsics.sensor_height_mm > 0.0 { entity.intrinsics.sensor_height_mm } else { fallback.sensor_height_mm };
    let heading = yaw_deg(entity.extrinsics.rotation).unwrap_or(fallback.heading_deg);
    Ok((focal, sw, sh, entity.extrinsics.position[0], entity.extrinsics.position[1], entity.extrinsics.position[2], heading, fallback.pitch_deg, entity.id.0))
}

fn yaw_deg(q: [f64; 4]) -> Option<f64> {
    if !q.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(2.0 * q[3].atan2(q[0]).to_degrees())
}

fn marker_kind(kind: crate::mark::MarkMarkerKind) -> &'static str {
    match kind {
        crate::mark::MarkMarkerKind::Actor => "actor",
        crate::mark::MarkMarkerKind::Equipment => "equipment",
    }
}

fn project_marker(
    id: u64,
    name: &str,
    kind: &str,
    mx: f64,
    my: f64,
    mz: f64,
    cx: f64,
    cy: f64,
    cz: f64,
    heading: f64,
    pitch: f64,
    hfov: f64,
    vfov: f64,
) -> ProjectedMarker {
    let dx = mx - cx;
    let dy = my - cy;
    let dz = mz - cz;
    let depth = (dx * dx + dy * dy).sqrt();
    let bearing = dy.atan2(dx).to_degrees();
    let mut delta = bearing - heading;
    while delta > 180.0 {
        delta -= 360.0;
    }
    while delta < -180.0 {
        delta += 360.0;
    }
    let u = 0.5 + delta / hfov.max(1e-6);
    let elev = dz.atan2(depth.max(1e-6)).to_degrees() - pitch;
    let v = 0.5 - elev / vfov.max(1e-6);
    let in_frame = depth > 1e-6 && (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) && delta.abs() <= hfov * 0.5;
    ProjectedMarker { id, name: name.to_string(), kind: kind.to_string(), u, v, depth_m: depth, in_frame }
}

fn raster(
    width: u32,
    height: u32,
    location: ViewLocation,
    time: ViewTime,
    frame_x: f64,
    frame_y: f64,
    frame_w: f64,
    frame_h: f64,
    markers: &[ProjectedMarker],
) -> Result<Vec<u8>, CameraAppsError> {
    let w = width as usize;
    let h = height as usize;
    let mut rgba = vec![0u8; w.checked_mul(h).and_then(|n| n.checked_mul(4)).ok_or_else(|| CameraAppsError::Invalid("viewfinder raster overflow".into()))?];
    let sky = location.sky(time);
    for px in rgba.chunks_exact_mut(4) {
        px[0] = sky[0];
        px[1] = sky[1];
        px[2] = sky[2];
        px[3] = 255;
    }
    let x0 = (frame_x * width as f64).round() as i32;
    let y0 = (frame_y * height as f64).round() as i32;
    let x1 = ((frame_x + frame_w) * width as f64).round() as i32;
    let y1 = ((frame_y + frame_h) * height as f64).round() as i32;
    draw_rect(&mut rgba, w, h, x0, y0, x1, y1, [230, 230, 230, 255]);
    for m in markers {
        if !m.in_frame {
            continue;
        }
        let px = (m.u * width as f64).round() as i32;
        let py = (m.v * height as f64).round() as i32;
        let colour = if m.kind == "actor" { [230, 90, 90, 255] } else { [200, 120, 220, 255] };
        fill_dot(&mut rgba, w, h, px, py, colour);
    }
    Ok(rgba)
}

fn draw_rect(rgba: &mut [u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, colour: [u8; 4]) {
    for x in x0..=x1 {
        put(rgba, w, h, x, y0, colour);
        put(rgba, w, h, x, y1, colour);
    }
    for y in y0..=y1 {
        put(rgba, w, h, x0, y, colour);
        put(rgba, w, h, x1, y, colour);
    }
}

fn fill_dot(rgba: &mut [u8], w: usize, h: usize, cx: i32, cy: i32, colour: [u8; 4]) {
    for dy in -2..=2 {
        for dx in -2..=2 {
            put(rgba, w, h, cx + dx, cy + dy, colour);
        }
    }
}

fn put(rgba: &mut [u8], w: usize, h: usize, x: i32, y: i32, colour: [u8; 4]) {
    if x < 0 || y < 0 {
        return;
    }
    let (xu, yu) = (x as usize, y as usize);
    if xu >= w || yu >= h {
        return;
    }
    let i = (yu * w + xu) * 4;
    if let Some(slot) = rgba.get_mut(i..i + 4) {
        slot.copy_from_slice(&colour);
    }
}

/// Standard base64 (no wrap). Used for PNG payloads in JSON.
pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0usize;
    while i < data.len() {
        let b0 = data[i];
        let b1 = data.get(i + 1).copied();
        let b2 = data.get(i + 2).copied();
        out.push(T[(b0 >> 2) as usize] as char);
        out.push(T[(((b0 & 0x03) << 4) | (b1.unwrap_or(0) >> 4)) as usize] as char);
        if b1.is_some() {
            out.push(T[(((b1.unwrap_or(0) & 0x0f) << 2) | (b2.unwrap_or(0) >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if b2.is_some() {
            out.push(T[(b2.unwrap_or(0) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

/// Decode standard base64. Rejects truncated or illegal input.
pub fn base64_decode(text: &str) -> Result<Vec<u8>, CameraAppsError> {
    fn val(c: u8) -> Result<u8, CameraAppsError> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(CameraAppsError::Invalid("invalid base64".into())),
        }
    }
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return Err(CameraAppsError::Invalid("invalid base64 length".into()));
    }
    let mut out = Vec::new();
    for chunk in bytes.chunks_exact(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let n0 = val(chunk[0])?;
        let n1 = val(chunk[1])?;
        let n2 = if chunk[2] == b'=' { 0 } else { val(chunk[2])? };
        let n3 = if chunk[3] == b'=' { 0 } else { val(chunk[3])? };
        out.push((n0 << 2) | (n1 >> 4));
        if pad < 2 {
            out.push((n1 << 4) | (n2 >> 2));
        }
        if pad < 1 {
            out.push((n2 << 6) | n3);
        }
    }
    Ok(out)
}
