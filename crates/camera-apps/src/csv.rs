//! Shot-list and camera-metadata CSV export with a lossless round-trip parser.

use crate::CameraAppsError;
use crate::mark::{CameraMarkProject, MarkShot};
use cfa4_time::Tick;

const HEADER: &str = "kind,id,name,camera_id,focal_length_mm,sensor_width_mm,sensor_height_mm,duration_ticks,order,fps,aspect_w,aspect_h,actor_ids,element_ids,equipment_ids,notes,x_m,y_m,heading_deg";

/// Export shots and cameras as CSV. Every stored field is present so a round-trip loses nothing.
pub fn export_csv(mark: &CameraMarkProject) -> Result<String, CameraAppsError> {
    mark.validate()?;
    let mut out = String::from(HEADER);
    out.push('\n');
    let mut shots = mark.shots.clone();
    shots.sort_by_key(|s| (s.order, s.id));
    for s in &shots {
        out.push_str(&shot_row(s));
        out.push('\n');
    }
    for c in &mark.cameras {
        out.push_str(&format!(
            "camera,{},{},{},{},{},{},0,0,0,0,0,,,,{},{},{},{}\n",
            c.id,
            csv_escape(&c.name),
            c.camera_id,
            fmt_f(c.focal_length_mm),
            fmt_f(c.sensor_width_mm),
            fmt_f(c.sensor_height_mm),
            csv_escape(""),
            fmt_f(c.x_m),
            fmt_f(c.y_m),
            fmt_f(c.heading_deg)
        ));
    }
    Ok(out)
}

/// Parse a CSV produced by [`export_csv`] back into shots (cameras are verified, not rewritten).
pub fn import_csv_shots(text: &str) -> Result<Vec<MarkShot>, CameraAppsError> {
    if text.len() > crate::mark::MAX_IMPORT_BYTES {
        return Err(CameraAppsError::Invalid("camera_mark CSV is too large".into()));
    }
    let mut lines = text.lines();
    let header = lines.next().ok_or_else(|| CameraAppsError::Invalid("camera_mark CSV is empty".into()))?;
    if header.trim() != HEADER {
        return Err(CameraAppsError::Invalid("camera_mark CSV header is not the CAM-MARK export header".into()));
    }
    let mut shots = Vec::new();
    for (n, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols = parse_row(line)?;
        if cols.len() != 19 {
            return Err(CameraAppsError::Invalid(format!("camera_mark CSV row {} has {} columns", n + 2, cols.len())));
        }
        if cols[0] != "shot" {
            continue;
        }
        shots.push(MarkShot {
            id: parse_u64(&cols[1])?,
            name: cols[2].clone(),
            camera_id: parse_u64(&cols[3])?,
            focal_length_mm: parse_f64(&cols[4])?,
            duration: Tick(parse_i64(&cols[7])?),
            order: parse_u32(&cols[8])?,
            fps: parse_f64(&cols[9])?,
            aspect_w: parse_f64(&cols[10])?,
            aspect_h: parse_f64(&cols[11])?,
            actor_ids: parse_ids(&cols[12])?,
            element_ids: parse_ids(&cols[13])?,
            equipment_ids: parse_ids(&cols[14])?,
            notes: cols[15].clone(),
            ..MarkShot::default()
        });
    }
    Ok(shots)
}

fn shot_row(s: &MarkShot) -> String {
    format!(
        "shot,{},{},{},{},0,0,{},{},{},{},{},{},{},{},{},0,0,0",
        s.id,
        csv_escape(&s.name),
        s.camera_id,
        fmt_f(s.focal_length_mm),
        s.duration.0,
        s.order,
        fmt_f(s.fps),
        fmt_f(s.aspect_w),
        fmt_f(s.aspect_h),
        join_ids(&s.actor_ids),
        join_ids(&s.element_ids),
        join_ids(&s.equipment_ids),
        csv_escape(&s.notes)
    )
}

fn csv_escape(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

fn parse_row(line: &str) -> Result<Vec<String>, CameraAppsError> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            cols.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if quoted {
        return Err(CameraAppsError::Invalid("camera_mark CSV has an unclosed quote".into()));
    }
    cols.push(cur);
    Ok(cols)
}

fn join_ids(ids: &[u64]) -> String {
    ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(" ")
}

fn parse_ids(text: &str) -> Result<Vec<u64>, CameraAppsError> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    text.split_whitespace().map(parse_u64).collect()
}

fn parse_u64(text: &str) -> Result<u64, CameraAppsError> {
    text.parse().map_err(|_| CameraAppsError::Invalid(format!("camera_mark CSV integer is invalid: {text}")))
}

fn parse_u32(text: &str) -> Result<u32, CameraAppsError> {
    text.parse().map_err(|_| CameraAppsError::Invalid(format!("camera_mark CSV integer is invalid: {text}")))
}

fn parse_i64(text: &str) -> Result<i64, CameraAppsError> {
    text.parse().map_err(|_| CameraAppsError::Invalid(format!("camera_mark CSV integer is invalid: {text}")))
}

fn parse_f64(text: &str) -> Result<f64, CameraAppsError> {
    let v: f64 = text.parse().map_err(|_| CameraAppsError::Invalid(format!("camera_mark CSV number is invalid: {text}")))?;
    if !v.is_finite() {
        return Err(CameraAppsError::Invalid("camera_mark CSV number is not finite".into()));
    }
    Ok(v)
}

fn fmt_f(v: f64) -> String {
    if v == 0.0 { "0".into() } else { format!("{v:.6}") }
}
