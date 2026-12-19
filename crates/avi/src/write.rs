//! AVI writer: AVI 1.0 plus the OpenDML extensions (`indx` super index, `ix##` standard
//! indexes, `RIFF AVIX` segments), so a recording past 1 GB stays readable. Clean-room, from
//! Microsoft's published AVI RIFF file reference and the OpenDML AVI File Format Extensions 1.02;
//! no other AVI implementation was read. [`Writer`] writes chunks as they come and goes back to
//! fill in sizes, counts and indexes in [`Writer::finish`], so the sink must be `Write + Seek`.
//!
//! Layout: `RIFF AVI ` { `LIST hdrl` { `avih`, a `LIST strl` per stream (`strh`, `strf`, `strn`,
//! `indx`), `LIST odml` { `dmlh` } }, `LIST movi` { chunks…, `ix##` per stream }, `idx1` }, then
//! one `RIFF AVIX` { `LIST movi` { chunks…, `ix##` } } for every further gigabyte.

use std::io::{Seek, SeekFrom, Write};

use crate::{BitmapInfo, Error, Result, StreamKind, WaveFormat};

/// A RIFF segment is closed before it passes this size (OpenDML advises 1 GB).
const SEGMENT_LIMIT: u64 = 1 << 30;
/// `indx` super index entries reserved per stream: one per segment, so 256 GB per file.
const MAX_SEGMENTS: usize = 256;
/// Streams in one file: the two-digit stream number of a chunk id is a decimal digit pair, and
/// the reader and other tools disagree about it above 9.
pub const MAX_STREAMS: usize = 10;
/// Bytes of `idx1` and `ix##` entries each chunk adds to its segment.
const INDEX_COST: u64 = 16 + 8;

/// One stream of the file to write.
#[derive(Clone, Debug)]
pub struct StreamConfig {
    pub kind: StreamKind,
    /// `fccHandler` of `strh`.
    pub handler: [u8; 4],
    /// Time base: `rate / scale` units per second.
    pub scale: u32,
    pub rate: u32,
    /// Bytes per sample for fixed-size samples (PCM block align), 0 when chunks vary.
    pub sample_size: u32,
    /// The `strf` payload: a `BITMAPINFOHEADER`, a `WAVEFORMATEX`, or a `DVINFO` (type-1 DV).
    pub format: Vec<u8>,
    /// `strn`.
    pub name: Option<String>,
    /// The last two characters of the chunk id: `dc` (compressed video), `db` (uncompressed
    /// video), `wb` (audio).
    pub suffix: [u8; 2],
}

impl StreamConfig {
    /// A video stream of `fps_num / fps_den` frames per second.
    pub fn video(handler: [u8; 4], fps_num: u32, fps_den: u32, info: &BitmapInfo) -> Self {
        let suffix = if info.is_rgb() { *b"db" } else { *b"dc" };
        Self { kind: StreamKind::Video, handler, scale: fps_den, rate: fps_num, sample_size: 0, format: bitmap_info_bytes(info), name: None, suffix }
    }

    /// An audio stream (`WAVEFORMATEX`); fixed-size samples when `block_align` is not 0.
    pub fn audio(format: &WaveFormat) -> Self {
        Self {
            kind: StreamKind::Audio,
            handler: [0; 4],
            scale: u32::from(format.block_align.max(1)),
            rate: format.avg_bytes_per_sec,
            sample_size: u32::from(format.block_align),
            format: wave_format_bytes(format),
            name: None,
            suffix: *b"wb",
        }
    }

    /// A stream of any other type (`iavs`: type-1 DV, whole DIF frames) with its raw `strf`.
    pub fn other(fcc_type: [u8; 4], handler: [u8; 4], fps_num: u32, fps_den: u32, format: Vec<u8>, suffix: [u8; 2]) -> Self {
        Self { kind: StreamKind::Other(fcc_type), handler, scale: fps_den, rate: fps_num, sample_size: 0, format, name: None, suffix }
    }
}

/// The picture facts of the main header.
#[derive(Clone, Copy, Debug, Default)]
pub struct MainConfig {
    /// Frame period in microseconds.
    pub micro_sec_per_frame: u32,
    pub width: u32,
    pub height: u32,
}

/// A `BITMAPINFOHEADER` (and the bytes after it) for `strf`.
pub fn bitmap_info_bytes(b: &BitmapInfo) -> Vec<u8> {
    let mut v = Vec::with_capacity(40 + b.extra.len());
    v.extend_from_slice(&(40u32).to_le_bytes());
    v.extend_from_slice(&b.width.to_le_bytes());
    v.extend_from_slice(&b.height.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&b.bit_count.to_le_bytes());
    v.extend_from_slice(&b.compression);
    v.extend_from_slice(&b.size_image.to_le_bytes());
    v.extend_from_slice(&[0; 16]);
    v.extend_from_slice(&b.extra);
    v
}

/// A `WAVEFORMATEX` (with its `cbSize` bytes) for `strf`.
pub fn wave_format_bytes(w: &WaveFormat) -> Vec<u8> {
    let mut v = Vec::with_capacity(18 + w.extra.len());
    v.extend_from_slice(&w.format_tag.to_le_bytes());
    v.extend_from_slice(&w.channels.to_le_bytes());
    v.extend_from_slice(&w.sample_rate.to_le_bytes());
    v.extend_from_slice(&w.avg_bytes_per_sec.to_le_bytes());
    v.extend_from_slice(&w.block_align.to_le_bytes());
    v.extend_from_slice(&w.bits_per_sample.to_le_bytes());
    v.extend_from_slice(&u16::try_from(w.extra.len()).unwrap_or(u16::MAX).to_le_bytes());
    v.extend_from_slice(&w.extra[..w.extra.len().min(usize::from(u16::MAX))]);
    v
}

#[derive(Clone, Copy)]
struct Entry {
    /// Offset of the chunk data from the segment start.
    offset: u32,
    size: u32,
    key: bool,
}

struct SuperEntry {
    /// Offset of the `ix##` chunk header.
    at: u64,
    size: u32,
    duration: u32,
}

struct StreamState {
    cfg: StreamConfig,
    id: [u8; 4],
    /// Chunks of the open segment.
    entries: Vec<Entry>,
    supers: Vec<SuperEntry>,
    chunks: u64,
    bytes: u64,
    max_chunk: u32,
    strh_data: u64,
    indx_data: u64,
}

struct Header {
    bytes: Vec<u8>,
    avih_data: u64,
    dmlh_data: u64,
    streams: Vec<(u64, u64)>,
    movi_size_at: u64,
    movi_type_at: u64,
}

pub struct Writer<W: Write + Seek> {
    w: W,
    pos: u64,
    streams: Vec<StreamState>,
    avih_data: u64,
    dmlh_data: u64,
    /// Start of the open RIFF, its `LIST movi` size field and its `movi` type id.
    riff_start: u64,
    movi_size_at: u64,
    movi_type_at: u64,
    segment_limit: u64,
    segment_cost: u64,
    segments: u32,
    /// `idx1` entries of the first segment: id, flags, offset from `movi`, size.
    idx1: Vec<([u8; 4], u32, u32, u32)>,
}

fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

fn invalid(m: &str) -> Error {
    Error::Invalid(m.to_string())
}

fn put_chunk(buf: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) -> u64 {
    buf.extend_from_slice(id);
    buf.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
    let at = buf.len() as u64;
    buf.extend_from_slice(data);
    if data.len() % 2 == 1 {
        buf.push(0);
    }
    at
}

/// Opens a `LIST`: returns the position of its size field.
fn begin_list(buf: &mut Vec<u8>, kind: &[u8; 4]) -> usize {
    buf.extend_from_slice(b"LIST");
    let at = buf.len();
    buf.extend_from_slice(&[0; 4]);
    buf.extend_from_slice(kind);
    at
}

fn end_list(buf: &mut [u8], size_at: usize) {
    let size = u32::try_from(buf.len().saturating_sub(size_at + 4)).unwrap_or(u32::MAX);
    if let Some(b) = buf.get_mut(size_at..size_at + 4) {
        b.copy_from_slice(&size.to_le_bytes());
    }
}

fn build_header(main: &MainConfig, streams: &[StreamState]) -> Header {
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(b"AVI ");
    let hdrl = begin_list(&mut b, b"hdrl");
    let mut avih = vec![0u8; 56];
    avih[0..4].copy_from_slice(&main.micro_sec_per_frame.to_le_bytes());
    // AVIF_HASINDEX | AVIF_ISINTERLEAVED
    avih[12..16].copy_from_slice(&0x110u32.to_le_bytes());
    avih[24..28].copy_from_slice(&(streams.len() as u32).to_le_bytes());
    avih[32..36].copy_from_slice(&main.width.to_le_bytes());
    avih[36..40].copy_from_slice(&main.height.to_le_bytes());
    let avih_data = put_chunk(&mut b, b"avih", &avih);
    let mut at = Vec::new();
    for s in streams {
        let strl = begin_list(&mut b, b"strl");
        let mut strh = vec![0u8; 56];
        let fcc_type = match s.cfg.kind {
            StreamKind::Video => *b"vids",
            StreamKind::Audio => *b"auds",
            StreamKind::Other(t) => t,
        };
        strh[0..4].copy_from_slice(&fcc_type);
        strh[4..8].copy_from_slice(&s.cfg.handler);
        strh[20..24].copy_from_slice(&s.cfg.scale.to_le_bytes());
        strh[24..28].copy_from_slice(&s.cfg.rate.to_le_bytes());
        strh[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        strh[44..48].copy_from_slice(&s.cfg.sample_size.to_le_bytes());
        let strh_data = put_chunk(&mut b, b"strh", &strh);
        put_chunk(&mut b, b"strf", &s.cfg.format);
        if let Some(n) = &s.cfg.name {
            let mut z = n.as_bytes().to_vec();
            z.push(0);
            put_chunk(&mut b, b"strn", &z);
        }
        // reserved super index: its header and entries are filled in by `finish`
        let indx_data = put_chunk(&mut b, b"indx", &vec![0u8; 24 + 16 * MAX_SEGMENTS]);
        end_list(&mut b, strl);
        at.push((strh_data, indx_data));
    }
    let odml = begin_list(&mut b, b"odml");
    let dmlh_data = put_chunk(&mut b, b"dmlh", &[0u8; 248]);
    end_list(&mut b, odml);
    end_list(&mut b, hdrl);
    let movi_size_at = begin_list(&mut b, b"movi");
    Header { avih_data, dmlh_data, streams: at, movi_size_at: movi_size_at as u64, movi_type_at: movi_size_at as u64 + 4, bytes: b }
}

impl<W: Write + Seek> Writer<W> {
    /// Starts a file: writes the headers; the chunks follow through [`Writer::write_chunk`].
    pub fn new(mut w: W, main: MainConfig, configs: Vec<StreamConfig>) -> Result<Self> {
        if configs.is_empty() || configs.len() > MAX_STREAMS {
            return Err(invalid("an AVI file needs 1 to 10 streams"));
        }
        let mut streams = Vec::new();
        for (i, cfg) in configs.into_iter().enumerate() {
            if cfg.scale == 0 || cfg.rate == 0 {
                return Err(invalid("a stream's time base must not be zero"));
            }
            let id = [b'0', b'0' + i as u8, cfg.suffix[0], cfg.suffix[1]];
            streams.push(StreamState { cfg, id, entries: Vec::new(), supers: Vec::new(), chunks: 0, bytes: 0, max_chunk: 0, strh_data: 0, indx_data: 0 });
        }
        let h = build_header(&main, &streams);
        for (s, (strh, indx)) in streams.iter_mut().zip(&h.streams) {
            s.strh_data = *strh;
            s.indx_data = *indx;
        }
        w.write_all(&h.bytes).map_err(io)?;
        let pos = h.bytes.len() as u64;
        Ok(Self {
            w,
            pos,
            streams,
            avih_data: h.avih_data,
            dmlh_data: h.dmlh_data,
            riff_start: 0,
            movi_size_at: h.movi_size_at,
            movi_type_at: h.movi_type_at,
            segment_limit: SEGMENT_LIMIT,
            segment_cost: 0,
            segments: 1,
            idx1: Vec::new(),
        })
    }

    /// A smaller segment size, to test the `AVIX` extensions without writing a gigabyte.
    #[cfg(test)]
    pub(crate) fn set_segment_limit(&mut self, limit: u64) {
        self.segment_limit = limit;
    }

    fn put(&mut self, data: &[u8]) -> Result<()> {
        self.w.write_all(data).map_err(io)?;
        self.pos += data.len() as u64;
        Ok(())
    }

    fn patch(&mut self, at: u64, data: &[u8]) -> Result<()> {
        self.w.seek(SeekFrom::Start(at)).map_err(io)?;
        self.w.write_all(data).map_err(io)?;
        self.w.seek(SeekFrom::Start(self.pos)).map_err(io)?;
        Ok(())
    }

    /// Closes the open segment: the `ix##` indexes inside `movi`, the sizes, and in the first
    /// segment the `idx1`.
    fn close_segment(&mut self) -> Result<()> {
        for i in 0..self.streams.len() {
            if self.streams[i].entries.is_empty() {
                continue;
            }
            let mut ix = Vec::new();
            let s = &self.streams[i];
            ix.extend_from_slice(&2u16.to_le_bytes());
            ix.push(0);
            ix.push(1);
            ix.extend_from_slice(&(s.entries.len() as u32).to_le_bytes());
            ix.extend_from_slice(&s.id);
            ix.extend_from_slice(&self.riff_start.to_le_bytes());
            ix.extend_from_slice(&[0; 4]);
            for e in &s.entries {
                ix.extend_from_slice(&e.offset.to_le_bytes());
                ix.extend_from_slice(&(e.size | if e.key { 0 } else { 0x8000_0000 }).to_le_bytes());
            }
            let id = [b'i', b'x', s.id[0], s.id[1]];
            let at = self.pos;
            let mut chunk = Vec::new();
            put_chunk(&mut chunk, &id, &ix);
            let size = u32::try_from(ix.len()).map_err(|_| invalid("index too large"))?;
            let duration = u32::try_from(s.entries.len()).unwrap_or(u32::MAX);
            self.put(&chunk)?;
            let s = &mut self.streams[i];
            if s.supers.len() >= MAX_SEGMENTS {
                return Err(invalid("file past 256 GB"));
            }
            s.supers.push(SuperEntry { at, size: size + 8, duration });
            s.entries.clear();
        }
        let movi_size = u32::try_from(self.pos - (self.movi_size_at + 4)).map_err(|_| invalid("segment too large"))?;
        self.patch(self.movi_size_at, &movi_size.to_le_bytes())?;
        if self.segments == 1 {
            let mut idx = Vec::with_capacity(self.idx1.len() * 16);
            for (id, flags, off, size) in &self.idx1 {
                idx.extend_from_slice(id);
                idx.extend_from_slice(&flags.to_le_bytes());
                idx.extend_from_slice(&off.to_le_bytes());
                idx.extend_from_slice(&size.to_le_bytes());
            }
            let mut chunk = Vec::new();
            put_chunk(&mut chunk, b"idx1", &idx);
            self.put(&chunk)?;
        }
        let riff_size = u32::try_from(self.pos - self.riff_start - 8).map_err(|_| invalid("segment too large"))?;
        self.patch(self.riff_start + 4, &riff_size.to_le_bytes())
    }

    fn open_segment(&mut self) -> Result<()> {
        self.riff_start = self.pos;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(b"AVIX");
        let movi = begin_list(&mut b, b"movi");
        self.movi_size_at = self.pos + movi as u64;
        self.movi_type_at = self.movi_size_at + 4;
        self.put(&b)?;
        self.segment_cost = 0;
        self.segments += 1;
        Ok(())
    }

    /// Appends a chunk to stream `stream`; `key` marks a key frame (always true for audio).
    pub fn write_chunk(&mut self, stream: usize, data: &[u8], key: bool) -> Result<()> {
        let size = u32::try_from(data.len()).ok().filter(|&n| n < 0x8000_0000).ok_or_else(|| invalid("chunk of 2 GB or more"))?;
        let padded = u64::from(size) + u64::from(size % 2) + 8;
        let id = self.streams.get(stream).ok_or_else(|| invalid("no such stream"))?.id;
        let fixed = 8 + self.streams.len() as u64 * 64 + 4096;
        if padded + fixed >= self.segment_limit {
            return Err(invalid("chunk larger than a segment"));
        }
        let used = self.pos - self.riff_start;
        let has_data = self.streams.iter().any(|s| !s.entries.is_empty());
        if has_data && used + self.segment_cost + padded + fixed > self.segment_limit {
            self.close_segment()?;
            self.open_segment()?;
        }
        let at = self.pos;
        let mut head = Vec::with_capacity(8);
        head.extend_from_slice(&id);
        head.extend_from_slice(&size.to_le_bytes());
        self.put(&head)?;
        self.put(data)?;
        if size % 2 == 1 {
            self.put(&[0])?;
        }
        self.segment_cost += INDEX_COST;
        let first = self.segments == 1;
        let entry = Entry { offset: u32::try_from(at + 8 - self.riff_start).map_err(|_| invalid("segment too large"))?, size, key };
        if first {
            let off = u32::try_from(at - self.movi_type_at).map_err(|_| invalid("segment too large"))?;
            self.idx1.push((id, if key { 0x10 } else { 0 }, off, size));
        }
        let s = &mut self.streams[stream];
        s.entries.push(entry);
        s.chunks += 1;
        s.bytes += u64::from(size);
        s.max_chunk = s.max_chunk.max(size);
        Ok(())
    }

    /// Finishes the file: the last segment, the super indexes and the counts. Returns the sink.
    pub fn finish(mut self) -> Result<W> {
        self.close_segment()?;
        let end = self.pos;
        let mut frames = 0u32;
        let mut max_buffer = 0u32;
        for i in 0..self.streams.len() {
            let s = &self.streams[i];
            let length = if s.cfg.sample_size > 0 { s.bytes / u64::from(s.cfg.sample_size) } else { s.chunks };
            let length = u32::try_from(length).unwrap_or(u32::MAX);
            if frames == 0 && s.cfg.kind != StreamKind::Audio {
                frames = u32::try_from(s.chunks).unwrap_or(u32::MAX);
            }
            max_buffer = max_buffer.max(s.max_chunk);
            let (strh, indx) = (s.strh_data, s.indx_data);
            let mut sup = Vec::with_capacity(24 + 16 * s.supers.len());
            sup.extend_from_slice(&4u16.to_le_bytes());
            sup.push(0);
            sup.push(0);
            sup.extend_from_slice(&(s.supers.len() as u32).to_le_bytes());
            sup.extend_from_slice(&s.id);
            sup.extend_from_slice(&[0; 12]);
            for e in &s.supers {
                sup.extend_from_slice(&e.at.to_le_bytes());
                sup.extend_from_slice(&e.size.to_le_bytes());
                sup.extend_from_slice(&e.duration.to_le_bytes());
            }
            let max = s.max_chunk;
            self.patch(strh + 32, &length.to_le_bytes())?;
            self.patch(strh + 36, &max.to_le_bytes())?;
            self.patch(indx, &sup)?;
        }
        self.patch(self.avih_data + 4, &max_buffer.to_le_bytes())?;
        self.patch(self.avih_data + 16, &frames.to_le_bytes())?;
        self.patch(self.avih_data + 28, &max_buffer.to_le_bytes())?;
        self.patch(self.dmlh_data, &frames.to_le_bytes())?;
        self.w.seek(SeekFrom::Start(end)).map_err(io)?;
        self.w.flush().map_err(io)?;
        Ok(self.w)
    }
}
