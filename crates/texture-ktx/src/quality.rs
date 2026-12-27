//! Per-channel quality of a decoded texture against its source (plan CFA4-TECH-INTEL-TSNC-001, P3b-4a).
//!
//! The `ktx` worker decodes every codec it writes (UASTC, ETC1S, ASTC) to an 8-bit PNG; the source is an 8-bit PNG
//! too. This module reads both with a small PNG reader (8 bits, no interlace, grey / grey+alpha / RGB / RGBA, and
//! palette images and grey or palette images of 1, 2 and 4 bits, which the tool writes for single-channel data; the inflate is `miniz_oxide`, already used by the workspace) and compares them with `cfa4-metrics`: PSNR, SSIM and, for
//! colour channels, CIEDE2000. Every size is checked before it is allocated, and the reader never panics.

use cfa4_metrics::{delta_e_srgb8, diff_u8, ssim_u8};
use cfa4_texture_model::{ChannelMetrics, ChannelSemantic};

/// The largest edge of an image the reader accepts.
pub const MAX_EDGE: usize = 16_384;
/// The most samples (`width × height × channels`) of an image the reader accepts.
pub const MAX_SAMPLES: usize = 1 << 28;
/// SSIM is not computed for images with more pixels than this (it works on `f64` copies of the planes).
pub const SSIM_MAX_PIXELS: usize = 1 << 24;
/// PSNR of identical planes is infinite; the manifest holds finite numbers only, so it is reported as this many dB.
pub const PSNR_CAP_DB: f64 = 100.0;

/// An 8-bit image, interleaved, rows without padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn be32(bytes: &[u8]) -> Option<usize> {
    let a: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(a)).ok()
}

/// Decodes a non-interlaced PNG of 8 bits per sample (or 1, 2, 4 for grey and palette images).
///
/// # Errors
/// A message for anything else: a bad signature or chunk, another bit depth or interlacing, a size over the limits,
/// damaged compressed data or a bad filter.
pub fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    if bytes.get(..8) != Some(&SIGNATURE[..]) {
        return Err("not a PNG file".into());
    }
    let mut pos = 8usize;
    let mut header: Option<(usize, usize, usize, usize)> = None;
    let mut indexed = false;
    let mut palette: Option<Vec<[u8; 3]>> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut ended = false;
    while pos < bytes.len() && !ended {
        let rest = bytes.get(pos..).ok_or("truncated PNG")?;
        let len = be32(rest).ok_or("truncated PNG chunk header")?;
        let kind = rest.get(4..8).ok_or("truncated PNG chunk header")?;
        let body = rest.get(8..8usize.checked_add(len).ok_or("PNG chunk too long")?).ok_or("truncated PNG chunk")?;
        pos = pos.checked_add(12).and_then(|p| p.checked_add(len)).ok_or("PNG chunk too long")?;
        match kind {
            b"IHDR" => {
                if header.is_some() || body.len() != 13 {
                    return Err("bad PNG header chunk".into());
                }
                let width = be32(body).ok_or("bad PNG header")?;
                let height = be32(body.get(4..).ok_or("bad PNG header")?).ok_or("bad PNG header")?;
                let (depth, colour, compression, filter, interlace) = (body.get(8), body.get(9), body.get(10), body.get(11), body.get(12));
                let depth = match depth {
                    Some(&d @ (1 | 2 | 4 | 8)) => usize::from(d),
                    _ => return Err("only 8-bit PNG is supported (1, 2 and 4 bits for grey and palette images)".into()),
                };
                if compression != Some(&0) || filter != Some(&0) {
                    return Err("unknown PNG compression or filter method".into());
                }
                if interlace != Some(&0) {
                    return Err("interlaced PNG is not supported".into());
                }
                let channels = match colour {
                    Some(0) => 1,
                    Some(4) => 2,
                    Some(2) => 3,
                    Some(6) => 4,
                    Some(3) => {
                        indexed = true;
                        1
                    }
                    _ => return Err("unknown PNG colour type".into()),
                };
                if depth < 8 && !matches!(colour, Some(0 | 3)) {
                    return Err("a colour PNG needs 8 bits per sample".into());
                }
                if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
                    return Err(format!("PNG size {width}x{height} is outside 1..={MAX_EDGE}"));
                }
                let samples = width.checked_mul(height).and_then(|n| n.checked_mul(channels)).ok_or("PNG size overflows")?;
                if samples > MAX_SAMPLES {
                    return Err("PNG has too many samples".into());
                }
                header = Some((width, height, channels, depth));
            }
            b"PLTE" => {
                if header.is_none() || !idat.is_empty() || body.is_empty() || body.len() % 3 != 0 || body.len() > 3 * 256 {
                    return Err("bad PNG palette".into());
                }
                palette = Some(body.chunks_exact(3).filter_map(|c| <[u8; 3]>::try_from(c).ok()).collect());
            }
            b"IDAT" => {
                if header.is_none() {
                    return Err("PNG data before its header".into());
                }
                if idat.len().saturating_add(body.len()) > MAX_SAMPLES {
                    return Err("PNG data is too long".into());
                }
                idat.extend_from_slice(body);
            }
            b"IEND" => ended = true,
            _ => {}
        }
    }
    let (width, height, channels, depth) = header.ok_or("PNG without a header")?;
    if idat.is_empty() {
        return Err("PNG without image data".into());
    }
    let stride = width.checked_mul(channels).and_then(|n| n.checked_mul(depth)).map(|bits| bits.div_ceil(8)).ok_or("PNG size overflows")?;
    let expected = stride.checked_add(1).and_then(|s| s.checked_mul(height)).ok_or("PNG size overflows")?;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&idat, expected).map_err(|e| format!("damaged PNG data: {:?}", e.status))?;
    if raw.len() != expected {
        return Err("PNG data has the wrong length".into());
    }
    let filtered = unfilter(&raw, stride, height, if depth == 8 { channels } else { 1 }).ok_or("bad PNG row filter")?;
    let data = if depth == 8 { filtered } else { unpack(&filtered, stride, width, height, depth, indexed).ok_or("bad PNG row")? };
    if !indexed {
        return Ok(Image { width, height, channels, data });
    }
    // an indexed image becomes grey when every entry is grey (what the tool writes for one-channel data), else RGB
    let palette = palette.ok_or("palette PNG without a palette")?;
    let grey = palette.iter().all(|[r, g, b]| r == g && g == b);
    let mut out = Vec::with_capacity(data.len().checked_mul(if grey { 1 } else { 3 }).ok_or("PNG size overflows")?);
    for &index in &data {
        let [r, g, b] = palette.get(usize::from(index)).copied().ok_or("PNG pixel outside its palette")?;
        if grey {
            out.push(r);
        } else {
            out.extend_from_slice(&[r, g, b]);
        }
    }
    Ok(Image { width, height, channels: if grey { 1 } else { 3 }, data: out })
}

/// Rows of 1, 2 or 4 bits per sample to one byte per sample; a grey image is scaled to 0..=255, an index is kept.
fn unpack(data: &[u8], stride: usize, width: usize, height: usize, depth: usize, indexed: bool) -> Option<Vec<u8>> {
    let max = (1u16 << depth) - 1;
    let mut out = Vec::with_capacity(width.checked_mul(height)?);
    for row in data.chunks_exact(stride).take(height) {
        for x in 0..width {
            let bit = x.checked_mul(depth)?;
            let byte = row.get(bit / 8).copied()?;
            let shift = 8 - depth - (bit % 8);
            let v = u16::from(byte >> shift) & max;
            out.push(if indexed { u8::try_from(v).ok()? } else { u8::try_from(v * 255 / max).ok()? });
        }
    }
    (out.len() == width.checked_mul(height)?).then_some(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (i32::from(a), i32::from(b), i32::from(c));
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn unfilter(raw: &[u8], stride: usize, height: usize, bpp: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(stride.checked_mul(height)?);
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    for line in raw.chunks_exact(stride.checked_add(1)?).take(height) {
        let (&filter, data) = line.split_first()?;
        for i in 0..stride {
            let a = if i >= bpp { cur.get(i - bpp).copied()? } else { 0 };
            let b = prev.get(i).copied()?;
            let c = if i >= bpp { prev.get(i - bpp).copied()? } else { 0 };
            let x = data.get(i).copied()?;
            let v = match filter {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(u8::try_from((u16::from(a) + u16::from(b)) / 2).ok()?),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return None,
            };
            *cur.get_mut(i)? = v;
        }
        out.extend_from_slice(&cur);
        std::mem::swap(&mut prev, &mut cur);
    }
    (out.len() == stride.checked_mul(height)?).then_some(out)
}

/// One channel of the image as its own plane.
fn plane(image: &Image, channel: usize) -> Option<Vec<u8>> {
    if channel >= image.channels {
        return None;
    }
    Some(image.data.chunks_exact(image.channels).filter_map(|px| px.get(channel).copied()).collect())
}

/// The first three channels as interleaved RGB.
fn rgb(image: &Image) -> Option<Vec<u8>> {
    if image.channels < 3 {
        return None;
    }
    let mut out = Vec::with_capacity(image.width.checked_mul(image.height)?.checked_mul(3)?);
    for px in image.data.chunks_exact(image.channels) {
        out.extend_from_slice(px.get(..3)?);
    }
    Some(out)
}

/// Whether the semantic is measured over the RGB triple (the rest is a single data channel).
#[must_use]
pub fn is_rgb_group(semantic: ChannelSemantic) -> bool {
    matches!(semantic, ChannelSemantic::BaseColor | ChannelSemantic::Emissive | ChannelSemantic::Normal)
}

/// Six decimals: the numbers survive a JSON round trip exactly and nothing finer is meaningful for 8-bit data.
fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn psnr_of(reference: &[u8], decoded: &[u8]) -> Option<f64> {
    let d = diff_u8(reference, decoded).ok()?;
    Some(round6(if d.psnr.is_finite() { d.psnr.min(PSNR_CAP_DB) } else { PSNR_CAP_DB }))
}

/// PSNR, SSIM and (for colour) ΔE of one channel binding; a metric that cannot be computed (an image smaller than the
/// SSIM window, too many pixels for SSIM) is `None`, never a made-up number.
///
/// An RGB group (base colour, emissive, normal) compares the three colour channels together (PSNR over all samples,
/// SSIM as the mean of the three planes, ΔE₀₀ mean for the two colour semantics); any other semantic compares the
/// single source channel `source_channel`.
///
/// # Errors
/// A message if the two images differ in size or lack the channel.
pub fn measure(source: &Image, decoded: &Image, semantic: ChannelSemantic, source_channel: usize) -> Result<ChannelMetrics, String> {
    if (source.width, source.height) != (decoded.width, decoded.height) {
        return Err(format!("decoded image is {}x{}, the source {}x{}", decoded.width, decoded.height, source.width, source.height));
    }
    let pixels = source.width.saturating_mul(source.height);
    let mut metrics = ChannelMetrics::default();
    if is_rgb_group(semantic) {
        let (r, d) = rgb(source).zip(rgb(decoded)).ok_or("a colour channel needs three channels in the source and in the decoded image")?;
        metrics.psnr_db = psnr_of(&r, &d);
        if pixels <= SSIM_MAX_PIXELS {
            let planes: Option<Vec<f64>> = (0..3)
                .map(|c| {
                    let (rp, dp) = (plane(source, c)?, plane(decoded, c)?);
                    ssim_u8(&rp, &dp, source.width, source.height).ok()
                })
                .collect();
            metrics.ssim = planes.map(|p| p.iter().sum::<f64>() / 3.0);
        }
        if semantic.is_colour() {
            metrics.delta_e = delta_e_srgb8(&r, &d, source.width, source.height, 3).ok().map(|s| round6(s.mean)).filter(|v| v.is_finite());
        }
    } else {
        let (rp, dp) =
            plane(source, source_channel).zip(plane(decoded, source_channel)).ok_or("the channel is missing in the source or in the decoded image")?;
        metrics.psnr_db = psnr_of(&rp, &dp);
        if pixels <= SSIM_MAX_PIXELS {
            metrics.ssim = ssim_u8(&rp, &dp, source.width, source.height).ok();
        }
    }
    metrics.ssim = metrics.ssim.filter(|v| v.is_finite()).map(round6);
    Ok(metrics)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v.extend_from_slice(&[0, 0, 0, 0]); // the reader does not check CRCs
        v
    }

    fn header(width: u32, height: u32, depth: u8, colour: u8, interlace: u8) -> Vec<u8> {
        let mut b = width.to_be_bytes().to_vec();
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&[depth, colour, 0, 0, interlace]);
        chunk(b"IHDR", &b)
    }

    /// Forward filter `kind` of `data` (the inverse of the reader's), so every filter type is exercised.
    fn filtered(data: &[u8], stride: usize, bpp: usize, kind: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let zero = vec![0u8; stride];
        for y in 0..data.len() / stride {
            let row = &data[y * stride..(y + 1) * stride];
            let prev = if y == 0 { &zero[..] } else { &data[(y - 1) * stride..y * stride] };
            out.push(kind);
            for i in 0..stride {
                let a = if i >= bpp { row[i - bpp] } else { 0 };
                let b = prev[i];
                let c = if i >= bpp { prev[i - bpp] } else { 0 };
                let pred = match kind {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => u8::try_from((u16::from(a) + u16::from(b)) / 2).unwrap(),
                    _ => paeth(a, b, c),
                };
                out.push(row[i].wrapping_sub(pred));
            }
        }
        out
    }

    fn png(width: u32, height: u32, colour: u8, channels: usize, data: &[u8], kind: u8) -> Vec<u8> {
        let raw = filtered(data, usize::try_from(width).unwrap() * channels, channels, kind);
        let mut v = SIGNATURE.to_vec();
        v.extend(header(width, height, 8, colour, 0));
        v.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1)));
        v.extend(chunk(b"IEND", &[]));
        v
    }

    fn pattern(w: usize, h: usize, c: usize) -> Vec<u8> {
        (0..w * h * c).map(|i| u8::try_from((i * 7 + i / 5) % 251).unwrap()).collect()
    }

    fn image(w: usize, h: usize, c: usize, data: Vec<u8>) -> Image {
        Image { width: w, height: h, channels: c, data }
    }

    #[test]
    fn every_filter_type_and_colour_type_round_trips() {
        for (colour, channels) in [(0u8, 1usize), (4, 2), (2, 3), (6, 4)] {
            for kind in 0..=4u8 {
                let data = pattern(13, 9, channels);
                let decoded = decode_png(&png(13, 9, colour, channels, &data, kind)).unwrap();
                assert_eq!((decoded.width, decoded.height, decoded.channels), (13, 9, channels), "colour {colour} filter {kind}");
                assert_eq!(decoded.data, data, "colour {colour} filter {kind}");
            }
        }
    }

    fn indexed(width: u32, height: u32, palette: &[u8], indices: &[u8]) -> Vec<u8> {
        let mut v = SIGNATURE.to_vec();
        v.extend(header(width, height, 8, 3, 0));
        if !palette.is_empty() {
            v.extend(chunk(b"PLTE", palette));
        }
        v.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&filtered(indices, usize::try_from(width).unwrap(), 1, 0), 1)));
        v.extend(chunk(b"IEND", &[]));
        v
    }

    /// A grey (colour type 0) or palette (3) image of `depth` bits, rows packed MSB first, filter 0.
    fn packed(width: u32, height: u32, colour: u8, depth: usize, palette: &[u8], samples: &[u8]) -> Vec<u8> {
        let w = usize::try_from(width).unwrap();
        let mut raw = Vec::new();
        for row in samples.chunks(w) {
            raw.push(0);
            let mut byte = 0u8;
            for (x, &v) in row.iter().enumerate() {
                byte |= v << (8 - depth - (x * depth) % 8);
                if ((x + 1) * depth).is_multiple_of(8) {
                    raw.push(byte);
                    byte = 0;
                }
            }
            if !(w * depth).is_multiple_of(8) {
                raw.push(byte);
            }
        }
        let mut b = width.to_be_bytes().to_vec();
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&[u8::try_from(depth).unwrap(), colour, 0, 0, 0]);
        let mut v = SIGNATURE.to_vec();
        v.extend(chunk(b"IHDR", &b));
        if !palette.is_empty() {
            v.extend(chunk(b"PLTE", palette));
        }
        v.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1)));
        v.extend(chunk(b"IEND", &[]));
        v
    }

    #[test]
    fn grey_and_palette_images_of_one_two_and_four_bits_are_unpacked() {
        for depth in [1usize, 2, 4] {
            let levels = 1u8 << depth;
            // a width that is not a multiple of the byte, so the row padding is exercised
            let samples: Vec<u8> = (0..11 * 5).map(|i| u8::try_from(i * 3 % usize::from(levels)).unwrap()).collect();
            let g = decode_png(&packed(11, 5, 0, depth, &[], &samples)).unwrap();
            assert_eq!((g.width, g.height, g.channels), (11, 5, 1), "depth {depth}");
            let want: Vec<u8> = samples.iter().map(|&v| u8::try_from(u16::from(v) * 255 / (u16::from(levels) - 1)).unwrap()).collect();
            assert_eq!(g.data, want, "grey, depth {depth}");
            let grey_palette: Vec<u8> = (0..levels).flat_map(|i| [i * 3, i * 3, i * 3]).collect();
            let p = decode_png(&packed(11, 5, 3, depth, &grey_palette, &samples)).unwrap();
            assert_eq!(p.channels, 1);
            assert_eq!(p.data, samples.iter().map(|&v| v * 3).collect::<Vec<u8>>(), "palette, depth {depth}");
        }
        // sub-byte depth is for grey and palette images only
        let mut rgb4 = SIGNATURE.to_vec();
        rgb4.extend(header(2, 2, 4, 2, 0));
        assert!(decode_png(&rgb4).is_err());
    }

    #[test]
    fn palette_images_become_grey_or_rgb_and_bad_palettes_are_errors() {
        let grey: Vec<u8> = (0..=255u8).flat_map(|i| [i, i, i]).collect();
        let idx = pattern(8, 8, 1);
        let a = decode_png(&indexed(8, 8, &grey, &idx)).unwrap();
        assert_eq!((a.channels, a.data.clone()), (1, idx.clone()));
        let colour = [255u8, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9];
        let few: Vec<u8> = idx.iter().map(|i| i % 4).collect();
        let b = decode_png(&indexed(8, 8, &colour, &few)).unwrap();
        assert_eq!((b.channels, b.data.len()), (3, 8 * 8 * 3));
        assert_eq!(b.data.get(..3), colour.get(usize::from(few[0]) * 3..usize::from(few[0]) * 3 + 3));
        assert!(decode_png(&indexed(8, 8, &[], &idx)).is_err(), "no palette");
        assert!(decode_png(&indexed(8, 8, &[1, 2], &idx)).is_err(), "a palette that is not whole triples");
        assert!(decode_png(&indexed(8, 8, &colour, &idx)).is_err(), "an index past the palette");
    }

    #[test]
    fn hostile_files_are_errors_not_panics() {
        let good = png(8, 8, 2, 3, &pattern(8, 8, 3), 4);
        // every prefix and every single-byte damage of a valid file
        for n in 0..good.len() {
            let _ = decode_png(&good[..n]);
        }
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0xFF;
            let _ = decode_png(&bad);
        }
        assert!(decode_png(b"").is_err());
        assert!(decode_png(b"not a png at all").is_err());
        let mut sixteen = SIGNATURE.to_vec();
        sixteen.extend(header(4, 4, 16, 2, 0));
        sixteen.extend(chunk(b"IEND", &[]));
        assert!(decode_png(&sixteen).unwrap_err().contains("8-bit"));
        let mut interlaced = SIGNATURE.to_vec();
        interlaced.extend(header(4, 4, 8, 2, 1));
        assert!(decode_png(&interlaced).unwrap_err().contains("interlaced"));
        let mut palette = SIGNATURE.to_vec();
        palette.extend(header(4, 4, 8, 3, 0));
        assert!(decode_png(&palette).is_err());
        let mut unknown = SIGNATURE.to_vec();
        unknown.extend(header(4, 4, 8, 5, 0));
        assert!(decode_png(&unknown).is_err());
        for (w, h) in [(0, 4), (4, 0), (u32::MAX, 4), (16_385, 1), (16_384, 16_384)] {
            let mut huge = SIGNATURE.to_vec();
            huge.extend(header(w, h, 8, 6, 0));
            huge.extend(chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0, 0, 0, 1]));
            assert!(decode_png(&huge).is_err(), "{w}x{h}");
        }
        // a chunk that claims more bytes than the file has
        let mut claim = SIGNATURE.to_vec();
        claim.extend_from_slice(&u32::MAX.to_be_bytes());
        claim.extend_from_slice(b"IDAT");
        assert!(decode_png(&claim).is_err());
        // data that inflates to the wrong length, and a bad filter byte
        let mut short = SIGNATURE.to_vec();
        short.extend(header(8, 8, 8, 2, 0));
        short.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&[0u8; 10], 1)));
        assert!(decode_png(&short).is_err());
        let mut bad_filter = png(2, 2, 0, 1, &[1, 2, 3, 4], 0);
        let raw = [9u8, 1, 2, 9, 3, 4];
        bad_filter.truncate(8);
        bad_filter.extend(header(2, 2, 8, 0, 0));
        bad_filter.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1)));
        assert!(decode_png(&bad_filter).unwrap_err().contains("filter"));
    }

    #[test]
    fn identical_images_have_capped_psnr_perfect_ssim_and_no_colour_difference() {
        let data = pattern(32, 32, 3);
        let a = image(32, 32, 3, data.clone());
        let m = measure(&a, &a, ChannelSemantic::BaseColor, 0).unwrap();
        assert_eq!(m.psnr_db, Some(PSNR_CAP_DB));
        assert!(m.ssim.is_some_and(|s| (s - 1.0).abs() < 1e-9));
        assert_eq!(m.delta_e, Some(0.0));
        let n = measure(&a, &a, ChannelSemantic::Normal, 0).unwrap();
        assert!(n.delta_e.is_none(), "a normal map has no colour difference");
        let r = measure(&a, &a, ChannelSemantic::Roughness, 1).unwrap();
        assert_eq!(r.psnr_db, Some(PSNR_CAP_DB));
        assert!(r.delta_e.is_none());
    }

    #[test]
    fn a_distorted_image_scores_finite_and_worse() {
        let data = pattern(32, 32, 3);
        let mut worse = data.clone();
        for (i, v) in worse.iter_mut().enumerate() {
            if i % 3 == 0 {
                *v = v.saturating_add(9);
            }
        }
        let (a, b) = (image(32, 32, 3, data), image(32, 32, 3, worse));
        let m = measure(&a, &b, ChannelSemantic::BaseColor, 0).unwrap();
        assert!(m.psnr_db.is_some_and(|p| p.is_finite() && p > 20.0 && p < PSNR_CAP_DB));
        assert!(m.ssim.is_some_and(|s| s < 1.0 && s > 0.0));
        assert!(m.delta_e.is_some_and(|e| e > 0.0 && e.is_finite()));
        // only channel 0 changed: the single-channel measure of channel 1 stays perfect
        let g = measure(&a, &b, ChannelSemantic::Metalness, 1).unwrap();
        assert_eq!(g.psnr_db, Some(PSNR_CAP_DB));
        let r = measure(&a, &b, ChannelSemantic::Metalness, 0).unwrap();
        assert!(r.psnr_db.is_some_and(|p| p < PSNR_CAP_DB));
    }

    #[test]
    fn mismatched_or_missing_data_is_an_error_and_tiny_images_leave_ssim_empty() {
        let a = image(32, 32, 3, pattern(32, 32, 3));
        let other = image(16, 16, 3, pattern(16, 16, 3));
        assert!(measure(&a, &other, ChannelSemantic::BaseColor, 0).is_err());
        let grey = image(32, 32, 1, pattern(32, 32, 1));
        assert!(measure(&grey, &grey, ChannelSemantic::BaseColor, 0).is_err(), "colour needs three channels");
        assert!(measure(&grey, &grey, ChannelSemantic::Roughness, 1).is_err(), "channel 1 of a grey image");
        let tiny = image(4, 4, 1, pattern(4, 4, 1));
        let m = measure(&tiny, &tiny, ChannelSemantic::Roughness, 0).unwrap();
        assert!(m.psnr_db.is_some() && m.ssim.is_none(), "SSIM needs a window; no number is made up");
    }
}
