// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Non-destructive score edits: the original document is never mutated.

use cfa4_time::Tick;

use crate::error::MidiError;
use crate::score::{MidiNote, ScoreDocument};
use crate::tempo::HitPoint;

/// Snap note starts (and optionally ends) to a Tick grid.
pub fn quantize(score: &ScoreDocument, grid: Tick, strength_num: u32, strength_den: u32) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    if grid.0 <= 0 {
        return Err(MidiError::Edit("quantize grid must be a positive Tick duration".into()));
    }
    if strength_den == 0 {
        return Err(MidiError::Edit("quantize strength denominator is zero".into()));
    }
    let mut out = score.clone();
    for track in &mut out.tracks {
        for note in &mut track.notes {
            note.start = blend_snap(note.start, grid, strength_num, strength_den)?;
            let end = blend_snap(note.end(), grid, strength_num, strength_den)?;
            let dur = end - note.start;
            note.duration = if dur.0 <= 0 { grid } else { dur };
        }
    }
    out.validate()?;
    Ok(out)
}

/// Shift every note by `semitones`. Fails if any pitch would leave `0..=127`.
pub fn transpose(score: &ScoreDocument, semitones: i16) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    for track in &mut out.tracks {
        for note in &mut track.notes {
            let next = i16::from(note.pitch).saturating_add(semitones);
            if !(0..=127).contains(&next) {
                return Err(MidiError::Edit(format!("transpose would move pitch {} by {semitones}", note.pitch)));
            }
            note.pitch = next as u8;
        }
    }
    out.validate()?;
    Ok(out)
}

/// Scale velocities by `num/den`, clamped to `1..=127`.
pub fn velocity_scale(score: &ScoreDocument, num: u32, den: u32) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    if den == 0 {
        return Err(MidiError::Edit("velocity scale denominator is zero".into()));
    }
    let mut out = score.clone();
    for track in &mut out.tracks {
        for note in &mut track.notes {
            let scaled = u32::from(note.velocity).saturating_mul(num) / den;
            note.velocity = scaled.clamp(1, 127) as u8;
        }
    }
    out.validate()?;
    Ok(out)
}

/// Rebuild the tempo map so consecutive hit-points land on their bar/beat, then
/// snap those hit-point video times onto the score origin mapping.
pub fn align_hit_points(score: &ScoreDocument) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut hits = score.tempo_map.hit_points.clone();
    hits.sort_by_key(|h| h.video);
    if hits.len() < 2 {
        return Ok(score.clone());
    }
    let mut out = score.clone();
    let mut tempos = Vec::new();
    let first = hits.first().ok_or_else(|| MidiError::Edit("missing hit-point".into()))?;
    let first_us = score.tempo_map.tempo_at(first.video)?.microseconds_per_quarter;
    tempos.push(crate::tempo::TempoEvent { at: Tick::ZERO, microseconds_per_quarter: first_us });
    for pair in hits.windows(2) {
        let a = pair.first().ok_or_else(|| MidiError::Edit("missing hit-point".into()))?;
        let b = pair.get(1).ok_or_else(|| MidiError::Edit("missing hit-point".into()))?;
        let us = score.tempo_map.tempo_between_hit_points(a, b)?;
        // One event per tick: a first hit-point at the origin replaces the opening tempo.
        tempos.retain(|t: &crate::tempo::TempoEvent| t.at != a.video);
        tempos.push(crate::tempo::TempoEvent { at: a.video, microseconds_per_quarter: us });
    }
    out.tempo_map.tempos = tempos;
    out.tempo_map.hit_points = hits;
    out.validate()?;
    Ok(out)
}

/// Move a hit-point's video tick and keep its musical bar/beat.
pub fn set_hit_point_video(score: &ScoreDocument, id: &str, video: Tick) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    if video.0 < 0 {
        return Err(MidiError::Edit("hit-point video tick must be >= 0".into()));
    }
    let mut out = score.clone();
    let Some(hp) = out.tempo_map.hit_points.iter_mut().find(|h| h.id == id) else {
        return Err(MidiError::Edit(format!("unknown hit-point {id}")));
    };
    hp.video = video;
    out.validate()?;
    Ok(out)
}

fn blend_snap(at: Tick, grid: Tick, strength_num: u32, strength_den: u32) -> Result<Tick, MidiError> {
    let snapped = snap_nearest(at, grid)?;
    if strength_num >= strength_den {
        return Ok(snapped);
    }
    let delta = snapped.0 - at.0;
    let moved = delta.saturating_mul(i64::from(strength_num)) / i64::from(strength_den);
    Ok(Tick(at.0.saturating_add(moved)))
}

fn snap_nearest(at: Tick, grid: Tick) -> Result<Tick, MidiError> {
    if grid.0 <= 0 {
        return Err(MidiError::Edit("snap grid must be positive".into()));
    }
    let g = i128::from(grid.0);
    let t = i128::from(at.0);
    let q = t.div_euclid(g);
    let r = t.rem_euclid(g);
    let snapped = if r * 2 >= g { q + 1 } else { q };
    let ticks = snapped.checked_mul(g).ok_or_else(|| MidiError::Time("quantize overflow".into()))?;
    let clamped = if ticks > i128::from(i64::MAX) {
        i64::MAX
    } else if ticks < 0 {
        0
    } else {
        ticks as i64
    };
    Ok(Tick(clamped))
}

/// Insert a hit-point without mutating `score`.
pub fn add_hit_point(score: &ScoreDocument, hit: HitPoint) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    out.tempo_map.hit_points.push(hit);
    out.validate()?;
    Ok(out)
}

/// Replace one note identified by track index and note index.
pub fn replace_note(score: &ScoreDocument, track: usize, index: usize, note: MidiNote) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    MidiNote::checked(note.pitch, note.velocity, note.start, note.duration, note.channel)?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    let slot = t.notes.get_mut(index).ok_or_else(|| MidiError::Edit("note index out of range".into()))?;
    *slot = note;
    out.validate()?;
    Ok(out)
}

/// Which of a track's event lists an edit is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// A controller's number.
    Control(u8),
    Bend,
    /// Channel aftertouch, or one key's.
    Pressure(Option<u8>),
}

fn sort_events(track: &mut crate::score::MidiTrack) {
    track.controls.sort_by_key(|c| (c.at, c.controller));
    track.bends.sort_by_key(|b| b.at);
    track.pressures.sort_by_key(|p| (p.at, p.key));
}

/// Put an event at `at`, replacing one of the same kind already there.
pub fn set_event(score: &ScoreDocument, track: usize, kind: EventKind, at: Tick, value: i64) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    let channel = t.channel;
    let out_of_range = || MidiError::range("event value", value.to_string());
    match kind {
        EventKind::Control(controller) => {
            let value = u8::try_from(value).map_err(|_| out_of_range())?;
            t.controls.retain(|c| c.at != at || c.controller != controller);
            t.controls.push(crate::score::ControlChange { at, channel, controller, value });
        }
        EventKind::Bend => {
            let value = i16::try_from(value).map_err(|_| out_of_range())?;
            t.bends.retain(|b| b.at != at);
            t.bends.push(crate::score::PitchBend { at, channel, value });
        }
        EventKind::Pressure(key) => {
            let value = u8::try_from(value).map_err(|_| out_of_range())?;
            t.pressures.retain(|p| p.at != at || p.key != key);
            t.pressures.push(crate::score::Pressure { at, channel, key, value });
        }
    }
    sort_events(t);
    if at.0 < 0 {
        return Err(MidiError::range("event tick", at.0.to_string()));
    }
    out.validate()?;
    Ok(out)
}

/// Move or revalue the event at `index` of the list `list` (`cc`, `bend` or `pressure`), or with
/// neither, remove it.
pub fn change_event(
    score: &ScoreDocument,
    track: usize,
    list: &str,
    index: usize,
    change: Option<(Option<Tick>, Option<i64>)>,
) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    let missing = || MidiError::Edit("event index out of range".into());
    let (kind, at, value) = match list {
        "cc" => {
            let c = *t.controls.get(index).ok_or_else(missing)?;
            t.controls.remove(index);
            (EventKind::Control(c.controller), c.at, i64::from(c.value))
        }
        "bend" => {
            let b = *t.bends.get(index).ok_or_else(missing)?;
            t.bends.remove(index);
            (EventKind::Bend, b.at, i64::from(b.value))
        }
        "pressure" => {
            let p = *t.pressures.get(index).ok_or_else(missing)?;
            t.pressures.remove(index);
            (EventKind::Pressure(p.key), p.at, i64::from(p.value))
        }
        _ => return Err(MidiError::Edit("the event list is `cc`, `bend` or `pressure`".into())),
    };
    match change {
        Some((new_at, new_value)) => set_event(&out, track, kind, new_at.unwrap_or(at), new_value.unwrap_or(value)),
        None => Ok(out),
    }
}

/// Loosen a track's timing by up to `timing` ticks either way and its velocities by up to
/// `velocity`. The same `seed` gives the same result.
pub fn humanize(score: &ScoreDocument, track: usize, timing: Tick, velocity: u8, seed: u64) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    let mut state = seed;
    // splitmix64: a small, even generator; nothing here is secret
    let mut offset = |range: i64| -> i64 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let span = u64::try_from(range).unwrap_or(0).saturating_mul(2).saturating_add(1);
        i64::try_from(z % span).unwrap_or(0).saturating_sub(range)
    };
    let timing = timing.0.clamp(0, cfa4_time::TICKS_PER_SECOND);
    for note in &mut t.notes {
        note.start = Tick(note.start.0.saturating_add(offset(timing)).max(0));
        let loud = i64::from(note.velocity).saturating_add(offset(i64::from(velocity)));
        note.velocity = u8::try_from(loud.clamp(1, 127)).unwrap_or(1);
    }
    t.notes.sort_by_key(|n| (n.start, n.pitch));
    out.validate()?;
    Ok(out)
}
