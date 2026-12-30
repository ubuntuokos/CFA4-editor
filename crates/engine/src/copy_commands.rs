//! Stream Copy of a whole source file (CFA4-SCE-001 P7a): the `"scope": "copy"` of
//! `export.analyze`, `export.plan` and `export.start`, and `export.cancel` and `export.validate`.
//!
//! - Strict (`"guarantee": "bit-exact"`): MP4 / QuickTime into MP4 / QuickTime, and a Matroska / WebM
//!   source into Matroska or WebM, payload bytes unchanged.
//! - Compatible (`"guarantee": "compatible"`): MP4 / QuickTime H.264, HEVC and AAC into MPEG-TS or
//!   M2TS through the allowlisted adapters, optionally with an MPEG-TS profile (`"tsProfile"`).
//!
//! A combination that would need a payload change under the Strict guarantee is refused with its
//! `COPY_…` code; nothing silently switches mode. The output is published only after the
//! validator read it back (the copy runs through the shared atomic writer of `cfa4-export`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use cfa4_export::atomic::Overwrite;
use cfa4_export::copy::adapter::Adapter;
use cfa4_export::copy::{
    CopyContainer, CopyError, CopyErrorCode, CopyReport, StrictCopyRequest, is_matroska, matroska_copy_tracks, mp4_matroska_tracks, stream_copy_compatible,
    stream_copy_strict, validate_copy,
};
use cfa4_export::mpegts_profile::MpegTsProfile;
use cfa4_export::{Progress, Report};
use cfa4_isobmff::TrackKind;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// The most tracks one copy request may select.
const MAX_TRACKS: usize = 256;

/// Whether `p` asks for the Stream Copy scope.
pub(crate) fn is_copy(p: &Value) -> bool {
    str_p(p, "scope") == Some("copy")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Guarantee {
    Strict,
    Compatible,
}

impl Guarantee {
    fn id(self) -> &'static str {
        match self {
            Guarantee::Strict => "bit-exact",
            Guarantee::Compatible => "compatible",
        }
    }
}

fn guarantee_p(p: &Value, cmd: &str) -> Result<Guarantee> {
    match str_p(p, "guarantee").unwrap_or("bit-exact") {
        "bit-exact" => Ok(Guarantee::Strict),
        "compatible" => Ok(Guarantee::Compatible),
        g => Err(bad(cmd, format!("unknown `guarantee` {g:?}: bit-exact or compatible"))),
    }
}

fn container_id(c: CopyContainer) -> &'static str {
    match c {
        CopyContainer::Mp4 => "mp4",
        CopyContainer::Mov => "mov",
        CopyContainer::Matroska => "mkv",
        CopyContainer::WebM => "webm",
        CopyContainer::MpegTs => "ts",
        CopyContainer::M2ts => "m2ts",
    }
}

fn container_by_name(name: &str) -> Option<CopyContainer> {
    match name.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => Some(CopyContainer::Mp4),
        "mov" => Some(CopyContainer::Mov),
        "ts" | "mpegts" => Some(CopyContainer::MpegTs),
        "m2ts" => Some(CopyContainer::M2ts),
        "mkv" | "mka" | "matroska" => Some(CopyContainer::Matroska),
        "webm" => Some(CopyContainer::WebM),
        _ => None,
    }
}

/// The output container: `"container"`, else the extension of `output`, else (for a profile) its
/// packet format, else MP4.
fn container_p(p: &Value, cmd: &str, profile: Option<&MpegTsProfile>) -> Result<CopyContainer> {
    let named = str_p(p, "container").filter(|c| !c.is_empty());
    let by_ext = || str_p(p, "output").and_then(|o| std::path::Path::new(o).extension()).and_then(|e| e.to_str()).and_then(container_by_name);
    let c = match named {
        Some(n) => container_by_name(n).ok_or_else(|| bad(cmd, format!("unknown `container` {n:?}: mp4, mov, mkv, webm, ts or m2ts")))?,
        None => by_ext().unwrap_or(match profile.map(|pr| pr.output) {
            Some(cfa4_export::mpegts_profile::TsOutput::M2ts192) => CopyContainer::M2ts,
            Some(cfa4_export::mpegts_profile::TsOutput::Ts188) => CopyContainer::MpegTs,
            None => CopyContainer::Mp4,
        }),
    };
    if let Some(pr) = profile {
        let want = match pr.output {
            cfa4_export::mpegts_profile::TsOutput::Ts188 => CopyContainer::MpegTs,
            cfa4_export::mpegts_profile::TsOutput::M2ts192 => CopyContainer::M2ts,
        };
        if c != want {
            return Err(bad(cmd, format!("the `tsProfile` writes {}, but the container is {}", container_id(want), container_id(c))));
        }
    }
    Ok(c)
}

fn profile_p(p: &Value, cmd: &str) -> Result<Option<MpegTsProfile>> {
    match p.get("tsProfile").filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| bad(cmd, format!("`tsProfile`: {e}"))),
    }
}

fn tracks_p(p: &Value, cmd: &str) -> Result<Option<Vec<usize>>> {
    let Some(v) = p.get("tracks").filter(|v| !v.is_null()) else { return Ok(None) };
    let list = v.as_array().ok_or_else(|| bad(cmd, "`tracks` is a list of source track numbers"))?;
    if list.len() > MAX_TRACKS {
        return Err(bad(cmd, format!("`tracks` lists {} tracks; at most {MAX_TRACKS}", list.len())));
    }
    list.iter()
        .map(|x| x.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad(cmd, "`tracks` holds track numbers")))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

fn kind_id(k: TrackKind) -> &'static str {
    match k {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        _ => "other",
    }
}

fn source_path(s: &Session, p: &Value, cmd: &str) -> Result<PathBuf> {
    if s.services.export_in_memory() {
        return Err(bad(cmd, "Stream Copy needs real files; this host keeps files in memory"));
    }
    let (path, _) = crate::smart_cut::source_p(s, p, cmd)?;
    Ok(PathBuf::from(path))
}

fn copy_error(e: CopyError) -> EngineError {
    EngineError::Other(e.to_string())
}

fn request(s: &Session, p: &Value, cmd: &str, need_output: bool) -> Result<(StrictCopyRequest, Guarantee)> {
    let guarantee = guarantee_p(p, cmd)?;
    let profile = profile_p(p, cmd)?;
    let container = container_p(p, cmd, profile.as_ref())?;
    let source = source_path(s, p, cmd)?;
    let output = match str_p(p, "output").filter(|o| !o.is_empty()) {
        Some(o) => PathBuf::from(o),
        None if need_output => return Err(bad(cmd, "`output` (the file to write) is required")),
        None => PathBuf::new(),
    };
    let mut req = StrictCopyRequest::new(source, output, container);
    req.tracks = tracks_p(p, cmd)?;
    req.faststart = bool_p(p, "faststart").unwrap_or(false);
    req.overwrite = if bool_p(p, "overwrite").unwrap_or(false) { Overwrite::Replace } else { Overwrite::Refuse };
    req.ts_profile = profile;
    Ok((req, guarantee))
}

/// The tracks a copy takes by default: every video and audio track that has samples (as the
/// copy itself selects them).
fn copyable(f: &cfa4_isobmff::Mp4File) -> Vec<usize> {
    (0..f.tracks.len()).filter(|&i| f.tracks.get(i).is_some_and(|t| matches!(t.kind, TrackKind::Video | TrackKind::Audio) && !t.samples.is_empty())).collect()
}

/// An explicit track list, checked the way the copy checks it: it exists, is video or audio, has
/// samples, and is named once.
fn check_tracks(f: &cfa4_isobmff::Mp4File, list: &[usize], cmd: &str) -> Result<()> {
    if list.is_empty() {
        return Err(bad(cmd, "`tracks` names no track; leave it out to copy every video and audio track"));
    }
    for (n, &t) in list.iter().enumerate() {
        let Some(tr) = f.tracks.get(t) else { return Err(bad(cmd, format!("the source has no track {t}"))) };
        if !matches!(tr.kind, TrackKind::Video | TrackKind::Audio) {
            return Err(bad(cmd, format!("track {t} is neither video nor audio")));
        }
        if tr.samples.is_empty() {
            return Err(bad(cmd, format!("track {t} has no samples")));
        }
        if list.get(..n).is_some_and(|before| before.contains(&t)) {
            return Err(bad(cmd, format!("track {t} is listed twice")));
        }
    }
    Ok(())
}

/// What a guarantee does with `container` for the tracks of `f`: `Ok(adapters per track)` or the refusal.
fn gate(
    f: &cfa4_isobmff::Mp4File,
    tracks: &[usize],
    guarantee: Guarantee,
    container: CopyContainer,
) -> std::result::Result<Vec<Option<&'static str>>, (CopyErrorCode, String)> {
    let ts = matches!(container, CopyContainer::MpegTs | CopyContainer::M2ts);
    match (guarantee, container) {
        (Guarantee::Strict, CopyContainer::Matroska | CopyContainer::WebM) => {
            mp4_matroska_tracks(f, container, Some(tracks)).map(|t| vec![None; t.len()]).map_err(|e| (e.code, e.message))
        }
        (Guarantee::Compatible, CopyContainer::Matroska | CopyContainer::WebM) => Err((
            CopyErrorCode::ContainerUnsupported,
            "Compatible Stream Copy writes MP4, QuickTime and transport streams; Matroska / WebM is a Strict (bit-exact) copy".into(),
        )),
        (Guarantee::Strict, CopyContainer::MpegTs | CopyContainer::M2ts) => Err((
            CopyErrorCode::PayloadModificationRequired,
            "a transport stream needs Annex B video and ADTS audio; Strict Stream Copy cannot write it (use the compatible guarantee)".into(),
        )),
        (Guarantee::Strict, _) => Ok(vec![None; tracks.len()]),
        (Guarantee::Compatible, _) if !ts => Ok(vec![None; tracks.len()]),
        (Guarantee::Compatible, _) => {
            let mut out = Vec::with_capacity(tracks.len());
            for &t in tracks {
                let codec = f.tracks.get(t).and_then(|tr| tr.codec()).ok_or((CopyErrorCode::CodecUnsupported, format!("track {t} has no codec")))?;
                let a = Adapter::for_codec(codec).map_err(|e| (e.code, format!("track {t}: {}", e.message)))?;
                out.push(Some(a.allowed().id));
            }
            Ok(out)
        }
    }
}

/// What a guarantee does with `container` for a Matroska / WebM source: only the Strict copy into
/// Matroska or WebM exists, and it is checked the way the copy itself checks.
fn gate_matroska(
    source: &std::path::Path,
    tracks: Option<&[usize]>,
    guarantee: Guarantee,
    container: CopyContainer,
) -> std::result::Result<Vec<usize>, (CopyErrorCode, String)> {
    if guarantee == Guarantee::Compatible {
        return Err((
            CopyErrorCode::ContainerUnsupported,
            "Compatible Stream Copy reads MP4 / QuickTime sources; a Matroska / WebM source is copied bit-exactly".into(),
        ));
    }
    matroska_copy_tracks(source, container, tracks).map_err(|e| (e.code, e.message))
}

fn matroska_kind(k: cfa4_matroska::TrackKind) -> &'static str {
    match k {
        cfa4_matroska::TrackKind::Video => "video",
        cfa4_matroska::TrackKind::Audio => "audio",
        _ => "other",
    }
}

/// `export.analyze` of a Matroska / WebM source.
fn analysis_matroska(source: &std::path::Path, selected: Option<&[usize]>) -> Result<Value> {
    let file = std::fs::File::open(source).map_err(|e| EngineError::Other(format!("{}: {e}", source.display())))?;
    let src = cfa4_matroska::ReadSeekSource::new(&file).map_err(|e| EngineError::Other(format!("{}: {e}", source.display())))?;
    let f = cfa4_matroska::open(src).map_err(|e| EngineError::Other(format!("{}: not a readable Matroska / WebM file ({e})", source.display())))?;
    let tracks: Vec<Value> = f
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"track": i, "kind": matroska_kind(t.kind), "codec": if t.codec_name.is_empty() { t.codec_id.clone() } else { t.codec_name.clone() }, "samples": t.samples.len()}))
        .collect();
    Ok(
        json!({"scope": "copy", "path": source.display().to_string(), "tracks": tracks, "targets": target_matrix(|g, c| gate_matroska(source, selected, g, c).map(|t| vec![None; t.len()]))}),
    )
}

const TARGETS: [CopyContainer; 6] =
    [CopyContainer::Mp4, CopyContainer::Mov, CopyContainer::Matroska, CopyContainer::WebM, CopyContainer::MpegTs, CopyContainer::M2ts];

/// The (guarantee, container) rows of an analysis: `verdict` says what each pair allows.
fn target_matrix(verdict: impl Fn(Guarantee, CopyContainer) -> std::result::Result<Vec<Option<&'static str>>, (CopyErrorCode, String)>) -> Vec<Value> {
    let mut matrix = Vec::new();
    for guarantee in [Guarantee::Strict, Guarantee::Compatible] {
        for container in TARGETS {
            let mut v = json!({"guarantee": guarantee.id(), "container": container_id(container)});
            match verdict(guarantee, container) {
                Ok(a) => {
                    v["allowed"] = json!(true);
                    v["adapters"] = json!(a);
                }
                Err((code, why)) => {
                    v["allowed"] = json!(false);
                    v["code"] = json!(code.code());
                    v["reason"] = json!(why);
                }
            }
            matrix.push(v);
        }
    }
    matrix
}

/// Open the source and describe its tracks and, per target container and guarantee, what is allowed.
fn analysis(s: &Session, p: &Value, cmd: &str) -> Result<Value> {
    let source = source_path(s, p, cmd)?;
    if is_matroska(&source) {
        // with `tracks`, the matrix answers for that selection (the dialog asks again when it changes)
        let selected = tracks_p(p, cmd)?;
        return analysis_matroska(&source, selected.as_deref());
    }
    let file = std::fs::File::open(&source).map_err(|e| EngineError::Other(format!("{}: {e}", source.display())))?;
    let f = cfa4_isobmff::open(&file).map_err(|e| EngineError::Other(format!("{}: not a readable MP4 / QuickTime file ({e})", source.display())))?;
    // with `tracks`, the matrix answers for that selection, as it does for a Matroska source
    let all = match tracks_p(p, cmd)? {
        Some(list) if !list.is_empty() => {
            check_tracks(&f, &list, cmd)?;
            list
        }
        _ => copyable(&f),
    };
    let tracks: Vec<Value> = f
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"track": i, "kind": kind_id(t.kind), "codec": t.codec().map(|c| format!("{c:?}").split(['(', ' ', '{']).next().unwrap_or_default().to_string()), "samples": t.samples.len()}))
        .collect();
    let matrix = target_matrix(|g, c| gate(&f, &all, g, c));
    Ok(json!({"scope": "copy", "path": source.display().to_string(), "tracks": tracks, "targets": matrix}))
}

pub(crate) fn analyze(s: &mut Session, p: &Value) -> Result<Value> {
    analysis(s, p, "export.analyze")
}

/// `export.plan` of a Matroska / WebM source.
fn plan_matroska(req: &StrictCopyRequest, guarantee: Guarantee) -> Result<Value> {
    let mut out = json!({"scope": "copy", "guarantee": guarantee.id(), "container": container_id(req.container)});
    match gate_matroska(&req.source, req.tracks.as_deref(), guarantee, req.container) {
        Ok(chosen) => {
            out["tracks"] = json!(chosen);
            out["executable"] = json!(true);
            out["transformations"] = json!([]);
        }
        Err((code, why)) => {
            out["tracks"] = json!(req.tracks.clone().unwrap_or_default());
            out["executable"] = json!(false);
            out["blockers"] = json!([{"code": code.code(), "reason": why}]);
        }
    }
    Ok(out)
}

pub(crate) fn plan(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.plan";
    let (req, guarantee) = request(s, p, cmd, false)?;
    if is_matroska(&req.source) {
        return plan_matroska(&req, guarantee);
    }
    let file = std::fs::File::open(&req.source).map_err(|e| EngineError::Other(format!("{}: {e}", req.source.display())))?;
    let f = cfa4_isobmff::open(&file).map_err(|e| EngineError::Other(format!("{}: not a readable MP4 / QuickTime file ({e})", req.source.display())))?;
    let chosen: Vec<usize> = match &req.tracks {
        Some(list) => {
            check_tracks(&f, list, cmd)?;
            list.clone()
        }
        None => copyable(&f),
    };
    let mut out = json!({"scope": "copy", "guarantee": guarantee.id(), "container": container_id(req.container), "tracks": chosen});
    match gate(&f, &chosen, guarantee, req.container) {
        Ok(adapters) => {
            out["executable"] = json!(true);
            out["transformations"] = json!(chosen.iter().zip(adapters).filter_map(|(t, a)| a.map(|a| json!({"track": t, "adapter": a}))).collect::<Vec<_>>());
        }
        Err((code, why)) => {
            out["executable"] = json!(false);
            out["blockers"] = json!([{"code": code.code(), "reason": why}]);
        }
    }
    if let Some(profile) = &req.ts_profile {
        let has_video = chosen.iter().any(|&t| f.tracks.get(t).is_some_and(|tr| tr.kind == TrackKind::Video));
        match profile.to_params(chosen.len(), has_video) {
            Ok(_) => out["tsProfile"] = json!({"valid": true}),
            Err(e) => {
                out["executable"] = json!(false);
                out["tsProfile"] = json!({"valid": false, "problem": e.to_string()});
            }
        }
    }
    Ok(out)
}

fn report_json(r: &CopyReport) -> Value {
    serde_json::to_value(r).unwrap_or(Value::Null)
}

fn job_report(r: &CopyReport) -> Report {
    let frames = r.validation.packets;
    Report { path: r.output.display().to_string(), frames, seconds: 0.0, bytes: r.bytes, render_fps: 0.0, extra_files: Vec::new() }
}

fn run_copy(req: &StrictCopyRequest, guarantee: Guarantee, progress: &Progress) -> std::result::Result<CopyReport, CopyError> {
    match guarantee {
        Guarantee::Strict => stream_copy_strict(req, progress),
        Guarantee::Compatible => stream_copy_compatible(req, progress),
    }
}

pub(crate) fn start(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.start";
    let (req, guarantee) = request(s, p, cmd, true)?;
    let progress: Arc<Progress> = Arc::default();
    if bool_p(p, "wait").unwrap_or(false) || cfg!(target_arch = "wasm32") {
        let report = run_copy(&req, guarantee, &progress).map_err(copy_error)?;
        return Ok(json!({"scope": "copy", "report": report_json(&report), "verified": true}));
    }
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let label = format!("Stream Copy → {}", req.output.display());
    let job = crate::Job { id, label, progress: progress.clone(), result: Default::default() };
    let result = job.result.clone();
    let run = move || {
        let r = run_copy(&req, guarantee, &progress);
        match r {
            Ok(report) => {
                *progress.status.lock().unwrap_or_else(|x| x.into_inner()) = report.validation.result.clone();
                progress.finished.store(true, Ordering::Relaxed);
                *result.lock().unwrap_or_else(|x| x.into_inner()) = Some(Ok(job_report(&report)));
            }
            Err(e) => {
                let msg = e.to_string();
                *progress.error.lock().unwrap_or_else(|x| x.into_inner()) = Some(msg.clone());
                progress.finished.store(true, Ordering::Relaxed);
                *result.lock().unwrap_or_else(|x| x.into_inner()) = Some(Err(msg));
            }
        }
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    s.jobs.push(job);
    std::thread::Builder::new().name("cfa4-stream-copy".into()).spawn(run).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({"scope": "copy", "job": id, "poll": "jobs.list", "cancel": "export.cancel"}))
}

/// `export.cancel`: stop a running export job (a Stream Copy now); the target file is left untouched.
fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u64_p(p, "job").ok_or_else(|| bad("export.cancel", "need `job`"))?;
    let j = s.jobs.iter().find(|j| j.id == id).ok_or_else(|| bad("export.cancel", "no such job"))?;
    j.progress.cancel.store(true, Ordering::Relaxed);
    Ok(json!({"job": id, "cancelling": !j.progress.finished.load(Ordering::Relaxed)}))
}

/// `export.validate`: check a finished copy against its source again.
fn validate(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.validate";
    let (req, guarantee) = request(s, p, cmd, true)?;
    if !req.output.is_file() {
        return Err(bad(cmd, format!("{}: no such file", req.output.display())));
    }
    if is_matroska(&req.source) {
        if let Err((code, why)) = gate_matroska(&req.source, req.tracks.as_deref(), guarantee, req.container) {
            return Err(EngineError::Other(CopyError { code, message: why }.to_string()));
        }
    } else {
        // the guarantee and the container must go together, as for a copy
        let file = std::fs::File::open(&req.source).map_err(|e| EngineError::Other(format!("{}: {e}", req.source.display())))?;
        let f = cfa4_isobmff::open(&file).map_err(|e| EngineError::Other(format!("{}: not a readable MP4 / QuickTime file ({e})", req.source.display())))?;
        // the gate answers for the selection, as the plan and the start do
        let gated = match &req.tracks {
            Some(list) => {
                check_tracks(&f, list, cmd)?;
                list.clone()
            }
            None => copyable(&f),
        };
        if let Err((code, why)) = gate(&f, &gated, guarantee, req.container) {
            return Err(EngineError::Other(CopyError { code, message: why }.to_string()));
        }
    }
    let progress = Progress::default();
    match validate_copy(&req, &progress) {
        Ok(v) => Ok(json!({"passed": true, "guarantee": guarantee.id(), "validation": v})),
        Err(e) if matches!(e.code, CopyErrorCode::StrictValidationFailed | CopyErrorCode::CompatibleValidationFailed) => {
            Ok(json!({"passed": false, "guarantee": guarantee.id(), "code": e.code.code(), "reason": e.message}))
        }
        Err(e) => Err(copy_error(e)),
    }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec {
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
        spec("export.cancel", "Cancel Export Job", r#"{"job":id} → {job, cancelling}"#, cancel as fn(&mut Session, &Value) -> Result<Value>),
        spec(
            "export.validate",
            "Validate a Stream Copy",
            r#"{"path"|"item" (the source),"output":str (the copy),"guarantee":"bit-exact"|"compatible","container":"mp4"|"mov"|"ts"|"m2ts"?,"tracks":[n]?} → {passed, guarantee, validation?:{result,packets,payloadBytes,notRun}, code?, reason?}"#,
            validate,
        ),
    ]
}
