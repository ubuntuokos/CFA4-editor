//! Runs the first stages of an `index` task against the `mi` schema (CFA4-MEDIA-INTELLIGENCE-001
//! F1): the sampled content hash, then the container facts.
//!
//! The order and the numbers of the stages are `cfa4_tasks::index::IndexStage`; the work of one
//! stage is `cfa4_mi::stages`. This module joins them to the rows: it reads the task's last
//! checkpoint, continues with the next stage, writes the result of each stage and its checkpoint,
//! and stops cleanly when the caller cancels. A task that lost its lease therefore never starts
//! over and never hashes a file twice. The scene and transcript stages come with their own
//! slices: until then the run ends as [`IndexOutcome::Partial`] and the asset stays `indexing`.
//!
//! Media is read on a blocking thread (`spawn_blocking`): the hash reads up to 16 MiB of a file.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_mi::stages::{hash_stage, metadata_stage};
use cfa4_mi::{IndexState, MediaSource, MetadataProbe, MiError};
use cfa4_tasks::index::{IndexJob, IndexStage};
use serde_json::json;

use crate::{Store, StoreError};

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexOutcome {
    /// The stages that exist were run; `next` is the first stage that does not exist yet (or
    /// `None` when every stage is done). `finished` lists the stages this run completed.
    Partial { finished: Vec<IndexStage>, next: Option<IndexStage> },
    /// Another asset already has this content hash: nothing was changed, and the caller merges
    /// the two rows (they are the same media).
    DuplicateOf(String),
    /// The caller cancelled; the checkpoints written so far stay.
    Cancelled,
}

pub struct Indexer {
    store: Store,
    source: Arc<dyn MediaSource>,
    probe: Arc<dyn MetadataProbe>,
}

fn query(detail: impl Into<String>) -> StoreError {
    StoreError::Query { detail: detail.into() }
}

impl Indexer {
    pub fn new(store: Store, source: Arc<dyn MediaSource>, probe: Arc<dyn MetadataProbe>) -> Self {
        Self { store, source, probe }
    }

    /// Run the hash and metadata stages of `job` from where its checkpoints say.
    pub async fn run(&self, job: &IndexJob, cancel: Arc<AtomicBool>) -> Result<IndexOutcome, StoreError> {
        let mi = self.store.mi();
        let asset = mi.asset(&job.asset_id).await?.ok_or_else(|| query("no such asset"))?;
        let path = asset.last_path.clone().ok_or_else(|| query("the asset has no known path"))?;
        let task_id = job.task_id();
        let last = mi.last_checkpoint(&task_id).await?;
        if last.as_ref().is_some_and(|cp| cp.asset_id != job.asset_id || cp.generation != job.generation) {
            return Err(query("the checkpoint of this task belongs to another asset or generation"));
        }
        let mut stage = IndexStage::after_checkpoint(last.as_ref().map(|c| c.stage));
        let mut finished = Vec::new();
        while let Some(current) = stage {
            if cancel.load(Ordering::Relaxed) {
                return Ok(IndexOutcome::Cancelled);
            }
            let detail = match current {
                IndexStage::Hash => match self.hash(&job.asset_id, &path, &cancel).await? {
                    HashStep::Done(detail) => detail,
                    HashStep::Duplicate(other) => return Ok(IndexOutcome::DuplicateOf(other)),
                    HashStep::Cancelled => return Ok(IndexOutcome::Cancelled),
                },
                IndexStage::Metadata => {
                    mi.set_index_state(&job.asset_id, IndexState::Indexing).await?;
                    self.metadata(&job.asset_id, &path).await?
                }
                IndexStage::Shots | IndexStage::Transcript => break,
            };
            mi.save_checkpoint(&task_id, current.number(), &job.asset_id, job.generation, &detail).await?;
            finished.push(current);
            stage = IndexStage::after_checkpoint(Some(current.number()));
        }
        Ok(IndexOutcome::Partial { finished, next: stage })
    }

    async fn hash(&self, asset_id: &str, path: &str, cancel: &Arc<AtomicBool>) -> Result<HashStep, StoreError> {
        let mi = self.store.mi();
        // an asset registered with its hash needs no stage; one that is still `pending_hash` does
        if let Some(known) = mi.asset(asset_id).await?.and_then(|a| a.hash) {
            return Ok(HashStep::Done(json!({ "hash": known.to_string(), "computed": false })));
        }
        let (source, path_owned, flag) = (self.source.clone(), path.to_owned(), cancel.clone());
        let computed = tokio::task::spawn_blocking(move || hash_stage(source.as_ref(), &path_owned, &flag))
            .await
            .map_err(|e| query(format!("the hash worker stopped: {e}")))?;
        let hash = match computed {
            Ok(hash) => hash,
            Err(MiError::Cancelled) => return Ok(HashStep::Cancelled),
            // the asset stays `pending_hash`: the next run tries again
            Err(e) => return Err(query(format!("hashing {path}: {e}"))),
        };
        match mi.set_hash(asset_id, &hash).await? {
            Ok(()) => Ok(HashStep::Done(json!({ "hash": hash.to_string(), "computed": true }))),
            Err(other) => Ok(HashStep::Duplicate(other)),
        }
    }

    async fn metadata(&self, asset_id: &str, path: &str) -> Result<serde_json::Value, StoreError> {
        let (probe, path_owned) = (self.probe.clone(), path.to_owned());
        let facts = tokio::task::spawn_blocking(move || metadata_stage(probe.as_ref(), &path_owned))
            .await
            .map_err(|e| query(format!("the metadata worker stopped: {e}")))?;
        let mi = self.store.mi();
        let facts = match facts {
            Ok(facts) => facts,
            Err(e) => {
                // a file whose facts cannot be read is `failed`; the reason is the task's error
                mi.set_index_state(asset_id, IndexState::Failed).await?;
                return Err(query(format!("reading the facts of {path}: {e}")));
            }
        };
        if let Some(duration) = facts.duration {
            let client = self.store.client().await?;
            client
                .execute("UPDATE mi.asset SET duration_ticks = $1, updated_at = now() WHERE id = $2::text::uuid", &[&duration.0, &asset_id])
                .await
                .map_err(StoreError::postgres)?;
        }
        Ok(json!({ "durationTicks": facts.duration.map(|d| d.0), "format": facts.format }))
    }
}

enum HashStep {
    Done(serde_json::Value),
    Duplicate(String),
    Cancelled,
}

#[cfg(test)]
mod tests;
