//! Independent reader for the Intel TSNC `.tsnc` bundle format, versions 2 and 1
//! (plan CFA4-TECH-INTEL-TSNC-001, phase P5).
//!
//! Written from the public file-format document of the donor SDK (pinned commit
//! `36d994ae983f498a7c32dc63e65a80ea7866103b`, `docs/programming_guide/file_format.md`), not from
//! its source code; no donor code is used (licensing R3.1/R3.2, nothing to register). The
//! reader only **reads**: the donor's encoder cannot run on Linux (`BLOCKED_RUNTIME`, plan 13.7).
//! The CPU reference decoder (`decode`, phase P6-1) was written from the facts of the R8 donor
//! reading; it copies no donor code either.
//!
//! A bundle is a header, a small MLP (layers of weights and biases, `f32` or `f16` on disk) and
//! BC1 latent surfaces. [`Bundle::parse`] is the only way in from untrusted bytes:
//!
//! * every offset, count and size is checked against the buffer before it is used, with checked
//!   arithmetic; nothing is allocated from a number that the buffer cannot back, so memory stays
//!   within a small multiple of the input length;
//! * counts, dimensions and the whole input are bounded (the constants below);
//! * weights and biases are decoded to `f32`; a NaN or infinity is refused (CFA4 policy, the
//!   document is silent);
//! * the integrity `hash` is exposed but not checked: its algorithm is not documented (open
//!   question in the P5 report).
//!
//! Where the document is silent the stricter reading is taken and the choice is listed in
//! `TSNC_PIPELINE_REPORT.md` (R0.1); none of it is guessed into the data.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod decode;
mod error;
mod half;

#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod tests;

pub use decode::{DecodeError, Decoder, INPUT_CHANNELS, LATENT_COUNT, MAX_OUTPUT_CHANNELS};
pub use error::Error;

use half::f16_to_f32;

/// Largest input accepted, in bytes.
pub const MAX_BUNDLE_BYTES: usize = 256 * 1024 * 1024;
/// Most latent surfaces in one bundle (CFA4 limit; the donor's constant is not documented).
pub const MAX_LATENTS: u32 = 256;
/// Most network layers in one bundle (CFA4 limit; the donor's constant is not documented).
pub const MAX_LAYERS: u32 = 256;
/// Largest latent width or height, in texels (the D3D12 and Vulkan 2D texture limit).
pub const MAX_LATENT_DIMENSION: u32 = 16_384;

/// The file magic, `TSNC`.
pub const MAGIC: [u8; 4] = *b"TSNC";

/// Element type of the weights and biases on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Float32,
    Float16,
}

impl ValueType {
    fn size(self) -> u64 {
        match self {
            Self::Float32 => 4,
            Self::Float16 => 2,
        }
    }
}

/// Activation between layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Relu,
    Silu,
    Gelu,
}

impl Activation {
    /// The reference formula of the document, applied to one value.
    pub fn apply(self, x: f32) -> f32 {
        match self {
            Self::Relu => x.max(0.0),
            Self::Silu => x * (1.0 / (1.0 + (-x).exp())),
            Self::Gelu => 0.5 * x * (1.0 + x / (0.544_790 + x * x).sqrt()),
        }
    }
}

/// One fully connected layer: `output = W * input + bias`, `W` is `width x height`
/// (`width` outputs, `height` inputs), stored column-major, possibly padded in the row direction.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Logical output size (matrix rows).
    pub width: u32,
    /// Logical input size (matrix columns).
    pub height: u32,
    /// Stored weight elements, padding included.
    pub weight_count: u32,
    /// Stored bias elements, padding included.
    pub bias_count: u32,
    /// All stored weights as `f32`, column-major: `weights[col * row_stride() + row]`.
    pub weights: Vec<f32>,
    /// All stored biases as `f32`.
    pub bias: Vec<f32>,
}

impl Layer {
    /// Rows physically stored per column (the padded output size; `width` when unpadded).
    pub fn row_stride(&self) -> usize {
        (self.weight_count / self.height.max(1)) as usize
    }

    /// The weight at output `row` and input `col`, `None` outside the logical matrix.
    pub fn weight(&self, row: u32, col: u32) -> Option<f32> {
        if row >= self.width || col >= self.height {
            return None;
        }
        let index = (col as usize).checked_mul(self.row_stride())?.checked_add(row as usize)?;
        self.weights.get(index).copied()
    }
}

/// The MLP.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub values_type: ValueType,
    pub activation: Activation,
    pub layers: Vec<Layer>,
}

/// One BC1 latent surface with all its mip levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latent {
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    /// Horizontal UV sampling shift (meaning not documented; carried as stored).
    pub shift_x: u32,
    /// Vertical UV sampling shift (meaning not documented; carried as stored).
    pub shift_y: u32,
    /// The reserved `sampler` byte (written as 0 by the donor; ignored by consumers).
    pub sampler: u8,
    /// BC1 blocks of every mip level, mip 0 first, blocks row-major.
    pub data: Vec<u8>,
}

impl Latent {
    /// Byte range of mip `m` inside [`Latent::data`]; `None` past the last level.
    pub fn mip_range(&self, m: u32) -> Option<std::ops::Range<usize>> {
        if m >= self.mip_count {
            return None;
        }
        let mut start = 0u64;
        for level in 0..m {
            start = start.checked_add(mip_size(self.width, self.height, level))?;
        }
        let end = start.checked_add(mip_size(self.width, self.height, m))?;
        Some(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
    }

    /// The BC1 blocks of mip `m`.
    pub fn mip(&self, m: u32) -> Option<&[u8]> {
        self.data.get(self.mip_range(m)?)
    }
}

/// A parsed bundle.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    /// File format version, 1 or 2.
    pub version: u8,
    /// Content hash of version 2 files (0 for version 1). Informational: not verified.
    pub hash: u64,
    pub network: Network,
    pub latents: Vec<Latent>,
}

/// Most mip levels a surface of this size can have (down to 1x1): `floor(log2(max(w, h))) + 1`.
/// The document names `tsncTextureGetMaximumMipLevelsForResolution` without defining it; this is
/// the usual definition (open question in the P5 report).
pub fn max_mip_levels(width: u32, height: u32) -> u32 {
    32 - width.max(height).leading_zeros()
}

/// Bytes of BC1 data in mip level `m` of a `width x height` surface (4x4 texel blocks, 8 bytes).
fn mip_size(width: u32, height: u32, m: u32) -> u64 {
    let w = u64::from((width >> m.min(31)).max(1));
    let h = u64::from((height >> m.min(31)).max(1));
    w.div_ceil(4) * h.div_ceil(4) * 8
}

/// Sequential little-endian reader over the whole buffer.
struct Cursor<'a> {
    buf: &'a [u8],
    pos: u64,
}

impl<'a> Cursor<'a> {
    fn at(buf: &'a [u8], pos: u64) -> Cursor<'a> {
        Cursor { buf, pos }
    }

    fn take(&mut self, n: u64, what: &'static str) -> Result<&'a [u8], Error> {
        let truncated = || Error::Truncated { what, at: self.pos, need: n, have: self.buf.len() };
        let end = self.pos.checked_add(n).ok_or_else(truncated)?;
        let (start, end_us) = (usize::try_from(self.pos).map_err(|_| truncated())?, usize::try_from(end).map_err(|_| truncated())?);
        let bytes = self.buf.get(start..end_us).ok_or_else(truncated)?;
        self.pos = end;
        Ok(bytes)
    }

    fn u8(&mut self, what: &'static str) -> Result<u8, Error> {
        Ok(self.take(1, what)?.first().copied().unwrap_or(0))
    }

    fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self, what: &'static str) -> Result<u64, Error> {
        let b = self.take(8, what)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
}

fn read_values(c: &mut Cursor<'_>, count: u64, vt: ValueType, layer: usize, what: &'static str) -> Result<Vec<f32>, Error> {
    let bytes = c.take(count.checked_mul(vt.size()).ok_or(Error::BadLayer { layer, reason: "element count overflows" })?, what)?;
    let mut out = Vec::with_capacity(bytes.len() / vt.size() as usize);
    match vt {
        ValueType::Float32 => out.extend(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))),
        ValueType::Float16 => out.extend(bytes.chunks_exact(2).map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))),
    }
    if let Some(index) = out.iter().position(|v| !v.is_finite()) {
        return Err(Error::NonFinite { layer, index });
    }
    Ok(out)
}

impl Bundle {
    /// Parses a bundle from untrusted bytes. Trailing bytes after the last chunk are ignored.
    pub fn parse(buf: &[u8]) -> Result<Bundle, Error> {
        if buf.len() > MAX_BUNDLE_BYTES {
            return Err(Error::TooLarge { len: buf.len(), max: MAX_BUNDLE_BYTES });
        }
        let mut c = Cursor::at(buf, 0);
        if c.take(4, "magic")? != MAGIC {
            return Err(Error::BadMagic);
        }
        let version = c.u8("version")?;
        if version != 1 && version != 2 {
            return Err(Error::UnsupportedVersion(version));
        }
        let hash = if version >= 2 { c.u64("hash")? } else { 0 };
        let network_offset = c.u64("network_offset")?;
        let n_latents = c.u32("n_latents")?;
        if n_latents > MAX_LATENTS {
            return Err(Error::TooMany { what: "latent", count: u64::from(n_latents), max: u64::from(MAX_LATENTS) });
        }
        let mut latent_offsets = Vec::with_capacity(n_latents as usize);
        for _ in 0..n_latents {
            latent_offsets.push(c.u64("latent_offsets")?);
        }
        let outside = |what, offset| Error::OffsetOutOfRange { what, offset, len: buf.len() };
        if network_offset >= buf.len() as u64 {
            return Err(outside("network", network_offset));
        }
        if let Some(&o) = latent_offsets.iter().find(|&&o| o >= buf.len() as u64) {
            return Err(outside("latent", o));
        }

        let network = parse_network(buf, network_offset, version)?;
        let mut latents = Vec::with_capacity(latent_offsets.len());
        for (i, &o) in latent_offsets.iter().enumerate() {
            latents.push(parse_latent(buf, o, i)?);
        }
        Ok(Bundle { version, hash, network, latents })
    }
}

fn parse_network(buf: &[u8], offset: u64, version: u8) -> Result<Network, Error> {
    let mut c = Cursor::at(buf, offset);
    let n_layers = c.u32("n_layers")?;
    if n_layers > MAX_LAYERS {
        return Err(Error::TooMany { what: "layer", count: u64::from(n_layers), max: u64::from(MAX_LAYERS) });
    }
    if n_layers == 0 {
        return Err(Error::BadLayer { layer: 0, reason: "the network has no layers" });
    }
    let values_type = match c.u8("valuesType")? {
        0 => ValueType::Float32,
        1 => ValueType::Float16,
        v => return Err(Error::UnknownEnum { what: "valuesType", value: v }),
    };
    let activation = match c.u8("activationType")? {
        0 => Activation::Relu,
        1 => Activation::Silu,
        2 => Activation::Gelu,
        v => return Err(Error::UnknownEnum { what: "activationType", value: v }),
    };
    let mut layers = Vec::new();
    for layer in 0..n_layers as usize {
        let width = c.u32("layer width")?;
        let height = c.u32("layer height")?;
        if width == 0 || height == 0 {
            return Err(Error::BadLayer { layer, reason: "a dimension is zero" });
        }
        let logical = u64::from(width) * u64::from(height);
        let (weight_count, bias_count) = if version >= 2 {
            (c.u32("weightCount")?, c.u32("biasCount")?)
        } else {
            // version 1 stores no counts; the document derives them (and they fit u32 only if
            // the product does, which is checked here)
            (u32::try_from(logical).map_err(|_| Error::BadLayer { layer, reason: "width * height overflows" })?, width)
        };
        if u64::from(weight_count) < logical {
            return Err(Error::BadLayer { layer, reason: "weightCount is below width * height" });
        }
        if weight_count % height != 0 {
            return Err(Error::BadLayer { layer, reason: "weightCount is not a whole number of columns" });
        }
        if bias_count != weight_count / height {
            return Err(Error::BadLayer { layer, reason: "biasCount differs from the stored output size" });
        }
        let weights = read_values(&mut c, u64::from(weight_count), values_type, layer, "weights")?;
        let bias = read_values(&mut c, u64::from(bias_count), values_type, layer, "bias")?;
        layers.push(Layer { width, height, weight_count, bias_count, weights, bias });
    }
    Ok(Network { values_type, activation, layers })
}

fn parse_latent(buf: &[u8], offset: u64, latent: usize) -> Result<Latent, Error> {
    let bad = |reason| Error::BadLatent { latent, reason };
    let mut c = Cursor::at(buf, offset);
    let width = c.u32("latent width")?;
    let height = c.u32("latent height")?;
    let mip_count = c.u32("n_mips")?;
    let shift_x = c.u32("shiftX")?;
    let shift_y = c.u32("shiftY")?;
    let format = c.u8("latent format")?;
    let sampler = c.u8("sampler")?;
    match format {
        1 => {}
        0 => return Err(bad("uncompressed latents are not supported (BC1 required)")),
        v => return Err(Error::UnknownEnum { what: "texture format", value: v }),
    }
    if width == 0 || height == 0 {
        return Err(bad("a dimension is zero"));
    }
    if width > MAX_LATENT_DIMENSION || height > MAX_LATENT_DIMENSION {
        return Err(bad("a dimension is above the limit"));
    }
    if mip_count == 0 {
        return Err(bad("no mip levels"));
    }
    if mip_count > max_mip_levels(width, height) {
        return Err(bad("more mip levels than the resolution allows"));
    }
    let mut size = 0u64;
    for m in 0..mip_count {
        size = size.checked_add(mip_size(width, height, m)).ok_or_else(|| bad("pixel data size overflows"))?;
    }
    let data = c.take(size, "latent pixel data")?.to_vec();
    Ok(Latent { width, height, mip_count, shift_x, shift_y, sampler, data })
}
