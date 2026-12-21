// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio spectral frontend (ETSI TS 103 190-1 clauses 4.2.8 and 5.1): transform
//! layout, section data, Huffman spectral data, scale factors, spectral noise
//! fill and spectral ungrouping, plus the stereo audio processing of clause 5.3.

use crate::error::{Error, Result};
use crate::huffman::{self, spec_book};
use crate::tables;
use cfa4_bitstream::BitReader;

/// Scale factor band offsets (annex B, 44.1/48 kHz base lengths) or `None`.
pub(crate) fn sfb_offsets(len: usize) -> Option<&'static [u16]> {
    Some(match len {
        2048 => &tables::SFB_OFFSET_2048,
        1920 => &tables::SFB_OFFSET_1920,
        1536 => &tables::SFB_OFFSET_1536,
        1024 => &tables::SFB_OFFSET_1024,
        960 => &tables::SFB_OFFSET_960,
        768 => &tables::SFB_OFFSET_768,
        512 => &tables::SFB_OFFSET_512,
        480 => &tables::SFB_OFFSET_480,
        384 => &tables::SFB_OFFSET_384,
        256 => &tables::SFB_OFFSET_256,
        240 => &tables::SFB_OFFSET_240,
        192 => &tables::SFB_OFFSET_192,
        128 => &tables::SFB_OFFSET_128,
        120 => &tables::SFB_OFFSET_120,
        96 => &tables::SFB_OFFSET_96,
        _ => return None,
    })
}

/// Bits of `max_sfb[i]` for a transform length (table 106, 44.1/48 kHz).
fn n_msfb_bits(len: usize) -> u32 {
    match len {
        256 | 240 | 192 => 5,
        128 | 120 | 96 => 4,
        _ => 6,
    }
}

/// Transform length for a `transf_length` index (tables 100 and 103).
fn transform_len(frame_len_base: usize, idx: u32) -> Result<usize> {
    let shift = if frame_len_base >= 1536 {
        4i32 - idx as i32
    } else if frame_len_base >= 768 {
        3 - idx as i32
    } else {
        2 - idx as i32
    };
    if shift < 0 {
        return Err(Error::Malformed("invalid transf_length"));
    }
    Ok(frame_len_base >> shift)
}

/// One window group.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    /// `transf_length` index of the group (4 for a long frame).
    pub tl_idx: u32,
    pub num_win: usize,
    pub first_win: usize,
    pub max_sfb: usize,
    pub sfb_off: &'static [u16],
    /// Offset of the group's first line in bitstream (grouped) order.
    pub line_start: usize,
}

/// Time/frequency layout of one frame derived from `sf_info()`.
#[derive(Debug, Clone)]
pub(crate) struct Layout {
    pub frame_len: usize,
    /// Transform length of every window, in time order.
    pub windows: Vec<usize>,
    pub groups: Vec<Group>,
}

impl Layout {
    /// Parses `asf_transform_info()` and `asf_psy_info()` (side-limited and
    /// dual max_sfb variants are not used by the supported elements).
    pub(crate) fn parse(br: &mut BitReader<'_>, frame_len_base: usize) -> Result<Layout> {
        // asf_transform_info()
        let b_long;
        let mut tl = [0u32; 2];
        if frame_len_base >= 1536 {
            b_long = br.read_flag()?;
            if !b_long {
                tl[0] = br.read_bits(2)?;
                tl[1] = br.read_bits(2)?;
            }
        } else {
            tl[0] = br.read_bits(2)?;
            tl[1] = tl[0];
            b_long = false;
        }
        let different = frame_len_base >= 1536 && !b_long && tl[0] != tl[1];
        // asf_psy_info()
        let len0 = if b_long { frame_len_base } else { transform_len(frame_len_base, tl[0])? };
        let len1 = if b_long { frame_len_base } else { transform_len(frame_len_base, tl[1])? };
        let mut max_sfb = [0usize; 2];
        max_sfb[0] = br.read_bits(n_msfb_bits(len0))? as usize;
        if different {
            max_sfb[1] = br.read_bits(n_msfb_bits(len1))? as usize;
        } else {
            max_sfb[1] = max_sfb[0];
        }
        let n_grp_bits = if b_long {
            0
        } else if frame_len_base >= 1536 {
            const T109: [[u32; 4]; 4] = [[15, 10, 8, 7], [10, 7, 4, 3], [8, 4, 3, 1], [7, 3, 1, 1]];
            T109[tl[0] as usize][tl[1] as usize]
        } else if frame_len_base >= 768 {
            [7, 3, 1, 0][tl[0] as usize]
        } else {
            match tl[0] {
                0 => 3,
                1 => 1,
                2 => 0,
                _ => return Err(Error::Malformed("invalid transf_length")),
            }
        };
        let mut grouping = [false; 32];
        for g in grouping.iter_mut().take(n_grp_bits as usize) {
            *g = br.read_flag()?;
        }
        // window layout
        let mut windows: Vec<usize> = Vec::new();
        let mut num_windows_0 = 0usize;
        if b_long {
            windows.push(frame_len_base);
        } else if frame_len_base >= 1536 {
            num_windows_0 = 1usize << (3 - tl[0]);
            let num_windows_1 = 1usize << (3 - tl[1]);
            windows.extend(std::iter::repeat_n(len0, num_windows_0));
            windows.extend(std::iter::repeat_n(len1, num_windows_1));
        } else {
            let n = n_grp_bits as usize + 1;
            windows.extend(std::iter::repeat_n(len0, n));
        }
        let num_windows = windows.len();
        if windows.iter().sum::<usize>() != frame_len_base {
            return Err(Error::Malformed("transform layout does not fill the frame"));
        }
        // grouping (pseudocode 3)
        if different {
            let mut i = n_grp_bits as usize;
            while i >= num_windows_0 && i > 0 {
                grouping[i] = grouping[i - 1];
                i -= 1;
            }
            grouping[num_windows_0 - 1] = false;
        }
        let mut window_to_group = vec![0usize; num_windows];
        let mut num_groups = 1usize;
        for i in 0..num_windows.saturating_sub(1) {
            if !grouping[i] {
                num_groups += 1;
            }
            window_to_group[i + 1] = num_groups - 1;
        }
        let mut groups = Vec::with_capacity(num_groups);
        let mut line_start = 0usize;
        for g in 0..num_groups {
            let first_win = window_to_group.iter().position(|&x| x == g).ok_or(Error::Malformed("empty window group"))?;
            let num_win = window_to_group.iter().filter(|&&x| x == g).count();
            let len = *windows.get(first_win).ok_or(Error::Malformed("window index"))?;
            let tl_idx = if b_long {
                4
            } else if first_win < num_windows_0 || frame_len_base < 1536 {
                tl[0]
            } else {
                tl[1]
            };
            let in_second_half = different && first_win >= num_windows_0;
            let gmax = if in_second_half { max_sfb[1] } else { max_sfb[0] };
            let sfb_off = sfb_offsets(len).ok_or(Error::Unsupported("transform length without band table"))?;
            if gmax > sfb_off.len() - 1 {
                return Err(Error::Malformed("max_sfb exceeds the number of bands"));
            }
            groups.push(Group { tl_idx, num_win, first_win, max_sfb: gmax, sfb_off, line_start });
            line_start += sfb_off[gmax] as usize * num_win;
        }
        Ok(Layout { frame_len: frame_len_base, windows, groups })
    }
}

/// State of the spectral noise fill random generator (clause 5.1.4.2).
pub(crate) struct NoiseState {
    offset_a: u32,
    offset_b: u32,
    state_idx: u32,
    current_idx: u32,
}

impl NoiseState {
    /// `ResetRandGenStateSnf` (pseudocode 24).
    pub(crate) fn new(sequence_counter: u32) -> NoiseState {
        let start = 255 * (sequence_counter % 256);
        let offset_a = start % 255;
        let offset_b = (start / 255) % 256;
        let mut state_idx = (offset_a + 1) * ((offset_a + 2) + 2 * offset_b) / 2 + 255 * offset_b * (255 + offset_b) / 2;
        if start % 130_560 >= 65_280 {
            state_idx += 128;
        }
        let current_idx = offset_a * (offset_a + 1) / 2 + offset_b * 32_386;
        NoiseState { offset_a, offset_b, state_idx: state_idx % 256, current_idx: current_idx % 256 }
    }

    /// `GetRandomNoiseValue` (clause 5.2.8.3). The specification text updates
    /// `uiStateIdx` with the no-op `uiStateIdx = uiStateIdx++`; it is read as an
    /// increment by one, like `uiCurrentIdx` at the wrap of `uiOffsetA`.
    fn next(&mut self) -> f64 {
        let r1 = tables::RANDOM_NOISE_TABLE[(self.current_idx % 256) as usize];
        let r2 = tables::RANDOM_NOISE_TABLE[(self.state_idx % 256) as usize];
        let res = r1 + r2;
        self.offset_a += 1;
        self.state_idx = (self.state_idx + 1) % 256;
        if self.offset_a == 255 {
            self.current_idx = (self.current_idx + 1) % 256;
            self.offset_b += 1;
            self.offset_a = 0;
        }
        self.current_idx = (self.current_idx + self.offset_a) % 256;
        self.state_idx = (self.state_idx + self.offset_b + self.offset_a) % 256;
        res
    }
}

const MAX_QUANT: i32 = 8191;

/// Parses `sf_data()` for the ASF and returns the scaled, noise-filled
/// spectrum in bitstream (grouped) order.
pub(crate) fn decode_sf_data(br: &mut BitReader<'_>, layout: &Layout, noise: &mut NoiseState) -> Result<Vec<f64>> {
    let n_groups = layout.groups.len();
    // asf_section_data()
    let mut sfb_cb: Vec<Vec<u8>> = Vec::with_capacity(n_groups);
    let mut sections: Vec<Vec<(u8, usize, usize)>> = Vec::with_capacity(n_groups);
    for grp in &layout.groups {
        let (esc, nbits) = if grp.tl_idx <= 2 { (7u32, 3u32) } else { (31u32, 5u32) };
        let mut cbs = vec![0u8; grp.max_sfb];
        let mut secs: Vec<(u8, usize, usize)> = Vec::new();
        let mut k = 0usize;
        while k < grp.max_sfb {
            let cb = br.read_bits(4)? as u8;
            if cb > 11 {
                return Err(Error::Malformed("invalid section codebook"));
            }
            let mut sect_len = 1usize;
            loop {
                let incr = br.read_bits(nbits)?;
                if incr == esc {
                    sect_len += esc as usize;
                } else {
                    sect_len += incr as usize;
                    break;
                }
            }
            let end = k + sect_len;
            if end > grp.max_sfb {
                return Err(Error::Malformed("section exceeds max_sfb"));
            }
            for c in cbs.iter_mut().take(end).skip(k) {
                *c = cb;
            }
            secs.push((cb, k, end));
            k = end;
        }
        sfb_cb.push(cbs);
        sections.push(secs);
    }
    // asf_spectral_data()
    let mut quant = vec![0i32; layout.frame_len];
    let mut max_idx: Vec<Vec<i32>> = layout.groups.iter().map(|g| vec![0; g.max_sfb]).collect();
    for (g, grp) in layout.groups.iter().enumerate() {
        for &(cb, s_start, s_end) in &sections[g] {
            if cb == 0 {
                continue;
            }
            let sb = spec_book(cb).ok_or(Error::Malformed("invalid codebook"))?;
            let start_line = grp.line_start + grp.sfb_off[s_start] as usize * grp.num_win;
            let end_line = grp.line_start + grp.sfb_off[s_end] as usize * grp.num_win;
            let mut k = start_line;
            while k < end_line {
                if k + sb.dim > end_line {
                    return Err(Error::Malformed("codeword crosses a section boundary"));
                }
                let mut idx = sb.book.decode(br)? as i32;
                let mut vals = [0i32; 4];
                if sb.dim == 4 {
                    vals[0] = idx / sb.cb_mod3 - sb.cb_off;
                    idx -= (vals[0] + sb.cb_off) * sb.cb_mod3;
                    vals[1] = idx / sb.cb_mod2 - sb.cb_off;
                    idx -= (vals[1] + sb.cb_off) * sb.cb_mod2;
                    vals[2] = idx / sb.cb_mod - sb.cb_off;
                    idx -= (vals[2] + sb.cb_off) * sb.cb_mod;
                    vals[3] = idx - sb.cb_off;
                } else {
                    vals[0] = idx / sb.cb_mod - sb.cb_off;
                    idx -= (vals[0] + sb.cb_off) * sb.cb_mod;
                    vals[1] = idx - sb.cb_off;
                }
                if sb.unsigned {
                    for v in vals.iter_mut().take(sb.dim) {
                        if *v != 0 && br.read_flag()? {
                            *v = -*v;
                        }
                    }
                }
                if cb == 11 {
                    for v in vals.iter_mut().take(2) {
                        if v.abs() == 16 {
                            let mut n_ext = 0u32;
                            while br.read_flag()? {
                                n_ext += 1;
                                if n_ext > 9 {
                                    return Err(Error::Malformed("escape code too long"));
                                }
                            }
                            let ext = br.read_bits(n_ext + 4)? as i32;
                            let mag = (1i32 << (n_ext + 4)) + ext;
                            *v = if *v < 0 { -mag } else { mag };
                        }
                    }
                }
                for (j, &v) in vals.iter().enumerate().take(sb.dim) {
                    if v.abs() > MAX_QUANT {
                        return Err(Error::Malformed("quantized value out of range"));
                    }
                    if let Some(q) = quant.get_mut(k + j) {
                        *q = v;
                    }
                }
                k += sb.dim;
            }
            // max_quant_idx per band
            for sfb in s_start..s_end {
                let a = grp.line_start + grp.sfb_off[sfb] as usize * grp.num_win;
                let b = grp.line_start + grp.sfb_off[sfb + 1] as usize * grp.num_win;
                let m = quant.get(a..b).map_or(0, |s| s.iter().map(|v| v.abs()).max().unwrap_or(0));
                if let Some(slot) = max_idx.get_mut(g).and_then(|v| v.get_mut(sfb)) {
                    *slot = m;
                }
            }
        }
    }
    // asf_scalefac_data()
    let reference = br.read_bits(8)? as i32;
    let mut scale_factor = reference;
    let mut first_found = false;
    let mut gains: Vec<Vec<f64>> = layout.groups.iter().map(|g| vec![0.0; g.max_sfb]).collect();
    for (g, grp) in layout.groups.iter().enumerate() {
        for sfb in 0..grp.max_sfb {
            if sfb_cb[g][sfb] != 0 && max_idx[g][sfb] > 0 {
                if first_found {
                    let d = huffman::scalefac().decode(br)? as i32;
                    scale_factor += d - 60;
                } else {
                    first_found = true;
                }
                if !(0..=255).contains(&scale_factor) {
                    return Err(Error::Malformed("scale factor out of range"));
                }
                gains[g][sfb] = (0.25 * f64::from(scale_factor - 100)).exp2();
            }
        }
    }
    // asf_snf_data()
    let mut snf: Vec<Vec<Option<i32>>> = layout.groups.iter().map(|g| vec![None; g.max_sfb]).collect();
    if br.read_flag()? {
        for (g, grp) in layout.groups.iter().enumerate() {
            for sfb in 0..grp.max_sfb {
                if sfb_cb[g][sfb] == 0 || max_idx[g][sfb] == 0 {
                    snf[g][sfb] = Some(huffman::snf().decode(br)? as i32);
                }
            }
        }
        // `Some` marks "noise fill data present for this band".
    }
    let snf_present = snf.iter().any(|v| v.iter().any(Option::is_some));
    // quantization reconstruction and scaling (clause 5.1.3.2)
    let mut spec = vec![0.0f64; layout.frame_len];
    for (g, grp) in layout.groups.iter().enumerate() {
        for sfb in 0..grp.max_sfb {
            let a = grp.line_start + grp.sfb_off[sfb] as usize * grp.num_win;
            let b = grp.line_start + grp.sfb_off[sfb + 1] as usize * grp.num_win;
            let gain = gains[g][sfb];
            for k in a..b {
                let q = quant.get(k).copied().unwrap_or(0);
                if q != 0 {
                    let mag = f64::from(q.unsigned_abs()).powf(4.0 / 3.0);
                    if let Some(s) = spec.get_mut(k) {
                        *s = if q < 0 { -mag * gain } else { mag * gain };
                    }
                }
            }
        }
    }
    // spectral noise fill (clause 5.1.4.2)
    if snf_present {
        let mut previous_rms = -1000.0f64;
        'find: for grp in &layout.groups {
            for sfb in 0..grp.max_sfb {
                let a = grp.line_start + grp.sfb_off[sfb] as usize * grp.num_win;
                let b = grp.line_start + grp.sfb_off[sfb + 1] as usize * grp.num_win;
                let e: f64 = spec.get(a..b).map_or(0.0, |s| s.iter().map(|v| v * v).sum());
                if e > 0.0 {
                    previous_rms = (e / (b - a) as f64).log2();
                    break 'find;
                }
            }
        }
        for (g, grp) in layout.groups.iter().enumerate() {
            for sfb in 0..grp.max_sfb {
                let a = grp.line_start + grp.sfb_off[sfb] as usize * grp.num_win;
                let b = grp.line_start + grp.sfb_off[sfb + 1] as usize * grp.num_win;
                let e: f64 = spec.get(a..b).map_or(0.0, |s| s.iter().map(|v| v * v).sum());
                if e > 0.0 {
                    previous_rms = (e / (b - a) as f64).log2();
                } else if let Some(dpcm) = snf[g][sfb] {
                    let delta = dpcm - 17;
                    if delta != -17 {
                        let level = previous_rms + f64::from(delta);
                        previous_rms = level;
                        let amp = (0.5 * level).exp2();
                        for s in spec.iter_mut().take(b).skip(a) {
                            *s = noise.next() * amp;
                        }
                    }
                }
            }
        }
    }
    Ok(spec)
}

/// Spectral ungrouping (clause 5.1.5): returns the lines ordered by window and
/// ascending frequency inside each window.
pub(crate) fn ungroup(layout: &Layout, grouped: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0f64; layout.frame_len];
    let mut win_offset = Vec::with_capacity(layout.windows.len());
    let mut acc = 0usize;
    for &w in &layout.windows {
        win_offset.push(acc);
        acc += w;
    }
    for grp in &layout.groups {
        let mut k = grp.line_start;
        for sfb in 0..grp.max_sfb {
            for w in 0..grp.num_win {
                let base = win_offset.get(grp.first_win + w).copied().unwrap_or(0);
                for l in grp.sfb_off[sfb] as usize..grp.sfb_off[sfb + 1] as usize {
                    if let (Some(dst), Some(&v)) = (out.get_mut(base + l), grouped.get(k)) {
                        *dst = v;
                    }
                    k += 1;
                }
            }
        }
    }
    out
}

/// Stereo audio processing parameters of one `chparam_info()` (clause 5.3.2).
pub(crate) struct ChParam {
    /// `[a, b, c, d]` per group and band.
    pub coef: Vec<Vec<[f64; 4]>>,
}

impl ChParam {
    pub(crate) fn identity(layout: &Layout) -> ChParam {
        ChParam { coef: layout.groups.iter().map(|g| vec![[1.0, 0.0, 0.0, 1.0]; g.max_sfb]).collect() }
    }

    /// Parses `chparam_info()` and `sap_data()`.
    pub(crate) fn parse(br: &mut BitReader<'_>, layout: &Layout) -> Result<ChParam> {
        let mode = br.read_bits(2)?;
        let mut p = ChParam::identity(layout);
        match mode {
            0 => {}
            1 => {
                for (g, grp) in layout.groups.iter().enumerate() {
                    for sfb in 0..grp.max_sfb {
                        if br.read_flag()? {
                            p.coef[g][sfb] = [1.0, 1.0, 1.0, -1.0];
                        }
                    }
                }
            }
            2 => {
                for row in &mut p.coef {
                    for c in row.iter_mut() {
                        *c = [1.0, 1.0, 1.0, -1.0];
                    }
                }
            }
            _ => {
                // sap_data()
                let coeff_all = br.read_flag()?;
                let mut used: Vec<Vec<bool>> = layout.groups.iter().map(|g| vec![coeff_all; g.max_sfb]).collect();
                if !coeff_all {
                    for (g, grp) in layout.groups.iter().enumerate() {
                        let mut sfb = 0;
                        while sfb < grp.max_sfb {
                            let u = br.read_flag()?;
                            used[g][sfb] = u;
                            if sfb + 1 < grp.max_sfb {
                                used[g][sfb + 1] = u;
                            }
                            sfb += 2;
                        }
                    }
                }
                let delta_code_time = if layout.groups.len() != 1 { br.read_flag()? } else { false };
                let mut alpha: Vec<Vec<i32>> = layout.groups.iter().map(|g| vec![0; g.max_sfb]).collect();
                let mut max_prev = layout.groups.first().map_or(0, |g| g.max_sfb);
                for (g, grp) in layout.groups.iter().enumerate() {
                    let mut sfb = 0;
                    while sfb < grp.max_sfb {
                        if used[g][sfb] {
                            let delta = huffman::scalefac().decode(br)? as i32 - 60;
                            let code_delta = if g == 0 || grp.max_sfb != max_prev { false } else { delta_code_time };
                            let q = if code_delta {
                                alpha[g - 1].get(sfb).copied().unwrap_or(0) + delta
                            } else if sfb == 0 {
                                delta
                            } else {
                                alpha[g][sfb - 2] + delta
                            };
                            alpha[g][sfb] = q;
                            if sfb + 1 < grp.max_sfb {
                                alpha[g][sfb + 1] = q;
                            }
                        }
                        sfb += 2;
                    }
                    max_prev = grp.max_sfb;
                }
                for (g, grp) in layout.groups.iter().enumerate() {
                    for sfb in 0..grp.max_sfb {
                        if used[g][sfb] {
                            let gain = f64::from(alpha[g][sfb]) * 0.1;
                            p.coef[g][sfb] = [1.0 + gain, 1.0, 1.0 - gain, -1.0];
                        }
                    }
                }
            }
        }
        Ok(p)
    }
}

/// Applies the 2x2 matrix per band to two grouped spectra (clause 5.3.3.2).
pub(crate) fn apply_stereo(layout: &Layout, p: &ChParam, s0: &mut [f64], s1: &mut [f64]) {
    for (g, grp) in layout.groups.iter().enumerate() {
        for sfb in 0..grp.max_sfb {
            let [a, b, c, d] = p.coef[g][sfb];
            let lo = grp.line_start + grp.sfb_off[sfb] as usize * grp.num_win;
            let hi = grp.line_start + grp.sfb_off[sfb + 1] as usize * grp.num_win;
            for k in lo..hi {
                if let (Some(x), Some(y)) = (s0.get(k).copied(), s1.get(k).copied()) {
                    s0[k] = a * x + b * y;
                    s1[k] = c * x + d * y;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    /// `transf_length[0] != transf_length[1]` (different framing, table 109):
    /// one 960-line window followed by eight 120-line windows.
    #[test]
    fn different_framing_layout() {
        let mut w = BitWriter::new();
        w.write_bit(false); // b_long_frame
        w.write_bits(3, 2);
        w.write_bits(0, 2);
        w.write_bits(10, 6); // max_sfb[0] (960 lines)
        w.write_bits(5, 4); // max_sfb[1] (120 lines)
        for _ in 0..7 {
            w.write_bit(false); // no grouping
        }
        w.align_zero();
        let bytes = w.finish();
        let mut br = BitReader::new(&bytes);
        let l = Layout::parse(&mut br, 1920).expect("layout");
        assert_eq!(l.windows, [vec![960], vec![120; 8]].concat());
        assert_eq!(l.groups.len(), 9);
        assert_eq!(l.groups[0].max_sfb, 10);
        assert!(l.groups[1..].iter().all(|g| g.max_sfb == 5));
        // line_start advances by sfb_offset[max_sfb] * windows
        assert_eq!(l.groups[1].line_start, usize::from(sfb_offsets(960).expect("table")[10]));
    }

    #[test]
    fn hostile_layouts_are_rejected_not_panicking() {
        for seed in 0u32..2000 {
            let bytes: Vec<u8> = (0..8).map(|i| (seed.wrapping_mul(2_654_435_761).rotate_left(i * 3) >> 3) as u8).collect();
            for base in [2048usize, 1920, 1536, 1024, 960, 768, 512, 480, 384] {
                let mut br = BitReader::new(&bytes);
                let _ = Layout::parse(&mut br, base);
            }
        }
    }
}
