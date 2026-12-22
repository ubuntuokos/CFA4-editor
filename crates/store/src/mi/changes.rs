//! Re-scan decisions (DM-12, CFA4-MEDIA-INTELLIGENCE-001 F1): what a path and its content hash
//! say about the asset the index already knows.
//!
//! The content hash identifies an asset, the path is only where it was last seen. So:
//! the same hash at another path is a **move** (the asset keeps its id, its index stays valid);
//! another hash at a known path is a **content change** (a new asset takes the path, the old one
//! stays with its index but loses the path); a known path whose file is gone is **missing**
//! (nothing is deleted: the index is derived data and the file may come back, on a disk that is
//! only unplugged) and **restored** when the file shows up again. Each decision is a row of
//! `mi.change_event`.

use cfa4_mi::ContentHash;
use serde::{Deserialize, Serialize};

use super::MiStore;
use crate::{StoreError, check_text};

/// What a re-scan of one path decided.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reconciled {
    /// Nothing the index knows has changed.
    Unchanged,
    /// A file the index never saw: a new `pending` asset.
    New { asset_id: String },
    /// The same content at another path.
    Moved { asset_id: String, from: Option<String> },
    /// Other content at a known path: `new` now holds the path, `old` keeps its index.
    ContentChanged { old: String, new: String },
    /// The file of a known path is gone.
    Missing { asset_id: String },
    /// A file that was missing is back at its path.
    Restored { asset_id: String },
}

fn pg(e: tokio_postgres::Error) -> StoreError {
    StoreError::postgres(e)
}

impl MiStore {
    /// Decide what a re-scan found at `path`: `hash` is the content hash of the file there, or
    /// `None` when the file is gone. One transaction; the decision and its event are written
    /// together.
    pub async fn reconcile(&self, path: &str, hash: Option<&ContentHash>) -> Result<Reconciled, StoreError> {
        check_text("path", path, 1, 4096)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(pg)?;
        // two re-scans of one path must not both create the asset
        tx.execute("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", &[&path]).await.map_err(pg)?;
        let at_path: Option<String> = tx
            .query_opt("SELECT id::text FROM mi.asset WHERE last_path = $1 ORDER BY updated_at DESC, id LIMIT 1", &[&path])
            .await
            .map_err(pg)?
            .map(|r| r.get(0));
        let decided = match hash {
            None => match at_path {
                None => Reconciled::Unchanged,
                Some(id) => {
                    if last_kind(&tx, &id).await?.as_deref() == Some("missing") {
                        Reconciled::Unchanged
                    } else {
                        event(&tx, &id, "missing", Some(path), None, None).await?;
                        Reconciled::Missing { asset_id: id }
                    }
                }
            },
            Some(h) => {
                let known = tx
                    .query_opt("SELECT id::text, last_path FROM mi.asset WHERE hash_alg = $1 AND content_hash = $2", &[&h.alg.as_str(), &h.digest.as_slice()])
                    .await
                    .map_err(pg)?;
                match (known, at_path) {
                    (Some(row), _) => {
                        let (id, from): (String, Option<String>) = (row.get(0), row.get(1));
                        if from.as_deref() == Some(path) {
                            if last_kind(&tx, &id).await?.as_deref() == Some("missing") {
                                event(&tx, &id, "restored", None, Some(path), None).await?;
                                Reconciled::Restored { asset_id: id }
                            } else {
                                Reconciled::Unchanged
                            }
                        } else {
                            tx.execute("UPDATE mi.asset SET last_path = $2, updated_at = now() WHERE id = $1::text::uuid", &[&id, &path]).await.map_err(pg)?;
                            event(&tx, &id, "moved", from.as_deref(), Some(path), None).await?;
                            Reconciled::Moved { asset_id: id, from }
                        }
                    }
                    (None, Some(old)) => {
                        let new: String = tx
                            .query_one(
                                "INSERT INTO mi.asset (id, hash_alg, content_hash, last_path, index_state) VALUES (tasks.uuid7(), $1, $2, $3, 'pending') RETURNING id::text",
                                &[&h.alg.as_str(), &h.digest.as_slice(), &path],
                            )
                            .await
                            .map_err(pg)?
                            .get(0);
                        // the old asset keeps its rows but no longer claims the path
                        tx.execute("UPDATE mi.asset SET last_path = NULL, updated_at = now() WHERE id = $1::text::uuid", &[&old]).await.map_err(pg)?;
                        event(&tx, &old, "content_changed", Some(path), Some(path), Some(&new)).await?;
                        Reconciled::ContentChanged { old, new }
                    }
                    (None, None) => {
                        let id: String = tx
                            .query_one(
                                "INSERT INTO mi.asset (id, hash_alg, content_hash, last_path, index_state) VALUES (tasks.uuid7(), $1, $2, $3, 'pending') RETURNING id::text",
                                &[&h.alg.as_str(), &h.digest.as_slice(), &path],
                            )
                            .await
                            .map_err(pg)?
                            .get(0);
                        Reconciled::New { asset_id: id }
                    }
                }
            }
        };
        tx.commit().await.map_err(pg)?;
        Ok(decided)
    }

    /// The change events of an asset, oldest first (at most 200): `(kind, old path, new path)`.
    pub async fn changes(&self, asset_id: &str) -> Result<Vec<(String, Option<String>, Option<String>)>, StoreError> {
        crate::check_uuid("asset id", asset_id)?;
        let client = self.store.client().await?;
        let rows = client
            .query("SELECT kind, old_path, new_path FROM mi.change_event WHERE asset_id = $1::text::uuid ORDER BY id LIMIT 200", &[&asset_id])
            .await
            .map_err(pg)?;
        Ok(rows.iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect())
    }
}

async fn last_kind(tx: &tokio_postgres::Transaction<'_>, asset_id: &str) -> Result<Option<String>, StoreError> {
    Ok(tx
        .query_opt("SELECT kind FROM mi.change_event WHERE asset_id = $1::text::uuid ORDER BY id DESC LIMIT 1", &[&asset_id])
        .await
        .map_err(pg)?
        .map(|r| r.get(0)))
}

async fn event(
    tx: &tokio_postgres::Transaction<'_>,
    asset_id: &str,
    kind: &str,
    old: Option<&str>,
    new: Option<&str>,
    successor: Option<&str>,
) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO mi.change_event (asset_id, kind, old_path, new_path, successor) VALUES ($1::text::uuid, $2, $3, $4, $5::text::uuid)",
        &[&asset_id, &kind, &old, &new, &successor],
    )
    .await
    .map_err(pg)?;
    Ok(())
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod tests;
