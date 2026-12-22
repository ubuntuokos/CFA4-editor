//! CAM-CTRL project section (`camera_ctrl`): source, boxes, tracks, script, bindings.
//!
//! CA2 fills tracking state, events and control-output bindings. The 2D trackers themselves
//! stay in `objects.track` / SORT / `track.rs` / `cftrack.rs` / `homography.rs`; this module
//! stores the results and decides which events fire.

use serde::{Deserialize, Serialize};

use crate::CameraAppsError;

/// Tracking events a binding may listen for.
pub const CTRL_EVENTS: &[&str] = &["lock", "loss", "drift", "zone", "delta"];

/// Engine (or GUI) command ids a CAM-CTRL binding or script may invoke.
/// Same idea as the control-surface allowlist: playback, playhead, markers, and CAM-CTRL queries.
pub const CTRL_ALLOWED_COMMANDS: &[&str] = &[
    "playback.toggle",
    "playback.stop",
    "playback.forward",
    "playback.reverse",
    "playhead.set",
    "playhead.step",
    "playhead.stepForward",
    "playhead.stepBack",
    "playhead.start",
    "playhead.end",
    "markers.add",
    "camera.ctrl.track.list",
    "camera.ctrl.track.stop",
    "camera.ctrl.binding.list",
];

/// Drift above this many pixels from the lock position raises the drift flag.
pub const DRIFT_PX: f64 = 8.0;
/// Centre motion above this many pixels in one frame raises a delta event.
pub const DELTA_PX: f64 = 1.0;
/// Confidence below this marks a weak track.
pub const MIN_CONFIDENCE: f64 = 0.3;

/// One axis-aligned tracking box in source pixels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlBox {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
}

impl CtrlBox {
    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite()) && self.w > 0.0 && self.h > 0.0
    }

    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// One tracked object recorded in the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlTrack {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub lost: bool,
    #[serde(default)]
    pub drift: bool,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
    #[serde(default)]
    pub frame: u64,
}

/// One control-surface binding from a tracking event to an allowed command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CtrlBinding {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub command: String,
    #[serde(default, skip_serializing_if = "serde_json_params_empty")]
    pub params: BindingParams,
    /// Optional track this binding listens to (0 = any track).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub track: u64,
    /// Optional zone for the `zone` event, source pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<CtrlBox>,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

fn serde_json_params_empty(p: &BindingParams) -> bool {
    p.0.is_empty()
}

/// Binding command parameters as a JSON object stored with string keys.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BindingParams(pub std::collections::BTreeMap<String, serde_json::Value>);

/// Additive `Project.camera_ctrl` section. Missing in older files; defaults to empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraCtrlProject {
    /// Clip or camera source reference (path or item id as text). Empty = unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<CtrlBox>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<CtrlTrack>,
    /// Path of the user script, if any. The script itself is not stored here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<CtrlBinding>,
}

impl CameraCtrlProject {
    pub fn is_empty(&self) -> bool {
        self.source.is_empty() && self.boxes.is_empty() && self.tracks.is_empty() && self.script.is_empty() && self.bindings.is_empty()
    }

    /// Hostile input: empty or non-finite boxes, a missing source when boxes exist, bad tracks, bad bindings.
    pub fn validate(&self) -> Result<(), CameraAppsError> {
        if !self.boxes.is_empty() && self.source.is_empty() {
            return Err(CameraAppsError::Invalid("camera_ctrl boxes need a source clip".into()));
        }
        for b in &self.boxes {
            if ![b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()) {
                return Err(CameraAppsError::Invalid("camera_ctrl box has a non-finite edge".into()));
            }
            if b.w <= 0.0 || b.h <= 0.0 {
                return Err(CameraAppsError::Invalid("camera_ctrl box is empty".into()));
            }
        }
        for t in &self.tracks {
            if !t.confidence.is_finite() {
                return Err(CameraAppsError::Invalid("camera_ctrl track confidence is not finite".into()));
            }
            if ![t.x, t.y, t.w, t.h].iter().all(|v| v.is_finite()) {
                return Err(CameraAppsError::Invalid("camera_ctrl track has a non-finite box".into()));
            }
        }
        for b in &self.bindings {
            validate_binding(b)?;
        }
        Ok(())
    }
}

/// True when `command` is on the CAM-CTRL allowlist.
pub fn command_allowed(command: &str) -> bool {
    CTRL_ALLOWED_COMMANDS.contains(&command)
}

/// True when `event` is a known tracking event.
pub fn event_known(event: &str) -> bool {
    CTRL_EVENTS.contains(&event)
}

/// Hostile binding: unknown event, empty/forbidden command, empty zone.
pub fn validate_binding(b: &CtrlBinding) -> Result<(), CameraAppsError> {
    if !event_known(&b.event) {
        return Err(CameraAppsError::Invalid(format!("camera_ctrl binding has an unknown event `{}`", b.event)));
    }
    if b.command.is_empty() {
        return Err(CameraAppsError::Invalid("camera_ctrl binding command is empty".into()));
    }
    if !command_allowed(&b.command) {
        return Err(CameraAppsError::Invalid(format!("camera_ctrl binding command `{}` is not allowed", b.command)));
    }
    if b.event == "zone" {
        match &b.zone {
            Some(z) if z.is_valid() => {}
            _ => return Err(CameraAppsError::Invalid("camera_ctrl zone binding needs a non-empty zone".into())),
        }
    }
    if let Some(z) = &b.zone
        && !z.is_valid()
    {
        return Err(CameraAppsError::Invalid("camera_ctrl binding zone is empty".into()));
    }
    Ok(())
}

/// One observation of a track after a frame (from SORT / a 2D tracker).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackObservation {
    pub id: u64,
    pub bbox: CtrlBox,
    pub confidence: f64,
}

/// Events produced by one frame of tracking.
#[derive(Clone, Debug, PartialEq)]
pub struct CtrlEvent {
    pub kind: String,
    pub track: u64,
    pub frame: u64,
    pub dx: f64,
    pub dy: f64,
}

/// Live multi-object tracking state (session; the project keeps the last snapshot).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CtrlTrackState {
    pub tracks: Vec<CtrlTrack>,
    pub frame: u64,
    pub lost_ids: Vec<u64>,
}

impl CtrlTrackState {
    /// Apply this frame's observations. Tracks that disappear are marked lost.
    pub fn apply_frame(&mut self, observations: &[TrackObservation], zones: &[CtrlBox]) -> Vec<CtrlEvent> {
        self.frame = self.frame.saturating_add(1);
        let mut events = Vec::new();

        for obs in observations {
            if !obs.bbox.is_valid() || !obs.confidence.is_finite() {
                continue;
            }
            let (cx, cy) = obs.bbox.centre();
            if let Some(existing) = self.tracks.iter_mut().find(|t| t.id == obs.id) {
                let (px, py) = (existing.x + existing.w * 0.5, existing.y + existing.h * 0.5);
                let dx = cx - px;
                let dy = cy - py;
                let was_lost = existing.lost;
                existing.x = obs.bbox.x;
                existing.y = obs.bbox.y;
                existing.w = obs.bbox.w;
                existing.h = obs.bbox.h;
                existing.confidence = obs.confidence.clamp(0.0, 1.0);
                existing.lost = obs.confidence < MIN_CONFIDENCE;
                existing.frame = self.frame;
                if was_lost && !existing.lost {
                    events.push(CtrlEvent { kind: "lock".into(), track: obs.id, frame: self.frame, dx, dy });
                }
                if existing.lost && !was_lost {
                    events.push(CtrlEvent { kind: "loss".into(), track: obs.id, frame: self.frame, dx, dy });
                    if !self.lost_ids.contains(&obs.id) {
                        self.lost_ids.push(obs.id);
                    }
                }
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > DELTA_PX {
                    events.push(CtrlEvent { kind: "delta".into(), track: obs.id, frame: self.frame, dx, dy });
                }
            } else {
                let track = CtrlTrack {
                    id: obs.id,
                    label: format!("track-{}", obs.id),
                    confidence: obs.confidence.clamp(0.0, 1.0),
                    lost: obs.confidence < MIN_CONFIDENCE,
                    drift: false,
                    x: obs.bbox.x,
                    y: obs.bbox.y,
                    w: obs.bbox.w,
                    h: obs.bbox.h,
                    frame: self.frame,
                };
                events.push(CtrlEvent { kind: "lock".into(), track: obs.id, frame: self.frame, dx: 0.0, dy: 0.0 });
                self.tracks.push(track);
            }
            if let Some(t) = self.tracks.iter().find(|t| t.id == obs.id) {
                let (tcx, tcy) = (t.x + t.w * 0.5, t.y + t.h * 0.5);
                for z in zones {
                    if z.is_valid() && z.contains_point(tcx, tcy) {
                        events.push(CtrlEvent { kind: "zone".into(), track: obs.id, frame: self.frame, dx: 0.0, dy: 0.0 });
                    }
                }
            }
        }

        let live: Vec<u64> = observations.iter().filter(|o| o.bbox.is_valid()).map(|o| o.id).collect();
        for t in &mut self.tracks {
            if !live.contains(&t.id) && !t.lost {
                t.lost = true;
                t.confidence = 0.0;
                t.frame = self.frame;
                events.push(CtrlEvent { kind: "loss".into(), track: t.id, frame: self.frame, dx: 0.0, dy: 0.0 });
                if !self.lost_ids.contains(&t.id) {
                    self.lost_ids.push(t.id);
                }
            }
        }
        events
    }

    /// Mark drift when a track's centre is farther than [`DRIFT_PX`] from `origin`.
    pub fn mark_drift(&mut self, id: u64, origin: (f64, f64)) -> Option<CtrlEvent> {
        let t = self.tracks.iter_mut().find(|t| t.id == id)?;
        let (cx, cy) = (t.x + t.w * 0.5, t.y + t.h * 0.5);
        let dist = ((cx - origin.0).powi(2) + (cy - origin.1).powi(2)).sqrt();
        if dist > DRIFT_PX && !t.drift {
            t.drift = true;
            return Some(CtrlEvent { kind: "drift".into(), track: id, frame: self.frame, dx: cx - origin.0, dy: cy - origin.1 });
        }
        None
    }
}

/// Bindings that match `event` (and optional track id).
pub fn matching_bindings<'a>(bindings: &'a [CtrlBinding], event: &CtrlEvent) -> Vec<&'a CtrlBinding> {
    bindings.iter().filter(|b| b.event == event.kind && (b.track == 0 || b.track == event.track) && command_allowed(&b.command)).collect()
}

/// Known-geometry moving box for synthetic tests.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticObject {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub vx: f64,
    pub vy: f64,
    /// Frame index (0-based) at which the object disappears; `None` = stays.
    pub gone_at: Option<u64>,
}

impl SyntheticObject {
    pub fn at_frame(&self, frame: u64) -> Option<CtrlBox> {
        if self.gone_at.is_some_and(|g| frame >= g) {
            return None;
        }
        let f = frame as f64;
        Some(CtrlBox { id: 0, x: self.x + self.vx * f, y: self.y + self.vy * f, w: self.w, h: self.h })
    }
}

/// Survival = frames a track stayed locked / frames the object was present.
pub fn track_survival(locked_frames: u64, present_frames: u64) -> f64 {
    if present_frames == 0 {
        return 0.0;
    }
    locked_frames as f64 / present_frames as f64
}

/// Mean centre error in pixels.
pub fn mean_drift(errors: &[f64]) -> f64 {
    if errors.is_empty() {
        return 0.0;
    }
    errors.iter().copied().sum::<f64>() / errors.len() as f64
}
