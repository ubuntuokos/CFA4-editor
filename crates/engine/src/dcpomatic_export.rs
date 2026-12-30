//! The Export window's DCP-o-matic engine (plan CFA4-DCPOMATIC-001 phase 4, D3 b and D6).
//!
//! `export.resolve` and `export.queue.add` take `dcpEngine: "cfa4" | "dcpomatic"` (default `cfa4`)
//! for the DCP format, and with `dcpomatic` a `dcpomatic` object: `standard` (`smpte` | `interop`),
//! `encrypt`, `audioChannels` and `videoBitRateMbps`. The DCP rows the Export window already has
//! (resolution, container, content kind, subtitles from the first caption track, the package and
//! subtitle languages) are used as they are. The package language is required with DCP-o-matic
//! (plan CFA4-DCPOMATIC-002 K3, D5): without it DCP-o-matic would mark the sound `en-US`.
//!
//! A queued DCP-o-matic export runs as one job of the export queue, with the queue's progress and
//! cancel: CFA4 renders the sequence into an intermediate ProRes 4444 master (with its sound) in a
//! hidden working folder beside the output, DCP-o-matic makes the DCP from it into the chosen
//! folder (the DCP-o-matic film folder, which holds the DCP), and the working folder is removed,
//! however the job ends. The disk space for the master and the DCP is checked before the job is
//! queued and again before it starts.
//!
//! Not on this path (owner decision 2026-12-07 pending, plan D6): 3D from the timeline. CFA4 keeps
//! both eyes in one frame; DCP-o-matic takes them as two files, so a stereoscopic sequence stays
//! with CFA4's own DCP export, and 3D DCP-o-matic DCPs are made from two eye files under
//! Tools ▸ Video Tools ▸ Publish. CFA4's immersive audio (IAB) is CFA4's own export too.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use cfa4_dcpomatic::{Container, Content, ContentKind, DcpRequest, Dcpomatic, DcpomaticError, Phase, Resolution, Standard};
use cfa4_export::{ExportSettings, Format};
use cfa4_project::{ItemId, Project};
use serde::Serialize;
use serde_json::{Value, json};

use crate::commands::bad;
use crate::dcpomatic::{FilmDirClaim, dir_bytes, enum_p, flag_p, text_p, u32_p};
use crate::{EngineError, Result, Session};

/// The job's progress scale: the master is the first half, DCP-o-matic the second.
const STEPS: u64 = 1000;
const MASTER_SHARE: f32 = 0.5;
/// The master's file name inside the working folder.
const MASTER: &str = "master.mov";

/// What a DCP-o-matic export of the queue adds to the CFA4 export settings.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueDcpomatic {
    pub standard: Standard,
    pub encrypt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_channels: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_bit_rate_mbps: Option<u32>,
}

/// `dcpEngine` and `dcpomatic` of `export.resolve` / `export.queue.add`: `None` for CFA4's own
/// export. Refused: DCP-o-matic for another format, for a stereoscopic sequence frame, with
/// immersive audio or the 1.90 container (DCP-o-matic 2.18.51 has none), and a malformed object.
pub(crate) fn param(cmd: &str, p: &Value, settings: &ExportSettings) -> Result<Option<QueueDcpomatic>> {
    match text_p(cmd, p, "dcpEngine")? {
        None | Some("cfa4") => return Ok(None),
        Some("dcpomatic") => {}
        Some(other) => return Err(bad(cmd, format!("dcpEngine: `{other}` is not cfa4 or dcpomatic"))),
    }
    if settings.format != Format::Dcp {
        return Err(bad(cmd, "dcpEngine: DCP-o-matic makes DCPs only (format `dcp`)"));
    }
    if cfa4_export::DcpStereo::of(settings) != cfa4_export::DcpStereo::Off {
        return Err(bad(
            cmd,
            "dcpEngine: DCP-o-matic takes 3D as two eye files; make a 3D DCP from the timeline with CFA4's own DCP export, or from two eye files with Tools ▸ Video Tools ▸ Publish",
        ));
    }
    if cfa4_export::DcpImmersive::from_name(&settings.dcp_immersive).is_some_and(|m| m != cfa4_export::DcpImmersive::Off) {
        return Err(bad(cmd, "dcpEngine: immersive audio (IAB) is made by CFA4's own DCP export"));
    }
    container(settings).ok_or_else(|| bad(cmd, "dcpEngine: DCP-o-matic has no 1.90 (full) container; choose Flat or Scope"))?;
    let o = match p.get("dcpomatic") {
        None | Some(Value::Null) => &Value::Null,
        Some(v @ Value::Object(_)) => v,
        Some(_) => return Err(bad(cmd, "dcpomatic: an object {standard, encrypt, audioChannels, videoBitRateMbps}")),
    };
    let audio_channels = u32_p(cmd, o, "audioChannels")?;
    if let Some(a) = audio_channels
        && (!(2..=16).contains(&a) || a % 2 != 0)
    {
        return Err(bad(cmd, format!("dcpomatic.audioChannels: even, 2 to 16, not {a}")));
    }
    let video_bit_rate_mbps = u32_p(cmd, o, "videoBitRateMbps")?;
    if let Some(b) = video_bit_rate_mbps
        && !(10..=250).contains(&b)
    {
        return Err(bad(cmd, format!("dcpomatic.videoBitRateMbps: 10 to 250 Mbit/s (the DCI maximum), not {b}")));
    }
    Ok(Some(QueueDcpomatic {
        standard: enum_p::<Standard>(cmd, o, "standard")?.unwrap_or_default(),
        encrypt: flag_p(cmd, o, "encrypt", false)?,
        audio_channels,
        video_bit_rate_mbps,
    }))
}

fn container(settings: &ExportSettings) -> Option<Container> {
    match cfa4_export::DcpAspect::from_name(&settings.dcp_aspect)? {
        cfa4_export::DcpAspect::Flat => Some(Container::Flat),
        cfa4_export::DcpAspect::Scope => Some(Container::Scope),
        cfa4_export::DcpAspect::Full => None,
    }
}

/// The intermediate master: the same export as ProRes 4444 in QuickTime, with its sound, at the
/// sequence's (or the chosen) frame size, written to `path`. DCP-o-matic scales it into the DCP
/// container itself.
pub(crate) fn master_settings(settings: &ExportSettings, path: &Path) -> ExportSettings {
    let mut m = settings.clone();
    m.format = Format::ProRes;
    m.prores_profile = "4444".into();
    m.path = path.display().to_string();
    m.include_audio = true;
    // a cinema plays speakers: the master is the sequence's speaker mix, never the headphone
    // (binaural) rendering of an export (plan CFA4-DCPOMATIC-002 K1)
    m.audio.binaural = None;
    m.caption_sidecar = None;
    m.sink = None;
    m
}

/// The hidden working folder of a DCP-o-matic export, beside the film folder `film` (so on the
/// same disk, which the space check counts once).
pub(crate) fn work_dir(film: &Path, job: u64) -> PathBuf {
    let name = film.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "DCP".into());
    film.with_file_name(format!(".{name}.cfa4-dcpomatic-{}-{job}", std::process::id()))
}

/// The disk space a DCP-o-matic export needs, and what is free where it writes.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Space {
    pub master_bytes: u64,
    pub dcp_bytes: u64,
    pub needed_bytes: u64,
    pub free_bytes: Option<u64>,
    /// `false` only when the free space is known and smaller than what is needed.
    pub enough: bool,
}

pub(crate) fn space(s: &Session, project: &Project, seq: ItemId, settings: &ExportSettings, o: &QueueDcpomatic) -> Result<Space> {
    let q = project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let range = cfa4_export::export_range(project, seq, settings).map_err(|e| EngineError::Other(e.to_string()))?;
    let (w, h, rate, sr) = (q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
    let master = master_settings(settings, Path::new(MASTER));
    let master_bytes = master.estimate_bytes(w, h, rate, sr, range.duration);
    let dcp_bytes = cfa4_dcpomatic::estimate_dcp_bytes(range.duration.seconds(), o.video_bit_rate_mbps, o.audio_channels, false);
    let needed_bytes = master_bytes.saturating_add(dcp_bytes);
    let free_bytes = if s.services.export_in_memory() { None } else { cfa4_dcpomatic::free_bytes(Path::new(&settings.path)) };
    Ok(Space { master_bytes, dcp_bytes, needed_bytes, free_bytes, enough: free_bytes.is_none_or(|f| f >= needed_bytes) })
}

/// What `export.resolve` adds for a DCP-o-matic export: whether the DCP-o-matic CFA4 ships is
/// there, and the disk space.
pub(crate) fn resolve_json(s: &Session, project: &Project, seq: ItemId, settings: &ExportSettings, o: &QueueDcpomatic) -> Result<Value> {
    let (available, error) = match Dcpomatic::locate().and_then(|d| d.version()) {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.to_string())),
    };
    let mut v = serde_json::to_value(o).map_err(|e| EngineError::Other(e.to_string()))?;
    if let Value::Object(m) = &mut v {
        m.insert("available".into(), json!(available));
        m.insert("error".into(), json!(error));
        m.insert("space".into(), serde_json::to_value(space(s, project, seq, settings, o)?).map_err(|e| EngineError::Other(e.to_string()))?);
        m.insert("frameRate".into(), frame_rate_json(project, seq, settings)?);
        m.insert("languageMissing".into(), json!(language_missing(settings)));
    }
    Ok(v)
}

/// Why a DCP-o-matic export without a package language is refused (K3, D5).
const LANGUAGE_MISSING: &str =
    "dcpLanguage: DCP-o-matic needs the package language (an RFC 5646 tag such as hu-HU); without it the sound would be marked en-US";

/// No package language: a DCP-o-matic export does not start (K3, D5).
fn language_missing(settings: &ExportSettings) -> bool {
    cfa4_export::dcp_language(settings).is_none_or(str::is_empty)
}

/// The export's frame rate and the DCP frame rate DCP-o-matic will pick for its master (the
/// request sets none): 96, 100 and 120 fps become 48, 50 and 60, every second frame dropped
/// (plan CFA4-DCPOMATIC-002 K2; CFA4's own DCP writes them as they are).
fn frame_rate_json(project: &Project, seq: ItemId, settings: &ExportSettings) -> Result<Value> {
    let q = project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let rate = settings.frame_rate.filter(|r| r.num > 0 && r.den > 0).unwrap_or(q.settings.frame_rate);
    let source = rate.as_f64();
    Ok(json!({"source": source, "dcp": cfa4_dcpomatic::guessed_frame_rate(source)}))
}

/// Refuses a DCP-o-matic export that cannot start: the film folder exists already (DCP-o-matic
/// needs a new one), or the disk is too small for the master and the DCP.
pub(crate) fn check(cmd: &str, s: &Session, project: &Project, seq: ItemId, settings: &ExportSettings, o: &QueueDcpomatic) -> Result<()> {
    if !s.services.export_in_memory() && Path::new(&settings.path).exists() {
        return Err(bad(cmd, format!("{} exists already; DCP-o-matic needs a new folder for the DCP", settings.path)));
    }
    if language_missing(settings) {
        return Err(bad(cmd, LANGUAGE_MISSING));
    }
    let sp = space(s, project, seq, settings, o)?;
    if !sp.enough {
        return Err(bad(
            cmd,
            format!(
                "not enough disk space for DCP-o-matic: the master and the DCP need about {}, {} is free",
                cfa4_export::format_bytes(sp.needed_bytes),
                cfa4_export::format_bytes(sp.free_bytes.unwrap_or(0))
            ),
        ));
    }
    Ok(())
}

/// The first caption track as an SRT file in `dir` (DCP-o-matic makes it the DCP's subtitles),
/// when the export asks for subtitles and the sequence has a caption track.
fn subtitle_file(project: &Project, seq: ItemId, settings: &ExportSettings, dir: &Path) -> std::result::Result<Option<PathBuf>, String> {
    if !settings.dcp_subtitles {
        return Ok(None);
    }
    let q = project.sequence(seq).ok_or("no sequence")?;
    let Some(track) = q.caption_tracks.first() else { return Ok(None) };
    let range = cfa4_export::export_range(project, seq, settings).map_err(|e| e.to_string())?;
    let mut doc = cfa4_captions::document_from_track(track, range.start);
    doc.cues.retain_mut(|cue| {
        cue.end = cue.end.min(range.duration);
        cue.start < cue.end
    });
    let bytes = cfa4_captions::write(
        &doc,
        cfa4_captions::Format::Srt,
        cfa4_captions::WriteOptions { drop_frame: q.settings.drop_frame, rate: Some(q.settings.frame_rate) },
    );
    let path = dir.join("subtitles.srt");
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path))
}

/// The request DCP-o-matic gets for the master at `master` (and an optional subtitle file).
pub(crate) fn request(settings: &ExportSettings, o: &QueueDcpomatic, master: &Path, subtitles: Option<PathBuf>) -> DcpRequest {
    let film = PathBuf::from(&settings.path);
    let name = film.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "DCP".into());
    let mut r = DcpRequest::new(vec![Content::new(master)], film, name);
    r.content_kind = cfa4_export::dcp_content_kind(settings).and_then(|k| serde_json::from_value::<ContentKind>(json!(k)).ok()).unwrap_or(ContentKind::Feature);
    r.standard = o.standard;
    r.resolution = Some(match cfa4_export::DcpResolution::from_name(&settings.dcp_resolution) {
        Some(cfa4_export::DcpResolution::FourK) => Resolution::FourK,
        _ => Resolution::TwoK,
    });
    r.container = container(settings);
    r.audio_channels = o.audio_channels;
    r.video_bit_rate_mbps = o.video_bit_rate_mbps;
    r.encrypt = o.encrypt;
    r.subtitles = subtitles.into_iter().collect();
    // the package and subtitle languages, as CFA4's own DCP export takes them (K3)
    r.audio_language = cfa4_export::dcp_language(settings).filter(|t| !t.is_empty()).map(str::to_string);
    r.subtitle_language = cfa4_export::dcp_subtitle_language(settings).filter(|t| !t.is_empty()).map(str::to_string);
    // the folder the user named is the film folder; the DCP inside it gets the ISDCF name
    r.isdcf_name = true;
    r
}

/// Removes the working folder however the job ends.
struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a queued DCP-o-matic export of `seq` as a background job (or now, with `wait`); returns
/// the job id. The job's progress and cancel are the export queue's.
pub(crate) fn spawn(
    s: &mut Session,
    project: Arc<Project>,
    seq: ItemId,
    settings: ExportSettings,
    o: QueueDcpomatic,
    label: String,
    wait: bool,
) -> Result<u64> {
    const CMD: &str = "export.queue";
    let dcpomatic = Dcpomatic::locate().map_err(|e| bad(CMD, format!("DCP-o-matic: {e}; see docs/development/dcpomatic.md")))?;
    check(CMD, s, &project, seq, &settings, &o)?;
    let film = PathBuf::from(&settings.path);
    let claim = FilmDirClaim::take(CMD, &film)?;
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let work = work_dir(&film, id);
    let job = crate::Job { id, label, progress: Default::default(), result: Default::default() };
    job.progress.total.store(STEPS, Ordering::Relaxed);
    let provider = s.media.full_res_provider(project.clone(), s.services.clone()).recording();
    let offline = s.export_offline.entry(id).or_default().clone();
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let run = move || {
        let _claim = claim;
        let t0 = web_time::Instant::now();
        let set_status = |text: String| *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = text;
        let r = (|| -> std::result::Result<cfa4_export::Report, String> {
            create_work_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
            let work = WorkDir(work.clone());
            let master_path = work.0.join(MASTER);
            let master = master_settings(&settings, &master_path);
            // the master: its own progress, relayed into the first half of the job's, and the
            // job's cancel passed on to it
            set_status("Making the master for DCP-o-matic".into());
            let sub: Arc<cfa4_export::Progress> = Arc::default();
            let stop = Arc::new(AtomicBool::new(false));
            let relay = {
                let (sub, prog, stop) = (sub.clone(), prog.clone(), stop.clone());
                std::thread::Builder::new()
                    .name("dcpomatic-relay".into())
                    .spawn(move || {
                        while !stop.load(Ordering::Relaxed) {
                            if prog.cancel.load(Ordering::Relaxed) {
                                sub.cancel.store(true, Ordering::Relaxed);
                            }
                            sub.pause.store(prog.pause.load(Ordering::Relaxed), Ordering::Relaxed);
                            prog.done.store((sub.fraction().clamp(0.0, 1.0) * MASTER_SHARE * STEPS as f32) as u64, Ordering::Relaxed);
                            std::thread::sleep(std::time::Duration::from_millis(100));
                        }
                    })
                    .map_err(|e| e.to_string())?
            };
            let made = cfa4_export::export(&project, seq, &master, &provider, &sub).map_err(|e| e.to_string());
            stop.store(true, Ordering::Relaxed);
            let _ = relay.join();
            *offline.lock().unwrap_or_else(PoisonError::into_inner) = provider.offline_used();
            if prog.cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            made?;
            let subtitles = subtitle_file(&project, seq, &settings, &work.0)?;
            let request = request(&settings, &o, &master_path, subtitles);
            let (pc, pp) = (prog.clone(), prog.clone());
            let control = cfa4_dcpomatic::Control::new().with_cancel(move || pc.cancel.load(Ordering::Relaxed)).with_progress(move |phase, f| {
                let text = match phase {
                    Phase::Create => "DCP-o-matic: creating the film".to_string(),
                    Phase::Encode => format!("DCP-o-matic: making the DCP, {:.0} %", f * 100.0),
                    Phase::Kdm => "DCP-o-matic: making KDMs".to_string(),
                };
                let f = if phase == Phase::Create { 0.0 } else { f.clamp(0.0, 1.0) };
                pp.done.store(((MASTER_SHARE + f * (1.0 - MASTER_SHARE)) * STEPS as f32) as u64, Ordering::Relaxed);
                *pp.status.lock().unwrap_or_else(PoisonError::into_inner) = text;
            });
            let out = dcpomatic.make_dcp(&request, &control).map_err(|e| match e {
                DcpomaticError::Cancelled => "cancelled".to_string(),
                e => e.to_string(),
            })?;
            set_status(format!("DCP-o-matic {}: {}", out.version, out.dcp.display()));
            prog.done.store(STEPS, Ordering::Relaxed);
            Ok(cfa4_export::Report {
                path: out.dcp.display().to_string(),
                frames: 0,
                seconds: t0.elapsed().as_secs_f64(),
                bytes: dir_bytes(&out.dcp),
                render_fps: 0.0,
                extra_files: vec![out.film_dir.display().to_string()],
                ..Default::default()
            })
        })();
        if let Err(e) = &r {
            set_status(e.clone());
            *prog.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.clone());
        }
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    if wait {
        s.jobs.push(job);
        run();
    } else {
        // listed only once its thread runs, so a failed start leaves no job without a runner
        std::thread::Builder::new().name("cfa4-dcpomatic-export".into()).spawn(run).map_err(|e| EngineError::Other(e.to_string()))?;
        s.jobs.push(job);
    }
    Ok(id)
}

/// Creates the working folder, private to the user (the master is the whole film).
fn create_work_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(test)]
#[path = "dcpomatic_export_tests.rs"]
mod tests;
