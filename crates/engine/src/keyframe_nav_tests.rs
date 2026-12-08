//! `playhead.nextKeyframe` / `playhead.prevKeyframe` (CFA4-CONTROL-SURFACE-GESTURE-001 MG8 F2,
//! plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md` [DÖNTÉS 7, t155u]).

use cfa4_project::ClipId;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;

fn demo() -> (Session, ClipId, ClipId) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let (video, audio) = (q.video_tracks[0].items[0].id, q.audio_tracks[0].items[0].id);
    s.state.selection = vec![video];
    (s, video, audio)
}

fn span(s: &Session, clip: ClipId) -> (Tick, Tick) {
    let it = s.active_sequence().unwrap().find_item(clip).unwrap().1;
    (it.start, it.end())
}

fn frames(s: &Session, n: i64) -> Tick {
    s.sequence_rate().tick_of(n)
}

/// Every stop of `command` from `from`, until the playhead stays.
fn walk(s: &mut Session, command: &str, params: Value, from: Tick) -> Vec<Tick> {
    s.set_playhead(from);
    let mut stops = Vec::new();
    for _ in 0..10_000 {
        let reply = s.execute(command, params.clone()).unwrap();
        if reply["moved"] != true {
            assert_eq!(reply["time"].as_i64(), Some(stops.last().copied().unwrap_or(s.playhead()).0), "the playhead stays");
            return stops;
        }
        stops.push(Tick(reply["time"].as_i64().unwrap()));
    }
    panic!("no end");
}

#[test]
fn the_keyframe_commands_are_in_the_sequence_menu_without_a_key() {
    for (id, label) in [("playhead.nextKeyframe", "Go to Next Keyframe"), ("playhead.prevKeyframe", "Go to Previous Keyframe")] {
        let spec = crate::commands::find(id).unwrap();
        assert_eq!((spec.label, spec.menu, spec.shortcut), (label, &["Sequence"][..], None));
        assert!(crate::control_surfaces::gesture_command_allowed(id), "the playhead namespace (MG0 decision 6)");
    }
    let (mut s, _, _) = demo();
    let list = s.execute("command.list", json!({})).unwrap();
    let rows = list.as_array().or_else(|| list["commands"].as_array()).unwrap().clone();
    for id in ["playhead.nextKeyframe", "playhead.prevKeyframe"] {
        let row = rows.iter().find(|row| row["id"] == id).unwrap_or_else(|| panic!("{id} not listed"));
        assert_eq!(row["menu"], json!(["Sequence"]));
        assert_eq!(row["enabled"], true);
        assert_eq!(row["defaultShortcut"], Value::Null);
    }
}

#[test]
fn next_and_previous_keyframe_visit_every_animated_parameter_of_the_selected_clip() {
    let (mut s, video, audio) = demo();
    let (start, end) = span(&s, video);
    // a Motion key, an Opacity mask's Feather key, and a Volume key on the audio clip
    let scale_at = start + frames(&s, 10);
    s.execute("effects.addKeyframe", json!({"clip": video.0, "effect": "motion", "param": "scale", "time": scale_at.0})).unwrap();
    let mask_at = start + frames(&s, 20);
    s.set_playhead(mask_at);
    s.execute("masks.add", json!({"effect": "opacity", "shape": "polygon", "center": [400, 400], "size": [200, 200]})).unwrap();
    s.execute("effects.addKeyframe", json!({"clip": video.0, "effect": "opacity", "mask": 0, "param": "feather", "time": mask_at.0})).unwrap();
    let (a_start, _) = span(&s, audio);
    let volume_at = a_start + frames(&s, 30);
    s.execute("effects.addKeyframe", json!({"clip": audio.0, "effect": "volume", "param": "level", "time": volume_at.0})).unwrap();
    let undo = s.history.undo.len();

    let forward = walk(&mut s, "playhead.nextKeyframe", json!({}), start);
    assert!(forward.contains(&scale_at) && forward.contains(&mask_at), "{forward:?}");
    assert!(!forward.contains(&volume_at), "the audio clip is not selected: {forward:?}");
    assert!(forward.windows(2).all(|w| w[0] < w[1]), "{forward:?}");
    assert!(forward.iter().all(|t| *t > start && *t < end && s.sequence_rate().snap(*t) == *t), "inside the clip, on frames: {forward:?}");
    let mut back = walk(&mut s, "playhead.prevKeyframe", json!({}), end);
    back.reverse();
    let mut expected = forward.clone();
    // the clip's own first key at its start is reached going back only (next starts after `start`)
    if back.first() == Some(&start) {
        expected.insert(0, start);
    }
    assert_eq!(back, expected, "back retraces the same keys");
    // the Volume key is reached with the audio clip named, or selected
    let named = walk(&mut s, "playhead.nextKeyframe", json!({"clip": audio.0}), a_start);
    assert!(named.contains(&volume_at), "{named:?}");
    s.state.selection = vec![audio];
    assert!(walk(&mut s, "playhead.nextKeyframe", json!({}), a_start).contains(&volume_at));
    // navigation is not an edit
    assert_eq!(s.history.undo.len(), undo, "no undo step");
}

#[test]
fn keyframe_navigation_follows_speed_and_frames_and_stays_without_keys() {
    let (mut s, video, _) = demo();
    s.execute("clip.speedDuration", json!({"clips": [video.0], "speed": 200})).unwrap();
    let (start, _) = span(&s, video);
    let at = start + frames(&s, 7);
    let reply = s.execute("effects.addKeyframe", json!({"clip": video.0, "effect": "motion", "param": "rotation", "time": at.0})).unwrap();
    assert_ne!(reply["mediaTime"].as_i64(), Some(at.0));
    s.set_playhead(start + frames(&s, 6));
    let mut seen = Vec::new();
    for _ in 0..1000 {
        let r = s.execute("playhead.nextKeyframe", json!({})).unwrap();
        if r["moved"] != true || Tick(r["time"].as_i64().unwrap()) > at {
            break;
        }
        seen.push(Tick(r["time"].as_i64().unwrap()));
    }
    assert!(seen.contains(&at), "the key shown at {at:?} on a 200 % clip: {seen:?}");
    // a key inside the playhead's frame is not the next one
    s.set_playhead(at);
    let inside = at + Tick(1);
    s.execute("effects.addKeyframe", json!({"clip": video.0, "effect": "motion", "param": "scale", "time": inside.0})).unwrap();
    let r = s.execute("playhead.nextKeyframe", json!({})).unwrap();
    assert!(r["moved"] == false || r["time"].as_i64().unwrap() > at.0, "it moves on, or stays: {r}");
    assert_eq!(s.playhead(), Tick(r["time"].as_i64().unwrap()));
    assert!(s.playhead() != at || r["moved"] == false, "not the same frame again: {r}");
    // nothing selected and no clip: the playhead stays; a clip that is not there is skipped
    s.state.selection.clear();
    s.set_playhead(start);
    assert_eq!(s.execute("playhead.nextKeyframe", json!({})).unwrap(), json!({"time": start.0, "moved": false}));
    assert_eq!(s.execute("playhead.prevKeyframe", json!({"clip": 987_654})).unwrap(), json!({"time": start.0, "moved": false}));
    assert!(s.execute("playhead.nextKeyframe", json!({"clip": "V1"})).is_err());
}
