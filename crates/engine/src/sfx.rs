//! Sound-effect commands (phase F7, decision C-11): `sfx.loadDir`, `sfx.search`, `sfx.get`,
//! `sfx.place`, `sfx.attribution`. The catalogue format is `cfa4-sfx`.
//!
//! * No sound ships with CFA4 (R6.4): the person points `sfx.loadDir` at a folder they filled from a
//!   source whose licence allows it. An entry is listed only when its licence is on the open list
//!   (R4.3), its file lies inside the folder and its SHA-256 matches.
//! * `sfx.place` checks the hash again just before importing (the file may have changed since the
//!   load), imports the file, records its id, licence, source and credit line on the project item
//!   and places it on an audio track, all as one undo step.
//! * `sfx.similar` ranks the catalogue by how much each sound is like a chosen one (acoustic
//!   features, no model). Analysis is bounded per call; the reply says how many are still to do.
//! * `sfx.attribution` lists the credit lines the project's sounds ask for, so they are not lost.
//! * Nothing here writes outside the project.

use cfa4_sfx::catalog::SoundProfile;
use cfa4_sfx::{Entry, Library, Rejected, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, f64_p, item_p, str_p};
use crate::{Result, Session};

/// Files one `sfx.similar` call analyses, so a large catalogue does not block the engine.
const ANALYSE_PER_CALL: usize = 100;
/// Seconds of a sound the profile is measured on.
const ANALYSE_SECONDS: i64 = 10;
const ANALYSE_RATE: u32 = 48_000;

const KEY_ID: &str = "sfx.id";
const KEY_LICENSE: &str = "sfx.license";
const KEY_SOURCE: &str = "sfx.source";
const KEY_ATTRIBUTION: &str = "sfx.attribution";

/// Licences that ask for a credit line (the rest of the open list does not).
const NEEDS_ATTRIBUTION: &[&str] = &["MIT", "Apache-2.0", "BSD-3-Clause", "CC-BY-4.0"];

fn row(e: &Entry) -> Value {
    json!({
        "id": e.id, "name": e.name, "tags": e.tags,
        "license": {"spdx": e.license.spdx, "source": e.license.source, "attribution": e.license.attribution},
    })
}

fn rejected_json(r: &[Rejected]) -> Vec<Value> {
    r.iter().map(|x| json!({"id": x.id, "reason": x.reason})).collect()
}

fn library<'a>(s: &'a Session, cmd: &str) -> Result<&'a Library> {
    s.sfx.as_ref().ok_or_else(|| bad(cmd, "no sound catalogue is loaded (use sfx.loadDir)"))
}

fn load_dir(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "sfx.loadDir";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path` (a folder with an sfx.json and the sound files it lists)"))?;
    let (mut lib, mut rejected) = Library::read(std::path::Path::new(path)).map_err(|e| bad(CMD, e.to_string()))?;
    let mut keep = Vec::new();
    for e in std::mem::take(&mut lib.entries) {
        // an unknown or closed licence does not enter the catalogue (R4.3)
        if cfa4_recipe::validate::ALLOWED_LICENSES.contains(&e.license.spdx.as_str()) {
            if NEEDS_ATTRIBUTION.contains(&e.license.spdx.as_str()) && e.license.attribution.as_deref().is_none_or(|a| a.trim().is_empty()) {
                rejected.push(Rejected { id: e.id, reason: format!("the licence {} asks for a credit line: add `attribution`", e.license.spdx) });
            } else {
                keep.push(e);
            }
        } else {
            rejected.push(Rejected { id: e.id, reason: format!("the licence `{}` is not on the open list", e.license.spdx) });
        }
    }
    lib.entries = keep;
    let out = json!({"name": lib.name, "sounds": lib.entries.len(), "rejected": rejected_json(&rejected)});
    // replaced as a whole: a failed read (the `?` above) leaves the previous catalogue
    s.sfx = Some(lib);
    Ok(out)
}

fn search(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "sfx.search";
    let lib = library(s, CMD)?;
    let limit = f64_p(p, "limit").filter(|n| *n >= 1.0).map_or(50, |n| n.min(200.0) as usize);
    let (hits, total) = lib.search(str_p(p, "query").unwrap_or(""), str_p(p, "tag"), limit);
    Ok(json!({"sounds": hits.into_iter().map(row).collect::<Vec<_>>(), "total": total}))
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "sfx.get";
    let lib = library(s, CMD)?;
    let id = str_p(p, "sfx").ok_or_else(|| bad(CMD, "need `sfx` (a sound id)"))?;
    let e = lib.get(id).ok_or_else(|| bad(CMD, format!("no sound `{id}` in the catalogue")))?;
    let mut r = row(e);
    r["sha256"] = json!(e.sha256);
    r["file"] = json!(lib.path_of(e).to_string_lossy());
    Ok(r)
}

/// The profile of one catalogue sound, or `None` when its file changed or cannot be decoded.
fn profile(s: &Session, root: &std::path::Path, e: &Entry) -> Option<SoundProfile> {
    cfa4_sfx::verify(root, e).ok()?;
    let src = s.media.open_file(&root.join(&e.file).to_string_lossy(), &*s.services).ok()?;
    let info = src.info();
    info.audio()?;
    let duration = info.duration;
    let cap = ANALYSE_SECONDS * i64::from(ANALYSE_RATE);
    let frames = duration.to_units_floor(i64::from(ANALYSE_RATE)).clamp(0, cap) as usize;
    if frames == 0 {
        return None;
    }
    let buf = src.audio(0, frames, ANALYSE_RATE).ok()?;
    let channels = buf.channels.len().max(1) as f32;
    let mono: Vec<f32> = (0..buf.frames()).map(|i| buf.channels.iter().filter_map(|c| c.get(i)).sum::<f32>() / channels).collect();
    Some(SoundProfile::measure(&mono, ANALYSE_RATE, Tick(duration.0)))
}

fn similar(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "sfx.similar";
    let lib = library(s, CMD)?;
    let id = str_p(p, "sfx").ok_or_else(|| bad(CMD, "need `sfx` (a sound id)"))?.to_string();
    let chosen = lib.get(&id).ok_or_else(|| bad(CMD, format!("no sound `{id}` in the catalogue")))?.clone();
    let limit = f64_p(p, "limit").filter(|n| *n >= 1.0).map_or(20, |n| n.min(200.0) as usize);
    let root = lib.root.clone();
    // the chosen sound first, then those not analysed yet
    let todo: Vec<Entry> = std::iter::once(&chosen)
        .chain(lib.entries.iter().filter(|e| e.id != id))
        .filter(|e| !lib.profiles.contains_key(&e.id))
        .take(ANALYSE_PER_CALL)
        .cloned()
        .collect();
    let done: Vec<(String, Option<SoundProfile>)> = todo.iter().map(|e| (e.id.clone(), profile(s, &root, e))).collect();
    let lib = s.sfx.as_mut().ok_or_else(|| bad(CMD, "no sound catalogue is loaded (use sfx.loadDir)"))?;
    lib.profiles.extend(done);
    let Some(Some(wanted)) = lib.profiles.get(&id).copied() else {
        return Err(bad(CMD, format!("the sound `{id}` cannot be analysed (it changed, or it cannot be decoded)")));
    };
    let (mut pending, mut failed) = (0usize, 0usize);
    let mut hits: Vec<(f32, &Entry)> = Vec::new();
    for e in lib.entries.iter().filter(|e| e.id != id) {
        match lib.profiles.get(&e.id) {
            Some(Some(other)) => hits.push((wanted.distance(other), e)),
            Some(None) => failed += 1,
            None => pending += 1,
        }
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    hits.truncate(limit);
    let rows: Vec<Value> = hits
        .into_iter()
        .map(|(distance, e)| {
            let mut r = row(e);
            r["distance"] = json!(distance);
            r
        })
        .collect();
    Ok(json!({"sfx": id, "sounds": rows, "pending": pending, "failed": failed}))
}

fn place(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "sfx.place";
    let lib = library(s, CMD)?;
    let id = str_p(p, "sfx").ok_or_else(|| bad(CMD, "need `sfx` (a sound id)"))?;
    let e = lib.get(id).ok_or_else(|| bad(CMD, format!("no sound `{id}` in the catalogue")))?.clone();
    // the file may have changed since the load: refuse rather than place something else
    cfa4_sfx::verify(&lib.root, &e).map_err(|r| bad(CMD, format!("the sound `{id}` cannot be used: {r}")))?;
    let path = lib.path_of(&e).to_string_lossy().into_owned();
    s.edit_group("Place Sound Effect", |s| {
        let r = s.execute("file.import", json!({"paths": [path]}))?;
        let item = r["items"].as_array().and_then(|a| a.first()).and_then(Value::as_u64).ok_or_else(|| bad(CMD, "the sound could not be imported"))?;
        let item_id = item_p(&json!({"item": item}), "item").ok_or_else(|| bad(CMD, "the sound could not be imported"))?;
        s.edit("Set Sound Credit", |pr, _| {
            let it = pr.item_mut(item_id).ok_or_else(|| bad(CMD, "the imported item is gone"))?;
            it.metadata.insert(KEY_ID.into(), e.id.clone());
            it.metadata.insert(KEY_LICENSE.into(), e.license.spdx.clone());
            it.metadata.insert(KEY_SOURCE.into(), e.license.source.clone());
            match &e.license.attribution {
                Some(a) => it.metadata.insert(KEY_ATTRIBUTION.into(), a.clone()),
                None => it.metadata.remove(KEY_ATTRIBUTION),
            };
            Ok(())
        })?;
        let mut place = json!({"item": item, "video": false});
        for k in ["time", "frame", "seconds", "audioTrack"] {
            if let Some(v) = p.get(k) {
                place[k] = v.clone();
            }
        }
        let placed = s.execute("timeline.place", place)?;
        Ok(json!({"sfx": e.id, "item": item, "clips": placed["clips"], "license": e.license.spdx}))
    })
}

fn attribution(s: &mut Session, _p: &Value) -> Result<Value> {
    let mut seen: Vec<(String, String, String, String)> = Vec::new();
    for it in s.project.items.values() {
        let Some(id) = it.metadata.get(KEY_ID) else { continue };
        let row = (
            id.clone(),
            it.metadata.get(KEY_LICENSE).cloned().unwrap_or_default(),
            it.metadata.get(KEY_SOURCE).cloned().unwrap_or_default(),
            it.metadata.get(KEY_ATTRIBUTION).cloned().unwrap_or_default(),
        );
        if !seen.contains(&row) {
            seen.push(row);
        }
    }
    seen.sort();
    let sounds: Vec<Value> = seen.iter().map(|(i, l, src, a)| json!({"sfx": i, "license": l, "source": src, "attribution": a})).collect();
    let credits: Vec<&str> = seen.iter().map(|r| r.3.as_str()).filter(|a| !a.is_empty()).collect();
    Ok(json!({"sounds": sounds, "credits": credits}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "sfx.loadDir",
            label: "Load Sound Catalogue",
            menu: &[],
            shortcut: None,
            params: r#"{"path":str (a folder with an sfx.json and the sound files it lists; no symbolic link)}"#,
            enabled: always,
            run: load_dir,
            journal: false,
        },
        CommandSpec {
            id: "sfx.search",
            label: "Search Sounds",
            menu: &[],
            shortcut: None,
            params: r#"{"query":str?,"tag":str?,"limit":int? (1..200, default 50)}"#,
            enabled: always,
            run: search,
            journal: false,
        },
        CommandSpec { id: "sfx.get", label: "Sound Details", menu: &[], shortcut: None, params: r#"{"sfx":id}"#, enabled: always, run: get, journal: false },
        CommandSpec {
            id: "sfx.similar",
            label: "Find Similar Sounds",
            menu: &[],
            shortcut: None,
            params: r#"{"sfx":id,"limit":int? (1..200, default 20)}"#,
            enabled: always,
            run: similar,
            journal: false,
        },
        CommandSpec {
            id: "sfx.place",
            label: "Place Sound Effect",
            menu: &[],
            shortcut: None,
            params: r#"{"sfx":id,"time"|"frame"|"seconds":..?,"audioTrack":trackId|"new"?}"#,
            enabled: always,
            run: place,
            journal: true,
        },
        CommandSpec {
            id: "sfx.attribution",
            label: "Sound Credits",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: attribution,
            journal: false,
        },
    ]
}
