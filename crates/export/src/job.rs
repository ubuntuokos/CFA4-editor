//! Step-wise export of the encoded-video formats (H.264 MP4/MOV, ProRes / DNxHR / Motion-JPEG MOV).
//!
//! [`Exporter::step`] renders, encodes and muxes one batch of frames (plus the audio up to its
//! end) per call, so a host without threads (the web app) can run an export a slice at a time
//! between UI frames; [`crate::export`] simply loops it on a worker thread.
//!
//! Before the first batch, loudness normalization (when enabled) measures the export range. A
//! two-pass VBR H.264 export renders and analyses every frame once (first pass, nothing written),
//! then encodes for real with the first pass's statistics.
//!
//! When a source's bytes are not available yet (asynchronous web reads mark
//! [`cfa4_media::pending`]), the video batch is rendered again on the next call: nothing is encoded
//! from frames with missing media. Known, pre-existing web issue (TODO, separate fix): the audio pull
//! has already advanced its position when it hits a pending source, so a retried group loses its audio.
//!
//! The file does not depend on how many frames a step renders (one per core natively, one on the
//! web): packets go to the muxer in fixed groups of [`INTERLEAVE`] output frames, each followed by
//! the audio up to its end, so the same project and settings give the same bytes on any machine.
//!
//! # Overlapping render and encode
//!
//! Rendering a batch is parallel (rayon); encoding, muxing and the audio are serial and own the
//! encoder, the container writer and the audio state. Run one after the other the wall time was
//! `render + encode + audio + mux`. A step now renders batch *k+1* on the rayon pool
//! ([`rayon::in_place_scope`] + `spawn`) while the *calling* thread encodes, muxes and mixes the
//! audio of batch *k*, and keeps the finished frames in `ahead` for the next step: the wall time
//! is about `max(render, encode + audio + mux)`. Design points:
//!
//! * **Bytes do not change.** Batches are cut exactly as before (`next .. next + batch`), frames
//!   are encoded in order, and the audio / mux interleave still follows [`INTERLEAVE`] groups, so
//!   the file is identical with or without overlap, on any core count and for any step size
//!   (`determinism_tests`).
//! * **The encode side stays on the thread that called [`Exporter::step`].** Encoders (hardware
//!   ones in particular) may be tied to a thread, and the exporter need not be `Send`; only the
//!   render of the next batch moves to the pool. It needs no `&mut` access to the exporter: it
//!   holds an `Arc<Pipeline>` and the source provider.
//! * **Pending media.** [`cfa4_media::pending`] is a thread-local flag, set by web readers
//!   (whose export never overlaps: wasm has no threads, so [`Exporter::overlapping`] is false and
//!   every step is the sequential render-then-encode of before). The render of a batch takes the
//!   flag after every frame, on whatever thread drew it, and a batch that saw it is discarded:
//!   a prefetched batch that hit pending is dropped and rendered again by the next step, and
//!   nothing is ever encoded from it. The audio pull checks the flag on the encoding thread right
//!   after pulling, before a frame is encoded (the batch is then not encoded; its audio is not
//!   recovered, see the known issue above) and the prefetched batch is dropped too, because the step
//!   did not advance `next`.
//! * **Cancellation** is checked at the start of every step, which drops the prefetched frames;
//!   the prefetch is not started once it is set.
//! * **Panics.** The prefetch runs under `catch_unwind` and becomes an [`ExportError`]; a panic of
//!   the encode side unwinds the calling thread as before (the job guard turns it into an error).
//! * **Memory.** Two batches are in flight instead of one, so the batch is capped by
//!   [`IN_FLIGHT_BUDGET`]: `2 * batch * frame_bytes <= budget`, at least one frame
//!   ([`overlap_batch`]). A batch never grows over what it was without overlap, so the peak is the
//!   old peak plus at most the finished frames of the batch being encoded (half the budget,
//!   256 MiB); a 4K HDR export (100 MB a frame) runs 2-frame batches and 4K SDR 8-frame ones instead of 16. Frames are
//!   dropped as soon as they are encoded.
//! * **Two-pass** exports overlap in the analysis pass (encode only) and in the real pass; the
//!   prefetch never runs past the end of a pass.
//! * **Timers.** `Render` and `Encode` are wall times of work that now runs at the same time, so
//!   their sum may exceed the export's wall time; `Wait` is the time the encoding side then spent
//!   waiting for the render (large: render-bound; near zero: encode-bound).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_isobmff::{Brand, CodecConfig, Mp4Writer, PcmConfig, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_project::{ItemId, Project};
use cfa4_render::SourceProvider;
use cfa4_time::{FrameRate, TimeRange};
use rayon::prelude::*;

use crate::audio_out::AudioOut;
use crate::dcp_out::{DcpMux, DcpSetup};
use crate::hls_out::{HlsMux, HlsSetup};
use crate::imf_out::{ImfMux, ImfSetup};
use crate::mpeg_out::{MpegAudio, MpegMux};
use crate::mxf_out::{MxfMux, MxfSetup};
use crate::pipeline::Pipeline;

/// The render graph feature flag (CFA4-RENDER-INTEGRATION-PLAN-001 F3-7): `CFA4_RENDER_GRAPH=1`.
/// Off (unset or anything else) is the old path.
pub(crate) fn render_graph_flag() -> bool {
    std::env::var_os("CFA4_RENDER_GRAPH").is_some_and(|v| v == "1")
}
use crate::settings::{AudioCodec, BitrateMode, HardwareEncoding};
use crate::webm_out::{WebmMux, WebmSetup};
use crate::{
    AudioEncoder, ColorSignal, EncodedPacket, EncoderFactory, EncoderFrame, ExportError, ExportSettings, Format, H264Pass, Out, PrepareAhead, Progress, Report,
    Result, Stage, VideoEncoder, audio_factories, export_chapters, export_range, frame_span, note_stage, take_hw_encode_decline, timed, video_factories,
};

/// Output frames per interleaved group: the video packets of these frames, then the audio up to
/// their end, form one chunk of each track. Fixed (not the batch size, which follows the core
/// count) so the file layout is the same on every machine.
pub const INTERLEAVE: i64 = 16;

/// Most bytes of rendered frames an overlapped export keeps in flight (the batch being encoded and
/// the one being rendered), see [`overlap_batch`].
pub const IN_FLIGHT_BUDGET: u64 = 1 << 29;

/// One rendered picture: straight RGBA8, or for HDR exports the encoded R'G'B' floats.
type Frame = (Vec<u8>, Vec<f32>);

/// Bytes of one [`Frame`] of a `w` x `h` export (RGBA8, or three f32 per pixel for HDR).
/// Bytes of one rendered frame: RGBA8, HDR floats (`hdr`), or both for a deep SDR export (`deep`).
pub(crate) fn frame_bytes(w: u32, h: u32, hdr: bool, deep: bool) -> u64 {
    let per_pixel = match (hdr, deep) {
        (true, _) => 12,
        (false, true) => 16,
        (false, false) => 4,
    };
    u64::from(w).saturating_mul(u64::from(h)).saturating_mul(per_pixel)
}

/// Whether an SDR export of `format` goes to a coder deeper than 8 bits, which then gets the
/// R'G'B' floats along with the RGBA8 (CFA4-PROCODEC-002 1b): ProRes, DNxHR, APV and CineForm
/// (10 / 12 bits), MXF (10-bit uncompressed and the deep coders in it) and the 12-bit DCP.
pub(crate) fn deep_sdr_output(format: Format) -> bool {
    matches!(format, Format::ProRes | Format::DnxHr | Format::Apv | Format::Cineform | Format::MxfOp1a | Format::MxfOpAtom | Format::Dcp | Format::Vvc)
}

/// Frames per batch when two batches are in flight: `batch` (what a sequential export would use),
/// lowered so that `2 * frames * frame_bytes` stays within `budget`, but never below one frame.
pub(crate) fn overlap_batch(batch: i64, frame_bytes: u64, budget: u64) -> i64 {
    let want = u64::try_from(batch.max(1)).unwrap_or(1);
    let fit = (budget / 2) / frame_bytes.max(1);
    i64::try_from(fit.min(want)).unwrap_or(1).max(1)
}

/// A batch rendered while the previous one was being encoded.
struct Ahead {
    /// First frame.
    first: i64,
    frames: Vec<Frame>,
}

/// Render frames `f..end` in parallel. `None` when a source was not ready for one of them (the
/// pending flag, taken after every frame because it is per thread): the batch is incomplete and
/// must be rendered again.
/// `prepare` (the encoder's [`VideoEncoder::prepare_ahead`]) then works on each frame, numbered
/// from `f0` like [`EncoderFrame::index`].
/// The CENC setup of one track: the user's key and a fresh random IV seed (the tracks share the key,
/// so each needs its own IV range). `None` without `cencKeyFile`.
fn cenc_config(settings: &ExportSettings) -> Result<Option<cfa4_isobmff::CencConfig>> {
    let Some(k) = &settings.cenc else { return Ok(None) };
    let cfg = cfa4_isobmff::CencConfig::new(k.key, k.kid).map_err(|e| ExportError::Unsupported(e.to_string()))?;
    Ok(Some(cfg))
}

fn render_batch(pipe: &Pipeline, f: i64, end: i64, sources: &dyn SourceProvider, prepare: Option<&PrepareAhead>, f0: i64) -> Option<Vec<Frame>> {
    let pending = AtomicBool::new(false);
    let frames: Vec<Frame> = (f..end)
        .into_par_iter()
        .map(|fi| {
            let frame = pipe.frame(fi, sources);
            if cfa4_media::pending::take() {
                pending.store(true, Ordering::Relaxed);
            }
            if let Some(prepare) = prepare {
                let n = pipe.pictures_per_frame();
                for (e, (rgba, hdr)) in pictures(pipe, &frame.0, &frame.1).into_iter().enumerate() {
                    let index = u64::try_from((fi - f0) * n as i64 + e as i64).unwrap_or(u64::MAX);
                    prepare(&EncoderFrame { width: pipe.w, height: pipe.h, rgba, hdr: pipe.float_out().then_some(hdr), index });
                }
            }
            frame
        })
        .collect();
    (!pending.load(Ordering::Relaxed)).then_some(frames)
}

/// The pictures of a rendered frame: the frame itself, or for a stereoscopic DCP its left and
/// right eye ([`Pipeline::frame`] puts them one after the other).
fn pictures<'a>(pipe: &Pipeline, rgba: &'a [u8], hdr: &'a [f32]) -> Vec<(&'a [u8], &'a [f32])> {
    let n = pipe.pictures_per_frame();
    if n == 1 {
        return vec![(rgba, hdr)];
    }
    let (rs, hs) = (rgba.len() / n, hdr.len() / n);
    (0..n).map(|e| (rgba.get(e * rs..(e + 1) * rs).unwrap_or_default(), hdr.get(e * hs..(e + 1) * hs).unwrap_or_default())).collect()
}

/// What encoding a batch came to.
enum Encoded {
    Done,
    /// Audio media was not ready: nothing was encoded, run the batch again.
    Pending,
}

/// What one [`Exporter::step`] did.
#[derive(Debug)]
pub enum Step {
    /// A batch was encoded; call again.
    Progress,
    /// Media bytes are still loading: nothing was encoded, call again later.
    Pending,
    /// The file is complete.
    Done(Report),
}

/// An export of an encoded-video format, advanced one batch at a time.
/// The first caption track of `seq` inside `range`, timed from the first exported frame, for the
/// ANC data track of an MXF OP1a export (`ExportSettings::mxf_anc_captions`) or the subtitles of
/// a DCP or an IMF package (`ExportSettings::dcp_subtitles`); `None` when not asked for or the sequence has none.
fn export_captions(project: &Project, seq: ItemId, settings: &ExportSettings, range: TimeRange) -> Option<cfa4_captions::Document> {
    let wanted = match settings.format {
        Format::MxfOp1a => settings.mxf_anc_captions,
        Format::Dcp => settings.dcp_subtitles || crate::DcpClosedText::of(settings) != crate::DcpClosedText::Off,
        Format::Imf => settings.dcp_subtitles,
        _ => false,
    };
    if !wanted {
        return None;
    }
    let track = project.sequence(seq)?.caption_tracks.first()?;
    let mut doc = cfa4_captions::document_from_track(track, range.start);
    doc.cues.retain_mut(|cue| {
        cue.end = cue.end.min(range.duration);
        cue.start < cue.end
    });
    Some(doc)
}

/// The language versions of a DCP's subtitles (ISDCF-13): for each of
/// `ExportSettings::dcp_extra_subtitle_languages` the cues of the enabled caption track of `seq`
/// with that language (RFC 5646, compared without case), apart from the first track, which is the
/// primary subtitles, timed from the first exported frame. A language no track has is an error.
fn dcp_language_versions(project: &Project, seq: ItemId, settings: &ExportSettings, range: TimeRange) -> Result<Vec<(String, cfa4_captions::Document)>> {
    if settings.format != Format::Dcp || !settings.dcp_subtitles {
        return Ok(Vec::new());
    }
    let languages = crate::dcp_extra_subtitle_languages(settings).unwrap_or_default();
    let Some(q) = project.sequence(seq) else { return Ok(Vec::new()) };
    let mut out = Vec::with_capacity(languages.len());
    for language in languages {
        let track = q.caption_tracks.iter().skip(1).find(|t| t.enabled && t.language.trim().eq_ignore_ascii_case(language)).ok_or_else(|| {
            ExportError::Unsupported(format!("DCP subtitle language {language}: the sequence has no further enabled caption track with that language"))
        })?;
        let mut doc = cfa4_captions::document_from_track(track, range.start);
        doc.cues.retain_mut(|cue| {
            cue.end = cue.end.min(range.duration);
            cue.start < cue.end
        });
        out.push((language.to_string(), doc));
    }
    Ok(out)
}

/// The enabled caption tracks of `seq` that have cues inside `range`, timed from the first exported
/// frame, as the subtitle renditions of an HLS export (`ExportSettings::hls_subtitles`). The text of
/// CEA-608/708 and Teletext tracks goes over without its styling.
fn hls_subtitle_tracks(project: &Project, seq: ItemId, settings: &ExportSettings, range: TimeRange) -> Vec<crate::SubtitleTrack> {
    if settings.format != Format::Hls || !settings.hls_subtitles {
        return Vec::new();
    }
    let Some(q) = project.sequence(seq) else { return Vec::new() };
    q.caption_tracks
        .iter()
        .filter(|t| t.enabled)
        .filter_map(|t| {
            let mut doc = cfa4_captions::document_from_track(t, range.start);
            doc.cues.retain_mut(|cue| {
                cue.end = cue.end.min(range.duration);
                cue.start < cue.end
            });
            if t.format != cfa4_project::CaptionFormat::Subtitle {
                doc.blocks.clear();
                doc.cues.iter_mut().for_each(|c| c.settings.clear());
            }
            (!doc.cues.is_empty()).then(|| crate::SubtitleTrack {
                name: if t.name.trim().is_empty() { "Subtitles".into() } else { t.name.clone() },
                language: t.language.clone(),
                doc,
            })
        })
        .collect()
}

pub struct Exporter {
    pipe: Arc<Pipeline>,
    settings: ExportSettings,
    f0: i64,
    f1: i64,
    /// Next frame to encode.
    next: i64,
    batch: i64,
    /// Render the next batch while this one is encoded (see the module docs).
    overlap: bool,
    /// Bytes of frames the overlap may keep in flight ([`IN_FLIGHT_BUDGET`]; tests lower it).
    budget: u64,
    /// The batch starting at `next`, already rendered.
    ahead: Option<Ahead>,
    /// Steps that rendered a batch alongside the encoding of the previous one.
    overlapped_steps: u64,
    brand: Brand,
    venc: Box<dyn VideoEncoder>,
    /// The WebVTT subtitle renditions of an HLS export, handed to the muxer when it opens.
    subtitles: Vec<crate::SubtitleTrack>,
    /// The renditions after the first of an HLS ladder: each scales the rendered picture down and
    /// has an encoder of its own.
    ladder: Vec<Rung>,
    aenc: Option<Box<dyn AudioEncoder>>,
    audio: Option<AudioOut>,
    /// The alternative sounds of an HLS export, each mixed from its own tracks and encoded apart.
    alts: Vec<AltSound>,
    /// The loudness pass ran (or is not needed).
    measured: bool,
    /// The first pass of a two-pass encode is running.
    first_pass: bool,
    /// For the report: the software encoder ran where a hardware one was asked for ([`software_fallback`]).
    warnings: Vec<String>,
    /// Encoded video packets not written yet (the current [`INTERLEAVE`] group).
    queued: Vec<EncodedPacket>,
    /// Created after the first group was encoded (encoders may finalise their codec config then).
    mux: Option<Mp4Writer<Out>>,
    /// MXF exports write through this instead of `mux`.
    mxf: Option<MxfMux>,
    /// WebM exports write through this instead of `mux`.
    webm: Option<WebmMux>,
    /// HLS exports write through this instead of `mux`.
    hls: Option<HlsMux>,
    /// MPEG-2 exports write through this.
    mpeg: Option<MpegMux>,
    /// DCP exports write through this.
    dcp: Option<DcpMux>,
    imf: Option<ImfMux>,
    /// Raw `.dv` / `.dif` exports write through this.
    dvraw: Option<crate::dv_out::DvRawMux>,
    seq: ItemId,
    project: Arc<Project>,
    /// Chapters of MP4, MOV, HLS and WebM output ([`export_chapters`]).
    chapters: Vec<cfa4_isobmff::Chapter>,
    /// MXF OP1a closed captions (ANC data) or DCP subtitles, timed from the first exported frame.
    captions: Option<cfa4_captions::Document>,
    /// The DCP language versions' subtitles ([`dcp_language_versions`]).
    extra_captions: Vec<(String, cfa4_captions::Document)>,
    /// DVD-Video subtitles ([`ExportSettings::dvd_subtitles`]), coded.
    dvd_subtitles: Vec<crate::dvd_subtitle::SubtitleUnit>,
    /// Blu-ray subtitles ([`ExportSettings::bd_subtitles`]), the presentation graphics segments.
    bd_subtitles: Vec<cfa4_bluray::pgs::Segment>,
    /// AS-11 programme parts of an MXF OP1a export from the sequence's segmentation markers
    /// ([`crate::export_as11_parts`]).
    as11_parts: Vec<(i64, i64)>,
    vt: usize,
    at: Option<usize>,
    t0: web_time::Instant,
}

/// An alternative sound of an HLS export: its own mix, AAC encoder and playlist entry.
struct AltSound {
    audio: AudioOut,
    enc: Box<dyn AudioEncoder>,
    name: String,
    language: String,
    default: bool,
}

/// A smaller picture rendition of an HLS ladder.
struct Rung {
    w: u32,
    h: u32,
    venc: Box<dyn VideoEncoder>,
    /// Its encoded packets not handed to the muxer yet.
    queued: Vec<EncodedPacket>,
}

/// Whether [`Exporter`] handles a format.
pub fn stepped(format: Format) -> bool {
    matches!(
        format,
        Format::H264
            | Format::Hevc
            | Format::Vvc
            | Format::Av1
            | Format::WebM
            | Format::Hls
            | Format::ProRes
            | Format::DnxHr
            | Format::Apv
            | Format::Cineform
            | Format::Mjpeg
            | Format::Dv
            | Format::MxfOp1a
            | Format::MxfOpAtom
            | Format::Mpeg2
            | Format::Dcp
            | Format::Imf
    )
}

/// Whether an export is HDR: an HDR working space, SDR not asked for, and a format whose encoder
/// writes HDR.
pub(crate) fn hdr_output(working_hdr: bool, sdr: bool, format: Format) -> bool {
    working_hdr
        && !sdr
        && matches!(format, Format::H264 | Format::Hevc | Format::Vvc | Format::Av1 | Format::ProRes | Format::DnxHr | Format::Apv | Format::Cineform)
}

/// The peak bitrate of a rendition with the target `kbps`: the target for CBR, else 1.5 times.
fn rung_max_kbps(settings: &ExportSettings, kbps: u32) -> u32 {
    match settings.bitrate_mode {
        BitrateMode::Cbr => kbps,
        _ => (u64::from(kbps) * 3 / 2).min(u64::from(u32::MAX)) as u32,
    }
}

/// What the report says when CFA4's own encoder runs where a hardware one was asked for (H.264
/// with Hardware encoding Auto) or declined the export (`declined`: which one and why). `None` when
/// a hardware encoder runs, or none was asked for.
fn software_fallback(settings: &ExportSettings, venc: &dyn VideoEncoder, declined: Option<String>) -> Option<String> {
    if venc.hardware().is_some() {
        return None;
    }
    let format = settings.video_format();
    match declined {
        Some(why) => Some(format!("hardware encoding declined ({why}); the software {} encoder ran", format.label())),
        None if format == Format::H264 && settings.hardware_encoding == HardwareEncoding::Auto => {
            Some("hardware encoding is Auto, but no hardware H.264 encoder is available here; the software encoder ran".into())
        }
        None => None,
    }
}

/// The encoder for an export, and which hardware encoder declined it before that and why, if one did
/// ([`crate::note_hw_encode_declined_by`]).
fn make_venc(settings: &ExportSettings, w: u32, h: u32, rate: FrameRate) -> Result<(Box<dyn VideoEncoder>, Option<String>)> {
    // a reason left on this thread by an earlier request is not this export's
    let _ = take_hw_encode_decline();
    let factories = video_factories().read().unwrap_or_else(|e| e.into_inner()).clone();
    let venc = pick_encoder(&factories, settings.video_format(), w, h, rate, settings)?;
    Ok((venc, take_hw_encode_decline()))
}

/// Pick the encoder for an export: the first registered factory that takes it.
///
/// A factory answers in one of three ways: it takes the export (`Some(Ok(..))`), it is not its
/// job (`None`), or it is its job and it failed (`Some(Err(..))`). **A failure must not stop the
/// walk.** For H.264 the software encoder is the documented fallback ("Hardware encoding: Auto …
/// otherwise the software encoder"), and for H.265 there is no software encoder at all, so the
/// next factory may be the only one that can take the export. When no factory takes it, the
/// first failure is what the user is told — the same message as before.
fn pick_encoder(factories: &[EncoderFactory], format: Format, w: u32, h: u32, rate: FrameRate, settings: &ExportSettings) -> Result<Box<dyn VideoEncoder>> {
    let mut first_failure: Option<ExportError> = None;
    for fac in factories {
        match fac(format, w, h, rate, settings) {
            Some(Ok(enc)) => return Ok(enc),
            Some(Err(e)) if first_failure.is_none() => first_failure = Some(e),
            Some(Err(_)) => {}
            None => {}
        }
    }
    Err(first_failure.unwrap_or_else(|| ExportError::Unsupported(format!("{} encoder not available yet", format.label()))))
}

impl Exporter {
    /// The DVD LPCM word length of an MPEG-2 program stream export: 24 when asked for, else 16.
    fn lpcm_bits(&self) -> u32 {
        if self.settings.audio.sample_format() == crate::SampleFormat::Int24 { 24 } else { 16 }
    }

    /// Set up an export (encoder, output size, colour signalling); sets `progress.total`.
    pub fn new(project: Arc<Project>, seq: ItemId, settings: &ExportSettings, progress: &Progress) -> Result<Self> {
        timed(Stage::Setup, || Self::set_up(project, seq, settings, progress))
    }

    fn set_up(project: Arc<Project>, seq: ItemId, settings: &ExportSettings, progress: &Progress) -> Result<Self> {
        if !stepped(settings.format) {
            return Err(ExportError::Unsupported(format!("{} is not a stepped export", settings.format.label())));
        }
        let q = project.sequence(seq).ok_or(ExportError::NoSequence)?;
        // a DCP has a fixed container size, rate and sound format
        let dcp;
        let settings = if settings.format == Format::Dcp {
            dcp = crate::dcp_out::normalize(settings, q.settings.frame_rate);
            &dcp
        } else if settings.format == Format::Imf {
            dcp = crate::imf_out::normalize(settings, q.settings.frame_rate);
            &dcp
        } else if crate::dv_out::raw_dv(settings) {
            // raw DV carries its sound in the frames: 48 kHz, two channels, 16 bits
            dcp = crate::dv_out::normalize(settings);
            &dcp
        } else {
            settings
        };
        settings.validate()?;
        // HDR sequences export HDR (H.264 / H.265 Main 10 / H.266 / AV1 / ProRes / DNxHR / APV / CineForm) unless SDR is asked for
        let pipe = q.settings.color;
        let hdr_out = hdr_output(pipe.working.is_hdr(), settings.sdr, settings.video_format());
        let mut settings = settings.clone();
        settings.signal = match (hdr_out, pipe.working) {
            (true, cfa4_color::WorkingSpace::Rec2100Pq) => ColorSignal::PQ,
            (true, _) => ColorSignal::HLG,
            _ => ColorSignal::default(),
        };
        // bake the derived bitrate / keyframe values in for the encoder factories
        let r = settings.resolve(q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
        settings.bitrate_kbps = r.target_kbps;
        settings.max_bitrate_kbps = Some(r.max_kbps);
        settings.keyframe_distance = Some(r.keyint);
        settings.adaptive_bitrate = None;
        let two_pass = settings.video_format() == Format::H264 && settings.bitrate_mode == BitrateMode::Vbr2Pass;
        settings.h264_pass = if two_pass { H264Pass::First } else { H264Pass::Single };
        let range = export_range(&project, seq, &settings)?;
        // an HLS ladder renders the sequence once, at the size of its largest rendition
        let mut rungs = Vec::new();
        if !settings.hls_ladder.is_empty() {
            if hdr_out {
                return Err(ExportError::Unsupported("an HLS ladder is SDR only for now".into()));
            }
            rungs = crate::hls_out::ladder_sizes(&settings.hls_ladder, r.width, r.height);
            if let Some(&(w, h, kbps)) = rungs.first() {
                settings.bitrate_kbps = kbps;
                settings.max_bitrate_kbps = Some(rung_max_kbps(&settings, kbps));
                if (w, h) != (r.width, r.height) {
                    settings.frame_size = Some((w, h));
                }
            }
        }
        let pipe = Arc::new(
            Pipeline::new(project.clone(), seq, &settings, hdr_out)?
                .with_deep_sdr(deep_sdr_output(settings.video_format()))
                .with_render_graph(render_graph_flag()),
        );
        let (f0, f1) = frame_span(pipe.rate, range);
        let nframes = (f1 - f0) as u64;
        if !settings.part_of_batch {
            progress.total.store(nframes * if two_pass { 2 } else { 1 }, Ordering::Relaxed);
            progress.set_status(format!("Exporting {} frames ({})", nframes, settings.format.label()));
        }
        let (venc, declined) = make_venc(&settings, pipe.w, pipe.h, pipe.rate)?;
        log::info!("{} export: {} encoder", settings.video_format().label(), venc.hardware().unwrap_or("software"));
        let warnings: Vec<String> = software_fallback(&settings, venc.as_ref(), declined).into_iter().collect();
        for w in &warnings {
            log::warn!("{w}");
        }
        let mut ladder = Vec::new();
        for &(w, h, kbps) in rungs.iter().skip(1) {
            let mut rung_settings = settings.clone();
            rung_settings.bitrate_kbps = kbps;
            rung_settings.max_bitrate_kbps = Some(rung_max_kbps(&settings, kbps));
            let rung = Rung { w, h, venc: make_venc(&rung_settings, w, h, pipe.rate)?.0, queued: Vec::new() };
            if rung.venc.timescale() != venc.timescale() {
                return Err(ExportError::Encode("internal: the HLS renditions have different timescales".into()));
            }
            ladder.push(rung);
        }
        let brand = if settings.format.is_mp4_with(settings.multiplexer) { Brand::Mp4 } else { Brand::Mov };
        let audio = if settings.has_audio() { Some(AudioOut::new(project.clone(), seq, &settings, range)?) } else { None };
        let aenc: Option<Box<dyn AudioEncoder>> = match (&audio, settings.audio_codec()) {
            (Some(a), AudioCodec::Aac) => {
                let found =
                    audio_factories().read().unwrap_or_else(|e| e.into_inner()).iter().find_map(|f| f(settings.format, a.sr, a.channels as u32, &settings));
                Some(found.ok_or_else(|| ExportError::Unsupported("AAC encoder not available".into()))??)
            }
            (Some(a), AudioCodec::Flac) => Some(Box::new(crate::FlacAudio::new(a.sr, a.channels as u32, &settings)?)),
            _ => None,
        };
        let measured = !settings.effects.loudness.enabled || audio.is_none();
        let mut alts = Vec::new();
        if settings.format == Format::Hls && audio.is_some() {
            for r in &settings.hls_audio_renditions {
                let out = AudioOut::with_tracks(project.clone(), seq, &settings, range, Some(&r.tracks))?;
                let found =
                    audio_factories().read().unwrap_or_else(|e| e.into_inner()).iter().find_map(|f| f(settings.format, out.sr, out.channels as u32, &settings));
                let enc = found.ok_or_else(|| ExportError::Unsupported("AAC encoder not available".into()))??;
                alts.push(AltSound { audio: out, enc, name: r.name.clone(), language: r.language.clone(), default: r.default });
            }
        }
        let captions = export_captions(&project, seq, &settings, range);
        let extra_captions = dcp_language_versions(&project, seq, &settings, range)?;
        let as11_parts = crate::export_as11_parts(&project, seq, &settings, range, pipe.rate);
        // the DVD-Video subtitle units (the cue times are known up front)
        let dvd_subtitles = if settings.dvd_subtitles && settings.format == Format::Mpeg2 {
            let timing = crate::mpeg_out::dvd_picture(pipe.w, pipe.h, pipe.rate, settings.dvd_soft_pulldown())?;
            crate::dvd_subtitle::units(&project, seq, range, timing)?
        } else {
            Vec::new()
        };
        // the Blu-ray subtitle segments
        let bd_subtitles = if settings.bd_subtitles && settings.format == Format::Mpeg2 {
            let (format, rate) = crate::mpeg_out::bd_picture(pipe.w, pipe.h, pipe.rate, settings.field_order != crate::FieldOrder::Progressive)?;
            crate::bd_subtitle::segments(&project, seq, range, pipe.w, pipe.h, format, rate)?
        } else {
            Vec::new()
        };
        let closed = crate::DcpClosedText::of(&settings) != crate::DcpClosedText::Off;
        if matches!(settings.format, Format::Dcp | Format::Imf) && (settings.dcp_subtitles || closed) && captions.is_none() {
            let what = if settings.format == Format::Dcp { "DCP" } else { "IMF" };
            return Err(ExportError::Unsupported(format!("{what} subtitles: the sequence has no caption track")));
        }
        Ok(Self {
            pipe,
            f0,
            f1,
            next: f0,
            batch: rayon::current_num_threads().clamp(2, 16) as i64,
            overlap: true,
            budget: IN_FLIGHT_BUDGET,
            ahead: None,
            overlapped_steps: 0,
            brand,
            venc,
            ladder,
            subtitles: hls_subtitle_tracks(&project, seq, &settings, range),
            aenc,
            audio,
            alts,
            measured,
            first_pass: two_pass,
            warnings,
            queued: Vec::new(),
            mux: None,
            mxf: None,
            webm: None,
            hls: None,
            mpeg: None,
            dcp: None,
            imf: None,
            dvraw: None,
            seq,
            project: project.clone(),
            chapters: export_chapters(&project, seq, &settings, range),
            captions,
            extra_captions,
            dvd_subtitles,
            bd_subtitles,
            as11_parts,
            vt: 0,
            at: None,
            t0: web_time::Instant::now(),
            settings,
        })
    }

    /// Frames in the export.
    pub fn frames(&self) -> u64 {
        (self.f1 - self.f0).max(0) as u64
    }

    /// Requested frames per [`Self::step`] (default: one per core), capped by GPU renderer
    /// capacity and the overlap memory budget. 1 keeps web UI frames short.
    pub fn set_batch(&mut self, n: i64) {
        self.batch = n.max(1);
    }

    /// Render the next batch while encoding the current one (the default natively; the web, with
    /// no threads, never does). Off gives the sequential render-then-encode; the file is the same.
    pub fn set_overlap(&mut self, on: bool) {
        self.overlap = on;
        if !on {
            self.ahead = None;
        }
    }

    /// Lower the in-flight byte budget (tests make small frames hit the cap).
    #[cfg(test)]
    pub(crate) fn set_budget(&mut self, bytes: u64) {
        self.budget = bytes;
    }

    /// Whether steps overlap rendering with encoding now: switched on, a pool with more than one
    /// thread, and not on wasm.
    pub fn overlapping(&self) -> bool {
        self.overlap && !cfg!(target_arch = "wasm32") && rayon::current_num_threads() > 1
    }

    /// Steps so far that rendered the next batch alongside the encoding of the current one.
    pub fn overlapped_steps(&self) -> u64 {
        self.overlapped_steps
    }

    /// Frames rendered ahead of the encoder now (memory held by the overlap).
    pub fn frames_ahead(&self) -> usize {
        self.ahead.as_ref().map_or(0, |a| a.frames.len())
    }

    /// Frames in the next batch, bounded before Rayon can steal nested frame tasks.
    fn batch_len(&self) -> i64 {
        let batch = self.pipe.render_batch_limit(self.batch);
        // a 3D DCP frame holds two pictures
        let bytes = frame_bytes(self.pipe.w, self.pipe.h, self.pipe.hdr_out, self.pipe.deep_sdr).saturating_mul(self.pipe.pictures_per_frame() as u64);
        if self.overlapping() { overlap_batch(batch, bytes, self.budget) } else { batch }
    }

    fn sample_at_frame(&self, f: i64, sr: u32) -> i64 {
        self.pipe.rate.tick_of(f).to_units_floor(sr as i64)
    }

    /// Whether the container writer exists (it is created after the first group is encoded).
    fn mux_open(&self) -> bool {
        self.mux.is_some()
            || self.mxf.is_some()
            || self.webm.is_some()
            || self.hls.is_some()
            || self.mpeg.is_some()
            || self.dcp.is_some()
            || self.imf.is_some()
            || self.dvraw.is_some()
    }

    /// The mix of alternative sound `i` (HLS): encoded and handed to the muxer as sound `i + 1`.
    fn write_alt_audio(&mut self, i: usize, planar: Option<Vec<Vec<f32>>>) -> Result<()> {
        let (Some(m), Some(alt), Some(buf)) = (self.hls.as_mut(), self.alts.get_mut(i), planar) else { return Ok(()) };
        if buf.first().is_none_or(Vec::is_empty) {
            return Ok(());
        }
        let n = alt.enc.frame_size();
        m.write_audio(i + 1, alt.enc.encode(&buf)?.into_iter().map(|au| (au, n)).collect())
    }

    fn write_audio(&mut self, planar: Option<Vec<Vec<f32>>>) -> Result<()> {
        if let Some(m) = self.dvraw.as_mut() {
            return match planar {
                Some(buf) => m.write_audio(&buf),
                None => Ok(()),
            };
        }
        if let Some(m) = self.imf.as_mut() {
            return match planar {
                Some(buf) => m.write_audio(&buf),
                None => Ok(()),
            };
        }
        if let Some(m) = self.dcp.as_mut() {
            return match planar {
                Some(buf) => m.write_audio(&buf),
                None => Ok(()),
            };
        }
        if let Some(m) = self.mpeg.as_mut() {
            let Some(buf) = planar else { return Ok(()) };
            return match self.aenc.as_mut() {
                Some(a) => m.write_aac(a.encode(&buf)?, a.frame_size()),
                None => m.write_pcm(&buf),
            };
        }
        if let Some(m) = self.mxf.as_mut() {
            return match planar {
                Some(buf) => m.write_audio(&buf),
                None => Ok(()),
            };
        }
        if let Some(m) = self.webm.as_mut() {
            return match planar {
                Some(buf) => m.write_audio(&buf),
                None => Ok(()),
            };
        }
        if let Some(m) = self.hls.as_mut() {
            let (Some(a), Some(buf)) = (self.aenc.as_mut(), planar) else { return Ok(()) };
            if buf.first().is_none_or(Vec::is_empty) {
                return Ok(());
            }
            let n = a.frame_size();
            return m.write_audio(0, a.encode(&buf)?.into_iter().map(|au| (au, n)).collect());
        }
        let (Some(at), Some(buf)) = (self.at, planar) else { return Ok(()) };
        let n = buf.first().map_or(0, Vec::len);
        if n == 0 {
            return Ok(());
        }
        let mux = self.mux.as_mut().ok_or_else(|| ExportError::Encode("internal: the container writer was not created".into()))?;
        match self.aenc.as_mut() {
            Some(a) => {
                for au in a.encode(&buf)? {
                    mux.write_sample(at, WriteSample { data: &au, duration: a.frame_size(), composition_offset: 0, is_sync: true })
                        .map_err(|e| ExportError::Io(e.to_string()))?;
                }
            }
            None => {
                // little-endian, like the track's `lpcm` / `sowt` description says
                let mut pcm = Vec::new();
                crate::pcm::encode(crate::pcm::PcmContainer::Wav, &crate::audio_out::interleave(&buf), self.settings.audio.sample_format(), &mut pcm);
                mux.write_sample(at, WriteSample { data: &pcm, duration: n as u32, composition_offset: 0, is_sync: true })
                    .map_err(|e| ExportError::Io(e.to_string()))?;
            }
        }
        Ok(())
    }

    fn write_video(&mut self, packets: Vec<EncodedPacket>) -> Result<()> {
        if let Some(m) = self.dvraw.as_mut() {
            return m.write_video(packets);
        }
        if let Some(m) = self.imf.as_mut() {
            return m.write_video(&self.settings, packets);
        }
        if let Some(m) = self.dcp.as_mut() {
            return m.write_video(packets);
        }
        if let Some(m) = self.mxf.as_mut() {
            return m.write_video(packets);
        }
        if let Some(m) = self.webm.as_mut() {
            return m.write_video(packets);
        }
        if let Some(m) = self.hls.as_mut() {
            m.write_video(0, packets)?;
            for (i, r) in self.ladder.iter_mut().enumerate() {
                m.write_video(i + 1, std::mem::take(&mut r.queued))?;
            }
            return Ok(());
        }
        if let Some(m) = self.mpeg.as_mut() {
            return m.write_video(packets);
        }
        let mux = self.mux.as_mut().ok_or_else(|| ExportError::Encode("internal: the container writer was not created".into()))?;
        for p in packets {
            mux.write_sample(self.vt, WriteSample { data: &p.data, duration: p.duration, composition_offset: p.composition_offset, is_sync: p.key })
                .map_err(|e| ExportError::Io(e.to_string()))?;
        }
        Ok(())
    }

    /// Create the muxer and its tracks (after the first batch was encoded).
    fn open_mux(&mut self) -> Result<()> {
        if crate::dv_out::raw_dv(&self.settings) {
            let q = self.project.sequence(self.seq).ok_or(ExportError::NoSequence)?;
            // start timecode of the first exported frame, at the output rate
            let start = self.pipe.rate.frame_at(q.settings.frame_rate.tick_of(q.start_timecode)) + self.f0;
            let tc = (start, q.settings.drop_frame);
            self.dvraw = Some(crate::dv_out::DvRawMux::new(&self.settings, self.pipe.w, self.pipe.h, self.pipe.rate, self.audio.is_some(), tc)?);
            return Ok(());
        }
        if self.settings.format == Format::Imf {
            let title = match self.settings.metadata.title.trim() {
                "" => self.project.item(self.seq).map(|i| i.name.clone()).unwrap_or_default(),
                t => t.to_string(),
            };
            let channels = self.audio.as_ref().map_or(0, |a| a.channels as u32);
            self.imf = Some(ImfMux::new(ImfSetup {
                settings: &self.settings,
                title,
                width: self.pipe.w,
                height: self.pipe.h,
                rate: self.pipe.rate,
                channels,
                subtitles: self.captions.clone(),
            })?);
            return Ok(());
        }
        if self.settings.format == Format::Dcp {
            let title = match self.settings.metadata.title.trim() {
                "" => self.project.item(self.seq).map(|i| i.name.clone()).unwrap_or_default(),
                t => t.to_string(),
            };
            self.dcp = Some(DcpMux::new(DcpSetup {
                settings: &self.settings,
                title,
                width: self.pipe.w,
                height: self.pipe.h,
                rate: self.pipe.rate,
                audio: self.audio.is_some(),
                active: self.pipe.content_size(),
                subtitles: self.captions.clone(),
                extra_subtitles: self.extra_captions.clone(),
            })?);
            return Ok(());
        }
        if self.settings.format == Format::WebM {
            self.webm = Some(WebmMux::new(WebmSetup {
                settings: &self.settings,
                width: self.pipe.w,
                height: self.pipe.h,
                rate: self.pipe.rate,
                audio: self.audio.as_ref().map(|a| (a.sr, a.channels)),
                chapters: self.chapters.clone(),
                frames: self.f1 - self.f0,
            })?);
            return Ok(());
        }
        if self.settings.format == Format::Hls {
            self.hls = Some(HlsMux::new(HlsSetup {
                settings: &self.settings,
                width: self.pipe.w,
                height: self.pipe.h,
                rate: self.pipe.rate,
                video: self.venc.sample_entry(),
                video_timescale: self.venc.timescale(),
                video_delay: self.venc.media_start().unwrap_or(0),
                chapters: self.chapters.clone(),
                audio: match (&self.audio, &self.aenc) {
                    (Some(a), Some(enc)) => Some((enc.sample_entry(), a.sr, enc.priming())),
                    _ => None,
                },
                alt_audio: self
                    .alts
                    .iter()
                    .map(|a| crate::hls_out::HlsAudioSetup {
                        entry: a.enc.sample_entry(),
                        sample_rate: a.audio.sr,
                        priming: a.enc.priming(),
                        name: a.name.clone(),
                        language: a.language.clone(),
                        default: a.default,
                    })
                    .collect(),
                subtitles: std::mem::take(&mut self.subtitles),
                ladder: self
                    .ladder
                    .iter()
                    .map(|r| crate::hls_out::HlsVariantSetup {
                        width: r.w,
                        height: r.h,
                        video: r.venc.sample_entry(),
                        video_delay: r.venc.media_start().unwrap_or(0),
                    })
                    .collect(),
            })?);
            return Ok(());
        }
        if self.settings.format == Format::Mpeg2 {
            let audio = match (&self.audio, &self.aenc) {
                (None, _) => None,
                (Some(a), Some(enc)) => {
                    let SampleEntry { codec: CodecConfig::Aac(cfg), .. } = enc.sample_entry() else {
                        return Err(ExportError::Encode("internal: MPEG-2 transport streams carry AAC".into()));
                    };
                    let header = crate::aac_out::AdtsHeader::from_asc(&cfg.asc)?;
                    Some(MpegAudio::Aac { header, sample_rate: a.sr, priming: enc.priming() })
                }
                (Some(a), None) if self.settings.audio_codec() == AudioCodec::Ac3 => {
                    let enc = cfa4_ac3::Encoder::new(a.sr, a.channels, self.settings.audio.bitrate_kbps)
                        .map_err(|e| ExportError::Unsupported(format!("AC-3: {e}")))?;
                    Some(MpegAudio::Ac3(Box::new(enc)))
                }
                (Some(a), None) if self.settings.audio_codec() == AudioCodec::Mp2 => Some(MpegAudio::mp2(a.sr, a.channels, self.settings.audio.bitrate_kbps)?),
                (Some(a), None) => Some(MpegAudio::Lpcm { sample_rate: a.sr, channels: a.channels as u32, bits: self.lpcm_bits() }),
            };
            let audio_bps = match (&self.audio, &self.aenc) {
                (Some(_), Some(_)) => u64::from(self.settings.audio.bitrate_kbps) * 1000,
                (Some(_), None) if self.settings.audio_codec() == AudioCodec::Ac3 => u64::from(self.settings.audio.bitrate_kbps) * 1000,
                (Some(a), None) if self.settings.audio_codec() == AudioCodec::Mp2 => {
                    u64::from(crate::settings::mp2_bitrate_kbps(a.sr, a.channels, self.settings.audio.bitrate_kbps)) * 1000
                }
                (Some(a), None) => u64::from(a.sr) * a.channels as u64 * u64::from(self.lpcm_bits()),
                _ => 0,
            };
            let peak = self.settings.max_bitrate_kbps.unwrap_or(self.settings.bitrate_kbps);
            let dvd = if crate::Mpeg2Container::of(&self.settings) == crate::Mpeg2Container::Dvd {
                let chapters: Vec<u64> = self.chapters.iter().map(|c| c.start_100ns * 9 / 1000).collect();
                let channels = self.audio.as_ref().map_or(0, |a| a.channels);
                Some(crate::mpeg_out::dvd_spec(&self.settings, self.pipe.w, self.pipe.h, self.pipe.rate, audio.as_ref(), channels, &chapters)?)
            } else {
                None
            };
            let bd = if crate::Mpeg2Container::of(&self.settings) == crate::Mpeg2Container::Bdmv {
                let chapters: Vec<u64> = self.chapters.iter().map(|c| c.start_100ns * 9 / 1000).collect();
                let channels = self.audio.as_ref().map_or(0, |a| a.channels);
                Some(crate::mpeg_out::bd_spec(&self.settings, self.pipe.w, self.pipe.h, self.pipe.rate, audio.as_ref(), channels, &chapters)?)
            } else {
                None
            };
            // the multiplex: the video peak and a tenth more (a Blu-ray clip stays within 48 Mbit/s)
            let mux_rate = if bd.is_some() { (u64::from(peak) * 1000 + audio_bps) * 11 / 10 } else { crate::mpeg_out::mux_rate(peak, audio_bps) };
            let mut mpeg = MpegMux::new(&self.settings, self.pipe.rate, audio, mux_rate, dvd, bd, self.venc.mpeg_video())?;
            mpeg.write_subtitles(&self.dvd_subtitles)?;
            mpeg.write_bd_subtitles(&self.bd_subtitles)?;
            self.mpeg = Some(mpeg);
            return Ok(());
        }
        if self.settings.format.is_mxf() {
            let q = self.project.sequence(self.seq).ok_or(ExportError::NoSequence)?;
            // start timecode of the first exported frame, at the output rate
            let seq_rate = q.settings.frame_rate;
            let start = self.pipe.rate.frame_at(seq_rate.tick_of(q.start_timecode)) + self.f0;
            let name = self.project.item(self.seq).map(|i| i.name.clone()).unwrap_or_default();
            self.mxf = Some(MxfMux::new(MxfSetup {
                settings: &self.settings,
                name,
                width: self.pipe.w,
                height: self.pipe.h,
                rate: self.pipe.rate,
                audio: self.audio.as_ref().map(|a| (a.sr, a.channels)),
                timecode: (start, q.settings.drop_frame),
                mpeg: self.venc.mpeg_video(),
                captions: self.captions.clone(),
                as11_parts: self.as11_parts.clone(),
            })?);
            return Ok(());
        }
        let file = Out::create(&self.settings)?;
        let mut opts = WriterOptions::new(self.brand);
        opts.metadata = self.settings.metadata.udta();
        opts.chapters = self.chapters.clone();
        opts.cover = crate::cover::load(&self.settings.metadata)?;
        let mut mux = Mp4Writer::new(file, opts).map_err(|e| ExportError::Io(e.to_string()))?;
        let mut vcfg = TrackConfig::new(self.venc.sample_entry(), self.venc.timescale());
        vcfg.media_start = self.venc.media_start();
        vcfg.encryption = cenc_config(&self.settings)?;
        self.vt = mux.add_track(vcfg).map_err(|e| ExportError::Io(e.to_string()))?;
        self.at = match (&self.audio, &self.aenc) {
            (None, _) => None,
            (Some(a), Some(enc)) => {
                let mut c = TrackConfig::new(enc.sample_entry(), a.sr);
                c.media_start = Some(enc.priming() as i64);
                c.encryption = cenc_config(&self.settings)?;
                Some(mux.add_track(c).map_err(|e| ExportError::Io(e.to_string()))?)
            }
            (Some(a), None) => {
                let f = self.settings.audio.sample_format();
                let pcm = PcmConfig {
                    bits: f.bits() as _,
                    float: f.is_float(),
                    big_endian: false,
                    signed: true,
                    channels: a.channels as _,
                    sample_rate: a.sr as f64,
                };
                Some(mux.add_track(TrackConfig::new(SampleEntry::pcm(pcm), a.sr)).map_err(|e| ExportError::Io(e.to_string()))?)
            }
        };
        // QuickTime and iOS read only a chapter track, not `chpl`
        if !self.chapters.is_empty() {
            mux.add_chapter_track(self.vt, &self.chapters).map_err(|e| ExportError::Io(e.to_string()))?;
        }
        self.mux = Some(mux);
        Ok(())
    }

    /// Render, encode and mux the next batch (or finish the file).
    pub fn step(&mut self, sources: &dyn SourceProvider, progress: &Progress) -> Result<Step> {
        progress.wait_while_paused();
        if progress.cancel.load(Ordering::Relaxed) {
            self.ahead = None;
            return Err(ExportError::Cancelled);
        }
        let _ = cfa4_media::pending::take();
        if !self.measured {
            if !self.settings.part_of_batch {
                progress.set_status("Measuring loudness");
            }
            let a = self.audio.as_mut().ok_or_else(|| ExportError::Encode("internal: the audio pipeline was not created".into()))?;
            let settings = &self.settings;
            timed(Stage::Loudness, || a.measure(settings, sources, &|| progress.cancel.load(Ordering::Relaxed)))?;
            for alt in &mut self.alts {
                timed(Stage::Loudness, || alt.audio.measure(settings, sources, &|| progress.cancel.load(Ordering::Relaxed)))?;
            }
            if cfa4_media::pending::take() {
                return Ok(Step::Pending);
            }
            let a = self.audio.as_ref().ok_or_else(|| ExportError::Encode("internal: the audio pipeline was not created".into()))?;
            *progress.loudness.lock().unwrap_or_else(|e| e.into_inner()) = a.loudness;
            self.measured = true;
            if !self.settings.part_of_batch {
                progress.set_status(format!("Exporting {} frames ({})", self.frames(), self.settings.format.label()));
            }
            return Ok(Step::Progress);
        }
        if self.next < self.f1 {
            return self.step_batch(sources, progress);
        }
        self.ahead = None;
        if self.first_pass {
            // end of the analysis pass: encode for real with its statistics
            let _ = self.venc.flush()?;
            let stats = self.venc.pass_stats().ok_or_else(|| ExportError::Encode("two-pass statistics missing".into()))?;
            self.settings.h264_pass = H264Pass::Second(stats);
            // the same request as the analysis pass's: a hardware encoder declines it again, already reported
            self.venc = make_venc(&self.settings, self.pipe.w, self.pipe.h, self.pipe.rate)?.0;
            self.first_pass = false;
            self.next = self.f0;
            return Ok(Step::Progress);
        }
        let finishing = web_time::Instant::now();
        let mixed = self.audio.as_mut().and_then(|a| a.rest(sources));
        let alt_rest: Vec<Option<Vec<Vec<f32>>>> = self.alts.iter_mut().map(|a| a.audio.rest(sources)).collect();
        if cfa4_media::pending::take() {
            return Ok(Step::Pending);
        }
        if !self.mux_open() {
            self.open_mux()?;
        }
        let mut tail = std::mem::take(&mut self.queued);
        tail.extend(self.venc.flush()?);
        for r in &mut self.ladder {
            let last = r.venc.flush()?;
            r.queued.extend(last);
        }
        self.write_video(tail)?;
        self.write_audio(mixed)?;
        if let (Some(m), Some(a)) = (self.hls.as_mut(), self.aenc.as_mut()) {
            m.write_audio(0, a.flush_timed()?)?;
        }
        for (i, rest) in alt_rest.into_iter().enumerate() {
            self.write_alt_audio(i, rest)?;
            if let (Some(m), Some(alt)) = (self.hls.as_mut(), self.alts.get_mut(i)) {
                m.write_audio(i + 1, alt.enc.flush_timed()?)?;
            }
        }
        if let (Some(m), Some(a)) = (self.mpeg.as_mut(), self.aenc.as_mut()) {
            m.write_aac(a.flush()?, a.frame_size())?;
        }
        if let Some(m) = self.mpeg.as_mut() {
            m.flush_ac3()?;
        }
        if let (Some(at), Some(a)) = (self.at, self.aenc.as_mut()) {
            let mux = self.mux.as_mut().ok_or_else(|| ExportError::Encode("internal: the container writer was not created".into()))?;
            for (au, duration) in a.flush_timed()? {
                mux.write_sample(at, WriteSample { data: &au, duration, composition_offset: 0, is_sync: true }).map_err(|e| ExportError::Io(e.to_string()))?;
            }
            if let Some(entry) = a.final_sample_entry() {
                mux.set_sample_entry(at, entry).map_err(|e| ExportError::Io(e.to_string()))?;
            }
        }
        let cancelled = || progress.cancel.load(Ordering::Relaxed);
        let dcp = match (self.imf.take(), self.dvraw.take()) {
            (Some(m), _) => Some(m.finish(&self.settings)?),
            (None, Some(m)) => Some((m.finish(&self.settings)?, Vec::new())),
            (None, None) => self.dcp.take().map(|m| m.finish(&self.settings, &cancelled)).transpose()?,
        };
        let (bytes, extra_files) = match (self.mxf.take(), self.webm.take(), self.hls.take(), self.mpeg.take()) {
            _ if dcp.is_some() => dcp.unwrap_or_default(),
            (Some(m), _, _, _) => m.finish(&self.settings)?,
            (None, Some(m), _, _) => (m.finish(&self.settings)?, Vec::new()),
            (None, None, Some(m), _) => m.finish()?,
            (None, None, None, Some(m)) => (m.finish(&self.settings)?, Vec::new()),
            (None, None, None, None) => {
                let mux = self.mux.take().ok_or_else(|| ExportError::Encode("internal: the container writer was not created".into()))?;
                // Upload services and progressive players need the MP4 metadata before media.
                // The muxer relocates data in bounded chunks and adjusts every sample offset.
                let w = if self.brand == Brand::Mp4 { mux.finish_faststart() } else { mux.finish() }.map_err(|e| ExportError::Io(e.to_string()))?;
                (w.finish(&self.settings)?, Vec::new())
            }
        };
        note_stage(Stage::Finish, finishing.elapsed());
        // Password-encrypted export: the finished files become `<name>.cfa4enc`, the plain ones are removed.
        let (final_path, bytes, extra_files) = match self.settings.encryption.as_ref() {
            None => (self.settings.path.clone(), bytes, extra_files),
            Some(enc) => {
                let (p, size) = crate::encrypted::encrypt_file(std::path::Path::new(&self.settings.path), enc)?;
                let mut extras = Vec::with_capacity(extra_files.len());
                for f in &extra_files {
                    extras.push(crate::encrypted::encrypt_file(std::path::Path::new(f), enc)?.0.to_string_lossy().into_owned());
                }
                (p.to_string_lossy().into_owned(), size, extras)
            }
        };
        let secs = self.t0.elapsed().as_secs_f64();
        let nframes = self.frames();
        if !self.settings.part_of_batch {
            progress.finished.store(true, Ordering::Relaxed);
            progress.set_status(format!("Done in {secs:.1}s"));
        }
        // an image sequence writes numbered stills, never `settings.path` itself: report its first
        // still, the name `file.import` and `probe --image-sequence` take for the sequence (#4009)
        let final_path = if self.settings.format.is_image_sequence() && nframes > 0 && self.settings.encryption.is_none() {
            crate::image_sequence_path(&self.settings.path, 0, nframes)
        } else {
            final_path
        };
        Ok(Step::Done(Report {
            path: final_path,
            frames: nframes,
            seconds: secs,
            bytes,
            render_fps: nframes as f64 / secs.max(1e-6),
            extra_files,
            encoder: Some(self.venc.hardware().unwrap_or("software").to_string()),
            warnings: std::mem::take(&mut self.warnings),
        }))
    }

    /// Encode (and mux) the batch starting at `self.next`, rendering the one after it meanwhile.
    fn step_batch(&mut self, sources: &dyn SourceProvider, progress: &Progress) -> Result<Step> {
        let prepare = self.venc.prepare_ahead();
        let f0 = self.f0;
        let (f, frames) = match self.ahead.take() {
            Some(a) if a.first == self.next => (a.first, a.frames),
            _ => {
                let (f, end) = (self.next, self.next.saturating_add(self.batch_len()).min(self.f1));
                let pipe = &self.pipe;
                match timed(Stage::Render, || render_batch(pipe, f, end, sources, prepare.as_ref(), f0)) {
                    Some(frames) => (f, frames),
                    None => return Ok(Step::Pending),
                }
            }
        };
        let end = f.saturating_add(i64::try_from(frames.len()).unwrap_or(0));
        if end <= f {
            return Err(ExportError::Encode("internal: an empty batch was rendered".into()));
        }
        // the batch after this one, when the pool can render it while this one is encoded
        let plan =
            (end < self.f1 && self.overlapping() && !progress.cancel.load(Ordering::Relaxed)).then(|| (end, end.saturating_add(self.batch_len()).min(self.f1)));
        let Some((a, b)) = plan else {
            return match self.encode_batch(f, frames, sources)? {
                Encoded::Pending => Ok(Step::Pending),
                Encoded::Done => {
                    progress.done.fetch_add((end - f) as u64, Ordering::Relaxed);
                    self.next = end;
                    Ok(Step::Progress)
                }
            };
        };
        let pipe = self.pipe.clone();
        let mut slot: Option<std::thread::Result<Option<Vec<Frame>>>> = None;
        let mut encode_done: Option<web_time::Instant> = None;
        let encoded = rayon::in_place_scope(|s| {
            s.spawn(|_| {
                slot = Some(catch_unwind(AssertUnwindSafe(|| timed(Stage::Render, || render_batch(&pipe, a, b, sources, prepare.as_ref(), f0)))));
            });
            let r = self.encode_batch(f, frames, sources);
            encode_done = Some(web_time::Instant::now());
            r
        });
        // the scope returned only now: what is left since the encoding ended is waiting for the render
        if let Some(t) = encode_done {
            note_stage(Stage::Wait, t.elapsed());
        }
        match encoded? {
            Encoded::Pending => Ok(Step::Pending),
            Encoded::Done => {
                self.overlapped_steps += 1;
                progress.done.fetch_add((end - f) as u64, Ordering::Relaxed);
                self.next = end;
                match slot {
                    Some(Ok(Some(frames))) => self.ahead = Some(Ahead { first: a, frames }),
                    // a source was not ready: the next step renders this batch again
                    Some(Ok(None)) | None => {}
                    Some(Err(_)) => return Err(ExportError::Encode("internal error while rendering a frame (the panic was logged by the panic hook)".into())),
                }
                Ok(Step::Progress)
            }
        }
    }

    /// Encode the rendered frames `f..` (the analysis pass of a two-pass export only encodes), mux
    /// them with their audio, and drop each frame as soon as it is encoded.
    fn encode_batch(&mut self, f: i64, frames: Vec<Frame>, sources: &dyn SourceProvider) -> Result<Encoded> {
        if self.first_pass {
            for (k, frame) in frames.into_iter().enumerate() {
                timed(Stage::Encode, || self.encode(std::slice::from_ref(&frame), f + k as i64))?;
            }
            return Ok(Encoded::Done);
        }
        let end = f.saturating_add(i64::try_from(frames.len()).unwrap_or(0));
        // the audio of every interleave group that ends in this batch, mixed before encoding so a
        // pending source stops the step before any frame of the batch is encoded (the audio position has
        // already moved though: known web issue, see the module docs)
        let cuts: Vec<i64> = (f + 1..=end).filter(|&g| (g - self.f0) % INTERLEAVE == 0).collect();
        let mut mixed = Vec::with_capacity(cuts.len());
        let mut alt_mixed: Vec<Vec<Option<Vec<Vec<f32>>>>> = self.alts.iter().map(|_| Vec::with_capacity(cuts.len())).collect();
        if let Some(sr) = self.audio.as_ref().map(|a| a.sr) {
            let t = web_time::Instant::now();
            for &g in &cuts {
                let until = self.sample_at_frame(g, sr);
                mixed.push(self.audio.as_mut().and_then(|a| a.pull(until, sources)));
                for (alt, out) in self.alts.iter_mut().zip(alt_mixed.iter_mut()) {
                    out.push(alt.audio.pull(until, sources));
                }
            }
            note_stage(Stage::Audio, t.elapsed());
        }
        // taken right here, on the thread that pulled, before other work can touch the flag
        if cfa4_media::pending::take() {
            return Ok(Encoded::Pending);
        }
        let mut mixed = mixed.into_iter();
        let mut alt_mixed: Vec<_> = alt_mixed.into_iter().map(Vec::into_iter).collect();
        for (k, frame) in frames.into_iter().enumerate() {
            let fi = f + k as i64;
            let packets = timed(Stage::Encode, || self.encode(std::slice::from_ref(&frame), fi))?;
            self.queued.extend(packets);
            if cuts.contains(&(fi + 1)) {
                timed(Stage::Mux, || -> Result<()> {
                    if !self.mux_open() {
                        self.open_mux()?;
                    }
                    let packets = std::mem::take(&mut self.queued);
                    self.write_video(packets)
                })?;
                let pcm = mixed.next().flatten();
                timed(Stage::Audio, || self.write_audio(pcm))?;
                for (i, it) in alt_mixed.iter_mut().enumerate() {
                    let pcm = it.next().flatten();
                    timed(Stage::Audio, || self.write_alt_audio(i, pcm))?;
                }
            }
        }
        Ok(Encoded::Done)
    }

    fn encode(&mut self, frames: &[(Vec<u8>, Vec<f32>)], f: i64) -> Result<Vec<EncodedPacket>> {
        let mut packets = Vec::new();
        let n = self.pipe.pictures_per_frame() as u64;
        for (k, (rgba, hdr)) in frames.iter().enumerate() {
            // a stereoscopic DCP: the left eye's picture, then the right one's (ST 429-10)
            for (e, (rgba, hdr)) in pictures(&self.pipe, rgba, hdr).into_iter().enumerate() {
                let fr = EncoderFrame {
                    width: self.pipe.w,
                    height: self.pipe.h,
                    rgba,
                    hdr: self.pipe.float_out().then_some(hdr),
                    index: ((f - self.f0) as u64 + k as u64) * n + e as u64,
                };
                packets.extend(self.venc.encode(&fr)?);
                // the smaller renditions of an HLS ladder, scaled down from the same picture
                if !self.ladder.is_empty() {
                    let (w, h, index) = (self.pipe.w as usize, self.pipe.h as usize, fr.index);
                    self.ladder.par_iter_mut().try_for_each(|r| -> Result<()> {
                        let small = crate::pipeline::downscale_rgba8(rgba, w, h, r.w as usize, r.h as usize);
                        let sf = EncoderFrame { width: r.w, height: r.h, rgba: &small, hdr: None, index };
                        let p = r.venc.encode(&sf)?;
                        r.queued.extend(p);
                        Ok(())
                    })?;
                }
            }
        }
        Ok(packets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    /// A factory that answers as it is told, so the walk can be exercised without a driver.
    fn factory(answer: fn(Format, u32, u32, FrameRate, &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>>) -> EncoderFactory {
        answer
    }

    fn never(_: Format, _: u32, _: u32, _: FrameRate, _: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
        None
    }

    fn fails(_: Format, _: u32, _: u32, _: FrameRate, _: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
        Some(Err(ExportError::Unsupported("the driver said no".into())))
    }

    fn fails_other(_: Format, _: u32, _: u32, _: FrameRate, _: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
        Some(Err(ExportError::Unsupported("the other driver said no".into())))
    }

    fn takes(_: Format, _: u32, _: u32, _: FrameRate, _: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
        Some(Ok(Box::new(Dummy)))
    }

    /// An encoder that writes nothing; the walk only needs something that can be handed back.
    struct Dummy;

    impl VideoEncoder for Dummy {
        fn sample_entry(&self) -> SampleEntry {
            SampleEntry::avc(cfa4_isobmff::AvcConfig::default(), 0, 0)
        }
        fn timescale(&self) -> u32 {
            1
        }
        fn encode(&mut self, _frame: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
            Ok(Vec::new())
        }
        fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
            Ok(Vec::new())
        }
    }

    /// The error of a walk that took no encoder. `Box<dyn VideoEncoder>` is not `Debug`, so this
    /// is not `expect_err`.
    fn error_of(r: Result<Box<dyn VideoEncoder>>) -> ExportError {
        match r {
            Ok(_) => panic!("the walk took an encoder"),
            Err(e) => e,
        }
    }

    /// A factory that *fails* must not stop the walk: the next factory may be the one that can
    /// take the export. For H.264 that is CFA4's own encoder, and for H.265 it is a second
    /// hardware encoder, because there is no software H.265 encoder at all.
    #[test]
    fn a_failing_factory_does_not_stop_the_walk() {
        let s = ExportSettings { format: Format::Hevc, ..Default::default() };
        // the failing factory is asked first, the one that takes it second
        let taken = pick_encoder(&[factory(fails), factory(takes)], Format::Hevc, 64, 64, FrameRate::FPS_24, &s);
        assert!(taken.is_ok(), "the second factory takes it");
    }

    /// Nothing took the export: the first failure is what the user is told, and a factory that
    /// merely declined is not a failure.
    #[test]
    fn the_first_failure_is_reported_when_nothing_takes_the_export() {
        let s = ExportSettings { format: Format::Hevc, ..Default::default() };
        let e = error_of(pick_encoder(&[factory(fails), factory(fails_other)], Format::Hevc, 64, 64, FrameRate::FPS_24, &s));
        assert!(e.to_string().contains("the driver said no"), "{e}");
        assert!(!e.to_string().contains("the other driver said no"), "the first failure is the one reported: {e}");
        // a factory that declined is not a failure: the message is the "not available" one
        let e = error_of(pick_encoder(&[factory(never), factory(never)], Format::Hevc, 64, 64, FrameRate::FPS_24, &s));
        assert!(e.to_string().contains("encoder not available yet"), "{e}");
    }

    #[test]
    fn frame_bytes_by_format() {
        assert_eq!(frame_bytes(1920, 1080, false, false), 1920 * 1080 * 4);
        assert_eq!(frame_bytes(3840, 2160, true, false), 3840 * 2160 * 12);
        assert_eq!(frame_bytes(3840, 2160, false, true), 3840 * 2160 * 16);
        assert_eq!(frame_bytes(u32::MAX, u32::MAX, true, false), u64::MAX, "saturates");
        assert_eq!(frame_bytes(0, 1080, false, false), 0);
    }

    #[test]
    fn the_overlap_batch_fits_the_memory_budget() {
        let budget = IN_FLIGHT_BUDGET;
        // 1080p keeps the full 16 frames, 4K SDR (33 MB a frame) 8 + 8 in flight (2 x 8 x 33 MB = 512 MiB)
        assert_eq!(overlap_batch(16, frame_bytes(1920, 1080, false, false), budget), 16);
        assert_eq!(overlap_batch(16, frame_bytes(3840, 2160, false, false), budget), 8);
        // 4K HDR (100 MB a frame): 256 MiB per batch is 2 frames, not 16
        let hdr4k = frame_bytes(3840, 2160, true, false);
        let n = overlap_batch(16, hdr4k, budget);
        assert_eq!(n, 2);
        assert!(2 * n as u64 * hdr4k <= budget);
        // 8K HDR: one frame at a time, even though two do not fit (never fewer than one)
        assert_eq!(overlap_batch(16, frame_bytes(7680, 4320, true, false), budget), 1);
        // a smaller batch (web: 1) is never raised, a degenerate one is one frame
        assert_eq!(overlap_batch(1, 4, budget), 1);
        assert_eq!(overlap_batch(0, 4, budget), 1);
        assert_eq!(overlap_batch(-3, 4, budget), 1);
        assert_eq!(overlap_batch(8, 0, budget), 8, "no division by zero");
        assert_eq!(overlap_batch(8, u64::MAX, budget), 1);
        assert_eq!(overlap_batch(8, 100 * MIB, 0), 1);
        // two batches in flight never exceed the budget unless a single frame alone does
        for batch in 1..=16 {
            for fb in [MIB, 8 * MIB, 33 * MIB, 100 * MIB, 400 * MIB, 700 * MIB] {
                let n = overlap_batch(batch, fb, budget) as u64;
                assert!(n >= 1 && n <= batch as u64);
                assert!(n == 1 || 2 * n * fb <= budget, "batch {batch}, frame {fb}: {n}");
            }
        }
    }
}
