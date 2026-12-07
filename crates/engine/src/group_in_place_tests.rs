//! Edits after the first one of an `edit_group` change the working project in place (no copy of the
//! project or of its sequence), and a failed one takes the whole group back.

use std::sync::Arc;

use cfa4_project::{ItemId, ItemKind};
use serde_json::json;

use crate::{EngineError, Session};

fn session() -> (Session, ItemId) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let item = s.project.items.values().find(|i| i.has_video() && i.as_media().is_some()).map(|i| i.id).unwrap();
    s.execute("file.newSequence", json!({"name": "Group", "video": 2, "audio": 2})).unwrap();
    (s, item)
}

fn clips(s: &Session) -> usize {
    s.active_sequence().map_or(0, |q| q.video_tracks.iter().map(|t| t.items.len()).sum())
}

fn seq_ptr(s: &Session) -> usize {
    let id = s.state.active_sequence.unwrap();
    match s.project.item(id).map(|i| &i.kind) {
        Some(ItemKind::Sequence(q)) => Arc::as_ptr(q) as usize,
        _ => 0,
    }
}

fn place(s: &mut Session, item: ItemId) -> crate::Result<serde_json::Value> {
    s.execute("timeline.place", json!({"item": item.0, "track": "V1", "time": 0, "insert": true}))
}

/// After the group's first edit the project and its sequence are changed where they are: nothing
/// is copied per edit (before, every edit copied the project and the whole sequence).
#[test]
fn later_edits_of_a_group_copy_nothing() {
    let (mut s, item) = session();
    // `Session::execute` also hands the project to the preview and the autosave, which then hold it
    // until the next command: those copies are theirs. The edits themselves go through `edit`.
    let nudge = |s: &mut Session| {
        s.edit_sequence("Nudge", |q, _, _| {
            q.markers.clear();
            Ok(())
        })
    };
    s.edit_group("Many", |s| {
        place(s, item)?;
        place(s, item)?;
        nudge(s)?;
        let (project, seq) = (Arc::as_ptr(&s.project) as usize, seq_ptr(s));
        for _ in 0..20 {
            nudge(s)?;
            s.edit("Next id", |p, _| {
                p.next_id += 1;
                Ok(())
            })?;
            assert_eq!(Arc::as_ptr(&s.project) as usize, project, "the working project is the same allocation");
            assert_eq!(seq_ptr(s), seq, "and so is its sequence");
        }
        place(s, item)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clips(&s), 3);
    s.undo();
    assert_eq!(clips(&s), 0, "the one undo step still holds the state before the group");
    s.redo();
    assert_eq!(clips(&s), 3);
}

/// An edit of the group that fails half way, whose error the closure ignores, still fails the group:
/// a project with half an edit in it is never kept.
#[test]
fn a_failed_edit_the_group_ignores_rolls_the_group_back() {
    let (mut s, item) = session();
    let (before, steps, limit) = (s.project.to_json(), s.history.undo.len(), s.history.limit);
    let r = s.edit_group("Half", |s| {
        place(s, item)?;
        place(s, item)?;
        let _ = s.edit("Breaks", |p, _| {
            p.next_id += 1;
            Err::<(), _>(EngineError::Other("after changing the project".into()))
        });
        Ok(())
    });
    assert!(r.is_err(), "the group fails");
    assert_eq!(s.project.to_json(), before);
    assert_eq!((s.history.undo.len(), s.history.limit, s.history.group_base), (steps, limit, None));
    assert!(!s.history.group_failed);
    // and the session is usable: the next group is not marked failed
    s.edit_group("Fine", |s| {
        place(s, item)?;
        place(s, item)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clips(&s), 2);
}

/// An isolated group keeps every edit atomic, so a failed one changes nothing and the group goes on.
#[test]
fn an_isolated_group_goes_on_after_a_failed_edit() {
    let (mut s, item) = session();
    let steps = s.history.undo.len();
    s.edit_group_isolated("Skips", |s| {
        place(s, item)?;
        let next = s.project.next_id;
        let failed = s.edit("Breaks", |p, _| {
            p.next_id += 100;
            Err::<(), _>(EngineError::Other("nope".into()))
        });
        assert!(failed.is_err());
        assert_eq!(s.project.next_id, next, "the failed edit left no trace");
        place(s, item)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clips(&s), 2);
    assert_eq!(s.history.undo.len(), steps + 1);
    s.undo();
    assert_eq!(clips(&s), 0);
}

/// A failed inner group rolls back to where it began, and the outer group goes on and commits.
#[test]
fn a_failed_inner_group_does_not_fail_the_outer_one() {
    let (mut s, item) = session();
    s.edit_group("Outer", |s| {
        place(s, item)?;
        place(s, item)?;
        let inner = s.edit_group::<()>("Inner", |s| {
            place(s, item)?;
            place(s, item)?;
            let _ = s.edit("Breaks", |_, _| Err::<(), _>(EngineError::Other("x".into())));
            Ok(())
        });
        assert!(inner.is_err());
        assert_eq!(clips(s), 2, "the inner group's edits are gone");
        place(s, item)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clips(&s), 3);
    assert!(!s.history.group_failed);
}

/// A sequence placed into itself is refused inside a group too (the edited sequence still counts as
/// media with its length from before the edit), and nothing is left changed.
#[test]
fn nesting_a_sequence_in_itself_is_refused_in_a_group() {
    let (mut s, item) = session();
    let own = s.state.active_sequence.unwrap();
    place(&mut s, item).unwrap();
    assert!(place(&mut s, own).is_err(), "outside a group");
    let before = s.project.to_json();
    let r = s.edit_group("Self", |s| {
        place(s, item)?;
        place(s, own)?;
        Ok(())
    });
    assert!(r.is_err(), "inside a group");
    assert_eq!(s.project.to_json(), before);
    s.edit_group("Self", |s| {
        place(s, item)?;
        place(s, item)?;
        let r = place(s, own);
        assert!(r.is_err());
        Ok(())
    })
    .unwrap_err();
    assert_eq!(s.project.to_json(), before);
}

/// `revert_to` and `undo_mark` work across a group: the group is one step.
#[test]
fn undo_marks_work_across_a_group() {
    let (mut s, item) = session();
    let mark = s.undo_mark();
    s.edit_group("Three", |s| {
        place(s, item)?;
        place(s, item)?;
        place(s, item)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clips(&s), 3);
    assert_eq!(s.revert_to(mark), 1);
    assert_eq!(clips(&s), 0);
    assert!(s.history.redo.is_empty());
}

/// Measurement for the undo plan (step 2): `timeline.place` with 2000 items, release build.
/// `cargo test -p cfa4-engine --release -- --ignored --nocapture place_2000`
#[test]
#[ignore = "measurement, not a check"]
fn place_2000_items_timing() {
    let (mut s, item) = session();
    let list = vec![item.0; 2000];
    let t = std::time::Instant::now();
    s.execute("timeline.place", json!({"items": list, "track": "V1", "time": 0})).unwrap();
    println!("place 2000 items: {:?}", t.elapsed());
    assert_eq!(clips(&s), 2000);
}

#[test]
#[ignore = "measurement, not a check"]
fn pieces_at_2000_clips() {
    let (mut s, item) = session();
    s.execute("timeline.place", json!({"items": vec![item.0; 2000], "track": "V1", "time": 0})).unwrap();
    let t = |name: &str, f: &dyn Fn()| {
        let t = std::time::Instant::now();
        for _ in 0..100 {
            f();
        }
        println!("{name}: {:?} per call", t.elapsed() / 100);
    };
    t("nest_cycle", &|| {
        let _ = s.project.nest_cycle();
    });
    t("check", &|| {
        let _ = s.active_sequence().unwrap().check();
    });
    t("state clone", &|| {
        let _ = s.state.clone();
    });
    t("sequence clone", &|| {
        let _ = s.active_sequence().unwrap().clone();
    });
    let tm = std::time::Instant::now();
    for _ in 0..20 {
        s.edit_sequence("x", |_, _, _| Ok(())).unwrap();
    }
    println!("empty edit_sequence: {:?} per call", tm.elapsed() / 20);
    let tm = std::time::Instant::now();
    s.edit_group("g", |s| {
        for _ in 0..20 {
            s.edit_sequence("x", |_, _, _| Ok(()))?;
        }
        Ok(())
    })
    .unwrap();
    println!("empty edit_sequence in group: {:?} per call", tm.elapsed() / 20);
}
