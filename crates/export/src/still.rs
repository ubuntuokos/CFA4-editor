//! Single-frame formats and true per-channel depth, separate from sequence export settings.
use crate::{ExportError, Format, Result};
use cfa4_render::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillFormat {
    Png,
    Tiff,
    Bmp,
    Jpeg,
    Webp,
    Heic,
    Heif,
    /// JPEG with an HDR gain map (Ultra HDR / ISO 21496-1): an SDR picture every viewer shows,
    /// which HDR displays brighten back to the frame's highlights (F2g-2).
    UltraHdr,
}
impl StillFormat {
    pub const ALL: [Self; 8] = [Self::Png, Self::Jpeg, Self::Tiff, Self::Bmp, Self::Webp, Self::Heic, Self::Heif, Self::UltraHdr];
    pub fn parse(name: &str) -> Result<Self> {
        match name.to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "tif" | "tiff" => Ok(Self::Tiff),
            "bmp" => Ok(Self::Bmp),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            "heic" => Ok(Self::Heic),
            "heif" | "hif" => Ok(Self::Heif),
            "ultrahdr" | "uhdr" => Ok(Self::UltraHdr),
            _ => Err(ExportError::Unsupported("still format must be png, jpeg, tiff, bmp, webp, heic, heif or ultrahdr".into())),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Tiff => "TIFF",
            Self::Bmp => "BMP",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Heic => "HEIC",
            Self::Heif => "HEIF",
            Self::UltraHdr => "JPEG + gain map (Ultra HDR)",
        }
    }
    /// The name [`Self::parse`] takes and dialogs send: the extension, except for Ultra HDR, which
    /// shares `.jpg` with plain JPEG.
    pub fn id(self) -> &'static str {
        match self {
            Self::UltraHdr => "ultrahdr",
            f => f.extension(),
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Heic => "heic",
            Self::Heif => "heif",
            Self::UltraHdr => "jpg",
        }
    }
    pub fn supports_16(self) -> bool {
        matches!(self, Self::Png | Self::Tiff | Self::Heic | Self::Heif)
    }
}

/// What Export Frame may choose besides format and depth (CFA4-LOSSLESS-MEDIA-TOOLS-001 K7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StillOptions {
    /// JPEG quality, 1 to 100 (default 95). Other formats have no quality: asking for one is an error.
    pub quality: Option<u8>,
    /// Output size in pixels, resampled from the full-resolution frame; both sides are given.
    pub size: Option<(u32, u32)>,
}

/// The size that keeps the picture's shape when only one side is asked for.
pub fn fit_size(src_w: u32, src_h: u32, width: Option<u32>, height: Option<u32>) -> Option<(u32, u32)> {
    let scaled = |a: u32, num: u32, den: u32| -> Option<u32> {
        let v = (u64::from(a) * u64::from(num) + u64::from(den) / 2) / u64::from(den.max(1));
        u32::try_from(v.max(1)).ok()
    };
    match (width, height) {
        (None, None) => None,
        (Some(w), Some(h)) => Some((w, h)),
        (Some(w), None) => Some((w, scaled(src_h, w, src_w)?)),
        (None, Some(h)) => Some((scaled(src_w, h, src_h)?, h)),
    }
}

/// One axis of a resample: for each output position the source positions and weights. Shrinking
/// averages the covered source area (no aliasing); enlarging interpolates between pixel centres.
fn axis_weights(src: usize, dst: usize) -> Vec<Vec<(usize, f32)>> {
    let ratio = src as f64 / dst as f64;
    (0..dst)
        .map(|i| {
            if dst < src {
                let (a, b) = (i as f64 * ratio, (i + 1) as f64 * ratio);
                let first = a.floor() as usize;
                let last = (b.ceil() as usize).min(src);
                (first..last)
                    .map(|k| {
                        let cover = (b.min((k + 1) as f64) - a.max(k as f64)).max(0.0);
                        (k, (cover / ratio) as f32)
                    })
                    .collect()
            } else {
                let c = ((i as f64 + 0.5) * ratio - 0.5).clamp(0.0, (src - 1) as f64);
                let k = c.floor() as usize;
                let f = (c - k as f64) as f32;
                if k + 1 < src && f > 0.0 { vec![(k, 1.0 - f), (k + 1, f)] } else { vec![(k, 1.0)] }
            }
        })
        .collect()
}

/// Resample the linear premultiplied float image to `w` x `h` (a new image; the source is kept).
pub fn resize(image: &Image, w: usize, h: usize) -> Result<Image> {
    let bad = || ExportError::Encode("invalid still image dimensions or pixel buffer".into());
    if w == 0 || h == 0 || image.w == 0 || image.h == 0 || image.px.len() != image.w.checked_mul(image.h).and_then(|n| n.checked_mul(4)).ok_or_else(bad)? {
        return Err(bad());
    }
    let (wu, hu) = (u32::try_from(w).map_err(|_| bad())?, u32::try_from(h).map_err(|_| bad())?);
    cfa4_project::validate_frame_size(wu, hu).map_err(|_| bad())?;
    let (xw, yw) = (axis_weights(image.w, w), axis_weights(image.h, h));
    // horizontal pass over the source rows, then vertical over the columns
    let mut mid = vec![0f32; w.checked_mul(image.h).and_then(|n| n.checked_mul(4)).ok_or_else(bad)?];
    for y in 0..image.h {
        for (x, taps) in xw.iter().enumerate() {
            for c in 0..4 {
                mid[(y * w + x) * 4 + c] = taps.iter().map(|&(k, wt)| image.px[(y * image.w + k) * 4 + c] * wt).sum();
            }
        }
    }
    let mut px = vec![0f32; w.checked_mul(h).and_then(|n| n.checked_mul(4)).ok_or_else(bad)?];
    for (y, taps) in yw.iter().enumerate() {
        for x in 0..w {
            for c in 0..4 {
                px[(y * w + x) * 4 + c] = taps.iter().map(|&(k, wt)| mid[(k * w + x) * 4 + c] * wt).sum();
            }
        }
    }
    Ok(Image { w, h, px })
}

/// Quantize the original float image directly, never pad an 8-bit image to 16 bits.
pub fn encode(image: &Image, format: StillFormat, depth: u8) -> Result<Vec<u8>> {
    encode_with(image, format, depth, StillOptions::default())
}

/// [`encode`] with a chosen JPEG quality and output size.
pub fn encode_with(image: &Image, format: StillFormat, depth: u8, opts: StillOptions) -> Result<Vec<u8>> {
    if let Some(q) = opts.quality {
        if format != StillFormat::Jpeg {
            return Err(ExportError::Unsupported(format!("{} has no quality setting: only JPEG does (WebP stills are lossless)", format.label())));
        }
        if !(1..=100).contains(&q) {
            return Err(ExportError::Unsupported("JPEG quality must be 1 to 100".into()));
        }
    }
    if let Some((w, h)) = opts.size {
        let resized = resize(image, w as usize, h as usize)?;
        return encode_with(&resized, format, depth, StillOptions { size: None, ..opts });
    }
    let quality = opts.quality.unwrap_or(95);
    if !matches!(depth, 8 | 16) || (depth == 16 && !format.supports_16()) {
        return Err(ExportError::Unsupported("16-bit stills require PNG, TIFF, HEIC or HEIF; JPEG, Ultra HDR, BMP and WebP support 8 bits per channel".into()));
    }
    let bad = || ExportError::Encode("invalid still image dimensions or pixel buffer".into());
    let w = u32::try_from(image.w).map_err(|_| bad())?;
    let h = u32::try_from(image.h).map_err(|_| bad())?;
    cfa4_project::validate_frame_size(w, h).map_err(|_| bad())?;
    let samples = image.w.checked_mul(image.h).and_then(|n| n.checked_mul(4)).ok_or_else(bad)?;
    if image.px.len() != samples {
        return Err(bad());
    }
    let err = |e: image::ImageError| ExportError::Encode(e.to_string());
    if format == StillFormat::UltraHdr {
        return crate::still_gainmap::encode(image, w, h);
    }
    // HEIC/HEIF Export Frame uses the local libheif HEVC encoder through
    // an intermediate PNG. This does not add a video/sequence preset.
    if matches!(format, StillFormat::Heic | StillFormat::Heif) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let png = encode(image, StillFormat::Png, depth)?;
            return cfa4_media::still::heif::encode_png(&png).map_err(|e| ExportError::Encode(e.to_string()));
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        return Err(ExportError::Unsupported("HEIC/HEIF export is supported on Linux AMD64 only".into()));
    }
    if depth == 8 {
        let rgba = image.to_rgba8();
        if format == StillFormat::Jpeg {
            let rgb: Vec<u8> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let [r, g, b, _] = *p;
                    [r, g, b]
                })
                .collect();
            let mut out = Vec::new();
            image::ImageEncoder::write_image(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality), &rgb, w, h, image::ExtendedColorType::Rgb8)
                .map_err(err)?;
            return Ok(out);
        }
        if format == StillFormat::Webp {
            let mut out = Vec::new();
            image::ImageEncoder::write_image(image::codecs::webp::WebPEncoder::new_lossless(&mut out), &rgba, w, h, image::ExtendedColorType::Rgba8)
                .map_err(err)?;
            return Ok(out);
        }
        let f = match format {
            StillFormat::Png => Format::PngSequence,
            StillFormat::Tiff => Format::TiffSequence,
            _ => Format::BmpSequence,
        };
        // 8-bit TIFF and BMP stay RGB, as Export Frame wrote them before; PNG and 16-bit output keep alpha.
        return crate::encode_still(f, rgba, w, h, format == StillFormat::Png);
    }
    let capacity = samples.checked_mul(2).ok_or_else(bad)?;
    let mut bytes = Vec::with_capacity(capacity);
    for pixel in image.px.as_chunks::<4>().0 {
        let [r, g, b, a] = *pixel;
        let a = if a.is_finite() { a.clamp(0.0, 1.0) } else { 0.0 };
        let encode_channel = |v: f32| {
            let v = if a > 0.0 && v.is_finite() { cfa4_color::linear_to_srgb(v / a).clamp(0.0, 1.0) } else { 0.0 };
            (v * 65535.0 + 0.5) as u16
        };
        for v in [encode_channel(r), encode_channel(g), encode_channel(b), (a * 65535.0 + 0.5) as u16] {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        StillFormat::Png => {
            image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut out), &bytes, w, h, image::ExtendedColorType::Rgba16).map_err(err)?
        }
        StillFormat::Tiff => {
            image::ImageEncoder::write_image(image::codecs::tiff::TiffEncoder::new(&mut out), &bytes, w, h, image::ExtendedColorType::Rgba16).map_err(err)?
        }
        _ => return Err(ExportError::Unsupported("16-bit still format".into())),
    }
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, v: [f32; 4]) -> Image {
        Image { w, h, px: (0..w * h).flat_map(|_| v).collect() }
    }

    #[test]
    fn resize_keeps_a_flat_colour_and_the_total_in_both_directions() {
        let img = flat(7, 5, [0.2, 0.4, 0.6, 1.0]);
        for (w, h) in [(3, 2), (14, 10), (7, 1), (1, 5), (7, 5)] {
            let r = resize(&img, w, h).unwrap();
            assert_eq!((r.w, r.h, r.px.len()), (w, h, w * h * 4));
            for p in r.px.chunks(4) {
                for (a, b) in p.iter().zip([0.2, 0.4, 0.6, 1.0]) {
                    assert!((a - b).abs() < 1e-5, "{w}x{h}: {p:?}");
                }
            }
        }
        // shrinking averages: black and white halves meet in the middle grey
        let two = Image { w: 2, h: 1, px: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0] };
        assert!((resize(&two, 1, 1).unwrap().px[0] - 0.5).abs() < 1e-6);
        assert!(resize(&img, 0, 3).is_err());
    }

    #[test]
    fn fit_size_keeps_the_shape_and_never_reaches_zero() {
        assert_eq!(fit_size(1920, 1080, Some(960), None), Some((960, 540)));
        assert_eq!(fit_size(1920, 1080, None, Some(540)), Some((960, 540)));
        assert_eq!(fit_size(1920, 1080, Some(100), Some(7)), Some((100, 7)));
        assert_eq!(fit_size(1920, 1080, None, None), None);
        assert_eq!(fit_size(1000, 1, Some(10), None), Some((10, 1)));
    }

    #[test]
    fn webp_stills_are_lossless_8_bit_and_quality_belongs_to_jpeg_only() {
        let img = Image { w: 2, h: 1, px: vec![0.5, 0.25, 0.125, 1.0, 0.0, 1.0, 0.0, 0.5] };
        let bytes = encode(&img, StillFormat::Webp, 8).unwrap();
        let back = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(back.into_raw(), img.to_rgba8());
        assert!(encode(&img, StillFormat::Webp, 16).is_err());
        let q = |f, v| encode_with(&img, f, 8, StillOptions { quality: Some(v), size: None });
        assert!(q(StillFormat::Jpeg, 50).is_ok());
        assert!(q(StillFormat::Jpeg, 0).is_err() && q(StillFormat::Jpeg, 101).is_err());
        assert!(q(StillFormat::Webp, 50).is_err() && q(StillFormat::Png, 50).is_err());
        assert_eq!(StillFormat::parse("WEBP").unwrap().extension(), "webp");
    }
    #[test]
    fn sixteen_bit_stills_preserve_sub_eight_bit_precision_and_alpha() {
        let img = Image { w: 2, h: 1, px: vec![0.101, 0.203, 0.307, 1.0, 0.101 / 2.0, 0.203 / 2.0, 0.307 / 2.0, 0.5] };
        for format in [StillFormat::Png, StillFormat::Tiff] {
            let bytes = encode(&img, format, 16).unwrap();
            let decoded = image::load_from_memory(&bytes).unwrap();
            assert_eq!(decoded.color(), image::ColorType::Rgba16);
            let px = decoded.to_rgba16();
            let a = px.get_pixel(0, 0).0;
            let b = px.get_pixel(1, 0).0;
            assert_ne!(a[0] % 257, 0, "must not be padded 8-bit values");
            assert_eq!(&a[..3], &b[..3]);
            assert_eq!(b[3], 32768);
        }
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn heic_heif_single_frame_exports_round_trip() {
        if !cfa4_testkit::oracle::on_path_or_skip(
            "heic_heif_single_frame_exports_round_trip",
            &["heif-enc", "heif-dec"],
            "Ubuntu packages libheif-examples, libheif-plugin-x265, libheif-plugin-libde265",
        ) {
            return;
        }
        let source = Image::filled(64, 64, [0.25, 0.4, 0.6, 1.0]);
        for format in [StillFormat::Heic, StillFormat::Heif] {
            assert_eq!(StillFormat::parse(format.extension()).unwrap(), format);
            for depth in [8, 16] {
                let encoded = encode(&source, format, depth).expect("local heif-enc and x265 plugin required");
                assert!(cfa4_media::still::heif::sniff(&encoded));
                let decoded = cfa4_media::still::heif::decode("export.heic", &encoded).expect("libheif HEIC output must decode");
                assert_eq!((decoded.width, decoded.height), (64, 64));
            }
        }
    }

    #[test]
    fn jpeg_and_bmp_are_eight_bit_and_invalid_buffers_are_errors() {
        let image = Image::filled(2, 2, [0.2, 0.3, 0.4, 1.0]);
        for format in [StillFormat::Jpeg, StillFormat::Bmp] {
            let bytes = encode(&image, format, 8).unwrap();
            assert_eq!(image::load_from_memory(&bytes).unwrap().color(), image::ColorType::Rgb8);
            assert!(encode(&image, format, 16).is_err());
        }
        assert!(encode(&Image { w: 2, h: 2, px: vec![] }, StillFormat::Png, 16).is_err());
        assert!(encode(&image, StillFormat::Png, 12).is_err());
    }
}
