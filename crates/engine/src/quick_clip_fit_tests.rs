//! Tests of [`crate::quick_clip_fit`] (Quick Clip F4 Fit-to-Clip, CFA4-CFA3-CREATIVE-001 0.4 §5):
//! every mode is checked for length accuracy in `Tick`, every change is one undo step, the script
//! is never rewritten without an explicit `text`, and hostile input changes nothing.

use cfa4_project::ClipId;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip_fit::{MAX_FIT_PACE, MIN_FIT_PACE, MODES};

const SCRIPT: &str = "Welcome to the quick clip. Um, this narration has a few sentences. (It also has an aside.) [pause 1s] And it ends here.";

fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("cfa4-qcfit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.to_string_lossy().into_owned()
}

/// A 9:16 quick clip with one colour matte of `seconds` on V1 and a narration of `script` at 0
/// (selected). Returns the session, the matte clip and the narration clip.
fn setup(name: &str, seconds: f64, script: &str) -> (Session, ClipId, ClipId, String) {
    let dir = tmp(name);
    let mut s = Session::default();
    s.execute("quickClip.open", json!({})).unwrap();
    let r = s.execute("file.newColorMatte", json!({"color": "#336699", "seconds": seconds})).unwrap();
    s.execute("timeline.place", json!({"item": r["item"], "track": "V1", "seconds": 0.0})).unwrap();
    let video = s.active_sequence().unwrap().video_tracks[0].items[0].id;
    let r = s.execute("tts.create", json!({"text": script, "time": 0, "dir": dir})).unwrap();
    let nar = ClipId(r["clip"].as_u64().unwrap());
    (s, video, nar, dir)
}

fn clip_len(s: &Session, c: ClipId) -> Tick {
    s.active_sequence().unwrap().find_item(c).unwrap().1.duration
}

fn narration_of(s: &Session, c: ClipId) -> cfa4_project::Narration {
    let item = s.active_sequence().unwrap().find_item(c).unwrap().1.item;
    s.project.narrations.get(&item).unwrap().clone()
}

fn seq_json(s: &Session) -> Value {
    serde_json::to_value(s.active_sequence().unwrap()).unwrap()
}

#[test]
fn the_command_is_registered_and_the_audio_step_is_live() {
    let spec = crate::commands::find("quickClip.fitToClip").expect("registered");
    assert!(spec.journal);
    assert!(!crate::commands::is_human_only("quickClip.fitToClip"));
    assert_eq!(MODES, ["pace", "text", "video", "original"]);
    assert_eq!((MIN_FIT_PACE, MAX_FIT_PACE), (0.85, 1.15));
    assert!(crate::quick_clip::STEPS.contains(&("audio", true)));
    let mut s = Session::default();
    s.execute("quickClip.open", json!({})).unwrap();
    assert!((spec.enabled)(&s).is_err(), "no narration: disabled");
}

#[test]
fn pace_mode_makes_the_clip_exactly_the_target_length_in_one_undo_step() {
    let (mut s, video, nar, dir) = setup("pace", 30.0, "Hello there. This is a short narration for the quick clip.");
    let natural = clip_len(&s, nar);
    let video0 = clip_len(&s, video);
    // a target 8 % longer than the speech: a slower pace fills it
    let target = Tick(natural.0 + natural.0 * 8 / 100);
    let undo0 = s.history.undo.len();
    let r = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "duration": target.0})).unwrap();
    assert_eq!(r["applied"], true);
    assert_eq!(clip_len(&s, nar), target, "exactly the target, in ticks");
    let n = narration_of(&s, nar);
    assert!(n.speech_duration <= target, "the speech ends inside the clip");
    assert!((MIN_FIT_PACE..=MAX_FIT_PACE).contains(&n.pace), "pace {}", n.pace);
    assert!(n.pace < 1.0, "slower to fill a longer clip: {}", n.pace);
    assert_eq!(n.text, "Hello there. This is a short narration for the quick clip.", "the script is untouched");
    assert_eq!(s.history.undo.len(), undo0 + 1);
    assert_eq!(s.history.undo.last().unwrap().0, "Fit to Clip");
    assert_eq!(clip_len(&s, video), video0, "the video is not changed");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(clip_len(&s, nar), natural);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pace_mode_fits_a_shorter_clip_faster_and_uses_the_clip_under_the_narration() {
    let (mut s, video, nar, dir) = setup("faster", 30.0, "Hello there. This is a short narration for the quick clip.");
    let natural = clip_len(&s, nar);
    // shorten the matte to 93 % of the speech, then fit to it (the default target)
    let target = Tick(natural.0 * 93 / 100);
    s.edit_sequence("trim", |q, _, _| {
        q.find_item_mut(video).unwrap().1.duration = target;
        Ok(())
    })
    .unwrap();
    let r = s.execute("quickClip.fitToClip", json!({"clip": nar.0})).unwrap();
    assert_eq!(r["target"], target.0);
    assert_eq!(clip_len(&s, nar), target);
    let n = narration_of(&s, nar);
    assert!(n.speech_duration <= target);
    assert!(n.pace > 1.0 && n.pace <= MAX_FIT_PACE, "pace {}", n.pace);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pace_mode_refuses_when_even_the_fastest_pace_is_too_long_and_changes_nothing() {
    let (mut s, _video, nar, dir) = setup("toolong", 30.0, SCRIPT);
    let natural = clip_len(&s, nar);
    let before = seq_json(&s);
    let undo0 = s.history.undo.len();
    let e = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "duration": natural.0 / 2})).unwrap_err().to_string();
    assert!(e.contains("too long"), "{e}");
    assert_eq!(seq_json(&s), before);
    assert_eq!(s.history.undo.len(), undo0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_mode_only_suggests_and_applies_only_the_confirmed_text() {
    let (mut s, _video, nar, dir) = setup("text", 30.0, SCRIPT);
    let natural = clip_len(&s, nar);
    let target = Tick(natural.0 * 55 / 100);
    let before = seq_json(&s);
    let undo0 = s.history.undo.len();
    let r = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "text", "duration": target.0})).unwrap();
    assert_eq!(r["applied"], false);
    assert_eq!(r["changed"], true);
    let suggestion = r["suggestion"].as_str().unwrap().to_string();
    assert!(suggestion.len() < SCRIPT.len());
    assert!(!suggestion.contains("[pause") && !suggestion.contains("Um,"), "{suggestion}");
    assert!(suggestion.starts_with("Welcome to the quick clip."), "{suggestion}");
    // a suggestion changes nothing, and the same input gives the same suggestion
    assert_eq!(seq_json(&s), before);
    assert_eq!(s.history.undo.len(), undo0);
    assert_eq!(narration_of(&s, nar).text, SCRIPT, "no silent rewrite");
    let again = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "text", "duration": target.0})).unwrap();
    assert_eq!(again, r);
    if r["fits"] == true {
        assert!(r["speechDuration"].as_i64().unwrap() <= target.0);
        let a = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "text", "duration": target.0, "text": suggestion})).unwrap();
        assert_eq!(a["applied"], true);
        assert_eq!(clip_len(&s, nar), target);
        let n = narration_of(&s, nar);
        assert_eq!(n.text, suggestion, "exactly the confirmed text");
        assert!(n.speech_duration <= target);
        assert_eq!(s.history.undo.len(), undo0 + 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_mode_keeps_a_script_that_already_fits() {
    let (mut s, _video, nar, dir) = setup("fits", 30.0, "Short and sweet.");
    let r = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "text"})).unwrap();
    assert_eq!((r["fits"].clone(), r["changed"].clone()), (json!(true), json!(false)));
    assert_eq!(r["suggestion"], "Short and sweet.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn video_mode_makes_the_video_exactly_as_long_as_the_speech() {
    let (mut s, video, nar, dir) = setup("video", 7.0, "Hello there. This is a short narration for the quick clip.");
    let speech = narration_of(&s, nar).speech_duration;
    let video0 = clip_len(&s, video);
    assert_ne!(video0, speech);
    let undo0 = s.history.undo.len();
    let r = s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "video"})).unwrap();
    assert_eq!(r["target"], video.0);
    assert_eq!(clip_len(&s, video), speech, "exactly the speech, in ticks");
    assert_eq!(clip_len(&s, nar), speech);
    let sp = s.active_sequence().unwrap().find_item(video).unwrap().1.speed;
    assert!((sp - video0.0 as f64 / speech.0 as f64).abs() < 1e-9, "speed {sp}");
    assert_eq!(s.history.undo.len(), undo0 + 1);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(clip_len(&s, video), video0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn original_mode_restores_the_natural_pace_and_length() {
    let (mut s, _video, nar, dir) = setup("original", 30.0, "Hello there. This is a short narration for the quick clip.");
    let natural = clip_len(&s, nar);
    s.execute("quickClip.fitToClip", json!({"clip": nar.0, "duration": natural.0 * 110 / 100})).unwrap();
    assert_ne!(clip_len(&s, nar), natural);
    s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "original"})).unwrap();
    let n = narration_of(&s, nar);
    assert_eq!(n.pace, 1.0);
    assert_eq!(clip_len(&s, nar), natural, "the natural length, exactly");
    assert_eq!(n.speech_duration, natural);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_state_lists_narrations_with_their_target() {
    let (mut s, video, nar, dir) = setup("state", 30.0, "Hello.");
    let st = s.execute("quickClip.state", json!({})).unwrap();
    let n = &st["narrations"][0];
    assert_eq!(n["clip"], nar.0);
    assert_eq!(n["target"], video.0);
    assert_eq!(n["targetDuration"], clip_len(&s, video).0);
    assert_eq!(n["text"], "Hello.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_input_is_refused_and_changes_nothing() {
    let (mut s, video, nar, dir) = setup("hostile", 30.0, "Hello there.");
    let before = seq_json(&s);
    let undo0 = s.history.undo.len();
    for p in [
        json!({"clip": nar.0, "mode": "shout"}),
        json!({"clip": nar.0, "mode": 3}),
        json!({"clip": nar.0, "duration": -5}),
        json!({"clip": nar.0, "duration": 0}),
        json!({"clip": nar.0, "duration": "long"}),
        json!({"clip": nar.0, "text": 7, "mode": "text"}),
        json!({"clip": nar.0, "minPace": 1.2, "maxPace": 0.9}),
        json!({"clip": nar.0, "maxPace": 99.0}),
        json!({"clip": nar.0, "minPace": "fast"}),
        json!({"clip": video.0}),
        json!({"clip": "x"}),
        json!({"clip": nar.0, "target": 999_999}),
        json!({"clip": nar.0, "mode": "video", "target": nar.0}),
        json!({"clip": nar.0, "mode": "text", "text": ""}),
        json!({"clip": nar.0, "duration": i64::MAX}),
    ] {
        let r = s.execute("quickClip.fitToClip", p.clone());
        // a huge target fits trivially at the slowest pace only if the clip may grow; it may not
        // overflow the timeline, so it fails the sequence check
        assert!(r.is_err(), "{p} should fail: {r:?}");
        assert_eq!(seq_json(&s), before, "{p} changed the sequence");
        assert_eq!(s.history.undo.len(), undo0, "{p} left an undo step");
    }
    // the session still works
    s.execute("quickClip.fitToClip", json!({"clip": nar.0, "mode": "original"})).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
