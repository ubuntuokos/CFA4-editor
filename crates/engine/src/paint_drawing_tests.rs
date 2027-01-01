use serde_json::{Value, json};

use crate::Session;

/// The demo project with the playhead at the start of its second clip, and that clip's id.
fn demo() -> (Session, u64, i64, i64) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let frame = q.settings.frame_rate.frame_duration().0;
    let it = &q.video_tracks[0].items[1];
    let (clip, start) = (it.id.0, it.start.0);
    s.execute("playhead.set", json!({"time": start})).unwrap();
    (s, clip, start, frame)
}

/// One stroke in drawing mode at the playhead.
fn draw(s: &mut Session, clip: u64, hold: u64, x: f64) -> Value {
    s.execute(
        "paint.addStroke",
        json!({"clip": clip, "points": [[x, 100.0]], "source": [x + 300.0, 400.0], "size": 80, "hardness": 1, "range": "drawing", "hold": hold}),
    )
    .unwrap()
}

fn drawings(s: &mut Session, clip: u64) -> Vec<Value> {
    s.execute("paint.drawings", json!({"clip": clip})).unwrap()["drawings"].as_array().unwrap().clone()
}

/// The frame each drawing starts on, counted from the clip's start, and how long it shows.
fn layout(s: &mut Session, clip: u64) -> Vec<(i64, i64, i64)> {
    drawings(s, clip).iter().map(|d| (d["frame"].as_i64().unwrap(), d["frames"].as_i64().unwrap(), d["strokes"].as_i64().unwrap())).collect()
}

fn at(s: &mut Session, start: i64, frame: i64, f: i64) {
    s.execute("playhead.set", json!({"time": start + f * frame})).unwrap();
}

fn frame_of(s: &Session, start: i64, frame: i64) -> i64 {
    (s.playhead().0 - start) / frame
}

#[test]
fn drawings_are_made_held_copied_stepped_and_deleted() {
    let (mut s, clip, start, frame) = demo();
    draw(&mut s, clip, 2, 100.0);
    // a second stroke on the held frame joins the same drawing
    at(&mut s, start, frame, 1);
    draw(&mut s, clip, 2, 200.0);
    assert_eq!(layout(&mut s, clip), [(0, 2, 2)]);
    s.execute("paint.newDrawing", json!({"clip": clip})).unwrap();
    assert_eq!(frame_of(&s, start, frame), 2);
    draw(&mut s, clip, 3, 300.0);
    assert_eq!(layout(&mut s, clip), [(0, 2, 2), (2, 3, 1)]);
    // holding longer stops at the next drawing
    at(&mut s, start, frame, 0);
    s.execute("paint.holdDrawing", json!({"clip": clip, "frames": 9})).unwrap();
    assert_eq!(layout(&mut s, clip), [(0, 2, 2), (2, 3, 1)]);
    s.execute("paint.holdDrawing", json!({"clip": clip, "frames": 1})).unwrap();
    assert_eq!(layout(&mut s, clip), [(0, 1, 2), (2, 3, 1)]);
    // no free frame right after the drawing at 2..5? there is: the copy goes there
    at(&mut s, start, frame, 2);
    s.execute("paint.copyDrawing", json!({"clip": clip})).unwrap();
    assert_eq!(frame_of(&s, start, frame), 5);
    assert_eq!(layout(&mut s, clip), [(0, 1, 2), (2, 3, 1), (5, 3, 1)]);
    // between two drawings that touch there is no room
    at(&mut s, start, frame, 2);
    assert!(s.execute("paint.copyDrawing", json!({"clip": clip})).is_err());
    assert_eq!(s.execute("paint.previousDrawing", json!({"clip": clip})).unwrap()["moved"], true);
    assert_eq!(frame_of(&s, start, frame), 0);
    assert_eq!(s.execute("paint.previousDrawing", json!({"clip": clip})).unwrap()["moved"], false);
    s.execute("paint.nextDrawing", json!({"clip": clip})).unwrap();
    s.execute("paint.nextDrawing", json!({"clip": clip})).unwrap();
    assert_eq!(frame_of(&s, start, frame), 5);
    assert_eq!(s.execute("paint.deleteDrawing", json!({"clip": clip})).unwrap()["removed"], 1);
    assert_eq!(layout(&mut s, clip), [(0, 1, 2), (2, 3, 1)]);
    assert!(s.execute("paint.deleteDrawing", json!({"clip": clip})).is_err(), "no drawing on this frame");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(layout(&mut s, clip).len(), 3);
}

#[test]
fn bad_hold_and_onion_values_are_refused() {
    let (mut s, clip, ..) = demo();
    for bad in [json!(0), json!(-1), json!(10_001), json!("2")] {
        assert!(s.execute("paint.addStroke", json!({"clip": clip, "points": [[1, 1]], "source": [0, 0], "range": "drawing", "hold": bad})).is_err());
        assert!(s.execute("paint.holdDrawing", json!({"clip": clip, "frames": bad})).is_err());
    }
    for bad in [json!({"before": 6}), json!({"strength": 2}), json!({"enabled": 1}), json!({"beforeColor": [1, 1]})] {
        assert!(s.execute("paint.onionSkin", bad.clone()).is_err(), "{bad}");
    }
    assert!(!s.state.onion_skin.enabled);
    assert_eq!(s.execute("paint.onionSkin", json!({})).unwrap()["enabled"], true);
    assert_eq!(s.execute("paint.onionSkin", json!({"before": 5})).unwrap()["enabled"], true);
}

#[test]
fn twenty_four_drawings_survive_reopen_and_the_onion_skin_never_reaches_the_picture() {
    let (mut s, clip, start, frame) = demo();
    for i in 0..24 {
        at(&mut s, start, frame, i);
        draw(&mut s, clip, 1, 100.0 + 60.0 * i as f64);
    }
    assert_eq!(layout(&mut s, clip).len(), 24);
    let render = |s: &Session, f: i64| s.render_program_at(0.25, cfa4_time::Tick(start + f * frame)).unwrap().px;
    let before: Vec<_> = (0..24).map(|f| render(&s, f)).collect();
    s.execute("paint.onionSkin", json!({"enabled": true})).unwrap();
    for (f, b) in before.iter().enumerate() {
        assert!(render(&s, f as i64) == *b, "the export path is unchanged on frame {f}");
    }
    // the monitor's view shows it
    let view = |s: &Session, onion| {
        let t = cfa4_time::Tick(start + 12 * frame);
        s.try_render_program_assist(0.25, t, &Default::default(), false, onion, None).unwrap().px
    };
    assert_ne!(view(&s, None), view(&s, s.state.onion_skin.view()));

    s.project = std::sync::Arc::new(cfa4_project::Project::from_json(&s.project.to_json()).unwrap());
    assert_eq!(layout(&mut s, clip).len(), 24);
    for (f, b) in before.iter().enumerate() {
        assert!(render(&s, f as i64) == *b, "frame {f} after reopening");
    }
}
