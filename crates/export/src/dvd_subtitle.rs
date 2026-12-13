//! DVD-Video subtitles of an export (CFA4-DVD-MENU-001, chapter 7, D2): the sequence's first
//! caption track is laid out with the track's style (`cfa4_captions::burn`), quantised to the
//! four colours of a sub-picture and coded as one timed sub-picture unit per cue
//! ([`cfa4_dvd::subtitle_unit`]). The units go into the VOB as sub-stream 0x20 and show or hide
//! at the cue times; the player's remote switches them on and off.

use cfa4_captions::burn::Overlay;
use cfa4_dvd::{Subtitle, Timing};
use cfa4_project::{Caption, ClipId, ItemId, Project};
use cfa4_time::{Tick, TimeRange};

use crate::{ExportError, Result};

/// 90 kHz ticks in one [`Tick`]: the tick rate divides evenly.
const TICKS_PER_90K: i64 = cfa4_time::TICKS_PER_SECOND / 90_000;

/// How long before it shows a sub-picture unit is multiplexed.
const LEAD: i64 = 45_000;

/// The shortest a subtitle shows, in 90 kHz ticks (a few frames).
const MIN_SHOW: i64 = 4_096;

/// One coded subtitle: when it starts to show, and its sub-picture unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SubtitleUnit {
    /// 90 kHz from the first exported picture.
    pub pts: i64,
    /// Decode time: a little before `pts`, so the unit is in the decoder in time.
    pub dts: i64,
    pub data: Vec<u8>,
}

/// The four sub-picture colours of a rendered pixel: 0 clear, 1 text, 2 outline, 3 anti-aliasing.
fn quantise(px: &[f32]) -> u8 {
    let a = px.get(3).copied().unwrap_or(0.0);
    if a < 0.05 {
        return 0;
    }
    let lin = |i: usize| px.get(i).copied().unwrap_or(0.0) / a;
    let luma = 0.2126 * lin(0) + 0.7152 * lin(1) + 0.0722 * lin(2);
    if luma > 0.35 {
        if a > 0.6 { 1 } else { 3 }
    } else if a >= 0.4 {
        2
    } else {
        0
    }
}

/// Turn a rendered caption into a sub-picture bitmap placed inside the `w` x `h` picture.
fn subtitle_of(o: &Overlay, w: usize, h: usize, duration: u64) -> Option<Subtitle> {
    // the part of the overlay that lies inside the picture
    let (x0, y0) = (usize::try_from(-o.x).unwrap_or(0), usize::try_from(-o.y).unwrap_or(0));
    let x = usize::try_from(o.x).unwrap_or(0);
    let y = usize::try_from(o.y).unwrap_or(0);
    let bw = o.w.checked_sub(x0)?.min(w.checked_sub(x)?);
    let bh = o.h.checked_sub(y0)?.min(h.checked_sub(y)?);
    if bw == 0 || bh < 2 {
        return None;
    }
    let mut bitmap = Vec::with_capacity(bw * bh);
    for row in 0..bh {
        for col in 0..bw {
            let at = ((y0 + row) * o.w + x0 + col) * 4;
            bitmap.push(o.px.get(at..at + 4).map_or(0, quantise));
        }
    }
    if bitmap.iter().all(|c| *c == 0) {
        return None;
    }
    Some(Subtitle { bitmap, w: bw, h: bh, x: u16::try_from(x).ok()?, y: u16::try_from(y).ok()?, duration })
}

/// The sub-picture units of the first caption track of `seq` inside `range` for a picture of
/// `timing`: one per cue, in time order, each stopping no later than the next one starts.
pub(crate) fn units(project: &Project, seq: ItemId, range: TimeRange, timing: Timing) -> Result<Vec<SubtitleUnit>> {
    let track = project
        .sequence(seq)
        .and_then(|s| s.caption_tracks.first())
        .ok_or_else(|| ExportError::Unsupported("DVD subtitles: the sequence has no caption track".into()))?;
    let mut doc = cfa4_captions::document_from_track(track, range.start);
    doc.cues.retain_mut(|cue| {
        cue.end = cue.end.min(range.duration);
        cue.start < cue.end
    });
    doc.cues.sort_by_key(|c| c.start);
    let (w, h) = (720usize, if timing == Timing::Pal { 576usize } else { 480 });
    let mut out: Vec<SubtitleUnit> = Vec::new();
    for (i, cue) in doc.cues.iter().enumerate() {
        let start = cue.start.0 / TICKS_PER_90K;
        // a cue never runs into the next one: one sub-picture shows at a time
        let next = doc.cues.get(i + 1).map_or(i64::MAX, |n| n.start.0 / TICKS_PER_90K);
        let end = (cue.end.0 / TICKS_PER_90K).min(next);
        let duration = (end - start).max(MIN_SHOW);
        let caption = Caption {
            id: ClipId(i as u64 + 1),
            start: cue.start,
            duration: Tick(cue.end.0 - cue.start.0),
            text: cue.text.clone(),
            speaker: cue.speaker.clone(),
            cue_id: cue.id.clone(),
            settings: cue.settings.clone(),
            ext: Default::default(),
        };
        let Some(overlay) = cfa4_captions::burn::render_caption(&caption, &track.style, w, h) else { continue };
        let Some(sub) = subtitle_of(&overlay, w, h, u64::try_from(duration).unwrap_or(MIN_SHOW as u64)) else { continue };
        let data = cfa4_dvd::subtitle_unit(&sub).map_err(|e| ExportError::Encode(format!("DVD subtitle {}: {e}", i + 1)))?;
        out.push(SubtitleUnit { pts: start, dts: (start - LEAD).max(-i64::from(63_000u32)).min(start), data });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_become_the_four_colours() {
        // premultiplied linear RGBA: clear, opaque white, opaque black, half-covered white
        assert_eq!(quantise(&[0.0, 0.0, 0.0, 0.0]), 0);
        assert_eq!(quantise(&[1.0, 1.0, 1.0, 1.0]), 1);
        assert_eq!(quantise(&[0.0, 0.0, 0.0, 1.0]), 2);
        assert_eq!(quantise(&[0.25, 0.25, 0.25, 0.25]), 3);
        assert_eq!(quantise(&[0.0, 0.0, 0.0, 0.1]), 0, "a faint dark edge is dropped");
    }

    #[test]
    fn an_overlay_outside_the_picture_is_cut_to_it() {
        let o = Overlay { x: -2, y: 1, w: 6, h: 4, px: vec![1.0; 6 * 4 * 4] };
        let s = subtitle_of(&o, 720, 576, 90_000).unwrap();
        assert_eq!((s.x, s.y, s.w, s.h), (0, 1, 4, 4));
        assert!(subtitle_of(&Overlay { x: 0, y: 0, w: 4, h: 4, px: vec![0.0; 64] }, 720, 576, 1).is_none(), "nothing to show");
    }
}
