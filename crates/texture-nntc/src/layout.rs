//! What the NNTC encoder wrote, checked against `docs/FORMAT.md` of the pinned donor commit: the descriptor
//! (`NAME_nntc.json`) and the DDS headers of the two latent textures. The worker's output is hostile input: every
//! number is bounded, every size is computed with checked arithmetic and the file length must match exactly.

use serde_json::Value;

/// Largest descriptor accepted, in bytes (a real one is a few KiB; the decoder weights are the bulk).
pub const MAX_DESCRIPTOR_BYTES: u64 = 4 * 1024 * 1024;
/// Largest edge of a texture, in texels.
pub const MAX_EDGE: u64 = 65_536;
/// Most levels of a mip chain (2^16 edge).
const MAX_LEVELS: u64 = 17;
const DDS_MAGIC: u32 = 0x2053_4444;
const HEADER_BYTES: u64 = 148;

/// The pixel formats `nntc-dds-1` uses (DXGI ids): `R8G8B8A8_UNORM` 28, `R8G8_UNORM` 49, `R8_UNORM` 61, `BC4_UNORM` 80, `BC5_UNORM` 83.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Rgba8,
    Rg8,
    R8,
    Bc4,
    Bc5,
}

impl Format {
    fn from_id(id: u64) -> Option<Self> {
        match id {
            28 => Some(Self::Rgba8),
            49 => Some(Self::Rg8),
            61 => Some(Self::R8),
            80 => Some(Self::Bc4),
            83 => Some(Self::Bc5),
            _ => None,
        }
    }

    /// Bytes of one mip level of `w` x `h` texels.
    fn level_bytes(self, w: u64, h: u64) -> Option<u64> {
        let blocks = || w.div_ceil(4).checked_mul(h.div_ceil(4));
        match self {
            Self::Bc4 => blocks()?.checked_mul(8),
            Self::Bc5 => blocks()?.checked_mul(16),
            Self::Rgba8 => w.checked_mul(h)?.checked_mul(4),
            Self::Rg8 => w.checked_mul(h)?.checked_mul(2),
            Self::R8 => w.checked_mul(h),
        }
    }
}

/// The two latent textures and the decoded extent, as the descriptor states them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// Material textures the decoder outputs (three channels each).
    pub textures_out: u32,
    pub lat0_file: String,
    pub lat1_file: String,
}

fn num(v: &Value, key: &str) -> Result<u64, String> {
    v.get(key).and_then(Value::as_u64).ok_or_else(|| format!("descriptor: `{key}` is missing or not a whole number"))
}

fn plain_name(v: &Value) -> Result<String, String> {
    let name = v.as_str().ok_or("descriptor: a texture has no `file`")?;
    let ok = !name.is_empty()
        && name.len() <= 128
        && !name.starts_with(['.', '-'])
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok { Ok(name.to_owned()) } else { Err(format!("descriptor: {name:?} is not a plain file name beside the descriptor")) }
}

/// Reads the descriptor (format `nntc-dds-1`, the single-file level-0 layout) and returns what the manifest needs.
/// A descriptor the donor's own viewer would refuse is refused here too; the two-file level 0 (three or four
/// channels on latent 0) is reported as unsupported, not misread.
pub fn read_descriptor(bytes: &[u8]) -> Result<(Layout, Value), String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("descriptor is not JSON: {e}"))?;
    match v.get("format").and_then(Value::as_str) {
        Some("nntc-dds-1") => {}
        other => return Err(format!("descriptor: unknown format {other:?}")),
    }
    let decode = v.get("decode").ok_or("descriptor: no `decode`")?;
    let (width, height, out) = (num(decode, "width")?, num(decode, "height")?, num(decode, "textures_out")?);
    if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE || !(1..=6).contains(&out) {
        return Err(format!("descriptor: decode extent {width}x{height} with {out} textures is out of range"));
    }
    if num(&v, "block")? != 4 || num(&v, "lod_bias_level1")? != 2 {
        return Err("descriptor: block must be 4 and lod_bias_level1 2".into());
    }
    let textures = v.get("textures").and_then(Value::as_array).ok_or("descriptor: no `textures`")?;
    let [t0, t1] = textures.as_slice() else {
        return Err("descriptor: exactly two textures (level 0 and level 1) are expected".into());
    };
    if t0.get("files").is_some() || t1.get("files").is_some() {
        return Err("unsupported: a two-file level 0 (three or four channels on latent 0)".into());
    }
    let dec = v.get("decoder").ok_or("descriptor: no `decoder`")?;
    if dec.get("type").and_then(Value::as_str) != Some("bilinear") || dec.get("output").and_then(Value::as_str) != Some("identity") {
        return Err("descriptor: the decoder must be the bilinear identity-output affine layer".into());
    }
    if dec.get("hidden").and_then(Value::as_array).is_none_or(|h| !h.is_empty()) {
        return Err("descriptor: the decoder must have no hidden layer".into());
    }
    let layout = Layout {
        width: u32::try_from(width).map_err(|_| "extent")?,
        height: u32::try_from(height).map_err(|_| "extent")?,
        textures_out: u32::try_from(out).map_err(|_| "textures")?,
        lat0_file: plain_name(t0.get("file").unwrap_or(&Value::Null))?,
        lat1_file: plain_name(t1.get("file").unwrap_or(&Value::Null))?,
    };
    Ok((layout, v))
}

fn le32(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u64::from(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?])))
}

/// Checks one DDS file against its descriptor entry and returns its format. The header is the 148-byte DX10 layout of
/// FORMAT.md section 2; the file length must equal the header plus every mip level, exactly.
pub fn check_dds(bytes: &[u8], entry: &Value, width: u64, height: u64) -> Result<Format, String> {
    if le32(bytes, 0) != Some(u64::from(DDS_MAGIC)) || le32(bytes, 4) != Some(124) || le32(bytes, 84) != Some(0x3031_5844) {
        return Err("not a DX10 DDS file".into());
    }
    let format = le32(bytes, 128).and_then(Format::from_id).ok_or("a DXGI format outside nntc-dds-1")?;
    let (h, w, mips) = (le32(bytes, 12).unwrap_or(0), le32(bytes, 16).unwrap_or(0), le32(bytes, 28).unwrap_or(0).max(1));
    if le32(bytes, 132) != Some(3) || le32(bytes, 140) != Some(1) {
        return Err("not a single 2D texture".into());
    }
    if (w, h) != (width, height) {
        return Err(format!("the file is {w}x{h}, the descriptor says {width}x{height}"));
    }
    if mips > MAX_LEVELS || num(entry, "mip_count")? != mips {
        return Err("the mip count differs from the descriptor".into());
    }
    if num(entry, "dxgi_format_id")? != le32(bytes, 128).unwrap_or(0) {
        return Err("the DXGI format differs from the descriptor".into());
    }
    let mut total = HEADER_BYTES;
    let (mut lw, mut lh) = (w, h);
    for _ in 0..mips {
        total = total.checked_add(format.level_bytes(lw, lh).ok_or("size overflow")?).ok_or("size overflow")?;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    if u64::try_from(bytes.len()).ok() != Some(total) {
        return Err(format!("the file is {} bytes, its header and mip chain need {total}", bytes.len()));
    }
    Ok(format)
}

/// The expected level-1 extent: a quarter of the decoded extent per axis, floored, at least one texel.
#[must_use]
pub fn level1_extent(width: u64, height: u64) -> (u64, u64) {
    ((width / 4).max(1), (height / 4).max(1))
}
