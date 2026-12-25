//! The CPU reference decoder of the NNTC payload (plan CFA4-TECH-INTEL-TSNC-001 16.3, P4-3), written from the donor's
//! `docs/FORMAT.md` (pinned commit): sections 4 to 6 (dequantisation, feature order, sampling rule). It decodes mip 0 only,
//! at the pixel centres: level 0 is read as one texel, level 1 bilinearly with clamp-to-edge addressing, both dequantised
//! AFTER the read (`value = lo + byte / 255 * (hi - lo)`), then `out = W phi + b` clamped to [0, 1] and rounded to 8 bits.
//! The block palette is evaluated in float, as a decoder does, never rounded to a byte first. Every number in the
//! descriptor and every byte of the files is hostile input: sizes are bounded, indexing is checked, nothing panics.

use serde_json::Value;

use crate::layout::{self, Format};

/// Most decoded texels (width x height) this decoder accepts, which bounds the output at about 300 MiB.
pub const MAX_DECODE_TEXELS: u64 = 1 << 24;
const HEADER_BYTES: usize = 148;
/// Most features (`C1 + C0 + C0 * C1` with `C0` 1..=2 and `C1` 1..=4 is 14).
const MAX_FEATURES: usize = 64;

/// The decoded material set: `textures_out` images of `width` x `height` RGB, 8 bits per channel, row-major.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub textures: Vec<Vec<u8>>,
}

struct Range {
    lo: Vec<f64>,
    hi: Vec<f64>,
}

fn finite_list(v: Option<&Value>, what: &str, min: usize) -> Result<Vec<f64>, String> {
    let list = v.and_then(Value::as_array).ok_or_else(|| format!("descriptor: `{what}` is missing"))?;
    if list.len() < min || list.len() > 1 << 20 {
        return Err(format!("descriptor: `{what}` has {} entries, at least {min} are needed", list.len()));
    }
    list.iter().map(|x| x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| format!("descriptor: `{what}` has a value that is not a finite number"))).collect()
}

fn range_of(entry: &Value, channels: usize) -> Result<Range, String> {
    let dq = entry.get("dequantise").ok_or("descriptor: a texture has no `dequantise`")?;
    if dq.get("kind").and_then(Value::as_str) != Some("range") || dq.get("levels").and_then(Value::as_u64) != Some(255) {
        return Err("unsupported: only the `range` dequantisation at 255 levels (8-bit planes) is decoded".into());
    }
    Ok(Range { lo: finite_list(dq.get("lo"), "lo", channels)?, hi: finite_list(dq.get("hi"), "hi", channels)? })
}

fn le_u32(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?])).ok()
}

/// One BC4 block's value at texel `index` (0..16), in the 0..=255 scale and in float: the Direct3D palette.
fn bc4_value(block: &[u8], index: usize) -> Option<f64> {
    if index >= 16 {
        return None;
    }
    let (r0, r1) = (f64::from(*block.first()?), f64::from(*block.get(1)?));
    let bits = block.get(2..8)?.iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
    let k = u32::try_from((bits >> (3 * u32::try_from(index).ok()?)) & 7).ok()?;
    let kf = f64::from(k);
    Some(match k {
        0 => r0,
        1 => r1,
        _ if r0 > r1 => ((8.0 - kf) * r0 + (kf - 1.0) * r1) / 7.0,
        6 => 0.0,
        7 => 255.0,
        _ => ((6.0 - kf) * r0 + (kf - 1.0) * r1) / 5.0,
    })
}

fn dequant(range: &Range, c: usize, byte: f64) -> f64 {
    let (lo, hi) = (range.lo.get(c).copied().unwrap_or(0.0), range.hi.get(c).copied().unwrap_or(0.0));
    lo + byte / 255.0 * (hi - lo)
}

/// Decodes mip 0 of the payload: `descriptor` is the JSON file, `lat0` and `lat1` the two DDS files, normally already
/// checked by [`layout::check_dds`] (the headers are read again here, so a caller that skipped the check gets an error).
pub fn decode_mip0(descriptor: &[u8], lat0: &[u8], lat1: &[u8]) -> Result<Decoded, String> {
    let (layout, desc) = layout::read_descriptor(descriptor)?;
    let desc = &desc;
    let (w, h) = (u64::from(layout.width), u64::from(layout.height));
    if w.checked_mul(h).is_none_or(|t| t > MAX_DECODE_TEXELS) {
        return Err(format!("unsupported: {w}x{h} texels is more than the reference decoder takes ({MAX_DECODE_TEXELS})"));
    }
    let (wu, hu) = (usize::try_from(w).map_err(|_| "extent")?, usize::try_from(h).map_err(|_| "extent")?);
    let textures = desc.get("textures").and_then(Value::as_array).ok_or("descriptor: no `textures`")?;
    let (t0, t1) = (textures.first().ok_or("descriptor: no level 0")?, textures.get(1).ok_or("descriptor: no level 1")?);
    let dec = desc.get("decoder").ok_or("descriptor: no `decoder`")?;
    let num =
        |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).ok_or_else(|| format!("descriptor: `{k}` is missing"));
    let (c0, c1, nin, nout) = (num(dec, "C0")?, num(dec, "C1")?, num(dec, "nin")?, num(dec, "nout")?);
    if dec.get("terms").and_then(Value::as_str) != Some("a b sc") {
        return Err("descriptor: the decoder terms must be exactly `a b sc`".into());
    }
    if !(1..=2).contains(&c0) || !(1..=4).contains(&c1) || nin != c1 + c0 + c0 * c1 || nin > MAX_FEATURES {
        return Err(format!("descriptor: C0={c0}, C1={c1}, nin={nin} is not a layout this decoder takes"));
    }
    if nout != 3 * layout.textures_out as usize {
        return Err("descriptor: `nout` is not three times the output textures".into());
    }
    let layer = dec
        .get("layers")
        .and_then(Value::as_array)
        .filter(|l| l.len() == 1)
        .and_then(|l| l.first())
        .ok_or("descriptor: the decoder needs exactly one layer")?;
    if num(layer, "rows")? != nout || num(layer, "cols")? != nin {
        return Err("descriptor: the layer is not `nout` x `nin`".into());
    }
    let weights = finite_list(layer.get("weights"), "weights", nout * nin)?;
    let bias = finite_list(layer.get("bias"), "bias", nout)?;
    if weights.len() != nout * nin || bias.len() != nout {
        return Err("descriptor: the layer's weights or bias have the wrong length".into());
    }

    // Level 0: BC5 (two channels) or BC4 (one), one texel per output texel.
    let (r0, r1) = (range_of(t0, c0)?, range_of(t1, c1)?);
    let f0 = header_format(lat0, w, h, "level 0")?;
    let blocks_per_row = wu.div_ceil(4);
    let block_bytes = match (f0, c0) {
        (Format::Bc5, 2) => 16,
        (Format::Bc4, 1) => 8,
        _ => return Err("unsupported: level 0 must be BC5 with two channels or BC4 with one".into()),
    };
    // Level 1: raw 8-bit channels at a quarter of the extent.
    let (w1, h1) = layout::level1_extent(w, h);
    let (w1u, h1u) = (usize::try_from(w1).map_err(|_| "extent")?, usize::try_from(h1).map_err(|_| "extent")?);
    let f1 = header_format(lat1, w1, h1, "level 1")?;
    let stored = match f1 {
        Format::Rgba8 => 4,
        Format::Rg8 => 2,
        Format::R8 => 1,
        _ => return Err("unsupported: level 1 must be an uncompressed 8-bit format".into()),
    };
    if c1 > stored {
        return Err("descriptor: level 1 stores fewer channels than the decoder uses".into());
    }
    let mut plane1 = Vec::with_capacity(w1u * h1u * c1);
    for i in 0..w1u * h1u {
        for c in 0..c1 {
            let byte = lat1.get(HEADER_BYTES + i * stored + c).ok_or("level 1 is shorter than its header says")?;
            plane1.push(dequant(&r1, c, f64::from(*byte)));
        }
    }
    let taps = |n: usize, np: usize| -> Vec<(usize, usize, f64)> {
        (0..n)
            .map(|p| {
                let x = (p as f64 + 0.5) / n as f64 * np as f64 - 0.5;
                let x0 = x.floor();
                let last = np.saturating_sub(1) as f64;
                (x0.clamp(0.0, last) as usize, (x0 + 1.0).clamp(0.0, last) as usize, x - x0)
            })
            .collect()
    };
    let (xt, yt) = (taps(wu, w1u), taps(hu, h1u));

    let mut out: Vec<Vec<u8>> = vec![vec![0u8; wu * hu * 3]; layout.textures_out as usize];
    let mut phi = [0.0f64; MAX_FEATURES];
    let mut s = [0.0f64; 2];
    let mut c = [0.0f64; 4];
    for (y, &(ya, yb, fy)) in yt.iter().enumerate() {
        for (x, &(xa, xb, fx)) in xt.iter().enumerate() {
            let block_at = (y / 4 * blocks_per_row + x / 4) * block_bytes;
            let texel = (y % 4) * 4 + x % 4;
            for (i, sv) in s.iter_mut().enumerate().take(c0) {
                let blk = lat0.get(HEADER_BYTES + block_at + i * 8..HEADER_BYTES + block_at + i * 8 + 8).ok_or("level 0 is shorter than its header says")?;
                *sv = dequant(&r0, i, bc4_value(blk, texel).ok_or("a malformed BC4 block")?);
            }
            for (j, cv) in c.iter_mut().enumerate().take(c1) {
                let at = |yy: usize, xx: usize| plane1.get((yy * w1u + xx) * c1 + j).copied().unwrap_or(0.0);
                *cv = (at(ya, xa) * (1.0 - fx) + at(ya, xb) * fx) * (1.0 - fy) + (at(yb, xa) * (1.0 - fx) + at(yb, xb) * fx) * fy;
            }
            let mut n = 0;
            for v in c.iter().take(c1).chain(s.iter().take(c0)) {
                phi[n] = *v;
                n += 1;
            }
            for sv in s.iter().take(c0) {
                for cv in c.iter().take(c1) {
                    phi[n] = sv * cv;
                    n += 1;
                }
            }
            for (r, bias_r) in bias.iter().enumerate() {
                let row = weights.get(r * nin..(r + 1) * nin).ok_or("weights")?;
                let v = row.iter().zip(phi.iter()).fold(*bias_r, |acc, (wt, f)| acc + wt * f);
                let byte = (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8;
                if let Some(px) = out.get_mut(r / 3).and_then(|t| t.get_mut((y * wu + x) * 3 + r % 3)) {
                    *px = byte;
                }
            }
        }
    }
    Ok(Decoded { width: layout.width, height: layout.height, textures: out })
}

fn header_format(bytes: &[u8], w: u64, h: u64, what: &str) -> Result<Format, String> {
    let id = le_u32(bytes, 128).ok_or_else(|| format!("{what} has no DDS header"))?;
    let format = match id {
        28 => Format::Rgba8,
        49 => Format::Rg8,
        61 => Format::R8,
        80 => Format::Bc4,
        83 => Format::Bc5,
        _ => return Err(format!("{what}: a DXGI format outside nntc-dds-1")),
    };
    let (dw, dh) = (le_u32(bytes, 16), le_u32(bytes, 12));
    if (dw.and_then(|v| u64::try_from(v).ok()), dh.and_then(|v| u64::try_from(v).ok())) != (Some(w), Some(h)) {
        return Err(format!("{what}: the DDS extent differs from the descriptor"));
    }
    Ok(format)
}

/// `bc4_value` for the unit tests in `tests.rs`.
#[cfg(test)]
pub(crate) fn bc4_value_for_tests(block: &[u8], index: usize) -> Option<f64> {
    bc4_value(block, index)
}
