//! H.266/VVC export (ADR 0013 §5, plan VVC-03): an `export::VideoEncoder` over FFmpeg's `libvvenc`
//! ([`crate::vvenc`]), registered for [`Format::Vvc`]. Only the restricted FFmpeg of
//! `cfa4-restricted-extras` has the encoder; without it the format is not available.
//!
//! The encoder's Annex B output becomes `vvc1` samples with CFA4's own timestamps: the decode time
//! is the picture's position in decoding order, the composition time its position in output order
//! (from the picture order counts, [`cfa4_vvc::poc::PocTracker`]) plus the reorder delay the SPS
//! declares. The sample entry (`vvcC`) and that delay are known before the first picture goes in:
//! a one-picture trial encode with the same configuration gives the parameter sets, and the real
//! stream's are compared with them when they appear.

use std::sync::OnceLock;

use cfa4_export::{BitrateMode, EncodedPacket, EncoderFrame, ExportError, ExportSettings, Format, Result, VideoEncoder, VvcSpeed};
use cfa4_isobmff::SampleEntry;
use cfa4_time::FrameRate;
use cfa4_vvc::poc::PocTracker;
use cfa4_vvc::{NalHeader, NalType, Sps, VvcConfig};

use crate::vvenc::{Config, Hdr, Preset, Rate, VvcEncoder};

/// Registers the VVC export (idempotent): the encoder factory and the availability probe. Call
/// where the FFmpeg backend is registered.
pub fn register() {
    cfa4_export::register_encoder(factory);
    cfa4_export::register_format_probe(Format::Vvc, available);
}

/// Whether the linked FFmpeg has the `libvvenc` encoder.
pub fn has_libvvenc() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| crate::backend::has_encoder(crate::vvenc::ENCODER))
}

/// Whether the router allows H.266 export, the backend is not switched off and the linked FFmpeg
/// has `libvvenc`.
pub fn available() -> bool {
    crate::enabled() && crate::amf::routing_table().is_some_and(crate::route::vvc_routed_in) && has_libvvenc()
}

fn preset(s: VvcSpeed) -> Preset {
    match s {
        VvcSpeed::Faster => Preset::Faster,
        VvcSpeed::Fast => Preset::Fast,
        VvcSpeed::Medium => Preset::Medium,
        VvcSpeed::Slow => Preset::Slow,
        VvcSpeed::Slower => Preset::Slower,
    }
}

/// The HDR signalling VVenC is given for `s.signal`: `None` for SDR. HDR is BT.2020 with PQ or HLG
/// (the signals the export job derives from the working space); the mastering display of PQ comes from
/// [`cfa4_export::ColorSignal::static_metadata`], the one definition the `mdcv` box shares.
fn hdr(s: &ExportSettings) -> Result<Option<Hdr>> {
    let g = s.signal;
    if !g.is_hdr() {
        return Ok(None);
    }
    if g.primaries != 9 || g.matrix != 9 {
        return Err(ExportError::Unsupported(format!("H.266 HDR export is BT.2020 with PQ or HLG, not {g:?}")));
    }
    let mastering = g.static_metadata().map(|(m, _)| {
        let [(gx, gy), (bx, by), (rx, ry)] = m.primaries;
        [gx, gy, bx, by, rx, ry, m.white_point.0, m.white_point.1].map(u32::from).into_iter().chain([m.max_luminance, m.min_luminance]).collect::<Vec<u32>>()
    });
    Ok(Some(Hdr { transfer: g.transfer, mastering: mastering.and_then(|v| <[u32; 10]>::try_from(v).ok()) }))
}

fn config(w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Result<Config> {
    let (Ok(num), Ok(den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
        return Err(ExportError::Unsupported(format!("H.266 export: frame rate {}/{}", rate.num, rate.den)));
    };
    let r = match s.bitrate_mode {
        BitrateMode::Crf => Rate::Qp(if s.crf.is_finite() { s.crf.round().clamp(0.0, 63.0) as u8 } else { 32 }),
        // VVenC is given the target only: the maximum the job derives is not passed on (the summary does not show it)
        _ => Rate::Kbps(s.bitrate_kbps.max(100)),
    };
    let gop = s.keyframe_distance.filter(|k| *k > 0).unwrap_or_else(|| (f64::from(num) / f64::from(den.max(1)) * 2.0).round().max(1.0) as u32);
    Ok(Config { width: w, height: h, fps: (num, den), preset: preset(s.vvc_speed), rate: r, gop: Some(gop), threads: 0, hdr: hdr(s)? })
}

fn factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
    if format != Format::Vvc {
        return None;
    }
    Some(VvcExport::new(w, h, rate, s).map(|e| Box::new(e) as Box<dyn VideoEncoder>))
}

fn enc_err(e: impl std::fmt::Display) -> ExportError {
    ExportError::Encode(format!("H.266: {e}"))
}

/// Parameter sets (OPI, DCI, VPS, SPS, PPS NAL units) of an Annex B stream, in order, without repeats.
fn parameter_sets(annexb: &[u8]) -> Vec<Vec<u8>> {
    let mut sets: Vec<Vec<u8>> = Vec::new();
    for n in cfa4_bitstream::annexb_nals(annexb) {
        if NalHeader::parse(n).is_ok_and(|h| matches!(h.nal_type, NalType::Opi | NalType::Dci | NalType::Vps | NalType::Sps | NalType::Pps))
            && !sets.iter().any(|s| s == n)
        {
            sets.push(n.to_vec());
        }
    }
    sets
}

struct VvcExport {
    enc: VvcEncoder,
    cfg: Config,
    w: u32,
    h: u32,
    rate: FrameRate,
    signal: cfa4_export::ColorSignal,
    /// `vvcC` payload and the parameter sets it holds, from the trial encode.
    vvcc: Vec<u8>,
    sets: Vec<Vec<u8>>,
    /// Frames the output lags the decoding (`sps_max_num_reorder_pics`).
    delay: i64,
    tracker: PocTracker,
    /// Decoding index of the next access unit.
    n: i64,
    /// Decoding index of the first picture of the current coded video sequence: every earlier
    /// picture is shown before any of this one.
    cvs_n: i64,
    /// Lowest POC of the current coded video sequence, once known (see `release`).
    min_poc: Option<i64>,
    /// Pictures of the current coded video sequence held back until the lowest POC is known.
    pending: Vec<Pending>,
    sets_checked: bool,
    y: Vec<u16>,
    u: Vec<u16>,
    v: Vec<u16>,
}

impl VvcExport {
    fn new(w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Result<Self> {
        let cfg = config(w, h, rate, s)?;
        // the trial encode: one grey picture gives the parameter sets before the real stream does
        let trial = {
            let mut e = VvcEncoder::new(&cfg).map_err(enc_err)?;
            let (cw, ch) = ((w / 2) as usize, (h / 2) as usize);
            let mut bytes = e.encode(&vec![512; (w * h) as usize], &vec![512; cw * ch], &vec![512; cw * ch]).map_err(enc_err)?;
            bytes.extend(e.finish().map_err(enc_err)?);
            bytes
        };
        let sets = parameter_sets(&trial);
        // the `vvcC` box is a full box: version and flags (four zero bytes) come first
        let vvcc = {
            let record = VvcConfig::build(4, &sets).ok_or_else(|| enc_err("the parameter sets do not fit a vvcC"))?;
            let mut v = vec![0u8; 4];
            v.extend(record);
            v
        };
        let sps = sets
            .iter()
            .find(|n| NalHeader::parse(n).is_ok_and(|h| h.nal_type == NalType::Sps))
            .and_then(|n| Sps::parse(n).ok())
            .ok_or_else(|| enc_err("the encoder wrote no readable SPS"))?;
        let delay = i64::from(sps.max_num_reorder_pics.ok_or_else(|| enc_err("the SPS declares no reorder depth"))?);
        Ok(Self {
            enc: VvcEncoder::new(&cfg).map_err(enc_err)?,
            cfg,
            w,
            h,
            rate,
            signal: s.signal,
            vvcc,
            sets,
            delay,
            tracker: PocTracker::new(),
            n: 0,
            cvs_n: 0,
            min_poc: None,
            pending: Vec::new(),
            sets_checked: false,
            y: Vec::new(),
            u: Vec::new(),
            v: Vec::new(),
        })
    }

    /// Access units in `annexb` (whole ones) as export packets.
    fn packets(&mut self, annexb: &[u8]) -> Result<Vec<EncodedPacket>> {
        if annexb.is_empty() {
            return Ok(Vec::new());
        }
        if !self.sets_checked {
            let now = parameter_sets(annexb);
            if !now.is_empty() {
                if now != self.sets {
                    return Err(enc_err("the encoder's parameter sets differ from the trial encode's; the sample entry would be wrong"));
                }
                self.sets_checked = true;
            }
        }
        let mut out = Vec::new();
        for au in cfa4_vvc::annexb_access_units(annexb) {
            let order = self.tracker.push(&au).ok_or_else(|| enc_err("a picture header could not be read"))?;
            if order.starts_cvs {
                self.release(&mut out)?;
                self.cvs_n = self.n;
                self.min_poc = None;
            }
            let mut data = Vec::new();
            for nal in &au.nals {
                let h = NalHeader::parse(nal).map_err(enc_err)?;
                if matches!(h.nal_type, NalType::Opi | NalType::Dci | NalType::Vps | NalType::Sps | NalType::Pps) {
                    continue;
                }
                data.extend_from_slice(&u32::try_from(nal.len()).map_err(|_| enc_err("NAL unit too long"))?.to_be_bytes());
                data.extend_from_slice(nal);
            }
            self.pending.push(Pending { data, key: au.is_random_access(), poc: order.poc, n: self.n });
            self.n += 1;
            // A decoder starts outputting once more than `delay` pictures wait: the first one it
            // shows is the lowest POC of the sequence, so that is known now.
            if self.min_poc.is_some() || self.pending.len() as i64 > self.delay {
                self.release(&mut out)?;
            }
        }
        Ok(out)
    }

    /// Fixes the lowest POC from the pictures held back (the whole sequence when it ended earlier)
    /// and turns them into packets; later pictures of the sequence follow at once.
    fn release(&mut self, out: &mut Vec<EncodedPacket>) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let min = match self.min_poc {
            Some(m) => m,
            None => {
                let m = self.pending.iter().map(|p| p.poc).min().unwrap_or(0);
                self.min_poc = Some(m);
                m
            }
        };
        for p in std::mem::take(&mut self.pending) {
            // output index = pictures of earlier sequences + pictures of this one with a lower POC
            let shown = self.cvs_n + (p.poc - min);
            let offset = shown + self.delay - p.n;
            if offset < 0 {
                return Err(enc_err("a picture is shown before it is decoded (reorder depth exceeded)"));
            }
            // the muxer's unit is the track timescale (`rate.num`); one frame is `rate.den` of them
            let composition_offset =
                offset.checked_mul(self.rate.den).and_then(|o| i32::try_from(o).ok()).ok_or_else(|| enc_err("the composition offset does not fit"))?;
            out.push(EncodedPacket { data: p.data, key: p.key, duration: self.rate.den as u32, composition_offset });
        }
        Ok(())
    }
}

/// One access unit held back until its presentation time is known.
#[derive(Debug)]
struct Pending {
    data: Vec<u8>,
    key: bool,
    poc: i64,
    n: i64,
}

impl VideoEncoder for VvcExport {
    fn backend(&self) -> &'static str {
        "ffmpeg-libvvenc"
    }

    fn sample_entry(&self) -> SampleEntry {
        let mut e = SampleEntry::vvc(self.vvcc.clone(), self.w as u16, self.h as u16);
        self.signal.apply_to(&mut e, false);
        e
    }
    fn timescale(&self) -> u32 {
        self.rate.num as u32
    }
    fn encode(&mut self, f: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
        let (w, h) = (f.width as usize, f.height as usize);
        if (f.width, f.height) != (self.w, self.h) {
            return Err(enc_err("the picture size changed during the export"));
        }
        match f.hdr {
            Some(rgb) => {
                let (kr, kb) = self.signal.kr_kb();
                cfa4_export::rgbf_to_yuv420_10(rgb, w, h, kr, kb, &mut self.y, &mut self.u, &mut self.v)?;
            }
            None => {
                let (mut y, mut u, mut v) = (Vec::new(), Vec::new(), Vec::new());
                cfa4_export::rgba_to_yuv420_8(f.rgba, w, h, &mut y, &mut u, &mut v);
                let up = |p: &[u8], out: &mut Vec<u16>| {
                    out.clear();
                    out.extend(p.iter().map(|b| u16::from(*b) << 2));
                };
                up(&y, &mut self.y);
                up(&u, &mut self.u);
                up(&v, &mut self.v);
            }
        }
        let bytes = self.enc.encode(&self.y, &self.u, &self.v).map_err(enc_err)?;
        self.packets(&bytes)
    }
    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        let bytes = self.enc.finish().map_err(enc_err)?;
        let mut out = self.packets(&bytes)?;
        self.release(&mut out)?;
        Ok(out)
    }
    fn media_start(&self) -> Option<i64> {
        (self.delay > 0).then_some(self.delay * self.rate.den)
    }
}

impl std::fmt::Debug for VvcExport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VvcExport({}x{}, {:?})", self.cfg.width, self.cfg.height, self.cfg.preset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_export::ColorSignal;

    fn with(signal: ColorSignal) -> ExportSettings {
        ExportSettings { format: Format::Vvc, signal, ..Default::default() }
    }

    #[test]
    fn sdr_writes_no_hdr_signalling() {
        assert_eq!(hdr(&with(ColorSignal::default())).unwrap(), None);
    }

    #[test]
    fn pq_carries_the_mastering_display_the_mdcv_box_has() {
        let h = hdr(&with(ColorSignal::PQ)).unwrap().unwrap();
        assert_eq!(h.transfer, 16);
        // BT.2020 primaries (G, B, R), D65, 1000 / 0.0001 cd/m² in VVenC's units
        assert_eq!(h.mastering, Some([8500, 39850, 6550, 2300, 35400, 14600, 15635, 16450, 10_000_000, 1]));
    }

    #[test]
    fn hlg_has_no_static_metadata() {
        assert_eq!(hdr(&with(ColorSignal::HLG)).unwrap(), Some(Hdr { transfer: 18, mastering: None }));
    }

    #[test]
    fn hdr_other_than_bt2020_is_refused() {
        assert!(hdr(&with(ColorSignal { primaries: 1, transfer: 16, matrix: 1 })).is_err());
    }
}
