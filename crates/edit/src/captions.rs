//! Caption edits.
//!
//! Captions live on caption tracks ([`CaptionTrack`]); like track items they never overlap. Every
//! function validates first and returns an error leaving the sequence untouched, or applies the
//! whole edit. Locked caption tracks refuse edits. Sync-locked caption tracks follow insert and
//! extract edits on the media tracks (see [`crate::insert`] / [`crate::extract`]).

use cfa4_project::{Caption, CaptionStyle, CaptionTrack, ClipId, CueExt, MAX_NAMED_STYLES, NamedStyle, Sequence, TrackId, new_cue_uuid};
use cfa4_time::{Tick, TimeRange};

use crate::{Edge, EditCtx, EditError, Result};

/// Default duration of a new caption (Premiere uses about three seconds).
pub const DEFAULT_SECONDS: i64 = 3;

fn track_mut(seq: &mut Sequence, id: TrackId) -> Result<&mut CaptionTrack> {
    let t = seq.caption_track_mut(id).ok_or(EditError::NoTrack(id))?;
    if t.locked {
        return Err(EditError::Locked);
    }
    Ok(t)
}

/// Refuse to touch a cue whose `edit_lock` is on (only `set_caption_meta` may turn it off).
fn check_cue_unlocked(tr: &CaptionTrack, id: ClipId) -> Result<()> {
    if tr.caption(id).is_some_and(|c| c.ext.edit_lock) {
        return Err(EditError::Other("caption is edit-locked".into()));
    }
    Ok(())
}

fn owner(seq: &Sequence, id: ClipId) -> Result<TrackId> {
    seq.find_caption(id).map(|(t, _)| t).ok_or(EditError::NoItem(id))
}

/// Previous end / next start around caption `id` on its track.
fn neighbours(t: &CaptionTrack, id: ClipId) -> (Tick, Tick) {
    let i = t.captions.iter().position(|c| c.id == id).unwrap_or(0);
    let prev = if i > 0 { t.captions[i - 1].end() } else { Tick::ZERO };
    let next = t.captions.get(i + 1).map(|c| c.start).unwrap_or(Tick::MAX);
    (prev, next)
}

/// Add a caption at `start`. The duration is cut short at the next caption; fails if a caption
/// already covers `start` or less than one frame would remain.
pub fn add_caption(seq: &mut Sequence, track: TrackId, start: Tick, duration: Tick, text: &str, ctx: &mut EditCtx<'_>) -> Result<ClipId> {
    let start = start.max(Tick::ZERO);
    let t = track_mut(seq, track)?;
    if t.caption_at(start).is_some() {
        return Err(EditError::Other("a caption already covers this time".into()));
    }
    let next = t.captions.iter().map(|c| c.start).filter(|s| *s > start).min().unwrap_or(Tick::MAX);
    let dur = duration.min(next - start);
    if dur < ctx.min_duration {
        return Err(EditError::TooShort);
    }
    let id = ClipId(ctx.alloc());
    t.captions.push(Caption {
        id,
        start,
        duration: dur,
        text: text.to_string(),
        speaker: None,
        cue_id: None,
        settings: String::new(),
        ext: CueExt { cue_uuid: new_cue_uuid(), ..Default::default() },
    });
    t.sort();
    Ok(id)
}

/// Split caption `id` at `t` (strictly inside it); both halves keep the text. Returns the new
/// (right) caption.
pub fn split_caption(seq: &mut Sequence, id: ClipId, t: Tick, ctx: &mut EditCtx<'_>) -> Result<ClipId> {
    let tid = owner(seq, id)?;
    let min = ctx.min_duration;
    let new_id = ClipId(ctx.alloc());
    let tr = track_mut(seq, tid)?;
    check_cue_unlocked(tr, id)?;
    let c = tr.caption_mut(id).ok_or(EditError::NoItem(id))?;
    if t - c.start < min || c.end() - t < min {
        return Err(EditError::TooShort);
    }
    let mut right = c.clone();
    right.id = new_id;
    right.start = t;
    right.duration = c.end() - t;
    right.cue_id = None;
    let left_len = t - c.start;
    right.ext.renew_uuid();
    right.ext.clip_words(left_len, right.duration);
    c.ext.clip_words(Tick::ZERO, left_len);
    c.duration = left_len;
    tr.captions.push(right);
    tr.sort();
    Ok(new_id)
}

/// Split every caption strictly containing `t` on unlocked caption tracks (all when `tracks` is
/// empty). Returns the new captions.
pub fn split_captions_at(seq: &mut Sequence, tracks: &[TrackId], t: Tick, ctx: &mut EditCtx<'_>) -> Vec<ClipId> {
    let ids: Vec<ClipId> = seq
        .caption_tracks
        .iter()
        .filter(|tr| !tr.locked && (tracks.is_empty() || tracks.contains(&tr.id)))
        .filter_map(|tr| tr.caption_at(t).filter(|c| c.start < t).map(|c| c.id))
        .collect();
    ids.into_iter().filter_map(|id| split_caption(seq, id, t, ctx).ok()).collect()
}

/// Merge captions on one track into the first: it spans from the first start to the last end and
/// joins the texts with line breaks. The captions must be consecutive (none in between).
pub fn merge_captions(seq: &mut Sequence, ids: &[ClipId]) -> Result<ClipId> {
    if ids.len() < 2 {
        return Err(EditError::Nothing);
    }
    let tid = owner(seq, ids[0])?;
    for id in ids {
        if owner(seq, *id)? != tid {
            return Err(EditError::Other("captions to merge must be on one track".into()));
        }
    }
    let tr = track_mut(seq, tid)?;
    for id in ids {
        check_cue_unlocked(tr, *id)?;
    }
    let mut idx: Vec<usize> = ids.iter().filter_map(|id| tr.captions.iter().position(|c| c.id == *id)).collect();
    idx.sort_unstable();
    idx.dedup();
    if idx.windows(2).any(|w| w[1] != w[0] + 1) {
        return Err(EditError::Other("captions to merge must be next to each other".into()));
    }
    let (Some(&first), Some(&last)) = (idx.first(), idx.last()) else {
        return Err(EditError::Nothing);
    };
    let end = tr.captions[last].end();
    let text: Vec<String> = idx.iter().map(|&i| tr.captions[i].text.trim().to_string()).filter(|t| !t.is_empty()).collect();
    let keep = tr.captions[first].id;
    let first_start = tr.captions[first].start;
    let joined: Vec<(Tick, Vec<cfa4_project::WordTime>)> =
        (first + 1..=last).map(|i| (tr.captions[i].start - first_start, tr.captions[i].ext.word_times.clone())).collect();
    let c = &mut tr.captions[first];
    c.duration = end - c.start;
    c.text = text.join("\n");
    for (by, w) in &joined {
        c.ext.append_words(w, *by);
    }
    tr.captions.drain(first + 1..=last);
    Ok(keep)
}

/// Change a caption's text and/or speaker.
pub fn set_caption(seq: &mut Sequence, id: ClipId, text: Option<&str>, speaker: Option<Option<&str>>) -> Result<()> {
    let tid = owner(seq, id)?;
    let tr = track_mut(seq, tid)?;
    check_cue_unlocked(tr, id)?;
    let c = tr.caption_mut(id).ok_or(EditError::NoItem(id))?;
    if let Some(t) = text {
        c.text = t.replace("\r\n", "\n");
    }
    if let Some(s) = speaker {
        c.speaker = s.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    }
    Ok(())
}

/// Most extreme `layer` value accepted (ASS layers are small integers; the bound keeps hostile
/// input from producing absurd sort keys).
pub const MAX_LAYER: i32 = 100_000;

/// What [`set_caption_meta`] changes. `None` leaves a field alone; `style: Some(None)` clears the
/// style name.
#[derive(Default, Clone, Debug)]
pub struct CueMeta {
    pub style: Option<Option<String>>,
    pub layer: Option<i32>,
    pub review: Option<cfa4_project::ReviewState>,
    pub edit_lock: Option<bool>,
}

/// Change a cue's style name, layer, review state and edit lock. The style must be one of the
/// track's named styles. A locked cue accepts only an `edit_lock` change.
pub fn set_caption_meta(seq: &mut Sequence, id: ClipId, meta: &CueMeta) -> Result<()> {
    let tid = owner(seq, id)?;
    let tr = track_mut(seq, tid)?;
    let locked = tr.caption(id).ok_or(EditError::NoItem(id))?.ext.edit_lock;
    if locked && (meta.style.is_some() || meta.layer.is_some() || meta.review.is_some()) {
        return Err(EditError::Other("caption is edit-locked".into()));
    }
    if let Some(Some(name)) = &meta.style
        && !tr.styles.iter().any(|s| &s.name == name)
    {
        return Err(EditError::Other(format!("no style named `{name}` on this track")));
    }
    if let Some(l) = meta.layer
        && !(-MAX_LAYER..=MAX_LAYER).contains(&l)
    {
        return Err(EditError::Other("layer out of range".into()));
    }
    let c = tr.caption_mut(id).ok_or(EditError::NoItem(id))?;
    if let Some(s) = &meta.style {
        c.ext.style_name.clone_from(s);
    }
    if let Some(l) = meta.layer {
        c.ext.layer = l;
    }
    if let Some(r) = meta.review {
        c.ext.review = r;
    }
    if let Some(e) = meta.edit_lock {
        c.ext.edit_lock = e;
    }
    Ok(())
}

/// Longest accepted named-style name, in characters.
pub const MAX_STYLE_NAME: usize = 128;

/// A style name ASS can carry: not empty, bounded, no control characters and no comma (ASS lines
/// are comma separated).
fn check_style_name(name: &str) -> Result<()> {
    if name.trim().is_empty() || name.trim() != name {
        return Err(EditError::Other("style name must not be empty or padded with spaces".into()));
    }
    if name.chars().count() > MAX_STYLE_NAME || name.chars().any(|c| c.is_control() || c == ',') {
        return Err(EditError::Other("style name is too long or has a comma or control character".into()));
    }
    Ok(())
}

/// Add a named style to a track. The name must be new.
pub fn add_named_style(seq: &mut Sequence, track: TrackId, name: &str, style: CaptionStyle) -> Result<()> {
    check_style_name(name)?;
    let tr = track_mut(seq, track)?;
    if tr.styles.iter().any(|s| s.name == name) {
        return Err(EditError::Other(format!("a style named `{name}` already exists")));
    }
    if tr.styles.len() >= MAX_NAMED_STYLES {
        return Err(EditError::Other("too many named styles".into()));
    }
    tr.styles.push(NamedStyle { name: name.to_string(), style });
    Ok(())
}

/// Replace a named style's values and optionally rename it; cues that use it follow the new name
/// (an edit-locked cue keeps its content, only the reference moves with the name).
pub fn replace_named_style(seq: &mut Sequence, track: TrackId, name: &str, new_name: Option<&str>, style: CaptionStyle) -> Result<()> {
    let tr = track_mut(seq, track)?;
    let i = tr.styles.iter().position(|s| s.name == name).ok_or_else(|| EditError::Other(format!("no style named `{name}` on this track")))?;
    if let Some(n) = new_name.filter(|n| *n != name) {
        check_style_name(n)?;
        if tr.styles.iter().any(|s| s.name == n) {
            return Err(EditError::Other(format!("a style named `{n}` already exists")));
        }
        for c in &mut tr.captions {
            if c.ext.style_name.as_deref() == Some(name) {
                c.ext.style_name = Some(n.to_string());
            }
        }
        tr.styles[i].name = n.to_string();
    }
    tr.styles[i].style = style;
    Ok(())
}

/// Delete a named style. Cues that used it fall back to the track style; the call is refused when
/// an edit-locked cue uses it. Returns how many cues were reassigned.
pub fn delete_named_style(seq: &mut Sequence, track: TrackId, name: &str) -> Result<usize> {
    let tr = track_mut(seq, track)?;
    let i = tr.styles.iter().position(|s| s.name == name).ok_or_else(|| EditError::Other(format!("no style named `{name}` on this track")))?;
    if tr.captions.iter().any(|c| c.ext.edit_lock && c.ext.style_name.as_deref() == Some(name)) {
        return Err(EditError::Other("an edit-locked caption uses this style".into()));
    }
    let mut n = 0;
    for c in &mut tr.captions {
        if c.ext.style_name.as_deref() == Some(name) {
            c.ext.style_name = None;
            n += 1;
        }
    }
    tr.styles.remove(i);
    Ok(n)
}

/// Set a caption's in and out points directly (Captions panel timecode fields).
pub fn set_caption_times(seq: &mut Sequence, id: ClipId, start: Tick, end: Tick, ctx: &EditCtx<'_>) -> Result<()> {
    let tid = owner(seq, id)?;
    let tr = track_mut(seq, tid)?;
    check_cue_unlocked(tr, id)?;
    if end - start < ctx.min_duration || start < Tick::ZERO {
        return Err(EditError::TooShort);
    }
    if tr.captions.iter().any(|c| c.id != id && c.start < end && start < c.end()) {
        return Err(EditError::Other("captions would overlap".into()));
    }
    let c = tr.caption_mut(id).ok_or(EditError::NoItem(id))?;
    c.start = start;
    c.duration = end - start;
    c.ext.clip_words(Tick::ZERO, c.duration);
    tr.sort();
    Ok(())
}

/// Trim a caption edge by `delta`, limited by its neighbours and a one-frame minimum. Returns the
/// delta applied.
pub fn trim_caption(seq: &mut Sequence, id: ClipId, edge: Edge, delta: Tick, ctx: &EditCtx<'_>) -> Result<Tick> {
    let tid = owner(seq, id)?;
    let tr = track_mut(seq, tid)?;
    check_cue_unlocked(tr, id)?;
    let (prev, next) = neighbours(tr, id);
    let c = tr.caption_mut(id).ok_or(EditError::NoItem(id))?;
    let d = match edge {
        // bounds never cross: a caption already shorter than the minimum cannot shrink
        Edge::In => delta.clamp((prev - c.start).min(Tick::ZERO), (c.duration - ctx.min_duration).max(Tick::ZERO)),
        Edge::Out => delta.clamp((ctx.min_duration - c.duration).min(Tick::ZERO), (next - c.end()).max(Tick::ZERO)),
    };
    if d == Tick::ZERO {
        return Err(EditError::Nothing);
    }
    match edge {
        Edge::In => {
            c.start += d;
            c.duration -= d;
            c.ext.clip_words(d, c.duration);
        }
        Edge::Out => {
            c.duration += d;
            c.ext.clip_words(Tick::ZERO, c.duration);
        }
    }
    Ok(d)
}

/// Move captions by `delta`, clamped so they stay at or after zero and do not overlap captions
/// that are not moving. Returns the delta applied.
pub fn move_captions(seq: &mut Sequence, ids: &[ClipId], delta: Tick) -> Result<Tick> {
    let mut lo = Tick::MIN;
    let mut hi = Tick::MAX;
    let mut tracks = Vec::new();
    for id in ids {
        let tid = owner(seq, *id)?;
        let tr = seq.caption_track(tid).ok_or(EditError::NoTrack(tid))?;
        if tr.locked {
            return Err(EditError::Locked);
        }
        check_cue_unlocked(tr, *id)?;
        let c = tr.caption(*id).ok_or(EditError::NoItem(*id))?;
        lo = lo.max(-c.start);
        // nearest non-moving neighbours on each side
        for o in tr.captions.iter().filter(|o| !ids.contains(&o.id)) {
            if o.end() <= c.start {
                lo = lo.max(o.end() - c.start);
            } else if o.start >= c.end() {
                hi = hi.min(o.start - c.end());
            } else {
                return Err(EditError::Other("captions overlap".into()));
            }
        }
        if !tracks.contains(&tid) {
            tracks.push(tid);
        }
    }
    // a gap between moving and non-moving captions is jumped over only when it fits entirely
    let d = delta.clamp(lo.min(Tick::ZERO), hi.max(Tick::ZERO));
    if d == Tick::ZERO {
        return Err(EditError::Nothing);
    }
    for tid in tracks {
        let Some(tr) = seq.caption_track_mut(tid) else { continue };
        for c in tr.captions.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.start += d;
        }
        tr.sort();
    }
    Ok(d)
}

/// Place copies of `captions` on `track`, overwriting what lies under them (captions there are cut
/// back, split or removed), as Paste and Option-drag do. The copies keep their text, speaker and
/// settings at their own `start`/`duration`, and get new ids (returned in time order).
pub fn overwrite_captions(seq: &mut Sequence, track: TrackId, captions: &[Caption], ctx: &mut EditCtx<'_>) -> Result<Vec<ClipId>> {
    let min = ctx.min_duration;
    let mut placed: Vec<Caption> = captions.iter().filter(|c| c.duration >= min).cloned().collect();
    if placed.is_empty() {
        return Err(EditError::Nothing);
    }
    placed.sort_by_key(|c| c.start);
    if placed.first().is_some_and(|c| c.start < Tick::ZERO) {
        return Err(EditError::Other("captions cannot start before the sequence".into()));
    }
    if placed.windows(2).any(|w| w[0].end() > w[1].start) {
        return Err(EditError::Other("captions overlap".into()));
    }
    let tr = track_mut(seq, track)?;
    for c in &mut placed {
        c.id = ClipId(ctx.alloc());
        c.cue_id = None;
        // a pasted or duplicated cue is a new cue
        c.ext.renew_uuid();
    }
    for c in &placed {
        clear_range(tr, c.start, c.end(), min, ctx);
    }
    let ids = placed.iter().map(|c| c.id).collect();
    tr.captions.extend(placed);
    tr.sort();
    Ok(ids)
}

/// Clear `a..b` on a caption track without closing the gap: captions inside go, captions across an
/// edge are cut back, a caption across the whole range is split. Pieces shorter than `min` go.
fn clear_range(tr: &mut CaptionTrack, a: Tick, b: Tick, min: Tick, ctx: &mut EditCtx<'_>) {
    let mut out = Vec::with_capacity(tr.captions.len() + 1);
    for c in tr.captions.drain(..) {
        let (s, e) = (c.start, c.end());
        if e <= a || s >= b {
            out.push(c);
            continue;
        }
        let mut kept_left = false;
        if s < a && a - s >= min {
            let mut l = c.clone();
            l.duration = a - s;
            l.ext.clip_words(Tick::ZERO, l.duration);
            out.push(l);
            kept_left = true;
        }
        if e > b && e - b >= min {
            let mut r = c;
            if kept_left {
                r.id = ClipId(ctx.alloc());
                r.cue_id = None;
                r.ext.renew_uuid();
            }
            r.ext.clip_words(b - s, e - b);
            r.start = b;
            r.duration = e - b;
            out.push(r);
        }
    }
    tr.captions = out;
}

/// Delete captions. With `ripple`, later captions on the same track move left to close each gap.
pub fn delete_captions(seq: &mut Sequence, ids: &[ClipId], ripple: bool) -> Result<usize> {
    let mut n = 0;
    for id in ids {
        let tid = owner(seq, *id)?;
        if seq.caption_track(tid).is_some_and(|t| t.locked) {
            return Err(EditError::Locked);
        }
        if let Some(tr) = seq.caption_track(tid) {
            check_cue_unlocked(tr, *id)?;
        }
    }
    for tr in seq.caption_tracks.iter_mut().filter(|t| !t.locked) {
        let mut removed: Vec<TimeRange> = tr.captions.iter().filter(|c| ids.contains(&c.id)).map(Caption::range).collect();
        if removed.is_empty() {
            continue;
        }
        n += removed.len();
        tr.captions.retain(|c| !ids.contains(&c.id));
        if ripple {
            removed.sort_by_key(|r| std::cmp::Reverse(r.start));
            for r in removed {
                shift_from(tr, r.end(), -r.duration);
            }
        }
    }
    Ok(n)
}

/// Shift every caption starting at or after `at` by `delta`.
pub fn shift_from(tr: &mut CaptionTrack, at: Tick, delta: Tick) {
    for c in tr.captions.iter_mut().filter(|c| c.start >= at) {
        c.start += delta;
    }
}

/// Open a gap of `dur` at `at` (insert edit): a caption straddling `at` is split.
pub fn insert_gap(tr: &mut CaptionTrack, at: Tick, dur: Tick, ctx: &mut EditCtx<'_>) {
    if let Some(c) = tr.caption_at(at).filter(|c| c.start < at).cloned() {
        let mut right = c.clone();
        right.id = ClipId(ctx.alloc());
        right.start = at;
        right.duration = c.end() - at;
        right.cue_id = None;
        right.ext.renew_uuid();
        right.ext.clip_words(at - c.start, right.duration);
        if let Some(l) = tr.caption_mut(c.id) {
            l.duration = at - c.start;
            l.ext.clip_words(Tick::ZERO, l.duration);
        }
        tr.captions.push(right);
        tr.sort();
    }
    shift_from(tr, at, dur);
}

/// Remove `range` from a caption track (captions inside go, captions across it are cut) and close
/// the gap (extract).
pub fn extract_range(tr: &mut CaptionTrack, range: TimeRange) {
    let (a, b) = (range.start, range.end());
    let mut out = Vec::with_capacity(tr.captions.len());
    for mut c in tr.captions.drain(..) {
        let (s, e) = (c.start, c.end());
        if e <= a {
            out.push(c);
        } else if s >= b {
            c.start = s - range.duration;
            out.push(c);
        } else {
            // overlaps the range: keep what lies outside it, joined across the closed gap
            let left = (a - s).max(Tick::ZERO);
            let right = (e - b).max(Tick::ZERO);
            if left + right > Tick::ZERO {
                let mut joined = c.ext.clone();
                joined.clip_words(Tick::ZERO, left);
                let mut tail = c.ext.clone();
                tail.clip_words(b - s, right);
                joined.append_words(&tail.word_times, left);
                c.ext.word_times = joined.word_times;
                c.start = s.min(a);
                c.duration = left + right;
                out.push(c);
            }
        }
    }
    tr.captions = out;
    tr.sort();
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_project::CaptionFormat;

    fn seq_with(captions: &[(i64, i64, &str)]) -> (Sequence, TrackId) {
        let mut p = cfa4_project::Project::new("t");
        let sid = p.new_sequence("s", Default::default(), 1, 1, None);
        let mut seq = p.sequence(sid).unwrap().clone();
        let tid = TrackId(900);
        let mut tr = CaptionTrack::new(tid, "Subtitle".into(), CaptionFormat::Subtitle);
        for (i, (s, d, t)) in captions.iter().enumerate() {
            tr.captions.push(Caption {
                id: ClipId(1000 + i as u64),
                start: Tick(*s),
                duration: Tick(*d),
                text: t.to_string(),
                speaker: None,
                cue_id: None,
                settings: String::new(),
                ext: Default::default(),
            });
        }
        seq.caption_tracks.push(tr);
        (seq, tid)
    }

    fn ctx(next: &mut u64) -> EditCtx<'_> {
        static NONE: fn(cfa4_project::ItemId) -> Option<Tick> = |_| None;
        EditCtx { next_id: next, media_duration: &NONE, media_start: &|_| Tick::ZERO, min_duration: Tick(10) }
    }

    fn spans(seq: &Sequence, tid: TrackId) -> Vec<(i64, i64, String)> {
        seq.caption_track(tid).unwrap().captions.iter().map(|c| (c.start.0, c.end().0, c.text.clone())).collect()
    }

    #[test]
    fn add_clamps_to_next() {
        let (mut seq, tid) = seq_with(&[(100, 50, "b")]);
        let mut n = 1;
        let id = add_caption(&mut seq, tid, Tick(40), Tick(1000), "a", &mut ctx(&mut n)).unwrap();
        assert_eq!(seq.find_caption(id).unwrap().1.end(), Tick(100));
        assert!(add_caption(&mut seq, tid, Tick(120), Tick(10), "x", &mut ctx(&mut n)).is_err());
        assert!(add_caption(&mut seq, tid, Tick(95), Tick(10), "x", &mut ctx(&mut n)).is_err(), "would be shorter than min");
        assert!(seq.check().is_ok());
    }

    #[test]
    fn split_and_merge() {
        let (mut seq, tid) = seq_with(&[(0, 100, "hello"), (100, 50, "world")]);
        let mut n = 1;
        let r = split_caption(&mut seq, ClipId(1000), Tick(40), &mut ctx(&mut n)).unwrap();
        assert_eq!(spans(&seq, tid), vec![(0, 40, "hello".into()), (40, 100, "hello".into()), (100, 150, "world".into())]);
        assert!(split_caption(&mut seq, r, Tick(45), &mut ctx(&mut n)).is_err());
        let m = merge_captions(&mut seq, &[r, ClipId(1001)]).unwrap();
        assert_eq!(m, r);
        assert_eq!(spans(&seq, tid), vec![(0, 40, "hello".into()), (40, 150, "hello\nworld".into())]);
        // not adjacent
        let (mut seq, _) = seq_with(&[(0, 10, "a"), (20, 10, "b"), (40, 10, "c")]);
        assert!(merge_captions(&mut seq, &[ClipId(1000), ClipId(1002)]).is_err());
    }

    /// F3.3: named styles are added, renamed (cues follow), replaced and deleted (cues fall back).
    #[test]
    fn named_styles_add_rename_delete() {
        let (mut seq, tid) = seq_with(&[(0, 10, "a"), (20, 10, "b")]);
        let top = CaptionStyle { size: 30.0, ..Default::default() };
        add_named_style(&mut seq, tid, "Top", top.clone()).unwrap();
        assert!(add_named_style(&mut seq, tid, "Top", top.clone()).is_err(), "duplicate");
        for bad in ["", " x", "a,b", "a\nb"] {
            assert!(add_named_style(&mut seq, tid, bad, top.clone()).is_err(), "{bad:?}");
        }
        set_caption_meta(&mut seq, ClipId(1000), &CueMeta { style: Some(Some("Top".into())), ..Default::default() }).unwrap();
        set_caption_meta(&mut seq, ClipId(1001), &CueMeta { style: Some(Some("Top".into())), edit_lock: Some(true), ..Default::default() }).unwrap();
        add_named_style(&mut seq, tid, "Sign", top.clone()).unwrap();
        assert!(replace_named_style(&mut seq, tid, "Top", Some("Sign"), top.clone()).is_err(), "rename onto an existing name");
        replace_named_style(&mut seq, tid, "Top", Some("Up"), CaptionStyle { size: 44.0, ..Default::default() }).unwrap();
        let t = seq.caption_track(tid).unwrap();
        assert_eq!(t.styles[0].name, "Up");
        assert_eq!(t.styles[0].style.size, 44.0);
        assert!(t.captions.iter().all(|c| c.ext.style_name.as_deref() == Some("Up")), "locked cue follows the rename too");
        assert!(t.check_model().is_ok());
        assert!(replace_named_style(&mut seq, tid, "Nope", None, top.clone()).is_err());
        assert!(delete_named_style(&mut seq, tid, "Up").is_err(), "a locked cue uses it");
        set_caption_meta(&mut seq, ClipId(1001), &CueMeta { edit_lock: Some(false), ..Default::default() }).unwrap();
        assert_eq!(delete_named_style(&mut seq, tid, "Up").unwrap(), 2);
        let t = seq.caption_track(tid).unwrap();
        assert!(t.captions.iter().all(|c| c.ext.style_name.is_none()) && t.styles.len() == 1);
        assert!(t.check_model().is_ok());
        seq.caption_track_mut(tid).unwrap().locked = true;
        assert!(add_named_style(&mut seq, tid, "X", top).is_err(), "locked track");
    }

    #[test]
    fn trim_and_move_clamp() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a"), (150, 50, "b"), (300, 50, "c")]);
        let n = &mut 1;
        assert_eq!(trim_caption(&mut seq, ClipId(1001), Edge::In, Tick(-500), &ctx(n)).unwrap(), Tick(-50));
        assert_eq!(trim_caption(&mut seq, ClipId(1001), Edge::Out, Tick(500), &ctx(n)).unwrap(), Tick(100));
        assert_eq!(spans(&seq, tid)[1], (100, 300, "b".into()));
        assert_eq!(trim_caption(&mut seq, ClipId(1001), Edge::Out, Tick(-1000), &ctx(n)).unwrap(), Tick(-190));
        // move c left: stops at b's end (110)
        assert_eq!(move_captions(&mut seq, &[ClipId(1002)], Tick(-1000)).unwrap(), Tick(-190));
        assert_eq!(spans(&seq, tid)[2], (110, 160, "c".into()));
        // a cannot move right (b is flush against it); b and c move together freely
        assert_eq!(move_captions(&mut seq, &[ClipId(1000)], Tick(5)), Err(EditError::Nothing));
        assert_eq!(move_captions(&mut seq, &[ClipId(1001), ClipId(1002)], Tick(5)).unwrap(), Tick(5));
        assert_eq!(spans(&seq, tid)[1..], [(105, 115, "b".into()), (115, 165, "c".into())]);
        assert!(seq.check().is_ok());
    }

    fn with_words(seq: &mut Sequence, tid: TrackId, id: u64, uuid: &str, words: &[(i64, i64)]) {
        let c = seq.caption_track_mut(tid).unwrap().caption_mut(ClipId(id)).unwrap();
        c.ext.cue_uuid = uuid.into();
        c.ext.word_times = words.iter().map(|(s, e)| cfa4_project::WordTime { start: Tick(*s), end: Tick(*e), confidence: 1.0 }).collect();
    }

    fn words_of(seq: &Sequence, tid: TrackId, id: u64) -> Vec<(i64, i64)> {
        seq.caption_track(tid).unwrap().caption(ClipId(id)).unwrap().ext.word_times.iter().map(|w| (w.start.0, w.end.0)).collect()
    }

    #[test]
    fn split_gives_the_new_half_its_own_uuid_and_divides_the_word_times() {
        let (mut seq, tid) = seq_with(&[(0, 100, "hello world")]);
        with_words(&mut seq, tid, 1000, "A", &[(0, 30), (30, 70), (70, 100)]);
        let mut n = 1;
        let r = split_caption(&mut seq, ClipId(1000), Tick(50), &mut ctx(&mut n)).unwrap();
        let tr = seq.caption_track(tid).unwrap();
        assert_eq!(tr.caption(ClipId(1000)).unwrap().ext.cue_uuid, "A", "the left half keeps the identity");
        let right = &tr.caption(r).unwrap().ext.cue_uuid;
        assert!(!right.is_empty() && right != "A");
        // the word across the cut is clamped into both halves; offsets are from each cue's start
        assert_eq!(words_of(&seq, tid, 1000), vec![(0, 30), (30, 50)]);
        assert_eq!(words_of(&seq, tid, r.0), vec![(0, 20), (20, 50)]);
        assert!(seq.check().is_ok());
    }

    #[test]
    fn merge_joins_the_word_times_and_trim_moves_them() {
        let (mut seq, tid) = seq_with(&[(0, 40, "a"), (40, 60, "b")]);
        with_words(&mut seq, tid, 1000, "A", &[(0, 40)]);
        with_words(&mut seq, tid, 1001, "B", &[(10, 20), (20, 60)]);
        merge_captions(&mut seq, &[ClipId(1000), ClipId(1001)]).unwrap();
        assert_eq!(words_of(&seq, tid, 1000), vec![(0, 40), (50, 60), (60, 100)]);
        assert_eq!(seq.caption_track(tid).unwrap().caption(ClipId(1000)).unwrap().ext.cue_uuid, "A");
        let n = &mut 1;
        // trimming the in point by 55 drops the first words and rebases the rest
        trim_caption(&mut seq, ClipId(1000), Edge::In, Tick(55), &ctx(n)).unwrap();
        assert_eq!(words_of(&seq, tid, 1000), vec![(0, 5), (5, 45)]);
        trim_caption(&mut seq, ClipId(1000), Edge::Out, Tick(-20), &ctx(n)).unwrap();
        assert_eq!(words_of(&seq, tid, 1000), vec![(0, 5), (5, 25)]);
    }

    #[test]
    fn pasted_copies_are_new_cues_and_a_cut_right_piece_too() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a")]);
        with_words(&mut seq, tid, 1000, "A", &[(0, 100)]);
        let mut copy = seq.caption_track(tid).unwrap().captions[0].clone();
        copy.start = Tick(300);
        let mut n = 1;
        let ids = overwrite_captions(&mut seq, tid, &[copy], &mut ctx(&mut n)).unwrap();
        let pasted = seq.caption_track(tid).unwrap().caption(ids[0]).unwrap().ext.cue_uuid.clone();
        assert!(!pasted.is_empty() && pasted != "A");
        // a copy laid over the middle of a cue splits it: the right piece is a new cue
        let (mut seq, tid) = seq_with(&[(0, 100, "a")]);
        with_words(&mut seq, tid, 1000, "A", &[(0, 100)]);
        let mut over = seq.caption_track(tid).unwrap().captions[0].clone();
        over.start = Tick(40);
        over.duration = Tick(20);
        overwrite_captions(&mut seq, tid, &[over], &mut ctx(&mut n)).unwrap();
        let uu: std::collections::HashSet<String> = seq.caption_track(tid).unwrap().captions.iter().map(|c| c.ext.cue_uuid.clone()).collect();
        assert_eq!(uu.len(), 3, "left piece, pasted cue and right piece are three different cues");
        assert_eq!(words_of(&seq, tid, 1000), vec![(0, 40)]);
    }

    #[test]
    fn delete_ripple_and_sync() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a"), (100, 50, "b"), (200, 50, "c")]);
        delete_captions(&mut seq, &[ClipId(1001)], true).unwrap();
        assert_eq!(spans(&seq, tid), vec![(0, 100, "a".into()), (150, 200, "c".into())]);
        let mut n = 1;
        let tr = seq.caption_track_mut(tid).unwrap();
        insert_gap(tr, Tick(50), Tick(30), &mut ctx(&mut n));
        assert_eq!(spans(&seq, tid), vec![(0, 50, "a".into()), (80, 130, "a".into()), (180, 230, "c".into())]);
        let tr = seq.caption_track_mut(tid).unwrap();
        extract_range(tr, TimeRange::new(Tick(40), Tick(150)));
        assert_eq!(spans(&seq, tid), vec![(0, 40, "a".into()), (40, 80, "c".into())]);
    }

    #[test]
    fn overwrite_cuts_splits_and_removes_what_is_under() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a"), (100, 50, "b"), (200, 100, "c")]);
        let mut n = 1;
        let copy = |s: i64, d: i64, t: &str| Caption {
            id: ClipId(1),
            start: Tick(s),
            duration: Tick(d),
            text: t.into(),
            speaker: None,
            cue_id: Some("x".into()),
            settings: String::new(),
            ext: Default::default(),
        };
        // across a's tail and all of b; then inside c (c is split around it)
        let ids = overwrite_captions(&mut seq, tid, &[copy(60, 95, "x"), copy(230, 40, "y")], &mut ctx(&mut n)).unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(spans(&seq, tid), vec![(0, 60, "a".into()), (60, 155, "x".into()), (200, 230, "c".into()), (230, 270, "y".into()), (270, 300, "c".into())]);
        let tr = seq.caption_track(tid).unwrap();
        assert!(tr.captions.iter().all(|c| c.cue_id.is_none()));
        let seen: std::collections::HashSet<u64> = tr.captions.iter().map(|c| c.id.0).collect();
        assert_eq!(seen.len(), 5, "every piece has its own id");
        assert!(seq.check().is_ok());
        // a sliver under one frame is dropped, not kept
        let (mut seq, tid) = seq_with(&[(0, 100, "a")]);
        overwrite_captions(&mut seq, tid, &[copy(5, 90, "x")], &mut ctx(&mut n)).unwrap();
        assert_eq!(spans(&seq, tid), vec![(5, 95, "x".into())]);
        // hostile input: before zero, overlapping copies, nothing
        assert!(overwrite_captions(&mut seq, tid, &[copy(-5, 50, "x")], &mut ctx(&mut n)).is_err());
        assert!(overwrite_captions(&mut seq, tid, &[copy(0, 50, "x"), copy(40, 50, "y")], &mut ctx(&mut n)).is_err());
        assert_eq!(overwrite_captions(&mut seq, tid, &[], &mut ctx(&mut n)), Err(EditError::Nothing));
        seq.caption_track_mut(tid).unwrap().locked = true;
        assert_eq!(overwrite_captions(&mut seq, tid, &[copy(0, 50, "x")], &mut ctx(&mut n)), Err(EditError::Locked));
    }

    #[test]
    fn locked_refuses() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a")]);
        seq.caption_track_mut(tid).unwrap().locked = true;
        assert_eq!(set_caption(&mut seq, ClipId(1000), Some("x"), None), Err(EditError::Locked));
        assert_eq!(delete_captions(&mut seq, &[ClipId(1000)], false), Err(EditError::Locked));
    }

    #[test]
    fn cue_meta_sets_fields_and_checks_style() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a")]);
        let id = ClipId(1000);
        seq.caption_track_mut(tid).unwrap().styles.push(cfa4_project::NamedStyle { name: "Top".into(), style: Default::default() });
        let meta = CueMeta { style: Some(Some("Top".into())), layer: Some(3), review: Some(cfa4_project::ReviewState::Approved), edit_lock: None };
        set_caption_meta(&mut seq, id, &meta).unwrap();
        let c = seq.caption_track(tid).unwrap().caption(id).unwrap();
        assert_eq!((c.ext.style_name.as_deref(), c.ext.layer, c.ext.review), (Some("Top"), 3, cfa4_project::ReviewState::Approved));
        let bad = CueMeta { style: Some(Some("Nope".into())), ..Default::default() };
        assert!(set_caption_meta(&mut seq, id, &bad).is_err());
        let far = CueMeta { layer: Some(MAX_LAYER + 1), ..Default::default() };
        assert!(set_caption_meta(&mut seq, id, &far).is_err());
        let clear = CueMeta { style: Some(None), ..Default::default() };
        set_caption_meta(&mut seq, id, &clear).unwrap();
        assert!(seq.caption_track(tid).unwrap().caption(id).unwrap().ext.style_name.is_none());
    }

    #[test]
    fn edit_lock_blocks_every_edit_but_unlock() {
        let (mut seq, tid) = seq_with(&[(0, 100, "a"), (100, 100, "b")]);
        let id = ClipId(1000);
        let lock = CueMeta { edit_lock: Some(true), ..Default::default() };
        set_caption_meta(&mut seq, id, &lock).unwrap();
        let mut n = 1;
        assert!(set_caption(&mut seq, id, Some("x"), None).is_err());
        assert!(set_caption_times(&mut seq, id, Tick(0), Tick(50), &ctx(&mut n)).is_err());
        assert!(trim_caption(&mut seq, id, Edge::Out, Tick(-20), &ctx(&mut n)).is_err());
        assert!(move_captions(&mut seq, &[id], Tick(5)).is_err());
        assert!(split_caption(&mut seq, id, Tick(50), &mut ctx(&mut n)).is_err());
        assert!(merge_captions(&mut seq, &[id, ClipId(1001)]).is_err());
        assert!(delete_captions(&mut seq, &[id], false).is_err());
        assert!(set_caption_meta(&mut seq, id, &CueMeta { layer: Some(1), ..Default::default() }).is_err());
        assert_eq!(spans(&seq, tid), vec![(0, 100, "a".into()), (100, 200, "b".into())]);
        set_caption_meta(&mut seq, id, &CueMeta { edit_lock: Some(false), ..Default::default() }).unwrap();
        set_caption(&mut seq, id, Some("x"), None).unwrap();
    }
}
