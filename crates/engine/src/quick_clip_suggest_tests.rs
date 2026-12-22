//! Tests of [`crate::quick_clip_suggest`] (Quick Clip F3 clip suggestions, CFA4-CFA3-CREATIVE-001
//! 0.4 §4): the same input gives the same list byte for byte, listing changes nothing, accepting a
//! suggestion is one undo step, and a hostile transcript does not bring it down.

use std::sync::Arc;

use cfa4_edit::transcript::SeqWord;
use cfa4_project::{ClipId, ItemId, Transcript, Word};
use cfa4_speech::FixedTranscriber;
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::Session;
use crate::quick_clip_suggest::{Candidate, LENGTHS, MAX_WORDS, Options, suggest};

fn sec(x: f64) -> Tick {
    Tick::from_seconds_f64(x)
}

fn word(text: &str, a: f64, b: f64) -> SeqWord {
    SeqWord { text: text.into(), start: sec(a), end: sec(b), clip: ClipId(1), item: ItemId(1), index: 0, track: 0, speaker: None, confidence: 1.0 }
}

/// `n` sentences of `per` words (0.4 s a word, 0.1 s between words, 0.8 s after a sentence); the
/// words of sentence `k` are `w{k}_{i}`, the last one with a full stop.
fn talk(n: usize, per: usize) -> Vec<SeqWord> {
    let mut out = Vec::new();
    let mut t = 0.0;
    for k in 0..n {
        for i in 0..per {
            let text = if i + 1 == per { format!("w{k}_{i}.") } else { format!("w{k}_{i}") };
            out.push(word(&text, t, t + 0.4));
            t += if i + 1 == per { 1.2 } else { 0.5 };
        }
    }
    for (i, w) in out.iter_mut().enumerate() {
        w.index = i;
    }
    out
}

fn opts(seconds: f64, keywords: &[&str]) -> Options {
    Options { target: sec(seconds), keywords: keywords.iter().map(|k| k.to_string()).collect(), count: 5 }
}

fn seconds(t: Tick) -> f64 {
    t.0 as f64 / TICKS_PER_SECOND as f64
}

#[test]
fn the_commands_are_registered() {
    let spec = crate::commands::find("quickClip.suggestClips").expect("registered");
    assert!(!spec.journal, "listing suggestions changes nothing");
    let spec = crate::commands::find("quickClip.applySuggestion").expect("registered");
    assert!(spec.journal, "accepting one is an edit");
    for id in ["quickClip.suggestClips", "quickClip.applySuggestion"] {
        assert!(!crate::commands::is_human_only(id));
        let s = Session::default();
        assert!((crate::commands::find(id).unwrap().enabled)(&s).is_err(), "{id}: no quick clip, disabled");
    }
    assert_eq!(LENGTHS, [30, 15, 60], "30 s is the default, 15 and 60 are offered");
}

#[test]
fn candidates_are_whole_phrases_near_the_target_and_do_not_overlap() {
    let words = talk(40, 8); // 40 sentences of 8 words, about 4.7 s each
    let found = suggest(&words, None, &opts(15.0, &[]));
    assert!(!found.is_empty());
    assert!(found.len() <= 5);
    for c in &found {
        let len = seconds(c.end - c.start);
        assert!((9.0..=18.75).contains(&len), "60–125 % of the target: {len}");
        assert!(c.from == 0 || words[c.from - 1].text.ends_with('.'), "starts at a sentence: {c:?}");
        assert!(words[c.to].text.ends_with('.'), "ends at a sentence: {c:?}");
        assert!(c.score <= 100);
        assert!(c.parts.energy.is_none() && c.parts.keywords.is_none());
    }
    assert!(found.windows(2).all(|w| w[0].score >= w[1].score), "best first");
    for (i, a) in found.iter().enumerate() {
        for b in &found[i + 1..] {
            assert!(a.end <= b.start || b.end <= a.start, "no overlap: {a:?} {b:?}");
        }
    }
}

#[test]
fn the_same_input_gives_the_same_list_byte_for_byte() {
    let words = talk(60, 7);
    let levels: Vec<f32> = (0..words.len()).map(|i| -30.0 + ((i * 7919) % 23) as f32).collect();
    let run = || format!("{:?}", suggest(&words, Some(&levels), &opts(30.0, &["w12_3", "w40"])));
    let first = run();
    for _ in 0..5 {
        assert_eq!(run(), first);
    }
    // and through the command, as JSON text
    let mut s = setup(true);
    let a = serde_json::to_string(&s.execute("quickClip.suggestClips", json!({"length": 5, "count": 20})).unwrap()).unwrap();
    let b = serde_json::to_string(&s.execute("quickClip.suggestClips", json!({"length": 5, "count": 20})).unwrap()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn keywords_and_loud_words_lift_a_stretch() {
    let words = talk(30, 8);
    let plain = suggest(&words, None, &opts(15.0, &[]));
    let with = suggest(&words, None, &opts(15.0, &["w20_2"]));
    let top: &Candidate = &with[0];
    assert!(top.from <= 20 * 8 + 2 && 20 * 8 + 2 <= top.to, "the keyword's stretch is first: {top:?}");
    assert_eq!(top.hits, vec!["w20_2".to_string()]);
    assert!(top.parts.keywords.unwrap() > 0.0);
    assert!(plain.iter().all(|c| c.hits.is_empty()));

    // the words of sentences 10..13 are 15 dB louder than the rest
    let levels: Vec<f32> = (0..words.len()).map(|i| if (80..104).contains(&i) { -15.0 } else { -30.0 }).collect();
    let loud = suggest(&words, Some(&levels), &opts(15.0, &[]));
    let top = &loud[0];
    assert!(top.from >= 72 && top.to <= 111, "the loud stretch is first: {top:?}");
    assert!(top.parts.energy.unwrap() > 0.7);
}

#[test]
fn hostile_transcripts_do_not_bring_it_down() {
    // nothing
    assert!(suggest(&[], None, &opts(30.0, &[])).is_empty());
    // a zero target, no count
    assert!(suggest(&talk(5, 5), None, &opts(0.0, &[])).is_empty());
    assert!(suggest(&talk(5, 5), None, &Options { count: 0, ..opts(5.0, &[]) }).is_empty());
    // every word at the same instant, or backwards
    let same: Vec<SeqWord> = (0..5_000).map(|i| word(&format!("x{i}."), 1.0, 1.0)).collect();
    let _ = suggest(&same, None, &opts(15.0, &[]));
    let backwards: Vec<SeqWord> = (0..2_000).map(|i| word("y", 100.0 - i as f64 * 0.01, 50.0)).collect();
    let _ = suggest(&backwards, None, &opts(15.0, &["y"]));
    // extreme times
    let far = vec![word("a.", -1e12, 1e12), word("b", 1e12, -1e12), SeqWord { start: Tick(i64::MIN), end: Tick(i64::MAX), ..word("c.", 0.0, 0.0) }];
    let _ = suggest(&far, None, &opts(60.0, &[]));
    // one long run without a pause or a full stop: no phrase fits, no suggestion
    let run: Vec<SeqWord> = (0..20_000).map(|i| word("z", i as f64 * 0.4, i as f64 * 0.4 + 0.4)).collect();
    assert!(suggest(&run, None, &opts(15.0, &[])).is_empty());
    // levels that do not fit the words, or are not numbers, are ignored
    let words = talk(20, 6);
    let plain = suggest(&words, None, &opts(15.0, &[]));
    assert_eq!(suggest(&words, Some(&[-20.0; 3]), &opts(15.0, &[])), plain);
    let nan = vec![f32::NAN; words.len()];
    assert_eq!(suggest(&words, Some(&nan), &opts(15.0, &[])), plain);
}

// ----- through the commands -----

/// The demo project as the quick clip, its first A1 clip's media transcribed (when `words`) with
/// sentences of 6 words over its whole length.
fn setup(words: bool) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let a = &q.audio_tracks[0].items[0];
    let (sin, len) = (a.source_in, seconds(a.duration));
    let mut t = Transcript { language: "en".into(), ..Default::default() };
    if words {
        let mut at = 0.1;
        let mut i = 0;
        while at + 0.4 < len {
            let text = if i % 6 == 5 { format!("word{i}.") } else { format!("word{i}") };
            t.words.push(Word::new(text, sin + sec(at), sin + sec(at + 0.4)));
            at += if i % 6 == 5 { 1.0 } else { 0.5 };
            i += 1;
        }
    }
    t.normalize();
    s.transcriber = Some(Arc::new(FixedTranscriber { transcript: t, id: "fixed".into() }));
    s.execute("quickClip.open", json!({})).unwrap();
    let state = s.execute("quickClip.state", json!({})).unwrap();
    let items: Vec<u64> = state["untranscribed"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    if !items.is_empty() {
        s.execute("transcript.generate", json!({"items": items})).unwrap();
    }
    s
}

fn project_json(s: &Session) -> Value {
    serde_json::to_value(&s.project).unwrap()
}

#[test]
fn listing_changes_nothing_and_accepting_is_one_undo_step() {
    let mut s = setup(true);
    let state = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(state["untranscribed"], json!([]), "the quick clip's sound is transcribed");
    assert_eq!(state["suggestLengths"], json!(LENGTHS));
    let before = project_json(&s);
    let undo = s.history.undo.len();
    let r = s.execute("quickClip.suggestClips", json!({"length": 5, "keywords": ["word7"]})).unwrap();
    assert_eq!(project_json(&s), before, "a suggestion is only listed");
    assert_eq!(s.history.undo.len(), undo);
    assert_eq!(r["length"], sec(5.0).0);
    assert_eq!(r["keywords"], json!(["word7"]));
    let list = r["suggestions"].as_array().unwrap();
    assert!(!list.is_empty(), "{r}");
    let top = &list[0];
    assert_eq!(top["rank"], 1);
    assert!(top["text"].as_str().unwrap().contains("word"), "{top}");
    assert!(top["why"].as_str().unwrap().contains("target"), "{top}");
    assert!(top["reasons"].is_array());
    let (start, end) = (top["start"].as_i64().unwrap(), top["end"].as_i64().unwrap());
    let rate = s.active_sequence().unwrap().frame_rate();
    assert_eq!(rate.snap(Tick(start)), Tick(start), "frame-snapped");
    assert_eq!(top["duration"].as_i64().unwrap(), end - start);

    let applied = s.execute("quickClip.applySuggestion", json!({"start": start, "end": end})).unwrap();
    assert_eq!(applied["kept"], json!({"start": start, "end": end}));
    let q = s.active_sequence().unwrap();
    q.check().unwrap();
    assert_eq!(q.duration(), Tick(end - start), "only the stretch is left");
    assert_eq!(applied["duration"], end - start);
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(project_json(&s), before, "undo brings the whole clip back");
}

#[test]
fn without_a_transcript_or_with_bad_parameters_nothing_changes() {
    let mut s = setup(false);
    let before = project_json(&s);
    let e = s.execute("quickClip.suggestClips", json!({})).unwrap_err();
    assert!(e.to_string().contains("no transcript"), "{e}");

    let mut s = setup(true);
    let before_t = project_json(&s);
    for p in [
        json!({"length": 2}),
        json!({"length": 1000}),
        json!({"length": "30"}),
        json!({"length": -5}),
        json!({"count": 0}),
        json!({"count": 21}),
        json!({"keywords": "word"}),
        json!({"keywords": [1]}),
        json!({"keywords": vec!["k"; 33]}),
        json!({"keywords": ["x".repeat(65)]}),
    ] {
        assert!(s.execute("quickClip.suggestClips", p.clone()).is_err(), "{p}");
    }
    let d = s.active_sequence().unwrap().duration().0;
    for p in [
        json!({}),
        json!({"start": 0}),
        json!({"start": "0", "end": 10}),
        json!({"start": 100, "end": 100}),
        json!({"start": -sec(1.0).0, "end": d}),
        json!({"start": d, "end": d + sec(1.0).0}),
        json!({"start": i64::MAX, "end": i64::MIN}),
    ] {
        assert!(s.execute("quickClip.applySuggestion", p.clone()).is_err(), "{p}");
    }
    assert_eq!(project_json(&s), before_t, "nothing changed");
    drop(before);

    // no quick clip at all
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    assert!(s.execute("quickClip.suggestClips", json!({})).is_err());
    assert!(s.execute("quickClip.applySuggestion", json!({"start": 0, "end": 1})).is_err());
}

#[test]
fn a_transcript_too_long_is_refused() {
    let words = MAX_WORDS + 1;
    let mut s = setup(false);
    let q = s.active_sequence().unwrap();
    let a = &q.audio_tracks[0].items[0];
    let (item, sin, dur) = (a.item, a.source_in, a.duration);
    let step = Tick((dur.0 / words as i64).max(1));
    let mut t = Transcript { language: "en".into(), ..Default::default() };
    t.words = (0..words as i64).map(|i| Word::new("w", sin + Tick(step.0 * i), sin + Tick(step.0 * i + step.0))).collect();
    s.edit("test", |pr, _| {
        pr.transcripts.insert(item, Arc::new(t));
        Ok(())
    })
    .unwrap();
    let e = s.execute("quickClip.suggestClips", json!({})).unwrap_err();
    assert!(e.to_string().contains("at most"), "{e}");
}
