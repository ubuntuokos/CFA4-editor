//! Packed pixel formats of the capture and playout path (CFA4-DECKLINK-001 F1a.2, plan 5.1).
//!
//! Provider-independent conversion between the packed byte layouts a card hands over and
//! planar `u16` planes (the layout of `cfa4_frame::PixelData::Yuv16` / `Rgb16`): `2vuy` and `v210`
//! (Y'CbCr 4:2:2, 8 and 10 bits), `r210` and `R10L` (10-bit RGB), BGRA and ARGB (8-bit with alpha).
//! `R12L` (12-bit RGB) is refused until its bit order is checked against the vendor documentation
//! and a real card (F1b).
//!
//! Sizes come from the device, so every size is checked: no zero or oversized picture, no
//! overflowing multiplication, and a buffer that is too short is an error. Nothing here panics.
//!
//! Overlap (CFA4-DECKLINK-001 F0.6): `cfa4-mxf` already writes `v210` and `2vuy` for its ST 384
//! pictures. That code is tied to MXF descriptors and builds a `Vec` per sample, which the capture
//! path cannot afford at 4K60, so the capture path has its own fast packers; the tests check them
//! bit for bit against `cfa4-mxf`, so there is one definition of the layout.

use crate::{CaptureError, PixelFormat, Result};

/// The largest picture edge accepted, in pixels (8K UHD is 7680; 16384 leaves room for DCI 8K).
pub const MAX_EDGE: u32 = 16384;

fn unsupported<T>(what: &str) -> Result<T> {
    Err(CaptureError::Unsupported(what.to_string()))
}

fn check_size(width: u32, height: u32) -> Result<(usize, usize)> {
    if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
        return unsupported(&format!("picture size {width}x{height}"));
    }
    Ok((width as usize, height as usize))
}

/// Bytes of one stored row. `v210` rows are padded to 128 bytes (48 pixels), `r210` and `R10L` rows
/// to 256 bytes (64 pixels); `2vuy`, BGRA and ARGB rows are not padded.
pub fn row_bytes(format: PixelFormat, width: u32) -> Result<usize> {
    let (w, _) = check_size(width, 1)?;
    match format {
        PixelFormat::Yuv8Uyvy => Ok(w.div_ceil(2) * 4),
        PixelFormat::Yuv10V210 => Ok(w.div_ceil(48) * 128),
        PixelFormat::Rgb10R210 | PixelFormat::Rgb10R10l => Ok(w.div_ceil(64) * 256),
        PixelFormat::Bgra8 | PixelFormat::Argb8 => Ok(w * 4),
        PixelFormat::Rgb12R12l => unsupported("R12L is not implemented yet"),
    }
}

/// Bytes of a whole stored picture.
pub fn picture_bytes(format: PixelFormat, width: u32, height: u32) -> Result<usize> {
    let (_, h) = check_size(width, height)?;
    row_bytes(format, width)?.checked_mul(h).ok_or_else(|| CaptureError::Unsupported("picture too large".into()))
}

/// Planar Y'CbCr 4:2:2: the luma plane is `width`×`height`, each chroma plane
/// `ceil(width / 2)`×`height`. Samples are 8 bits (`2vuy`) or 10 bits (`v210`) in the low bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yuv422 {
    pub width: u32,
    pub height: u32,
    pub planes: [Vec<u16>; 3],
}

/// Planar RGB (full resolution) with an optional alpha plane. Samples are 10 bits (`r210`, `R10L`)
/// or 8 bits (BGRA, ARGB) in the low bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub width: u32,
    pub height: u32,
    pub planes: [Vec<u16>; 3],
    pub alpha: Option<Vec<u16>>,
}

fn word_le(data: &[u8], i: usize) -> u32 {
    data.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn word_be(data: &[u8], i: usize) -> u32 {
    data.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn plane_len(w: usize, h: usize) -> usize {
    w * h
}

/// Unpacks a `2vuy` or `v210` picture.
pub fn unpack_yuv422(format: PixelFormat, width: u32, height: u32, data: &[u8]) -> Result<Yuv422> {
    let need = picture_bytes(format, width, height)?;
    if data.len() < need {
        return Err(CaptureError::Provider(format!("{format:?} picture of {} bytes, {need} expected", data.len())));
    }
    let (w, h) = check_size(width, height)?;
    let stride = row_bytes(format, width)?;
    let cw = w.div_ceil(2);
    let mut y = vec![0u16; plane_len(w, h)];
    let mut cb = vec![0u16; plane_len(cw, h)];
    let mut cr = vec![0u16; plane_len(cw, h)];
    match format {
        PixelFormat::Yuv8Uyvy => {
            for row in 0..h {
                let line = &data[row * stride..(row + 1) * stride];
                for g in 0..cw {
                    let px = &line[g * 4..g * 4 + 4];
                    cb[row * cw + g] = u16::from(px[0]);
                    y[row * w + 2 * g] = u16::from(px[1]);
                    cr[row * cw + g] = u16::from(px[2]);
                    if 2 * g + 1 < w {
                        y[row * w + 2 * g + 1] = u16::from(px[3]);
                    }
                }
            }
        }
        PixelFormat::Yuv10V210 => {
            for row in 0..h {
                let line = &data[row * stride..(row + 1) * stride];
                // 6 pixels per 4 words: [Cb0 Y0 Cr0] [Y1 Cb1 Y2] [Cr1 Y3 Cb2] [Y4 Cr2 Y5]
                for blk in 0..w.div_ceil(6) {
                    let s = [0, 1, 2, 3].map(|k| word_le(line, blk * 4 + k));
                    let comp = |k: usize| ((s[k / 3] >> (10 * (k % 3))) & 0x3FF) as u16;
                    for p in 0..6 {
                        let x = blk * 6 + p;
                        if x < w {
                            // sample order within the block: Cb Y Cr Y Cb Y Cr Y Cb Y Cr Y
                            y[row * w + x] = comp(2 * p + 1);
                        }
                    }
                    for c in 0..3 {
                        let g = blk * 3 + c;
                        if g < cw {
                            cb[row * cw + g] = comp(4 * c);
                            cr[row * cw + g] = comp(4 * c + 2);
                        }
                    }
                }
            }
        }
        _ => return unsupported(&format!("{format:?} is not Y'CbCr 4:2:2")),
    }
    Ok(Yuv422 { width, height, planes: [y, cb, cr] })
}

/// Packs planes into a `2vuy` or `v210` picture. Missing samples are 0, samples are masked to
/// the format's depth.
pub fn pack_yuv422(format: PixelFormat, width: u32, height: u32, planes: [&[u16]; 3]) -> Result<Vec<u8>> {
    let total = picture_bytes(format, width, height)?;
    let (w, h) = check_size(width, height)?;
    let stride = row_bytes(format, width)?;
    let cw = w.div_ceil(2);
    let at = |p: usize, i: usize| planes[p].get(i).copied().unwrap_or(0);
    let mut out = vec![0u8; total];
    match format {
        PixelFormat::Yuv8Uyvy => {
            for row in 0..h {
                let line = &mut out[row * stride..(row + 1) * stride];
                for g in 0..cw {
                    let y1 = if 2 * g + 1 < w { at(0, row * w + 2 * g + 1) } else { 0 };
                    line[g * 4..g * 4 + 4].copy_from_slice(&[at(1, row * cw + g) as u8, at(0, row * w + 2 * g) as u8, at(2, row * cw + g) as u8, y1 as u8]);
                }
            }
        }
        PixelFormat::Yuv10V210 => {
            for row in 0..h {
                let line = &mut out[row * stride..(row + 1) * stride];
                for blk in 0..w.div_ceil(6) {
                    let mut comps = [0u32; 12];
                    for p in 0..6 {
                        let x = blk * 6 + p;
                        comps[2 * p + 1] = if x < w { u32::from(at(0, row * w + x) & 0x3FF) } else { 0 };
                    }
                    for c in 0..3 {
                        let g = blk * 3 + c;
                        if g < cw {
                            comps[4 * c] = u32::from(at(1, row * cw + g) & 0x3FF);
                            comps[4 * c + 2] = u32::from(at(2, row * cw + g) & 0x3FF);
                        }
                    }
                    for k in 0..4 {
                        let word = comps[3 * k] | comps[3 * k + 1] << 10 | comps[3 * k + 2] << 20;
                        let at_byte = (blk * 4 + k) * 4;
                        line[at_byte..at_byte + 4].copy_from_slice(&word.to_le_bytes());
                    }
                }
            }
        }
        _ => return unsupported(&format!("{format:?} is not Y'CbCr 4:2:2")),
    }
    Ok(out)
}

/// Unpacks an `r210`, `R10L`, BGRA or ARGB picture.
pub fn unpack_rgb(format: PixelFormat, width: u32, height: u32, data: &[u8]) -> Result<Rgb> {
    let need = picture_bytes(format, width, height)?;
    if data.len() < need {
        return Err(CaptureError::Provider(format!("{format:?} picture of {} bytes, {need} expected", data.len())));
    }
    let (w, h) = check_size(width, height)?;
    let stride = row_bytes(format, width)?;
    let mut r = vec![0u16; plane_len(w, h)];
    let mut g = vec![0u16; plane_len(w, h)];
    let mut b = vec![0u16; plane_len(w, h)];
    let mut alpha = None;
    match format {
        PixelFormat::Rgb10R210 | PixelFormat::Rgb10R10l => {
            let be = format == PixelFormat::Rgb10R210;
            for row in 0..h {
                let line = &data[row * stride..(row + 1) * stride];
                for x in 0..w {
                    let v = if be { word_be(line, x) } else { word_le(line, x) };
                    let (rv, gv, bv) = if be { (v >> 20, v >> 10, v) } else { (v >> 22, v >> 12, v >> 2) };
                    r[row * w + x] = (rv & 0x3FF) as u16;
                    g[row * w + x] = (gv & 0x3FF) as u16;
                    b[row * w + x] = (bv & 0x3FF) as u16;
                }
            }
        }
        PixelFormat::Bgra8 | PixelFormat::Argb8 => {
            let mut a = vec![0u16; plane_len(w, h)];
            for row in 0..h {
                let line = &data[row * stride..(row + 1) * stride];
                for x in 0..w {
                    let px = &line[x * 4..x * 4 + 4];
                    let (rv, gv, bv, av) = if format == PixelFormat::Bgra8 { (px[2], px[1], px[0], px[3]) } else { (px[1], px[2], px[3], px[0]) };
                    let i = row * w + x;
                    (r[i], g[i], b[i], a[i]) = (u16::from(rv), u16::from(gv), u16::from(bv), u16::from(av));
                }
            }
            alpha = Some(a);
        }
        _ => return unsupported(&format!("{format:?} is not an RGB format here")),
    }
    Ok(Rgb { width, height, planes: [r, g, b], alpha })
}

/// Packs planes into an `r210`, `R10L`, BGRA or ARGB picture. Missing samples are 0 (alpha: 255 for
/// the 8-bit formats when `alpha` is `None`); samples are masked to the format's depth.
pub fn pack_rgb(format: PixelFormat, width: u32, height: u32, planes: [&[u16]; 3], alpha: Option<&[u16]>) -> Result<Vec<u8>> {
    let total = picture_bytes(format, width, height)?;
    let (w, h) = check_size(width, height)?;
    let stride = row_bytes(format, width)?;
    let at = |p: usize, i: usize| planes[p].get(i).copied().unwrap_or(0);
    let mut out = vec![0u8; total];
    match format {
        PixelFormat::Rgb10R210 | PixelFormat::Rgb10R10l => {
            let be = format == PixelFormat::Rgb10R210;
            for row in 0..h {
                let line = &mut out[row * stride..(row + 1) * stride];
                for x in 0..w {
                    let [rv, gv, bv] = [0, 1, 2].map(|p| u32::from(at(p, row * w + x) & 0x3FF));
                    let v = if be { rv << 20 | gv << 10 | bv } else { rv << 22 | gv << 12 | bv << 2 };
                    let bytes = if be { v.to_be_bytes() } else { v.to_le_bytes() };
                    line[x * 4..x * 4 + 4].copy_from_slice(&bytes);
                }
            }
        }
        PixelFormat::Bgra8 | PixelFormat::Argb8 => {
            for row in 0..h {
                let line = &mut out[row * stride..(row + 1) * stride];
                for x in 0..w {
                    let i = row * w + x;
                    let [rv, gv, bv] = [0, 1, 2].map(|p| at(p, i) as u8);
                    let av = alpha.map_or(255, |a| a.get(i).copied().unwrap_or(0) as u8);
                    let px = if format == PixelFormat::Bgra8 { [bv, gv, rv, av] } else { [av, rv, gv, bv] };
                    line[x * 4..x * 4 + 4].copy_from_slice(&px);
                }
            }
        }
        _ => return unsupported(&format!("{format:?} is not an RGB format here")),
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
