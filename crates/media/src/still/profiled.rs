//! A still with the colour description embedded in it applied (CFA4-PROFESSIONAL-COLOR-SUITE-001
//! C4): PNG `cICP` code points first, else the ICC profile of a PNG, JPEG, TIFF, HEIF or JPEG XL
//! picture. Interpret Footage and the project setting switch both off: they read
//! [`Profiled::unmanaged`].

use std::io::Cursor;

use cfa4_color::{ColorInfo, ColorSpace, Primaries, Transfer};
use cfa4_frame::VideoFrame;
use image::ImageDecoder;

use super::icc::{IccStatus, Profile};
use super::{decode_raster, heic, jxl, ycbcr_tiff};
use crate::Result;

/// A decoded still and the reading without its colour description.
pub(crate) struct Profiled {
    pub frame: VideoFrame,
    /// `None` when `frame` is that reading already.
    pub unmanaged: Option<VideoFrame>,
    pub has_alpha: bool,
    pub pixel_format: String,
    /// `None`: the file has no ICC profile.
    pub status: Option<IccStatus>,
}

/// Converted pictures: premultiplied linear Rec.709.
const WORKING: ColorInfo = ColorInfo { transfer: Transfer::Linear, ..ColorInfo::SRGB_FULL };

fn managed_frame(w: u32, h: u32, linear: Vec<f32>) -> VideoFrame {
    let mut f = VideoFrame::rgba_f32(w, h, linear);
    f.color = WORKING;
    f
}

/// Whether every pixel is neutral (a greyscale profile can then describe it).
fn is_grey(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4).all(|p| p.first() == p.get(1) && p.get(1) == p.get(2))
}

/// The ICC profile of a PNG, JPEG or TIFF file.
pub(crate) fn embedded_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    let format = image::guess_format(bytes).ok()?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::Tiff) {
        return None;
    }
    let mut decoder = image::ImageReader::with_format(Cursor::new(bytes), format).into_decoder().ok()?;
    decoder.icc_profile().ok().flatten().filter(|p| !p.is_empty())
}

/// The ICC profile of a HEIF file's primary picture, and whether `nclx` code points (which take
/// precedence) describe it.
fn heif_icc(bytes: &[u8]) -> Option<(Vec<u8>, bool)> {
    let image = cfa4_heif::parse(bytes).ok()?.primary;
    let icc = image.colour.iter().find_map(|c| match c {
        cfa4_heif::Colour::Icc(p) if !p.is_empty() => Some(p.clone()),
        _ => None,
    })?;
    // 2 = unspecified in ITU-T H.273
    let coded = matches!(image.nclx(), Some(cfa4_heif::Colour::Nclx { primaries, transfer, .. }) if *primaries != 2 && *transfer != 2);
    Some((icc, coded))
}

/// The colour of a PNG's `cICP` chunk, when CFA4 has a colour space for it (full-range RGB).
fn png_cicp(bytes: &[u8]) -> Option<ColorInfo> {
    let mut at = 8usize;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    loop {
        let len = u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize;
        let kind = bytes.get(at.checked_add(4)?..at.checked_add(8)?)?;
        if kind == b"IDAT" || kind == b"IEND" {
            return None;
        }
        if kind == b"cICP" {
            let &[primaries, transfer, matrix, full] = bytes.get(at.checked_add(8)?..at.checked_add(12)?)? else { return None };
            let primaries = Primaries::from_code(primaries)?;
            let transfer = Transfer::from_code(transfer)?;
            let rgb = matrix == 0 && full == 1;
            let color = ColorInfo { primaries, transfer, ..ColorInfo::SRGB_FULL };
            // only combinations a colour space stands for exactly
            let exact = match ColorSpace::from_info(&color) {
                ColorSpace::Rec2100Pq | ColorSpace::Rec2100Hlg => primaries == Primaries::Bt2020,
                ColorSpace::Linear709 => primaries == Primaries::Bt709,
                ColorSpace::Srgb => primaries == Primaries::Bt709,
                ColorSpace::P3D65 => primaries == Primaries::P3D65,
                ColorSpace::Rec2020 | ColorSpace::Rec709 => matches!(primaries, Primaries::Bt709 | Primaries::Bt2020) && transfer == Transfer::Bt709,
                _ => false,
            };
            return (rgb && exact).then_some(color);
        }
        at = at.checked_add(len)?.checked_add(12)?;
    }
}

/// Decode a still that the raster decoders read, with its embedded colour applied.
pub(crate) fn profiled(name: &str, bytes: &[u8]) -> Result<Profiled> {
    let is_heif = heic::sniff(bytes);
    let cicp = png_cicp(bytes);
    let icc = if is_heif {
        heif_icc(bytes)
    } else if crate::tga::sniff(name, bytes) || crate::dpx::sniff(bytes) {
        None
    } else {
        embedded_icc(bytes).map(|p| (p, cicp.is_some()))
    };

    // a picture with more than 8 bits keeps them through the conversion
    let mut deep = None;
    let raster = if icc.is_some() && !is_heif && !ycbcr_tiff::sniff(bytes) {
        let img = image::load_from_memory(bytes).map_err(|e| crate::MediaError::Decode(format!("{name}: {e}")))?;
        let has_alpha = img.color().has_alpha();
        if img.color().bytes_per_pixel() / img.color().channel_count().max(1) > 1 {
            deep = Some(img.to_rgba16().into_raw());
        }
        let rgba = img.to_rgba8();
        super::Raster { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw(), has_alpha }
    } else {
        decode_raster(name, bytes)?
    };
    let (w, h, has_alpha) = (raster.width, raster.height, raster.has_alpha);
    let bits = if deep.is_some() { 16 } else { 8 };
    let pixel_format = format!("{} {bits}-bit", if has_alpha { "RGBA" } else { "RGB" });

    let mut status = None;
    let mut converted = None;
    if let Some((icc, coded)) = icc {
        status = Some(if coded {
            IccStatus::NotUsed
        } else {
            match Profile::parse(&icc, is_grey(&raster.rgba)) {
                None => IccStatus::Unusable,
                Some(p) if p.is_srgb() => IccStatus::Applied(p.name().to_string()),
                Some(p) => {
                    let linear = match &deep {
                        Some(deep) => p.convert_rgba16(deep),
                        None => p.convert_rgba8(&raster.rgba),
                    };
                    match linear {
                        Some(linear) => {
                            converted = Some(managed_frame(w, h, linear));
                            IccStatus::Applied(p.name().to_string())
                        }
                        None => IccStatus::Unusable,
                    }
                }
            }
        });
    }

    let plain = VideoFrame::rgba8(w, h, raster.rgba);
    let (frame, unmanaged) = if let Some(c) = converted {
        (c, Some(plain))
    } else if let Some(color) = cicp.filter(|c| ColorSpace::from_info(c) != ColorSpace::Srgb) {
        let mut tagged = plain.clone();
        tagged.color = color;
        (tagged, Some(plain))
    } else {
        (plain, None)
    };
    Ok(Profiled { frame, unmanaged, has_alpha, pixel_format, status })
}

/// A JPEG XL picture with the profile it carries instead of code points applied.
pub(crate) fn jxl(d: jxl::Decoded, profile: Option<(Vec<u8>, Vec<f32>)>) -> Profiled {
    let jxl::Decoded { frame, has_alpha, pixel_format, .. } = d;
    let mut status = None;
    let mut converted = None;
    if let Some((icc, samples)) = profile {
        let grey = samples.chunks_exact(4).all(|p| p.first() == p.get(1) && p.get(1) == p.get(2));
        status = Some(match Profile::parse(&icc, grey) {
            None => IccStatus::Unusable,
            Some(p) if p.is_srgb() => IccStatus::Applied(p.name().to_string()),
            Some(p) => match p.convert_rgba_f32(&samples) {
                Some(linear) => {
                    converted = Some(managed_frame(frame.width, frame.height, linear));
                    IccStatus::Applied(p.name().to_string())
                }
                None => IccStatus::Unusable,
            },
        });
    }
    let (frame, unmanaged) = match converted {
        Some(c) => (c, Some(frame)),
        None => (frame, None),
    };
    Profiled { frame, unmanaged, has_alpha, pixel_format, status }
}
