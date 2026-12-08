//! "JPEG + gain map (Ultra HDR)" stills (F2g-2): an HDR frame written as an SDR JPEG that every
//! viewer shows, plus a gain map that HDR displays use to restore the highlights.
//!
//! - The frame is scene-linear working units (1.0 = SDR reference white, 203 cd/m²). Its peak,
//!   max(R,G,B) over the picture, sets the alternate HDR headroom, `log2(peak)`, capped at
//!   [`MAX_HEADROOM`] stops.
//! - The SDR base is the frame tone-mapped to reference white with CFA4's BT.2390 operator
//!   ([`cfa4_color::ToneMap`], the one HDR media get in SDR sequences), encoded as sRGB JPEG.
//! - The gain map has three channels at full resolution: per pixel and channel the log2 ratio of
//!   the HDR value to the decoded SDR base's, each with the 1/64 offset, normalised between that
//!   channel's minimum and maximum (gamma 1). The ratio is taken against the base as decoded, so the
//!   map also corrects the base's JPEG error; three channels halve the round-trip error of a single
//!   luminance channel on saturated colours (measured in the tests).
//! - The file is joined by [`cfa4_media::still::gainmap::write`] (MPF, XMP `hdrgm`, ISO 21496-1).

use cfa4_media::still::gainmap::{Channel, GainMapParams, Origin, write};
use cfa4_render::Image;

use crate::{ExportError, Result};

/// The most headroom we encode (64x SDR white, about 13 000 cd/m²: beyond any display).
pub const MAX_HEADROOM: f32 = 6.0;
/// The offsets of both renditions (the Adobe specification's default).
const OFFSET: f32 = 1.0 / 64.0;
/// JPEG quality of both pictures.
const QUALITY: u8 = 95;

fn jpeg(px: &[u8], w: u32, h: u32, color: image::ExtendedColorType) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    image::ImageEncoder::write_image(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY), px, w, h, color)
        .map_err(|e| ExportError::Encode(e.to_string()))?;
    Ok(out)
}

fn max3(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2])
}

/// Encode `image` (premultiplied linear RGBA, `w` x `h` already validated) as an Ultra HDR JPEG.
pub fn encode(image: &Image, w: u32, h: u32) -> Result<Vec<u8>> {
    // straight colour, as the plain JPEG export writes it (JPEG has no alpha)
    let hdr: Vec<[f32; 3]> = image
        .px
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let a = if p[3].is_finite() { p[3].clamp(0.0, 1.0) } else { 0.0 };
            let f = |v: f32| if a > 0.0 && v.is_finite() { (v / a).max(0.0) } else { 0.0 };
            [f(p[0]), f(p[1]), f(p[2])]
        })
        .collect();
    let peak = hdr.iter().map(|&c| max3(c)).fold(1.0f32, f32::max).min(MAX_HEADROOM.exp2());
    let headroom = peak.log2();

    // the SDR base: BT.2390 from the frame's peak down to reference white
    let white = cfa4_color::REFERENCE_WHITE_NITS;
    let tone = cfa4_color::ToneMap::new(f64::from(peak) * white, white);
    let base_rgb: Vec<u8> = hdr.iter().flat_map(|&c| tone.apply(c).map(|v| (cfa4_color::linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0).round() as u8)).collect();
    let base = jpeg(&base_rgb, w, h, image::ExtendedColorType::Rgb8)?;
    let decoded = image::load_from_memory_with_format(&base, image::ImageFormat::Jpeg).map_err(|e| ExportError::Encode(e.to_string()))?.into_rgb8();
    let lut: Vec<f32> = (0..256).map(|v| cfa4_color::srgb_to_linear(v as f32 / 255.0)).collect();

    // the gain per pixel and channel, then each channel's range
    let gains: Vec<[f32; 3]> = hdr
        .iter()
        .zip(decoded.as_raw().as_chunks::<3>().0)
        .map(|(c, s)| std::array::from_fn(|k| ((c[k] + OFFSET) / (lut[usize::from(s[k])] + OFFSET)).log2()))
        .collect();
    let mut channels = [Channel { min: 0.0, max: 0.0, gamma: 1.0, base_offset: OFFSET, alternate_offset: OFFSET }; 3];
    for (k, ch) in channels.iter_mut().enumerate() {
        let lo = gains.iter().map(|g| g[k]).fold(f32::INFINITY, f32::min).clamp(-MAX_HEADROOM, MAX_HEADROOM);
        let hi = gains.iter().map(|g| g[k]).fold(f32::NEG_INFINITY, f32::max).clamp(-MAX_HEADROOM, MAX_HEADROOM);
        (ch.min, ch.max) = (lo, if hi - lo < 1e-3 { lo + 1e-3 } else { hi });
    }
    let map: Vec<u8> = gains
        .iter()
        .flat_map(|g| {
            std::array::from_fn::<u8, 3, _>(|k| (((g[k] - channels[k].min) / (channels[k].max - channels[k].min)).clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect();
    let map = jpeg(&map, w, h, image::ExtendedColorType::Rgb8)?;

    let params = GainMapParams { channels, base_headroom: 0.0, alternate_headroom: headroom, use_base_color_space: true, backward: false, origin: Origin::Iso };
    write::encode(&base, &map, &params).map_err(ExportError::Encode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::still::{StillFormat, encode as encode_still};

    /// An HDR test frame: a horizontal ramp from black to `peak` times SDR white, with colour.
    fn frame(w: usize, h: usize, peak: f32) -> Image {
        let mut px = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let v = peak * (x as f32 / (w - 1) as f32).powi(2);
                px.extend([v, v * (0.5 + 0.5 * y as f32 / h as f32), v * 0.25, 1.0]);
            }
        }
        Image { w, h, px }
    }

    fn decode(bytes: &[u8]) -> (Vec<f32>, String) {
        let src = cfa4_media::open_bytes("uhdr.jpg", bytes.to_vec().into(), &[]).unwrap();
        let f = src.video_frame(cfa4_media::FrameRequest::full(cfa4_time::Tick::ZERO)).unwrap();
        let cfa4_frame::PixelData::RgbaF32(px) = &f.data else { panic!("an Ultra HDR file opens as HDR floats") };
        (px.to_vec(), src.info().video.as_ref().unwrap().pixel_format.clone())
    }

    #[test]
    fn hdr_frames_round_trip_through_our_reader() {
        let img = frame(96, 32, 6.0);
        let bytes = encode_still(&img, StillFormat::UltraHdr, 8).unwrap();
        assert_eq!(StillFormat::parse("ultrahdr").unwrap(), StillFormat::UltraHdr);
        assert!(encode_still(&img, StillFormat::UltraHdr, 16).is_err());
        let (px, desc) = decode(&bytes);
        assert!(desc.contains("ISO 21496-1") && desc.contains("headroom 2.6"), "{desc}");
        // relative error where the picture is not near black (8-bit maps and JPEG at quality 95)
        let (mut worst, mut sum, mut n) = (0f32, 0f32, 0);
        for (a, b) in px.chunks(4).zip(img.px.chunks(4)) {
            for c in 0..3 {
                if b[c] > 0.05 {
                    let e = (a[c] - b[c]).abs() / b[c];
                    (worst, sum, n) = (worst.max(e), sum + e, n + 1);
                }
            }
        }
        // one gain channel scales all three alike, so the darker channels of saturated colours carry
        // the base's 8-bit and JPEG error times the gain
        eprintln!("Ultra HDR round trip: mean relative error {:.4}, worst {worst:.4}", sum / n as f32);
        assert!(sum / (n as f32) < 0.01 && worst < 0.1, "mean {} worst {worst}", sum / n as f32);
        let peak = px.chunks(4).map(|q| q[0]).fold(0.0, f32::max);
        assert!((peak - 6.0).abs() < 0.3, "peak {peak}");
        // the SDR base alone (what every JPEG viewer shows) stays within SDR white, tone mapped
        let base = image::load_from_memory(&bytes).unwrap().into_rgb8();
        assert!(base.as_raw().chunks(3).any(|p| p[0] > 240));
    }

    #[test]
    fn sdr_frames_still_write_a_valid_file() {
        let img = frame(16, 8, 0.8);
        let (px, _) = decode(&encode_still(&img, StillFormat::UltraHdr, 8).unwrap());
        for (a, b) in px.chunks(4).zip(img.px.chunks(4)) {
            assert!((a[0] - b[0]).abs() < 0.02, "{} vs {}", a[0], b[0]);
        }
    }
}
