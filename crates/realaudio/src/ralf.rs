//! RealAudio Lossless (RALF; RealMedia `LSD:`, Matroska `A_REAL/RALF`): block-wise adaptive
//! linear prediction with Huffman coded residuals, 1 or 2 channels, 16 bit. A port of FFmpeg
//! n7.1.1 `libavcodec/ralf.c` and `ralfdata.h` (Copyright (c) 2012 Konstantin Shishkov;
//! LGPL-2.1-or-later); see `docs/licensing.md` §5. CFA4's changes are GPL-3.0-or-later.
//!
//! Packets come straight from the container (no interleaving). A packet of exactly 8192 bytes
//! is the first half of a frame split over two packets: it is buffered and the next packet
//! completes the frame, as in FFmpeg.

use std::sync::OnceLock;

use crate::bits::Bits;
use crate::tables_ralf::{BIAS_DEF, CODING_MODE_DEF, FILTER_COEFFS_DEF, FILTER_PARAM_DEF, LONG_CODES_DEF, SHORT_CODES_DEF};
use crate::{Error, Result};

const FILTER_NONE: i32 = 0;
const FILTER_RAW: i32 = 642;
const MAX_PKT_SIZE: usize = 8192;
const FILTERPARAM_ELEMENTS: usize = 643;
const BIAS_ELEMENTS: usize = 255;
const CODING_MODE_ELEMENTS: usize = 140;
const FILTER_COEFFS_ELEMENTS: usize = 43;
const SHORT_CODES_ELEMENTS: usize = 169;
const LONG_CODES_ELEMENTS: usize = 441;
/// Largest number of blocks in a frame (`block_size[1 << 12]`).
const MAX_BLOCKS: usize = 1 << 12;
const MAX_BLOCK_LEN: usize = 4096;

/// A canonical prefix code (`init_ralf_vlc`): code lengths come packed two to a byte (high
/// nibble first, each minus one), codes are assigned in length order, ties in symbol order.
struct Vlc {
    counts: [u16; 17],
    syms: Vec<u16>,
}

impl Vlc {
    fn new(data: &[u8], elems: usize) -> Self {
        let mut lens = Vec::with_capacity(elems);
        let mut counts = [0u16; 17];
        let mut nb = false;
        let mut p = 0usize;
        for _ in 0..elems {
            let b = data.get(p).copied().unwrap_or(0);
            let len = usize::from(if nb { b & 0xF } else { b >> 4 }) + 1;
            counts[len] += 1;
            lens.push(len);
            if nb {
                p += 1;
            }
            nb = !nb;
        }
        let mut syms: Vec<u16> = Vec::with_capacity(elems);
        for l in 1..=16usize {
            for (i, &x) in lens.iter().enumerate() {
                if x == l {
                    syms.push(i as u16);
                }
            }
        }
        Self { counts, syms }
    }

    fn read(&self, b: &mut Bits<'_>) -> Result<i32> {
        let mut code = 0u32;
        let mut first = 0u32;
        let mut idx = 0usize;
        for &count in &self.counts[1..] {
            code |= b.get(1);
            let count = u32::from(count);
            if code.wrapping_sub(first) < count {
                return self.syms.get(idx + (code - first) as usize).map(|&s| i32::from(s)).ok_or(Error::Invalid("RALF: bad code"));
            }
            idx += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Error::Invalid("RALF: bad code"))
    }
}

struct VlcSet {
    filter_params: Vlc,
    bias: Vlc,
    coding_mode: Vlc,
    filter_coeffs: Vec<Vlc>, // [10][11]
    short_codes: Vec<Vlc>,   // [15]
    long_codes: Vec<Vlc>,    // [125]
}

fn sets() -> &'static [VlcSet; 3] {
    static SETS: OnceLock<[VlcSet; 3]> = OnceLock::new();
    SETS.get_or_init(|| {
        std::array::from_fn(|i| VlcSet {
            filter_params: Vlc::new(&FILTER_PARAM_DEF[i * 324..(i + 1) * 324], FILTERPARAM_ELEMENTS),
            bias: Vlc::new(&BIAS_DEF[i * 128..(i + 1) * 128], BIAS_ELEMENTS),
            coding_mode: Vlc::new(&CODING_MODE_DEF[i * 72..(i + 1) * 72], CODING_MODE_ELEMENTS),
            filter_coeffs: (0..110)
                .map(|jk| {
                    let o = (i * 110 + jk) * 24;
                    Vlc::new(&FILTER_COEFFS_DEF[o..o + 24], FILTER_COEFFS_ELEMENTS)
                })
                .collect(),
            short_codes: (0..15)
                .map(|j| {
                    let o = (i * 15 + j) * 88;
                    Vlc::new(&SHORT_CODES_DEF[o..o + 88], SHORT_CODES_ELEMENTS)
                })
                .collect(),
            long_codes: (0..125)
                .map(|j| {
                    let o = (i * 125 + j) * 224;
                    Vlc::new(&LONG_CODES_DEF[o..o + 224], LONG_CODES_ELEMENTS)
                })
                .collect(),
        })
    })
}

/// `get_ue_golomb`: an Exp-Golomb code (at most 27 leading zeros, as FFmpeg's fast path).
fn ue_golomb(b: &mut Bits<'_>) -> Result<u32> {
    let mut zeros = 0u32;
    while !b.get1() {
        zeros += 1;
        if zeros > 27 || b.left() < -8 {
            return Err(Error::Invalid("RALF: bad Golomb code"));
        }
    }
    Ok(((1u32 << zeros) - 1).wrapping_add(b.get(zeros)))
}

fn extend_code(b: &mut Bits<'_>, val: i32, range: i32, bits: u32) -> Result<i32> {
    let mut val = if val == 0 {
        (-range).wrapping_sub(ue_golomb(b)? as i32)
    } else if val == range * 2 {
        range.wrapping_add(ue_golomb(b)? as i32)
    } else {
        val - range
    };
    if bits != 0 {
        val = (((val as u32) << bits) | b.get(bits)) as i32;
    }
    Ok(val)
}

/// The decoder of one RALF stream.
#[derive(Clone)]
pub struct Decoder {
    channels: usize,
    sample_rate: u32,
    max_frame_size: usize,
    channel_data: [Vec<i32>; 2],
    filter_params: i32,
    filter_length: usize,
    filter_bits: u32,
    filter: [i32; 64],
    bias: [u32; 2],
    sample_offset: usize,
    pkt: Vec<u8>,
    has_pkt: bool,
}

impl Decoder {
    /// `extradata` is the RealMedia type-specific data (it starts with `LSD:`).
    pub fn new(extradata: &[u8]) -> Result<Self> {
        if extradata.len() < 24 || &extradata[..4] != b"LSD:" {
            return Err(Error::Invalid("RALF: bad extradata"));
        }
        let be16 = |o: usize| u32::from(u16::from_be_bytes([extradata[o], extradata[o + 1]]));
        let be32 = |o: usize| u32::from_be_bytes([extradata[o], extradata[o + 1], extradata[o + 2], extradata[o + 3]]);
        if be16(4) != 0x103 {
            return Err(Error::Unsupported("RALF: unknown version"));
        }
        let channels = be16(8) as usize;
        let sample_rate = be32(12);
        if !(1..=2).contains(&channels) || !(8000..=96000).contains(&sample_rate) {
            return Err(Error::Invalid("RALF: invalid coding parameters"));
        }
        // FFmpeg only logs a bad frame size and carries on
        let max_frame_size = (be32(16) as usize).max(sample_rate as usize);
        let _ = sets();
        Ok(Self {
            channels,
            sample_rate,
            max_frame_size,
            channel_data: [vec![0; MAX_BLOCK_LEN], vec![0; MAX_BLOCK_LEN]],
            filter_params: 0,
            filter_length: 0,
            filter_bits: 0,
            filter: [0; 64],
            bias: [0; 2],
            sample_offset: 0,
            pkt: vec![0; 2 * MAX_PKT_SIZE],
            has_pkt: false,
        })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Drops a buffered first half packet (after a seek).
    pub fn flush(&mut self) {
        self.has_pkt = false;
    }

    fn decode_channel(&mut self, b: &mut Bits<'_>, ch: usize, length: usize, mode: usize, bits: u32) -> Result<()> {
        let set = &sets()[mode];
        self.filter_params = set.filter_params.read(b)?;
        if self.filter_params > 1 {
            self.filter_bits = ((self.filter_params - 2) >> 6) as u32;
            self.filter_length = (self.filter_params - ((self.filter_bits as i32) << 6) - 1) as usize;
        }
        if self.filter_params == FILTER_RAW {
            for d in &mut self.channel_data[ch][..length] {
                *d = b.get(bits) as i32;
            }
            self.bias[ch] = 0;
            return Ok(());
        }
        let v = set.bias.read(b)?;
        self.bias[ch] = extend_code(b, v, 127, 4)? as u32;
        if self.filter_params == FILTER_NONE {
            self.channel_data[ch][..length].fill(0);
            return Ok(());
        }
        if self.filter_params > 1 {
            let (mut cmode, mut coeff) = (0i32, 0i32);
            let add_bits = self.filter_bits;
            let base = (self.filter_bits as usize).min(9) * 11 + 5;
            for i in 0..self.filter_length.min(64) {
                let t = set.filter_coeffs[(base as i32 + cmode) as usize].read(b)?;
                let t = extend_code(b, t, 21, add_bits)?;
                if cmode == 0 {
                    coeff = coeff.wrapping_sub((12u32 << add_bits) as i32);
                }
                coeff = (t as u32).wrapping_sub(coeff as u32) as i32;
                self.filter[i] = coeff;
                cmode = coeff >> add_bits;
                if cmode < 0 {
                    cmode = -1 - ((cmode.wrapping_neg() as u32).checked_ilog2().unwrap_or(0) as i32);
                    cmode = cmode.max(-5);
                } else if cmode > 0 {
                    cmode = 1 + (cmode as u32).ilog2() as i32;
                    cmode = cmode.min(5);
                }
            }
        }
        let code_params = set.coding_mode.read(b)?;
        let (add_bits, range, range2, code_vlc) = if code_params >= 15 {
            let mut ab = ((code_params / 5 - 3) / 2).clamp(0, 10);
            if ab > 9 && (code_params % 5) != 2 {
                ab -= 1;
            }
            (ab as u32, 10, 21, &set.long_codes[(code_params - 15) as usize])
        } else {
            (0u32, 6, 13, &set.short_codes[code_params as usize])
        };
        let dst = &mut self.channel_data[ch];
        for i in (0..length).step_by(2) {
            let t = code_vlc.read(b)?;
            let (code1, code2) = (t / range2, t % range2);
            let a = extend_code(b, code1, range, 0)?;
            let c = extend_code(b, code2, range, 0)?;
            dst[i] = (a as u32).wrapping_mul(1u32 << add_bits) as i32;
            dst[i + 1] = (c as u32).wrapping_mul(1u32 << add_bits) as i32;
            if add_bits != 0 {
                dst[i] |= b.get(add_bits) as i32;
                dst[i + 1] |= b.get(add_bits) as i32;
            }
        }
        Ok(())
    }

    fn apply_lpc(&mut self, ch: usize, length: usize, bits: u32) {
        let fb = self.filter_bits;
        let bias = 1i32 << (fb - 1);
        let max_clip = (1i32 << bits) - 1;
        let min_clip = -max_clip - 1;
        let audio = &mut self.channel_data[ch];
        for i in 1..length {
            let flen = self.filter_length.min(i).min(64);
            let mut acc = 0i32;
            for j in 0..flen {
                acc = acc.wrapping_add((self.filter[j] as u32).wrapping_mul(audio[i - j - 1] as u32) as i32);
            }
            if acc < 0 {
                acc = acc.wrapping_add(bias).wrapping_sub(1) >> fb;
                acc = acc.max(min_clip);
            } else {
                acc = (((acc as u32).wrapping_add(bias as u32)) >> fb) as i32;
                acc = acc.min(max_clip);
            }
            audio[i] = audio[i].wrapping_add(acc);
        }
    }

    fn decode_block(&mut self, b: &mut Bits<'_>, out: &mut [Vec<i16>]) -> Result<()> {
        let mut n = 0u32;
        while n < 6 && b.get1() {
            n += 1;
        }
        let mut len = 12 - n;
        if len <= 7 {
            len ^= 1;
        }
        let len = 1usize << len;
        if self.sample_offset + len > self.max_frame_size {
            return Err(Error::Invalid("RALF: too many samples"));
        }
        let dmode = if self.channels > 1 { b.get(2) as usize + 1 } else { 0 };
        let mode = [usize::from(dmode == 4), if dmode >= 2 { 2 } else { 0 }];
        let bits = [16u32, if mode[1] == 2 { 17 } else { 16 }];
        for ch in 0..self.channels {
            self.decode_channel(b, ch, len, mode[ch], bits[ch])?;
            if self.filter_params > 1 && self.filter_params != FILTER_RAW {
                self.filter_bits += 3;
                self.apply_lpc(ch, len, bits[ch]);
            }
            if b.left() < 0 {
                return Err(Error::Invalid("RALF: block overread"));
            }
        }
        let (bias0, bias1) = (self.bias[0], self.bias[1]);
        let [c0, c1] = &mut self.channel_data;
        let [o0, rest @ ..] = out else { return Err(Error::Invalid("RALF: channels")) };
        let mut o1 = rest.first_mut();
        for i in 0..len {
            let (x0, x1) = (c0[i], c1[i]);
            match dmode {
                0 => o0.push((x0 as u32).wrapping_add(bias0) as i16),
                1 => {
                    o0.push((x0 as u32).wrapping_add(bias0) as i16);
                    if let Some(o) = o1.as_mut() {
                        o.push((x1 as u32).wrapping_add(bias1) as i16);
                    }
                }
                2 => {
                    let v = (x0 as u32).wrapping_add(bias0);
                    c0[i] = v as i32;
                    o0.push(v as i16);
                    if let Some(o) = o1.as_mut() {
                        o.push(v.wrapping_sub((x1 as u32).wrapping_add(bias1)) as i16);
                    }
                }
                3 => {
                    let t = (x0 as u32).wrapping_add(bias0);
                    let t2 = (x1 as u32).wrapping_add(bias1);
                    o0.push(t.wrapping_add(t2) as i16);
                    if let Some(o) = o1.as_mut() {
                        o.push(t as i16);
                    }
                }
                _ => {
                    let t = (x1 as u32).wrapping_add(bias1);
                    let t2 = ((x0 as u32).wrapping_add(bias0).wrapping_mul(2)) | (t & 1);
                    o0.push(((t2.wrapping_add(t) as i32) / 2) as i16);
                    if let Some(o) = o1.as_mut() {
                        o.push(((t2.wrapping_sub(t) as i32) / 2) as i16);
                    }
                }
            }
        }
        self.sample_offset += len;
        Ok(())
    }

    /// Decodes one packet: `Ok(None)` while the first half of a split frame is buffered or the
    /// packet holds no complete block, else the planar samples. A damaged block ends the packet
    /// early (the samples decoded so far are returned), as in FFmpeg.
    pub fn decode(&mut self, packet: &[u8]) -> Result<Option<Vec<Vec<i16>>>> {
        let owned: Vec<u8>;
        let (src, src_size): (&[u8], usize);
        if self.has_pkt {
            self.has_pkt = false;
            if packet.len() < 2 {
                return Err(Error::Invalid("RALF: short packet"));
            }
            let table_bytes = ((usize::from(u16::from_be_bytes([packet[0], packet[1]]))) + 7) >> 3;
            if table_bytes + 3 > packet.len() || packet.len() > MAX_PKT_SIZE {
                return Err(Error::Invalid("RALF: wrong packet"));
            }
            if self.pkt[..2 + table_bytes] != packet[..2 + table_bytes] {
                return Err(Error::Invalid("RALF: packet tails differ"));
            }
            let tail = &packet[2 + table_bytes..];
            self.pkt[MAX_PKT_SIZE..MAX_PKT_SIZE + tail.len()].copy_from_slice(tail);
            owned = self.pkt.clone();
            src = &owned;
            src_size = MAX_PKT_SIZE + packet.len();
        } else {
            if packet.len() == MAX_PKT_SIZE {
                self.pkt[..MAX_PKT_SIZE].copy_from_slice(packet);
                self.has_pkt = true;
                return Ok(None);
            }
            src = packet;
            src_size = packet.len();
        }
        if src_size < 5 || src.len() < 2 {
            return Err(Error::Invalid("RALF: packet too short"));
        }
        let table_size = usize::from(u16::from_be_bytes([src[0], src[1]]));
        let table_bytes = (table_size + 7) >> 3;
        if src_size < table_bytes + 3 {
            return Err(Error::Invalid("RALF: packet too short"));
        }
        let mut tb = Bits::new(&src[2..], table_size);
        let mut sizes: Vec<usize> = Vec::new();
        while tb.left() > 0 {
            if sizes.len() >= MAX_BLOCKS {
                return Err(Error::Invalid("RALF: too many blocks"));
            }
            sizes.push(tb.get(13 + self.channels as u32) as usize);
            if tb.get1() {
                tb.get(9);
            }
        }
        let mut out = vec![Vec::new(); self.channels];
        let mut pos = table_bytes + 2;
        let mut left = src_size - pos;
        self.sample_offset = 0;
        for &size in &sizes {
            if left < size {
                break;
            }
            let data = src.get(pos..).unwrap_or(&[]);
            let mut bb = Bits::new(data, size * 8);
            if self.decode_block(&mut bb, &mut out).is_err() {
                break;
            }
            pos += size;
            left -= size;
        }
        Ok((self.sample_offset > 0).then_some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(channels: u8, rate: u32) -> Vec<u8> {
        let mut e = vec![0u8; 24];
        e[..4].copy_from_slice(b"LSD:");
        e[4] = 1;
        e[5] = 3;
        e[9] = channels;
        e[12..16].copy_from_slice(&rate.to_be_bytes());
        e[16..20].copy_from_slice(&rate.to_be_bytes());
        e
    }

    #[test]
    fn rejects_bad_headers() {
        assert!(Decoder::new(&[]).is_err());
        assert!(Decoder::new(&header(0, 44_100)).is_err());
        assert!(Decoder::new(&header(3, 44_100)).is_err());
        assert!(Decoder::new(&header(2, 4_000)).is_err());
        let mut v = header(2, 44_100);
        v[5] = 2;
        assert!(matches!(Decoder::new(&v), Err(Error::Unsupported(_))));
        v[..4].copy_from_slice(b"XXX:");
        assert!(Decoder::new(&v).is_err());
        assert!(Decoder::new(&header(2, 44_100)).is_ok());
    }

    #[test]
    fn damaged_packets_do_not_panic() {
        let mut s = 0x1234_5678_9ABC_DEF1u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for ch in [1u8, 2] {
            let mut d = Decoder::new(&header(ch, 44_100)).unwrap();
            for n in 0..300usize {
                let len = (next() % 600) as usize + usize::from(n % 7 == 0) * 8000;
                let mut p: Vec<u8> = (0..len).map(|_| next() as u8).collect();
                if n % 3 == 0 && p.len() >= 2 {
                    // a plausible table: a few blocks of a few bytes
                    p[0] = 0;
                    p[1] = 16 + 16 * (n % 3) as u8;
                }
                let _ = d.decode(&p);
            }
            d.flush();
            let _ = d.decode(&[]);
            let _ = d.decode(&[0, 0, 0, 0]);
        }
    }

    #[test]
    fn a_split_frame_waits_for_its_second_half() {
        let mut d = Decoder::new(&header(2, 44_100)).unwrap();
        assert!(matches!(d.decode(&vec![0u8; MAX_PKT_SIZE]), Ok(None)));
        // the second packet must repeat the first one's table
        assert!(d.decode(&[0xFF; 20]).is_err());
    }
}
