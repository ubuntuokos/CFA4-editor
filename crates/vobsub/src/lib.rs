//! VobSub: DVD sub-pictures as stored in Matroska (`S_VOBSUB`) and in `.idx` / `.sub` pairs.
//!
//! - [`decode_spu`] decodes one sub-picture unit (the bytes of a Matroska block, or of a `.sub`
//!   packet after [`split_sub`]) into a 2-bit bitmap with its position, the palette indexes and
//!   contrasts of the four colours, and the display times.
//! - [`Idx::parse`] reads the `.idx` text (also the `CodecPrivate` of `S_VOBSUB`): the picture
//!   size, the 16-entry RGB palette and the per-language time stamp / file position lists.
//! - [`split_sub`] cuts the MPEG-2 program stream of a `.sub` file into units per sub-picture
//!   stream (private stream 1, sub-stream ids 0x20-0x3F).
//!
//! The unit layout follows the public DVD notes and FFmpeg's `dvdsubdec.c` (LGPL-2.1-or-later),
//! the test oracle. The DVD-Video authoring side (`cfa4-dvd`) only writes units.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("sub-picture unit: {0}")]
    Invalid(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A decoded sub-picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubPicture {
    /// Top-left corner on the picture (720 x 480 / 576 grid).
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// `w * h` colour numbers 0..=3.
    pub bitmap: Vec<u8>,
    /// Palette index (0..=15) of colours 0..=3.
    pub colors: [u8; 4],
    /// Contrast of colours 0..=3: 0 transparent .. 15 opaque.
    pub alpha: [u8; 4],
    /// Display start, ms after the unit's time stamp.
    pub start_ms: u32,
    /// Display end, ms after the time stamp (`None`: until the next sub-picture).
    pub end_ms: Option<u32>,
    /// A forced (menu / "forced display") sub-picture.
    pub forced: bool,
}

impl SubPicture {
    /// Straight RGBA (`w * h * 4` bytes) through a 16-entry `0xRRGGBB` palette (see [`Idx::palette`]).
    pub fn to_rgba(&self, palette: &[u32; 16]) -> Vec<u8> {
        let mut table = [[0u8; 4]; 4];
        for (k, t) in table.iter_mut().enumerate() {
            let rgb = palette[usize::from(self.colors[k] & 15)];
            *t = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, self.alpha[k] * 17];
        }
        let mut out = Vec::with_capacity(self.bitmap.len() * 4);
        for &p in &self.bitmap {
            out.extend_from_slice(&table[usize::from(p & 3)]);
        }
        out
    }
}

fn be16(d: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?])))
}

/// Decode the run-length coded `lines` rows of one field into `bitmap`, rows `first, first + 2, …`.
fn decode_field(bitmap: &mut [u8], w: usize, h: usize, first: usize, data: &[u8], start: usize) {
    struct Nibbles<'a>(&'a [u8], usize);
    impl Nibbles<'_> {
        fn next(&mut self) -> Option<u32> {
            let v = (*self.0.get(self.1 / 8)? >> (4 - self.1 % 8)) & 0xF;
            self.1 += 4;
            Some(u32::from(v))
        }
    }
    let mut n = Nibbles(data, start * 8);
    let mut y = first;
    while y < h {
        let mut x = 0;
        while x < w {
            let (mut v, mut t) = (0u32, 1u32);
            while v < t && t <= 0x40 {
                let Some(nb) = n.next() else { return };
                v = v << 4 | nb;
                t <<= 2;
            }
            let color = (v & 3) as u8;
            let len = if v < 4 { w - x } else { ((v >> 2) as usize).min(w - x) };
            if let Some(row) = bitmap.get_mut(y * w + x..y * w + x + len) {
                row.fill(color);
            }
            x += len;
        }
        // every line ends on a byte boundary
        n.1 = n.1.div_ceil(8) * 8;
        y += 2;
    }
}

/// Decode one sub-picture unit. `data` may carry trailing bytes beyond the unit's own size field.
pub fn decode_spu(data: &[u8]) -> Result<SubPicture> {
    let size = be16(data, 0).ok_or(Error::Invalid("too short"))?;
    // a size of 0 means 64 KiB in practice; a unit may not claim more than we have
    let size = if size == 0 { data.len().min(0x10000) } else { size };
    let buf = data.get(..size).ok_or(Error::Invalid("size field exceeds the data"))?;
    let mut cmd_pos = be16(buf, 2).ok_or(Error::Invalid("too short"))?;
    let mut pic =
        SubPicture { x: 0, y: 0, w: 0, h: 0, bitmap: Vec::new(), colors: [0, 1, 2, 3], alpha: [0, 15, 15, 15], start_ms: 0, end_ms: None, forced: false };
    let (mut x1, mut x2, mut y1, mut y2) = (0usize, 0usize, 0usize, 0usize);
    let (mut o1, mut o2) = (None, None);
    let mut seen_area = false;
    let mut guard = 0;
    while cmd_pos + 4 < buf.len() && guard < 64 {
        guard += 1;
        let date = be16(buf, cmd_pos).ok_or(Error::Invalid("truncated"))?;
        let next = be16(buf, cmd_pos + 2).ok_or(Error::Invalid("truncated"))?;
        let ms = ((date as u64) << 10) / 90;
        let ms = ms.min(u64::from(u32::MAX)) as u32;
        let mut pos = cmd_pos + 4;
        'cmds: while pos < buf.len() {
            let cmd = buf[pos];
            pos += 1;
            match cmd {
                0x00 => {
                    pic.forced = true;
                    pic.start_ms = ms;
                }
                0x01 => pic.start_ms = ms,
                0x02 => pic.end_ms = Some(ms),
                0x03 => {
                    let Some(b) = buf.get(pos..pos + 2) else { break 'cmds };
                    pic.colors = [b[1] & 15, b[1] >> 4, b[0] & 15, b[0] >> 4];
                    pos += 2;
                }
                0x04 => {
                    let Some(b) = buf.get(pos..pos + 2) else { break 'cmds };
                    pic.alpha = [b[1] & 15, b[1] >> 4, b[0] & 15, b[0] >> 4];
                    pos += 2;
                }
                0x05 => {
                    let Some(b) = buf.get(pos..pos + 6) else { break 'cmds };
                    x1 = usize::from(b[0]) << 4 | usize::from(b[1]) >> 4;
                    x2 = (usize::from(b[1]) & 0xF) << 8 | usize::from(b[2]);
                    y1 = usize::from(b[3]) << 4 | usize::from(b[4]) >> 4;
                    y2 = (usize::from(b[4]) & 0xF) << 8 | usize::from(b[5]);
                    seen_area = true;
                    pos += 6;
                }
                0x06 => {
                    let (Some(a), Some(b)) = (be16(buf, pos), be16(buf, pos + 2)) else { break 'cmds };
                    o1 = Some(a);
                    o2 = Some(b);
                    pos += 4;
                }
                _ => break 'cmds, // 0xFF end of the sequence; anything else is unknown
            }
        }
        if next == cmd_pos {
            break;
        }
        cmd_pos = next;
    }
    if !seen_area || x2 < x1 || y2 < y1 {
        return Err(Error::Invalid("no display area"));
    }
    let (w, h) = (x2 - x1 + 1, y2 - y1 + 1);
    let (Some(o1), Some(o2)) = (o1, o2) else { return Err(Error::Invalid("no pixel data offsets")) };
    if o1 >= buf.len() || o2 >= buf.len() {
        return Err(Error::Invalid("pixel data offset outside the unit"));
    }
    let mut bitmap = vec![0u8; w * h];
    decode_field(&mut bitmap, w, h, 0, buf, o1);
    decode_field(&mut bitmap, w, h, 1, buf, o2);
    pic.x = x1 as u32;
    pic.y = y1 as u32;
    pic.w = w as u32;
    pic.h = h as u32;
    pic.bitmap = bitmap;
    Ok(pic)
}

/// Largest sub-picture unit (the size field is 16 bits).
const MAX_UNIT: usize = 0x10000;

/// Inflate a zlib-compressed Matroska block (`ContentCompAlgo` 0), as mkvmerge writes `S_VOBSUB`
/// by default. The result is capped at 64 KiB, the most a unit can hold.
pub fn inflate_block(data: &[u8]) -> Result<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, MAX_UNIT).map_err(|_| Error::Invalid("bad zlib data"))
}

/// One entry of an `.idx` language block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdxEntry {
    pub time_ms: i64,
    pub filepos: u64,
}

/// A sub-picture stream of the `.idx` (one `id:` line and the entries below it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IdxStream {
    pub language: String,
    pub index: u32,
    pub entries: Vec<IdxEntry>,
}

/// The parsed `.idx` file / Matroska `CodecPrivate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idx {
    pub size: Option<(u32, u32)>,
    pub origin: (i32, i32),
    /// `0xRRGGBB`, 16 entries.
    pub palette: [u32; 16],
    pub has_palette: bool,
    /// `delay:` in ms.
    pub delay_ms: i64,
    pub streams: Vec<IdxStream>,
}

impl Idx {
    /// Parse `.idx` text. Unknown lines are ignored; a missing palette leaves the defaults.
    pub fn parse(text: &[u8]) -> Idx {
        let text = String::from_utf8_lossy(text);
        let mut idx = Idx { size: None, origin: (0, 0), palette: DEFAULT_PALETTE, has_palette: false, delay_ms: 0, streams: Vec::new() };
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "size" => {
                    if let Some((w, h)) = value.split_once('x')
                        && let (Ok(w), Ok(h)) = (w.trim().parse(), h.trim().parse())
                    {
                        idx.size = Some((w, h));
                    }
                }
                "org" => {
                    if let Some((x, y)) = value.split_once(',')
                        && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse())
                    {
                        idx.origin = (x, y);
                    }
                }
                "palette" => {
                    for (k, c) in value.split(',').take(16).enumerate() {
                        if let Ok(v) = u32::from_str_radix(c.trim(), 16) {
                            idx.palette[k] = v & 0xFF_FFFF;
                            idx.has_palette = true;
                        }
                    }
                }
                "delay" => idx.delay_ms = parse_time(value).unwrap_or(0),
                "id" => {
                    // `id: cs, index: 0`
                    let mut s = IdxStream::default();
                    for part in line.split(',') {
                        if let Some((k, v)) = part.split_once(':') {
                            match k.trim() {
                                "id" => s.language = v.trim().to_string(),
                                "index" => s.index = v.trim().parse().unwrap_or(0),
                                _ => {}
                            }
                        }
                    }
                    idx.streams.push(s);
                }
                "timestamp" => {
                    // `timestamp: 00:00:12:345, filepos: 000000000`
                    let (Some(t), Some(f)) = (value.split(',').next(), value.split("filepos:").nth(1)) else { continue };
                    if let (Some(time_ms), Ok(filepos)) = (parse_time(t.trim()), u64::from_str_radix(f.trim(), 16))
                        && let Some(s) = idx.streams.last_mut()
                    {
                        s.entries.push(IdxEntry { time_ms, filepos });
                    }
                }
                _ => {}
            }
        }
        idx
    }
}

/// FFmpeg's default VobSub palette (used when an `.idx` has none).
const DEFAULT_PALETTE: [u32; 16] = [
    0x000000, 0xFFFFFF, 0x000000, 0x808080, 0x000000, 0xFFFFFF, 0x000000, 0x808080, 0x000000, 0xFFFFFF, 0x000000, 0x808080, 0x000000, 0xFFFFFF, 0x000000,
    0x808080,
];

fn parse_time(s: &str) -> Option<i64> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let mut it = s.split(':');
    let (h, m, sec, ms): (i64, i64, i64, i64) =
        (it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?);
    // hostile text: every step checked (a huge hour field overflowed)
    let v = h.checked_mul(60)?.checked_add(m)?.checked_mul(60)?.checked_add(sec)?.checked_mul(1000)?.checked_add(ms)?;
    Some(if neg { v.checked_neg()? } else { v })
}

/// One unit cut from a `.sub` program stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubUnit {
    /// Byte offset of the first packet of the unit in the `.sub`.
    pub filepos: u64,
    /// PTS (90 kHz) of the first packet.
    pub pts: Option<i64>,
    /// The unit's bytes (its size field covers them; padding beyond is dropped).
    pub data: Vec<u8>,
}

/// Cut the program stream of a `.sub` file into sub-picture units of sub-stream `stream` (0..=31,
/// i.e. sub-stream id `0x20 + stream`); `None` takes the first stream seen. Packets that do not
/// belong to a unit in progress start a new one; truncated units are dropped.
pub fn split_sub(sub: &[u8], stream: Option<u8>) -> Vec<SubUnit> {
    let mut out = Vec::new();
    let mut want = stream.map(|s| 0x20 + (s & 0x1F));
    let mut cur: Option<(SubUnit, usize)> = None;
    let mut i = 0;
    while i + 4 <= sub.len() {
        if sub[i..i + 3] != [0, 0, 1] {
            i += 1;
            continue;
        }
        let id = sub[i + 3];
        match id {
            0xBA => {
                // pack header: MPEG-2 (0x44 marker) 14 bytes + stuffing, MPEG-1 12 bytes
                let Some(&b) = sub.get(i + 4) else { break };
                i += if b >> 6 == 1 { 14 + usize::from(sub.get(i + 13).copied().unwrap_or(0) & 7) } else { 12 };
            }
            0xB9 => break,
            0xBD => {
                let Some(len) = be16(sub, i + 4) else { break };
                let end = (i + 6 + len).min(sub.len());
                let pkt = &sub[i + 6..end];
                let start = i as u64;
                i = end;
                // MPEG-2 PES header: flags, flags, header_data_length
                if pkt.len() < 3 || pkt[0] >> 6 != 2 {
                    continue;
                }
                let hdr = usize::from(pkt[2]);
                let pts = if pkt[1] & 0x80 != 0 && hdr >= 5 && pkt.len() >= 8 {
                    let p = &pkt[3..8];
                    Some(i64::from(p[0] >> 1 & 7) << 30 | i64::from(p[1]) << 22 | i64::from(p[2] >> 1) << 15 | i64::from(p[3]) << 7 | i64::from(p[4] >> 1))
                } else {
                    None
                };
                let Some(body) = pkt.get(3 + hdr..) else { continue };
                let Some((&sid, payload)) = body.split_first() else { continue };
                if !(0x20..=0x3F).contains(&sid) {
                    continue;
                }
                let want = *want.get_or_insert(sid);
                if sid != want {
                    continue;
                }
                match cur.as_mut() {
                    Some((u, total)) if u.data.len() < *total => u.data.extend_from_slice(payload),
                    _ => {
                        if let Some((u, total)) = cur.take()
                            && u.data.len() >= total
                        {
                            out.push(finish(u, total));
                        }
                        let total = be16(payload, 0).filter(|&t| t >= 4).unwrap_or(0);
                        if total > 0 {
                            cur = Some((SubUnit { filepos: start, pts, data: payload.to_vec() }, total));
                        }
                    }
                }
            }
            _ => {
                // another packet: skip by its length when it has one
                match be16(sub, i + 4) {
                    Some(len) if id >= 0xBB => i += 6 + len,
                    _ => i += 4,
                }
            }
        }
    }
    if let Some((u, total)) = cur
        && u.data.len() >= total
    {
        out.push(finish(u, total));
    }
    out
}

fn finish(mut u: SubUnit, total: usize) -> SubUnit {
    u.data.truncate(total);
    u
}

#[cfg(test)]
mod tests;
