//! Blu-ray subtitles of an export (CFA4-BLURAY-001, B3): the sequence's first caption track is
//! laid out with the track's style (`cfa4_captions::burn`) at the size of the video picture and
//! coded as presentation graphics display sets ([`cfa4_bluray::pgs::encode`]), one subtitle per
//! cue. The segments go into the clip as the first subtitle stream (PID 0x1200).

use cfa4_bluray::pgs::{Bitmap, Segment, Subtitle};
use cfa4_bluray::{FrameRate, VideoFormat};
use cfa4_captions::burn::Overlay;
use cfa4_project::{Caption, ClipId, ItemId, Project};
use cfa4_time::{Tick, TimeRange};

use crate::{ExportError, Result};

/// 90 kHz ticks in one [`Tick`]: the tick rate divides evenly.
const TICKS_PER_90K: i64 = cfa4_time::TICKS_PER_SECOND / 90_000;

/// The earliest a subtitle may start: the decoder needs the time before it to clear the plane and
/// decode the object (about 0.13 s).
const EARLIEST: i64 = 12_000;

/// The shortest a subtitle shows, in 90 kHz ticks (a few frames).
const MIN_SHOW: i64 = 4_096;

/// The part of a rendered caption inside the `w` x `h` picture as straight 8-bit RGBA.
fn bitmap_of(o: &Overlay, w: usize, h: usize) -> Option<(u16, u16, Bitmap)> {
    let (x0, y0) = (usize::try_from(-o.x).unwrap_or(0), usize::try_from(-o.y).unwrap_or(0));
    let x = usize::try_from(o.x).unwrap_or(0);
    let y = usize::try_from(o.y).unwrap_or(0);
    let bw = o.w.checked_sub(x0)?.min(w.checked_sub(x)?);
    let bh = o.h.checked_sub(y0)?.min(h.checked_sub(y)?);
    if bw == 0 || bh == 0 {
        return None;
    }
    let mut rgba = Vec::with_capacity(bw * bh * 4);
    for row in 0..bh {
        for col in 0..bw {
            let at = ((y0 + row) * o.w + x0 + col) * 4;
            let px = o.px.get(at..at + 4)?;
            let a = px[3].clamp(0.0, 1.0);
            if a < 0.02 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            // premultiplied float -> straight 8-bit
            let c = |v: f32| ((v / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.extend_from_slice(&[c(px[0]), c(px[1]), c(px[2]), (a * 255.0).round() as u8]);
        }
    }
    if rgba.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?, Bitmap { width: u16::try_from(bw).ok()?, height: u16::try_from(bh).ok()?, rgba }))
}

/// The segments of the first caption track of `seq` inside `range` for a `w` x `h` picture: one
/// subtitle per cue, in time order, each stopping no later than the next one starts.
pub(crate) fn segments(project: &Project, seq: ItemId, range: TimeRange, w: u32, h: u32, format: VideoFormat, rate: FrameRate) -> Result<Vec<Segment>> {
    let track = project
        .sequence(seq)
        .and_then(|s| s.caption_tracks.first())
        .ok_or_else(|| ExportError::Unsupported("Blu-ray subtitles: the sequence has no caption track".into()))?;
    let mut doc = cfa4_captions::document_from_track(track, range.start);
    doc.cues.retain_mut(|cue| {
        cue.end = cue.end.min(range.duration);
        cue.start < cue.end
    });
    doc.cues.sort_by_key(|c| c.start);
    let (pw, ph) = (usize::try_from(w).unwrap_or(1920), usize::try_from(h).unwrap_or(1080));
    let mut subs: Vec<Subtitle> = Vec::new();
    for (i, cue) in doc.cues.iter().enumerate() {
        let start = (cue.start.0 / TICKS_PER_90K).max(EARLIEST);
        let next = doc.cues.get(i + 1).map_or(i64::MAX, |n| n.start.0 / TICKS_PER_90K);
        let end = (cue.end.0 / TICKS_PER_90K).min(next).max(start + MIN_SHOW);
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
        let Some(overlay) = cfa4_captions::burn::render_caption(&caption, &track.style, pw, ph) else { continue };
        let Some((x, y, bitmap)) = bitmap_of(&overlay, pw, ph) else { continue };
        subs.push(Subtitle { start, end, x, y, bitmap });
    }
    // a cue squeezed against the next one is shortened by the encoder; one that cannot be decoded
    // in time is an error naming it
    let (pw16, ph16) = (u16::try_from(pw).unwrap_or(u16::MAX), u16::try_from(ph).unwrap_or(u16::MAX));
    cfa4_bluray::pgs::encode(&subs, pw16, ph16, format, rate).map_err(|e| ExportError::Encode(format!("Blu-ray subtitles: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_premultiplied_pixel_becomes_straight_8_bit() {
        let o = Overlay { x: 2, y: 1, w: 2, h: 1, px: vec![0.25, 0.25, 0.25, 0.5, 0.0, 0.0, 0.0, 0.0] };
        let (x, y, b) = bitmap_of(&o, 10, 10).unwrap();
        assert_eq!((x, y, b.width, b.height), (2, 1, 2, 1));
        assert_eq!(&b.rgba[..4], &[128, 128, 128, 128]);
        assert_eq!(&b.rgba[4..], &[0, 0, 0, 0]);
    }

    #[test]
    fn an_overlay_outside_the_picture_is_cut_and_an_empty_one_dropped() {
        let o = Overlay { x: -1, y: 0, w: 3, h: 1, px: vec![1.0; 12] };
        let (x, _, b) = bitmap_of(&o, 10, 10).unwrap();
        assert_eq!((x, b.width), (0, 2));
        assert!(bitmap_of(&Overlay { x: 0, y: 0, w: 1, h: 1, px: vec![0.0; 4] }, 10, 10).is_none());
        assert!(bitmap_of(&Overlay { x: 20, y: 0, w: 1, h: 1, px: vec![1.0; 4] }, 10, 10).is_none());
    }
}
