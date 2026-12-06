//! DVB subtitle decoder (ETSI EN 300 743), `S_DVBSUB` in Matroska and the DVB subtitle PES of an
//! MPEG-TS.
//!
//! [`Decoder::decode`] takes the payload of one subtitle PES packet (or Matroska block): optional
//! `0x20 0x00` header, then segments `0x0F, type, page_id, length, data…`. When a display set
//! completes (end-of-display-set segment) it returns a [`Subtitle`]: the regions of the page as
//! straight (non-premultiplied) RGBA bitmaps. A subtitle without rectangles erases the screen.
//! Timing is the caller's: the subtitle is shown from the packet's PTS for `timeout_s` seconds
//! or until the next one.
//!
//! The colour conversion (limited-range BT.601), the default CLUTs and the pixel-code string
//! decoders follow EN 300 743 and FFmpeg's `dvbsubdec.c` (LGPL-2.1-or-later), which is also the
//! test oracle. Not decoded: text objects (character-coded), alternative CLUTs (0x16), disparity
//! signalling (3D); they are skipped, never an error.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::collections::BTreeMap;

/// Largest region edge we allocate (DVB subtitles are at most 1920 x 1080 in practice).
const MAX_EDGE: usize = 4096;
/// Largest total pixel count over all regions of a page.
const MAX_PIXELS: usize = 16 * 1024 * 1024;
/// Most regions kept at once.
const MAX_REGIONS: usize = 64;
/// Most objects listed by one region.
const MAX_OBJECTS: usize = 256;

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a DVB subtitle packet")]
    NotSubtitle,
}

pub type Result<T> = std::result::Result<T, Error>;

/// One region of the page as an RGBA bitmap (`w * h * 4` bytes, straight alpha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// The display the subtitle is laid out for (display definition segment; 720 x 576 by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    /// `x_min, x_max, y_min, y_max` of the display window, when the stream sets one.
    pub window: Option<[u32; 4]>,
}

impl Default for Display {
    fn default() -> Self {
        Self { width: 720, height: 576, window: None }
    }
}

/// A completed display set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitle {
    pub rects: Vec<Rect>,
    pub display: Display,
    /// `page_time_out`: seconds after which the page is to be erased.
    pub timeout_s: u8,
}

/// One entry of a subtitling descriptor (tag 0x59): the pages of one subtitle stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptorEntry {
    pub language: [u8; 3],
    pub subtitling_type: u8,
    pub composition_page_id: u16,
    pub ancillary_page_id: u16,
}

/// Parse the body of a subtitling descriptor (without tag and length): 8 bytes per stream.
pub fn parse_subtitling_descriptor(body: &[u8]) -> Vec<DescriptorEntry> {
    body.chunks_exact(8)
        .map(|c| DescriptorEntry {
            language: [c[0], c[1], c[2]],
            subtitling_type: c[3],
            composition_page_id: u16::from_be_bytes([c[4], c[5]]),
            ancillary_page_id: u16::from_be_bytes([c[6], c[7]]),
        })
        .collect()
}

#[derive(Clone)]
struct Clut {
    version: u8,
    c2: [u32; 4],
    c4: [u32; 16],
    c8: [u32; 256],
}

impl Clut {
    fn default_table(version: u8) -> Self {
        let mut c2 = [0u32; 4];
        c2[0] = 0x0000_0000;
        c2[1] = 0xFFFF_FFFF;
        c2[2] = 0xFF00_0000;
        c2[3] = 0xFF7F_7F7F;
        let mut c4 = [0u32; 16];
        for (i, e) in c4.iter_mut().enumerate() {
            let lvl = if i < 8 { 255 } else { 127 };
            let (r, g, b) = (if i & 1 != 0 { lvl } else { 0 }, if i & 2 != 0 { lvl } else { 0 }, if i & 4 != 0 { lvl } else { 0 });
            let a = if i == 0 { 0 } else { 255 };
            *e = argb(a, r, g, b);
        }
        let mut c8 = [0u32; 256];
        for (i, e) in c8.iter_mut().enumerate() {
            let bit = |m: usize, v: u32| if i & m != 0 { v } else { 0 };
            let (r, g, b, a);
            if i < 8 {
                r = bit(1, 255);
                g = bit(2, 255);
                b = bit(4, 255);
                a = 63;
            } else {
                match i & 0x88 {
                    0x00 => {
                        r = bit(1, 85) + bit(0x10, 170);
                        g = bit(2, 85) + bit(0x20, 170);
                        b = bit(4, 85) + bit(0x40, 170);
                        a = 255;
                    }
                    0x08 => {
                        r = bit(1, 85) + bit(0x10, 170);
                        g = bit(2, 85) + bit(0x20, 170);
                        b = bit(4, 85) + bit(0x40, 170);
                        a = 127;
                    }
                    0x80 => {
                        r = 127 + bit(1, 43) + bit(0x10, 85);
                        g = 127 + bit(2, 43) + bit(0x20, 85);
                        b = 127 + bit(4, 43) + bit(0x40, 85);
                        a = 255;
                    }
                    _ => {
                        r = bit(1, 43) + bit(0x10, 85);
                        g = bit(2, 43) + bit(0x20, 85);
                        b = bit(4, 43) + bit(0x40, 85);
                        a = 255;
                    }
                }
            }
            *e = argb(a, r, g, b);
        }
        Self { version, c2, c4, c8 }
    }
}

fn argb(a: u32, r: u32, g: u32, b: u32) -> u32 {
    a << 24 | r.min(255) << 16 | g.min(255) << 8 | b.min(255)
}

/// FFmpeg's `YUV_TO_RGB*_CCIR`: limited-range BT.601.
fn yuv_to_argb(y: i32, cb: i32, cr: i32, alpha: u32) -> u32 {
    const SCALE: i32 = 10;
    let fix = |x: f64| (x * f64::from(1 << SCALE) + 0.5) as i32;
    let (cb, cr) = (cb - 128, cr - 128);
    let half = 1 << (SCALE - 1);
    let r_add = fix(1.402 * 255.0 / 224.0) * cr + half;
    let g_add = -fix(0.34414 * 255.0 / 224.0) * cb - fix(0.71414 * 255.0 / 224.0) * cr + half;
    let b_add = fix(1.772 * 255.0 / 224.0) * cb + half;
    let yy = (y - 16) * fix(255.0 / 219.0);
    let c = |v: i32| (v >> SCALE).clamp(0, 255) as u32;
    argb(alpha, c(yy + r_add), c(yy + g_add), c(yy + b_add))
}

struct Region {
    version: u8,
    width: usize,
    height: usize,
    depth: u8,
    clut_id: u8,
    pixels: Vec<u8>,
    objects: Vec<ObjectRef>,
}

#[derive(Clone, Copy)]
struct ObjectRef {
    id: u16,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy)]
struct PageRegion {
    id: u8,
    x: i32,
    y: i32,
}

/// DVB subtitle decoder state (one subtitle stream).
pub struct Decoder {
    composition_id: Option<u16>,
    ancillary_id: Option<u16>,
    display: Display,
    page_version: Option<u8>,
    timeout: u8,
    page_regions: Vec<PageRegion>,
    regions: BTreeMap<u8, Region>,
    cluts: BTreeMap<u8, Clut>,
    /// A page composition was seen since the last end-of-display-set.
    have_page: bool,
    map2to4: [u8; 4],
    map2to8: [u8; 4],
    map4to8: [u8; 16],
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Self {
        Self { d, pos: 0 }
    }
    fn left(&self) -> usize {
        (self.d.len() * 8).saturating_sub(self.pos)
    }
    fn get(&mut self, n: usize) -> Option<u32> {
        if self.left() < n {
            return None;
        }
        let mut v = 0u32;
        for _ in 0..n {
            let b = self.d[self.pos >> 3] >> (7 - (self.pos & 7)) & 1;
            v = v << 1 | u32::from(b);
            self.pos += 1;
        }
        Some(v)
    }
    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }
}

impl Default for Decoder {
    fn default() -> Self {
        Self::accept_all()
    }
}

impl Decoder {
    /// A decoder that takes every page. Use [`Decoder::new`] with the descriptor / `CodecPrivate`
    /// ids where known.
    pub fn accept_all() -> Self {
        Self {
            composition_id: None,
            ancillary_id: None,
            display: Display::default(),
            page_version: None,
            timeout: 0,
            page_regions: Vec::new(),
            regions: BTreeMap::new(),
            cluts: BTreeMap::new(),
            have_page: false,
            map2to4: [0x0, 0x7, 0x8, 0xF],
            map2to8: [0x00, 0x77, 0x88, 0xFF],
            map4to8: [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF],
        }
    }

    /// `extradata`: Matroska `CodecPrivate` of `S_DVBSUB`, 4 bytes: composition page id and
    /// ancillary page id (big endian). Shorter or empty: take all pages.
    pub fn new(extradata: &[u8]) -> Self {
        let mut d = Self::accept_all();
        if extradata.len() >= 4 {
            d.composition_id = Some(u16::from_be_bytes([extradata[0], extradata[1]]));
            d.ancillary_id = Some(u16::from_be_bytes([extradata[2], extradata[3]]));
        }
        d
    }

    pub fn with_pages(composition: u16, ancillary: u16) -> Self {
        let mut d = Self::accept_all();
        d.composition_id = Some(composition);
        d.ancillary_id = Some(ancillary);
        d
    }

    /// Decode one packet. `Ok(None)`: the display set is not complete (or nothing for us).
    /// Broken segments are skipped; only a packet that is not subtitle data is an error.
    pub fn decode(&mut self, mut data: &[u8]) -> Result<Option<Subtitle>> {
        if data.len() >= 3 && data[0] == 0x20 && data[1] == 0x00 && data[2] == 0x0F {
            data = &data[2..];
        }
        if data.first() != Some(&0x0F) {
            return Err(Error::NotSubtitle);
        }
        let mut out = None;
        let mut pos = 0;
        while pos + 6 <= data.len() && data[pos] == 0x0F {
            let kind = data[pos + 1];
            let page = u16::from_be_bytes([data[pos + 2], data[pos + 3]]);
            let len = usize::from(u16::from_be_bytes([data[pos + 4], data[pos + 5]]));
            let Some(seg) = data.get(pos + 6..pos + 6 + len) else { break };
            pos += 6 + len;
            let wanted = match (self.composition_id, self.ancillary_id) {
                (Some(c), a) => page == c || Some(page) == a,
                _ => true,
            };
            if !wanted {
                continue;
            }
            match kind {
                0x10 => self.page_composition(seg),
                0x11 => self.region_composition(seg),
                0x12 => self.clut_definition(seg),
                0x13 => self.object_data(seg),
                0x14 => self.display_definition(seg),
                0x80 => {
                    if let Some(s) = self.end_of_display_set() {
                        out = Some(s);
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    fn page_composition(&mut self, seg: &[u8]) {
        if seg.len() < 2 {
            return;
        }
        let version = seg[1] >> 4;
        let state = seg[1] >> 2 & 3;
        if self.page_version == Some(version) && state == 0 {
            // same version, normal case: nothing changed
            self.have_page = false;
            return;
        }
        self.page_version = Some(version);
        self.timeout = seg[0];
        if state == 1 || state == 2 {
            // acquisition point / mode change: everything starts afresh
            self.regions.clear();
            self.cluts.clear();
        }
        self.page_regions.clear();
        for c in seg[2..].chunks_exact(6) {
            if self.page_regions.len() >= MAX_REGIONS {
                break;
            }
            self.page_regions.push(PageRegion { id: c[0], x: i32::from(u16::from_be_bytes([c[2], c[3]])), y: i32::from(u16::from_be_bytes([c[4], c[5]])) });
        }
        // regions the page no longer lists are dropped
        let ids: Vec<u8> = self.page_regions.iter().map(|r| r.id).collect();
        self.regions.retain(|id, _| ids.contains(id));
        self.have_page = true;
    }

    fn region_composition(&mut self, seg: &[u8]) {
        if seg.len() < 10 || !self.have_page {
            return;
        }
        let id = seg[0];
        let version = seg[1] >> 4;
        let fill = seg[1] >> 3 & 1 != 0;
        let width = usize::from(u16::from_be_bytes([seg[2], seg[3]]));
        let height = usize::from(u16::from_be_bytes([seg[4], seg[5]]));
        let depth = seg[6] >> 2 & 7;
        let clut_id = seg[7];
        let (code8, code4, code2) = (seg[8], seg[9] >> 4, seg[9] >> 2 & 3);
        if !(1..=3).contains(&depth) || width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
            return;
        }
        if !self.page_regions.iter().any(|r| r.id == id) {
            return;
        }
        if self.regions.get(&id).is_some_and(|r| r.version == version) {
            return;
        }
        let total: usize = self.regions.iter().filter(|(k, _)| **k != id).map(|(_, r)| r.pixels.len()).sum();
        if total + width * height > MAX_PIXELS {
            return;
        }
        let fill_code = match depth {
            1 => code2,
            2 => code4,
            _ => code8,
        };
        let pixels = vec![if fill { fill_code } else { 0 }; width * height];
        let mut objects = Vec::new();
        let mut i = 10;
        while i + 6 <= seg.len() && objects.len() < MAX_OBJECTS {
            let oid = u16::from_be_bytes([seg[i], seg[i + 1]]);
            let kind = seg[i + 2] >> 6;
            let x = i32::from(u16::from_be_bytes([seg[i + 2], seg[i + 3]]) & 0x0FFF);
            let y = i32::from(u16::from_be_bytes([seg[i + 4], seg[i + 5]]) & 0x0FFF);
            objects.push(ObjectRef { id: oid, x, y });
            i += 6;
            if kind == 1 || kind == 2 {
                i += 2; // foreground and background pixel codes of a text object
            }
        }
        self.regions.insert(id, Region { version, width, height, depth, clut_id, pixels, objects });
    }

    fn clut_definition(&mut self, seg: &[u8]) {
        if seg.len() < 2 {
            return;
        }
        let id = seg[0];
        let version = seg[1] >> 4;
        if self.cluts.get(&id).is_some_and(|c| c.version == version) {
            return;
        }
        let mut clut = self.cluts.get(&id).cloned().unwrap_or_else(|| Clut::default_table(version));
        clut.version = version;
        let mut i = 2;
        while i + 2 <= seg.len() {
            let entry = usize::from(seg[i]);
            let flags = seg[i + 1];
            i += 2;
            let (y, cr, cb, t);
            if flags & 1 != 0 {
                let Some(b) = seg.get(i..i + 4) else { break };
                (y, cr, cb, t) = (i32::from(b[0]), i32::from(b[1]), i32::from(b[2]), u32::from(b[3]));
                i += 4;
            } else {
                let Some(b) = seg.get(i..i + 2) else { break };
                y = i32::from(b[0] & 0xFC);
                cr = i32::from((b[0] & 3) << 6 | (b[1] >> 6) << 4);
                cb = i32::from((b[1] >> 2 & 0xF) << 4);
                t = u32::from(b[1] & 3) * 0x55;
                i += 2;
            }
            let (y, alpha) = if y == 0 { (0, 0) } else { (y, 255 - t) };
            let (cr, cb) = if y == 0 { (128, 128) } else { (cr, cb) };
            let argb = yuv_to_argb(y, cb, cr, alpha);
            if flags & 0x80 != 0 && entry < 4 {
                clut.c2[entry] = argb;
            }
            if flags & 0x40 != 0 && entry < 16 {
                clut.c4[entry] = argb;
            }
            if flags & 0x20 != 0 {
                clut.c8[entry] = argb;
            }
        }
        self.cluts.insert(id, clut);
    }

    fn display_definition(&mut self, seg: &[u8]) {
        if seg.len() < 5 {
            return;
        }
        let w = u32::from(u16::from_be_bytes([seg[1], seg[2]])) + 1;
        let h = u32::from(u16::from_be_bytes([seg[3], seg[4]])) + 1;
        let window = if seg[0] & 8 != 0 && seg.len() >= 13 {
            let g = |k: usize| u32::from(u16::from_be_bytes([seg[5 + 2 * k], seg[6 + 2 * k]]));
            Some([g(0), g(1), g(2), g(3)])
        } else {
            None
        };
        self.display = Display { width: w, height: h, window };
    }

    fn object_data(&mut self, seg: &[u8]) {
        if seg.len() < 3 {
            return;
        }
        let oid = u16::from_be_bytes([seg[0], seg[1]]);
        let method = seg[2] >> 2 & 3;
        if method != 0 || seg.len() < 7 {
            return; // character-coded objects are not decoded
        }
        let top_len = usize::from(u16::from_be_bytes([seg[3], seg[4]]));
        let bot_len = usize::from(u16::from_be_bytes([seg[5], seg[6]]));
        let body = &seg[7..];
        let Some(top) = body.get(..top_len) else { return };
        let bottom = if bot_len == 0 { top } else { body.get(top_len..top_len + bot_len).unwrap_or(&[]) };
        let maps = (self.map2to4, self.map2to8, self.map4to8);
        for region in self.regions.values_mut() {
            let refs: Vec<ObjectRef> = region.objects.iter().copied().filter(|o| o.id == oid).collect();
            for o in refs {
                draw_field(region, o, top, 0, maps);
                draw_field(region, o, bottom, 1, maps);
            }
        }
    }

    fn end_of_display_set(&mut self) -> Option<Subtitle> {
        if !self.have_page {
            return None;
        }
        self.have_page = false;
        let mut rects = Vec::new();
        for pr in &self.page_regions {
            let Some(region) = self.regions.get(&pr.id) else { continue };
            let default;
            let clut = match self.cluts.get(&region.clut_id) {
                Some(c) => c,
                None => {
                    default = Clut::default_table(0);
                    &default
                }
            };
            let mut rgba = Vec::with_capacity(region.pixels.len() * 4);
            for &p in &region.pixels {
                let v = match region.depth {
                    1 => clut.c2[usize::from(p & 3)],
                    2 => clut.c4[usize::from(p & 15)],
                    _ => clut.c8[usize::from(p)],
                };
                rgba.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8]);
            }
            rects.push(Rect { x: pr.x, y: pr.y, w: region.width as u32, h: region.height as u32, rgba });
        }
        Some(Subtitle { rects, display: self.display, timeout_s: self.timeout })
    }
}

/// Decode the pixel-data sub-blocks of one field into `region`, lines `parity, parity + 2, …`
/// below the object's position.
fn draw_field(region: &mut Region, obj: ObjectRef, data: &[u8], parity: i32, maps: ([u8; 4], [u8; 4], [u8; 16])) {
    let mut m24 = maps.0;
    let mut m28 = maps.1;
    let mut m48 = maps.2;
    let mut y = obj.y + parity;
    let x = obj.x;
    let mut i = 0;
    while i < data.len() {
        let kind = data[i];
        i += 1;
        match kind {
            0x10..=0x12 => {
                let rest = &data[i..];
                let used = decode_string(region, kind, rest, x, y, (&m24, &m28, &m48));
                i += used;
            }
            0x20 => {
                if let Some(b) = data.get(i..i + 2) {
                    m24 = [b[0] >> 4, b[0] & 15, b[1] >> 4, b[1] & 15];
                }
                i += 2;
            }
            0x21 => {
                if let Some(b) = data.get(i..i + 4) {
                    m28.copy_from_slice(b);
                }
                i += 4;
            }
            0x22 => {
                if let Some(b) = data.get(i..i + 16) {
                    m48.copy_from_slice(b);
                }
                i += 16;
            }
            0xF0 => {
                y += 2;
            }
            _ => {}
        }
    }
}

/// Decode one pixel-code string into line `y` from column `x0`. Returns the bytes consumed.
fn decode_string(region: &mut Region, kind: u8, data: &[u8], x0: i32, y: i32, maps: (&[u8; 4], &[u8; 4], &[u8; 16])) -> usize {
    let mut b = Bits::new(data);
    let mut x = x0;
    let row_ok = y >= 0 && (y as usize) < region.height;
    let put = |region: &mut Region, x: &mut i32, run: u32, code: u32| {
        let v = match (kind, region.depth) {
            (0x10, 2) => maps.0[code as usize & 3],
            (0x10, 3) => maps.1[code as usize & 3],
            (0x11, 3) => maps.2[code as usize & 15],
            _ => code as u8,
        };
        for _ in 0..run {
            if row_ok && *x >= 0 && (*x as usize) < region.width {
                let at = y as usize * region.width + *x as usize;
                if let Some(p) = region.pixels.get_mut(at) {
                    *p = v;
                }
            }
            *x = x.saturating_add(1);
        }
    };
    // a string of a depth the region cannot take (e.g. 8-bit codes in a 2-bit region) is still
    // consumed, and drawn with the code truncated
    loop {
        let (run, code): (u32, u32);
        match kind {
            0x10 => {
                let Some(c) = b.get(2) else { break };
                if c != 0 {
                    (run, code) = (1, c);
                } else {
                    let Some(s1) = b.get(1) else { break };
                    if s1 == 1 {
                        let (Some(r), Some(c)) = (b.get(3), b.get(2)) else { break };
                        (run, code) = (r + 3, c);
                    } else {
                        let Some(s2) = b.get(1) else { break };
                        if s2 == 1 {
                            (run, code) = (1, 0);
                        } else {
                            let Some(s3) = b.get(2) else { break };
                            match s3 {
                                0 => {
                                    b.align();
                                    break;
                                }
                                1 => (run, code) = (2, 0),
                                2 => {
                                    let (Some(r), Some(c)) = (b.get(4), b.get(2)) else { break };
                                    (run, code) = (r + 12, c);
                                }
                                _ => {
                                    let (Some(r), Some(c)) = (b.get(8), b.get(2)) else { break };
                                    (run, code) = (r + 29, c);
                                }
                            }
                        }
                    }
                }
            }
            0x11 => {
                let Some(c) = b.get(4) else { break };
                if c != 0 {
                    (run, code) = (1, c);
                } else {
                    let Some(s1) = b.get(1) else { break };
                    if s1 == 0 {
                        let Some(r) = b.get(3) else { break };
                        if r == 0 {
                            b.align();
                            break;
                        }
                        (run, code) = (r + 2, 0);
                    } else {
                        let Some(s2) = b.get(1) else { break };
                        if s2 == 0 {
                            let (Some(r), Some(c)) = (b.get(2), b.get(4)) else { break };
                            (run, code) = (r + 4, c);
                        } else {
                            let Some(s3) = b.get(2) else { break };
                            match s3 {
                                0 => (run, code) = (1, 0),
                                1 => (run, code) = (2, 0),
                                2 => {
                                    let (Some(r), Some(c)) = (b.get(4), b.get(4)) else { break };
                                    (run, code) = (r + 9, c);
                                }
                                _ => {
                                    let (Some(r), Some(c)) = (b.get(8), b.get(4)) else { break };
                                    (run, code) = (r + 25, c);
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                let Some(c) = b.get(8) else { break };
                if c != 0 {
                    (run, code) = (1, c);
                } else {
                    let Some(s1) = b.get(1) else { break };
                    let Some(r) = b.get(7) else { break };
                    if s1 == 0 {
                        if r == 0 {
                            b.align();
                            break;
                        }
                        (run, code) = (r, 0);
                    } else {
                        let Some(c) = b.get(8) else { break };
                        (run, code) = (r, c);
                    }
                }
            }
        }
        put(region, &mut x, run, code);
    }
    b.pos.div_ceil(8).min(data.len())
}

#[cfg(test)]
mod tests;
