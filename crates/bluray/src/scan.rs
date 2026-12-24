//! A scan of a BDAV clip: the program tables and the video's times and random access points.

use crate::{ALIGNED_UNIT, BdSpec, Error, Result, SOURCE_PACKET};

pub(crate) struct Scan {
    pub(crate) packets: u32,
    pub(crate) pmt_pid: u16,
    pub(crate) pcr_pid: u16,
    pub(crate) video_pid: u16,
    /// Elementary stream (PID, stream type) in PMT order.
    pub(crate) streams: Vec<(u16, u8)>,
    pub(crate) min_pts: i64,
    pub(crate) max_pts: i64,
    /// Video random access points: (PTS, source packet number).
    pub(crate) entry_points: Vec<(u64, u32)>,
}

fn bad(s: &str) -> Error {
    Error::Clip(s.into())
}

/// The payload of a transport packet (after the adaptation field) and whether it flags a random
/// access point.
fn payload(p: &[u8]) -> (&[u8], bool) {
    let afc = p.get(3).map_or(0, |b| b >> 4 & 3);
    let mut at = 4;
    let mut random = false;
    if afc & 2 != 0 {
        let n = usize::from(p.get(4).copied().unwrap_or(0));
        random = n > 0 && p.get(5).is_some_and(|f| f & 0x40 != 0);
        at = 5 + n;
    }
    if afc & 1 == 0 {
        return (&[], random);
    }
    (p.get(at..).unwrap_or(&[]), random)
}

/// The section of a PSI packet (after the pointer field).
fn section(p: &[u8]) -> &[u8] {
    let (pl, _) = payload(p);
    let ptr = usize::from(pl.first().copied().unwrap_or(0));
    pl.get(1 + ptr..).unwrap_or(&[])
}

fn pts_of(pes: &[u8]) -> Option<i64> {
    if pes.get(..3)? != [0, 0, 1] || pes.get(7)? & 0x80 == 0 {
        return None;
    }
    let b = pes.get(9..14)?;
    let v = (i64::from(b[0] >> 1 & 7) << 30) | (i64::from(b[1]) << 22) | (i64::from(b[2] >> 1) << 15) | (i64::from(b[3]) << 7) | i64::from(b[4] >> 1);
    Some(v)
}

/// Feeds a clip through [`Scanner::unit`] one aligned unit at a time (a clip of 25 GB is never in
/// memory), then [`Scanner::finish`].
#[derive(Default)]
pub(crate) struct Scanner {
    packets: u64,
    pmt_pid: Option<u16>,
    pcr_pid: u16,
    streams: Vec<(u16, u8)>,
    video_pid: Option<u16>,
    min_pts: Option<i64>,
    max_pts: i64,
    eps: Vec<(u64, u32)>,
}

impl Scanner {
    /// The next 6144 bytes of the clip.
    pub(crate) fn unit(&mut self, unit: &[u8]) -> Result<()> {
        if unit.len() != ALIGNED_UNIT {
            return Err(bad("the length is not a multiple of 6144 bytes (32 source packets)"));
        }
        for sp in unit.chunks_exact(SOURCE_PACKET) {
            let n = self.packets;
            self.packets += 1;
            if self.packets > u64::from(u32::MAX) {
                return Err(bad("more than 2^32 source packets"));
            }
            self.packet(n as u32, sp)?;
        }
        Ok(())
    }

    fn packet(&mut self, n: u32, sp: &[u8]) -> Result<()> {
        let Some(p) = sp.get(4..) else { return Ok(()) };
        if p.first() != Some(&0x47) {
            return Err(bad("a source packet has no sync byte"));
        }
        let pid = u16::from(p[1] & 0x1F) << 8 | u16::from(p[2]);
        let pusi = p[1] & 0x40 != 0;
        if pid == 0 && self.pmt_pid.is_none() && pusi {
            let s = section(p);
            // table_id, length (2), transport_stream_id (2), version, section numbers (2), then programs
            for e in s.get(8..).unwrap_or(&[]).chunks_exact(4).take(4) {
                let prog = u16::from(e[0]) << 8 | u16::from(e[1]);
                if prog != 0 {
                    self.pmt_pid = Some(u16::from(e[2] & 0x1F) << 8 | u16::from(e[3]));
                    break;
                }
            }
        } else if Some(pid) == self.pmt_pid && self.streams.is_empty() && pusi {
            let s = section(p);
            let len = (usize::from(s.get(1).copied().unwrap_or(0) & 0x0F) << 8 | usize::from(s.get(2).copied().unwrap_or(0))).saturating_sub(13);
            self.pcr_pid = u16::from(s.get(8).copied().unwrap_or(0) & 0x1F) << 8 | u16::from(s.get(9).copied().unwrap_or(0));
            let info = usize::from(s.get(10).copied().unwrap_or(0) & 0x0F) << 8 | usize::from(s.get(11).copied().unwrap_or(0));
            let mut at = 12 + info;
            // `len` is the program info and the stream entries together
            let end = (12 + len).min(s.len());
            while at + 5 <= end {
                let (Some(&st), Some(&h), Some(&l), Some(&d1), Some(&d2)) = (s.get(at), s.get(at + 1), s.get(at + 2), s.get(at + 3), s.get(at + 4)) else {
                    break;
                };
                self.streams.push((u16::from(h & 0x1F) << 8 | u16::from(l), st));
                at += 5 + (usize::from(d1 & 0x0F) << 8 | usize::from(d2));
            }
            self.video_pid = self.streams.iter().find(|(_, t)| matches!(t, 0x02 | 0x1B | 0xEA)).map(|s| s.0);
        } else if Some(pid) == self.video_pid && pusi {
            let (pl, random) = payload(p);
            if let Some(pts) = pts_of(pl) {
                self.min_pts = Some(self.min_pts.map_or(pts, |m| m.min(pts)));
                self.max_pts = self.max_pts.max(pts);
                if random {
                    self.eps.push((pts as u64, n));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn finish(self, spec: &BdSpec) -> Result<Scan> {
        let packets = u32::try_from(self.packets).map_err(|_| bad("more than 2^32 source packets"))?;
        if packets == 0 {
            return Err(bad("the clip is empty"));
        }
        let pmt_pid = self.pmt_pid.ok_or_else(|| bad("no PAT"))?;
        let video_pid = self.video_pid.ok_or_else(|| bad("no video stream in the PMT"))?;
        let min_pts = self.min_pts.ok_or_else(|| bad("the video has no PTS"))?;
        if self.eps.is_empty() {
            return Err(bad("the video has no random access points (adaptation field random_access_indicator)"));
        }
        let audio = self.streams.iter().filter(|(_, t)| !matches!(t, 0x02 | 0x1B | 0xEA | 0x90)).count();
        if audio != spec.audio.len() {
            return Err(Error::Spec(format!("the clip has {audio} audio streams, the spec lists {}", spec.audio.len())));
        }
        let graphics = self.streams.iter().filter(|(_, t)| *t == 0x90).count();
        if graphics != spec.subtitles.len() {
            return Err(Error::Spec(format!("the clip has {graphics} subtitle streams, the spec lists {}", spec.subtitles.len())));
        }
        Ok(Scan { packets, pmt_pid, pcr_pid: self.pcr_pid, video_pid, streams: self.streams, min_pts, max_pts: self.max_pts, entry_points: self.eps })
    }
}
