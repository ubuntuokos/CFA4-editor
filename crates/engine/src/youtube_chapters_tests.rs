//! `markers.youtubeChapters`: Chapter markers become `M:SS Title` lines; only Chapter markers count;
//! YouTube's rules come back as warnings; no chapters is an error.

use serde_json::{Value, json};

use crate::Session;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn add(s: &mut Session, sec: f64, kind: &str, name: &str) {
    s.execute("markers.add", json!({"seconds": sec, "kind": kind, "name": name})).unwrap();
}

fn out(r: &Value) -> &Value {
    r.get("result").unwrap_or(r)
}

#[test]
fn chapter_markers_become_lines_in_time_order() {
    let mut s = demo();
    add(&mut s, 12.0, "chapter", "Middle");
    add(&mut s, 0.0, "chapter", "Intro");
    add(&mut s, 5.0, "comment", "not a chapter");
    add(&mut s, 25.0, "chapter", "");
    let r = s.execute("markers.youtubeChapters", json!({})).unwrap();
    let r = out(&r);
    assert_eq!(r["text"], "0:00 Intro\n0:12 Middle\n0:25 Chapter 3", "{r}");
    assert_eq!(r["chapters"], 3);
}

#[test]
fn youtube_rules_are_warnings_not_errors() {
    let mut s = demo();
    add(&mut s, 3.0, "chapter", "A");
    add(&mut s, 8.0, "chapter", "B");
    let r = s.execute("markers.youtubeChapters", json!({})).unwrap();
    let w = out(&r)["warnings"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join("|");
    assert!(w.contains("first chapter at 0:00"), "{w}");
    assert!(w.contains("from 3 of them"), "{w}");
    assert!(w.contains("shorter than 10 seconds"), "{w}");
}

#[test]
fn hours_use_the_long_form_and_no_chapters_is_an_error() {
    assert_eq!(super::youtube_chapters::stamp(3599), "59:59");
    assert_eq!(super::youtube_chapters::stamp(3600), "1:00:00");
    assert_eq!(super::youtube_chapters::stamp(-4), "0:00");
    let mut s = demo();
    add(&mut s, 1.0, "comment", "x");
    assert!(s.execute("markers.youtubeChapters", json!({})).is_err());
}
