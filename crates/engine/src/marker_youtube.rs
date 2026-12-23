//! `markers.exportYoutubeChapters` (Kdenlive plan KDN-15 a): the sequence's Chapter markers as a
//! YouTube description chapter list, one `HH:MM:SS Name` line per chapter.
//!
//! Chapters are the markers of kind `Chapter`. The times are whole seconds from the start of the
//! sequence (a published video starts at 0, so the sequence start timecode is not added). YouTube
//! only turns the list into chapters when the first one is at 00:00:00, there are at least three,
//! and each lasts at least ten seconds; the list is produced either way and `valid` plus
//! `warnings` say which rule is broken, so nothing is invented or moved silently. The text is
//! returned, and also written to `path` through the host's atomic file service when one is given.

use cfa4_project::{Marker, MarkerKind};
use cfa4_time::TICKS_PER_SECOND;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq};
use crate::{EngineError, Result, Session};

const CMD: &str = "markers.exportYoutubeChapters";
const MAX_MARKERS: usize = 100_000;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MIN_CHAPTERS: usize = 3;
const MIN_SECONDS: i64 = 10;

/// A chapter name on one line: control characters and runs of white space become one space.
fn one_line(name: &str) -> String {
    name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn clock(seconds: i64) -> String {
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let path = match p.get("path") {
        None | Some(Value::Null) => None,
        Some(Value::String(v)) if !v.trim().is_empty() && !v.contains('\0') => Some(v.as_str()),
        Some(_) => return Err(bad(CMD, "`path` must be a non-empty string without NUL characters")),
    };
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    if seq.markers.len() > MAX_MARKERS {
        return Err(bad(CMD, "too many markers (maximum 100000)"));
    }
    let mut chapters: Vec<&Marker> = seq.markers.iter().filter(|m| m.kind == MarkerKind::Chapter).collect();
    chapters.sort_by_key(|m| (m.start, m.id));
    let total = seq.duration().0;

    let mut warnings: Vec<String> = Vec::new();
    let mut lines: Vec<(i64, String)> = Vec::new();
    let mut bytes = 0usize;
    for m in chapters {
        if m.start.0 < 0 {
            return Err(bad(CMD, format!("marker {} starts before the sequence", m.id.0)));
        }
        let sec = m.start.0 / TICKS_PER_SECOND;
        if lines.last().is_some_and(|(t, _)| *t == sec) {
            warnings.push(format!("marker {} starts in the same second as the previous chapter and was left out", m.id.0));
            continue;
        }
        let mut name = one_line(&m.name);
        if name.is_empty() {
            name = format!("Chapter {}", lines.len() + 1);
        }
        bytes = bytes.saturating_add(name.len() + 12);
        if bytes > MAX_BYTES {
            return Err(bad(CMD, "chapter list exceeds the 16 MiB limit"));
        }
        lines.push((sec, name));
    }

    if lines.first().is_some_and(|(t, _)| *t != 0) {
        warnings.push("the first chapter must start at 00:00:00 for YouTube to show chapters".into());
    }
    if lines.len() < MIN_CHAPTERS {
        warnings.push(format!("YouTube needs at least {MIN_CHAPTERS} chapters; there are {}", lines.len()));
    }
    for (i, (t, _)) in lines.iter().enumerate() {
        let next = lines.get(i + 1).map(|(n, _)| *n).unwrap_or(total / TICKS_PER_SECOND);
        if next.saturating_sub(*t) < MIN_SECONDS && (i + 1 < lines.len() || total > 0) {
            warnings.push(format!("the chapter at {} lasts less than {MIN_SECONDS} seconds", clock(*t)));
        }
    }

    let mut text = String::new();
    for (t, name) in &lines {
        text.push_str(&clock(*t));
        text.push(' ');
        text.push_str(name);
        text.push('\n');
    }
    if let Some(path) = path {
        s.services.write_file(path, text.as_bytes()).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    }
    Ok(json!({"text": text, "chapters": lines.len(), "valid": warnings.is_empty(), "warnings": warnings, "path": path}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Export YouTube Chapter List",
        menu: &[],
        shortcut: None,
        params: r#"{"path":str?} (the Chapter markers of the active sequence as `HH:MM:SS Name` lines)"#,
        enabled: has_seq,
        run: export,
        journal: false,
    }]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn demo() -> Session {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        s
    }
    fn chapter(s: &mut Session, sec: f64, name: &str) {
        s.execute("markers.add", json!({"seconds": sec, "name": name, "kind": "chapter"})).unwrap();
    }
    fn run(s: &mut Session, params: serde_json::Value) -> serde_json::Value {
        let r = s.execute("markers.exportYoutubeChapters", params).unwrap();
        r.get("result").cloned().unwrap_or(r)
    }

    #[test]
    fn lists_only_chapter_markers_sorted_from_zero() {
        let mut s = demo();
        chapter(&mut s, 25.0, "Middle");
        chapter(&mut s, 0.0, "Intro");
        chapter(&mut s, 3725.0, "End");
        s.execute("markers.add", json!({"seconds": 5.0, "name": "note"})).unwrap();
        let r = run(&mut s, json!({}));
        assert_eq!(r["text"], "00:00:00 Intro\n00:00:25 Middle\n01:02:05 End\n", "{r}");
        assert_eq!(r["chapters"], 3);
    }

    #[test]
    fn broken_youtube_rules_are_warnings_not_silent_changes() {
        let mut s = demo();
        chapter(&mut s, 2.0, "A");
        chapter(&mut s, 5.0, "B");
        let r = run(&mut s, json!({}));
        assert_eq!(r["valid"], false);
        assert_eq!(r["text"], "00:00:02 A\n00:00:05 B\n");
        let w = r["warnings"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join("|");
        assert!(w.contains("00:00:00") && w.contains("at least 3") && w.contains("less than 10"), "{w}");
    }

    #[test]
    fn names_are_one_line_and_empty_names_get_a_number() {
        let mut s = demo();
        chapter(&mut s, 0.0, "Two\r\nlines\t here");
        chapter(&mut s, 30.0, "   ");
        let r = run(&mut s, json!({}));
        assert!(r["text"].as_str().unwrap().starts_with("00:00:00 Two lines here\n00:00:30 Chapter 2\n"), "{r}");
    }

    #[test]
    fn same_second_chapters_keep_the_first() {
        let mut s = demo();
        chapter(&mut s, 0.0, "One");
        chapter(&mut s, 0.4, "Two");
        let r = run(&mut s, json!({}));
        assert_eq!(r["chapters"], 1);
        assert!(r["warnings"].to_string().contains("same second"));
    }

    #[test]
    fn no_chapters_is_an_empty_invalid_list_and_a_bad_path_is_refused() {
        let mut s = demo();
        let r = run(&mut s, json!({}));
        assert_eq!(r["text"], "");
        assert_eq!(r["valid"], false);
        assert!(s.execute("markers.exportYoutubeChapters", json!({"path": ""})).is_err());
        assert!(s.execute("markers.exportYoutubeChapters", json!({"path": 3})).is_err());
    }

    #[test]
    fn export_leaves_the_project_unchanged() {
        let mut s = demo();
        chapter(&mut s, 0.0, "Intro");
        let before = s.project.clone();
        let undo = s.history.undo.len();
        run(&mut s, json!({}));
        assert_eq!(*s.project, *before);
        assert_eq!(s.history.undo.len(), undo);
    }
}
