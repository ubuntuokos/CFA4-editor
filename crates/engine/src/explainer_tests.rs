use std::sync::Arc;

use serde_json::{Value, json};

use cfa4_project::ClipId;
use cfa4_time::Tick;
use cfa4_tts as tts;

use crate::Session;

fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("cfa4-explainer-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.to_string_lossy().into_owned()
}

/// A session with an empty sequence whose narrations are written under `name`.
fn session(name: &str) -> Session {
    let mut s = Session::default();
    s.execute("file.newProject", json!({})).unwrap();
    s.execute("file.newSequence", json!({"fps": 25})).unwrap();
    s.prefs.locations.capture = tmp(name);
    let recipes = std::path::PathBuf::from(tmp(&format!("{name}-recipes")));
    std::fs::create_dir_all(&recipes).unwrap();
    std::fs::write(recipes.join("cross.json"), serde_json::to_vec(&cross()).unwrap()).unwrap();
    s.execute("recipe.loadDir", json!({"path": recipes.to_string_lossy()})).unwrap();
    s
}

/// Put what a natural voice would say for `text` into the synthesis cache: one word a second,
/// and the cues at the start of the word after their marker.
fn speak(s: &Session, text: &str, seconds: usize, cues: &[(&str, usize)]) {
    let rate = 24_000usize;
    let n = crate::narration::settings("test", &json!({"text": text, "pace": 1.0}), None).unwrap();
    let words = (0..seconds).map(|i| tts::timing::WordTime { text: format!("w{i}"), start: i * rate, end: (i + 1) * rate }).collect();
    let cues = cues.iter().map(|(name, at)| tts::timing::CueTime { name: (*name).into(), at: at * rate }).collect();
    let audio = tts::Audio { samples: vec![0.0; seconds * rate], sample_rate: rate as u32, words, cues };
    s.tts_cache.lock().unwrap().push((crate::narration::cache_key(&n), Arc::new(audio)));
}

fn cross() -> Value {
    let sec = cfa4_time::TICKS_PER_SECOND;
    let fade = |target: &str, from: f64, to: f64| json!({"target": target, "start": 0, "duration": sec, "property": "blur", "keys": [{"at": 0, "value": from}, {"at": sec, "value": to}]});
    json!({
        "schema_version": 1, "id": "cross", "name": "Cross blur", "category": "transition",
        "summary": "The outgoing scene blurs out and the incoming one in.", "tags": [], "duration": sec,
        "steps": [fade("from", 0.0, 40.0), fade("to", 40.0, 0.0)],
        "license": {"spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4"},
        "provenance": {"origin": "own", "author": "CFA4 contributors"}
    })
}

fn scene(id: &str, narration: &str) -> Value {
    json!({"id": id, "narration": narration, "template": TEMPLATE, "tailSeconds": 0.0})
}

const TEMPLATE: &str = "Lower Third – Slab";

fn clip(s: &Session, id: &Value) -> cfa4_project::TrackItem {
    s.active_sequence().unwrap().find_item(ClipId(id.as_u64().unwrap())).unwrap().1.clone()
}

fn clips(s: &Session) -> usize {
    s.active_sequence().unwrap().all_tracks().map(|t| t.items.len()).sum()
}

#[test]
fn a_build_lays_scenes_one_after_the_other_and_one_undo_removes_them() {
    let mut s = session("build");
    speak(&s, "One [cue go] two.", 2, &[("go", 1)]);
    speak(&s, "Three.", 3, &[]);
    let mut first = scene("a", "One [cue go] two.");
    first["reveal"] = json!([{"layer": title_layer(&s), "cue": "go"}]);
    first["tailSeconds"] = json!(1.0);
    let list = json!({"version": 1, "captions": true, "scenes": [first, scene("b", "Three.")]});
    let dry = s.execute("explainer.build", json!({"script": list, "time": 0, "dryRun": true})).unwrap();
    assert_eq!(clips(&s), 0);
    assert_eq!(dry["scenes"][1]["start"], json!(Tick::from_seconds_f64(3.0).0));

    let undo = s.history.undo.len();
    let r = s.execute("explainer.build", json!({"script": list, "time": 0})).unwrap();
    assert_eq!(s.history.undo.len(), undo + 1);
    let a = &r["scenes"][0];
    let b = &r["scenes"][1];
    assert_eq!(a["duration"], json!(Tick::from_seconds_f64(3.0).0), "{r}");
    assert_eq!(b["start"], a["duration"]);
    assert_eq!(clip(&s, &a["narrationClip"]).duration, Tick::from_seconds_f64(2.0));
    assert_eq!(clip(&s, &b["graphicClip"]).duration, Tick::from_seconds_f64(3.0));
    assert!(!a["captions"].as_array().unwrap().is_empty());
    let g = clip(&s, &a["graphicClip"]);
    let shown = g.effects.iter().filter(|e| e.params.get("opacity").is_some_and(|p| p.keyframes.len() == 3)).count();
    assert_eq!(shown, 1, "the revealed layer fades in at its cue");
    // nothing the list wrote counts as a change made by hand
    assert!(g.effects.iter().all(|e| crate::graphic_merge::manual_of(&g, cfa4_project::gtemplate::layer_uid(e)).is_empty()));
    assert!(s.execute("explainer.build", json!({"script": list})).is_err(), "a second build of the same video");

    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(clips(&s), 0);
    assert!(s.project.explainers.is_empty());
}

fn title_layer(s: &Session) -> String {
    let t = crate::graphic_templates::find_template(s, TEMPLATE).unwrap().template;
    let (layers, _) = t.instantiate((1920, 1080));
    cfa4_project::graphic::layer_display_name(layers.iter().find(|e| cfa4_project::graphic::is_layer(e)).unwrap(), 0)
}

#[test]
fn an_update_speaks_the_changed_scene_again_and_moves_the_later_ones() {
    let mut s = session("update");
    speak(&s, "One.", 2, &[]);
    speak(&s, "Two.", 2, &[]);
    speak(&s, "Three.", 2, &[]);
    speak(&s, "One, longer.", 5, &[]);
    speak(&s, "Four.", 1, &[]);
    let list = |scenes: Vec<Value>| json!({"version": 1, "captions": true, "scenes": scenes});
    let r = s.execute("explainer.build", json!({"script": list(vec![scene("a", "One."), scene("b", "Two."), scene("c", "Three.")]), "time": 0})).unwrap();
    let b_graphic = r["scenes"][1]["graphicClip"].clone();
    let new = list(vec![scene("a", "One, longer."), scene("b", "Two."), scene("d", "Four.")]);
    let dry = s.execute("explainer.update", json!({"script": new, "dryRun": true})).unwrap();
    assert_eq!(dry["scenes"][0]["action"], "speak");
    assert_eq!(dry["scenes"][2]["action"], "new");
    let undo = s.history.undo.len();
    let r = s.execute("explainer.update", json!({"script": new})).unwrap();
    assert_eq!(s.history.undo.len(), undo + 1);
    let at = |k: usize| r["scenes"][k]["start"].as_i64().unwrap();
    let sec = |x: f64| Tick::from_seconds_f64(x).0;
    assert_eq!([at(0), at(1), at(2)], [0, sec(5.0), sec(7.0)], "{r}");
    assert_eq!(r["scenes"][1]["graphicClip"], b_graphic, "an unchanged scene keeps its clips");
    assert_eq!(clips(&s), 6, "the removed scene is gone");
    let q = s.active_sequence().unwrap();
    let captions: Vec<i64> = q.caption_tracks.iter().flat_map(|t| t.captions.iter().map(|c| c.start.0)).collect();
    assert_eq!(q.caption_tracks.len(), 1);
    assert_eq!(captions, [0, sec(5.0), sec(7.0)]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(clips(&s), 6);
    assert_eq!(s.project.explainers[0].scenes.len(), 3);
}

#[test]
fn a_bad_list_changes_nothing() {
    let mut s = session("bad");
    speak(&s, "One.", 1, &[]);
    let ok = scene("a", "One.");
    let with = |k: &str, v: Value| {
        let mut sc = ok.clone();
        sc[k] = v;
        json!({"version": 1, "scenes": [sc]})
    };
    let undo = s.history.undo.len();
    for list in [
        json!({"version": 2, "scenes": [ok]}),
        json!({"version": 1, "scenes": []}),
        json!({"version": 1, "scenes": [ok, ok]}),
        json!({"version": 1, "surprise": 1, "scenes": [ok]}),
        json!({"version": 1, "videoTrack": "V99", "scenes": [ok]}),
        with("template", json!("no such template")),
        with("values", json!({"nope": 1})),
        with("reveal", json!([{"layer": "nope", "cue": "x"}])),
        with("tailSeconds", json!(11.0)),
        with("transition", json!({"recipe": "cross"})),
        with("narration", json!("[cue a] x [cue a]")),
    ] {
        assert!(s.execute("explainer.build", json!({"script": list})).is_err(), "{list}");
    }
    assert!(s.execute("explainer.build", json!({})).is_err());
    assert!(s.execute("explainer.update", json!({"script": {"version": 1, "scenes": [ok]}})).is_err());
    assert_eq!((clips(&s), s.history.undo.len()), (0, undo));
}

#[test]
fn a_transition_joins_the_scene_to_the_one_before() {
    let mut s = session("transition");
    speak(&s, "One.", 2, &[]);
    speak(&s, "Two.", 2, &[]);
    let mut b = scene("b", "Two.");
    b["transition"] = json!({"recipe": "cross"});
    let r = s.execute("explainer.build", json!({"script": {"version": 1, "scenes": [scene("a", "One."), b]}, "time": 0})).unwrap();
    assert!(s.project.explainers[0].scenes[0].transition_lead > Tick::ZERO, "{r}");
}

#[test]
fn an_update_keeps_what_was_changed_by_hand() {
    let mut s = session("manual");
    speak(&s, "One.", 2, &[]);
    let list = |name: &str, role: &str| {
        let mut sc = scene("a", "One.");
        sc["values"] = json!({"name": name, "role": role});
        json!({"version": 1, "scenes": [sc]})
    };
    let r = s.execute("explainer.build", json!({"script": list("Ann", "Writer"), "time": 0})).unwrap();
    let graphic = r["scenes"][0]["graphicClip"].clone();
    s.execute("graphics.template.set", json!({"clip": graphic, "values": {"name": "Mine"}})).unwrap();
    let r = s.execute("explainer.update", json!({"script": list("Bea", "Editor")})).unwrap();
    assert_eq!(r["scenes"][0]["warnings"].as_array().unwrap().len(), 1, "{r}");
    let text = serde_json::to_string(&clip(&s, &graphic).effects).unwrap();
    assert!(text.contains("Mine") && text.contains("Editor") && !text.contains("Bea"), "{text}");
}

#[test]
fn a_build_reveals_a_step_of_an_explainer_template_at_its_cue() {
    let mut s = session("step");
    speak(&s, "One [cue two] two.", 2, &[("two", 1)]);
    let mut first = scene("a", "One [cue two] two.");
    first["template"] = json!("builtin:explain-process");
    first["values"] = json!({"step_2": "Second"});
    first["reveal"] = json!([{"layer": "Step 2", "cue": "two"}]);
    let r = s.execute("explainer.build", json!({"script": {"version": 1, "scenes": [first]}, "time": 0})).unwrap();
    let g = clip(&s, &r["scenes"][0]["graphicClip"]);
    let shown: Vec<_> = g.effects.iter().filter(|e| e.params.get("opacity").is_some_and(|p| !p.keyframes.is_empty())).collect();
    assert_eq!(shown.len(), 1, "one layer fades in");
    assert_eq!(cfa4_project::graphic::layer_display_name(shown[0], 0), "Step 2");
    assert_eq!(shown[0].effect, cfa4_project::graphic::GROUP_LAYER, "the group, so its arrow comes with it");
}

#[test]
fn the_same_list_and_voice_give_the_same_timeline() {
    let timeline = || {
        let mut s = session("same");
        speak(&s, "One [cue go] two.", 2, &[("go", 1)]);
        speak(&s, "Three.", 3, &[]);
        let list = json!({"version": 1, "captions": true, "scenes": [scene("a", "One [cue go] two."), scene("b", "Three.")]});
        s.execute("explainer.build", json!({"script": list, "time": 0})).unwrap();
        let q = s.active_sequence().unwrap();
        let clips: Vec<(Tick, Tick)> = q.all_tracks().flat_map(|t| t.items.iter().map(|i| (i.start, i.duration))).collect();
        let captions: Vec<(Tick, Tick, String)> = q.caption_tracks.iter().flat_map(|t| t.captions.iter().map(|c| (c.start, c.end(), c.text.clone()))).collect();
        assert!(!clips.is_empty() && !captions.is_empty());
        (clips, captions)
    };
    assert_eq!(timeline(), timeline());
}

#[test]
fn an_oversized_broken_or_wrongly_cued_list_changes_nothing() {
    let mut s = session("hostile");
    speak(&s, "One.", 1, &[]);
    let undo = s.history.undo.len();
    let many: Vec<Value> = (0..=crate::explainer::MAX_SCENES).map(|i| scene(&format!("s{i}"), "One.")).collect();
    assert!(s.execute("explainer.build", json!({"script": {"version": 1, "scenes": many}})).is_err(), "too many scenes");
    let huge = scene("a", &"x".repeat(crate::explainer::MAX_SCRIPT_BYTES));
    assert!(s.execute("explainer.build", json!({"script": {"version": 1, "scenes": [huge]}})).is_err(), "over 4 MiB");
    let mut cued = scene("a", "One.");
    cued["reveal"] = json!([{"layer": title_layer(&s), "cue": "missing"}]);
    let e = s.execute("explainer.build", json!({"script": {"version": 1, "scenes": [cued]}})).unwrap_err();
    assert!(e.to_string().contains("no time for the cue"), "{e}");
    let path = std::env::temp_dir().join(format!("cfa4-explainer-broken-{}.json", std::process::id()));
    std::fs::write(&path, b"{\"version\": 1, \"scenes\": [").unwrap();
    assert!(s.execute("explainer.build", json!({"path": path})).is_err(), "broken JSON");
    let _ = std::fs::remove_file(&path);
    assert_eq!((clips(&s), s.history.undo.len()), (0, undo));
}

#[test]
fn a_cancelled_build_changes_nothing_until_the_cancel_is_answered() {
    let mut s = session("cancel");
    speak(&s, "One.", 1, &[]);
    let list = json!({"version": 1, "scenes": [scene("a", "One.")]});
    let undo = s.history.undo.len();
    s.explainer_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let e = s.execute("explainer.build", json!({"script": list})).unwrap_err();
    assert!(e.to_string().contains("cancelled"), "{e}");
    assert_eq!((clips(&s), s.history.undo.len()), (0, undo));
    s.execute("explainer.cancel", json!({})).unwrap();
    s.execute("explainer.build", json!({"script": list})).unwrap();
    assert!(clips(&s) > 0);
}

#[test]
fn a_build_speaks_each_scene_once_however_many_scenes_there_are() {
    let mut s = session("once");
    let scenes: Vec<Value> = (0..9).map(|i| scene(&format!("s{i}"), &format!("Scene number {i}."))).collect();
    let before = crate::narration::RENDERS.with(std::cell::Cell::get);
    s.execute("explainer.build", json!({"script": {"version": 1, "scenes": scenes}})).unwrap();
    assert_eq!(crate::narration::RENDERS.with(std::cell::Cell::get) - before, 9);
}
