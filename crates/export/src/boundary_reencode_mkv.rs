//! Frame-accurate Smart Cut of a Matroska source (R2-08a of `CFA4-SMART-CUT-RENDER-R2`): the
//! boundary re-encode of [`crate::boundary_reencode`] for H.264 and HEVC video in Matroska.
//!
//! The re-encoder itself is not duplicated. The video track of the source is rebuilt as a
//! video-only MP4 (a *bridge*, the same timing rebuild as the Matroska → MP4 copy of R2-05, with
//! every packet unchanged), the MP4 boundary re-encoder and its verification run on the bridge,
//! and the result is written as Matroska together with the audio copied from the source:
//!
//! - the copied whole GOPs are the source packets, bit for bit (checked while writing);
//! - the re-encoded boundary pictures come from the CFA4 encoder, and the output `CodecPrivate`
//!   carries the source parameter sets followed by the encoder's, as the MP4 output's `avcC` does;
//! - the audio is placed by [`plan_mkv_audio`] against the first presented picture, exactly as in
//!   the lossless Matroska copy.
//!
//! The bridge and the intermediate MP4 are anonymous temporary files, removed when dropped.
//! AV1 and MPEG-2 video in Matroska are refused ([`SmartCutError::Unsupported`]).

use std::fs::File;
use std::io::{Cursor, Seek, Write};

use cfa4_isobmff::{CodecConfig, Mp4File, Mp4Writer, TrackConfig, WriteSample, WriterOptions};
use cfa4_matroska::{ByteSource, MkvWriter, MuxOptions, TrackKind, TrackSpec};
use cfa4_smart_edit::capabilities::{Codec, Container};
use cfa4_smart_edit::h264_index::{NalFormat, index_h264};
use cfa4_smart_edit::hevc_index::index_hevc;
use cfa4_smart_edit::media_index::{Packet, StreamIndex};
use cfa4_smart_edit::plan::{ExportExecutionPlan, PLAN_VERSION};
use cfa4_smart_edit::timestamp::Rational;
use serde::{Deserialize, Serialize};

use crate::boundary_reencode::{
    BoundaryEncoding, BoundaryReport, check_mp4_boundary_reencode, execute_mp4_boundary_reencode, incompatible, nals, verify_mp4_boundary_reencode,
};
use crate::smart_cut::{Mp4CopySource, SmartCutError, brand, io};
use crate::smart_cut_cross::{mkv_codec, mp4_video_entry};
use crate::smart_cut_mkv::{MkvAudio, MkvCopySource, plan_mkv_audio};

/// What a Matroska boundary re-encode wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MkvReencodeReport {
    /// The video: pictures written, how many copied and how many re-encoded, the lowest PSNR.
    pub video: BoundaryReport,
    /// Audio blocks written, per copied audio track (in [`MkvAudio::tracks`] order).
    pub audio_frames: Vec<u64>,
    /// The common origin subtracted from every source time, in nanoseconds.
    pub origin_ns: i64,
}

fn unsupported(plan: &ExportExecutionPlan) -> SmartCutError {
    SmartCutError::Unsupported { codec: plan.codec, source: plan.source_container, output: plan.output_container }
}

/// The video-only MP4 of a Matroska source, opened, with the index and the plan rebuilt on it.
struct Bridge {
    file: Mp4File,
    bytes: File,
    index: StreamIndex,
    plan: ExportExecutionPlan,
}

/// `ns` of a media time.
fn media_ns(value: i64, tb: Rational) -> Option<i64> {
    let ns = i128::from(value) * i128::from(tb.num) * 1_000_000_000 / i128::from(tb.den.max(1));
    i64::try_from(ns).ok()
}

/// The sample without the parameter sets (H.264 SPS/PPS, HEVC VPS/SPS/PPS) that are byte-identical
/// to the sets of the codec configuration: a Matroska remux repeats them in the key pictures, the
/// decoder reads them from `CodecPrivate` all the same. A set that differs (another content, or a
/// redefinition of an id) is a change of the stream's parameters and is refused (R2-08d).
pub(crate) fn strip_redundant_sets(data: &[u8], config: &CodecConfig) -> Result<Vec<u8>, SmartCutError> {
    let (length_size, hevc, sets): (u8, bool, Vec<&[u8]>) = match config {
        CodecConfig::Avc(avc) => (avc.length_size, false, avc.sps.iter().chain(&avc.pps).map(Vec::as_slice).collect()),
        CodecConfig::Hevc(hvcc) => (hvcc.length_size, true, hvcc.arrays.iter().flat_map(|a| a.nalus.iter().map(Vec::as_slice)).collect()),
        _ => return Ok(data.to_vec()),
    };
    let is_set = |nal: &[u8]| match nal.first() {
        Some(b) if hevc => matches!((b >> 1) & 0x3f, 32..=34),
        Some(b) => matches!(b & 0x1f, 7 | 8),
        None => false,
    };
    let units = nals(data, length_size)?;
    if !units.iter().any(|n| is_set(n)) {
        return Ok(data.to_vec());
    }
    let mut out = Vec::with_capacity(data.len());
    for nal in units {
        if is_set(nal) {
            if sets.contains(&nal) {
                continue;
            }
            return Err(incompatible(
                "the boundary re-encode cannot be spliced with the copied stream: an in-band parameter set differs from the configuration".to_string(),
            ));
        }
        let len = u32::try_from(nal.len()).map_err(|_| incompatible("a NAL unit is too long".to_string()))?;
        let prefix = len.to_be_bytes();
        out.extend_from_slice(prefix.get(4 - usize::from(length_size)..).ok_or_else(|| incompatible("bad NAL length size".to_string()))?);
        out.extend_from_slice(nal);
    }
    Ok(out)
}

/// The standard frame rates (numerator, denominator) a Matroska source is snapped to.
const STANDARD_RATES: [(u32, u32); 9] = [(24000, 1001), (24, 1), (25, 1), (30000, 1001), (30, 1), (48, 1), (50, 1), (60000, 1001), (60, 1)];

/// R2-08e: the nominal-rate grid of presentation times counted in `1/timescale` ticks, when they
/// follow one within one tick but are not evenly spaced themselves (Matroska counts milliseconds,
/// so 24000/1001 fps alternates 41 and 42 ms). Returns the MP4 timescale (the rate's numerator)
/// and the constant picture duration (its denominator); `None` when the times are already even, or
/// when any picture is more than one tick off the grid (a real variable frame rate: refused later).
pub(crate) fn nominal_grid(sorted: &[i64], timescale: u32, default_duration_ns: Option<u64>) -> Option<(u32, i64)> {
    let n = sorted.len();
    if n < 3 || sorted.windows(2).map(|w| w[1] - w[0]).collect::<std::collections::BTreeSet<_>>().len() < 2 {
        return None;
    }
    // the rate: the DefaultDuration when the track has one, else the median distance of the pictures
    let mut gaps: Vec<i64> = sorted.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    let ticks = |num: u32, den: u32| f64::from(timescale) * f64::from(den) / f64::from(num);
    let want = match default_duration_ns {
        Some(ns) => ns as f64 * f64::from(timescale) / 1e9,
        None => gaps[gaps.len() / 2] as f64,
    };
    let &(num, den) = STANDARD_RATES.iter().min_by(|a, b| (ticks(a.0, a.1) - want).abs().total_cmp(&(ticks(b.0, b.1) - want).abs()))?;
    if (ticks(num, den) - want).abs() > 1.0 {
        return None;
    }
    // every picture within one tick of the grid that starts at the first one
    let (t, n_, d_) = (i128::from(timescale), i128::from(num), i128::from(den));
    let first = i128::from(sorted[0]);
    let on_grid = sorted.iter().enumerate().all(|(r, &p)| {
        let ideal = first * n_ + r as i128 * t * d_;
        (i128::from(p) * n_ - ideal).abs() <= n_
    });
    on_grid.then_some((num, i64::from(den)))
}

fn bridge<S: ByteSource + ?Sized>(plan: &ExportExecutionPlan, index: &StreamIndex, source: &MkvCopySource<'_, S>) -> Result<Bridge, SmartCutError> {
    if plan.plan_version != PLAN_VERSION {
        return Err(SmartCutError::PlanVersion { found: plan.plan_version });
    }
    if plan.segments.iter().any(|s| s.source.is_some()) {
        return Err(SmartCutError::TimelinePlan);
    }
    let output_ok = crate::smart_cut_mkv::output_doc_type(plan.codec, plan.output_container) == Some("matroska");
    if !matches!(plan.codec, Codec::H264 | Codec::Hevc)
        || plan.source_container != Container::Matroska
        || !output_ok
        || index.codec != plan.codec
        || source.video.codec != plan.codec
    {
        return Err(unsupported(plan));
    }
    let track = source.file.tracks.get(source.video.track).ok_or(SmartCutError::NoTrack { track: source.video.track })?;
    let id = u32::try_from(track.number).unwrap_or(u32::MAX);
    if index.stream_id != id {
        return Err(SmartCutError::WrongStream { expected: id, found: index.stream_id });
    }
    let n = track.samples.len();
    if index.frames.len() != n || n == 0 {
        return Err(SmartCutError::StaleIndex { detail: format!("{} indexed pictures, {n} frames in track {id}", index.frames.len()) });
    }
    // the MP4 timescale is the Matroska timebase (as in the cross-container copy)
    let (num, den) = track.timebase;
    let timescale = u32::try_from(den).ok().filter(|_| num == 1).ok_or(SmartCutError::Timestamps { decode_index: 0 })?;
    let pts: Vec<i64> = track.samples.iter().map(|s| s.pts).collect();
    let mut sorted = pts.clone();
    sorted.sort_unstable();
    if sorted.windows(2).any(|w| w[0] == w[1]) {
        return Err(SmartCutError::Timestamps { decode_index: 0 });
    }
    // millisecond timestamps of a 23.976 fps source alternate 41 and 42 ms: the nominal rate's grid
    let grid = nominal_grid(&sorted, timescale, track.default_duration_ns);
    let (timescale, pts, sorted, grid_step) = match grid {
        Some((scale, step)) => {
            let rank = |p: i64| sorted.binary_search(&p).unwrap_or(0) as i64;
            (scale, pts.iter().map(|&p| rank(p) * step).collect::<Vec<i64>>(), (0..sorted.len() as i64).map(|r| r * step).collect::<Vec<i64>>(), Some(step))
        }
        None => (timescale, pts, sorted, None),
    };
    // decode times: the sorted presentation times, delayed so that no picture is decoded after it
    // is presented
    let shift = sorted.iter().zip(&pts).map(|(s, p)| s - p).max().unwrap_or(0).max(0);
    let base = sorted[0] - shift;
    let dts: Vec<i64> = sorted.iter().map(|s| s - shift - base).collect();
    let last_duration = grid_step.or_else(|| {
        track.samples.last().map(|s| i64::try_from(s.duration).unwrap_or(0)).filter(|&d| d > 0).or_else(|| (n > 1).then(|| sorted[n - 1] - sorted[n - 2]))
    });
    let mut durations = Vec::with_capacity(n);
    for k in 0..n {
        let d = match dts.get(k + 1) {
            Some(next) => next - dts[k],
            None => last_duration.ok_or(SmartCutError::Timestamps { decode_index: k as u64 })?,
        };
        durations.push(u32::try_from(d).ok().filter(|&d| d > 0).ok_or(SmartCutError::Timestamps { decode_index: k as u64 })?);
    }
    let entry = mp4_video_entry(&source.video.config, track)?;
    let mp4 = brand(Container::Mp4).ok_or(SmartCutError::NotLossless)?;
    let mut file = tempfile::tempfile().map_err(io)?;
    {
        let mut w = Mp4Writer::new(&mut file, WriterOptions::new(mp4)).map_err(io)?;
        let mut cfg = TrackConfig::new(entry, timescale);
        cfg.language = track.language.clone();
        cfg.media_start = (shift > 0).then_some(shift);
        let t = w.add_track(cfg).map_err(io)?;
        for d in 0..n {
            let data = source.file.read_sample(source.bytes, source.video.track, d).map_err(io)?;
            let data = strip_redundant_sets(&data, &source.video.config).map_err(|e| match e {
                SmartCutError::Incompatible { detail } => SmartCutError::Incompatible { detail: format!("packet {d}: {detail}") },
                other => other,
            })?;
            let offset = i32::try_from(pts[d] - base - dts[d]).map_err(|_| SmartCutError::Timestamps { decode_index: d as u64 })?;
            w.write_sample(t, WriteSample { data: &data, duration: durations[d], composition_offset: offset, is_sync: track.samples[d].keyframe })
                .map_err(io)?;
        }
        w.finish().map_err(io)?;
    }
    let mp4_file = cfa4_isobmff::open(&file).map_err(io)?;
    let mt = mp4_file.tracks.first().ok_or(SmartCutError::NoTrack { track: 0 })?;
    let mut data = Vec::with_capacity(mt.samples.len());
    for i in 0..mt.samples.len() {
        data.push(mp4_file.read_sample(&file, 0, i).map_err(io)?);
    }
    let packets = mt.samples.iter().zip(&data).map(|(x, d)| Packet { data: d, pts: Some(x.pts), dts: Some(x.dts), keyframe: x.is_sync });
    let tb = Rational::new(1, i64::from(timescale));
    let stream = match &source.video.config {
        CodecConfig::Avc(avc) => {
            let ps: Vec<&[u8]> = avc.sps.iter().chain(&avc.pps).map(Vec::as_slice).collect();
            index_h264(mt.id, tb, NalFormat::LengthPrefixed(avc.length_size), &ps, packets)
        }
        CodecConfig::Hevc(hvcc) => {
            let ps: Vec<&[u8]> = hvcc.arrays.iter().flat_map(|a| a.nalus.iter().map(Vec::as_slice)).collect();
            index_hevc(mt.id, tb, NalFormat::LengthPrefixed(hvcc.length_size), &ps, packets)
        }
        _ => return Err(unsupported(plan)),
    }
    .map_err(|e| SmartCutError::StaleIndex { detail: format!("the bridge does not index: {e:?}") })?;
    // the plan's spans (decode and presentation positions) carry over unchanged: the bridge keeps
    // the packets, their order and their presentation order
    let mut plan2 = plan.clone();
    plan2.source_container = Container::Mp4;
    plan2.output_container = Container::Mp4;
    for s in &mut plan2.segments {
        s.stream_id = mt.id;
    }
    // the duration of the planned pictures on the bridge's timebase
    let d = plan.expected_duration;
    let ticks = i128::from(d.value) * i128::from(d.timebase.num) * i128::from(timescale) / i128::from(d.timebase.den.max(1));
    plan2.expected_duration.value = i64::try_from(ticks).map_err(|_| SmartCutError::Timestamps { decode_index: 0 })?;
    if let Some(step) = grid_step {
        // on the nominal grid every planned picture is shown for exactly one step
        let pictures: u64 = plan.segments.iter().map(|s| s.presentation.count()).sum();
        plan2.expected_duration.value = i64::try_from(pictures).ok().and_then(|p| p.checked_mul(step)).ok_or(SmartCutError::Timestamps { decode_index: 0 })?;
    }
    plan2.expected_duration.timebase = stream.timebase;
    Ok(Bridge { file: mp4_file, bytes: file, index: stream, plan: plan2 })
}

/// Check, without writing the output, that [`execute_mkv_boundary_reencode`] can run `plan`: the
/// MP4 boundary re-encoder's refusals (interlaced, 10-bit, variable frame rate…), on the bridge.
pub fn check_mkv_boundary_reencode<S: ByteSource + ?Sized>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &MkvCopySource<'_, S>,
    encoding: &BoundaryEncoding,
) -> Result<(), SmartCutError> {
    let b = bridge(plan, index, source)?;
    check_mp4_boundary_reencode(&b.plan, &b.index, &Mp4CopySource { file: &b.file, bytes: &b.bytes, track: 0 }, encoding)
}

/// The presented video interval of a frame-accurate `plan` (source nanoseconds), for
/// [`plan_mkv_audio`]: from the first presented picture for the planned duration.
pub fn mkv_reencode_interval(plan: &ExportExecutionPlan) -> Result<(i64, i64), SmartCutError> {
    let first = plan.segments.first().ok_or(SmartCutError::NotLossless)?;
    let start = media_ns(first.source_in.value, first.source_in.timebase).ok_or(SmartCutError::Timestamps { decode_index: 0 })?;
    let d = plan.expected_duration;
    let len = media_ns(d.value, d.timebase).ok_or(SmartCutError::Timestamps { decode_index: 0 })?;
    Ok((start, start.saturating_add(len)))
}

/// Plan the audio of a frame-accurate `plan` the way the lossless copy plans it.
pub fn plan_mkv_reencode_audio<S: ByteSource + ?Sized>(plan: &ExportExecutionPlan, source: &MkvCopySource<'_, S>) -> Result<MkvAudio, SmartCutError> {
    let (start, end) = mkv_reencode_interval(plan)?;
    plan_mkv_audio(source.file, source.bytes, plan.output_container, start, end)
}

/// Write a frame-accurate `plan` (whole GOPs copied, boundary pictures re-encoded) and the
/// planned `audio` of a Matroska `source` as a new Matroska file, checked before it is returned:
/// the MP4 verification of the bridge (copied packets are the source packets, every re-encoded
/// picture above the PSNR threshold) and a read-back of the Matroska output.
pub fn execute_mkv_boundary_reencode<S: ByteSource + ?Sized>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &MkvCopySource<'_, S>,
    audio: &MkvAudio,
    encoding: &BoundaryEncoding,
) -> Result<(Vec<u8>, MkvReencodeReport), SmartCutError> {
    let fail = |detail: String| SmartCutError::Verification { detail };
    let b = bridge(plan, index, source)?;
    let src = Mp4CopySource { file: &b.file, bytes: &b.bytes, track: 0 };
    let tmp = tempfile::tempfile().map_err(io)?;
    let (mut written, _) = execute_mp4_boundary_reencode(&b.plan, &b.index, &src, encoding, tmp)?;
    written.flush().map_err(io)?;
    written.rewind().map_err(io)?;
    let video = verify_mp4_boundary_reencode(&b.plan, &b.index, &src, encoding, &written)?;
    // the re-encoded video, as the MP4 stage wrote it
    let mid = cfa4_isobmff::open(&written).map_err(io)?;
    let [mt] = mid.tracks.as_slice() else {
        return Err(fail(format!("the intermediate file has {} tracks, expected 1", mid.tracks.len())));
    };
    let entry = mt.entries.first().ok_or_else(|| fail("the intermediate file has no sample entry".into()))?;
    let (codec_id, private) = mkv_codec(entry).ok_or_else(|| unsupported(plan))?;
    let (start_ns, _) = mkv_reencode_interval(plan)?;
    let ts = i128::from(mt.timescale.max(1));
    let first_pts = mt.samples.iter().map(|s| s.pts).min().unwrap_or(0);
    let scale = source.file.info.timestamp_scale.max(1);
    let round = |ns: i128| -> i128 {
        let s = i128::from(scale);
        (ns + s / 2).div_euclid(s) * s
    };
    let src_track = source.file.tracks.get(source.video.track).ok_or(SmartCutError::NoTrack { track: source.video.track })?;
    let mut origin = i128::from(start_ns);
    for a in &audio.tracks {
        let t = source.file.tracks.get(a.track).ok_or(SmartCutError::NoTrack { track: a.track })?;
        let s = t.samples.get(a.first).ok_or(SmartCutError::NoTrack { track: a.track })?;
        origin = origin.min(i128::from(t.ticks_to_ns(s.pts)));
    }
    let mut video_spec = crate::smart_cut_mkv::spec(src_track);
    video_spec.codec_id = codec_id.into();
    video_spec.codec_private = private;
    // the re-encoded pictures keep the source's frame durations only on average
    video_spec.default_duration_ns = None;
    let mut specs: Vec<TrackSpec> = vec![video_spec];
    specs.extend(audio.tracks.iter().map(|a| crate::smart_cut_mkv::spec(&source.file.tracks[a.track])));
    let opts = MuxOptions { doc_type: "matroska".into(), timestamp_scale: scale, ..MuxOptions::default() };
    let mut w = MkvWriter::new(Cursor::new(Vec::new()), specs, opts).map_err(io)?;

    // blocks: (written ns, output track, source track, frame); video frames of the intermediate file
    let mut blocks: Vec<(i64, usize, usize, usize)> = Vec::new();
    for (k, s) in mt.samples.iter().enumerate() {
        let exact = i128::from(start_ns) + i128::from(s.pts - first_pts) * 1_000_000_000 / ts;
        blocks.push((i64::try_from(round(exact) - round(origin)).map_err(|_| SmartCutError::Timestamps { decode_index: k as u64 })?, 0, 0, k));
    }
    for (k, a) in audio.tracks.iter().enumerate() {
        let t = &source.file.tracks[a.track];
        for f in a.first..=a.last {
            blocks.push((t.ticks_to_ns(t.samples[f].pts) - i64::try_from(origin).unwrap_or(0), k + 1, a.track, f));
        }
    }
    // video in decode order, each frame at the smallest time from it onwards (never ahead of its references)
    let mut floor = i64::MAX;
    for blk in blocks.iter_mut().rev().filter(|x| x.1 == 0) {
        floor = floor.min(blk.0);
        blk.0 = floor;
    }
    let mut order: Vec<(i64, u8, usize)> = blocks.iter().enumerate().map(|(n, x)| (x.0, u8::from(x.1 != 0), n)).collect();
    order.sort_unstable();
    let mut report = MkvReencodeReport { video: video.clone(), audio_frames: vec![0; audio.tracks.len()], origin_ns: i64::try_from(origin).unwrap_or(0) };
    for (_, _, n) in order {
        let (_, out_track, track, frame) = blocks[n];
        if out_track == 0 {
            let s = &mt.samples[frame];
            let data = mid.read_sample(&written, 0, frame).map_err(io)?;
            // the block time is the presentation time, which the floor above moved only for ordering
            let exact = i128::from(start_ns) + i128::from(s.pts - first_pts) * 1_000_000_000 / ts;
            let pts = i64::try_from(round(exact) - round(origin)).map_err(|_| SmartCutError::Timestamps { decode_index: frame as u64 })?;
            w.write_frame(0, pts, s.is_sync, &data, None).map_err(io)?;
        } else {
            let t = &source.file.tracks[track];
            let s = &t.samples[frame];
            let data = source.file.read_sample(source.bytes, track, frame).map_err(io)?;
            let duration = (s.duration > 0).then(|| u64::try_from(t.ticks_to_ns(i64::try_from(s.duration).unwrap_or(0))).unwrap_or(0));
            w.write_frame(out_track, t.ticks_to_ns(s.pts) - i64::try_from(origin).unwrap_or(0), s.keyframe, &data, duration).map_err(io)?;
            report.audio_frames[out_track - 1] += 1;
        }
    }
    let out = w.finish().map_err(io)?.into_inner();
    // read the output back against the intermediate video and the source audio
    let back = cfa4_matroska::open(out.as_slice()).map_err(|e| fail(format!("the output does not open: {e}")))?;
    if back.tracks.len() != 1 + audio.tracks.len() {
        return Err(fail(format!("the output has {} tracks, expected {}", back.tracks.len(), 1 + audio.tracks.len())));
    }
    let v = &back.tracks[0];
    if v.kind != TrackKind::Video || v.samples.len() != mt.samples.len() {
        return Err(fail(format!("{} video frames written, {} expected", v.samples.len(), mt.samples.len())));
    }
    let mut written_keys: Vec<(bool, Vec<u8>)> = Vec::with_capacity(v.samples.len());
    for j in 0..v.samples.len() {
        written_keys.push((v.samples[j].keyframe, back.read_sample(out.as_slice(), 0, j).map_err(|e| fail(format!("video frame {j}: {e}")))?));
    }
    // the Matroska video is in decode order, as written
    for (j, (key, data)) in written_keys.iter().enumerate() {
        let want = mid.read_sample(&written, 0, j).map_err(io)?;
        if *key != mt.samples[j].is_sync || *data != want {
            return Err(fail(format!("video frame {j} differs from the verified re-encode")));
        }
    }
    for (k, a) in audio.tracks.iter().enumerate() {
        let o = &back.tracks[k + 1];
        if o.samples.len() != a.last - a.first + 1 {
            return Err(fail(format!("audio track {k}: {} frames written, {} planned", o.samples.len(), a.last - a.first + 1)));
        }
        for j in 0..o.samples.len() {
            let got = back.read_sample(out.as_slice(), k + 1, j).map_err(|e| fail(format!("audio track {k} frame {j}: {e}")))?;
            let want = source.file.read_sample(source.bytes, a.track, a.first + j).map_err(io)?;
            if got != want {
                return Err(fail(format!("audio track {k} frame {j} differs from the source")));
            }
        }
    }
    Ok((out, report))
}
