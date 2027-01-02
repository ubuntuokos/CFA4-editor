//! Runs the first stages of an `index` task against the `mi` schema (CFA4-MEDIA-INTELLIGENCE-001
//! F1, F2): the sampled content hash, the container facts, and, when a [`ShotDetector`] is
//! plugged in with [`Indexer::with_shot_detector`], the shots, and, with a
//! [`SpeechRecognizer`] ([`Indexer::with_speech_recogniser`]), the transcript.
//!
//! The order and the numbers of the stages are `cfa4_tasks::index::IndexStage`; the work of one
//! stage is `cfa4_mi::stages`. This module joins them to the rows: it reads the task's last
//! checkpoint, continues with the next stage, writes the result of each stage and its checkpoint,
//! and stops cleanly when the caller cancels. A task that lost its lease therefore never starts
//! over and never hashes a file twice. Without a shot detector the shot stage does not exist, and
//! without an installed recogniser (no speech worker or model) the transcript stage is not run: the run ends as
//! [`IndexOutcome::Indexed`] with the coverage it has.
//!
//! Media is read on a blocking thread (`spawn_blocking`): the hash reads up to 16 MiB of a file.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_mi::asr::Limits;
use cfa4_mi::stages::{hash_stage, metadata_stage};
use cfa4_mi::{IndexState, MediaSource, MetadataProbe, MiError, ShotDetector, SpeechRecognizer, shots_stage, transcript_stage};
use cfa4_tasks::index::{IndexJob, IndexStage};
use cfa4_time::Tick;
use serde::Serialize;
use serde_json::json;

use crate::{Store, StoreError};

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexOutcome {
    /// Every stage that exists was run and the generation is **active**: the asset is `indexed`
    /// and searchable (owner decision 2026-12-29: the index is searchable once the implemented
    /// stages are done, with its [`Coverage`] stated). `next` is the first stage that does not
    /// exist yet (or `None` when every stage is done); `finished` lists the stages this run
    /// completed.
    Indexed { finished: Vec<IndexStage>, next: Option<IndexStage>, coverage: Coverage },
    /// Another asset already has this content hash: nothing was changed, and the caller merges
    /// the two rows (they are the same media).
    DuplicateOf(String),
    /// The caller cancelled; the checkpoints written so far stay.
    Cancelled,
}

/// The shortest shot the stage keeps: a fifth of a second (`Tick` is 254 016 000 000 per second).
/// A cut that would make a shorter one is a flash or a detector artefact, not a shot.
pub const MIN_SHOT_TICKS: i64 = 254_016_000_000 / 5;

/// What the active generation holds beyond the container facts: the lefedettség (coverage) a
/// search result states, so a partial index is never mistaken for a complete one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    /// The shot stage ran for this generation.
    pub shots: bool,
    /// The transcript stage ran for this generation.
    pub transcript: bool,
}

impl Coverage {
    /// The coverage after the stage with checkpoint number `last` finished (`None`: none did).
    pub fn after(last: Option<u64>) -> Self {
        Self { shots: last.is_some_and(|n| n >= IndexStage::Shots.number()), transcript: last.is_some_and(|n| n >= IndexStage::Transcript.number()) }
    }
}

pub struct Indexer {
    store: Store,
    source: Arc<dyn MediaSource>,
    probe: Arc<dyn MetadataProbe>,
    shots: Option<Arc<dyn ShotDetector>>,
    speech: Option<Arc<dyn SpeechRecognizer>>,
}

fn query(detail: impl Into<String>) -> StoreError {
    StoreError::Query { detail: detail.into() }
}

impl Indexer {
    pub fn new(store: Store, source: Arc<dyn MediaSource>, probe: Arc<dyn MetadataProbe>) -> Self {
        Self { store, source, probe, shots: None, speech: None }
    }

    /// Run the shot stage with `detector`. Without one the stage does not exist and a run stops
    /// before it, as before.
    #[must_use]
    pub fn with_shot_detector(mut self, detector: Arc<dyn ShotDetector>) -> Self {
        self.shots = Some(detector);
        self
    }

    /// Run the transcript stage with `recogniser`. Without one, or with one that is not installed
    /// ([`MiError::Unavailable`]: no speech worker, no model), the stage is not run and the
    /// coverage says the index has no transcript; that is not a failure.
    #[must_use]
    pub fn with_speech_recogniser(mut self, recogniser: Arc<dyn SpeechRecognizer>) -> Self {
        self.speech = Some(recogniser);
        self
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
        let mut done = last.as_ref().map(|c| c.stage);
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
                IndexStage::Shots => match &self.shots {
                    Some(detector) => match self.shots(detector.clone(), &job.asset_id, job.generation, &path, &cancel).await? {
                        Some(detail) => detail,
                        None => return Ok(IndexOutcome::Cancelled),
                    },
                    None => break,
                },
                IndexStage::Transcript => match &self.speech {
                    Some(recogniser) => match self.transcript(recogniser.clone(), &job.asset_id, job.generation, &path, &cancel).await? {
                        Transcript::Done(detail) => detail,
                        Transcript::NotInstalled => break,
                        Transcript::Cancelled => return Ok(IndexOutcome::Cancelled),
                    },
                    None => break,
                },
            };
            mi.save_checkpoint(&task_id, current.number(), &job.asset_id, job.generation, &detail).await?;
            finished.push(current);
            done = Some(current.number());
            stage = IndexStage::after_checkpoint(Some(current.number()));
        }
        // the implemented stages are done: the generation becomes the active one (a run that was
        // already finished finds it active and changes nothing)
        mi.activate_generation(&job.asset_id, job.generation).await?;
        Ok(IndexOutcome::Indexed { finished, next: stage, coverage: Coverage::after(done) })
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

    /// Detect the shots and store them in the building generation. `None`: cancelled.
    async fn shots(
        &self,
        detector: Arc<dyn ShotDetector>,
        asset_id: &str,
        generation: u64,
        path: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Option<serde_json::Value>, StoreError> {
        let Some(duration) = self.store.mi().asset(asset_id).await?.and_then(|a| a.duration_ticks).filter(|d| *d > 0) else {
            // a still image or a file without a duration has no shots; the stage is done
            return Ok(Some(json!({ "shots": 0 })));
        };
        let (path_owned, flag) = (path.to_owned(), cancel.clone());
        let found = tokio::task::spawn_blocking(move || shots_stage(detector.as_ref(), &path_owned, Tick(duration), Tick(MIN_SHOT_TICKS), &flag))
            .await
            .map_err(|e| query(format!("the shot worker stopped: {e}")))?;
        let shots = match found {
            Ok(shots) => shots,
            Err(MiError::Cancelled) => return Ok(None),
            Err(e) => return Err(query(format!("finding the shots of {path}: {e}"))),
        };
        let written = crate::mi_shots::MiShots::new(self.store.clone()).put_shots(asset_id, generation, &shots).await?;
        Ok(Some(json!({ "shots": written })))
    }

    /// Recognise the speech and store the lines in the building generation.
    async fn transcript(
        &self,
        recogniser: Arc<dyn SpeechRecognizer>,
        asset_id: &str,
        generation: u64,
        path: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Transcript, StoreError> {
        let (path_owned, flag) = (path.to_owned(), cancel.clone());
        let found = tokio::task::spawn_blocking(move || transcript_stage(recogniser.as_ref(), &path_owned, &Limits::default(), &flag))
            .await
            .map_err(|e| query(format!("the speech worker stopped: {e}")))?;
        let lines = match found {
            Ok(lines) => lines,
            Err(MiError::Cancelled) => return Ok(Transcript::Cancelled),
            Err(MiError::Unavailable(why)) => {
                log::info!("media index: no transcript for {path}: {why}");
                return Ok(Transcript::NotInstalled);
            }
            Err(e) => return Err(query(format!("recognising the speech of {path}: {e}"))),
        };
        // a stage that runs again writes its lines once
        crate::mi_text::MiText::new(self.store.clone()).clear_recognised(asset_id, generation).await?;
        let written = crate::mi_asr::import_asr(&self.store, asset_id, generation, &lines).await?;
        Ok(Transcript::Done(json!({ "lines": written, "skippedWords": lines.skipped })))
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

enum Transcript {
    Done(serde_json::Value),
    /// No speech worker or model: the stage does not run and no checkpoint is written.
    NotInstalled,
    Cancelled,
}

enum HashStep {
    Done(serde_json::Value),
    Duplicate(String),
    Cancelled,
}

#[cfg(test)]
mod tests;
