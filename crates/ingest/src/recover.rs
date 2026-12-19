//! Recovery of an interrupted recording (plan IN-3).
//!
//! The input is only ever opened for reading. The repaired recording is written to a NEW file (to a
//! temporary name first, then renamed), keeping every intact unit and dropping the cut-off tail:
//!
//! - Matroska: every complete Cluster, plus the complete blocks of a cut-off trailing Cluster.
//!   SeekHead and Cues are dropped (their offsets would be stale; readers rebuild them by scanning).
//! - Fragmented MP4: `ftyp`, `moov` and every complete `moof` + `mdat` pair. A plain MP4 whose
//!   `moov` was never written cannot be recovered here: it is reported as [`RecoverError::Unrecoverable`]
//!   and the caller quarantines it.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use cfa4_matroska::ebml::{self, Size};
use cfa4_matroska::element_ids as ids;
use serde::{Deserialize, Serialize};

use crate::contract::Container;

/// Never copy more than this per element header read.
const HEADER_MAX: usize = 16;
/// A single non-media element larger than this is treated as damage (Info, Tracks, ... are small).
const META_MAX: u64 = 64 << 20;

#[derive(Debug, thiserror::Error)]
pub enum RecoverError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("the recording cannot be recovered: {0}")]
    Unrecoverable(String),
    #[error("output must be a new file, not the input")]
    OutputIsInput,
    #[error("output already exists: {0}")]
    OutputExists(String),
}

/// What recovery kept and what it dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReport {
    pub container: Option<Container>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    /// Matroska Clusters or MP4 fragments kept whole.
    pub units_kept: u64,
    /// Matroska blocks (frames) kept, including those of a repaired trailing Cluster. 0 for MP4.
    pub blocks_kept: u64,
    /// Bytes of the input that were not copied (cut-off tail, stale index).
    pub dropped_bytes: u64,
    pub notes: Vec<String>,
}

enum Piece {
    Copy { start: u64, len: u64 },
    Bytes(Vec<u8>),
}

fn piece_len(p: &Piece) -> u64 {
    match p {
        Piece::Copy { len, .. } => *len,
        Piece::Bytes(b) => b.len() as u64,
    }
}

fn read_at<R: Read + Seek>(r: &mut R, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
    r.seek(SeekFrom::Start(pos))?;
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// Recover `input` into the new file `output`. The container is detected from the bytes.
pub fn recover_file(input: &Path, output: &Path) -> Result<RecoveryReport, RecoverError> {
    if let (Ok(a), Ok(b)) = (input.canonicalize(), output.canonicalize())
        && a == b
    {
        return Err(RecoverError::OutputIsInput);
    }
    if output.exists() {
        return Err(RecoverError::OutputExists(output.display().to_string()));
    }
    let mut src = File::open(input)?;
    let tmp = output.with_extension("recovering");
    let result = (|| {
        let mut dst = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let report = recover(&mut src, &mut dst)?;
        dst.sync_all()?;
        Ok::<_, RecoverError>(report)
    })();
    match result {
        Ok(report) => {
            std::fs::rename(&tmp, output)?;
            Ok(report)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Stream-recover from `src` into `dst`.
pub fn recover<R: Read + Seek, W: Write>(src: &mut R, dst: &mut W) -> Result<RecoveryReport, RecoverError> {
    let len = src.seek(SeekFrom::End(0))?;
    let mut head = [0u8; 12];
    let n = read_at(src, 0, &mut head)?;
    let head = &head[..n];
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        recover_mkv(src, dst, len)
    } else if head.get(4..8) == Some(b"ftyp") {
        recover_mp4(src, dst, len)
    } else {
        Err(RecoverError::Unrecoverable("unknown container (not Matroska or MP4)".into()))
    }
}

struct Head {
    id: u32,
    size: Size,
    header_len: u64,
}

fn mkv_head<R: Read + Seek>(r: &mut R, pos: u64) -> io::Result<Option<Head>> {
    let mut b = [0u8; HEADER_MAX];
    let n = read_at(r, pos, &mut b)?;
    let b = &b[..n];
    let Some((id, il)) = ebml::read_id(b) else { return Ok(None) };
    let Some((size, sl)) = b.get(il..).and_then(ebml::read_size) else { return Ok(None) };
    Ok(Some(Head { id, size, header_len: (il + sl) as u64 }))
}

fn recover_mkv<R: Read + Seek, W: Write>(src: &mut R, dst: &mut W, len: u64) -> Result<RecoveryReport, RecoverError> {
    let mut rep = RecoveryReport { container: Some(Container::Mkv), bytes_in: len, ..Default::default() };
    let mut pieces: Vec<Piece> = Vec::new();

    // EBML header must be complete.
    let h = mkv_head(src, 0)?.filter(|h| h.id == ids::EBML).ok_or_else(|| RecoverError::Unrecoverable("no EBML header".into()))?;
    let ebml_total = match h.size {
        Size::Known(n) => h.header_len.saturating_add(n),
        Size::Unknown => return Err(RecoverError::Unrecoverable("EBML header has unknown size".into())),
    };
    if ebml_total > len {
        return Err(RecoverError::Unrecoverable("EBML header is cut off".into()));
    }
    pieces.push(Piece::Copy { start: 0, len: ebml_total });

    // Segment header.
    let seg = mkv_head(src, ebml_total)?.filter(|h| h.id == ids::SEGMENT).ok_or_else(|| RecoverError::Unrecoverable("no Segment".into()))?;
    let seg_data = ebml_total.saturating_add(seg.header_len);
    let seg_end = match seg.size {
        Size::Known(n) => seg_data.saturating_add(n).min(len),
        Size::Unknown => len,
    };

    let mut pos = seg_data;
    let mut have_tracks = false;
    let mut dropped_index = 0u64;
    while pos < seg_end {
        let Some(h) = mkv_head(src, pos)? else {
            rep.notes.push(format!("undecodable element header at byte {pos}; kept everything before it"));
            break;
        };
        let data = pos.saturating_add(h.header_len);
        match h.id {
            ids::CLUSTER => {
                let known_end = match h.size {
                    Size::Known(n) => Some(data.saturating_add(n)),
                    Size::Unknown => None,
                };
                let hard_end = known_end.map_or(seg_end, |e| e.min(seg_end));
                let (kept, blocks, scanned_to, intact) = scan_cluster(src, data, hard_end, known_end.is_none())?;
                if blocks == 0 && kept.is_empty() {
                    rep.notes.push(format!("cluster at byte {pos} holds no intact block; dropped"));
                    break;
                }
                let payload: u64 = kept.iter().map(|(_, l)| *l).sum();
                let mut hdr = Vec::new();
                ebml::write_id(&mut hdr, ids::CLUSTER);
                ebml::write_size(&mut hdr, payload, 8);
                pieces.push(Piece::Bytes(hdr));
                for (s, l) in kept {
                    pieces.push(Piece::Copy { start: s, len: l });
                }
                rep.blocks_kept = rep.blocks_kept.saturating_add(blocks);
                if intact {
                    rep.units_kept = rep.units_kept.saturating_add(1);
                } else {
                    rep.notes.push(format!("cluster at byte {pos} was cut off: kept {blocks} intact block(s)"));
                    // a cut-off cluster is the end of the usable file
                    break;
                }
                pos = scanned_to;
            }
            ids::INFO | ids::TRACKS | ids::CHAPTERS | ids::TAGS | ids::ATTACHMENTS => {
                let Size::Known(n) = h.size else {
                    rep.notes.push(format!("element {:#x} at byte {pos} has unknown size; skipped", h.id));
                    break;
                };
                let total = h.header_len.saturating_add(n);
                if n > META_MAX || pos.saturating_add(total) > seg_end {
                    if h.id == ids::TRACKS {
                        return Err(RecoverError::Unrecoverable("Tracks element is cut off or damaged".into()));
                    }
                    rep.notes.push(format!("element {:#x} at byte {pos} is cut off; dropped", h.id));
                    break;
                }
                if h.id == ids::TRACKS {
                    have_tracks = true;
                }
                pieces.push(Piece::Copy { start: pos, len: total });
                pos = pos.saturating_add(total);
            }
            ids::SEEK_HEAD | ids::CUES | ids::VOID => {
                let Size::Known(n) = h.size else { break };
                let total = h.header_len.saturating_add(n);
                dropped_index = dropped_index.saturating_add(total.min(seg_end.saturating_sub(pos)));
                pos = pos.saturating_add(total);
            }
            _ => {
                // unknown element: skip when its size is sane, else stop
                match h.size {
                    Size::Known(n) if pos.saturating_add(h.header_len).saturating_add(n) <= seg_end => {
                        pos = pos.saturating_add(h.header_len).saturating_add(n);
                    }
                    _ => break,
                }
            }
        }
    }
    if !have_tracks {
        return Err(RecoverError::Unrecoverable("no Tracks element before the cut".into()));
    }
    if rep.blocks_kept == 0 {
        return Err(RecoverError::Unrecoverable("no intact frame".into()));
    }
    if dropped_index > 0 {
        rep.notes.push("SeekHead/Cues dropped (stale after recovery); the demuxer rebuilds the index".into());
    }

    let seg_payload: u64 = pieces.iter().skip(1).map(piece_len).sum();
    let mut seg_hdr = Vec::new();
    ebml::write_id(&mut seg_hdr, ids::SEGMENT);
    ebml::write_size(&mut seg_hdr, seg_payload, 8);
    pieces.insert(1, Piece::Bytes(seg_hdr));
    rep.bytes_out = emit(src, dst, &pieces)?;
    rep.dropped_bytes = len.saturating_sub(rep.bytes_out);
    Ok(rep)
}

/// Scan a cluster's children from `data` up to `end`. Returns the kept `(start, len)` ranges, the
/// number of blocks, where the scan stopped, and whether the cluster ended cleanly.
fn scan_cluster<R: Read + Seek>(src: &mut R, data: u64, end: u64, unknown: bool) -> io::Result<(Vec<(u64, u64)>, u64, u64, bool)> {
    let mut kept = Vec::new();
    let mut blocks = 0u64;
    let mut pos = data;
    while pos < end {
        let Some(h) = mkv_head(src, pos)? else { return Ok((kept, blocks, pos, false)) };
        if unknown && ids::is_top_level(h.id) {
            return Ok((kept, blocks, pos, true));
        }
        let Size::Known(n) = h.size else { return Ok((kept, blocks, pos, false)) };
        let total = h.header_len.saturating_add(n);
        if pos.saturating_add(total) > end {
            return Ok((kept, blocks, pos, false));
        }
        if matches!(h.id, 0xA3 | 0xA0) {
            blocks = blocks.saturating_add(1);
        }
        kept.push((pos, total));
        pos = pos.saturating_add(total);
    }
    Ok((kept, blocks, pos, true))
}

fn emit<R: Read + Seek, W: Write>(src: &mut R, dst: &mut W, pieces: &[Piece]) -> io::Result<u64> {
    let mut written = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for p in pieces {
        match p {
            Piece::Bytes(b) => {
                dst.write_all(b)?;
                written = written.saturating_add(b.len() as u64);
            }
            Piece::Copy { start, len } => {
                src.seek(SeekFrom::Start(*start))?;
                let mut left = *len;
                while left > 0 {
                    let want = usize::try_from(left.min(buf.len() as u64)).unwrap_or(buf.len());
                    let Some(chunk) = buf.get_mut(..want) else { break };
                    src.read_exact(chunk)?;
                    dst.write_all(chunk)?;
                    left -= want as u64;
                }
                written = written.saturating_add(*len);
            }
        }
    }
    dst.flush()?;
    Ok(written)
}

fn recover_mp4<R: Read + Seek, W: Write>(src: &mut R, dst: &mut W, len: u64) -> Result<RecoveryReport, RecoverError> {
    let mut rep = RecoveryReport { container: Some(Container::FragmentedMp4), bytes_in: len, ..Default::default() };
    let mut pieces: Vec<Piece> = Vec::new();
    let mut pos = 0u64;
    let mut have_moov = false;
    let mut pending_moof: Option<(u64, u64)> = None;
    let mut saw_plain_mdat = false;
    while pos < len {
        let mut b = [0u8; 16];
        let n = read_at(src, pos, &mut b)?;
        if n < 8 {
            rep.notes.push(format!("cut-off box header at byte {pos}"));
            break;
        }
        let size32 = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
        let kind = [b[4], b[5], b[6], b[7]];
        let (total, hdr) = match size32 {
            0 => (len - pos, 8u64),
            1 if n >= 16 => (u64::from_be_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]), 16),
            1 => break,
            s => (s, 8),
        };
        if total < hdr {
            rep.notes.push(format!("invalid box size at byte {pos}; stopped"));
            break;
        }
        if pos.saturating_add(total) > len {
            rep.notes.push(format!("box '{}' at byte {pos} is cut off; dropped", String::from_utf8_lossy(&kind)));
            break;
        }
        match &kind {
            b"ftyp" => pieces.push(Piece::Copy { start: pos, len: total }),
            b"moov" => {
                have_moov = true;
                pieces.push(Piece::Copy { start: pos, len: total });
            }
            b"moof" => pending_moof = Some((pos, total)),
            b"mdat" => {
                if let Some((ms, ml)) = pending_moof.take() {
                    pieces.push(Piece::Copy { start: ms, len: ml });
                    pieces.push(Piece::Copy { start: pos, len: total });
                    rep.units_kept = rep.units_kept.saturating_add(1);
                } else {
                    saw_plain_mdat = true;
                }
            }
            _ => {} // styp, sidx, mfra, free, ...: dropped (offsets would be stale)
        }
        pos = pos.saturating_add(total);
    }
    if let Some((s, _)) = pending_moof {
        rep.notes.push(format!("fragment header at byte {s} has no complete mdat; dropped"));
    }
    if !have_moov {
        let why = if saw_plain_mdat { "plain MP4 without moov (the index was never written)" } else { "no moov box" };
        return Err(RecoverError::Unrecoverable(why.into()));
    }
    if rep.units_kept == 0 {
        return Err(RecoverError::Unrecoverable("no complete fragment".into()));
    }
    rep.bytes_out = emit(src, dst, &pieces)?;
    rep.dropped_bytes = len.saturating_sub(rep.bytes_out);
    Ok(rep)
}
