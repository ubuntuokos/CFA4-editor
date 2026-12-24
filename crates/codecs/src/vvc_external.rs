//! VVC decoding through the external `cfa4-vvc-decode` helper (ADR 0013, VVC-02), behind the
//! `vvc-external` cargo feature and the `CFA4_VVC_DECODER` environment variable (built by
//! `scripts/dev/vvc-decoder.py build`; in the product `/opt/cfa4/libexec/cfa4-vvc-decode` from the
//! `cfa4-restricted-extras` package). VVC-LAB level: the router registration waits for G2.
//!
//! The helper (`packaging/vvc-decode/cfa4-vvc-decode.c`) wraps VVdeC and runs in its own process:
//! its crash, hang or garbage output is a [`CodecError`], never a crash of CFA4. Process handling
//! and the frame protocol are shared with AV2 ([`crate::external_decoder`]). This module adds
//! the VVC parts: Annex B access units, MP4 samples (length-prefixed, parameter sets from `vvcC`)
//! and raw `.266` files.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cfa4_bitstream::{annexb_nals, length_prefixed_nals};
use cfa4_frame::{Chroma, FieldOrder, PixelData, VideoFrame};
use cfa4_media::{FrameRequest, MediaError, MediaInfo, MediaKind, MediaSource, SharedReader, VideoStreamInfo};
use cfa4_vvc::Parity;

use crate::external_decoder::{ExternalDecoder, Protocol};
use crate::video::{DecodedFrame, VideoDecoder};
use crate::vvc::{DECODER_ENV, EXTRAS_PACKAGE, VvcStatus};
use crate::{CodecError, Result};

static HELPER_OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Use `path` as the helper instead of [`DECODER_ENV`] (a setting, or a test); `None` goes back to
/// the environment variable.
pub fn set_helper(path: Option<PathBuf>) {
    *HELPER_OVERRIDE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = path;
}

/// The helper in use: [`set_helper`], else the one named by [`DECODER_ENV`], else the one the
/// `cfa4-restricted-extras` package installs ([`crate::vvc::DEFAULT_HELPER`]).
pub fn configured_helper() -> Option<PathBuf> {
    let set = HELPER_OVERRIDE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    set.or_else(|| crate::external_decoder::configured_helper(DECODER_ENV)).or_else(installed_helper)
}

/// The helper the `cfa4-restricted-extras` package installs, when it is there.
fn installed_helper() -> Option<PathBuf> {
    let p = PathBuf::from(crate::vvc::DEFAULT_HELPER);
    p.is_file().then_some(p)
}

fn annexb_random_access(sample: &[u8]) -> bool {
    cfa4_vvc::is_random_access(&annexb_nals(sample))
}

fn annexb_disposable(sample: &[u8]) -> bool {
    cfa4_vvc::is_disposable(&annexb_nals(sample))
}

const PROTOCOL: Protocol =
    Protocol { hello: b"CFA4VVCD", codec: "VVC", decoder: "VVdeC", env: DECODER_ENV, random_access: annexb_random_access, disposable: annexb_disposable };

/// The most pictures a field's pts is remembered for (a hostile stream cannot grow it further).
const MAX_PENDING_PARITY: usize = 4096;

/// Field-coded video (`sps_field_seq_flag` = 1) comes out of the decoder as one picture per field,
/// each of half the frame height. The weaver pairs a top and a bottom field that follow each
/// other in output order and returns them woven into one frame (the top field's rows are the even
/// rows), as the reference decoder writes them. A field without a partner (the first or last of a
/// stream, or two of the same parity in a row) is returned as it is. The parity of each field
/// comes from the frame-field information SEI message of its access unit ([`cfa4_vvc::field_parity`]).
#[derive(Default)]
struct FieldWeaver {
    /// Parity of the fields sent in, by the pts they were sent with.
    parity: std::collections::HashMap<i64, Parity>,
    /// The first field of a pair, waiting for its partner.
    held: Option<(Parity, DecodedFrame)>,
}

impl FieldWeaver {
    fn note(&mut self, sample: &[u8], pts: i64) {
        if let Some(p) = cfa4_vvc::field_parity(&annexb_nals(sample)) {
            if self.parity.len() >= MAX_PENDING_PARITY {
                self.parity.clear();
            }
            self.parity.insert(pts, p);
        }
    }

    fn feed(&mut self, frames: Vec<DecodedFrame>) -> Vec<DecodedFrame> {
        let mut out = Vec::with_capacity(frames.len());
        for f in frames {
            let Some(p) = self.parity.remove(&f.pts) else {
                out.extend(self.held.take().map(|(_, h)| h));
                out.push(f);
                continue;
            };
            match self.held.take() {
                Some((hp, h)) if hp != p => match weave(&h, &f, hp) {
                    Some(w) => out.push(w),
                    None => {
                        out.push(h);
                        out.push(f);
                    }
                },
                Some((_, h)) => {
                    out.push(h);
                    self.held = Some((p, f));
                }
                None => self.held = Some((p, f)),
            }
        }
        out
    }

    /// Returns the held field that never got a partner.
    fn drain(&mut self) -> Option<DecodedFrame> {
        self.parity.clear();
        self.held.take().map(|(_, h)| h)
    }
}

/// Two rows at a time from `first` and `second` (same plane layout), `first`'s rows the even ones.
fn weave_plane<T: Copy>(first: &[T], second: &[T], width: usize) -> Option<Vec<T>> {
    if width == 0 || first.len() != second.len() || !first.len().is_multiple_of(width) {
        return None;
    }
    let mut out = Vec::with_capacity(first.len().checked_mul(2)?);
    for (a, b) in first.chunks_exact(width).zip(second.chunks_exact(width)) {
        out.extend_from_slice(a);
        out.extend_from_slice(b);
    }
    Some(out)
}

/// The two fields woven into one frame; `first_parity` is the parity of `first`. `None` when the
/// fields do not match in size or format (they are then returned as they are).
fn weave(first: &DecodedFrame, second: &DecodedFrame, first_parity: Parity) -> Option<DecodedFrame> {
    let (a, b) = (&first.frame, &second.frame);
    if (a.width, a.height) != (b.width, b.height) || a.par != b.par {
        return None;
    }
    // the top field is the even rows, whichever came first in time
    let (top, bottom) = if first_parity == Parity::Top { (a, b) } else { (b, a) };
    let width = a.width as usize;
    let data = match (&top.data, &bottom.data) {
        (PixelData::Yuv8 { planes: t, chroma, alpha: None }, PixelData::Yuv8 { planes: u, chroma: c2, alpha: None }) if chroma == c2 => {
            let widths = plane_widths(width, *chroma);
            PixelData::Yuv8 {
                planes: [
                    Arc::new(weave_plane(&t[0], &u[0], widths[0])?),
                    Arc::new(weave_plane(&t[1], &u[1], widths[1])?),
                    Arc::new(weave_plane(&t[2], &u[2], widths[2])?),
                ],
                chroma: *chroma,
                alpha: None,
            }
        }
        (PixelData::Yuv16 { planes: t, chroma, bits, alpha: None }, PixelData::Yuv16 { planes: u, chroma: c2, bits: b2, alpha: None })
            if chroma == c2 && bits == b2 =>
        {
            let widths = plane_widths(width, *chroma);
            PixelData::Yuv16 {
                planes: [
                    Arc::new(weave_plane(&t[0], &u[0], widths[0])?),
                    Arc::new(weave_plane(&t[1], &u[1], widths[1])?),
                    Arc::new(weave_plane(&t[2], &u[2], widths[2])?),
                ],
                chroma: *chroma,
                bits: *bits,
                alpha: None,
            }
        }
        _ => return None,
    };
    let mut layout = a.layout;
    layout.field_order = if first_parity == Parity::Top { FieldOrder::TopFirst } else { FieldOrder::BottomFirst };
    let frame = VideoFrame { width: a.width, height: a.height.checked_mul(2)?, data, color: a.color, par: a.par, pts: a.pts, layout };
    Some(DecodedFrame { pts: first.pts, frame, draft: first.draft && second.draft })
}

/// Row widths of the three planes of a picture `width` luma samples wide.
fn plane_widths(width: usize, chroma: Chroma) -> [usize; 3] {
    let (sx, _) = chroma.shifts();
    let cw = width.div_ceil(1 << sx);
    [width, cw, cw]
}

/// VVC decoding through `cfa4-vvc-decode`. Samples are access units in Annex B form.
pub struct ExternalVvcDecoder {
    inner: ExternalDecoder,
    fields: FieldWeaver,
}

impl ExternalVvcDecoder {
    /// Start the helper at `path` (`threads` 0 = the decoder's choice).
    pub fn new(path: &Path, threads: usize) -> Result<ExternalVvcDecoder> {
        Ok(ExternalVvcDecoder { inner: ExternalDecoder::new(PROTOCOL, path, threads)?, fields: FieldWeaver::default() })
    }

    /// The helper configured in [`DECODER_ENV`].
    pub fn from_env() -> Result<ExternalVvcDecoder> {
        Ok(ExternalVvcDecoder { inner: ExternalDecoder::from_env(PROTOCOL)?, fields: FieldWeaver::default() })
    }

    /// Time the helper gets to answer one request (default one minute).
    pub fn set_request_timeout(&mut self, timeout: std::time::Duration) {
        self.inner.set_request_timeout(timeout);
    }
}

impl VideoDecoder for ExternalVvcDecoder {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<DecodedFrame>> {
        self.fields.note(sample, pts);
        let frames = self.inner.decode(sample, pts)?;
        Ok(self.fields.feed(frames))
    }
    fn flush(&mut self) -> Vec<DecodedFrame> {
        let frames = self.inner.flush();
        let mut out = self.fields.feed(frames);
        out.extend(self.fields.drain());
        out
    }
    fn reset(&mut self) {
        self.inner.reset();
        self.fields = FieldWeaver::default();
    }
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn is_random_access(&self, sample: &[u8]) -> Option<bool> {
        self.inner.is_random_access(sample)
    }
    fn is_disposable(&self, sample: &[u8]) -> bool {
        self.inner.is_disposable(sample)
    }
}

/// Whether the helper in [`DECODER_ENV`] starts (VVC-TEST-022: a missing or broken package is a
/// visible, disabled state, not a crash).
pub fn status() -> VvcStatus {
    let Some(path) = configured_helper() else {
        return VvcStatus {
            available: false,
            helper: None,
            version: None,
            message: format!("VVdeC decoder: not installed ({EXTRAS_PACKAGE} package; {DECODER_ENV} is not set)"),
        };
    };
    match ExternalDecoder::new(PROTOCOL, &path, 1) {
        Ok(d) => {
            let version = d.name().to_string();
            VvcStatus { available: true, helper: Some(path), version: Some(version.clone()), message: version }
        }
        Err(e) => VvcStatus { available: false, helper: Some(path), version: None, message: format!("VVdeC decoder: unavailable ({e})") },
    }
}

/// An MP4 VVC decoder: samples are length-prefixed NAL units (`vvcC` gives the length size and the
/// parameter sets), turned into Annex B access units for the helper. The parameter sets go in
/// front of every random access point and of the first sample after a reset.
pub struct Mp4VvcDecoder {
    inner: ExternalVvcDecoder,
    length_size: usize,
    params: Vec<Vec<u8>>,
    need_params: bool,
}

impl Mp4VvcDecoder {
    /// From the payload of the `vvcC` box (version and flags first); empty means in-band parameter
    /// sets with 4-byte lengths.
    pub fn new(helper: &Path, vvcc: &[u8]) -> Result<Mp4VvcDecoder> {
        let (length_size, params) = match vvcc.get(4..).filter(|r| !r.is_empty()) {
            Some(record) => {
                let c = cfa4_vvc::VvcConfig::parse(record).map_err(|e| CodecError::Container(format!("vvcC: {e}")))?;
                (c.length_size, c.nals)
            }
            None => (4, Vec::new()),
        };
        Ok(Mp4VvcDecoder { inner: ExternalVvcDecoder::new(helper, 0)?, length_size, params, need_params: true })
    }
}

impl VideoDecoder for Mp4VvcDecoder {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<DecodedFrame>> {
        if sample.is_empty() {
            return Ok(Vec::new());
        }
        let ra = self.is_random_access(sample).unwrap_or(false);
        let annexb = cfa4_vvc::length_prefixed_to_annexb(sample, self.length_size, &self.params, ra || self.need_params)
            .map_err(|e| CodecError::Decode(format!("VVC sample: {e}")))?;
        self.need_params = false;
        self.inner.decode(&annexb, pts)
    }
    fn flush(&mut self) -> Vec<DecodedFrame> {
        self.inner.flush()
    }
    fn reset(&mut self) {
        self.inner.reset();
        self.need_params = true;
    }
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn is_random_access(&self, sample: &[u8]) -> Option<bool> {
        let nals = length_prefixed_nals(sample, self.length_size).ok()?;
        Some(cfa4_vvc::is_random_access(&nals))
    }
    fn is_disposable(&self, sample: &[u8]) -> bool {
        length_prefixed_nals(sample, self.length_size).is_ok_and(|nals| cfa4_vvc::is_disposable(&nals))
    }
}

/// The decoder factory body for a VVC MP4 entry.
pub fn mp4_decoder(vvcc: &[u8]) -> Option<Result<Box<dyn VideoDecoder>>> {
    let missing = || {
        CodecError::Unsupported(format!(
            "H.266/VVC video (MP4) is recognised, but its decoder is not available: {DECODER_ENV} names no helper ({EXTRAS_PACKAGE} package)"
        ))
    };
    let Some(helper) = configured_helper() else { return Some(Err(missing())) };
    Some(Mp4VvcDecoder::new(&helper, vvcc).map(|d| Box::new(d) as Box<dyn VideoDecoder>))
}

// ---------------------------------------------------------------------------------------------
// Raw `.266` files

/// Longest access unit read from a file (the helper refuses more than 256 MiB too).
const MAX_UNIT: u64 = 256 * 1024 * 1024;
/// Bytes of a NAL unit kept for the index: enough for any picture header, slice header start or
/// the leading fields of a PPS; parameter sets keep more for the SPS.
const HEAD_SLICE: usize = 80;
const HEAD_PARAM: usize = 640;
/// Most NAL units indexed from one file (bounds the memory of a hostile or endless file).
const MAX_NALS: usize = 8 << 20;

/// One access unit of a raw file: where its bytes are and what the index learned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unit {
    /// First byte (the start code of its first NAL unit) and the end of its last NAL unit.
    start: u64,
    end: u64,
    key: bool,
    /// Leading picture (RASL) that needs the sequence before its random access point.
    rasl: bool,
}

/// Find NAL units: `(offset after the start code, end)` for each, by one sequential pass.
fn scan_nals(reader: &dyn cfa4_media::reader::ByteReader) -> Vec<(u64, u64)> {
    let len = reader.len();
    let mut starts: Vec<u64> = Vec::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut pos = 0u64;
    let mut zeros = 0usize; // consecutive zero bytes ending at the end of the previous chunk
    while pos < len && starts.len() < MAX_NALS {
        let n = usize::try_from((len - pos).min(buf.len() as u64)).unwrap_or(0);
        let Some(chunk) = buf.get_mut(..n) else { break };
        if reader.read_at(pos, chunk).is_err() {
            break;
        }
        for (i, &b) in chunk.iter().enumerate() {
            if b == 1 && zeros >= 2 {
                starts.push(pos + i as u64 + 1);
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        pos += n as u64;
    }
    let mut out = Vec::with_capacity(starts.len());
    for (k, &s) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(len, |&n| n - 3);
        // trailing zero bytes belong to the next start code (4-byte codes) or are padding
        let mut last = [0u8; 1];
        while e > s && reader.read_at(e - 1, &mut last).is_ok() && last[0] == 0 {
            e -= 1;
        }
        if e > s {
            out.push((s, e));
        }
    }
    out
}

/// An index of a raw file: access units in decoding order and the presentation order.
struct Index {
    units: Vec<Unit>,
    /// `by_rank[k]`: the decoding index of the k-th picture shown.
    by_rank: Vec<usize>,
    /// Presentation index of each decoding index (`usize::MAX`: never shown).
    rank_of: Vec<usize>,
    sps: cfa4_vvc::Sps,
    /// Some picture header may carry `ph_pic_output_flag` ([`cfa4_vvc::poc::PictureOrder::output_uncertain`]):
    /// which pictures are output is only known from decoding.
    output_uncertain: bool,
}

/// The largest file decoded once at open to learn which pictures are output (see
/// [`Index::apply_decoder_output`]); a larger one is taken as showing every picture.
const MAX_PROBE_BYTES: u64 = 512 << 20;

impl Index {
    fn set_order(&mut self, by_rank: Vec<usize>) {
        let mut rank_of = vec![usize::MAX; self.units.len()];
        for (rank, &i) in by_rank.iter().enumerate() {
            if let Some(r) = rank_of.get_mut(i) {
                *r = rank;
            }
        }
        self.by_rank = by_rank;
        self.rank_of = rank_of;
    }

    /// A picture whose picture header says `ph_pic_output_flag` = 0 is decoded but not output, and
    /// the flag sits behind the tool-dependent fields of the picture header, which are not parsed
    /// here. A stream that may use it (its PPS sets `pps_output_flag_present_flag`) is therefore
    /// decoded once, in decoding order, and the pictures the decoder outputs are the ones shown.
    /// Gives up, leaving the order as it was, when the file is large or the decoder fails.
    fn apply_decoder_output(&mut self, reader: &dyn cfa4_media::reader::ByteReader, helper: &Path) {
        if !self.output_uncertain || reader.len() > MAX_PROBE_BYTES {
            return;
        }
        let Ok(mut dec) = ExternalDecoder::new(PROTOCOL, helper, 0) else { return };
        let mut shown = vec![false; self.units.len()];
        let mut mark = |frames: Vec<DecodedFrame>| {
            for f in frames {
                if let Some(s) = usize::try_from(f.pts).ok().and_then(|i| shown.get_mut(i)) {
                    *s = true;
                }
            }
        };
        for (i, u) in self.units.iter().enumerate() {
            let Some(len) = usize::try_from(u.end - u.start).ok() else { return };
            let Ok(bytes) = cfa4_media::reader::read_range(reader, u.start, len) else { return };
            match dec.decode(&bytes, i as i64) {
                Ok(frames) => mark(frames),
                Err(_) => return,
            }
        }
        mark(dec.flush());
        let by_rank: Vec<usize> = self.by_rank.iter().copied().filter(|&i| shown.get(i).copied().unwrap_or(false)).collect();
        // a decoder that shows nothing is not believed
        if !by_rank.is_empty() {
            self.set_order(by_rank);
        }
    }
}

fn build_index(reader: &dyn cfa4_media::reader::ByteReader) -> Result<Index> {
    let nals = scan_nals(reader);
    let mut heads: Vec<Vec<u8>> = Vec::with_capacity(nals.len());
    for &(s, e) in &nals {
        let mut first = [0u8; 2];
        let n2 = usize::try_from((e - s).min(2)).unwrap_or(0);
        let Some(h) = first.get_mut(..n2) else { continue };
        let _ = reader.read_at(s, h);
        let param = cfa4_vvc::NalHeader::parse(&first).is_ok_and(|h| matches!(h.nal_type, cfa4_vvc::NalType::Sps | cfa4_vvc::NalType::Pps));
        let want = usize::try_from((e - s).min(if param { HEAD_PARAM } else { HEAD_SLICE } as u64)).unwrap_or(0);
        heads.push(cfa4_media::reader::read_range(reader, s, want).map_err(|e| CodecError::Container(e.to_string()))?);
    }
    let head_refs: Vec<&[u8]> = heads.iter().map(Vec::as_slice).collect();
    let ranges = cfa4_vvc::access_unit_ranges(&head_refs);
    let mut units = Vec::with_capacity(ranges.len());
    let mut sps = None;
    for &(a, b) in &ranges {
        let (Some(&(first, _)), Some(&(_, last))) = (nals.get(a), nals.get(b.wrapping_sub(1))) else { continue };
        if last - first > MAX_UNIT {
            return Err(CodecError::Container("VVC: access unit larger than 256 MiB".into()));
        }
        let mut key = false;
        let mut rasl = false;
        for h in head_refs.get(a..b).unwrap_or(&[]) {
            if let Ok(nh) = cfa4_vvc::NalHeader::parse(h) {
                key |= nh.nal_type.is_random_access();
                rasl |= nh.nal_type == cfa4_vvc::NalType::Rasl;
                if nh.nal_type == cfa4_vvc::NalType::Sps && sps.is_none() {
                    sps = cfa4_vvc::Sps::parse(h).ok();
                }
            }
        }
        units.push(Unit { start: first.saturating_sub(3), end: last, key, rasl });
    }
    let sps = sps.ok_or_else(|| CodecError::Container("VVC: no sequence parameter set".into()))?;
    let aus: Vec<cfa4_vvc::AccessUnit<'_>> = ranges.iter().map(|&(a, b)| cfa4_vvc::AccessUnit { nals: head_refs.get(a..b).unwrap_or(&[]).to_vec() }).collect();
    let by_rank = cfa4_vvc::poc::presentation_order(&aus).unwrap_or_else(|| (0..units.len()).collect());
    let output_uncertain = cfa4_vvc::poc::picture_orders(&aus).iter().flatten().any(|o| o.output_uncertain);
    let mut index = Index { units, by_rank: Vec::new(), rank_of: Vec::new(), sps, output_uncertain };
    index.set_order(by_rank);
    Ok(index)
}

/// A raw VVC Annex B file (`.266`, `.vvc`, `.bit`) decoded through the helper. Annex B carries no
/// timing, so the frame rate is 24 fps like the other raw elementary streams; the presentation
/// order comes from the picture order counts ([`cfa4_vvc::poc`]), because VVC pictures are coded
/// out of presentation order.
pub struct VvcAnnexBSource {
    info: MediaInfo,
    reader: SharedReader,
    index: Index,
    helper: PathBuf,
    rate: cfa4_time::FrameRate,
    video: crate::gop::GopCache,
}

fn profile_name(idc: u8) -> String {
    match idc {
        1 => "Main 10".into(),
        2 => "Main 12".into(),
        10 => "Main 12 Intra".into(),
        17 => "Multilayer Main 10".into(),
        33 => "Main 10 4:4:4".into(),
        34 => "Main 12 4:4:4".into(),
        65 => "Main 10 Still Picture".into(),
        n => format!("profile {n}"),
    }
}

impl VvcAnnexBSource {
    pub fn open(name: &str, reader: SharedReader, helper: PathBuf) -> Result<Self> {
        let mut index = build_index(&*reader)?;
        index.apply_decoder_output(&*reader, &helper);
        let sps = index.sps.clone();
        let (width, height) = sps.cropped_size().ok_or_else(|| CodecError::Container("VVC: conformance window larger than the picture".into()))?;
        let rate = cfa4_time::FrameRate::FPS_24;
        let shown = index.by_rank.len() as i64;
        let duration = cfa4_time::Tick::from_rational(shown * rate.den, 1, rate.num);
        let color = crate::hw_frame::av1_color(width, height, 2, 2, 2, false);
        let info = MediaInfo {
            name: name.to_string(),
            kind: MediaKind::Movie,
            duration,
            video: Some(VideoStreamInfo {
                width,
                height,
                frame_rate: rate,
                par: (1, 1),
                codec: format!("VVC {} (external decoder)", profile_name(sps.profile_idc)),
                pixel_format: format!("YUV {} {}-bit", sps.chroma_format.label(), sps.bit_depth),
                color,
                has_alpha: false,
                bitrate: None,
                hdr: None,
            }),
            audio_streams: Vec::new(),
            container: "VVC Annex B".into(),
            start_timecode: None,
            file_size: Some(reader.len()),
        };
        Ok(VvcAnnexBSource { info, reader, index, helper, rate, video: crate::gop::GopCache::new(None) })
    }
}

struct VvcVideo<'a>(&'a VvcAnnexBSource);

impl crate::gop::VideoSamples for VvcVideo<'_> {
    fn count(&self) -> usize {
        self.0.index.units.len()
    }
    fn pts(&self, i: usize) -> i64 {
        // the presentation index; a picture that is never shown gets a stamp nobody asks for
        match self.0.index.rank_of.get(i) {
            Some(&r) if r != usize::MAX => r as i64,
            _ => -1 - i as i64,
        }
    }
    fn sync_before(&self, i: usize) -> usize {
        let units = &self.0.index.units;
        let i = i.min(units.len().saturating_sub(1));
        let rap = |upto: usize| units.get(..=upto).and_then(|u| u.iter().rposition(|u| u.key)).unwrap_or(0);
        let k = rap(i);
        // a RASL picture refers to pictures before its random access point: start one point earlier
        if units.get(i).is_some_and(|u| u.rasl) && k > 0 { rap(k - 1) } else { k }
    }
    fn sample_at(&self, t: i64) -> Option<usize> {
        let last = self.0.index.by_rank.len().checked_sub(1)?;
        self.0.index.by_rank.get(usize::try_from(t.max(0)).unwrap_or(usize::MAX).min(last)).copied()
    }
    fn read(&self, i: usize) -> Result<Vec<u8>> {
        let u = self.0.index.units.get(i).ok_or_else(|| CodecError::Container("sample index out of range".into()))?;
        let len = usize::try_from(u.end - u.start).map_err(|_| CodecError::Container("access unit too large".into()))?;
        cfa4_media::reader::read_range(&*self.0.reader, u.start, len).map_err(|e| CodecError::Container(e.to_string()))
    }
    fn make_decoder(&self) -> Result<Box<dyn VideoDecoder>> {
        Ok(Box::new(ExternalVvcDecoder::new(&self.0.helper, 0)?))
    }
}

impl MediaSource for VvcAnnexBSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn video_frame(&self, req: FrameRequest) -> std::result::Result<Arc<VideoFrame>, MediaError> {
        let frame_idx = self.rate.frame_at(req.time.max(cfa4_time::Tick::ZERO));
        Ok(self.video.frame(&VvcVideo(self), frame_idx)?)
    }

    fn audio(&self, _start: i64, _frames: usize, _sample_rate: u32) -> std::result::Result<cfa4_frame::AudioBuffer, MediaError> {
        Err(MediaError::NoStream("audio"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_wrong_helper_is_an_error() {
        assert!(ExternalVvcDecoder::new(Path::new("/nonexistent/cfa4-vvc-decode"), 0).is_err());
        assert!(ExternalVvcDecoder::new(Path::new("/bin/true"), 0).is_err());
        assert!(Mp4VvcDecoder::new(Path::new("/bin/true"), &[]).is_err());
    }

    /// A field of `rows` rows of 4 samples (chroma 2 samples wide), every sample `v`.
    fn field(pts: i64, rows: usize, v: u8) -> DecodedFrame {
        let plane = |w: usize, h: usize| Arc::new(vec![v; w * h]);
        let data = PixelData::Yuv8 { planes: [plane(4, rows), plane(2, rows / 2), plane(2, rows / 2)], chroma: Chroma::C420, alpha: None };
        let frame = VideoFrame {
            width: 4,
            height: rows as u32,
            data,
            color: cfa4_color::ColorInfo::SRGB_FULL,
            par: (1, 1),
            pts: cfa4_time::Tick::ZERO,
            layout: Default::default(),
        };
        DecodedFrame { pts, frame, draft: false }
    }

    fn luma(f: &DecodedFrame) -> Vec<u8> {
        match &f.frame.data {
            PixelData::Yuv8 { planes, .. } => planes[0].to_vec(),
            _ => Vec::new(),
        }
    }

    fn weaver(parities: &[(i64, Parity)]) -> FieldWeaver {
        let mut w = FieldWeaver::default();
        w.parity.extend(parities.iter().copied());
        w
    }

    #[test]
    fn a_top_and_a_bottom_field_become_one_frame_with_the_top_rows_first() {
        for (first, second) in [(Parity::Top, Parity::Bottom), (Parity::Bottom, Parity::Top)] {
            let mut w = weaver(&[(1, first), (2, second)]);
            let (a, b) = (field(1, 4, 10), field(2, 4, 20));
            let out = w.feed(vec![a, b]);
            assert_eq!(out.len(), 1);
            assert_eq!((out[0].pts, out[0].frame.height), (1, 8));
            let (top, bottom) = if first == Parity::Top { (10, 20) } else { (20, 10) };
            let rows: Vec<u8> = luma(&out[0]).chunks(4).map(|r| r[0]).collect();
            assert_eq!(rows, [top, bottom, top, bottom, top, bottom, top, bottom]);
            let order = if first == Parity::Top { FieldOrder::TopFirst } else { FieldOrder::BottomFirst };
            assert_eq!(out[0].frame.layout.field_order, order);
        }
    }

    #[test]
    fn frames_pass_through_and_an_unpaired_field_comes_out_unchanged() {
        // a frame (no parity noted) between fields, a lone field at the end
        let mut w = weaver(&[(1, Parity::Top), (3, Parity::Top), (4, Parity::Top)]);
        let out = w.feed(vec![field(1, 4, 1), field(2, 8, 2), field(3, 4, 3), field(4, 4, 4)]);
        // field 1 is released by the frame, field 3 by the same-parity field 4 after it
        assert_eq!(out.iter().map(|f| f.pts).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(w.drain().map(|f| f.pts), Some(4));
        assert!(w.drain().is_none());
    }

    #[test]
    fn fields_of_different_sizes_are_not_woven() {
        let mut w = weaver(&[(1, Parity::Top), (2, Parity::Bottom)]);
        let out = w.feed(vec![field(1, 4, 1), field(2, 2, 2)]);
        assert_eq!(out.iter().map(|f| f.pts).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn the_remembered_parities_are_bounded() {
        let mut w = FieldWeaver::default();
        let sei = [0u8, 0, 0, 1, 0x00, 23 << 3 | 1, 168, 1, 0x82, 0x80];
        for pts in 0..(MAX_PENDING_PARITY as i64 * 2) {
            w.note(&sei, pts);
        }
        assert!(w.parity.len() <= MAX_PENDING_PARITY);
    }

    #[test]
    fn nal_scan_finds_units() {
        let data = [0, 0, 0, 1, 0x00, 0x79, 1, 2, 0, 0, 1, 0x00, 0x81, 9, 0, 0, 0, 1, 0x00, 0x39, 5];
        let r = cfa4_media::reader::MemReader(std::sync::Arc::from(data.to_vec()));
        assert_eq!(scan_nals(&r), vec![(4, 8), (11, 14), (18, 21)]);
        assert!(scan_nals(&cfa4_media::reader::MemReader(std::sync::Arc::from(Vec::new()))).is_empty());
    }
}
