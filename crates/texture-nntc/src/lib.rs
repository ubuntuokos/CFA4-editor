//! The NNTC backend of the Texture Compression Fabric (docs/plans/CFA4-TECH-INTEL-TSNC-001.md, chapter 16, P4-2).
//!
//! NNTC packs a PBR material set (1 to 6 textures of three channels) into two mipmapped latent textures
//! (`lat0`: BC5, full resolution; `lat1`: 8 bit, a quarter of the resolution) and a JSON descriptor with the fitted
//! decoder; the decode is two ordinary texture samples and a small matrix product. The pinned donor tool
//! (`workers/texture-nntc/`, CPU backend only) parses hostile images, so it runs as a separate confined process
//! through `cfa4-texture-host` and its output is checked here before anything is believed: the descriptor, both DDS
//! headers and every file length ([`layout`]), then the SHA-256 of each file.
//!
//! A neural manifest needs a conventional fallback, and this backend does not make one: the template manifest in the
//! request must already carry the validated `fallback_variants` (the orchestrator encodes the KTX2 fallback first).
//! Nothing is published by `encode`; the three files stay in the staging directory.
//!
//! Scope of P4-2: the base profile (`c0` = 1 or 2, one level-0 file). A two-file level 0 (`c0` 3 or 4) is refused as
//! [`BackendErrorCode::Unsupported`] until the plan allows its payload role. No `unsafe`; every failure is a
//! [`BackendError`] value (never-crash rules, R2).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod decode;
pub mod layout;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use cfa4_texture_backend::{
    BackendDescriptor, BackendError, BackendErrorCode, CompressionBackend, DecodeRequest, Distribution, EncodeOutcome, EncodeRequest, LicenceInfo, Maturity,
    ValidationReport,
};
use cfa4_texture_host::{Staging, Worker};
use cfa4_texture_model::{BackendKind, ChannelSemantic, MAX_ITEMS, Manifest, MipMode, ParamValue, PayloadRole, SCHEMA_VERSION, TexturePayload, is_sha256_hex};
use sha2::{Digest, Sha256};

/// Identifier of this backend in [`BackendDescriptor::id`].
pub const BACKEND_ID: &str = "nntc";
/// The donor commit this backend was written against and the worker is built from (`workers/texture-nntc/`).
pub const DONOR_COMMIT: &str = "8e1864079ce4a768b3347b0580d7e5d4cbc5a5fe";
/// Environment variable naming the worker executable (`nntc_encode`).
pub const WORKER_ENV: &str = "CFA4_NNTC";
/// Where an installed CFA4 keeps the worker.
pub const INSTALLED_WORKER: &str = "/opt/cfa4/bin/nntc_encode";
/// Most source textures one NNTC asset holds.
pub const MAX_SOURCES: usize = 6;
/// The largest source image the backend reads, in bytes.
pub const MAX_SOURCE_BYTES: u64 = 1 << 30;
/// Largest edge accepted. The donor's own measurements stop at 4096; larger needs a measurement first (plan 16.3, P4-6).
pub const MAX_DIMENSION: u32 = 4096;
/// A full NNTC encode of 1024x1024x3 takes about 3.5 minutes on 4 cores (plan 13.7, B3): the default limit is an hour.
pub const ENCODE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3600);

/// File names the worker is asked to write (descriptor `-o staging/nntc.json`).
const LAT0: &str = "nntc_lat0.dds";
const LAT1: &str = "nntc_lat1.dds";
const DESCRIPTOR: &str = "nntc.json";

/// The NNTC backend over one worker.
#[derive(Debug, Clone)]
pub struct NntcBackend {
    worker: Worker,
    descriptor: BackendDescriptor,
}

impl NntcBackend {
    /// A backend over `worker` (a longer time limit than the `ktx` default is applied).
    #[must_use]
    pub fn new(worker: Worker) -> Self {
        let descriptor = BackendDescriptor {
            id: BACKEND_ID.into(),
            version: DONOR_COMMIT.chars().take(12).collect(),
            kind: BackendKind::Neural,
            // stays experimental until the P4-6 measurement and the owner's gate decision
            maturity: Maturity::Experimental,
            licence: LicenceInfo { spdx: "Apache-2.0".into(), distribution: Distribution::SeparateDownload },
            channels: vec![
                ChannelSemantic::BaseColor,
                ChannelSemantic::Normal,
                ChannelSemantic::Roughness,
                ChannelSemantic::Metalness,
                ChannelSemantic::AmbientOcclusion,
                ChannelSemantic::Emissive,
                ChannelSemantic::Height,
            ],
            max_dimension: MAX_DIMENSION,
            required_gpu_features: Vec::new(),
            optional_gpu_features: Vec::new(),
            verified_on: Vec::new(),
            runtime_available: true,
        };
        Self { worker: worker.with_timeout(ENCODE_TIMEOUT), descriptor }
    }

    /// Finds the worker (`CFA4_NNTC`, else the installed path) with the confining launcher.
    ///
    /// # Errors
    /// [`BackendErrorCode::RuntimeBlocked`] when the worker or the launcher is missing: the engine works as before.
    pub fn discover() -> Result<Self, BackendError> {
        Worker::discover_named(WORKER_ENV, INSTALLED_WORKER).map(Self::new).map_err(host_error)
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

fn tool_failed(message: impl Into<String>) -> BackendError {
    BackendError::new(BackendErrorCode::ToolFailed, message)
}

fn unsupported(message: impl Into<String>) -> BackendError {
    BackendError::new(BackendErrorCode::Unsupported, message)
}

/// The whole of a regular file, at most `max` bytes.
fn read_file(path: &Path, max: u64) -> Result<Vec<u8>, BackendError> {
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

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path, max: u64) -> Result<String, BackendError> {
    Ok(hex(&read_file(path, max)?))
}

fn int(params: &BTreeMap<String, ParamValue>, key: &str, lo: i64, hi: i64) -> Result<Option<i64>, BackendError> {
    match params.get(key) {
        None => Ok(None),
        Some(ParamValue::Int(v)) if (lo..=hi).contains(v) => Ok(Some(*v)),
        Some(_) => Err(invalid(format!("encoder parameter `{key}` must be an integer in {lo}..={hi}"))),
    }
}

/// The encoder arguments chosen by `encoder_parameters`: `c0` (channels of latent 0, 1 or 2), `c1` (channels of latent 1,
/// 1 to 4), `rounds` (more rounds: better and slower) and `jobs` (threads). An unknown parameter is refused, never ignored.
fn encoder_args(params: &BTreeMap<String, ParamValue>) -> Result<Vec<OsString>, BackendError> {
    if let Some(k) = params.keys().find(|k| !["c0", "c1", "rounds", "jobs"].contains(&k.as_str())) {
        return Err(invalid(format!("encoder parameter `{k}` is not one of c0, c1, rounds, jobs")));
    }
    if matches!(params.get("c0"), Some(ParamValue::Int(3 | 4))) {
        return Err(unsupported("c0 of 3 or 4 writes a two-file level 0, which this backend does not support yet"));
    }
    let mut args: Vec<OsString> =
        vec!["--c0".into(), int(params, "c0", 1, 2)?.unwrap_or(2).to_string().into(), "--c1".into(), int(params, "c1", 1, 4)?.unwrap_or(4).to_string().into()];
    if let Some(r) = int(params, "rounds", 1, 200)? {
        args.extend(["--rounds".into(), r.to_string().into()]);
    }
    if let Some(j) = int(params, "jobs", 1, 64)? {
        args.extend(["-j".into(), j.to_string().into()]);
    }
    Ok(args)
}

/// Characters of an identifier that survive in a path; the rest becomes `_`.
fn plain(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect()
}

/// What the three files in `dir` are, checked against the descriptor; returns the layout and the three file hashes
/// and sizes in the order lat0, lat1, descriptor.
struct Checked {
    layout: layout::Layout,
    files: [(String, u64); 3],
}

fn check_files(dir: &Path) -> Result<Checked, BackendError> {
    let desc_bytes = read_file(&dir.join(DESCRIPTOR), layout::MAX_DESCRIPTOR_BYTES)?;
    let (found, value) = layout::read_descriptor(&desc_bytes).map_err(|m| if m.starts_with("unsupported") { unsupported(m) } else { tool_failed(m) })?;
    if found.lat0_file != LAT0 || found.lat1_file != LAT1 {
        return Err(tool_failed(format!("the descriptor names {} and {}, not the files that were asked for", found.lat0_file, found.lat1_file)));
    }
    let textures = value.get("textures").and_then(|t| t.as_array()).ok_or_else(|| internal("descriptor lost its textures"))?;
    let (w, h) = (u64::from(found.width), u64::from(found.height));
    let (w1, h1) = layout::level1_extent(w, h);
    let mut files = [(String::new(), 0u64), (String::new(), 0u64), (String::new(), 0u64)];
    for (slot, (name, entry, ew, eh)) in [(LAT0, textures.first(), w, h), (LAT1, textures.get(1), w1, h1)].into_iter().enumerate() {
        let entry = entry.ok_or_else(|| internal("descriptor lost a texture"))?;
        let bytes = read_file(&dir.join(name), 1 << 30)?;
        layout::check_dds(&bytes, entry, ew, eh).map_err(|m| tool_failed(format!("{name}: {m}")))?;
        if let Some(f) = files.get_mut(slot) {
            *f = (hex(&bytes), u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        }
    }
    if let Some(f) = files.get_mut(2) {
        *f = (hex(&desc_bytes), u64::try_from(desc_bytes.len()).unwrap_or(u64::MAX));
    }
    Ok(Checked { layout: found, files })
}

/// Reads the three files in `dir` and decodes mip 0 on the CPU. The structure is checked first ([`check_files`]).
fn decode_dir(dir: &Path) -> Result<decode::Decoded, BackendError> {
    check_files(dir)?;
    let desc = read_file(&dir.join(DESCRIPTOR), layout::MAX_DESCRIPTOR_BYTES)?;
    let (l0, l1) = (read_file(&dir.join(LAT0), 1 << 30)?, read_file(&dir.join(LAT1), 1 << 30)?);
    decode::decode_mip0(&desc, &l0, &l1).map_err(|m| if m.starts_with("unsupported") { unsupported(m) } else { tool_failed(m) })
}

fn remove_outputs(dir: &Path) {
    for name in [LAT0, LAT1, DESCRIPTOR] {
        let _ = fs::remove_file(dir.join(name));
    }
}

impl NntcBackend {
    fn encode_all(&self, request: &EncodeRequest, staging: &Staging) -> Result<Manifest, BackendError> {
        let template = &request.manifest;
        let n = template.source_assets.len();
        if n == 0 || n > MAX_SOURCES.min(MAX_ITEMS) || request.sources.len() != n {
            return Err(invalid(format!("{} source files for {n} source assets (1..={MAX_SOURCES})", request.sources.len())));
        }
        if template.fallback_variants.is_empty() {
            return Err(invalid("the template needs the validated conventional fallback first: a neural manifest without one is refused"));
        }
        if template.mip_policy.mode == MipMode::Count {
            return Err(unsupported("a mip count is not supported; use full or none"));
        }
        if template.dimensions.width > MAX_DIMENSION || template.dimensions.height > MAX_DIMENSION {
            return Err(BackendError::new(BackendErrorCode::ResourceLimit, format!("larger than {MAX_DIMENSION} texels per edge needs a measurement first")));
        }
        if template.channel_semantics.iter().any(|c| c.source_channel > 2 || c.semantic == ChannelSemantic::Opacity) {
            return Err(unsupported("NNTC encodes three colour channels per source: no alpha or fourth channel"));
        }
        let mut args = encoder_args(&template.encoder_parameters)?;
        for (i, (path, asset)) in request.sources.iter().zip(&template.source_assets).enumerate() {
            if !path.is_absolute() {
                return Err(invalid(format!("source {i} is not an absolute path")));
            }
            if sha256_file(path, MAX_SOURCE_BYTES)? != asset.sha256 {
                return Err(invalid(format!("source {i} ({}) does not match the sha256 of its source asset", asset.asset_id)));
            }
        }
        let set_json = staging.new_file(DESCRIPTOR).map_err(host_error)?;
        let mut argv: Vec<OsString> = request.sources.iter().map(|p| p.clone().into_os_string()).collect();
        argv.extend(["-o".into(), set_json.clone().into_os_string(), "--backend".into(), "cpu".into(), "--quiet".into()]);
        if template.mip_policy.mode == MipMode::None {
            argv.extend(["--mips".into(), "0".into()]);
        }
        argv.append(&mut args);
        let reads: Vec<&Path> = request.sources.iter().map(PathBuf::as_path).collect();
        let run = self.worker.run_tool(&argv, &reads, staging).map_err(host_error)?;
        if run.code != 0 {
            let last = run.stderr.lines().chain(run.stdout.lines()).map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("no message");
            return Err(tool_failed(format!("nntc_encode exited with {}: {}", run.code, last.chars().take(300).collect::<String>())));
        }
        let checked = check_files(staging.dir())?;
        if (checked.layout.width, checked.layout.height) != (template.dimensions.width, template.dimensions.height) {
            return Err(invalid(format!(
                "the encoder wrote {}x{} (it pads to a multiple of 4), the manifest says {}x{}",
                checked.layout.width, checked.layout.height, template.dimensions.width, template.dimensions.height
            )));
        }
        if usize::try_from(checked.layout.textures_out).ok() != Some(n) {
            return Err(tool_failed(format!("the encoder wrote {} textures for {n} sources", checked.layout.textures_out)));
        }
        let set_dir = plain(&template.texture_set_id);
        let entry = |(name, role, format): (&str, PayloadRole, &str), (hash, _): &(String, u64)| TexturePayload {
            source_index: None,
            covers_all_sources: true,
            role: Some(role),
            format: format.to_owned(),
            payload_uri: format!("{set_dir}/{name}"),
            payload_hash: hash.clone(),
        };
        let [f0, f1, f2] = &checked.files;
        let textures = vec![
            entry((LAT0, PayloadRole::Latent0, "nntc-dds"), f0),
            entry((LAT1, PayloadRole::Latent1, "nntc-dds"), f1),
            entry((DESCRIPTOR, PayloadRole::Params, "nntc-json"), f2),
        ];
        let total = checked.files.iter().fold(0u64, |a, (_, b)| a.saturating_add(*b));
        let mut manifest = template.clone();
        manifest.schema_version = SCHEMA_VERSION;
        manifest.backend_id = BACKEND_ID.to_owned();
        manifest.backend_kind = BackendKind::Neural;
        manifest.backend_version = self.descriptor.version.clone();
        let first = textures.first().ok_or_else(|| internal("no texture was written"))?;
        manifest.payload_uri = first.payload_uri.clone();
        manifest.payload_hash = first.payload_hash.clone();
        manifest.textures = textures;
        manifest.quality_metrics.payload_bytes = Some(total);
        manifest.provenance.tool = format!("cfa4-texture-nntc {}", env!("CARGO_PKG_VERSION"));
        manifest.provenance.donor_commit = Some(DONOR_COMMIT.to_owned());
        manifest.validate().map_err(|e| invalid(format!("the assembled manifest is invalid: {e}")))?;
        Ok(manifest)
    }
}

impl CompressionBackend for NntcBackend {
    fn descriptor(&self) -> &BackendDescriptor {
        &self.descriptor
    }

    /// Encodes the sources into `nntc_lat0.dds`, `nntc_lat1.dds` and `nntc.json` in the staging directory and returns the
    /// validated manifest (the template's fallbacks kept). On any failure the files this call wrote are removed.
    fn encode(&self, request: &EncodeRequest) -> Result<EncodeOutcome, BackendError> {
        let staging = Staging::new(&request.staging_dir).map_err(host_error)?;
        match self.encode_all(request, &staging) {
            Ok(manifest) => {
                let payload = staging.dir().join(LAT0);
                Ok(EncodeOutcome { payload, manifest })
            }
            Err(e) => {
                remove_outputs(staging.dir());
                Err(e)
            }
        }
    }

    /// The CPU reference decoder (P4-3): decodes mip 0 of the payload beside `request.payload` and writes one binary PPM
    /// (`nntc_decoded_t<N>.ppm`, 8-bit RGB) per output texture into the staging directory, never over an existing file.
    fn decode(&self, request: &DecodeRequest) -> Result<(), BackendError> {
        let dir = request.payload.parent().ok_or_else(|| invalid("the payload has no directory"))?;
        let decoded = decode_dir(dir)?;
        let staging = Staging::new(&request.staging_dir).map_err(host_error)?;
        let mut written = Vec::new();
        for (n, rgb) in decoded.textures.iter().enumerate() {
            let path = staging.dir().join(format!("nntc_decoded_t{n}.ppm"));
            let mut body = format!("P6\n{} {}\n255\n", decoded.width, decoded.height).into_bytes();
            body.extend_from_slice(rgb);
            if let Err(e) = File::create_new(&path).and_then(|mut f| f.write_all(&body)) {
                for p in &written {
                    let _ = fs::remove_file(p);
                }
                return Err(internal(format!("{}: {e}", path.display())));
            }
            written.push(path);
        }
        Ok(())
    }

    /// Checks the three payload files beside `payload` against the manifest (hashes) and re-reads the descriptor and both DDS
    /// headers, then decodes mip 0 (`decodes` is true only if the reference decoder accepts it).
    fn validate(&self, manifest: &Manifest, payload: &Path) -> Result<ValidationReport, BackendError> {
        let dir = payload.parent().ok_or_else(|| invalid("the payload has no directory"))?;
        let mut hash_ok = true;
        for t in &manifest.textures {
            let name = t.payload_uri.rsplit('/').next().ok_or_else(|| invalid("empty payload path"))?;
            hash_ok &= is_sha256_hex(&t.payload_hash) && sha256_file(&dir.join(name), 1 << 30)? == t.payload_hash;
        }
        let mut notes = Vec::new();
        let decodes = match check_files(dir) {
            Ok(c) => {
                if (c.layout.width, c.layout.height) != (manifest.dimensions.width, manifest.dimensions.height) {
                    notes.push("the decoded extent differs from the manifest".to_owned());
                    false
                } else {
                    match decode_dir(dir) {
                        Ok(_) => true,
                        Err(e) => {
                            notes.push(e.message);
                            false
                        }
                    }
                }
            }
            Err(e) => {
                notes.push(e.message);
                false
            }
        };
        Ok(ValidationReport { payload_hash_ok: hash_ok, decodes, notes })
    }
}

#[cfg(test)]
mod tests;
