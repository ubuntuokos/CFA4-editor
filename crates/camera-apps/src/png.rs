//! Minimal PNG writer for CAM-MARK storyboard frames. Pure Rust, no extra crate.
//! Stored (uncompressed) DEFLATE keeps the encoder small and deterministic.

use crate::CameraAppsError;

const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const MAX_EDGE: u32 = 4096;

/// Encode an RGBA8 buffer as a PNG. `rgba.len()` must be `width * height * 4`.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, CameraAppsError> {
    if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
        return Err(CameraAppsError::Invalid("PNG size is out of range".into()));
    }
    let pixels =
        (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)).ok_or_else(|| CameraAppsError::Invalid("PNG size overflow".into()))?;
    if rgba.len() != pixels {
        return Err(CameraAppsError::Invalid("PNG pixel buffer length does not match the size".into()));
    }
    let mut raw = Vec::new();
    let stride = (width as usize).saturating_mul(4);
    raw.reserve(height as usize * (stride + 1));
    for y in 0..height as usize {
        raw.push(0); // filter None
        let start = y.saturating_mul(stride);
        let end = start.saturating_add(stride);
        let row = rgba.get(start..end).ok_or_else(|| CameraAppsError::Invalid("PNG row is out of range".into()))?;
        raw.extend_from_slice(row);
    }
    let zlib = zlib_store(&raw)?;
    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_chunk(&mut out, b"IHDR", &ihdr)?;
    write_chunk(&mut out, b"IDAT", &zlib)?;
    write_chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}

/// True when `bytes` starts with the PNG signature and contains IHDR/IEND.
pub fn looks_like_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&SIGNATURE) && bytes.windows(4).any(|w| w == b"IHDR") && bytes.windows(4).any(|w| w == b"IEND")
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), CameraAppsError> {
    let len = u32::try_from(data.len()).map_err(|_| CameraAppsError::Invalid("PNG chunk is too large".into()))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_src = Vec::with_capacity(4 + data.len());
    crc_src.extend_from_slice(kind);
    crc_src.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_src).to_be_bytes());
    Ok(())
}

fn zlib_store(data: &[u8]) -> Result<Vec<u8>, CameraAppsError> {
    let mut out = vec![0x78, 0x01];
    let mut offset = 0usize;
    while offset < data.len() || data.is_empty() {
        let remain = data.len().saturating_sub(offset);
        let take = remain.min(65535);
        let last = offset.saturating_add(take) >= data.len();
        out.push(if last { 0x01 } else { 0x00 });
        let len = take as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        if take > 0 {
            let slice = data.get(offset..offset + take).ok_or_else(|| CameraAppsError::Invalid("PNG deflate slice is out of range".into()))?;
            out.extend_from_slice(slice);
        }
        offset = offset.saturating_add(take);
        if data.is_empty() {
            break;
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    Ok(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_one_pixel_png() {
        let png = encode_rgba(1, 1, &[255, 0, 0, 255]).unwrap();
        assert!(looks_like_png(&png));
        assert!(encode_rgba(0, 1, &[]).is_err());
        assert!(encode_rgba(1, 1, &[0, 0, 0]).is_err());
    }
}
