use serde_json::{Value, json};

use crate::Session;

fn session() -> Session {
    let mut s = Session::default();
    s.execute("file.newSequence", json!({})).expect("sequence");
    s
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn scene(s: &mut Session, clip: u64) -> Value {
    run(s, "graphics.describe", json!({"clip": clip}))
}

fn layer(scene: &Value, uid: u64) -> Option<Value> {
    scene["layers"].as_array().expect("layers").iter().find(|l| l["uid"] == uid).cloned()
}

fn value(s: &mut Session, clip: u64, uid: u64, param: &str) -> Value {
    layer(&scene(s, clip), uid).expect("layer")["params"][param]["value"].clone()
}

fn set(s: &mut Session, clip: u64, uid: u64, props: Value) {
    run(s, "graphics.set", json!({"clip": clip, "uid": uid, "props": props}));
}

fn text(uid: Option<u64>, value: &str, size: f64) -> Value {
    let mut l = json!({"kind": "text", "params": {"text": value, "size": size}});
    if let Some(uid) = uid {
        l["uid"] = json!(uid);
    }
    l
}

/// A generated scene of three text layers; returns the clip and the uids.
fn generated(s: &mut Session) -> (u64, Vec<u64>) {
    let r = run(s, "graphics.regenerate.apply", json!({"layers": [text(None, "one", 50.0), text(None, "two", 60.0), text(None, "three", 70.0)]}));
    let uids = r["added"].as_array().expect("added").iter().filter_map(Value::as_u64).collect();
    (r["clip"].as_u64().expect("clip"), uids)
}

#[test]
fn an_unchanged_value_takes_the_new_one_and_a_hand_made_one_stays() {
    let mut s = session();
    let (clip, u) = generated(&mut s);
    set(&mut s, clip, u[0], json!({"text": "mine"}));
    set(&mut s, clip, u[1], json!({"size": 99.0}));
    let new = json!({"clip": clip, "layers": [text(Some(u[0]), "one", 55.0), text(Some(u[1]), "two", 65.0), text(Some(u[2]), "new three", 70.0)]});

    let mut dry = new.clone();
    dry["dryRun"] = json!(true);
    let before = scene(&mut s, clip);
    let planned = run(&mut s, "graphics.regenerate.apply", dry);
    assert_eq!(scene(&mut s, clip), before, "a dry run changes nothing");

    let done = run(&mut s, "graphics.regenerate.apply", new);
    assert_eq!(done["changes"], planned["changes"]);
    assert_eq!(done["conflicts"], planned["conflicts"]);
    // current = base: the new value; current != base, new = base: the hand-made one, silently
    assert_eq!(value(&mut s, clip, u[0], "text"), "mine");
    assert_eq!(value(&mut s, clip, u[0], "size"), 55.0);
    assert_eq!(value(&mut s, clip, u[2], "text"), "new three");
    // current != base, new != base: the hand-made one, reported
    assert_eq!(value(&mut s, clip, u[1], "size"), 99.0);
    let conflicts = done["conflicts"].as_array().expect("conflicts");
    assert_eq!(conflicts.len(), 1);
    assert_eq!((conflicts[0]["uid"].as_u64(), conflicts[0]["param"].as_str()), (Some(u[1]), Some("size")));

    // one undo step
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(scene(&mut s, clip), before);
}

#[test]
fn a_conflict_is_overwritten_only_when_taken_by_name() {
    let mut s = session();
    let (clip, u) = generated(&mut s);
    set(&mut s, clip, u[1], json!({"size": 99.0}));
    let new = json!({"clip": clip, "layers": [text(Some(u[0]), "one", 50.0), text(Some(u[1]), "two", 65.0), text(Some(u[2]), "three", 70.0)],
        "take": [{"uid": u[1], "params": ["size"]}]});
    let done = run(&mut s, "graphics.regenerate.apply", new);
    assert_eq!(value(&mut s, clip, u[1], "size"), 65.0);
    assert_eq!(done["changes"][0]["taken"], true);
    assert!(done["conflicts"].as_array().expect("conflicts").is_empty());
}

#[test]
fn layers_added_and_deleted_by_hand_are_left_alone_and_dropped_ones_go_unless_changed() {
    let mut s = session();
    let (clip, u) = generated(&mut s);
    // delete the first by hand, add one, change the third
    run(&mut s, "graphics.selectLayer", json!({"clip": clip, "uids": [u[0]]}));
    run(&mut s, "graphics.deleteLayer", json!({"clip": clip, "uid": u[0]}));
    let own = run(&mut s, "graphics.newText", json!({"clip": clip, "text": "my own"}))["uid"].as_u64().expect("uid");
    set(&mut s, clip, u[2], json!({"size": 11.0}));
    // the new version keeps the first, drops the second and third, and adds one
    let new = json!({"clip": clip, "layers": [text(Some(u[0]), "one again", 50.0), text(None, "fresh", 40.0)]});
    let done = run(&mut s, "graphics.regenerate.apply", new);
    let now = scene(&mut s, clip);
    assert!(layer(&now, u[0]).is_none(), "deleted by hand stays deleted");
    assert!(layer(&now, u[1]).is_none(), "dropped and unchanged goes");
    assert_eq!(layer(&now, u[2]).expect("changed layer stays")["params"]["size"]["value"], 11.0);
    assert_eq!(layer(&now, own).expect("own layer")["params"]["text"]["value"], "my own");
    assert_eq!(done["removed"], json!([u[1]]));
    assert_eq!(done["conflicts"][0]["uid"], u[2]);
    let added = done["added"][0].as_u64().expect("added");
    assert!(added != own && !u.contains(&added), "the new layer gets a free uid");
}

#[test]
fn a_template_update_keeps_hand_made_text_colour_and_position_across_save_and_reload() {
    let mut s = session();
    let list = run(&mut s, "graphics.template.list", json!({}));
    let id = list["templates"][0]["id"].as_str().or_else(|| list[0]["id"].as_str()).expect("a built-in template").to_string();
    let clip = run(&mut s, "graphics.template.apply", json!({"template": id}))["clip"].as_u64().expect("clip");
    let first = scene(&mut s, clip);
    let uid = first["layers"].as_array().expect("layers").iter().find(|l| l["kind"] == "text").expect("a text layer")["uid"].as_u64().expect("uid");
    set(&mut s, clip, uid, json!({"text": "Kézzel írva", "fill_color": "#12ab34", "position": [111.5, 222.25]}));
    let edited = scene(&mut s, clip);
    let manual = layer(&edited, uid).expect("layer")["manual"].clone();
    assert_eq!(manual, json!(["fill_color", "position", "text"]));

    let dir = std::env::temp_dir().join(format!("cfa4-graphic-merge-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("p.cfa4");
    run(&mut s, "file.saveAs", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    let reopened = scene(&mut s, clip);
    assert_eq!(layer(&reopened, uid).expect("layer")["manual"], manual, "the baseline survives");

    let r = run(&mut s, "graphics.template.update", json!({"clip": clip}));
    assert!(r["conflicts"].as_array().expect("conflicts").is_empty(), "{r}");
    assert_eq!(layer(&scene(&mut s, clip), uid), layer(&reopened, uid));

    run(&mut s, "graphics.template.resetValue", json!({"clip": clip, "uid": uid, "params": ["text"]}));
    let back = layer(&scene(&mut s, clip), uid).expect("layer");
    assert_eq!(back["params"]["text"]["value"], layer(&first, uid).expect("layer")["params"]["text"]["value"]);
    assert_eq!(back["manual"], json!(["fill_color", "position"]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn refuses_what_it_cannot_merge_without_changing_anything() {
    let mut s = session();
    let (clip, u) = generated(&mut s);
    let before = scene(&mut s, clip);
    for bad in [
        json!({"clip": clip, "layers": [text(Some(u[0] + 100), "x", 1.0)]}),
        json!({"clip": clip, "layers": [text(Some(u[0]), "x", 1.0), text(Some(u[0]), "y", 1.0)]}),
        json!({"clip": clip, "layers": [{"uid": u[0], "params": {"nope": 1}}]}),
        json!({"clip": clip, "layers": []}),
    ] {
        assert!(s.execute("graphics.regenerate.apply", bad.clone()).is_err(), "{bad}");
    }
    assert!(s.execute("graphics.template.update", json!({"clip": clip})).is_err(), "not from a template");
    // a graphic made by hand records nothing
    let own = run(&mut s, "graphics.newText", json!({"text": "hand", "time": 100_000_000_000_000i64}))["clip"].as_u64().expect("clip");
    let e = s.execute("graphics.regenerate.apply", json!({"clip": own, "layers": [text(None, "x", 1.0)]})).expect_err("no baseline");
    assert!(e.to_string().contains("hand-made"), "{e}");
    assert_eq!(scene(&mut s, clip), before);
}

/// A project file may carry any layer id, the largest one too.
#[test]
fn the_largest_layer_id_neither_hangs_the_merge_nor_repeats() {
    let mut s = session();
    let (clip, u) = generated(&mut s);
    let own = run(&mut s, "graphics.newText", json!({"clip": clip, "text": "my own"}))["uid"].as_u64().expect("uid");
    let mut project = (*s.project).clone();
    let q = project.sequence_mut(s.state.active_sequence.expect("sequence")).expect("sequence");
    let (_, it) = q.find_item_mut(cfa4_project::ClipId(clip)).expect("clip");
    for e in it.effects.iter_mut() {
        if let Some(x) = e.layer.as_mut()
            && x.uid == own
        {
            x.uid = u64::MAX;
        }
    }
    s.project = std::sync::Arc::new(project);

    let layers: Vec<Value> = u.iter().map(|&uid| text(Some(uid), "kept", 50.0)).chain([text(None, "fresh", 40.0), text(None, "fresher", 30.0)]).collect();
    let done = run(&mut s, "graphics.regenerate.apply", json!({"clip": clip, "layers": layers}));
    let added: Vec<u64> = done["added"].as_array().expect("added").iter().filter_map(Value::as_u64).collect();
    assert_eq!(added.len(), 2);
    let now = scene(&mut s, clip);
    let mut all: Vec<u64> = now["layers"].as_array().expect("layers").iter().filter_map(|l| l["uid"].as_u64()).collect();
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!((all.len(), count), (6, 6), "every layer has its own id: {now}");
    assert_eq!(layer(&now, u64::MAX).expect("own layer")["params"]["text"]["value"], "my own");
}
