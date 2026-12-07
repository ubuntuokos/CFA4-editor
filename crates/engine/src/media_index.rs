//! The `mi.*` commands: the Media Intelligence index (CFA4-MEDIA-INTELLIGENCE-001, F1).
//!
//! The engine never reaches the database (layering, `cargo xtask layers`): it calls the
//! [`cfa4_mi::MediaIndex`] the application injected with [`crate::Session::set_media_index`]. Without
//! one the commands answer that the index is not available; editing, playback and saving do not
//! depend on it (`docs/rules/never-crash.md` §0).

use cfa4_mi::{IndexPriority, MediaIndex, MiError, TextQuery};
use serde_json::{Value, json};

use crate::commands::{bad, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Default number of hits.
const DEFAULT_LIMIT: u64 = 20;

fn index<'a>(s: &'a Session, cmd: &str) -> Result<&'a dyn MediaIndex> {
    s.media_index.as_deref().ok_or_else(|| bad(cmd, "the media index is not available (it needs the CFA4 PostgreSQL cluster; editing works without it)"))
}

fn refused(cmd: &str, e: MiError) -> EngineError {
    bad(cmd, e.to_string())
}

fn to_json(cmd: &str, value: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| bad(cmd, format!("cannot encode the answer: {e}")))
}

/// `mi.status`: the index state of one file, or of every indexed file.
pub(crate) fn status(s: &mut Session, p: &Value) -> Result<Value> {
    let rows = index(s, "mi.status")?.status(str_p(p, "path")).map_err(|e| refused("mi.status", e))?;
    Ok(json!({ "assets": to_json("mi.status", rows)? }))
}

/// `mi.index`: ask for a file to be indexed; the work runs as a queued task.
pub(crate) fn index_media(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_p(p, "path").ok_or_else(|| bad("mi.index", "need `path`"))?;
    let priority = match str_p(p, "priority").unwrap_or("requested") {
        "idle" => IndexPriority::Idle,
        "requested" => IndexPriority::Requested,
        other => return Err(bad("mi.index", format!("unknown priority `{other}` (idle, requested)"))),
    };
    let status = index(s, "mi.index")?.request_index(path, priority).map_err(|e| refused("mi.index", e))?;
    to_json("mi.index", status)
}

/// `mi.search`: segments whose text contains every word, with exact `Tick` anchors and provenance.
pub(crate) fn search(s: &mut Session, p: &Value) -> Result<Value> {
    let text = str_p(p, "text").ok_or_else(|| bad("mi.search", "need `text`"))?;
    let limit = usize::try_from(u64_p(p, "limit").unwrap_or(DEFAULT_LIMIT)).map_err(|_| bad("mi.search", "`limit` is too large"))?;
    let query = TextQuery { text: text.to_owned(), limit, path: str_p(p, "path").map(str::to_owned) };
    let hits = index(s, "mi.search")?.search(&query).map_err(|e| refused("mi.search", e))?;
    Ok(json!({ "hits": to_json("mi.search", hits)? }))
}
