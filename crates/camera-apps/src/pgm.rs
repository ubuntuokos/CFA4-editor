//! Bounded PGM (P5/P2) reader used by tests and as a fallback sequence loader.

use cfa4_camera_core::{GrayImage, MAX_PIXELS, MAX_SIDE};

use crate::CameraAppsError;

fn next_token<'a>(bytes: &'a [u8], i: &mut usize) -> Option<&'a [u8]> {
    while *i < bytes.len() {
        let b = bytes[*i];
        if b == b'#' {
            while *i < bytes.len() && bytes[*i] != b'\n' {
                *i += 1;
            }
            continue;
        }
        if b.is_ascii_whitespace() {
            *i += 1;
            continue;
        }
        break;
    }
    if *i >= bytes.len() {
        return None;
    }
    let start = *i;
    while *i < bytes.len() && !bytes[*i].is_ascii_whitespace() && bytes[*i] != b'#' {
        *i += 1;
    }
    Some(&bytes[start..*i])
}

fn parse_usize(tok: &[u8]) -> Result<usize, CameraAppsError> {
    let s = std::str::from_utf8(tok).map_err(|_| CameraAppsError::Invalid("truncated image".into()))?;
    s.parse::<usize>().map_err(|_| CameraAppsError::Invalid("truncated image".into()))
}

/// Decode a PGM buffer into a [`GrayImage`]. Hostile or truncated input returns an error.
pub fn decode_pgm(bytes: &[u8]) -> Result<GrayImage, CameraAppsError> {
    if bytes.len() < 3 {
        return Err(CameraAppsError::Invalid("truncated image".into()));
    }
    let mut i = 0usize;
    let magic = next_token(bytes, &mut i).ok_or_else(|| CameraAppsError::Invalid("truncated image".into()))?;
    let binary = magic == b"P5";
    let ascii = magic == b"P2";
    if !binary && !ascii {
        return Err(CameraAppsError::Invalid("unsupported image".into()));
    }
    let w = parse_usize(next_token(bytes, &mut i).ok_or_else(|| CameraAppsError::Invalid("truncated image".into()))?)?;
    let h = parse_usize(next_token(bytes, &mut i).ok_or_else(|| CameraAppsError::Invalid("truncated image".into()))?)?;
    let maxv = parse_usize(next_token(bytes, &mut i).ok_or_else(|| CameraAppsError::Invalid("truncated image".into()))?)?;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(CameraAppsError::Invalid("bad image size".into()));
    }
    let n = w.checked_mul(h).ok_or_else(|| CameraAppsError::Invalid("image size overflow".into()))?;
    if n > MAX_PIXELS {
        return Err(CameraAppsError::Invalid("image pixel count exceeds limit".into()));
    }
    if maxv == 0 || maxv > 65535 {
        return Err(CameraAppsError::Invalid("bad image maxval".into()));
    }
    let mut luma = vec![0u8; n];
    if binary {
        if i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let rest = bytes.get(i..).unwrap_or(&[]);
        if rest.len() < n {
            return Err(CameraAppsError::Invalid("truncated image".into()));
        }
        for (dst, src) in luma.iter_mut().zip(rest.iter()) {
            *dst = *src;
        }
    } else {
        for dst in &mut luma {
            let v = parse_usize(next_token(bytes, &mut i).ok_or_else(|| CameraAppsError::Invalid("truncated image".into()))?)?;
            *dst = v.min(255) as u8;
        }
    }
    GrayImage::from_luma8(w, h, &luma).map_err(|e| CameraAppsError::Invalid(e.to_string()))
}

/// Encode a grayscale image as binary PGM (tests).
pub fn encode_pgm(img: &GrayImage) -> Vec<u8> {
    let mut out = format!("P5\n{} {}\n255\n", img.w, img.h).into_bytes();
    out.extend(img.px.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    out
}
