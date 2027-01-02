//! Tests of [`crate::credits_appear`] (F10-C21a): credits that appear when a word is heard, a
//! narration cue comes or a timeline marker is reached.

use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use cfa4_project::{ClipId, EffectInstance, Interpolation, ItemId, Marker, MarkerId, MarkerKind, NarrationCue, NarrationWord, ParamValue};
use cfa4_time::Tick;

fn demo(dir: &str) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.prefs_path = Some(tmp_dir(dir).join("prefs.json"));
    s
}

/// A narration at 2 s: "Starring Jordan Lee [cue crew] with the crew.", with word and cue times
/// put on it as a natural voice gives them. Returns when "Jordan" and the cue come on the timeline.
fn narrate(s: &mut Session, dir: &str) -> (Tick, Tick) {
    let d = tmp_dir(dir).join("tts");
    s.execute("playhead.set", json!({"seconds": 2.0})).unwrap();
    let r = s.execute("tts.create", json!({"text": "Starring Jordan Lee [cue crew] with the crew.", "voice": "basic-male", "dir": d})).unwrap();
    let at = Tick::from_seconds_f64;
    let n = std::sync::Arc::make_mut(&mut s.project).narrations.get_mut(&ItemId(r["item"].as_u64().unwrap())).unwrap();
    let words = [("Starring", 0.0, 0.4), ("Jordan", 0.5, 0.8), ("Lee", 0.8, 1.0), ("with", 1.2, 1.3), ("the", 1.3, 1.4), ("crew.", 1.4, 1.6)];
    n.words = words.iter().map(|(t, a, b)| NarrationWord { text: (*t).into(), start: at(*a), end: at(*b) }).collect();
    n.cues = vec![NarrationCue { name: "crew".into(), time: at(1.1) }];
    let clip = s.active_sequence().unwrap().find_item(ClipId(r["clip"].as_u64().unwrap())).unwrap().1.clone();
    assert!(clip.duration > at(1.6), "the speech is long enough for the word times");
    (clip.start + at(0.5), clip.start + at(1.1))
}

fn marker(s: &mut Session, name: &str, seconds: f64) {
    let name = name.to_string();
    s.edit_sequence("marker", move |q, ctx, _| {
        q.markers.push(Marker {
            shot_ref: None,
            id: MarkerId(ctx.alloc()),
            start: Tick::from_seconds_f64(seconds),
            duration: Tick::default(),
            name: name.clone(),
            comment: String::new(),
            kind: MarkerKind::Comment,
            color: cfa4_project::Label::Forest,
        });
        Ok(())
    })
    .unwrap();
}

fn start(v: &Value, i: usize) -> Tick {
    Tick(v["clips"][i]["start"].as_i64().unwrap())
}

fn clip(v: &Value, i: usize) -> ClipId {
    ClipId(v["clips"][i]["clip"].as_u64().unwrap())
}

fn warnings(v: &Value) -> Vec<String> {
    v["warnings"].as_array().unwrap().iter().map(|w| w["message"].as_str().unwrap_or_default().to_string()).collect()
}

/// The layers of `clip` hidden until a moment: (moment, shown opacity).
fn hidden(s: &Session, c: ClipId) -> Vec<Tick> {
    let it = s.active_sequence().unwrap().find_item(c).unwrap().1.clone();
    it.effects
        .iter()
        .filter_map(|e: &EffectInstance| {
            let k = &e.params.get("opacity")?.keyframes;
            let (a, b) = (k.first()?, k.get(1)?);
            (a.time == Tick::ZERO && a.value == ParamValue::Float(0.0) && a.interp == Interpolation::Hold && b.time > Tick::ZERO).then_some(b.time)
        })
        .collect()
}

#[test]
fn a_card_appears_when_its_name_is_heard_and_a_block_at_a_cue() {
    let mut s = demo("appear-words");
    let (jordan, crew) = narrate(&mut s, "appear-words");
    s.execute("playhead.set", json!({"seconds": 600})).unwrap();
    let sheet = "Head,Body,Content Style,Page Style,Page Runtime,Appear At\n\
                 ,Jordan Lee,Heading,Card,8s,\"\"\"Jordan Lee\"\"\"\n\
                 ,The Crew,Heading,,,[crew]\n";
    let v = s.execute("graphics.credits.import", json!({"csv": sheet})).unwrap();
    assert!(warnings(&v).is_empty(), "{v}");
    // the credits start on the frame the name is heard, not at the playhead
    assert_eq!(start(&v, 0), s.sequence_rate().snap(jordan), "{v}");
    // the second block is hidden until the cue
    assert_eq!(hidden(&s, clip(&v, 0)), vec![s.sequence_rate().snap(crew) - start(&v, 0)]);
}

#[test]
fn a_timeline_marker_needs_no_narration_and_moves_with_a_refresh() {
    let mut s = demo("appear-marker");
    marker(&mut s, "Cast", 30.0);
    let dir = tmp_dir("appear-marker");
    let sheet = dir.join("credits.csv");
    let text = "Head,Body,Page Style,Page Runtime,Appear At\n\
                ,THE LONG WAY HOME,Card,4s,\n\
                ,,,,\n\
                Cast,Ann Smith,Card,4s,#cast\n";
    std::fs::write(&sheet, text).unwrap();
    s.execute("playhead.set", json!({"seconds": 10})).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    assert!(warnings(&v).is_empty(), "{v}");
    let rate = s.sequence_rate();
    assert_eq!(start(&v, 0), rate.snap(Tick::from_seconds_f64(10.0)));
    assert_eq!(start(&v, 1), rate.snap(Tick::from_seconds_f64(30.0)), "the second page waits for its marker");
    // the binding lives in the sheet: a moved marker moves the page on refresh
    s.edit_sequence("move", |q, _, _| {
        if let Some(m) = q.markers.iter_mut().find(|m| m.name == "Cast") {
            m.start = Tick::from_seconds_f64(40.0);
        }
        Ok(())
    })
    .unwrap();
    std::fs::write(&sheet, text.replace("Ann Smith", "Ann Smith-Lee")).unwrap();
    let r = s.execute("graphics.credits.refresh", json!({"clip": clip(&v, 0).0})).unwrap();
    assert_eq!(start(&r, 1), rate.snap(Tick::from_seconds_f64(40.0)), "{r}");
}

#[test]
fn a_moment_that_is_not_there_leaves_the_credits_in_place_with_a_warning() {
    let mut s = demo("appear-missing");
    s.execute("playhead.set", json!({"seconds": 10})).unwrap();
    let sheet = "Head,Body,Page Style,Page Runtime,Appear At\n\
                 ,THE LONG WAY HOME,Card,4s,\"\"\"nobody says this\"\"\"\n\
                 ,Second,,,maybe\n";
    let v = s.execute("graphics.credits.import", json!({"csv": sheet})).unwrap();
    assert_eq!(start(&v, 0), s.sequence_rate().snap(Tick::from_seconds_f64(10.0)));
    let w = warnings(&v);
    assert!(w.iter().any(|m| m.contains("`\"nobody says this\"` is not heard")), "{w:?}");
    assert!(w.iter().any(|m| m.contains("`maybe` is not a moment to appear at")), "{w:?}");
    assert!(hidden(&s, clip(&v, 0)).is_empty());
}

#[test]
fn hostile_moments_do_not_crash() {
    let mut s = demo("appear-hostile");
    marker(&mut s, "", 1.0);
    let long = "\"".to_string() + &"a ".repeat(5_000) + "\"";
    for cell in [long.as_str(), "\"\"", "[]", "#", "„", "「」", "[cue ]", "#\u{0}", "\"   \""] {
        let sheet = format!("Head,Body,Page Style,Appear At\n,Name,Card,{}\n,Other,,{}\n", csv(cell), csv(cell));
        let r = s.execute("graphics.credits.preview", json!({"csv": sheet}));
        assert!(r.is_ok(), "{cell}: {r:?}");
        let _ = s.execute("graphics.credits.import", json!({"csv": sheet}));
    }
}

fn csv(cell: &str) -> String {
    format!("\"{}\"", cell.replace('"', "\"\""))
}

#[test]
fn the_credits_can_end_with_the_narration() {
    let mut s = demo("appear-fit");
    narrate(&mut s, "appear-fit");
    let rate = s.sequence_rate();
    let speech_end =
        s.active_sequence().unwrap().audio_tracks.iter().flat_map(|t| t.items.iter()).find(|it| s.project.narrations.contains_key(&it.item)).unwrap().start
            + Tick::from_seconds_f64(1.6);
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    // a roll: its speed gives way to the length (a card keeps its own)
    let sheet = "Head,Body,Page Style\nDirected by,Jordan Lee,Scroll\nCast,Ann Smith,\n";
    let v = s.execute("graphics.credits.import", json!({"csv": sheet})).unwrap();
    let first = clip(&v, 0);
    // offered beside the music's lengths (here: no music at all)
    let m = s.execute("graphics.credits.music", json!({"clip": first.0})).unwrap();
    let sug = m["suggestions"].as_array().unwrap().iter().find(|x| x["id"] == "narrationEnd").cloned().unwrap();
    assert_eq!(Tick(sug["total"].as_i64().unwrap()), speech_end - start(&v, 0), "{m}");
    let undo = s.history.undo.len();
    let r = s.execute("graphics.credits.fit", json!({"clip": first.0, "use": "narrationEnd"})).unwrap();
    assert_eq!(s.history.undo.len(), undo + 1);
    let end = Tick(r["end"].as_i64().unwrap());
    assert!((end.0 - speech_end.0).abs() <= rate.frame_duration().0, "{end:?} vs {speech_end:?}");
}
