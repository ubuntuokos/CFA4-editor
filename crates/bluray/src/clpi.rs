// Field layouts after BluRay (https://github.com/lw/BluRay, commit 9d8f810), a reader of the
// Blu-ray Disc formats: Copyright (C) 2011 Luca Wehrstedt, GPL-3.0-or-later (version 3 or any
// later version); re-expressed here as writers for CFA4 (GPL-3.0-or-later).

//! `CLIPINF/00000.clpi`: clip info, ATC / STC sequence, program info and the entry point map.

use crate::bits::W;
use crate::scan::Scan;
use crate::{BdSpec, Error, Result};

/// Length real discs give a stream coding info (the fields, padded with zeros).
const CODING_INFO_LEN: usize = 21;

fn end_coding_info(w: &mut W, at: usize) {
    let used = w.len().saturating_sub(at + 1);
    w.zeros(CODING_INFO_LEN.saturating_sub(used));
    w.end8(at);
}

fn t45(t: i64) -> u32 {
    u32::try_from((t >> 1).max(0)).unwrap_or(u32::MAX)
}

/// The entry point map of one video PID: coarse entries (the high bits of the PTS and the whole
/// source packet number of the first fine entry of a group) and fine entries (PTS bits 19..9 and
/// the low 17 bits of the source packet number). A group shares PTS bits 32..19 and packet bits
/// 31..17.
fn ep_map(w: &mut W, pid: u16, eps: &[(u64, u32)]) -> Result<()> {
    let mut coarse: Vec<(u32, u32, u32)> = Vec::new();
    let mut fine: Vec<(u32, u32)> = Vec::new();
    let mut key = None;
    for &(pts, spn) in eps {
        let k = (pts >> 19, spn >> 17);
        if key != Some(k) {
            key = Some(k);
            let first = u32::try_from(fine.len()).map_err(|_| Error::Clip("too many entry points".into()))?;
            coarse.push((first, u32::try_from(pts >> 19 & 0x3FFF).unwrap_or(0), spn));
        }
        fine.push((u32::try_from(pts >> 9 & 0x7FF).unwrap_or(0), spn & 0x1FFFF));
    }
    if coarse.len() >= 1 << 16 || fine.len() >= 1 << 18 {
        return Err(Error::Clip("the entry point map is too large".into()));
    }
    w.u8(0);
    w.u8(1);
    // the one stream: PID, then 10 reserved bits, EP_stream_type (1: video, 4 bits), the coarse
    // count (16 bits) and the fine count (18 bits) in 48 bits, then the address of its tables
    w.u16(pid);
    let word = (1u64 << 34) | ((coarse.len() as u64) << 18) | fine.len() as u64;
    w.bytes(&word.to_be_bytes()[2..]);
    w.u32(2 + 12);
    // fine table address (from here), coarse entries, fine entries
    w.u32(4 + 8 * u32::try_from(coarse.len()).unwrap_or(0));
    for (first, pts, spn) in &coarse {
        w.u32(first << 14 | pts);
        w.u32(*spn);
    }
    for (pts, spn) in &fine {
        w.u32(pts << 17 | spn);
    }
    Ok(())
}

pub(crate) fn clipinfo(spec: &BdSpec, sc: &Scan, len: u64, start: i64, end: i64) -> Result<Vec<u8>> {
    let mut w = W::default();
    w.bytes(b"HDMV0200");
    for _ in 0..5 {
        w.u32(0); // the start addresses, filled in below
    }
    w.zeros(12);
    // ClipInfo
    let c = w.begin32();
    w.u16(0);
    w.u8(1); // an AV stream
    w.u8(1); // main movie
    w.u32(0);
    let secs = ((end - start).max(1) as f64) / 90_000.0;
    let rate = ((len as f64 / secs).ceil() as u64).clamp(1, 6_000_000);
    w.u32(rate as u32);
    w.u32(sc.packets);
    // TS_type_info_block: length, validity flags, format identifier `HDMV`, then reserved
    let t = w.begin16();
    w.u8(0x80);
    w.bytes(b"HDMV");
    w.zeros(25);
    w.end16(t);
    w.zeros(96);
    w.end32(c);
    // SequenceInfo: one ATC sequence with one STC sequence
    let at = w.len();
    w.patch32(8, at as u32);
    let s = w.begin32();
    w.u8(0);
    w.u8(1);
    w.u32(0);
    w.u8(1);
    w.u8(0);
    w.u16(sc.pcr_pid);
    w.u32(0);
    w.u32(t45(start));
    w.u32(t45(end));
    w.end32(s);
    // ProgramInfo
    let at = w.len();
    w.patch32(12, at as u32);
    let p = w.begin32();
    w.u8(0);
    w.u8(1);
    w.u32(0);
    w.u16(sc.pmt_pid);
    w.u8(u8::try_from(sc.streams.len()).unwrap_or(u8::MAX));
    w.u8(0);
    let mut audio = spec.audio.iter();
    let mut subtitles = spec.subtitles.iter();
    for &(pid, stream_type) in &sc.streams {
        w.u16(pid);
        let i = w.begin8();
        w.u8(stream_type);
        if pid == sc.video_pid {
            w.u8((spec.video.format as u8) << 4 | spec.video.rate as u8);
            w.u8((spec.video.aspect as u8) << 4);
        } else if stream_type == 0x90 {
            if let Some(g) = subtitles.next() {
                w.bytes(&g.language);
            }
        } else if let Some(a) = audio.next() {
            w.u8((a.layout as u8) << 4 | a.rate as u8);
            w.bytes(&a.language);
        }
        end_coding_info(&mut w, i);
    }
    w.end32(p);
    // CPI: the entry point map
    let at = w.len();
    w.patch32(16, at as u32);
    let c = w.begin32();
    w.u16(1);
    ep_map(&mut w, sc.video_pid, &sc.entry_points)?;
    w.end32(c);
    // ClipMark: empty
    let at = w.len();
    w.patch32(20, at as u32);
    w.u32(0);
    Ok(w.0)
}

#[cfg(test)]
pub(crate) fn ep_map_for_test(w: &mut W, eps: &[(u64, u32)]) -> Result<()> {
    ep_map(w, crate::VIDEO_PID, eps)
}
