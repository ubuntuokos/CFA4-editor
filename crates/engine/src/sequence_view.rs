//! `sequence.inspect` filtering and paging (CFA4-APP-CONTEXT-MODE-001 C1b, ADR 0017).
//!
//! A 200-clip sequence is about 417 KB of JSON, which fills a small context window in one call.
//! `sequence.inspect` therefore accepts a view: which track, which time range, which clip fields,
//! a page (`limit` / `offset`) and a counts-only `summary`. **Without any of these parameters the
//! reply is exactly what it always was** (no `page` key, every clip and field); a client that never
//! sends them sees no change.
//!
//! | parameter | meaning |
//! |---|---|
//! | `item` | the sequence to inspect (default: the active one), as before |
//! | `track` | only this track: an id, or `"V1"` / `"A2"` (kind and 1-based number) |
//! | `range` | `{"start": tick?, "end": tick?}`: only clips that overlap it (`start < end`) |
//! | `fields` | the clip keys to report, e.g. `["name","start","duration"]`; `clip` is always kept |
//! | `limit` / `offset` | a page of the matching clips: video tracks first, then audio, in track and time order; `limit` is 1..=[`MAX_LIMIT`] |
//! | `summary` | no clips and no transitions, only `itemCount` / `transitionCount` per track |
//!
//! A view adds `page: {total, offset, limit, returned, next}` (`next` is the `offset` of the next
//! page, or null on the last one) and `itemCount` on every track. Every track stays listed (an
//! empty `items` when nothing of it matches) so the index of a track in `video` / `audio` does not
//! change, except with `track`, which lists that one track only.
//!
//! Every number is hostile input: counts and offsets are checked `u32`, ticks are integers, an
//! unknown track or field is an error that names what is accepted, never a silent empty result.

use std::collections::BTreeSet;

use cfa4_project::{ClipId, Sequence, Track, TrackId, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{bad, checked_u32_p};
use crate::{EngineError, Result};

const CMD: &str = "sequence.inspect";

/// The largest page `limit` accepts: a page this size is still a few hundred KB, so a larger value
/// would only defeat the purpose.
pub const MAX_LIMIT: u32 = 1000;

/// The keys of a clip in the `sequence.inspect` reply: the `fields` that may be asked for.
pub const CLIP_FIELDS: &[&str] = &[
    "clip",
    "item",
    "name",
    "start",
    "duration",
    "startFrame",
    "durationFrames",
    "sourceIn",
    "speed",
    "reverse",
    "frameHold",
    "end",
    "endFrame",
    "sourceOut",
    "gainDb",
    "audioStream",
    "enabled",
    "link",
    "label",
    "nested",
    "multicam",
    "cameras",
    "effects",
    "volume",
    "narration",
];

/// What the caller asked to see of the sequence (see the module docs).
#[derive(Debug, Default)]
pub struct InspectView {
    track: Option<TrackId>,
    range: Option<(Option<Tick>, Option<Tick>)>,
    fields: Option<BTreeSet<String>>,
    limit: Option<usize>,
    offset: usize,
    summary: bool,
}

/// The clips of the view, chosen before any JSON is built.
pub struct Selection {
    page: BTreeSet<ClipId>,
    total: usize,
    returned: usize,
}

impl InspectView {
    /// The view the params ask for; `Ok(None)` when they ask for none, which is the unchanged,
    /// complete reply. `q` is the sequence being inspected (a `track` is resolved against it, not
    /// against the active sequence).
    pub fn parse(q: &Sequence, p: &Value) -> Result<Option<Self>> {
        let present = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
        if !["track", "range", "fields", "limit", "offset", "summary"].iter().any(|k| present(k)) {
            return Ok(None);
        }
        let mut v = InspectView::default();
        if let Some(t) = p.get("track").filter(|t| !t.is_null()) {
            v.track = Some(resolve_track(q, t)?);
        }
        if let Some(r) = p.get("range").filter(|r| !r.is_null()) {
            let obj = r.as_object().ok_or_else(|| bad(CMD, "`range` must be an object {\"start\": tick, \"end\": tick}"))?;
            if let Some(k) = obj.keys().find(|k| !matches!(k.as_str(), "start" | "end")) {
                return Err(bad(CMD, format!("unknown key `{k}` in `range`; expected: start, end")));
            }
            let tick = |k: &str| match obj.get(k).filter(|x| !x.is_null()) {
                None => Ok(None),
                Some(x) => x.as_i64().map(|t| Some(Tick(t))).ok_or_else(|| bad(CMD, format!("`range.{k}` must be an integer tick"))),
            };
            let (start, end) = (tick("start")?, tick("end")?);
            if let (Some(a), Some(b)) = (start, end)
                && a >= b
            {
                return Err(bad(CMD, format!("`range` is empty: start {} is not before end {}", a.0, b.0)));
            }
            v.range = Some((start, end));
        }
        if let Some(f) = p.get("fields").filter(|f| !f.is_null()) {
            let list = f.as_array().ok_or_else(|| bad(CMD, "`fields` must be an array of clip key names"))?;
            let mut keep = BTreeSet::new();
            for name in list {
                let name = name.as_str().ok_or_else(|| bad(CMD, "`fields` must hold strings"))?;
                if !CLIP_FIELDS.contains(&name) {
                    return Err(bad(CMD, format!("unknown clip field `{name}`; expected: {}", CLIP_FIELDS.join(", "))));
                }
                keep.insert(name.to_string());
            }
            keep.insert("clip".to_string());
            v.fields = Some(keep);
        }
        if let Some(n) = checked_u32_p(p, "limit", CMD)? {
            if n == 0 || n > MAX_LIMIT {
                return Err(bad(CMD, format!("`limit` must be 1..={MAX_LIMIT}, got {n}")));
            }
            v.limit = Some(n as usize);
        }
        v.offset = checked_u32_p(p, "offset", CMD)?.unwrap_or(0) as usize;
        if let Some(s) = p.get("summary").filter(|s| !s.is_null()) {
            v.summary = s.as_bool().ok_or_else(|| bad(CMD, "`summary` must be true or false"))?;
        }
        Ok(Some(v))
    }

    /// Whether the clip passes the track and range filters (before paging).
    fn matches(&self, t: &Track, i: &TrackItem) -> bool {
        self.track.is_none_or(|id| id == t.id) && self.overlaps(i.start, i.end())
    }

    fn overlaps(&self, start: Tick, end: Tick) -> bool {
        match self.range {
            None => true,
            Some((a, b)) => a.is_none_or(|a| end > a) && b.is_none_or(|b| start < b),
        }
    }

    /// Which tracks the reply lists: all, or only the asked-for one.
    pub fn lists(&self, t: &Track) -> bool {
        self.track.is_none_or(|id| id == t.id)
    }

    pub fn summary(&self) -> bool {
        self.summary
    }

    /// Choose the clips of the page: filter, then count, then slice. Video tracks come first, then
    /// audio, each in its own item order, so the same params give the same page.
    pub fn select(&self, q: &Sequence) -> Selection {
        let mut page = BTreeSet::new();
        let mut total = 0usize;
        for t in q.video_tracks.iter().chain(q.audio_tracks.iter()) {
            for i in t.items.iter().filter(|i| self.matches(t, i)) {
                let at = total;
                total = total.saturating_add(1);
                let in_page = at >= self.offset && self.limit.is_none_or(|l| at - self.offset < l);
                if in_page && !self.summary {
                    page.insert(i.id);
                }
            }
        }
        let returned = if self.summary { 0 } else { total.saturating_sub(self.offset).min(self.limit.unwrap_or(usize::MAX)) };
        Selection { page, total, returned }
    }

    /// Whether the clip is in the page.
    pub fn keeps(&self, sel: &Selection, i: &TrackItem) -> bool {
        sel.page.contains(&i.id)
    }

    /// A transition goes with every page that holds one of its clips; a transition with no clip at
    /// all (fade from / to nothing) goes with the first page. Paging off, only the range counts.
    pub fn keeps_transition(&self, sel: &Selection, start: Tick, duration: Tick, from: Option<ClipId>, to: Option<ClipId>) -> bool {
        if self.summary || !self.overlaps(start, Tick(start.0.saturating_add(duration.0))) {
            return false;
        }
        if self.limit.is_none() && self.offset == 0 {
            return true;
        }
        match (from, to) {
            (None, None) => self.offset == 0,
            _ => from.is_some_and(|c| sel.page.contains(&c)) || to.is_some_and(|c| sel.page.contains(&c)),
        }
    }

    /// Trim a clip's JSON to the asked-for `fields`.
    pub fn trim(&self, clip: &mut Value) {
        if let (Some(keep), Some(map)) = (&self.fields, clip.as_object_mut()) {
            map.retain(|k, _| keep.contains(k));
        }
    }

    /// The `page` block of the reply.
    pub fn page(&self, sel: &Selection) -> Value {
        let end = self.offset.saturating_add(sel.returned);
        let next = (!self.summary && sel.returned > 0 && end < sel.total).then_some(end);
        json!({"total": sel.total, "offset": self.offset, "limit": self.limit, "returned": sel.returned, "next": next})
    }
}

/// A track id, or "V1" / "A2", in `q`; anything else (or a track `q` lacks) is an error.
fn resolve_track(q: &Sequence, v: &Value) -> Result<TrackId> {
    let found = match v.as_u64() {
        Some(id) => q.track(TrackId(id)).map(|t| t.id),
        None => v.as_str().and_then(|name| {
            let mut chars = name.chars();
            let tracks = match chars.next()? {
                'v' | 'V' => &q.video_tracks,
                'a' | 'A' => &q.audio_tracks,
                _ => return None,
            };
            let n: usize = chars.as_str().parse().ok()?;
            tracks.get(n.checked_sub(1)?).map(|t| t.id)
        }),
    };
    let named = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
    found.ok_or_else(|| EngineError::BadParams { cmd: CMD.into(), msg: format!("no track {named} in this sequence (`track`)") })
}
