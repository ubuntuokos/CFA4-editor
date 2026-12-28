//! Orchestration of the Texture Compression Fabric (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 15, P3b-4b).
//!
//! One [`Orchestrator::run`] takes a manifest template and its source files and returns a published, validated,
//! quality-measured result:
//!
//! 1. the job's content-addressed [`cache_key`] (`tex:` + SHA-256 of everything that decides the output: the source
//!    hashes, channel bindings, mip policy, conventions, encoder parameters and the backend version, but not the time);
//! 2. a hit in the [`CacheIndex`] is reused **only after** its manifest and every payload file have been re-checked
//!    against their hashes; a stale or damaged entry is forgotten and recomputed;
//! 3. a miss encodes into a private staging directory, measures the quality, publishes into `<store>/<key hex>/`
//!    (the files first, `manifest.json` last, never over an existing file) and only then records the entry.
//!
//! A failed or cancelled run leaves no staging directory, no published file and no cache entry. The index is a trait:
//! this crate knows no database (the PostgreSQL `cache.entry` adapter lives in `cfa4-store`). Cancellation is checked
//! between the stages; a stage in progress (one worker process, bounded by its own timeout) is not interrupted.
//!
//! No `unsafe`; every failure is an [`OrchError`] value.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cfa4_texture_backend::{BackendError, CompressionBackend, EncodeRequest};
use cfa4_texture_ktx::{KtxBackend, MANIFEST_FILE, publish};
use cfa4_texture_model::{AlphaMode, ChannelBinding, Dimensions, Manifest, MipPolicy, NormalConvention, ParamValue, SourceAsset};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Prefix of every cache key of this crate (`cache.entry.key`).
pub const KEY_PREFIX: &str = "tex:";
/// Bump when the encode or quality logic changes in a way that changes the output for the same inputs.
pub const PIPELINE_REVISION: u32 = 1;
/// The largest manifest file a cached entry may have.
pub const MAX_MANIFEST_BYTES: u64 = 16 << 20;

/// Everything that failed a run.
#[derive(Debug, thiserror::Error)]
pub enum OrchError {
    #[error("backend: {0}")]
    Backend(#[from] BackendError),
    #[error("cache index: {0}")]
    Cache(String),
    #[error("{0}")]
    Io(String),
    #[error("invalid job: {0}")]
    Invalid(String),
    #[error("cancelled")]
    Cancelled,
}

/// A recorded result: the path of its `manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedEntry {
    pub manifest_path: PathBuf,
}

/// The cache index (`cache.entry` in production). Methods are synchronous; an async store blocks inside its adapter.
pub trait CacheIndex {
    /// The entry for `key`, if any (and marks it used).
    ///
    /// # Errors
    /// [`OrchError::Cache`] when the index cannot be read.
    fn lookup(&self, key: &str) -> Result<Option<CachedEntry>, OrchError>;
    /// Adds or replaces the entry; `size_bytes` is what the entry occupies on disk.
    ///
    /// # Errors
    /// [`OrchError::Cache`] when it cannot be written.
    fn record(&self, key: &str, manifest_path: &Path, size_bytes: u64) -> Result<(), OrchError>;
    /// Forgets the entry (the orchestrator deletes the files).
    ///
    /// # Errors
    /// [`OrchError::Cache`] when it cannot be written.
    fn forget(&self, key: &str) -> Result<(), OrchError>;
}

#[derive(Serialize)]
struct KeyMaterial<'a> {
    scheme: &'static str,
    pipeline_revision: u32,
    schema_version: u32,
    material_id: &'a str,
    texture_set_id: &'a str,
    source_assets: &'a [SourceAsset],
    channel_semantics: &'a [ChannelBinding],
    dimensions: &'a Dimensions,
    mip_policy: &'a MipPolicy,
    alpha_mode: &'a AlphaMode,
    normal_map_convention: &'a NormalConvention,
    backend_version: &'a str,
    encoder_parameters: &'a BTreeMap<String, ParamValue>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The content-addressed key of a job: `tex:` and 64 lower-case hex digits. Equal for equal inputs (field order and
/// creation time do not matter), different when any input that changes the output differs.
///
/// # Errors
/// [`OrchError::Invalid`] if the template cannot be serialised (never for a manifest that parsed).
pub fn cache_key(template: &Manifest) -> Result<String, OrchError> {
    let material = KeyMaterial {
        scheme: "cfa4-texture-cache",
        pipeline_revision: PIPELINE_REVISION,
        schema_version: template.schema_version,
        material_id: &template.material_id,
        texture_set_id: &template.texture_set_id,
        source_assets: &template.source_assets,
        channel_semantics: &template.channel_semantics,
        dimensions: &template.dimensions,
        mip_policy: &template.mip_policy,
        alpha_mode: &template.alpha_mode,
        normal_map_convention: &template.normal_map_convention,
        backend_version: &template.backend_version,
        encoder_parameters: &template.encoder_parameters,
    };
    // `serde_json::Value` objects are sorted maps, so the text is canonical
    let value = serde_json::to_value(&material).map_err(|e| OrchError::Invalid(e.to_string()))?;
    let text = serde_json::to_vec(&value).map_err(|e| OrchError::Invalid(e.to_string()))?;
    Ok(format!("{KEY_PREFIX}{}", hex(&Sha256::digest(&text))))
}

fn key_hex(key: &str) -> Result<&str, OrchError> {
    let digits = key.strip_prefix(KEY_PREFIX).ok_or_else(|| OrchError::Invalid("not a texture cache key".into()))?;
    if digits.len() == 64 && digits.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        Ok(digits)
    } else {
        Err(OrchError::Invalid("a texture cache key is `tex:` and 64 lower-case hex digits".into()))
    }
}

/// A result of [`Orchestrator::run`].
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub key: String,
    pub manifest: Manifest,
    pub manifest_path: PathBuf,
    /// `true` when a validated cached result was reused and nothing was encoded.
    pub cached: bool,
}

/// A private staging directory, removed on drop.
struct StageDir(PathBuf);

impl StageDir {
    fn create(root: &Path) -> Result<Self, OrchError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(root).map_err(|e| OrchError::Io(format!("{}: {e}", root.display())))?;
        let dir = root.join(format!("job-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&dir).map_err(|e| OrchError::Io(format!("{}: {e}", dir.display())))?;
        Ok(Self(dir))
    }
}

impl Drop for StageDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs jobs against one backend, one cache index, one staging root and one store root.
pub struct Orchestrator<'a, C: CacheIndex + ?Sized> {
    backend: &'a KtxBackend,
    cache: &'a C,
    staging_root: PathBuf,
    store_root: PathBuf,
}

fn sha256_of(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n)?);
    }
    Some(hex(&hasher.finalize()))
}

impl<'a, C: CacheIndex + ?Sized> Orchestrator<'a, C> {
    #[must_use]
    pub fn new(backend: &'a KtxBackend, cache: &'a C, staging_root: impl Into<PathBuf>, store_root: impl Into<PathBuf>) -> Self {
        Self { backend, cache, staging_root: staging_root.into(), store_root: store_root.into() }
    }

    /// The directory a key's result is published into.
    fn entry_dir(&self, key: &str) -> Result<PathBuf, OrchError> {
        Ok(self.store_root.join(key_hex(key)?))
    }

    /// A cached entry is usable only if its manifest parses and validates, describes the same sources and parameters as
    /// the job, lies under the entry's own directory, and every payload file still has its hash.
    fn reuse(&self, key: &str, template: &Manifest, entry: &CachedEntry) -> Option<Outcome> {
        let dir = self.entry_dir(key).ok()?;
        if !entry.manifest_path.starts_with(&dir) || entry.manifest_path.file_name()?.to_str()? != MANIFEST_FILE {
            return None;
        }
        let meta = fs::symlink_metadata(&entry.manifest_path).ok()?;
        if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        File::open(&entry.manifest_path).ok()?.take(MAX_MANIFEST_BYTES).read_to_end(&mut bytes).ok()?;
        let manifest = Manifest::from_json(&bytes).ok()?;
        manifest.validate().ok()?;
        if manifest.source_assets != template.source_assets
            || manifest.encoder_parameters != template.encoder_parameters
            || manifest.channel_semantics != template.channel_semantics
        {
            return None;
        }
        for t in &manifest.textures {
            let file = dir.join(&t.payload_uri);
            if !fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) || sha256_of(&file)? != t.payload_hash {
                return None;
            }
        }
        Some(Outcome { key: key.to_owned(), manifest, manifest_path: entry.manifest_path.clone(), cached: true })
    }

    fn remove_entry_dir(&self, key: &str) {
        if let Ok(dir) = self.entry_dir(key) {
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// Runs one job (see the crate documentation). `cancelled` is polled between the stages.
    ///
    /// # Errors
    /// [`OrchError`]; on any error nothing of the run remains: no staging directory, no published file, no cache entry.
    pub fn run(&self, template: &Manifest, sources: &[PathBuf], cancelled: &dyn Fn() -> bool) -> Result<Outcome, OrchError> {
        let key = cache_key(template)?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }
        if let Some(entry) = self.cache.lookup(&key)? {
            if let Some(hit) = self.reuse(&key, template, &entry) {
                return Ok(hit);
            }
            // stale or damaged: forget it and rebuild
            self.cache.forget(&key)?;
            self.remove_entry_dir(&key);
        }
        // a directory without an entry is the leftover of a crash between the publish and the record; it is ours (named
        // by the key), so it is cleared rather than refused
        self.remove_entry_dir(&key);
        let stage = StageDir::create(&self.staging_root)?;
        let encoded = self.backend.encode(&EncodeRequest { sources: sources.to_vec(), staging_dir: stage.0.clone(), manifest: template.clone() })?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }
        let measured = self.backend.measure_quality(&encoded.manifest, sources, &stage.0)?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }
        let final_dir = self.entry_dir(&key)?;
        publish(&measured, &stage.0, &final_dir)?;
        let outcome = (|| {
            let first = measured.textures.first().ok_or_else(|| OrchError::Invalid("the manifest has no texture".into()))?;
            let set_dir = Path::new(&first.payload_uri).parent().ok_or_else(|| OrchError::Invalid("a payload without a directory".into()))?;
            let manifest_path = final_dir.join(set_dir).join(MANIFEST_FILE);
            let size = fs::metadata(&manifest_path)
                .map_err(|e| OrchError::Io(e.to_string()))?
                .len()
                .saturating_add(measured.quality_metrics.payload_bytes.unwrap_or(0));
            self.cache.record(&key, &manifest_path, size)?;
            Ok(Outcome { key: key.clone(), manifest: measured.clone(), manifest_path, cached: false })
        })();
        if outcome.is_err() {
            // the entry was not recorded: nothing may stay published
            let _ = fs::remove_dir_all(&final_dir);
        }
        outcome
    }
}

#[cfg(test)]
mod tests;
