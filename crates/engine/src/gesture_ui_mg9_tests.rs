// SPDX-License-Identifier: GPL-3.0-or-later
//! MG9 (plan `CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`, F1): transition, caption and catalog
//! effect targets; a timeline clip's `playhead.set` jumps to its start. A child of `gesture_ui`
//! so it reaches the private target functions; the helpers mirror `mg8_tests`.

use super::*;

const DEV: &str = "evdev:3:046d:c08b:s:ABC:i0:mouse";
const SIDE: u16 = 0x113;

fn session() -> Session {
    crate::surface_runtime::reset();
    reset();
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("surface.gesture.configure", json!({"enabled": true})).unwrap();
    s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
    s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "tNs": 1_000, "from": "editor"})).unwrap();
    s.execute("surface.gesture.sample", json!({"op": "press", "code": 16, "tNs": 2_000, "from": "editor"})).unwrap();
    s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
    s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "tNs": 3_000, "from": "editor"})).unwrap();
    s.execute("surface.gesture.sample", json!({"op": "release", "code": 16, "tNs": 4_000, "from": "editor"})).unwrap();
    let _ = taken();
    s
}

fn taken() -> Vec<Value> {
    crate::surface_runtime::with(|rt| rt.take_events())
}

fn actions(events: &[Value]) -> Vec<(String, Value)> {
    events
        .iter()
        .filter(|event| event["event"] == "surfaceAction")
        .map(|event| (event["command"].as_str().unwrap_or("").to_string(), event["params"].clone()))
        .collect()
}

fn map(s: &mut Session, context: &str, command: &str, params: Value) {
    let mut body = json!({"op": "set", "id": "direction.right", "command": command, "context": context});
    if !params.is_null() {
        body["params"] = params;
    }
    s.execute("surface.gesture.map", body).unwrap();
}

/// A rightward stroke of the first side button that starts over `target`; the release reply.
fn drag(s: &mut Session, t: u64, widget: &str, target: &Value) -> Value {
    let mut press = json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "widget": widget, "from": "editor"});
    if !target.is_null() {
        press["target"] = target.clone();
    }
    s.execute("surface.gesture.sample", press).unwrap();
    for step in 1..=3u64 {
        s.execute("surface.gesture.sample", json!({"op": "move", "x": 40 * step, "y": 0, "tNs": t + 40_000_000 * step, "widget": widget, "from": "editor"}))
            .unwrap();
    }
    s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 200_000_000, "widget": widget, "from": "editor"}))
        .unwrap()
}

fn assert_missing(reply: &Value, reason: &str, what: &str) {
    assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET, "{what}");
    assert_eq!(reply["injected"]["feedback"]["reason"], reason, "{what}");
    assert_eq!(reply["hudFrame"]["error"], reason, "{what}");
    assert!(actions(&taken()).is_empty(), "{what}");
}

fn clip_on(s: &Session, video: bool, track: usize, item: usize) -> (u64, i64) {
    let q = s.active_sequence().unwrap();
    let tracks = if video { &q.video_tracks } else { &q.audio_tracks };
    let it = &tracks[track].items[item];
    (it.id.0, it.start.0)
}

/// Every transition of the active sequence: (id, start, on a video track).
fn transitions(s: &Session) -> Vec<(u64, i64, bool)> {
    let q = s.active_sequence().unwrap();
    let video = q.video_tracks.iter().flat_map(|t| t.transitions.iter().map(|x| (x.id.0, x.start.0, true)));
    video.chain(q.audio_tracks.iter().flat_map(|t| t.transitions.iter().map(|x| (x.id.0, x.start.0, false)))).collect()
}

fn add_transitions(s: &mut Session) -> Vec<(u64, i64, bool)> {
    let (video, _) = clip_on(s, true, 0, 0);
    let (audio, _) = clip_on(s, false, 0, 0);
    s.execute("sequence.applyVideoTransition", json!({"clip": video, "edge": "out", "frames": 10})).unwrap();
    s.execute("sequence.applyAudioTransition", json!({"clip": audio, "edge": "in", "frames": 6})).unwrap();
    let all = transitions(s);
    assert!(all.iter().any(|x| x.2) && all.iter().any(|x| !x.2), "a video and an audio transition: {all:?}");
    all
}

#[test]
fn transition_target_fills_the_playhead_time_from_the_project() {
    let mut s = session();
    let all = add_transitions(&mut s);
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    for (i, (id, start, _)) in all.iter().enumerate() {
        let reply = drag(&mut s, 10_000_000_000 + i as u64 * 1_000_000_000, "timeline.canvas", &json!({"kind": "transition", "transition": id}));
        assert_eq!(reply["injected"]["feedback"]["status"], "dispatched");
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
    }
    // the action runs as any other: the playhead lands on the transition's first frame
    let (_, start, _) = all[0];
    s.execute("playhead.set", json!({"time": start})).unwrap();
    assert_eq!(s.playhead(), s.sequence_rate().snap(cfa4_time::Tick(start)));
    // a binding with its own position runs unchanged
    map(&mut s, "Timeline", "playhead.set", json!({"frame": 3}));
    drag(&mut s, 19_000_000_000, "timeline.canvas", &json!({"kind": "transition", "transition": all[0].0}));
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"frame": 3}))]);
}

#[test]
fn caption_target_fills_the_playhead_time_from_the_project() {
    let mut s = session();
    let first = s.execute("captions.add", json!({"text": "One", "seconds": 2.0})).unwrap()["caption"].as_u64().unwrap();
    let second = s.execute("captions.add", json!({"text": "Two", "seconds": 7.5})).unwrap()["caption"].as_u64().unwrap();
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    for (i, id) in [first, second].into_iter().enumerate() {
        let start = s.active_sequence().unwrap().find_caption(cfa4_project::ClipId(id)).unwrap().1.start.0;
        drag(&mut s, 20_000_000_000 + i as u64 * 1_000_000_000, "timeline.canvas", &json!({"kind": "caption", "caption": id}));
        assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
    }
    // a locked caption track is still a place to jump to (the lock guards edits, not the playhead)
    let track = s.active_sequence().unwrap().caption_tracks[0].id.0;
    s.execute("captions.setTrack", json!({"track": track, "locked": true})).unwrap();
    assert!(s.active_sequence().unwrap().caption_tracks[0].locked);
    let start = s.active_sequence().unwrap().find_caption(cfa4_project::ClipId(first)).unwrap().1.start.0;
    drag(&mut s, 23_000_000_000, "timeline.canvas", &json!({"kind": "caption", "caption": first}));
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
}

#[test]
fn clip_target_playhead_set_jumps_to_the_clip_start() {
    let mut s = session();
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    // a Title is a graphic clip
    let title = s.execute("graphics.newText", json!({"text": "HELLO", "position": [960, 540], "seconds": 4.0})).unwrap()["clip"].as_u64().unwrap();
    let (_, item) = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(title)).map(|(t, i)| (t, i.clone())).unwrap();
    assert!(crate::graphics::is_graphic(&s, s.active_sequence().unwrap(), cfa4_project::ClipId(title)), "graphics.newText makes a graphic clip");
    drag(&mut s, 30_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": title}));
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": item.start.0}))]);
    // an audio asset on the timeline is an audio-track clip
    let (audio, start) = clip_on(&s, false, 0, 0);
    drag(&mut s, 31_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": audio}));
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
    // a later video clip
    let q = s.active_sequence().unwrap();
    let last = q.video_tracks[0].items.last().map(|it| (it.id.0, it.start.0)).unwrap();
    drag(&mut s, 32_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": last.0}));
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": last.1}))]);
}

#[test]
fn effect_target_fills_effects_apply_and_the_binding_wins() {
    let mut s = session();
    map(&mut s, "Effects", "effects.apply", Value::Null);
    let reply = drag(&mut s, 40_000_000_000, "effects.tree", &json!({"kind": "effect", "effect": "gaussian_blur"}));
    assert_eq!(reply["injected"]["feedback"]["status"], "dispatched");
    // the effect only: the clips come from the selection, as from the menu
    assert_eq!(actions(&taken()), [("effects.apply".to_string(), json!({"effect": "gaussian_blur"}))]);
    // the surfaceAction runs as any other: the effect lands on the selected clips, one undo step
    let (video, _) = clip_on(&s, true, 0, 0);
    s.execute("timeline.select", json!({"clips": [video]})).unwrap();
    let before = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(video)).unwrap().1.effects.len();
    s.execute("effects.apply", json!({"effect": "gaussian_blur"})).unwrap();
    let item = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(video)).unwrap().1.clone();
    assert_eq!(item.effects.len(), before + 1);
    assert!(item.effects.iter().any(|e| e.effect == "gaussian_blur"));
    // a binding with its own effect wins
    map(&mut s, "Effects", "effects.apply", json!({"effect": "tint"}));
    drag(&mut s, 41_000_000_000, "effects.tree", &json!({"kind": "effect", "effect": "gaussian_blur"}));
    assert_eq!(actions(&taken()), [("effects.apply".to_string(), json!({"effect": "tint"}))]);
    // a clip target keeps its MG5 behaviour: the clip is filled, the binding's effect stays
    map(&mut s, "Timeline", "effects.apply", json!({"effect": "tint"}));
    drag(&mut s, 42_000_000_000, "timeline.canvas", &json!({"kind": "timelineClip", "clip": video}));
    assert_eq!(actions(&taken()), [("effects.apply".to_string(), json!({"effect": "tint", "clips": [video]}))]);
}

#[test]
fn catalog_transition_row_applies_through_effects_apply() {
    let mut s = session();
    map(&mut s, "Effects", "effects.apply", Value::Null);
    drag(&mut s, 45_000_000_000, "effects.tree", &json!({"kind": "effect", "effect": "cross_dissolve"}));
    assert_eq!(actions(&taken()), [("effects.apply".to_string(), json!({"effect": "cross_dissolve"}))]);
    // run: the same command the tree's double-click sends today; here at the edit point under the
    // playhead (nothing selected), as `effects.apply` places a transition
    let end = s.active_sequence().unwrap().video_tracks[0].items[0].end();
    s.execute("timeline.select", json!({"clips": []})).unwrap();
    s.set_playhead(end);
    let reply = s.execute("effects.apply", json!({"effect": "cross_dissolve"})).unwrap();
    let id = reply["transition"].as_u64().expect("a transition id");
    let q = s.active_sequence().unwrap();
    let placed = q.video_tracks.iter().flat_map(|t| t.transitions.iter()).find(|x| x.id.0 == id).expect("the transition is on a video track");
    assert_eq!(placed.effect.effect, "cross_dissolve");
    assert!(placed.start <= end && end <= placed.end(), "at the edit point");
}

#[test]
fn every_catalog_effect_id_is_a_usable_target() {
    // plan chapter 12: the tree sends the catalog id; the target check must accept every one
    let bad: Vec<_> = cfa4_project::effect_defs().iter().filter(|def| target_id(def.id, "effect").is_err()).map(|def| def.id).collect();
    assert!(bad.is_empty(), "{bad:?}");
    for def in cfa4_project::effect_defs().iter().take(400) {
        let target = read_target(Some(&json!({"kind": "effect", "effect": def.id}))).unwrap();
        assert_eq!(target["effect"], def.id);
    }
}

#[test]
fn hostile_object_targets_are_refused() {
    let mut s = session();
    let hostile = [
        json!({"kind": "transition"}),
        json!({"kind": "transition", "transition": -1}),
        json!({"kind": "transition", "transition": "1"}),
        json!({"kind": "transition", "transition": 1.5}),
        json!({"kind": "transition", "transition": 1, "at": 0}),
        json!({"kind": "transition", "transition": 1, "extra": true}),
        serde_json::from_str::<Value>(r#"{"kind": "transition", "transition": 18446744073709551616}"#).unwrap(),
        json!({"kind": "caption"}),
        json!({"kind": "caption", "caption": -5}),
        json!({"kind": "caption", "caption": null}),
        json!({"kind": "caption", "caption": 1, "at": 0}),
        json!({"kind": "caption", "caption": 1, "text": "x"}),
        json!({"kind": "effect"}),
        json!({"kind": "effect", "effect": ""}),
        json!({"kind": "effect", "effect": "x".repeat(65)}),
        json!({"kind": "effect", "effect": "gaussian blur"}),
        json!({"kind": "effect", "effect": "gaussian_blur\n"}),
        json!({"kind": "effect", "effect": "\u{7}"}),
        json!({"kind": "effect", "effect": "ünnep"}),
        json!({"kind": "effect", "effect": 3}),
        json!({"kind": "effect", "effect": "tint", "known": true}),
        json!({"kind": "effect", "effect": "tint", "clips": [1]}),
        // MG10 [DÖNTÉS 2, t163u]: `projectItem` is a target kind now (gesture_ui_mg10_tests)
        json!({"kind": "projectObject", "item": 1}),
        json!({"kind": "title", "clip": 1}),
    ];
    for target in hostile {
        assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"})).is_err(), "{target}");
    }
    // the limits themselves are accepted
    for target in [
        json!({"kind": "transition", "transition": u64::MAX}),
        json!({"kind": "caption", "caption": 0}),
        json!({"kind": "effect", "effect": "a.b-c_9".repeat(9)}),
    ] {
        assert!(s.execute("surface.gesture.sample", json!({"op": "press", "code": 8, "target": target, "from": "editor"})).is_ok(), "{target}");
        s.execute("surface.gesture.sample", json!({"op": "release", "code": 8, "from": "editor"})).unwrap();
    }
    // Qt cannot hand in a time or a catalog answer: `at` and `known` come only from the engine
    assert_eq!(read_target(Some(&json!({"kind": "caption", "caption": 1}))).unwrap().get("at"), None);
    assert_eq!(read_target(Some(&json!({"kind": "effect", "effect": "tint"}))).unwrap().get("known"), None);
    assert_eq!(read_target(Some(&json!({"kind": "timelineClip", "clip": 1, "at": 5}))).unwrap().get("at"), None);
}

#[test]
fn a_missing_object_dispatches_nothing() {
    let mut s = session();
    let all = add_transitions(&mut s);
    let caption = s.execute("captions.add", json!({"text": "Gone", "seconds": 3.0})).unwrap()["caption"].as_u64().unwrap();
    let (clip, _) = clip_on(&s, true, 0, 0);
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    map(&mut s, "Effects", "effects.apply", Value::Null);
    // the objects vanish before the stroke starts
    s.execute("sequence.removeTransition", json!({"transitions": [all[0].0]})).unwrap();
    s.execute("captions.delete", json!({"captions": [caption]})).unwrap();
    s.execute("timeline.select", json!({"clips": [clip]})).unwrap();
    s.execute("edit.clear", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).is_none());
    let mut t = 50_000_000_000u64;
    for target in [
        json!({"kind": "transition", "transition": all[0].0}),
        json!({"kind": "caption", "caption": caption}),
        json!({"kind": "timelineClip", "clip": clip}),
        json!({"kind": "transition", "transition": 987_654}),
        // targets that give no time
        json!({"kind": "mediaAsset", "path": "/media/a.mov"}),
        json!({"kind": "effect", "effect": "gaussian_blur"}),
        Value::Null,
    ] {
        let reply = drag(&mut s, t, "timeline.canvas", &target);
        assert_missing(&reply, NOTHING_TO_JUMP, &target.to_string());
        t += 1_000_000_000;
    }
    // no effect under the pointer: an unknown id, nothing (a folder, preset or Lumetri row), a caption
    for target in [json!({"kind": "effect", "effect": "no_such_effect"}), Value::Null, json!({"kind": "caption", "caption": 1})] {
        let reply = drag(&mut s, t, "effects.tree", &target);
        assert_missing(&reply, NO_EFFECT, &target.to_string());
        t += 1_000_000_000;
    }
    // the same through a combination; the HUD error switch hides the text
    s.execute("surface.gesture.combo", json!({"op": "set", "roles": [3, 4], "command": "effects.apply", "context": "Effects"})).unwrap();
    sample(&mut s, json!({"op": "press", "code": 8, "tNs": t, "widget": "effects.tree", "from": "editor", "target": {"kind": "effect", "effect": "nope"}}));
    sample(&mut s, json!({"op": "press", "code": 16, "tNs": t + 10_000_000, "widget": "effects.tree", "from": "editor"}));
    let up = sample(&mut s, json!({"op": "release", "code": 16, "tNs": t + 20_000_000, "widget": "effects.tree", "from": "editor"}));
    sample(&mut s, json!({"op": "release", "code": 8, "tNs": t + 30_000_000, "widget": "effects.tree", "from": "editor"}));
    assert_eq!(up["hudFrame"]["error"], NO_EFFECT);
    assert!(actions(&taken()).is_empty(), "no surfaceAction from a combination either");
    s.execute("surface.gesture.configure", json!({"hud": {"error": false}})).unwrap();
    let reply = drag(&mut s, t + 1_000_000_000, "timeline.canvas", &json!({"kind": "caption", "caption": caption}));
    assert_eq!(reply["injected"]["feedback"]["status"], NO_TARGET);
    assert_eq!(reply["hudFrame"]["error"], "");
}

#[test]
fn object_targets_do_not_change_the_project() {
    let mut s = session();
    let all = add_transitions(&mut s);
    let caption = s.execute("captions.add", json!({"text": "Keep", "seconds": 4.0})).unwrap()["caption"].as_u64().unwrap();
    let (clip, _) = clip_on(&s, false, 0, 0);
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    map(&mut s, "Effects", "effects.apply", Value::Null);
    let history = s.execute("history.list", json!({})).unwrap();
    let project = serde_json::to_value(s.active_sequence().unwrap()).unwrap();
    let mut t = 60_000_000_000u64;
    for (widget, target) in [
        ("timeline.canvas", json!({"kind": "transition", "transition": all[1].0})),
        ("timeline.canvas", json!({"kind": "caption", "caption": caption})),
        ("timeline.canvas", json!({"kind": "timelineClip", "clip": clip})),
        ("effects.tree", json!({"kind": "effect", "effect": "gaussian_blur"})),
        ("effects.tree", json!({"kind": "effect", "effect": "missing"})),
    ] {
        drag(&mut s, t, widget, &target);
        t += 1_000_000_000;
    }
    // the gesture itself only sends surfaceActions; the project and the history are untouched
    assert_eq!(actions(&taken()).len(), 4);
    assert_eq!(s.execute("history.list", json!({})).unwrap(), history);
    assert_eq!(serde_json::to_value(s.active_sequence().unwrap()).unwrap(), project);
    // MG9 [DÖNTÉS 9, t159u]: transition and caption editors stay unbindable; the V-19 lists are unchanged
    for command in [
        "sequence.setTransition",
        "sequence.removeTransition",
        "sequence.applyVideoTransition",
        "sequence.applyAudioTransition",
        "captions.setText",
        "captions.move",
        "captions.trim",
        "captions.delete",
        "captions.goTo",
        "transitions.inspect",
        // MG10 [DÖNTÉS 3, t163u]: `source.open` became a V-19 command (gesture_ui_mg10_tests)
        "project.select",
    ] {
        assert!(!gesture_command_allowed(command), "{command}");
        assert!(
            s.execute("surface.gesture.map", json!({"op": "set", "id": "direction.right", "command": command, "context": "Timeline"})).is_err(),
            "{command}"
        );
    }
    // MG10 [DÖNTÉS 3, t163u] added `source.open` to the targeted list (8 → 9), MG11 [DÖNTÉS 5]
    // `effects.toggleEnabled` (9 → 10); the free list is the same
    assert_eq!((crate::control_surfaces::GESTURE_TARGETED_COMMANDS.len(), crate::control_surfaces::GESTURE_FREE_COMMANDS.len()), (10, 5));
}

#[test]
fn target_params_for_object_targets() {
    let transition = json!({"kind": "transition", "transition": 3, "at": 4000});
    let gone = json!({"kind": "caption", "caption": 3, "at": null});
    let effect = json!({"kind": "effect", "effect": "tint", "known": true});
    assert_eq!(target_params("playhead.set", Value::Null, &transition), Ok(json!({"time": 4000})));
    assert_eq!(target_params("playhead.set", json!({"seconds": 1.0}), &transition), Ok(json!({"seconds": 1.0})));
    assert_eq!(target_params("playhead.set", Value::Null, &gone), Err(NOTHING_TO_JUMP));
    assert_eq!(target_params("playhead.set", Value::Null, &effect), Err(NOTHING_TO_JUMP));
    assert_eq!(target_params("effects.apply", Value::Null, &effect), Ok(json!({"effect": "tint"})));
    assert_eq!(
        target_params("effects.apply", json!({"effect": "x"}), &json!({"kind": "effect", "effect": "nope", "known": false})),
        Ok(json!({"effect": "x"}))
    );
    assert_eq!(target_params("effects.apply", Value::Null, &json!({"kind": "effect", "effect": "nope", "known": false})), Err(NO_EFFECT));
    assert_eq!(target_params("effects.apply", Value::Null, &transition), Err(NO_EFFECT));
    // other commands ignore the new kinds
    assert_eq!(target_params("effects.remove", json!({"index": 0}), &effect), Ok(json!({"index": 0})));
    assert_eq!(target_params("playback.toggle", Value::Null, &transition), Ok(Value::Null));
    assert_eq!(target_params("playhead.nextKeyframe", Value::Null, &gone), Ok(Value::Null));
}

fn sample(s: &mut Session, body: Value) -> Value {
    s.execute("surface.gesture.sample", body).unwrap()
}

fn ev(s: &Session, code: u16, down: bool, at: u64) -> Value {
    evdev_button(s, DEV, code, down, at, Some(2_000_000)).unwrap()
}

fn moves(s: &mut Session, t: u64) {
    for step in 1..=8u64 {
        sample(s, json!({"op": "move", "x": 15 * step, "y": 0, "tNs": t + 20_000_000 * step, "from": "window", "widget": "timeline.canvas"}));
    }
}

/// MG7 path with MG9 targets: the evdev press takes the caption / transition its Qt copy names.
#[test]
fn an_evdev_press_takes_the_object_target_of_its_qt_copy() {
    let mut s = session();
    assert!(evdev_set_device(DEV, true));
    evdev_present(&[(DEV.to_string(), false)]);
    s.execute("surface.gesture.learn", json!({"mode": "button", "phase": "begin"})).unwrap();
    sample(&mut s, json!({"op": "press", "code": 8, "tNs": 1_000_000_000u64}));
    ev(&s, SIDE, true, 1_003_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "tNs": 1_100_000_000u64}));
    ev(&s, SIDE, false, 1_100_000_000);
    s.execute("surface.gesture.learn", json!({"mode": "off", "phase": "end"})).unwrap();
    s.execute("surface.gesture.configure", json!({"armed": true})).unwrap();
    map(&mut s, "Timeline", "playhead.set", Value::Null);
    let _ = taken();
    sample(&mut s, json!({"op": "activate", "from": "window"}));
    let caption = s.execute("captions.add", json!({"text": "Evdev", "seconds": 5.0})).unwrap()["caption"].as_u64().unwrap();
    let start = s.active_sequence().unwrap().find_caption(cfa4_project::ClipId(caption)).unwrap().1.start.0;
    let all = add_transitions(&mut s);
    let _ = taken();
    // evdev first: the absorbed copy hands over the caption
    let t = 70_000_000_000u64;
    sample(&mut s, json!({"op": "move", "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas"}));
    ev(&s, SIDE, true, t + 1_000_000);
    let target = json!({"kind": "caption", "caption": caption});
    let copy = sample(
        &mut s,
        json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t + 4_000_000, "from": "window", "widget": "timeline.canvas", "target": target}),
    );
    assert_eq!(copy["duplicate"], "absorbed");
    moves(&mut s, t + 4_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
    ev(&s, SIDE, false, t + 200_000_000);
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": start}))]);
    // Qt first: the held copy's transition goes with the evdev press
    let t = t + 1_000_000_000;
    let target = json!({"kind": "transition", "transition": all[0].0});
    let held = sample(&mut s, json!({"op": "press", "code": 8, "x": 0, "y": 0, "tNs": t, "from": "window", "widget": "timeline.canvas", "target": target}));
    assert_eq!(held["held"], true);
    ev(&s, SIDE, true, t + 5_000_000);
    moves(&mut s, t + 5_000_000);
    sample(&mut s, json!({"op": "release", "code": 8, "x": 120, "y": 0, "tNs": t + 199_000_000, "from": "window", "widget": "timeline.canvas"}));
    ev(&s, SIDE, false, t + 200_000_000);
    assert_eq!(actions(&taken()), [("playhead.set".to_string(), json!({"time": all[0].1}))]);
}
