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

use cfa4_texture_backend::{BackendError, CompressionBackend, DecodeRequest, EncodeRequest};
use cfa4_texture_ktx::quality;
use cfa4_texture_ktx::{KtxBackend, MANIFEST_FILE, publish};
use cfa4_texture_model::{
    AlphaMode, ChannelBinding, ChannelMetrics, ChannelSemantic, Dimensions, Manifest, MipPolicy, NormalConvention, ParamValue, SourceAsset,
};
use cfa4_texture_nntc::NntcBackend;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Prefix of every cache key of this crate (`cache.entry.key`).
pub const KEY_PREFIX: &str = "tex:";
pub mod neural;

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
    /// Neural jobs only, and only when computed (not for a cache hit): the measured quality of the conventional KTX2 fallback per
    /// channel, to set beside `manifest.quality_metrics` (the NNTC decode). Empty otherwise.
    pub fallback_channels: BTreeMap<ChannelSemantic, ChannelMetrics>,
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
    neural: Option<&'a NntcBackend>,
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
        Self { backend, neural: None, cache, staging_root: staging_root.into(), store_root: store_root.into() }
    }

    /// Adds the NNTC backend, which makes [`Self::run_neural`] available.
    #[must_use]
    pub fn with_neural(mut self, neural: &'a NntcBackend) -> Self {
        self.neural = Some(neural);
        self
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
        let files = manifest
            .textures
            .iter()
            .map(|t| (&t.payload_uri, &t.payload_hash))
            .chain(manifest.fallback_variants.iter().map(|f| (&f.payload_uri, &f.payload_hash)));
        for (uri, hash) in files {
            let file = dir.join(uri);
            if !fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) || sha256_of(&file)? != *hash {
                return None;
            }
        }
        Some(Outcome { key: key.to_owned(), manifest, manifest_path: entry.manifest_path.clone(), cached: true, fallback_channels: BTreeMap::new() })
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
            Ok(Outcome { key: key.clone(), manifest: measured.clone(), manifest_path, cached: false, fallback_channels: BTreeMap::new() })
        })();
        if outcome.is_err() {
            // the entry was not recorded: nothing may stay published
            let _ = fs::remove_dir_all(&final_dir);
        }
        outcome
    }
}

impl<C: CacheIndex + ?Sized> Orchestrator<'_, C> {
    /// The cache key of a neural job: the template's key with both backends' versions, so that a new fallback encoder or a
    /// new NNTC build is a different job.
    fn neural_key(&self, template: &Manifest, nntc: &NntcBackend) -> Result<String, OrchError> {
        let mut t = template.clone();
        t.backend_version = format!("{}+{}", nntc.descriptor().version, self.backend.descriptor().version);
        cache_key(&t)
    }

    /// Runs one neural job: the KTX2 fallback for every source first (encoded, validated, quality measured), then the NNTC
    /// encode with that fallback in its manifest, the CPU decode of the NNTC payload measured against the sources, and one
    /// publication of both sets. Parameters starting with `fallback.` go to the KTX2 encoder, the others to NNTC.
    ///
    /// The manifest's `quality_metrics.channels` hold the NNTC decode; [`Outcome::fallback_channels`] the KTX2 fallback, so the
    /// two can be set side by side. A failed or cancelled run leaves nothing behind, as in [`Self::run`].
    ///
    /// # Errors
    /// [`OrchError::Invalid`] if the orchestrator has no NNTC backend ([`Self::with_neural`]) or the template is not a neural
    /// job; otherwise as [`Self::run`].
    pub fn run_neural(&self, template: &Manifest, sources: &[PathBuf], cancelled: &dyn Fn() -> bool) -> Result<Outcome, OrchError> {
        let nntc = self.neural.ok_or_else(|| OrchError::Invalid("no NNTC backend was added (with_neural)".into()))?;
        if template.backend_kind != cfa4_texture_model::BackendKind::Neural {
            return Err(OrchError::Invalid("a neural job's template must have backend_kind `neural`".into()));
        }
        let key = self.neural_key(template, nntc)?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }
        if let Some(entry) = self.cache.lookup(&key)? {
            if let Some(hit) = self.reuse(&key, template, &entry) {
                return Ok(hit);
            }
            self.cache.forget(&key)?;
            self.remove_entry_dir(&key);
        }
        self.remove_entry_dir(&key);
        let stage = StageDir::create(&self.staging_root)?;
        let (nntc_params, ktx_params) = neural::split_params(&template.encoder_parameters);

        // 1. the conventional fallback, one KTX2 file per source
        let conventional = self.backend.encode(&EncodeRequest {
            sources: sources.to_vec(),
            staging_dir: stage.0.clone(),
            manifest: neural::ktx_template(template, ktx_params),
        })?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }
        let fallback_measured = self.backend.measure_quality(&conventional.manifest, sources, &stage.0)?;
        let fallbacks = neural::fallback_variants(&fallback_measured)?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }

        // 2. the NNTC payload with that fallback
        let neural_template = neural::nntc_template(template, nntc_params, fallbacks);
        let encoded = nntc.encode(&EncodeRequest { sources: sources.to_vec(), staging_dir: stage.0.clone(), manifest: neural_template })?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }

        // 3. the CPU reference decode, measured against the sources
        let decoded_dir = stage.0.join("decoded");
        fs::create_dir(&decoded_dir).map_err(|e| OrchError::Io(format!("{}: {e}", decoded_dir.display())))?;
        nntc.decode(&DecodeRequest { manifest: encoded.manifest.clone(), payload: encoded.payload.clone(), staging_dir: decoded_dir.clone() })?;
        let mut measured = encoded.manifest.clone();
        // the published manifest records the job's own parameters (both backends'), the ones its cache key and a later reuse check read
        measured.encoder_parameters = template.encoder_parameters.clone();
        for (index, path) in sources.iter().enumerate() {
            let bytes = read_limited(path, 1 << 28)?;
            let source = quality::decode_png(&bytes).map_err(|e| OrchError::Invalid(format!("source {index}: {e}")))?;
            let ppm = read_limited(&decoded_dir.join(format!("nntc_decoded_t{index}.ppm")), 1 << 30)?;
            let decoded = neural::read_ppm(&ppm).map_err(|e| OrchError::Invalid(format!("decoded texture {index}: {e}")))?;
            for binding in measured.channel_semantics.clone().iter().filter(|c| usize::try_from(c.source_index).is_ok_and(|i| i == index)) {
                let channel = usize::try_from(binding.source_channel).map_err(|_| OrchError::Invalid("channel index out of range".into()))?;
                let m =
                    quality::measure(&source, &decoded, binding.semantic, channel).map_err(|e| OrchError::Invalid(format!("{:?}: {e}", binding.semantic)))?;
                measured.quality_metrics.channels.insert(binding.semantic, m);
            }
        }
        let _ = fs::remove_dir_all(&decoded_dir);
        let payload_bytes = measured.textures.iter().try_fold(0u64, |acc, t| file_len(&stage.0, &t.payload_uri).map(|n| acc.saturating_add(n)))?;
        let fallback_bytes = fallback_measured.quality_metrics.payload_bytes.unwrap_or(0);
        measured.quality_metrics.payload_bytes = Some(payload_bytes);
        measured.quality_metrics.package_bytes = Some(payload_bytes.saturating_add(fallback_bytes));
        measured.validate().map_err(|e| OrchError::Invalid(format!("the measured neural manifest is invalid: {e}")))?;
        if cancelled() {
            return Err(OrchError::Cancelled);
        }

        // 4. one publication of both sets, then the record
        let final_dir = self.entry_dir(&key)?;
        publish(&measured, &stage.0, &final_dir)?;
        let outcome = (|| {
            let first = measured.textures.first().ok_or_else(|| OrchError::Invalid("the manifest has no texture".into()))?;
            let set_dir = Path::new(&first.payload_uri).parent().ok_or_else(|| OrchError::Invalid("a payload without a directory".into()))?;
            let manifest_path = final_dir.join(set_dir).join(MANIFEST_FILE);
            let size = fs::metadata(&manifest_path)
                .map_err(|e| OrchError::Io(e.to_string()))?
                .len()
                .saturating_add(measured.quality_metrics.package_bytes.unwrap_or(0));
            self.cache.record(&key, &manifest_path, size)?;
            Ok(Outcome {
                key: key.clone(),
                manifest: measured.clone(),
                manifest_path,
                cached: false,
                fallback_channels: fallback_measured.quality_metrics.channels.clone(),
            })
        })();
        if outcome.is_err() {
            let _ = fs::remove_dir_all(&final_dir);
        }
        outcome
    }
}

/// A regular file of at most `max` bytes, whole.
fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, OrchError> {
    let io = |e: std::io::Error| OrchError::Io(format!("{}: {e}", path.display()));
    let meta = fs::symlink_metadata(path).map_err(io)?;
    if !meta.is_file() || meta.len() > max {
        return Err(OrchError::Invalid(format!("{} is not a regular file of at most {max} bytes", path.display())));
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take(max).read_to_end(&mut bytes)).map_err(io)?;
    Ok(bytes)
}

/// The size of the staged file a `payload_uri` names (staging is flat: the last path component).
fn file_len(stage: &Path, uri: &str) -> Result<u64, OrchError> {
    let name = uri.rsplit('/').next().ok_or_else(|| OrchError::Invalid("empty payload path".into()))?;
    fs::metadata(stage.join(name)).map(|m| m.len()).map_err(|e| OrchError::Io(format!("{name}: {e}")))
}

#[cfg(test)]
mod tests;
