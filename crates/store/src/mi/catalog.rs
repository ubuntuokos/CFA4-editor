//! Asset lookups for the engine's `mi.status` and `mi.index` (CFA4-MEDIA-INTELLIGENCE-001 F1).

use cfa4_mi::{AssetStatus, IndexState};

use super::MiStore;
use crate::{StoreError, check_text};

/// At most this many assets come back from one status call.
const MAX_STATUSES: i64 = 1_000;

fn row_status(row: &tokio_postgres::Row) -> Result<AssetStatus, StoreError> {
    let asset_id: String = row.try_get("id").map_err(StoreError::postgres)?;
    let bad = |detail: String| StoreError::Corrupt { id: asset_id.clone(), detail };
    let state: String = row.try_get("index_state").map_err(StoreError::postgres)?;
    let segments: i64 = row.try_get("segments").map_err(StoreError::postgres)?;
    Ok(AssetStatus {
        path: row.try_get::<_, Option<String>>("last_path").map_err(StoreError::postgres)?.unwrap_or_default(),
        state: IndexState::parse(&state).map_err(|e| bad(e.to_string()))?,
        text_segments: u64::try_from(segments).map_err(|e| bad(e.to_string()))?,
        asset_id,
    })
}

const STATUS_SQL: &str = "SELECT a.id::text AS id, a.last_path, a.index_state, \
     (SELECT count(*) FROM mi.segment s JOIN mi.index_generation g ON g.asset_id = s.asset_id AND g.generation = s.generation AND g.state = 'active' \
      JOIN mi.transcript t ON t.segment_id = s.id WHERE s.asset_id = a.id) AS segments \
     FROM mi.asset a";

impl MiStore {
    /// The state of the asset of `path`, or of every asset (at most 1000, by path).
    pub async fn statuses(&self, path: Option<&str>) -> Result<Vec<AssetStatus>, StoreError> {
        if let Some(p) = path {
            check_text("path", p, 1, 4096)?;
        }
        let client = self.store.client().await?;
        let sql = format!("{STATUS_SQL} WHERE $1::text IS NULL OR a.last_path = $1 ORDER BY a.last_path NULLS LAST, a.id LIMIT $2");
        let rows = client.query(&sql, &[&path, &MAX_STATUSES]).await.map_err(StoreError::postgres)?;
        rows.iter().map(row_status).collect()
    }

    /// The asset last seen at `path`; a path never seen becomes a new `pending_hash` asset. The
    /// file is not read here: hashing is the first stage of the index task.
    pub async fn register_path(&self, path: &str) -> Result<AssetStatus, StoreError> {
        check_text("path", path, 1, 4096)?;
        let client = self.store.client().await?;
        let existing = format!("{STATUS_SQL} WHERE a.last_path = $1 ORDER BY a.updated_at DESC, a.id LIMIT 1");
        let row = match client.query_opt(&existing, &[&path]).await.map_err(StoreError::postgres)? {
            Some(row) => row,
            None => client
                .query_one(
                    "INSERT INTO mi.asset (id, last_path, index_state) VALUES (gen_random_uuid(), $1, 'pending_hash') \
                     RETURNING id::text AS id, last_path, index_state, 0::bigint AS segments",
                    &[&path],
                )
                .await
                .map_err(StoreError::postgres)?,
        };
        row_status(&row)
    }
}
