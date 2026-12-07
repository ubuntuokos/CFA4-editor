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
use cfa4_frame::VideoFrame;
use cfa4_media::{FrameRequest, MediaError, MediaInfo, MediaKind, MediaSource, SharedReader, VideoStreamInfo};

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

/// The helper in use: [`set_helper`], else the one named by [`DECODER_ENV`].
pub fn configured_helper() -> Option<PathBuf> {
    let set = HELPER_OVERRIDE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    set.or_else(|| crate::external_decoder::configured_helper(DECODER_ENV))
}

fn annexb_random_access(sample: &[u8]) -> bool {
    cfa4_vvc::is_random_access(&annexb_nals(sample))
}

fn annexb_disposable(sample: &[u8]) -> bool {
    cfa4_vvc::is_disposable(&annexb_nals(sample))
}

const PROTOCOL: Protocol =
    Protocol { hello: b"CFA4VVCD", codec: "VVC", decoder: "VVdeC", env: DECODER_ENV, random_access: annexb_random_access, disposable: annexb_disposable };

/// VVC decoding through `cfa4-vvc-decode`. Samples are access units in Annex B form.
pub struct ExternalVvcDecoder(ExternalDecoder);

impl ExternalVvcDecoder {
    /// Start the helper at `path` (`threads` 0 = the decoder's choice).
    pub fn new(path: &Path, threads: usize) -> Result<ExternalVvcDecoder> {
        Ok(ExternalVvcDecoder(ExternalDecoder::new(PROTOCOL, path, threads)?))
    }

    /// The helper configured in [`DECODER_ENV`].
    pub fn from_env() -> Result<ExternalVvcDecoder> {
        Ok(ExternalVvcDecoder(ExternalDecoder::from_env(PROTOCOL)?))
    }

    /// Time the helper gets to answer one request (default one minute).
    pub fn set_request_timeout(&mut self, timeout: std::time::Duration) {
        self.0.set_request_timeout(timeout);
    }
}

impl VideoDecoder for ExternalVvcDecoder {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<DecodedFrame>> {
        self.0.decode(sample, pts)
    }
    fn flush(&mut self) -> Vec<DecodedFrame> {
        self.0.flush()
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn name(&self) -> &str {
        self.0.name()
    }
    fn is_random_access(&self, sample: &[u8]) -> Option<bool> {
        self.0.is_random_access(sample)
    }
    fn is_disposable(&self, sample: &[u8]) -> bool {
        self.0.is_disposable(sample)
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
    let mut rank_of = vec![usize::MAX; units.len()];
    for (rank, &i) in by_rank.iter().enumerate() {
        if let Some(r) = rank_of.get_mut(i) {
            *r = rank;
        }
    }
    Ok(Index { units, by_rank, rank_of, sps })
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
        let index = build_index(&*reader)?;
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

    #[test]
    fn nal_scan_finds_units() {
        let data = [0, 0, 0, 1, 0x00, 0x79, 1, 2, 0, 0, 1, 0x00, 0x81, 9, 0, 0, 0, 1, 0x00, 0x39, 5];
        let r = cfa4_media::reader::MemReader(std::sync::Arc::from(data.to_vec()));
        assert_eq!(scan_nals(&r), vec![(4, 8), (11, 14), (18, 21)]);
        assert!(scan_nals(&cfa4_media::reader::MemReader(std::sync::Arc::from(Vec::new()))).is_empty());
    }
}
