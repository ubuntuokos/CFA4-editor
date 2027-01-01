//! Shot segments of the `mi` schema (CFA4-MEDIA-INTELLIGENCE-001 F2, plan L7).
//!
//! * [`MiShots::put_shots`] writes the shots of one **building** generation as `mi.segment` rows of
//!   kind `shot`, class `MACHINE_EXTRACTED` (a deterministic tool found them, no one verified
//!   them), in one transaction. The call **replaces** the shots that generation already holds, so a
//!   task that lost its lease and runs the stage again never doubles them. Transcript segments of
//!   the generation stay. An active or retired generation is never written (AC-09).
//! * [`MiShots::shots`] reads the shots of the **active** generation in time order.
//!
//! The shots come from `cfa4_mi::shots_stage`; this module only stores them. Every value from a
//! caller is checked before it reaches SQL: the list must be in time order and without overlaps.

use cfa4_mi::TimeAnchor;
use cfa4_mi::shots::MAX_SHOTS;
use cfa4_time::Tick;

use crate::{Store, StoreError, check_uuid};

pub struct MiShots {
    store: Store,
}

fn query_err(detail: impl Into<String>) -> StoreError {
    StoreError::Query { detail: detail.into() }
}

impl MiShots {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    /// Replace the shots of a `building` generation; returns how many were written.
    pub async fn put_shots(&self, asset_id: &str, generation: u64, shots: &[TimeAnchor]) -> Result<usize, StoreError> {
        check_uuid("asset id", asset_id)?;
        if shots.len() > MAX_SHOTS {
            return Err(query_err(format!("a file has at most {MAX_SHOTS} shots")));
        }
        if shots.windows(2).any(|w| w[1].start().0 < w[0].end().0) {
            return Err(query_err("shots must be in time order and must not overlap"));
        }
        let generation = i64::try_from(generation).map_err(|_| query_err("generation is too large"))?;
        let starts: Vec<i64> = shots.iter().map(|s| s.start().0).collect();
        let ends: Vec<i64> = shots.iter().map(|s| s.end().0).collect();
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
        tx.execute("DELETE FROM mi.segment WHERE asset_id = $1::text::uuid AND generation = $2 AND kind = 'shot'", &[&asset_id, &generation])
            .await
            .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO mi.segment (id, asset_id, generation, start_tick, end_tick, kind, provenance) \
             SELECT gen_random_uuid(), $1::text::uuid, $2, t.s, t.e, 'shot', 'MACHINE_EXTRACTED' \
             FROM unnest($3::bigint[], $4::bigint[]) AS t(s, e)",
            &[&asset_id, &generation, &starts, &ends],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(shots.len())
    }

    /// The shots of the active generation of `asset_id`, in time order; empty when none is active.
    pub async fn shots(&self, asset_id: &str) -> Result<Vec<TimeAnchor>, StoreError> {
        check_uuid("asset id", asset_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT s.start_tick, s.end_tick FROM mi.segment s \
                 JOIN mi.index_generation g ON g.asset_id = s.asset_id AND g.generation = s.generation AND g.state = 'active' \
                 WHERE s.asset_id = $1::text::uuid AND s.kind = 'shot' ORDER BY s.start_tick LIMIT $2",
                &[&asset_id, &i64::try_from(MAX_SHOTS).unwrap_or(i64::MAX)],
            )
            .await
            .map_err(StoreError::postgres)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let (start, end): (i64, i64) = (row.try_get(0).map_err(StoreError::postgres)?, row.try_get(1).map_err(StoreError::postgres)?);
            out.push(
                TimeAnchor::new(Tick(start), Tick(end)).map_err(|e| StoreError::Corrupt { id: asset_id.to_owned(), detail: format!("stored shot: {e}") })?,
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
