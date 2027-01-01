//! Texture Compression Fabric commands (`texture.*`; plan CFA4-TECH-INTEL-TSNC-001, phase P9a, step R12).
//!
//! Every operation of the Qt6 views is a command, so the control channel, the CLI and the MCP drive the same code:
//!
//! * `texture.backends`: the known backends with their status (`evaluate`, no GPU asked for);
//! * `texture.capabilities`: the same for a described device (`vendor`, `features`), with the missing required features;
//! * `texture.encode`: one job of the orchestrator (`cfa4-texture-orch`) in a background job; the neural path when the
//!   template says `neural`; returns the job id (`wait`: the outcome too);
//! * `texture.validate`: re-checks a published manifest and every payload file against its hash (read only);
//! * `texture.cancel`: cancels a running texture job (the orchestrator polls the flag between its stages).
//!
//! None of them is `human_only` (no approval or authorization is involved). The encoders run as confined worker
//! processes through the orchestrator; a missing worker is a status (`blocked_runtime`), not an error.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use cfa4_texture_backend::{BackendDescriptor, CompressionBackend, DeviceCaps, Distribution, GpuVendor, LicenceInfo, Maturity, Status, evaluate};
use cfa4_texture_host::Worker;
use cfa4_texture_ktx::KtxBackend;
use cfa4_texture_model::{BackendKind, Manifest};
use cfa4_texture_nntc::NntcBackend;
use cfa4_texture_orch::{CacheIndex, CachedEntry, OrchError, Orchestrator};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Most source files of one encode job (the NNTC limit is the smaller one).
const MAX_SOURCES: usize = 16;
/// Largest manifest file read by `texture.validate` and `texture.encode`'s `template_path`.
const MAX_MANIFEST_BYTES: u64 = 16 << 20;
/// Largest payload file hashed by `texture.validate`.
const MAX_PAYLOAD_BYTES: u64 = 4 << 30;

type Outcome = Arc<Mutex<Option<std::result::Result<Value, String>>>>;

/// A texture job whose result is still to be filed.
pub struct PendingTexture {
    pub job: u64,
    outcome: Outcome,
}

/// Session state of the texture commands.
#[derive(Default)]
pub struct TextureSession {
    pub pending: Vec<PendingTexture>,
    /// Outcomes of finished jobs, newest last (bounded).
    results: Vec<(u64, Value)>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Supported => "SUPPORTED",
        Status::SupportedWithLimitations => "SUPPORTED_WITH_LIMITATIONS",
        Status::Unsupported => "UNSUPPORTED",
        Status::Experimental => "EXPERIMENTAL",
        Status::BlockedLicense => "BLOCKED_LICENSE",
        Status::BlockedRuntime => "BLOCKED_RUNTIME",
    }
}

/// The descriptors of the backends this build knows. A worker that cannot be found is `runtime_available = false`
/// (the engine works as before), never an error.
fn descriptors() -> Vec<BackendDescriptor> {
    let ktx = match Worker::discover() {
        Ok(w) => KtxBackend::new(w, "").descriptor().clone(),
        Err(_) => {
            let mut d = KtxBackend::new(Worker::at("/nonexistent/ktx"), "").descriptor().clone();
            d.runtime_available = false;
            d
        }
    };
    let nntc = match NntcBackend::discover() {
        Ok(b) => b.descriptor().clone(),
        Err(_) => {
            let mut d = NntcBackend::new(Worker::at("/nonexistent/nntc_encode")).descriptor().clone();
            d.runtime_available = false;
            d
        }
    };
    // the TSNC reader and CPU/WGSL decoders exist (P5, P6); its encoder is Windows-only, so no encode path runs on Linux
    let tsnc = BackendDescriptor {
        id: "tsnc".into(),
        version: String::new(),
        kind: BackendKind::Neural,
        maturity: Maturity::Experimental,
        licence: LicenceInfo { spdx: "MIT".into(), distribution: Distribution::SeparateDownload },
        channels: Vec::new(),
        max_dimension: 16_384,
        required_gpu_features: Vec::new(),
        optional_gpu_features: Vec::new(),
        verified_on: Vec::new(),
        runtime_available: false,
    };
    // RTXNTC: the licence forbids the adapter (plan chapter 17)
    let rtxntc = BackendDescriptor {
        id: "rtxntc".into(),
        version: String::new(),
        kind: BackendKind::Neural,
        maturity: Maturity::Experimental,
        licence: LicenceInfo { spdx: "LicenseRef-NVIDIA-RTXNTC".into(), distribution: Distribution::Prohibited },
        channels: Vec::new(),
        max_dimension: 0,
        required_gpu_features: Vec::new(),
        optional_gpu_features: Vec::new(),
        verified_on: Vec::new(),
        runtime_available: false,
    };
    vec![ktx, nntc, tsnc, rtxntc]
}

fn backend_json(d: &BackendDescriptor, device: Option<&DeviceCaps>) -> Value {
    let status = evaluate(d, device);
    let missing: Vec<&String> = device.map_or_else(Vec::new, |c| d.required_gpu_features.iter().filter(|f| !c.features.contains(*f)).collect());
    json!({
        "id": d.id,
        "version": d.version,
        "kind": d.kind,
        "status": status_word(status),
        "maturity": d.maturity,
        "licence": {"spdx": d.licence.spdx, "distribution": d.licence.distribution},
        "runtimeAvailable": d.runtime_available,
        "maxDimension": d.max_dimension,
        "requiredGpuFeatures": d.required_gpu_features,
        "optionalGpuFeatures": d.optional_gpu_features,
        "missingRequiredFeatures": missing,
        "verifiedOn": d.verified_on,
    })
}

fn backends(_: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({"backends": descriptors().iter().map(|d| backend_json(d, None)).collect::<Vec<_>>()}))
}

fn vendor(cmd: &str, name: &str) -> Result<GpuVendor> {
    match name {
        "intel" => Ok(GpuVendor::Intel),
        "nvidia" => Ok(GpuVendor::Nvidia),
        "amd" => Ok(GpuVendor::Amd),
        "other" => Ok(GpuVendor::Other),
        _ => Err(bad(cmd, format!("`vendor` is intel, nvidia, amd or other, not `{name}`"))),
    }
}

fn capabilities(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "texture.capabilities";
    let vendor = vendor(cmd, str_p(p, "vendor").ok_or_else(|| bad(cmd, "need `vendor`"))?)?;
    let mut features = BTreeSet::new();
    if let Some(list) = p.get("features") {
        let list = list.as_array().ok_or_else(|| bad(cmd, "`features` is a list of strings"))?;
        if list.len() > 256 {
            return Err(bad(cmd, "at most 256 features"));
        }
        for f in list {
            features.insert(f.as_str().ok_or_else(|| bad(cmd, "`features` is a list of strings"))?.chars().take(128).collect::<String>());
        }
    }
    let device = DeviceCaps { vendor, features };
    Ok(json!({"vendor": str_p(p, "vendor"), "backends": descriptors().iter().map(|d| backend_json(d, Some(&device))).collect::<Vec<_>>()}))
}

/// A cache index that is the store directory itself: an entry exists when `<store>/<hex>/manifest.json` does; the
/// orchestrator re-checks every payload hash before it reuses one, and publishes the manifest last.
struct DirCache {
    store: PathBuf,
}

fn key_dir(store: &Path, key: &str) -> std::result::Result<PathBuf, OrchError> {
    let hex = key.strip_prefix("tex:").filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    hex.map(|h| store.join(h)).ok_or_else(|| OrchError::Cache("not a texture cache key".into()))
}

impl CacheIndex for DirCache {
    fn lookup(&self, key: &str) -> std::result::Result<Option<CachedEntry>, OrchError> {
        let manifest_path = key_dir(&self.store, key)?.join(cfa4_texture_ktx::MANIFEST_FILE);
        Ok(std::fs::symlink_metadata(&manifest_path).is_ok_and(|m| m.is_file()).then_some(CachedEntry { manifest_path }))
    }
    fn record(&self, _key: &str, _manifest_path: &Path, _size_bytes: u64) -> std::result::Result<(), OrchError> {
        Ok(())
    }
    fn forget(&self, _key: &str) -> std::result::Result<(), OrchError> {
        Ok(())
    }
}

fn read_manifest(cmd: &str, path: &Path) -> Result<Manifest> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| bad(cmd, format!("{}: {e}", path.display())))?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
        return Err(bad(cmd, format!("{}: not a regular file of at most {MAX_MANIFEST_BYTES} bytes", path.display())));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_MANIFEST_BYTES).read_to_end(&mut bytes)).map_err(|e| bad(cmd, format!("{}: {e}", path.display())))?;
    Manifest::from_json(&bytes).map_err(|e| bad(cmd, format!("{}: {e}", path.display())))
}

fn path_list(cmd: &str, p: &Value, key: &str) -> Result<Vec<PathBuf>> {
    let list = p.get(key).and_then(Value::as_array).ok_or_else(|| bad(cmd, format!("need `{key}` (a list of paths)")))?;
    if list.is_empty() || list.len() > MAX_SOURCES {
        return Err(bad(cmd, format!("`{key}` has 1 to {MAX_SOURCES} entries")));
    }
    list.iter().map(|v| v.as_str().map(PathBuf::from).ok_or_else(|| bad(cmd, format!("`{key}` is a list of strings")))).collect()
}

fn encode(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "texture.encode";
    let template = match (p.get("template"), str_p(p, "templatePath")) {
        (Some(v), None) => Manifest::from_json(&serde_json::to_vec(v).map_err(|e| bad(cmd, e.to_string()))?).map_err(|e| bad(cmd, format!("template: {e}")))?,
        (None, Some(path)) => read_manifest(cmd, Path::new(path))?,
        _ => return Err(bad(cmd, "need exactly one of `template` (a manifest) or `templatePath`")),
    };
    let sources = path_list(cmd, p, "sources")?;
    let store = PathBuf::from(str_p(p, "store").ok_or_else(|| bad(cmd, "need `store` (the result directory)"))?);
    let staging = PathBuf::from(str_p(p, "staging").ok_or_else(|| bad(cmd, "need `staging` (a scratch directory)"))?);
    let wait = bool_p(p, "wait").unwrap_or(false);
    let neural = template.backend_kind == BackendKind::Neural;
    // the workers are looked up before the job exists: a missing one is a clear refusal, not a failed job
    let ktx_worker = Worker::discover().map_err(|_| bad(cmd, "the ktx worker is not installed (texture.backends shows blocked_runtime)"))?;
    let nntc = if neural {
        Some(NntcBackend::discover().map_err(|_| bad(cmd, "the nntc worker is not installed (texture.backends shows blocked_runtime)"))?)
    } else {
        None
    };

    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let job = crate::Job { id, label: format!("Texture {}", template.texture_set_id), progress: Default::default(), result: Default::default() };
    job.progress.total.store(1, Ordering::Relaxed);
    *lock(&job.progress.status) = format!("Encoding {} ({})", template.texture_set_id, template.backend_id);
    let outcome: Outcome = Arc::default();
    let (prog, res, out) = (job.progress.clone(), job.result.clone(), outcome.clone());
    let run = move || {
        let t0 = web_time::Instant::now();
        let cancelled = || prog.cancel.load(Ordering::Relaxed);
        let r = (|| -> std::result::Result<Value, String> {
            std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
            let ktx = KtxBackend::probe(ktx_worker, &staging).map_err(|e| e.to_string())?;
            let cache = DirCache { store: store.clone() };
            let orch = Orchestrator::new(&ktx, &cache, &staging, &store);
            let done = match &nntc {
                Some(n) => orch.with_neural(n).run_neural(&template, &sources, &cancelled),
                None => orch.run(&template, &sources, &cancelled),
            }
            .map_err(|e| e.to_string())?;
            Ok(
                json!({"key": done.key, "manifest": done.manifest_path.display().to_string(), "cached": done.cached, "textures": done.manifest.textures.len(), "fallbacks": done.manifest.fallback_variants.len()}),
            )
        })();
        *lock(&prog.status) = match &r {
            Ok(v) => format!("Texture job finished{}", if v["cached"] == true { " (cached)" } else { "" }),
            Err(e) => e.clone(),
        };
        if let Err(e) = &r {
            *lock(&prog.error) = Some(e.clone());
        }
        prog.done.store(1, Ordering::Relaxed);
        let report = |v: &Value| cfa4_export::Report {
            path: v["manifest"].as_str().unwrap_or_default().to_string(),
            frames: 0,
            seconds: t0.elapsed().as_secs_f64(),
            bytes: 0,
            render_fps: 0.0,
            extra_files: Vec::new(),
            encoder: None,
            warnings: Vec::new(),
        };
        *lock(&res) = Some(r.as_ref().map(report).map_err(|e| e.clone()));
        *lock(&out) = Some(r);
        prog.finished.store(true, Ordering::Relaxed);
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    s.jobs.push(job);
    s.texture.pending.push(PendingTexture { job: id, outcome });
    if wait || cfg!(target_arch = "wasm32") {
        run();
        poll(s);
    } else {
        std::thread::Builder::new().name("cfa4-texture".into()).spawn(run).map_err(|e| EngineError::Other(e.to_string()))?;
    }
    let mut out = json!({"job": id});
    if wait && let Some((_, v)) = s.texture.results.iter().find(|(j, _)| *j == id) {
        out["outcome"] = v.clone();
    }
    Ok(out)
}

/// File the results of finished texture jobs.
pub fn poll(s: &mut Session) {
    let mut i = 0;
    while i < s.texture.pending.len() {
        let finished = s.jobs.iter().find(|j| j.id == s.texture.pending[i].job).is_none_or(|j| j.progress.finished.load(Ordering::Relaxed));
        if !finished {
            i += 1;
            continue;
        }
        let pt = s.texture.pending.remove(i);
        let cancelled = s.jobs.iter().find(|j| j.id == pt.job).is_some_and(|j| j.progress.cancel.load(Ordering::Relaxed));
        match lock(&pt.outcome).take() {
            Some(Ok(v)) => {
                s.texture.results.push((pt.job, v));
                let drop = s.texture.results.len().saturating_sub(16);
                s.texture.results.drain(..drop);
            }
            Some(Err(e)) if !cancelled => s.error_toast("texture.encode", format!("Texture job: {e}")),
            _ => {}
        }
    }
}

fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "texture.cancel";
    let id = u64_p(p, "job").ok_or_else(|| bad(cmd, "need `job`"))?;
    if !s.texture.pending.iter().any(|t| t.job == id) {
        return Err(bad(cmd, format!("{id} is not a running texture job")));
    }
    let job = s.jobs.iter().find(|j| j.id == id).ok_or_else(|| bad(cmd, format!("no job {id}")))?;
    job.progress.cancel.store(true, Ordering::Relaxed);
    Ok(json!({"job": id, "cancelling": true}))
}

/// A managed relative payload path: relative, no `..`, no root.
fn managed(uri: &str) -> bool {
    !uri.is_empty() && Path::new(uri).components().all(|c| matches!(c, Component::Normal(_)))
}

fn sha256_of(path: &Path) -> std::result::Result<String, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    if meta.len() > MAX_PAYLOAD_BYTES {
        return Err(format!("{} is larger than {MAX_PAYLOAD_BYTES} bytes", path.display()));
    }
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn validate(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "texture.validate";
    let path = PathBuf::from(str_p(p, "manifest").ok_or_else(|| bad(cmd, "need `manifest` (the manifest.json path)"))?);
    let manifest = read_manifest(cmd, &path)?;
    manifest.validate().map_err(|e| bad(cmd, format!("manifest: {e}")))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let files: Vec<(&str, &str)> = manifest
        .textures
        .iter()
        .map(|t| (t.payload_uri.as_str(), t.payload_hash.as_str()))
        .chain(manifest.fallback_variants.iter().map(|f| (f.payload_uri.as_str(), f.payload_hash.as_str())))
        .collect();
    let mut problems = Vec::new();
    for (uri, hash) in &files {
        if !managed(uri) {
            problems.push(json!({"file": uri, "problem": "the payload path is not a managed relative path"}));
            continue;
        }
        match sha256_of(&dir.join(uri)) {
            Ok(actual) if actual == *hash => {}
            Ok(actual) => problems.push(json!({"file": uri, "problem": format!("hash mismatch: {actual}")})),
            Err(e) => problems.push(json!({"file": uri, "problem": e})),
        }
    }
    Ok(json!({"valid": problems.is_empty(), "files": files.len(), "backend": manifest.backend_id, "problems": problems}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let q = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        q("texture.backends", "Texture Backends", "{}", backends),
        q("texture.capabilities", "Texture GPU Capabilities", r#"{"vendor":"intel|nvidia|amd|other","features":[str]?}"#, capabilities),
        q(
            "texture.encode",
            "Compress Textures",
            r#"{"template":manifest?,"templatePath":str?,"sources":[str],"store":str,"staging":str,"wait":bool?}"#,
            encode,
        ),
        q("texture.validate", "Validate Texture Asset", r#"{"manifest":str}"#, validate),
        q("texture.cancel", "Cancel Texture Job", r#"{"job":id}"#, cancel),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, p: &Value) -> Result<Value> {
        let mut s = Session::default();
        let spec = commands().into_iter().find(|c| c.id == id).expect("command");
        (spec.run)(&mut s, p)
    }

    #[test]
    fn backends_lists_the_four_and_blocks_the_licence() {
        let v = run("texture.backends", &json!({})).unwrap();
        let list = v["backends"].as_array().unwrap();
        let status = |id: &str| list.iter().find(|b| b["id"] == id).map(|b| b["status"].as_str().unwrap().to_string());
        assert_eq!(status("rtxntc").as_deref(), Some("BLOCKED_LICENSE"));
        assert_eq!(status("tsnc").as_deref(), Some("BLOCKED_RUNTIME"));
        assert!(status("ktx2").is_some() && status("nntc").is_some());
    }

    #[test]
    fn capabilities_refuses_hostile_input_and_never_panics() {
        for p in [
            json!({}),
            json!({"vendor": 3}),
            json!({"vendor": "matrox"}),
            json!({"vendor": "intel", "features": 7}),
            json!({"vendor": "intel", "features": [1]}),
            json!({"vendor": "intel", "features": vec!["x"; 300]}),
        ] {
            assert!(run("texture.capabilities", &p).is_err(), "{p}");
        }
        let ok = run("texture.capabilities", &json!({"vendor": "nvidia", "features": ["a"]})).unwrap();
        assert_eq!(ok["backends"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn encode_refuses_bad_parameters_without_a_worker() {
        for p in [
            json!({}),
            json!({"sources": ["a"], "store": "s", "staging": "t"}),
            json!({"templatePath": "/nonexistent", "sources": ["a"], "store": "s", "staging": "t"}),
            json!({"template": 5, "sources": [], "store": "s", "staging": "t"}),
        ] {
            assert!(run("texture.encode", &p).is_err(), "{p}");
        }
    }

    #[test]
    fn cancel_and_validate_refuse_unknown_targets() {
        assert!(run("texture.cancel", &json!({})).is_err());
        assert!(run("texture.cancel", &json!({"job": 99})).is_err());
        assert!(run("texture.validate", &json!({})).is_err());
        assert!(run("texture.validate", &json!({"manifest": "/nonexistent/manifest.json"})).is_err());
    }

    #[test]
    fn managed_paths_and_cache_keys_are_strict() {
        assert!(managed("a/b.ktx2") && !managed("../x") && !managed("/x") && !managed(""));
        let store = Path::new("/tmp/s");
        assert!(key_dir(store, "tex:../../etc").is_err());
        assert!(key_dir(store, &format!("tex:{}", "a".repeat(64))).is_ok());
        assert!(key_dir(store, &format!("tex:{}", "A".repeat(64))).is_err());
    }
}
