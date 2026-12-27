//! Strict Bit-Exact Stream Copy of a Matroska / WebM source into Matroska or WebM (SCE-001 P6.1).
//!
//! Every frame is copied with unchanged bytes: the `MkvWriter` stores the same frame data at the
//! same time (the source's `TimestampScale` is kept, so no timestamp is rounded) with the same
//! keyframe flag, duration and `DiscardPadding`. What the writer cannot carry (content encodings,
//! projection metadata, laced frame flags, block additions, …) is refused with
//! `COPY_CONTAINER_UNSUPPORTED`, never dropped. The Strict Validator reads the written file back
//! and compares tracks and packets before it is published.
//!
//! The first round copies H.264, HEVC, AV1, AAC, Opus and FLAC. WebM carries only what the WebM
//! subset allows (here AV1 and Opus). Matroska → MP4 / QuickTime is the cross-container copy of
//! Smart Cut R2 and is not part of Stream Copy.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::Ordering;

use cfa4_matroska::{Codec as MkvCodec, Demuxer, LacingMode, MkvFile, MkvWriter, MuxOptions, Packet, ReadSeekSource, Track, TrackKind, TrackSpec, VideoInfo};

use super::strict::{CANCEL_EVERY, MAX_SAMPLE_BYTES, io, stamp};
use super::{CopiedTrack, CopyContainer, CopyError, CopyErrorCode as Code, CopyReport, SkippedTrack, StrictCopyRequest, StrictValidation};
use crate::Progress;
use crate::atomic::AtomicOutput;

/// Whether `path` starts with the EBML magic (a Matroska or WebM file, whatever its name).
pub fn is_matroska(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && magic == [0x1A, 0x45, 0xDF, 0xA3]
}

fn kind_name(k: &TrackKind) -> &'static str {
    match k {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Subtitle => "subtitle",
        _ => "other",
    }
}

fn codec_label(t: &Track) -> String {
    if t.codec_name.is_empty() { t.codec_id.clone() } else { t.codec_name.clone() }
}

fn unsupported(t: usize, what: &str) -> CopyError {
    CopyError::new(Code::ContainerUnsupported, format!("track {t} has {what} that the Matroska writer cannot carry yet"))
}

/// Whether the first round of Matroska copy carries this codec, and whether WebM may hold it.
fn codec_allowed(t: usize, tr: &Track, webm: bool) -> Result<(), CopyError> {
    let (ok, in_webm) = match &tr.codec {
        MkvCodec::Avc { .. } | MkvCodec::Hevc { .. } | MkvCodec::Aac { .. } | MkvCodec::Flac { .. } => (true, false),
        MkvCodec::Av1 { .. } | MkvCodec::Vp9 { .. } | MkvCodec::Opus { .. } => (true, true),
        _ => (false, false),
    };
    if !ok {
        return Err(CopyError::new(
            Code::CodecUnsupported,
            format!("track {t} is {}: Matroska Stream Copy carries H.264, HEVC, AV1, VP9, AAC, Opus and FLAC in this release", codec_label(tr)),
        ));
    }
    if webm && !in_webm {
        return Err(CopyError::new(Code::ContainerUnsupported, format!("track {t} is {}: WebM carries only VP8, VP9, AV1, Vorbis and Opus", codec_label(tr))));
    }
    Ok(())
}

/// What the Strict Validator compares of a video track: the picture size and scan, the colour, and
/// every display property the copy refuses in a source (an output must not carry them either).
#[allow(clippy::type_complexity)]
pub(super) fn video_key(
    v: &cfa4_matroska::VideoInfo,
) -> (
    u32,
    u32,
    u64,
    Option<u64>,
    Option<&cfa4_matroska::Colour>,
    (u32, u32, u32, u32),
    (Option<u32>, Option<u32>, u64),
    Option<u64>,
    u64,
    Option<[u8; 4]>,
    Option<&cfa4_matroska::Projection>,
) {
    (
        v.pixel_width,
        v.pixel_height,
        v.flag_interlaced,
        v.field_order,
        v.colour.as_ref(),
        v.crop,
        (v.display_width, v.display_height, v.display_unit),
        v.stereo_mode,
        v.alpha_mode,
        v.colour_space,
        v.projection.as_ref(),
    )
}

/// Video properties the writer cannot carry, named for the refusal message.
pub(super) fn video_extras(v: &VideoInfo) -> Vec<&'static str> {
    let mut extras = Vec::new();
    if v.display_width.is_some() || v.display_height.is_some() {
        extras.push("display size");
    }
    if v.display_unit != 0 {
        extras.push("display unit");
    }
    if v.crop != (0, 0, 0, 0) {
        extras.push("crop");
    }
    if v.stereo_mode.is_some() {
        extras.push("stereo mode");
    }
    if v.alpha_mode != 0 {
        extras.push("alpha");
    }
    if v.colour_space.is_some() {
        extras.push("colour space");
    }
    if v.colour.as_ref().is_some_and(|c| c.lossy) {
        extras.push("colour data that cannot be copied exactly (cut short, repeated, unknown, over-long or only partly given)");
    }
    if v.projection.is_some() {
        extras.push("projection");
    }
    extras
}

/// Copy preconditions of one source track: a codec of the first round, and nothing the writer
/// would silently drop.
fn check_track(f: &MkvFile, t: usize, webm: bool) -> Result<(), CopyError> {
    let Some(tr) = f.tracks.get(t) else { return Ok(()) };
    if !matches!(tr.kind, TrackKind::Video | TrackKind::Audio) {
        return Err(CopyError::new(Code::CodecUnsupported, format!("track {t} is a {} track; this phase copies video and audio", kind_name(&tr.kind))));
    }
    codec_allowed(t, tr, webm)?;
    if !tr.encodings.is_empty() {
        return Err(unsupported(t, "a content encoding (compression, header stripping or encryption)"));
    }
    if tr.hearing_impaired {
        return Err(unsupported(t, "the hearing-impaired flag"));
    }
    if tr.language_bcp47.is_some() {
        return Err(unsupported(t, "a BCP 47 language"));
    }
    if tr.samples.is_empty() {
        return Err(CopyError::new(Code::ContainerUnsupported, format!("track {t} has no samples")));
    }
    if let Some(v) = &tr.video {
        let extras = video_extras(v);
        if !extras.is_empty() {
            return Err(unsupported(t, &format!("video properties ({})", extras.join(", "))));
        }
    }
    if tr.audio.as_ref().is_some_and(|a| a.output_sampling_frequency.is_some()) {
        return Err(unsupported(t, "an output sampling frequency"));
    }
    for (i, s) in tr.samples.iter().enumerate() {
        if s.size > MAX_SAMPLE_BYTES {
            return Err(CopyError::new(Code::BitstreamUnsupported, format!("track {t} sample {i} is {} bytes", s.size)));
        }
        if s.has_additions {
            return Err(unsupported(t, "block additions"));
        }
        if s.lace > 0 {
            // the writer unlaces: a laced frame's time would be rounded to the timestamp scale
            return Err(unsupported(t, "laced frames (their times cannot be kept without the lacing)"));
        }
    }
    Ok(())
}

fn spec(tr: &Track) -> TrackSpec {
    let mut s = TrackSpec::new(tr.kind, tr.codec_id.clone());
    s.codec_private = tr.codec_private.clone();
    s.default_duration_ns = tr.default_duration_ns;
    s.language = Some(tr.language.clone());
    s.name = (!tr.name.is_empty()).then(|| tr.name.clone());
    s.video_size = tr.video.as_ref().map(|v| (v.pixel_width, v.pixel_height));
    s.audio = tr.audio.as_ref().map(|a| (a.sampling_frequency, a.channels, a.bit_depth));
    s.codec_delay_ns = tr.codec_delay_ns;
    s.seek_pre_roll_ns = tr.seek_pre_roll_ns;
    if let Some(v) = &tr.video {
        s.flag_interlaced = v.flag_interlaced;
        s.field_order = v.field_order;
        s.colour = v.colour.clone();
    }
    s.enabled = tr.enabled;
    s.default = tr.default;
    s.forced = tr.forced;
    s
}

fn fail(message: String) -> CopyError {
    CopyError::new(Code::StrictValidationFailed, message)
}

fn read_error(e: impl std::fmt::Display) -> CopyError {
    CopyError::new(Code::IoFailed, format!("reading the Matroska source: {e}"))
}

/// The tracks to copy (indices into the source), or why the request cannot be copied strictly.
/// The parser recovers from damage by skipping bytes, which can drop blocks; a bit-exact copy of
/// such a source (and its validation, which reads the same way) would pass with frames missing.
fn intact(f: &MkvFile) -> Result<(), CopyError> {
    match f.warnings.first() {
        None => Ok(()),
        Some(w) => Err(CopyError::new(
            Code::ContainerUnsupported,
            format!("the source is damaged or not clean ({w}); a bit-exact copy needs an intact file ({} parser warnings)", f.warnings.len()),
        )),
    }
}

fn select(f: &MkvFile, wanted: Option<&[usize]>, webm: bool, skipped: &mut Vec<SkippedTrack>) -> Result<Vec<usize>, CopyError> {
    intact(f)?;
    let list: Vec<usize> = match wanted {
        Some(w) => {
            let mut seen = std::collections::BTreeSet::new();
            for &t in w {
                if f.tracks.get(t).is_none() {
                    return Err(CopyError::new(Code::ContainerUnsupported, format!("the source has no track {t} ({} tracks)", f.tracks.len())));
                }
                if !seen.insert(t) {
                    return Err(CopyError::new(Code::ContainerUnsupported, format!("track {t} is selected twice")));
                }
            }
            w.to_vec()
        }
        None => {
            let mut v = Vec::new();
            for (i, tr) in f.tracks.iter().enumerate() {
                if matches!(tr.kind, TrackKind::Video | TrackKind::Audio) && !tr.samples.is_empty() {
                    v.push(i);
                } else {
                    skipped.push(SkippedTrack { source_track: i, reason: format!("{} track without samples or not video / audio", kind_name(&tr.kind)) });
                }
            }
            v
        }
    };
    // the demuxer reads the frames of skipped tracks too: no track may hold a frame past the cap
    for (t, tr) in f.tracks.iter().enumerate() {
        if let Some(i) = tr.samples.iter().position(|s| s.size > MAX_SAMPLE_BYTES) {
            return Err(CopyError::new(Code::BitstreamUnsupported, format!("track {t} sample {i} is {} bytes", tr.samples.get(i).map_or(0, |s| s.size))));
        }
    }
    for &t in &list {
        check_track(f, t, webm)?;
    }
    if list.is_empty() {
        return Err(CopyError::new(Code::ContainerUnsupported, "nothing to copy: the source has no video or audio track with samples"));
    }
    Ok(list)
}

/// Chapters the writer carries: one plain edition. Anything else would be dropped, so it is refused.
fn chapters(f: &MkvFile, webm: bool) -> Result<Vec<cfa4_matroska::Chapter>, CopyError> {
    let list = match f.chapters.as_slice() {
        [] => Vec::new(),
        [e] if !e.ordered && !e.hidden => e.chapters.clone(),
        _ => {
            return Err(CopyError::new(
                Code::ContainerUnsupported,
                "the source has several, hidden or ordered chapter editions that the Matroska writer cannot carry yet",
            ));
        }
    };
    if webm && !list.is_empty() {
        // WebM allows chapters only in a restricted form; refuse rather than carry a changed set
        return Err(CopyError::new(Code::ContainerUnsupported, "the source has chapters that WebM output would change"));
    }
    Ok(list)
}

/// Whether the target is WebM (`true`) or Matroska (`false`); any other container is refused.
fn target_is_webm(container: CopyContainer) -> Result<bool, CopyError> {
    match container {
        CopyContainer::Matroska => Ok(false),
        CopyContainer::WebM => Ok(true),
        CopyContainer::Mp4 | CopyContainer::Mov => Err(CopyError::new(
            Code::ContainerUnsupported,
            "a Matroska / WebM source into MP4 / QuickTime is the cross-container Smart Cut copy (Smart Cut R2), not Stream Copy",
        )),
        CopyContainer::MpegTs | CopyContainer::M2ts => {
            Err(CopyError::new(Code::ContainerUnsupported, "a Matroska / WebM source into a transport stream is not implemented for Stream Copy yet"))
        }
    }
}

/// The source tracks a Strict Copy of `source` into `container` would take (all video and audio
/// tracks with frames, or `tracks`), or why it cannot: the preflight of `export.analyze` and
/// `export.plan`, the same checks the copy itself makes.
pub fn matroska_copy_tracks(source: &Path, container: CopyContainer, tracks: Option<&[usize]>) -> Result<Vec<usize>, CopyError> {
    let webm = target_is_webm(container)?;
    let src = File::open(source).map_err(|e| io(format!("{}: {e}", source.display())))?;
    let f = cfa4_matroska::open(ReadSeekSource::new(&src).map_err(io)?)
        .map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("{}: not a readable Matroska / WebM file ({e})", source.display())))?;
    chapters(&f, webm)?;
    select(&f, tracks, webm, &mut Vec::new())
}

/// Check an existing output against its Matroska / WebM source again (`export.validate`).
pub(super) fn validate_matroska_output(req: &StrictCopyRequest, progress: &Progress) -> Result<StrictValidation, CopyError> {
    let webm = target_is_webm(req.container)?;
    let src = File::open(&req.source).map_err(|e| io(format!("{}: {e}", req.source.display())))?;
    let f = cfa4_matroska::open(ReadSeekSource::new(&src).map_err(io)?)
        .map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("{}: not a readable Matroska / WebM file ({e})", req.source.display())))?;
    chapters(&f, webm)?;
    let tracks = select(&f, req.tracks.as_deref(), webm, &mut Vec::new())?;
    let total: u64 = tracks.iter().filter_map(|&t| f.tracks.get(t)).map(|t| t.samples.len() as u64).sum();
    progress.total.store(total, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    let out = File::open(&req.output).map_err(|e| io(format!("{}: {e}", req.output.display())))?;
    validate(&src, &out, &tracks, webm, progress)
}

/// Copy the selected tracks of a Matroska / WebM source into `req.container` (Matroska or WebM).
pub(super) fn stream_copy_matroska(req: &StrictCopyRequest, progress: &Progress) -> Result<CopyReport, CopyError> {
    let webm = target_is_webm(req.container)?;
    let src = File::open(&req.source).map_err(|e| io(format!("{}: {e}", req.source.display())))?;
    let before = stamp(&src);
    let mut demux = Demuxer::new(ReadSeekSource::new(&src).map_err(io)?)
        .map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("{}: not a readable Matroska / WebM file ({e})", req.source.display())))?;
    let mut skipped = Vec::new();
    let tracks = select(demux.file(), req.tracks.as_deref(), webm, &mut skipped)?;
    let scale = demux.file().info.timestamp_scale;
    let total: u64 = tracks.iter().filter_map(|&t| demux.file().tracks.get(t)).map(|t| t.samples.len() as u64).sum();
    progress.total.store(total.saturating_mul(2), Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);

    let opts = MuxOptions {
        doc_type: if webm { "webm" } else { "matroska" }.into(),
        timestamp_scale: scale,
        title: demux.file().info.title.clone(),
        chapters: chapters(demux.file(), webm)?,
        lacing: LacingMode::None,
        ..MuxOptions::default()
    };
    let specs: Vec<TrackSpec> = tracks.iter().filter_map(|&t| demux.file().tracks.get(t)).map(spec).collect();
    let mut map = vec![usize::MAX; demux.file().tracks.len()];
    for (k, &t) in tracks.iter().enumerate() {
        if let Some(m) = map.get_mut(t) {
            *m = k;
        }
    }

    let out = AtomicOutput::create(&req.output, req.overwrite).map_err(|e| io(format!("{}: {e}", req.output.display())))?;
    let mut w =
        MkvWriter::new(out, specs, opts).map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("the Matroska writer refused the tracks: {e}")))?;
    let mut counts = vec![(0u64, 0u64); tracks.len()];
    let mut read = 0usize;
    while let Some(p) = demux.next_packet().map_err(read_error)? {
        // every packet read counts, so a file with few selected packets still answers a cancel
        if read.is_multiple_of(CANCEL_EVERY) && progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::new(Code::Cancelled, "cancelled"));
        }
        read += 1;
        let k = map.get(p.track).copied().unwrap_or(usize::MAX);
        if k == usize::MAX {
            continue;
        }
        write_packet(&mut w, k, &p)?;
        if let Some(c) = counts.get_mut(k) {
            c.0 += 1;
            c.1 += p.data.len() as u64;
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    let out = w.finish().map_err(|e| io(format!("writing the Matroska output: {e}")))?;

    let mut validation = validate(&src, out.file(), &tracks, webm, progress)?;
    if demux.file().tags.iter().any(|_| true) || !demux.file().attachments.is_empty() {
        validation.not_run.push("METADATA_NOT_CARRIED: tags and attachments of the source are not copied (the payload guarantee covers the frames)".into());
    }
    if stamp(&src) != before {
        return Err(CopyError::new(Code::SourceChanged, format!("{} changed while it was being copied", req.source.display())));
    }
    let copied = tracks
        .iter()
        .zip(&counts)
        .map(|(&t, &(samples, payload_bytes))| {
            let tr = demux.file().tracks.get(t);
            CopiedTrack {
                source_track: t,
                kind: tr.map_or("other", |tr| kind_name(&tr.kind)).to_string(),
                codec: tr.map_or_else(|| "unknown".to_string(), codec_label),
                samples,
                payload_bytes,
            }
        })
        .collect();
    let bytes = out.commit().map_err(|e| CopyError::new(Code::AtomicCommitFailed, format!("{}: {e}", req.output.display())))?;
    Ok(CopyReport {
        mode: "stream_copy_strict".into(),
        output: req.output.clone(),
        container: req.container,
        bytes,
        tracks: copied,
        skipped,
        validation,
        transformations: Vec::new(),
    })
}

fn write_packet(w: &mut MkvWriter<AtomicOutput>, k: usize, p: &Packet) -> Result<(), CopyError> {
    if p.invisible || p.discardable {
        return Err(CopyError::new(
            Code::ContainerUnsupported,
            format!("track {} has invisible or discardable frames that the Matroska writer cannot carry yet", p.track),
        ));
    }
    let timestamp = |e: cfa4_matroska::Error| CopyError::new(Code::TimestampInvalid, format!("track {} at {} ns: {e}", p.track, p.pts_ns));
    match p.discard_padding_ns {
        Some(d) if d < 0 => Err(CopyError::new(Code::ContainerUnsupported, format!("track {} has a negative DiscardPadding", p.track))),
        Some(d) if d > 0 => {
            // WebM Opus trims the last frame; the writer stores it as a keyframe block with the padding
            if !p.keyframe {
                return Err(CopyError::new(Code::ContainerUnsupported, format!("track {} has a DiscardPadding on a non-key frame", p.track)));
            }
            w.write_frame_discarding_for(k, p.pts_ns, &p.data, (p.duration_ns > 0).then_some(p.duration_ns), d as u64).map_err(timestamp)
        }
        _ => w.write_frame(k, p.pts_ns, p.keyframe, &p.data, (p.duration_ns > 0).then_some(p.duration_ns)).map_err(timestamp),
    }
}

/// The Strict Validator: the output has the source's tracks and, in the same order, every frame
/// with identical bytes, time, duration, key flag and padding.
fn validate(src: &File, out: &File, tracks: &[usize], webm: bool, progress: &Progress) -> Result<StrictValidation, CopyError> {
    let mut a = Demuxer::new(ReadSeekSource::new(src).map_err(io)?).map_err(read_error)?;
    let mut b = Demuxer::new(ReadSeekSource::new(out).map_err(io)?).map_err(|e| fail(format!("the written output cannot be read back: {e}")))?;
    if let Some(w) = b.file().warnings.first() {
        return Err(fail(format!("the output is damaged or not clean: {w}")));
    }
    // the output is an arbitrary existing file: bound its sample sizes before any payload is read
    for (k, tr) in b.file().tracks.iter().enumerate() {
        if tr.samples.iter().any(|x| x.size > MAX_SAMPLE_BYTES) {
            return Err(fail(format!("the output's track {k} holds a frame over {MAX_SAMPLE_BYTES} bytes")));
        }
    }
    if b.file().tracks.len() != tracks.len() {
        return Err(fail(format!("the output has {} tracks, {} were copied", b.file().tracks.len(), tracks.len())));
    }
    for (k, &t) in tracks.iter().enumerate() {
        let (Some(x), Some(y)) = (a.file().tracks.get(t), b.file().tracks.get(k)) else {
            return Err(fail(format!("track {t} is missing from the output")));
        };
        let same = x.kind == y.kind
            && x.codec_id == y.codec_id
            && x.codec_private == y.codec_private
            && x.default_duration_ns == y.default_duration_ns
            && x.codec_delay_ns == y.codec_delay_ns
            && x.seek_pre_roll_ns == y.seek_pre_roll_ns
            && x.language == y.language
            && x.name == y.name
            && x.enabled == y.enabled
            && x.default == y.default
            && x.forced == y.forced
            && x.hearing_impaired == y.hearing_impaired
            && x.language_bcp47 == y.language_bcp47
            && y.encodings.is_empty()
            && y.samples.iter().all(|x| !x.has_additions)
            && x.video.as_ref().map(video_key) == y.video.as_ref().map(video_key)
            && x.audio == y.audio
            && x.samples.len() == y.samples.len();
        if !same {
            return Err(fail(format!("track {t}: the track description or the frame count changed")));
        }
    }
    let doc_type = if webm { "webm" } else { "matroska" };
    if b.file().doc_type != doc_type {
        return Err(fail(format!("the output is a `{}` file, `{doc_type}` was requested", b.file().doc_type)));
    }
    if a.file().info.timestamp_scale != b.file().info.timestamp_scale {
        return Err(fail("the timestamp scale changed".into()));
    }
    let map: Vec<Option<usize>> = (0..a.file().tracks.len()).map(|t| tracks.iter().position(|&x| x == t)).collect();
    let (mut packets, mut payload_bytes) = (0u64, 0u64);
    while let Some(pa) = next_selected(&mut a, &map, progress)? {
        let Some(pb) = b.next_packet().map_err(|e| fail(format!("reading the output: {e}")))? else {
            return Err(fail("the output has fewer frames than the source".into()));
        };
        if packets.is_multiple_of(CANCEL_EVERY as u64) && progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::new(Code::Cancelled, "cancelled"));
        }
        let k = map.get(pa.track).copied().flatten();
        let same = k == Some(pb.track)
            && pa.pts_ns == pb.pts_ns
            && pa.duration_ns == pb.duration_ns
            && pa.keyframe == pb.keyframe
            && pa.invisible == pb.invisible
            && pa.discardable == pb.discardable
            && pa.discard_padding_ns.unwrap_or(0) == pb.discard_padding_ns.unwrap_or(0);
        if !same {
            return Err(fail(format!("track {} frame {packets}: time, duration, key flag or padding changed", pa.track)));
        }
        if pa.data != pb.data {
            return Err(fail(format!("track {} frame {packets}: the payload differs from the source", pa.track)));
        }
        packets += 1;
        payload_bytes += pa.data.len() as u64;
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    if b.next_packet().map_err(|e| fail(format!("reading the output: {e}")))?.is_some() {
        return Err(fail("the output has more frames than the source".into()));
    }
    Ok(StrictValidation {
        result: "PAYLOAD_BIT_EXACT: PASS".into(),
        packets,
        payload_bytes,
        not_run: vec!["VALIDATION_DECODE_NOT_AVAILABLE: the copied streams were not decoded (payloads are byte-identical to the source)".into()],
    })
}

/// The next source frame of a selected track.
fn next_selected(d: &mut Demuxer<ReadSeekSource<&File>>, map: &[Option<usize>], progress: &Progress) -> Result<Option<Packet>, CopyError> {
    let mut read = 0usize;
    while let Some(p) = d.next_packet().map_err(read_error)? {
        if read.is_multiple_of(CANCEL_EVERY) && progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::new(Code::Cancelled, "cancelled"));
        }
        read += 1;
        if map.get(p.track).copied().flatten().is_some() {
            return Ok(Some(p));
        }
    }
    Ok(None)
}
