//! Quick Clip F5: variants of one quick clip (CFA4-CFA3-CREATIVE-001 1.0 §5.3).
//!
//! | command | menu | what it does |
//! |---|---|---|
//! | `quickClip.variants` | – (quick-mode window, Export step) | one sequence per row of the variant table (hook, call to action, narrator, language, aspect), each queued for export |
//!
//! Every variant is a copy of the quick clip ([`crate::social::copy_sequence`], or a reframed copy
//! for another aspect): its clips point at the same media, captions and transcripts, so what the
//! variants share is stored once and only the differences are new. A **hook** is a text layer at
//! the start, a **call to action** one at the end (both above the clips, outside the platforms'
//! bottom bars); a **narrator** or a **language** dubs the variant ([`crate::quick_clip_dub`]: the
//! installed voices only, another language only through an installed translation model, else
//! refused before anything changes, plan 1.0 L-4). The whole table is one undo step; a row that
//! cannot be made makes none of them. The variants are exported separately: each one is its own
//! sequence and its own export-queue entry.

use std::collections::HashSet;

use cfa4_project::ItemId;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, f64_p, str_p};
use crate::quick_clip::{QUICK_CLIP_KEY, marked};
use crate::social::{REFRAMED_ASPECT, REFRAMED_FROM, aspect_p};
use crate::{EngineError, Result, Session};

const CMD: &str = "quickClip.variants";
/// Item metadata of a variant: the id of the quick clip it was made from…
pub const VARIANT_OF_KEY: &str = "CFA4 Quick Clip Variant Of";
/// …and its row of the table (JSON: name, hook, cta, voice, language, aspect).
pub const VARIANT_KEY: &str = "CFA4 Quick Clip Variant";
/// At most this many variants in one table.
pub const MAX_VARIANTS: usize = 20;
/// Longest hook or call to action (characters).
pub const MAX_TEXT: usize = 300;
/// Longest variant name (characters, before it is made file-safe).
const MAX_NAME: usize = 120;
/// How long the hook and the call to action stay on screen by default (seconds).
pub const DEFAULT_SECONDS: f64 = 3.0;
const MAX_SECONDS: f64 = 60.0;

/// One row of the variant table, checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: Option<String>,
    pub hook: Option<String>,
    pub cta: Option<String>,
    pub voice: Option<String>,
    pub language: Option<String>,
    pub aspect: Option<&'static str>,
}

impl Row {
    fn json(&self) -> Value {
        json!({"name": self.name, "hook": self.hook, "cta": self.cta, "voice": self.voice, "language": self.language, "aspect": self.aspect})
    }

    /// The `quickClip.dub` options this row asks for (None: the variant keeps the quick clip's sound).
    fn dub_params(&self, original: &str) -> Option<Value> {
        if self.voice.is_none() && self.language.is_none() {
            return None;
        }
        let mut p = json!({"original": original});
        if let Some(v) = &self.voice {
            p["voice"] = json!(v);
        }
        if let Some(l) = &self.language {
            p["language"] = json!(l);
        }
        Some(p)
    }
}

/// A text field of a row: absent, null or blank is None; not a string or too long is an error.
fn text(v: &Value, key: &str, max: usize, at: usize) -> Result<Option<String>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) => {
            let t = t.trim();
            if t.is_empty() {
                Ok(None)
            } else if t.chars().count() > max {
                Err(bad(CMD, format!("variant {at}: `{key}` is longer than {max} characters")))
            } else if t.chars().any(|c| c.is_control() && c != '\n') {
                Err(bad(CMD, format!("variant {at}: `{key}` has control characters")))
            } else {
                Ok(Some(t.to_string()))
            }
        }
        Some(_) => Err(bad(CMD, format!("variant {at}: `{key}` must be text"))),
    }
}

/// The rows of `variants`, checked (no project access).
pub fn rows(p: &Value) -> Result<Vec<Row>> {
    let list = p.get("variants").and_then(Value::as_array).ok_or_else(|| bad(CMD, "need `variants`: a list of rows"))?;
    if list.is_empty() {
        return Err(bad(CMD, "the variant table is empty"));
    }
    if list.len() > MAX_VARIANTS {
        return Err(bad(CMD, format!("{} variants; at most {MAX_VARIANTS} in one table", list.len())));
    }
    let mut out = Vec::with_capacity(list.len());
    for (i, v) in list.iter().enumerate() {
        let at = i + 1;
        if !v.is_object() {
            return Err(bad(CMD, format!("variant {at} must be an object")));
        }
        let aspect = match text(v, "aspect", 8, at)? {
            None => None,
            Some(a) => Some(aspect_p(&a).ok_or_else(|| bad(CMD, format!("variant {at}: unknown aspect `{a}`; use 9:16, 1:1, 4:5 or 16:9")))?.0),
        };
        out.push(Row {
            name: text(v, "name", MAX_NAME, at)?,
            hook: text(v, "hook", MAX_TEXT, at)?,
            cta: text(v, "cta", MAX_TEXT, at)?,
            voice: text(v, "voice", 64, at)?,
            language: text(v, "language", 16, at)?,
            aspect,
        });
    }
    Ok(out)
}

fn seconds(p: &Value, key: &str) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(DEFAULT_SECONDS),
        Some(_) => {
            let v = f64_p(p, key).ok_or_else(|| bad(CMD, format!("`{key}` must be a number of seconds")))?;
            if v.is_finite() && v > 0.0 && v <= MAX_SECONDS {
                Ok(v)
            } else {
                Err(bad(CMD, format!("`{key}` must be more than 0 and at most {MAX_SECONDS} seconds")))
            }
        }
    }
}

/// The variants made from quick clip `seq` that still exist, oldest first.
pub fn variants_of(s: &Session, seq: ItemId) -> Vec<ItemId> {
    let from = seq.0.to_string();
    let mut v: Vec<ItemId> = s.project.sequences().filter(|i| i.metadata.get(VARIANT_OF_KEY) == Some(&from)).map(|i| i.id).collect();
    v.sort();
    v
}

/// The `variants` entry of `quickClip.state`.
pub fn variants_json(s: &Session, seq: ItemId) -> Value {
    Value::Array(
        variants_of(s, seq)
            .into_iter()
            .filter_map(|id| {
                let it = s.project.item(id)?;
                let row = it.metadata.get(VARIANT_KEY).and_then(|r| serde_json::from_str::<Value>(r).ok()).unwrap_or(Value::Null);
                Some(json!({"sequence": id.0, "name": it.name, "row": row}))
            })
            .collect(),
    )
}

/// A text layer `text` from `at` for `secs` in the open sequence, at `(x, y)` (fractions of the
/// frame); returns its clip.
fn text_layer(s: &mut Session, text: &str, at: i64, secs: f64, y: f64) -> Result<u64> {
    let (w, h) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or(EngineError::NoSequence)?;
    let size = (f64::from(h.min(w.saturating_mul(2))) / 20.0).clamp(24.0, 200.0).round();
    let r = s.execute(
        "graphics.newText",
        json!({"text": text, "position": [f64::from(w) / 2.0, f64::from(h) * y], "size": size, "seconds": secs, "time": at, "newClip": true}),
    )?;
    r["clip"].as_u64().ok_or_else(|| EngineError::Other("no text clip was made".into()))
}

fn variants(s: &mut Session, p: &Value) -> Result<Value> {
    let src = marked(s).ok_or_else(|| bad(CMD, "there is no quick clip yet: open media in the quick mode first"))?;
    let list = rows(p)?;
    let hook_secs = seconds(p, "hookSeconds")?;
    let cta_secs = seconds(p, "ctaSeconds")?;
    let original = match str_p(p, "original") {
        None => "lower",
        Some(o) => crate::quick_clip_dub::ORIGINAL
            .iter()
            .copied()
            .find(|x| *x == o)
            .ok_or_else(|| bad(CMD, format!("unknown `original` `{o}`; use lower, mute or keep")))?,
    };
    let export = bool_p(p, "export").unwrap_or(true);
    let duration = s.project.sequence(src).ok_or(EngineError::NoSequence)?.duration();
    if duration.0 <= 0 {
        return Err(bad(CMD, "the quick clip is empty"));
    }
    // every row is checked before any variant is made: a voice of another language, or a
    // language no installed model translates into, refuses the whole table
    for (i, r) in list.iter().enumerate() {
        if let Some(d) = r.dub_params(original) {
            crate::quick_clip_dub::check_options(s, &d, src).map_err(|e| bad(CMD, format!("variant {}: {e}", i + 1)))?;
        }
    }
    let base = s.project.item(src).map(|i| i.name.clone()).unwrap_or_else(|| "Quick Clip".into());
    let src_meta = s.project.item(src).map(|i| i.metadata.clone()).unwrap_or_default();
    let mut taken: HashSet<String> = s.project.sequences().map(|i| i.name.to_lowercase()).collect();
    let made = s.edit_group("Quick Clip Variants", |s| {
        let mut made: Vec<(ItemId, String, Value)> = Vec::with_capacity(list.len());
        for (i, r) in list.iter().enumerate() {
            let label = r.name.as_deref().map(crate::variants::file_safe).unwrap_or_else(|| format!("Variant {}", i + 1));
            let name = crate::variants::unique(format!("{base} – {label}"), &mut taken);
            let own = s.project.sequence(src).and_then(|q| crate::social::aspect_of(crate::social::display_width(q), q.settings.height));
            let id = match r.aspect.and_then(aspect_p) {
                Some(a) if Some(a.0) != own => crate::social::reframe_sequence(s, src, a, Some(name.clone()))?,
                _ => crate::social::copy_sequence(s, src, &name, "Quick Clip Variant", |_, _| Ok(()))?,
            };
            // the variant knows its quick clip and its row; it keeps the quick clip's own
            // caption and dub tracks (same ids in the copy), but is not the quick clip and not a
            // reframed copy Social Deliverables or the aspect switch would reuse
            let row = r.json();
            let meta = src_meta.clone();
            s.edit("Quick Clip Variant", |pr, _| {
                let it = pr.item_mut(id).ok_or(EngineError::NoSequence)?;
                it.metadata = meta;
                for k in [QUICK_CLIP_KEY, REFRAMED_FROM, REFRAMED_ASPECT, VARIANT_OF_KEY, VARIANT_KEY] {
                    it.metadata.remove(k);
                }
                it.metadata.insert(VARIANT_OF_KEY.into(), src.0.to_string());
                it.metadata.insert(VARIANT_KEY.into(), row.to_string());
                Ok(())
            })?;
            s.execute("sequence.open", json!({"item": id.0}))?;
            let mut texts = json!({});
            if let Some(h) = &r.hook {
                texts["hook"] = json!(text_layer(s, h, 0, hook_secs.min(duration.seconds()), 0.22)?);
            }
            if let Some(c) = &r.cta {
                let end = s.project.sequence(id).map(|q| q.duration()).unwrap_or(duration);
                let secs = cta_secs.min(end.seconds());
                let at = (end - cfa4_time::Tick::from_seconds_f64(secs)).0.max(0);
                texts["cta"] = json!(text_layer(s, c, at, secs, 0.62)?);
            }
            let dubbed = match r.dub_params(original) {
                Some(d) => crate::quick_clip_dub::dub_in(s, &d, id)?,
                None => Value::Null,
            };
            made.push((id, name, json!({"texts": texts, "dubbed": dubbed})));
        }
        s.execute("sequence.open", json!({"item": src.0}))?;
        Ok(made)
    })?;
    let mut queued = Value::Array(Vec::new());
    if export {
        let mut q = json!({"sequences": made.iter().map(|(i, _, _)| i.0).collect::<Vec<_>>()});
        for k in ["preset", "start", "wait"] {
            if let Some(v) = p.get(k) {
                q[k] = v.clone();
            }
        }
        if let Some(v) = p.get("exportPath") {
            q["path"] = v.clone();
        }
        queued = s.execute("export.queue.add", q)?["added"].clone();
    }
    let mut out = crate::quick_clip::state_json(s);
    out["made"] = Value::Array(
        made.iter()
            .zip(&list)
            .map(|((id, name, extra), r)| json!({"sequence": id.0, "name": name, "row": r.json(), "texts": extra["texts"], "dubbed": extra["dubbed"]}))
            .collect(),
    );
    out["queued"] = queued;
    Ok(out)
}

fn has_quick_clip(s: &Session) -> std::result::Result<(), String> {
    marked(s).map(|_| ()).ok_or_else(|| "there is no quick clip yet".to_string())
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Quick Clip Variants",
        menu: &[],
        shortcut: None,
        params: r#"{"variants":[{"name":str?,"hook":str?,"cta":str?,"voice":str?,"language":str?,"aspect":"9:16|1:1|4:5|16:9"?}],"hookSeconds":f64=3,"ctaSeconds":f64=3,"original":"lower|mute|keep"="lower","export":bool=true,"exportPath":folder?,"preset":str?,"start":bool=false,"wait":bool?}"#,
        enabled: has_quick_clip,
        run: variants,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    }]
}
