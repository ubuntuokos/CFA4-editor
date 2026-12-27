use serde_json::{Value, json};

use crate::Session;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "S", "width": 1920, "height": 1080})).expect("sequence");
    s
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, p).expect(id)
}

fn layers(s: &mut Session, clip: u64) -> Vec<Value> {
    run(s, "graphics.describe", json!({"clip": clip}))["layers"].as_array().expect("layers").clone()
}

#[test]
fn describe_gives_every_parameter_and_the_keyframes() {
    let mut s = demo();
    let t = run(&mut s, "graphics.newText", json!({"text": "Title"}));
    let clip = t["clip"].as_u64().expect("clip");
    run(&mut s, "graphics.newRectangle", json!({"clip": clip}));
    run(&mut s, "graphics.newEllipse", json!({"clip": clip}));
    run(&mut s, "graphics.newCamera", json!({"clip": clip}));
    let l = layers(&mut s, clip);
    assert_eq!(l.len(), 4);
    for layer in &l {
        let def = cfa4_project::find_effect(match layer["kind"].as_str().expect("kind") {
            "text" => cfa4_project::graphic::TEXT_LAYER,
            "shape" => cfa4_project::graphic::SHAPE_LAYER,
            _ => cfa4_project::graphic::CAMERA_LAYER,
        })
        .expect("definition");
        for p in &def.params {
            assert!(layer["params"][p.id]["type"].is_string(), "{}", p.id);
        }
    }
    let title = &l[0];
    assert_eq!(title["params"]["text"]["value"], json!("Title"));
    assert!(title["params"]["align"]["options"].is_array());
    // keyframes show up once a parameter is animated
    let ei = title["effectIndex"].as_u64().expect("effect");
    run(&mut s, "effects.addKeyframe", json!({"clip": clip, "effect": ei, "param": "opacity", "value": 50}));
    let l = layers(&mut s, clip);
    assert_eq!(l[0]["params"]["opacity"]["keyframes"].as_array().map(Vec::len), Some(1));
}

#[test]
fn a_uid_names_the_same_layer_after_reordering() {
    let mut s = demo();
    let a = run(&mut s, "graphics.newText", json!({"text": "same"}));
    let clip = a["clip"].as_u64().expect("clip");
    let b = run(&mut s, "graphics.newText", json!({"text": "same", "clip": clip}));
    let (a, b) = (a["uid"].as_u64().expect("uid"), b["uid"].as_u64().expect("uid"));
    assert!(a != 0 && b != 0 && a != b);
    run(&mut s, "graphics.arrangeLayer", json!({"clip": clip, "uid": a, "to": "front"}));
    run(&mut s, "graphics.set", json!({"clip": clip, "uid": a, "props": {"size": 40}}));
    let l = layers(&mut s, clip);
    assert_eq!(l[1]["uid"], json!(a));
    assert_eq!(l[1]["params"]["size"]["value"], json!(40.0));
    assert_eq!(l[0]["params"]["size"]["value"], json!(100.0));

    let before = s.project.clone();
    assert!(s.execute("graphics.set", json!({"clip": clip, "uid": 999, "props": {"size": 1}})).is_err());
    assert!(s.execute("graphics.deleteLayer", json!({"clip": clip, "uid": "nothing"})).is_err());
    assert!(s.execute("graphics.group", json!({"clip": clip, "uids": [a, 999]})).is_err());
    assert_eq!(*s.project, *before);
    run(&mut s, "graphics.deleteLayer", json!({"clip": clip, "uid": b}));
    assert_eq!(layers(&mut s, clip).len(), 1);
}

#[test]
fn a_plan_names_its_new_layers_by_ref_and_undoes_as_one_step() {
    let mut s = demo();
    let plan = json!({"baseRevision": s.revision, "plan": [
        {"id": "graphics.newText", "params": {"text": "Name", "ref": "name"}},
        {"id": "graphics.newRectangle", "params": {"ref": "bar"}},
        {"id": "graphics.set", "params": {"uid": "name", "props": {"size": 72}}},
    ]});
    let steps = s.history.undo.len();
    let token = run(&mut s, "plan.prepare", plan)["token"].clone();
    run(&mut s, "plan.commit", json!({"token": token}));
    assert_eq!(s.history.undo.len(), steps + 1);
    let clip = run(&mut s, "graphics.describe", json!({}))["clip"].as_u64().expect("clip");
    assert!(layers(&mut s, clip).iter().all(|l| l["uid"].as_u64() > Some(0)));

    // a failing step changes nothing; `ref` outside a plan and a repeated `ref` are refused
    let before = s.project.clone();
    let bad = json!({"baseRevision": s.revision, "plan": [
        {"id": "graphics.newText", "params": {"ref": "x", "newClip": true}},
        {"id": "graphics.newText", "params": {"ref": "x"}},
    ]});
    assert!(s.execute("plan.prepare", bad).is_err());
    assert!(s.execute("graphics.newText", json!({"ref": "x"})).is_err());
    assert_eq!(*s.project, *before);
}

#[test]
fn layers_without_an_id_get_one_and_repeated_ids_are_split() {
    let mut s = demo();
    let t = run(&mut s, "graphics.newText", json!({"text": "a"}));
    let clip = t["clip"].as_u64().expect("clip");
    run(&mut s, "graphics.newText", json!({"text": "b", "clip": clip}));
    // as a project saved before the ids, or with a pasted copy
    let mut project = (*s.project).clone();
    let seq = s.state.active_sequence.expect("sequence");
    let q = project.sequence_mut(seq).expect("sequence");
    for tr in &mut q.video_tracks {
        for it in tr.items.iter_mut() {
            for e in it.effects.iter_mut().filter(|e| cfa4_project::graphic::is_layer(e)) {
                e.layer = None;
            }
        }
    }
    let mut project = std::sync::Arc::new(project);
    crate::layer_ids::normalize(&mut project);
    let uids = |p: &cfa4_project::Project| -> Vec<u64> {
        let (_, it) = p.sequence(seq).expect("sequence").find_item(cfa4_project::ClipId(clip)).expect("clip");
        it.effects.iter().filter(|e| cfa4_project::graphic::is_layer(e)).map(cfa4_project::gtemplate::layer_uid).collect()
    };
    assert_eq!(uids(&project), vec![1, 2]);
    let again = project.clone();
    crate::layer_ids::normalize(&mut project);
    assert!(std::sync::Arc::ptr_eq(&again, &project), "nothing to change means no copy");
}
