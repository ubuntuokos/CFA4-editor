//! SMPTE ST 428-24:2024 packed images: a DCDM X'Y'Z' image (ST 428-1) as one mathematically
//! lossless JPEG 2000 codestream, `.pdc.j2c` files in a numbered sequence.
//!
//! Written from the standard's clauses (section numbers in the comments), not from its sample
//! files. ST 2067-40 (the encoding constraints a packed image also meets) is not implemented
//! here beyond what the encoder already does for HTJ2K.
//!
//! - [`encode_packed`]: 12-bit X'Y'Z' planes to a lossless HTJ2K, RPCL codestream with the COM
//!   marker of Table 1.
//! - [`decode_packed`]: a packed image back to its three 12-bit planes.
//! - [`inspect`]: the checks of section 5 on a codestream, as a list of [`Issue`]s.
//! - [`parse_file_name`], [`check_sequence`]: the file naming of section 6.
//! - [`to_tiff16`], [`from_tiff16`]: the padding of section 8 (informative).

use crate::{EncodeOptions, Error, Image, Plane, Progression, Result, decode, encode, parse_header};

/// Rcom of the marker of Table 1: 1, Latin text.
pub const COM_RCOM: u16 = 1;
/// Ccom of the marker of Table 1.
pub const COM_TEXT: &[u8] = b"SMPTE DCDM X'Y'Z' image as defined in SMPTE ST 428-1";
/// The suffix of a packed image file name (section 6).
pub const SUFFIX: &str = ".pdc.j2c";
/// Longest file name (section 6).
pub const MAX_NAME: usize = 128;

/// Operational levels of ST 428-1 Table 1: (width, height, frames per second).
const LEVELS: [(u32, u32, u32); 9] = [
    (4096, 2160, 24),
    (2048, 1080, 48),
    (2048, 1080, 24),
    (4096, 2160, 25),
    (4096, 2160, 30),
    (2048, 1080, 25),
    (2048, 1080, 30),
    (2048, 1080, 50),
    (2048, 1080, 60),
];

/// A finding of [`inspect`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// `true` for a "shall" that is not met, `false` for a "should".
    pub error: bool,
    pub message: String,
}

fn issue(error: bool, message: impl Into<String>) -> Issue {
    Issue { error, message: message.into() }
}

/// The main header's COM markers (Rcom, text), up to the first SOT.
fn comments(data: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pos = 2usize;
    while let Some(m) = data.get(pos..pos + 4) {
        if m[0] != 0xFF || m[1] == 0x90 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([m[2], m[3]]));
        if len < 2 {
            break;
        }
        let Some(body) = data.get(pos + 4..pos + 2 + len) else { break };
        if m[1] == 0x64
            && let [a, b, text @ ..] = body
        {
            out.push((u16::from_be_bytes([*a, *b]), text.to_vec()));
        }
        pos += 2 + len;
    }
    out
}

/// Checks `data` (a codestream, or a JP2 file's) against section 5 and ST 428-1: three
/// 12-bit unsigned components with no sub-sampling on the image origin, a size within one of the
/// operational levels, the reversible wavelet (mathematically lossless), at most one COM marker
/// of Table 1 (and it should be present), and RPCL with the HT block coder (should).
pub fn inspect(data: &[u8]) -> Result<Vec<Issue>> {
    let cs = crate::codestream(data)?;
    let h = parse_header(cs)?;
    let mut out = Vec::new();
    if h.components.len() != 3 {
        out.push(issue(true, format!("{} components, not the three of X'Y'Z'", h.components.len())));
    }
    for (i, c) in h.components.iter().enumerate() {
        if c.precision != 12 || c.signed {
            out.push(issue(true, format!("component {i} is {} bits {}, not 12-bit unsigned", c.precision, if c.signed { "signed" } else { "unsigned" })));
        }
        if c.dx != 1 || c.dy != 1 {
            out.push(issue(true, format!("component {i} is sub-sampled ({}, {})", c.dx, c.dy)));
        }
    }
    if h.x0 != 0 || h.y0 != 0 {
        out.push(issue(true, "the image area does not start at the origin"));
    }
    let (w, ht) = (h.x1.saturating_sub(h.x0), h.y1.saturating_sub(h.y0));
    // ST 428-1 section 5: no larger than a level, and reaching its maximum in one or both directions
    if !LEVELS.iter().any(|&(lw, lh, _)| w <= lw && ht <= lh && (w == lw || ht == lh)) {
        out.push(issue(true, format!("{w}x{ht} pixels is not within an operational level of ST 428-1 (2048x1080 or 4096x2160)")));
    }
    if !h.reversible {
        out.push(issue(true, "the wavelet is the irreversible 9/7, a packed image is lossless"));
    }
    let coms: Vec<_> = comments(cs).into_iter().filter(|(r, t)| *r == COM_RCOM && t == COM_TEXT).collect();
    if coms.len() > 1 {
        out.push(issue(true, "more than one COM marker of Table 1"));
    } else if coms.is_empty() {
        out.push(issue(false, "no COM marker of Table 1 in the main header"));
    }
    if h.progression != 2 {
        out.push(issue(false, "the progression order is not RPCL"));
    }
    if h.capabilities & 0x4000 == 0 {
        out.push(issue(false, "Pcap15 is not set: the HT block coder is not signalled"));
    }
    Ok(out)
}

/// Adds the COM marker of Table 1 to the main header, before the first tile-part.
fn add_com(cs: &[u8]) -> Result<Vec<u8>> {
    let mut pos = 2usize;
    loop {
        let m = cs.get(pos..pos + 4).ok_or(Error::Truncated)?;
        if m[0] != 0xFF {
            return Err(Error::Invalid("marker expected"));
        }
        if m[1] == 0x90 {
            break;
        }
        pos += 2 + usize::from(u16::from_be_bytes([m[2], m[3]]));
    }
    let mut out = cs.get(..pos).ok_or(Error::Truncated)?.to_vec();
    out.extend([0xFF, 0x64]);
    out.extend(((COM_TEXT.len() + 4) as u16).to_be_bytes());
    out.extend(COM_RCOM.to_be_bytes());
    out.extend(COM_TEXT);
    out.extend(cs.get(pos..).ok_or(Error::Truncated)?);
    Ok(out)
}

/// Encodes three 12-bit planes (X', Y', Z', each `width * height` values 0..=4095, raster order)
/// as a packed image: reversible 5/3 with the multiple-component transform, HTJ2K, RPCL, five
/// levels, 128-wide 32-high code-blocks and 256 precincts (128 at the lowest resolution), one
/// quality layer, and the COM marker of Table 1.
pub fn encode_packed(width: u32, height: u32, planes: [&[u16]; 3]) -> Result<Vec<u8>> {
    let n = u64::from(width) * u64::from(height);
    if width == 0 || height == 0 || planes.iter().any(|p| p.len() as u64 != n) {
        return Err(Error::Invalid("the planes do not match the image size"));
    }
    if planes.iter().any(|p| p.iter().any(|&v| v > 4095)) {
        return Err(Error::Invalid("a sample is above 4095"));
    }
    let comp = |p: &[u16]| Plane { width, height, precision: 12, signed: false, dx: 1, dy: 1, data: p.iter().map(|&v| i32::from(v)).collect() };
    let image = Image { width, height, components: planes.iter().map(|p| comp(p)).collect(), mct: false };
    let opts = EncodeOptions { progression: Progression::Rpcl, code_block: (7, 5), precincts: vec![(7, 7), (8, 8)], ht: true, ..EncodeOptions::lossless() };
    add_com(&encode(&image, &opts)?)
}

/// A decoded packed image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    pub width: u32,
    pub height: u32,
    /// X', Y' and Z', 12 bits each, raster order.
    pub planes: [Vec<u16>; 3],
}

/// Decodes a packed image. A codestream that is not three 12-bit unsigned full-size components
/// is an [`Error::Invalid`] (use [`inspect`] for why).
pub fn decode_packed(data: &[u8]) -> Result<Packed> {
    let img = decode(data)?;
    let [a, b, c] = <[Plane; 3]>::try_from(img.components).map_err(|_| Error::Invalid("not three components"))?;
    let take = |p: Plane| -> Result<Vec<u16>> {
        if p.precision != 12 || p.signed || p.dx != 1 || p.dy != 1 || p.width != img.width || p.height != img.height {
            return Err(Error::Invalid("not a 12-bit unsigned full-size component"));
        }
        p.data.iter().map(|&v| u16::try_from(v).ok().filter(|&v| v <= 4095).ok_or(Error::Invalid("sample out of range"))).collect()
    };
    Ok(Packed { width: img.width, height: img.height, planes: [take(a)?, take(b)?, take(c)?] })
}

/// Pads a 12-bit sample to the 16-bit TIFF sample of RP 428-5 (section 8).
pub fn to_tiff16(v: u16) -> u16 {
    (v & 0x0FFF) << 4
}

/// The 12 most significant bits of a 16-bit TIFF sample (section 8).
pub fn from_tiff16(v: u16) -> u16 {
    v >> 4
}

/// The parts of a packed image file name (section 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileName {
    pub sequence: Option<String>,
    pub frame: u64,
    /// Characters of the frame number, with its leading zeros.
    pub digits: usize,
}

/// Parses `[sequence-name "."] frame-number ".pdc.j2c"` (at most 128 characters). The sequence
/// name is letters, digits, `_`, `-` and `.`. The ABNF of the frame number (`1*%d49-57`) allows
/// only the digits 1 to 9, but the standard's own example is `000192`, so every digit is accepted.
pub fn parse_file_name(name: &str) -> Option<FileName> {
    if name.len() > MAX_NAME || !name.is_ascii() {
        return None;
    }
    let stem = name.strip_suffix(SUFFIX)?;
    let digits = stem.bytes().rev().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let (seq, frame) = stem.split_at(stem.len() - digits);
    let sequence = match seq {
        "" => None,
        s => {
            let s = s.strip_suffix('.')?;
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')) {
                return None;
            }
            Some(s.to_string())
        }
    };
    Some(FileName { sequence, frame: frame.parse().ok()?, digits })
}

/// Checks the names of one directory's files as a sequence (section 6): each a valid name, one
/// sequence name, one frame-number length, and consecutive frame numbers. Returns the problems.
pub fn check_sequence(names: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut parsed = Vec::new();
    for n in names {
        match parse_file_name(n) {
            Some(p) => parsed.push(p),
            None => out.push(format!("'{n}' is not a packed image file name")),
        }
    }
    if let Some(first) = parsed.first() {
        if parsed.iter().any(|p| p.sequence != first.sequence) {
            out.push("the sequence name differs between files".into());
        }
        if parsed.iter().any(|p| p.digits != first.digits) {
            out.push("the frame numbers are not all of the same length".into());
        }
    }
    let mut frames: Vec<u64> = parsed.iter().map(|p| p.frame).collect();
    frames.sort_unstable();
    if let Some(&n) = frames.first() {
        for (i, f) in frames.iter().enumerate() {
            if *f != n.saturating_add(i as u64) {
                out.push(format!("the frame numbers are not consecutive at {f}"));
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32, seed: u32) -> Vec<u16> {
        (0..w * h).map(|i| ((i.wrapping_mul(2654435761).wrapping_add(seed) >> 7) & 0xFFF) as u16 / 2 + (i % w) as u16).map(|v| v.min(4095)).collect()
    }

    #[test]
    fn a_packed_image_round_trips_exactly() {
        let (w, h) = (70, 45);
        let planes = [gradient(w, h, 1), gradient(w, h, 2), gradient(w, h, 3)];
        let cs = encode_packed(w, h, [&planes[0], &planes[1], &planes[2]]).unwrap();
        let back = decode_packed(&cs).unwrap();
        assert_eq!((back.width, back.height), (w, h));
        assert_eq!(back.planes, planes);
        let hdr = parse_header(&cs).unwrap();
        assert_eq!((hdr.progression, hdr.capabilities & 0x4000, hdr.reversible), (2, 0x4000, true));
        // every code value survives, the extremes included
        let mut p = vec![0u16; (w * h) as usize];
        p[0] = 4095;
        p[1] = 1;
        let cs = encode_packed(w, h, [&p, &p, &p]).unwrap();
        assert_eq!(decode_packed(&cs).unwrap().planes[0], p);
    }

    #[test]
    fn the_com_marker_is_the_one_of_table_1() {
        let p = vec![5u16; 64 * 64];
        let cs = encode_packed(64, 64, [&p, &p, &p]).unwrap();
        let coms = comments(&cs);
        assert_eq!(coms, [(1, COM_TEXT.to_vec())]);
        // the bytes of Table 1
        assert_eq!(COM_TEXT.len(), 52);
        assert_eq!(&COM_TEXT[..8], &[0x53, 0x4D, 0x50, 0x54, 0x45, 0x20, 0x44, 0x43]);
        assert_eq!(&COM_TEXT[44..], &[0x53, 0x54, 0x20, 0x34, 0x32, 0x38, 0x2D, 0x31]);
    }

    #[test]
    fn inspect_reports_what_a_packed_image_must_be() {
        let p = vec![5u16; 64 * 64];
        let cs = encode_packed(64, 64, [&p, &p, &p]).unwrap();
        // our small test image is no DCDM size; nothing else is wrong
        let found = inspect(&cs).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].error && found[0].message.contains("operational level"));
        // a lossy image is not a packed image
        let img = Image {
            width: 64,
            height: 64,
            components: (0..3).map(|_| Plane { width: 64, height: 64, precision: 12, signed: false, dx: 1, dy: 1, data: vec![9; 64 * 64] }).collect(),
            mct: false,
        };
        let lossy = encode(&img, &EncodeOptions::lossy(4.0)).unwrap();
        let found = inspect(&lossy).unwrap();
        assert!(found.iter().any(|i| i.error && i.message.contains("irreversible")));
        assert!(found.iter().any(|i| !i.error && i.message.contains("COM")));
        assert!(found.iter().any(|i| !i.error && i.message.contains("RPCL")) || parse_header(&lossy).unwrap().progression == 2);
        // two COM markers of Table 1 are an error
        let twice = add_com(&cs).unwrap();
        assert!(inspect(&twice).unwrap().iter().any(|i| i.error && i.message.contains("more than one")));
        assert!(inspect(b"junk").is_err());
    }

    #[test]
    fn the_levels_of_st_428_1() {
        // exact sizes and a letterbox that reaches the width pass; a size that reaches neither does not
        for (w, h, ok) in
            [(2048, 1080, true), (2048, 858, true), (4096, 2160, true), (1998, 1080, true), (2000, 1000, false), (4097, 2160, false), (4096, 1716, true)]
        {
            let fits = LEVELS.iter().any(|&(lw, lh, _)| w <= lw && h <= lh && (w == lw || h == lh));
            assert_eq!(fits, ok, "{w}x{h}");
        }
    }

    #[test]
    fn tiff_padding_is_the_12_bit_shift() {
        for v in [0u16, 1, 2048, 4095] {
            assert_eq!(from_tiff16(to_tiff16(v)), v);
        }
        assert_eq!(to_tiff16(4095), 0xFFF0);
        assert_eq!(from_tiff16(0xFFFF), 4095);
    }

    #[test]
    fn file_names_follow_section_6() {
        let n = parse_file_name("Your_Movie_R1_SCOPE.000192.pdc.j2c").unwrap();
        assert_eq!((n.sequence.as_deref(), n.frame, n.digits), (Some("Your_Movie_R1_SCOPE"), 192, 6));
        assert_eq!(parse_file_name("0000001.pdc.j2c").unwrap().sequence, None);
        for bad in ["movie.000192.j2c", "movie.pdc.j2c", "movie000192.pdc.j2c", "mo vie.1.pdc.j2c", ".1.pdc.j2c", "é.1.pdc.j2c"] {
            assert!(parse_file_name(bad).is_none(), "{bad}");
        }
        assert!(parse_file_name(&format!("{}.1.pdc.j2c", "a".repeat(120))).is_none());
        assert!(check_sequence(&["a.000010.pdc.j2c", "a.000011.pdc.j2c", "a.000012.pdc.j2c"]).is_empty());
        assert_eq!(check_sequence(&["a.000010.pdc.j2c", "a.000012.pdc.j2c"]).len(), 1);
        assert_eq!(check_sequence(&["a.10.pdc.j2c", "a.011.pdc.j2c"]).len(), 1);
        assert_eq!(check_sequence(&["a.1.pdc.j2c", "b.2.pdc.j2c"]).len(), 1);
        assert_eq!(check_sequence(&["x.pdc.j2c"]).len(), 1);
    }
}
