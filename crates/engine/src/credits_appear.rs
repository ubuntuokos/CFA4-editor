//! F10-C21a: credits that appear when a word is heard, a narration cue comes or the playhead
//! reaches a timeline marker (the `Appear At` column, [`cfa4_credits::sheet::Appear`]).
//!
//! The moments are looked up on the active sequence each time the credits are placed or
//! refreshed, so the binding lives in the spreadsheet and follows a regenerated narration:
//!
//! - **words:** the narration clips' own word times ([`cfa4_project::Narration::words`]), else
//!   the transcript's; the first time the words are heard after the moment before (sheet order)
//!   and after the credits start, compared without case and punctuation;
//! - **cues:** the narration scripts' `[cue name]` markers;
//! - **markers:** the sequence's timeline markers, by name (no AI needed).
//!
//! A page whose first block is bound starts at that moment (the pages after it move with it); on
//! a card page every other bound block is hidden until its moment. A moment that is not found,
//! comes before the page can start or after it has ended leaves the element where it was, with a
//! warning.

use cfa4_credits::sheet::{Appear, Warning};
use cfa4_credits::{Behaviour, Credits, Laid};
use cfa4_project::{EffectInstance, Interpolation, Keyframe, Param, ParamValue};
use cfa4_time::Tick;

use crate::Session;

/// The moments on the active sequence that `Appear At` cells can name.
#[derive(Default)]
pub(crate) struct Moments {
    /// Heard words (compared form) with their start, in time order.
    words: Vec<(String, Tick)>,
    cues: Vec<(String, Tick)>,
    markers: Vec<(String, Tick)>,
}

/// Most words looked through (a bound against hostile projects; a long narration is far less).
const MAX_WORDS: usize = 200_000;

/// The compared form of a word: lower case, letters and digits only.
fn plain(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Moments {
    pub(crate) fn of(s: &Session) -> Moments {
        let Some(q) = s.active_sequence() else { return Moments::default() };
        let mut m = Moments::default();
        for it in q.audio_tracks.iter().flat_map(|t| t.items.iter()).filter(|it| it.enabled) {
            let Some(n) = s.project.narrations.get(&it.item) else { continue };
            if it.reverse || it.frame_hold.is_some() || !(it.speed.is_finite() && it.speed > 0.0) {
                continue;
            }
            for w in crate::narration::timeline_words(n, it) {
                m.words.push((plain(&w.text), w.start));
            }
            let to_timeline = |t: Tick| it.start + Tick(((t - it.source_in).0 as f64 / it.speed).round() as i64);
            for c in &n.cues {
                let at = to_timeline(c.time);
                if at >= it.start && at < it.end() {
                    m.cues.push((c.name.trim().to_lowercase(), at));
                }
            }
        }
        if m.words.is_empty() {
            m.words = crate::transcript::sequence_words(s).into_iter().map(|w| (plain(&w.text), w.start)).collect();
        }
        m.words.retain(|(w, _)| !w.is_empty());
        m.words.truncate(MAX_WORDS);
        m.words.sort_by_key(|w| w.1);
        m.cues.sort_by_key(|c| c.1);
        m.markers = q.markers.iter().map(|k| (k.name.trim().to_lowercase(), k.start)).collect();
        m.markers.sort_by_key(|k| k.1);
        m
    }

    /// When `a` happens: words at or after `after`; cues and markers by name (the first at or
    /// after `after`, else the first).
    fn find(&self, a: &Appear, after: Tick) -> Option<Tick> {
        let named = |list: &[(String, Tick)], name: &str| {
            let name = name.trim().to_lowercase();
            let mut all = list.iter().filter(|(n, _)| *n == name);
            let first = all.clone().next().map(|x| x.1);
            all.find(|(_, t)| *t >= after).map(|x| x.1).or(first)
        };
        match a {
            Appear::Words(text) => {
                let want: Vec<String> = text.split_whitespace().map(plain).filter(|w| !w.is_empty()).take(50).collect();
                let first = want.first()?;
                let start = self.words.partition_point(|(_, t)| *t < after);
                (start..self.words.len())
                    .find(|&i| {
                        self.words.get(i).is_some_and(|(w, _)| w == first)
                            && want.iter().enumerate().all(|(k, x)| self.words.get(i + k).is_some_and(|(w, _)| w == x))
                    })
                    .and_then(|i| self.words.get(i).map(|w| w.1))
            }
            Appear::Cue(name) => named(&self.cues, name),
            Appear::Marker(name) => named(&self.markers, name),
        }
    }
}

/// When the last narration on the active sequence stops speaking (its last word's end, else its
/// clip's end), on the timeline.
pub(crate) fn narration_end(s: &Session) -> Option<Tick> {
    let q = s.active_sequence()?;
    q.audio_tracks
        .iter()
        .flat_map(|t| t.items.iter())
        .filter(|it| it.enabled)
        .filter_map(|it| {
            let n = s.project.narrations.get(&it.item)?;
            let words = crate::narration::timeline_words(n, it);
            Some(words.iter().map(|w| w.end).max().unwrap_or_else(|| it.end()).min(it.end()))
        })
        .max()
}

fn what(a: &Appear) -> String {
    match a {
        Appear::Words(w) => format!("\"{w}\""),
        Appear::Cue(c) => format!("[{c}]"),
        Appear::Marker(m) => format!("#{m}"),
    }
}

fn card_like(b: Behaviour) -> bool {
    !matches!(b, Behaviour::Scroll | Behaviour::Crawl)
}

/// Hide `e` until `at` (clip time), then show it as it was.
fn hide_until(e: &mut EffectInstance, at: Tick) {
    let old = e.params.get("opacity").cloned().unwrap_or_else(|| Param::new(ParamValue::Float(100.0)));
    let shown = old.f64_at(at);
    let kf =
        |time: Tick, v: f64, interp: Interpolation| Keyframe { time, value: ParamValue::Float(v), interp, out_influence: 1.0 / 3.0, in_influence: 1.0 / 3.0 };
    let mut keys = vec![kf(Tick::ZERO, 0.0, Interpolation::Hold), kf(at, shown, Interpolation::Linear)];
    keys.extend(old.keyframes.into_iter().filter(|k| k.time > at));
    e.params.insert("opacity".into(), Param { value: ParamValue::Float(shown), keyframes: keys });
}

/// Apply the `Appear At` moments of `credits` to `laid`, placed from `start`: the start of the
/// credits (when the first page is bound) and the gaps before bound pages grow, and bound blocks
/// of card pages are hidden until their moment. Returns the new start and what could not be done.
pub(crate) fn bind(s: &Session, credits: &Credits, laid: &mut Laid, start: Tick) -> (Tick, Vec<Warning>) {
    let bound: Vec<(usize, usize, &Appear)> =
        credits.pages.iter().flat_map(|p| p.blocks.iter()).filter_map(|b| b.appear.as_ref().map(|(row, a)| (b.row, *row, a))).collect();
    let mut notes = Vec::new();
    if bound.is_empty() {
        return (start, notes);
    }
    let moments = Moments::of(s);
    let rate = s.sequence_rate();
    let mut start = start;
    let mut t = start;
    let mut after = start;
    let mut used = vec![false; bound.len()];
    for i in 0..laid.pages.len() {
        let Some(pg) = laid.pages.get(i) else { break };
        let (behaviour, duration, gap_after) = (pg.behaviour, pg.duration, pg.gap_after);
        // the page's bound blocks, in the order their layers come
        let mut here: Vec<(usize, usize)> = Vec::new();
        for r in &pg.layer_rows {
            if let Some(k) = bound.iter().position(|(row, _, _)| row == r)
                && !used.get(k).copied().unwrap_or(true)
                && !here.iter().any(|(x, _)| *x == k)
            {
                here.push((k, *r));
            }
        }
        let first_row = pg.layer_rows.first().copied();
        let mut page_start = if i == 0 { start } else { t };
        for (n, (k, block_row)) in here.iter().enumerate() {
            if let Some(u) = used.get_mut(*k) {
                *u = true;
            }
            let Some((_, cell_row, a)) = bound.get(*k) else { continue };
            // the credits' first moment may have moved earlier (a regenerated narration)
            let found = moments.find(a, after).or_else(|| if i == 0 && n == 0 { moments.find(a, Tick::ZERO) } else { None });
            let Some(at) = found else {
                notes.push(Warning {
                    row: *cell_row,
                    message: format!("`{w}` is not heard or marked on the timeline; the block stays where it was", w = what(a)),
                });
                continue;
            };
            let at = rate.snap(at);
            let page_level = Some(*block_row) == first_row || !card_like(behaviour);
            if page_level && n == 0 {
                if i == 0 {
                    // the credits start with their first page's moment, earlier or later than
                    // asked (so a regenerated narration moves them either way)
                    start = at;
                    page_start = at;
                } else if at < page_start {
                    notes
                        .push(Warning { row: *cell_row, message: format!("`{w}` comes before its page can start; the page starts at its place", w = what(a)) });
                } else {
                    // the gap before the page grows (the credits start later, for the first)
                    let delay = Tick(at.0.saturating_sub(page_start.0));
                    if let Some(prev) = i.checked_sub(1).and_then(|j| laid.pages.get_mut(j)) {
                        prev.gap_after = Tick(prev.gap_after.0.saturating_add(delay.0));
                    }
                    page_start = at;
                }
                after = after.max(at);
            } else if !card_like(behaviour) {
                notes.push(Warning {
                    row: *cell_row,
                    message: format!("on a roll or crawl only the page's first moment counts; `{w}` is ignored", w = what(a)),
                });
            } else {
                let local = Tick(at.0.saturating_sub(page_start.0));
                if at < page_start {
                    notes.push(Warning { row: *cell_row, message: format!("`{w}` comes before its page starts; the block shows with the page", w = what(a)) });
                } else if local >= duration {
                    notes
                        .push(Warning { row: *cell_row, message: format!("`{w}` comes after its page has ended; the block shows with the page", w = what(a)) });
                } else if let Some(pg) = laid.pages.get_mut(i) {
                    let rows = pg.layer_rows.clone();
                    for (e, r) in pg.layers.iter_mut().zip(rows) {
                        if r == *block_row {
                            hide_until(e, local);
                        }
                    }
                    after = after.max(at);
                }
            }
        }
        t = rate.snap(Tick(page_start.0.saturating_add(duration.0).saturating_add(gap_after.0).max(0)));
    }
    for ((_, cell_row, a), u) in bound.iter().zip(used) {
        if !u {
            notes.push(Warning { row: *cell_row, message: format!("`{w}`: its block is not on a page", w = what(a)) });
        }
    }
    (start, notes)
}
