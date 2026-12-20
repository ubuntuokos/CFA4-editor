//! BWF/ADM metadata of a WAV file (ITU-R BS.2088 `chna` and `axml` chunks; the XML itself is the
//! Audio Definition Model of ITU-R BS.2076, which this module carries as text and does not
//! interpret). Reading walks the chunk headers of a RIFF, RF64 or BW64 file (the `ds64` size table
//! included) and reads only the two chunks; writing puts a `chna` chunk before the `data` chunk and
//! an `axml` chunk after it (BS.2088 §2.1, note 2) into a 32-bit RIFF file.
//!
//! Layout of `chna` (BS.2088 §8): `numTracks` u16, `numUIDs` u16, then N >= numUIDs `audioID`
//! structures of 40 bytes (`trackIndex` u16, `UID` 12, `trackRef` 14, `packRef` 11, one pad byte),
//! `ckSize = 4 + 40 N`; an unused structure is all zero.

use crate::reader::{ByteReader, read_range};
use crate::{MediaError, Result};

/// Bytes of one `audioID` structure.
const ENTRY: usize = 40;
/// Chunk headers walked.
const MAX_CHUNKS: usize = 1 << 16;
/// Largest `axml` chunk read (a real ADM document is kilobytes to a few megabytes).
pub const AXML_MAX: u64 = 64 << 20;
/// Largest `chna` chunk read (`numUIDs` is a u16, so 65 535 structures plus the 4-byte header).
const CHNA_MAX: u64 = 4 + 65_535 * ENTRY as u64;
/// Entries `ds64` may carry in its chunk-size table.
const DS64_TABLE_MAX: usize = 1024;

/// One `audioID` structure: the ADM identifiers of a track (or of one time span of it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChnaEntry {
    /// 1-based index of the track in the `data` chunk.
    pub track_index: u16,
    /// `audioTrackUID`, `ATU_xxxxxxxx`.
    pub uid: String,
    /// `audioTrackFormatID` (`AT_xxxxxxxx_xx`) or `audioChannelFormatID` (`AC_xxxxxxxx_00`).
    pub track_ref: String,
    /// `audioPackFormatID`, `AP_xxxxxxxx`; empty when not used (all NUL on disk).
    pub pack_ref: String,
}

/// The `chna` chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chna {
    /// `numTracks`, the tracks used in the file.
    pub num_tracks: u16,
    /// The used structures (`numUIDs` of them).
    pub entries: Vec<ChnaEntry>,
    /// Structures the chunk holds beyond the used ones, kept all-zero so IDs can be added without
    /// resizing the chunk (BS.2088 §8.1).
    pub spare: usize,
}

/// The ADM carriage of a WAV file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdmMetadata {
    pub chna: Option<Chna>,
    /// The `axml` document, as text.
    pub axml: Option<String>,
}

fn bad(msg: impl std::fmt::Display) -> MediaError {
    MediaError::Decode(format!("ADM: {msg}"))
}

fn hex_ok(s: &[u8]) -> bool {
    s.iter().all(u8::is_ascii_hexdigit)
}

/// `ATU_xxxxxxxx`.
fn uid_ok(s: &[u8]) -> bool {
    s.len() == 12 && s.starts_with(b"ATU_") && hex_ok(&s[4..])
}
/// `AT_xxxxxxxx_xx` or `AC_xxxxxxxx_00`.
fn track_ref_ok(s: &[u8]) -> bool {
    s.len() == 14
        && (s.starts_with(b"AT_") || s.starts_with(b"AC_"))
        && hex_ok(&s[3..11])
        && s[11] == b'_'
        && if s[1] == b'C' { &s[12..] == b"00" } else { hex_ok(&s[12..]) }
}
/// `AP_xxxxxxxx`.
fn pack_ref_ok(s: &[u8]) -> bool {
    s.len() == 11 && s.starts_with(b"AP_") && hex_ok(&s[3..])
}

fn text(field: &[u8], what: &str, ok: fn(&[u8]) -> bool, nul_allowed: bool) -> Result<String> {
    if nul_allowed && field.iter().all(|&b| b == 0) {
        return Ok(String::new());
    }
    if !ok(field) {
        return Err(bad(format_args!("chna {what} is not a valid ID")));
    }
    // the validators accept ASCII only
    Ok(String::from_utf8_lossy(field).into_owned())
}

impl Chna {
    /// Swaps the tracks `a` and `b` (1-based `trackIndex`): every structure on `a` moves to `b`
    /// and the other way round, so the objects exchange tracks while the audio stays as it is.
    /// Returns how many structures moved; an error when a track is 0, beyond `numTracks`, equal to
    /// the other, or when no structure uses either of them.
    pub fn swap_tracks(&mut self, a: u16, b: u16) -> Result<usize> {
        if a == 0 || b == 0 || a == b {
            return Err(bad(format_args!("tracks {a} and {b}: two different tracks from 1 are needed")));
        }
        if a > self.num_tracks || b > self.num_tracks {
            return Err(bad(format_args!("tracks {a} and {b}: the file has {} tracks", self.num_tracks)));
        }
        let mut moved = 0usize;
        for e in &mut self.entries {
            if e.track_index == a {
                e.track_index = b;
                moved += 1;
            } else if e.track_index == b {
                e.track_index = a;
                moved += 1;
            }
        }
        if moved == 0 {
            return Err(bad(format_args!("tracks {a} and {b}: no object is assigned to either")));
        }
        Ok(moved)
    }

    /// Parse the body of a `chna` chunk (without the 8-byte chunk header).
    pub fn parse(body: &[u8]) -> Result<Self> {
        if body.len() < 4 || !(body.len() - 4).is_multiple_of(ENTRY) {
            return Err(bad(format_args!("chna size {} is not 4 + 40 N", body.len())));
        }
        let le16 = |o: usize| body.get(o..o + 2).and_then(|s| s.try_into().ok()).map_or(0, u16::from_le_bytes);
        let (num_tracks, num_uids) = (le16(0), usize::from(le16(2)));
        let n = (body.len() - 4) / ENTRY;
        if n > usize::from(u16::MAX) {
            return Err(bad(format_args!("chna holds {n} structures, more than 65535")));
        }
        if num_uids > n {
            return Err(bad(format_args!("chna numUIDs {num_uids} exceeds its {n} structures")));
        }
        let mut entries = Vec::with_capacity(num_uids);
        for (i, e) in body[4..].chunks_exact(ENTRY).enumerate() {
            let track_index = u16::from_le_bytes([e[0], e[1]]);
            if track_index == 0 {
                if e[2..].iter().any(|&b| b != 0) {
                    return Err(bad(format_args!("chna structure {i} is unused (trackIndex 0) but not zero")));
                }
                continue;
            }
            if track_index > num_tracks {
                return Err(bad(format_args!("chna structure {i} names track {track_index} but numTracks is {num_tracks}")));
            }
            entries.push(ChnaEntry {
                track_index,
                uid: text(&e[2..14], "UID", uid_ok, false)?,
                track_ref: text(&e[14..28], "trackRef", track_ref_ok, false)?,
                pack_ref: text(&e[28..39], "packRef", pack_ref_ok, true)?,
            });
        }
        if entries.len() != num_uids {
            return Err(bad(format_args!("chna numUIDs {num_uids} but {} structures in use", entries.len())));
        }
        Ok(Self { num_tracks, entries, spare: n - num_uids })
    }

    /// The body of the `chna` chunk (without the chunk header).
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let n =
            self.entries.len().checked_add(self.spare).filter(|&n| n <= usize::from(u16::MAX)).ok_or_else(|| bad("chna holds more than 65535 structures"))?;
        let mut v = Vec::with_capacity(4 + n * ENTRY);
        v.extend_from_slice(&self.num_tracks.to_le_bytes());
        v.extend_from_slice(&u16::try_from(self.entries.len()).map_err(|_| bad("too many chna entries"))?.to_le_bytes());
        for e in &self.entries {
            if e.track_index == 0 {
                return Err(bad("chna trackIndex is 1-based"));
            }
            if e.track_index > self.num_tracks {
                return Err(bad(format_args!("chna entry names track {} but numTracks is {}", e.track_index, self.num_tracks)));
            }
            let (u, t, p) = (e.uid.as_bytes(), e.track_ref.as_bytes(), e.pack_ref.as_bytes());
            if !uid_ok(u) || !track_ref_ok(t) || !(p.is_empty() || pack_ref_ok(p)) {
                return Err(bad(format_args!("chna entry for track {} has a malformed ID", e.track_index)));
            }
            v.extend_from_slice(&e.track_index.to_le_bytes());
            v.extend_from_slice(u);
            v.extend_from_slice(t);
            if p.is_empty() {
                v.extend_from_slice(&[0; 11]);
            } else {
                v.extend_from_slice(p);
            }
            v.push(0);
        }
        v.resize(4 + n * ENTRY, 0);
        Ok(v)
    }
}

fn le32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).and_then(|s| s.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// [`read`] over a file already in memory.
pub fn read_slice(wav: &[u8]) -> Result<AdmMetadata> {
    read(&crate::reader::MemReader(std::sync::Arc::from(wav)))
}

/// Read the ADM chunks of the WAV file behind `reader`; absent chunks are `None`. A file without
/// the RIFF/RF64/BW64 + `WAVE` header is an error; a malformed `chna` or an `axml` that is not
/// UTF-8 is an error, not a silent skip.
pub fn read(reader: &dyn ByteReader) -> Result<AdmMetadata> {
    let io = |e: std::io::Error| MediaError::Io(format!("ADM: {e}"));
    let len = reader.len();
    let head = read_range(reader, 0, 12).map_err(io)?;
    if head.len() < 12 || !matches!(&head[0..4], b"RIFF" | b"RF64" | b"BW64") || &head[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/RF64/BW64 WAVE file"));
    }
    let mut out = AdmMetadata::default();
    let mut ds64_data: Option<u64> = None;
    let mut table: Vec<([u8; 4], u64)> = Vec::new();
    // a RIFF's declared size bounds the walk (bytes after it are not part of the file)
    let limit = if &head[0..4] == b"RIFF" { len.min(8 + u64::from(le32(&head, 4))) } else { len };
    let mut pos: u64 = 12;
    for n in 0..=MAX_CHUNKS {
        let Some(body) = pos.checked_add(8).filter(|&b| b <= limit) else { break };
        if n == MAX_CHUNKS {
            return Err(MediaError::Unsupported(format!("ADM: more than {MAX_CHUNKS} chunks")));
        }
        let h = read_range(reader, pos, 8).map_err(io)?;
        let id: [u8; 4] = [h[0], h[1], h[2], h[3]];
        let mut clen = u64::from(le32(&h, 4));
        if clen == 0xFFFF_FFFF {
            clen = if &id == b"data" { ds64_data } else { table.iter().find(|(i, _)| *i == id).map(|&(_, s)| s) }
                .ok_or_else(|| MediaError::Unsupported(format!("ADM: 64-bit size of chunk {:?} has no ds64 entry", String::from_utf8_lossy(&id))))?;
        }
        let rest = limit - body;
        if clen > rest {
            // a data chunk may run to the end of a truncated recording; any other overrun is damage
            if &id == b"data" {
                break;
            }
            return Err(bad(format_args!("chunk {:?} runs past the end of the file", String::from_utf8_lossy(&id))));
        }
        match &id {
            b"ds64" if clen >= 28 => {
                let b = read_range(reader, body, clen.min(28 + 12 * DS64_TABLE_MAX as u64) as usize).map_err(io)?;
                ds64_data = Some(u64::from(le32(&b, 8)) | u64::from(le32(&b, 12)) << 32);
                let count = usize::try_from(le32(&b, 24)).unwrap_or(usize::MAX).min(DS64_TABLE_MAX);
                let room = DS64_TABLE_MAX.saturating_sub(table.len());
                for t in b.get(28..).unwrap_or(&[]).chunks_exact(12).take(count.min(room)) {
                    table.push(([t[0], t[1], t[2], t[3]], u64::from(le32(t, 4)) | u64::from(le32(t, 8)) << 32));
                }
            }
            b"chna" | b"axml" if (&id == b"chna" && out.chna.is_some()) || (&id == b"axml" && out.axml.is_some()) => {
                return Err(bad(format_args!("more than one {:?} chunk", String::from_utf8_lossy(&id))));
            }
            b"chna" => {
                if clen > CHNA_MAX {
                    return Err(bad("chna chunk is larger than 65535 structures"));
                }
                out.chna = Some(Chna::parse(&read_range(reader, body, clen as usize).map_err(io)?)?);
            }
            b"axml" => {
                if clen > AXML_MAX {
                    return Err(MediaError::Unsupported(format!("ADM: axml chunk of {clen} bytes is over the {AXML_MAX} byte limit")));
                }
                let b = read_range(reader, body, clen as usize).map_err(io)?;
                // writers pad with NULs; the XML text ends at the first one
                let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                if b[end..].iter().any(|&c| c != 0) {
                    return Err(bad("axml has data after a NUL byte"));
                }
                out.axml = Some(String::from_utf8(b[..end].to_vec()).map_err(|_| bad("axml is not UTF-8"))?);
            }
            _ => {}
        }
        pos = match body.checked_add(clen).and_then(|p| p.checked_add(clen & 1)) {
            Some(p) => p,
            None => break,
        };
    }
    Ok(out)
}

fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) -> Result<()> {
    let n = u32::try_from(body.len()).map_err(|_| MediaError::Unsupported("ADM: chunk over 4 GiB".into()))?;
    // the previous chunk may have come without its pad byte
    if out.len() & 1 == 1 {
        out.push(0);
    }
    out.extend_from_slice(id);
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(body);
    if body.len() & 1 == 1 {
        out.push(0);
    }
    Ok(())
}

/// A copy of the 32-bit RIFF WAVE file `wav` with its `chna` and `axml` chunks replaced by `adm`
/// (removed when `None`): `chna` goes right before `data`, `axml` after the last chunk. Every other
/// chunk is kept byte for byte. RF64/BW64 input and results over 4 GiB are `Unsupported`.
pub fn write(wav: &[u8], adm: &AdmMetadata) -> Result<Vec<u8>> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(MediaError::Unsupported("ADM: only 32-bit RIFF WAVE files can be written".into()));
    }
    // the declared RIFF size bounds the walk, as in `read`; bytes after it are dropped
    let limit = wav.len().min(usize::try_from(le32(wav, 4)).unwrap_or(usize::MAX).saturating_add(8));
    let mut out = wav[..12].to_vec();
    let mut pos = 12usize;
    let (mut kept, mut seen_chna, mut seen_axml) = (0usize, false, false);
    let mut chna_done = adm.chna.is_none();
    let chna_body = adm.chna.as_ref().map(Chna::to_bytes).transpose()?;
    let emit_chna = |out: &mut Vec<u8>, done: &mut bool| -> Result<()> {
        if !*done {
            if let Some(b) = &chna_body {
                push_chunk(out, b"chna", b)?;
            }
            *done = true;
        }
        Ok(())
    };
    for n in 0..=MAX_CHUNKS {
        if pos + 8 > limit {
            break;
        }
        if n == MAX_CHUNKS {
            return Err(MediaError::Unsupported(format!("ADM: more than {MAX_CHUNKS} chunks")));
        }
        let id: [u8; 4] = [wav[pos], wav[pos + 1], wav[pos + 2], wav[pos + 3]];
        let clen = le32(wav, pos + 4) as usize;
        let end = (pos + 8).checked_add(clen).filter(|&e| e <= limit).ok_or_else(|| bad("chunk runs past the end of the file"))?;
        let next = (end + (clen & 1)).min(limit);
        match &id {
            b"chna" | b"axml" => {
                let seen = if &id == b"chna" { &mut seen_chna } else { &mut seen_axml };
                if std::mem::replace(seen, true) {
                    return Err(bad(format_args!("more than one {:?} chunk", String::from_utf8_lossy(&id))));
                }
            }
            b"data" => {
                emit_chna(&mut out, &mut chna_done)?;
                out.extend_from_slice(&wav[pos..next]);
                kept += 1;
            }
            _ => {
                out.extend_from_slice(&wav[pos..next]);
                kept += 1;
            }
        }
        pos = next;
    }
    emit_chna(&mut out, &mut chna_done)?;
    // the retained and the new chunks together must stay within what `read` walks
    if kept + usize::from(adm.chna.is_some()) + usize::from(adm.axml.is_some()) > MAX_CHUNKS {
        return Err(MediaError::Unsupported(format!("ADM: the result would have more than {MAX_CHUNKS} chunks")));
    }
    if let Some(x) = &adm.axml {
        if x.len() as u64 > AXML_MAX {
            return Err(MediaError::Unsupported(format!("ADM: axml of {} bytes is over the {AXML_MAX} byte limit", x.len())));
        }
        if x.as_bytes().contains(&0) {
            return Err(bad("axml contains a NUL byte"));
        }
        push_chunk(&mut out, b"axml", x.as_bytes())?;
    }
    let riff = u32::try_from(out.len() - 8).map_err(|_| MediaError::Unsupported("ADM: result over 4 GiB needs RF64".into()))?;
    out[4..8].copy_from_slice(&riff.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::MemReader;
    use std::sync::Arc;

    #[test]
    fn swap_tracks_exchanges_objects_and_rejects_bad_input() {
        let e = |t: u16, u: &str| ChnaEntry { track_index: t, uid: u.into(), track_ref: "AT_00010001_01".into(), pack_ref: "AP_00010001".into() };
        let mut c = Chna { num_tracks: 3, entries: vec![e(1, "ATU_00000001"), e(2, "ATU_00000002"), e(2, "ATU_00000003")], spare: 1 };
        assert_eq!(c.swap_tracks(1, 2).unwrap(), 3);
        let t: Vec<u16> = c.entries.iter().map(|x| x.track_index).collect();
        assert_eq!(t, [2, 1, 1]);
        assert!(Chna::parse(&c.to_bytes().unwrap()).is_ok());
        for (a, b) in [(0, 1), (1, 1), (1, 4), (4, 1), (3, 1 + 2)] {
            assert!(c.clone().swap_tracks(a, b).is_err(), "{a},{b}");
        }
        let mut d = Chna { num_tracks: 3, entries: vec![e(1, "ATU_00000001")], spare: 0 };
        assert!(d.swap_tracks(2, 3).is_err(), "no object on either track");
    }

    fn wav() -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
        v.extend_from_slice(b"fmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0");
        v.extend_from_slice(b"data\x08\0\0\0\x01\0\x02\0\x03\0\x04\0");
        let n = (v.len() - 8) as u32;
        v[4..8].copy_from_slice(&n.to_le_bytes());
        v
    }

    /// Set the RIFF size to the bytes present.
    fn sized(mut v: Vec<u8>) -> Vec<u8> {
        let n = (v.len() - 8) as u32;
        v[4..8].copy_from_slice(&n.to_le_bytes());
        v
    }

    fn chna() -> Chna {
        let e = |i: u16, u: &str, t: &str, p: &str| ChnaEntry { track_index: i, uid: u.into(), track_ref: t.into(), pack_ref: p.into() };
        Chna { num_tracks: 2, entries: vec![e(1, "ATU_00000001", "AT_00010001_01", "AP_00010002"), e(2, "ATU_00000002", "AC_00010002_00", "")], spare: 3 }
    }

    fn adm() -> AdmMetadata {
        AdmMetadata { chna: Some(chna()), axml: Some("<?xml version=\"1.0\"?><ebuCoreMain/>".into()) }
    }

    fn read_bytes(b: &[u8]) -> Result<AdmMetadata> {
        read(&MemReader(Arc::from(b.to_vec())))
    }

    #[test]
    fn chna_round_trip_is_byte_identical() {
        let body = chna().to_bytes().unwrap();
        assert_eq!(body.len(), 4 + 5 * 40);
        assert_eq!(&body[..4], &[2, 0, 2, 0]);
        assert_eq!(Chna::parse(&body).unwrap(), chna());
        assert_eq!(Chna::parse(&body).unwrap().to_bytes().unwrap(), body);
    }

    #[test]
    fn wav_round_trip_keeps_other_chunks_and_orders_chna_before_data() {
        let out = write(&wav(), &adm()).unwrap();
        assert_eq!(read_bytes(&out).unwrap(), adm());
        let find = |id: &[u8]| out.windows(4).position(|w| w == id).unwrap();
        assert!(find(b"fmt ") < find(b"chna") && find(b"chna") < find(b"data") && find(b"data") < find(b"axml"));
        assert_eq!(u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize, out.len() - 8);
        // rewriting with the same metadata changes nothing; removing it restores the input
        assert_eq!(write(&out, &adm()).unwrap(), out);
        assert_eq!(write(&out, &AdmMetadata::default()).unwrap(), wav());
    }

    #[test]
    fn rejects_hostile_chna() {
        let good = chna().to_bytes().unwrap();
        assert!(Chna::parse(&good[..good.len() - 1]).is_err(), "size not 4 + 40 N");
        assert!(Chna::parse(&[]).is_err());
        let mut v = good.clone();
        v[2] = 9; // numUIDs over N
        assert!(Chna::parse(&v).is_err());
        let mut v = good.clone();
        v[4 + 2] = b'X'; // UID prefix
        assert!(Chna::parse(&v).is_err());
        let mut v = good.clone();
        v[4 + 4 * 40 + 20] = 1; // junk in an unused structure
        assert!(Chna::parse(&v).is_err());
        let mut e = chna();
        e.entries[0].uid = "ATU_0000000G".into();
        assert!(e.to_bytes().is_err());
        e.entries[0].uid = "ATU_00000001".into();
        e.entries[1].track_ref = "AC_00010002_01".into(); // AC_ must end _00
        assert!(e.to_bytes().is_err());
    }

    #[test]
    fn read_rejects_truncated_chunk_and_non_utf8_axml() {
        let mut out = write(&wav(), &adm()).unwrap();
        out.truncate(out.len() - 6);
        assert!(read_bytes(&out).is_err());
        let mut w = wav();
        w.extend_from_slice(b"axml\x02\0\0\0\xff\xfe");
        assert!(read_bytes(&sized(w)).is_err());
        assert!(read_bytes(b"not a wav file at all").is_err());
    }

    #[test]
    fn review_findings() {
        // parse caps the structure count like to_bytes
        assert!(Chna::parse(&vec![0u8; 4 + 65_536 * 40]).is_err());
        // track index must fit numTracks, both ways
        let mut c = chna();
        c.num_tracks = 1;
        assert!(c.to_bytes().is_err());
        let mut body = chna().to_bytes().unwrap();
        body[0] = 1;
        assert!(Chna::parse(&body).is_err());
        // NUL padding only after the XML; junk after a NUL is an error, as is NUL in written text
        let mut w = wav();
        w.extend_from_slice(b"axml\x06\0\0\0<a/>\0\xff");
        assert!(read_bytes(&sized(w)).is_err());
        let mut w = wav();
        w.extend_from_slice(b"axml\x06\0\0\0<a/>\0\0");
        assert_eq!(read_bytes(&sized(w)).unwrap().axml.as_deref(), Some("<a/>"));
        assert!(write(&wav(), &AdmMetadata { chna: None, axml: Some("<a/>\0<b/>".into()) }).is_err());
        // bytes after the declared RIFF size are not read
        let mut w = write(&wav(), &AdmMetadata::default()).unwrap();
        w.extend_from_slice(b"axml\x04\0\0\0<a/>");
        assert_eq!(read_bytes(&w).unwrap().axml, None);
        // an odd last chunk without its pad byte still yields a readable axml
        let mut w = wav();
        w.extend_from_slice(b"junk\x01\0\0\0x");
        let n = (w.len() - 8) as u32;
        w[4..8].copy_from_slice(&n.to_le_bytes());
        let out = write(&w, &adm()).unwrap();
        assert_eq!(read_bytes(&out).unwrap(), adm());
        // too many chunks is an error, not silent truncation
        let mut w = wav();
        for _ in 0..=MAX_CHUNKS {
            w.extend_from_slice(b"JUNK\0\0\0\0");
        }
        let n = (w.len() - 8) as u32;
        w[4..8].copy_from_slice(&n.to_le_bytes());
        assert!(read_bytes(&w).is_err());
        assert!(write(&w, &adm()).is_err());
    }

    #[test]
    fn second_review_findings() {
        // a second chna or axml is an error in read and write, not a silent skip
        let once = write(&wav(), &adm()).unwrap();
        let mut twice = once.clone();
        twice.extend_from_slice(b"axml\x04\0\0\0<b/>");
        let twice = sized(twice);
        assert!(read_bytes(&twice).is_err());
        assert!(write(&twice, &adm()).is_err());
        // write ignores bytes after the declared RIFF size, like read
        let mut tail = wav();
        tail.extend_from_slice(b"bad-tail");
        assert_eq!(write(&tail, &AdmMetadata::default()).unwrap(), wav());
        // the output chunk count is bounded together with the new chunks
        let mut w = wav();
        for _ in 0..MAX_CHUNKS - 2 {
            w.extend_from_slice(b"JUNK\0\0\0\0");
        }
        let w = sized(w);
        assert!(write(&w, &AdmMetadata { chna: None, axml: Some("<a/>".into()) }).is_err());
        assert!(read_bytes(&write(&w, &AdmMetadata::default()).unwrap()).is_ok());
    }

    /// Truncation, bit flips and size-field mutations must give an error or a value, never a panic.
    #[test]
    fn mutated_input_does_not_panic() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let good = write(&wav(), &adm()).unwrap();
        let body = chna().to_bytes().unwrap();
        let mut cases: Vec<Vec<u8>> = Vec::new();
        for n in 0..good.len() {
            cases.push(good[..n].to_vec());
        }
        for i in 0..good.len() {
            let mut v = good.clone();
            v[i] ^= 0xFF;
            cases.push(v);
        }
        for pos in (12..good.len().saturating_sub(8)).step_by(2) {
            for big in [0xFFFF_FFFFu32, 0x8000_0000, 1 << 24] {
                let mut v = good.clone();
                v[pos + 4..pos + 8].copy_from_slice(&big.to_le_bytes());
                cases.push(v);
            }
        }
        for c in &cases {
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    let _ = read_bytes(c);
                    let _ = write(c, &adm());
                }))
                .is_ok()
            );
        }
        for n in 0..body.len() {
            assert!(catch_unwind(AssertUnwindSafe(|| drop(Chna::parse(&body[..n])))).is_ok());
        }
        for i in 0..body.len() {
            let mut v = body.clone();
            v[i] ^= 0xFF;
            assert!(catch_unwind(AssertUnwindSafe(|| drop(Chna::parse(&v)))).is_ok());
        }
    }

    #[test]
    fn rf64_sizes_come_from_ds64() {
        // RF64 file: ds64 (data size and one axml entry), fmt, axml with the 0xFFFFFFFF sentinel
        let xml = b"<a/>";
        let mut v = b"RF64\xff\xff\xff\xffWAVE".to_vec();
        v.extend_from_slice(b"ds64\x28\0\0\0");
        v.extend_from_slice(&[0; 8]); // riff size
        v.extend_from_slice(&0u64.to_le_bytes()); // data size
        v.extend_from_slice(&[0; 8]); // sample count
        v.extend_from_slice(&1u32.to_le_bytes()); // table length
        v.extend_from_slice(b"axml");
        v.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(b"axml\xff\xff\xff\xff");
        v.extend_from_slice(xml);
        assert_eq!(read_bytes(&v).unwrap().axml.as_deref(), Some("<a/>"));
        // a sentinel without a table entry is refused
        let mut w = b"RF64\xff\xff\xff\xffWAVE".to_vec();
        w.extend_from_slice(b"axml\xff\xff\xff\xff");
        assert!(matches!(read_bytes(&w), Err(MediaError::Unsupported(_))));
        // 64-bit output is not written
        assert!(write(&v, &adm()).is_err());
    }
}
