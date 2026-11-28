//! Scan of a BDAV clip: the program tables and the video's random-access points.

use crate::{Error, Result, SOURCE_PACKET, VideoCodec};
use std::io::Read;

/// What the clip information needs to know about the `.m2ts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipScan {
    /// Source packets in the clip (a whole number of aligned units).
    pub source_packets: u32,
    pub pmt_pid: u16,
    pub pcr_pid: u16,
    pub video_pid: u16,
    /// (PID, stream type) of every other stream of the program map, in map order.
    pub others: Vec<(u16, u8)>,
    /// Source packet number and 90 kHz PTS of every video packet that starts a random-access
    /// unit (adaptation field random_access_indicator and a PES header with a PTS).
    pub entries: Vec<(u32, u64)>,
    /// Smallest and largest video PTS (90 kHz).
    pub first_pts: u64,
    pub last_pts: u64,
}

fn bad(msg: impl Into<String>) -> Error {
    Error::Clip(msg.into())
}

fn pts(b: &[u8]) -> Option<u64> {
    let [b0, b1, b2, b3, b4] = *b.get(..5)?.first_chunk::<5>()?;
    Some(u64::from(b0 >> 1 & 7) << 30 | u64::from(b1) << 22 | u64::from(b2 >> 1) << 15 | u64::from(b3) << 7 | u64::from(b4 >> 1))
}

/// Read one source packet; `false` at a clean end, an error on a partial packet.
fn read_packet(r: &mut impl Read, buf: &mut [u8; SOURCE_PACKET]) -> Result<bool> {
    let mut at = 0;
    while at < buf.len() {
        let n = r.read(buf.get_mut(at..).unwrap_or(&mut []))?;
        if n == 0 {
            return if at == 0 { Ok(false) } else { Err(bad("the clip ends inside a source packet")) };
        }
        at += n;
    }
    Ok(true)
}

pub(crate) fn scan(r: &mut impl Read, codec: VideoCodec) -> Result<ClipScan> {
    let mut buf = [0u8; SOURCE_PACKET];
    let mut spn = 0u32;
    let mut pmt_pid = None;
    let mut program: Option<(u16, Vec<(u16, u8)>)> = None;
    let mut video_pid = None;
    let mut entries = Vec::new();
    let (mut first, mut last) = (u64::MAX, 0u64);
    while read_packet(r, &mut buf)? {
        let p = buf.get(4..).unwrap_or(&[]);
        let [sync, b1, b2, b3, rest @ ..] = p else { break };
        if *sync != 0x47 {
            return Err(bad(format!("source packet {spn} has no sync byte")));
        }
        let pid = u16::from(b1 & 0x1F) << 8 | u16::from(*b2);
        let pusi = b1 & 0x40 != 0;
        let afc = b3 >> 4 & 3;
        let (mut at, mut random) = (0usize, false);
        if afc & 2 != 0 {
            let len = usize::from(rest.first().copied().unwrap_or(0));
            random = len > 0 && rest.get(1).is_some_and(|f| f & 0x40 != 0);
            at = 1 + len;
        }
        let payload = if afc & 1 != 0 { rest.get(at..).unwrap_or(&[]) } else { &[] };
        if pusi && !payload.is_empty() {
            if pid == 0 && pmt_pid.is_none() {
                pmt_pid = pat_program(payload);
            } else if Some(pid) == pmt_pid && program.is_none() {
                program = pmt_streams(payload);
                video_pid = program.as_ref().and_then(|(_, s)| s.iter().find(|&&(_, t)| t == codec.stream_type()).map(|s| s.0));
            } else if Some(pid) == video_pid && payload.starts_with(&[0, 0, 1]) && payload.get(3).is_some_and(|id| id & 0xF0 == 0xE0) {
                // PES header: flags byte 7 (PTS / DTS flags in its top two bits), PTS from byte 9
                if payload.get(7).is_some_and(|f| f >> 6 >= 2)
                    && let Some(t) = payload.get(9..).and_then(pts)
                {
                    first = first.min(t);
                    last = last.max(t);
                    if random {
                        entries.push((spn, t));
                    }
                }
            }
        }
        spn = spn.checked_add(1).ok_or_else(|| bad("more than 2^32 source packets"))?;
    }
    if spn == 0 || !(spn as usize).is_multiple_of(32) {
        return Err(bad(format!("{spn} source packets: a clip is a whole number of aligned units of 32")));
    }
    let (Some(pmt_pid), Some((pcr_pid, streams)), Some(video_pid)) = (pmt_pid, program, video_pid) else {
        return Err(bad(format!("no PAT / PMT with a stream of type 0x{:02X} (the video) found", codec.stream_type())));
    };
    if entries.is_empty() {
        return Err(bad("no video random-access point (a keyframe with the random_access_indicator and a PTS)"));
    }
    let others = streams.into_iter().filter(|&(pid, _)| pid != video_pid).collect();
    Ok(ClipScan { source_packets: spn, pmt_pid, pcr_pid, video_pid, others, entries, first_pts: first, last_pts: last })
}

/// The PMT PID of the first program of a PAT section starting at `payload` (pointer field first).
fn pat_program(payload: &[u8]) -> Option<u16> {
    let s = payload.get(usize::from(*payload.first()?) + 1..)?;
    if *s.first()? != 0 {
        return None;
    }
    let len = usize::from(s.get(1)? & 0x0F) << 8 | usize::from(*s.get(2)?);
    let body = s.get(8..(3 + len).saturating_sub(4))?;
    body.chunks_exact(4).find(|c| c[0] != 0 || c[1] != 0).map(|c| u16::from(c[2] & 0x1F) << 8 | u16::from(c[3]))
}

/// (PCR PID, streams) of a PMT section.
fn pmt_streams(payload: &[u8]) -> Option<(u16, Vec<(u16, u8)>)> {
    let s = payload.get(usize::from(*payload.first()?) + 1..)?;
    if *s.first()? != 2 {
        return None;
    }
    let len = usize::from(s.get(1)? & 0x0F) << 8 | usize::from(*s.get(2)?);
    let end = (3 + len).saturating_sub(4);
    let pcr = u16::from(s.get(8)? & 0x1F) << 8 | u16::from(*s.get(9)?);
    let info = usize::from(s.get(10)? & 0x0F) << 8 | usize::from(*s.get(11)?);
    let mut at = 12 + info;
    let mut streams = Vec::new();
    while at + 5 <= end {
        let (t, pid) = (*s.get(at)?, u16::from(s.get(at + 1)? & 0x1F) << 8 | u16::from(*s.get(at + 2)?));
        let es = usize::from(s.get(at + 3)? & 0x0F) << 8 | usize::from(*s.get(at + 4)?);
        streams.push((pid, t));
        at += 5 + es;
    }
    Some((pcr, streams))
}
