// SPDX-License-Identifier: GPL-3.0-or-later
//! Test-only AC-4 writer for SIMPLE mono/stereo ASF frames. It mirrors the
//! syntax of ETSI TS 103 190-1 clause 4.2 and is used to check the decoder
//! end to end; it is not a general encoder.

use crate::asf::sfb_offsets;
use crate::tables;
use cfa4_bitstream::BitWriter;
use std::f64::consts::PI;

pub(crate) fn kbd(n: usize) -> Vec<f64> {
    // same definition as the decoder, recomputed independently
    fn i0(x: f64) -> f64 {
        let mut s = 1.0;
        let mut t = 1.0;
        for k in 1..100 {
            t *= (x / 2.0) * (x / 2.0) / (k * k) as f64;
            s += t;
        }
        s
    }
    let alpha = match n {
        2048 | 1920 | 1536 => 3.0,
        1024 | 960 | 768 => 4.0,
        512 | 480 | 384 => 4.5,
        256 | 240 | 192 => 5.0,
        _ => 6.0,
    };
    let w: Vec<f64> = (0..=n)
        .map(|p| {
            let t = 2.0 * p as f64 / n as f64 - 1.0;
            i0(PI * alpha * (1.0 - t * t).max(0.0).sqrt()) / i0(PI * alpha)
        })
        .collect();
    let total: f64 = w.iter().sum();
    let mut acc = 0.0;
    (0..n)
        .map(|i| {
            acc += w[i];
            (acc / total).sqrt()
        })
        .collect()
}

/// Unscaled forward MDCT of a windowed `2n` block.
pub(crate) fn mdct(block: &[f64], n: usize) -> Vec<f64> {
    let cos: Vec<f64> = (0..8 * n).map(|i| (PI * i as f64 / (4.0 * n as f64)).cos()).collect();
    (0..n)
        .map(|k| {
            (0..2 * n)
                .map(|i| {
                    let m = ((2 * i + 1 + n) * (2 * k + 1)) % (8 * n);
                    block[i] * cos[m]
                })
                .sum()
        })
        .collect()
}

fn put_cw(w: &mut BitWriter, len: &[u8], cw: &[u32], sym: usize) {
    w.write_bits(cw[sym], u32::from(len[sym]));
}

/// Layout description for the writer: window lengths and grouping.
pub(crate) struct Shape {
    pub frame_len: usize,
    /// `None` = long frame, else `(tl0, tl1, grouping bits)`.
    pub short: Option<(u32, u32, Vec<bool>)>,
    pub max_sfb: usize,
}

fn msfb_bits(len: usize) -> u32 {
    match len {
        256 | 240 | 192 => 5,
        128 | 120 | 96 => 4,
        _ => 6,
    }
}

/// Window lengths for a shape (frame_len_base >= 1536, equal transform lengths).
pub(crate) fn windows(s: &Shape) -> Vec<usize> {
    match &s.short {
        None => vec![s.frame_len],
        Some((tl0, _, _)) => {
            let n = 2usize << (3 - tl0);
            vec![s.frame_len >> (4 - tl0); n]
        }
    }
}

pub(crate) fn write_sf_info(w: &mut BitWriter, s: &Shape) {
    match &s.short {
        None => {
            w.write_bit(true);
            w.write_bits(s.max_sfb as u32, msfb_bits(s.frame_len));
        }
        Some((tl0, tl1, grp)) => {
            w.write_bit(false);
            w.write_bits(*tl0, 2);
            w.write_bits(*tl1, 2);
            let len = s.frame_len >> (4 - tl0);
            w.write_bits(s.max_sfb as u32, msfb_bits(len));
            for &g in grp {
                w.write_bit(g);
            }
        }
    }
}

/// Groups as (first window, number of windows).
pub(crate) fn groups(s: &Shape) -> Vec<(usize, usize)> {
    let n = windows(s).len();
    let mut out = vec![(0usize, 1usize)];
    if let Some((_, _, grp)) = &s.short {
        for i in 0..n - 1 {
            if grp[i] {
                if let Some(l) = out.last_mut() {
                    l.1 += 1;
                }
            } else {
                out.push((i + 1, 1));
            }
        }
    }
    out
}

/// Writes `sf_data()` for the per-window spectra `spec[w][line]`.
pub(crate) fn write_sf_data(w: &mut BitWriter, s: &Shape, spec: &[Vec<f64>]) {
    let wins = windows(s);
    let len = wins[0];
    let off = sfb_offsets(len).expect("band table");
    let grps = groups(s);
    let n_sect_bits = if s.short.as_ref().is_some_and(|(t, _, _)| *t <= 2) { 3 } else { 5 };
    let esc = (1u32 << n_sect_bits) - 1;
    // asf_section_data(): one codebook-11 section per group
    for _ in &grps {
        let mut left = s.max_sfb;
        w.write_bits(11, 4);
        // sect_len = 1 + increments
        let mut rem = left - 1;
        while rem >= esc as usize {
            w.write_bits(esc, n_sect_bits);
            rem -= esc as usize;
        }
        w.write_bits(rem as u32, n_sect_bits);
        left = 0;
        let _ = left;
    }
    // quantise, per group in bitstream order
    let mut sfs: Vec<Vec<Option<i32>>> = Vec::new();
    let mut quant: Vec<i32> = Vec::new();
    let mut prev_sent: Option<i32> = None;
    for &(first, nw) in &grps {
        let mut gs = Vec::new();
        for sfb in 0..s.max_sfb {
            let mut maxabs = 0.0f64;
            for win in first..first + nw {
                for l in off[sfb] as usize..off[sfb + 1] as usize {
                    maxabs = maxabs.max(spec[win][l].abs());
                }
            }
            if maxabs == 0.0 {
                gs.push(None);
                quant.extend(std::iter::repeat_n(0, nw * (off[sfb + 1] - off[sfb]) as usize));
                continue;
            }
            let g = maxabs / 15f64.powf(4.0 / 3.0);
            let mut sf = ((4.0 * g.log2()).ceil() as i32 + 100).clamp(0, 255);
            if let Some(p) = prev_sent {
                // keep the delta inside the scale factor codebook range
                sf = sf.clamp(p - 60, p + 60);
            }
            let gain = (0.25 * f64::from(sf - 100)).exp2();
            let mut any = false;
            for win in first..first + nw {
                for l in off[sfb] as usize..off[sfb + 1] as usize {
                    let q = (spec[win][l].abs() / gain).powf(0.75).round() as i32;
                    let q = q.min(15);
                    any |= q != 0;
                    quant.push(if spec[win][l] < 0.0 { -q } else { q });
                }
            }
            if any {
                prev_sent = Some(sf);
            }
            gs.push(if any { Some(sf) } else { None });
        }
        sfs.push(gs);
    }
    // asf_spectral_data(): pairs with codebook 11
    for pair in quant.chunks(2) {
        let (a, b) = (pair[0], pair[1]);
        let sym = (a.unsigned_abs() * 17 + b.unsigned_abs()) as usize;
        put_cw(w, &tables::HCB_11_LEN, &tables::HCB_11_CW, sym);
        if a != 0 {
            w.write_bit(a < 0);
        }
        if b != 0 {
            w.write_bit(b < 0);
        }
    }
    // asf_scalefac_data()
    let mut first = true;
    let mut prev = 0i32;
    let mut reference_written = false;
    let flat: Vec<i32> = sfs.iter().flatten().flatten().copied().collect();
    w.write_bits(flat.first().copied().unwrap_or(100) as u32, 8);
    for sf in flat {
        if first {
            first = false;
            prev = sf;
            reference_written = true;
            continue;
        }
        let d = sf - prev + 60;
        assert!((0..=120).contains(&d), "scale factor step too large");
        put_cw(w, &tables::HCB_SCALEFAC_LEN, &tables::HCB_SCALEFAC_CW, d as usize);
        prev = sf;
    }
    let _ = reference_written;
    // asf_snf_data(): none
    w.write_bit(false);
}

pub(crate) struct FrameParams {
    pub sequence_counter: u32,
    pub frame_rate_index: u32,
}

/// Wraps audio_data bytes into a `raw_ac4_frame()` for a single substream.
pub(crate) fn wrap_frame(p: &FrameParams, mono: bool, audio: Vec<u8>) -> Vec<u8> {
    let mut sub = BitWriter::new();
    sub.write_bits(audio.len() as u32, 15);
    sub.write_bit(false);
    let mut sub_bytes = sub.finish();
    sub_bytes.extend_from_slice(&audio);
    let mut t = BitWriter::new();
    t.write_bits(1, 2); // bitstream_version
    t.write_bits(p.sequence_counter, 10);
    t.write_bit(false); // b_wait_frames
    t.write_bit(true); // fs_index = 48 kHz
    t.write_bits(p.frame_rate_index, 4);
    t.write_bit(true); // b_iframe_global
    t.write_bit(true); // b_single_presentation
    t.write_bit(false); // b_payload_base
    // ac4_presentation_info()
    t.write_bit(true); // b_single_substream
    t.write_bit(false); // presentation_version
    t.write_bits(0, 3); // md_compat
    t.write_bit(false); // b_belongs_to_presentation_id
    t.write_bit(false); // frame_rate_multiply_info: b_multiplier (index 0)
    t.write_bits(0, 2); // emdf_version
    t.write_bits(0, 3); // key_id
    t.write_bit(false); // b_emdf_payloads_substream_info
    t.write_bits(0, 4); // emdf_reserved
    // ac4_substream_info()
    if mono {
        t.write_bit(false);
    } else {
        t.write_bits(0b10, 2);
    }
    t.write_bit(false); // b_sf_multiplier
    t.write_bit(false); // b_bitrate_info
    t.write_bit(false); // b_content_type
    t.write_bit(true); // b_iframe
    t.write_bits(0, 2); // substream_index
    t.write_bit(false); // b_pre_virtualized
    t.write_bit(false); // b_add_emdf_substreams
    // substream_index_table()
    t.write_bits(1, 2);
    t.write_bit(true);
    let size = sub_bytes.len();
    t.write_bit(size >= 1024); // b_more_bits
    t.write_bits((size & 1023) as u32, 10);
    if size >= 1024 {
        // variable_bits(2) of size >> 10, encoded as in clause 4.2.2
        let v = (size >> 10) as u32;
        if v < 4 {
            t.write_bits(v, 2);
            t.write_bit(false);
        } else {
            let tmp = v - 4;
            t.write_bits(tmp >> 2, 2);
            t.write_bit(true);
            t.write_bits(tmp & 3, 2);
            t.write_bit(false);
        }
    }
    t.align_zero();
    let mut out = t.finish();
    out.extend_from_slice(&sub_bytes);
    out
}
