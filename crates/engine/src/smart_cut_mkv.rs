//! Smart Cut of Matroska / WebM sources (CFA4-SMART-CUT-RENDER-R2, R2-06): `export.analyze`,
//! `export.plan` and `export.start` with an `.mkv` / `.webm` source. [`crate::smart_cut`] hands a
//! source here when its bytes are an EBML (Matroska) file.
//!
//! A GOP-boundary cut is lossless: the video frames of whole GOPs and the audio frames of the
//! span (AC-3, E-AC-3, DTS, TrueHD, AAC, FLAC, PCM, at their source offset) are copied into a new
//! Matroska / WebM file, or through the cross-container copy into an MP4 / MOV file (the output
//! name decides). A frame-accurate cut of an H.264 or HEVC source into Matroska re-encodes its
//! boundary pictures (R2-08): `export.plan` reports `boundaryReencode.ready`, `export.start` needs
//! `"confirm": true`. Every other frame-accurate plan is reported as not ready and refused.
//! Media time 0 of a Matroska source is its first presented picture; `in` / `out` count from it
//! with a file path too, and the access points report both their stream `time` and `mediaTime`.

use std::io::Cursor;

use cfa4_export::audio_copy::AudioDrop;
use cfa4_export::boundary_reencode::{h264_stream_format, hevc_stream_format};
use cfa4_export::boundary_reencode_mkv::{check_mkv_boundary_reencode, execute_mkv_boundary_reencode, plan_mkv_reencode_audio};
use cfa4_export::mkv_source::{MkvVideo, container, index_mkv_video};
use cfa4_export::smart_cut::SmartCutError;
use cfa4_export::smart_cut_cross::{execute_mkv_to_mp4, mp4_video_output, verify_mkv_to_mp4};
use cfa4_export::smart_cut_mkv::{MkvAudio, MkvCopySource, execute_mkv_copy, mkv_cut_interval, plan_mkv_audio, verify_mkv_copy};
use cfa4_isobmff::CodecConfig;
use cfa4_matroska::{ByteSource, MkvFile};
use cfa4_smart_edit::capabilities::{Container, Registry, StreamFormat};
use cfa4_smart_edit::copy_planner::{SmartCutPlan, SmartCutRequest, plan_smart_cut};
use cfa4_smart_edit::media_index::{MediaIndex, SourceFingerprint, StreamIndex};
use cfa4_smart_edit::timestamp::MediaTime;
use cfa4_time::{FrameRate, Tick};
use serde_json::{Value, json};

use crate::clip_ops::SourceView;
use crate::commands::{bad, bool_p, str_p};
use crate::smart_cut::{CutSource, POLICY, encoding_p, guarantee_p, mode_p, range_p, source_p, summary, ticks};
use crate::{EngineError, Result, Session};

/// The host's random-access reader as a Matroska byte source.
struct Reader(cfa4_media::SharedReader);

impl ByteSource for Reader {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.0.read_at(offset, buf)
    }
}

/// Whether `path` is a Matroska / WebM file (by the EBML magic, not by its name).
pub(crate) fn is_mkv(s: &Session, path: &str) -> bool {
    const EBML: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
    match s.services.reader(path) {
        Some(Ok(r)) => {
            let mut head = [0u8; 4];
            r.len() >= 4 && r.read_at(0, &mut head).is_ok() && head == EBML
        }
        Some(Err(_)) => false,
        None => s.services.read_file(path).is_ok_and(|b| b.starts_with(&EBML)),
    }
}

/// An opened Matroska source: its bytes, demuxed tracks, indexed video track and index.
struct Source {
    path: String,
    bytes: Box<dyn ByteSource>,
    file: MkvFile,
    video: MkvVideo,
    index: MediaIndex,
    /// The first presented picture's time (ticks): media time 0.
    origin: Tick,
}

impl Source {
    fn stream(&self) -> Option<&StreamIndex> {
        self.index.streams.first()
    }
    fn container(&self) -> Container {
        container(&self.file)
    }
    fn stream_time(&self, t: Tick) -> Option<Tick> {
        t.0.checked_add(self.origin.0).map(Tick)
    }
    fn media_time(&self, t: Tick) -> Option<Tick> {
        t.0.checked_sub(self.origin.0).map(Tick)
    }
    /// The picture rate: the most common distance between presented pictures (25 fps if unknown).
    fn rate(&self) -> FrameRate {
        let Some(stream) = self.stream() else { return FrameRate::FPS_25 };
        let mut pts: Vec<i64> = stream.frames.iter().filter_map(|f| f.pts).collect();
        pts.sort_unstable();
        let mut gaps: Vec<i64> = pts.windows(2).map(|w| w[1].saturating_sub(w[0])).filter(|&d| d > 0).collect();
        gaps.sort_unstable();
        let mut best = (0usize, 0i64);
        for g in gaps.chunk_by(|a, b| a == b) {
            if g.len() > best.0 {
                best = (g.len(), g[0]);
            }
        }
        let (num, den) = (stream.timebase.den, best.1.saturating_mul(stream.timebase.num));
        if best.1 > 0 && num > 0 && den > 0 { FrameRate { num, den } } else { FrameRate::FPS_25 }
    }
    /// Profile, chroma format and bit depth, for the boundary re-encode decision.
    fn format(&self) -> Option<StreamFormat> {
        match &self.video.config {
            CodecConfig::Avc(avc) => h264_stream_format(avc),
            CodecConfig::Hevc(hvcc) => hevc_stream_format(hvcc),
            _ => None,
        }
    }
    fn copy_source(&self) -> MkvCopySource<'_, dyn ByteSource> {
        MkvCopySource { file: &self.file, bytes: &*self.bytes, video: &self.video }
    }
}

/// Open `path` and index its first video track.
fn open_source(s: &Session, path: &str, cmd: &str) -> Result<Source> {
    let fail = |e: String| EngineError::Other(format!("{path}: {e}"));
    let bytes: Box<dyn ByteSource> = match s.services.reader(path) {
        Some(r) => Box::new(Reader(r.map_err(|e| fail(e.to_string()))?)),
        None => Box::new(s.services.read_file(path).map_err(|e| fail(e.to_string()))?),
    };
    let file = cfa4_matroska::open(&*bytes).map_err(|e| fail(format!("not a Matroska or WebM file Smart Cut can read ({e})")))?;
    let video = index_mkv_video(&file, &*bytes).map_err(|e| bad(cmd, format!("{path}: {e}")))?;
    let stream = video.index.clone();
    let origin = stream
        .frames
        .iter()
        .filter_map(|f| f.pts)
        .min()
        .and_then(|v| MediaTime::new(v, stream.timebase).to_tick())
        .ok_or_else(|| fail("the video has no timestamps".into()))?;
    let fingerprint = SourceFingerprint { size: bytes.len(), modified_ns: None, content_id: None };
    let index = MediaIndex::new(path, fingerprint, vec![stream]);
    Ok(Source { path: path.to_string(), bytes, file, video, index, origin })
}

/// The container an output file name asks for (none: the source's own).
fn output_container(src: &Source, output: Option<&str>, cmd: &str) -> Result<Container> {
    let Some(o) = output else { return Ok(src.container()) };
    let lower = o.to_ascii_lowercase();
    match lower.rsplit_once('.').map_or("", |(_, e)| e) {
        "mkv" | "mka" => Ok(Container::Matroska),
        "webm" => Ok(Container::WebM),
        "mp4" | "m4v" => Ok(Container::Mp4),
        "mov" => Ok(Container::Mov),
        _ => Err(bad(cmd, format!("{o}: the output of a Matroska source must be an .mkv, .webm, .mp4 or .mov file"))),
    }
}

pub(crate) fn analyze(s: &mut Session, _p: &Value, path: &str, view: Option<&SourceView>) -> Result<Value> {
    let cmd = "export.analyze";
    let src = open_source(s, path, cmd)?;
    let stream = src.stream().ok_or_else(|| EngineError::Other(format!("{path}: no stream was indexed")))?;
    let tb = stream.timebase;
    let points: Vec<Value> = stream
        .frames
        .iter()
        .filter(|f| f.random_access.is_access_point())
        .map(|f| {
            let media = f.pts.and_then(|v| MediaTime::new(v, tb).to_tick()).and_then(|t| src.media_time(t));
            json!({
                "presentation": f.presentation_index,
                "time": ticks(f.pts, tb),
                "mediaTime": media.map(|t| json!(t.0)).unwrap_or(Value::Null),
                "clean": f.random_access.is_clean(),
                "kind": f.random_access,
            })
        })
        .collect();
    // what each output container can carry from this source
    let cuts: Vec<Value> = [Container::Matroska, Container::WebM, Container::Mp4, Container::Mov]
        .iter()
        .map(|&out| {
            let cut = Registry::native().smart_cut(stream.codec, src.container(), out, POLICY);
            json!({"output": out, "allowed": cut.allowed, "blockers": cut.blockers()})
        })
        .collect();
    let own = Registry::native().smart_cut(stream.codec, src.container(), src.container(), POLICY);
    let rate = src.rate();
    let analysis = json!({
        "path": path,
        "item": view.map(|v| v.item.0),
        "container": src.container(),
        "codec": stream.codec,
        "frames": stream.frames.len(),
        "frameRate": {"num": rate.num, "den": rate.den},
        "duration": stream.duration().and_then(|d| d.to_tick()).map(|t| t.0),
        "gops": stream.gops.len(),
        "accessPoints": points,
        "configChanges": stream.config_changes,
        "timestampProblems": stream.timestamp_problems,
        "smartCut": {"allowed": own.allowed, "blockers": own.blockers()},
        "outputs": cuts,
    });
    Ok(crate::smart_cut::with_streams(s, path, analysis))
}

/// The plan of the range named in `p`, and the output container.
fn plan_of(s: &Session, p: &Value, cmd: &str) -> Result<(Source, SmartCutPlan, Container)> {
    let (path, view) = source_p(s, p, cmd)?;
    let src = open_source(s, &path, cmd)?;
    let map = |t: Tick| src.stream_time(t);
    let (mut in_point, mut out_point) = range_p(p, cmd, &CutSource { path: &path, view: view.as_ref(), rate: src.rate(), stream_time: &map })?;
    if view.is_none() {
        // a file's times count from its first picture too
        let unmapped = || bad(cmd, format!("{path}: the time does not fit the stream's timestamps"));
        (in_point, out_point) = (src.stream_time(in_point).ok_or_else(unmapped)?, src.stream_time(out_point).ok_or_else(unmapped)?);
    }
    let output = output_container(&src, str_p(p, "output").filter(|o| !o.is_empty()), cmd)?;
    let request = SmartCutRequest {
        stream_id: src.stream().map(|x| x.stream_id).unwrap_or_default(),
        in_point,
        out_point,
        mode: mode_p(p, cmd)?,
        guarantee: guarantee_p(p, cmd)?,
        source_container: src.container(),
        output_container: output,
        format: src.format(),
    };
    let plan = plan_smart_cut(&Registry::native(), &src.index, &request, POLICY).map_err(|e| bad(cmd, e.to_string()))?;
    Ok((src, plan, output))
}

/// The audio the lossless `plan` takes along.
fn audio_of(src: &Source, plan: &SmartCutPlan, output: Container, audio: bool) -> std::result::Result<MkvAudio, SmartCutError> {
    if !audio || !plan.executable || !plan.plan.is_lossless() {
        return Ok(MkvAudio::default());
    }
    let stream = src.stream().ok_or(SmartCutError::NoTrack { track: src.video.track })?;
    let (start, end) = mkv_cut_interval(&plan.plan, stream, &src.copy_source())?;
    plan_mkv_audio(&src.file, &*src.bytes, output, start, end)
}

fn drops(d: &[AudioDrop]) -> Vec<Value> {
    d.iter().map(|d| json!({"trackId": d.track_id, "reason": d.reason})).collect()
}

fn audio_json(a: &MkvAudio) -> Value {
    json!({
        "tracks": a.tracks.iter().map(|t| json!({"trackId": t.track_number, "codec": t.codec, "units": t.last.saturating_sub(t.first).saturating_add(1), "leadNs": t.lead_ns})).collect::<Vec<_>>(),
        "dropped": drops(&a.dropped),
    })
}

const NO_REENCODE: &str = "boundary pictures of this source cannot be re-encoded into this output; cut on a GOP boundary (\"mode\": \"gop-boundary\"), or write an .mkv file from an H.264 or HEVC source";

/// Why the boundary pictures of `plan` cannot be re-encoded (none: they can).
fn reencode_problem(src: &Source, plan: &SmartCutPlan, output: Container, p: &Value, cmd: &str) -> Result<Option<String>> {
    if output != Container::Matroska {
        return Ok(Some(NO_REENCODE.into()));
    }
    let stream = src.stream().ok_or_else(|| EngineError::Other(format!("{}: no stream was indexed", src.path)))?;
    let encoding = encoding_p(p, cmd)?;
    Ok(check_mkv_boundary_reencode(&plan.plan, stream, &src.copy_source(), &encoding).err().map(|e| e.to_string()))
}

pub(crate) fn plan(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.plan";
    let (src, plan, output) = plan_of(s, p, cmd)?;
    let reencodes = plan.plan.requires_confirmation();
    let want = bool_p(p, "audio").unwrap_or(true);
    let audio = if reencodes {
        match src.copy_source() {
            source if want && output == Container::Matroska => plan_mkv_reencode_audio(&plan.plan, &source).map(|a| audio_json(&a)),
            _ => Ok(audio_json(&MkvAudio::default())),
        }
    } else {
        audio_of(&src, &plan, output, want).map(|a| audio_json(&a))
    };
    let audio = audio.unwrap_or_else(|e| json!({"tracks": [], "dropped": [], "problem": e.to_string()}));
    let summary = summary(&plan);
    if !reencodes {
        return Ok(json!({"plan": plan, "summary": summary, "audio": audio}));
    }
    let problem = reencode_problem(&src, &plan, output, p, cmd)?;
    Ok(json!({"plan": plan, "summary": summary, "audio": audio, "boundaryReencode": {"ready": problem.is_none(), "problem": problem}}))
}

pub(crate) fn start(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.start";
    let output = str_p(p, "output").filter(|o| !o.is_empty()).map(str::to_string).ok_or_else(|| bad(cmd, "`output` (the file to write) is required"))?;
    let (src, plan, container) = plan_of(s, p, cmd)?;
    if output == src.path {
        return Err(bad(cmd, "the output must not be the source file"));
    }
    crate::smart_cut_ranges::check_overwrite(s, &output, p, cmd)?;
    if plan.plan.requires_confirmation() {
        return start_reencode(s, p, &src, &plan, container, &output);
    }
    if !plan.executable {
        return Err(EngineError::Other(format!("Smart Cut cannot run: {}", plan.blockers.join("; "))));
    }
    let stream = src.stream().ok_or_else(|| EngineError::Other(format!("{}: no stream was indexed", src.path)))?;
    let source = src.copy_source();
    let other = |e: SmartCutError| EngineError::Other(e.to_string());
    let audio = audio_of(&src, &plan, container, bool_p(p, "audio").unwrap_or(true)).map_err(other)?;
    let (bytes, report) = if mp4_video_output(&plan.plan) {
        let (bytes, report) = execute_mkv_to_mp4(&plan.plan, stream, &source, &audio).map_err(other)?;
        verify_mkv_to_mp4(&plan.plan, stream, &source, &audio, &bytes).map_err(other)?;
        (bytes, serde_json::to_value(&report).map_err(|e| EngineError::Other(e.to_string()))?)
    } else {
        let (out, report) = execute_mkv_copy(&plan.plan, stream, &source, &audio, Cursor::new(Vec::new())).map_err(other)?;
        let bytes = out.into_inner();
        verify_mkv_copy(&plan.plan, stream, &source, &audio, &report, bytes.as_slice()).map_err(other)?;
        (bytes, serde_json::to_value(&report).map_err(|e| EngineError::Other(e.to_string()))?)
    };
    s.services.write_file(&output, &bytes).map_err(|e| EngineError::Other(format!("{output}: {e}")))?;
    let mut audio = audio_json(&audio);
    audio["verified"] = json!(true);
    Ok(json!({"output": output, "bytes": bytes.len(), "report": report, "verified": true, "summary": summary(&plan), "audio": audio}))
}

/// `export.start` of a frame-accurate cut: the boundary pictures are re-encoded (R2-08).
fn start_reencode(s: &mut Session, p: &Value, src: &Source, plan: &SmartCutPlan, container: Container, output: &str) -> Result<Value> {
    let cmd = "export.start";
    if !bool_p(p, "confirm").unwrap_or(false) {
        return Err(bad(
            cmd,
            format!(
                "the plan re-encodes {} frames at its boundaries; run it with \"confirm\": true, or use \"mode\": \"gop-boundary\" to copy without re-encoding",
                plan.plan.reencoded_frames()
            ),
        ));
    }
    if let Some(problem) = reencode_problem(src, plan, container, p, cmd)? {
        return Err(bad(cmd, problem));
    }
    if !plan.executable {
        return Err(EngineError::Other(format!("Smart Cut cannot run: {}", plan.blockers.join("; "))));
    }
    let stream = src.stream().ok_or_else(|| EngineError::Other(format!("{}: no stream was indexed", src.path)))?;
    let source = src.copy_source();
    let other = |e: SmartCutError| EngineError::Other(e.to_string());
    let encoding = encoding_p(p, cmd)?;
    let audio = if bool_p(p, "audio").unwrap_or(true) { plan_mkv_reencode_audio(&plan.plan, &source).map_err(other)? } else { MkvAudio::default() };
    let (bytes, report) = execute_mkv_boundary_reencode(&plan.plan, stream, &source, &audio, &encoding).map_err(other)?;
    s.services.write_file(output, &bytes).map_err(|e| EngineError::Other(format!("{output}: {e}")))?;
    let mut audio = audio_json(&audio);
    audio["verified"] = json!(true);
    let report = serde_json::to_value(&report).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({"output": output, "bytes": bytes.len(), "report": report, "verified": true, "summary": summary(plan), "audio": audio}))
}

/// The source of a timeline Smart Render (R2-06b): an MP4 / MOV as it is; a Matroska file's H.264
/// video as the MP4 the lossless cross-container copy (R2-05) makes of the whole video track, so
/// the timeline executor copies from it like from any MP4 source. A Matroska file Smart Cut
/// cannot remux is an error (the caller renders that clip).
pub(crate) fn open_timeline_source(s: &Session, path: &str, cmd: &str) -> Result<crate::smart_cut::Source> {
    if !is_mkv(s, path) {
        return crate::smart_cut::open_source(s, path, cmd);
    }
    let src = open_source(s, path, cmd)?;
    let stream = src.stream().ok_or_else(|| EngineError::Other(format!("{path}: no stream was indexed")))?;
    let (first, last) = stream.frames.iter().filter_map(|f| f.pts).fold((i64::MAX, i64::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let tb = stream.timebase;
    // the whole video: from the first picture to the end of the last one
    let step = src.rate();
    let end = MediaTime::new(last, tb).to_tick().zip(Some(step)).and_then(|(t, r)| t.0.checked_add(r.tick_of(1).0)).map(Tick);
    let start = MediaTime::new(first, tb).to_tick();
    let (Some(start), Some(end)) = (start, end) else { return Err(EngineError::Other(format!("{path}: the video has no usable timestamps"))) };
    let request = SmartCutRequest {
        stream_id: stream.stream_id,
        in_point: start,
        out_point: end,
        mode: cfa4_smart_edit::copy_planner::CutMode::GopBoundary,
        guarantee: cfa4_smart_edit::plan::CopyGuarantee::BitExact,
        source_container: src.container(),
        output_container: Container::Mp4,
        format: None,
    };
    let plan = plan_smart_cut(&Registry::native(), &src.index, &request, POLICY).map_err(|e| bad(cmd, e.to_string()))?;
    if !plan.executable || !mp4_video_output(&plan.plan) {
        return Err(EngineError::Other(format!("{path}: cannot be copied into MP4: {}", plan.blockers.join("; "))));
    }
    let other = |e: SmartCutError| EngineError::Other(format!("{path}: {e}"));
    let (bytes, _) = execute_mkv_to_mp4(&plan.plan, stream, &src.copy_source(), &MkvAudio::default()).map_err(other)?;
    crate::smart_cut::open_source_bytes(path, Box::new(bytes), cmd)
}
