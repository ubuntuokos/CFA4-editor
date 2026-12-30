use serde_json::json;

use crate::Session;
use cfa4_project::ClipId;

fn parent_of(s: &Session, c: u64) -> Option<u64> {
    s.active_sequence().unwrap().find_item(ClipId(c)).unwrap().1.parent.map(|p| p.0)
}

/// A sequence with a null object and two more on tracks above it.
fn three_nulls() -> (Session, [u64; 3]) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let ids = [0, 1, 2].map(|_| s.execute("graphics.newNull", json!({})).unwrap()["clip"].as_u64().unwrap());
    (s, ids)
}

#[test]
fn parents_are_set_checked_and_cleared() {
    let (mut s, [a, b, c]) = three_nulls();
    s.execute("clip.setParent", json!({"clips": [a], "parent": b})).unwrap();
    s.execute("clip.setParent", json!({"clips": [b], "parent": c})).unwrap();
    assert_eq!((parent_of(&s, a), parent_of(&s, b)), (Some(b), Some(c)));
    assert!(s.execute("clip.setParent", json!({"clips": [c], "parent": a})).is_err(), "a loop");
    assert!(s.execute("clip.setParent", json!({"clips": [c], "parent": c})).is_err(), "itself");
    assert_eq!(parent_of(&s, c), None, "a refused command changes nothing");
    s.execute("clip.clearParent", json!({"clips": [a]})).unwrap();
    assert_eq!(parent_of(&s, a), None);
    // without a parent parameter the top-most clip is the parent
    s.execute("clip.setParent", json!({"clips": [a, c]})).unwrap();
    assert_eq!(parent_of(&s, a), Some(c));
}

#[test]
fn deleting_a_parent_unparents_in_the_same_undo_step() {
    let (mut s, [a, b, _]) = three_nulls();
    s.execute("clip.setParent", json!({"clips": [a], "parent": b})).unwrap();
    s.execute("timeline.select", json!({"clips": [b]})).unwrap();
    s.execute("timeline.delete", json!({})).unwrap();
    assert_eq!(parent_of(&s, a), None);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(parent_of(&s, a), Some(b));
}

#[test]
fn a_copy_follows_the_copied_parent() {
    let (mut s, [a, b, _]) = three_nulls();
    s.execute("clip.setParent", json!({"clips": [a], "parent": b})).unwrap();
    s.execute("timeline.select", json!({"clips": [a, b]})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    let copies = s.state.selection.clone();
    let child = copies.iter().filter_map(|c| parent_of(&s, c.0)).next().unwrap();
    assert!(copies.iter().any(|c| c.0 == child), "the pasted child follows the pasted parent");
}

/// Where the renderer draws the clip at its middle frame.
fn placement(s: &Session, c: u64) -> cfa4_geom::Affine {
    let q = s.active_sequence().unwrap();
    let it = q.find_item(ClipId(c)).unwrap().1;
    let t = it.start + cfa4_time::Tick(it.duration.0 / 2);
    let size = cfa4_render::source_size(&s.project, it.item).unwrap();
    cfa4_render::placement_matrix(&s.project, q, it, size, None, t, it.effect_time_at(t))
}

#[test]
fn a_parent_moves_its_children_only_once_it_is_moved() {
    let (mut s, [a, b, _]) = three_nulls();
    let alone = placement(&s, a);
    s.execute("clip.setParent", json!({"clips": [a], "parent": b})).unwrap();
    assert_eq!(placement(&s, a), alone, "a parent at its defaults changes nothing");
    s.execute("effects.setParam", json!({"clip": b, "effect": "motion", "param": "scale", "value": 50.0})).unwrap();
    let moved = placement(&s, a);
    let size = s.active_sequence().unwrap().settings.clone();
    let (w, h) = (f64::from(size.width), f64::from(size.height));
    let corner = moved.apply(cfa4_geom::Vec2::new(0.0, 0.0));
    assert!((corner.x - w / 4.0).abs() < 1e-6 && (corner.y - h / 4.0).abs() < 1e-6, "scaled about the parent: {corner:?}");
}

#[test]
fn broken_parents_from_a_file_are_ignored() {
    let (mut s, [a, b, c]) = three_nulls();
    let alone = placement(&s, a);
    // what a damaged or hand-written project can hold: a loop, itself, a clip that is not there
    s.edit("damage", |p, st| {
        let q = p.sequence_mut(st.active_sequence.unwrap()).unwrap();
        for (child, parent) in [(a, b), (b, a), (c, c)] {
            q.find_item_mut(ClipId(child)).unwrap().1.parent = Some(ClipId(parent));
        }
        Ok(())
    })
    .unwrap();
    s.execute("effects.setParam", json!({"clip": b, "effect": "motion", "param": "scale", "value": 50.0})).unwrap();
    assert_eq!(placement(&s, a), alone);
    let q = s.active_sequence().unwrap();
    assert!(q.parent_chain(q.find_item(ClipId(c)).unwrap().1).is_empty());
    let mut q = q.clone();
    q.find_item_mut(ClipId(a)).unwrap().1.parent = Some(ClipId(u64::MAX));
    assert!(q.parent_chain(q.find_item(ClipId(a)).unwrap().1).is_empty());
}
