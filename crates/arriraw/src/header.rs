//! The 4096-byte ARRIRAW file header (RDD 30 §6.1).
//!
//! The header is ten subheaders in a fixed order; every multi-byte value is little-endian. A field
//! whose bits are all set is unset (RDD 30 §6.1), and a subheader's "defined content length" marks
//! how much of it holds defined fields: later bytes are reserved. This parser reads the fields the
//! reader and the RDD 31 processing need and returns the rest as unset when a (future) header
//! defines fewer fields. It reads no file offset beyond the 4096 bytes it is given.

use crate::error::{Error, Result};
use crate::unpack::MAX_PHOTOSITES;

/// Length of the aggregate header.
pub const HEADER_LEN: usize = 4096;
/// Largest width or height accepted.
pub const MAX_SIDE: u32 = 32768;

const MAGIC: u32 = 0x4952_5241;
const BYTE_ORDER: u32 = 0x7856_3412;
const HEADER_VERSION: u32 = 3;

// Offsets of the subheaders from the start of the file (the sizes of §6.1.1-6.1.10 added up).
const IMAGE_DATA: usize = 16;
const IMAGE_CONTENT: usize = 84;
const CAMERA_DEVICE: usize = 352;
const LENS_DATA: usize = 880;
const CLIP_INFO: usize = 1264;
// The subheader lengths as documented.
const IMAGE_DATA_LEN: usize = 68;
const IMAGE_CONTENT_LEN: usize = 268;
const CAMERA_DEVICE_LEN: usize = 528;
const LENS_DATA_LEN: usize = 200;
const CLIP_INFO_LEN: usize = 552;

/// Whether `bytes` begin like an ARRIRAW file (the magic number).
pub fn is_arriraw(bytes: &[u8]) -> bool {
    bytes.get(..4).is_some_and(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == MAGIC)
}

/// A rectangle on the stored photosite array (RDD 30 §6.1.2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// The Image Data Information subheader (§6.1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageData {
    /// Stored photosite columns.
    pub width: u32,
    /// Stored photosite rows.
    pub height: u32,
    /// Area passed to downstream processing after reconstruction.
    pub active: Rect,
    /// Active area plus the photosites that help reconstruct it.
    pub full: Rect,
    /// Offset from the start of the file to the stored photosite data.
    pub data_offset: u32,
    /// Size in bytes of the stored photosite data.
    pub data_size: u32,
}

/// The Image Content Information subheader (§6.1.3); `None` where the field is unset or beyond
/// the defined content.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageContent {
    /// 4 for the layout this reader knows.
    pub color_processing_version: Option<u32>,
    /// Correlated colour temperature set on the camera, kelvin.
    pub white_balance_cct: Option<u32>,
    /// Green/magenta tint.
    pub tint: Option<f32>,
    /// White balance factors red, green, blue (green is 1.0).
    pub white_balance: Option<[f32; 3]>,
    /// Whether the stored data already carry the white balance factors (0 for this layout).
    pub white_balance_baked: Option<bool>,
    /// Exposure index set on the camera.
    pub exposure_index: Option<u32>,
    /// The 3 x 4 colour matrix, row by row; the first three columns are the sensor-to-ARRI Wide
    /// Gamut matrix of RDD 31 §5.4.
    pub color_matrix: Option<[f32; 12]>,
    /// Default target colour space of the nominal processing.
    pub target_color_space: Option<u32>,
    /// Horizontal stretch of anamorphic lenses.
    pub pixel_aspect: Option<f32>,
    /// 0 none, 1 flop, 2 flip, 3 both (display only).
    pub flip_flop: Option<u32>,
}

/// Timecode of the Timecode subsubheader (§6.1.4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timecode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub drop_frame: bool,
    /// Thousandths of a frame per second.
    pub timebase_milli: Option<u32>,
}

/// The Camera Device Information subheader (§6.1.4), the commonly used fields.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraDevice {
    /// 2 for ALEXA.
    pub camera_type_id: Option<u32>,
    pub serial_number: Option<u32>,
    /// Microseconds.
    pub exposure_time_us: Option<u32>,
    /// Thousandths of a degree.
    pub shutter_angle_mdeg: Option<u32>,
    /// Capture rate, thousandths of a frame per second.
    pub sensor_fps_milli: Option<u32>,
    /// Intended playback rate, thousandths of a frame per second.
    pub project_fps_milli: Option<u32>,
    pub master_timecode: Option<Timecode>,
    pub camera_type: String,
}

/// The parts of the Lens Data Information subheader (§6.1.5) the processing needs.
#[derive(Clone, Debug, PartialEq)]
pub struct LensData {
    /// 0 none, 1 an ALEXA Studio ND Type 1 filter (selects the matrix table of RDD 31 §5.4).
    pub nd_filter_type: Option<u16>,
    /// Thousandths of optical density.
    pub nd_filter_density: Option<u16>,
    /// Microns; `None` when unknown.
    pub focal_length_um: Option<u32>,
    pub lens_model: String,
}

/// Names of the Clip Information subheader (§6.1.7).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ClipInfo {
    pub reel_name: String,
    pub scene_name: String,
    pub take_name: String,
    pub camera_clip_name: String,
}

/// A parsed ARRIRAW header.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub image: ImageData,
    pub content: ImageContent,
    pub camera: CameraDevice,
    pub lens: LensData,
    pub clip: ClipInfo,
}

/// A subheader window: reads inside its defined content length only.
struct Sub<'a> {
    bytes: &'a [u8],
    /// Start of the subheader in `bytes`.
    base: usize,
    /// Defined content length (clamped to the subheader's documented size).
    defined: usize,
}

impl<'a> Sub<'a> {
    fn new(bytes: &'a [u8], base: usize, size: usize) -> Self {
        let defined =
            base.checked_add(0).and_then(|b| bytes.get(b..b + 4)).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).unwrap_or(0).min(size);
        Sub { bytes, base, defined }
    }

    fn raw(&self, off: usize, len: usize) -> Option<&'a [u8]> {
        if off.checked_add(len)? > self.defined {
            return None;
        }
        self.bytes.get(self.base + off..self.base + off + len)
    }

    /// A `u32` field; all bits set means unset.
    fn u32(&self, off: usize) -> Option<u32> {
        let b = self.raw(off, 4)?;
        let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        (v != u32::MAX).then_some(v)
    }

    /// A `u32` field where all bits set is a meaningful value.
    fn u32_any(&self, off: usize) -> Option<u32> {
        let b = self.raw(off, 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u16(&self, off: usize) -> Option<u16> {
        let b = self.raw(off, 2)?;
        let v = u16::from_le_bytes([b[0], b[1]]);
        (v != u16::MAX).then_some(v)
    }

    /// An `R32` field; unset or not finite gives `None`.
    fn f32(&self, off: usize) -> Option<f32> {
        let v = f32::from_bits(self.u32(off)?);
        v.is_finite().then_some(v)
    }

    /// A null or field-size terminated string (§3.2).
    fn string(&self, off: usize, len: usize) -> String {
        let Some(b) = self.raw(off, len) else { return String::new() };
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).into_owned()
    }

    fn rect(&self, off: usize) -> Option<Rect> {
        Some(Rect { left: self.u32_any(off)?, top: self.u32_any(off + 4)?, width: self.u32_any(off + 8)?, height: self.u32_any(off + 12)? })
    }

    fn timecode(&self, off: usize) -> Option<Timecode> {
        let tc = self.u32_any(off)?;
        let bcd = |b: u32| -> Option<u8> {
            let (hi, lo) = ((b >> 4) & 0xF, b & 0xF);
            (hi <= 9 && lo <= 9).then_some((hi * 10 + lo) as u8)
        };
        Some(Timecode {
            hours: bcd(tc >> 24)?,
            minutes: bcd((tc >> 16) & 0xFF)?,
            seconds: bcd((tc >> 8) & 0xFF)?,
            frames: bcd(tc & 0xFF)?,
            drop_frame: self.u32_any(off + 12)? == 1,
            timebase_milli: self.u32(off + 8),
        })
    }
}

fn rect_inside(r: Rect, width: u32, height: u32) -> bool {
    r.width > 0 && r.height > 0 && r.left.checked_add(r.width).is_some_and(|x| x <= width) && r.top.checked_add(r.height).is_some_and(|y| y <= height)
}

/// Parse the header at the start of `bytes` (a whole file or just its first 4096 bytes).
pub fn parse_header(bytes: &[u8]) -> Result<Header> {
    if !is_arriraw(bytes) {
        return Err(Error::NotArriRaw);
    }
    if bytes.len() < HEADER_LEN {
        return Err(Error::Truncated { what: "ARRIRAW header", need: HEADER_LEN, have: bytes.len() });
    }
    let root = |off: usize| u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
    if root(4) != BYTE_ORDER {
        return Err(Error::Invalid("byte order field"));
    }
    if root(8) as usize != HEADER_LEN {
        return Err(Error::Unsupported { what: "header size", value: u64::from(root(8)) });
    }
    if root(12) != HEADER_VERSION {
        return Err(Error::Unsupported { what: "header version", value: u64::from(root(12)) });
    }

    let img = Sub::new(bytes, IMAGE_DATA, IMAGE_DATA_LEN);
    let (Some(width), Some(height)) = (img.u32(4), img.u32(8)) else { return Err(Error::Missing("image width and height")) };
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || (width as usize).saturating_mul(height as usize) > MAX_PHOTOSITES {
        return Err(Error::TooLarge { width: u64::from(width), height: u64::from(height) });
    }
    match img.u32(12) {
        Some(1) => {}
        other => return Err(Error::Unsupported { what: "image data information version", value: u64::from(other.unwrap_or(u32::MAX)) }),
    }
    match img.u32(16) {
        Some(1) => {}
        other => return Err(Error::Unsupported { what: "data space", value: u64::from(other.unwrap_or(u32::MAX)) }),
    }
    let (Some(active), Some(full)) = (img.rect(20), img.rect(36)) else { return Err(Error::Missing("active and full image area")) };
    if !rect_inside(active, width, height) || !rect_inside(full, width, height) {
        return Err(Error::Invalid("image area outside the photosite array"));
    }
    let (Some(data_offset), Some(data_size)) = (img.u32(52), img.u32(56)) else { return Err(Error::Missing("image data offset and size")) };
    if (data_offset as usize) < HEADER_LEN {
        return Err(Error::Invalid("image data offset inside the header"));
    }
    let image = ImageData { width, height, active, full, data_offset, data_size };

    let c = Sub::new(bytes, IMAGE_CONTENT, IMAGE_CONTENT_LEN);
    let color_matrix = (0..12).map(|i| c.f32(44 + 4 * i)).collect::<Option<Vec<f32>>>().and_then(|v| <[f32; 12]>::try_from(v).ok());
    let white_balance = match (c.f32(16), c.f32(20), c.f32(24)) {
        (Some(r), Some(g), Some(b)) => Some([r, g, b]),
        _ => None,
    };
    let content = ImageContent {
        color_processing_version: c.u32(4),
        white_balance_cct: c.u32(8),
        tint: c.f32(12),
        white_balance,
        white_balance_baked: c.u32(28).map(|v| v != 0),
        exposure_index: c.u32(32),
        color_matrix,
        target_color_space: c.u32(104),
        pixel_aspect: c.f32(112),
        flip_flop: c.u32(116),
    };

    let d = Sub::new(bytes, CAMERA_DEVICE, CAMERA_DEVICE_LEN);
    let camera = CameraDevice {
        camera_type_id: d.u32(4),
        serial_number: d.u32(16),
        exposure_time_us: d.u32(44),
        shutter_angle_mdeg: d.u32(48),
        sensor_fps_milli: d.u32(64),
        project_fps_milli: d.u32(68),
        master_timecode: d.timecode(72),
        camera_type: d.string(316, 8),
    };

    let l = Sub::new(bytes, LENS_DATA, LENS_DATA_LEN);
    let lens = LensData {
        nd_filter_type: l.u16(24),
        nd_filter_density: l.u16(26),
        focal_length_um: l.u32_any(12).filter(|&v| v != 0 && v != u32::MAX),
        lens_model: l.string(40, 32),
    };

    let k = Sub::new(bytes, CLIP_INFO, CLIP_INFO_LEN);
    let clip = ClipInfo { reel_name: k.string(8, 8), scene_name: k.string(16, 16), take_name: k.string(32, 8), camera_clip_name: k.string(424, 24) };

    Ok(Header { image, content, camera, lens, clip })
}

/// A synthetic header builder shared by the unit and integration tests.
#[cfg(test)]
pub mod testing {
    use super::*;

    /// Fields of a test header.
    #[derive(Clone, Debug)]
    pub struct Spec {
        pub width: u32,
        pub height: u32,
        pub data_offset: u32,
        pub data_size: u32,
        pub cct: u32,
        pub ei: u32,
        pub wb: [f32; 3],
        pub matrix: Option<[f32; 12]>,
        pub nd_filter: u16,
    }

    impl Default for Spec {
        fn default() -> Self {
            Spec { width: 16, height: 8, data_offset: 4096, data_size: 0, cct: 5600, ei: 800, wb: [1.644962, 1.0, 1.366723], matrix: None, nd_filter: 0 }
        }
    }

    fn put(h: &mut [u8], off: usize, v: u32) {
        h[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A 4096-byte header laid out as RDD 30 §6.1.
    pub fn build(s: &Spec) -> Vec<u8> {
        let mut h = vec![0u8; HEADER_LEN];
        put(&mut h, 0, MAGIC);
        put(&mut h, 4, BYTE_ORDER);
        put(&mut h, 8, HEADER_LEN as u32);
        put(&mut h, 12, HEADER_VERSION);
        let i = IMAGE_DATA;
        put(&mut h, i, 60);
        put(&mut h, i + 4, s.width);
        put(&mut h, i + 8, s.height);
        put(&mut h, i + 12, 1);
        put(&mut h, i + 16, 1);
        for (k, v) in [0, 0, s.width, s.height].into_iter().enumerate() {
            put(&mut h, i + 20 + 4 * k, v);
            put(&mut h, i + 36 + 4 * k, v);
        }
        put(&mut h, i + 52, s.data_offset);
        put(&mut h, i + 56, s.data_size);
        let c = IMAGE_CONTENT;
        put(&mut h, c, 224);
        put(&mut h, c + 4, 4);
        put(&mut h, c + 8, s.cct);
        put(&mut h, c + 12, 0f32.to_bits());
        for k in 0..3 {
            put(&mut h, c + 16 + 4 * k, s.wb[k].to_bits());
        }
        put(&mut h, c + 28, 0);
        put(&mut h, c + 32, s.ei);
        for k in 0..12 {
            let v = s.matrix.map_or(u32::MAX, |m| m[k].to_bits());
            put(&mut h, c + 44 + 4 * k, v);
        }
        put(&mut h, c + 112, 1f32.to_bits());
        put(&mut h, c + 116, 0);
        let d = CAMERA_DEVICE;
        put(&mut h, d, 408);
        put(&mut h, d + 4, 2);
        put(&mut h, d + 64, 24000);
        put(&mut h, d + 68, 24000);
        put(&mut h, d + 72, 0x0102_0304);
        put(&mut h, d + 80, 24000);
        h[d + 316..d + 322].copy_from_slice(b"ALEXA\0");
        let l = LENS_DATA;
        put(&mut h, l, 116);
        h[l + 24..l + 26].copy_from_slice(&s.nd_filter.to_le_bytes());
        put(&mut h, l + 12, 35_000);
        h[l + 40..l + 46].copy_from_slice(b"Master");
        let k = CLIP_INFO;
        put(&mut h, k, 448);
        h[k + 8..k + 13].copy_from_slice(b"A001\0");
        h[k + 16..k + 19].copy_from_slice(b"12A");
        h[k + 32..k + 33].copy_from_slice(b"3");
        h
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Spec, build};
    use super::*;

    #[test]
    fn subheader_offsets_add_up_to_the_header() {
        assert_eq!(16 + IMAGE_DATA_LEN, IMAGE_CONTENT);
        assert_eq!(IMAGE_CONTENT + IMAGE_CONTENT_LEN, CAMERA_DEVICE);
        assert_eq!(CAMERA_DEVICE + CAMERA_DEVICE_LEN, LENS_DATA);
        // lens 200, VFX 184, then the clip information subheader
        assert_eq!(LENS_DATA + LENS_DATA_LEN + 184, CLIP_INFO);
        // clip 552, sound 220, camera information 84, ARRI reserved 1976
        assert_eq!(CLIP_INFO + CLIP_INFO_LEN + 220 + 84 + 1976, HEADER_LEN);
    }

    #[test]
    fn parses_a_synthetic_header() {
        let h = parse_header(&build(&Spec::default())).unwrap();
        assert_eq!((h.image.width, h.image.height), (16, 8));
        assert_eq!(h.image.active, Rect { left: 0, top: 0, width: 16, height: 8 });
        assert_eq!(h.content.white_balance, Some([1.644962, 1.0, 1.366723]));
        assert_eq!((h.content.white_balance_cct, h.content.exposure_index), (Some(5600), Some(800)));
        assert_eq!(h.content.color_matrix, None, "an all-ones matrix is unset");
        assert_eq!(h.camera.camera_type, "ALEXA");
        assert_eq!(h.camera.sensor_fps_milli, Some(24000));
        let tc = h.camera.master_timecode.unwrap();
        assert_eq!((tc.hours, tc.minutes, tc.seconds, tc.frames, tc.drop_frame), (1, 2, 3, 4, false));
        assert_eq!(h.lens.focal_length_um, Some(35_000));
        assert_eq!(h.lens.lens_model, "Master");
        assert_eq!((h.clip.reel_name.as_str(), h.clip.scene_name.as_str(), h.clip.take_name.as_str()), ("A001", "12A", "3"));
    }

    #[test]
    fn refuses_bad_roots_and_geometry() {
        let good = build(&Spec::default());
        assert_eq!(parse_header(&good[..100]), Err(Error::Truncated { what: "ARRIRAW header", need: 4096, have: 100 }));
        assert_eq!(parse_header(b"RIFF....").unwrap_err(), Error::NotArriRaw);
        let mut b = good.clone();
        b[12] = 2;
        assert!(matches!(parse_header(&b), Err(Error::Unsupported { what: "header version", .. })));
        let mut b = good.clone();
        b[4] = 0;
        assert!(parse_header(&b).is_err());
        for (spec, what) in [
            (Spec { width: 0, ..Spec::default() }, "zero width"),
            (Spec { width: u32::MAX - 1, ..Spec::default() }, "huge width"),
            (Spec { width: 30000, height: 30000, ..Spec::default() }, "too many photosites"),
            (Spec { data_offset: 100, ..Spec::default() }, "data inside the header"),
        ] {
            assert!(parse_header(&build(&spec)).is_err(), "{what}");
        }
        // an active area beyond the array
        let mut b = good;
        b[IMAGE_DATA + 20 + 8..IMAGE_DATA + 20 + 12].copy_from_slice(&17u32.to_le_bytes());
        assert_eq!(parse_header(&b), Err(Error::Invalid("image area outside the photosite array")));
    }

    #[test]
    fn a_short_defined_content_leaves_later_fields_unset() {
        let mut b = build(&Spec::default());
        // image content defines only the first 40 bytes
        b[IMAGE_CONTENT..IMAGE_CONTENT + 4].copy_from_slice(&40u32.to_le_bytes());
        let h = parse_header(&b).unwrap();
        assert_eq!(h.content.exposure_index, Some(800));
        assert_eq!(h.content.color_matrix, None);
        assert_eq!(h.content.pixel_aspect, None);
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let good = build(&Spec::default());
        for _ in 0..2000 {
            let mut b = good.clone();
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let i = (seed % 4096) as usize;
                b[i] = (seed >> 24) as u8;
            }
            let _ = parse_header(&b);
        }
    }
}
