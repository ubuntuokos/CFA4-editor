//! HDMV presentation graphics (PGS) subtitles (CFA4-BLURAY-001, B3): a bitmap with start and end
//! times becomes the segments of its display sets (PCS, WDS, PDS, ODS, END), which the muxer
//! writes as PES packets of a stream of type 0x90 (PID 0x1200…), and which [`sup_bytes`] frames
//! as a `.sup` file.
//!
//! Segment layouts follow the public descriptions of the format (the `.sup` notes of bdsup2sub,
//! Apache-2.0, and FFmpeg's `pgssubdec.c`, LGPL-2.1+, which decodes it; no code taken). The
//! timing model (plane clear 256 Mbit/s, object decoding 128 Mbit/s) is the one the BD-ROM
//! decoder model gives; it is not verified on a player.
//!
//! Every subtitle is its own epoch: a display set that starts one (composition state 0x80) and,
//! when the next subtitle does not follow at once, a display set that clears the plane.

use crate::{Error, FrameRate, Result, VideoFormat};
use std::collections::BTreeMap;

const PDS: u8 = 0x14;
const ODS: u8 = 0x15;
const PCS: u8 = 0x16;
const WDS: u8 = 0x17;
const END: u8 = 0x80;

/// Most data bytes of one object data fragment (the PES packet of its segment must fit 64 KiB).
const FRAGMENT: usize = 65_000;
/// Most palette entries: index 0 is transparent.
const MAX_COLORS: usize = 255;

/// A subtitle picture: straight (not premultiplied) RGBA, `width * height * 4` bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

/// One subtitle: shown from `start` to `end` (90 kHz, the muxer's timeline) with the bitmap's
/// upper left corner at (`x`, `y`) of the video plane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    pub start: i64,
    pub end: i64,
    pub x: u16,
    pub y: u16,
    pub bitmap: Bitmap,
}

/// One segment as it goes into a PES packet: `data` is the segment type, the 16-bit length and
/// the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub pts: i64,
    pub dts: i64,
    pub data: Vec<u8>,
}

fn segment(kind: u8, payload: &[u8], pts: i64, dts: i64) -> Segment {
    let mut data = Vec::with_capacity(3 + payload.len());
    data.push(kind);
    data.extend_from_slice(&u16::try_from(payload.len()).unwrap_or(u16::MAX).to_be_bytes());
    data.extend_from_slice(payload);
    Segment { pts, dts, data }
}

/// A palette (index 0 transparent) and the pixel indices of a bitmap.
struct Indexed {
    /// (Y, Cr, Cb, alpha) per index.
    palette: Vec<[u8; 4]>,
    pixels: Vec<u8>,
}

/// Limited-range Y, Cr, Cb of an 8-bit RGB colour (BT.709 for HD, BT.601 for SD).
fn ycrcb(r: f32, g: f32, b: f32, hd: bool) -> [u8; 3] {
    let (kr, kb) = if hd { (0.2126, 0.0722) } else { (0.299, 0.114) };
    let kg = 1.0 - kr - kb;
    let y = kr * r + kg * g + kb * b;
    let cb = (b - y) / (2.0 * (1.0 - kb));
    let cr = (r - y) / (2.0 * (1.0 - kr));
    let q = |v: f32| v.round().clamp(1.0, 254.0) as u8;
    [q(16.0 + y * 219.0 / 255.0), q(128.0 + cr * 224.0 / 255.0), q(128.0 + cb * 224.0 / 255.0)]
}

/// Reduce the bitmap to at most 255 colours plus transparency: the exact colours when they fit,
/// else the colours with the low bits dropped (the smallest drop that fits), each palette entry the
/// mean of its members.
fn quantise(b: &Bitmap, hd: bool) -> Indexed {
    let mut drop = 0u32;
    loop {
        // key -> (members, sum r, g, b, a)
        let mut groups: BTreeMap<[u8; 4], (u64, [u64; 4])> = BTreeMap::new();
        for p in b.rgba.chunks_exact(4) {
            if p[3] == 0 {
                continue;
            }
            let key = [p[0] >> drop, p[1] >> drop, p[2] >> drop, p[3] >> drop.min(5)];
            let e = groups.entry(key).or_default();
            e.0 += 1;
            for (s, v) in e.1.iter_mut().zip(p) {
                *s += u64::from(*v);
            }
        }
        if groups.len() <= MAX_COLORS || drop >= 7 {
            let mut palette = vec![[16, 128, 128, 0]];
            let mut index: BTreeMap<[u8; 4], u8> = BTreeMap::new();
            for (key, (n, sum)) in groups.iter().take(MAX_COLORS) {
                let n = (*n).max(1) as f32;
                let m = |k: usize| sum.get(k).copied().unwrap_or(0) as f32 / n;
                let [y, cr, cb] = ycrcb(m(0), m(1), m(2), hd);
                palette.push([y, cr, cb, m(3).round().clamp(1.0, 255.0) as u8]);
                index.insert(*key, u8::try_from(palette.len() - 1).unwrap_or(u8::MAX));
            }
            let pixels = b
                .rgba
                .chunks_exact(4)
                .map(|p| {
                    if p[3] == 0 {
                        return 0;
                    }
                    let key = [p[0] >> drop, p[1] >> drop, p[2] >> drop, p[3] >> drop.min(5)];
                    index.get(&key).copied().unwrap_or(0)
                })
                .collect();
            return Indexed { palette, pixels };
        }
        drop += 1;
    }
}

/// The run-length coding of the indexed bitmap (public `.sup` description): a colour of one pixel
/// is its byte (index 0 as `00 01`), longer runs are `00`, a flags / length byte and the colour.
fn rle(pixels: &[u8], w: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for row in pixels.chunks(w.max(1)) {
        let mut x = 0;
        while x < row.len() {
            let c = row.get(x).copied().unwrap_or(0);
            let mut n = 1;
            while row.get(x + n) == Some(&c) && n < 0x3FFF {
                n += 1;
            }
            match (c, n) {
                (0, 1..=63) => out.extend_from_slice(&[0, n as u8]),
                (0, _) => out.extend_from_slice(&[0, 0x40 | (n >> 8) as u8, n as u8]),
                (_, 1) => out.push(c),
                (_, 2) => out.extend_from_slice(&[c, c]),
                (_, 3..=63) => out.extend_from_slice(&[0, 0x80 | n as u8, c]),
                _ => out.extend_from_slice(&[0, 0xC0 | (n >> 8) as u8, n as u8, c]),
            }
            x += n;
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

/// 90 kHz ticks to move `bytes` at `rate` bit/s.
fn ticks(bytes: u64, rate: u64) -> i64 {
    i64::try_from((bytes * 8 * 90_000).div_ceil(rate)).unwrap_or(i64::MAX)
}

fn pcs(w: u16, h: u16, rate: FrameRate, number: u16, state: u8, object: Option<(u16, u16)>) -> Vec<u8> {
    let mut p = Vec::with_capacity(19);
    p.extend_from_slice(&w.to_be_bytes());
    p.extend_from_slice(&h.to_be_bytes());
    p.push((rate as u8) << 4);
    p.extend_from_slice(&number.to_be_bytes());
    p.extend_from_slice(&[state, 0, 0, u8::from(object.is_some())]);
    if let Some((x, y)) = object {
        // object 0 in window 0, not cropped
        p.extend_from_slice(&[0, 0, 0, 0]);
        p.extend_from_slice(&x.to_be_bytes());
        p.extend_from_slice(&y.to_be_bytes());
    }
    p
}

fn wds(x: u16, y: u16, w: u16, h: u16) -> Vec<u8> {
    let mut p = vec![1, 0];
    for v in [x, y, w, h] {
        p.extend_from_slice(&v.to_be_bytes());
    }
    p
}

/// The display sets of `subs` (in order of their start times) for a video plane of
/// `plane_w` × `plane_h` pixels, as the segments in decoding order.
pub fn encode(subs: &[Subtitle], plane_w: u16, plane_h: u16, format: VideoFormat, rate: FrameRate) -> Result<Vec<Segment>> {
    let hd = matches!(format, VideoFormat::I1080 | VideoFormat::P1080 | VideoFormat::P720);
    let clear = ticks(u64::from(plane_w) * u64::from(plane_h), 256_000_000);
    let mut out: Vec<Segment> = Vec::new();
    let mut number = 0u16;
    // the decode time the next segment may not precede, and the end of what is on the screen
    let mut last_dts = i64::MIN;
    let mut shown_until: Option<(i64, u16, u16, u16, u16)> = None;
    for (k, s) in subs.iter().enumerate() {
        let b = &s.bitmap;
        let (w, h) = (usize::from(b.width), usize::from(b.height));
        if w == 0 || h == 0 || b.rgba.len() != w * h * 4 {
            return Err(Error::Spec(format!("subtitle {k}: the bitmap is empty or its pixels do not match its size")));
        }
        if u32::from(s.x) + u32::from(b.width) > u32::from(plane_w) || u32::from(s.y) + u32::from(b.height) > u32::from(plane_h) {
            return Err(Error::Spec(format!("subtitle {k}: the bitmap is outside the {plane_w}x{plane_h} picture")));
        }
        if s.end <= s.start || s.start < 0 {
            return Err(Error::Spec(format!("subtitle {k}: it ends before it starts")));
        }
        let end = subs.get(k + 1).map_or(s.end, |n| s.end.min(n.start));
        if end <= s.start {
            return Err(Error::Spec(format!("subtitle {}: it starts with or before subtitle {k}", k + 1)));
        }
        let idx = quantise(b, hd);
        let data = rle(&idx.pixels, w);
        let area = u64::from(b.width) * u64::from(b.height);
        let decode = ticks(area, 128_000_000);
        let dts = s.start - clear - decode;
        // the previous clear set is dropped when this epoch starts before it would be due
        if let Some((until, px, py, pw, ph)) = shown_until.take()
            && until < dts
        {
            let c = ticks(u64::from(pw) * u64::from(ph), 256_000_000);
            let t = (until - c).max(last_dts);
            number = number.wrapping_add(1);
            out.push(segment(PCS, &pcs(plane_w, plane_h, rate, number, 0, None), until, t));
            out.push(segment(WDS, &wds(px, py, pw, ph), t, t));
            out.push(segment(END, &[], t, t));
            last_dts = t;
        }
        if dts < last_dts {
            return Err(Error::Spec(format!("subtitle {k}: it follows the previous one too closely to be decoded in time")));
        }
        let ready = dts + clear;
        number = number.wrapping_add(1);
        out.push(segment(PCS, &pcs(plane_w, plane_h, rate, number, 0x80, Some((s.x, s.y))), s.start, dts));
        out.push(segment(WDS, &wds(s.x, s.y, b.width, b.height), dts, dts));
        let mut pds = vec![0, 0];
        for (i, e) in idx.palette.iter().enumerate() {
            pds.push(u8::try_from(i).unwrap_or(u8::MAX));
            pds.extend_from_slice(e);
        }
        out.push(segment(PDS, &pds, ready, ready));
        let total = u32::try_from(data.len() + 4).map_err(|_| Error::Spec(format!("subtitle {k}: the bitmap is too large")))?;
        if total >= 1 << 24 {
            return Err(Error::Spec(format!("subtitle {k}: the bitmap is too large")));
        }
        let mut rest = data.as_slice();
        let mut first = true;
        loop {
            let room = if first { FRAGMENT - 11 } else { FRAGMENT - 4 };
            let (now, later) = rest.split_at(rest.len().min(room));
            let mut p = vec![0, 0, 0];
            let last = later.is_empty();
            p.push(match (first, last) {
                (true, true) => 0xC0,
                (true, false) => 0x80,
                (false, true) => 0x40,
                (false, false) => 0,
            });
            if first {
                p.extend_from_slice(&total.to_be_bytes()[1..]);
                p.extend_from_slice(&b.width.to_be_bytes());
                p.extend_from_slice(&b.height.to_be_bytes());
            }
            p.extend_from_slice(now);
            out.push(segment(ODS, &p, ready, ready));
            if last {
                break;
            }
            rest = later;
            first = false;
        }
        out.push(segment(END, &[], ready, ready));
        last_dts = ready;
        shown_until = Some((end, s.x, s.y, b.width, b.height));
    }
    if let Some((until, x, y, w, h)) = shown_until {
        let c = ticks(u64::from(w) * u64::from(h), 256_000_000);
        let t = (until - c).max(last_dts);
        number = number.wrapping_add(1);
        out.push(segment(PCS, &pcs(plane_w, plane_h, rate, number, 0, None), until, t));
        out.push(segment(WDS, &wds(x, y, w, h), t, t));
        out.push(segment(END, &[], t, t));
    }
    Ok(out)
}

/// The segments as a `.sup` file: `PG`, the 32-bit pts and dts, then the segment.
pub fn sup_bytes(segments: &[Segment]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in segments {
        out.extend_from_slice(b"PG");
        out.extend_from_slice(&(s.pts.clamp(0, i64::from(u32::MAX)) as u32).to_be_bytes());
        out.extend_from_slice(&(s.dts.clamp(0, i64::from(u32::MAX)) as u32).to_be_bytes());
        out.extend_from_slice(&s.data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(start: i64, end: i64, w: u16, h: u16, f: impl Fn(usize, usize) -> [u8; 4]) -> Subtitle {
        let mut rgba = Vec::new();
        for y in 0..usize::from(h) {
            for x in 0..usize::from(w) {
                rgba.extend_from_slice(&f(x, y));
            }
        }
        Subtitle { start, end, x: 100, y: 800, bitmap: Bitmap { width: w, height: h, rgba } }
    }

    fn kinds(s: &[Segment]) -> Vec<u8> {
        s.iter().filter_map(|s| s.data.first().copied()).collect()
    }

    /// Decode the run-length coding back (the inverse of [`rle`]).
    fn unrle(d: &[u8], w: usize, h: usize) -> Vec<u8> {
        let (mut out, mut i) = (Vec::new(), 0);
        let mut line = 0;
        while line < h {
            let b = d[i];
            i += 1;
            if b != 0 {
                out.push(b);
                continue;
            }
            let f = d[i];
            i += 1;
            match f {
                0 => {
                    assert_eq!(out.len(), (line + 1) * w);
                    line += 1;
                }
                1..=0x3F => out.extend(std::iter::repeat_n(0, usize::from(f))),
                0x40..=0x7F => {
                    let n = usize::from(f & 0x3F) << 8 | usize::from(d[i]);
                    i += 1;
                    out.extend(std::iter::repeat_n(0, n));
                }
                0x80..=0xBF => {
                    out.extend(std::iter::repeat_n(d[i], usize::from(f & 0x3F)));
                    i += 1;
                }
                _ => {
                    let n = usize::from(f & 0x3F) << 8 | usize::from(d[i]);
                    out.extend(std::iter::repeat_n(d[i + 1], n));
                    i += 2;
                }
            }
        }
        assert_eq!(i, d.len());
        out
    }

    #[test]
    fn run_length_coding_round_trips_every_run_class() {
        let w = 700;
        let mut row = vec![0u8; w];
        // runs of 1, 2, 3, 63, 64 and 300 of colour 5 and of the transparent colour
        let mut at = 0;
        for (c, n) in [(5, 1), (0, 1), (5, 2), (0, 2), (5, 3), (0, 63), (5, 63), (0, 64), (5, 64), (0, 100), (5, 300)] {
            for _ in 0..n {
                row[at] = c;
                at += 1;
            }
        }
        row.truncate(at);
        let w = row.len();
        let pixels: Vec<u8> = row.iter().chain(row.iter().rev()).copied().collect();
        let d = rle(&pixels, w);
        assert_eq!(unrle(&d, w, 2), pixels);
    }

    #[test]
    fn a_subtitle_is_two_display_sets_in_decoding_order() {
        let s = sub(90_000, 270_000, 40, 20, |x, _| if x < 20 { [255, 255, 255, 255] } else { [0, 0, 0, 128] });
        let seg = encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        assert_eq!(kinds(&seg), [PCS, WDS, PDS, ODS, END, PCS, WDS, END]);
        // the picture appears at its start time, the second set clears it at its end time
        assert_eq!(seg[0].pts, 90_000);
        assert_eq!(seg[5].pts, 270_000);
        assert!(seg.iter().all(|s| s.dts <= s.pts));
        assert!(seg.windows(2).all(|w| w[0].dts <= w[1].dts), "decode times never go backwards");
        // PCS: composition state epoch start, one object at (100, 800)
        assert_eq!(&seg[0].data[..3], &[PCS, 0, 19]);
        assert_eq!(seg[0].data[10], 0x80);
        assert_eq!(&seg[0].data[3..7], &[0x07, 0x80, 0x04, 0x38]);
        assert_eq!(&seg[0].data[18..22], &[0, 100, 3, 32]);
        // the clear set has no object
        assert_eq!(seg[5].data[10], 0x00);
        assert_eq!(seg[5].data[13], 0);
        // ODS: first and last fragment, length = RLE + 4, 40x20
        let o = &seg[3].data;
        assert_eq!(&o[3..7], &[0, 0, 0, 0xC0]);
        let len = usize::from(o[7]) << 16 | usize::from(o[8]) << 8 | usize::from(o[9]);
        assert_eq!(len, o.len() - 14 + 4);
        assert_eq!(&o[10..14], &[0, 40, 0, 20]);
    }

    #[test]
    fn palette_has_a_transparent_entry_zero_and_limited_range_colours() {
        let s = sub(90_000, 180_000, 4, 1, |x, _| [[255, 255, 255, 255], [0, 0, 0, 255], [255, 0, 0, 255], [0, 0, 0, 0]][x]);
        let seg = encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        let p = &seg[2].data[3..];
        assert_eq!(&p[..2], &[0, 0]);
        // entry 0: transparent; then black, red, white sorted by key: [Y, Cr, Cb, A]
        assert_eq!(&p[2..7], &[0, 16, 128, 128, 0]);
        let entries: Vec<&[u8]> = p[2..].chunks(5).collect();
        assert_eq!(entries.len(), 4);
        assert!(entries.iter().any(|e| e[1] == 235 && e[4] == 255), "white is Y 235");
        assert!(entries.iter().any(|e| e[1] == 16 && e[4] == 255), "black is Y 16");
    }

    #[test]
    fn more_than_255_colours_are_reduced_not_rejected() {
        let s = sub(90_000, 180_000, 64, 8, |x, y| [(x * 4) as u8, (y * 30) as u8, (x * y) as u8, 255]);
        let seg = encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        let entries = (seg[2].data.len() - 3 - 2) / 5;
        assert!((2..=256).contains(&entries), "{entries} palette entries");
    }

    #[test]
    fn back_to_back_subtitles_skip_the_clear_set() {
        let a = sub(90_000, 180_000, 20, 10, |_, _| [255, 255, 255, 255]);
        let b = sub(180_000, 270_000, 20, 10, |_, _| [255, 255, 0, 255]);
        let seg = encode(&[a, b], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        assert_eq!(kinds(&seg), [PCS, WDS, PDS, ODS, END, PCS, WDS, PDS, ODS, END, PCS, WDS, END]);
        // the composition numbers count up
        let n: Vec<u16> = seg.iter().filter(|s| s.data[0] == PCS).map(|s| u16::from_be_bytes([s.data[8], s.data[9]])).collect();
        assert_eq!(n, [1, 2, 3]);
    }

    #[test]
    fn a_large_object_is_cut_into_fragments() {
        // noise does not compress: every pixel its own run
        let s = sub(900_000, 1_800_000, 1000, 100, |x, y| {
            let v = ((x * 7 + y * 13) % 200 + 1) as u8;
            [v, v, v, 255]
        });
        let seg = encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        let ods: Vec<&Segment> = seg.iter().filter(|s| s.data[0] == ODS).collect();
        assert!(ods.len() >= 2);
        assert_eq!(ods[0].data[6], 0x80);
        assert_eq!(ods.last().map(|s| s.data[6]), Some(0x40));
        assert!(ods.iter().all(|s| s.data.len() <= 0xFFFF - 13), "a segment fits one PES packet");
    }

    #[test]
    fn bad_subtitles_are_rejected() {
        let ok = sub(90_000, 180_000, 10, 10, |_, _| [1, 2, 3, 255]);
        let enc = |s: Subtitle| encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24);
        let mut outside = ok.clone();
        outside.x = 1915;
        assert!(enc(outside).is_err());
        let mut backwards = ok.clone();
        backwards.end = backwards.start;
        assert!(enc(backwards).is_err());
        let mut short = ok.clone();
        short.bitmap.rgba.pop();
        assert!(enc(short).is_err());
        let mut empty = ok;
        empty.bitmap.width = 0;
        assert!(enc(empty).is_err());
    }

    #[test]
    fn sup_framing_is_pg_pts_dts_segment() {
        let s = sub(90_000, 180_000, 4, 2, |_, _| [9, 9, 9, 255]);
        let seg = encode(&[s], 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        let sup = sup_bytes(&seg);
        assert_eq!(&sup[..2], b"PG");
        assert_eq!(u32::from_be_bytes([sup[2], sup[3], sup[4], sup[5]]), 90_000);
        assert_eq!(sup[10], PCS);
        assert_eq!(sup.len(), seg.iter().map(|s| 10 + s.data.len()).sum::<usize>());
    }
}

/// The crate's own PGS decoder (`cfa4-pgs`) reads back what [`encode`] wrote.
#[cfg(test)]
mod round_trip {
    use super::*;

    #[test]
    fn the_decoder_reads_back_times_place_and_pixels() {
        let colours = [[255, 255, 255, 255], [0, 0, 0, 255], [220, 30, 30, 255], [30, 30, 220, 160], [0, 0, 0, 0]];
        let bm = |seed: usize| Bitmap { width: 30, height: 12, rgba: (0..30 * 12).flat_map(|i| colours[(i / 3 + seed) % colours.len()]).collect() };
        let subs = vec![
            Subtitle { start: 90_000, end: 180_000, x: 300, y: 900, bitmap: bm(0) },
            Subtitle { start: 180_000, end: 250_000, x: 310, y: 910, bitmap: bm(2) },
            Subtitle { start: 400_000, end: 500_000, x: 0, y: 0, bitmap: bm(1) },
        ];
        let segs = encode(&subs, 1920, 1080, VideoFormat::P1080, FrameRate::F24).unwrap();
        let cues = cfa4_pgs::parse_sup(&sup_bytes(&segs));
        assert_eq!(cues.len(), 3);
        for (c, s) in cues.iter().zip(&subs) {
            assert_eq!((c.start_90khz, c.end_90khz), (s.start as u64, Some(s.end as u64)));
            assert_eq!((c.subtitle.screen_width, c.subtitle.screen_height), (1920, 1080));
            let b = &c.subtitle.bitmaps[0];
            assert_eq!((b.x, b.y, b.width, b.height), (s.x, s.y, 30, 12));
            for (got, want) in b.rgba.chunks(4).zip(s.bitmap.rgba.chunks(4)) {
                if want[3] == 0 {
                    assert_eq!(got[3], 0);
                } else {
                    assert_eq!(got[3], want[3], "alpha is kept exactly");
                    for k in 0..3 {
                        assert!(got[k].abs_diff(want[k]) <= 6, "{got:?} vs {want:?}");
                    }
                }
            }
        }
    }
}
