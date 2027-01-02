//! A bounded look at an OpenEXR header: enough to refuse a file whose size, flags or data window do
//! not match the job, before any reader decodes a pixel. It reads no pixels and allocates only the
//! header bytes it is given (the caller reads at most [`MAX_HEADER`]).

/// The most header bytes examined.
pub const MAX_HEADER: usize = 64 * 1024;
const MAX_ATTRS: usize = 512;
const MAGIC: [u8; 4] = [0x76, 0x2f, 0x31, 0x01];

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExrError {
    #[error("not an OpenEXR file")]
    Magic,
    #[error("unsupported OpenEXR version or layout (deep, multi-part or unknown flags)")]
    Layout,
    #[error("the header is truncated or too large")]
    Header,
    #[error("no valid data window")]
    Window,
}

/// What the header says about the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExrInfo {
    pub width: u32,
    pub height: u32,
}

fn take_cstr(b: &[u8], at: &mut usize, max: usize) -> Result<Vec<u8>, ExrError> {
    let start = *at;
    let end = b.get(start..).and_then(|s| s.iter().position(|&c| c == 0)).ok_or(ExrError::Header)?;
    if end > max {
        return Err(ExrError::Header);
    }
    *at = start + end + 1;
    Ok(b[start..start + end].to_vec())
}

fn le_i32(b: &[u8], at: usize) -> Option<i32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Parse the header in `bytes` (the start of the file).
pub fn probe(bytes: &[u8]) -> Result<ExrInfo, ExrError> {
    if bytes.get(..4) != Some(&MAGIC[..]) {
        return Err(ExrError::Magic);
    }
    let version = le_i32(bytes, 4).ok_or(ExrError::Header)?;
    // low byte = version 2; bit 9 tiled, bit 10 long names are allowed; bit 11 deep and bit 12 multi-part are not.
    if version & 0xff != 2 || version & (1 << 11) != 0 || version & (1 << 12) != 0 || version as u32 & !0x0000_06ff != 0 {
        return Err(ExrError::Layout);
    }
    let mut at = 8;
    let mut window = None;
    for _ in 0..MAX_ATTRS {
        if bytes.get(at) == Some(&0) {
            let w = window.ok_or(ExrError::Window)?;
            return Ok(w);
        }
        let name = take_cstr(bytes, &mut at, 255)?;
        let kind = take_cstr(bytes, &mut at, 255)?;
        let size = le_i32(bytes, at).ok_or(ExrError::Header)?;
        at += 4;
        let size = usize::try_from(size).map_err(|_| ExrError::Header)?;
        let end = at.checked_add(size).filter(|&e| e <= bytes.len()).ok_or(ExrError::Header)?;
        if name == b"dataWindow" {
            if kind != b"box2i" || size != 16 {
                return Err(ExrError::Window);
            }
            let v = |i: usize| le_i32(bytes, at + 4 * i).map(i64::from).ok_or(ExrError::Header);
            let (x0, y0, x1, y1) = (v(0)?, v(1)?, v(2)?, v(3)?);
            let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
            let (w, h) = (u32::try_from(w).map_err(|_| ExrError::Window)?, u32::try_from(h).map_err(|_| ExrError::Window)?);
            if w == 0 || h == 0 {
                return Err(ExrError::Window);
            }
            window = Some(ExrInfo { width: w, height: h });
        }
        at = end;
    }
    Err(ExrError::Header)
}

/// A minimal valid header for tests and fixtures: `width` x `height`, no pixels.
pub fn header_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.extend_from_slice(&2i32.to_le_bytes());
    v.extend_from_slice(b"dataWindow\0box2i\0");
    v.extend_from_slice(&16i32.to_le_bytes());
    for n in [0i32, 0, width as i32 - 1, height as i32 - 1] {
        v.extend_from_slice(&n.to_le_bytes());
    }
    v.push(0);
    v
}
