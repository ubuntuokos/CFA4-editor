//! The KTX2 backend of the Texture Compression Fabric (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 15, P3b-3).
//!
//! [`KtxBackend`] implements [`CompressionBackend`] for conventional KTX2 payloads. A material set is a list of
//! source images (PNG); the backend encodes **each source into its own KTX2 file** (UASTC, ETC1S or ASTC; the
//! pinned `ktx` worker of `cfa4-texture-host` does the work, confined and bounded), asks the worker to validate every
//! result, and returns a version 2 manifest (`textures`: one entry per file) that has itself been validated.
//!
//! Nothing is published by `encode`: the files stay in the staging directory. [`publish`] moves them to their final
//! place after re-checking their hashes, refuses to overwrite anything and rolls back what it moved when a later
//! step fails, so a failed or aborted run never leaves a valid-looking file behind. The sources are only ever read.
//!
//! No `unsafe`; every failure is a [`BackendError`] value (never-crash rules, R2).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod quality;
pub mod route;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use cfa4_texture_backend::{
    BackendDescriptor, BackendError, BackendErrorCode, CompressionBackend, DecodeRequest, Distribution, EncodeOutcome, EncodeRequest, LicenceInfo, Maturity,
    ValidationReport,
};
use cfa4_texture_host::{AstcBlock, AstcQuality, Codec, ColorSpace as HostColorSpace, EncodeParams, Staging, Worker};
use cfa4_texture_model::{BackendKind, ChannelSemantic, ColorSpace, MAX_ITEMS, Manifest, MipMode, ParamValue, SCHEMA_VERSION, TexturePayload, is_sha256_hex};
use sha2::{Digest, Sha256};

/// Identifier of this backend in [`BackendDescriptor::id`].
pub const BACKEND_ID: &str = "ktx2";
/// The largest source image the backend reads, in bytes.
pub const MAX_SOURCE_BYTES: u64 = 1 << 30;
/// Name of the manifest file [`publish`] writes next to the payloads.
pub const MANIFEST_FILE: &str = "manifest.json";

/// The KTX2 backend over one worker.
#[derive(Debug, Clone)]
pub struct KtxBackend {
    worker: Worker,
    descriptor: BackendDescriptor,
}

fn all_channels() -> Vec<ChannelSemantic> {
    vec![
        ChannelSemantic::BaseColor,
        ChannelSemantic::Normal,
        ChannelSemantic::Roughness,
        ChannelSemantic::Metalness,
        ChannelSemantic::AmbientOcclusion,
        ChannelSemantic::Emissive,
        ChannelSemantic::Opacity,
        ChannelSemantic::Height,
    ]
}

impl KtxBackend {
    /// A backend over `worker`; `ktx_version` is the worker's own version line (see [`Self::probe`]).
    #[must_use]
    pub fn new(worker: Worker, ktx_version: &str) -> Self {
        let descriptor = BackendDescriptor {
            id: BACKEND_ID.into(),
            version: ktx_version.chars().filter(|c| !c.is_control()).take(64).collect(),
            kind: BackendKind::Conventional,
            // stays experimental until the reference-machine measurement (P3c) has passed
            maturity: Maturity::Experimental,
            licence: LicenceInfo { spdx: "Apache-2.0".into(), distribution: Distribution::SeparateDownload },
            channels: all_channels(),
            max_dimension: 16_384,
            required_gpu_features: Vec::new(),
            optional_gpu_features: vec!["texture-compression-bc".into(), "texture-compression-astc".into(), "texture-compression-etc2".into()],
            verified_on: Vec::new(),
            runtime_available: true,
        };
        Self { worker, descriptor }
    }

    /// Asks the worker for its version (in `staging_dir`, which the worker may write) and builds the backend.
    pub fn probe(worker: Worker, staging_dir: &Path) -> Result<Self, BackendError> {
        let staging = Staging::new(staging_dir).map_err(host_error)?;
        let version = worker.version(&staging).map_err(host_error)?;
        Ok(Self::new(worker, &version))
    }
}

fn host_error(e: cfa4_texture_host::Error) -> BackendError {
    BackendError::new(e.backend_code(), e.to_string())
}

fn invalid(message: impl Into<String>) -> BackendError {
    BackendError::new(BackendErrorCode::InvalidInput, message)
}

fn internal(message: impl Into<String>) -> BackendError {
    BackendError::new(BackendErrorCode::Internal, message)
}

/// SHA-256 of a regular file, read in blocks; larger than [`MAX_SOURCE_BYTES`] is a [`BackendErrorCode::ResourceLimit`].
fn sha256_file(path: &Path) -> Result<String, BackendError> {
    let meta = fs::symlink_metadata(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    if !meta.is_file() {
        return Err(invalid(format!("{} is not a regular file", path.display())));
    }
    if meta.len() > MAX_SOURCE_BYTES {
        return Err(BackendError::new(BackendErrorCode::ResourceLimit, format!("{} is larger than {MAX_SOURCE_BYTES} bytes", path.display())));
    }
    let mut file = File::open(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| internal(format!("{}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn int(params: &BTreeMap<String, ParamValue>, key: &str, lo: i64, hi: i64) -> Result<Option<u8>, BackendError> {
    match params.get(key) {
        None => Ok(None),
        Some(ParamValue::Int(v)) if (lo..=hi).contains(v) => Ok(u8::try_from(*v).ok()),
        Some(_) => Err(invalid(format!("encoder parameter `{key}` must be an integer in {lo}..={hi}"))),
    }
}

fn text<'a>(params: &'a BTreeMap<String, ParamValue>, key: &str) -> Result<Option<&'a str>, BackendError> {
    match params.get(key) {
        None => Ok(None),
        Some(ParamValue::Text(t)) => Ok(Some(t.as_str())),
        Some(_) => Err(invalid(format!("encoder parameter `{key}` must be text"))),
    }
}

/// The codec chosen by the manifest's `encoder_parameters` (`encode`: `uastc`, `etc1s` or `astc`) and the format name
/// written into the manifest. An unknown parameter is refused, never ignored.
fn codec_of(params: &BTreeMap<String, ParamValue>) -> Result<(Codec, &'static str), BackendError> {
    let kind = text(params, "encode")?.unwrap_or("uastc");
    let (allowed, codec, format): (&[&str], Codec, &'static str) = match kind {
        "uastc" => (
            &["encode", "quality", "zstd"],
            Codec::Uastc { quality: int(params, "quality", 0, 4)?.unwrap_or(2), zstd: int(params, "zstd", 1, 22)? },
            "ktx2-uastc",
        ),
        "etc1s" => (
            &["encode", "clevel", "qlevel"],
            Codec::Etc1s { clevel: int(params, "clevel", 0, 5)?.unwrap_or(1), qlevel: int(params, "qlevel", 1, 255)?.unwrap_or(128) },
            "ktx2-etc1s",
        ),
        "astc" => {
            let block = match text(params, "block")?.unwrap_or("4x4") {
                "4x4" => AstcBlock::B4x4,
                "6x6" => AstcBlock::B6x6,
                other => return Err(invalid(format!("unsupported ASTC block `{other}` (4x4 or 6x6)"))),
            };
            let quality = match text(params, "quality")?.unwrap_or("medium") {
                "fastest" => AstcQuality::Fastest,
                "fast" => AstcQuality::Fast,
                "medium" => AstcQuality::Medium,
                "thorough" => AstcQuality::Thorough,
                "exhaustive" => AstcQuality::Exhaustive,
                other => return Err(invalid(format!("unsupported ASTC quality `{other}`"))),
            };
            (&["encode", "block", "quality"], Codec::Astc { block, quality }, if block == AstcBlock::B4x4 { "ktx2-astc-4x4" } else { "ktx2-astc-6x6" })
        }
        other => return Err(invalid(format!("unsupported encode `{other}` (uastc, etc1s or astc)"))),
    };
    if let Some(k) = params.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(format!("encoder parameter `{k}` does not apply to {kind}")));
    }
    Ok((codec, format))
}

/// The channel count and colour space of source `index`, from the manifest's channel bindings: a normal map or a
/// colour image has three channels (four when its alpha rides along), any other source as many as it is read from.
fn source_layout(manifest: &Manifest, index: usize) -> Result<(u8, HostColorSpace), BackendError> {
    let bound: Vec<_> = manifest.channel_semantics.iter().filter(|c| usize::try_from(c.source_index).is_ok_and(|i| i == index)).collect();
    let Some(first) = bound.first() else {
        return Err(invalid(format!("no channel reads source {index}")));
    };
    if bound.iter().any(|c| c.color_space != first.color_space) {
        return Err(invalid(format!("source {index} is bound with two colour spaces")));
    }
    let colour = bound.iter().any(|c| matches!(c.semantic, ChannelSemantic::BaseColor | ChannelSemantic::Emissive | ChannelSemantic::Normal));
    let widest = bound.iter().map(|c| c.source_channel).max().unwrap_or(0);
    let channels = if colour { if widest >= 3 { 4 } else { 3 } } else { u8::try_from(widest.saturating_add(1)).unwrap_or(4).clamp(1, 4) };
    let space = if first.color_space == ColorSpace::Srgb { HostColorSpace::Srgb } else { HostColorSpace::Linear };
    Ok((channels, space))
}

/// Characters of an identifier that survive in a file name; the rest becomes `_`.
fn plain(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect()
}

fn staged_name(index: usize) -> String {
    format!("texture-{index}.ktx2")
}

fn remove_all(files: &[PathBuf]) {
    for f in files {
        let _ = fs::remove_file(f);
    }
}

impl KtxBackend {
    fn encode_all(&self, request: &EncodeRequest, staging: &Staging, written: &mut Vec<PathBuf>) -> Result<Manifest, BackendError> {
        let template = &request.manifest;
        let n = template.source_assets.len();
        if n == 0 || n > MAX_ITEMS || request.sources.len() != n {
            return Err(invalid(format!("{} source files for {n} source assets (1..={MAX_ITEMS})", request.sources.len())));
        }
        let (codec, format) = codec_of(&template.encoder_parameters)?;
        let mipmaps = template.mip_policy.mode != MipMode::None;
        // the sources are checked against the manifest before anything is encoded: a swapped or edited file is refused
        for (i, (path, asset)) in request.sources.iter().zip(&template.source_assets).enumerate() {
            if sha256_file(path)? != asset.sha256 {
                return Err(invalid(format!("source {i} ({}) does not match the sha256 of its source asset", asset.asset_id)));
            }
        }
        let set_dir = plain(&template.texture_set_id);
        let mut textures = Vec::with_capacity(n);
        let mut total: u64 = 0;
        for (i, path) in request.sources.iter().enumerate() {
            let (channels, color_space) = source_layout(template, i)?;
            let name = staged_name(i);
            let artifact = self.worker.encode(path, staging, &name, &EncodeParams { channels, color_space, codec, mipmaps }).map_err(host_error)?;
            written.push(artifact.path.clone());
            let checked = self.worker.validate(&artifact.path, staging).map_err(host_error)?;
            if !checked.valid {
                let why = checked.messages.first().map_or("no message", String::as_str);
                return Err(BackendError::new(BackendErrorCode::ToolFailed, format!("ktx validate refused texture {i}: {why}")));
            }
            total = total.saturating_add(artifact.bytes);
            textures.push(TexturePayload {
                source_index: u32::try_from(i).ok(),
                covers_all_sources: false,
                role: None,
                format: format.to_owned(),
                payload_uri: format!("{set_dir}/{name}"),
                payload_hash: artifact.sha256,
            });
        }
        let mut manifest = template.clone();
        manifest.schema_version = SCHEMA_VERSION;
        manifest.backend_id = format.to_owned();
        manifest.backend_kind = BackendKind::Conventional;
        manifest.backend_version = self.descriptor.version.clone();
        let first = textures.first().ok_or_else(|| internal("no texture was written"))?;
        manifest.payload_uri = first.payload_uri.clone();
        manifest.payload_hash = first.payload_hash.clone();
        manifest.textures = textures;
        manifest.quality_metrics.payload_bytes = Some(total);
        // no fallback variant is written by this backend, so the package is the payload
        manifest.quality_metrics.package_bytes = Some(total);
        manifest.provenance.tool = format!("cfa4-texture-ktx {}", env!("CARGO_PKG_VERSION"));
        manifest.validate().map_err(|e| invalid(format!("the assembled manifest is invalid: {e}")))?;
        Ok(manifest)
    }
}

impl CompressionBackend for KtxBackend {
    fn descriptor(&self) -> &BackendDescriptor {
        &self.descriptor
    }

    /// Encodes every source into `texture-<i>.ktx2` in the staging directory and returns the validated manifest.
    /// `request.manifest` is the template: its sources (with their SHA-256), channel bindings, dimensions, mip policy,
    /// conventions, `encoder_parameters` and provenance time are kept; the payload fields, backend identity and
    /// `payload_bytes` are filled in. On any failure the files written by this call are removed.
    fn encode(&self, request: &EncodeRequest) -> Result<EncodeOutcome, BackendError> {
        let staging = Staging::new(&request.staging_dir).map_err(host_error)?;
        let mut written = Vec::new();
        match self.encode_all(request, &staging, &mut written) {
            Ok(manifest) => {
                let payload = written.first().cloned().ok_or_else(|| internal("no payload"))?;
                Ok(EncodeOutcome { payload, manifest })
            }
            Err(e) => {
                remove_all(&written);
                Err(e)
            }
        }
    }

    /// KTX2 payloads reach the GPU in their compressed form (P3b-5); decoding to pixels is not offered.
    fn decode(&self, _request: &DecodeRequest) -> Result<(), BackendError> {
        Err(BackendError::new(BackendErrorCode::Unsupported, "KTX2 payloads are uploaded compressed; decoding to pixels is not offered"))
    }

    /// Checks one payload file against the manifest entry with the same file name (hash) and asks the worker whether it
    /// is a valid KTX2 file.
    fn validate(&self, manifest: &Manifest, payload: &Path) -> Result<ValidationReport, BackendError> {
        let name = payload.file_name().and_then(|n| n.to_str()).ok_or_else(|| invalid("the payload has no file name"))?;
        let entry = manifest
            .textures
            .iter()
            .find(|t| t.payload_uri.rsplit('/').next() == Some(name))
            .ok_or_else(|| invalid(format!("the manifest has no payload named {name}")))?;
        let hash_ok = is_sha256_hex(&entry.payload_hash) && sha256_file(payload)? == entry.payload_hash;
        let dir = payload.parent().ok_or_else(|| invalid("the payload has no directory"))?;
        let staging = Staging::new(dir).map_err(host_error)?;
        let checked = self.worker.validate(payload, &staging).map_err(host_error)?;
        Ok(ValidationReport { payload_hash_ok: hash_ok, decodes: checked.valid, notes: checked.messages })
    }
}

/// The whole of a regular file, at most `max` bytes.
fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>, BackendError> {
    let meta = fs::symlink_metadata(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    if !meta.is_file() {
        return Err(invalid(format!("{} is not a regular file", path.display())));
    }
    if meta.len() > max {
        return Err(BackendError::new(BackendErrorCode::ResourceLimit, format!("{} is larger than {max} bytes", path.display())));
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take(max.saturating_add(1)).read_to_end(&mut bytes)).map_err(|e| internal(format!("{}: {e}", path.display())))?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > max) {
        return Err(BackendError::new(BackendErrorCode::ResourceLimit, format!("{} grew past {max} bytes while it was read", path.display())));
    }
    Ok(bytes)
}

impl KtxBackend {
    /// Measures how far the decoded textures are from their sources and returns `manifest` with
    /// `quality_metrics.channels` filled (P3b-4a): per channel binding the PSNR, the SSIM and, for colour channels, the
    /// CIEDE2000 mean ([`quality`]). `sources` are the files `manifest.source_assets` describe (checked against their
    /// SHA-256 again), the encoded files are in `staging_dir` under their `payload_uri` file names (checked against
    /// their hashes). The worker decodes each KTX2 file to a temporary PNG in `staging_dir`, which is removed whether
    /// or not the measurement succeeds. Nothing else in the manifest changes.
    ///
    /// # Errors
    /// [`BackendErrorCode::InvalidInput`] for a manifest with no per-texture payloads, a changed source or payload, or
    /// an image the PNG reader refuses (the encoder takes only 8-bit PNG sources); the worker's own errors otherwise.
    pub fn measure_quality(&self, manifest: &Manifest, sources: &[PathBuf], staging_dir: &Path) -> Result<Manifest, BackendError> {
        manifest.validate().map_err(|e| invalid(format!("manifest: {e}")))?;
        if sources.len() != manifest.source_assets.len() {
            return Err(invalid(format!("{} source files for {} source assets", sources.len(), manifest.source_assets.len())));
        }
        if manifest.textures.iter().any(|t| t.source_index.is_none() || t.covers_all_sources) {
            return Err(invalid("quality is measured for per-texture payloads only"));
        }
        let staging = Staging::new(staging_dir).map_err(host_error)?;
        let mut out = manifest.clone();
        for texture in &manifest.textures {
            let Some(index) = texture.source_index.and_then(|i| usize::try_from(i).ok()) else {
                return Err(invalid("a texture has no source index"));
            };
            let (source_path, asset) = sources.get(index).zip(manifest.source_assets.get(index)).ok_or_else(|| invalid(format!("no source {index}")))?;
            let source_bytes = read_bounded(source_path, MAX_SOURCE_BYTES)?;
            let source_hash: String = Sha256::digest(&source_bytes).iter().map(|b| format!("{b:02x}")).collect();
            if source_hash != asset.sha256 {
                return Err(invalid(format!("source {index} ({}) does not match the sha256 of its source asset", asset.asset_id)));
            }
            let file_name = texture.payload_uri.rsplit('/').next().ok_or_else(|| invalid("empty payload path"))?;
            let encoded = staging.dir().join(file_name);
            if sha256_file(&encoded)? != texture.payload_hash {
                return Err(invalid(format!("staged {file_name} does not match its hash in the manifest")));
            }
            let decoded_name = format!("texture-{index}.decoded.png");
            let artifact = self.worker.extract_png(&encoded, &staging, &decoded_name).map_err(host_error)?;
            let decoded_bytes = read_bounded(&artifact.path, MAX_SOURCE_BYTES);
            let _ = fs::remove_file(&artifact.path);
            let source_image = quality::decode_png(&source_bytes).map_err(|e| invalid(format!("source {index}: {e}")))?;
            let decoded_image = quality::decode_png(&decoded_bytes?).map_err(|e| invalid(format!("decoded texture {index}: {e}")))?;
            for binding in manifest.channel_semantics.iter().filter(|c| usize::try_from(c.source_index).is_ok_and(|i| i == index)) {
                let channel = usize::try_from(binding.source_channel).map_err(|_| invalid("channel index out of range"))?;
                let metrics = quality::measure(&source_image, &decoded_image, binding.semantic, channel)
                    .map_err(|e| invalid(format!("{:?} of source {index}: {e}", binding.semantic)))?;
                out.quality_metrics.channels.insert(binding.semantic, metrics);
            }
        }
        out.validate().map_err(|e| invalid(format!("the manifest with quality is invalid: {e}")))?;
        Ok(out)
    }
}

/// Moves the staged payloads and fallback variants of `manifest` from `staging_dir` into `final_dir` (at `payload_uri`) and writes
/// `manifest.json` beside them. Before anything moves, every staged file is hashed against the manifest and every
/// destination must be free: an existing file is never replaced. If a step fails, what was moved is moved back or
/// removed, so the final place holds a complete set or nothing of it. Both directories must be on one file system.
pub fn publish(manifest: &Manifest, staging_dir: &Path, final_dir: &Path) -> Result<(), BackendError> {
    manifest.validate().map_err(|e| invalid(format!("manifest: {e}")))?;
    let json = manifest.to_json().map_err(|e| invalid(format!("manifest: {e}")))?;
    let mut plan: Vec<(PathBuf, PathBuf)> = Vec::new();
    // the payloads and, for a neural manifest, the conventional fallback files: one set, one publication
    let files =
        manifest.textures.iter().map(|t| (&t.payload_uri, &t.payload_hash)).chain(manifest.fallback_variants.iter().map(|f| (&f.payload_uri, &f.payload_hash)));
    for (uri, hash) in files {
        let name = uri.rsplit('/').next().ok_or_else(|| invalid("empty payload path"))?;
        let from = staging_dir.join(name);
        if sha256_file(&from)? != *hash {
            return Err(invalid(format!("staged {name} does not match its hash in the manifest")));
        }
        let to = final_dir.join(uri);
        if fs::symlink_metadata(&to).is_ok() {
            return Err(invalid(format!("{} already exists and is never replaced", to.display())));
        }
        plan.push((from, to));
    }
    let set_dir = plan.first().and_then(|(_, to)| to.parent()).ok_or_else(|| internal("no payload"))?;
    let manifest_path = set_dir.join(MANIFEST_FILE);
    if fs::symlink_metadata(&manifest_path).is_ok() {
        return Err(invalid(format!("{} already exists and is never replaced", manifest_path.display())));
    }
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let step = (|| -> Result<(), BackendError> {
        for (from, to) in &plan {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| internal(format!("{}: {e}", parent.display())))?;
            }
            fs::rename(from, to).map_err(|e| internal(format!("{} -> {}: {e}", from.display(), to.display())))?;
            moved.push((from.clone(), to.clone()));
        }
        let tmp = manifest_path.with_extension("json.part");
        fs::write(&tmp, json.as_bytes()).map_err(|e| internal(format!("{}: {e}", tmp.display())))?;
        fs::rename(&tmp, &manifest_path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            internal(format!("{}: {e}", manifest_path.display()))
        })
    })();
    if let Err(e) = step {
        for (from, to) in moved.iter().rev() {
            if fs::rename(to, from).is_err() {
                let _ = fs::remove_file(to);
            }
        }
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
