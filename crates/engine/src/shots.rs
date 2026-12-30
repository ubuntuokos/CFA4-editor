//! File ▸ Export ▸ Batch Shots from Markers…: one export per shot of a sequence, each queued
//! with its own time range and a file named after the shot (plan CFA4-UNREAL-CAPABILITY-ADAPTATION-001
//! D-2: the "one scene, several outputs" batch of a Movie Render Queue, from timeline sections).
//!
//! | command | menu | what it does |
//! |---|---|---|
//! | `export.batchShots` | File ▸ Export ▸ Batch Shots from Markers… | cuts the sequence into shots and queues one export per shot |
//!
//! Shots come from `shots` (an explicit list of `{"name", "startTime"|"startSeconds"|"startFrame"|"startTimecode",
//! "endTime"|…}`) or, by default, from the sequence markers (`kind` limits them to one marker kind):
//! a marker with a duration is its own shot; a marker without one runs to the next selected
//! marker, or to the end of the sequence. Shots are named after their marker (`Shot N` when it has
//! no name); repeated names get ` (2)`, ` (3)`…. Nothing is changed in the sequence (no copy is
//! made), so a batch is no undo step. A marker's `shotRef` (`markers.add` / `markers.edit`, PS-2) goes
//! with its shot into the result and into the queued item, so the rendered file can be traced back
//! to the planned shot. At most [`MAX_SHOTS`] shots per run. The queue settings
//! (`preset`, `settings`, `start`, `wait`, `loudnessLufs`) are those of `export.queue.add`;
//! `exportPath` is the folder of the files.

use cfa4_project::MarkerKind;
use cfa4_time::{Tick, TimeRange};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, has_seq, str_p, time_p};
use crate::{Result, Session};

/// Most shots one run queues.
pub const MAX_SHOTS: usize = 500;

/// One shot: its name and its range in the sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub name: String,
    pub range: TimeRange,
    /// The marker's shot reference, only when it is a well-formed UUID.
    pub shot_ref: Option<String>,
}

/// `text` as a shot reference: a UUID in the 36-character hyphenated form, lower-cased.
pub(crate) fn shot_ref_of(text: &str) -> Option<String> {
    if text.len() != 36 {
        return None;
    }
    uuid::Uuid::try_parse(text).ok().map(|u| u.hyphenated().to_string())
}

/// The `shotRef` of `p`: `None` when absent (leave as it is), `Some(None)` for `""` or `null`
/// (clear it), an error when it is not a UUID.
pub(crate) fn shot_ref_param(p: &Value, cmd: &str) -> Result<Option<Option<String>>> {
    match p.get("shotRef") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(t)) if t.trim().is_empty() => Ok(Some(None)),
        Some(v) => {
            v.as_str().and_then(|t| shot_ref_of(t.trim())).map(|r| Some(Some(r))).ok_or_else(|| bad(cmd, "`shotRef` must be a UUID (8-4-4-4-12 hex digits)"))
        }
    }
}

/// The marker kind named by `kind` (case-insensitive); `None` for "all".
fn kind_of(cmd: &str, name: &str) -> Result<Option<MarkerKind>> {
    Ok(match name.to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
        "all" | "" => None,
        "comment" => Some(MarkerKind::Comment),
        "chapter" => Some(MarkerKind::Chapter),
        "segmentation" => Some(MarkerKind::Segmentation),
        "weblink" => Some(MarkerKind::WebLink),
        "flashcue" => Some(MarkerKind::FlashCue),
        other => return Err(bad(cmd, format!("kind `{other}`: all | comment | chapter | segmentation | webLink | flashCue"))),
    })
}

/// The shots of a list of markers `(start, duration, name, shot_ref)` in a sequence of length `end`. Pure and
/// total: a marker outside `0..end` or an empty range is skipped, never an error or a panic.
pub fn shots_from_markers(markers: &[(Tick, Tick, String, Option<String>)], end: Tick) -> Vec<Shot> {
    let mut sorted: Vec<&(Tick, Tick, String, Option<String>)> = markers.iter().collect();
    sorted.sort_by_key(|m| m.0);
    let mut out = Vec::new();
    for (i, m) in sorted.iter().enumerate() {
        let start = m.0.max(Tick::ZERO);
        let stop = if m.1 > Tick::ZERO {
            Tick(m.0.0.saturating_add(m.1.0))
        } else {
            // the next marker that starts later (two markers at one time do not make an empty shot)
            sorted.iter().skip(i + 1).map(|n| n.0).find(|t| *t > m.0).unwrap_or(end)
        };
        let stop = stop.min(end);
        if stop <= start {
            continue;
        }
        let name = if m.2.trim().is_empty() { format!("Shot {}", out.len() + 1) } else { m.2.trim().to_string() };
        let shot_ref = m.3.as_deref().and_then(shot_ref_of);
        out.push(Shot { name, range: TimeRange::from_bounds(start, stop), shot_ref });
    }
    out
}

fn explicit_shots(s: &Session, cmd: &str, list: &[Value], end: Tick) -> Result<Vec<Shot>> {
    let mut out = Vec::new();
    for (i, v) in list.iter().enumerate() {
        let a = time_p(s, v, "start").ok_or_else(|| bad(cmd, format!("shots[{i}]: need start (startTime / startSeconds / startFrame / startTimecode)")))?;
        let b = time_p(s, v, "end").ok_or_else(|| bad(cmd, format!("shots[{i}]: need end (endTime / endSeconds / endFrame / endTimecode)")))?;
        if a < Tick::ZERO || b <= a || b > end {
            return Err(bad(cmd, format!("shots[{i}]: the range must lie inside the sequence and end after it starts")));
        }
        let name = str_p(v, "name").map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| format!("Shot {}", i + 1));
        out.push(Shot { name, range: TimeRange::from_bounds(a, b), shot_ref: None });
    }
    Ok(out)
}

fn batch(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "export.batchShots";
    let seq = crate::export_tools::sequence_param(s, p, CMD)?;
    let q = s.project.sequence(seq).ok_or_else(|| bad(CMD, "not a sequence"))?;
    let end = q.duration();
    let shots = match p.get("shots") {
        Some(Value::Array(list)) => explicit_shots(s, CMD, list, end)?,
        Some(Value::Null) | None => {
            let kind = kind_of(CMD, str_p(p, "kind").unwrap_or("all"))?;
            let markers: Vec<_> =
                q.markers.iter().filter(|m| kind.is_none_or(|k| m.kind == k)).map(|m| (m.start, m.duration, m.name.clone(), m.shot_ref.clone())).collect();
            shots_from_markers(&markers, end)
        }
        Some(_) => return Err(bad(CMD, "`shots` must be a list")),
    };
    if shots.is_empty() {
        return Err(bad(CMD, "no shots: the sequence has no markers inside it (or `shots` is empty)"));
    }
    if shots.len() > MAX_SHOTS {
        return Err(bad(CMD, format!("{} shots; at most {MAX_SHOTS} per run", shots.len())));
    }
    let base = s.project.item(seq).map(|i| i.name.clone()).unwrap_or_else(|| "Sequence".into());
    let folder = match str_p(p, "exportPath").map(crate::export_tools::expand_home) {
        Some(f) => std::path::PathBuf::from(f),
        None => crate::export_tools::default_export_dir(s),
    };
    let start_now = bool_p(p, "start").unwrap_or(false);
    let wait = p.get("wait").cloned();
    let mut taken = std::collections::HashSet::new();
    let mut added = Vec::new();
    let mut out_shots = Vec::new();
    let last = shots.len() - 1;
    for (i, shot) in shots.iter().enumerate() {
        let label = crate::variants::unique(crate::variants::file_safe(&shot.name), &mut taken);
        let path = folder.join(format!("{} – {label}", crate::variants::file_safe(&base)));
        let mut q = json!({
            "sequence": seq.0,
            "range": {"mode": "custom", "startTime": shot.range.start.0, "endTime": shot.range.end().0},
            "path": path.to_string_lossy(),
        });
        for k in ["preset", "settings", "loudnessLufs", "qc"] {
            if let Some(v) = p.get(k) {
                q[k] = v.clone();
            }
        }
        if let Some(r) = &shot.shot_ref {
            q["shotRef"] = json!(r);
        }
        // the queue starts once, after the last shot is in it
        if start_now && i == last {
            q["start"] = json!(true);
            if let Some(w) = &wait {
                q["wait"] = w.clone();
            }
        }
        let r = s.execute("export.queue.add", q)?;
        let ids = r["added"].as_array().cloned().unwrap_or_default();
        out_shots.push(json!({"name": label, "startTime": shot.range.start.0, "endTime": shot.range.end().0, "shotRef": shot.shot_ref, "queued": ids}));
        added.extend(ids);
    }
    Ok(json!({"shots": out_shots, "queued": added}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "export.batchShots",
        label: "Batch Shots from Markers…",
        menu: &["File", "Export"],
        shortcut: None,
        params: r#"{"sequence":id?,"kind":str="all","shots":[{"name":str?,"startTime|startSeconds|startFrame|startTimecode":..,"endTime|…":..}]?,"preset":str?,"exportPath":folder?,"start":bool=false,"wait":bool?}"#,
        enabled: has_seq,
        run: batch,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f64) -> Tick {
        Tick::from_seconds_f64(x)
    }

    fn m(start: f64, dur: f64, name: &str) -> (Tick, Tick, String, Option<String>) {
        (s(start), s(dur), name.to_string(), None)
    }

    #[test]
    fn a_marker_without_duration_runs_to_the_next_one_and_the_last_to_the_end() {
        let shots = shots_from_markers(&[m(4.0, 0.0, "B"), m(0.0, 0.0, "A"), m(9.0, 0.0, "")], s(12.0));
        let got: Vec<(&str, f64, f64)> = shots.iter().map(|x| (x.name.as_str(), x.range.start.seconds(), x.range.end().seconds())).collect();
        assert_eq!(got, vec![("A", 0.0, 4.0), ("B", 4.0, 9.0), ("Shot 3", 9.0, 12.0)]);
    }

    #[test]
    fn a_marker_with_duration_is_its_own_shot_and_hostile_markers_are_skipped() {
        let shots =
            shots_from_markers(&[m(1.0, 2.0, "x"), m(5.0, 0.0, "same"), m(5.0, 0.0, "dup"), m(20.0, 1.0, "after the end"), m(-3.0, 1.0, "before")], s(10.0));
        let got: Vec<(&str, f64, f64)> = shots.iter().map(|x| (x.name.as_str(), x.range.start.seconds(), x.range.end().seconds())).collect();
        // "before" starts at -3 (clamped to 0) and ends at -2: empty, skipped; the one after the end is empty too
        assert_eq!(got, vec![("x", 1.0, 3.0), ("same", 5.0, 10.0), ("dup", 5.0, 10.0)]);
        assert!(shots_from_markers(&[], s(10.0)).is_empty());
        assert!(shots_from_markers(&[(Tick(i64::MAX), Tick(i64::MAX), "x".into(), None)], s(10.0)).is_empty());
    }
}

#[cfg(test)]
mod command_tests {
    use serde_json::json;

    use crate::Session;

    fn queue(s: &mut Session) -> Vec<serde_json::Value> {
        s.execute("export.queue.list", json!({})).unwrap()["items"].as_array().unwrap().clone()
    }

    /// Markers cut the demo sequence into shots; each is queued with its own range and file name, the
    /// sequence itself is not changed, and a sequence without markers (or a bad `kind`) is an error.
    #[test]
    fn markers_become_queued_shots_with_their_own_ranges_and_names() {
        let dir = std::env::temp_dir().join(format!("cfa4-shots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let had = s.active_sequence().map(|q| q.markers.iter().filter(|m| m.kind == cfa4_project::MarkerKind::Segmentation).count()).unwrap_or(0);
        for (t, n) in [(0.0, "Intro"), (1.0, "Intro"), (2.0, "Finale / End")] {
            s.execute("markers.add", json!({"time": (t * 254_016_000_000f64) as i64, "name": n, "kind": "segmentation"})).unwrap();
        }
        let before = s.project.clone();
        assert!(s.execute("export.batchShots", json!({"kind": "nonsense"})).is_err());
        let r = s.execute("export.batchShots", json!({"kind": "segmentation", "exportPath": dir.to_string_lossy(), "format": "wav"})).unwrap();
        let names: Vec<&str> = r["shots"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), had + 3, "{names:?}");
        assert_eq!(&names[names.len() - 3..], ["Intro", "Intro (2)", "Finale _ End"], "{names:?}");
        let items = queue(&mut s);
        assert_eq!(items.len(), had + 3, "{items:?}");
        let paths: Vec<&str> = items.iter().map(|i| i["settings"]["path"].as_str().or(i["path"].as_str()).unwrap_or("")).collect();
        assert!(paths[paths.len() - 3..].iter().all(|p| p.contains("Intro") || p.contains("Finale")), "{paths:?}");
        assert!(std::sync::Arc::ptr_eq(&before, &s.project), "a batch must not edit the sequence");
    }

    #[test]
    fn explicit_shots_are_checked_against_the_sequence() {
        let dir = std::env::temp_dir().join(format!("cfa4-shots-explicit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let p = |shots: serde_json::Value| json!({"shots": shots, "exportPath": dir.to_string_lossy(), "format": "wav"});
        assert!(s.execute("export.batchShots", p(json!([{"startSeconds": 2, "endSeconds": 1}]))).is_err());
        assert!(s.execute("export.batchShots", p(json!([{"startSeconds": -1, "endSeconds": 1}]))).is_err());
        assert!(s.execute("export.batchShots", p(json!([{"startSeconds": 0, "endSeconds": 1e9}]))).is_err());
        assert!(s.execute("export.batchShots", p(json!([{"name": "no end", "startSeconds": 0}]))).is_err());
        assert!(s.execute("export.batchShots", p(json!([]))).is_err());
        assert!(queue(&mut s).is_empty(), "a refused batch queues nothing");
        let r =
            s.execute("export.batchShots", p(json!([{"name": "a", "startSeconds": 0, "endSeconds": 0.5}, {"startSeconds": 0.5, "endSeconds": 1}]))).unwrap();
        assert_eq!(r["queued"].as_array().unwrap().len(), 2);
        assert_eq!(r["shots"][1]["name"], "Shot 2");
    }

    /// PS-2: the marker's `shotRef` survives undo / redo and a save, and travels with the batch
    /// into the result and the queued item; a bad one is refused and changes nothing.
    #[test]
    fn a_shot_reference_goes_from_the_marker_to_the_queued_export() {
        const REF: &str = "0198c2a4-7b1e-7c3a-9f10-1a2b3c4d5e6f";
        let dir = std::env::temp_dir().join(format!("cfa4-shots-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        for bad in [json!("shot-7"), json!(REF.replace('-', "")), json!(7), json!(format!("{{{REF}}}"))] {
            let before = s.project.clone();
            assert!(s.execute("markers.add", json!({"time": 0, "shotRef": bad.clone()})).is_err(), "{bad}");
            assert!(std::sync::Arc::ptr_eq(&before, &s.project), "{bad}");
        }
        let id = s.execute("markers.add", json!({"time": 0, "name": "A", "kind": "segmentation"})).unwrap()["marker"].as_u64().unwrap();
        let of = |s: &Session| s.active_sequence().unwrap().markers.iter().find(|m| m.id.0 == id).unwrap().shot_ref.clone();
        assert_eq!(of(&s), None);
        s.execute("markers.edit", json!({"marker": id, "shotRef": REF.to_uppercase()})).unwrap();
        assert_eq!(of(&s).as_deref(), Some(REF));
        assert!(s.execute("markers.edit", json!({"marker": id, "shotRef": "nope"})).is_err());
        // another edit leaves it, undo takes it away, redo brings it back
        s.execute("markers.edit", json!({"marker": id, "name": "B"})).unwrap();
        assert_eq!(of(&s).as_deref(), Some(REF));
        s.execute("edit.undo", json!({})).unwrap();
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(of(&s), None);
        s.execute("edit.redo", json!({})).unwrap();
        s.execute("edit.redo", json!({})).unwrap();
        assert_eq!(of(&s).as_deref(), Some(REF));
        let saved = serde_json::to_string(s.active_sequence().unwrap()).unwrap();
        let loaded: cfa4_project::Sequence = serde_json::from_str(&saved).unwrap();
        assert!(loaded.markers.iter().any(|m| m.shot_ref.as_deref() == Some(REF)));
        let r = s.execute("export.batchShots", json!({"kind": "segmentation", "exportPath": dir.to_string_lossy(), "format": "wav"})).unwrap();
        let shot = r["shots"].as_array().unwrap().iter().find(|x| x["name"] == "B").unwrap();
        assert_eq!(shot["shotRef"], REF);
        let items = queue(&mut s);
        let item = items.iter().find(|i| i["id"] == shot["queued"][0]).unwrap();
        assert_eq!(item["shotRef"], REF);
        s.execute("markers.edit", json!({"marker": id, "shotRef": ""})).unwrap();
        assert_eq!(of(&s), None);
        assert!(s.execute("export.queue.add", json!({"shotRef": "nope", "format": "wav", "path": dir.to_string_lossy()})).is_err());
    }
}
