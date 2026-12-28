//! Strict Bit-Exact Stream Copy of an MP4 / QuickTime source into Matroska or WebM (SCE-001 P6.1).
//!
//! Every sample is stored unchanged: H.264 and HEVC keep their length prefixes (Matroska uses the
//! same framing), AV1 keeps its low-overhead OBUs, AAC, Opus and FLAC are raw frames. Only the
//! codec configuration changes its wrapper: the `avcC`, `hvcC` and `av1C` bodies are the Matroska
//! `CodecPrivate` as they are, the AAC `esds` becomes the bare AudioSpecificConfig, the Opus `dOps`
//! becomes an `OpusHead` and the FLAC `dfLa` a `fLaC` header. Times are the presentation times in
//! nanoseconds; the writer rounds them to the 1 ms Matroska tick, which the validator allows.
//!
//! What Matroska cannot carry in this round (colour, aspect, rotation, field and sample-group data,
//! time shifts that make a time negative, several sample descriptions, non-trivial edit lists) is
//! refused with a coded error, never dropped. The Strict Validator reads the written file back and
//! compares tracks, sample bytes, key flags and times before the output is published.

use std::fs::File;
use std::sync::atomic::Ordering;

use cfa4_isobmff::{AvcConfig, CodecConfig, ColorInfo, FieldInfo, Mp4File, Track, TrackKind, VpcConfig};
use cfa4_matroska::{Colour, Demuxer, LacingMode, MkvWriter, MuxOptions, ReadSeekSource, TrackKind as MkvKind, TrackSpec};

use super::strict::{CANCEL_EVERY, MAX_SAMPLE_BYTES, interleave, io, kind_name, select_tracks, stamp};
use super::{CopiedTrack, CopyContainer, CopyError, CopyErrorCode as Code, CopyReport, SkippedTrack, StrictCopyRequest, StrictValidation};
use crate::Progress;
use crate::atomic::AtomicOutput;

/// One Matroska tick is a millisecond; a stored time may differ from the exact one by half of it.
const TICK_NS: i64 = 1_000_000;

/// How a track is written: its Matroska codec id and `CodecPrivate`, and whether WebM allows it.
struct Mapping {
    codec_id: &'static str,
    private: Vec<u8>,
    webm: bool,
    codec_delay_ns: u64,
    seek_pre_roll_ns: u64,
}

fn unsupported(t: usize, what: impl std::fmt::Display) -> CopyError {
    CopyError::new(Code::ContainerUnsupported, format!("track {t} has {what} that the Matroska writer cannot carry yet"))
}

/// The `CodecPrivate` of a `V_VP9` track: the optional VP9 codec feature metadata of the WebM
/// project (profile, level, bit depth, chroma subsampling as `ID, length, value` triples), the
/// same fields the `vpcC` box carries.
fn vp9_feature_metadata(c: &VpcConfig) -> Vec<u8> {
    vec![1, 1, c.profile, 2, 1, c.level, 3, 1, c.bit_depth, 4, 1, c.chroma_subsampling]
}

/// The `OpusHead` of a `dOps` (the Ogg / Matroska identification header, little endian).
fn opus_head(c: &cfa4_isobmff::OpusConfig) -> Vec<u8> {
    let mut b = Vec::with_capacity(19 + c.channel_mapping.len());
    b.extend_from_slice(b"OpusHead");
    b.push(1);
    b.push(c.output_channels);
    b.extend_from_slice(&c.pre_skip.to_le_bytes());
    b.extend_from_slice(&c.input_sample_rate.to_le_bytes());
    b.extend_from_slice(&c.output_gain.to_le_bytes());
    b.push(c.channel_mapping_family);
    b.extend_from_slice(&c.channel_mapping);
    b
}

fn mapping(t: usize, tr: &Track) -> Result<Mapping, CopyError> {
    let Some(codec) = tr.codec() else {
        return Err(CopyError::new(Code::CodecUnsupported, format!("track {t} has no codec")));
    };
    let m = |codec_id, private, webm| Mapping { codec_id, private, webm, codec_delay_ns: 0, seek_pre_roll_ns: 0 };
    match codec {
        CodecConfig::Avc(c) => Ok(m("V_MPEG4/ISO/AVC", AvcConfig::to_bytes(c), false)),
        CodecConfig::Hevc(c) => Ok(m("V_MPEGH/ISO/HEVC", c.to_bytes(), false)),
        CodecConfig::Av1(c) => Ok(m("V_AV1", c.to_bytes(), true)),
        CodecConfig::Vp9(c) => Ok(m("V_VP9", vp9_feature_metadata(c), true)),
        CodecConfig::Aac(c) if !c.asc.is_empty() => Ok(m("A_AAC", c.asc.clone(), false)),
        CodecConfig::Flac(c) if !c.metadata_blocks.is_empty() => {
            let mut p = b"fLaC".to_vec();
            p.extend_from_slice(&c.metadata_blocks);
            Ok(m("A_FLAC", p, false))
        }
        CodecConfig::Opus(c) => {
            // CodecDelay is the pre-skip at 48 kHz in nanoseconds; SeekPreRoll is the 80 ms of Opus
            let delay = u64::from(c.pre_skip).saturating_mul(1_000_000_000) / 48_000;
            Ok(Mapping { codec_id: "A_OPUS", private: opus_head(c), webm: true, codec_delay_ns: delay, seek_pre_roll_ns: 80_000_000 })
        }
        _ => Err(CopyError::new(
            Code::CodecUnsupported,
            format!("track {t} is not carried into Matroska by Stream Copy yet (H.264, HEVC, AV1, AAC, Opus and FLAC are)"),
        )),
    }
}

/// Whether the track can be written to Matroska or WebM as it is.
fn check_track(f: &Mp4File, t: usize, webm: bool) -> Result<Mapping, CopyError> {
    let Some(tr) = f.tracks.get(t) else { return Err(CopyError::new(Code::CodecUnsupported, format!("the source has no track {t}"))) };
    if tr.entries.is_empty() || tr.timescale == 0 || tr.samples.is_empty() {
        return Err(CopyError::new(Code::TimestampInvalid, format!("track {t} has no sample description, no timescale or no samples")));
    }
    if tr.pcm_chunked || tr.entries.first().is_some_and(|e| matches!(&e.format.0, b"encv" | b"enca" | b"enct" | b"encs")) {
        return Err(CopyError::new(Code::CodecUnsupported, format!("track {t} is uncompressed or encrypted audio / video; Matroska Stream Copy comes later")));
    }
    let map = mapping(t, tr)?;
    if webm && !map.webm {
        return Err(CopyError::new(Code::ContainerUnsupported, format!("track {t}: WebM holds only AV1 video and Opus audio here; use Matroska")));
    }
    if tr.entries.len() > 1 || tr.samples.iter().any(|s| s.description_index != 1) {
        return Err(CopyError::new(Code::ParamsMismatch, format!("track {t} has several codec configurations; Matroska Stream Copy cannot carry them yet")));
    }
    // sample groups and dependency flags have no Matroska counterpart, except the pre-roll of an
    // audio codec whose Matroska track says the same (`CodecDelay`, `SeekPreRoll`)
    let audio = tr.kind == TrackKind::Audio;
    if tr.sample_groups.iter().any(|g| !(audio && matches!(&g.grouping_type.0, b"roll" | b"prol"))) || tr.sample_group_extras {
        return Err(unsupported(t, "sample groups"));
    }
    // `sdtp` only describes dependencies a decoder derives from the stream; it is reported, not refused
    // video description boxes the Matroska track would lose
    if let Some(v) = tr.video() {
        let square = v.pixel_aspect.is_none_or(|(h, w)| h == w);
        let what = if !matches!(v.color, None | Some(ColorInfo::Nclx { .. })) {
            Some("an ICC or QuickTime colour box")
        } else if !square {
            Some("a non-square pixel aspect")
        } else if v.clean_aperture.is_some() {
            Some("a clean aperture")
        } else if v.field_info.is_some_and(|f| field(f).is_none()) {
            Some("a field description Matroska has no equivalent for")
        } else if v.gamma.is_some() {
            Some("a gamma box")
        } else if v.mastering_display.is_some() || v.content_light.is_some() {
            Some("HDR mastering or light-level boxes")
        } else {
            None
        };
        if let Some(what) = what {
            return Err(unsupported(t, what));
        }
    }
    // a rotated or mirrored picture lives in the track matrix
    if tr.kind == TrackKind::Video && tr.matrix != [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        return Err(unsupported(t, "a rotation or mirror matrix"));
    }
    // the edit list: only none, or one that merely shifts the time (the offset is applied below)
    if tr.edits.len() > 1 {
        return Err(CopyError::new(Code::TimestampInvalid, format!("track {t} has several edits; Matroska Stream Copy carries none or one time shift")));
    }
    let mut last_dts = i64::MIN;
    for (i, s) in tr.samples.iter().enumerate() {
        if s.size > MAX_SAMPLE_BYTES {
            return Err(CopyError::new(Code::BitstreamUnsupported, format!("track {t} sample {i} is {} bytes", s.size)));
        }
        if s.dts < last_dts {
            return Err(CopyError::new(Code::TimestampInvalid, format!("track {t}: decode time goes backwards at sample {i}")));
        }
        last_dts = s.dts;
        if shifted(tr, s.pts).is_none_or(|ns| ns < 0) {
            return Err(CopyError::new(Code::TimestampInvalid, format!("track {t} sample {i} starts before time zero")));
        }
    }
    Ok(map)
}

/// Whether the edit-list shift is applied to the track's times: only when no sample would start
/// before zero. A leading trim (the priming of AAC) cannot be written as a negative time, so the
/// samples keep their stored times and the report says so.
fn use_edit(tr: &Track) -> bool {
    tr.edit_offset == 0 || tr.samples.iter().all(|s| s.pts.saturating_add(tr.edit_offset) >= 0)
}

/// The presentation time of `pts` (track timescale) in nanoseconds, the edit shift applied.
fn shifted(tr: &Track, pts: i64) -> Option<i64> {
    let offset = if use_edit(tr) { tr.edit_offset } else { 0 };
    let ticks = i128::from(pts).checked_add(i128::from(offset))?;
    let ns = ticks.checked_mul(1_000_000_000)?.checked_div(i128::from(tr.timescale))?;
    i64::try_from(ns).ok()
}

/// The source tracks a copy to `container` would carry: every one that passes, or the refusal.
pub(super) fn select(f: &Mp4File, wanted: Option<&[usize]>, container: CopyContainer, skipped: &mut Vec<SkippedTrack>) -> Result<Vec<usize>, CopyError> {
    let webm = matches!(container, CopyContainer::WebM);
    let tracks = select_tracks(f, wanted, skipped, false)?;
    for &t in &tracks {
        check_track(f, t, webm)?;
    }
    if tracks.iter().filter(|&&t| f.tracks.get(t).is_some_and(|tr| tr.kind == TrackKind::Video)).count() > 1 && webm {
        // WebM players take the first video; more than one is legal but not worth the surprise
        return Err(CopyError::new(Code::ContainerUnsupported, "WebM Stream Copy carries one video track; select one"));
    }
    Ok(tracks)
}

/// The tracks of `source` a Strict copy to Matroska or WebM would carry (the engine's gate).
pub fn mp4_matroska_tracks(f: &Mp4File, container: CopyContainer, tracks: Option<&[usize]>) -> Result<Vec<usize>, CopyError> {
    select(f, tracks, container, &mut Vec::new())
}

fn spec(tr: &Track, map: &Mapping) -> TrackSpec {
    let mkind = if tr.kind == TrackKind::Video { MkvKind::Video } else { MkvKind::Audio };
    let mut s = TrackSpec::new(mkind, map.codec_id);
    s.codec_private = map.private.clone();
    s.language = Some(tr.language.clone());
    s.name = (!tr.handler_name.is_empty()).then(|| tr.handler_name.clone());
    s.codec_delay_ns = map.codec_delay_ns;
    s.seek_pre_roll_ns = map.seek_pre_roll_ns;
    s.enabled = tr.enabled;
    if let Some(v) = tr.video() {
        s.video_size = Some((u32::from(v.width), u32::from(v.height)));
        s.colour = video_colour(tr);
        if let Some((flag, order)) = v.field_info.and_then(field) {
            s.flag_interlaced = flag;
            s.field_order = order;
        }
    }
    if let Some(a) = tr.entries.first().and_then(|e| e.audio.as_ref()) {
        let rate = match tr.codec() {
            Some(CodecConfig::Opus(_)) => 48_000.0,
            _ => a.sample_rate,
        };
        s.audio = Some((rate, u64::from(a.channels), None));
    }
    s
}

/// The Matroska `Colour` of an ISO `nclx` box (H.273 code points, `Range` 2 = full, 1 = limited).
/// The Matroska `Colour` of a video entry: its `nclx` box, else (VP9) the colour fields of `vpcC`
/// when they say anything (all three code points `2`, unspecified, and limited range say nothing).
fn video_colour(tr: &Track) -> Option<Colour> {
    if let Some(c) = tr.video()?.color.as_ref() {
        return colour(c);
    }
    let Some(CodecConfig::Vp9(c)) = tr.codec() else { return None };
    let unspecified = c.colour_primaries == 2 && c.transfer_characteristics == 2 && c.matrix_coefficients == 2;
    if unspecified && !c.full_range {
        return None;
    }
    Some(Colour {
        primaries: Some(u64::from(c.colour_primaries)),
        transfer_characteristics: Some(u64::from(c.transfer_characteristics)),
        matrix_coefficients: Some(u64::from(c.matrix_coefficients)),
        range: Some(if c.full_range { 2 } else { 1 }),
        ..Colour::default()
    })
}

fn colour(c: &ColorInfo) -> Option<Colour> {
    let ColorInfo::Nclx { primaries, transfer, matrix, full_range } = c else { return None };
    Some(Colour {
        primaries: Some(u64::from(*primaries)),
        transfer_characteristics: Some(u64::from(*transfer)),
        matrix_coefficients: Some(u64::from(*matrix)),
        range: Some(if *full_range { 2 } else { 1 }),
        ..Colour::default()
    })
}

/// The Matroska `FlagInterlaced` and `FieldOrder` of a `fiel` box: one field is progressive, two
/// fields are interlaced with the order the detail byte names (1 / 9 top first, 6 / 14 bottom first).
fn field(f: FieldInfo) -> Option<(u64, Option<u64>)> {
    match (f.fields, f.detail) {
        (1, _) => Some((2, Some(0))),
        (2, 1 | 9) => Some((1, Some(1))),
        (2, 6 | 14) => Some((1, Some(6))),
        _ => None,
    }
}

fn kind_label(tr: &Track) -> &'static str {
    kind_name(tr.kind)
}

/// Strict copy of an MP4 / QuickTime source into Matroska or WebM.
pub(super) fn stream_copy_mp4_to_matroska(req: &StrictCopyRequest, progress: &Progress) -> Result<CopyReport, CopyError> {
    let webm = matches!(req.container, CopyContainer::WebM);
    let src = File::open(&req.source).map_err(|e| io(format!("{}: {e}", req.source.display())))?;
    let before = stamp(&src);
    let f = cfa4_isobmff::open(&src)
        .map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("{}: not a readable MP4 / QuickTime file ({e})", req.source.display())))?;
    let mut skipped = Vec::new();
    let tracks = select(&f, req.tracks.as_deref(), req.container, &mut skipped)?;
    let order = interleave(&f, &tracks);
    progress.total.store((order.len() as u64).saturating_mul(2), Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);

    let mut specs = Vec::with_capacity(tracks.len());
    let mut maps = Vec::with_capacity(tracks.len());
    for &t in &tracks {
        let Some(tr) = f.tracks.get(t) else { continue };
        let map = check_track(&f, t, webm)?;
        specs.push(spec(tr, &map));
        maps.push(map);
    }
    let mut slot = vec![usize::MAX; f.tracks.len()];
    for (k, &t) in tracks.iter().enumerate() {
        if let Some(s) = slot.get_mut(t) {
            *s = k;
        }
    }
    let opts = MuxOptions {
        doc_type: if webm { "webm" } else { "matroska" }.into(),
        title: f.metadata.entries.iter().find(|(k, _)| k == "title").map(|(_, v)| v.clone()),
        lacing: LacingMode::None,
        ..MuxOptions::default()
    };
    let out = AtomicOutput::create(&req.output, req.overwrite).map_err(|e| io(format!("{}: {e}", req.output.display())))?;
    let mut w =
        MkvWriter::new(out, specs, opts).map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("the Matroska writer refused the tracks: {e}")))?;
    for (n, &(t, i)) in order.iter().enumerate() {
        if n % CANCEL_EVERY == 0 && progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::new(Code::Cancelled, "cancelled"));
        }
        let Some(tr) = f.tracks.get(t) else { continue };
        let Some(s) = tr.samples.get(i).copied() else { continue };
        let data = f.read_sample(&src, t, i).map_err(|e| io(format!("reading track {t} sample {i}: {e}")))?;
        let ns = shifted(tr, s.pts).ok_or_else(|| CopyError::new(Code::TimestampInvalid, format!("track {t} sample {i}: time out of range")))?;
        let k = slot.get(t).copied().unwrap_or(usize::MAX);
        // the last sample keeps its duration, so the track ends where the source ends
        let last = i + 1 == tr.samples.len();
        let dur = last.then(|| u64::try_from(i128::from(s.duration) * 1_000_000_000 / i128::from(tr.timescale)).ok()).flatten().filter(|&d| d > 0);
        w.write_frame(k, ns, s.is_sync || tr.kind == TrackKind::Audio, &data, dur)
            .map_err(|e| CopyError::new(Code::TimestampInvalid, format!("track {t} at {ns} ns: {e}")))?;
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    let out = w.finish().map_err(|e| io(format!("writing the Matroska output: {e}")))?;

    let mut validation = validate(&f, &src, &tracks, &maps, out.file(), progress)?;
    if !f.metadata.entries.is_empty() || !f.metadata.chapters.is_empty() {
        validation.not_run.push("METADATA_NOT_CARRIED: the source's metadata and chapters are not copied (the payload guarantee covers the samples)".into());
    }
    if stamp(&src) != before {
        return Err(CopyError::new(Code::SourceChanged, format!("{} changed while it was being copied", req.source.display())));
    }
    let copied = tracks
        .iter()
        .filter_map(|&t| {
            let tr = f.tracks.get(t)?;
            Some(CopiedTrack {
                source_track: t,
                kind: kind_label(tr).to_string(),
                codec: super::strict::codec_name(&f, t),
                samples: tr.samples.len() as u64,
                payload_bytes: tr.samples.iter().map(|s| u64::from(s.size)).sum(),
            })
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

/// Re-check a written copy against its MP4 / QuickTime source (`export.validate`).
pub(super) fn validate_mp4_matroska_output(req: &StrictCopyRequest, progress: &Progress) -> Result<StrictValidation, CopyError> {
    let webm = matches!(req.container, CopyContainer::WebM);
    let src = File::open(&req.source).map_err(|e| io(format!("{}: {e}", req.source.display())))?;
    let f = cfa4_isobmff::open(&src)
        .map_err(|e| CopyError::new(Code::ContainerUnsupported, format!("{}: not a readable MP4 / QuickTime file ({e})", req.source.display())))?;
    let out = File::open(&req.output).map_err(|e| io(format!("{}: {e}", req.output.display())))?;
    let tracks = select(&f, req.tracks.as_deref(), req.container, &mut Vec::new())?;
    let mut maps = Vec::with_capacity(tracks.len());
    for &t in &tracks {
        maps.push(check_track(&f, t, webm)?);
    }
    progress.total.store((interleave(&f, &tracks).len() as u64).saturating_mul(2), Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    validate(&f, &src, &tracks, &maps, &out, progress)
}

/// What the Matroska file does not carry of the selected tracks (warnings, not failures).
fn notes(f: &Mp4File, tracks: &[usize]) -> Vec<String> {
    let mut v = Vec::new();
    for &t in tracks {
        let Some(tr) = f.tracks.get(t) else { continue };
        if tr.edit_offset != 0 && !use_edit(tr) {
            v.push(format!(
                "EDIT_LIST_NOT_APPLIED: track {t}'s leading trim ({} ticks, e.g. AAC priming) is not carried; its samples keep their stored times",
                -tr.edit_offset
            ));
        }
        if !tr.sdtp.is_empty() {
            v.push(format!("SAMPLE_DEPENDENCY_NOT_CARRIED: track {t}'s `sdtp` flags are not written (a decoder derives them)"));
        }
        if tr.sample_groups.iter().any(|g| matches!(&g.grouping_type.0, b"roll" | b"prol")) && !matches!(tr.codec(), Some(CodecConfig::Opus(_))) {
            v.push(format!("PREROLL_NOT_CARRIED: track {t}'s pre-roll sample group has no Matroska counterpart for this codec"));
        }
    }
    v
}

fn mismatch(message: String) -> CopyError {
    CopyError::new(Code::StrictValidationFailed, message)
}

/// The Strict Validator: the output has the source's tracks, every sample with identical bytes in
/// order, the key flag of a video sample and the presentation time (within one Matroska tick).
fn validate(f: &Mp4File, src: &File, tracks: &[usize], maps: &[Mapping], out: &File, progress: &Progress) -> Result<StrictValidation, CopyError> {
    let mut d = Demuxer::new(ReadSeekSource::new(out).map_err(io)?).map_err(|e| mismatch(format!("the output is not readable Matroska: {e}")))?;
    if d.file().tracks.len() != tracks.len() {
        return Err(mismatch(format!("the output has {} tracks, the copy {}", d.file().tracks.len(), tracks.len())));
    }
    for (k, (&t, map)) in tracks.iter().zip(maps).enumerate() {
        let (Some(tr), Some(o)) = (f.tracks.get(t), d.file().tracks.get(k)) else { return Err(mismatch(format!("track {t} is missing"))) };
        if o.codec_id != map.codec_id || o.codec_private != map.private {
            return Err(mismatch(format!("track {t}: the codec id or configuration of the output differs ({})", o.codec_id)));
        }
        let expected = video_colour(tr);
        if o.video.as_ref().and_then(|v| v.colour.clone()) != expected {
            return Err(mismatch(format!("track {t}: the colour description of the output differs from the source")));
        }
        let scan = tr.video().and_then(|v| v.field_info).and_then(field);
        if let (Some(v), Some((flag, order))) = (o.video.as_ref(), scan)
            && (v.flag_interlaced != flag || v.field_order != order)
        {
            return Err(mismatch(format!("track {t}: the field order of the output differs from the source")));
        }
        if o.samples.len() != tr.samples.len() {
            return Err(mismatch(format!("track {t}: {} samples in the output, {} in the source", o.samples.len(), tr.samples.len())));
        }
    }
    let mut next = vec![0usize; tracks.len()];
    let mut checked = 0u64;
    while let Some(p) = d.next_packet().map_err(|e| mismatch(format!("reading the output: {e}")))? {
        if checked.is_multiple_of(CANCEL_EVERY as u64) && progress.cancel.load(Ordering::Relaxed) {
            return Err(CopyError::new(Code::Cancelled, "cancelled"));
        }
        let (Some(&t), Some(n)) = (tracks.get(p.track), next.get_mut(p.track)) else { return Err(mismatch(format!("an unexpected output track {}", p.track))) };
        let i = *n;
        *n += 1;
        let tr = f.tracks.get(t).ok_or_else(|| mismatch(format!("track {t} is missing")))?;
        let _ = tr.samples.get(i).ok_or_else(|| mismatch(format!("track {t} has more output packets than source samples")))?;
        // the output order is the write order, which is the decode order of the source track
        let want = f.read_sample(src, t, i).map_err(|e| io(format!("reading track {t} sample {i}: {e}")))?;
        let s = tr.samples.get(i).copied().ok_or_else(|| mismatch(format!("track {t} sample {i} is missing")))?;
        if p.data != want {
            return Err(mismatch(format!("track {t} sample {i}: the bytes differ")));
        }
        if tr.kind == TrackKind::Video && p.keyframe != s.is_sync {
            return Err(mismatch(format!("track {t} sample {i}: the key flag differs")));
        }
        let ns = shifted(tr, s.pts).ok_or_else(|| mismatch(format!("track {t} sample {i}: time out of range")))?;
        if (p.pts_ns - ns).abs() > TICK_NS {
            return Err(mismatch(format!("track {t} sample {i}: time {} ns, source {ns} ns", p.pts_ns)));
        }
        checked += 1;
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    for (k, (&t, n)) in tracks.iter().zip(&next).enumerate() {
        let want = f.tracks.get(t).map_or(0, |tr| tr.samples.len());
        if *n != want {
            return Err(mismatch(format!("track {t} (output track {k}): {n} packets read, {want} expected")));
        }
    }
    let mut not_run = notes(f, tracks);
    let payload_bytes = tracks.iter().filter_map(|&t| f.tracks.get(t)).flat_map(|tr| tr.samples.iter()).map(|s| u64::from(s.size)).sum();
    Ok(StrictValidation {
        result: "PAYLOAD_BIT_EXACT: PASS".into(),
        packets: checked,
        payload_bytes,
        not_run: {
            not_run.insert(0, "VALIDATION_DECODE_NOT_AVAILABLE: the copied streams were not decoded (payloads are byte-identical to the source)".into());
            not_run
        },
    })
}

#[cfg(test)]
pub(super) fn opus_head_for_test(c: &cfa4_isobmff::OpusConfig) -> Vec<u8> {
    opus_head(c)
}

#[cfg(test)]
pub(super) fn vp9_feature_metadata_for_test(c: &VpcConfig) -> Vec<u8> {
    vp9_feature_metadata(c)
}
