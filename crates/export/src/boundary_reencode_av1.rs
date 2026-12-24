//! Boundary re-encode of AV1 (K12 of `CFA4-LOSSLESS-MEDIA-TOOLS-001`): the AV1 side of
//! [`crate::boundary_reencode`]. Whole GOPs are copied temporal unit for temporal unit; only the
//! pictures between a cut and the nearest clean access point are decoded with the CFA4 AV1
//! decoder and re-encoded with the CFA4 AV1 encoder (Main profile, 8 or 10 bits, 4:2:0).
//!
//! - **One stream, one sample entry:** the output `av1C` is the source's, so a player configured
//!   from it still opens the stream. A re-encoded segment starts with a key frame that carries the
//!   encoder's own sequence header in band (a new coded video sequence). A copied run after a
//!   re-encoded one therefore has to bring its own sequence header in band, otherwise a decoder
//!   would go on with the encoder's; a plan where it does not is refused before writing.
//! - **Metadata:** the metadata OBUs (HDR) of the source key frame are written unchanged into the
//!   re-encoded key frame; a metadata OBU on any other re-encoded picture (per-frame HDR10+,
//!   captions) refuses the plan, because the re-encode cannot reproduce it.
//! - **Compatibility first (SCE-001 §8):** Main profile, 4:2:0 at 8 or 10 bits, no film grain, no
//!   scalability, a fixed frame rate, OBUs with size fields. Anything else is refused before
//!   writing.
//! - **Validation:** [`verify`] reopens the output, checks the copied samples and the timeline,
//!   decodes the whole output and compares every re-encoded picture with its source picture
//!   (luma PSNR).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Seek, Write};

use cfa4_av1::encode::{ColorConfig, Encoder, EncoderConfig, Packet as EncodedPacket, RateControl, YuvFrame};
use cfa4_isobmff::{Av1Config, ByteSource, CodecConfig, Mp4Writer, TrackConfig, WriteSample, WriterOptions};
use cfa4_smart_edit::av1_index::Av1AccessPoints;
use cfa4_smart_edit::media_index::StreamIndex;
use cfa4_smart_edit::plan::ExportExecutionPlan;

use crate::boundary_reencode::{BoundaryEncoding, BoundaryReport, Prepared, Seg, check_output_samples, incompatible, prepare};
use crate::smart_cut::{Mp4CopySource, SmartCutError, brand, check_av1_access_point, io};

const OBU_SEQUENCE_HEADER: u8 = 1;
const OBU_TEMPORAL_DELIMITER: u8 = 2;
const OBU_METADATA: u8 = 5;
/// The temporal delimiter the encoder starts every unit with (MP4 samples carry none).
const TEMPORAL_DELIMITER: [u8; 2] = [(OBU_TEMPORAL_DELIMITER << 3) | 2, 0];

/// One OBU of a temporal unit: its type and the byte range of the whole OBU (header and payload).
struct Span {
    kind: u8,
    range: std::ops::Range<usize>,
}

/// `leb128()` (§4.10.5): the value and its length in bytes.
fn leb128(data: &[u8]) -> Option<(usize, usize)> {
    let mut value = 0u64;
    for (i, &b) in data.iter().take(8).enumerate() {
        value |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return usize::try_from(value).ok().map(|v| (v, i + 1));
        }
    }
    None
}

/// The OBUs of a temporal unit (low-overhead format). Every OBU needs a size field.
fn spans(data: &[u8]) -> Result<Vec<Span>, SmartCutError> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        let header = *data.get(at).ok_or_else(|| incompatible("truncated OBU"))?;
        if header & 0x02 == 0 {
            return Err(incompatible("an OBU without a size field"));
        }
        let extension = usize::from(header & 0x04 != 0);
        let size_at = at.checked_add(1 + extension).ok_or_else(|| incompatible("truncated OBU"))?;
        let (size, n) = data.get(size_at..).and_then(leb128).ok_or_else(|| incompatible("an OBU size that does not parse"))?;
        let end = size_at
            .checked_add(n)
            .and_then(|e| e.checked_add(size))
            .filter(|&e| e <= data.len())
            .ok_or_else(|| incompatible("an OBU past the end of its unit"))?;
        out.push(Span { kind: (header >> 3) & 0x0f, range: at..end });
        at = end;
    }
    Ok(out)
}

/// The encoder settings that match the source stream, or why there are none.
fn encoder_config(av1c: &Av1Config, width: u32, height: u32, rate: (u32, u32), encoding: &BoundaryEncoding) -> Result<EncoderConfig, SmartCutError> {
    if !encoding.crf.is_finite() || !(0.0..=51.0).contains(&encoding.crf) || !encoding.min_psnr.is_finite() {
        return Err(SmartCutError::Encode { detail: format!("crf {} (0–51) and min_psnr {} must be finite", encoding.crf, encoding.min_psnr) });
    }
    if av1c.config_obus.is_empty() {
        return Err(incompatible("the source av1C carries no sequence header"));
    }
    let mut dec = cfa4_av1::Decoder::with_threads(1);
    dec.decode(&av1c.config_obus).map_err(|e| SmartCutError::Decode { detail: format!("source sequence header: {e}") })?;
    let seq = dec.sequence_header().ok_or_else(|| incompatible("the source av1C carries no sequence header"))?;
    let color = &seq.color;
    if seq.profile != 0 {
        return Err(incompatible(format!("AV1 profile {} (the encoder writes Main)", seq.profile)));
    }
    if color.mono_chrome || (color.subsampling_x, color.subsampling_y) != (1, 1) || !matches!(color.bit_depth, 8 | 10) {
        return Err(incompatible("only 4:2:0 sources of 8 or 10 bits can be re-encoded at a boundary"));
    }
    if seq.film_grain_params_present {
        return Err(incompatible("film grain sources cannot be re-encoded at a boundary (the grain would be baked in)"));
    }
    if seq.op_idc != 0 || seq.operating_points_cnt_minus_1 != 0 {
        return Err(incompatible("scalable AV1 streams cannot be re-encoded at a boundary"));
    }
    if width == 0 || height == 0 || width > 16384 || height > 8704 {
        return Err(incompatible(format!("picture size {width}×{height} is outside what the encoder writes")));
    }
    let mut cfg = EncoderConfig::new(width, height, rate.0.max(1), rate.1.max(1));
    cfg.bit_depth = color.bit_depth;
    cfg.rate = RateControl::Crf(encoding.crf);
    cfg.keyint = 0;
    cfg.threads = encoding.threads;
    // a single-threaded export gets one tile, so its output is repeatable
    cfg.tiles = if encoding.threads == 1 { 1 } else { 0 };
    cfg.color = ColorConfig {
        primaries: color.color_primaries,
        transfer: color.transfer_characteristics,
        matrix: color.matrix_coefficients,
        full_range: color.color_range,
    };
    Ok(cfg)
}

/// The source pictures of a re-encoded segment, decoded on demand in presentation order.
struct BoundaryDecoder<'s, 'a, S: ByteSource + ?Sized> {
    source: &'s Mp4CopySource<'a, S>,
    decoder: cfa4_av1::Decoder,
    next: usize,
    last: usize,
    wanted: BTreeSet<i64>,
    ready: VecDeque<cfa4_av1::Picture>,
    flushed: bool,
    delivered: usize,
}

impl<'s, 'a, S: ByteSource + ?Sized> BoundaryDecoder<'s, 'a, S> {
    fn new(source: &'s Mp4CopySource<'a, S>, av1c: &Av1Config, decode_first: usize, decode_last: usize, pictures: &[usize]) -> Result<Self, SmartCutError> {
        let mut decoder = cfa4_av1::Decoder::with_threads(1);
        decoder.decode(&av1c.config_obus).map_err(|e| SmartCutError::Decode { detail: e.to_string() })?;
        let track = source.file.tracks.get(source.track).ok_or(SmartCutError::NoTrack { track: source.track })?;
        let mut wanted = BTreeSet::new();
        for &d in pictures {
            wanted.insert(track.samples.get(d).map(|s| s.pts).ok_or(SmartCutError::Timestamps { decode_index: d as u64 })?);
        }
        Ok(BoundaryDecoder { source, decoder, next: decode_first, last: decode_last, wanted, ready: VecDeque::new(), flushed: false, delivered: 0 })
    }

    /// The next wanted picture, or `None` after the last one.
    fn next_picture(&mut self) -> Result<Option<cfa4_av1::Picture>, SmartCutError> {
        let decode_err = |e: cfa4_av1::Error| SmartCutError::Decode { detail: e.to_string() };
        loop {
            if let Some(p) = self.ready.pop_front() {
                self.delivered += 1;
                return Ok(Some(p));
            }
            if self.flushed {
                if self.delivered != self.wanted.len() {
                    return Err(SmartCutError::Decode { detail: format!("{} of {} boundary pictures decoded", self.delivered, self.wanted.len()) });
                }
                return Ok(None);
            }
            let pictures = if self.next <= self.last {
                let d = self.next;
                self.next += 1;
                let track = self.source.file.tracks.get(self.source.track).ok_or(SmartCutError::NoTrack { track: self.source.track })?;
                let pts = track.samples.get(d).map(|s| s.pts).ok_or(SmartCutError::Timestamps { decode_index: d as u64 })?;
                let data = self.source.file.read_sample(self.source.bytes, self.source.track, d).map_err(io)?;
                self.decoder.decode_pts(&data, pts).map_err(decode_err)?
            } else {
                self.flushed = true;
                self.decoder.flush_result().map_err(decode_err)?
            };
            self.ready.extend(pictures.into_iter().filter(|p| self.wanted.contains(&p.pts)));
        }
    }
}

fn planes(p: &cfa4_av1::Picture, bit_depth: u8) -> Result<YuvFrame<'_>, SmartCutError> {
    if p.mono_chrome || (p.subsampling_x, p.subsampling_y) != (1, 1) {
        return Err(incompatible("the boundary pictures are not 4:2:0"));
    }
    if p.bit_depth != bit_depth {
        return Err(incompatible("the boundary pictures change bit depth"));
    }
    let [y, u, v] = &p.planes;
    Ok(YuvFrame::U16 { y, u, v, y_stride: p.plane_width(0) as usize, uv_stride: p.plane_width(1) as usize })
}

/// Luma PSNR of two pictures of the same size and bit depth (99 dB when identical).
fn luma_psnr(a: &cfa4_av1::Picture, b: &cfa4_av1::Picture) -> Option<f64> {
    if (a.width, a.height, a.bit_depth) != (b.width, b.height, b.bit_depth) || a.planes[0].len() != b.planes[0].len() {
        return None;
    }
    let n = (a.width as usize).checked_mul(a.height as usize)?;
    if a.planes[0].len() < n || n == 0 {
        return None;
    }
    let sse: u64 = a.planes[0].iter().zip(&b.planes[0]).take(n).map(|(x, y)| u64::from(x.abs_diff(*y)).pow(2)).sum();
    if sse == 0 {
        return Some(99.0);
    }
    let peak = f64::from((1u32 << a.bit_depth.min(16)) - 1);
    Some(10.0 * (peak * peak / (sse as f64 / n as f64)).log10())
}

struct Setup<'a> {
    p: Prepared<'a>,
    av1c: &'a Av1Config,
    cfg: Option<EncoderConfig>,
    /// The source metadata OBUs of each re-encoded segment (by segment index), written into its key frame.
    metadata: BTreeMap<usize, Vec<u8>>,
}

fn setup<'a, S: ByteSource + ?Sized>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &Mp4CopySource<'a, S>,
    encoding: &BoundaryEncoding,
) -> Result<Setup<'a>, SmartCutError> {
    let p = prepare(plan, index, source)?;
    let CodecConfig::Av1(av1c) = &p.entry.codec else {
        return Err(SmartCutError::Unsupported { codec: plan.codec, source: plan.source_container, output: plan.output_container });
    };
    // every planned packet keeps the access point of the index; a copied run after a boundary
    // brings its own sequence header
    let mut access = Av1AccessPoints::new(&av1c.config_obus);
    let mut metadata = BTreeMap::new();
    for (i, seg) in p.segs.iter().enumerate() {
        let (first, last) = match *seg {
            Seg::Copy { first, last } => (first, last),
            Seg::Reencode { decode_first, decode_last, .. } => (decode_first, decode_last),
        };
        let after_boundary = i > 0 && matches!(p.segs.get(i - 1), Some(Seg::Reencode { .. })) && matches!(seg, Seg::Copy { .. });
        let mut kept = Vec::new();
        for d in first..=last {
            let data = source.file.read_sample(source.bytes, source.track, d).map_err(io)?;
            if let Some(frame) = index.frames.get(d) {
                check_av1_access_point(d, access.next(&data), frame)?;
            }
            let units = spans(&data)?;
            if after_boundary && d == first && !units.iter().any(|u| u.kind == OBU_SEQUENCE_HEADER) {
                return Err(incompatible(format!("the copy after a boundary starts at packet {d}, which has no sequence header in band")));
            }
            if matches!(seg, Seg::Reencode { .. }) {
                for u in units.iter().filter(|u| u.kind == OBU_METADATA) {
                    if d != first {
                        return Err(incompatible(format!("packet {d} carries a metadata OBU the re-encode cannot reproduce")));
                    }
                    kept.extend_from_slice(data.get(u.range.clone()).ok_or_else(|| incompatible("truncated OBU"))?);
                }
            }
        }
        if matches!(seg, Seg::Reencode { .. }) {
            metadata.insert(i, kept);
        }
    }
    let mut reencoded = p.segs.iter().filter_map(|s| match s {
        Seg::Reencode { pictures, .. } => Some(pictures),
        Seg::Copy { .. } => None,
    });
    let Some(first) = reencoded.next() else { return Ok(Setup { p, av1c, cfg: None, metadata }) };
    // one frame rate: the encoder signals a fixed one
    let frame = first.first().and_then(|&d| p.durations.get(d)).copied().unwrap_or(1);
    for pictures in std::iter::once(first).chain(reencoded) {
        if pictures.iter().any(|&d| p.durations.get(d) != Some(&frame)) {
            return Err(incompatible("the re-encoded pictures have a variable frame rate"));
        }
    }
    let (width, height) = p.entry.video.as_ref().map_or((0, 0), |v| (u32::from(v.width), u32::from(v.height)));
    let (mut num, mut den) = (p.track.timescale, frame.max(1));
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    if a > 1 {
        (num, den) = (num / a, den / a);
    }
    let cfg = encoder_config(av1c, width, height, (num, den), encoding)?;
    Ok(Setup { p, av1c, cfg: Some(cfg), metadata })
}

/// The refusals [`execute`] makes before it writes.
pub(crate) fn check<S: ByteSource + ?Sized>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &Mp4CopySource<'_, S>,
    encoding: &BoundaryEncoding,
) -> Result<(), SmartCutError> {
    setup(plan, index, source, encoding).map(|_| ())
}

/// The re-encoded temporal unit as an MP4 sample: without the temporal delimiter, with the source
/// metadata OBUs after the sequence header.
fn sample_of(packet: &EncodedPacket, metadata: &[u8]) -> Result<Vec<u8>, SmartCutError> {
    let body =
        packet.data.strip_prefix(&TEMPORAL_DELIMITER).ok_or_else(|| SmartCutError::Encode { detail: "the encoder wrote no temporal delimiter".into() })?;
    if metadata.is_empty() || !packet.keyframe {
        return Ok(body.to_vec());
    }
    let units = spans(body)?;
    let at = units.iter().find(|u| u.kind == OBU_SEQUENCE_HEADER).map_or(0, |u| u.range.end);
    let mut out = Vec::with_capacity(body.len() + metadata.len());
    out.extend_from_slice(body.get(..at).unwrap_or_default());
    out.extend_from_slice(metadata);
    out.extend_from_slice(body.get(at..).unwrap_or_default());
    Ok(out)
}

/// [`crate::boundary_reencode::execute_mp4_boundary_reencode`] of an AV1 plan.
pub(crate) fn execute<W: Write + Seek, S: ByteSource + ?Sized>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &Mp4CopySource<'_, S>,
    encoding: &BoundaryEncoding,
    out: W,
) -> Result<(W, BoundaryReport), SmartCutError> {
    let Setup { p, av1c: source_av1c, cfg, metadata } = setup(plan, index, source, encoding)?;
    let track = p.track;
    let mut entry = p.entry.clone();
    if let Some(cfg) = &cfg {
        let probe = Encoder::new(cfg.clone()).map_err(|e| SmartCutError::Encode { detail: e.to_string() })?;
        let enc = Av1Config::parse(&probe.av1c()).map_err(|e| SmartCutError::Encode { detail: e.to_string() })?;
        let mut av1c = source_av1c.clone();
        av1c.seq_level_idx_0 = av1c.seq_level_idx_0.max(enc.seq_level_idx_0);
        entry.codec = CodecConfig::Av1(av1c);
    }
    let brand = brand(plan.output_container).ok_or(SmartCutError::NotLossless)?;
    let mut w = Mp4Writer::new(out, WriterOptions::new(brand)).map_err(io)?;
    let mut tcfg = TrackConfig::new(entry, track.timescale);
    tcfg.language = track.language.clone();
    tcfg.media_start = (p.delay > 0).then_some(p.delay);
    tcfg.matrix = Some(track.matrix);
    let t = w.add_track(tcfg).map_err(io)?;
    let delay = i32::try_from(p.delay).map_err(|_| SmartCutError::Timestamps { decode_index: 0 })?;
    let mut report = BoundaryReport { samples: 0, copied: 0, reencoded: 0, payload_bytes: 0, duration: 0, timescale: track.timescale, min_psnr: None };
    for (i, seg) in p.segs.iter().enumerate() {
        match seg {
            Seg::Copy { first, last } => {
                for d in *first..=*last {
                    let s = track.samples.get(d).ok_or(SmartCutError::Timestamps { decode_index: d as u64 })?;
                    let data = source.file.read_sample(source.bytes, source.track, d).map_err(io)?;
                    if data.len() as u64 != u64::from(s.size) {
                        return Err(SmartCutError::StaleIndex { detail: format!("packet {d}: read {} bytes, expected {}", data.len(), s.size) });
                    }
                    let offset = s.pts.checked_sub(s.dts).and_then(|o| i32::try_from(o).ok()).ok_or(SmartCutError::Timestamps { decode_index: d as u64 })?;
                    w.write_sample(t, WriteSample { data: &data, duration: s.duration, composition_offset: offset, is_sync: s.is_sync }).map_err(io)?;
                    report.copied += 1;
                    report.payload_bytes = report.payload_bytes.saturating_add(data.len() as u64);
                    report.duration = report.duration.saturating_add(u64::from(s.duration));
                }
            }
            Seg::Reencode { decode_first, decode_last, pictures } => {
                let Some(cfg) = cfg.clone() else { return Err(SmartCutError::NotLossless) };
                let keep = metadata.get(&i).cloned().unwrap_or_default();
                let mut decoder = BoundaryDecoder::new(source, source_av1c, *decode_first, *decode_last, pictures)?;
                let (width, height, bit_depth) = (cfg.width, cfg.height, cfg.bit_depth);
                let mut encoder = Encoder::new(cfg).map_err(|e| SmartCutError::Encode { detail: e.to_string() })?;
                let mut written = 0usize;
                let mut write = |w: &mut Mp4Writer<W>, report: &mut BoundaryReport, packet: EncodedPacket| -> Result<(), SmartCutError> {
                    let k = written;
                    let d = pictures
                        .get(k)
                        .copied()
                        .ok_or_else(|| SmartCutError::Encode { detail: format!("more packets than the {} pictures", pictures.len()) })?;
                    let duration = p.durations.get(d).copied().ok_or(SmartCutError::Timestamps { decode_index: d as u64 })?;
                    if packet.pts != k as i64 || (k == 0) != packet.keyframe {
                        return Err(SmartCutError::Encode { detail: format!("unexpected packet order at picture {k}") });
                    }
                    let data = sample_of(&packet, &keep)?;
                    w.write_sample(t, WriteSample { data: &data, duration, composition_offset: delay, is_sync: packet.keyframe }).map_err(io)?;
                    report.reencoded += 1;
                    report.payload_bytes = report.payload_bytes.saturating_add(data.len() as u64);
                    report.duration = report.duration.saturating_add(u64::from(duration));
                    written += 1;
                    Ok(())
                };
                let mut k = 0i64;
                while let Some(pic) = decoder.next_picture()? {
                    if (pic.width, pic.height) != (width, height) {
                        return Err(incompatible("the boundary pictures change size"));
                    }
                    for packet in encoder.encode(&planes(&pic, bit_depth)?, k).map_err(|e| SmartCutError::Encode { detail: e.to_string() })? {
                        write(&mut w, &mut report, packet)?;
                    }
                    k += 1;
                }
                for packet in encoder.flush().map_err(|e| SmartCutError::Encode { detail: e.to_string() })? {
                    write(&mut w, &mut report, packet)?;
                }
                if written != pictures.len() {
                    return Err(SmartCutError::Encode { detail: format!("{written} packets for {} pictures", pictures.len()) });
                }
            }
        }
    }
    report.samples = report.copied + report.reencoded;
    let out = w.finish().map_err(io)?;
    Ok((out, report))
}

/// [`crate::boundary_reencode::verify_mp4_boundary_reencode`] of an AV1 plan.
pub(crate) fn verify<S: ByteSource + ?Sized, O: ByteSource>(
    plan: &ExportExecutionPlan,
    index: &StreamIndex,
    source: &Mp4CopySource<'_, S>,
    encoding: &BoundaryEncoding,
    output: O,
) -> Result<BoundaryReport, SmartCutError> {
    let fail = |detail: String| SmartCutError::Verification { detail };
    if !encoding.min_psnr.is_finite() {
        return Err(fail(format!("min_psnr {} is not a finite threshold", encoding.min_psnr)));
    }
    let p = prepare(plan, index, source)?;
    let CodecConfig::Av1(source_av1c) = &p.entry.codec else {
        return Err(SmartCutError::Unsupported { codec: plan.codec, source: plan.source_container, output: plan.output_container });
    };
    let file = cfa4_isobmff::open(&output).map_err(|e| fail(format!("the output does not open: {e}")))?;
    let [track] = file.tracks.as_slice() else {
        return Err(fail(format!("the output has {} tracks, expected 1", file.tracks.len())));
    };
    if track.timescale != p.track.timescale {
        return Err(fail(format!("timescale {} instead of {}", track.timescale, p.track.timescale)));
    }
    let [entry] = track.entries.as_slice() else { return Err(fail("the output has more than one sample entry".into())) };
    let CodecConfig::Av1(av1c) = &entry.codec else { return Err(fail("the output is not AV1".into())) };
    if av1c.config_obus != source_av1c.config_obus {
        return Err(fail("the source sequence header changed".into()));
    }
    let (expected, mut report) = check_output_samples(plan, &p, source, &file, &output)?;
    // decode the whole output; compare the re-encoded pictures with the source pictures, which
    // are decoded picture by picture as the output reaches them
    let decode_err = |e: cfa4_av1::Error| fail(format!("the output does not decode: {e}"));
    let boundaries: Vec<(usize, usize, &Vec<usize>)> = p
        .segs
        .iter()
        .filter_map(|seg| match seg {
            Seg::Reencode { decode_first, decode_last, pictures } => Some((*decode_first, *decode_last, pictures)),
            Seg::Copy { .. } => None,
        })
        .collect();
    let boundary_of: BTreeMap<usize, usize> = boundaries.iter().enumerate().flat_map(|(b, (_, _, pictures))| pictures.iter().map(move |&d| (d, b))).collect();
    let mut source_pictures: Option<(usize, BoundaryDecoder<'_, '_, S>)> = None;
    let by_pts: BTreeMap<i64, Option<usize>> = track.samples.iter().zip(&expected).map(|(s, (_, re))| (s.pts, re.first().copied())).collect();
    let mut decoder = cfa4_av1::Decoder::with_threads(1);
    decoder.decode(&av1c.config_obus).map_err(decode_err)?;
    let mut decoded = 0usize;
    let mut min_psnr: Option<f64> = None;
    let mut check = |pic: cfa4_av1::Picture| -> Result<(), SmartCutError> {
        decoded += 1;
        if let Some(Some(d)) = by_pts.get(&pic.pts) {
            let b = boundary_of.get(d).copied().ok_or_else(|| fail(format!("no source picture for packet {d}")))?;
            if source_pictures.as_ref().is_none_or(|(current, _)| *current != b) {
                let (first, last, pictures) = boundaries.get(b).copied().ok_or_else(|| fail(format!("no source picture for packet {d}")))?;
                source_pictures = Some((b, BoundaryDecoder::new(source, source_av1c, first, last, pictures)?));
            }
            let want = p.track.samples.get(*d).map(|s| s.pts);
            let reference = match source_pictures.as_mut() {
                Some((_, decoder)) => decoder.next_picture()?,
                None => None,
            };
            let reference = reference.filter(|r| Some(r.pts) == want).ok_or_else(|| fail(format!("no source picture for packet {d}")))?;
            let psnr = luma_psnr(&pic, &reference).ok_or_else(|| fail(format!("re-encoded picture of packet {d} has another size")))?;
            if psnr < encoding.min_psnr {
                return Err(fail(format!("re-encoded picture of packet {d}: {psnr:.1} dB < {:.1} dB", encoding.min_psnr)));
            }
            min_psnr = Some(min_psnr.map_or(psnr, |m: f64| m.min(psnr)));
        }
        Ok(())
    };
    for (k, s) in track.samples.iter().enumerate() {
        let data = file.read_sample(&output, 0, k).map_err(|e| fail(format!("sample {k}: {e}")))?;
        for pic in decoder.decode_pts(&data, s.pts).map_err(decode_err)? {
            check(pic)?;
        }
    }
    for pic in decoder.flush_result().map_err(decode_err)? {
        check(pic)?;
    }
    if decoded != expected.len() {
        return Err(fail(format!("{decoded} pictures decoded, {} written", expected.len())));
    }
    report.min_psnr = min_psnr;
    Ok(report)
}
