//! Program streams (H.222.0 §2.5; ISO/IEC 11172-1 §2.4.3): packs, system headers, the program
//! stream map, PES packets, and the DVD sub-streams of private stream 1.

use std::collections::HashMap;

use crate::es::Splitter;
use crate::pes;
use crate::{AobFormat, ByteSource, ClockRange, Codec, Error, File, Format, LpcmFormat, Result, Stream, StreamId, Unit, Unwrap, read_some};

/// Sequential reader with a refillable window.
struct Win<'a, S: ByteSource + ?Sized> {
    src: &'a S,
    buf: Vec<u8>,
    start: u64,
    /// Bytes zero-filled by window refills (tests count them).
    #[cfg(test)]
    zero_filled: usize,
    /// Window refills (tests count them).
    #[cfg(test)]
    refills: usize,
}

impl<'a, S: ByteSource + ?Sized> Win<'a, S> {
    fn new(src: &'a S) -> Self {
        Self {
            src,
            buf: Vec::new(),
            start: 0,
            #[cfg(test)]
            zero_filled: 0,
            #[cfg(test)]
            refills: 0,
        }
    }
    /// The bytes [pos, pos + n) (fewer at the end of the file).
    fn get(&mut self, pos: u64, n: usize) -> Result<&[u8]> {
        let end = self.start + self.buf.len() as u64;
        // a window that already reaches the end of the file holds all there is to read past `pos`
        let have = pos >= self.start && (pos.saturating_add(n as u64) <= end || end >= self.src.len());
        if !have {
            #[cfg(test)]
            {
                self.refills += 1;
            }
            // never more than the file still holds past `pos`: `read_some` would not fill it, and
            // zeroing a megabyte for every packet near the end of the file is wasted work
            let remaining = self.src.len().saturating_sub(pos);
            let want = (n.max(1 << 20) as u64).min(remaining) as usize;
            #[cfg(test)]
            {
                self.zero_filled += want.saturating_sub(self.buf.len());
            }
            self.buf.resize(want, 0);
            let got = read_some(self.src, pos, &mut self.buf)?;
            self.buf.truncate(got);
            self.start = pos;
        }
        let i = (pos - self.start) as usize;
        let end = (i + n).min(self.buf.len());
        Ok(&self.buf[i.min(end)..end])
    }
}

/// How many bytes of a private stream 1 payload precede the elementary stream, by sub-stream id
/// (DVD-Video: AC-3 / DTS 4, LPCM 7, sub-pictures 1).
fn sub_header(sub: u8) -> usize {
    match sub {
        0x80..=0x8F => 4,
        0xA0..=0xAF => 7,
        _ => 1,
    }
}

/// [`sub_header`] for a private stream 1 `payload` (starting with the sub-stream id). DVD-Audio
/// LPCM (`dvd_audio`, sub-stream 0xA0) has a variable header: the sub-stream id, a continuity
/// counter and a 16-bit header size, then that many bytes.
fn sub_skip(payload: &[u8], dvd_audio: bool) -> usize {
    match payload.first() {
        Some(0xA0) if dvd_audio => match payload.get(2..4) {
            Some(b) => 4 + u16::from_be_bytes([b[0], b[1]]) as usize,
            None => payload.len(),
        },
        Some(&s) => sub_header(s),
        None => 0,
    }
    .min(payload.len())
}

/// The private stream 1 header skip for a stream whose codec is already resolved (a program
/// stream map may override the sub-stream id). `scan` and `read` both use it, so the indexed
/// offsets and the bytes read back always agree.
fn private_skip(payload: &[u8], codec: &Codec) -> usize {
    sub_skip(payload, *codec == Codec::LpcmDvdAudio)
}

fn codec_for(stream_id: u8, sub: Option<u8>, psm: &HashMap<u8, u8>, mpeg1: bool, dvd_audio: bool) -> Codec {
    if let Some(&t) = psm.get(&stream_id) {
        let c = crate::ts::codec_of(t, &[], false);
        if !matches!(c, Codec::Unknown(_)) {
            return c;
        }
    }
    match (stream_id, sub) {
        (0xE0..=0xEF, _) => {
            if mpeg1 {
                Codec::Mpeg1Video
            } else {
                Codec::Mpeg2Video
            }
        }
        (0xC0..=0xDF, _) => Codec::MpegAudio,
        (0xBD, Some(0x80..=0x87)) => Codec::Ac3,
        (0xBD, Some(0x88..=0x8F)) => Codec::Dts,
        // DVD-Audio: 0xA0 is LPCM, 0xA1 MLP (not decoded)
        (0xBD, Some(0xA0)) if dvd_audio => Codec::LpcmDvdAudio,
        (0xBD, Some(0xA1..=0xAF)) if dvd_audio => Codec::Unknown(0xBD),
        (0xBD, Some(0xA0..=0xAF)) => Codec::LpcmDvd,
        (0xBD, Some(0x20..=0x3F)) => Codec::Subtitle("DVD sub-pictures"),
        (id, _) => Codec::Unknown(id),
    }
}

/// DVD LPCM header bytes after the sub-stream id (and the frame count / pointer).
fn lpcm_format(h: &[u8]) -> Option<LpcmFormat> {
    let b = *h.get(4)?;
    let bits = [16, 20, 24, 0][(b >> 6) as usize];
    let sample_rate = [48_000, 96_000, 44_100, 32_000][((b >> 4) & 3) as usize];
    let channels = (b & 7) as u32 + 1;
    (bits > 0).then_some(LpcmFormat { sample_rate, channels, bits })
}

/// DVD-Audio LPCM header bytes after the sub-stream id: continuity counter, header size (2),
/// first access unit pointer (2), unknown, sample sizes (group 1 / group 2 nibbles: 0 = 16,
/// 1 = 20, 2 = 24 bits, 0xF = unused), sample rates (nibbles: bit 3 selects the 44.1 kHz family,
/// bits 0-2 a doubling count; 0xF = unused), unknown, channel assignment, unknown.
fn aob_format(h: &[u8]) -> Option<AobFormat> {
    // the declared header size must be at least the fields read below and fit in the packet
    let b = h.get(1..3)?;
    let size = u16::from_be_bytes([b[0], b[1]]) as usize;
    if h.len() < 11 || size < 8 || h.len() < 3 + size {
        return None;
    }
    let bits = |n: u8| match n {
        0..=2 => Some(16 + 4 * n as u32),
        0xF => Some(0),
        _ => None,
    };
    let rate = |n: u8| match n {
        0xF => Some(0),
        _ if n & 7 <= 2 => Some(if n & 8 != 0 { 44_100 } else { 48_000 } << (n & 7)),
        _ => None,
    };
    let (b1, b2) = (bits(h[6] >> 4)?, bits(h[6] & 15)?);
    let (r1, r2) = (rate(h[7] >> 4)?, rate(h[7] & 15)?);
    let assignment = h[9];
    if b1 == 0 || r1 == 0 || assignment > 20 {
        return None;
    }
    // a group 2 with a sample size but no rate is a damaged header; a group 2 whose size says
    // "unused" is unused, whatever its rate nibble holds
    if b2 != 0 && r2 == 0 {
        return None;
    }
    let r2 = if b2 == 0 { 0 } else { r2 };
    Some(AobFormat { bits: [b1, b2], sample_rate: [r1, r2], assignment })
}

struct EsState {
    stream: Stream,
    split: Splitter,
    /// Progression is unwrapped per stream after its first timestamp is aligned to the program.
    unwrap: Option<Unwrap>,
}

fn unwrap_time(epoch: &mut Unwrap, stream: &mut Option<Unwrap>, raw: i64) -> i64 {
    if let Some(unwrap) = stream {
        let value = unwrap.unwrap(raw);
        epoch.observe(*unwrap);
        value
    } else {
        let value = epoch.unwrap(raw);
        *stream = Some(Unwrap::aligned(raw, value));
        value
    }
}

/// Length of the packet (pack header, system header, PES…) starting at `b` (which begins with a
/// start code), `None` if it is not one.
fn packet_len(b: &[u8]) -> Option<usize> {
    if b.len() < 4 || b[0] != 0 || b[1] != 0 || b[2] != 1 {
        return None;
    }
    // the program end code may be the last four bytes of the file
    if b[3] == 0xB9 {
        return Some(4);
    }
    if b.len() < 6 {
        return None;
    }
    match b[3] {
        0xBA => {
            if b[4] >> 6 == 1 {
                let stuff = (*b.get(13)? & 7) as usize;
                Some(14 + stuff)
            } else if b[4] >> 4 == 2 {
                // MPEG-1 pack header: start code, 5-byte SCR, 3-byte mux rate. A file cut inside
                // it is not a pack header yet (`scan` reads the SCR from the first 9 bytes).
                b.get(..12)?;
                Some(12)
            } else {
                None
            }
        }
        0xBB..=0xFF => Some(6 + u16::from_be_bytes([b[4], b[5]]) as usize),
        _ => None,
    }
}

pub(crate) fn scan<S: ByteSource + ?Sized>(src: &S, mpeg1: bool, dvd_audio: bool) -> Result<File> {
    let len = src.len();
    let mut win = Win::new(src);
    let mut pos = 0u64;
    let mut streams: HashMap<(u8, Option<u8>), EsState> = HashMap::new();
    let mut order = Vec::new();
    let mut psm: HashMap<u8, u8> = HashMap::new();
    let mut scr = ClockRange::default();
    // The elementary streams share one clock epoch; the anchor follows the farthest progressed
    // stream, while each stream keeps independent progression.
    let mut timestamp_epoch = Unwrap::default();
    let mut resyncs = 0u64;
    while pos + 4 <= len {
        let head = win.get(pos, 32)?;
        let Some(plen) = packet_len(head) else {
            // resynchronise on the next pack header or PES start code
            resyncs += 1;
            let mut p = pos + 1;
            let found = loop {
                let w = win.get(p, 1 << 16)?;
                if w.len() < 4 {
                    break None;
                }
                if let Some(i) = w.windows(4).position(|x| x[0] == 0 && x[1] == 0 && x[2] == 1 && (x[3] == 0xBA || (0xBD..=0xEF).contains(&x[3]))) {
                    break Some(p + i as u64);
                }
                p += (w.len() - 3) as u64;
            };
            match found {
                Some(f) => {
                    pos = f;
                    continue;
                }
                None => break,
            }
        };
        let id = head[3];
        if id == 0xBA {
            // SCR (MPEG-2: 33 bits base, 9 bits extension; MPEG-1: 33 bits)
            let v = if head[4] >> 6 == 1 {
                let b = &head[4..10];
                let base = (((b[0] >> 3) & 7) as i64) << 30
                    | ((b[0] & 3) as i64) << 28
                    | (b[1] as i64) << 20
                    | ((b[2] >> 3) as i64) << 15
                    | ((b[2] & 3) as i64) << 13
                    | (b[3] as i64) << 5
                    | (b[4] >> 3) as i64;
                let ext = (((b[4] & 3) as i64) << 7) | (b[5] >> 1) as i64;
                base * 300 + ext
            } else {
                pes::timestamp(&head[4..9]) * 300
            };
            scr.push(v);
        } else if id == 0xBC {
            // program stream map: elementary stream id → stream_type
            let body = win.get(pos, plen)?;
            if body.len() >= 12 {
                let info = u16::from_be_bytes([body[8], body[9]]) as usize;
                let mut i = 10 + info;
                if i + 2 <= body.len() {
                    let map_len = u16::from_be_bytes([body[i], body[i + 1]]) as usize;
                    i += 2;
                    let end = (i + map_len).min(body.len());
                    while i + 4 <= end {
                        psm.insert(body[i + 1], body[i]);
                        i += 4 + u16::from_be_bytes([body[i + 2], body[i + 3]]) as usize;
                    }
                }
            }
        } else if id == 0xBD || (0xC0..=0xEF).contains(&id) || id == 0xFD {
            let pkt = win.get(pos, plen)?;
            if pkt.len() < plen {
                break; // truncated
            }
            if let Some(h) = pes::parse(pkt) {
                let payload = &pkt[h.header_len.min(plen)..];
                let sub = if id == 0xBD { payload.first().copied() } else { None };
                let key = (id, sub);
                // the header skip follows the stream's resolved codec (a PSM may override the
                // sub-stream id), the same rule `read` uses, so indexing and reading agree
                let codec_now = streams.get(&key).map(|e| e.stream.codec.clone()).unwrap_or_else(|| codec_for(id, sub, &psm, mpeg1, dvd_audio));
                let skip = if id == 0xBD { private_skip(payload, &codec_now) } else { 0 };
                // DVD-Audio: the first packet's format header must be whole, like every later one
                if !streams.contains_key(&key) && codec_now == Codec::LpcmDvdAudio && aob_format(&payload[1.min(payload.len())..]).is_none() {
                    return Err(Error::Invalid(format!(
                        "DVD-Audio: the first packet of stream 0x{:x} at byte {pos} has a damaged audio format header",
                        sub.unwrap_or(0)
                    )));
                }
                let e = streams.entry(key).or_insert_with(|| {
                    let codec = codec_for(id, sub, &psm, mpeg1, dvd_audio);
                    let lpcm = if codec == Codec::LpcmDvd { lpcm_format(&payload[1.min(payload.len())..]) } else { None };
                    let aob = if codec == Codec::LpcmDvdAudio { aob_format(&payload[1.min(payload.len())..]) } else { None };
                    order.push(key);
                    let stream = Stream {
                        id: StreamId::Ps { stream_id: id, sub_id: sub },
                        stream_type: psm.get(&id).copied().unwrap_or(0),
                        codec: codec.clone(),
                        language: None,
                        units: Vec::new(),
                        lpcm,
                        aob,
                        avs: None,
                        hdr_vivid: None,
                        utc_range_ms: None,
                        pes_packets: 0,
                        skipped_bytes: 0,
                    };
                    EsState { stream, split: Splitter::new(&codec), unwrap: None }
                });
                // DVD-Audio: every packet repeats the format; a change inside one stream is refused
                // (its samples would be read with the wrong layout)
                if let Some(first) = e.stream.aob {
                    match aob_format(&payload[1.min(payload.len())..]) {
                        Some(now) if now == first => {}
                        Some(now) => {
                            return Err(Error::Invalid(format!(
                                "DVD-Audio: the audio format of stream 0x{:x} changes inside the file ({first:?} → {now:?}); CFA4 cannot read such a stream yet",
                                sub.unwrap_or(0)
                            )));
                        }
                        None => {
                            return Err(Error::Invalid(format!(
                                "DVD-Audio: a packet of stream 0x{:x} at byte {pos} has a damaged audio format header",
                                sub.unwrap_or(0)
                            )));
                        }
                    }
                }
                e.stream.pes_packets += 1;
                let pts = h.pts.map(|t| unwrap_time(&mut timestamp_epoch, &mut e.unwrap, t));
                let dts = h.dts.map(|t| unwrap_time(&mut timestamp_epoch, &mut e.unwrap, t));
                e.split.pes_start(pts, dts);
                e.split.feed(pos, &payload[skip..]);
            }
        }
        pos += plen as u64;
    }
    let mut warnings = Vec::new();
    if resyncs > 0 {
        warnings.push(format!("resynchronised {resyncs} time(s)"));
    }
    let mut out = Vec::new();
    for key in order {
        let Some(mut e) = streams.remove(&key) else { continue };
        e.split.finish();
        e.stream.units = std::mem::take(&mut e.split.units);
        e.stream.skipped_bytes = e.split.skipped;
        out.push(e.stream);
    }
    if out.is_empty() {
        return Err(Error::Invalid("program stream without elementary streams".into()));
    }
    Ok(File { format: Format::Ps { mpeg1 }, streams: out, program: None, pcr_range: scr.range(), warnings })
}

/// Collect unit `u` of stream `st`, starting at the PES packet at `u.pos`.
pub(crate) fn read<S: ByteSource + ?Sized>(src: &S, st: &Stream, u: &Unit, out: &mut Vec<u8>) -> Result<()> {
    let StreamId::Ps { stream_id, sub_id } = st.id else { return Err(Error::Invalid("not a PS stream".into())) };
    let need = u.size as usize;
    let mut skip = u.offset as usize;
    let mut pos = u.pos;
    let len = src.len();
    let mut win = Win::new(src);
    while out.len() < need && pos + 4 <= len {
        let head = win.get(pos, 32)?;
        let Some(plen) = packet_len(head) else {
            // corrupt: stop at what we have
            return Ok(());
        };
        if head[3] == stream_id {
            let pkt = win.get(pos, plen)?;
            if let Some(h) = pes::parse(pkt) {
                let payload = &pkt[h.header_len.min(pkt.len())..];
                let matches = stream_id != 0xBD || payload.first().copied() == sub_id;
                if matches {
                    let s0 = if stream_id == 0xBD { private_skip(payload, &st.codec) } else { 0 };
                    let mut bytes = &payload[s0..];
                    if skip > 0 {
                        let s = skip.min(bytes.len());
                        skip -= s;
                        bytes = &bytes[s..];
                    }
                    let take = bytes.len().min(need - out.len());
                    out.extend_from_slice(&bytes[..take]);
                }
            }
        }
        pos += plen as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window refill before the zero-fill cap: always `max(n, 1 MiB)` bytes, counted when the
    /// buffer has to grow.
    struct OldWin<'a> {
        src: &'a [u8],
        buf: Vec<u8>,
        start: u64,
        zero_filled: usize,
    }

    impl OldWin<'_> {
        fn get(&mut self, pos: u64, n: usize) -> Vec<u8> {
            let have = pos >= self.start && pos + n as u64 <= self.start + self.buf.len() as u64;
            if !have {
                let want = n.max(1 << 20);
                self.zero_filled += want.saturating_sub(self.buf.len());
                self.buf.resize(want, 0);
                let got = read_some(self.src, pos, &mut self.buf).unwrap();
                self.buf.truncate(got);
                self.start = pos;
            }
            let i = (pos - self.start) as usize;
            let end = (i + n).min(self.buf.len());
            self.buf[i.min(end)..end].to_vec()
        }
    }

    fn data(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 + i / 7) as u8).collect()
    }

    #[test]
    fn dvd_audio_header() {
        // counter, header size 8, pointer, unknown, sizes 24 / 16, rates 96 kHz / 96 kHz, unknown, assignment 12, unknown
        let h = [0, 0, 8, 0, 0, 0, 0x20, 0x11, 0, 12, 0];
        assert_eq!(aob_format(&h), Some(AobFormat { bits: [24, 16], sample_rate: [96_000, 96_000], assignment: 12 }));
        // group 2 unused; 88.2 kHz
        let h = [0, 0, 8, 0, 0, 0, 0x0F, 0x9F, 0, 1, 0];
        assert_eq!(aob_format(&h), Some(AobFormat { bits: [16, 0], sample_rate: [88_200, 0], assignment: 1 }));
        // bad sizes, rates, assignment, header size
        for bad in
            [[0, 0, 8, 0, 0, 0, 0x30, 0, 0, 1, 0], [0, 0, 8, 0, 0, 0, 0, 0x30, 0, 1, 0], [0, 0, 8, 0, 0, 0, 0, 0, 0, 21, 0], [0, 0, 7, 0, 0, 0, 0, 0, 0, 1, 0]]
        {
            assert_eq!(aob_format(&bad), None, "{bad:?}");
        }
        assert_eq!(aob_format(&[0; 10]), None);
        // a header size that runs past the packet
        assert_eq!(aob_format(&[0, 0, 9, 0, 0, 0, 0x20, 0x11, 0, 12, 0]), None);
        // a group 2 with a size but no rate is a damaged header; one unused by its size is unused
        assert_eq!(aob_format(&[0, 0, 8, 0, 0, 0, 0x20, 0x1F, 0, 12, 0]), None);
        assert_eq!(aob_format(&[0, 0, 8, 0, 0, 0, 0x2F, 0x11, 0, 1, 0]), Some(AobFormat { bits: [24, 0], sample_rate: [96_000, 0], assignment: 1 }));
        // the header size says where the audio starts; DVD-Video LPCM keeps its fixed header
        let p = [0xA0, 0, 0, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0xAA];
        assert_eq!(sub_skip(&p, true), 14);
        assert_eq!(sub_skip(&p, false), 7);
        assert_eq!(sub_skip(&p[..3], true), 3);
        assert_eq!(sub_skip(&[0xA0, 0, 0xFF, 0xFF], true), 4);
        assert_eq!(sub_skip(&[0x80, 1, 2, 3, 4], true), 4);
        // a program stream map that types private stream 1 as AC-3 overrides sub-stream 0xA0 in
        // a DVD-Audio file: the resolved codec decides, so the fixed header is skipped
        let mut psm = HashMap::new();
        psm.insert(0xBD, 0x81);
        let c = codec_for(0xBD, Some(0xA0), &psm, false, true);
        assert_eq!(c, Codec::Ac3);
        assert_eq!(private_skip(&p, &c), 7);
        assert_eq!(private_skip(&p, &Codec::LpcmDvdAudio), 14);
    }

    #[test]
    fn capped_window_returns_what_the_uncapped_window_returned() {
        for len in [0usize, 1, 31, 32, 33, 1000, (1 << 20) - 1, 1 << 20, (1 << 20) + 5, (3 << 20) + 17] {
            let d = data(len);
            let mut new = Win::new(d.as_slice());
            let mut old = OldWin { src: &d, buf: Vec::new(), start: 0, zero_filled: 0 };
            let len64 = len as u64;
            let mut positions = vec![
                0,
                1,
                31,
                32,
                1 << 19,
                1 << 20,
                (1 << 20) - 1,
                (1 << 20) + 1,
                2 << 20,
                len64.saturating_sub(40),
                len64.saturating_sub(1),
                len64,
                len64 + 1,
                len64 + 100,
            ];
            positions.extend((0..40).map(|k| len64.saturating_sub(100) + k * 3));
            for &pos in &positions {
                for n in [0usize, 1, 4, 32, 33, 1000, 65_541, 1 << 20, (1 << 20) + 1, 2 << 20] {
                    assert_eq!(new.get(pos, n).unwrap(), old.get(pos, n).as_slice(), "len {len} pos {pos} n {n}");
                }
            }
        }
    }

    /// Dense recovery candidates near the end ask for more bytes than the file still holds: the
    /// window that already reaches the end serves them, without a refill each.
    #[test]
    fn requests_past_the_end_reuse_a_window_that_reaches_it() {
        let d = data(5000);
        let mut w = Win::new(d.as_slice());
        assert_eq!(w.get(4000, 32).unwrap(), &d[4000..4032]);
        let first = w.refills;
        for pos in 4000..4990 {
            assert_eq!(w.get(pos, 4096).unwrap(), &d[pos as usize..], "pos {pos}");
        }
        assert_eq!(w.refills, first, "a refill per request");
    }

    #[test]
    fn misses_near_the_end_zero_at_most_the_bytes_that_are_left() {
        let len = (2 << 20) + 1000;
        let d = data(len);
        let mut new = Win::new(d.as_slice());
        let mut old = OldWin { src: &d, buf: Vec::new(), start: 0, zero_filled: 0 };
        // a PES packet whose length runs past the end of the file, asked for once per packet
        let first = (2u64 << 20) as usize;
        for k in 0..500 {
            let pos = (first + k) as u64;
            assert_eq!(new.get(pos, 2000).unwrap(), old.get(pos, 2000).as_slice());
        }
        assert!(new.zero_filled <= 1000, "zeroed {} bytes, only 1000 are left in the file", new.zero_filled);
        assert!(old.zero_filled > 499 * ((1 << 20) - 1000), "the reference zeroes about a megabyte per miss: {}", old.zero_filled);
    }
}
