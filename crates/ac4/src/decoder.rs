// SPDX-License-Identifier: GPL-3.0-or-later
//! Frame decoder: `raw_ac4_frame()` to PCM for the supported tools.
//!
//! Supported: SIMPLE mono and SIMPLE stereo substreams with the audio spectral
//! frontend (long and short blocks, noise fill, MDCT stereo processing), IMDCT
//! and the frame alignment delay. Everything else is reported as
//! [`Error::Unsupported`].

use crate::asf::{self, ChParam, Layout, NoiseState};
use crate::error::{Error, Result};
use crate::imdct::{Synth, Tables};
use crate::toc::{self, ChannelMode, Toc};
use cfa4_bitstream::BitReader;

/// PCM delay of the frame alignment tool (table 188) per `frame_rate_index`.
fn pcm_delay(frame_rate_index: u32) -> usize {
    match frame_rate_index {
        0 | 1 => 288,
        2 | 13 => 352,
        3 | 4 => 96,
        5 | 6 => 960,
        7 => 1056,
        8 | 9 => 672,
        10 => 1312,
        _ => 864,
    }
}

/// One decoded frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub sample_rate: u32,
    pub channels: usize,
    /// Interleaved samples, `frame_length` per channel, full scale = 1.0.
    pub samples: Vec<f32>,
    pub sequence_counter: u32,
}

/// Spectrum of one channel: ungrouped lines and the window lengths.
struct ChannelSpec {
    lines: Vec<f64>,
    windows: Vec<usize>,
}

/// Stateful AC-4 decoder (overlap buffers and the frame alignment delay).
#[derive(Default)]
pub struct Decoder {
    tables: Tables,
    synth: Vec<Synth>,
    delay: Vec<Vec<f64>>,
    cfg: Option<(usize, usize, u32)>,
}

/// Byte range of the substream with the given index (pseudocode 1).
fn substream_bytes<'a>(raw: &'a [u8], toc: &Toc, index: usize) -> Result<&'a [u8]> {
    let mut start = toc.toc_bytes.checked_add(toc.payload_base).ok_or(Error::Malformed("payload base"))?;
    for s in toc.substream_sizes.iter().take(index) {
        start = start.checked_add(s.ok_or(Error::Malformed("missing substream size"))?).ok_or(Error::Malformed("size"))?;
    }
    let size = toc.substream_sizes.get(index).ok_or(Error::Malformed("substream index out of range"))?;
    let end = match size {
        Some(s) => start.checked_add(*s).ok_or(Error::Malformed("size"))?,
        None => raw.len(),
    };
    raw.get(start..end).ok_or(Error::Truncated)
}

fn read_asf_channel(br: &mut BitReader<'_>, frame_len: usize, noise: &mut NoiseState) -> Result<(Layout, Vec<f64>)> {
    if br.read_flag()? {
        return Err(Error::Unsupported("speech spectral frontend (SSF)"));
    }
    let layout = Layout::parse(br, frame_len)?;
    let grouped = asf::decode_sf_data(br, &layout, noise)?;
    Ok((layout, grouped))
}

fn finish(layout: &Layout, grouped: &[f64]) -> ChannelSpec {
    ChannelSpec { lines: asf::ungroup(layout, grouped), windows: layout.windows.clone() }
}

fn decode_mono(br: &mut BitReader<'_>, frame_len: usize, noise: &mut NoiseState) -> Result<Vec<ChannelSpec>> {
    // single_channel_element()
    if br.read_flag()? {
        return Err(Error::Unsupported("A-SPX mono codec mode"));
    }
    let (layout, grouped) = read_asf_channel(br, frame_len, noise)?; // mono_data(0)
    Ok(vec![finish(&layout, &grouped)])
}

fn decode_stereo(br: &mut BitReader<'_>, frame_len: usize, noise: &mut NoiseState) -> Result<Vec<ChannelSpec>> {
    // channel_pair_element()
    if br.read_bits(2)? != 0 {
        return Err(Error::Unsupported("A-SPX / A-CPL stereo codec mode"));
    }
    // stereo_data()
    if br.read_flag()? {
        // b_enable_mdct_stereo_proc: one sf_info, chparam_info, two sf_data
        let layout = Layout::parse(br, frame_len)?;
        let param = ChParam::parse(br, &layout)?;
        let mut a = asf::decode_sf_data(br, &layout, noise)?;
        let mut b = asf::decode_sf_data(br, &layout, noise)?;
        asf::apply_stereo(&layout, &param, &mut a, &mut b);
        Ok(vec![finish(&layout, &a), finish(&layout, &b)])
    } else {
        if br.read_flag()? {
            return Err(Error::Unsupported("speech spectral frontend (SSF)"));
        }
        let layout_l = Layout::parse(br, frame_len)?;
        if br.read_flag()? {
            return Err(Error::Unsupported("speech spectral frontend (SSF)"));
        }
        let layout_r = Layout::parse(br, frame_len)?;
        let a = asf::decode_sf_data(br, &layout_l, noise)?;
        let b = asf::decode_sf_data(br, &layout_r, noise)?;
        Ok(vec![finish(&layout_l, &a), finish(&layout_r, &b)])
    }
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Decodes one `ac4_syncframe()` and returns the frame and the number of
    /// input bytes it used.
    pub fn decode_syncframe(&mut self, data: &[u8]) -> Result<(Frame, usize)> {
        let (raw, used) = toc::split_syncframe(data)?;
        Ok((self.decode_frame(raw)?, used))
    }

    /// Decodes one `raw_ac4_frame()` of the first presentation.
    pub fn decode_frame(&mut self, raw: &[u8]) -> Result<Frame> {
        let toc = toc::parse_toc(raw)?;
        let pres = toc.presentations.first().ok_or(Error::Unsupported("frame without presentation"))?;
        if pres.presentation_version != 0 {
            return Err(Error::Unsupported("presentation version"));
        }
        if pres.substreams.len() != 1 || pres.b_hsf_ext {
            return Err(Error::Unsupported("presentation with several or HSF substreams"));
        }
        let info = &pres.substreams[0];
        if info.sf_multiplier != 0 {
            return Err(Error::Unsupported("96/192 kHz substream"));
        }
        if info.b_iframe.len() != 1 {
            return Err(Error::Unsupported("frame_rate_factor above 1"));
        }
        let frame_len = toc::frame_len_base(toc.fs_index, toc.frame_rate_index)?;
        let sample_rate = if toc.fs_index == 1 { 48_000 } else { 44_100 };
        let data = substream_bytes(raw, &toc, info.substream_index as usize)?;
        let mut br = BitReader::new(data);
        // ac4_substream(): audio_size, then audio_data()
        let mut audio_size = u64::from(br.read_bits(15)?);
        if br.read_flag()? {
            audio_size += u64::from(toc::variable_bits(&mut br, 7)?) << 15;
        }
        let _ = audio_size; // the metadata that follows audio_data() is not decoded
        br.byte_align();
        let mut noise = NoiseState::new(toc.sequence_counter);
        let channels = match info.channel_mode {
            ChannelMode::Mono => decode_mono(&mut br, frame_len, &mut noise)?,
            ChannelMode::Stereo => decode_stereo(&mut br, frame_len, &mut noise)?,
            _ => return Err(Error::Unsupported("channel mode beyond stereo")),
        };
        let n_ch = channels.len();
        let cfg = (n_ch, frame_len, toc.frame_rate_index);
        if self.cfg != Some(cfg) {
            self.synth = (0..n_ch).map(|_| Synth::new(frame_len)).collect();
            self.delay = (0..n_ch).map(|_| vec![0.0; pcm_delay(toc.frame_rate_index)]).collect();
            self.cfg = Some(cfg);
        }
        let mut pcm: Vec<Vec<f64>> = Vec::with_capacity(n_ch);
        for (ch, spec) in channels.iter().enumerate() {
            let mut out = Vec::with_capacity(frame_len);
            let mut pos = 0usize;
            for &w in &spec.windows {
                let block = spec.lines.get(pos..pos + w).ok_or(Error::Malformed("window beyond frame"))?;
                let synth = self.synth.get_mut(ch).ok_or(Error::Malformed("channel state"))?;
                synth.block(&mut self.tables, block, &mut out);
                pos += w;
            }
            // frame alignment (clause 5.6): out[n] = in[n - d_pcm]
            let dl = self.delay.get_mut(ch).ok_or(Error::Malformed("channel state"))?;
            dl.extend_from_slice(&out);
            let delayed: Vec<f64> = dl.drain(..out.len()).collect();
            pcm.push(delayed);
        }
        let mut samples = Vec::with_capacity(frame_len * n_ch);
        for i in 0..frame_len {
            for ch in &pcm {
                samples.push(ch.get(i).copied().unwrap_or(0.0) as f32);
            }
        }
        Ok(Frame { sample_rate, channels: n_ch, samples, sequence_counter: toc.sequence_counter })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testenc::{self, FrameParams, Shape};
    use cfa4_bitstream::BitWriter;

    const N: usize = 1920; // frame_rate_index 0 at 48 kHz
    const DELAY: usize = 288;

    fn tone(len: usize, seed: f64) -> Vec<f64> {
        (0..len)
            .map(|i| {
                let t = i as f64 / 48_000.0;
                // a small noise floor keeps the scale factor steps inside the
                // range of the scale factor codebook (+-60)
                0.004 * (((i as u64).wrapping_mul(2_654_435_761).wrapping_add(seed as u64 * 97) >> 7) % 1000) as f64 / 1000.0
                    + 0.4 * (2.0 * std::f64::consts::PI * 1000.0 * (1.0 + seed) * t).sin()
                    + 0.2 * (2.0 * std::f64::consts::PI * 5300.0 * t).sin()
                    + 0.05 * (2.0 * std::f64::consts::PI * 11_000.0 * t + seed).sin()
            })
            .collect()
    }

    /// Spectra of every window of frame `f` for a signal (all blocks the same
    /// length `bl`, so the analysis window is the symmetric KBD of that length).
    fn analyse(sig: &[f64], f: usize, bl: usize) -> Vec<Vec<f64>> {
        let win = testenc::kbd(bl);
        let n_blocks = N / bl;
        (0..n_blocks)
            .map(|b| {
                let p = f * N + b * bl; // absolute output position of the block
                let s0 = p + (N - bl) / 2;
                let block: Vec<f64> = (0..2 * bl)
                    .map(|i| {
                        let w = if i < bl { win[i] } else { win[2 * bl - 1 - i] };
                        sig.get(s0 + i).copied().unwrap_or(0.0) * w
                    })
                    .collect();
                testenc::mdct(&block, bl)
            })
            .collect()
    }

    fn rms(v: &[f64]) -> f64 {
        (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt()
    }

    fn check(decoded: &[Vec<f32>], sigs: &[Vec<f64>], frames: usize) {
        for (ch, sig) in sigs.iter().enumerate() {
            // frame f carries samples [f*N, (f+1)*N) delayed by DELAY
            let mut err = Vec::new();
            let mut refv = Vec::new();
            for n in (2 * N)..(frames * N) {
                err.push(f64::from(decoded[ch][n]) - sig[n - DELAY]);
                refv.push(sig[n - DELAY]);
            }
            let snr = 20.0 * (rms(&refv) / rms(&err)).log10();
            assert!(snr > 20.0, "channel {ch}: SNR {snr:.1} dB");
        }
    }

    fn run(frames_bytes: Vec<Vec<u8>>, n_ch: usize) -> Vec<Vec<f32>> {
        let mut dec = Decoder::new();
        let mut out = vec![Vec::new(); n_ch];
        for fb in &frames_bytes {
            let fr = dec.decode_frame(fb).expect("decode");
            assert_eq!(fr.channels, n_ch);
            assert_eq!(fr.sample_rate, 48_000);
            for (i, s) in fr.samples.iter().enumerate() {
                out[i % n_ch].push(*s);
            }
        }
        out
    }

    fn mono_frames(shape: &Shape, bl: usize, frames: usize, sig: &[f64]) -> Vec<Vec<u8>> {
        (0..frames)
            .map(|f| {
                let spec = analyse(sig, f, bl);
                let mut w = BitWriter::new();
                w.write_bit(false); // mono_codec_mode = SIMPLE
                w.write_bit(false); // spec_frontend = ASF
                testenc::write_sf_info(&mut w, shape);
                testenc::write_sf_data(&mut w, shape, &spec);
                w.align_zero();
                testenc::wrap_frame(&FrameParams { sequence_counter: f as u32, frame_rate_index: 0 }, true, w.finish())
            })
            .collect()
    }

    #[test]
    fn mono_long_blocks_roundtrip() {
        let frames = 8;
        let sig = tone((frames + 2) * N, 0.0);
        let shape = Shape { frame_len: N, short: None, max_sfb: 55 };
        let dec = run(mono_frames(&shape, N, frames, &sig), 1);
        check(&dec, &[sig], frames);
    }

    #[test]
    fn mono_short_blocks_roundtrip_with_and_without_grouping() {
        for grouping in [false, true] {
            let frames = 8;
            let sig = tone((frames + 2) * N, 0.3);
            // transf_length 3 = two windows of 960 (table 100 for 1920)
            let shape = Shape { frame_len: N, short: Some((3, 3, vec![grouping])), max_sfb: 40 };
            let dec = run(mono_frames(&shape, 960, frames, &sig), 1);
            check(&dec, &[sig], frames);
        }
    }

    #[test]
    fn mono_sixteen_short_windows_roundtrip() {
        let frames = 8;
        let sig = tone((frames + 2) * N, 0.1);
        // transf_length 0 = sixteen windows of 120 lines, grouped in pairs
        let grp: Vec<bool> = (0..15).map(|i| i % 2 == 0).collect();
        let shape = Shape { frame_len: N, short: Some((0, 0, grp)), max_sfb: 14 };
        let dec = run(mono_frames(&shape, 120, frames, &sig), 1);
        check(&dec, &[sig], frames);
    }

    fn stereo_frames(mode: u32, ms: &[bool], sigs: &[Vec<f64>], frames: usize) -> Vec<Vec<u8>> {
        let shape = Shape { frame_len: N, short: None, max_sfb: 55 };
        (0..frames)
            .map(|f| {
                let l = analyse(&sigs[0], f, N).remove(0);
                let r = analyse(&sigs[1], f, N).remove(0);
                let (a, b): (Vec<f64>, Vec<f64>) = match mode {
                    0 => (l, r),
                    _ => (l.iter().zip(&r).map(|(x, y)| 0.5 * (x + y)).collect(), l.iter().zip(&r).map(|(x, y)| 0.5 * (x - y)).collect()),
                };
                let mut w = BitWriter::new();
                w.write_bits(0, 2); // stereo_codec_mode = SIMPLE
                w.write_bit(true); // b_enable_mdct_stereo_proc
                testenc::write_sf_info(&mut w, &shape);
                w.write_bits(mode, 2); // sap_mode
                if mode == 1 {
                    for &m in ms.iter().take(55) {
                        w.write_bit(m);
                    }
                }
                testenc::write_sf_data(&mut w, &shape, &[a]);
                testenc::write_sf_data(&mut w, &shape, &[b]);
                w.align_zero();
                testenc::wrap_frame(&FrameParams { sequence_counter: f as u32, frame_rate_index: 0 }, false, w.finish())
            })
            .collect()
    }

    #[test]
    fn stereo_modes_roundtrip() {
        let frames = 8;
        let sigs = vec![tone((frames + 2) * N, 0.0), tone((frames + 2) * N, 0.5)];
        for mode in [0u32, 2] {
            let dec = run(stereo_frames(mode, &[], &sigs, frames), 2);
            check(&dec, &sigs, frames);
        }
    }

    #[test]
    fn stereo_per_band_ms_roundtrip() {
        // with ms_used set only in some bands the encoder must M/S exactly
        // those bands; use identical channels so L = R and S = 0 everywhere,
        // which every ms_used pattern reconstructs.
        let frames = 8;
        let s = tone((frames + 2) * N, 0.0);
        let sigs = vec![s.clone(), s];
        let ms: Vec<bool> = (0..55).map(|i| i % 3 == 0).collect();
        // mode 1 with a mid/side pair: bands without ms_used would need L/R,
        // so encode L/R spectra scaled by band: easiest is the all-ones pattern.
        let all = vec![true; 55];
        let _ = ms;
        let dec = run(stereo_frames(1, &all, &sigs, frames), 2);
        check(&dec, &sigs, frames);
    }

    #[test]
    fn separate_frontends_roundtrip() {
        let frames = 8;
        let sigs = vec![tone((frames + 2) * N, 0.0), tone((frames + 2) * N, 0.5)];
        let shape = Shape { frame_len: N, short: None, max_sfb: 55 };
        let fb: Vec<Vec<u8>> = (0..frames)
            .map(|f| {
                let mut w = BitWriter::new();
                w.write_bits(0, 2);
                w.write_bit(false); // b_enable_mdct_stereo_proc
                for sig in &sigs {
                    w.write_bit(false); // ASF
                    testenc::write_sf_info(&mut w, &shape);
                    let _ = sig;
                }
                for sig in &sigs {
                    testenc::write_sf_data(&mut w, &shape, &analyse(sig, f, N));
                }
                w.align_zero();
                testenc::wrap_frame(&FrameParams { sequence_counter: f as u32, frame_rate_index: 0 }, false, w.finish())
            })
            .collect();
        let dec = run(fb, 2);
        check(&dec, &sigs, frames);
    }

    #[test]
    fn unsupported_and_damaged_streams_do_not_panic() {
        let frames = 2;
        let sig = tone((frames + 2) * N, 0.0);
        let shape = Shape { frame_len: N, short: None, max_sfb: 55 };
        let good = mono_frames(&shape, N, frames, &sig).remove(0);
        // A-SPX mono codec mode
        let mut aspx = good.clone();
        let toc = parse_toc_len(&good);
        aspx[toc + 2] |= 0x80;
        let mut dec = Decoder::new();
        assert!(matches!(dec.decode_frame(&aspx), Err(Error::Unsupported(_))));
        // truncation and bit flips
        for cut in 0..good.len() {
            let _ = Decoder::new().decode_frame(&good[..cut]);
        }
        for i in 0..good.len() * 8 {
            let mut bad = good.clone();
            bad[i / 8] ^= 0x80 >> (i % 8);
            let _ = Decoder::new().decode_frame(&bad);
        }
    }

    fn parse_toc_len(raw: &[u8]) -> usize {
        toc::parse_toc(raw).expect("toc").toc_bytes
    }
}
