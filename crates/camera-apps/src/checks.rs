//! Continuity Validator: 180° / 30° rules, actor position, light direction, equipment.
//! Findings are advisory: they never block saving or editing.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;
use crate::mark::{CameraMarkProject, MarkMarkerKind, MarkShot};

const ACTOR_JUMP_M: f64 = 0.5;
const LIGHT_DELTA_DEG: f64 = 15.0;
const MIN_ANGLE_DEG: f64 = 30.0;

/// One continuity finding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckFinding {
    pub rule_id: String,
    pub severity: String,
    pub reason: String,
    pub shot_ids: Vec<u64>,
    pub element_ids: Vec<u64>,
}

/// Run every CAM-MARK continuity rule. Empty shot lists yield no findings.
pub fn run_checks(mark: &CameraMarkProject) -> Result<Vec<CheckFinding>, CameraAppsError> {
    mark.validate()?;
    let mut shots = mark.shots.clone();
    shots.sort_by_key(|s| (s.order, s.id));
    let mut findings = Vec::new();
    check_180(mark, &shots, &mut findings);
    check_30(mark, &shots, &mut findings);
    check_actors(mark, &shots, &mut findings);
    check_lights(mark, &shots, &mut findings);
    check_equipment(mark, &shots, &mut findings);
    Ok(findings)
}

fn check_180(mark: &CameraMarkProject, shots: &[MarkShot], out: &mut Vec<CheckFinding>) {
    for pair in shots.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let Some((ax, ay, bx, by, ids)) = line_of_action(mark, a, b) else { continue };
        let Some(ca) = camera_xy(mark, a) else { continue };
        let Some(cb) = camera_xy(mark, b) else { continue };
        let sa = side(ax, ay, bx, by, ca.0, ca.1);
        let sb = side(ax, ay, bx, by, cb.0, cb.1);
        if sa != 0 && sb != 0 && sa != sb {
            out.push(CheckFinding {
                rule_id: "continuity.180".into(),
                severity: "warning".into(),
                reason: format!(
                    "180-degree rule: shots {} and {} place cameras on opposite sides of the line of action between elements {} and {}",
                    a.id, b.id, ids.0, ids.1
                ),
                shot_ids: vec![a.id, b.id],
                element_ids: vec![ids.0, ids.1],
            });
        }
    }
}

fn check_30(mark: &CameraMarkProject, shots: &[MarkShot], out: &mut Vec<CheckFinding>) {
    for pair in shots.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let Some(subject) = shared_subject(a, b) else { continue };
        let Some((sx, sy)) = marker_xy(mark, a, subject) else { continue };
        let Some(ca) = camera_xy(mark, a) else { continue };
        let Some(cb) = camera_xy(mark, b) else { continue };
        let ang_a = (ca.1 - sy).atan2(ca.0 - sx).to_degrees();
        let ang_b = (cb.1 - sy).atan2(cb.0 - sx).to_degrees();
        let delta = angle_delta(ang_a, ang_b);
        if delta + 1e-9 < MIN_ANGLE_DEG {
            out.push(CheckFinding {
                rule_id: "continuity.30".into(),
                severity: "warning".into(),
                reason: format!(
                    "30-degree rule: shots {} and {} change the camera angle around subject {} by only {:.2} degrees (need at least 30)",
                    a.id, b.id, subject, delta
                ),
                shot_ids: vec![a.id, b.id],
                element_ids: vec![subject],
            });
        }
    }
}

fn check_actors(mark: &CameraMarkProject, shots: &[MarkShot], out: &mut Vec<CheckFinding>) {
    for pair in shots.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for actor in shared_ids(&a.actor_ids, &b.actor_ids) {
            let Some((ax, ay)) = marker_xy(mark, a, actor) else { continue };
            let Some((bx, by)) = marker_xy(mark, b, actor) else { continue };
            let dist = ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt();
            if dist > ACTOR_JUMP_M {
                out.push(CheckFinding {
                    rule_id: "continuity.actor_position".into(),
                    severity: "warning".into(),
                    reason: format!("actor position continuity: actor {actor} moves {dist:.3} m between shots {} and {} (limit {ACTOR_JUMP_M} m)", a.id, b.id),
                    shot_ids: vec![a.id, b.id],
                    element_ids: vec![actor],
                });
            }
        }
    }
}

fn check_lights(mark: &CameraMarkProject, shots: &[MarkShot], out: &mut Vec<CheckFinding>) {
    for pair in shots.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let Some(la) = light_heading(mark, a) else { continue };
        let Some(lb) = light_heading(mark, b) else { continue };
        let delta = angle_delta(la, lb);
        if delta > LIGHT_DELTA_DEG {
            out.push(CheckFinding {
                rule_id: "continuity.light_direction".into(),
                severity: "warning".into(),
                reason: format!(
                    "light direction continuity: key light heading changes by {delta:.2} degrees between shots {} and {} (limit {LIGHT_DELTA_DEG})",
                    a.id, b.id
                ),
                shot_ids: vec![a.id, b.id],
                element_ids: light_ids(mark, a, b),
            });
        }
    }
}

fn check_equipment(mark: &CameraMarkProject, shots: &[MarkShot], out: &mut Vec<CheckFinding>) {
    for pair in shots.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let mut missing: Vec<u64> = a.equipment_ids.iter().copied().filter(|id| !b.equipment_ids.contains(id)).collect();
        missing.extend(b.equipment_ids.iter().copied().filter(|id| !a.equipment_ids.contains(id)));
        missing.sort_unstable();
        missing.dedup();
        if missing.is_empty() {
            continue;
        }
        if a.notes.to_ascii_lowercase().contains("equipment change") || b.notes.to_ascii_lowercase().contains("equipment change") {
            continue;
        }
        let names: Vec<String> =
            missing.iter().map(|id| mark.markers.iter().find(|m| m.id == *id).map(|m| m.name.clone()).unwrap_or_else(|| id.to_string())).collect();
        out.push(CheckFinding {
            rule_id: "continuity.equipment".into(),
            severity: "warning".into(),
            reason: format!("equipment continuity: shots {} and {} differ in equipment ({})", a.id, b.id, names.join(", ")),
            shot_ids: vec![a.id, b.id],
            element_ids: missing,
        });
    }
}

fn line_of_action(mark: &CameraMarkProject, a: &MarkShot, b: &MarkShot) -> Option<(f64, f64, f64, f64, (u64, u64))> {
    let ids = if a.actor_ids.len() >= 2 {
        (a.actor_ids[0], a.actor_ids[1])
    } else if b.actor_ids.len() >= 2 {
        (b.actor_ids[0], b.actor_ids[1])
    } else {
        let actors: Vec<u64> = mark.markers.iter().filter(|m| m.kind == MarkMarkerKind::Actor).map(|m| m.id).collect();
        if actors.len() < 2 {
            return None;
        }
        (actors[0], actors[1])
    };
    let (ax, ay) = marker_xy(mark, a, ids.0).or_else(|| marker_xy(mark, b, ids.0))?;
    let (bx, by) = marker_xy(mark, a, ids.1).or_else(|| marker_xy(mark, b, ids.1))?;
    Some((ax, ay, bx, by, ids))
}

fn camera_xy(mark: &CameraMarkProject, shot: &MarkShot) -> Option<(f64, f64)> {
    let cam = if shot.camera_id != 0 { mark.cameras.iter().find(|c| c.id == shot.camera_id || c.camera_id == shot.camera_id) } else { mark.cameras.first() }?;
    Some((cam.x_m, cam.y_m))
}

fn marker_xy(mark: &CameraMarkProject, shot: &MarkShot, id: u64) -> Option<(f64, f64)> {
    if let Some(b) = shot.blocking.iter().find(|b| b.marker_id == id) {
        return Some((b.x_m, b.y_m));
    }
    mark.markers.iter().find(|m| m.id == id).map(|m| (m.x_m, m.y_m))
}

fn shared_subject(a: &MarkShot, b: &MarkShot) -> Option<u64> {
    if a.subject_id != 0 && a.subject_id == b.subject_id {
        return Some(a.subject_id);
    }
    shared_ids(&a.actor_ids, &b.actor_ids).into_iter().next()
}

fn shared_ids(a: &[u64], b: &[u64]) -> Vec<u64> {
    a.iter().copied().filter(|id| b.contains(id)).collect()
}

fn light_heading(mark: &CameraMarkProject, shot: &MarkShot) -> Option<f64> {
    if shot.has_light {
        return Some(shot.light_heading_deg);
    }
    for id in &shot.equipment_ids {
        if let Some(m) = mark.markers.iter().find(|m| m.id == *id && m.light) {
            return Some(m.heading_deg);
        }
    }
    mark.markers.iter().find(|m| m.light).map(|m| m.heading_deg)
}

fn light_ids(mark: &CameraMarkProject, a: &MarkShot, b: &MarkShot) -> Vec<u64> {
    let mut ids: Vec<u64> =
        a.equipment_ids.iter().chain(b.equipment_ids.iter()).copied().filter(|id| mark.markers.iter().any(|m| m.id == *id && m.light)).collect();
    if ids.is_empty() {
        ids.extend(mark.markers.iter().filter(|m| m.light).map(|m| m.id));
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn side(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> i8 {
    let c = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
    if c > 1e-9 {
        1
    } else if c < -1e-9 {
        -1
    } else {
        0
    }
}

fn angle_delta(a: f64, b: f64) -> f64 {
    let mut d = (a - b).abs() % 360.0;
    if d > 180.0 {
        d = 360.0 - d;
    }
    d
}
