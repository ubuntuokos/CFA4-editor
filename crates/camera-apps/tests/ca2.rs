//! CA2 acceptance: CAM-CTRL state, bindings, schema round-trip, hostile input.

use cfa4_camera_apps::ctrl::{
    CameraCtrlProject, CtrlBinding, CtrlBox, CtrlTrack, CtrlTrackState, SyntheticObject, TrackObservation, command_allowed, matching_bindings, mean_drift,
    track_survival, validate_binding,
};

fn obs(id: u64, x: f64, y: f64) -> TrackObservation {
    TrackObservation { id, bbox: CtrlBox { id, x, y, w: 20.0, h: 16.0 }, confidence: 0.95 }
}

#[test]
fn track_state_locks_moves_and_signals_loss() {
    let mut state = CtrlTrackState::default();
    let e0 = state.apply_frame(&[obs(1, 10.0, 10.0)], &[]);
    assert!(e0.iter().any(|e| e.kind == "lock" && e.track == 1));
    let e1 = state.apply_frame(&[obs(1, 12.0, 11.0)], &[]);
    assert!(e1.iter().any(|e| e.kind == "delta"));
    let e2 = state.apply_frame(&[], &[]);
    assert!(e2.iter().any(|e| e.kind == "loss" && e.track == 1));
    assert!(state.tracks.iter().any(|t| t.id == 1 && t.lost));
}

#[test]
fn drift_flag_raises_after_leaving_the_lock_centre() {
    let mut state = CtrlTrackState::default();
    state.apply_frame(&[obs(1, 0.0, 0.0)], &[]);
    state.apply_frame(&[obs(1, 20.0, 0.0)], &[]);
    let ev = state.mark_drift(1, (10.0, 8.0));
    assert!(ev.is_some_and(|e| e.kind == "drift"));
    assert!(state.tracks.iter().any(|t| t.drift));
}

#[test]
fn zone_event_fires_when_the_centre_enters() {
    let mut state = CtrlTrackState::default();
    let zone = CtrlBox { id: 9, x: 0.0, y: 0.0, w: 50.0, h: 50.0 };
    let events = state.apply_frame(&[obs(1, 10.0, 10.0)], &[zone]);
    assert!(events.iter().any(|e| e.kind == "zone"));
}

#[test]
fn bindings_match_event_and_reject_hostile_rows() {
    let ok = CtrlBinding { id: 1, event: "loss".into(), command: "markers.add".into(), ..CtrlBinding::default() };
    validate_binding(&ok).unwrap();
    let events = [cfa4_camera_apps::ctrl::CtrlEvent { kind: "loss".into(), track: 1, frame: 3, dx: 0.0, dy: 0.0 }];
    assert_eq!(matching_bindings(&[ok], &events[0]).len(), 1);

    let bad_event = CtrlBinding { event: "explode".into(), command: "markers.add".into(), ..CtrlBinding::default() };
    assert!(validate_binding(&bad_event).is_err());
    let bad_cmd = CtrlBinding { event: "lock".into(), command: "file.save".into(), ..CtrlBinding::default() };
    assert!(validate_binding(&bad_cmd).is_err());
    let empty = CtrlBinding { event: "lock".into(), command: String::new(), ..CtrlBinding::default() };
    assert!(validate_binding(&empty).is_err());
    assert!(!command_allowed("file.save"));
}

#[test]
fn schema_round_trip_keeps_ca2_fields_and_old_json() {
    let mut section = CameraCtrlProject { source: "clip-1".into(), script: "follow.py".into(), ..CameraCtrlProject::default() };
    section.boxes.push(CtrlBox { id: 1, x: 10.0, y: 20.0, w: 30.0, h: 40.0 });
    section.tracks.push(CtrlTrack { id: 1, label: "A".into(), confidence: 0.9, lost: false, drift: true, x: 10.0, y: 20.0, w: 30.0, h: 40.0, frame: 4 });
    section.bindings.push(CtrlBinding { id: 2, event: "loss".into(), command: "markers.add".into(), ..CtrlBinding::default() });
    let back: CameraCtrlProject = serde_json::from_str(&serde_json::to_string(&section).unwrap()).unwrap();
    assert_eq!(section, back);
    back.validate().unwrap();

    let old: CameraCtrlProject = serde_json::from_str(r#"{"source":"clip","boxes":[{"id":1,"x":1.0,"y":2.0,"w":3.0,"h":4.0}]}"#).unwrap();
    old.validate().unwrap();
    assert_eq!(old.tracks.len(), 0);
}

#[test]
fn hostile_empty_box_missing_source_and_invalid_binding() {
    let empty_box =
        CameraCtrlProject { source: "clip".into(), boxes: vec![CtrlBox { id: 1, x: 0.0, y: 0.0, w: 0.0, h: 10.0 }], ..CameraCtrlProject::default() };
    assert!(empty_box.validate().is_err());
    let missing = CameraCtrlProject { boxes: vec![CtrlBox { id: 1, x: 0.0, y: 0.0, w: 4.0, h: 4.0 }], ..CameraCtrlProject::default() };
    assert!(missing.validate().is_err());
    let mut bad = CameraCtrlProject { source: "clip".into(), ..CameraCtrlProject::default() };
    bad.bindings.push(CtrlBinding { id: 1, event: "lock".into(), command: "osc.send".into(), ..CtrlBinding::default() });
    assert!(bad.validate().is_err());
}

#[test]
fn synthetic_known_geometry_survival_and_drift_metrics() {
    let obj = SyntheticObject { x: 40.0, y: 50.0, w: 24.0, h: 24.0, vx: 1.0, vy: 0.5, gone_at: Some(110) };
    let mut locked = 0u64;
    let mut present = 0u64;
    let mut errors = Vec::new();
    let mut state = CtrlTrackState::default();
    let mut lost_signaled = false;
    for frame in 0..120 {
        match obj.at_frame(frame) {
            Some(b) => {
                present += 1;
                let events = state.apply_frame(&[TrackObservation { id: 1, bbox: b.clone(), confidence: 0.99 }], &[]);
                if state.tracks.iter().any(|t| t.id == 1 && !t.lost) {
                    locked += 1;
                }
                let (cx, cy) = b.centre();
                if let Some(t) = state.tracks.iter().find(|t| t.id == 1) {
                    let (tx, ty) = (t.x + t.w * 0.5, t.y + t.h * 0.5);
                    errors.push(((tx - cx).powi(2) + (ty - cy).powi(2)).sqrt());
                }
                let _ = events;
            }
            None => {
                let events = state.apply_frame(&[], &[]);
                if events.iter().any(|e| e.kind == "loss") {
                    lost_signaled = true;
                }
            }
        }
    }
    assert!(track_survival(locked, present) >= 0.95, "survival {}", track_survival(locked, present));
    assert!(mean_drift(&errors) <= 2.0, "drift {}", mean_drift(&errors));
    assert!(lost_signaled, "track-loss must be signaled");
}
