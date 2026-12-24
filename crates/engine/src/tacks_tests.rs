//! `tack.*` (CFA4-FINAL-PLAN F4, W-1): a note on a range is not project content, follows its clip,
//! goes stale when the range plays differently, and goes away with the project.

use serde_json::{Value, json};

use crate::Session;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).expect("demo");
    s
}

fn tacks(s: &mut Session) -> Vec<Value> {
    s.execute("tack.list", json!({})).expect("list")["tacks"].as_array().cloned().expect("array")
}

/// Start and end of the first clip of the first video track that has one.
fn first_clip(s: &Session) -> (u64, i64, i64) {
    let c = s.active_sequence().and_then(|q| q.video_tracks.iter().find_map(|t| t.items.first())).expect("a clip");
    (c.id.0, c.start.0, c.end().0)
}

#[test]
fn a_note_is_listed_and_is_not_project_content() {
    let mut s = demo();
    let project = s.project.clone();
    let revision = s.revision;
    let (_, start, end) = first_clip(&s);
    let id = s.execute("tack.add", json!({"text": " too dark ", "kind": "question", "start": start, "end": end})).expect("add")["id"].clone();
    let l = tacks(&mut s);
    assert_eq!(l.len(), 1);
    assert_eq!((&l[0]["id"], &l[0]["kind"], &l[0]["text"], &l[0]["stale"]), (&id, &json!("question"), &json!("too dark"), &json!(false)));
    assert_eq!(s.revision, revision, "a note takes no undo step");
    assert_eq!(s.project, project, "a note is not in the project");
    s.execute("tack.remove", json!({"id": id})).expect("remove");
    assert!(tacks(&mut s).is_empty());
    assert!(s.execute("tack.remove", json!({"id": id})).is_err());
}

#[test]
fn the_default_range_is_the_marks_then_the_playhead_frame() {
    let mut s = demo();
    s.execute("playhead.set", json!({"frame": 10})).expect("playhead");
    s.execute("tack.add", json!({"text": "here"})).expect("add");
    let l = tacks(&mut s);
    assert_eq!((&l[0]["startFrame"], &l[0]["endFrame"]), (&json!(10), &json!(11)));
    s.execute("markers.markIn", json!({"frame": 2})).expect("in");
    s.execute("markers.markOut", json!({"frame": 5})).expect("out");
    s.execute("tack.add", json!({"text": "marked"})).expect("add");
    let l = tacks(&mut s);
    assert_eq!((&l[0]["startFrame"], &l[0]["endFrame"]), (&json!(2), &json!(6)));
}

#[test]
fn bad_input_is_refused() {
    let mut s = demo();
    for p in [
        json!({}),
        json!({"text": "   "}),
        json!({"text": "x", "kind": "todo"}),
        json!({"text": "x", "start": 100, "end": 100}),
        json!({"text": "x", "start": -1}),
        json!({"text": "x", "start": "later"}),
        json!({"text": "x".repeat(1001)}),
        json!({"text": "x", "sequence": 999_999}),
    ] {
        assert!(s.execute("tack.add", p.clone()).is_err(), "{p}");
    }
    assert!(tacks(&mut s).is_empty());
    let plan = json!({"baseRevision": s.revision, "plan": [{"id": "tack.add", "params": {"text": "x"}}]});
    assert!(s.execute("plan.prepare", plan).is_err(), "a plan cannot hold a note");
}

#[test]
fn a_note_follows_its_clip_and_goes_stale_when_the_range_plays_differently() {
    let mut s = demo();
    let (clip, start, end) = first_clip(&s);
    s.execute("tack.add", json!({"text": "look", "start": start, "end": end})).expect("add");
    // move the whole timeline's content later: the clip keeps playing the same, elsewhere
    let by = end - start;
    let q = s.state.active_sequence.expect("sequence");
    let mut project = (*s.project).clone();
    let seq = project.sequence_mut(q).expect("sequence");
    for t in seq.video_tracks.iter_mut().chain(seq.audio_tracks.iter_mut()) {
        let t = &mut **t;
        for i in &mut t.items {
            i.start.0 += by;
        }
        for x in &mut t.transitions {
            x.start.0 += by;
        }
    }
    for t in &mut seq.caption_tracks {
        for c in &mut t.captions {
            c.start.0 += by;
        }
    }
    s.project = std::sync::Arc::new(project);
    let l = tacks(&mut s);
    assert_eq!((l[0]["start"].as_i64(), l[0]["stale"].as_bool()), (Some(start + by), Some(false)), "{l:?}");
    // change what the clip plays
    s.execute("clip.enable", json!({"clips": [clip]})).expect("disable the clip");
    assert_eq!(tacks(&mut s)[0]["stale"], json!(true));
}

#[test]
fn a_razor_cut_inside_the_range_does_not_make_a_note_stale() {
    let mut s = demo();
    let (_, start, end) = first_clip(&s);
    s.execute("tack.add", json!({"text": "look", "start": start, "end": end})).expect("add");
    s.execute("timeline.razor", json!({"time": start + (end - start) / 2})).expect("cut");
    assert_eq!(tacks(&mut s)[0]["stale"], json!(false));
}

#[test]
fn notes_go_away_with_the_project() {
    for (command, params) in [("file.newProject", json!({})), ("file.openDemoProject", json!({})), ("file.closeProject", json!({"force": true}))] {
        let mut s = demo();
        s.execute("tack.add", json!({"text": "old"})).expect("add");
        s.execute(command, params).expect(command);
        if s.state.active_sequence.is_some() {
            assert!(tacks(&mut s).is_empty(), "{command}");
        }
        s.execute("file.openDemoProject", json!({})).expect("demo");
        assert!(tacks(&mut s).is_empty(), "{command}");
    }
}

/// A 1920×1080 graphic on top of the demo with one 400×200 rectangle in the middle.
fn with_rectangle() -> (Session, u64, u64) {
    let mut s = demo();
    s.execute("playhead.set", json!({"frame": 0})).expect("playhead");
    let r = s.execute("graphics.newRectangle", json!({"size": [400, 200], "position": [960, 540]})).expect("shape");
    let clip = r["clip"].as_u64().expect("clip");
    let uid = r["uid"].as_u64().expect("uid");
    (s, clip, uid)
}

fn spot(s: &mut Session, p: Value) -> Value {
    let mut params = json!({"text": "here"});
    for (k, v) in p.as_object().into_iter().flatten() {
        params[k.as_str()] = v.clone();
    }
    s.execute("tack.add", params).expect("add")["spot"].clone()
}

#[test]
fn a_spot_names_the_layer_under_it_also_when_rotated_and_scaled() {
    let (mut s, clip, uid) = with_rectangle();
    let q = s.active_sequence().expect("sequence");
    let (w, h) = (f64::from(q.settings.width), f64::from(q.settings.height));
    assert_eq!((w, h), (1920.0, 1080.0), "the demo's frame");
    let hit = spot(&mut s, json!({"point": [960, 540]}));
    assert_eq!((&hit["clip"], &hit["uid"], &hit["point"]), (&json!(clip), &json!(uid), &json!([960.0, 540.0])));
    // beside the rectangle there is only what is below it
    assert_ne!(spot(&mut s, json!({"point": [960, 720]}))["clip"], json!(clip));
    // turned upright and half again as large, the box is 300 wide and 600 tall
    s.execute("graphics.set", json!({"clip": clip, "uid": uid, "props": {"rotation": 90, "scale": 150, "scale_width": 150}})).expect("turn");
    assert_eq!(spot(&mut s, json!({"point": [960, 800]}))["uid"], json!(uid));
    assert_ne!(spot(&mut s, json!({"point": [1200, 540]}))["clip"], json!(clip));
    // a rectangle is looked up under its middle
    let hit = spot(&mut s, json!({"rect": [900, 700, 120, 100]}));
    assert_eq!((&hit["uid"], &hit["rect"]), (&json!(uid), &json!([900.0, 700.0, 120.0, 100.0])));
    let listed = tacks(&mut s);
    assert_eq!(listed.last().map(|t| &t["spot"]["uid"]), Some(&json!(uid)));
}

#[test]
fn the_front_layer_wins_and_a_hidden_one_is_passed_over() {
    let (mut s, clip, below) = with_rectangle();
    let top = s.execute("graphics.newEllipse", json!({"clip": clip, "size": [100, 100], "position": [960, 540]})).expect("ellipse");
    assert_eq!(spot(&mut s, json!({"point": [960, 540]}))["uid"], top["uid"]);
    s.execute("graphics.set", json!({"clip": clip, "uid": top["uid"], "props": {"opacity": 0}})).expect("hide");
    assert_eq!(spot(&mut s, json!({"point": [960, 540]}))["uid"], json!(below));
}

#[test]
fn a_spot_is_for_the_frame_on_screen_and_stays_out_of_the_project() {
    let (mut s, ..) = with_rectangle();
    s.execute("markers.markIn", json!({"frame": 2})).expect("in");
    s.execute("markers.markOut", json!({"frame": 5})).expect("out");
    s.execute("playhead.set", json!({"frame": 1})).expect("playhead");
    let project = s.project.clone();
    spot(&mut s, json!({"point": [960, 540]}));
    let l = tacks(&mut s);
    assert_eq!((&l[0]["startFrame"], &l[0]["endFrame"]), (&json!(1), &json!(2)), "not the marks");
    assert_eq!(s.project, project, "neither the note nor its spot is in the project");
}

#[test]
fn hostile_spots_are_refused() {
    let mut s = demo();
    for p in [
        json!({"point": [1]}),
        json!({"point": ["a", 2]}),
        json!({"point": [-1, 5]}),
        json!({"point": [1e300, 5]}),
        json!({"point": [5, 5], "rect": [0, 0, 1, 1]}),
        json!({"rect": [0, 0, 0, 10]}),
        json!({"rect": [1900, 0, 100, 10]}),
        json!({"rect": [0, 0, 1e308, 1e308]}),
        json!({"rect": {}}),
    ] {
        let mut params = p.clone();
        params["text"] = json!("x");
        assert!(s.execute("tack.add", params).is_err(), "{p}");
    }
    assert!(tacks(&mut s).is_empty());
}
