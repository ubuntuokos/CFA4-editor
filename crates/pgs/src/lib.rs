//! PGS (Presentation Graphic Stream) decoder, the bitmap subtitles of Blu-ray (`.sup`, Matroska
//! `S_HDMV/PGS`, MPEG-TS stream type 0x90).
//!
//! Written from the public format description (segment layout, run-length code and YCrCb palettes
//! as documented for `.sup` files); no third-party code. A stream is a series of *display sets*:
//! a presentation composition segment (PCS, 0x16), window definition (WDS, 0x17), palette
//! definition (PDS, 0x14), object definition (ODS, 0x15, possibly split over several segments)
//! and an end segment (END, 0x80). Timestamps are 90 kHz.
//!
//! - [`Decoder::feed_sup`] reads a `.sup` byte stream (`PG`, PTS, DTS, type, size, payload).
//! - [`Decoder::feed_block`] reads one Matroska block (segments without the `PG` header; the
//!   time comes from the block).
//! - Output is a list of [`Event`]s: [`Event::Show`] with RGBA bitmaps, or [`Event::Clear`].
//!   [`cues`] pairs them into start/end cues.
//!
//! Hostile input never panics: damaged segments are skipped and counted
//! ([`Decoder::damaged_segments`]); sizes are bounded.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::collections::BTreeMap;

/// Ticks of `cfa4_time::Tick` (254 016 000 000 per second) in one 90 kHz PGS clock period.
pub const TICKS_PER_90KHZ: i64 = 2_822_400;

/// A 90 kHz PGS timestamp as exact `Tick` units.
pub fn pts_to_ticks(pts_90khz: u64) -> i64 {
    i64::try_from(pts_90khz).unwrap_or(i64::MAX).saturating_mul(TICKS_PER_90KHZ)
}

const SEG_PDS: u8 = 0x14;
const SEG_ODS: u8 = 0x15;
const SEG_PCS: u8 = 0x16;
const SEG_WDS: u8 = 0x17;
const SEG_END: u8 = 0x80;

/// Largest object edge and pixel count accepted.
const MAX_EDGE: usize = 4096;
const MAX_PIXELS: usize = 4096 * 2304;
const MAX_OBJECTS: usize = 64;
const MAX_COMP_OBJECTS: usize = 2;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("PGS segment truncated")]
    Truncated,
    #[error("PGS object has an invalid size")]
    BadSize,
    #[error("PGS object run-length data is empty or damaged")]
    BadRle,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Composition state of a display set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionState {
    Normal,
    AcquisitionPoint,
    EpochStart,
}

/// One rendered bitmap of a subtitle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    /// Straight (non-premultiplied) RGBA, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    /// The "forced" flag (forced narrative subtitle).
    pub forced: bool,
}

/// A subtitle to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    pub pts_90khz: u64,
    /// Video size the coordinates refer to.
    pub screen_width: u16,
    pub screen_height: u16,
    pub state: CompositionState,
    pub bitmaps: Vec<Bitmap>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Show(Subtitle),
    /// Remove the subtitle on screen at this time.
    Clear {
        pts_90khz: u64,
    },
}

/// A subtitle with its display interval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub start_90khz: u64,
    /// `None` when the stream ends while the subtitle is still up.
    pub end_90khz: Option<u64>,
    pub subtitle: Subtitle,
}

#[derive(Clone, Copy, Debug)]
struct CompObject {
    id: u16,
    crop: Option<(u16, u16, u16, u16)>,
    x: u16,
    y: u16,
    forced: bool,
}

#[derive(Clone, Debug)]
struct Pcs {
    pts: u64,
    width: u16,
    height: u16,
    state: CompositionState,
    palette_update: bool,
    palette_id: u8,
    objects: Vec<CompObject>,
}

#[derive(Default, Debug)]
struct Object {
    width: usize,
    height: usize,
    /// Palette indexes, `width * height`; empty while incomplete.
    pixels: Vec<u8>,
    /// ODS data being collected: (expected total bytes, bytes so far).
    pending: Option<(usize, usize, usize, Vec<u8>)>,
}

/// Window rectangles are kept for information only (the bitmaps already carry their position).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: u8,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// Streaming PGS decoder.
#[derive(Default, Debug)]
pub struct Decoder {
    palettes: BTreeMap<u8, Vec<[u8; 4]>>,
    objects: BTreeMap<u16, Object>,
    windows: Vec<Window>,
    pcs: Option<Pcs>,
    damaged: usize,
}

fn be16(d: &[u8], at: usize) -> Result<u16> {
    d.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or(Error::Truncated)
}

fn byte(d: &[u8], at: usize) -> Result<u8> {
    d.get(at).copied().ok_or(Error::Truncated)
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Segments skipped so far because they were damaged.
    pub fn damaged_segments(&self) -> usize {
        self.damaged
    }

    /// Window definitions of the current display set.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// Feed a `.sup` stream. Bytes before a `PG` magic are skipped (resync).
    pub fn feed_sup(&mut self, data: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        let mut pos = 0usize;
        while pos + 13 <= data.len() {
            if data.get(pos..pos + 2) != Some(b"PG") {
                pos += 1;
                continue;
            }
            let pts = data.get(pos + 2..pos + 6).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
            let kind = data[pos + 10];
            let size = usize::from(u16::from_be_bytes([data[pos + 11], data[pos + 12]]));
            let Some(payload) = data.get(pos + 13..pos + 13 + size) else {
                self.damaged += 1;
                break;
            };
            events.extend(self.push_segment(u64::from(pts), kind, payload));
            pos += 13 + size;
        }
        events
    }

    /// Feed one Matroska block: segments of `type, u16 size, payload`.
    pub fn feed_block(&mut self, pts_90khz: u64, data: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        let mut pos = 0usize;
        while pos + 3 <= data.len() {
            let kind = data[pos];
            let size = usize::from(u16::from_be_bytes([data[pos + 1], data[pos + 2]]));
            let Some(payload) = data.get(pos + 3..pos + 3 + size) else {
                self.damaged += 1;
                break;
            };
            events.extend(self.push_segment(pts_90khz, kind, payload));
            pos += 3 + size;
        }
        events
    }

    /// Feed one segment; a damaged one is counted and skipped.
    pub fn push_segment(&mut self, pts: u64, kind: u8, payload: &[u8]) -> Option<Event> {
        let r = match kind {
            SEG_PCS => self.pcs_segment(pts, payload).map(|()| None),
            SEG_WDS => self.wds_segment(payload).map(|()| None),
            SEG_PDS => self.pds_segment(payload).map(|()| None),
            SEG_ODS => self.ods_segment(payload).map(|()| None),
            SEG_END => Ok(self.end_segment()),
            _ => Ok(None),
        };
        match r {
            Ok(e) => e,
            Err(_) => {
                self.damaged += 1;
                None
            }
        }
    }

    fn pcs_segment(&mut self, pts: u64, d: &[u8]) -> Result<()> {
        let width = be16(d, 0)?;
        let height = be16(d, 2)?;
        let state = match byte(d, 7)? {
            0x80 => CompositionState::EpochStart,
            0x40 => CompositionState::AcquisitionPoint,
            _ => CompositionState::Normal,
        };
        let palette_update = byte(d, 8)? & 0x80 != 0;
        let palette_id = byte(d, 9)?;
        let n = usize::from(byte(d, 10)?);
        let mut objects = Vec::new();
        let mut at = 11;
        for _ in 0..n.min(MAX_COMP_OBJECTS) {
            let id = be16(d, at)?;
            let flags = byte(d, at + 3)?;
            let x = be16(d, at + 4)?;
            let y = be16(d, at + 6)?;
            at += 8;
            let crop = if flags & 0x80 != 0 {
                let c = (be16(d, at)?, be16(d, at + 2)?, be16(d, at + 4)?, be16(d, at + 6)?);
                at += 8;
                Some(c)
            } else {
                None
            };
            // 0x40 = forced, 0x80 = cropped (as in the public .sup notes)
            objects.push(CompObject { id, crop, x, y, forced: flags & 0x40 != 0 });
        }
        if state == CompositionState::EpochStart {
            self.palettes.clear();
            self.objects.clear();
        }
        self.windows.clear();
        self.pcs = Some(Pcs { pts, width, height, state, palette_update, palette_id, objects });
        Ok(())
    }

    fn wds_segment(&mut self, d: &[u8]) -> Result<()> {
        let n = usize::from(byte(d, 0)?);
        let mut windows = Vec::new();
        for i in 0..n.min(16) {
            let at = 1 + i * 9;
            windows.push(Window { id: byte(d, at)?, x: be16(d, at + 1)?, y: be16(d, at + 3)?, width: be16(d, at + 5)?, height: be16(d, at + 7)? });
        }
        self.windows = windows;
        Ok(())
    }

    fn pds_segment(&mut self, d: &[u8]) -> Result<()> {
        let id = byte(d, 0)?;
        let _version = byte(d, 1)?;
        let pal = self.palettes.entry(id).or_insert_with(|| vec![[0, 128, 128, 0]; 256]);
        let mut at = 2;
        while at + 5 <= d.len() {
            let idx = usize::from(d[at]);
            if let Some(slot) = pal.get_mut(idx) {
                *slot = [d[at + 1], d[at + 2], d[at + 3], d[at + 4]];
            }
            at += 5;
        }
        if at != d.len() {
            return Err(Error::Truncated);
        }
        Ok(())
    }

    fn ods_segment(&mut self, d: &[u8]) -> Result<()> {
        let id = be16(d, 0)?;
        let seq = byte(d, 3)?;
        let body = d.get(4..).ok_or(Error::Truncated)?;
        if seq & 0x80 != 0 {
            if self.objects.len() >= MAX_OBJECTS && !self.objects.contains_key(&id) {
                return Err(Error::BadSize);
            }
            let total = body.get(..3).map(|b| usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2])).ok_or(Error::Truncated)?;
            let w = usize::from(be16(body, 3)?);
            let h = usize::from(be16(body, 5)?);
            if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || w * h > MAX_PIXELS || total < 4 {
                self.objects.remove(&id);
                return Err(Error::BadSize);
            }
            let obj = Object { width: w, height: h, pixels: Vec::new(), pending: Some((total - 4, w, h, body.get(7..).unwrap_or(&[]).to_vec())) };
            self.objects.insert(id, obj);
        } else if let Some(obj) = self.objects.get_mut(&id) {
            if let Some((_, _, _, buf)) = obj.pending.as_mut() {
                if buf.len() + body.len() > MAX_PIXELS * 2 {
                    obj.pending = None;
                    return Err(Error::BadSize);
                }
                buf.extend_from_slice(body);
            }
        } else {
            return Err(Error::BadSize);
        }
        if seq & 0x40 != 0
            && let Some(obj) = self.objects.get_mut(&id)
            && let Some((_expected, w, h, buf)) = obj.pending.take()
        {
            obj.pixels = decode_rle(&buf, w, h)?;
        }
        Ok(())
    }

    fn end_segment(&mut self) -> Option<Event> {
        let pcs = self.pcs.take()?;
        if pcs.objects.is_empty() {
            return Some(Event::Clear { pts_90khz: pcs.pts });
        }
        let pal = self.palettes.get(&pcs.palette_id);
        let hd = pcs.height >= 720;
        let mut bitmaps = Vec::new();
        for co in &pcs.objects {
            let Some(obj) = self.objects.get(&co.id) else { continue };
            if obj.pixels.is_empty() {
                continue;
            }
            bitmaps.push(render(obj, co, pal, hd));
        }
        let _ = pcs.palette_update;
        if bitmaps.is_empty() {
            return None;
        }
        Some(Event::Show(Subtitle { pts_90khz: pcs.pts, screen_width: pcs.width, screen_height: pcs.height, state: pcs.state, bitmaps }))
    }
}

fn render(obj: &Object, co: &CompObject, pal: Option<&Vec<[u8; 4]>>, hd: bool) -> Bitmap {
    let (cx, cy, cw, ch) = match co.crop {
        Some((cx, cy, cw, ch)) => {
            let cx = usize::from(cx).min(obj.width);
            let cy = usize::from(cy).min(obj.height);
            (cx, cy, usize::from(cw).min(obj.width - cx), usize::from(ch).min(obj.height - cy))
        }
        None => (0, 0, obj.width, obj.height),
    };
    let mut rgba = Vec::with_capacity(cw * ch * 4);
    for y in cy..cy + ch {
        for x in cx..cx + cw {
            let idx = obj.pixels.get(y * obj.width + x).copied().unwrap_or(0);
            let ycrcb = pal.and_then(|p| p.get(usize::from(idx))).copied().unwrap_or([0, 128, 128, 0]);
            rgba.extend_from_slice(&ycrcb_to_rgba(ycrcb, hd));
        }
    }
    Bitmap { x: co.x.saturating_add(cx as u16), y: co.y.saturating_add(cy as u16), width: cw as u16, height: ch as u16, rgba, forced: co.forced }
}

/// Limited-range YCrCb (BT.709 for HD, BT.601 otherwise) to straight RGBA.
fn ycrcb_to_rgba([y, cr, cb, a]: [u8; 4], hd: bool) -> [u8; 4] {
    let (kr, kb) = if hd { (0.2126f32, 0.0722f32) } else { (0.299, 0.114) };
    let kg = 1.0 - kr - kb;
    let yy = (f32::from(y) - 16.0) * (255.0 / 219.0);
    let pb = (f32::from(cb) - 128.0) * (255.0 / 224.0);
    let pr = (f32::from(cr) - 128.0) * (255.0 / 224.0);
    let r = yy + 2.0 * (1.0 - kr) * pr;
    let b = yy + 2.0 * (1.0 - kb) * pb;
    let g = (yy - kr * r - kb * b) / kg;
    let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    [c(r), c(g), c(b), a]
}

/// Decode the PGS run-length code into palette indexes (`w * h`, missing data is index 0).
pub fn decode_rle(data: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    if data.is_empty() || w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE {
        return Err(Error::BadRle);
    }
    let mut out = vec![0u8; w * h];
    let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
    while i < data.len() && y < h {
        let b = data[i];
        i += 1;
        if b != 0 {
            put(&mut out, w, &mut x, y, 1, b);
            continue;
        }
        let Some(&c) = data.get(i) else { break };
        i += 1;
        if c == 0 {
            x = 0;
            y += 1;
            continue;
        }
        let long = c & 0x40 != 0;
        let colour = c & 0x80 != 0;
        let mut len = usize::from(c & 0x3F);
        if long {
            let Some(&l) = data.get(i) else { break };
            i += 1;
            len = len << 8 | usize::from(l);
        }
        let mut col = 0;
        if colour {
            let Some(&v) = data.get(i) else { break };
            i += 1;
            col = v;
        }
        put(&mut out, w, &mut x, y, len, col);
    }
    Ok(out)
}

fn put(out: &mut [u8], w: usize, x: &mut usize, y: usize, len: usize, col: u8) {
    let end = (*x + len).min(w);
    if let Some(row) = out.get_mut(y * w + *x..y * w + end) {
        row.fill(col);
    }
    *x += len;
}

/// Pair events into cues: a cue ends at the next show or clear event.
pub fn cues(events: &[Event]) -> Vec<Cue> {
    let mut out: Vec<Cue> = Vec::new();
    for e in events {
        let t = match e {
            Event::Show(s) => s.pts_90khz,
            Event::Clear { pts_90khz } => *pts_90khz,
        };
        if let Some(last) = out.last_mut()
            && last.end_90khz.is_none()
        {
            last.end_90khz = Some(t.max(last.start_90khz));
        }
        if let Event::Show(s) = e {
            out.push(Cue { start_90khz: s.pts_90khz, end_90khz: None, subtitle: s.clone() });
        }
    }
    out
}

/// Parse a whole `.sup` file into cues.
pub fn parse_sup(data: &[u8]) -> Vec<Cue> {
    cues(&Decoder::new().feed_sup(data))
}

#[cfg(test)]
mod tests;
