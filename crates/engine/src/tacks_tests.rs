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
