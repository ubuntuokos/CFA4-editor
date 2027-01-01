//! `external.import` and `external.list` (CFA4-VIDEO-EXTERNAL-SOURCES-001, phase F4, source S0): the
//! user's own SRT, WebVTT, transcript-JSON and oEmbed-JSON files, read from disk, with an
//! [`ExternalRecord`] saying where the data came from. Nothing here opens a connection.
//!
//! The file is untrusted: its size is bounded before it is parsed, only the allowed oEmbed fields
//! are kept (never `html`, plan §4.4), a URL that is not `https://` is dropped, and the record is
//! passed through [`repair_external`] before it enters the project. The import and its record are
//! one undo step.
//!
//! **Transcript JSON** (`file:transcript-json`): `{"language":"en","speakers":["Ann"],"words":
//! [{"text":"Hello","start":0.2,"end":0.5,"speaker":0}]}`. Times are seconds of media time and
//! become exact ticks when read; `speakers` may hold names or `{"name": …}` objects.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use cfa4_project::external::{ALLOWED_FIELDS, MAX_FIELDS};
use cfa4_project::{ExternalRecord, ItemId, Produced, Retrieval, Speaker, Transcript, Word, repair_external};
use cfa4_time::Tick;

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// The largest file the import reads (a transcript of a feature film is a few MiB).
pub const MAX_FILE_BYTES: usize = 32 << 20;
/// The most words one transcript file may hold.
pub const MAX_WORDS: usize = 2_000_000;
/// The most speakers one transcript file may hold.
pub const MAX_SPEAKERS: usize = 256;
/// The latest media time a word may have (seconds); keeps tick arithmetic far from overflow.
const MAX_SECONDS: f64 = 1.0e6;

/// What kind of file this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Srt,
    Vtt,
    TranscriptJson,
    OEmbedJson,
}

impl Kind {
    fn provider(self) -> &'static str {
        match self {
            Kind::Srt => "file:srt",
            Kind::Vtt => "file:vtt",
            Kind::TranscriptJson => "file:transcript-json",
            Kind::OEmbedJson => "file:oembed-json",
        }
    }
    fn format(self) -> &'static str {
        match self {
            Kind::Srt => "srt",
            Kind::Vtt => "vtt",
            Kind::TranscriptJson => "transcript-json",
            Kind::OEmbedJson => "oembed-json",
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The name of the file without its folders (the project never stores a path of the user's disk).
fn base_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn parse_json(path: &str, bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice(bytes).map_err(|e| EngineError::Other(format!("{}: not a JSON file ({e})", base_name(path))))
}

/// Decides what a file is: the extension first, and for `.json` the content.
fn detect(path: &str, bytes: &[u8]) -> Result<(Kind, Option<Value>)> {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("srt") => Ok((Kind::Srt, None)),
        Some("vtt" | "webvtt") => Ok((Kind::Vtt, None)),
        Some("json") => {
            let v = parse_json(path, bytes)?;
            let obj = v.as_object().ok_or_else(|| EngineError::Other(format!("{}: a JSON object was expected", base_name(path))))?;
            if obj.contains_key("words") {
                Ok((Kind::TranscriptJson, Some(v)))
            } else if obj.contains_key("type") && obj.contains_key("version") {
                Ok((Kind::OEmbedJson, Some(v)))
            } else {
                Err(EngineError::Other(format!("{}: neither a transcript (`words`) nor oEmbed metadata (`type` and `version`)", base_name(path))))
            }
        }
        _ => Err(EngineError::Other(format!("{}: only .srt, .vtt and .json files can be imported", base_name(path)))),
    }
}

/// A JSON value as the text of an oEmbed field: strings and numbers only.
fn field_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The oEmbed fields this project keeps (oembed.com §2.3.4, never `html`).
fn oembed_fields(v: &Value) -> Result<BTreeMap<String, String>> {
    let obj = v.as_object().ok_or_else(|| EngineError::Other("oEmbed metadata must be a JSON object".into()))?;
    let version = obj.get("version").and_then(field_text).unwrap_or_default();
    if version != "1.0" {
        return Err(EngineError::Other(format!("oEmbed version {version:?} is not supported (only \"1.0\")")));
    }
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or_default();
    if !matches!(kind, "photo" | "video" | "link" | "rich") {
        return Err(EngineError::Other(format!("oEmbed type {kind:?} is not one of photo, video, link, rich")));
    }
    let mut fields = BTreeMap::new();
    for key in ALLOWED_FIELDS {
        if fields.len() >= MAX_FIELDS {
            break;
        }
        if let Some(text) = obj.get(*key).and_then(field_text) {
            fields.insert((*key).to_string(), text);
        }
    }
    Ok(fields)
}

/// Seconds read from a transcript file as a tick, or why not.
fn seconds_to_tick(v: Option<&Value>, what: &str, index: usize) -> Result<Tick> {
    let s = v.and_then(Value::as_f64).ok_or_else(|| EngineError::Other(format!("word {index}: `{what}` must be a number of seconds")))?;
    if !s.is_finite() || !(0.0..=MAX_SECONDS).contains(&s) {
        return Err(EngineError::Other(format!("word {index}: `{what}` ({s}) is outside 0 to {MAX_SECONDS} seconds")));
    }
    Ok(Tick::from_seconds_f64(s))
}

fn transcript_from_json(v: &Value) -> Result<Transcript> {
    let obj = v.as_object().ok_or_else(|| EngineError::Other("a transcript must be a JSON object".into()))?;
    let words = obj.get("words").and_then(Value::as_array).ok_or_else(|| EngineError::Other("`words` must be a list".into()))?;
    if words.len() > MAX_WORDS {
        return Err(EngineError::Other(format!("a transcript may hold at most {MAX_WORDS} words")));
    }
    let mut t = Transcript {
        language: obj.get("language").and_then(Value::as_str).unwrap_or_default().chars().take(16).collect(),
        source: "imported".into(),
        ..Default::default()
    };
    if let Some(list) = obj.get("speakers").and_then(Value::as_array) {
        for s in list.iter().take(MAX_SPEAKERS) {
            let name = s.as_str().or_else(|| s.get("name").and_then(Value::as_str)).unwrap_or_default();
            t.speakers.push(Speaker { name: name.chars().take(128).collect() });
        }
    }
    for (i, w) in words.iter().enumerate() {
        let text = w.get("text").and_then(Value::as_str).ok_or_else(|| EngineError::Other(format!("word {i}: `text` must be a string")))?;
        let start = seconds_to_tick(w.get("start"), "start", i)?;
        let end = seconds_to_tick(w.get("end"), "end", i)?;
        let mut word = Word::new(text.chars().take(256).collect::<String>(), start, end);
        if let Some(sp) = w.get("speaker").and_then(Value::as_u64) {
            if sp as usize >= MAX_SPEAKERS {
                return Err(EngineError::Other(format!("word {i}: speaker {sp} is out of range")));
            }
            word.speaker = Some(sp as u32);
        }
        t.words.push(word);
    }
    t.normalize();
    t.check().map_err(EngineError::Other)?;
    if t.words.is_empty() {
        return Err(EngineError::Other("the transcript has no words".into()));
    }
    Ok(t)
}

/// The record for one import: revision numbered after the earlier records of the same provider on
/// the item, and run through the project's repair rules.
fn make_record(
    s: &Session,
    item: ItemId,
    kind: Kind,
    path: &str,
    bytes: &[u8],
    fields: BTreeMap<String, String>,
    produced: Vec<Produced>,
) -> Result<ExternalRecord> {
    let revision = s
        .project
        .external
        .get(&item)
        .map_or(1, |v| v.iter().filter(|r| r.provider == kind.provider()).map(|r| r.revision).max().unwrap_or(0).saturating_add(1));
    let mut fields = fields;
    fields.insert("file_name".into(), base_name(path));
    fields.insert("format".into(), kind.format().into());
    let record = ExternalRecord {
        provider: kind.provider().into(),
        external_id: None,
        url: None,
        api_version: fields.get("version").cloned(),
        retrieval: Retrieval::UserFile { file_name: base_name(path) },
        content_sha256: sha256(bytes),
        licence: None,
        tos: None,
        fields,
        produced,
        revision,
    };
    let mut one = BTreeMap::from([(item, vec![record])]);
    repair_external(&mut one, &s.project.items);
    one.remove(&item).and_then(|mut v| v.pop()).ok_or_else(|| EngineError::Other("the import record was not valid".into()))
}

fn push_record(p: &mut cfa4_project::Project, item: ItemId, record: ExternalRecord) {
    p.external.entry(item).or_default().push(record);
}

fn media_target(s: &Session, p: &Value, cmd: &str) -> Result<ItemId> {
    let item = u64_p(p, "item").map(ItemId).ok_or_else(|| bad(cmd, "`item` is required for this kind of file"))?;
    if s.project.item(item).is_none() {
        return Err(bad(cmd, "no such project item"));
    }
    Ok(item)
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "external.import";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?.to_string();
    let bytes = s.services.read_file(&path).map_err(|e| EngineError::Other(format!("{}: {e}", base_name(&path))))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(EngineError::Other(format!("{}: larger than {} MiB", base_name(&path), MAX_FILE_BYTES >> 20)));
    }
    let (kind, json_value) = detect(&path, &bytes)?;
    match kind {
        Kind::Srt | Kind::Vtt => {
            let name = str_p(p, "name").map(str::to_string);
            let format = crate::captions::detect(&path, &bytes).ok_or_else(|| EngineError::Other(format!("{}: not a caption file", base_name(&path))))?;
            s.edit_group("Import External Captions", |s| {
                let r = crate::captions::import(s, &path, &bytes, format, name.as_deref(), None)?;
                let seq =
                    r.get("sequence").and_then(Value::as_u64).map(ItemId).ok_or_else(|| EngineError::Other("the caption import named no sequence".into()))?;
                let record = make_record(s, seq, kind, &path, &bytes, BTreeMap::new(), vec![Produced::Captions])?;
                let revision = record.revision;
                s.edit("Record External Source", |pr, _| {
                    push_record(pr, seq, record);
                    Ok(())
                })?;
                Ok(json!({"provider": kind.provider(), "item": seq.0, "revision": revision, "import": r}))
            })
        }
        Kind::TranscriptJson => {
            let item = media_target(s, p, CMD)?;
            let media = s.project.resolve_media(item).map(|(root, _, _)| root).ok_or_else(|| bad(CMD, "the item is not a media item"))?;
            let t = transcript_from_json(json_value.as_ref().unwrap_or(&Value::Null))?;
            let words = t.words.len();
            let mut fields = BTreeMap::new();
            if !t.language.is_empty() {
                fields.insert("language".into(), t.language.clone());
            }
            let record = make_record(s, media, kind, &path, &bytes, fields, vec![Produced::Transcript])?;
            let revision = record.revision;
            s.edit("Import External Transcript", move |pr, _| {
                pr.transcripts.insert(media, Arc::new(t));
                push_record(pr, media, record);
                Ok(())
            })?;
            Ok(json!({"provider": kind.provider(), "item": media.0, "revision": revision, "words": words}))
        }
        Kind::OEmbedJson => {
            let item = media_target(s, p, CMD)?;
            let fields = oembed_fields(json_value.as_ref().unwrap_or(&Value::Null))?;
            let keys: Vec<String> = fields.keys().cloned().collect();
            let record = make_record(s, item, kind, &path, &bytes, fields, vec![Produced::Metadata { keys: keys.clone() }])?;
            let revision = record.revision;
            let kept = record.fields.len();
            s.edit("Import External Metadata", move |pr, _| {
                push_record(pr, item, record);
                Ok(())
            })?;
            Ok(json!({"provider": kind.provider(), "item": item.0, "revision": revision, "fields": kept}))
        }
    }
}

fn record_json(r: &ExternalRecord) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.remove("produced");
    }
    json!({"record": v, "produced": r.produced.iter().map(|p| match p {
        Produced::Transcript => "transcript".to_string(),
        Produced::Captions => "captions".to_string(),
        Produced::Metadata { .. } => "metadata".to_string(),
        Produced::MediaFile => "mediaFile".to_string(),
    }).collect::<Vec<_>>()})
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    let only = u64_p(p, "item").map(ItemId);
    let items: Vec<Value> = s
        .project
        .external
        .iter()
        .filter(|(id, _)| only.is_none_or(|o| o == **id))
        .map(|(id, records)| json!({"item": id.0, "name": s.project.item(*id).map(|i| i.name.clone()).unwrap_or_default(), "records": records.iter().map(record_json).collect::<Vec<_>>()}))
        .collect();
    Ok(json!({"items": items}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "external.import",
            label: "Import External File…",
            menu: &["File"],
            shortcut: None,
            params: r#"{"path":str (.srt, .vtt, .json),"item":id? (required for transcript and oEmbed JSON),"name":str? (caption track)}"#,
            enabled: always,
            run: import,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "external.list",
            label: "List External Sources",
            menu: &[],
            shortcut: None,
            params: r#"{"item":id?}"#,
            enabled: always,
            run: list,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
