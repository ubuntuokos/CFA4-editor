//! HDR Vivid metadata (UHD World Association T/UWA 005.1-2022 clause 7 and T/UWA 005.2-1-2026 clause 7).
//!
//! Clean-room implementation from the published text only (no UWA reference code is used, see
//! the README). The crate parses and writes
//!
//! - the static metadata (`static_metadata()`, T/UWA 005.1 §7.1), in the AVS2/AVS3
//!   `mastering_display_and_content_metadata_extension()` form, and
//! - the dynamic metadata (`dynamic_metadata()`, §7.3) in the two framings of T/UWA 005.2-1 §7.1:
//!   the `itu_t_t35_payload()` of H.264 / HEVC / VVC SEI messages (Table 3, no marker bits) and the
//!   AVS2/AVS3 `hdr_dynamic_metadata_extension()` (Tables 4 and 5, with marker bits).
//!
//! Every input is hostile: all reads are bounds-checked, nothing panics. Parsing rejects only
//! structural errors (end of data, wrong identifiers, a zero marker bit); range rules of the
//! semantics (§7.2, §7.4) are reported by the `validate()` methods so that a damaged but readable
//! stream can still be inspected.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use cfa4_bitstream::{BitError, BitReader, BitWriter};
use thiserror::Error;

/// `itu_t_t35_country_code` of HDR Vivid (China).
pub const T35_COUNTRY_CODE: u8 = 0x26;
/// `terminal_provide_code` of HDR Vivid (UWA).
pub const TERMINAL_PROVIDE_CODE: u16 = 0x0004;
/// `terminal_provide_oriented_code` of HDR Vivid 1.0; 2.0 to 4.0 are 0x0006 to 0x0008.
pub const ORIENTED_CODE_V1: u16 = 0x0005;
/// First byte of the AVS `hdr_dynamic_metadata_extension()`: `extension_id` 0x5, `hdr_dynamic_metadata_type` 0x5.
pub const AVS_EXTENSION_HEADER: u8 = 0x55;
/// `targeted_system_display_maximum_luminance_pq` value that marks SDR parameters (§7.4.8).
pub const SDR_TARGET_PQ: u16 = 2080;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum Error {
    #[error("unexpected end of data")]
    Eof,
    #[error("marker bit is not 1")]
    Marker,
    #[error("wrong identifier: {0}")]
    Identifier(&'static str),
    #[error("{field} = {value} does not fit {bits} bits")]
    Width { field: &'static str, value: u32, bits: u32 },
    #[error("invalid structure: {0}")]
    Invalid(&'static str),
    #[error("more than 21 consecutive zero bits from a byte boundary")]
    ZeroRun,
}

impl From<BitError> for Error {
    fn from(_: BitError) -> Self {
        Error::Eof
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The two framings of the dynamic metadata (T/UWA 005.2-1 §7.1.1 and §7.1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// `itu_t_t35_payload()` in an SEI message: no marker bits, zero stuffing.
    T35,
    /// AVS2/AVS3 extension data: marker bits, a one and then zero stuffing.
    Avs,
}

/// Static metadata (§7.1, §7.2). Colour order `c`: 0 green, 1 blue, 2 red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StaticMetadata {
    /// `display_primaries_x/y[c]`, units of 0.00002.
    pub display_primaries: [[u16; 2]; 3],
    /// `white_point_x/y`, units of 0.00002.
    pub white_point: [u16; 2],
    /// `max_display_mastering_luminance`, cd/m2.
    pub max_display_mastering_luminance: u16,
    /// `min_display_mastering_luminance`, units of 0.0001 cd/m2.
    pub min_display_mastering_luminance: u16,
    /// `max_content_light_level`, cd/m2.
    pub max_content_light_level: u16,
    /// `max_picture_average_light_level`, cd/m2.
    pub max_picture_average_light_level: u16,
}

impl StaticMetadata {
    /// Parses the extension data after the `extension_start_code` (the first four bits are `extension_id` 1010).
    pub fn parse_avs(data: &[u8]) -> Result<Self> {
        let mut r = BitReader::new(data);
        if r.read_bits(4)? != 0b1010 {
            return Err(Error::Identifier("static metadata extension_id is not 1010"));
        }
        let mut m = StaticMetadata::default();
        for c in 0..3 {
            for k in 0..2 {
                m.display_primaries[c][k] = field(&mut r, 16)? as u16;
                marker(&mut r)?;
            }
        }
        for k in 0..2 {
            m.white_point[k] = field(&mut r, 16)? as u16;
            marker(&mut r)?;
        }
        m.max_display_mastering_luminance = field(&mut r, 16)? as u16;
        marker(&mut r)?;
        m.min_display_mastering_luminance = field(&mut r, 16)? as u16;
        marker(&mut r)?;
        m.max_content_light_level = field(&mut r, 16)? as u16;
        marker(&mut r)?;
        m.max_picture_average_light_level = field(&mut r, 16)? as u16;
        marker(&mut r)?;
        // reserved_bits r(16): ignored by the decoding process (§6.13).
        r.read_bits(16)?;
        Ok(m)
    }

    /// Writes the extension data (28 bytes).
    pub fn write_avs(&self) -> Vec<u8> {
        let mut w = BitWriter::new();
        w.write_bits(0b1010, 4);
        for c in &self.display_primaries {
            for &v in c {
                w.write_bits(u32::from(v), 16);
                w.write_bit(true);
            }
        }
        for v in [
            self.white_point[0],
            self.white_point[1],
            self.max_display_mastering_luminance,
            self.min_display_mastering_luminance,
            self.max_content_light_level,
            self.max_picture_average_light_level,
        ] {
            w.write_bits(u32::from(v), 16);
            w.write_bit(true);
        }
        w.write_bits(0, 16);
        w.finish()
    }

    /// Range rules of §7.2 that the values break (empty when the metadata is in range).
    pub fn validate(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.display_primaries.iter().flatten().chain(self.white_point.iter()).any(|&x| x > 50_000) {
            v.push("chromaticity coordinate above 50000 (7.2.1, 7.2.2)");
        }
        if !(1000..=10_000).contains(&self.max_display_mastering_luminance) {
            v.push("max_display_mastering_luminance outside 1000..=10000 cd/m2 (7.2.3)");
        }
        if self.min_display_mastering_luminance == 0 {
            v.push("min_display_mastering_luminance is 0 (7.2.4: 0.0001..=6.5535 cd/m2)");
        }
        if u32::from(self.max_display_mastering_luminance) * 10_000 <= u32::from(self.min_display_mastering_luminance) {
            v.push("max_display_mastering_luminance not greater than min (7.2.4)");
        }
        if self.max_content_light_level == 0 {
            v.push("max_content_light_level is 0 (7.2.5: 1..=65535)");
        }
        if self.max_picture_average_light_level == 0 {
            v.push("max_picture_average_light_level is 0 (7.2.6: 1..=65535)");
        }
        v
    }
}

/// Base curve parameters (§7.4.10 to §7.4.19), raw coded values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BaseParams {
    /// 14 bits: `m_p = 10 * v / 16383`.
    pub m_p: u16,
    /// 6 bits: `m_m = v / 10`.
    pub m_m: u8,
    /// 10 bits: `m_a = v / 1023`.
    pub m_a: u16,
    /// 10 bits: `m_b = v * 0.25 / 1023`.
    pub m_b: u16,
    /// 6 bits: `m_n = v / 10`.
    pub m_n: u8,
    /// 2 bits (0 or 1 allowed).
    pub k1: u8,
    /// 2 bits (0 or 1 allowed).
    pub k2: u8,
    /// 4 bits (1, or 2 = `maximum_maxrgb`).
    pub k3: u8,
    /// 3 bits `base_param_Delta_enable_mode`.
    pub delta_mode: u8,
    /// 7 bits: `base_param_Delta = v / 127`, negated for modes 2 and 6.
    pub delta: u8,
}

impl BaseParams {
    pub fn m_p_value(&self) -> f64 {
        10.0 * f64::from(self.m_p) / 16383.0
    }
    pub fn m_m_value(&self) -> f64 {
        f64::from(self.m_m) / 10.0
    }
    pub fn m_a_value(&self) -> f64 {
        f64::from(self.m_a) / 1023.0
    }
    pub fn m_b_value(&self) -> f64 {
        f64::from(self.m_b) * 0.25 / 1023.0
    }
    pub fn m_n_value(&self) -> f64 {
        f64::from(self.m_n) / 10.0
    }
    /// `base_param_Delta` with the sign rule of §7.4.19.
    pub fn delta_value(&self) -> f64 {
        let d = f64::from(self.delta) / 127.0;
        if self.delta_mode == 2 || self.delta_mode == 6 { -d } else { d }
    }
}

/// One cubic spline interval set (§7.4.22 to §7.4.27), raw coded values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spline {
    /// 2 bits `3Spline_TH_enable_mode`.
    pub th_mode: u8,
    /// 8 bits `3Spline_TH_enable_MB`; coded only for modes 0 and 2.
    pub th_mb: Option<u8>,
    /// 12 bits: `3Spline_TH = v / 4095`.
    pub th: u16,
    /// 10 bits: `v * 0.25 / 1023`.
    pub th_delta1: u16,
    /// 10 bits: `v * 0.25 / 1023`.
    pub th_delta2: u16,
    /// 8 bits: `2 * v / 255 - 1`.
    pub strength: u8,
}

impl Spline {
    /// `(3Spline_TH_MB, base_offset)` of §7.4.23, or `None` when `th_mb` is not coded.
    pub fn th_mb_and_offset(&self) -> Option<(f64, f64)> {
        let mb = self.th_mb?;
        Some(if self.th_mode == 0 { (f64::from(mb >> 2) / 63.0, f64::from(mb & 3) * 0.1 / 3.0) } else { (f64::from(mb) * 1.1 / 255.0, 0.0) })
    }
    pub fn strength_value(&self) -> f64 {
        2.0 * f64::from(self.strength) / 255.0 - 1.0
    }
}

/// One tone mapping parameter set (`i` loop of §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToneParams {
    /// 12 bits `targeted_system_display_maximum_luminance_pq`; 2080 marks SDR parameters.
    pub targeted_system_display_maximum_luminance_pq: u16,
    pub base: Option<BaseParams>,
    /// 1 or 2 interval sets (`3Spline_num`), `None` when `3Spline_enable_flag` is 0.
    pub splines: Option<Vec<Spline>>,
}

impl ToneParams {
    pub fn is_sdr(&self) -> bool {
        self.targeted_system_display_maximum_luminance_pq == SDR_TARGET_PQ
    }
}

/// The metadata of window `w = 0` (`num_windows` is 1).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Body {
    /// 12 bits each; the value is `v / 4095`.
    pub minimum_maxrgb_pq: u16,
    pub average_maxrgb_pq: u16,
    pub variance_maxrgb_pq: u16,
    pub maximum_maxrgb_pq: u16,
    /// 1 or 2 parameter sets when `tone_mapping_enable_mode_flag` is 1 (curve parameter mode),
    /// `None` in the statistical information mode.
    pub tone_mapping: Option<Vec<ToneParams>>,
    /// Up to 7 gains (8 bits, `v / 128`) when `color_saturation_mapping_enable_flag` is 1.
    pub color_saturation_gains: Option<Vec<u8>>,
}

/// Dynamic metadata of one frame (§7.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dynamic {
    /// `system_start_code`.
    pub system_start_code: u8,
    /// Present for `system_start_code` 1..=7 in the T.35 framing and for 1 in the AVS framing;
    /// other codes carry nothing this crate understands (the data after them is ignored).
    pub body: Option<Body>,
}

fn has_body(code: u8, framing: Framing) -> bool {
    match framing {
        Framing::T35 => (1..=7).contains(&code),
        Framing::Avs => code == 1,
    }
}

fn field(r: &mut BitReader<'_>, bits: u32) -> Result<u32> {
    Ok(r.read_bits(bits)?)
}

fn marker(r: &mut BitReader<'_>) -> Result<()> {
    if r.read_bits(1)? == 1 { Ok(()) } else { Err(Error::Marker) }
}

fn put(w: &mut BitWriter, name: &'static str, value: u32, bits: u32) -> Result<()> {
    if bits < 32 && value >> bits != 0 {
        return Err(Error::Width { field: name, value, bits });
    }
    w.write_bits(value, bits);
    Ok(())
}

impl Dynamic {
    /// Parses `dynamic_metadata()` from `data` (the bytes after the identification codes).
    pub fn parse(data: &[u8], framing: Framing) -> Result<Self> {
        let mut r = BitReader::new(data);
        let system_start_code = field(&mut r, 8)? as u8;
        if !has_body(system_start_code, framing) {
            return Ok(Dynamic { system_start_code, body: None });
        }
        let mk = |r: &mut BitReader<'_>| if framing == Framing::Avs { marker(r) } else { Ok(()) };
        let minimum_maxrgb_pq = field(&mut r, 12)? as u16;
        mk(&mut r)?;
        let average_maxrgb_pq = field(&mut r, 12)? as u16;
        mk(&mut r)?;
        let variance_maxrgb_pq = field(&mut r, 12)? as u16;
        mk(&mut r)?;
        let maximum_maxrgb_pq = field(&mut r, 12)? as u16;
        mk(&mut r)?;
        let mut b = Body { minimum_maxrgb_pq, average_maxrgb_pq, variance_maxrgb_pq, maximum_maxrgb_pq, ..Default::default() };
        if field(&mut r, 1)? == 1 {
            let n = field(&mut r, 1)? + 1;
            let mut sets = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let mut p = ToneParams { targeted_system_display_maximum_luminance_pq: field(&mut r, 12)? as u16, ..Default::default() };
                let base_flag = field(&mut r, 1)? == 1;
                mk(&mut r)?;
                if base_flag {
                    let mut q = BaseParams { m_p: field(&mut r, 14)? as u16, m_m: field(&mut r, 6)? as u8, ..Default::default() };
                    mk(&mut r)?;
                    q.m_a = field(&mut r, 10)? as u16;
                    q.m_b = field(&mut r, 10)? as u16;
                    mk(&mut r)?;
                    q.m_n = field(&mut r, 6)? as u8;
                    q.k1 = field(&mut r, 2)? as u8;
                    q.k2 = field(&mut r, 2)? as u8;
                    q.k3 = field(&mut r, 4)? as u8;
                    q.delta_mode = field(&mut r, 3)? as u8;
                    mk(&mut r)?;
                    q.delta = field(&mut r, 7)? as u8;
                    p.base = Some(q);
                }
                if field(&mut r, 1)? == 1 {
                    let m = field(&mut r, 1)? + 1;
                    let mut v = Vec::with_capacity(m as usize);
                    for _ in 0..m {
                        let mut s = Spline { th_mode: field(&mut r, 2)? as u8, ..Default::default() };
                        if s.th_mode == 0 || s.th_mode == 2 {
                            s.th_mb = Some(field(&mut r, 8)? as u8);
                        }
                        mk(&mut r)?;
                        s.th = field(&mut r, 12)? as u16;
                        mk(&mut r)?;
                        s.th_delta1 = field(&mut r, 10)? as u16;
                        s.th_delta2 = field(&mut r, 10)? as u16;
                        mk(&mut r)?;
                        s.strength = field(&mut r, 8)? as u8;
                        v.push(s);
                    }
                    p.splines = Some(v);
                }
                sets.push(p);
            }
            b.tone_mapping = Some(sets);
        }
        if field(&mut r, 1)? == 1 {
            let n = field(&mut r, 3)?;
            let mut g = Vec::with_capacity(n as usize);
            for _ in 0..n {
                g.push(field(&mut r, 8)? as u8);
                mk(&mut r)?;
            }
            b.color_saturation_gains = Some(g);
        }
        Ok(Dynamic { system_start_code, body: Some(b) })
    }

    /// Writes `dynamic_metadata()`; fails when a value does not fit its field or the structure is not codable.
    pub fn write(&self, framing: Framing) -> Result<Vec<u8>> {
        let mut w = BitWriter::new();
        put(&mut w, "system_start_code", u32::from(self.system_start_code), 8)?;
        match (&self.body, has_body(self.system_start_code, framing)) {
            (None, false) => {}
            (Some(_), false) => return Err(Error::Invalid("metadata body with a system_start_code that has none")),
            (None, true) => return Err(Error::Invalid("system_start_code needs a metadata body")),
            (Some(b), true) => self.write_body(&mut w, b, framing)?,
        }
        match framing {
            Framing::T35 => {}
            Framing::Avs => w.write_bit(true),
        }
        let out = w.finish();
        if framing == Framing::Avs && has_long_zero_run(&out) {
            return Err(Error::ZeroRun);
        }
        Ok(out)
    }

    fn write_body(&self, w: &mut BitWriter, b: &Body, framing: Framing) -> Result<()> {
        let mk = |w: &mut BitWriter| {
            if framing == Framing::Avs {
                w.write_bit(true);
            }
        };
        for (name, v) in [
            ("minimum_maxrgb_pq", b.minimum_maxrgb_pq),
            ("average_maxrgb_pq", b.average_maxrgb_pq),
            ("variance_maxrgb_pq", b.variance_maxrgb_pq),
            ("maximum_maxrgb_pq", b.maximum_maxrgb_pq),
        ] {
            put(w, name, u32::from(v), 12)?;
            mk(w);
        }
        match &b.tone_mapping {
            None => w.write_bit(false),
            Some(sets) => {
                if !(1..=2).contains(&sets.len()) {
                    return Err(Error::Invalid("tone mapping needs 1 or 2 parameter sets"));
                }
                w.write_bit(true);
                w.write_bit(sets.len() == 2);
                for p in sets {
                    put(w, "targeted_system_display_maximum_luminance_pq", u32::from(p.targeted_system_display_maximum_luminance_pq), 12)?;
                    w.write_bit(p.base.is_some());
                    mk(w);
                    if let Some(q) = &p.base {
                        put(w, "base_param_m_p", u32::from(q.m_p), 14)?;
                        put(w, "base_param_m_m", u32::from(q.m_m), 6)?;
                        mk(w);
                        put(w, "base_param_m_a", u32::from(q.m_a), 10)?;
                        put(w, "base_param_m_b", u32::from(q.m_b), 10)?;
                        mk(w);
                        put(w, "base_param_m_n", u32::from(q.m_n), 6)?;
                        put(w, "base_param_K1", u32::from(q.k1), 2)?;
                        put(w, "base_param_K2", u32::from(q.k2), 2)?;
                        put(w, "base_param_K3", u32::from(q.k3), 4)?;
                        put(w, "base_param_Delta_enable_mode", u32::from(q.delta_mode), 3)?;
                        mk(w);
                        put(w, "base_param_enable_Delta", u32::from(q.delta), 7)?;
                    }
                    match &p.splines {
                        None => w.write_bit(false),
                        Some(v) => {
                            if !(1..=2).contains(&v.len()) {
                                return Err(Error::Invalid("3Spline needs 1 or 2 interval sets"));
                            }
                            w.write_bit(true);
                            w.write_bit(v.len() == 2);
                            for s in v {
                                put(w, "3Spline_TH_enable_mode", u32::from(s.th_mode), 2)?;
                                match (s.th_mb, s.th_mode == 0 || s.th_mode == 2) {
                                    (Some(mb), true) => w.write_bits(u32::from(mb), 8),
                                    (None, false) => {}
                                    _ => return Err(Error::Invalid("3Spline_TH_enable_MB is coded exactly for modes 0 and 2")),
                                }
                                mk(w);
                                put(w, "3Spline_TH_enable", u32::from(s.th), 12)?;
                                mk(w);
                                put(w, "3Spline_TH_enable_Delta1", u32::from(s.th_delta1), 10)?;
                                put(w, "3Spline_TH_enable_Delta2", u32::from(s.th_delta2), 10)?;
                                mk(w);
                                w.write_bits(u32::from(s.strength), 8);
                            }
                        }
                    }
                }
            }
        }
        match &b.color_saturation_gains {
            None => w.write_bit(false),
            Some(g) => {
                if g.len() > 7 {
                    return Err(Error::Invalid("at most 7 colour saturation gains"));
                }
                w.write_bit(true);
                w.write_bits(g.len() as u32, 3);
                for &x in g {
                    w.write_bits(u32::from(x), 8);
                    mk(w);
                }
            }
        }
        Ok(())
    }
}

impl Body {
    /// Normalised `v / 4095` value of a 12-bit field.
    pub fn pq(v: u16) -> f64 {
        f64::from(v) / 4095.0
    }
}

impl Dynamic {
    /// Reserved-value rules of §7.4 that the values break (empty when none).
    pub fn validate(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let Some(b) = &self.body else { return out };
        for p in b.tone_mapping.iter().flatten() {
            if let Some(q) = &p.base {
                if q.k1 > 1 {
                    out.push("base_param_K1 above 1 is reserved (7.4.15)");
                }
                if q.k2 > 1 {
                    out.push("base_param_K2 above 1 is reserved (7.4.16)");
                }
                if q.k3 != 1 && q.k3 != 2 {
                    out.push("base_param_K3 other than 1 or 2 is reserved (7.4.17)");
                }
            }
        }
        out
    }
}

/// `true` when more than 21 consecutive zero bits start at a byte boundary (§6.13, §8.1).
pub fn has_long_zero_run(data: &[u8]) -> bool {
    (0..data.len()).any(|i| {
        let mut run = 0u32;
        for &b in &data[i..] {
            if b == 0 {
                run += 8;
            } else {
                run += b.leading_zeros();
                break;
            }
            if run > 21 {
                break;
            }
        }
        run > 21
    })
}

/// `itu_t_t35_payload()` (T/UWA 005.2-1 Table 3): codes and dynamic metadata, T.35 framing.
/// The `itu_t_t35_country_code` byte (0x26) precedes it in the SEI payload and is not part of this value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct T35Payload {
    pub terminal_provide_code: u16,
    pub terminal_provide_oriented_code: u16,
    pub metadata: Dynamic,
}

impl T35Payload {
    /// HDR Vivid version 1..=4 of the oriented code (Table 6), if it is one.
    pub fn version(&self) -> Option<u8> {
        version_of(self.terminal_provide_oriented_code)
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        let head = data.get(..4).ok_or(Error::Eof)?;
        let metadata = Dynamic::parse(data.get(4..).ok_or(Error::Eof)?, Framing::T35)?;
        Ok(T35Payload {
            terminal_provide_code: u16::from_be_bytes([head[0], head[1]]),
            terminal_provide_oriented_code: u16::from_be_bytes([head[2], head[3]]),
            metadata,
        })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.terminal_provide_code.to_be_bytes());
        out.extend_from_slice(&self.terminal_provide_oriented_code.to_be_bytes());
        out.extend(self.metadata.write(Framing::T35)?);
        Ok(out)
    }
}

/// AVS2/AVS3 `hdr_dynamic_metadata_extension()` (T/UWA 005.1 Table 14, 005.2-1 Tables 4 and 5), the bytes after the
/// `extension_start_code`, up to (not including) the next start code prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsDynamicExtension {
    pub terminal_provide_code: u16,
    pub terminal_provide_oriented_code: u16,
    pub metadata: Dynamic,
}

impl AvsDynamicExtension {
    pub fn version(&self) -> Option<u8> {
        version_of(self.terminal_provide_oriented_code)
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.first() != Some(&AVS_EXTENSION_HEADER) {
            return Err(Error::Identifier("extension_id / hdr_dynamic_metadata_type is not 0x55"));
        }
        if data.get(1) != Some(&T35_COUNTRY_CODE) {
            return Err(Error::Identifier("itu_t_t35_country_code is not 0x26"));
        }
        let codes = data.get(2..6).ok_or(Error::Eof)?;
        let metadata = Dynamic::parse(data.get(6..).ok_or(Error::Eof)?, Framing::Avs)?;
        Ok(AvsDynamicExtension {
            terminal_provide_code: u16::from_be_bytes([codes[0], codes[1]]),
            terminal_provide_oriented_code: u16::from_be_bytes([codes[2], codes[3]]),
            metadata,
        })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = vec![AVS_EXTENSION_HEADER, T35_COUNTRY_CODE];
        out.extend_from_slice(&self.terminal_provide_code.to_be_bytes());
        out.extend_from_slice(&self.terminal_provide_oriented_code.to_be_bytes());
        out.extend(self.metadata.write(Framing::Avs)?);
        if has_long_zero_run(&out) {
            return Err(Error::ZeroRun);
        }
        Ok(out)
    }
}

fn version_of(oriented: u16) -> Option<u8> {
    match oriented {
        0x0005..=0x0008 => Some((oriented - 0x0004) as u8),
        _ => None,
    }
}

pub mod apply;
pub mod embed;
pub mod stats;
pub mod tonemap;
