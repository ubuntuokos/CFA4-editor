//! DV encoder: 25 Mbit/s DV (IEC 61834-2), DVCPRO 25 and DVCPRO 50 (SMPTE 314M) and DVCPRO HD
//! (SMPTE 370M, 100 Mbit/s) frames.
//!
//! The inverse of the decoder, built on the same tables: every DCT block is transformed (8-8,
//! or 2-4-8 when its two fields differ much more than its neighbouring lines), weighted and
//! given a class from its largest coefficient; each video segment (five macroblocks, 5 × 76
//! bytes of coded data) then takes the finest quantisation number (QNO) whose variable-length
//! codes fit the segment, refined per macroblock. The codes are laid out the way the decoder's
//! three passes read them back: each block in its own area, what does not fit in the free space
//! of its macroblock, then in the free space of the segment.
//!
//! The frame carries a DIF header, subcode blocks (SMPTE time code pack `0x13` when a time code
//! is given), VAUX source and source control packs (system, signal type, 4:3 / 16:9) and audio
//! blocks with an AAUX source pack: 16-bit PCM at 48 kHz, two channels (silence when no sound is
//! given). Written from the decoder's structure and the published DIF layout; no encoder source
//! (libdv, FFmpeg) was read.
//!
//! DVCPRO HD (DV-5e) is the inverse of `pro.rs`: the macroblocks sit where the decoder puts them
//! (`pro::coords`), each has eight 8x8 blocks (Y0-Y3, Cr0, Cr1, Cb0, Cb1) in smaller areas, the
//! DCT is always 8x8, a field-coded macroblock (mode bit of the blocks) holds alternate lines, and
//! the DV100 quantiser takes the QNO as an index into a table of steps that grow with the QNO
//! (at 25 and 50 Mbit/s a higher QNO is finer). The frame has no sound yet (DV-5f).

use crate::dif::{Aspect, BLOCK_SIZE, ChromaFormat, Format, SEQUENCE_SIZE, System, sct};
use crate::layout::{self, Shape};
use crate::pro::{self, Kind};
use crate::subcode::{TIMECODE_PACK, Timecode};
use crate::{Error, Result, idct, quant, vlc};

/// Picture layout of a DVCPRO HD frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HdLayout {
    /// 1080i: 1280 x 1080 at 59.94 fields/s ([`System::Lines525`]) or 1440 x 1080 at 50 fields/s
    /// ([`System::Lines625`]), four DIF channels.
    #[default]
    Interlaced1080,
    /// 720p: 960 x 720 at 59.94 ([`System::Lines525`]) or 50 ([`System::Lines625`]) frames/s,
    /// two DIF channels.
    Progressive720,
}

/// What to encode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderConfig {
    pub system: System,
    /// [`Format::Dv25`] (4:1:1 at 525 lines, 4:2:0 at 625), [`Format::Dvcpro25`] (4:1:1) or
    /// [`Format::Dvcpro50`] (4:2:2, two channels of DIF sequences) or [`Format::DvcproHd`]
    /// (4:2:2, 16:9, [`EncoderConfig::hd`] says which picture layout).
    pub format: Format,
    pub aspect: Aspect,
    /// Picture layout of [`Format::DvcproHd`] (ignored by the other formats).
    pub hd: HdLayout,
}

impl EncoderConfig {
    /// Chroma format of the pictures the encoder takes.
    pub fn chroma(&self) -> ChromaFormat {
        match (self.format, self.system) {
            (Format::Dvcpro50 | Format::DvcproHd, _) => ChromaFormat::Yuv422,
            (Format::Dv25, System::Lines625) => ChromaFormat::Yuv420,
            _ => ChromaFormat::Yuv411,
        }
    }

    /// DIF channels: 2 for DVCPRO 50 and 720p, 4 for 1080i, else 1.
    fn channels(&self) -> usize {
        match (self.format, self.hd) {
            (Format::Dvcpro50, _) | (Format::DvcproHd, HdLayout::Progressive720) => 2,
            (Format::DvcproHd, HdLayout::Interlaced1080) => 4,
            _ => 1,
        }
    }

    /// Whether the frames can carry sound: all but DVCPRO HD 720p (whose sample count per frame
    /// the 720p DIF layout does not settle without SMPTE 370M).
    pub fn has_audio(&self) -> bool {
        !(self.format == Format::DvcproHd && self.hd == HdLayout::Progressive720)
    }

    fn is_hd(&self) -> bool {
        self.format == Format::DvcproHd
    }

    /// Picture size: 720 × 480 or 720 × 576; DVCPRO HD 1280 × 1080 (60i), 1440 × 1080 (50i) or
    /// 960 × 720.
    pub fn size(&self) -> (u32, u32) {
        let ntsc = self.system == System::Lines525;
        match (self.format, self.hd) {
            (Format::DvcproHd, HdLayout::Interlaced1080) => (if ntsc { 1280 } else { 1440 }, 1080),
            (Format::DvcproHd, HdLayout::Progressive720) => (960, 720),
            _ => (720, if ntsc { 480 } else { 576 }),
        }
    }

    /// DIF sequences per channel.
    fn sequences(&self) -> usize {
        if self.system == System::Lines525 { 10 } else { 12 }
    }

    /// Bytes per encoded frame.
    pub fn frame_size(&self) -> usize {
        self.channels() * self.sequences() * SEQUENCE_SIZE
    }

    fn apt(&self) -> u8 {
        u8::from(matches!(self.format, Format::Dvcpro25 | Format::Dvcpro50 | Format::DvcproHd))
    }

    /// The stream type of the VAUX source pack.
    fn stype(&self) -> u8 {
        match (self.format, self.hd) {
            (Format::Dvcpro50, _) => 4,
            (Format::DvcproHd, HdLayout::Interlaced1080) => 0x14,
            (Format::DvcproHd, HdLayout::Progressive720) => 0x18,
            _ => 0,
        }
    }

    /// Audio samples per channel the frame `index` (from 0) of a stream carries at 48 kHz: 1920 at
    /// 625/50, and the five-frame 1600, 1602, 1602, 1602, 1602 cycle at 525/60 (8008 samples per
    /// 5 frames of 30000/1001 frames/s).
    pub fn audio_samples(&self, index: u64) -> usize {
        match self.system {
            System::Lines625 => 1920,
            System::Lines525 if index.is_multiple_of(5) => 1600,
            System::Lines525 => 1602,
        }
    }
}

/// One picture in the encoder's chroma format ([`EncoderConfig::chroma`]): tight 8-bit planes,
/// luma `width × height`, chroma `width / 4 × height` (4:1:1), `width / 2 × height / 2` (4:2:0)
/// or `width / 2 × height` (4:2:2); [`EncoderConfig::size`] gives the luma size.
#[derive(Clone, Copy, Debug)]
pub struct EncoderInput<'a> {
    pub y: &'a [u8],
    pub cb: &'a [u8],
    pub cr: &'a [u8],
    /// Two channels of 16-bit PCM at 48 kHz, each [`EncoderConfig::audio_samples`] long (longer
    /// slices are cut, shorter ones padded with silence); `None` writes silence.
    pub audio: Option<[&'a [i16]; 2]>,
    /// More channel pairs for DVCPRO 50 (one: channels 3 and 4) and DVCPRO HD 1080i (up to three),
    /// each laid out like [`EncoderInput::audio`], which is the first pair; ignored by DV and
    /// DVCPRO 25, and when `audio` is `None`.
    pub more_audio: &'a [[&'a [i16]; 2]],
    /// Time code of the frame, written to the subcode.
    pub timecode: Option<Timecode>,
}

/// DV frame encoder.
#[derive(Debug)]
pub struct Encoder {
    cfg: EncoderConfig,
    threads: bool,
    frames: u64,
}

/// Second byte of a DIF block ID: the sequence number, the channel (FSC bit for the odd channel,
/// the reserved bit below it cleared for the second pair of channels of 1080i) and reserved bits.
fn dif_id1(seq: usize, chan: usize) -> u8 {
    ((seq as u8) << 4) | ((chan as u8 & 1) << 3) | if chan >= 2 { 0x03 } else { 0x07 }
}

/// Where the coded bits of a macroblock go: the blocks of a macroblock and their areas.
struct Geometry {
    /// First byte of each block's area in a video DIF block.
    start: &'static [usize],
    /// Bits of the AC data area of each block (the area less the 12 bits of DC, DCT mode and class).
    bits: &'static [usize],
    /// AC bits of a whole segment (five macroblocks).
    segment_bits: usize,
    /// DV100: the quantisation steps grow with the QNO (otherwise they shrink).
    steps_grow: bool,
}

/// 25 and 50 Mbit/s: Y0-Y3 in 14-byte areas, Cr and Cb in 10-byte areas.
const SD_GEOMETRY: Geometry =
    Geometry { start: &[4, 18, 32, 46, 60, 70], bits: &[100, 100, 100, 100, 68, 68], segment_bits: 5 * (4 * 100 + 2 * 68), steps_grow: false };
/// 100 Mbit/s: Y0-Y3, Cr0, Cr1 in 10-byte areas, Cb0, Cb1 in 8-byte areas.
const HD_GEOMETRY: Geometry =
    Geometry { start: &[4, 14, 24, 34, 44, 54, 64, 72], bits: &[68, 68, 68, 68, 68, 68, 52, 52], segment_bits: 5 * (6 * 68 + 2 * 52), steps_grow: true };

impl Geometry {
    /// The QNOs from the finest quantisation to the coarsest. DV100 QNO 0 and 1 are the same step.
    fn finest_first(&self) -> Vec<u8> {
        if self.steps_grow { (1..=15).collect() } else { (0..=15).rev().collect() }
    }

    /// The QNOs finer than `q`, the finest first.
    fn finer_than(&self, q: u8) -> Vec<u8> {
        self.finest_first().into_iter().take_while(|&f| f != q).collect()
    }
}

impl Encoder {
    pub fn new(cfg: EncoderConfig) -> Result<Self> {
        if !matches!(cfg.format, Format::Dv25 | Format::Dvcpro25 | Format::Dvcpro50 | Format::DvcproHd) {
            return Err(Error::Unsupported(cfg.format));
        }
        Ok(Self { cfg, threads: cfg!(feature = "threads"), frames: 0 })
    }

    pub fn config(&self) -> &EncoderConfig {
        &self.cfg
    }

    /// Encode the video segments in parallel (feature `threads`; ignored without it).
    pub fn set_threads(&mut self, on: bool) {
        self.threads = on && cfg!(feature = "threads");
    }

    /// Encode one frame; the audio sample count follows the encoder's frame counter.
    pub fn encode(&mut self, input: &EncoderInput<'_>) -> Result<Vec<u8>> {
        let cfg = self.cfg;
        let (w, h) = cfg.size();
        let (w, h) = (w as usize, h as usize);
        let (sx, sy) = cfg.chroma().shifts();
        let (cw, ch) = (w >> sx, h >> sy);
        if input.y.len() < w * h || input.cb.len() < cw * ch || input.cr.len() < cw * ch {
            return Err(Error::Input(format!("planes of {w}x{h} ({cw}x{ch} chroma) expected")));
        }
        let hd = cfg.is_hd().then(|| Hd { kind: hd_kind(&cfg), is720: cfg.hd == HdLayout::Progressive720 });
        let pic = Planes { y: input.y, cb: input.cb, cr: input.cr, w, cw, chroma: cfg.chroma(), hd };
        let mut frame = vec![0xffu8; cfg.frame_size()];
        let seqs = cfg.sequences();
        let (width, is720) = (w as u32, cfg.hd == HdLayout::Progressive720);
        let skipped = |c: usize, s: usize| cfg.is_hd() && pro::skipped_by(width, is720, c, s);
        let jobs: Vec<(usize, usize, usize)> = (0..cfg.channels())
            .flat_map(|c| (0..seqs).map(move |s| (c, s)))
            .filter(|&(c, s)| !skipped(c, s))
            .flat_map(|(c, s)| (0..27).map(move |k| (c, s, k)))
            .collect();
        // video segments the picture does not use (1080i50 sequence 11 of channels 1-3, 720p50
        // sequences 10 and 11) hold zeros
        for c in 0..cfg.channels() {
            for s in (0..seqs).filter(|&s| skipped(c, s)) {
                for n in 0..135 {
                    let at = (c * seqs + s) * SEQUENCE_SIZE + (6 + (n / 15) * 16 + 1 + n % 15) * BLOCK_SIZE;
                    if let Some(dst) = frame.get_mut(at..at + BLOCK_SIZE) {
                        dst.fill(0);
                        dst[..3].copy_from_slice(&[(sct::VIDEO << 5) | 0x1f, dif_id1(s, c), n as u8]);
                    }
                }
            }
        }
        let run = |&(c, s, k): &(usize, usize, usize)| encode_segment(&pic, seqs, c, s, k);
        #[cfg(feature = "threads")]
        let segments: Vec<[[u8; BLOCK_SIZE]; 5]> = if self.threads {
            use rayon::prelude::*;
            jobs.par_iter().map(run).collect()
        } else {
            jobs.iter().map(run).collect()
        };
        #[cfg(not(feature = "threads"))]
        let segments: Vec<[[u8; BLOCK_SIZE]; 5]> = jobs.iter().map(run).collect();
        for (&(c, s, k), blocks) in jobs.iter().zip(&segments) {
            for (m, b) in blocks.iter().enumerate() {
                let n = k * 5 + m;
                let at = (c * seqs + s) * SEQUENCE_SIZE + (6 + (k / 3) * 16 + 1 + (k % 3) * 5 + m) * BLOCK_SIZE;
                if let Some(dst) = frame.get_mut(at..at + BLOCK_SIZE) {
                    dst.copy_from_slice(b);
                    dst[0] = (sct::VIDEO << 5) | 0x1f;
                    dst[1] = dif_id1(s, c);
                    dst[2] = n as u8;
                }
            }
        }
        let samples = cfg.audio_samples(self.frames);
        self.write_system_blocks(&mut frame, input, samples);
        self.frames += 1;
        Ok(frame)
    }

    /// Header, subcode, VAUX and audio blocks of every DIF sequence.
    fn write_system_blocks(&self, frame: &mut [u8], input: &EncoderInput<'_>, samples: usize) {
        let cfg = &self.cfg;
        let seqs = cfg.sequences();
        let half = seqs / 2;
        let fifty = cfg.system == System::Lines625;
        let apt = cfg.apt();
        let id = |frame: &mut [u8], at: usize, id1: u8, kind: u8, n: u8| {
            if let Some(b) = frame.get_mut(at..at + 3) {
                b.copy_from_slice(&[(kind << 5) | 0x1f, id1, n]);
            }
        };
        let put = |frame: &mut [u8], at: usize, bytes: &[u8]| {
            if let Some(d) = frame.get_mut(at..at + bytes.len()) {
                d.copy_from_slice(bytes);
            }
        };
        let source = [0x60, 0xff, 0xff, 0xc0 | (u8::from(fifty) << 5) | cfg.stype(), 0xff];
        let disp = if cfg.aspect == Aspect::Ratio16x9 { 2 } else { 0 };
        let control = [0x61, 0x3f, 0xc8 | disp, 0xfc, 0xff];
        for c in 0..cfg.channels() {
            for s in 0..seqs {
                let base = (c * seqs + s) * SEQUENCE_SIZE;
                let id1 = dif_id1(s, c);
                // header
                id(frame, base, id1, sct::HEADER, 0);
                put(frame, base + 3, &[(u8::from(fifty) << 7) | 0x3f, 0xf8 | apt, 0x78 | apt, 0x78 | apt, 0x78 | apt]);
                // subcode: six sync blocks each, time code in sync blocks 0 and 3
                for b in 0..2 {
                    let at = base + (1 + b) * BLOCK_SIZE;
                    id(frame, at, id1, sct::SUBCODE, b as u8);
                    for k in 0..6 {
                        let syb = (b * 6 + k) as u8;
                        let fr = u8::from(s >= half);
                        put(frame, at + 3 + 8 * k, &[(fr << 7) | (apt << 4) | 0x0f, 0xf0 | syb, 0xff]);
                    }
                }
                // VAUX: source and source control packs in the first and third block
                for b in 0..3 {
                    let at = base + (3 + b) * BLOCK_SIZE;
                    id(frame, at, id1, sct::VAUX, b as u8);
                    if b == 0 {
                        put(frame, at + 3, &source);
                        put(frame, at + 8, &control);
                    }
                    if b == 2 {
                        put(frame, at + 3 + 5 * 9, &source);
                        put(frame, at + 3 + 5 * 10, &control);
                    }
                }
                if cfg.channels() > 1 {
                    // audio blocks with their IDs and unused data (put_audio_pairs fills them in)
                    for b in 0..9 {
                        id(frame, base + (6 + b * 16) * BLOCK_SIZE, id1, sct::AUDIO, b as u8);
                    }
                }
            }
        }
        if let Some(tc) = input.timecode {
            put_timecode(frame, cfg.system, tc);
        }
        if cfg.channels() == 1 {
            put_audio(frame, cfg.system, samples, input.audio.unwrap_or([&[], &[]]));
        } else if let (Some(first), true) = (input.audio, cfg.has_audio()) {
            // DVCPRO 50 / DVCPRO HD 1080i: a channel pair in every DIF channel that has one
            let pairs: Vec<[&[i16]; 2]> = std::iter::once(first).chain(input.more_audio.iter().copied()).collect();
            put_audio_pairs(frame, cfg.system, samples, &pairs);
        }
    }
}

/// Write the SMPTE time code pack into the subcode of an encoded frame (sync blocks 0 and 3 of
/// both subcode blocks in every sequence): a container that knows the start time code (a raw
/// `.dv` file) fills it in after encoding.
pub fn put_timecode(frame: &mut [u8], system: System, tc: Timecode) {
    let _ = system;
    let seqs = frame.len() / SEQUENCE_SIZE;
    let pack = timecode_pack(tc);
    for s in 0..seqs {
        for b in 0..2 {
            for k in [0, 3] {
                let at = s * SEQUENCE_SIZE + (1 + b) * BLOCK_SIZE + 6 + 8 * k;
                if let Some(d) = frame.get_mut(at..at + pack.len()) {
                    d.copy_from_slice(&pack);
                }
            }
        }
    }
}

/// Write the AAUX source pack and two channels of 16-bit 48 kHz PCM (`samples` per channel;
/// missing samples are silence) into the audio blocks of an encoded frame: a container that
/// carries the sound beside the pictures (a raw `.dv` file) fills it in after encoding.
pub fn put_audio(frame: &mut [u8], system: System, samples: usize, audio: [&[i16]; 2]) {
    put_audio_pairs(frame, system, samples, &[audio]);
}

/// [`put_audio`] for any number of channel pairs: DIF channel `c` of the frame carries pair `c`
/// (DVCPRO 50: two pairs; DVCPRO HD 1080i: up to four). A DIF channel without a pair keeps its
/// audio blocks unused, and so does any DIF channel of a frame with a single pair.
pub fn put_audio_pairs(frame: &mut [u8], system: System, samples: usize, pairs: &[[&[i16]; 2]]) {
    let fifty = system == System::Lines625;
    let seqs = if fifty { 12 } else { 10 };
    let half = seqs / 2;
    let min = if fifty { 1896 } else { 1580 };
    let af = (samples.saturating_sub(min)).min(63) as u8;
    // the AAUX stream type says how many channel pairs the frame can hold: 0, 2 (DVCPRO 50) or 3 (HD)
    let dif_channels = (frame.len() / (seqs * SEQUENCE_SIZE)).clamp(1, 4);
    let stype = match dif_channels {
        1 => 0,
        2 => 2,
        _ => 3,
    };
    let aaux_source = [0x50, 0xc0 | af, 0x00, 0xc0 | (u8::from(fifty) << 5) | stype, 0xc0];
    let stride = if fifty { 54 } else { 45 };
    for (c, audio) in pairs.iter().enumerate().take(dif_channels) {
        for s in 0..seqs {
            let base = (c * seqs + s) * SEQUENCE_SIZE;
            let (chan, ds) = if s < half { (0, s) } else { (1, s - half) };
            let pcm = audio.get(chan).copied().unwrap_or(&[]);
            let first_pack = if s.is_multiple_of(2) { 3 } else { 0 };
            for b in 0..9 {
                let at = base + (6 + b * 16) * BLOCK_SIZE;
                let Some(block) = frame.get_mut(at..at + BLOCK_SIZE) else { continue };
                block[..3].copy_from_slice(&[(sct::AUDIO << 5) | 0x1f, dif_id1(s, c), b as u8]);
                if b == first_pack {
                    block[3..8].copy_from_slice(&aaux_source);
                }
                let Some(base_pos) = crate::audio::unshuffle(fifty, ds, b) else { continue };
                for k in 0..36 {
                    let n = base_pos + k * stride;
                    let v = if n < samples { pcm.get(n).copied().unwrap_or(0) } else { 0 };
                    block[8 + 2 * k..10 + 2 * k].copy_from_slice(&v.to_be_bytes());
                }
            }
        }
    }
}

/// The SMPTE time code pack of a frame (BCD; flags clear).
fn timecode_pack(tc: Timecode) -> [u8; 5] {
    let bcd = |v: u8| ((v / 10) << 4) | (v % 10);
    [TIMECODE_PACK, bcd(tc.frames.min(39)) | (u8::from(tc.drop_frame) << 6), bcd(tc.seconds.min(59)), bcd(tc.minutes.min(59)), bcd(tc.hours.min(23))]
}

struct Planes<'a> {
    y: &'a [u8],
    cb: &'a [u8],
    cr: &'a [u8],
    w: usize,
    cw: usize,
    chroma: ChromaFormat,
    hd: Option<Hd>,
}

/// What the DVCPRO HD macroblock placement and quantiser depend on.
#[derive(Clone, Copy)]
struct Hd {
    kind: Kind,
    is720: bool,
}

fn hd_kind(cfg: &EncoderConfig) -> Kind {
    match (cfg.hd, cfg.system) {
        (HdLayout::Progressive720, _) => Kind::Hd960,
        (HdLayout::Interlaced1080, System::Lines525) => Kind::Hd1280,
        (HdLayout::Interlaced1080, System::Lines625) => Kind::Hd1440,
    }
}

/// `w × h` pixels at (`x`, `y`) of `plane` into `dst` at column `dst_x`.
fn get(plane: &[u8], stride: usize, x: usize, y: usize, w: usize, h: usize, dst: &mut [u8; 64], dst_x: usize) {
    for r in 0..h {
        if let (Some(src), Some(d)) = (plane.get((y + r) * stride + x..(y + r) * stride + x + w), dst.get_mut(r * 8 + dst_x..r * 8 + dst_x + w)) {
            d.copy_from_slice(src);
        }
    }
}

/// The six 8x8 blocks (Y0-Y3, Cr, Cb) of a macroblock, as the decoder places them.
fn fetch(p: &Planes<'_>, x: usize, y: usize, shape: Shape) -> [[u8; 64]; 6] {
    let mut b = [[128u8; 64]; 6];
    match shape {
        Shape::Wide411 => {
            for (i, blk) in b.iter_mut().take(4).enumerate() {
                get(p.y, p.w, x + 8 * i, y, 8, 8, blk, 0);
            }
            get(p.cr, p.cw, x / 4, y, 8, 8, &mut b[4], 0);
            get(p.cb, p.cw, x / 4, y, 8, 8, &mut b[5], 0);
        }
        Shape::Right411 | Shape::Square420 => {
            get(p.y, p.w, x, y, 8, 8, &mut b[0], 0);
            get(p.y, p.w, x + 8, y, 8, 8, &mut b[1], 0);
            get(p.y, p.w, x, y + 8, 8, 8, &mut b[2], 0);
            get(p.y, p.w, x + 8, y + 8, 8, 8, &mut b[3], 0);
            if shape == Shape::Right411 {
                for (i, plane) in [p.cr, p.cb].into_iter().enumerate() {
                    get(plane, p.cw, x / 4, y, 4, 8, &mut b[4 + i], 0);
                    get(plane, p.cw, x / 4, y + 8, 4, 8, &mut b[4 + i], 4);
                }
            } else {
                get(p.cr, p.cw, x / 2, y / 2, 8, 8, &mut b[4], 0);
                get(p.cb, p.cw, x / 2, y / 2, 8, 8, &mut b[5], 0);
            }
        }
    }
    b
}

/// 2-4-8 when the lines of one field differ much less from each other than from the lines of
/// the other field (motion between the fields).
fn interlaced(p: &[u8; 64]) -> bool {
    let d = |a: usize, b: usize| -> u32 { (0..8).map(|x| u32::from(p[a * 8 + x].abs_diff(p[b * 8 + x]))).sum() };
    let adjacent: u32 = (0..7).map(|r| d(r, r + 1)).sum();
    let same_field: u32 = (0..6).map(|r| d(r, r + 2)).sum();
    adjacent > 256 && adjacent * 3 > same_field * 7
}

/// The quantiser of a block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quant {
    /// 25 and 50 Mbit/s (IEC 61834-2, SMPTE 314M).
    Sd,
    /// DV100: 720p or 1080 weights, luma or chroma.
    Hd { is720: bool, chroma: bool },
}

/// One transformed block, ready to quantise.
struct Coded {
    dc: i32,
    /// 2-4-8 DCT (25 / 50 Mbit/s), or the field-coded flag of a DVCPRO HD macroblock.
    mode248: bool,
    class: u8,
    quant: Quant,
    /// Coefficients in zigzag order (index 0 unused).
    zz: [f32; 64],
}

fn transform(p: &[u8; 64]) -> Coded {
    let mode248 = interlaced(p);
    let c = if mode248 { idct::fdct_248(p) } else { idct::fdct_88(p) };
    let scan = if mode248 { &quant::SCAN_248 } else { &quant::SCAN_88 };
    let mut zz = [0f32; 64];
    for (i, z) in zz.iter_mut().enumerate().skip(1) {
        *z = c[usize::from(scan[i] & 63)];
    }
    // the largest amplitude at the finest step of class 2 picks the class: flat blocks get finer
    // steps, very large coefficients need class 3's doubled step to stay within 255
    let (f, _) = quant::factors(mode248, 2, 15);
    let max = (1..64).map(|i| (zz[i] / f[usize::from(scan[i] & 63)]).abs()).fold(0f32, f32::max);
    let class = match max {
        m if m > 255.0 => 3,
        m if m > 48.0 => 2,
        m if m > 16.0 => 1,
        _ => 0,
    };
    let dc = ((c[0] / 4.0).round() as i32).clamp(-256, 255);
    Coded { dc, mode248, class, quant: Quant::Sd, zz }
}

/// Quantised amplitudes (zigzag order) of a block at `qno`.
fn quantise(b: &Coded, qno: u8) -> [i16; 64] {
    let mut a = [0i16; 64];
    if let Quant::Hd { is720, chroma } = b.quant {
        // the decoder's coefficient is `a * step * weight / 2^14` with `step = QSTEP[qno] << (class + 9)`
        let w = pro::hd_weights(is720, chroma);
        let step = (pro::DV100_QSTEP[usize::from(qno & 15)] << (u32::from(b.class & 3) + 9)) as f32;
        for i in 1..64 {
            let v = b.zz[i] * 16384.0 / (step * w[i] as f32);
            // rounding with a small dead zone
            let m = (v.abs() + 0.45).floor().min(255.0) as i16;
            a[i] = if v < 0.0 { -m } else { m };
        }
        return a;
    }
    let (f, extra) = quant::factors(b.mode248, b.class, qno);
    let scan = if b.mode248 { &quant::SCAN_248 } else { &quant::SCAN_88 };
    for i in 1..64 {
        let v = b.zz[i] / (f[usize::from(scan[i] & 63)] * extra);
        // rounding with a small dead zone
        let m = (v.abs() + 0.375).floor().min(255.0) as i16;
        a[i] = if v < 0.0 { -m } else { m };
    }
    a
}

/// Encoding of `(run, amp)` codes: the table entries (without sign) and the escapes.
struct Vlc {
    /// `direct[run][amp]` = (bits, length) without the sign bit.
    direct: Vec<[Option<(u32, u8)>; 256]>,
    eob: (u32, u8),
}

fn vlc_table() -> &'static Vlc {
    static T: std::sync::OnceLock<Vlc> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut direct = vec![[None; 256]; 64];
        for (bits, len, run, amp) in vlc::codes() {
            if let Some(slot) = direct.get_mut(usize::from(run)).and_then(|r| r.get_mut(usize::from(amp))) {
                *slot = Some((bits, len));
            }
        }
        // run escape: 1111110 + 6-bit run, amplitude 0 (runs 6..=61)
        for run in 6..=61usize {
            if let Some(slot) = direct.get_mut(run).and_then(|r| r.get_mut(0)) {
                *slot = Some(((0b111_1110 << 6) | run as u32, 13));
            }
        }
        // amplitude escape: 1111111 + 8-bit amplitude, run 0 (amplitudes 23..=255)
        if let Some(r) = direct.get_mut(0) {
            for (amp, slot) in r.iter_mut().enumerate().skip(23) {
                *slot = Some(((0b111_1111 << 8) | amp as u32, 15));
            }
        }
        Vlc { direct, eob: vlc::eob() }
    })
}

impl Vlc {
    fn code(&self, run: usize, amp: usize) -> Option<(u32, u8)> {
        self.direct.get(run).and_then(|r| r.get(amp)).copied().flatten()
    }

    /// The codes for `run` zeros followed by `amp` (> 0, without its sign): either one table
    /// code, or the zeros as a zero-amplitude code (`n` zeros = run `n - 1`, amplitude 0) and
    /// then a shorter-run code, whichever is shortest.
    fn pair(&self, run: usize, amp: usize) -> [(u32, u8); 2] {
        let mut best: Option<([(u32, u8); 2], u32)> = self.code(run, amp).map(|c| ([c, (0, 0)], u32::from(c.1)));
        for tail in 0..run {
            let (Some(z), Some(c)) = (self.code(run - tail - 1, 0), self.code(tail, amp)) else { continue };
            let n = u32::from(z.1) + u32::from(c.1);
            if best.is_none_or(|(_, b)| n < b) {
                best = Some(([z, c], n));
            }
        }
        best.map_or([(0, 0); 2], |(c, _)| c)
    }

    /// The bits of a block's AC data: codes with sign bits and the end of block.
    fn block(&self, amps: &[i16; 64], out: &mut Bits) {
        let mut run = 0usize;
        for &a in amps.iter().skip(1) {
            if a == 0 {
                run += 1;
                continue;
            }
            let [first, second] = self.pair(run, usize::from(a.unsigned_abs()));
            out.push(first.0, first.1);
            out.push(second.0, second.1);
            out.push(u32::from(a < 0), 1);
            run = 0;
        }
        out.push(self.eob.0, self.eob.1);
    }
}

/// A bit string, one byte per bit.
#[derive(Default, Clone)]
struct Bits(Vec<u8>);

impl Bits {
    fn push(&mut self, v: u32, n: u8) {
        for i in (0..u32::from(n)).rev() {
            self.0.push(((v >> i) & 1) as u8);
        }
    }
}

/// The coded bits of a macroblock's blocks at `qno`.
fn code_mb(blocks: &[Coded], qno: u8) -> Vec<Bits> {
    let t = vlc_table();
    blocks
        .iter()
        .map(|blk| {
            let mut b = Bits::default();
            t.block(&quantise(blk, qno), &mut b);
            b
        })
        .collect()
}

fn total(mbs: &[Vec<Bits>]) -> usize {
    mbs.iter().flat_map(|m| m.iter()).map(|b| b.0.len()).sum()
}

fn encode_segment(pic: &Planes<'_>, seqs: usize, chan: usize, seq: usize, k: usize) -> [[u8; BLOCK_SIZE]; 5] {
    if let Some(hd) = pic.hd {
        let mbs: Vec<Vec<Coded>> = (0..5)
            .map(|m| {
                let (x, y) = pro::coords(hd.kind, seqs, chan, seq, k, m);
                encode_mb_hd(pic, hd, x, y)
            })
            .collect();
        return fit_segment(mbs, &HD_GEOMETRY);
    }
    let mbs: Vec<Vec<Coded>> = (0..5)
        .map(|m| {
            let px = if pic.chroma == ChromaFormat::Yuv422 {
                let (x, y) = pro::sd422_position(seqs, chan, seq, k, m);
                fetch422(pic, x * 8, y * 8)
            } else {
                let (x, y, shape) = layout::place(pic.chroma, seqs, seq, k, m);
                fetch(pic, x, y, shape)
            };
            (0..6).map(|i| if pic.chroma == ChromaFormat::Yuv422 && matches!(i, 1 | 3) { dummy() } else { transform(&px[i]) }).collect()
        })
        .collect();
    fit_segment(mbs, &SD_GEOMETRY)
}

/// `rows` lines (every `step`-th line from `y`) of `w` pixels at (`x`, `y`) of `plane` into `dst`
/// from its row `dst_row`, column `dst_x`: the inverse of the decoder's `put`.
#[allow(clippy::too_many_arguments)]
fn get_lines(plane: &[u8], stride: usize, x: usize, y: usize, step: usize, w: usize, rows: usize, dst: &mut [u8; 64], dst_row: usize, dst_x: usize) {
    for r in 0..rows {
        let at = (y + r * step) * stride + x;
        let to = (dst_row + r) * 8 + dst_x;
        if let (Some(src), Some(d)) = (plane.get(at..at + w), dst.get_mut(to..to + w)) {
            d.copy_from_slice(src);
        }
    }
}

/// The eight 8x8 blocks (Y0-Y3, Cr0, Cr1, Cb0, Cb1) of a DVCPRO HD macroblock at (`mx`, `my`) in
/// units of 8 pixels, as the decoder (`pro::place`) puts them: 16x16 luma and 8x16 chroma (a field
/// macroblock splits them into the two fields), or in the last 8 lines of a 1080 picture 32x8 luma
/// and 16x8 chroma.
fn fetch_hd(p: &Planes<'_>, mx: usize, my: usize, field: bool) -> [[u8; 64]; 8] {
    let mut b = [[128u8; 64]; 8];
    let (px, py, cx) = (mx * 8, my * 8, mx * 4);
    let (w, cw) = (p.w, p.cw);
    if my == pro::LAST_ROW_1080 {
        if field {
            for (i, (dx, dy)) in [(0, 0), (8, 0), (0, 1), (8, 1)].into_iter().enumerate() {
                get_lines(p.y, w, px + dx, py + dy, 2, 8, 4, &mut b[i], 0, 0);
                get_lines(p.y, w, px + dx + 16, py + dy, 2, 8, 4, &mut b[i], 4, 0);
            }
            for (plane, first) in [(p.cr, 4), (p.cb, 6)] {
                for dy in 0..2 {
                    get_lines(plane, cw, cx, py + dy, 2, 8, 4, &mut b[first + dy], 0, 0);
                    get_lines(plane, cw, cx + 8, py + dy, 2, 8, 4, &mut b[first + dy], 4, 0);
                }
            }
        } else {
            for (i, blk) in b.iter_mut().take(4).enumerate() {
                get_lines(p.y, w, px + 8 * i, py, 1, 8, 8, blk, 0, 0);
            }
            for (plane, first) in [(p.cr, 4), (p.cb, 6)] {
                get_lines(plane, cw, cx, py, 1, 8, 8, &mut b[first], 0, 0);
                get_lines(plane, cw, cx + 8, py, 1, 8, 8, &mut b[first + 1], 0, 0);
            }
        }
        return b;
    }
    let (step, down) = if field { (2, 1) } else { (1, 8) };
    for (i, blk) in b.iter_mut().take(4).enumerate() {
        get_lines(p.y, w, px + 8 * (i & 1), py + down * (i >> 1), step, 8, 8, blk, 0, 0);
    }
    for (plane, first) in [(p.cr, 4), (p.cb, 6)] {
        get_lines(plane, cw, cx, py, step, 8, 8, &mut b[first], 0, 0);
        get_lines(plane, cw, cx, py + down, step, 8, 8, &mut b[first + 1], 0, 0);
    }
    b
}

/// Whether the lines of one field of the luma of a DVCPRO HD macroblock differ much less from
/// each other than from the lines of the other field (motion between the fields): the
/// macroblock is then field-coded.
fn hd_field(p: &Planes<'_>, mx: usize, my: usize) -> bool {
    let (x, y) = (mx * 8, my * 8);
    let (w, rows) = if my == pro::LAST_ROW_1080 { (32, 8) } else { (16, 16) };
    let line = |r: usize| p.y.get((y + r) * p.w + x..(y + r) * p.w + x + w);
    let d = |a: usize, b: usize| -> u32 {
        match (line(a), line(b)) {
            (Some(l), Some(m)) => l.iter().zip(m).map(|(&u, &v)| u32::from(u.abs_diff(v))).sum(),
            _ => 0,
        }
    };
    let adjacent: u32 = (0..rows - 1).map(|r| d(r, r + 1)).sum();
    let same_field: u32 = (0..rows - 2).map(|r| d(r, r + 2)).sum();
    adjacent * 2 > 9 * (w * (rows - 1)) as u32 && adjacent * 3 > same_field * 7
}

/// The class of a DV100 block from its largest weighted coefficient at the finest step: busy
/// blocks get the coarser steps of higher classes, and always one where the amplitudes stay
/// below 256 at the finest QNO.
fn hd_class(zz: &[f32; 64], weights: &[u32; 64]) -> u8 {
    let max = (1..64).map(|i| zz[i].abs() * 32.0 / weights[i] as f32).fold(0f32, f32::max);
    match max {
        m if m > 960.0 => 3,
        m if m > 480.0 => 2,
        m if m > 192.0 => 1,
        _ => 0,
    }
}

fn transform_hd(p: &[u8; 64], field: bool, is720: bool, chroma: bool) -> Coded {
    let c = idct::fdct_88(p);
    let mut zz = [0f32; 64];
    for (i, z) in zz.iter_mut().enumerate().skip(1) {
        *z = c[usize::from(quant::SCAN_88[i] & 63)];
    }
    let class = hd_class(&zz, pro::hd_weights(is720, chroma));
    let dc = ((c[0] / 4.0).round() as i32).clamp(-256, 255);
    Coded { dc, mode248: field, class, quant: Quant::Hd { is720, chroma }, zz }
}

/// The eight transformed blocks of the DVCPRO HD macroblock at (`mx`, `my`).
fn encode_mb_hd(p: &Planes<'_>, hd: Hd, mx: usize, my: usize) -> Vec<Coded> {
    let field = !hd.is720 && hd_field(p, mx, my);
    fetch_hd(p, mx, my, field).iter().enumerate().map(|(i, blk)| transform_hd(blk, field, hd.is720, i >= 4)).collect()
}

/// The unused luma slots of a DVCPRO 50 macroblock: DC at its lowest, no coefficients.
fn dummy() -> Coded {
    Coded { dc: -256, mode248: false, class: 0, quant: Quant::Sd, zz: [0.0; 64] }
}

/// The six block slots of a DVCPRO 50 macroblock (16x8 pixels at luma (`x`, `y`)): Y0, unused,
/// Y1, unused, Cr, Cb.
fn fetch422(p: &Planes<'_>, x: usize, y: usize) -> [[u8; 64]; 6] {
    let mut b = [[128u8; 64]; 6];
    get(p.y, p.w, x, y, 8, 8, &mut b[0], 0);
    get(p.y, p.w, x + 8, y, 8, 8, &mut b[2], 0);
    get(p.cr, p.cw, x / 2, y, 8, 8, &mut b[4], 0);
    get(p.cb, p.cw, x / 2, y, 8, 8, &mut b[5], 0);
    b
}

/// Quantise the five macroblocks of a segment to fit and lay them out in five DIF blocks.
fn fit_segment(mut mbs: Vec<Vec<Coded>>, geom: &Geometry) -> [[u8; BLOCK_SIZE]; 5] {
    // the finest common QNO that fits, then finer QNOs for single macroblocks while it still fits
    let order = geom.finest_first();
    let mut qno = [order.last().copied().unwrap_or(0); 5];
    let mut coded: Vec<Vec<Bits>> = Vec::new();
    for (n, &q) in order.iter().enumerate() {
        let c: Vec<Vec<Bits>> = mbs.iter().map(|b| code_mb(b, q)).collect();
        if total(&c) <= geom.segment_bits || n + 1 == order.len() {
            qno = [q; 5];
            coded = c;
            break;
        }
    }
    for m in 0..5 {
        for q in geom.finer_than(qno[m]) {
            let Some(mb) = mbs.get(m) else { break };
            let c = code_mb(mb, q);
            let before: usize = coded.get(m).map_or(0, |b| b.iter().map(|x| x.0.len()).sum());
            let after: usize = c.iter().map(|x| x.0.len()).sum();
            if total(&coded) - before + after <= geom.segment_bits {
                if let Some(slot) = coded.get_mut(m) {
                    *slot = c;
                }
                qno[m] = q;
                break;
            }
        }
    }
    // still too long at the finest... coarsest QNO: drop the last codes of the longest blocks
    while total(&coded) > geom.segment_bits {
        if !drop_last_coefficient(&mut mbs, &qno, &mut coded) {
            break;
        }
    }
    layout_segment(&mbs, &qno, &coded, geom)
}

/// Zero the last non-zero coefficient of the longest block and re-code it; false when nothing is
/// left to drop.
fn drop_last_coefficient(mbs: &mut [Vec<Coded>], qno: &[u8; 5], coded: &mut [Vec<Bits>]) -> bool {
    let mut longest: Option<(usize, usize, usize)> = None;
    for (m, c) in coded.iter().enumerate() {
        for (b, bits) in c.iter().enumerate() {
            if longest.is_none_or(|(_, _, n)| bits.0.len() > n) {
                longest = Some((m, b, bits.0.len()));
            }
        }
    }
    let Some((m, b, _)) = longest else { return false };
    let q = qno.get(m).copied().unwrap_or(0);
    let Some(blk) = mbs.get_mut(m).and_then(|mb| mb.get_mut(b)) else { return false };
    let amps = quantise(blk, q);
    let Some(last) = (1..64).rev().find(|&i| amps[i] != 0) else { return false };
    blk.zz[last] = 0.0;
    let mut bits = Bits::default();
    vlc_table().block(&quantise(blk, q), &mut bits);
    if let Some(slot) = coded.get_mut(m).and_then(|c| c.get_mut(b)) {
        *slot = bits;
    }
    true
}

/// Lay the coded bits out in the five DIF video blocks (IDs filled in by the caller): each block
/// in its own area, overflow in the free space of its macroblock, then of the segment.
fn layout_segment(mbs: &[Vec<Coded>], qno: &[u8; 5], coded: &[Vec<Bits>], geom: &Geometry) -> [[u8; BLOCK_SIZE]; 5] {
    let nb = geom.bits.len();
    // bit buffers of the areas of every block, all ones (unused space)
    let mut areas: Vec<Vec<u8>> = (0..5).flat_map(|_| geom.bits.iter().map(|&n| vec![1u8; n])).collect();
    // pass 1
    let mut left: Vec<&[u8]> = Vec::with_capacity(5 * nb);
    let mut used = vec![0usize; 5 * nb];
    for m in 0..5 {
        for b in 0..nb {
            let i = m * nb + b;
            let bits: &[u8] = coded.get(m).and_then(|c| c.get(b)).map_or(&[], |x| &x.0);
            let n = bits.len().min(geom.bits[b]);
            if let Some(a) = areas.get_mut(i) {
                a[..n].copy_from_slice(&bits[..n]);
            }
            used[i] = n;
            left.push(&bits[n..]);
        }
    }
    // free space of the blocks that ended, as (area, from, to)
    let free = |used: &[usize], left: &[&[u8]], i: usize| -> Option<(usize, usize, usize)> {
        let to = geom.bits[i % nb];
        (left[i].is_empty() && used[i] < to).then_some((i, used[i], to))
    };
    // pass 2: within each macroblock
    let mut seg_free: Vec<(usize, usize, usize)> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    for m in 0..5 {
        let mut pool: Vec<(usize, usize, usize)> = (m * nb..(m + 1) * nb).filter_map(|i| free(&used, &left, i)).collect();
        for i in m * nb..(m + 1) * nb {
            if left[i].is_empty() {
                continue;
            }
            let rest = fill(&mut areas, &mut pool, left[i]);
            left[i] = rest;
            if !left[i].is_empty() {
                pending.push(i);
            }
        }
        seg_free.extend(pool);
    }
    // pass 3: across the segment
    for i in pending {
        let rest = fill(&mut areas, &mut seg_free, left[i]);
        left[i] = rest;
    }
    let mut out = [[0xffu8; BLOCK_SIZE]; 5];
    for (m, blk) in out.iter_mut().enumerate() {
        blk[3] = qno.get(m).copied().unwrap_or(0) & 0x0f;
        for b in 0..nb {
            let Some(c) = mbs.get(m).and_then(|mb| mb.get(b)) else { continue };
            let start = geom.start[b] * 8;
            let mut bits = Bits::default();
            bits.push((c.dc & 0x1ff) as u32, 9);
            bits.push(u32::from(c.mode248), 1);
            bits.push(u32::from(c.class), 2);
            bits.0.extend_from_slice(areas.get(m * nb + b).map_or(&[][..], |a| a.as_slice()));
            for (j, &bit) in bits.0.iter().enumerate() {
                let (byte, shift) = ((start + j) / 8, 7 - (start + j) % 8);
                if let Some(v) = blk.get_mut(byte) {
                    *v = (*v & !(1 << shift)) | (bit << shift);
                }
            }
        }
    }
    out
}

/// Write `bits` into the free ranges of `pool` from the front, consuming them; returns what did
/// not fit.
fn fill<'b>(areas: &mut [Vec<u8>], pool: &mut Vec<(usize, usize, usize)>, mut bits: &'b [u8]) -> &'b [u8] {
    while !bits.is_empty() {
        let Some(&(i, from, to)) = pool.first() else { break };
        let n = bits.len().min(to - from);
        if let Some(dst) = areas.get_mut(i).and_then(|a| a.get_mut(from..from + n)) {
            dst.copy_from_slice(&bits[..n]);
        }
        bits = &bits[n..];
        if from + n == to {
            pool.remove(0);
        } else if let Some(first) = pool.first_mut() {
            first.1 = from + n;
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Decoder, decode_audio, timecode};

    /// A picture with gradients, edges and fine texture.
    fn picture(cfg: &EncoderConfig, seed: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let (w, h) = cfg.size();
        let (w, h) = (w as usize, h as usize);
        let (sx, sy) = cfg.chroma().shifts();
        let (cw, ch) = (w >> sx, h >> sy);
        let mut r = seed;
        let mut noise = move || {
            r = r.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((r >> 16) % 9) as i32 - 4
        };
        let y = (0..w * h)
            .map(|i| {
                let (x, yy) = ((i % w) as i32, (i / w) as i32);
                let base = 40 + (x * 160 / w as i32) + if (x / 90 + yy / 60) % 2 == 0 { 20 } else { 0 };
                (base + noise()).clamp(16, 235) as u8
            })
            .collect();
        let cb = (0..cw * ch).map(|i| (128 + ((i % cw) as i32 * 60 / cw as i32) - 30) as u8).collect();
        let cr = (0..cw * ch).map(|i| (100 + ((i / cw) as i32 * 50 / ch as i32)) as u8).collect();
        (y, cb, cr)
    }

    fn psnr(a: &[u8], b: &[u8]) -> f64 {
        let mse = a.iter().zip(b).map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2)).sum::<f64>() / a.len() as f64;
        10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
    }

    #[test]
    fn every_code_decodes_back() {
        let t = vlc_table();
        let dec = vlc::table();
        for run in 0..63usize {
            for amp in 1..=255usize {
                let mut amps = [0i16; 64];
                if run + 1 > 63 {
                    continue;
                }
                amps[run + 1] = -(amp as i16);
                let mut bits = Bits::default();
                t.block(&amps, &mut bits);
                let mut blk = crate::segment::test_block();
                assert!(crate::segment::test_run(&mut blk, dec, &bits.0), "run {run} amp {amp}");
                assert_eq!(blk.amps, amps, "run {run} amp {amp}");
            }
        }
    }

    #[test]
    fn round_trip_through_the_decoder() {
        for (system, format) in [(System::Lines525, Format::Dv25), (System::Lines625, Format::Dv25), (System::Lines625, Format::Dvcpro25)] {
            let cfg = EncoderConfig { system, format, aspect: Aspect::Ratio16x9, hd: HdLayout::default() };
            let (y, cb, cr) = picture(&cfg, 7);
            let tc = Timecode { hours: 1, minutes: 2, seconds: 3, frames: 4, drop_frame: system == System::Lines525 };
            let left: Vec<i16> = (0..1920).map(|i| ((i as f32 * 0.05).sin() * 12000.0) as i16).collect();
            let right: Vec<i16> = left.iter().map(|v| -v / 2).collect();
            let mut enc = Encoder::new(cfg).unwrap();
            let frame = enc.encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: Some([&left, &right]), more_audio: &[], timecode: Some(tc) }).unwrap();
            assert_eq!(frame.len(), cfg.frame_size());
            let pic = Decoder::new().decode(&frame).unwrap();
            assert_eq!((pic.profile.format, pic.profile.chroma, pic.profile.aspect), (format, cfg.chroma(), Aspect::Ratio16x9), "{cfg:?}");
            assert_eq!((pic.errors, pic.concealed), (0, 0), "{cfg:?}");
            let (py, pcb, pcr) = (psnr(&y, &pic.y), psnr(&cb, &pic.cb), psnr(&cr, &pic.cr));
            assert!(py > 38.0 && pcb > 40.0 && pcr > 40.0, "{cfg:?}: PSNR {py:.1} / {pcb:.1} / {pcr:.1}");
            assert_eq!(timecode(&frame), Some(tc));
            let a = decode_audio(&frame).unwrap();
            let n = cfg.audio_samples(0);
            assert_eq!((a.format.sample_rate, a.format.bits, a.format.samples, a.errors), (48_000, 16, n, 0));
            assert_eq!(a.channels[0], left[..n]);
            assert_eq!(a.channels[1], right[..n]);
        }
    }

    /// DV-5f: DVCPRO 50 and DVCPRO HD 1080i frames carry a channel pair per DIF channel.
    #[test]
    fn four_channel_sound_round_trips() {
        let cases = [
            (System::Lines525, Format::Dvcpro50, HdLayout::default(), 4),
            (System::Lines625, Format::Dvcpro50, HdLayout::default(), 4),
            (System::Lines525, Format::DvcproHd, HdLayout::Interlaced1080, 4),
            (System::Lines625, Format::DvcproHd, HdLayout::Interlaced1080, 8),
        ];
        for (system, format, hd, channels) in cases {
            let cfg = EncoderConfig { system, format, aspect: Aspect::Ratio16x9, hd };
            let (y, cb, cr) = picture(&cfg, 5);
            let n = cfg.audio_samples(0);
            let pcm: Vec<Vec<i16>> =
                (0..channels).map(|c| (0..n).map(|i| ((i as f32 * 0.03 * (c + 1) as f32).sin() * 9000.0) as i16 + c as i16).collect()).collect();
            let pairs: Vec<[&[i16]; 2]> = pcm.chunks(2).map(|p| [&p[0][..], &p[1][..]]).collect();
            let input = EncoderInput { y: &y, cb: &cb, cr: &cr, audio: Some(pairs[0]), more_audio: &pairs[1..], timecode: None };
            let frame = Encoder::new(cfg).unwrap().encode(&input).unwrap();
            let a = decode_audio(&frame).unwrap();
            assert_eq!((a.format.channels, a.format.samples, a.errors), (channels, n, 0), "{cfg:?}");
            for (c, want) in pcm.iter().enumerate() {
                assert_eq!(&a.channels[c], want, "{cfg:?} channel {c}");
            }
            // the picture is still decoded
            let pic = Decoder::new().decode(&frame).unwrap();
            assert_eq!((pic.errors, pic.concealed), (0, 0), "{cfg:?}");
        }
    }

    /// DVCPRO HD 720p keeps silent audio blocks (its sample count per frame is not settled).
    #[test]
    fn hd_720p_stays_silent() {
        let cfg = EncoderConfig { system: System::Lines625, format: Format::DvcproHd, aspect: Aspect::Ratio16x9, hd: HdLayout::Progressive720 };
        let (y, cb, cr) = picture(&cfg, 5);
        let pcm = vec![1000i16; 1920];
        let frame =
            Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: Some([&pcm, &pcm]), more_audio: &[], timecode: None }).unwrap();
        assert!(decode_audio(&frame).is_none());
    }

    #[test]
    fn dvcpro50_round_trip_through_the_decoder() {
        for system in [System::Lines525, System::Lines625] {
            let cfg = EncoderConfig { system, format: Format::Dvcpro50, aspect: Aspect::Ratio16x9, hd: HdLayout::default() };
            let (y, cb, cr) = picture(&cfg, 11);
            let tc = Timecode { hours: 1, minutes: 2, seconds: 3, frames: 4, drop_frame: system == System::Lines525 };
            let frame = Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: None, more_audio: &[], timecode: Some(tc) }).unwrap();
            assert_eq!(frame.len(), cfg.frame_size());
            assert_eq!(frame.len(), if system == System::Lines525 { 240_000 } else { 288_000 });
            let pic = Decoder::new().decode(&frame).unwrap();
            assert_eq!((pic.profile.format, pic.profile.chroma, pic.profile.aspect), (Format::Dvcpro50, ChromaFormat::Yuv422, Aspect::Ratio16x9));
            assert_eq!((pic.errors, pic.concealed), (0, 0), "{system:?}");
            let (py, pcb, pcr) = (psnr(&y, &pic.y), psnr(&cb, &pic.cb), psnr(&cr, &pic.cr));
            assert!(py > 42.0 && pcb > 42.0 && pcr > 42.0, "{system:?}: PSNR {py:.1} / {pcb:.1} / {pcr:.1}");
            assert_eq!(timecode(&frame), Some(tc));
        }
    }

    #[test]
    fn ntsc_audio_follows_the_five_frame_cycle() {
        let cfg = EncoderConfig { system: System::Lines525, format: Format::Dv25, aspect: Aspect::Ratio4x3, hd: HdLayout::default() };
        let (y, cb, cr) = picture(&cfg, 1);
        let mut enc = Encoder::new(cfg).unwrap();
        let counts: Vec<usize> = (0..6)
            .map(|_| {
                let f = enc.encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: None, more_audio: &[], timecode: None }).unwrap();
                assert_eq!(timecode(&f), None);
                decode_audio(&f).unwrap().format.samples
            })
            .collect();
        assert_eq!(counts, [1600, 1602, 1602, 1602, 1602, 1600]);
    }

    #[test]
    fn noise_still_fits_and_decodes_cleanly() {
        let cfg = EncoderConfig { system: System::Lines625, format: Format::Dv25, aspect: Aspect::Ratio4x3, hd: HdLayout::default() };
        let mut r = 99u32;
        let mut next = move || {
            r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (r >> 24) as u8
        };
        let y: Vec<u8> = (0..720 * 576).map(|_| next()).collect();
        let c: Vec<u8> = (0..360 * 288).map(|_| next()).collect();
        let f = Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &c, cr: &c, audio: None, more_audio: &[], timecode: None }).unwrap();
        let pic = Decoder::new().decode(&f).unwrap();
        assert_eq!((pic.errors, pic.concealed), (0, 0));
    }

    /// Planes of a pattern in which almost every pixel differs from its neighbours.
    fn hash_planes(cfg: &EncoderConfig) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let (w, h) = cfg.size();
        let (w, h) = (w as usize, h as usize);
        let f = |i: usize, k: usize| ((i.wrapping_mul(2_654_435_761).wrapping_add(k * 97)) >> 7) as u8;
        ((0..w * h).map(|i| f(i, 1)).collect(), (0..w / 2 * h).map(|i| f(i, 2)).collect(), (0..w / 2 * h).map(|i| f(i, 3)).collect())
    }

    fn hd_configs() -> [EncoderConfig; 4] {
        let hd = |system, hd| EncoderConfig { system, format: Format::DvcproHd, aspect: Aspect::Ratio16x9, hd };
        [
            hd(System::Lines525, HdLayout::Interlaced1080),
            hd(System::Lines625, HdLayout::Interlaced1080),
            hd(System::Lines525, HdLayout::Progressive720),
            hd(System::Lines625, HdLayout::Progressive720),
        ]
    }

    /// `fetch_hd` is the inverse of the decoder's `place`: the pixels of every macroblock, frame or
    /// field coded, cut into blocks and put back, are the picture.
    #[test]
    fn hd_blocks_are_the_decoders_inverse() {
        for cfg in hd_configs() {
            let (y, cb, cr) = hash_planes(&cfg);
            let (w, h) = cfg.size();
            let hd = Hd { kind: hd_kind(&cfg), is720: cfg.hd == HdLayout::Progressive720 };
            let planes = Planes { y: &y, cb: &cb, cr: &cr, w: w as usize, cw: w as usize / 2, chroma: ChromaFormat::Yuv422, hd: Some(hd) };
            for field in [false, true] {
                let mut pic = crate::Picture {
                    profile: crate::probe(&crate::dif::tests_support::head(u8::from(cfg.system == System::Lines625), 1, cfg.stype(), 0)).unwrap(),
                    width: w,
                    height: h,
                    y: vec![0; y.len()],
                    cb: vec![0; cb.len()],
                    cr: vec![0; cr.len()],
                    concealed: 0,
                    errors: 0,
                };
                let seqs = cfg.sequences();
                for c in 0..cfg.channels() {
                    for s in (0..seqs).filter(|&s| !pro::skipped_by(w, hd.is720, c, s)) {
                        for k in 0..27 {
                            for m in 0..5 {
                                let (mx, my) = pro::coords(hd.kind, seqs, c, s, k, m);
                                let f = field && !(hd.is720);
                                let blocks = fetch_hd(&planes, mx, my, f).to_vec();
                                pro::place(&mut pic, hd.kind, &pro::Mb { mb_x: mx, mb_y: my, field: f, blocks });
                            }
                        }
                    }
                }
                assert!(pic.y == y && pic.cb == cb && pic.cr == cr, "{cfg:?} field {field}");
            }
        }
    }

    #[test]
    fn dvcpro_hd_round_trip_through_the_decoder() {
        for cfg in hd_configs() {
            let (y, cb, cr) = picture(&cfg, 21);
            let tc = Timecode { hours: 1, minutes: 2, seconds: 3, frames: 4, drop_frame: cfg.system == System::Lines525 };
            let mut enc = Encoder::new(cfg).unwrap();
            let frame = enc.encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: None, more_audio: &[], timecode: Some(tc) }).unwrap();
            let want = match (cfg.hd, cfg.system) {
                (HdLayout::Interlaced1080, System::Lines525) => 480_000,
                (HdLayout::Interlaced1080, System::Lines625) => 576_000,
                (HdLayout::Progressive720, System::Lines525) => 240_000,
                (HdLayout::Progressive720, System::Lines625) => 288_000,
            };
            assert_eq!((frame.len(), cfg.frame_size()), (want, want), "{cfg:?}");
            let pic = Decoder::new().decode(&frame).unwrap();
            let (w, h) = cfg.size();
            assert_eq!(
                (pic.profile.format, pic.profile.chroma, pic.profile.aspect, pic.width, pic.height),
                (Format::DvcproHd, ChromaFormat::Yuv422, Aspect::Ratio16x9, w, h)
            );
            assert_eq!(pic.profile.is_720p(), cfg.hd == HdLayout::Progressive720);
            assert_eq!((pic.errors, pic.concealed), (0, 0), "{cfg:?}");
            let (py, pcb, pcr) = (psnr(&y, &pic.y), psnr(&cb, &pic.cb), psnr(&cr, &pic.cr));
            assert!(py > 38.0 && pcb > 40.0 && pcr > 40.0, "{cfg:?}: PSNR {py:.1} / {pcb:.1} / {pcr:.1}");
            assert_eq!(timecode(&frame), Some(tc));
        }
    }

    /// Two fields that differ (motion between them) make field-coded macroblocks, which the
    /// decoder puts back line for line; the frame mode would smear the fields.
    #[test]
    fn dvcpro_hd_codes_moving_fields_as_fields() {
        let cfg = hd_configs()[1];
        let (w, h) = cfg.size();
        let (w, h) = (w as usize, h as usize);
        let y: Vec<u8> = (0..w * h).map(|i| if (i / w) % 2 == 0 { 60 + ((i % w) / 4 % 64) as u8 } else { 190 - ((i % w) / 6 % 64) as u8 }).collect();
        let c: Vec<u8> = (0..w / 2 * h).map(|i| 100 + ((i / (w / 2)) % 2) as u8 * 40).collect();
        let planes = Planes { y: &y, cb: &c, cr: &c, w, cw: w / 2, chroma: ChromaFormat::Yuv422, hd: Some(Hd { kind: hd_kind(&cfg), is720: false }) };
        assert!(hd_field(&planes, 10, 10));
        assert!(hd_field(&planes, 0, pro::LAST_ROW_1080));
        let flat = vec![128u8; w * h];
        let planes = Planes { y: &flat, ..planes };
        assert!(!hd_field(&planes, 10, 10));
        let f = Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &c, cr: &c, audio: None, more_audio: &[], timecode: None }).unwrap();
        let pic = Decoder::new().decode(&f).unwrap();
        assert_eq!((pic.errors, pic.concealed), (0, 0));
        assert!(psnr(&y, &pic.y) > 40.0, "PSNR {:.1}", psnr(&y, &pic.y));
    }

    /// Frame size and signal type, the unused segments (zeros) and the 720p layout the decoder
    /// does not shift (first DIF block ID with the channel bits of channel 0).
    #[test]
    fn dvcpro_hd_frame_structure() {
        for cfg in hd_configs() {
            let (y, cb, cr) = picture(&cfg, 5);
            let f = Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &cb, cr: &cr, audio: None, more_audio: &[], timecode: None }).unwrap();
            let p = crate::probe(&f).unwrap();
            assert_eq!((p.format, p.stype, p.channels, p.sequences), (Format::DvcproHd, cfg.stype(), cfg.channels(), cfg.sequences()));
            assert_eq!(f[1] & 0x0c, 0x04, "first block ID of channel 0");
            // every DIF block of every channel carries its own sequence number and channel bits
            for c in 0..cfg.channels() {
                for s in 0..cfg.sequences() {
                    for b in 0..150 {
                        let at = (c * cfg.sequences() + s) * SEQUENCE_SIZE + b * BLOCK_SIZE;
                        assert_eq!(f[at + 1], dif_id1(s, c), "channel {c} sequence {s} block {b}");
                    }
                }
            }
            let skipped: Vec<(usize, usize)> = (0..cfg.channels())
                .flat_map(|c| (0..cfg.sequences()).map(move |s| (c, s)))
                .filter(|&(c, s)| pro::skipped_by(cfg.size().0, cfg.hd == HdLayout::Progressive720, c, s))
                .collect();
            assert_eq!(
                skipped.len(),
                match (cfg.hd, cfg.system) {
                    (HdLayout::Interlaced1080, System::Lines625) => 3,
                    (HdLayout::Progressive720, System::Lines625) => 4,
                    _ => 0,
                }
            );
            for (c, s) in skipped {
                let seq = &f[(c * cfg.sequences() + s) * SEQUENCE_SIZE..][..SEQUENCE_SIZE];
                for g in 0..9 {
                    for v in 1..16 {
                        let blk = &seq[(6 + g * 16 + v) * BLOCK_SIZE..][..BLOCK_SIZE];
                        assert!(blk[3..].iter().all(|&x| x == 0));
                    }
                }
            }
        }
    }

    #[test]
    fn dvcpro_hd_noise_still_fits_and_decodes_cleanly() {
        for cfg in hd_configs() {
            let mut r = 99u32;
            let mut next = move || {
                r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (r >> 24) as u8
            };
            let (w, h) = cfg.size();
            let y: Vec<u8> = (0..w * h).map(|_| next()).collect();
            let c: Vec<u8> = (0..w / 2 * h).map(|_| next()).collect();
            let f = Encoder::new(cfg).unwrap().encode(&EncoderInput { y: &y, cb: &c, cr: &c, audio: None, more_audio: &[], timecode: None }).unwrap();
            let pic = Decoder::new().decode(&f).unwrap();
            assert_eq!((pic.errors, pic.concealed), (0, 0), "{cfg:?}");
        }
    }

    #[test]
    fn dv100_quantiser_is_the_decoders_inverse() {
        // an amplitude quantised back by the decoder's dequantiser lands within half a step
        let mut zz = [0f32; 64];
        for (i, z) in zz.iter_mut().enumerate().skip(1) {
            *z = ((i * 37) % 200) as f32 - 100.0;
        }
        for (is720, chroma) in [(false, false), (false, true), (true, false), (true, true)] {
            for class in 0..4u8 {
                for qno in 1..16u8 {
                    let b = Coded { dc: 0, mode248: false, class, quant: Quant::Hd { is720, chroma }, zz };
                    let a = quantise(&b, qno);
                    let w = pro::hd_weights(is720, chroma);
                    let step = (pro::DV100_QSTEP[usize::from(qno)] << (u32::from(class) + 9)) as f32;
                    for i in 1..64 {
                        let back = f32::from(a[i]) * step * w[i] as f32 / 16384.0;
                        let tol = step * w[i] as f32 / 16384.0;
                        assert!(a[i].abs() == 255 || (back - zz[i]).abs() <= tol * 0.55 + 0.01, "class {class} qno {qno} zz {i}: {back} vs {}", zz[i]);
                    }
                }
            }
        }
    }

    #[test]
    fn short_planes_are_refused() {
        let cfg = EncoderConfig { system: System::Lines525, format: Format::Dvcpro25, aspect: Aspect::Ratio4x3, hd: HdLayout::default() };
        let mut enc = Encoder::new(cfg).unwrap();
        assert!(enc.encode(&EncoderInput { y: &[], cb: &[], cr: &[], audio: None, more_audio: &[], timecode: None }).is_err());
    }
}
