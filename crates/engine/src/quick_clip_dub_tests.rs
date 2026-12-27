//! Tests of [`crate::quick_clip_dub`] (Quick Clip F4 Quick Dub, CFA4-CFA3-CREATIVE-001 0.4 §5):
//! the dub chain runs end to end on a fixture in one undo step, every sentence stays in its slot,
//! a missing translation engine or a voice of another language fails closed, and hostile input
//! changes nothing.

use std::sync::Arc;

use cfa4_edit::transcript::SeqWord;
use cfa4_hte::{LangCode, LangPair, Orchestrator, TranslateError, TranslateRequest, TranslationEngine};
use cfa4_project::{ClipId, ItemId, Transcript, Word};
use cfa4_speech::FixedTranscriber;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip_dub::{LOWER_DB, MAX_DUB_PACE, MIN_DUB_PACE, MUTE_DB, ORIGINAL, TRACK_NAME, segments, slots};

fn sec(x: f64) -> Tick {
    Tick::from_seconds_f64(x)
}

pub(crate) fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("cfa4-qcdub-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.to_string_lossy().into_owned()
}

/// The demo project as a quick clip whose first sound clip is transcribed in `language`: sentences
/// of four words ("one two three four."), 0.4 s a word, 0.5 s apart, 1.2 s after a sentence.
pub(crate) fn setup(language: &str, sentences: usize) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let a = &q.audio_tracks[0].items[0];
    let (sin, len) = (a.source_in, a.duration.seconds());
    let mut t = Transcript { language: language.into(), ..Default::default() };
    let names = ["one", "two", "three", "four"];
    let mut at = 0.1;
    'outer: for _ in 0..sentences {
        for (i, n) in names.iter().enumerate() {
            if at + 0.4 >= len {
                break 'outer;
            }
            let text = if i + 1 == names.len() { format!("{n}.") } else { n.to_string() };
            t.words.push(Word::new(text, sin + sec(at), sin + sec(at + 0.4)));
            at += if i + 1 == names.len() { 1.2 } else { 0.5 };
        }
    }
    t.normalize();
    s.transcriber = Some(Arc::new(FixedTranscriber { transcript: t, id: "fixed".into() }));
    s.execute("quickClip.open", json!({})).unwrap();
    let state = s.execute("quickClip.state", json!({})).unwrap();
    let items: Vec<u64> = state["untranscribed"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    s.execute("transcript.generate", json!({"items": items})).unwrap();
    s
}

/// Translates `hu` into `en` by prefixing "EN:"; fails on "boom".
struct Fake;
impl TranslationEngine for Fake {
    fn id(&self) -> &str {
        "fake"
    }
    fn pairs(&self) -> Vec<LangPair> {
        vec![LangPair { source: LangCode::parse("hu").unwrap(), target: LangCode::parse("en").unwrap() }]
    }
    fn translate(&self, req: &TranslateRequest) -> std::result::Result<String, TranslateError> {
        if req.text.contains("boom") {
            return Err(TranslateError::Engine { engine: "fake".into(), message: "worker crashed".into() });
        }
        Ok(format!("EN: {}", req.text))
    }
}

pub(crate) fn with_fake(s: &mut Session) {
    let mut o = Orchestrator::new();
    o.register(Box::new(Fake)).unwrap();
    s.hte.orchestrator = Arc::new(o);
}

pub(crate) fn project_json(s: &Session) -> Value {
    serde_json::to_value(&s.project).unwrap()
}

fn clip_on(s: &Session, c: u64) -> (cfa4_project::TrackId, cfa4_project::TrackItem) {
    let (t, it) = s.active_sequence().unwrap().find_item(ClipId(c)).unwrap();
    (t, it.clone())
}

fn word(text: &str, a: f64, b: f64, speaker: Option<&str>) -> SeqWord {
    SeqWord {
        text: text.into(),
        start: sec(a),
        end: sec(b),
        clip: ClipId(1),
        item: ItemId(1),
        index: 0,
        track: 0,
        speaker: speaker.map(str::to_string),
        confidence: 1.0,
    }
}

#[test]
fn the_command_is_registered_and_needs_a_transcribed_quick_clip() {
    let spec = crate::commands::find("quickClip.dub").expect("registered");
    assert!(spec.journal, "a dub is an edit");
    assert!(!crate::commands::is_human_only("quickClip.dub"));
    let s = Session::default();
    assert!((spec.enabled)(&s).is_err(), "no quick clip: disabled");
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("quickClip.open", json!({})).unwrap();
    assert!((spec.enabled)(&s).is_err(), "no transcript: disabled");
    assert!(s.execute("quickClip.dub", json!({})).is_err());
    let s = setup("en", 3);
    assert!((spec.enabled)(&s).is_ok());
    assert_eq!(ORIGINAL, ["lower", "mute", "keep"], "lowering the original is the default");
    assert_eq!((MIN_DUB_PACE, MAX_DUB_PACE), (1.0, crate::quick_clip_fit::MAX_FIT_PACE));
}

#[test]
fn sentences_end_at_punctuation_pauses_and_speaker_changes() {
    let words = vec![
        word("Hello", 0.0, 0.3, None),
        word("there.", 0.4, 0.7, None),
        word("How", 0.8, 1.0, None),
        word("are", 1.1, 1.3, None),
        // a 1 s pause ends the sentence without punctuation
        word("you", 2.3, 2.5, None),
        word("today", 2.6, 2.9, None),
        // a new speaker starts a new one
        word("Fine", 3.0, 3.2, Some("B")),
    ];
    let segs = segments(&words, |_| "EN-us".into());
    let texts: Vec<&str> = segs.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["Hello there.", "How are", "you today", "Fine"]);
    assert!(segs.iter().all(|s| s.language == "en"), "the primary subtag, lower case");
    assert_eq!((segs[1].a, segs[1].b), (2, 3));
    let sl = slots(&segs, sec(10.0));
    assert_eq!(sl[0], segs[1].start - segs[0].start, "a slot runs to the next sentence");
    assert_eq!(sl[3], sec(10.0) - segs[3].start, "the last one to the end");
    // overlapping speech (two tracks) never gives an empty or negative slot
    let overlap = vec![word("A.", 1.0, 2.0, None), word("B.", 0.5, 1.5, None)];
    assert!(slots(&segments(&overlap, |_| String::new()), Tick::ZERO).iter().all(|t| *t > Tick::ZERO));
    assert!(segments(&[], |_| String::new()).is_empty());
}

#[test]
fn the_dub_chain_runs_in_one_undo_step_and_every_sentence_stays_in_its_slot() {
    let mut s = setup("en", 4);
    let dir = tmp("chain");
    let before = project_json(&s);
    let undo = s.history.undo.len();
    let r = s.execute("quickClip.dub", json!({"dir": dir})).unwrap();
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    assert_eq!(s.history.undo.last().map(|e| e.0.as_str()), Some("Quick Dub"));
    let d = &r["dubbed"];
    assert_eq!(d["language"], "en");
    assert_eq!(d["translated"], false);
    assert_eq!(d["original"], "lower");
    let segs = d["segments"].as_array().unwrap();
    // the demo's sound is heard through several clips, so its sentences come more than once
    assert!(segs.len() >= 4, "{d}");
    let track = d["track"].as_u64().unwrap();
    let seq = s.active_sequence().unwrap();
    let t = seq.audio_tracks.iter().find(|t| t.id.0 == track).unwrap();
    assert_eq!(t.name, TRACK_NAME);
    assert_eq!(t.items.len(), segs.len());
    for sg in segs {
        let (tid, it) = clip_on(&s, sg["clip"].as_u64().unwrap());
        assert_eq!(tid.0, track);
        assert_eq!(it.start.0, sg["start"].as_i64().unwrap(), "spoken where the sentence was");
        let (slot, speech) = (Tick(sg["slot"].as_i64().unwrap()), Tick(sg["speechDuration"].as_i64().unwrap()));
        assert!(it.duration <= slot, "inside its slot: {sg}");
        let pace = sg["pace"].as_f64().unwrap();
        assert!((MIN_DUB_PACE..=MAX_DUB_PACE).contains(&pace), "{sg}");
        if sg["overflow"] == true {
            assert_eq!(it.duration, slot, "too long: ends with the slot");
            assert_eq!(pace, MAX_DUB_PACE);
        } else {
            assert!(speech <= slot);
            assert_eq!(it.duration, speech);
        }
        assert_eq!(sg["text"], sg["source"], "no translation: the sentence itself");
        assert_eq!(it.essential.as_ref().map(|e| e.kind), Some(cfa4_project::essential::AudioType::Dialogue));
        assert!(s.project.narrations.contains_key(&it.item), "an ordinary narration: Fit-to-Clip works on it");
    }
    // the original speech is lowered, the captions are the dubbed text in the quick-mode style
    let original = &s.active_sequence().unwrap().audio_tracks[0].items[0];
    assert_eq!(original.gain_db, LOWER_DB);
    let state = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(state["captions"]["track"], d["captions"]["track"]);
    assert!(state["captions"]["count"].as_u64().unwrap() >= segs.len() as u64, "{}", state["captions"]);
    assert_eq!(state["dub"]["track"], track);
    assert_eq!(state["dub"]["clips"], segs.len());
    assert_eq!(state["dub"]["language"], "en");
    assert_eq!(state["dubLanguages"], json!([]), "no translation engine in this build");
    // undo restores everything
    s.undo().unwrap();
    assert_eq!(project_json(&s), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_dub_replaces_the_first_and_keeps_the_users_tracks() {
    let mut s = setup("en", 2);
    let dir = tmp("again");
    let first = s.execute("quickClip.dub", json!({"dir": dir, "original": "mute"})).unwrap();
    let tracks = s.active_sequence().unwrap().audio_tracks.len();
    let captions = s.active_sequence().unwrap().caption_tracks.len();
    assert_eq!(s.active_sequence().unwrap().audio_tracks[0].items[0].gain_db, MUTE_DB);
    let second = s.execute("quickClip.dub", json!({"dir": dir, "original": "keep", "captions": false})).unwrap();
    assert_eq!(second["dubbed"]["track"], first["dubbed"]["track"], "the same dub track");
    assert_eq!(s.active_sequence().unwrap().audio_tracks.len(), tracks, "no extra track");
    assert_eq!(s.active_sequence().unwrap().caption_tracks.len(), captions, "the earlier captions stay");
    assert_eq!(second["dubbed"]["captions"], Value::Null);
    let t = s.active_sequence().unwrap().audio_tracks.iter().find(|t| Some(t.id.0) == second["dubbed"]["track"].as_u64()).unwrap();
    assert_eq!(t.items.len(), first["dubbed"]["segments"].as_array().unwrap().len());
    assert_eq!(s.active_sequence().unwrap().audio_tracks[0].items[0].gain_db, MUTE_DB, "keep leaves the gain as it is");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_language_needs_a_translation_engine_and_fails_closed_without_one() {
    let mut s = setup("hu", 2);
    let dir = tmp("lang");
    let before = project_json(&s);
    // the built-in voices speak English: Hungarian speech without translation is refused
    let e = s.execute("quickClip.dub", json!({"dir": dir})).unwrap_err().to_string();
    assert!(e.contains("speaks") && e.contains("hu"), "{e}");
    // asked to translate, but no engine: nothing changes
    let e = s.execute("quickClip.dub", json!({"dir": dir, "language": "en"})).unwrap_err().to_string();
    assert!(e.contains("no engine supports"), "{e}");
    assert_eq!(project_json(&s), before, "fail-closed: nothing changed");
    // with an engine the sentences are translated and spoken
    with_fake(&mut s);
    let state = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(state["dubLanguages"], json!(["en"]));
    let r = s.execute("quickClip.dub", json!({"dir": dir, "language": "en"})).unwrap();
    let d = &r["dubbed"];
    assert_eq!(d["translated"], true);
    for sg in d["segments"].as_array().unwrap() {
        assert!(sg["text"].as_str().unwrap().starts_with("EN: "), "{sg}");
        assert!(!sg["source"].as_str().unwrap().starts_with("EN:"));
        assert_eq!(sg["translated"], true);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_input_changes_nothing() {
    let mut s = setup("en", 2);
    let dir = tmp("hostile");
    let before = project_json(&s);
    let undo = s.history.undo.len();
    let bads = [
        json!({"voice": "no-such-voice"}),
        json!({"voice": 5}),
        json!({"original": "loud"}),
        json!({"original": 1}),
        json!({"minPace": 3.0}),
        json!({"maxPace": 0.1}),
        json!({"minPace": 1.2, "maxPace": 1.1}),
        json!({"minPace": "fast"}),
        json!({"language": "english!"}),
        json!({"language": ""}),
        json!({"language": 7}),
        json!({"captions": "yes"}),
        json!({"dir": 3}),
        json!([1, 2]),
    ];
    for p in bads {
        let mut p = p;
        if let Some(o) = p.as_object_mut() {
            o.entry("dir").or_insert(json!(dir));
        }
        assert!(s.execute("quickClip.dub", p.clone()).is_err(), "{p}");
        assert_eq!(project_json(&s), before, "{p}");
        assert_eq!(s.history.undo.len(), undo, "{p}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
