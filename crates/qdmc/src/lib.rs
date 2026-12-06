//! QDesign Music Codec 1 (QDMC) audio decoder, codec backlog CB-M.8. Ported from FFmpeg n7.1.1
//! (`libavcodec/qdmc.c`, Copyright (c) 2017 Paul B Mahol); LGPL-2.1-or-later, see
//! `COPYING.LGPL-2.1`.
//!
//! One packet ("block") of `checksum_size` bytes carries 32 sub-frames: a noise spectrum envelope
//! and a list of tones, summed in an inverse FFT per sub-frame and overlap-added.

#[doc(hidden)]
pub mod data;
mod fft;

use data::{AMPLITUDE_TAB, CODE_PREFIX, HUFFTAB, NODES};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("QDMC: {0}")]
    Invalid(String),
}

fn invalid<T>(msg: &str) -> Result<T, Error> {
    Err(Error::Invalid(msg.to_string()))
}

const NOISE_BANDS_SIZE: [u8; 7] = [19, 14, 11, 9, 4, 2, 0];
const NOISE_BANDS_SELECTOR: [u8; 7] = [4, 3, 2, 1, 0, 0, 0];
const HUFF_SIZES: [usize; 6] = [27, 12, 28, 47, 9, 9];
const MAX_TONES: usize = 8192;

/// Little-endian bit reader (`BITSTREAM_READER_LE`): the first bit read is bit 0 of byte 0. Reads
/// past the end return zero bits, like the zero padding FFmpeg's reader sees.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0 }
    }

    fn left(&self) -> i64 {
        self.data.len() as i64 * 8 - self.pos as i64
    }

    fn bit(&mut self) -> u32 {
        let b = self.data.get(self.pos >> 3).map_or(0, |&b| u32::from(b >> (self.pos & 7)) & 1);
        self.pos = self.pos.saturating_add(1);
        b
    }

    /// `get_bits` / `get_bits_long` for 0..=32 bits.
    fn get(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.bit() << i;
        }
        v
    }
}

/// One of the six variable-length code tables: `(code, length, symbol)` with the codes assigned in
/// table order like `ff_vlc_init_from_lengths` (MSB-aligned running sum), read MSB-first from the
/// little-endian stream. Symbol 0 of the table is stored as -1: the escape.
struct Vlc {
    entries: Vec<(u32, u8, i32)>,
    max_len: u8,
}

impl Vlc {
    fn new(table: &[[u8; 2]]) -> Self {
        let mut entries = Vec::with_capacity(table.len());
        let mut code: u64 = 0;
        let mut max_len = 0;
        for &[sym, len] in table {
            let len = len.max(1);
            entries.push(((code >> (32 - u32::from(len))) as u32, len, i32::from(sym) - 1));
            max_len = max_len.max(len);
            code += 1u64 << (32 - u32::from(len));
        }
        Vlc { entries, max_len }
    }

    /// `get_vlc2`: the symbol, or -1 for the escape / an unassigned code.
    fn get(&self, gb: &mut Bits<'_>) -> i32 {
        let start = gb.pos;
        let mut code = 0u32;
        for len in 1..=self.max_len {
            code = (code << 1) | gb.bit();
            if let Some(e) = self.entries.iter().find(|e| e.1 == len && e.0 == code) {
                return e.2;
            }
        }
        gb.pos = start;
        -1
    }
}

#[derive(Clone, Copy, Default)]
struct Tone {
    mode: u8,
    phase: u8,
    offset: u8,
    freq: i16,
    amplitude: i16,
}

/// The QDMC decoder state; `decode` consumes one block per call.
pub struct Decoder {
    pub channels: usize,
    pub sample_rate: i32,
    pub bit_rate: u32,
    frame_bits: u32,
    band_index: usize,
    frame_size: usize,
    subframe_size: usize,
    fft_len: usize,
    fft_offset: usize,
    buffer_offset: usize,
    checksum_size: usize,
    noise: [[[u8; 17]; 19]; 2],
    tones: Vec<Vec<Tone>>,
    cur_tone: [usize; 5],
    alt_sin: [[f32; 31]; 5],
    fft_buffer: Vec<Vec<f32>>,
    noise2_buffer: Vec<f32>,
    noise_buffer: Vec<f32>,
    buffer: Vec<f32>,
    rndval: i32,
    cmplx_in: [[(f32, f32); 512]; 2],
    cmplx_out: [[(f32, f32); 512]; 2],
    sin_table: [f32; 512],
    vtable: Vec<Vlc>,
    fft: fft::Fft,
}

fn be32(d: &[u8], p: usize) -> u32 {
    d.get(p..p + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

impl Decoder {
    /// Reads the QuickTime sound description (`frma` `QDMC`, then the `QDCA` atom): channels,
    /// sample rate, bit rate, FFT size and block size.
    pub fn new(extradata: &[u8]) -> Result<Self, Error> {
        if extradata.len() < 48 {
            return invalid("extradata missing or truncated");
        }
        let mut p = 0usize;
        while extradata.len() - p > 8 {
            if &extradata[p..p + 8] == b"frmaQDMC" {
                break;
            }
            p += 1;
        }
        p += 8;
        let left = extradata.len().saturating_sub(p);
        if left < 36 {
            return invalid("not enough extradata");
        }
        let size = be32(extradata, p) as usize;
        p += 4;
        if size > left - 4 {
            return invalid("extradata size too small");
        }
        if extradata.get(p..p + 4) != Some(b"QDCA") {
            return invalid("invalid extradata, expecting QDCA");
        }
        p += 8;
        let channels = be32(extradata, p) as i32;
        if !(1..=2).contains(&channels) {
            return invalid("invalid number of channels");
        }
        let channels = channels as usize;
        let sample_rate = be32(extradata, p + 4) as i32;
        let bit_rate = be32(extradata, p + 8);
        let fft_size = be32(extradata, p + 16);
        let checksum_size = be32(extradata, p + 20);
        if checksum_size >= 1 << 28 {
            return invalid("data block size too large");
        }
        let fft_order = if fft_size == 0 { 1 } else { fft_size.ilog2() + 1 };

        let (mut x, frame_bits) = if sample_rate >= 32000 {
            (28000i64, 13)
        } else if sample_rate >= 16000 {
            (20000, 12)
        } else {
            (16000, 11)
        };
        let frame_size = 1usize << frame_bits;
        let subframe_size = frame_size >> 5;
        if channels == 2 {
            x = 3 * x / 2;
        }
        let t = (f64::from(bit_rate) * 3.0 / x as f64 + 0.5).floor();
        let band_index = usize::from(NOISE_BANDS_SELECTOR[if t >= 6.0 { 6 } else { t as usize }]);
        if !(7..=9).contains(&fft_order) {
            return invalid("unknown FFT order");
        }
        if fft_size != 1 << (fft_order - 1) {
            return invalid("FFT size not a power of 2");
        }

        let mut sin_table = [0f32; 512];
        for (i, s) in sin_table.iter_mut().enumerate() {
            *s = (f64::from(2.0f32 * i as f32) * std::f64::consts::PI * f64::from(0.001953125f32)).sin() as f32;
        }
        let mut alt_sin = [[0f32; 31]; 5];
        for g in (1..=5).rev() {
            for j in 0..(1usize << g) - 1 {
                alt_sin[5 - g][j] = sin_table[((j + 1) << (8 - g)) & 0x1FF];
            }
        }
        let mut vtable = Vec::new();
        let mut off = 0;
        for n in HUFF_SIZES {
            vtable.push(Vlc::new(&HUFFTAB[off..off + n]));
            off += n;
        }
        let mut d = Decoder {
            channels,
            sample_rate,
            bit_rate,
            frame_bits,
            band_index,
            frame_size,
            subframe_size,
            fft_len: 1usize << fft_order,
            fft_offset: 0,
            buffer_offset: 0,
            checksum_size: checksum_size as usize,
            noise: [[[0; 17]; 19]; 2],
            tones: vec![Vec::new(); 5],
            cur_tone: [0; 5],
            alt_sin,
            fft_buffer: vec![vec![0.0; 8192 * 2]; 4],
            noise2_buffer: vec![0.0; 4096 * 2],
            noise_buffer: vec![0.0; 4096 * 2],
            buffer: vec![0.0; 2 * 32768 + 4096],
            rndval: 0,
            cmplx_in: [[(0.0, 0.0); 512]; 2],
            cmplx_out: [[(0.0, 0.0); 512]; 2],
            sin_table,
            vtable,
            fft: fft::Fft::new(1usize << fft_order),
        };
        d.make_noises();
        Ok(d)
    }

    /// Samples per channel in one block.
    pub fn frame_size(&self) -> usize {
        self.frame_size
    }

    /// Size in bytes of one block (packet).
    pub fn block_size(&self) -> usize {
        self.checksum_size
    }

    #[allow(clippy::explicit_counter_loop)]
    fn make_noises(&mut self) {
        for j in 0..usize::from(NOISE_BANDS_SIZE[self.band_index]) {
            let base = j + 21 * self.band_index;
            let n0 = i32::from(NODES[base]);
            let n1 = i32::from(NODES[base + 1]);
            let n2 = i32::from(NODES[base + 2]);
            let mut p = 256 * j;
            let mut i = 0;
            while i + n0 < n1 {
                self.noise_buffer[p] = i as f32 / (n1 - n0) as f32;
                i += 1;
                p += 1;
            }
            let mut diff = n2 - n1;
            let mut p = (j << 8) + (n1 - n0) as usize;
            for _ in n1..n2 {
                self.noise_buffer[p] = diff as f32 / (n2 - n1) as f32;
                p += 1;
                diff -= 1;
            }
        }
    }

    /// Resets the overlap-add state (`qdmc_flush`).
    pub fn flush(&mut self) {
        self.buffer.iter_mut().for_each(|v| *v = 0.0);
        self.fft_buffer.iter_mut().for_each(|b| b.iter_mut().for_each(|v| *v = 0.0));
        self.fft_offset = 0;
        self.buffer_offset = 0;
    }

    fn get_vlc(&self, gb: &mut Bits<'_>, table: usize, flag: bool) -> Result<i32, Error> {
        if gb.left() < 1 {
            return invalid("out of data");
        }
        let mut v = self.vtable[table].get(gb);
        if v < 0 {
            let n = gb.get(3) + 1;
            v = gb.get(n) as i32;
        }
        if flag {
            if v as usize >= CODE_PREFIX.len() {
                return invalid("bad prefix");
            }
            let n = (v >> 2) as u32;
            v = CODE_PREFIX[v as usize] as i32 + if n == 0 { 0 } else { gb.get(n) as i32 };
        }
        Ok(v)
    }

    fn skip_label(&self, packet: &[u8], gb: &mut Bits<'_>) -> bool {
        let label = gb.get(32);
        let checksum = gb.get(16) as u16;
        if label != u32::from_le_bytes(*b"QMC\x01") {
            return true;
        }
        let mut sum: u16 = 226;
        let n = self.checksum_size.saturating_sub(6);
        for i in 0..n {
            sum = sum.wrapping_add(u16::from(packet.get(6 + i).copied().unwrap_or(0)));
        }
        sum != checksum
    }

    #[allow(clippy::explicit_counter_loop)]
    fn read_noise_data(&mut self, gb: &mut Bits<'_>) -> Result<(), Error> {
        for ch in 0..self.channels {
            for band in 0..usize::from(NOISE_BANDS_SIZE[self.band_index]) {
                let mut v = self.get_vlc(gb, 0, false)?;
                v = if v & 1 != 0 { v + 1 } else { -v };
                let mut lastval = v / 2;
                self.noise[ch][band][0] = (lastval - 1) as u8;
                let mut j = 0i32;
                while j < 15 {
                    let len = self.get_vlc(gb, 1, true)? + 1;
                    let v = self.get_vlc(gb, 0, false)?;
                    let newval = if v & 1 != 0 { lastval + (v + 1) / 2 } else { lastval - v / 2 };
                    let mut idx = j + 1;
                    if len + idx > 16 {
                        return invalid("noise segment too long");
                    }
                    let mut k = 1;
                    while idx <= j + len {
                        self.noise[ch][band][idx as usize] = (lastval + k * (newval - lastval) / len - 1) as u8;
                        k += 1;
                        idx += 1;
                    }
                    lastval = newval;
                    j += len;
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn add_tone(&mut self, group: usize, offset: i32, freq: i32, stereo_mode: i32, amplitude: i32, phase: i32) {
        if self.tones[group].len() >= MAX_TONES {
            return;
        }
        self.tones[group].push(Tone { offset: offset as u8, freq: freq as i16, mode: stereo_mode as u8, amplitude: amplitude as i16, phase: phase as u8 });
    }

    fn read_wave_data(&mut self, gb: &mut Bits<'_>) -> Result<(), Error> {
        let mut stereo_mode = 0i32;
        for group in 0..5usize {
            let group_size = 1i32 << (self.frame_bits as usize - group - 1);
            let group_bits = 4 - group as i32;
            let mut pos2 = 0i32;
            let mut off = 0i32;
            let mut i = 1i32;
            loop {
                let v = self.get_vlc(gb, 3, true)?;
                let mut freq = i.wrapping_add(v);
                while freq >= group_size - 1 {
                    freq += 2 - group_size;
                    pos2 += group_size;
                    off += 1 << group_bits;
                }
                if pos2 >= self.frame_size as i32 {
                    break;
                }
                if self.channels > 1 {
                    stereo_mode = gb.get(2) as i32;
                }
                let amp = self.get_vlc(gb, 2, false)?;
                let phase = gb.get(3) as i32;
                let (mut amp2, mut phase2) = (0, 0);
                if stereo_mode > 1 {
                    amp2 = amp - self.get_vlc(gb, 4, false)?;
                    phase2 = phase - self.get_vlc(gb, 5, false)?;
                    if phase2 < 0 {
                        phase2 += 8;
                    }
                }
                if (freq >> group_bits) + 1 < self.subframe_size as i32 {
                    self.add_tone(group, off, freq, stereo_mode & 1, amp, phase);
                    if stereo_mode > 1 {
                        self.add_tone(group, off, freq, !stereo_mode & 1, amp2, phase2);
                    }
                }
                i = freq + 1;
            }
        }
        Ok(())
    }

    #[allow(clippy::explicit_counter_loop)]
    fn lin_calc(&mut self, amplitude: f32, node1: usize, node2: usize, index: usize) {
        let scale = (0.5 * f64::from(amplitude)) as f32;
        let mut subframe_size = self.subframe_size;
        if subframe_size >= node2 {
            subframe_size = node2;
        }
        let length = subframe_size.saturating_sub(node1) & 0xFFFC;
        let nb = &self.noise_buffer[256 * index..];
        let mut j = node1;
        let mut i = 0;
        while i < length {
            for k in 0..4 {
                self.noise2_buffer[j + k] += scale * nb[i + k];
            }
            i += 4;
            j += 4;
        }
        let mut k = length + node1;
        for i in length..subframe_size.saturating_sub(node1) {
            self.noise2_buffer[k] += scale * nb[i];
            k += 1;
        }
    }

    fn add_noise(&mut self, ch: usize, current_subframe: usize) {
        let sub = self.subframe_size;
        let base = self.fft_offset + sub * current_subframe;
        self.noise2_buffer[..sub].iter_mut().for_each(|v| *v = 0.0);
        for i in 0..usize::from(NOISE_BANDS_SIZE[self.band_index]) {
            if usize::from(NODES[i + 21 * self.band_index]) > sub - 1 {
                break;
            }
            let aindex = self.noise[ch][i][current_subframe / 2];
            let amplitude = if aindex > 0 { AMPLITUDE_TAB[usize::from(aindex & 0x3F)] } else { 0.0 };
            self.lin_calc(amplitude, usize::from(NODES[21 * self.band_index + i]), usize::from(NODES[21 * self.band_index + i + 2]), i);
        }
        for j in 2..sub - 1 {
            self.rndval = (214013u32.wrapping_mul(self.rndval as u32)).wrapping_add(2531011) as i32;
            let rnd_im = ((self.rndval & 0x7FFF) as f32 - 16384.0f32) * 0.000030517578f32 * self.noise2_buffer[j];
            self.rndval = (214013u32.wrapping_mul(self.rndval as u32)).wrapping_add(2531011) as i32;
            let rnd_re = ((self.rndval & 0x7FFF) as f32 - 16384.0f32) * 0.000030517578f32 * self.noise2_buffer[j];
            self.fft_buffer[ch][base + j] += rnd_im;
            self.fft_buffer[2 + ch][base + j] += rnd_re;
            self.fft_buffer[ch][base + j + 1] -= rnd_im;
            self.fft_buffer[2 + ch][base + j + 1] -= rnd_re;
        }
    }

    fn add_wave(&mut self, offset: usize, freqs: i32, group: usize, stereo_mode: usize, amp: i32, phase: i32) {
        let stereo_mode = if self.channels == 1 { 0 } else { stereo_mode };
        let group_bits = 4 - group as i32;
        let pos = (freqs >> (4 - group as i32)) as usize;
        let amplitude = AMPLITUDE_TAB[(amp & 0x3F) as usize];
        let sub = self.subframe_size;
        let start = self.fft_offset + sub * offset + pos;
        let mut idx = start;
        let mut pindex = (phase << 6) - ((2 * (freqs >> (4 - group as i32)) + 1) << 7);
        for j in 0..(1usize << (group_bits + 1)) - 1 {
            pindex += (2 * freqs + 1) << (7 - group_bits);
            let level = amplitude * self.alt_sin[group][j];
            let im = level * self.sin_table[(pindex & 0x1FF) as usize];
            let re = level * self.sin_table[((pindex + 128) & 0x1FF) as usize];
            if idx + 1 < self.fft_buffer[stereo_mode].len() {
                self.fft_buffer[stereo_mode][idx] += im;
                self.fft_buffer[stereo_mode][idx + 1] -= im;
                self.fft_buffer[2 + stereo_mode][idx] += re;
                self.fft_buffer[2 + stereo_mode][idx + 1] -= re;
            }
            idx += sub;
            if idx >= 2 * self.frame_size {
                idx = pos;
            }
        }
    }

    fn add_wave0(&mut self, offset: usize, freqs: i32, stereo_mode: usize, amp: i32, phase: i32) {
        let stereo_mode = if self.channels == 1 { 0 } else { stereo_mode };
        let level = AMPLITUDE_TAB[(amp & 0x3F) as usize];
        let im = level * self.sin_table[((phase << 6) & 0x1FF) as usize];
        let re = level * self.sin_table[(((phase << 6) + 128) & 0x1FF) as usize];
        let pos = self.fft_offset + freqs as usize + self.subframe_size * offset;
        if pos + 1 < self.fft_buffer[stereo_mode].len() {
            self.fft_buffer[stereo_mode][pos] += im;
            self.fft_buffer[2 + stereo_mode][pos] += re;
            self.fft_buffer[stereo_mode][pos + 1] -= im;
            self.fft_buffer[2 + stereo_mode][pos + 1] -= re;
        }
    }

    fn add_waves(&mut self, current_subframe: usize) {
        for g in 0..4 {
            let mut w = self.cur_tone[g];
            while w < self.tones[g].len() {
                let t = self.tones[g][w];
                if current_subframe < usize::from(t.offset) {
                    break;
                }
                self.add_wave(usize::from(t.offset), i32::from(t.freq), g, usize::from(t.mode), i32::from(t.amplitude), i32::from(t.phase));
                w += 1;
            }
            self.cur_tone[g] = w;
        }
        let mut w = self.cur_tone[4];
        while w < self.tones[4].len() {
            let t = self.tones[4][w];
            if current_subframe < usize::from(t.offset) {
                break;
            }
            self.add_wave0(usize::from(t.offset), i32::from(t.freq), usize::from(t.mode), i32::from(t.amplitude), i32::from(t.phase));
            w += 1;
        }
        self.cur_tone[4] = w;
    }

    fn decode_frame(&mut self, packet: &[u8], gb: &mut Bits<'_>, out: &mut [i16]) -> Result<(), Error> {
        if self.skip_label(packet, gb) {
            return invalid("bad block label or checksum");
        }
        let (nb, sub, fs) = (self.channels, self.subframe_size, self.frame_size);
        self.fft_offset = fs - self.fft_offset;
        let buffer_base = nb * self.buffer_offset;
        self.read_noise_data(gb)?;
        self.read_wave_data(gb)?;

        for n in 0..32 {
            for ch in 0..nb {
                self.add_noise(ch, n);
            }
            self.add_waves(n);

            for ch in 0..nb {
                for i in 0..sub {
                    let at = self.fft_offset + n * sub + i;
                    self.cmplx_in[ch][i] = (self.fft_buffer[ch + 2][at], self.fft_buffer[ch][at]);
                    self.cmplx_in[ch][sub + i] = (0.0, 0.0);
                }
            }
            for ch in 0..nb {
                let (input, output) = (&self.cmplx_in[ch], &mut self.cmplx_out[ch]);
                self.fft.inverse(&input[..self.fft_len], &mut output[..self.fft_len]);
            }

            let r = buffer_base + nb * n * sub;
            let mut p = r;
            for i in 0..2 * sub {
                for ch in 0..nb {
                    self.buffer[p] += self.cmplx_out[ch][i].0;
                    p += 1;
                }
            }
            for i in 0..nb * sub {
                out[n * sub * nb + i] = self.buffer[r + i].clamp(-32768.0, 32767.0) as i16;
            }
            for ch in 0..nb {
                let at = self.fft_offset + n * sub;
                self.fft_buffer[ch][at..at + sub].iter_mut().for_each(|v| *v = 0.0);
                self.fft_buffer[ch + 2][at..at + sub].iter_mut().for_each(|v| *v = 0.0);
            }
            let z = nb * (n * sub + fs + self.buffer_offset);
            self.buffer[z..z + sub * nb].iter_mut().for_each(|v| *v = 0.0);
        }

        self.buffer_offset += fs;
        if self.buffer_offset >= 32768 - fs {
            let from = nb * self.buffer_offset;
            self.buffer.copy_within(from..from + fs * nb, 0);
            self.buffer_offset = 0;
        }
        Ok(())
    }

    /// Decodes one block into `frame_size() * channels` interleaved samples. A damaged block
    /// is an error and resets the overlap state (as `qdmc_flush` does in FFmpeg).
    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<i16>, Error> {
        if packet.len() < self.checksum_size {
            return invalid("packet shorter than a block");
        }
        let block = &packet[..self.checksum_size];
        let mut gb = Bits::new(block);
        self.tones.iter_mut().for_each(Vec::clear);
        self.cur_tone = [0; 5];
        let mut out = vec![0i16; self.frame_size * self.channels];
        match self.decode_frame(block, &mut gb, &mut out) {
            Ok(()) => Ok(out),
            Err(e) => {
                self.flush();
                Err(e)
            }
        }
    }
}
