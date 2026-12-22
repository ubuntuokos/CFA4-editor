//! Editing latency (CFA4-OPENSHOT-ELEMZES-002, OSR-4): how long one editing command takes on a
//! timeline of N clips, and the same command after an undo of the previous one. The smoke test
//! checks that the harness runs and that every measured command undoes cleanly; the measurement is
//! `#[ignore]` (it reports, it asserts no time, because timing depends on the machine).
//!
//! `cargo test --release -p cfa4-engine --lib edit_latency_tests::measure -- --ignored --nocapture`
//! prints a table and one `EDIT_LATENCY_JSON=` line: save it as the baseline before a change and
//! compare after it (same machine, same build profile). Numbers from a shared or loaded machine
//! are only comparable within one run.

use std::time::Instant;

use cfa4_project::{ItemId, TrackItem};
use serde_json::{Value, json};

use crate::Session;

fn session() -> (Session, ItemId) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let item = s.project.items.values().find(|i| i.has_video() && i.as_media().is_some()).map(|i| i.id).unwrap();
    s.execute("file.newSequence", json!({"name": "Latency", "video": 2, "audio": 2})).unwrap();
    (s, item)
}

/// A timeline with `n` clips placed back to back on V1.
fn timeline(n: usize) -> Session {
    let (mut s, item) = session();
    s.execute("timeline.place", json!({"items": vec![item.0; n], "track": "V1", "time": 0})).unwrap();
    s
}

fn v1(s: &Session) -> Vec<TrackItem> {
    s.active_sequence().map(|q| q.video_tracks[0].items.iter().map(|c| (**c).clone()).collect()).unwrap_or_default()
}

/// The measured commands, each as (name, command id, parameters built from the clip in the middle).
fn operations(mid: &TrackItem) -> Vec<(&'static str, &'static str, Value)> {
    let cut = mid.start.0 + mid.duration.0 / 2;
    vec![
        ("razor", "timeline.razor", json!({"clip": mid.id.0, "time": cut})),
        ("trim out (regular)", "timeline.trim", json!({"clip": mid.id.0, "edge": "out", "mode": "regular", "deltaFrames": -2})),
        ("trim out (ripple)", "timeline.trim", json!({"clip": mid.id.0, "edge": "out", "mode": "ripple", "deltaFrames": -2})),
        ("move one frame", "timeline.move", json!({"moves": [{"clip": mid.id.0, "track": "V2", "time": mid.start.0}]})),
    ]
}

/// One timed command followed by an untimed undo. Returns the milliseconds, or None when the
/// command refused (the harness reports it instead of timing an error).
fn time_once(s: &mut Session, id: &str, p: &Value) -> Option<f64> {
    let t = Instant::now();
    let r = s.execute(id, p.clone());
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    r.ok()?;
    s.undo();
    Some(ms)
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * q).round() as usize;
    sorted.get(i).copied().unwrap_or(0.0)
}

#[test]
fn harness_runs_and_every_operation_undoes_cleanly() {
    let mut s = timeline(24);
    let before = s.project.to_json();
    let items = v1(&s);
    assert_eq!(items.len(), 24);
    let mid = items[items.len() / 2].clone();
    for (name, id, p) in operations(&mid) {
        let ms = time_once(&mut s, id, &p);
        assert!(ms.is_some(), "{name} was refused");
        assert_eq!(s.project.to_json(), before, "{name} did not undo to the same project");
    }
}

#[test]
#[ignore = "measurement, not a check"]
fn measure() {
    let repeat = 20;
    let mut rows = Vec::new();
    println!("{:<8} {:<22} {:>10} {:>10} {:>10}", "clips", "operation", "first ms", "median ms", "p95 ms");
    for n in [100usize, 500, 2000, 4000] {
        let mut s = timeline(n);
        let items = v1(&s);
        let mid = items[items.len() / 2].clone();
        for (name, id, p) in operations(&mid) {
            let first = time_once(&mut s, id, &p);
            let mut v: Vec<f64> = (0..repeat).filter_map(|_| time_once(&mut s, id, &p)).collect();
            v.sort_by(|a, b| a.total_cmp(b));
            let (Some(first), false) = (first, v.is_empty()) else {
                println!("{n:<8} {name:<22} refused");
                continue;
            };
            let (med, p95) = (percentile(&v, 0.5), percentile(&v, 0.95));
            println!("{n:<8} {name:<22} {first:>10.3} {med:>10.3} {p95:>10.3}");
            rows.push(json!({"clips": n, "operation": name, "firstMs": first, "medianMs": med, "p95Ms": p95}));
        }
    }
    println!("EDIT_LATENCY_JSON={}", Value::Array(rows));
}
