//! Writing gain map JPEGs: a primary (SDR base) JPEG and a gain map JPEG joined into one Ultra HDR
//! file, the layout the reader in this module opens and other Ultra HDR / ISO 21496-1 readers expect:
//! - the gain map picture carries its parameters twice, as XMP `hdrgm` (Adobe Gain Map
//!   Specification 1.0, Ultra HDR v1.1) and as an ISO 21496-1 block;
//! - the primary picture carries an MPF index (CIPA DC-007, two entries: the baseline primary and
//!   the gain map), the XMP `hdrgm:Version` with the GContainer directory, and the version-only ISO
//!   21496-1 block that announces the gain map.

use super::{GainMapParams, iso, jpeg, xmp};

/// A marker segment (`FF marker`, big-endian length, payload).
fn segment(marker: u8, body: &[u8]) -> Result<Vec<u8>, String> {
    let len = u16::try_from(body.len() + 2).map_err(|_| "marker segment too long".to_string())?;
    let mut v = vec![0xFF, marker];
    v.extend(len.to_be_bytes());
    v.extend(body);
    Ok(v)
}

/// `pic` with `segs` inserted after its SOI and a leading JFIF APP0 (which must stay first).
fn insert(pic: &[u8], segs: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    if !pic.starts_with(&[0xFF, 0xD8]) {
        return Err("not a JPEG picture".into());
    }
    let mut at = 2;
    if pic.get(2..4) == Some(&[0xFF, 0xE0]) && pic.get(6..11) == Some(b"JFIF\0") {
        at += 2 + usize::from(u16::from_be_bytes([pic[4], pic[5]]));
    }
    if at > pic.len() {
        return Err("damaged JPEG header".into());
    }
    Ok([&pic[..at], &segs.concat(), &pic[at..]].concat())
}

/// The MPF segment payload for a primary picture of `first_len` bytes followed by a gain map of
/// `map_len` bytes, whose TIFF header will sit at `tiff_at` in the file.
fn mpf(first_len: usize, map_len: usize, tiff_at: usize) -> Result<Vec<u8>, String> {
    let u32_of = |v: usize| u32::try_from(v).map_err(|_| "file too large for MPF".to_string());
    let mut v = b"MPF\0MM\0*".to_vec();
    v.extend(8u32.to_be_bytes()); // first IFD right after the header
    v.extend(3u16.to_be_bytes());
    v.extend([0xB0, 0x00, 0, 7, 0, 0, 0, 4, b'0', b'1', b'0', b'0']); // MPFVersion "0100"
    v.extend([0xB0, 0x01, 0, 4, 0, 0, 0, 1, 0, 0, 0, 2]); // NumberOfImages 2
    v.extend([0xB0, 0x02, 0, 7, 0, 0, 0, 32]); // MPEntry, 2 x 16 bytes, at offset 50
    v.extend(50u32.to_be_bytes());
    v.extend(0u32.to_be_bytes()); // no next IFD
    // primary: representative image flag, JPEG, Baseline MP Primary Image
    v.extend(0x2003_0000u32.to_be_bytes());
    v.extend(u32_of(first_len)?.to_be_bytes());
    v.extend([0; 8]);
    // gain map: JPEG, type code undefined (as Ultra HDR files write it)
    v.extend(0u32.to_be_bytes());
    v.extend(u32_of(map_len)?.to_be_bytes());
    v.extend(u32_of(first_len - tiff_at)?.to_be_bytes());
    v.extend([0; 4]);
    Ok(v)
}

/// Join the SDR base JPEG `base` and the gain map JPEG `map` (a grey or RGB picture of the encoded
/// gain, `(log2 boost - min) / (max - min)` raised to `gamma`) described by `p` into one file.
pub fn encode(base: &[u8], map: &[u8], p: &GainMapParams) -> Result<Vec<u8>, String> {
    p.validate()?;
    if p.backward {
        return Err("only SDR-base gain maps are written".into());
    }
    let mut map_xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    map_xmp.extend(xmp::write(p).as_bytes());
    let iso_block = [jpeg::ISO_ID, &iso::write(p)].concat();
    let map = insert(map, &[segment(0xE1, &map_xmp)?, segment(0xE2, &iso_block)?])?;

    let mut primary_xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    primary_xmp.extend(xmp::write_primary(map.len()).as_bytes());
    let app1 = segment(0xE1, &primary_xmp)?;
    let announce = segment(0xE2, &[jpeg::ISO_ID, &iso::PRIMARY].concat())?;
    // the MPF segment has a fixed size, so the primary's final length is known before it is filled
    let mpf_len = 4 + mpf(0, 0, 0).map(|v| v.len()).unwrap_or(0);
    let placeholder = segment(0xE2, &vec![0; mpf_len - 4])?;
    let first = insert(base, &[placeholder.clone(), app1.clone(), announce.clone()])?;
    let mpf_at = first.windows(placeholder.len()).position(|w| w == placeholder.as_slice()).ok_or("MPF placeholder lost")?;
    let tiff_at = mpf_at + 4 + 4;
    let body = mpf(first.len(), map.len(), tiff_at)?;
    let real = segment(0xE2, &body)?;
    let mut out = first;
    out[mpf_at..mpf_at + real.len()].copy_from_slice(&real);
    out.extend(map);
    Ok(out)
}
