//! F6c: the `style.*` commands and the `style` parameter of `recipe.apply`.

use cfa4_project::ClipId;
use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;

const SEC: i64 = cfa4_time::TICKS_PER_SECOND;

fn rise() -> Value {
    json!({
        "schema_version": 1, "id": "soft-title-rise", "name": "Soft title rise", "category": "typography",
        "summary": "A title rises into place.", "tags": ["title"], "duration": SEC,
        "parameters": [{ "name": "distance", "label": "Rise distance", "kind": { "type": "number", "min": 0.0, "max": 500.0, "default": 80.0 } }],
        "steps": [ { "target": "title", "start": 0, "duration": SEC, "property": "position_y",
                     "keys": [ { "at": 0, "value": { "param": "distance" } }, { "at": SEC, "value": 0.0 } ] } ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn style(dir: &std::path::Path, id: &str, text: &str) {
    std::fs::create_dir_all(dir.join(id)).unwrap();
    std::fs::write(dir.join(id).join("STYLE.md"), text).unwrap();
}

const HEADER: &str = "---\nname: Calm\nsummary: Slow.\nlicense: LicenseRef-CFA4-Own\nroles:\n  - interview\nmotifs:\n  - slow push\ntokens:\n  soft-title-rise.distance: 300\n  soft-title-rise.nope: 1\n  other-recipe.x: 2\n---\nA calm taste.";

fn setup() -> (Session, std::path::PathBuf, String) {
    let rdir = tmp_dir("styles-recipes");
    std::fs::write(rdir.join("rise.json"), serde_json::to_vec(&rise()).unwrap()).unwrap();
    let sdir = tmp_dir("styles");
    style(&sdir, "calm", HEADER);
    style(&sdir, "closed", "---\nname: Closed\nlicense: Proprietary\n---\n");
    style(&sdir, "nameless", "---\nlicense: MIT\n---\n");
    style(&sdir, "broken-line", "---\nname: Fine\nlicense: MIT\nwhat is this\n---\n");
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("recipe.loadDir", json!({"path": rdir.to_string_lossy()})).unwrap();
    let r = s.execute("style.loadDir", json!({"path": sdir.to_string_lossy()})).unwrap();
    assert_eq!(r["styles"], json!(2), "{r}");
    let rejected: Vec<&str> = r["rejected"].as_array().unwrap().iter().map(|x| x["folder"].as_str().unwrap()).collect();
    assert_eq!(rejected, ["closed", "nameless"], "an unknown licence or a missing name keeps a style out: {r}");
    let hash = r["accepted"].as_array().unwrap().iter().find(|x| x["id"] == "calm").unwrap()["hash"].as_str().unwrap().to_string();
    (s, sdir, hash)
}

fn first_clip(s: &Session) -> u64 {
    s.active_sequence().unwrap().video_tracks[0].items[0].id.0
}

#[test]
fn styles_load_list_and_show_their_diagnostics() {
    let (mut s, _d, hash) = setup();
    let l = s.execute("style.list", json!({})).unwrap();
    assert_eq!(l["total"], json!(2));
    let g = s.execute("style.get", json!({"style": "calm"})).unwrap();
    assert_eq!(g["style"]["roles"], json!(["interview"]));
    assert_eq!(g["tokens"]["soft-title-rise.distance"], json!(300.0));
    assert_eq!(g["prose"], json!("A calm taste."));
    assert!(s.execute("style.get", json!({"style": format!("calm@{hash}")})).is_ok());
    let broken = s.execute("style.get", json!({"style": "broken-line"})).unwrap();
    assert_eq!(broken["diagnostics"].as_array().unwrap().len(), 1, "a bad line is a diagnostic: {broken}");
    assert!(s.execute("style.get", json!({"style": format!("calm@{}", "0".repeat(64))})).is_err(), "a hash that is not the loaded one is refused");
    assert!(s.execute("style.get", json!({"style": "nothing"})).is_err());
}

#[test]
fn a_failed_load_keeps_the_previous_styles() {
    let (mut s, d, _h) = setup();
    assert!(s.execute("style.loadDir", json!({"path": d.join("missing").to_string_lossy()})).is_err());
    assert_eq!(s.execute("style.list", json!({})).unwrap()["total"], json!(2));
}

#[test]
fn a_style_fills_the_parameters_that_were_not_given() {
    let (mut s, _d, hash) = setup();
    let c = first_clip(&s);
    let r = s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [c], "style": format!("calm@{hash}")})).unwrap();
    let notes = r["styleNotes"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "the unknown parameter is a note, the other recipe's token is not this recipe's: {r}");
    assert!(notes[0].as_str().unwrap().contains("nope"));
    let p = s
        .active_sequence()
        .unwrap()
        .find_item(ClipId(c))
        .unwrap()
        .1
        .effects
        .iter()
        .find(|e| e.effect == "motion")
        .unwrap()
        .params
        .get("position")
        .unwrap()
        .clone();
    let first = p.keyframes.first().unwrap();
    let y = p.value_at(first.time).as_vec2().unwrap().y;
    assert!((y - 300.0).abs() < 1e-6, "the style's distance 300 reaches the keys: y = {y}");
    s.execute("edit.undo", json!({})).unwrap();
    // an explicit parameter wins over the style
    let r2 = s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [c], "style": "calm", "params": {"distance": 10}})).unwrap();
    assert!(r2["applied"].as_array().unwrap().len() == 1);
    // a stale hash refuses the whole call and changes nothing
    s.execute("edit.undo", json!({})).unwrap();
    let before = s.project.clone();
    assert!(s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [c], "style": format!("calm@{}", "1".repeat(64))})).is_err());
    assert_eq!(s.project, before);
}

#[test]
fn a_token_the_parameter_cannot_take_is_dropped_with_a_note() {
    let (mut s, d, _h) = setup();
    style(&d, "wild", "---\nname: Wild\nlicense: MIT\ntokens:\n  soft-title-rise.distance: 5000\n---\n");
    s.execute("style.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    let c = first_clip(&s);
    let r = s.execute("recipe.apply", json!({"recipe": "soft-title-rise", "clips": [c], "style": "wild"})).unwrap();
    assert!(r["styleNotes"][0].as_str().unwrap().contains("distance"), "{r}");
}

#[test]
fn the_project_taste_follows_a_style_by_its_hash() {
    let (mut s, d, hash) = setup();
    let taste = format!("---\nextends: calm@{hash}\ntokens:\n  soft-title-rise.distance: 40\n---\nOurs.");
    let r = s.execute("style.resolveTaste", json!({"source": taste})).unwrap();
    assert_eq!(r["status"], json!("found"), "{r}");
    assert_eq!(r["tokens"]["soft-title-rise.distance"], json!(40.0), "the project's own token wins");
    assert_eq!(r["params"]["soft-title-rise"]["distance"], json!(40.0), "{r}");
    assert_eq!(r["prose"], json!("Ours."));
    // the style changed on disk: the taste no longer follows it
    std::fs::write(d.join("calm/STYLE.md"), format!("{HEADER}\nMore.")).unwrap();
    s.execute("style.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    let r = s.execute("style.resolveTaste", json!({"source": format!("---\nextends: calm@{hash}\n---\n")})).unwrap();
    assert_eq!(r["status"], json!("changed"), "{r}");
    assert_eq!(r["tokens"], json!({}), "a changed style gives no tokens");
    let r = s.execute("style.resolveTaste", json!({"source": format!("---\nextends: gone@{hash}\n---\n")})).unwrap();
    assert_eq!(r["status"], json!("missing"));
    let r = s.execute("style.resolveTaste", json!({"source": "---\nextends: nonsense\n---\n"})).unwrap();
    assert_eq!(r["status"], json!("none"));
    assert_eq!(r["diagnostics"].as_array().unwrap().len(), 1, "reading never fails: {r}");
    assert!(s.execute("style.resolveTaste", json!({})).is_err());
    assert!(s.execute("style.resolveTaste", json!({"source": "x", "path": "/y"})).is_err());
}

#[test]
fn the_shipped_styles_load_cleanly() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("styles");
    let mut s = Session::default();
    let r = s.execute("style.loadDir", json!({"path": dir.to_string_lossy()})).unwrap();
    assert_eq!(r["rejected"].as_array().unwrap().len(), 0, "{r}");
    assert_eq!(r["styles"], json!(3), "{r}");
    for st in r["accepted"].as_array().unwrap() {
        assert_eq!(st["diagnostics"], json!(0), "{st}");
        assert!(st["tokens"].as_u64().unwrap() >= 1, "{st}");
    }
}

fn level_dip() -> Value {
    json!({
        "schema_version": 1, "id": "level-dip", "name": "Level dip", "category": "transition",
        "summary": "The outgoing clip dips to a level.", "tags": ["dip"], "duration": SEC,
        "parameters": [{ "name": "depth", "label": "Level", "kind": { "type": "number", "min": 0.0, "max": 1.0, "default": 0.0 } }],
        "steps": [ { "target": "from", "start": 0, "duration": SEC, "property": "opacity",
                     "keys": [ { "at": 0, "value": 1.0 }, { "at": SEC, "value": { "param": "depth" } } ] } ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

#[test]
fn a_style_and_replace_work_on_a_transition_too() {
    let (mut s, d, _h) = setup();
    style(&d, "dipper", "---\nname: Dipper\nlicense: MIT\ntokens:\n  level-dip.depth: 0.5\n---\n");
    s.execute("style.loadDir", json!({"path": d.to_string_lossy()})).unwrap();
    let rdir = tmp_dir("styles-transition");
    std::fs::write(rdir.join("dip.json"), serde_json::to_vec(&level_dip()).unwrap()).unwrap();
    s.execute("recipe.loadDir", json!({"path": rdir.to_string_lossy()})).unwrap();
    let ids: Vec<u64> = s.active_sequence().unwrap().video_tracks[0].items.iter().take(2).map(|i| i.id.0).collect();
    let call = json!({"recipe": "level-dip", "from": ids[0], "to": ids[1], "align": "end", "style": "dipper"});
    s.execute("recipe.applyTransition", call.clone()).unwrap();
    let last_opacity = |s: &Session| {
        let it = s.active_sequence().unwrap().find_item(ClipId(ids[0])).unwrap().1.clone();
        let p = it.effects.iter().find(|e| e.effect == "opacity").unwrap().params.get("opacity").unwrap().clone();
        p.f64_at(p.keyframes.last().unwrap().time)
    };
    assert!((last_opacity(&s) - 50.0).abs() < 1e-6, "the style's depth 0.5 reaches the keys");
    // the clip now has keys inside the window: a second call is refused without `replace`
    let before = s.project.clone();
    assert!(s.execute("recipe.applyTransition", call.clone()).is_err());
    assert_eq!(s.project, before);
    let mut again = call;
    again["replace"] = json!(true);
    s.execute("recipe.applyTransition", again).unwrap();
    assert!((last_opacity(&s) - 50.0).abs() < 1e-6);
    // a stale style hash refuses the whole call
    assert!(
        s.execute(
            "recipe.applyTransition",
            json!({"recipe": "level-dip", "from": ids[0], "to": ids[1], "style": format!("dipper@{}", "1".repeat(64)), "replace": true})
        )
        .is_err()
    );
}
