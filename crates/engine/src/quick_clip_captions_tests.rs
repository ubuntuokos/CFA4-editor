//! Tests of [`crate::quick_clip_captions`] (Quick Clip F2 captions step, CFA4-CFA3-CREATIVE-001
//! 0.4 §3): one button transcribes and captions in one undo step, the styles keep the captions
//! inside every platform's safe zone, only the quick mode's own track is ever replaced, and a
//! missing speech model or hostile input changes nothing.

use std::sync::Arc;

use cfa4_project::{CaptionAnchor, Transcript, Word};
use cfa4_speech::FixedTranscriber;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip_captions::{CAPTIONS_KEY, STYLE_KEY, STYLES, TRACK_NAME, style_for};

/// The demo project as the quick clip (at `aspect`), with a fake transcriber whose transcript fits
/// the first A1 clip's media: "Hello um world." (Speaker 1), a pause, "Second speaker here."
fn setup(aspect: Option<&str>, words: bool) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let a = &q.audio_tracks[0].items[0];
    let sin = a.source_in;
    let sec = |x: f64| sin + Tick::from_seconds_f64(x);
    let mut t = Transcript { language: "en".into(), ..Default::default() };
    if words {
        for (text, a, b, sp) in
            [("Hello", 0.2, 0.5, 0), ("um", 0.6, 0.9, 0), ("world.", 1.0, 1.4, 0), ("Second", 2.6, 3.0, 1), ("speaker", 3.0, 3.5, 1), ("here.", 3.5, 4.0, 1)]
        {
            let mut w = Word::new(text, sec(a), sec(b));
            w.speaker = Some(sp);
            t.words.push(w);
        }
    }
    t.normalize();
    s.transcriber = Some(Arc::new(FixedTranscriber { transcript: t, id: "fixed".into() }));
    let p = aspect.map_or_else(|| json!({}), |a| json!({"aspect": a}));
    s.execute("quickClip.open", p).unwrap();
    s
}

/// The project as JSON without the caption-track `revision` counters: undo raises a revision on
/// purpose (caption_revision.rs), so it is not part of "undo restores the state".
fn project_json(s: &Session) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                if m.contains_key("captions") {
                    m.remove("revision");
                }
                m.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(&s.project).unwrap();
    strip(&mut v);
    v
}

fn state(s: &mut Session) -> Value {
    s.execute("quickClip.state", json!({})).unwrap()
}

#[test]
fn the_commands_are_registered_and_the_captions_step_is_live() {
    for id in ["quickClip.captions", "quickClip.captionStyle"] {
        let spec = crate::commands::find(id).expect("registered");
        assert!(spec.journal, "{id} is an edit");
        assert!(!crate::commands::is_human_only(id));
    }
    assert_eq!(STYLES[0], "bold", "bold is the default");
    assert!(crate::quick_clip::STEPS.contains(&("captions", true)));
    let s = Session::default();
    assert!((crate::commands::find("quickClip.captions").unwrap().enabled)(&s).is_err(), "no quick clip: disabled");
    let s = setup(None, true);
    assert!((crate::commands::find("quickClip.captions").unwrap().enabled)(&s).is_ok());
    assert!((crate::commands::find("quickClip.captionStyle").unwrap().enabled)(&s).is_err(), "no captions yet: disabled");
}

#[test]
fn one_button_transcribes_and_captions_in_one_undo_step() {
    let mut s = setup(None, true);
    let before = project_json(&s);
    let r = s.execute("quickClip.captions", json!({})).unwrap();
    assert_eq!(r["style"], "bold", "{r}");
    assert!(r["transcribed"].as_u64().unwrap() >= 1, "{r}");
    assert!(r["captions"].as_u64().unwrap() >= 2, "{r}");
    let q = s.active_sequence().unwrap();
    q.check().unwrap();
    let t = q.caption_tracks.iter().find(|t| t.id.0 == r["track"].as_u64().unwrap()).unwrap();
    assert_eq!(t.name, TRACK_NAME);
    assert!(!t.style.background && t.style.outline > 0.0, "the bold style: outline, no box");
    // every line is at most the style's 16 characters, so it fits the size the style chose
    assert!(t.captions.iter().all(|c| c.text.lines().all(|l| l.chars().count() <= 16)), "{:?}", t.captions);
    let st = state(&mut s);
    assert_eq!(st["captions"]["track"], r["track"]);
    assert_eq!(st["captions"]["style"], "bold");
    assert_eq!(st["captions"]["count"], r["captions"]);
    let items = st["captions"]["items"].as_array().unwrap();
    assert!(items.windows(2).all(|w| w[0]["start"].as_i64() <= w[1]["start"].as_i64()), "in time order");
    assert_eq!(st["captionStyles"], json!(STYLES));
    assert!(st["steps"].as_array().unwrap().iter().any(|x| x["id"] == "captions" && x["enabled"] == true));

    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(project_json(&s), before, "one undo step takes back the transcript, the track and the marks");
}

#[test]
fn a_second_run_replaces_only_its_own_track_and_keeps_the_transcript() {
    let mut s = setup(None, true);
    s.execute("captions.newTrack", json!({})).unwrap();
    let user_track = s.active_sequence().unwrap().caption_tracks[0].id;
    let first = s.execute("quickClip.captions", json!({})).unwrap();
    // without a transcriber a second run still works: the transcript is already there
    s.transcriber = None;
    let second = s.execute("quickClip.captions", json!({"style": "boxed"})).unwrap();
    assert_eq!(second["transcribed"], 0, "{second}");
    let q = s.active_sequence().unwrap();
    assert_eq!(q.caption_tracks.len(), 2, "the user's track and one quick track");
    assert!(q.caption_tracks.iter().any(|t| t.id == user_track), "the user's track is kept");
    assert!(q.caption_tracks.iter().all(|t| t.id.0 != first["track"].as_u64().unwrap()), "the first quick track is gone");
    let own = q.caption_tracks.iter().find(|t| t.id.0 == second["track"].as_u64().unwrap()).unwrap();
    assert!(own.style.background && own.style.outline == 0.0, "the boxed style");
    assert!(own.captions.iter().all(|c| c.text.lines().all(|l| l.chars().count() <= 18)));
}

#[test]
fn the_style_changes_in_one_undo_step_and_an_unknown_one_changes_nothing() {
    let mut s = setup(None, true);
    let r = s.execute("quickClip.captions", json!({"style": "boxed"})).unwrap();
    let tid = r["track"].as_u64().unwrap();
    let before = project_json(&s);
    let r = s.execute("quickClip.captionStyle", json!({"style": "yellow"})).unwrap();
    assert_eq!(r["track"], tid);
    let t = s.active_sequence().unwrap().caption_tracks.iter().find(|t| t.id.0 == tid).unwrap().clone();
    assert_eq!(t.style.color, [255, 230, 0, 255]);
    let seq = crate::quick_clip::marked(&s).unwrap();
    assert_eq!(s.project.item(seq).unwrap().metadata.get(STYLE_KEY).map(String::as_str), Some("yellow"));
    assert_eq!(state(&mut s)["captions"]["style"], "yellow");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(project_json(&s), before);

    for bad in [json!({"style": "comic"}), json!({"style": 3}), json!({}), json!({"style": null})] {
        assert!(s.execute("quickClip.captionStyle", bad.clone()).is_err(), "{bad}");
        assert_eq!(project_json(&s), before, "{bad} changed nothing");
    }
    assert!(s.execute("quickClip.captions", json!({"style": "comic"})).is_err());
    assert_eq!(project_json(&s), before);
}

#[test]
fn without_a_speech_model_or_speech_nothing_changes() {
    let mut s = setup(None, true);
    s.transcriber = None;
    let before = project_json(&s);
    if !crate::transcript::speech_available() {
        let e = s.execute("quickClip.captions", json!({})).unwrap_err();
        assert!(e.to_string().contains("speech-to-text"), "{e}");
        assert_eq!(project_json(&s), before);
    }

    let mut s = setup(None, false);
    let before = project_json(&s);
    let e = s.execute("quickClip.captions", json!({})).unwrap_err();
    assert!(e.to_string().contains("no speech"), "{e}");
    assert_eq!(project_json(&s), before, "the empty transcript is not kept either");
    assert!(state(&mut s)["captions"].is_null());
}

#[test]
fn without_a_quick_clip_the_commands_refuse() {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let before = project_json(&s);
    assert!(s.execute("quickClip.captions", json!({})).is_err());
    assert!(s.execute("quickClip.captionStyle", json!({"style": "bold"})).is_err());
    assert_eq!(project_json(&s), before);
}

#[test]
fn a_hand_edited_mark_is_ignored() {
    let mut s = setup(None, true);
    let seq = crate::quick_clip::marked(&s).unwrap();
    s.edit("test", |pr, _| {
        let it = pr.item_mut(seq).unwrap();
        it.metadata.insert(CAPTIONS_KEY.into(), "not a number".into());
        it.metadata.insert(STYLE_KEY.into(), "comic".into());
        Ok(())
    })
    .unwrap();
    assert!(state(&mut s)["captions"].is_null());
    assert!(s.execute("quickClip.captionStyle", json!({"style": "bold"})).is_err());
    let r = s.execute("quickClip.captions", json!({})).unwrap();
    assert_eq!(state(&mut s)["captions"]["track"], r["track"]);
}

#[test]
fn vertical_captions_stay_inside_every_platform_s_safe_zone() {
    let (w, h) = (1080.0, 1920.0);
    let safe = crate::social::strictest_safe_rect(w, h);
    for style in STYLES {
        let st = style_for(style, 1080, 1920).unwrap();
        assert_eq!(st.anchor, CaptionAnchor::Bottom);
        let bottom = h - f64::from(st.margin) * h;
        assert!(bottom <= safe[3], "{style}: the captions end above the covered bottom ({bottom} > {})", safe[3]);
        let chars = if style == "boxed" { 18.0 } else { 16.0 };
        let line = chars * 0.6 * f64::from(st.size) * h / 1080.0;
        assert!(line <= safe[2] - safe[0] + 0.5, "{style}: a full line ({line} px) fits the safe width");
        assert!(st.size >= 40.0, "{style}: still large on a phone ({})", st.size);
    }
    // a landscape frame has room: the style's largest size, a small margin
    let st = style_for("bold", 1920, 1080).unwrap();
    assert_eq!(st.size, 72.0);
    assert!(st.margin < 0.1);
    assert!(style_for("comic", 1080, 1920).is_none());
    // hostile sizes do not panic and stay in range
    for (w, h) in [(0, 0), (2, 16_384), (16_384, 2), (u32::MAX, u32::MAX)] {
        let st = style_for("bold", w, h).unwrap();
        assert!((16.0..=400.0).contains(&st.size) && (0.0..=0.45).contains(&st.margin), "{w}×{h}: {st:?}");
    }
}

#[test]
fn a_vertical_quick_clip_gets_its_captions_above_the_buttons() {
    let mut s = setup(Some("9:16"), true);
    let r = s.execute("quickClip.captions", json!({"style": "yellow"})).unwrap();
    let q = s.active_sequence().unwrap();
    assert!(q.settings.height > q.settings.width, "the quick clip is vertical");
    let t = q.caption_tracks.iter().find(|t| t.id.0 == r["track"].as_u64().unwrap()).unwrap();
    assert!(t.style.margin >= 0.25, "{}", t.style.margin);
    assert!(!t.captions.is_empty());
}
