//! Transcript text of the `mi` schema and its word search (CFA4-MEDIA-INTELLIGENCE-001 F1).
//!
//! * [`MiText::put_transcript`] writes the text lines of one **building** generation: one
//!   `mi.segment` (kind `speech`, exact `Tick` range) and one `mi.transcript` row per line, in one
//!   transaction. The writer of imported subtitles marks them `SOURCE_DERIVED`, a speech
//!   recogniser `AI_GENERATED`: the class travels with every hit and a machine line is never
//!   shown as verified. An active or retired generation is never written (AC-09).
//! * [`MiText::search`] finds the lines of the **active** generations that contain every word
//!   (`mi.hu` text-search configuration: `simple` behind `unaccent`, so accents do not matter; no
//!   stemming, because one film mixes languages; `simple` when the extension is missing). Trigram
//!   and dictionary variants (V1–V3) come only with the F0.7 measurement.
//!
//! Every value from a caller is checked before it reaches SQL.

use cfa4_mi::{Provenance, TimeAnchor};
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::{Store, StoreError, check_text, check_uuid};

/// A batch of more lines than this is refused.
const MAX_LINES: usize = 5_000;
/// A line longer than this is refused (the column allows 65536 bytes).
const MAX_LINE_CHARS: usize = 16_000;
/// A query of more words than this, or longer than this, is refused.
const MAX_WORDS: usize = 32;
const MAX_QUERY_CHARS: usize = 1_024;
/// At most this many hits come back.
pub const MAX_HITS: usize = 200;

/// One line of text with its time range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptLine {
    pub anchor: TimeAnchor,
    pub text: String,
    /// BCP 47 language tag, when known.
    pub lang: Option<String>,
    pub speaker: Option<u32>,
    pub provenance: Provenance,
}

/// One matching line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextHit {
    pub asset_id: String,
    pub path: Option<String>,
    pub generation: u64,
    pub anchor: TimeAnchor,
    pub text: String,
    pub lang: Option<String>,
    pub provenance: Provenance,
}

pub struct MiText {
    store: Store,
}

fn query_err(detail: impl Into<String>) -> StoreError {
    StoreError::Query { detail: detail.into() }
}

fn provenance_text(p: Provenance) -> Result<String, StoreError> {
    match serde_json::to_value(p) {
        Ok(serde_json::Value::String(s)) => Ok(s),
        _ => Err(query_err("a provenance class has no text form")),
    }
}

fn provenance_from(text: &str, id: &str) -> Result<Provenance, StoreError> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|e| StoreError::Corrupt { id: id.to_owned(), detail: format!("unknown provenance {text}: {e}") })
}

fn check_line(line: &TranscriptLine) -> Result<(), StoreError> {
    check_text("text", &line.text, 1, MAX_LINE_CHARS)?;
    if let Some(lang) = &line.lang {
        check_text("language", lang, 2, 35)?;
    }
    if line.speaker.is_some_and(|s| i32::try_from(s).is_err()) {
        return Err(query_err("speaker number is too large"));
    }
    Ok(())
}

impl MiText {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Write the lines of a `building` generation; returns how many were written. Lines of an
    /// earlier call stay: call it once per batch, then activate the generation.
    pub async fn put_transcript(&self, asset_id: &str, generation: u64, lines: &[TranscriptLine]) -> Result<usize, StoreError> {
        check_uuid("asset id", asset_id)?;
        if lines.len() > MAX_LINES {
            return Err(query_err(format!("a batch holds at most {MAX_LINES} lines")));
        }
        let generation = i64::try_from(generation).map_err(|_| query_err("generation is too large"))?;
        let mut rows = Vec::with_capacity(lines.len());
        for line in lines {
            check_line(line)?;
            rows.push((
                line.anchor.start().0,
                line.anchor.end().0,
                provenance_text(line.provenance)?,
                line.text.as_str(),
                line.lang.as_deref(),
                line.speaker.and_then(|s| i32::try_from(s).ok()),
            ));
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let state = tx
            .query_opt("SELECT state FROM mi.index_generation WHERE asset_id = $1::text::uuid AND generation = $2 FOR SHARE", &[&asset_id, &generation])
            .await
            .map_err(StoreError::postgres)?;
        let Some(state) = state else { return Err(query_err("unknown generation")) };
        let state: String = state.try_get(0).map_err(StoreError::postgres)?;
        if state != "building" {
            return Err(query_err(format!("generation is {state}: only a building generation is written")));
        }
        let segment = tx
            .prepare(
                "INSERT INTO mi.segment (id, asset_id, generation, start_tick, end_tick, kind, provenance) \
                 VALUES (gen_random_uuid(), $1::text::uuid, $2, $3, $4, 'speech', $5) RETURNING id::text",
            )
            .await
            .map_err(StoreError::postgres)?;
        let text = tx
            .prepare("INSERT INTO mi.transcript (segment_id, text, lang, speaker) VALUES ($1::text::uuid, $2, $3, $4)")
            .await
            .map_err(StoreError::postgres)?;
        for (start, end, provenance, body, lang, speaker) in &rows {
            let row = tx.query_one(&segment, &[&asset_id, &generation, start, end, provenance]).await.map_err(StoreError::postgres)?;
            let id: String = row.try_get(0).map_err(StoreError::postgres)?;
            tx.execute(&text, &[&id, body, lang, speaker]).await.map_err(StoreError::postgres)?;
        }
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(rows.len())
    }

    /// Remove the machine-recognised lines (`AI_GENERATED`) a **building** generation holds, so a
    /// stage that runs again (a lost lease, a retry) writes its lines once, not twice. Imported
    /// subtitles stay. Returns the lines removed.
    pub async fn clear_recognised(&self, asset_id: &str, generation: u64) -> Result<usize, StoreError> {
        check_uuid("asset id", asset_id)?;
        let generation = i64::try_from(generation).map_err(|_| query_err("generation is too large"))?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let state = tx
            .query_opt("SELECT state FROM mi.index_generation WHERE asset_id = $1::text::uuid AND generation = $2 FOR SHARE", &[&asset_id, &generation])
            .await
            .map_err(StoreError::postgres)?;
        let Some(state) = state else { return Err(query_err("unknown generation")) };
        let state: String = state.try_get(0).map_err(StoreError::postgres)?;
        if state != "building" {
            return Err(query_err(format!("generation is {state}: only a building generation is written")));
        }
        let removed = tx
            .execute(
                "DELETE FROM mi.segment WHERE asset_id = $1::text::uuid AND generation = $2 AND kind = 'speech' AND provenance = 'AI_GENERATED'",
                &[&asset_id, &generation],
            )
            .await
            .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(usize::try_from(removed).unwrap_or(usize::MAX))
    }

    /// Lines of the active generations that contain every word of `text`, ordered by path, then
    /// time. `path` narrows the search to one media file.
    pub async fn search(&self, text: &str, limit: usize, path: Option<&str>) -> Result<Vec<TextHit>, StoreError> {
        check_text("query", text, 1, MAX_QUERY_CHARS)?;
        if limit == 0 || limit > MAX_HITS {
            return Err(query_err(format!("limit must be 1..={MAX_HITS}")));
        }
        if text.split_whitespace().count() > MAX_WORDS {
            return Err(query_err(format!("a query has at most {MAX_WORDS} words")));
        }
        if let Some(p) = path {
            check_text("path", p, 1, 4096)?;
        }
        let limit = i64::try_from(limit).map_err(|_| query_err("limit is too large"))?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT a.id::text AS asset_id, a.last_path, s.generation, s.start_tick, s.end_tick, t.text, t.lang, s.provenance \
                 FROM mi.transcript t \
                 JOIN mi.segment s ON s.id = t.segment_id \
                 JOIN mi.index_generation g ON g.asset_id = s.asset_id AND g.generation = s.generation AND g.state = 'active' \
                 JOIN mi.asset a ON a.id = s.asset_id \
                 WHERE t.tsv @@ plainto_tsquery(COALESCE((SELECT c.oid::regconfig FROM pg_ts_config c JOIN pg_namespace n ON n.oid = c.cfgnamespace WHERE n.nspname = 'mi' AND c.cfgname = 'hu'), 'simple'::regconfig), $1) AND ($2::text IS NULL OR a.last_path = $2) \
                 ORDER BY a.last_path NULLS LAST, s.start_tick, s.id LIMIT $3",
                &[&text, &path, &limit],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|row| {
                let asset_id: String = row.try_get("asset_id").map_err(StoreError::postgres)?;
                let bad = |detail: String| StoreError::Corrupt { id: asset_id.clone(), detail };
                let generation: i64 = row.try_get("generation").map_err(StoreError::postgres)?;
                let (start, end): (i64, i64) =
                    (row.try_get("start_tick").map_err(StoreError::postgres)?, row.try_get("end_tick").map_err(StoreError::postgres)?);
                let provenance: String = row.try_get("provenance").map_err(StoreError::postgres)?;
                Ok(TextHit {
                    anchor: TimeAnchor::new(Tick(start), Tick(end)).map_err(|e| bad(e.to_string()))?,
                    generation: u64::try_from(generation).map_err(|e| bad(e.to_string()))?,
                    provenance: provenance_from(&provenance, &asset_id)?,
                    path: row.try_get("last_path").map_err(StoreError::postgres)?,
                    text: row.try_get("text").map_err(StoreError::postgres)?,
                    lang: row.try_get("lang").map_err(StoreError::postgres)?,
                    asset_id,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
