// Re-expressed in Rust from FFmpeg n7.1.1 libavcodec/wavpack.c, wavpack.h and wavpackdata.c
// (LGPL-2.1-or-later, Copyright (c) 2006 Konstantin Shishkov) and libavformat/matroskadec.c
// (matroska_parse_wavpack); see docs/licensing.md §5. CFA4 changes GPL-3.0-or-later.

//! Pure-Rust WavPack decoder (codec backlog CB-5.1).
//!
//! A WavPack stream is a sequence of blocks (`wvpk`, a 32-byte header and metadata sub-blocks);
//! one or two channels per block, and a frame is every block up to the one flagged "final".
//! Each block codes its samples with an adaptive Golomb-like entropy coder and a cascade of
//! decorrelation filters; the hybrid mode adds a lossy layer (and optional correction bits), and
//! floating-point and 32-bit integer data carry extra-bit streams.
//!
//! - [`decode_frame`] decodes one frame (the blocks of every channel of one packet).
//! - [`matroska_to_blocks`] rebuilds the blocks from a Matroska `A_WAVPACK4` packet.
//! - [`decode_file`] decodes a whole `.wv` file.
//!
//! Supported: 8 to 32-bit integer and 32-bit float audio, mono to 256 channels, lossless and
//! hybrid (lossy part) streams. **Not** decoded: DSD streams (refused with
//! [`Error::Unsupported`]) and the separate `.wvc` correction file.

mod tables;

use tables::{EXP2, LOG2};

/// Errors from parsing and decoding.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("WavPack data is truncated")]
    Truncated,
    #[error("invalid WavPack data: {0}")]
    Invalid(&'static str),
    #[error("unsupported WavPack stream: {0}")]
    Unsupported(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Length of a block header.
pub const HEADER_LEN: usize = 32;
/// The most samples per channel in one block (ffmpeg's limit).
pub const MAX_SAMPLES: u32 = 150_000;
/// The most channels accepted.
pub const MAX_CHANNELS: usize = 256;
/// Cap on decoded values (samples × channels) of one frame and of [`decode_file`] (2³⁰).
pub const MAX_FRAME_VALUES: u64 = 1 << 24;
pub const MAX_FILE_VALUES: u64 = 1 << 30;

const MAX_TERMS: usize = 16;

const WV_MONO: u32 = 0x0000_0004;
const WV_JOINT_STEREO: u32 = 0x0000_0010;
const WV_FLOAT_DATA: u32 = 0x0000_0080;
const WV_FALSE_STEREO: u32 = 0x4000_0000;
const WV_DSD_DATA: u32 = 0x8000_0000;
const WV_HYBRID_MODE: u32 = 0x0000_0008;
const WV_HYBRID_BITRATE: u32 = 0x0000_0200;
const WV_INITIAL_BLOCK: u32 = 0x0000_0800;
const WV_FINAL_BLOCK: u32 = 0x0000_1000;
const WV_SINGLE_BLOCK: u32 = WV_INITIAL_BLOCK | WV_FINAL_BLOCK;

const FLT_SHIFT_ONES: u8 = 0x01;
const FLT_SHIFT_SAME: u8 = 0x02;
const FLT_SHIFT_SENT: u8 = 0x04;
const FLT_ZERO_SENT: u8 = 0x08;
const FLT_ZERO_SIGN: u8 = 0x10;

const ID_DECTERMS: u8 = 2;
const ID_DECWEIGHTS: u8 = 3;
const ID_DECSAMPLES: u8 = 4;
const ID_ENTROPY: u8 = 5;
const ID_HYBRID: u8 = 6;
const ID_FLOATINFO: u8 = 8;
const ID_INT32INFO: u8 = 9;
const ID_DATA: u8 = 10;
const ID_EXTRABITS: u8 = 12;
const ID_CHANINFO: u8 = 13;
const ID_DSD_DATA: u8 = 14;
const ID_SAMPLE_RATE: u8 = 0x27;
const IDF_MASK: u8 = 0x3F;
const IDF_ODD: u8 = 0x40;
const IDF_LONG: u8 = 0x80;

const RATES: [u32; 16] = [6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000, 192000, 0];

/// Decoded samples, planar (one `Vec` per channel). Integer samples up to 16 bits are `I16`
/// (an 8-bit stream is scaled to 16 bits), wider ones `I32` left-justified to 32 bits.
#[derive(Debug, Clone, PartialEq)]
pub enum Samples {
    I16(Vec<Vec<i16>>),
    I32(Vec<Vec<i32>>),
    F32(Vec<Vec<f32>>),
}

impl Samples {
    pub fn channels(&self) -> usize {
        match self {
            Samples::I16(p) => p.len(),
            Samples::I32(p) => p.len(),
            Samples::F32(p) => p.len(),
        }
    }
    /// Samples per channel.
    pub fn len(&self) -> usize {
        match self {
            Samples::I16(p) => p.first().map_or(0, Vec::len),
            Samples::I32(p) => p.first().map_or(0, Vec::len),
            Samples::F32(p) => p.first().map_or(0, Vec::len),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The samples as `f32` in −1…1 (integers divided by their full scale).
    pub fn to_f32(&self) -> Vec<Vec<f32>> {
        match self {
            Samples::I16(p) => p.iter().map(|c| c.iter().map(|&v| f32::from(v) / 32768.0).collect()).collect(),
            Samples::I32(p) => p.iter().map(|c| c.iter().map(|&v| v as f32 / 2_147_483_648.0).collect()).collect(),
            Samples::F32(p) => p.clone(),
        }
    }
    fn append(&mut self, other: Samples) {
        match (self, other) {
            (Samples::I16(a), Samples::I16(b)) => a.iter_mut().zip(b).for_each(|(x, y)| x.extend(y)),
            (Samples::I32(a), Samples::I32(b)) => a.iter_mut().zip(b).for_each(|(x, y)| x.extend(y)),
            (Samples::F32(a), Samples::F32(b)) => a.iter_mut().zip(b).for_each(|(x, y)| x.extend(y)),
            _ => {}
        }
    }
}

/// The stream parameters of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub channels: usize,
    pub sample_rate: u32,
    /// Bits per sample of the original audio (8, 16, 24 or 32).
    pub bits: u8,
    pub float: bool,
    /// The WAVE channel mask (0 when the stream has none).
    pub channel_mask: u64,
}

/// One decoded frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub info: Info,
    pub samples: Samples,
    /// `false` when a block's CRC did not match (the samples are still returned, as ffmpeg).
    pub crc_ok: bool,
}

// ---- helpers -------------------------------------------------------------------------------

fn log2_floor(v: u32) -> i32 {
    31 - v.leading_zeros() as i32
}

fn wp_exp2(val: i16) -> i32 {
    let neg = val < 0;
    let mut v = i32::from(val).unsigned_abs();
    let res = i32::from(EXP2[(v & 0xFF) as usize]) | 0x100;
    v >>= 8;
    if v > 31 {
        return i32::MIN;
    }
    let res = if v > 9 { res << (v - 9) } else { res >> (9 - v) };
    if neg { res.wrapping_neg() } else { res }
}

fn wp_log2(val: u32) -> i32 {
    if val == 0 {
        return 0;
    }
    if val == 1 {
        return 256;
    }
    let val = val.wrapping_add(val >> 9);
    let bits = log2_floor(val) + 1;
    if bits < 9 {
        (bits << 8) + i32::from(LOG2[((val << (9 - bits)) & 0xFF) as usize])
    } else {
        (bits << 8) + i32::from(LOG2[((val >> (bits - 9)) & 0xFF) as usize])
    }
}

fn level_decay(a: i32) -> i32 {
    a.wrapping_add(0x80) >> 8
}

/// Little-endian bit reader (first bit is the lowest bit of the first byte). Reading past the
/// end returns zeros and keeps counting, so [`Bits::left`] goes negative as in ffmpeg.
struct Bits<'a> {
    data: &'a [u8],
    pos: u64,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn left(&self) -> i64 {
        (self.data.len() as i64) * 8 - self.pos as i64
    }
    fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let byte = usize::try_from(self.pos >> 3).unwrap_or(usize::MAX);
        let mut w = 0u64;
        for i in 0..8 {
            let b = byte.checked_add(i).and_then(|k| self.data.get(k)).copied().unwrap_or(0);
            w |= u64::from(b) << (8 * i);
        }
        let v = (w >> (self.pos & 7)) & ((1u64 << n) - 1);
        self.pos += u64::from(n);
        v as u32
    }
    fn bit(&mut self) -> u32 {
        self.read(1)
    }
    /// `get_unary_0_33`: ones up to the first zero, at most 33.
    fn unary(&mut self) -> i32 {
        let mut i = 0;
        while i < 33 && self.bit() != 0 {
            i += 1;
        }
        i
    }
    fn tail(&mut self, k: u32) -> u32 {
        if k < 1 {
            return 0;
        }
        let p = log2_floor(k) as u32;
        let e = (1i64 << (p + 1)) - i64::from(k) - 1;
        let mut res = self.read(p);
        if i64::from(res) >= e {
            res = res.wrapping_mul(2).wrapping_sub(e as u32).wrapping_add(self.bit());
        }
        res
    }
}

/// Byte reader that returns 0 past the end.
struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bytes<'_> {
    fn left(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    fn u8(&mut self) -> u8 {
        let v = self.data.get(self.pos).copied().unwrap_or(0);
        self.pos = self.pos.saturating_add(1);
        v
    }
    fn le16(&mut self) -> u16 {
        let a = self.u8();
        let b = self.u8();
        u16::from_le_bytes([a, b])
    }
    fn le24(&mut self) -> u32 {
        u32::from(self.le16()) | u32::from(self.u8()) << 16
    }
    fn le32(&mut self) -> u32 {
        u32::from(self.le16()) | u32::from(self.le16()) << 16
    }
}

#[derive(Clone, Copy, Default)]
struct Decorr {
    delta: i32,
    value: i32,
    weight_a: i32,
    weight_b: i32,
    samples_a: [i32; 8],
    samples_b: [i32; 8],
}

#[derive(Clone, Copy, Default)]
struct Chan {
    median: [i32; 3],
    slow_level: i32,
    error_limit: i32,
    bitrate_acc: u32,
    bitrate_delta: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fmt {
    S16,
    S32,
    Flt,
}

enum Out {
    I16(Vec<i16>),
    I32(Vec<i32>),
    F32(Vec<f32>),
}

struct Block<'a> {
    flags: u32,
    stereo: bool,
    stereo_in: bool,
    joint: bool,
    hybrid: bool,
    hybrid_bitrate: bool,
    crc: u32,
    samples: usize,
    terms: usize,
    decorr: [Decorr; MAX_TERMS],
    ch: [Chan; 2],
    zero: bool,
    one: bool,
    zeroes: u32,
    extra_bits: u32,
    and: i32,
    or: i32,
    shift: u32,
    post_shift: u32,
    hybrid_maxclip: i32,
    hybrid_minclip: i32,
    float_flag: u8,
    float_shift: u32,
    float_max_exp: i32,
    got_extra_bits: bool,
    crc_extra_bits: u32,
    gb_extra: Bits<'a>,
}

impl Block<'_> {
    fn update_error_limit(&mut self) -> bool {
        let mut br = [0i32; 2];
        let mut sl = [0i32; 2];
        let n = usize::from(self.stereo_in) + 1;
        for i in 0..n {
            let c = &mut self.ch[i];
            if c.bitrate_acc > u32::MAX - c.bitrate_delta {
                return false;
            }
            c.bitrate_acc += c.bitrate_delta;
            br[i] = (c.bitrate_acc >> 16) as i32;
            sl[i] = level_decay(c.slow_level);
        }
        if self.stereo_in && self.hybrid_bitrate {
            let balance = (sl[1].wrapping_sub(sl[0]).wrapping_add(br[1]).wrapping_add(1)) >> 1;
            if balance > br[0] {
                br[1] = br[0].wrapping_mul(2);
                br[0] = 0;
            } else if balance.wrapping_neg() > br[0] {
                br[0] = br[0].wrapping_mul(2);
                br[1] = 0;
            } else {
                br[1] = br[0].wrapping_add(balance);
                br[0] = br[0].wrapping_sub(balance);
            }
        }
        for i in 0..n {
            self.ch[i].error_limit = if self.hybrid_bitrate {
                let d = sl[i].wrapping_sub(br[i]);
                if d > -0x100 { wp_exp2(d.wrapping_add(0x100) as i16) } else { 0 }
            } else {
                wp_exp2(br[i] as i16)
            };
        }
        true
    }

    /// `wv_get_value`: one entropy-coded value of `channel`; `None` when the data ran out.
    fn get_value(&mut self, gb: &mut Bits<'_>, channel: usize) -> Option<i32> {
        if (self.ch[0].median[0] as u32) < 2 && (self.ch[1].median[0] as u32) < 2 && !self.zero && !self.one {
            if self.zeroes != 0 {
                self.zeroes -= 1;
                if self.zeroes != 0 {
                    let c = &mut self.ch[channel];
                    c.slow_level = c.slow_level.wrapping_sub(level_decay(c.slow_level));
                    return Some(0);
                }
            } else {
                let mut t = gb.unary();
                if t >= 2 {
                    if t >= 32 || gb.left() < i64::from(t) - 1 {
                        return None;
                    }
                    t = (gb.read((t - 1) as u32) | (1u32 << (t - 1))) as i32;
                } else if gb.left() < 0 {
                    return None;
                }
                self.zeroes = t as u32;
                if self.zeroes != 0 {
                    self.ch[0].median = [0; 3];
                    self.ch[1].median = [0; 3];
                    let c = &mut self.ch[channel];
                    c.slow_level = c.slow_level.wrapping_sub(level_decay(c.slow_level));
                    return Some(0);
                }
            }
        }

        let t: i32;
        if self.zero {
            t = 0;
            self.zero = false;
        } else {
            let mut tt = gb.unary();
            if gb.left() < 0 {
                return None;
            }
            if tt == 16 {
                let t2 = gb.unary();
                if t2 < 2 {
                    if gb.left() < 0 {
                        return None;
                    }
                    tt += t2;
                } else {
                    if t2 >= 32 || gb.left() < i64::from(t2) - 1 {
                        return None;
                    }
                    tt = tt.wrapping_add((gb.read((t2 - 1) as u32) | (1u32 << (t2 - 1))) as i32);
                }
            }
            if self.one {
                self.one = tt & 1 != 0;
                t = (tt >> 1) + 1;
            } else {
                self.one = tt & 1 != 0;
                t = tt >> 1;
            }
            self.zero = !self.one;
        }

        if self.hybrid && channel == 0 && !self.update_error_limit() {
            return None;
        }

        let c = &mut self.ch[channel];
        let get_med = |m: i32| (m >> 4).wrapping_add(1);
        let dec_med = |m: &mut i32, n: u32| {
            let d = 128i32 >> n;
            let v = (*m as u32).wrapping_add(128u32 >> n).wrapping_sub(2) as i32 / d;
            *m = m.wrapping_sub((v as u32).wrapping_mul(2) as i32);
        };
        let inc_med = |m: &mut i32, n: u32| {
            let d = 128i32 >> n;
            let v = (*m as u32).wrapping_add(128u32 >> n) as i32 / d;
            *m = m.wrapping_add((v as u32).wrapping_mul(5) as i32);
        };
        let (base, add): (i32, i32);
        if t == 0 {
            base = 0;
            add = get_med(c.median[0]).wrapping_sub(1);
            dec_med(&mut c.median[0], 0);
        } else if t == 1 {
            base = get_med(c.median[0]);
            add = get_med(c.median[1]).wrapping_sub(1);
            inc_med(&mut c.median[0], 0);
            dec_med(&mut c.median[1], 1);
        } else if t == 2 {
            base = get_med(c.median[0]).wrapping_add(get_med(c.median[1]));
            add = get_med(c.median[2]).wrapping_sub(1);
            inc_med(&mut c.median[0], 0);
            inc_med(&mut c.median[1], 1);
            dec_med(&mut c.median[2], 2);
        } else {
            base = get_med(c.median[0]).wrapping_add(get_med(c.median[1])).wrapping_add((get_med(c.median[2]) as u32).wrapping_mul((t - 2) as u32) as i32);
            add = get_med(c.median[2]).wrapping_sub(1);
            inc_med(&mut c.median[0], 0);
            inc_med(&mut c.median[1], 1);
            inc_med(&mut c.median[2], 2);
        }
        let ret: i32;
        if c.error_limit == 0 {
            ret = base.wrapping_add(gb.tail(add as u32) as i32);
            if gb.left() <= 0 {
                return None;
            }
        } else {
            let (mut base, mut add) = (base, add);
            let mut mid = ((base as u32).wrapping_mul(2).wrapping_add(add as u32).wrapping_add(1) >> 1) as i32;
            while add > c.error_limit {
                if gb.left() <= 0 {
                    return None;
                }
                if gb.bit() != 0 {
                    add = add.wrapping_sub(mid.wrapping_sub(base));
                    base = mid;
                } else {
                    add = mid.wrapping_sub(base).wrapping_sub(1);
                }
                mid = ((base as u32).wrapping_mul(2).wrapping_add(add as u32).wrapping_add(1) >> 1) as i32;
            }
            ret = mid;
        }
        let sign = gb.bit() != 0;
        if self.hybrid_bitrate {
            let c = &mut self.ch[channel];
            c.slow_level = c.slow_level.wrapping_add(wp_log2(ret as u32).wrapping_sub(level_decay(c.slow_level)));
        }
        Some(if sign { !ret } else { ret })
    }

    fn value_integer(&mut self, crc: &mut u32, s: i32) -> i32 {
        let mut s = s as u32;
        if self.extra_bits != 0 {
            s = s.wrapping_shl(self.extra_bits);
            if self.got_extra_bits && self.gb_extra.left() >= i64::from(self.extra_bits) {
                s |= self.gb_extra.read(self.extra_bits);
                *crc = crc.wrapping_mul(9).wrapping_add((s & 0xffff).wrapping_mul(3)).wrapping_add(s >> 16);
            }
        }
        let bit = (s & self.and as u32) | self.or as u32;
        let mut bit = (s.wrapping_add(bit).wrapping_shl(self.shift)).wrapping_sub(bit) as i32;
        if self.hybrid {
            bit = bit.clamp(self.hybrid_minclip, self.hybrid_maxclip);
        }
        ((bit as u32).wrapping_shl(self.post_shift)) as i32
    }

    fn value_float(&mut self, crc: &mut u32, s: i32) -> f32 {
        let mut exp = self.float_max_exp;
        if self.got_extra_bits {
            let max_bits = 1 + 23 + 8 + 1;
            if self.gb_extra.left() + 8 * 64 < max_bits {
                return 0.0;
            }
        }
        let mut s = s;
        let sign: u32;
        if s != 0 {
            s = (s as u32).wrapping_shl(self.float_shift) as i32;
            sign = u32::from(s < 0);
            if sign != 0 {
                s = 0u32.wrapping_sub(s as u32) as i32;
            }
            if (s as u32) >= 0x100_0000 {
                s = if self.got_extra_bits && self.gb_extra.bit() != 0 { self.gb_extra.read(23) as i32 } else { 0 };
                exp = 255;
            } else if exp != 0 {
                let mut shift = 23 - log2_floor(s as u32);
                exp = self.float_max_exp;
                if exp <= shift {
                    exp -= 1;
                    shift = exp;
                }
                exp -= shift;
                if shift != 0 {
                    s <<= shift;
                    if self.float_flag & FLT_SHIFT_ONES != 0 || (self.got_extra_bits && self.float_flag & FLT_SHIFT_SAME != 0 && self.gb_extra.bit() != 0) {
                        s |= (1 << shift) - 1;
                    } else if self.got_extra_bits && self.float_flag & FLT_SHIFT_SENT != 0 {
                        s |= self.gb_extra.read(shift as u32) as i32;
                    }
                }
            } else {
                exp = self.float_max_exp;
            }
            s &= 0x7f_ffff;
        } else {
            let mut sg = 0;
            exp = 0;
            if self.got_extra_bits && self.float_flag & FLT_ZERO_SENT != 0 {
                if self.gb_extra.bit() != 0 {
                    s = self.gb_extra.read(23) as i32;
                    if self.float_max_exp >= 25 {
                        exp = self.gb_extra.read(8) as i32;
                    }
                    sg = self.gb_extra.bit();
                } else if self.float_flag & FLT_ZERO_SIGN != 0 {
                    sg = self.gb_extra.bit();
                }
            }
            sign = sg;
        }
        *crc = crc.wrapping_mul(27).wrapping_add((s as u32).wrapping_mul(9)).wrapping_add((exp as u32).wrapping_mul(3)).wrapping_add(sign);
        f32::from_bits(sign << 31 | (exp as u32) << 23 | s as u32)
    }

    fn emit(&mut self, fmt: Fmt, crc_extra: &mut u32, out: &mut Out, i: usize, v: i32) {
        match (fmt, out) {
            (Fmt::Flt, Out::F32(o)) => o[i] = self.value_float(crc_extra, v),
            (Fmt::S32, Out::I32(o)) => o[i] = self.value_integer(crc_extra, v),
            (_, Out::I16(o)) => o[i] = self.value_integer(crc_extra, v) as i16,
            _ => {}
        }
    }

    /// `wv_unpack_stereo` (for `right == None`: `wv_unpack_mono`). Returns whether the CRCs match.
    fn unpack(&mut self, gb: &mut Bits<'_>, fmt: Fmt, left: &mut Out, mut right: Option<&mut Out>) -> Result<bool> {
        let s16 = fmt == Fmt::S16;
        let mut crc = 0xFFFF_FFFFu32;
        let mut crc_extra = 0xFFFF_FFFFu32;
        let mut pos = 0usize;
        let mut count = 0usize;
        self.one = false;
        self.zero = false;
        self.zeroes = 0;
        let apply =
            |w: i32, a: i32| -> i32 { if s16 { (w.wrapping_mul(a).wrapping_add(512)) >> 10 } else { ((i64::from(w) * i64::from(a) + 512) >> 10) as i32 } };
        let clip_w = |weight: &mut i32, delta: i32, samples: i32, input: i32| {
            if samples != 0 && input != 0 {
                if (samples ^ input) < 0 {
                    *weight = weight.wrapping_sub(delta);
                    if *weight < -1024 {
                        *weight = -1024;
                    }
                } else {
                    *weight = weight.wrapping_add(delta);
                    if *weight > 1024 {
                        *weight = 1024;
                    }
                }
            }
        };
        let stereo = right.is_some();
        while count < self.samples {
            let Some(mut l) = self.get_value(gb, 0) else { break };
            let mut r = 0;
            if stereo {
                match self.get_value(gb, 1) {
                    Some(v) => r = v,
                    None => break,
                }
            }
            let mut s = 0i32;
            for i in 0..self.terms {
                let d = &mut self.decorr[i];
                let t = d.value;
                if stereo {
                    if t > 0 {
                        let (a, b, j);
                        if t > 8 {
                            if t & 1 != 0 {
                                a = (d.samples_a[0] as u32).wrapping_mul(2).wrapping_sub(d.samples_a[1] as u32) as i32;
                                b = (d.samples_b[0] as u32).wrapping_mul(2).wrapping_sub(d.samples_b[1] as u32) as i32;
                            } else {
                                a = ((d.samples_a[0] as u32).wrapping_mul(3).wrapping_sub(d.samples_a[1] as u32) as i32) >> 1;
                                b = ((d.samples_b[0] as u32).wrapping_mul(3).wrapping_sub(d.samples_b[1] as u32) as i32) >> 1;
                            }
                            d.samples_a[1] = d.samples_a[0];
                            d.samples_b[1] = d.samples_b[0];
                            j = 0;
                        } else {
                            a = d.samples_a[pos];
                            b = d.samples_b[pos];
                            j = (pos + t as usize) & 7;
                        }
                        let l2 = l.wrapping_add(apply(d.weight_a, a));
                        let r2 = r.wrapping_add(apply(d.weight_b, b));
                        if a != 0 && l != 0 {
                            d.weight_a = d.weight_a.wrapping_sub(((((l ^ a) >> 30) & 2) - 1).wrapping_mul(d.delta));
                        }
                        if b != 0 && r != 0 {
                            d.weight_b = d.weight_b.wrapping_sub(((((r ^ b) >> 30) & 2) - 1).wrapping_mul(d.delta));
                        }
                        l = l2;
                        r = r2;
                        d.samples_a[j] = l;
                        d.samples_b[j] = r;
                    } else if t == -1 {
                        let l2 = l.wrapping_add(apply(d.weight_a, d.samples_a[0]));
                        clip_w(&mut d.weight_a, d.delta, d.samples_a[0], l);
                        l = l2;
                        let r2 = r.wrapping_add(apply(d.weight_b, l2));
                        clip_w(&mut d.weight_b, d.delta, l2, r);
                        r = r2;
                        d.samples_a[0] = r;
                    } else {
                        let mut r2 = r.wrapping_add(apply(d.weight_b, d.samples_b[0]));
                        clip_w(&mut d.weight_b, d.delta, d.samples_b[0], r);
                        r = r2;
                        if t == -3 {
                            r2 = d.samples_a[0];
                            d.samples_a[0] = r;
                        }
                        let l2 = l.wrapping_add(apply(d.weight_a, r2));
                        clip_w(&mut d.weight_a, d.delta, r2, l);
                        l = l2;
                        d.samples_b[0] = l;
                    }
                } else {
                    let (a, j);
                    if t > 8 {
                        a = if t & 1 != 0 {
                            (d.samples_a[0] as u32).wrapping_mul(2).wrapping_sub(d.samples_a[1] as u32) as i32
                        } else {
                            ((d.samples_a[0] as u32).wrapping_mul(3).wrapping_sub(d.samples_a[1] as u32) as i32) >> 1
                        };
                        d.samples_a[1] = d.samples_a[0];
                        j = 0;
                    } else {
                        a = d.samples_a[pos];
                        j = (pos as i32).wrapping_add(t) as usize & 7;
                    }
                    s = l.wrapping_add(apply(d.weight_a, a));
                    if a != 0 && l != 0 {
                        d.weight_a = d.weight_a.wrapping_sub(((((l ^ a) >> 30) & 2) - 1).wrapping_mul(d.delta));
                    }
                    l = s;
                    d.samples_a[j] = l;
                }
            }
            if stereo {
                if s16 && i64::from(l).abs() + i64::from(r).abs() > (1 << 19) {
                    return Err(Error::Invalid("sample too large"));
                }
                pos = (pos + 1) & 7;
                if self.joint {
                    r = (r as u32).wrapping_sub((l >> 1) as u32) as i32;
                    l = (l as u32).wrapping_add(r as u32) as i32;
                }
                crc = (crc.wrapping_mul(3).wrapping_add(l as u32)).wrapping_mul(3).wrapping_add(r as u32);
                self.emit(fmt, &mut crc_extra, left, count, l);
                if let Some(rt) = right.as_deref_mut() {
                    self.emit(fmt, &mut crc_extra, rt, count, r);
                }
            } else {
                pos = (pos + 1) & 7;
                crc = crc.wrapping_mul(3).wrapping_add(s as u32);
                self.emit(fmt, &mut crc_extra, left, count, s);
            }
            count += 1;
        }
        // (samples after an early end stay zero)
        let mut ok = crc == self.crc;
        if self.got_extra_bits && crc_extra != self.crc_extra_bits {
            ok = false;
        }
        Ok(ok)
    }
}

/// Planar output of a frame while its blocks are decoded.
struct FrameOut {
    info: Info,
    fmt: Fmt,
    planes: Samples,
    ch_offset: usize,
    crc_ok: bool,
}

fn make_out(fmt: Fmt, n: usize) -> Out {
    match fmt {
        Fmt::S16 => Out::I16(vec![0; n]),
        Fmt::S32 => Out::I32(vec![0; n]),
        Fmt::Flt => Out::F32(vec![0.0; n]),
    }
}

fn clone_out(o: &Out) -> Out {
    match o {
        Out::I16(v) => Out::I16(v.clone()),
        Out::I32(v) => Out::I32(v.clone()),
        Out::F32(v) => Out::F32(v.clone()),
    }
}

fn store(planes: &mut Samples, ch: usize, o: Out) {
    match (planes, o) {
        (Samples::I16(p), Out::I16(v)) => p[ch] = v,
        (Samples::I32(p), Out::I32(v)) => p[ch] = v,
        (Samples::F32(p), Out::F32(v)) => p[ch] = v,
        _ => {}
    }
}

/// `wavpack_decode_block`: one block (`buf` starts after the first 20 header bytes: the block's
/// sample count, flags, CRC and the sub-blocks).
fn decode_block(buf: &[u8], frame_samples: usize, fo: &mut Option<FrameOut>) -> Result<()> {
    let mut gb = Bytes { data: buf, pos: 0 };
    let samples = gb.le32() as usize;
    if samples != frame_samples {
        return Err(Error::Invalid("mismatching number of samples in a sequence"));
    }
    let flags = gb.le32();
    if flags & WV_DSD_DATA != 0 {
        return Err(Error::Unsupported("DSD audio"));
    }
    let fmt = if flags & WV_FLOAT_DATA != 0 {
        Fmt::Flt
    } else if flags & 3 <= 1 {
        Fmt::S16
    } else {
        Fmt::S32
    };
    if fo.as_ref().is_some_and(|f| f.ch_offset != 0 && f.fmt != fmt) {
        return Err(Error::Invalid("sample format changes inside a frame"));
    }
    let bpp: i32 = if fmt == Fmt::S16 { 2 } else { 4 };
    let orig_bpp = ((flags & 3) as i32 + 1) << 3;
    let multiblock = flags & WV_SINGLE_BLOCK != WV_SINGLE_BLOCK;

    let mut b = Block {
        flags,
        stereo: flags & WV_MONO == 0,
        stereo_in: if flags & WV_FALSE_STEREO != 0 { false } else { flags & WV_MONO == 0 },
        joint: flags & WV_JOINT_STEREO != 0,
        hybrid: flags & WV_HYBRID_MODE != 0,
        hybrid_bitrate: flags & WV_HYBRID_BITRATE != 0,
        crc: 0,
        samples,
        terms: 0,
        decorr: [Decorr::default(); MAX_TERMS],
        ch: [Chan::default(); 2],
        zero: false,
        one: false,
        zeroes: 0,
        extra_bits: 0,
        and: 0,
        or: 0,
        shift: 0,
        post_shift: 0,
        hybrid_maxclip: 0,
        hybrid_minclip: 0,
        float_flag: 0,
        float_shift: 0,
        float_max_exp: 0,
        got_extra_bits: false,
        crc_extra_bits: 0,
        gb_extra: Bits::new(&[]),
    };
    let post_shift = bpp * 8 - orig_bpp + ((flags >> 13) & 0x1f) as i32;
    if !(0..=31).contains(&post_shift) {
        return Err(Error::Invalid("post shift"));
    }
    b.post_shift = post_shift as u32;
    b.hybrid_maxclip = ((1i64 << (orig_bpp - 1)) - 1) as i32;
    b.hybrid_minclip = (-(1i64 << (orig_bpp - 1))) as i32;
    b.crc = gb.le32();

    let (mut got_terms, mut got_weights, mut got_samples, mut got_entropy) = (false, false, false, false);
    let (mut got_pcm, mut got_float, mut got_hybrid) = (false, false, false);
    let mut chan = 0usize;
    let mut chmask = 0u64;
    let mut sample_rate = 0u32;
    let mut data_range = (0usize, 0usize);
    let mut extra_range = (0usize, 0usize);

    while gb.left() > 0 {
        let id = gb.u8();
        let mut size = i64::from(gb.u8());
        if id & IDF_LONG != 0 {
            size |= i64::from(gb.le16()) << 8;
        }
        size <<= 1;
        let ssize = size;
        if id & IDF_ODD != 0 {
            size -= 1;
        }
        if size < 0 || (gb.left() as i64) < ssize {
            break;
        }
        let start = gb.pos;
        let size = size as usize;
        let ssize = ssize as usize;
        match id & IDF_MASK {
            ID_DECTERMS => {
                if size > MAX_TERMS {
                    b.terms = 0;
                } else {
                    b.terms = size;
                    for i in 0..size {
                        let val = gb.u8();
                        b.decorr[size - i - 1].value = i32::from(val & 0x1F) - 5;
                        b.decorr[size - i - 1].delta = i32::from(val >> 5);
                    }
                    got_terms = true;
                }
            }
            ID_DECWEIGHTS if got_terms => {
                let weights = size >> u32::from(b.stereo_in);
                if weights <= MAX_TERMS && weights <= b.terms {
                    let conv = |t: i8| {
                        let mut w = i32::from(t) * 8;
                        if w > 0 {
                            w += (w + 64) >> 7;
                        }
                        w
                    };
                    for i in 0..weights {
                        let k = b.terms - i - 1;
                        b.decorr[k].weight_a = conv(gb.u8() as i8);
                        if b.stereo_in {
                            b.decorr[k].weight_b = conv(gb.u8() as i8);
                        }
                    }
                    got_weights = true;
                }
            }
            ID_DECSAMPLES if got_terms => {
                let mut t = 0usize;
                let mut i = b.terms as i64 - 1;
                while i >= 0 && t < size {
                    let mut d = b.decorr[i as usize];
                    if d.value > 8 {
                        d.samples_a[0] = wp_exp2(gb.le16() as i16);
                        d.samples_a[1] = wp_exp2(gb.le16() as i16);
                        if b.stereo_in {
                            d.samples_b[0] = wp_exp2(gb.le16() as i16);
                            d.samples_b[1] = wp_exp2(gb.le16() as i16);
                            t += 4;
                        }
                        t += 4;
                    } else if d.value < 0 {
                        d.samples_a[0] = wp_exp2(gb.le16() as i16);
                        d.samples_b[0] = wp_exp2(gb.le16() as i16);
                        t += 4;
                    } else {
                        for j in 0..d.value as usize {
                            d.samples_a[j] = wp_exp2(gb.le16() as i16);
                            if b.stereo_in {
                                d.samples_b[j] = wp_exp2(gb.le16() as i16);
                            }
                        }
                        t += d.value as usize * 2 * (usize::from(b.stereo_in) + 1);
                    }
                    b.decorr[i as usize] = d;
                    i -= 1;
                }
                got_samples = true;
            }
            ID_ENTROPY => {
                if size == 6 * (usize::from(b.stereo_in) + 1) {
                    for j in 0..=usize::from(b.stereo_in) {
                        for i in 0..3 {
                            b.ch[j].median[i] = wp_exp2(gb.le16() as i16);
                        }
                    }
                    got_entropy = true;
                }
            }
            ID_HYBRID => {
                let mut size = size as i64;
                if b.hybrid_bitrate {
                    for i in 0..=usize::from(b.stereo_in) {
                        b.ch[i].slow_level = wp_exp2(gb.le16() as i16);
                        size -= 2;
                    }
                }
                for i in 0..=usize::from(b.stereo_in) {
                    b.ch[i].bitrate_acc = u32::from(gb.le16()) << 16;
                    size -= 2;
                }
                for i in 0..=usize::from(b.stereo_in) {
                    b.ch[i].bitrate_delta = if size > 0 { wp_exp2(gb.le16() as i16) as u32 } else { 0 };
                }
                got_hybrid = true;
            }
            ID_INT32INFO => {
                if size == 4 {
                    let val = [gb.u8(), gb.u8(), gb.u8(), gb.u8()];
                    if val[0] <= 30 {
                        b.extra_bits = u32::from(val[0]);
                        if val[1] != 0 {
                            b.shift = u32::from(val[1]);
                        }
                        if val[2] != 0 {
                            b.and = 1;
                            b.or = 1;
                            b.shift = u32::from(val[2]);
                        }
                        if val[3] != 0 {
                            b.and = 1;
                            b.shift = u32::from(val[3]);
                        }
                        if b.shift > 31 {
                            b.and = 0;
                            b.or = 0;
                            b.shift = 0;
                        } else if b.hybrid && bpp == 4 && b.post_shift < 8 && b.shift > 8 {
                            // the original decoder treats lossy 32-bit sound as 24-bit for clipping
                            b.post_shift += 8;
                            b.shift -= 8;
                            b.hybrid_maxclip >>= 8;
                            b.hybrid_minclip >>= 8;
                        }
                    }
                }
            }
            ID_FLOATINFO => {
                if size == 4 {
                    b.float_flag = gb.u8();
                    let sh = u32::from(gb.u8());
                    b.float_max_exp = i32::from(gb.u8());
                    if sh <= 31 {
                        b.float_shift = sh;
                        got_float = true;
                    }
                }
            }
            ID_DATA => {
                data_range = (start, size);
                got_pcm = true;
            }
            ID_DSD_DATA => return Err(Error::Unsupported("DSD audio")),
            ID_EXTRABITS => {
                if size > 4 {
                    let end = start.saturating_add(size).min(buf.len());
                    let mut e = Bits::new(buf.get(start..end).unwrap_or(&[]));
                    b.crc_extra_bits = e.read(32);
                    extra_range = (start, size);
                    b.got_extra_bits = true;
                }
            }
            ID_CHANINFO => {
                if size <= 1 {
                    return Err(Error::Invalid("insufficient channel information"));
                }
                chan = usize::from(gb.u8());
                match size - 2 {
                    0 => chmask = u64::from(gb.u8()),
                    1 => chmask = u64::from(gb.le16()),
                    2 => chmask = u64::from(gb.le24()),
                    3 => chmask = u64::from(gb.le32()),
                    4 => {
                        gb.u8();
                        chan |= usize::from(gb.u8() & 0xF) << 8;
                        chan += 1;
                        chmask = u64::from(gb.le24());
                    }
                    5 => {
                        gb.u8();
                        chan |= usize::from(gb.u8() & 0xF) << 8;
                        chan += 1;
                        chmask = u64::from(gb.le32());
                    }
                    _ => {}
                }
            }
            ID_SAMPLE_RATE => {
                if size != 3 {
                    return Err(Error::Invalid("invalid custom sample rate"));
                }
                sample_rate = gb.le24();
            }
            _ => {}
        }
        gb.pos = start + ssize;
    }

    if !got_pcm {
        return Err(Error::Invalid("packed samples not found"));
    }
    if !got_terms || !got_weights || !got_samples || !got_entropy {
        return Err(Error::Invalid("missing decorrelation or entropy data"));
    }
    if b.hybrid && !got_hybrid {
        return Err(Error::Invalid("hybrid configuration not found"));
    }
    if fmt == Fmt::Flt && !got_float {
        return Err(Error::Invalid("float information not found"));
    }
    if b.got_extra_bits && fmt != Fmt::Flt {
        let end = extra_range.0.saturating_add(extra_range.1).min(buf.len());
        let total = (end.saturating_sub(extra_range.0) as i64) * 8;
        let wanted = ((b.samples as i64) * i64::from(b.extra_bits)) << u32::from(b.stereo_in);
        if total - 32 < wanted {
            b.got_extra_bits = false;
        }
    }
    if b.got_extra_bits {
        let end = extra_range.0.saturating_add(extra_range.1).min(buf.len());
        let mut e = Bits::new(buf.get(extra_range.0..end).unwrap_or(&[]));
        e.read(32);
        b.gb_extra = e;
    }

    if fo.is_none() {
        let sr = ((flags >> 23) & 0xf) as usize;
        let rate = if sr == 0xf {
            if sample_rate == 0 {
                return Err(Error::Invalid("custom sample rate missing"));
            }
            sample_rate
        } else {
            RATES[sr]
        };
        let channels = if multiblock {
            if chmask != 0 {
                let n = chmask.count_ones() as usize;
                if chan != 0 && n != chan {
                    return Err(Error::Invalid("channel mask does not match the channel count"));
                }
                n
            } else {
                chan
            }
        } else {
            usize::from(b.stereo) + 1
        };
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(Error::Unsupported("channel count"));
        }
        if (samples as u64) * (channels as u64) > MAX_FRAME_VALUES {
            return Err(Error::Unsupported("frame too large"));
        }
        let planes = match fmt {
            Fmt::S16 => Samples::I16(vec![Vec::new(); channels]),
            Fmt::S32 => Samples::I32(vec![Vec::new(); channels]),
            Fmt::Flt => Samples::F32(vec![Vec::new(); channels]),
        };
        *fo = Some(FrameOut {
            info: Info { channels, sample_rate: rate, bits: orig_bpp as u8, float: fmt == Fmt::Flt, channel_mask: chmask },
            fmt,
            planes,
            ch_offset: 0,
            crc_ok: true,
        });
    }
    let Some(f) = fo.as_mut() else { return Err(Error::Invalid("no frame")) };
    if f.ch_offset + usize::from(b.stereo) >= f.info.channels {
        if f.ch_offset == 0 {
            return Err(Error::Invalid("too many channels coded in a packet"));
        }
        return Ok(());
    }
    let data = buf.get(data_range.0..data_range.0.saturating_add(data_range.1).min(buf.len())).unwrap_or(&[]);
    let mut bits = Bits::new(data);
    let mut left = make_out(fmt, samples);
    let ok;
    if b.stereo_in {
        let mut right = make_out(fmt, samples);
        ok = b.unpack(&mut bits, fmt, &mut left, Some(&mut right))?;
        store(&mut f.planes, f.ch_offset + 1, right);
    } else {
        ok = b.unpack(&mut bits, fmt, &mut left, None)?;
        if b.stereo {
            store(&mut f.planes, f.ch_offset + 1, clone_out(&left));
        }
    }
    store(&mut f.planes, f.ch_offset, left);
    f.crc_ok &= ok;
    f.ch_offset += 1 + usize::from(b.stereo);
    let _ = b.flags;
    Ok(())
}

/// Decodes one frame: every block (with its 32-byte `wvpk` header) of one packet.
pub fn decode_frame(buf: &[u8]) -> Result<Frame> {
    if buf.len() <= HEADER_LEN {
        return Err(Error::Truncated);
    }
    let rd = |o: usize| u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
    let samples = rd(20);
    if samples == 0 || samples > MAX_SAMPLES {
        return Err(Error::Invalid("number of samples"));
    }
    if rd(24) & WV_DSD_DATA != 0 {
        return Err(Error::Unsupported("DSD audio"));
    }
    let mut fo: Option<FrameOut> = None;
    let mut pos = 0usize;
    while buf.len() - pos > HEADER_LEN {
        let b = &buf[pos..];
        let ck = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        let size = i64::from(ck) - 12;
        let avail = (b.len() - 20) as i64;
        if size <= 0 || size > avail {
            return Err(Error::Invalid("block size"));
        }
        decode_block(&b[20..20 + size as usize], samples as usize, &mut fo)?;
        pos += 20 + size as usize;
    }
    let f = fo.ok_or(Error::Invalid("no block"))?;
    if f.ch_offset != f.info.channels {
        return Err(Error::Invalid("not enough channels coded in a packet"));
    }
    Ok(Frame { info: f.info, samples: f.planes, crc_ok: f.crc_ok })
}

/// Rebuilds full blocks from a Matroska `A_WAVPACK4` packet (the 12 or 16 byte block headers
/// are stripped there); `version` is the first two bytes of the track's `CodecPrivate`.
pub fn matroska_to_blocks(version: u16, packet: &[u8]) -> Result<Vec<u8>> {
    if packet.len() < 12 {
        return Err(Error::Truncated);
    }
    let rd = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let samples = rd(packet);
    let mut src = &packet[4..];
    let mut out = Vec::with_capacity(packet.len() + 64);
    while src.len() >= 8 {
        let flags = rd(src);
        let crc = rd(&src[4..]);
        src = &src[8..];
        let multiblock = flags & 0x1800 != 0x1800;
        let size = if multiblock {
            if src.len() < 4 {
                return Err(Error::Truncated);
            }
            let s = rd(src) as usize;
            src = &src[4..];
            s
        } else {
            src.len()
        };
        if size > src.len() {
            return Err(Error::Invalid("block size"));
        }
        out.extend_from_slice(b"wvpk");
        out.extend_from_slice(&((size as u32).wrapping_add(24)).to_le_bytes());
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&samples.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&src[..size]);
        src = &src[size..];
    }
    Ok(out)
}

/// Splits a `.wv` file into frames (the blocks up to the one flagged final), skipping anything
/// that is not a block (tags).
fn frames_of_file(data: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut pos = 0usize;
    let mut start: Option<usize> = None;
    while pos + HEADER_LEN <= data.len() {
        let b = &data[pos..];
        let ck = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        let ver = u16::from_le_bytes([b[8], b[9]]);
        let flags = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
        let valid = &b[..4] == b"wvpk" && (0x402..=0x410).contains(&ver) && ck >= 24 && ck + 8 <= b.len();
        if !valid {
            pos += 1;
            continue;
        }
        let s = *start.get_or_insert(pos);
        pos += ck + 8;
        if flags & WV_FINAL_BLOCK != 0 {
            frames.push(&data[s..pos]);
            start = None;
        }
    }
    frames
}

/// Decodes a whole `.wv` file (no `.wvc` correction file).
pub fn decode_file(data: &[u8]) -> Result<(Info, Samples)> {
    let mut all: Option<(Info, Samples)> = None;
    let mut total = 0u64;
    for fr in frames_of_file(data) {
        let f = decode_frame(fr)?;
        total += (f.samples.len() * f.info.channels) as u64;
        if total > MAX_FILE_VALUES {
            return Err(Error::Unsupported("file too large"));
        }
        match &mut all {
            None => all = Some((f.info, f.samples)),
            Some((i, s)) => {
                if f.info.channels != i.channels || f.info.float != i.float || f.info.bits != i.bits {
                    return Err(Error::Invalid("stream parameters change"));
                }
                s.append(f.samples);
            }
        }
    }
    all.ok_or(Error::Invalid("no WavPack block"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_log_tables_roundtrip() {
        assert_eq!(wp_log2(0), 0);
        assert_eq!(wp_log2(1), 256);
        assert_eq!(wp_exp2(0), 0);
        assert_eq!(wp_exp2(9 * 256), 256);
        assert_eq!(wp_exp2(-9 * 256), -256);
    }

    #[test]
    fn garbage_never_panics() {
        let mut x = 0x1234_5678u32;
        for n in 0..300 {
            let mut d: Vec<u8> = (0..(40 + n % 200))
                .map(|_| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    (x >> 24) as u8
                })
                .collect();
            d[..4].copy_from_slice(b"wvpk");
            let _ = decode_frame(&d);
            let _ = decode_file(&d);
            let _ = matroska_to_blocks(0x410, &d);
        }
    }
}
