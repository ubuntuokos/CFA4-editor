//! DPX (`.dpx`) stills, decoded clean-room from SMPTE ST 268 (Digital Picture Exchange).
//!
//! The first image element is decoded: luma, RGB, RGBA, ABGR, or Y'CbCr (CbYCrY 4:2:2, CbYACrYA
//! 4:2:2:4, CbYCr 4:4:4, CbYCrA 4:4:4:4), 8, 10, 12 or 16 bits per component, big-endian (`SDPX`) or
//! little-endian (`XPDS`) files. 10-bit components are filled into 32-bit words (packing 1, method
//! A: two padding bits at the bottom; packing 2, method B: at the top), 12-bit components fill
//! 16-bit words the same two ways; packed 10/12-bit components (packing 0) follow each other with no
//! padding, the first in the low bits of a 32-bit word, a component crossing into the next word
//! continuing in its low bits. Scan lines start on a 32-bit boundary and may carry end-of-line
//! padding. Orientations 0–3 (either scan direction, either line order) are honoured.
//! [`decode_deep`] keeps 10, 12 and 16-bit components as stored (planar R'G'B' or Y'CbCr, with
//! the time code and frame rate of the television / film headers); [`decode`] maps RGB and luma
//! code values linearly onto 8 bits (full range). A logarithmic (printing density) transfer is
//! shown as stored, without a film-log conversion, and tagged in the media info's pixel format
//! ("RGB 10-bit, printing density" / "..., log"): the Cineon Converter effect converts it. Y'CbCr is converted with the matrix the
//! colorimetric field names (BT.709, or BT.601 for the 601 and composite video codes; by picture
//! size when unspecified), in video range unless the reference low / high data codes span the
//! whole code range; 4:2:2 chroma is shared by the two pixels of a pair.
//!
//! High dynamic range files (SMPTE ST 268-2, version `V2.0HDR`) are read too: the datum mapping
//! direction (field 16.2) says whether the first datum of a 32-bit word sits in its low bits
//! (0) or its high bits (1, what every earlier file does); the transfer (BT.2020, PQ, HLG, sRGB)
//! and colorimetric (BT.2020, P3 D65) extensions set the frame's [`ColorInfo`] and are tagged in
//! the media info's pixel format; and bit depth 253 (binary16 half-float RGB / RGBA) is decoded
//! to linear float frames.
//!
//! Not decoded (an "unsupported" error): run-length encoded elements, 1-bit components, half-float
//! Y'CbCr, ICTCP and BT.2020 constant-luminance signals, transposed orientations.

use std::sync::Arc;

use cfa4_color::{ColorInfo, Matrix, Primaries, Range, Transfer, linear_to_srgb, normalize_c, normalize_y, to_linear, ycbcr_to_rgb};
use cfa4_frame::{Chroma, PixelData, VideoFrame};
use cfa4_time::FrameRate;

use crate::still::{DEFAULT_STILL_DURATION, Raster, StillSource, Timing};
use crate::{MediaError, MediaInfo, MediaKind, Result, VideoStreamInfo};

/// Generic file + image information header: everything we read lies below this.
const HEADER: usize = 1408;
/// First image element of the image information header (72 bytes each).
const ELEMENT: usize = 780;
/// Largest picture we decode (16384 × 16384): bounds the allocation a header can ask for.
const MAX_PIXELS: usize = 1 << 28;
/// "Undefined" value of numeric header fields.
const UNDEFINED: u32 = u32::MAX;

fn err(name: &str, what: &str) -> MediaError {
    MediaError::Decode(format!("{name}: DPX: {what}"))
}

fn unsupported(name: &str, what: String) -> MediaError {
    MediaError::Unsupported(format!("{name}: DPX {what}"))
}

/// Whether `bytes` starts with the DPX magic number in either byte order.
pub fn sniff(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SDPX") || bytes.starts_with(b"XPDS")
}

/// Header and sample reads in the file's byte order.
#[derive(Clone, Copy)]
struct Order {
    big: bool,
}

impl Order {
    fn u16(self, b: &[u8], at: usize) -> u16 {
        let v = [b.get(at).copied().unwrap_or(0), b.get(at + 1).copied().unwrap_or(0)];
        if self.big { u16::from_be_bytes(v) } else { u16::from_le_bytes(v) }
    }

    fn u32(self, b: &[u8], at: usize) -> u32 {
        let v = core::array::from_fn(|i| b.get(at + i).copied().unwrap_or(0));
        if self.big { u32::from_be_bytes(v) } else { u32::from_le_bytes(v) }
    }
}

/// How components are stored in a scan line.
#[derive(Clone, Copy)]
enum Packing {
    /// One byte per component.
    Bytes,
    /// One 16-bit word per component; the value is `word >> shift` (12-bit method A: 4).
    Words { shift: u32 },
    /// Three 10-bit components per 32-bit word above `pad` bits: the first in the high bits, or
    /// (`low_first`, ST 268-2 datum mapping direction 0) in the low bits.
    Ten { pad: u32, low_first: bool },
    /// Two 16-bit halves per 32-bit word, the value being `half >> shift`: the first component in
    /// the high half, or (`low_first`) in the low half (12-bit components, ST 268-2 direction 0).
    Halves { shift: u32, low_first: bool },
    /// `bits`-bit components back to back in 32-bit words, low bits first (packing 0).
    Packed { bits: u32 },
    /// The same, high bits first (ST 268-2 datum mapping direction 1).
    PackedHigh { bits: u32 },
}

impl Packing {
    /// Bytes of a scan line holding `comps` components, before end-of-line padding (lines start on
    /// a 32-bit boundary).
    fn line_bytes(self, comps: usize) -> Option<usize> {
        let raw = match self {
            Packing::Bytes => comps,
            Packing::Words { .. } => comps.checked_mul(2)?,
            Packing::Halves { .. } => comps.checked_mul(2)?,
            Packing::Ten { .. } => comps.div_ceil(3).checked_mul(4)?,
            Packing::Packed { bits } | Packing::PackedHigh { bits } => comps.checked_mul(bits as usize)?.div_ceil(32).checked_mul(4)?,
        };
        raw.checked_next_multiple_of(4)
    }

    /// The `comps` component values of one scan line.
    fn unpack(self, line: &[u8], comps: usize, order: Order, out: &mut Vec<u16>) {
        out.clear();
        match self {
            Packing::Bytes => out.extend(line.iter().take(comps).map(|&b| u16::from(b))),
            Packing::Words { shift } => out.extend((0..comps).map(|i| order.u16(line, i * 2) >> shift)),
            Packing::Halves { shift, low_first } => out.extend((0..comps).map(|i| {
                let word = order.u32(line, i / 2 * 4);
                let half = if (i % 2 == 0) == low_first { word & 0xFFFF } else { word >> 16 };
                (half >> shift) as u16
            })),
            Packing::Ten { pad, low_first } => {
                for w in 0..comps.div_ceil(3) {
                    let word = order.u32(line, w * 4);
                    let shifts = if low_first { [pad, 10 + pad, 20 + pad] } else { [20 + pad, 10 + pad, pad] };
                    for s in shifts {
                        if out.len() < comps {
                            out.push(((word >> s) & 0x3FF) as u16);
                        }
                    }
                }
            }
            Packing::Packed { bits } => {
                let mask = (1u64 << bits) - 1;
                for i in 0..comps {
                    let bit = i * bits as usize;
                    let at = bit / 32 * 4;
                    let pair = u64::from(order.u32(line, at)) | (u64::from(order.u32(line, at + 4)) << 32);
                    out.push(((pair >> (bit % 32)) & mask) as u16);
                }
            }
            Packing::PackedHigh { bits } => {
                let mask = (1u64 << bits) - 1;
                for i in 0..comps {
                    let bit = i * bits as usize;
                    let at = bit / 32 * 4;
                    let pair = (u64::from(order.u32(line, at)) << 32) | u64::from(order.u32(line, at + 4));
                    out.push(((pair >> (64 - bit % 32 - bits as usize)) & mask) as u16);
                }
            }
        }
    }
}

/// What the stored components of a pixel are.
#[derive(Clone, Copy)]
enum Components {
    /// `n` components per pixel; the indices of R, G, B and A among them (alpha `None`: opaque).
    Rgb { n: usize, map: [Option<usize>; 4] },
    /// `n` components per pixel: Cb (4:2:2: Cb on even pixels, Cr on odd ones), Y', then Cr (4:4:4
    /// only), then alpha when `alpha`.
    YCbCr { n: usize, sub: bool, alpha: bool, matrix: Matrix, range: Range },
}

impl Components {
    fn per_pixel(self) -> usize {
        match self {
            Components::Rgb { n, .. } | Components::YCbCr { n, .. } => n,
        }
    }

    fn has_alpha(self) -> bool {
        match self {
            Components::Rgb { map, .. } => map[3].is_some(),
            Components::YCbCr { alpha, .. } => alpha,
        }
    }

    /// RGBA8 of pixel `x` from the unpacked component values of its scan line (`bits` per value).
    fn pixel(self, line: &[u16], x: usize, bits: u32) -> [u8; 4] {
        let max = (1u32 << bits) - 1;
        let to8 = |v: u32| ((v.min(max) * 255 + max / 2) / max) as u8;
        let get = |i: usize| line.get(i).map(|&v| u32::from(v));
        match self {
            Components::Rgb { n, map } => map.map(|slot| match slot {
                Some(i) => get(x * n + i).map_or(0, to8),
                None => 255,
            }),
            Components::YCbCr { n, sub, alpha, matrix, range } => {
                let base = x * n;
                let (cb, cr) = if sub {
                    let pair = (x & !1) * n;
                    (get(pair), get(pair + n))
                } else {
                    (get(base), get(base + 2))
                };
                // a missing Cr (odd width, 4:2:2) is neutral
                let mid = 1u32 << (bits - 1);
                let y = normalize_y(get(base + 1).unwrap_or(0), bits, range);
                let rgb = ycbcr_to_rgb(y, normalize_c(cb.unwrap_or(mid), bits, range), normalize_c(cr.unwrap_or(mid), bits, range), matrix);
                let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                let a = if alpha { get(base + n - 1).map_or(0, to8) } else { 255 };
                [c(rgb[0]), c(rgb[1]), c(rgb[2]), a]
            }
        }
    }
}

/// The first image element of a DPX file: its geometry, how its samples are stored, and where.
struct Element<'a> {
    order: Order,
    w: usize,
    h: usize,
    bits: u32,
    layout: Packing,
    components: Components,
    flip_x: bool,
    flip_y: bool,
    stride: usize,
    data: &'a [u8],
    /// Tags of the transfer characteristic and colorimetry (a logarithmic transfer, header codes 1
    /// and 3; the ST 268-2 extensions), for the media info.
    tags: Vec<&'static str>,
    /// The components are binary16 half-floats (bit depth 253).
    float: bool,
    /// How the half-float values are encoded; linear light unless the header says otherwise.
    float_transfer: Transfer,
    /// Transfer and primaries named by the ST 268-2 extension codes (`None`: sRGB / BT.709 as before).
    transfer: Option<Transfer>,
    primaries: Option<Primaries>,
}

impl Element<'_> {
    /// The frame's colour description for integer components.
    fn color(&self) -> ColorInfo {
        let base = ColorInfo::SRGB_FULL;
        ColorInfo { transfer: self.transfer.unwrap_or(base.transfer), primaries: self.primaries.unwrap_or(base.primaries), ..base }
    }

    /// `label` followed by the transfer / colorimetry tags, for the media info.
    fn describe(&self, label: String) -> String {
        self.tags.iter().fold(label, |acc, tag| format!("{acc}, {tag}"))
    }
}

impl Element<'_> {
    /// Unpack every scan line, calling `put(source x, destination x, destination y, line)` for each
    /// pixel (the orientation already applied).
    fn for_each(&self, mut put: impl FnMut(usize, usize, usize, &[u16])) {
        let comps = self.w * self.components.per_pixel();
        let mut line = Vec::with_capacity(comps);
        for y in 0..self.h {
            let src = self.data.get(y * self.stride..).unwrap_or_default();
            self.layout.unpack(src, comps, self.order, &mut line);
            let dy = if self.flip_y { self.h - 1 - y } else { y };
            for x in 0..self.w {
                let dx = if self.flip_x { self.w - 1 - x } else { x };
                put(x, dx, dy, &line);
            }
        }
    }
}

/// Parse the headers of a DPX file down to its first image element.
fn element<'a>(name: &str, bytes: &'a [u8]) -> Result<Element<'a>> {
    let order = match bytes.get(..4) {
        Some(b"SDPX") => Order { big: true },
        Some(b"XPDS") => Order { big: false },
        _ => return Err(err(name, "not a DPX file")),
    };
    if bytes.len() < HEADER {
        return Err(err(name, "truncated header"));
    }
    let orientation = order.u16(bytes, 768);
    let (w, h) = (order.u32(bytes, 772) as usize, order.u32(bytes, 776) as usize);
    let el = ELEMENT;
    let low_code = order.u32(bytes, el + 4);
    let high_code = order.u32(bytes, el + 12);
    let descriptor = bytes.get(el + 20).copied().unwrap_or(0);
    let transfer = bytes.get(el + 21).copied().unwrap_or(0);
    let colorimetric = bytes.get(el + 22).copied().unwrap_or(0);
    let bits = bytes.get(el + 23).copied().unwrap_or(0);
    // ST 268-2 (version V2.0HDR): the datum mapping direction (field 16.2) and the extension codes
    let hdr = bytes.get(8..15) == Some(b"V2.0HDR".as_slice());
    let direction = if hdr { bytes.get(668).copied().unwrap_or(0) } else { 1 };
    if direction > 1 {
        return Err(unsupported(name, format!("datum mapping direction {direction}")));
    }
    let low_first = direction == 0;
    let float = bits == 253;
    if float && !hdr {
        return Err(unsupported(name, "floating-point components".into()));
    }
    let bits = if float { 16 } else { bits };
    let packing = order.u16(bytes, el + 24);
    let encoding = order.u16(bytes, el + 26);
    let element_offset = order.u32(bytes, el + 28);
    let eol_padding = order.u32(bytes, el + 32);
    if w == 0 || h == 0 {
        return Err(err(name, "empty picture"));
    }
    w.checked_mul(h).filter(|&n| n <= MAX_PIXELS).ok_or_else(|| err(name, "picture too large"))?;
    if encoding != 0 {
        return Err(unsupported(name, "run-length encoding".into()));
    }
    let layout = if hdr {
        // ST 268-2 clause 8: the datum order within each 32-bit word follows the mapping direction
        match (bits, packing) {
            (8 | 16, _) | (10 | 12, 0) if low_first => Packing::Packed { bits: u32::from(bits) },
            (8 | 16, _) | (10 | 12, 0) => Packing::PackedHigh { bits: u32::from(bits) },
            (10, 1) => Packing::Ten { pad: 2, low_first },
            (10, 2) => Packing::Ten { pad: 0, low_first },
            (12, 1) => Packing::Halves { shift: 4, low_first },
            (12, 2) => Packing::Halves { shift: 0, low_first },
            (b, p) => return Err(unsupported(name, format!("{b}-bit components with packing {p}"))),
        }
    } else {
        match (bits, packing) {
            (8, _) => Packing::Bytes,
            (16, _) => Packing::Words { shift: 0 },
            (10, 1) => Packing::Ten { pad: 2, low_first: false },
            (10, 2) => Packing::Ten { pad: 0, low_first: false },
            (12, 1) => Packing::Words { shift: 4 },
            (12, 2) => Packing::Words { shift: 0 },
            (10 | 12, 0) => Packing::Packed { bits: u32::from(bits) },
            (b, p) => return Err(unsupported(name, format!("{b}-bit components with packing {p}"))),
        }
    };
    let (flip_x, flip_y) = match orientation {
        0 => (false, false),
        1 => (true, false),
        2 => (false, true),
        3 => (true, true),
        o => return Err(unsupported(name, format!("orientation {o}"))),
    };
    let max = (1u32 << bits) - 1;
    // video range unless the reference codes span every code value
    let range = if low_code == 0 && high_code == max { Range::Full } else { Range::Limited };
    let matrix = match colorimetric {
        14 if hdr => Matrix::Bt2020Ncl,
        5 | 6 => Matrix::Bt709,
        7..=10 => Matrix::Bt601,
        _ => cfa4_frame::default_matrix(w as u32, h as u32),
    };
    let ycbcr = |n, sub, alpha| Components::YCbCr { n, sub, alpha, matrix, range };
    let components = match descriptor {
        6 => Components::Rgb { n: 1, map: [Some(0), Some(0), Some(0), None] },
        50 => Components::Rgb { n: 3, map: [Some(0), Some(1), Some(2), None] },
        51 => Components::Rgb { n: 4, map: [Some(0), Some(1), Some(2), Some(3)] },
        52 => Components::Rgb { n: 4, map: [Some(3), Some(2), Some(1), Some(0)] },
        100 => ycbcr(2, true, false),
        101 => ycbcr(3, true, true),
        102 => ycbcr(3, false, false),
        103 => ycbcr(4, false, true),
        // ST 268-2 table 10: the same RGB(A) data in other component orders
        53 => Components::Rgb { n: 3, map: [Some(2), Some(1), Some(0), None] },
        54 => Components::Rgb { n: 4, map: [Some(2), Some(1), Some(0), Some(3)] },
        55 => Components::Rgb { n: 4, map: [Some(1), Some(2), Some(3), Some(0)] },
        56 => Components::Rgb { n: 3, map: [Some(0), Some(1), Some(2), None] },
        57 => Components::Rgb { n: 4, map: [Some(0), Some(1), Some(2), Some(3)] },
        58 => Components::Rgb { n: 4, map: [Some(3), Some(2), Some(1), Some(0)] },
        d => return Err(unsupported(name, format!("descriptor {d}"))),
    };
    let n = components.per_pixel();
    let comps = w.checked_mul(n).ok_or_else(|| err(name, "picture too large"))?;
    let pad = if eol_padding == UNDEFINED { 0 } else { eol_padding as usize };
    let stride = layout.line_bytes(comps).and_then(|l| l.checked_add(pad)).ok_or_else(|| err(name, "picture too large"))?;
    let offset = match element_offset {
        0 | UNDEFINED => order.u32(bytes, 4) as usize,
        o => o as usize,
    };
    // the last line needs no end-of-line padding
    let size = stride.checked_mul(h - 1).and_then(|s| s.checked_add(stride - pad)).ok_or_else(|| err(name, "picture too large"))?;
    let data = offset.checked_add(size).and_then(|end| bytes.get(offset..end)).ok_or_else(|| err(name, "truncated image data"))?;
    // printing density (1) and logarithmic (3) transfers hold film-log codes, not display codes
    let mut tags = Vec::new();
    match transfer {
        1 => tags.push("printing density"),
        3 => tags.push("log"),
        _ => {}
    }
    let (mut new_transfer, mut primaries, mut float_transfer) = (None, None, Transfer::Linear);
    if matches!(transfer, 6..=8) {
        float_transfer = Transfer::Bt709;
    }
    if hdr {
        // the ST 268-2 extension codes; ICTCP and constant-luminance signals need other maths
        match transfer {
            14 => (new_transfer, float_transfer) = (Some(Transfer::Bt709), Transfer::Bt709),
            15 => return Err(unsupported(name, "BT.2020 constant-luminance signals".into())),
            16 => tags.push("xvYCC"),
            17 => {
                (new_transfer, float_transfer) = (Some(Transfer::Pq), Transfer::Pq);
                tags.push("PQ");
            }
            18 | 20 => return Err(unsupported(name, "ICTCP signals".into())),
            19 => {
                (new_transfer, float_transfer) = (Some(Transfer::Hlg), Transfer::Hlg);
                tags.push("HLG");
            }
            21 => tags.push("gamma 2.6"),
            22 => (new_transfer, float_transfer) = (Some(Transfer::Srgb), Transfer::Srgb),
            _ => {}
        }
        match colorimetric {
            14 => {
                primaries = Some(Primaries::Bt2020);
                tags.push("BT.2020");
            }
            15 => {
                primaries = Some(Primaries::P3D65);
                tags.push("P3 D65");
            }
            16 => tags.push("P3 DCI"),
            17 => tags.push("P3 D60"),
            18 => tags.push("ACES"),
            _ => {}
        }
    }
    Ok(Element {
        order,
        w,
        h,
        bits: u32::from(bits),
        layout,
        components,
        flip_x,
        flip_y,
        stride,
        data,
        tags,
        float,
        float_transfer,
        transfer: new_transfer,
        primaries,
    })
}

/// Decode the first image element of a DPX file to straight-alpha RGBA8, top row first.
pub fn decode(name: &str, bytes: &[u8]) -> Result<Raster> {
    let e = element(name, bytes)?;
    if e.float {
        let (px, has_alpha) = float_pixels(name, &e)?;
        let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let rgba = px
            .chunks_exact(4)
            .flat_map(|p| {
                [to8(linear_to_srgb(p[0].clamp(0.0, 1.0))), to8(linear_to_srgb(p[1].clamp(0.0, 1.0))), to8(linear_to_srgb(p[2].clamp(0.0, 1.0))), to8(p[3])]
            })
            .collect();
        return Ok(Raster { width: e.w as u32, height: e.h as u32, rgba, has_alpha });
    }
    let mut rgba = vec![0u8; e.w * e.h * 4];
    e.for_each(|x, dx, dy, line| {
        let o = (dy * e.w + dx) * 4;
        if let Some(px) = rgba.get_mut(o..o + 4) {
            px.copy_from_slice(&e.components.pixel(line, x, e.bits));
        }
    });
    let has_alpha = e.components.has_alpha() && rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255);
    Ok(Raster { width: e.w as u32, height: e.h as u32, rgba, has_alpha })
}

/// A DPX picture at its stored depth, with the time code and frame rate of its headers.
pub struct Decoded {
    /// RGBA8 at 8 bits; above, planar R'G'B' ([`PixelData::Rgb16`], luma in all three planes) or
    /// Y'CbCr ([`PixelData::Yuv16`]) with the stored code values.
    pub frame: VideoFrame,
    /// Whether any pixel is not fully opaque.
    pub has_alpha: bool,
    /// For the media info, e.g. "RGB 10-bit".
    pub pixel_format: String,
    pub timing: Timing,
}

/// Decode the first image element of a DPX file without reducing its depth: 10, 12 and 16-bit
/// components stay as they are stored (the 8-bit picture of [`decode`] otherwise).
pub fn decode_deep(name: &str, bytes: &[u8]) -> Result<Decoded> {
    let e = element(name, bytes)?;
    let timing = timing(e.order, bytes);
    if e.float {
        let (px, has_alpha) = float_pixels(name, &e)?;
        let mut frame = VideoFrame::rgba_f32(e.w as u32, e.h as u32, px);
        frame.color = ColorInfo { transfer: Transfer::Linear, ..e.color() };
        let alpha = matches!(e.components, Components::Rgb { map, .. } if map[3].is_some());
        let pixel_format = e.describe(format!("{} half-float", if alpha { "RGBA" } else { "RGB" }));
        return Ok(Decoded { frame, has_alpha, pixel_format, timing });
    }
    if e.bits <= 8 {
        let r = decode(name, bytes)?;
        let pixel_format = e.describe(if r.has_alpha { "RGBA 8-bit" } else { "RGB 8-bit" }.to_string());
        return Ok(Decoded { frame: VideoFrame::rgba8(r.width, r.height, r.rgba), has_alpha: r.has_alpha, pixel_format, timing });
    }
    let (w, h, n) = (e.w, e.h, e.w * e.h);
    let max = ((1u32 << e.bits) - 1) as u16;
    let at = |line: &[u16], i: usize| line.get(i).copied().unwrap_or(0);
    let (data, has_alpha, label, color) = match e.components {
        Components::Rgb { n: per, map } => {
            let mut planes = [vec![0u16; n], vec![0u16; n], vec![0u16; n]];
            let mut alpha = map[3].map(|_| vec![max; n]);
            e.for_each(|x, dx, dy, line| {
                let o = dy * w + dx;
                for (plane, slot) in planes.iter_mut().zip(map) {
                    plane[o] = slot.map_or(0, |i| at(line, x * per + i));
                }
                if let (Some(a), Some(i)) = (alpha.as_mut(), map[3]) {
                    a[o] = at(line, x * per + i);
                }
            });
            let has_alpha = alpha.as_ref().is_some_and(|a| a.iter().any(|&v| v != max));
            let label = if alpha.is_some() { "RGBA" } else { "RGB" };
            let data = PixelData::Rgb16 { planes: planes.map(Arc::new), bits: e.bits, alpha: alpha.map(Arc::new) };
            (data, has_alpha, label.to_string(), e.color())
        }
        Components::YCbCr { n: per, sub, alpha, matrix, range } => {
            let cw = if sub { w.div_ceil(2) } else { w };
            let mid = 1u16 << (e.bits - 1);
            let (mut y, mut cb, mut cr) = (vec![0u16; n], vec![mid; cw * h], vec![mid; cw * h]);
            let mut a = alpha.then(|| vec![max; n]);
            e.for_each(|x, dx, dy, line| {
                let base = x * per;
                y[dy * w + dx] = at(line, base + 1);
                let (b, r) = if sub {
                    // Cb on the even pixel of a pair, Cr on the odd one; a missing Cr is neutral
                    let pair = (x & !1) * per;
                    (at(line, pair), line.get(pair + per).copied().unwrap_or(mid))
                } else {
                    (at(line, base), at(line, base + 2))
                };
                let c = dy * cw + if sub { dx / 2 } else { dx };
                cb[c] = b;
                cr[c] = r;
                if let Some(a) = a.as_mut() {
                    a[dy * w + dx] = at(line, base + per - 1);
                }
            });
            let has_alpha = a.as_ref().is_some_and(|a| a.iter().any(|&v| v != max));
            let chroma = if sub { Chroma::C422 } else { Chroma::C444 };
            let label = format!("YUV{} {}", if alpha { "A" } else { "" }, chroma.label());
            let color = ColorInfo { matrix, range, ..e.color() };
            (PixelData::Yuv16 { planes: [Arc::new(y), Arc::new(cb), Arc::new(cr)], chroma, bits: e.bits, alpha: a.map(Arc::new) }, has_alpha, label, color)
        }
    };
    let frame = VideoFrame { width: w as u32, height: h as u32, data, color, par: (1, 1), pts: cfa4_time::Tick::ZERO, layout: Default::default() };
    let pixel_format = e.describe(format!("{label} {}-bit", e.bits));
    Ok(Decoded { frame, has_alpha, pixel_format, timing })
}

/// A binary16 value as `f32`.
fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let frac = f32::from(h & 0x3FF);
    match (h >> 10) & 0x1F {
        0 => sign * frac * 2f32.powi(-24),
        31 if frac == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        e => sign * (1.0 + frac / 1024.0) * 2f32.powi(i32::from(e) - 15),
    }
}

/// The half-float picture as linear-light straight-alpha floats (RGBA, 4 per pixel, top row
/// first) and whether any pixel is not fully opaque. NaN reads as 0, infinities are clamped.
fn float_pixels(name: &str, e: &Element<'_>) -> Result<(Vec<f32>, bool)> {
    let Components::Rgb { n, map } = e.components else {
        return Err(unsupported(name, "half-float Y'CbCr components".into()));
    };
    let mut out = vec![1.0f32; e.w * e.h * 4];
    // every binary16 value, converted once: NaN reads as 0 and infinities are clamped
    static HALVES: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let halves = HALVES.get_or_init(|| (0..=u16::MAX).map(half_to_f32).map(|v| if v.is_nan() { 0.0 } else { v.clamp(-65504.0, 65504.0) }).collect());
    let value = |line: &[u16], i: usize| halves.get(usize::from(line.get(i).copied().unwrap_or(0))).copied().unwrap_or(0.0);
    e.for_each(|x, dx, dy, line| {
        let Some(px) = out.get_mut((dy * e.w + dx) * 4..).and_then(|s| s.get_mut(..4)) else { return };
        for (c, slot) in px.iter_mut().zip(map) {
            if let Some(i) = slot {
                *c = value(line, x * n + i);
            }
        }
        for c in px.iter_mut().take(3) {
            let l = to_linear(*c, e.float_transfer);
            *c = if l.is_finite() { l } else { 0.0 };
        }
    });
    let has_alpha = map[3].is_some() && out.chunks_exact(4).any(|p| p[3] != 1.0);
    Ok((out, has_alpha))
}

/// The time code (television header) and frame rate (television header, else film header) of a
/// DPX file; undefined fields (all ones) give none.
fn timing(order: Order, bytes: &[u8]) -> Timing {
    let tc = order.u32(bytes, 1920);
    // SMPTE ST 12-1 BCD, hours in the high byte: the CinemaDNG / OpenEXR packing read backwards
    let timecode = (tc != UNDEFINED).then(|| cfa4_dng::Timecode::from_bytes(&tc.to_le_bytes())).flatten();
    let rate = |at: usize| Some(f32::from_bits(order.u32(bytes, at))).filter(|r| r.is_finite() && *r > 0.0 && *r < 1000.0);
    let frame_rate = rate(1940).or_else(|| rate(1724)).map(|r| {
        let r = FrameRate::from_f64(f64::from(r));
        (r.num, r.den)
    });
    Timing { frame_rate, timecode }
}

/// Open a DPX file as a still at its stored depth, with its time code and frame rate.
pub fn still(name: &str, bytes: &[u8]) -> Result<StillSource> {
    let d = decode_deep(name, bytes)?;
    let (frame_rate, start_timecode) = d.timing.resolve(FrameRate::FPS_29_97);
    let info = MediaInfo {
        name: name.to_string(),
        kind: MediaKind::Still,
        duration: DEFAULT_STILL_DURATION,
        video: Some(VideoStreamInfo {
            color_assumed: None,
            width: d.frame.width,
            height: d.frame.height,
            frame_rate,
            par: (1, 1),
            codec: "DPX".into(),
            pixel_format: d.pixel_format,
            color: d.frame.color,
            has_alpha: d.has_alpha,
            bitrate: None,
            hdr: None,
        }),
        audio_streams: Vec::new(),
        container: "Image".into(),
        start_timecode,
        file_size: Some(bytes.len() as u64),
    };
    Ok(StillSource::from_frame(info, d.frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal DPX file (header + `data`) in the given byte order.
    fn file(big: bool, w: u32, h: u32, descriptor: u8, bits: u8, packing: u16, orientation: u16, data: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; 2048];
        let p32 = |f: &mut Vec<u8>, at: usize, v: u32| f[at..at + 4].copy_from_slice(&if big { v.to_be_bytes() } else { v.to_le_bytes() });
        let p16 = |f: &mut Vec<u8>, at: usize, v: u16| f[at..at + 2].copy_from_slice(&if big { v.to_be_bytes() } else { v.to_le_bytes() });
        f[0..4].copy_from_slice(if big { b"SDPX" } else { b"XPDS" });
        p32(&mut f, 4, 2048);
        p16(&mut f, 768, orientation);
        p16(&mut f, 770, 1);
        p32(&mut f, 772, w);
        p32(&mut f, 776, h);
        f[ELEMENT + 20] = descriptor;
        f[ELEMENT + 23] = bits;
        p16(&mut f, ELEMENT + 24, packing);
        p32(&mut f, ELEMENT + 28, UNDEFINED);
        p32(&mut f, ELEMENT + 32, UNDEFINED);
        f.extend_from_slice(data);
        f
    }

    /// 10/12/16-bit DPX stays at its depth (PROCODEC-002 WP3): planar R'G'B' or Y'CbCr with the
    /// stored codes, the orientation applied, and the same picture as the 8-bit path.
    #[test]
    fn deep_components_keep_their_codes() {
        let deep = |f: &[u8]| decode_deep("a.dpx", f).unwrap();
        let close = |f: &[u8]| {
            let (a, b) = (deep(f).frame.to_rgba8(), decode("a.dpx", f).unwrap().rgba);
            assert!(a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= 1), "{a:?} vs {b:?}");
        };
        // 10-bit RGB filled (method A), little-endian, mirrored (orientation 1): 3 pixels
        let word = |a: u32, b: u32, c: u32| ((a << 22) | (b << 12) | (c << 2)).to_le_bytes();
        let f = file(false, 3, 1, 50, 10, 1, 1, &[word(1, 2, 3), word(1021, 1022, 1023), word(500, 501, 502)].concat());
        let d = deep(&f);
        assert_eq!((d.pixel_format.as_str(), d.has_alpha, d.frame.color.range), ("RGB 10-bit", false, Range::Full));
        let PixelData::Rgb16 { planes, bits: 10, alpha: None } = &d.frame.data else { panic!("{}", d.frame.format_label()) };
        assert_eq!([planes[0].to_vec(), planes[1].to_vec(), planes[2].to_vec()], [vec![500, 1021, 1], vec![501, 1022, 2], vec![502, 1023, 3]]);
        close(&f);
        // 12-bit RGBA (method B words), alpha kept
        let v = |x: u16| x.to_be_bytes();
        let f = file(true, 1, 1, 51, 12, 2, 0, &[v(4095), v(2048), v(1), v(1000)].concat());
        let d = deep(&f);
        assert_eq!((d.pixel_format.as_str(), d.has_alpha), ("RGBA 12-bit", true));
        let PixelData::Rgb16 { planes, bits: 12, alpha: Some(a) } = &d.frame.data else { panic!("{}", d.frame.format_label()) };
        assert_eq!((planes[0][0], planes[1][0], planes[2][0], a[0]), (4095, 2048, 1, 1000));
        close(&f);
        // 16-bit luma: the same code in R, G and B
        let d = deep(&file(true, 1, 1, 6, 16, 0, 0, &[v(40000), v(0)].concat()));
        let PixelData::Rgb16 { planes, bits: 16, .. } = &d.frame.data else { panic!() };
        assert!(planes.iter().all(|p| p[0] == 40000));
        // 10-bit CbYCrY 4:2:2 packed (packing 0), 3 pixels: Cb Y Cr Y Cb Y (the last Cr missing)
        let comps = [400u64, 64, 600, 940, 512, 300];
        let packed: u64 = comps.iter().enumerate().map(|(i, &c)| c << (10 * i)).sum();
        let f = file(false, 3, 1, 100, 10, 0, 0, &packed.to_le_bytes());
        let d = deep(&f);
        assert_eq!(d.pixel_format, "YUV 4:2:2 10-bit");
        let PixelData::Yuv16 { planes, chroma: Chroma::C422, bits: 10, alpha: None } = &d.frame.data else { panic!("{}", d.frame.format_label()) };
        assert_eq!([planes[0].to_vec(), planes[1].to_vec(), planes[2].to_vec()], [vec![64, 940, 300], vec![400, 512], vec![600, 512]]);
        // no colorimetric code: the matrix follows the picture size (SD: BT.601)
        assert_eq!((d.frame.color.range, d.frame.color.matrix), (Range::Limited, Matrix::Bt601));
        // 16-bit CbYCrA 4:4:4: white at half opacity, as the 8-bit path
        let f = file(true, 1, 1, 103, 16, 0, 0, &[v(32768), v(60160), v(32768), v(32768)].concat());
        let d = deep(&f);
        assert_eq!((d.pixel_format.as_str(), d.has_alpha), ("YUVA 4:4:4 16-bit", true));
        close(&f);
        // 8 bits stay RGBA8
        let d = deep(&file(true, 1, 1, 50, 8, 0, 0, &[1, 2, 3, 0]));
        assert!(matches!(d.frame.data, PixelData::Rgba8(_)));
        assert_eq!(d.pixel_format, "RGB 8-bit");
    }

    /// The time code (television header) and frame rate (television, else film header).
    #[test]
    fn log_transfers_are_tagged_in_the_pixel_format() {
        let px = [0u8; 16];
        let mut f = file(true, 2, 2, 50, 8, 0, 0, &px);
        assert_eq!(decode_deep("a.dpx", &f).unwrap().pixel_format, "RGB 8-bit");
        f[ELEMENT + 21] = 1;
        assert_eq!(decode_deep("a.dpx", &f).unwrap().pixel_format, "RGB 8-bit, printing density");
        f[ELEMENT + 21] = 3;
        assert_eq!(decode_deep("a.dpx", &f).unwrap().pixel_format, "RGB 8-bit, log");
        f[ELEMENT + 21] = 6;
        assert_eq!(decode_deep("a.dpx", &f).unwrap().pixel_format, "RGB 8-bit");
        // deep pictures too, the codes themselves untouched
        let words = [0u8; 4 * 2 * 2];
        let mut g = file(true, 2, 2, 50, 10, 1, 0, &words);
        g[ELEMENT + 21] = 1;
        assert_eq!(decode_deep("b.dpx", &g).unwrap().pixel_format, "RGB 10-bit, printing density");
    }

    #[test]
    fn time_code_and_frame_rate() {
        let mut f = file(true, 1, 1, 50, 8, 0, 0, &[0; 4]);
        let zeroed = timing(Order { big: true }, &f);
        assert_eq!(zeroed.frame_rate, None, "zero is no rate");
        assert_eq!(zeroed.timecode.map(|t| (t.hours, t.minutes, t.seconds, t.frames)), Some((0, 0, 0, 0)));
        f[1920..1924].copy_from_slice(&0x0102_0304_u32.to_be_bytes());
        f[1940..1944].copy_from_slice(&25.0f32.to_bits().to_be_bytes());
        let t = decode_deep("a.dpx", &f).unwrap().timing;
        assert_eq!(t.frame_rate, Some((25, 1)));
        assert_eq!(t.timecode.map(|t| (t.hours, t.minutes, t.seconds, t.frames)), Some((1, 2, 3, 4)));
        // film header rate when the television one is undefined; undefined time code
        f[1920..1924].fill(0xFF);
        f[1940..1944].fill(0xFF);
        f[1724..1728].copy_from_slice(&23.976f32.to_bits().to_be_bytes());
        let t = decode_deep("a.dpx", &f).unwrap().timing;
        assert_eq!((t.frame_rate, t.timecode), (Some((24000, 1001)), None));
        // a still opens with them
        f[1920..1924].copy_from_slice(&0x0000_0010_u32.to_be_bytes());
        let s = crate::still::StillSource::decode("a.dpx", &f).unwrap();
        let s: &dyn crate::MediaSource = &s;
        assert_eq!(s.info().start_timecode, Some(10));
        assert_eq!(s.info().video.as_ref().unwrap().codec, "DPX");
        // hostile rates are ignored
        f[1724..1728].copy_from_slice(&f32::NAN.to_bits().to_be_bytes());
        assert_eq!(decode_deep("a.dpx", &f).unwrap().timing.frame_rate, None);
    }

    #[test]
    fn ten_bit_method_a_and_b() {
        let word = |r: u32, g: u32, b: u32, pad: u32| ((r << (20 + pad)) | (g << (10 + pad)) | (b << pad)).to_be_bytes();
        let mut data = Vec::new();
        data.extend_from_slice(&word(1023, 0, 512, 2));
        data.extend_from_slice(&word(4, 1019, 0, 2));
        let r = decode("a.dpx", &file(true, 2, 1, 50, 10, 1, 0, &data)).unwrap();
        assert_eq!(r.rgba, [255, 0, 128, 255, 1, 254, 0, 255]);
        assert!(!r.has_alpha);
        let mut data = Vec::new();
        data.extend_from_slice(&word(1023, 0, 512, 0));
        data.extend_from_slice(&word(4, 1019, 0, 0));
        let r = decode("a.dpx", &file(true, 2, 1, 50, 10, 2, 0, &data)).unwrap();
        assert_eq!(r.rgba, [255, 0, 128, 255, 1, 254, 0, 255]);
    }

    #[test]
    fn rgba_components_roll_across_ten_bit_words() {
        // 2 RGBA pixels = 8 components = 3 words; the last word is half empty
        let comps = [1023u32, 0, 0, 1023, 0, 1023, 0, 0];
        let mut data = Vec::new();
        for c in comps.chunks(3) {
            let get = |i: usize| c.get(i).copied().unwrap_or(0);
            data.extend_from_slice(&((get(0) << 22) | (get(1) << 12) | (get(2) << 2)).to_le_bytes());
        }
        let r = decode("a.dpx", &file(false, 2, 1, 51, 10, 1, 0, &data)).unwrap();
        assert_eq!(r.rgba, [255, 0, 0, 255, 0, 255, 0, 0]);
        assert!(r.has_alpha);
    }

    #[test]
    fn eight_bit_lines_pad_to_words_and_orientation_flips() {
        // 1 × 2 RGB: each 3-byte line padded to 4; bottom-to-top, right-to-left orientation 3
        let r = decode("a.dpx", &file(false, 1, 2, 50, 8, 0, 3, &[1, 2, 3, 0, 4, 5, 6, 0])).unwrap();
        assert_eq!(r.rgba, [4, 5, 6, 255, 1, 2, 3, 255]);
        // 2 × 1 luma, 16-bit big-endian; ABGR, 12-bit method A
        let r = decode("a.dpx", &file(true, 2, 1, 6, 16, 0, 0, &[0xFF, 0xFF, 0x80, 0x00])).unwrap();
        assert_eq!(r.rgba, [255, 255, 255, 255, 128, 128, 128, 255]);
        let r = decode("a.dpx", &file(true, 1, 1, 52, 12, 1, 0, &[0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xF0])).unwrap();
        assert_eq!(r.rgba, [255, 0, 0, 128]);
    }

    /// Packing 0: components back to back, low bits first, each line on a 32-bit boundary.
    fn packed(lines: &[&[u32]], bits: u32, big: bool) -> Vec<u8> {
        let mut out = Vec::new();
        for line in lines {
            let (mut acc, mut n) = (0u64, 0u32);
            for &v in *line {
                acc |= u64::from(v) << n;
                n += bits;
                while n >= 32 {
                    let w = acc as u32;
                    out.extend_from_slice(&if big { w.to_be_bytes() } else { w.to_le_bytes() });
                    acc >>= 32;
                    n -= 32;
                }
            }
            if n > 0 {
                let w = acc as u32;
                out.extend_from_slice(&if big { w.to_be_bytes() } else { w.to_le_bytes() });
            }
        }
        out
    }

    #[test]
    fn packed_ten_and_twelve_bit_components_cross_words() {
        // 2 × 2 RGB 10-bit: 6 components (60 bits) per line, the fourth straddles two words
        let lines: [&[u32]; 2] = [&[1023, 0, 512, 4, 1019, 1023], &[0, 1023, 0, 1023, 1023, 1023]];
        for big in [true, false] {
            let r = decode("a.dpx", &file(big, 2, 2, 50, 10, 0, 0, &packed(&lines, 10, big))).unwrap();
            assert_eq!(r.rgba, [255, 0, 128, 255, 1, 254, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255]);
        }
        // 3 × 1 RGB 12-bit: 9 components, 108 bits in 4 words
        let line: [&[u32]; 1] = [&[4095, 0, 2048, 16, 4079, 0, 0, 0, 4095]];
        let r = decode("a.dpx", &file(true, 3, 1, 50, 12, 0, 0, &packed(&line, 12, true))).unwrap();
        assert_eq!(r.rgba, [255, 0, 128, 255, 1, 254, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn ycbcr_descriptors_convert_to_rgb() {
        // 8-bit CbYCrY, video range, BT.709 (colorimetric 6): black, white, then a red pixel pair
        // (the 709 code triple of red is rounded, hence green 1)
        let mut f = file(true, 4, 1, 100, 8, 0, 0, &[128, 16, 128, 235, 102, 63, 240, 63]);
        f[ELEMENT + 22] = 6;
        let r = decode("a.dpx", &f).unwrap();
        assert_eq!(r.rgba, [0, 0, 0, 255, 255, 255, 255, 255, 255, 1, 0, 255, 255, 1, 0, 255]);
        assert!(!r.has_alpha);
        // red in BT.601 (colorimetric 7): the 601 code triple, rounded
        let mut f = file(true, 2, 1, 100, 8, 0, 0, &[90, 81, 240, 81]);
        f[ELEMENT + 22] = 7;
        assert_eq!(decode("a.dpx", &f).unwrap().rgba, [254, 0, 0, 255, 254, 0, 0, 255]);
        // 10-bit CbYCr filled (method A), full range from the reference codes: mid grey
        let word = |a: u32, b: u32, c: u32| ((a << 22) | (b << 12) | (c << 2)).to_be_bytes();
        let mut f = file(true, 1, 1, 102, 10, 1, 0, &word(512, 512, 512));
        f[ELEMENT + 4..ELEMENT + 8].copy_from_slice(&0u32.to_be_bytes());
        f[ELEMENT + 12..ELEMENT + 16].copy_from_slice(&1023u32.to_be_bytes());
        assert_eq!(decode("a.dpx", &f).unwrap().rgba, [128, 128, 128, 255]);
        // 16-bit CbYCrA: white at half opacity
        let v = |x: u16| x.to_be_bytes();
        let data: Vec<u8> = [v(32768), v(60160), v(32768), v(32768)].concat();
        let r = decode("a.dpx", &file(true, 1, 1, 103, 16, 0, 0, &data)).unwrap();
        assert_eq!(r.rgba, [255, 255, 255, 128]);
        assert!(r.has_alpha);
        // 8-bit CbYACrYA, 3 pixels: the last pixel has no Cr and is neutral
        let r = decode("a.dpx", &file(true, 3, 1, 101, 8, 0, 0, &[128, 235, 255, 128, 16, 0, 128, 235, 255, 0, 0, 0])).unwrap();
        assert_eq!(r.rgba, [255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255]);
        assert!(r.has_alpha);
    }

    #[test]
    fn hostile_headers_fail_cleanly() {
        // huge dimensions with no data, truncated data, unsupported layouts
        assert!(decode("a.dpx", &file(true, u32::MAX, u32::MAX, 50, 10, 1, 0, &[])).is_err());
        assert!(decode("a.dpx", &file(true, 4096, 4096, 50, 10, 1, 0, &[0; 64])).is_err());
        assert!(decode("a.dpx", &file(true, 2, 2, 50, 10, 1, 0, &[0; 12])).is_err());
        assert!(decode("a.dpx", &file(true, 1, 1, 150, 8, 0, 0, &[0; 4])).is_err());
        assert!(decode("a.dpx", &file(true, 1, 1, 50, 10, 3, 0, &[0; 4])).is_err());
        assert!(decode("a.dpx", &file(true, 1, 1, 50, 16, 0, 0, &[0; 4])).is_err());
        assert!(decode("a.dpx", &file(true, 3, 3, 100, 12, 0, 0, &[0; 20])).is_err());
        assert!(decode("a.dpx", &file(true, 1, 1, 50, 32, 0, 0, &[0; 16])).is_err());
        assert!(decode("a.dpx", &file(true, 1, 1, 50, 8, 0, 5, &[0; 4])).is_err());
        assert!(decode("a.dpx", &file(true, 0, 1, 50, 8, 0, 0, &[0; 4])).is_err());
        assert!(decode("a.dpx", b"SDPX").is_err());
        let mut f = file(true, 1, 1, 50, 8, 0, 0, &[0; 4]);
        f[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode("a.dpx", &f).is_err());
        let mut f = file(true, 1, 1, 50, 8, 0, 0, &[0; 4]);
        f[ELEMENT + 32..ELEMENT + 36].copy_from_slice(&(u32::MAX - 1).to_be_bytes());
        assert!(decode("a.dpx", &file(true, 1, 2, 50, 8, 0, 0, &[0; 4])).is_err());
        assert!(decode("a.dpx", &f).is_ok());
    }

    /// A V2.0HDR file (ST 268-2) with the given datum mapping direction.
    fn hdr_file(big: bool, w: u32, h: u32, descriptor: u8, bits: u8, packing: u16, direction: u8, data: &[u8]) -> Vec<u8> {
        let mut f = file(big, w, h, descriptor, bits, packing, 0, data);
        f[8..15].copy_from_slice(b"V2.0HDR");
        f[668] = direction;
        f
    }

    fn words(big: bool, w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|v| if big { v.to_be_bytes() } else { v.to_le_bytes() }).collect()
    }

    fn rgb16(f: &[u8]) -> (Vec<u16>, Vec<u16>, Vec<u16>, Option<Vec<u16>>) {
        let PixelData::Rgb16 { planes, alpha, .. } = decode_deep("a.dpx", f).unwrap().frame.data else { panic!("not Rgb16") };
        (planes[0].to_vec(), planes[1].to_vec(), planes[2].to_vec(), alpha.map(|a| a.to_vec()))
    }

    /// ST 268-2 clause 8: direction 1 puts the first datum of a word in its high bits (as every
    /// earlier file does), direction 0 in its low bits; files without V2.0HDR keep the old reading.
    #[test]
    fn datum_mapping_direction_orders_the_data_of_a_word() {
        for big in [true, false] {
            // 10-bit, method A (padding at the bottom) and method B (at the top)
            for (packing, d1, d0) in
                [(1u16, (1u32 << 22) | (2 << 12) | (3 << 2), (1u32 << 2) | (2 << 12) | (3 << 22)), (2, (1 << 20) | (2 << 10) | 3, 1 | (2 << 10) | (3 << 20))]
            {
                for (direction, word) in [(1u8, d1), (0, d0)] {
                    let f = hdr_file(big, 1, 1, 50, 10, packing, direction, &words(big, &[word]));
                    let (r, g, b, _) = rgb16(&f);
                    assert_eq!((r[0], g[0], b[0]), (1, 2, 3), "10-bit packing {packing} direction {direction} big {big}");
                }
                // a plain V2.0 file ignores field 16.2
                let mut f = hdr_file(big, 1, 1, 50, 10, packing, 0, &words(big, &[d1]));
                f[8..16].copy_from_slice(b"V2.0\0\0\0\0");
                assert_eq!(rgb16(&f).0[0], 1);
            }
            // 12-bit components in halves of a word: R, G in the first, B in the second
            let (r, g, b) = (0x123u32, 0x456u32, 0x789u32);
            for (packing, shift) in [(1u16, 4), (2, 0)] {
                let high = [(r << shift) << 16 | (g << shift), (b << shift) << 16];
                let low = [(g << shift) << 16 | (r << shift), b << shift];
                for (direction, w) in [(1u8, high), (0, low)] {
                    let f = hdr_file(big, 1, 1, 50, 12, packing, direction, &words(big, &w));
                    let (pr, pg, pb, _) = rgb16(&f);
                    assert_eq!((u32::from(pr[0]), u32::from(pg[0]), u32::from(pb[0])), (r, g, b), "12-bit packing {packing} direction {direction} big {big}");
                }
            }
            // packed 10-bit RGBA, no padding: the stream runs from the top (1) or the bottom (0)
            let a = 0x2A5u32;
            let high = [(1 << 22) | (2 << 12) | (3 << 2) | (a >> 8), (a & 0xFF) << 24];
            let low = [1 | (2 << 10) | (3 << 20) | ((a & 3) << 30), a >> 2];
            for (direction, w) in [(1u8, high), (0, low)] {
                let f = hdr_file(big, 1, 1, 51, 10, 0, direction, &words(big, &w));
                let (r, g, b, alpha) = rgb16(&f);
                assert_eq!((r[0], g[0], b[0], alpha.unwrap()[0]), (1, 2, 3, a as u16), "packed direction {direction} big {big}");
            }
        }
        let f = hdr_file(true, 1, 1, 50, 10, 1, 2, &[0; 4]);
        assert!(matches!(decode_deep("a.dpx", &f), Err(MediaError::Unsupported(m)) if m.contains("direction 2")));
    }

    /// Bit depth 253: binary16 values, decoded to linear float frames (NaN reads as 0, infinity is
    /// clamped), the same in both mapping directions; the 8-bit path shows them as sRGB.
    #[test]
    fn half_float_components_decode_to_linear_floats() {
        let halves = [0x3C00u32, 0x3800, 0x0000, 0xC000, 0x7C00, 0x7E00]; // 1, 0.5, 0, -2, inf, NaN
        for big in [true, false] {
            let high: Vec<u32> = halves.chunks(2).map(|p| p[0] << 16 | p[1]).collect();
            let low: Vec<u32> = halves.chunks(2).map(|p| p[1] << 16 | p[0]).collect();
            for (direction, w) in [(1u8, high), (0, low)] {
                let f = hdr_file(big, 2, 1, 50, 253, 0, direction, &words(big, &w));
                let d = decode_deep("a.dpx", &f).unwrap();
                let PixelData::RgbaF32(px) = &d.frame.data else { panic!("not RgbaF32") };
                assert_eq!(px.as_slice(), [1.0, 0.5, 0.0, 1.0, -2.0, 65504.0, 0.0, 1.0], "direction {direction} big {big}");
                assert_eq!((d.pixel_format.as_str(), d.has_alpha, d.frame.color.transfer), ("RGB half-float", false, Transfer::Linear));
            }
        }
        // 8-bit view: linear 1.0 is white, linear 0.5 is sRGB 188, negative is black
        let f = hdr_file(true, 2, 1, 50, 253, 0, 1, &words(true, &[0x3C00 << 16 | 0x3800, 0xC000 << 16 | 0x3C00, 0x3C00 << 16 | 0x3C00]));
        let r = decode("a.dpx", &f).unwrap();
        assert_eq!((r.rgba[0], r.rgba[2], r.rgba[3]), (255, 0, 255));
        assert!((i32::from(r.rgba[1]) - 188).abs() <= 1, "{}", r.rgba[1]);
        assert_eq!(&r.rgba[4..8], [255, 255, 255, 255]);
        // sRGB-coded (22) half-float values are linearised: 0.5 → 0.214
        let mut f = hdr_file(true, 1, 1, 50, 253, 0, 1, &words(true, &[0x3800 << 16 | 0x3800, 0x3800 << 16]));
        f[ELEMENT + 21] = 22;
        let PixelData::RgbaF32(px) = decode_deep("a.dpx", &f).unwrap().frame.data else { panic!() };
        assert!((px[0] - 0.214_04).abs() < 1e-4, "{}", px[0]);
        // RGBA keeps its alpha straight
        let f = hdr_file(true, 1, 1, 51, 253, 0, 1, &words(true, &[0x3C00 << 16 | 0x3C00, 0x3C00 << 16 | 0x3800]));
        let d = decode_deep("a.dpx", &f).unwrap();
        let PixelData::RgbaF32(px) = &d.frame.data else { panic!() };
        assert_eq!((px[3], d.has_alpha, d.pixel_format.as_str()), (0.5, true, "RGBA half-float"));
        // half-float needs V2.0HDR, and has no Y'CbCr reading
        let mut f = hdr_file(true, 1, 1, 50, 253, 0, 1, &[0; 8]);
        f[8..16].copy_from_slice(b"V2.0\0\0\0\0");
        assert!(matches!(decode_deep("a.dpx", &f), Err(MediaError::Unsupported(_))));
        let f = hdr_file(true, 2, 1, 100, 253, 0, 1, &[0; 8]);
        assert!(matches!(decode_deep("a.dpx", &f), Err(MediaError::Unsupported(m)) if m.contains("Y'CbCr")));
        // truncated or empty data is an error, not a panic
        for len in [0usize, 3, 7] {
            let f = hdr_file(true, 2, 1, 50, 253, 0, 1, &vec![0; len]);
            let r = std::panic::catch_unwind(|| decode_deep("a.dpx", &f));
            assert!(matches!(r, Ok(Err(_))), "{len} bytes");
        }
    }

    /// The ST 268-2 transfer and colorimetric extensions set the frame's colour description and
    /// are tagged in the pixel format; ICTCP and constant-luminance signals are refused; a plain
    /// V2.0 file ignores them.
    #[test]
    fn extension_codes_describe_the_colour() {
        let with = |hdr: bool, transfer: u8, colorimetric: u8| {
            let mut f = hdr_file(true, 1, 1, 50, 10, 1, 1, &[0; 4]);
            f[ELEMENT + 21] = transfer;
            f[ELEMENT + 22] = colorimetric;
            if !hdr {
                f[8..16].copy_from_slice(b"V2.0\0\0\0\0");
            }
            decode_deep("a.dpx", &f)
        };
        let d = with(true, 17, 14).unwrap();
        assert_eq!((d.frame.color.transfer, d.frame.color.primaries, d.pixel_format.as_str()), (Transfer::Pq, Primaries::Bt2020, "RGB 10-bit, PQ, BT.2020"));
        let d = with(true, 19, 15).unwrap();
        assert_eq!((d.frame.color.transfer, d.frame.color.primaries, d.pixel_format.as_str()), (Transfer::Hlg, Primaries::P3D65, "RGB 10-bit, HLG, P3 D65"));
        let d = with(true, 22, 18).unwrap();
        assert_eq!((d.frame.color.transfer, d.pixel_format.as_str()), (Transfer::Srgb, "RGB 10-bit, ACES"));
        assert_eq!(with(true, 21, 16).unwrap().pixel_format, "RGB 10-bit, gamma 2.6, P3 DCI");
        for code in [15, 18, 20] {
            assert!(matches!(with(true, code, 0), Err(MediaError::Unsupported(_))), "transfer {code}");
        }
        let d = with(false, 17, 14).unwrap();
        assert_eq!((d.frame.color.transfer, d.frame.color.primaries, d.pixel_format.as_str()), (Transfer::Srgb, Primaries::Bt709, "RGB 10-bit"));
    }

    /// ST 268-2 table 10: the RGB component orders 53 to 58 (the A of 55 and 58 comes first).
    #[test]
    fn rgb_component_orders_of_the_hdr_extension() {
        let px = |descriptor: u8, data: [u8; 4]| {
            let f = file(true, 1, 1, descriptor, 8, 0, 0, &data);
            decode("a.dpx", &f).unwrap().rgba
        };
        assert_eq!(px(53, [10, 20, 30, 0]), [30, 20, 10, 255]);
        assert_eq!(px(54, [10, 20, 30, 40]), [30, 20, 10, 40]);
        assert_eq!(px(55, [200, 1, 2, 3]), [1, 2, 3, 200]);
        assert_eq!(px(56, [1, 2, 3, 0]), [1, 2, 3, 255]);
        assert_eq!(px(57, [1, 2, 3, 4]), [1, 2, 3, 4]);
        assert_eq!(px(58, [4, 3, 2, 1]), [1, 2, 3, 4]);
    }
}
