//! The binary files of a one-title BDMV folder.

use crate::scan::ClipScan;
use crate::{Audio, Authored, DiscSpec, Error, Result, Video};

/// Big-endian byte writer.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    /// Overwrite the 4 bytes at `at`.
    fn patch32(&mut self, at: usize, v: u32) {
        if let Some(d) = self.0.get_mut(at..at + 4) {
            d.copy_from_slice(&v.to_be_bytes());
        }
    }
}

/// `u32` of a length or position (the files are small; a clip never reaches 4 GiB of tables).
fn u32_of(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::Spec("a table is larger than 4 GiB".into()))
}

/// The version every file carries: BD-ROM 2.0 (`0200`).
const VERSION: &[u8; 4] = b"0200";

/// Stream coding of the audio of a stream type (BD-ROM stream_coding_type).
fn audio_format(a: &Audio) -> u8 {
    match a.channels {
        1 => 1,
        2 => 3,
        _ => 6,
    }
}

/// 48 kHz.
const RATE_48K: u8 = 1;

/// The aspect ratio code of a clip attribute: 2 is 4:3, 3 is 16:9.
fn aspect(v: &Video) -> u8 {
    if v.widescreen { 3 } else { 2 }
}

pub(crate) fn build(spec: &DiscSpec, scan: ClipScan) -> Result<Authored> {
    // the audio streams of the clip must be the ones described
    let audio_pids: Vec<u16> = scan.others.iter().map(|&(pid, _)| pid).collect();
    if let Some(&(pid, t)) = scan.others.iter().find(|&&(_, t)| !matches!(t, 0x80 | 0x81)) {
        return Err(Error::Spec(format!("stream type 0x{t:02X} on PID 0x{pid:04X}: only LPCM (0x80) and AC-3 (0x81) audio are described")));
    }
    if audio_pids.len() != spec.audio.len() {
        return Err(Error::Spec(format!("the clip carries {} audio streams, the spec describes {}", audio_pids.len(), spec.audio.len())));
    }
    if let Some((a, &(pid, t))) = spec.audio.iter().zip(scan.others.iter()).find(|(a, (_, t))| a.codec.stream_type() != *t) {
        return Err(Error::Spec(format!("PID 0x{pid:04X} carries stream type 0x{t:02X}, the spec describes 0x{:02X}", a.codec.stream_type())));
    }
    let in_time = u32::try_from(scan.first_pts / 2).map_err(|_| Error::Spec("the presentation start is beyond 2^32 ticks of 45 kHz".into()))?;
    let out_time = u32::try_from((scan.last_pts + u64::from(spec.video.frame_ticks())) / 2)
        .map_err(|_| Error::Spec("the presentation end is beyond 2^32 ticks of 45 kHz".into()))?;
    let marks = chapter_marks(spec, in_time, out_time);
    let playlist = mpls(spec, &scan, in_time, out_time, &marks)?;
    let clip_info = clpi(spec, &scan, in_time, out_time)?;
    Ok(Authored { index: index(spec)?, movie_object: movie_object(), playlist, clip_info, id: id_bdmv(), marks: marks.len(), scan })
}

/// Entry marks (45 kHz): the start and every chapter after it that lies inside the clip.
fn chapter_marks(spec: &DiscSpec, in_time: u32, out_time: u32) -> Vec<u32> {
    let mut marks = vec![in_time];
    let mut offsets: Vec<u64> = spec.chapters.iter().copied().filter(|&c| c > 0).collect();
    offsets.sort_unstable();
    for off in offsets {
        let t = u64::from(in_time) + off / 2;
        if t < u64::from(out_time) && marks.last().is_none_or(|&l| u64::from(l) < t) {
            marks.push(t as u32);
        }
    }
    marks
}

/// `index.bdmv`: first playback and title 1 both run movie object 0; no top menu.
fn index(spec: &DiscSpec) -> Result<Vec<u8>> {
    let mut w = W::default();
    w.bytes(b"INDX");
    w.bytes(VERSION);
    w.u32(78); // indexes start: after the 40-byte header and the 38-byte application info
    w.u32(0); // no extension data
    w.zeros(24);
    // AppInfoBDMV: length, flags, video format and frame rate, 32 bytes of user data
    w.u32(34);
    w.u8(0);
    w.u8((spec.video.format as u8) << 4 | spec.video.rate as u8);
    w.zeros(32);
    debug_assert_eq!(w.len(), 78);
    // Indexes: length, first playback, top menu, the titles
    let at = w.len();
    w.u32(0);
    let hdmv = |w: &mut W, playback: u16, id: u16| {
        w.u32(1 << 30); // object type 1 (HDMV), access type 0
        w.u16(playback << 14); // playback type 0: movie
        w.u16(id);
        w.u32(0);
    };
    hdmv(&mut w, 0, 0); // first playback
    hdmv(&mut w, 0, 0xFFFF); // top menu: none
    w.u16(1);
    hdmv(&mut w, 0, 0); // title 1
    let len = u32_of(w.len() - at - 4)?;
    w.patch32(at, len);
    Ok(w.0)
}

/// `MovieObject.bdmv`: object 0 plays playlist 0.
fn movie_object() -> Vec<u8> {
    let mut w = W::default();
    w.bytes(b"MOBJ");
    w.bytes(VERSION);
    w.u32(0); // no extension data
    w.zeros(28);
    // length of what follows: reserved 4, object count 2, one object of 4 + 12 bytes
    w.u32(22);
    w.u32(0);
    w.u16(1);
    w.u16(0); // no resume intention, menu call and title search allowed
    w.u16(1); // one navigation command
    // PLAY PLAYLIST #0: operand count 1, branch group, play sub-group; the first operand is an
    // immediate value; PLAY_PL
    w.bytes(&[0x22, 0x80, 0, 0]);
    w.u32(0); // destination: playlist 0
    w.u32(0); // source
    w.0
}

/// `CERTIFICATE/id.bdmv` of an unprotected disc: organisation and disc id zero.
fn id_bdmv() -> Vec<u8> {
    let mut w = W::default();
    w.bytes(b"BDID");
    w.bytes(b"0100");
    w.u32(40);
    w.u32(0);
    w.zeros(24);
    w.zeros(4 + 16);
    w.0
}

fn stream_entry(w: &mut W, pid: u16) {
    w.u8(9); // length
    w.u8(1); // the stream is in the clip of the play item
    w.u16(pid);
    w.zeros(6);
}

fn video_attr_mpls(w: &mut W, v: &Video) {
    w.u8(5);
    w.u8(v.codec.stream_type());
    w.u8((v.format as u8) << 4 | v.rate as u8);
    w.zeros(3);
}

fn audio_attr_mpls(w: &mut W, a: &Audio) {
    w.u8(5);
    w.u8(a.codec.stream_type());
    w.u8(audio_format(a) << 4 | RATE_48K);
    w.bytes(&a.language);
}

/// `PLAYLIST/00000.mpls`: one play item over the whole clip and the chapter marks.
fn mpls(spec: &DiscSpec, scan: &ClipScan, in_time: u32, out_time: u32, marks: &[u32]) -> Result<Vec<u8>> {
    let mut w = W::default();
    w.bytes(b"MPLS");
    w.bytes(VERSION);
    w.u32(0); // PlayList start, patched
    w.u32(0); // PlayListMark start, patched
    w.u32(0); // no extension data
    w.zeros(20);
    // AppInfoPlayList: length 14, sequential playback, no restrictions
    w.u32(14);
    w.u8(0);
    w.u8(1);
    w.u16(0);
    w.zeros(8);
    w.u16(0);
    let list_at = w.len();
    w.patch32(8, u32_of(list_at)?);
    // PlayList: length, reserved, play item and sub path counts
    w.u32(0);
    w.u16(0);
    w.u16(1);
    w.u16(0);
    // PlayItem
    let item_at = w.len();
    w.u16(0);
    w.bytes(b"00000M2TS");
    w.u16(1); // not multi-angle, connection condition 1 (a seamless join with nothing)
    w.u8(0); // STC id 0
    w.u32(in_time);
    w.u32(out_time);
    w.zeros(8); // UO mask: nothing prohibited
    w.u8(0); // random access allowed
    w.u8(0); // no still
    w.u16(0);
    // STN table: video, audio; no graphics yet
    let stn_at = w.len();
    w.u16(0);
    w.u16(0);
    w.u8(1);
    w.u8(u8::try_from(spec.audio.len()).unwrap_or(0));
    w.zeros(6);
    w.zeros(4);
    stream_entry(&mut w, scan.video_pid);
    video_attr_mpls(&mut w, &spec.video);
    for (a, &(pid, _)) in spec.audio.iter().zip(&scan.others) {
        stream_entry(&mut w, pid);
        audio_attr_mpls(&mut w, a);
    }
    let stn_len = u16::try_from(w.len() - stn_at - 2).map_err(|_| Error::Spec("the STN table is too long".into()))?;
    w.0.splice(stn_at..stn_at + 2, stn_len.to_be_bytes());
    let item_len = u16::try_from(w.len() - item_at - 2).map_err(|_| Error::Spec("the play item is too long".into()))?;
    w.0.splice(item_at..item_at + 2, item_len.to_be_bytes());
    let list_len = u32_of(w.len() - list_at - 4)?;
    w.patch32(list_at, list_len);
    // PlayListMark
    w.patch32(12, u32_of(w.len())?);
    let mark_at = w.len();
    w.u32(0);
    w.u16(u16::try_from(marks.len()).map_err(|_| Error::Spec("more than 65535 chapter marks".into()))?);
    for &t in marks {
        w.u8(0);
        w.u8(1); // entry mark
        w.u16(0); // play item 0
        w.u32(t);
        w.u16(0xFFFF); // all streams
        w.u32(0);
    }
    let mark_len = u32_of(w.len() - mark_at - 4)?;
    w.patch32(mark_at, mark_len);
    Ok(w.0)
}

fn video_attr_clpi(w: &mut W, v: &Video) {
    w.u8(0x15);
    w.u8(v.codec.stream_type());
    w.u8((v.format as u8) << 4 | v.rate as u8);
    w.u8(aspect(v) << 4);
    w.zeros(0x15 - 3);
}

fn audio_attr_clpi(w: &mut W, a: &Audio) {
    w.u8(0x0A);
    w.u8(a.codec.stream_type());
    w.u8(audio_format(a) << 4 | RATE_48K);
    w.bytes(&a.language);
    w.zeros(0x0A - 5);
}

/// `CLIPINF/00000.clpi`.
fn clpi(spec: &DiscSpec, scan: &ClipScan, in_time: u32, out_time: u32) -> Result<Vec<u8>> {
    let mut w = W::default();
    w.bytes(b"HDMV");
    w.bytes(VERSION);
    w.zeros(5 * 4); // start addresses, patched
    w.zeros(12);
    // ClipInfo
    w.u32(176);
    w.u16(0);
    w.u8(1); // clip stream type: a clip AV stream
    w.u8(1); // application type: main TS of a movie
    w.u32(0); // no ATC delta
    // TS_recording_rate in bytes per second: the clip's average, at least 1
    let seconds = (u64::from(out_time - in_time) / 45_000).max(1);
    let rate = (u64::from(scan.source_packets) * 192 / seconds).clamp(1, 0xFF_FFFF);
    w.u32(rate as u32);
    w.u32(scan.source_packets);
    w.zeros(128);
    // TS type info block: length 30, validity flags, format identifier
    w.u16(30);
    w.u8(0x80);
    w.bytes(b"M2TS");
    w.zeros(25);
    // SequenceInfo: one ATC sequence from packet 0 with one STC sequence
    w.patch32(8, u32_of(w.len())?);
    w.u32(22);
    w.u8(0);
    w.u8(1);
    w.u32(0);
    w.u8(1);
    w.u8(0);
    w.u16(scan.pcr_pid);
    w.u32(0);
    w.u32(in_time);
    w.u32(out_time);
    // ProgramInfo: one program with the video and the audio streams
    w.patch32(12, u32_of(w.len())?);
    let prog_at = w.len();
    w.u32(0);
    w.u8(0);
    w.u8(1);
    w.u32(0);
    w.u16(scan.pmt_pid);
    w.u8(u8::try_from(1 + spec.audio.len()).unwrap_or(0));
    w.u8(1);
    w.u16(scan.video_pid);
    video_attr_clpi(&mut w, &spec.video);
    for (a, &(pid, _)) in spec.audio.iter().zip(&scan.others) {
        w.u16(pid);
        audio_attr_clpi(&mut w, a);
    }
    let prog_len = u32_of(w.len() - prog_at - 4)?;
    w.patch32(prog_at, prog_len);
    // CPI: the EP_map of the video
    w.patch32(16, u32_of(w.len())?);
    ep_map(&mut w, spec, scan)?;
    Ok(w.0)
}

/// One coarse and one fine row of the EP_map.
struct Fine {
    pts: u32,
    spn: u32,
}

/// The EP_map block (CPI): the video's random-access points as coarse and fine rows. A coarse row
/// starts when the PTS above bit 19 or the packet number above bit 16 changes.
fn ep_map(w: &mut W, spec: &DiscSpec, scan: &ClipScan) -> Result<()> {
    // 45 kHz time, 32 bits
    let rows: Vec<Fine> = scan.entries.iter().map(|&(spn, t)| Fine { pts: (t / 2) as u32, spn }).collect();
    let mut coarse: Vec<(u32, u32, u32)> = Vec::new(); // (ref to fine id, pts, spn)
    for (i, r) in rows.iter().enumerate() {
        let new = coarse.last().is_none_or(|&(_, p, s)| p >> 19 != r.pts >> 19 || s >> 17 != r.spn >> 17);
        if new {
            coarse.push((i as u32, r.pts >> 18, r.spn));
        }
    }
    let len_at = w.len();
    w.u32(0);
    w.u16(1); // EP_map_type 1
    w.u8(0);
    w.u8(1); // one stream PID
    w.u16(scan.video_pid);
    // 10 reserved bits, EP_stream_type (4), coarse count (16), fine count (18), then the address
    let fine_n = rows.len() as u32;
    let bits: u64 = u64::from(spec.video.codec.ep_type()) << 34 | (coarse.len() as u64) << 18 | u64::from(fine_n);
    w.u16((bits >> 32) as u16);
    w.u32(bits as u32);
    // the stream block's address is relative to the start of the EP_map: its 2-byte header and
    // this 12-byte entry come first
    w.u32(14);
    // block: fine table start, coarse rows, fine rows
    w.u32(4 + 8 * coarse.len() as u32);
    for &(fine_id, pts, spn) in &coarse {
        w.u32(fine_id << 14 | (pts & 0x3FFF));
        w.u32(spn);
    }
    for r in &rows {
        // angle change 0, I_end_position_offset 0 (not computed), PTS bits 8..18, SPN low 17 bits
        w.u32(((r.pts >> 8) & 0x7FF) << 17 | (r.spn & 0x1_FFFF));
    }
    let len = u32_of(w.len() - len_at - 4)?;
    w.patch32(len_at, len);
    Ok(())
}
