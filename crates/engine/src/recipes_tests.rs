//! F5: the `recipe.*` commands: load, search, details, preview curves and apply (native keyframes,
//! one undo step, nothing changes when a request is refused).

use cfa4_project::{ClipId, Interpolation, ParamValue, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;

const SEC: i64 = cfa4_time::TICKS_PER_SECOND;

fn rise() -> Value {
    json!({
        "schema_version": 1, "id": "soft-title-rise", "name": "Soft title rise", "category": "typography",
        "summary": "A title rises into place while it fades in.", "tags": ["title", "rise"], "duration": 2 * SEC,
        "parameters": [{ "name": "distance", "label": "Rise distance", "kind": { "type": "number", "min": 0.0, "max": 500.0, "default": 80.0 } }],
        "steps": [
            { "target": "title", "start": 0, "duration": SEC, "property": "position_y",
              "keys": [ { "at": 0, "value": { "param": "distance" } }, { "at": SEC, "value": 0.0, "easing": "ease_out" } ] },
            { "target": "title", "start": 0, "duration": SEC, "property": "opacity",
              "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "ease_in" } ] },
            { "target": "title", "start": 0, "duration": SEC, "property": "scale_x",
              "keys": [ { "at": 0, "value": 0.5 }, { "at": SEC, "value": 1.0, "easing": "hold" } ] }
        ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn pop() -> Value {
    json!({
        "schema_version": 1, "id": "blur-in", "name": "Blur in", "category": "effects",
        "summary": "Two slots: the first blurs in, the second rotates.", "tags": ["blur"], "duration": SEC,
        "steps": [
            { "target": "a", "start": 0, "duration": SEC, "property": "blur", "keys": [ { "at": 0, "value": 40.0 }, { "at": SEC, "value": 0.0, "easing": "ease_in_out" } ] },
            { "target": "b", "start": 0, "duration": SEC, "property": "rotation", "keys": [ { "at": 0, "value": -10.0 }, { "at": SEC, "value": 0.0 } ] }
        ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn library() -> (Session, std::path::PathBuf) {
    let dir = tmp_dir("recipes");
    std::fs::write(dir.join("rise.json"), serde_json::to_vec(&rise()).unwrap()).unwrap();
    std::fs::write(dir.join("blur-in.json"), serde_json::to_vec(&pop()).unwrap()).unwrap();
    std::fs::write(dir.join("broken.json"), b"{ not json").unwrap();
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let r = s.execute("recipe.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    assert_eq!(r["accepted"], json!(2), "{r}");
    assert_eq!(r["rejected"].as_array().unwrap().len(), 1, "a broken file is reported, the rest loads: {r}");
    (s, dir)
}

fn clips(s: &Session, n: usize) -> Vec<u64> {
    s.active_sequence().unwrap().video_tracks[0].items.iter().take(n).map(|i| i.id.0).collect()
}

fn clip(s: &Session, id: u64) -> TrackItem {
    s.active_sequence().unwrap().find_item(ClipId(id)).unwrap().1.clone()
}

fn param(s: &Session, id: u64, effect: &str, name: &str) -> cfa4_project::Param {
    clip(s, id).effects.iter().find(|e| e.effect == effect).unwrap().params.get(name).unwrap().clone()
}

#[test]
fn search_lists_filters_and_counts() {
    let (mut s, _d) = library();
    let all = s.execute("recipe.search", json!({})).unwrap();
    assert_eq!(all["recipes"].as_array().unwrap().len(), 2, "{all}");
    assert_eq!(all["recipes"][0]["name"], json!("Blur in"), "an empty query lists by name: {all}");
    assert_eq!(all["categories"]["typography"], json!(1));
    let q = s.execute("recipe.search", json!({"query": "title"})).unwrap();
    assert_eq!(q["recipes"].as_array().unwrap().len(), 1, "{q}");
    let c = s.execute("recipe.search", json!({"category": "effects"})).unwrap();
    assert_eq!(c["recipes"][0]["id"], json!("blur-in"));
    let t = s.execute("recipe.search", json!({"tag": "RISE"})).unwrap();
    assert_eq!(t["recipes"][0]["id"], json!("soft-title-rise"));
    assert!(s.execute("recipe.search", json!({"category": "nonsense"})).is_err());
    assert_eq!(s.execute("recipe.search", json!({"query": "zzzz"})).unwrap()["recipes"].as_array().unwrap().len(), 0);
}

#[test]
fn a_failed_load_keeps_the_previous_library() {
    let (mut s, d) = library();
    assert!(s.execute("recipe.loadDir", json!({"path": d.join("missing").to_string_lossy()})).is_err());
    assert_eq!(s.execute("recipe.search", json!({})).unwrap()["recipes"].as_array().unwrap().len(), 2);
}

#[test]
fn details_name_the_slots_and_parameters() {
    let (mut s, _d) = library();
    let g = s.execute("recipe.get", json!({"recipe": "soft-title-rise"})).unwrap();
    assert_eq!(g["slots"], json!(["title"]));
    assert_eq!(g["recipe"]["parameters"][0]["name"], json!("distance"));
    assert!(s.execute("recipe.get", json!({"recipe": "nope"})).is_err());
}

#[test]
fn curves_follow_the_native_evaluation_and_the_parameters() {
    let (mut s, _d) = library();
    let c = s.execute("recipe.curves", json!({"recipe": "soft-title-rise", "samples": 5})).unwrap();
    let tracks = c["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 3, "{c}");
    let y = tracks.iter().find(|t| t["property"] == json!("position_y")).unwrap();
    assert_eq!(y["points"][0][1], json!(80.0), "{y}");
    // the step ends at 1 s: the last of 5 samples over 2 s is past it and holds the end value
    assert_eq!(y["points"][4][1], json!(0.0), "{y}");
    let o = tracks.iter().find(|t| t["property"] == json!("opacity")).unwrap();
    assert_eq!(o["unit"], json!("%"));
    assert_eq!(o["max"], json!(100.0), "opacity is shown in percent: {o}");
    let c2 = s.execute("recipe.curves", json!({"recipe": "soft-title-rise", "params": {"distance": 200}, "samples": 5})).unwrap();
    assert_eq!(c2["tracks"][0]["points"][0][1], json!(200.0), "{c2}");
    // a value outside its range, an unknown parameter and a bad sample count are refused
    assert!(s.execute("recipe.curves", json!({"recipe": "soft-title-rise", "params": {"distance": 501}})).is_err());
    assert!(s.execute("recipe.curves", json!({"recipe": "soft-title-rise", "params": {"nope": 1}})).is_err());
    assert!(s.execute("recipe.curves", json!({"recipe": "soft-title-rise", "samples": 1})).is_err());
}

#[test]
fn apply_writes_native_keyframes_in_one_undo_step() {
    let (mut s, _d) = library();
    let id = clips(&s, 1)[0];
    let start = clip(&s, id).start;
    let steps_before = s.history.undo.len();
    let before = s.project.clone();
    let r = s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id]})).unwrap();
    assert_eq!(r["applied"][0]["clip"], json!(id), "{r}");
    assert_eq!(s.history.undo.len(), steps_before + 1, "one undo step");

    let pos = param(&s, id, "motion", "position");
    assert_eq!(pos.keyframes.len(), 2);
    let ParamValue::Vec2(a) = pos.keyframes[0].value.clone() else { panic!("a point") };
    let ParamValue::Vec2(b) = pos.keyframes[1].value.clone() else { panic!("a point") };
    assert_eq!(a.y, 80.0);
    assert_eq!(b.y, 0.0);
    assert!(a.x.is_finite() && (a.x - b.x).abs() < 1e-9, "the x axis keeps one value (the frame centre)");
    // ease_out arriving at the second key: that key gets EaseIn, the first stays linear
    assert_eq!(pos.keyframes[0].interp, Interpolation::Linear);
    assert_eq!(pos.keyframes[1].interp, Interpolation::EaseIn);
    // key times are the clip start plus the step times, in media time
    let it = clip(&s, id);
    assert_eq!(pos.keyframes[0].time, it.source_time_at(start));
    assert_eq!(pos.keyframes[1].time, it.source_time_at(cfa4_time::Tick(start.0 + SEC)));

    // opacity: recipe 0..1 → 0..100 %, ease_in = slow start = the leaving key eases out
    let op = param(&s, id, "opacity", "opacity");
    assert_eq!(op.keyframes.iter().map(|k| k.value.as_f64().unwrap()).collect::<Vec<_>>(), vec![0.0, 100.0]);
    assert_eq!(op.keyframes[0].interp, Interpolation::EaseOut);
    // scale_x → scale_width (×100) with uniform scale off; hold on the first key
    let sw = param(&s, id, "motion", "scale_width");
    assert_eq!(sw.keyframes[0].value.as_f64(), Some(50.0));
    assert_eq!(sw.keyframes[0].interp, Interpolation::Hold);
    assert_eq!(param(&s, id, "motion", "uniform_scale").value, ParamValue::Bool(false));

    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(*s.project, *before, "undo restores the project exactly");
}

#[test]
fn apply_follows_the_parameters_and_the_time() {
    let (mut s, _d) = library();
    let id = clips(&s, 1)[0];
    let at = clip(&s, id).start.0 + 3 * SEC;
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id], "params": {"distance": 120}, "time": at})).unwrap();
    let pos = param(&s, id, "motion", "position");
    let it = clip(&s, id);
    assert_eq!(pos.keyframes[0].time, it.source_time_at(cfa4_time::Tick(at)));
    let ParamValue::Vec2(a) = pos.keyframes[0].value.clone() else { panic!("a point") };
    assert_eq!(a.y, 120.0);
}

#[test]
fn two_slots_need_two_clips_or_a_binding() {
    let (mut s, _d) = library();
    let ids = clips(&s, 2);
    assert!(ids.len() == 2);
    let before = s.project.clone();
    let e = s.execute("recipe.apply", json!({"recipe": "blur-in", "clips": [ids[0]]})).unwrap_err().to_string();
    assert!(e.contains("slots"), "{e}");
    assert!(std::sync::Arc::ptr_eq(&before, &s.project), "a refused apply changes nothing");
    s.execute("recipe.apply", json!({"recipe": "blur-in", "clips": ids})).unwrap();
    let blur = param(&s, ids[0], "gaussian_blur", "blurriness");
    assert_eq!(blur.keyframes.len(), 2);
    // ease_in_out: the first key eases out, the second eases in
    assert_eq!(blur.keyframes[0].interp, Interpolation::EaseOut);
    assert_eq!(blur.keyframes[1].interp, Interpolation::EaseIn);
    assert_eq!(param(&s, ids[1], "motion", "rotation").keyframes.len(), 2);
    // `bind` swaps them
    s.execute("recipe.apply", json!({"recipe": "blur-in", "clips": ids, "bind": {"a": ids[1], "b": ids[0]}})).unwrap();
    assert_eq!(param(&s, ids[1], "gaussian_blur", "blurriness").keyframes.len(), 2);
    assert!(s.execute("recipe.apply", json!({"recipe": "blur-in", "bind": {"a": ids[1]}, "clips": ids})).is_err());
    assert!(s.execute("recipe.apply", json!({"recipe": "blur-in", "bind": {"a": ids[1], "b": ids[0], "c": ids[0]}, "clips": ids})).is_err());
}

#[test]
fn refused_applies_change_nothing() {
    let (mut s, _d) = library();
    let id = clips(&s, 1)[0];
    let before = s.project.clone();
    for p in [
        json!({"recipe": "soft-title-rise"}),
        json!({"recipe": "soft-title-rise", "clips": [999_999]}),
        json!({"recipe": "nope", "clips": [id]}),
        json!({"recipe": "soft-title-rise", "clips": [id], "params": {"distance": -1}}),
        json!({"recipe": "soft-title-rise", "clips": [id], "params": 3}),
    ] {
        s.state.selection.clear();
        assert!(s.execute("recipe.apply", p.clone()).is_err(), "{p}");
    }
    assert!(std::sync::Arc::ptr_eq(&before, &s.project));
}

#[test]
fn applying_twice_needs_replace_and_then_replaces_not_adds() {
    let (mut s, _d) = library();
    let id = clips(&s, 1)[0];
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id]})).unwrap();
    let before = s.project.clone();
    // J-1: the clip's own keyframes inside the recipe's range are protected
    let e = s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id]})).unwrap_err().to_string();
    assert!(e.contains("replace"), "{e}");
    assert_eq!(s.project, before, "a refused apply changes nothing");
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id], "replace": true})).unwrap();
    assert_eq!(param(&s, id, "motion", "position").keyframes.len(), 2);
    assert_eq!(param(&s, id, "opacity", "opacity").keyframes.len(), 2);
    assert!(s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id], "replace": "yes"})).is_err());
}

#[test]
fn keyframes_outside_the_recipe_range_stay() {
    let (mut s, _d) = library();
    let id = clips(&s, 1)[0];
    // the recipe covers 0..1 s of the clip; a key at 5 s is the user's own
    let t0 = clip(&s, id).start;
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id], "time": t0.0 + 5 * SEC})).unwrap();
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id], "time": t0.0})).unwrap();
    assert_eq!(param(&s, id, "opacity", "opacity").keyframes.len(), 4, "the two ranges do not touch: both stay");
}

#[test]
fn a_saved_project_keeps_the_recipe_keyframes() {
    let (mut s, d) = library();
    let id = clips(&s, 1)[0];
    s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [id]})).unwrap();
    let path = d.join("p.fcproj");
    s.execute("file.saveAs", json!({"path": path.to_string_lossy()})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path.to_string_lossy()})).unwrap();
    assert_eq!(param(&t, id, "motion", "position"), param(&s, id, "motion", "position"));
}

#[test]
fn a_source_text_previews_like_an_import_and_is_stored_nowhere() {
    let (mut s, _d) = library();
    let text = serde_json::to_string(&pop()).unwrap().replace("blur-in", "my-draft");
    let c = s.execute("recipe.curves", json!({"source": text, "samples": 4})).unwrap();
    assert_eq!(c["id"], json!("my-draft"));
    assert_eq!(c["tracks"].as_array().unwrap().len(), 2, "{c}");
    assert_eq!(s.execute("recipe.search", json!({})).unwrap()["total"], json!(2), "the library is untouched");
    // the same checks as an import: bad JSON and a rule break come back as errors with their code
    let e = s.execute("recipe.curves", json!({"source": "{ nope"})).unwrap_err().to_string();
    assert!(e.contains("RECIPE_"), "{e}");
    let mut bad = pop();
    bad["steps"][0]["keys"][0]["value"] = json!(9999.0);
    assert!(s.execute("recipe.curves", json!({"source": serde_json::to_string(&bad).unwrap()})).is_err());
    assert!(s.execute("recipe.curves", json!({"source": 5})).is_err());
}

// ---------- F6a: transition recipes ----------

fn dip() -> Value {
    json!({
        "schema_version": 1, "id": "dip-fade", "name": "Dip fade", "category": "transition",
        "summary": "The outgoing clip fades out, the incoming one fades in.", "tags": ["fade", "dip"], "duration": SEC,
        "steps": [
            { "target": "from", "start": 0, "duration": SEC, "property": "opacity", "keys": [ { "at": 0, "value": 1.0 }, { "at": SEC, "value": 0.0, "easing": "ease_in_out" } ] },
            { "target": "to", "start": 0, "duration": SEC, "property": "opacity", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "ease_in_out" } ] }
        ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn transition_library() -> (Session, Vec<u64>) {
    let (mut s, d) = library();
    std::fs::write(d.join("dip.json"), serde_json::to_vec(&dip()).unwrap()).unwrap();
    s.execute("recipe.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    let c = clips(&s, 2);
    let (a, b) = (clip(&s, c[0]), clip(&s, c[1]));
    assert_eq!(a.end(), b.start, "the demo clips touch");
    (s, c)
}

#[test]
fn a_transition_recipe_is_cut_to_what_each_clip_shows() {
    let (mut s, c) = transition_library();
    let cut = clip(&s, c[0]).end();
    let r = s.execute("recipe.applyTransition", json!({"recipe": "dip-fade", "from": c[0], "to": c[1]})).unwrap();
    assert_eq!(r["origin"], json!(cut.0 - SEC / 2), "centred on the cut: {r}");
    let (pa, pb) = (param(&s, c[0], "opacity", "opacity"), param(&s, c[1], "opacity", "opacity"));
    // the outgoing clip keeps the first half of the fade and ends at the cut, half way down
    let last = pa.keyframes.last().unwrap();
    assert_eq!(last.time.0, clip(&s, c[0]).source_time_at(cut).0);
    assert!((pa.f64_at(last.time) - 50.0).abs() < 1.0, "half way at the cut: {}", pa.f64_at(last.time));
    assert_eq!(pa.keyframes.len(), 2, "{:?}", pa.keyframes);
    // the incoming clip starts half way up and ends at the full value
    assert_eq!(pb.keyframes.len(), 2, "{:?}", pb.keyframes);
    assert!((pb.f64_at(pb.keyframes[0].time) - 50.0).abs() < 1.0);
    assert!((pb.f64_at(pb.keyframes[1].time) - 100.0).abs() < 1e-9);
    // one undo step
    s.execute("edit.undo", json!({})).unwrap();
    assert!(param(&s, c[0], "opacity", "opacity").keyframes.is_empty());
    assert!(param(&s, c[1], "opacity", "opacity").keyframes.is_empty());
}

#[test]
fn a_transition_can_start_or_end_at_the_cut() {
    let (mut s, c) = transition_library();
    let cut = clip(&s, c[0]).end();
    let r = s.execute("recipe.applyTransition", json!({"recipe": "dip-fade", "from": c[0], "to": c[1], "align": "start"})).unwrap();
    assert_eq!(r["origin"], json!(cut.0));
    // starting at the cut, the outgoing clip shows none of the fade: nothing is written to it
    assert!(param(&s, c[0], "opacity", "opacity").keyframes.is_empty());
    s.execute("edit.undo", json!({})).unwrap();
    let r = s.execute("recipe.applyTransition", json!({"recipe": "dip-fade", "from": c[0], "to": c[1], "align": "end"})).unwrap();
    assert_eq!(r["origin"], json!(cut.0 - SEC));
    assert_eq!(param(&s, c[0], "opacity", "opacity").keyframes.len(), 2, "the whole fade-out lies in the outgoing clip");
    assert!(param(&s, c[1], "opacity", "opacity").keyframes.is_empty(), "and none of the fade-in in the incoming one");
}

#[test]
fn refused_transitions_change_nothing() {
    let (mut s, c) = transition_library();
    let before = s.project.clone();
    let mut bad = |p: Value| s.execute("recipe.applyTransition", p).is_err();
    assert!(bad(json!({"recipe": "blur-in", "from": c[0], "to": c[1]})), "an effects recipe is not a transition");
    assert!(bad(json!({"recipe": "dip-fade", "from": c[0]})), "needs both clips");
    assert!(bad(json!({"recipe": "dip-fade"})), "no selection, no clips");
    assert!(bad(json!({"recipe": "dip-fade", "from": c[0], "to": c[0]})));
    assert!(bad(json!({"recipe": "dip-fade", "from": c[1], "to": c[0]})), "the incoming clip must come after");
    assert!(bad(json!({"recipe": "dip-fade", "from": c[0], "to": c[1], "align": "left"})));
    assert!(bad(json!({"recipe": "dip-fade", "from": 999_999, "to": c[1]})));
    assert!(bad(json!({"recipe": "nothing", "from": c[0], "to": c[1]})));
    assert_eq!(s.project, before, "a refused request leaves the project as it was");
}

#[test]
fn every_shipped_transition_loads_and_applies() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("recipes/transitions");
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let r = s.execute("recipe.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    assert_eq!(r["rejected"].as_array().unwrap().len(), 0, "{r}");
    let list = s.execute("recipe.search", json!({"category": "transition"})).unwrap();
    let ids: Vec<String> = list["recipes"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids.len(), 6, "{ids:?}");
    let c = clips(&s, 2);
    for id in ids {
        let r = s.execute("recipe.applyTransition", json!({"recipe": id, "from": c[0], "to": c[1]})).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!r["applied"].as_array().unwrap().is_empty(), "{id}: {r}");
        s.execute("edit.undo", json!({})).unwrap();
    }
}

/// F6b: the shipped typography recipes are own work (no new font file), load without a rejection and
/// apply to a clip as native keyframes in one undo step.
#[test]
fn every_shipped_typography_recipe_loads_and_applies() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("recipes/typography");
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let r = s.execute("recipe.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    assert_eq!(r["rejected"].as_array().unwrap().len(), 0, "{r}");
    let list = s.execute("recipe.search", json!({"category": "typography"})).unwrap();
    let ids: Vec<String> = list["recipes"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids.len(), 9, "{ids:?}");
    let c = clips(&s, 1);
    let before = s.project.clone();
    for id in ids {
        let r = s.execute("recipe.apply", json!({"recipe": id, "clips": [c[0]]})).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!r["applied"].as_array().unwrap().is_empty(), "{id}: {r}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.project, before, "{id}: one undo step takes it all back");
    }
}

#[test]
fn a_transition_takes_the_two_selected_clips_in_time_order() {
    let (mut s, c) = transition_library();
    s.state.selection = vec![ClipId(c[1]), ClipId(c[0])];
    let r = s.execute("recipe.applyTransition", json!({"recipe": "dip-fade"})).unwrap();
    let applied = r["applied"].as_array().unwrap();
    assert_eq!(applied.iter().find(|a| a["slot"] == "from").unwrap()["clip"], json!(c[0]), "{r}");
    s.state.selection = vec![ClipId(c[0])];
    assert!(s.execute("recipe.applyTransition", json!({"recipe": "dip-fade"})).is_err(), "one clip is not an edit");
}

// ---------- schema 2 (J-4, J-6) ----------

fn recipe_of(id: &str, steps: Value) -> Value {
    json!({
        "schema_version": 2, "id": id, "name": id, "category": "effects", "summary": "A test recipe.", "tags": ["test"], "duration": SEC,
        "steps": steps,
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn session_with(recipes: Vec<Value>) -> (Session, Vec<u64>) {
    let dir = tmp_dir("recipes-v2");
    for r in &recipes {
        std::fs::write(dir.join(format!("{}.json", r["id"].as_str().unwrap_or("x"))), serde_json::to_vec(r).unwrap()).unwrap();
    }
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let r = s.execute("recipe.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    assert_eq!(r["accepted"], json!(recipes.len()), "{r}");
    let c = clips(&s, 2);
    (s, c)
}

#[test]
fn preset_easings_become_the_native_presets_of_the_leaving_key() {
    use cfa4_project::Interpolation as I;
    let table = [("sine", I::Sine), ("expo", I::Expo), ("circ", I::Circ), ("back", I::Overshoot), ("elastic", I::Elastic), ("bounce", I::Bounce)];
    for (name, native) in table {
        let step = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "opacity",
                            "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": name } ] }]);
        let (mut s, c) = session_with(vec![recipe_of("pre", step)]);
        s.execute("recipe.apply", json!({"recipe": "pre", "clips": [c[0]]})).unwrap();
        let p = param(&s, c[0], "opacity", "opacity");
        assert_eq!(p.keyframes[0].interp, native, "{name}");
        assert_eq!(p.keyframes.len(), 2);
        // the native curve really moves: half way through is not half the value for a shaped curve
        let quarter = Tick(p.keyframes[0].time.0 + (p.keyframes[1].time.0 - p.keyframes[0].time.0) / 4);
        assert!((p.f64_at(quarter) - 25.0).abs() > 1e-3, "{name}: {}", p.f64_at(quarter));
    }
}

#[test]
fn custom_handles_reach_the_native_keyframes() {
    let step = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "opacity",
                        "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "ease_in_out", "influence": [0.7, 0.2] } ] }]);
    let (mut s, c) = session_with(vec![recipe_of("infl", step)]);
    s.execute("recipe.apply", json!({"recipe": "infl", "clips": [c[0]]})).unwrap();
    let p = param(&s, c[0], "opacity", "opacity");
    assert_eq!((p.keyframes[0].out_influence, p.keyframes[1].in_influence), (0.7, 0.2));
    // ease in and out: the first key leaves slowly, the last arrives slowly (native EaseOut / EaseIn evaluate as a bezier)
    assert_eq!((p.keyframes[0].interp, p.keyframes[1].interp), (cfa4_project::Interpolation::EaseOut, cfa4_project::Interpolation::EaseIn));
    // the curve differs from the default ease (handles one third)
    let step2 = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "opacity",
                         "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "ease_in_out" } ] }]);
    let (mut s2, c2) = session_with(vec![recipe_of("plain", step2)]);
    s2.execute("recipe.apply", json!({"recipe": "plain", "clips": [c2[0]]})).unwrap();
    let q = param(&s2, c2[0], "opacity", "opacity");
    let at = Tick(p.keyframes[0].time.0 + SEC / 4);
    assert!((p.f64_at(at) - q.f64_at(at)).abs() > 1.0, "{} vs {}", p.f64_at(at), q.f64_at(at));
}

#[test]
fn a_cubic_bezier_key_becomes_a_native_curve_keyframe() {
    let step = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "opacity",
                        "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "cubic_bezier", "curve": [0.2, 1.5, 0.4, 1.0] } ] }]);
    let mut rec = recipe_of("bez", step);
    rec["schema_version"] = json!(3);
    let (mut s, c) = session_with(vec![rec]);
    s.execute("recipe.apply", json!({"recipe": "bez", "clips": [c[0]]})).unwrap();
    let p = param(&s, c[0], "opacity", "opacity");
    assert_eq!(p.keyframes[0].interp, cfa4_project::Interpolation::Curve { y1: 1500, y2: 1000 });
    assert!((p.keyframes[0].out_influence - 0.2).abs() < 1e-9);
    assert!((p.keyframes[1].in_influence - 0.6).abs() < 1e-9);
    // y1 > 1 overshoots the target somewhere on the way
    let t0 = p.keyframes[0].time.0;
    let peak = (1..100).map(|i| p.f64_at(Tick(t0 + SEC * i / 100))).fold(f64::MIN, f64::max);
    assert!(peak > 1.0, "{peak}");
}

fn first_mask(s: &Session, id: u64) -> cfa4_project::mask::Mask {
    clip(s, id).effects.iter().find(|e| e.effect == "opacity").unwrap().masks.first().unwrap().clone()
}

#[test]
fn a_mask_recipe_draws_a_mask_and_animates_it() {
    let steps = json!([
        { "target": "a", "start": 0, "duration": SEC, "property": "mask_shape", "mask": { "shape": "rect", "center": [500.0, 300.0], "size": [400.0, 200.0] } },
        { "target": "a", "start": 0, "duration": SEC, "property": "mask_feather", "keys": [ { "at": 0, "value": 100.0 }, { "at": SEC, "value": 0.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "mask_opacity", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "mask_expansion", "keys": [ { "at": 0, "value": -50.0 }, { "at": SEC, "value": 0.0 } ] }
    ]);
    let mut rec = recipe_of("masked", steps);
    rec["schema_version"] = json!(3);
    let (mut s, c) = session_with(vec![rec]);
    let out = s.execute("recipe.apply", json!({"recipe": "masked", "clips": [c[0]]})).unwrap();
    assert_eq!(out["applied"][0]["keyframes"], 6);
    let m = first_mask(&s, c[0]);
    assert_eq!(m.feather.keyframes.len(), 2);
    assert!((m.feather.keyframes[0].value.as_f64().unwrap() - 100.0).abs() < 1e-9);
    // opacity 0..1 in the recipe is 0..100 % natively
    assert!((m.opacity.keyframes[1].value.as_f64().unwrap() - 100.0).abs() < 1e-9);
    assert!((m.expansion.keyframes[0].value.as_f64().unwrap() + 50.0).abs() < 1e-9);
    assert_eq!(m.path.value_at(cfa4_time::Tick::ZERO).as_path().map(|p| p.vertices.len()), Some(4));
    // a second apply reuses the mask (it needs `replace` for the keyframes inside the range)
    assert!(s.execute("recipe.apply", json!({"recipe": "masked", "clips": [c[0]]})).is_err());
    s.execute("recipe.apply", json!({"recipe": "masked", "clips": [c[0]], "replace": true})).unwrap();
    assert_eq!(clip(&s, c[0]).effects.iter().find(|e| e.effect == "opacity").unwrap().masks.len(), 1);
}

#[test]
fn animating_a_mask_the_clip_does_not_have_is_refused() {
    let steps = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "mask_feather", "keys": [ { "at": 0, "value": 100.0 }, { "at": SEC, "value": 0.0 } ] }]);
    let mut rec = recipe_of("nomask", steps);
    rec["schema_version"] = json!(3);
    let (mut s, c) = session_with(vec![rec]);
    let e = s.execute("recipe.apply", json!({"recipe": "nomask", "clips": [c[0]]})).unwrap_err();
    assert!(e.to_string().contains("mask_shape"), "{e}");
}

#[test]
fn the_anchor_and_the_shutter_angle_are_native_parameters() {
    let steps = json!([
        { "target": "a", "start": 0, "duration": SEC, "property": "anchor_x", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 200.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "anchor_y", "keys": [ { "at": 0, "value": 10.0 }, { "at": SEC, "value": 50.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "shutter_angle", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 270.0 } ] }
    ]);
    let (mut s, c) = session_with(vec![recipe_of("anc", steps)]);
    let r = s.execute("recipe.curves", json!({"recipe": "anc"})).unwrap();
    let units: Vec<(String, String)> =
        r["tracks"].as_array().unwrap().iter().map(|t| (t["property"].as_str().unwrap().into(), t["unit"].as_str().unwrap().into())).collect();
    assert_eq!(units, [("anchor_x".to_string(), "px".to_string()), ("anchor_y".into(), "px".into()), ("shutter_angle".into(), "°".into())]);
    s.execute("recipe.apply", json!({"recipe": "anc", "clips": [c[0]]})).unwrap();
    let a = param(&s, c[0], "motion", "anchor");
    let (first, last) = (a.keyframes.first().unwrap(), a.keyframes.last().unwrap());
    assert_eq!(a.value_at(first.time).as_vec2().map(|v| (v.x, v.y)), Some((0.0, 10.0)));
    assert_eq!(a.value_at(last.time).as_vec2().map(|v| (v.x, v.y)), Some((200.0, 50.0)));
    let sh = param(&s, c[0], "transform", "shutter_angle");
    assert_eq!(sh.keyframes.len(), 2);
    assert!((sh.f64_at(sh.keyframes[1].time) - 270.0).abs() < 1e-9);
    assert_eq!(param(&s, c[0], "transform", "shutter_override").value.as_bool(), Some(true));
    // one undo step takes all of it back
    s.execute("edit.undo", json!({})).unwrap();
    assert!(param(&s, c[0], "motion", "anchor").keyframes.is_empty());
}

#[test]
fn swivel_tilt_and_distance_drive_the_basic_3d_effect() {
    let steps = json!([
        { "target": "a", "start": 0, "duration": SEC, "property": "tilt", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 40.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "swivel", "keys": [ { "at": 0, "value": -20.0 }, { "at": SEC, "value": 20.0 } ] },
        { "target": "a", "start": 0, "duration": SEC, "property": "distance", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 50.0 } ] }
    ]);
    let (mut s, c) = session_with(vec![recipe_of("tilty", steps)]);
    let r = s.execute("recipe.curves", json!({"recipe": "tilty"})).unwrap();
    let units: Vec<String> = r["tracks"].as_array().unwrap().iter().map(|t| t["unit"].as_str().unwrap().into()).collect();
    assert_eq!(units, ["°", "°", "px"]);
    s.execute("recipe.apply", json!({"recipe": "tilty", "clips": [c[0]]})).unwrap();
    let t = param(&s, c[0], "basic_3d", "tilt");
    assert!((t.f64_at(t.keyframes[1].time) - 40.0).abs() < 1e-9);
    let w = param(&s, c[0], "basic_3d", "swivel");
    assert!((w.f64_at(w.keyframes[0].time) + 20.0).abs() < 1e-9);
    assert_eq!(param(&s, c[0], "basic_3d", "distance").keyframes.len(), 2);
    s.execute("edit.undo", json!({})).unwrap();
    // the effect the recipe added goes with it
    assert!(clip(&s, c[0]).effects.iter().all(|e| e.effect != "basic_3d"));
}

#[test]
fn a_position_path_is_baked_into_native_position_keys() {
    let steps = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "position_path",
                         "path": { "points": [[100.0, 100.0], [400.0, 300.0], [700.0, 100.0]], "ease": "linear" } }]);
    let (mut s, c) = session_with(vec![recipe_of("arc", steps)]);
    s.execute("recipe.apply", json!({"recipe": "arc", "clips": [c[0]]})).unwrap();
    let p = param(&s, c[0], "motion", "position");
    assert!(p.keyframes.len() >= 3, "a curve needs more than its two ends: {}", p.keyframes.len());
    let first = p.value_at(p.keyframes.first().unwrap().time).as_vec2().unwrap();
    let last = p.value_at(p.keyframes.last().unwrap().time).as_vec2().unwrap();
    assert!((first.x - 100.0).abs() < 1e-6 && (first.y - 100.0).abs() < 1e-6, "{first:?}");
    assert!((last.x - 700.0).abs() < 1e-6 && (last.y - 100.0).abs() < 1e-6, "{last:?}");
    // it really curves: a key sits well off the straight line between the two ends
    assert!(p.keyframes.iter().any(|k| p.value_at(k.time).as_vec2().is_some_and(|v| (v.y - 100.0).abs() > 20.0)));
    // the same recipe gives the same keys again (determinism, G-8)
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("recipe.apply", json!({"recipe": "arc", "clips": [c[0]]})).unwrap();
    assert_eq!(param(&s, c[0], "motion", "position"), p);
    // the preview shows the two axes
    let r = s.execute("recipe.curves", json!({"recipe": "arc"})).unwrap();
    assert_eq!(r["tracks"].as_array().unwrap().len(), 2);
}

#[test]
fn spline_handles_bend_the_baked_path() {
    let plain = json!([{ "target": "a", "start": 0, "duration": SEC, "property": "position_path",
                         "path": { "points": [[100.0, 100.0], [700.0, 100.0]], "ease": "linear" } }]);
    let mut bent_steps = plain.clone();
    bent_steps[0]["path"]["handles"] = json!([[0.0, 0.0, 0.0, 400.0], [0.0, 400.0, 0.0, 0.0]]);
    let mut bent = recipe_of("bent", bent_steps);
    bent["schema_version"] = json!(3);
    let (mut s, c) = session_with(vec![recipe_of("flat", plain), bent]);
    s.execute("recipe.apply", json!({"recipe": "flat", "clips": [c[0]]})).unwrap();
    let flat = param(&s, c[0], "motion", "position");
    assert!(flat.keyframes.iter().all(|k| flat.value_at(k.time).as_vec2().is_some_and(|v| (v.y - 100.0).abs() < 1e-6)), "a straight path stays straight");
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("recipe.apply", json!({"recipe": "bent", "clips": [c[0]]})).unwrap();
    let b = param(&s, c[0], "motion", "position");
    let (f, l) = (b.value_at(b.keyframes.first().unwrap().time).as_vec2().unwrap(), b.value_at(b.keyframes.last().unwrap().time).as_vec2().unwrap());
    assert!((f.x - 100.0).abs() < 1e-6 && (l.x - 700.0).abs() < 1e-6, "the ends stay put");
    assert!(b.keyframes.iter().any(|k| b.value_at(k.time).as_vec2().is_some_and(|v| v.y > 150.0)), "the handles pull the path off the line");
}

#[test]
fn a_recipe_that_needs_more_than_this_cfa4_has_is_listed_but_not_applied() {
    let mut newer = recipe_of("newer", json!([{ "target": "a", "start": 0, "duration": SEC, "property": "opacity", "keys": [ { "at": 0, "value": 1.0 } ] }]));
    newer["compat"] = json!({ "min_app_version": "99.0.0" });
    let mut lacking = newer.clone();
    lacking["id"] = json!("lacking");
    lacking["name"] = json!("lacking");
    lacking["compat"] = json!({ "requires": ["easing.elastic", "time.travel"] });
    let mut fine = newer.clone();
    fine["id"] = json!("fine");
    fine["name"] = json!("fine");
    fine["compat"] = json!({ "min_app_version": "0.1.0", "requires": ["easing.elastic", "property.position_path"] });
    let (mut s, c) = session_with(vec![newer, lacking, fine]);
    let l = s.execute("recipe.search", json!({})).unwrap();
    let why = |id: &str| l["recipes"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["incompatible"].clone();
    assert!(why("newer").as_str().unwrap().contains("99.0.0"), "{l}");
    assert!(why("lacking").as_str().unwrap().contains("time.travel"), "{l}");
    assert!(why("fine").is_null());
    let before = s.project.clone();
    for id in ["newer", "lacking"] {
        let e = s.execute("recipe.apply", json!({"recipe": id, "clips": [c[0]]})).unwrap_err().to_string();
        assert!(e.contains("cannot be applied"), "{e}");
    }
    assert_eq!(s.project, before, "a refused apply changes nothing");
    s.execute("recipe.apply", json!({"recipe": "fine", "clips": [c[0]]})).unwrap();
}

// ---------- the browser's gaps (J-5) ----------

#[test]
fn search_finds_recipes_by_what_moves_and_what_it_moves() {
    let (mut s, _d) = library();
    // free text reaches the property names and the slot names
    let by_property = s.execute("recipe.search", json!({"query": "rotation"})).unwrap();
    assert_eq!(by_property["recipes"][0]["id"], json!("blur-in"), "{by_property}");
    let by_slot = s.execute("recipe.search", json!({"query": "title"})).unwrap();
    assert_eq!(by_slot["recipes"].as_array().unwrap().len(), 1);
    // the filters: a family, one property, a slot
    let family = s.execute("recipe.search", json!({"property": "position"})).unwrap();
    assert_eq!(family["recipes"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["soft-title-rise"]);
    assert_eq!(s.execute("recipe.search", json!({"property": "position_x"})).unwrap()["recipes"].as_array().unwrap().len(), 0);
    assert_eq!(s.execute("recipe.search", json!({"property": "position_y"})).unwrap()["recipes"].as_array().unwrap().len(), 1);
    let slot = s.execute("recipe.search", json!({"target": "B"})).unwrap();
    assert_eq!(slot["recipes"][0]["id"], json!("blur-in"), "a slot name matches whatever its case: {slot}");
    // every row names its properties and where it comes from
    assert_eq!(family["recipes"][0]["origin"], json!("own"));
    assert_eq!(family["recipes"][0]["properties"], json!(["opacity", "position_y", "scale_x"]));
    // the facets of the whole library, for the filter rows
    assert_eq!(family["origins"], json!({"own": 2}));
    assert_eq!(family["motions"]["position"], json!(1));
    assert_eq!(family["motions"]["blur"], json!(1));
}

#[test]
fn search_filters_by_origin_and_by_a_list_of_ids() {
    let mut mine = rise();
    mine["id"] = json!("my-rise");
    mine["name"] = json!("My rise");
    mine["provenance"] = json!({"origin": "user_made", "author": "István"});
    let dir = tmp_dir("recipes-origin");
    std::fs::write(dir.join("rise.json"), serde_json::to_vec(&rise()).unwrap()).unwrap();
    std::fs::write(dir.join("mine.json"), serde_json::to_vec(&mine).unwrap()).unwrap();
    let mut s = Session::default();
    s.execute("recipe.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    let all = s.execute("recipe.search", json!({})).unwrap();
    assert_eq!(all["recipes"].as_array().unwrap().len(), 2, "{all}");
    assert_eq!(all["origins"], json!({"own": 1, "user_made": 1}));
    let own = s.execute("recipe.search", json!({"origin": "own"})).unwrap();
    assert_eq!(own["recipes"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["soft-title-rise"]);
    let user = s.execute("recipe.search", json!({"origin": "user_made"})).unwrap();
    assert_eq!(user["recipes"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["my-rise"]);
    assert!(s.execute("recipe.search", json!({"origin": "donor"})).is_err(), "an unknown origin is refused");
    // ids: only those; an empty list is none, not all
    let some = s.execute("recipe.search", json!({"ids": ["soft-title-rise"]})).unwrap();
    assert_eq!(some["recipes"].as_array().unwrap().len(), 1);
    assert_eq!(s.execute("recipe.search", json!({"ids": []})).unwrap()["recipes"].as_array().unwrap().len(), 0);
    assert!(s.execute("recipe.search", json!({"ids": "soft-title-rise"})).is_err());
}

// ---------- recipe.save (Source tab → library folder) ----------

fn user_made() -> Value {
    let mut r = pop();
    r["id"] = json!("my-blur");
    r["name"] = json!("My blur");
    r["provenance"] = json!({ "origin": "user_made", "author": "Me" });
    r
}

fn save_args(r: &Value, dir: &std::path::Path) -> Value {
    json!({"source": serde_json::to_string_pretty(r).unwrap(), "dir": dir.to_string_lossy()})
}

#[test]
fn save_files_a_checked_user_recipe_and_it_loads_as_draft() {
    let (mut s, d) = library();
    let out = s.execute("recipe.save", save_args(&user_made(), &d)).unwrap();
    assert_eq!(out["file"], json!("my-blur.json"));
    assert_eq!(out["status"], json!("DRAFT"), "{out}");
    assert!(d.join("my-blur.json").is_file());
    assert!(!d.join(".my-blur.json.tmp").exists(), "no temporary file is left");
    let r = s.execute("recipe.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    assert_eq!(r["accepted"], json!(3), "{r}");
    let u = s.execute("recipe.search", json!({"origin": "user_made"})).unwrap();
    assert_eq!(u["recipes"][0]["id"], json!("my-blur"), "{u}");
}

#[test]
fn save_refuses_bad_text_wrong_origin_and_duplicate_content_and_writes_nothing() {
    let (mut s, d) = library();
    let before = std::fs::read_dir(&d).unwrap().count();
    // not JSON
    assert!(s.execute("recipe.save", json!({"source": "{ nope", "dir": d.to_string_lossy()})).is_err());
    // fails the import validation (duration 0 inside a step that ends later)
    let mut bad = user_made();
    bad["duration"] = json!(1);
    assert!(s.execute("recipe.save", save_args(&bad, &d)).is_err());
    // the origin must be user_made
    let mut own = user_made();
    own["provenance"]["origin"] = json!("own");
    assert!(s.execute("recipe.save", save_args(&own, &d)).is_err());
    // the same content as `blur-in` under another id is a duplicate
    let mut dup = pop();
    dup["id"] = json!("blur-copy");
    dup["provenance"] = json!({ "origin": "user_made", "author": "Me" });
    let mut orig = pop();
    orig["provenance"] = dup["provenance"].clone();
    std::fs::write(d.join("blur-um.json"), serde_json::to_vec(&orig).unwrap()).unwrap();
    let before = before + 1;
    assert!(s.execute("recipe.save", save_args(&dup, &d)).is_err());
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), before, "a refused save writes nothing");
    // not a folder / missing folder
    assert!(s.execute("recipe.save", save_args(&user_made(), &d.join("missing"))).is_err());
    assert!(s.execute("recipe.save", save_args(&user_made(), &d.join("rise.json"))).is_err());
}

#[test]
fn save_does_not_overwrite_without_replace_and_not_through_a_symlink() {
    let (mut s, d) = library();
    s.execute("recipe.save", save_args(&user_made(), &d)).unwrap();
    assert!(s.execute("recipe.save", save_args(&user_made(), &d)).is_err(), "same id again needs replace");
    let mut v2 = user_made();
    v2["name"] = json!("My blur 2");
    let mut a = save_args(&v2, &d);
    a["replace"] = json!(true);
    let out = s.execute("recipe.save", a).unwrap();
    assert_eq!(out["replaced"], json!(true), "{out}");
    // a symbolic link in the file's place is never followed
    let mut other = user_made();
    other["id"] = json!("linked");
    std::os::unix::fs::symlink(d.join("rise.json"), d.join("linked.json")).unwrap();
    let mut a = save_args(&other, &d);
    a["replace"] = json!(true);
    assert!(s.execute("recipe.save", a).is_err());
    // a symbolic link as the folder
    let link = d.join("lib-link");
    std::os::unix::fs::symlink(&d, &link).unwrap();
    assert!(s.execute("recipe.save", save_args(&user_made(), &link)).is_err());
}
