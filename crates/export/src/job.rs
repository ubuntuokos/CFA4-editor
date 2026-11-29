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
use crate::hls_out::{HlsAudio, HlsMux, HlsSetup, HlsSubtitle, HlsVideo};
use crate::imf_out::{ImfMux, ImfSetup};
use crate::mpeg_out::{MpegAudio, MpegMux};
use crate::mxf_out::{MxfMux, MxfSetup};
use crate::pipeline::Pipeline;
use crate::settings::{AudioCodec, BitrateMode};
use crate::webm_out::{WebmMux, WebmSetup};
use crate::{
    AudioEncoder, ColorSignal, EncodedPacket, EncoderFrame, ExportError, ExportSettings, Format, H264Pass, Out, PrepareAhead, Progress, Report, Result, Stage,
    VideoEncoder, audio_factories, export_chapters, export_range, frame_span, note_stage, timed, video_factories,
};

/// Output frames per interleaved group: the video packets of these frames, then the audio up to
/// their end, form one chunk of each track. Fixed (not the batch size, which follows the core
/// count) so the file layout is the same on every machine.
pub const INTERLEAVE: i64 = 16;

/// Most bytes of rendered frames an overlapped export keeps in flight (the batch being encoded and
/// the one being rendered), see [`overlap_batch`].
pub const IN_FLIGHT_BUDGET: u64 = 1 << 29;

/// One rendered picture: straight RGBA8, or for HDR exports the encoded R'G'B' floats.
/// One output picture: straight sRGB RGBA8 and/or R'G'B' floats ([`Pipeline::frame`]).
type Picture = (Vec<u8>, Vec<f32>);

/// One rendered frame: the picture at the output size, then at each HLS ladder rung's size
/// ([`Pipeline::frames`]; only the first for every other export).
type Frame = Vec<Picture>;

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
    matches!(format, Format::ProRes | Format::DnxHr | Format::Apv | Format::Cineform | Format::MxfOp1a | Format::MxfOpAtom | Format::Dcp)
}

/// Frames per batch when two batches are in flight: `batch` (what a sequential export would use),
/// lowered so that `2 * frames * frame_bytes` stays within `budget`, but never below one frame.
pub(crate) fn overlap_batch(batch: i64, frame_bytes: u64, budget: u64) -> i64 {
    let want = u64::try_from(batch.max(1)).unwrap_or(1);
    let fit = (budget / 2) / frame_bytes.max(1);
    i64::try_from(fit.min(want)).unwrap_or(1).max(1)
}

/// A smaller picture of an HLS ladder: its size, encoder and packets not muxed yet.
struct Rung {
    w: u32,
    h: u32,
    venc: Box<dyn VideoEncoder>,
    queued: Vec<EncodedPacket>,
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
fn render_batch(pipe: &Pipeline, f: i64, end: i64, sources: &dyn SourceProvider, prepare: Option<&PrepareAhead>, f0: i64) -> Option<Vec<Frame>> {
    let pending = AtomicBool::new(false);
    let frames: Vec<Frame> = (f..end)
        .into_par_iter()
        .map(|fi| {
            let frame = pipe.frames(fi, sources);
            if cfa4_media::pending::take() {
                pending.store(true, Ordering::Relaxed);
            }
            if let Some(prepare) = prepare {
                let index = u64::try_from(fi - f0).unwrap_or(u64::MAX);
                if let Some((rgba, hdr)) = frame.first() {
                    prepare(&EncoderFrame { width: pipe.w, height: pipe.h, rgba, hdr: pipe.float_out().then_some(hdr.as_slice()), index });
                }
            }
            frame
        })
        .collect();
    (!pending.load(Ordering::Relaxed)).then_some(frames)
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
        Format::Dcp | Format::Imf => settings.dcp_subtitles,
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

/// The shown (eye on) caption tracks of `seq` inside `range` as HLS subtitle renditions, timed
/// from the first exported frame (`ExportSettings::hls_subtitles`); tracks without a cue in the
/// range are left out.
fn export_subtitles(project: &Project, seq: ItemId, settings: &ExportSettings, range: TimeRange) -> Vec<HlsSubtitle> {
    if settings.format != Format::Hls || !settings.hls_subtitles {
        return Vec::new();
    }
    let Some(sequence) = project.sequence(seq) else { return Vec::new() };
    sequence
        .caption_tracks
        .iter()
        .filter(|t| t.enabled)
        .filter_map(|t| {
            let mut doc = cfa4_captions::document_from_track(t, range.start);
            doc.cues.retain_mut(|cue| {
                cue.end = cue.end.min(range.duration);
                cue.start < cue.end
            });
            (!doc.cues.is_empty()).then(|| HlsSubtitle { name: t.name.clone(), language: t.language.clone(), doc })
        })
        .collect()
}

/// A further sound of an HLS export ([`ExportSettings::hls_audio_renditions`]): the mix of some
/// tracks and its own AAC encoder.
struct AltAudio {
    out: AudioOut,
    enc: Box<dyn AudioEncoder>,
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
    /// The smaller pictures of an HLS ladder, each with its own encoder ([`Pipeline::rungs`]).
    rungs: Vec<Rung>,
    aenc: Option<Box<dyn AudioEncoder>>,
    audio: Option<AudioOut>,
    /// Further sounds of an HLS export, mixed and encoded alongside `audio`.
    alt_audio: Vec<AltAudio>,
    /// The loudness pass ran (or is not needed).
    measured: bool,
    /// The first pass of a two-pass encode is running.
    first_pass: bool,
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
    seq: ItemId,
    project: Arc<Project>,
    /// Chapters of MP4, MOV, HLS and WebM output ([`export_chapters`]).
    chapters: Vec<cfa4_isobmff::Chapter>,
    /// Subtitle renditions of an HLS export ([`export_subtitles`]), handed to the muxer.
    subtitles: Vec<HlsSubtitle>,
    /// MXF OP1a closed captions (ANC data) or DCP subtitles, timed from the first exported frame.
    captions: Option<cfa4_captions::Document>,
    /// AS-11 programme parts of an MXF OP1a export from the sequence's segmentation markers
    /// ([`crate::export_as11_parts`]).
    as11_parts: Vec<(i64, i64)>,
    vt: usize,
    at: Option<usize>,
    t0: web_time::Instant,
}

/// Whether [`Exporter`] handles a format.
pub fn stepped(format: Format) -> bool {
    matches!(
        format,
        Format::H264
            | Format::Hevc
            | Format::Av1
            | Format::WebM
            | Format::Hls
            | Format::ProRes
            | Format::DnxHr
            | Format::Apv
            | Format::Cineform
            | Format::Mjpeg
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
    working_hdr && !sdr && matches!(format, Format::H264 | Format::Hevc | Format::Av1 | Format::ProRes | Format::DnxHr | Format::Apv | Format::Cineform)
}

fn make_venc(settings: &ExportSettings, w: u32, h: u32, rate: FrameRate) -> Result<Box<dyn VideoEncoder>> {
    video_factories()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find_map(|fac| fac(settings.video_format(), w, h, rate, settings))
        .ok_or_else(|| ExportError::Unsupported(format!("{} encoder not available yet", settings.video_format().label())))?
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
        } else {
            settings
        };
        settings.validate()?;
        // HDR sequences export HDR (H.264 / H.265 Main 10 / AV1 / ProRes / DNxHR / APV / CineForm) unless SDR is asked for
        let pipe = q.settings.color;
        let hdr_out = hdr_output(pipe.working.is_hdr(), settings.sdr, settings.video_format());
        let mut settings = settings.clone();
        settings.signal = match (hdr_out, pipe.working) {
            (true, cfa4_color::WorkingSpace::Rec2100Pq) => ColorSignal::PQ,
            (true, _) => ColorSignal::HLG,
            _ => ColorSignal::default(),
        };
        // an HLS ladder renders its tallest rung and downscales the others from it
        let ladder = match settings.format {
            Format::Hls => {
                let r = settings.resolve(q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
                let mut ladder = crate::hls_out::hls_rungs(&settings.hls_ladder, r.width, r.height);
                for rung in ladder.iter_mut().filter(|rung| rung.bitrate_kbps == 0) {
                    rung.bitrate_kbps = crate::hls_out::hls_rung_kbps(rung.height, r.rate);
                }
                ladder
            }
            _ => Vec::new(),
        };
        if let Some(top) = ladder.first() {
            settings.frame_size = Some((top.width, top.height));
            settings.bitrate_kbps = top.bitrate_kbps;
            settings.max_bitrate_kbps = None;
            settings.adaptive_bitrate = None;
            settings.fixed_gop = true;
        }
        // bake the derived bitrate / keyframe values in for the encoder factories
        let r = settings.resolve(q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
        settings.bitrate_kbps = r.target_kbps;
        settings.max_bitrate_kbps = Some(r.max_kbps);
        settings.keyframe_distance = Some(r.keyint);
        settings.adaptive_bitrate = None;
        let two_pass = settings.video_format() == Format::H264 && settings.bitrate_mode == BitrateMode::Vbr2Pass;
        settings.h264_pass = if two_pass { H264Pass::First } else { H264Pass::Single };
        let range = export_range(&project, seq, &settings)?;
        let pipe = Arc::new(
            Pipeline::new(project.clone(), seq, &settings, hdr_out)?
                .with_deep_sdr(deep_sdr_output(settings.video_format()))
                .with_rungs(ladder.iter().skip(1).map(|r| (r.width, r.height)).collect()),
        );
        let (f0, f1) = frame_span(pipe.rate, range);
        let nframes = (f1 - f0) as u64;
        if !settings.part_of_batch {
            progress.total.store(nframes * if two_pass { 2 } else { 1 }, Ordering::Relaxed);
            progress.set_status(format!("Exporting {} frames ({})", nframes, settings.format.label()));
        }
        let venc = make_venc(&settings, pipe.w, pipe.h, pipe.rate)?;
        let rungs = ladder
            .iter()
            .skip(1)
            .zip(&pipe.rungs)
            .map(|(r, &(w, h))| {
                let rs = ExportSettings { bitrate_kbps: r.bitrate_kbps, max_bitrate_kbps: None, ..settings.clone() };
                Ok(Rung { w, h, venc: make_venc(&rs, w, h, pipe.rate)?, queued: Vec::new() })
            })
            .collect::<Result<Vec<Rung>>>()?;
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
        let mut alt_audio = Vec::new();
        if settings.format == Format::Hls && audio.is_some() {
            for r in &settings.hls_audio_renditions {
                let out = AudioOut::with_tracks(project.clone(), seq, &settings, range, &r.tracks)
                    .map_err(|e| ExportError::Unsupported(format!("HLS audio rendition \"{}\": {e}", r.name.trim())))?;
                let found =
                    audio_factories().read().unwrap_or_else(|e| e.into_inner()).iter().find_map(|f| f(settings.format, out.sr, out.channels as u32, &settings));
                let enc = found.ok_or_else(|| ExportError::Unsupported("AAC encoder not available".into()))??;
                alt_audio.push(AltAudio { out, enc });
            }
        }
        let measured = !settings.effects.loudness.enabled || audio.is_none();
        let captions = export_captions(&project, seq, &settings, range);
        let as11_parts = crate::export_as11_parts(&project, seq, &settings, range, pipe.rate);
        if matches!(settings.format, Format::Dcp | Format::Imf) && settings.dcp_subtitles && captions.is_none() {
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
            rungs,
            aenc,
            audio,
            alt_audio,
            measured,
            first_pass: two_pass,
            queued: Vec::new(),
            mux: None,
            mxf: None,
            webm: None,
            hls: None,
            mpeg: None,
            dcp: None,
            imf: None,
            seq,
            project: project.clone(),
            chapters: export_chapters(&project, seq, &settings, range),
            subtitles: export_subtitles(&project, seq, &settings, range),
            captions,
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
        let (hdr, deep) = (self.pipe.hdr_out, self.pipe.deep_sdr);
        let bytes = self.pipe.rungs.iter().fold(frame_bytes(self.pipe.w, self.pipe.h, hdr, deep), |b, &(w, h)| b.saturating_add(frame_bytes(w, h, hdr, deep)));
        if self.overlapping() { overlap_batch(batch, bytes, self.budget) } else { batch }
    }

    fn sample_at_frame(&self, f: i64, sr: u32) -> i64 {
        self.pipe.rate.tick_of(f).to_units_floor(sr as i64)
    }

    /// Whether the container writer exists (it is created after the first group is encoded).
    fn mux_open(&self) -> bool {
        self.mux.is_some() || self.mxf.is_some() || self.webm.is_some() || self.hls.is_some() || self.mpeg.is_some() || self.dcp.is_some() || self.imf.is_some()
    }

    /// Sound `i` (from 0) of the further HLS sounds, encoded and written as HLS sound `i + 1`.
    fn write_alt_audio(&mut self, i: usize, planar: Option<Vec<Vec<f32>>>) -> Result<()> {
        let (Some(m), Some(a), Some(buf)) = (self.hls.as_mut(), self.alt_audio.get_mut(i), planar) else { return Ok(()) };
        if buf.first().is_none_or(Vec::is_empty) {
            return Ok(());
        }
        let n = a.enc.frame_size();
        m.write_audio(i + 1, a.enc.encode(&buf)?.into_iter().map(|au| (au, n)).collect())
    }

    fn write_audio(&mut self, planar: Option<Vec<Vec<f32>>>) -> Result<()> {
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
            // the full picture first: its key frames decide the cuts the rungs are checked against
            m.write_video(0, packets)?;
            for (i, r) in self.rungs.iter_mut().enumerate() {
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
                rate: self.pipe.rate,
                videos: std::iter::once(HlsVideo {
                    width: self.pipe.w,
                    height: self.pipe.h,
                    entry: self.venc.sample_entry(),
                    timescale: self.venc.timescale(),
                    delay: self.venc.media_start().unwrap_or(0),
                })
                .chain(self.rungs.iter().map(|r| HlsVideo {
                    width: r.w,
                    height: r.h,
                    entry: r.venc.sample_entry(),
                    timescale: r.venc.timescale(),
                    delay: r.venc.media_start().unwrap_or(0),
                }))
                .collect(),
                chapters: self.chapters.clone(),
                audio: match (&self.audio, &self.aenc) {
                    (Some(a), Some(enc)) => {
                        let alts = &self.settings.hls_audio_renditions;
                        let alt_default = alts.iter().position(|r| r.default);
                        std::iter::once(HlsAudio {
                            entry: enc.sample_entry(),
                            sample_rate: a.sr,
                            priming: enc.priming(),
                            name: if self.alt_audio.is_empty() { "Audio".into() } else { "Main".into() },
                            language: self.settings.hls_audio_language.clone(),
                            default: alt_default.is_none(),
                            main: true,
                        })
                        .chain(self.alt_audio.iter().zip(alts).enumerate().map(|(i, (alt, r))| HlsAudio {
                            entry: alt.enc.sample_entry(),
                            sample_rate: alt.out.sr,
                            priming: alt.enc.priming(),
                            name: r.name.trim().to_string(),
                            language: r.language.clone(),
                            default: alt_default == Some(i),
                            main: false,
                        }))
                        .collect()
                    }
                    _ => Vec::new(),
                },
                subtitles: std::mem::take(&mut self.subtitles),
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
            self.mpeg = Some(MpegMux::new(&self.settings, self.pipe.rate, audio, crate::mpeg_out::mux_rate(peak, audio_bps), dvd, self.venc.mpeg_video())?);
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
        let mut mux = Mp4Writer::new(file, opts).map_err(|e| ExportError::Io(e.to_string()))?;
        let mut vcfg = TrackConfig::new(self.venc.sample_entry(), self.venc.timescale());
        vcfg.media_start = self.venc.media_start();
        self.vt = mux.add_track(vcfg).map_err(|e| ExportError::Io(e.to_string()))?;
        self.at = match (&self.audio, &self.aenc) {
            (None, _) => None,
            (Some(a), Some(enc)) => {
                let mut c = TrackConfig::new(enc.sample_entry(), a.sr);
                c.media_start = Some(enc.priming() as i64);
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
            for alt in &mut self.alt_audio {
                timed(Stage::Loudness, || alt.out.measure(settings, sources, &|| progress.cancel.load(Ordering::Relaxed)))?;
            }
            if cfa4_media::pending::take() {
                return Ok(Step::Pending);
            }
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
            self.venc = make_venc(&self.settings, self.pipe.w, self.pipe.h, self.pipe.rate)?;
            self.first_pass = false;
            self.next = self.f0;
            return Ok(Step::Progress);
        }
        let finishing = web_time::Instant::now();
        let mixed = self.audio.as_mut().and_then(|a| a.rest(sources));
        let alt_mixed: Vec<Option<Vec<Vec<f32>>>> = self.alt_audio.iter_mut().map(|a| a.out.rest(sources)).collect();
        if cfa4_media::pending::take() {
            return Ok(Step::Pending);
        }
        if !self.mux_open() {
            self.open_mux()?;
        }
        let mut tail = std::mem::take(&mut self.queued);
        tail.extend(self.venc.flush()?);
        for r in &mut self.rungs {
            let rest = r.venc.flush()?;
            r.queued.extend(rest);
        }
        self.write_video(tail)?;
        self.write_audio(mixed)?;
        for (i, pcm) in alt_mixed.into_iter().enumerate() {
            self.write_alt_audio(i, pcm)?;
        }
        if let (Some(m), Some(a)) = (self.hls.as_mut(), self.aenc.as_mut()) {
            m.write_audio(0, a.flush_timed()?)?;
        }
        if let Some(m) = self.hls.as_mut() {
            for (i, a) in self.alt_audio.iter_mut().enumerate() {
                m.write_audio(i + 1, a.enc.flush_timed()?)?;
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
        let dcp = match self.imf.take() {
            Some(m) => Some(m.finish(&self.settings)?),
            None => self.dcp.take().map(|m| m.finish(&self.settings, &cancelled)).transpose()?,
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
        let secs = self.t0.elapsed().as_secs_f64();
        let nframes = self.frames();
        if !self.settings.part_of_batch {
            progress.finished.store(true, Ordering::Relaxed);
            progress.set_status(format!("Done in {secs:.1}s"));
        }
        Ok(Step::Done(Report {
            path: self.settings.path.clone(),
            frames: nframes,
            seconds: secs,
            bytes,
            render_fps: nframes as f64 / secs.max(1e-6),
            extra_files,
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
                timed(Stage::Encode, || self.encode(&frame, f + k as i64))?;
            }
            return Ok(Encoded::Done);
        }
        let end = f.saturating_add(i64::try_from(frames.len()).unwrap_or(0));
        // the audio of every interleave group that ends in this batch, mixed before encoding so a
        // pending source stops the step before any frame of the batch is encoded (the audio position has
        // already moved though: known web issue, see the module docs)
        let cuts: Vec<i64> = (f + 1..=end).filter(|&g| (g - self.f0) % INTERLEAVE == 0).collect();
        let mut mixed = Vec::with_capacity(cuts.len());
        let mut alt_mixed: Vec<Vec<Option<Vec<Vec<f32>>>>> = Vec::with_capacity(cuts.len());
        if let Some(sr) = self.audio.as_ref().map(|a| a.sr) {
            let t = web_time::Instant::now();
            for &g in &cuts {
                let until = self.sample_at_frame(g, sr);
                mixed.push(self.audio.as_mut().and_then(|a| a.pull(until, sources)));
                alt_mixed.push(self.alt_audio.iter_mut().map(|a| a.out.pull(until, sources)).collect());
            }
            note_stage(Stage::Audio, t.elapsed());
        }
        // taken right here, on the thread that pulled, before other work can touch the flag
        if cfa4_media::pending::take() {
            return Ok(Encoded::Pending);
        }
        let mut mixed = mixed.into_iter();
        let mut alt_mixed = alt_mixed.into_iter();
        for (k, frame) in frames.into_iter().enumerate() {
            let fi = f + k as i64;
            let packets = timed(Stage::Encode, || self.encode(&frame, fi))?;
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
                for (i, pcm) in alt_mixed.next().unwrap_or_default().into_iter().enumerate() {
                    timed(Stage::Audio, || self.write_alt_audio(i, pcm))?;
                }
            }
        }
        Ok(Encoded::Done)
    }

    /// Encode frame `f`: its full picture (whose packets are returned) and, at the same time, its
    /// ladder rungs' pictures with their own encoders (queued in each [`Rung`]).
    fn encode(&mut self, frame: &[Picture], f: i64) -> Result<Vec<EncodedPacket>> {
        let index = u64::try_from(f - self.f0).unwrap_or(0);
        let float = self.pipe.float_out();
        let (w, h) = (self.pipe.w, self.pipe.h);
        let Some(((rgba, hdr), rest)) = frame.split_first() else { return Ok(Vec::new()) };
        let venc = &mut self.venc;
        let rungs = &mut self.rungs;
        let (main, others) = rayon::join(
            || venc.encode(&EncoderFrame { width: w, height: h, rgba, hdr: float.then_some(hdr.as_slice()), index }),
            || {
                rungs.par_iter_mut().zip(rest).try_for_each(|(r, (rgba, hdr))| -> Result<()> {
                    let packets = r.venc.encode(&EncoderFrame { width: r.w, height: r.h, rgba, hdr: float.then_some(hdr.as_slice()), index })?;
                    r.queued.extend(packets);
                    Ok(())
                })
            },
        );
        others?;
        main
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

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
