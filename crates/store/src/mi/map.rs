//! What the engine's `mi.map` reads (CFA4-KATOPSIS-ADAPTATION-001, KA-F1): the segments of the
//! active generation of the assets at some paths, with their text and evidence. Read only; the
//! map is computed from these rows and the project, nothing is stored.

use std::collections::BTreeMap;

use cfa4_mi::map::{MAX_MAP_SEGMENTS, cut_text};
use cfa4_mi::{IndexState, MapAsset, MapAssets, MapEvidence, MapSegment, Provenance, SegmentKind, TimeAnchor, check_map_paths};
use cfa4_time::Tick;

use super::MiStore;
use crate::StoreError;

fn provenance(text: &str, id: &str) -> Result<Provenance, StoreError> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|e| StoreError::Corrupt { id: id.to_owned(), detail: format!("unknown provenance {text}: {e}") })
}

fn corrupt(id: &str, detail: impl ToString) -> StoreError {
    StoreError::Corrupt { id: id.to_owned(), detail: detail.to_string() }
}

// a path can be claimed by more than one asset (an unhashed registration next to a re-scanned
// one): the latest one wins, as in `register_path`
const ASSETS_SQL: &str = "SELECT DISTINCT ON (a.last_path) a.id::text AS id, a.last_path, a.index_state, \
     COALESCE((SELECT c.kind = 'missing' FROM mi.change_event c WHERE c.asset_id = a.id ORDER BY c.id DESC LIMIT 1), false) AS missing \
     FROM mi.asset a WHERE a.last_path = ANY($1) ORDER BY a.last_path, a.updated_at DESC, a.id";

const SEGMENTS_SQL: &str = "SELECT s.id::text AS id, s.asset_id::text AS asset_id, s.kind, s.start_tick, s.end_tick, s.provenance, \
     left(t.text, 200) AS text, t.lang, t.speaker_name \
     FROM mi.segment s \
     JOIN mi.index_generation g ON g.asset_id = s.asset_id AND g.generation = s.generation AND g.state = 'active' \
     LEFT JOIN mi.transcript t ON t.segment_id = s.id \
     WHERE s.asset_id::text = ANY($1) ORDER BY s.asset_id, s.start_tick, s.end_tick, s.id LIMIT $2";

const EVIDENCE_SQL: &str = "SELECT segment_id::text AS segment_id, kind, model_id::text AS model_id, confidence, provenance_class, review_state \
     FROM mi.evidence WHERE segment_id::text = ANY($1) ORDER BY segment_id, id";

impl MiStore {
    /// The index's view of `paths`; a path never seen is not listed.
    pub async fn map_assets(&self, paths: &[String]) -> Result<MapAssets, StoreError> {
        check_map_paths(paths).map_err(|e| StoreError::Query { detail: e.to_string() })?;
        let client = self.store.client().await?;
        let mut assets = Vec::new();
        for row in client.query(ASSETS_SQL, &[&paths]).await.map_err(StoreError::postgres)? {
            let asset_id: String = row.try_get("id").map_err(StoreError::postgres)?;
            let state: String = row.try_get("index_state").map_err(StoreError::postgres)?;
            assets.push(MapAsset {
                path: row.try_get("last_path").map_err(StoreError::postgres)?,
                state: IndexState::parse(&state).map_err(|e| corrupt(&asset_id, e))?,
                missing: row.try_get("missing").map_err(StoreError::postgres)?,
                segments: Vec::new(),
                asset_id,
            });
        }
        let ids: Vec<&str> = assets.iter().map(|a| a.asset_id.as_str()).collect();
        let limit = i64::try_from(MAX_MAP_SEGMENTS + 1).map_err(|e| corrupt("map", e))?;
        let mut rows = client.query(SEGMENTS_SQL, &[&ids, &limit]).await.map_err(StoreError::postgres)?;
        let truncated = rows.len() > MAX_MAP_SEGMENTS;
        rows.truncate(MAX_MAP_SEGMENTS);
        let mut by_asset: BTreeMap<String, Vec<MapSegment>> = BTreeMap::new();
        for row in &rows {
            let id: String = row.try_get("id").map_err(StoreError::postgres)?;
            let kind: String = row.try_get("kind").map_err(StoreError::postgres)?;
            let class: String = row.try_get("provenance").map_err(StoreError::postgres)?;
            let (start, end): (i64, i64) = (row.try_get("start_tick").map_err(StoreError::postgres)?, row.try_get("end_tick").map_err(StoreError::postgres)?);
            let text: Option<String> = row.try_get("text").map_err(StoreError::postgres)?;
            by_asset.entry(row.try_get("asset_id").map_err(StoreError::postgres)?).or_default().push(MapSegment {
                kind: SegmentKind::parse(&kind).ok_or_else(|| corrupt(&id, format!("unknown segment kind {kind}")))?,
                anchor: TimeAnchor::new(Tick(start), Tick(end)).map_err(|e| corrupt(&id, e))?,
                provenance: provenance(&class, &id)?,
                text: text.as_deref().map(cut_text),
                lang: row.try_get("lang").map_err(StoreError::postgres)?,
                speaker_name: row.try_get("speaker_name").map_err(StoreError::postgres)?,
                evidence: Vec::new(),
                id,
            });
        }
        let segment_ids: Vec<&str> = by_asset.values().flatten().map(|s| s.id.as_str()).collect();
        let mut evidence: BTreeMap<String, Vec<MapEvidence>> = BTreeMap::new();
        for row in client.query(EVIDENCE_SQL, &[&segment_ids]).await.map_err(StoreError::postgres)? {
            let segment: String = row.try_get("segment_id").map_err(StoreError::postgres)?;
            let class: String = row.try_get("provenance_class").map_err(StoreError::postgres)?;
            evidence.entry(segment.clone()).or_default().push(MapEvidence {
                kind: row.try_get("kind").map_err(StoreError::postgres)?,
                model_id: row.try_get("model_id").map_err(StoreError::postgres)?,
                confidence: row.try_get("confidence").map_err(StoreError::postgres)?,
                provenance: provenance(&class, &segment)?,
                review_state: row.try_get("review_state").map_err(StoreError::postgres)?,
            });
        }
        for asset in &mut assets {
            asset.segments = by_asset.remove(&asset.asset_id).unwrap_or_default();
            for s in &mut asset.segments {
                s.evidence = evidence.remove(&s.id).unwrap_or_default();
            }
        }
        Ok(MapAssets { assets, truncated })
    }
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;
