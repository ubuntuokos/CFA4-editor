//! DVD-Video subtitles (`dvdSubtitles`): the first caption track of the sequence drawn as 2-bit
//! sub-pictures (one SPU per cue, [`cfa4_dvd::encode_subtitle`]) near the bottom of the picture.
//! The ink has four values: 0 transparent, 1 dark outline, 2 and 3 the text (soft edge, solid).

use cfa4_dvd::{SubtitleSpu, Timing};
use cfa4_time::TICKS_PER_SECOND;

use crate::dvd_menu::text_coverage;
use crate::{ExportError, Result};

/// Text height in pixels of the 480 / 576 line picture.
const FONT_PX: f32 = 28.0;
/// Distance of the lowest line's bottom edge from the bottom of the picture.
const BOTTOM_MARGIN: usize = 48;
/// Widest text block: the picture without the title-safe margins.
const MAX_W: usize = 640;
/// The most lines of one cue (more are cut).
const MAX_LINES: usize = 3;

/// Colours of the four ink values: palette entries of the title's PGC (16 greys) and contrast.
pub(crate) const COLOR: [u8; 4] = [0, 0, 12, 15];
pub(crate) const ALPHA: [u8; 4] = [0, 15, 15, 15];

/// One subtitle ready for the multiplexer: the 90 kHz time it starts and its SPU bytes.
pub(crate) struct Unit {
    pub pts: i64,
    pub data: Vec<u8>,
}

/// The caption text without inline markup (`<i>`, `</b>`, `<c.cls>`, `<00:01.000>`…).
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag && (c == '\n' || !c.is_control()) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Draw `lines` as one block of ink values (`w` x `h`), centred, with a one pixel outline.
fn bitmap(lines: &[&str]) -> (Vec<u8>, usize, usize) {
    let pitch = (FONT_PX * 1.25) as usize;
    let (w, h) = (MAX_W, pitch * lines.len() + 4);
    let mut cov = vec![0f32; w * h];
    for (i, line) in lines.iter().enumerate() {
        let row = text_coverage(line, FONT_PX, w as f32 / 2.0, (i * pitch) as f32 + pitch as f32 / 2.0 + 2.0, w, h);
        for (o, c) in cov.iter_mut().zip(&row) {
            *o = o.max(*c);
        }
    }
    let mut px = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = cov[y * w + x];
            px[y * w + x] = if c > 0.7 {
                3
            } else if c > 0.35 {
                2
            } else {
                // the outline: a neighbour within one pixel carries ink
                let near = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|xx| cov[yy * w + xx] > 0.5));
                u8::from(near)
            };
        }
    }
    // crop to the ink and keep an even height (the two fields are coded separately)
    let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
    for y in 0..h {
        for x in 0..w {
            if px[y * w + x] != 0 {
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            }
        }
    }
    if x1 < x0 {
        return (Vec::new(), 0, 0);
    }
    let (cw, mut ch) = (x1 - x0 + 1, y1 - y0 + 1);
    if ch % 2 == 1 && y0 + ch < h {
        ch += 1;
    }
    let mut out = Vec::with_capacity(cw * ch);
    for y in y0..y0 + ch {
        out.extend_from_slice(&px[y * w + x0..y * w + x0 + cw]);
    }
    (out, cw, ch)
}

/// The subtitles of `doc`'s cues (already timed from the first exported frame) for a picture of
/// the title's timing; cues without ink (empty text) are left out.
pub(crate) fn units(doc: &cfa4_captions::Document, timing: Timing) -> Result<Vec<Unit>> {
    let picture_h: usize = if timing == Timing::Pal { 576 } else { 480 };
    let to_90k = |t: i64| (i128::from(t) * 90_000 / i128::from(TICKS_PER_SECOND)) as i64;
    let mut out: Vec<Unit> = Vec::new();
    for cue in &doc.cues {
        let text = plain(&cue.text);
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(MAX_LINES).collect();
        if lines.is_empty() {
            continue;
        }
        let (px, w, h) = bitmap(&lines);
        if w == 0 || h < 2 {
            continue;
        }
        let start = to_90k(cue.start.0);
        // a cue ends where it says, or where the next one starts
        let end = to_90k(cue.end.0);
        let duration = u64::try_from(end - start).unwrap_or(0).clamp(1, 90_000 * 700);
        let x = (720 - w) / 2;
        let y = picture_h.saturating_sub(BOTTOM_MARGIN + h);
        let spu = cfa4_dvd::encode_subtitle(&SubtitleSpu {
            bitmap: px,
            w,
            h,
            x: u16::try_from(x).unwrap_or(0),
            y: u16::try_from(y).unwrap_or(0),
            color: COLOR,
            alpha: ALPHA,
            duration,
        })
        .map_err(|e| ExportError::Encode(format!("DVD subtitle: {e}")))?;
        if out.last().is_some_and(|l| start < l.pts) {
            return Err(ExportError::Unsupported("DVD subtitles: the cues of the track overlap or are out of order".into()));
        }
        out.push(Unit { pts: start, data: spu });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_captions::{Cue, Document};
    use cfa4_time::Tick;

    fn cue(start_s: i64, end_s: i64, text: &str) -> Cue {
        Cue {
            start: Tick(start_s * TICKS_PER_SECOND),
            end: Tick(end_s * TICKS_PER_SECOND),
            text: text.into(),
            speaker: None,
            id: None,
            settings: String::new(),
        }
    }

    #[test]
    fn cues_become_timed_units_and_markup_is_dropped() {
        let doc = Document { cues: vec![cue(1, 3, "Hello <i>there</i>\nsecond line"), cue(4, 5, "  "), cue(6, 8, "Bye")], blocks: vec![], warnings: vec![] };
        let u = units(&doc, Timing::Pal).unwrap();
        assert_eq!(u.len(), 2, "the blank cue has no ink");
        assert_eq!((u[0].pts, u[1].pts), (90_000, 540_000));
        for unit in &u {
            let size = usize::from(u16::from_be_bytes([unit.data[0], unit.data[1]]));
            assert_eq!(size, unit.data.len());
        }
        assert_eq!(plain("a<b>b</b><00:01.000>c"), "abc");
    }

    #[test]
    fn overlapping_cues_are_refused() {
        let doc = Document { cues: vec![cue(5, 8, "one"), cue(1, 2, "two")], blocks: vec![], warnings: vec![] };
        assert!(units(&doc, Timing::Ntsc).is_err());
    }
}
