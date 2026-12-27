// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Tempo map, video hit-points, and Tick ↔ MIDI-tick conversion.

use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick};
use serde::{Deserialize, Serialize};

use crate::error::MidiError;
use crate::limits::{DEFAULT_PPQN, DEFAULT_US_PER_QUARTER};
use crate::score::TimeSignature;

/// One tempo change. `microseconds_per_quarter` is the MIDI meta-event unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TempoEvent {
    pub at: Tick,
    pub microseconds_per_quarter: u32,
}

/// Time-signature change on the tempo map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSignatureEvent {
    pub at: Tick,
    pub signature: TimeSignature,
}

/// A video hit-point locked to a musical bar/beat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitPoint {
    pub id: String,
    /// Timeline position of the picture hit.
    pub video: Tick,
    /// 1-based bar.
    pub bar: u32,
    /// 1-based beat inside the bar.
    pub beat: u32,
}

/// Musical position derived from a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicalPosition {
    pub bar: u32,
    pub beat: u32,
    /// MIDI ticks past the beat, in the score PPQN.
    pub tick_in_beat: u32,
}

/// Tempo, metre and hit-point map for one score.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TempoMap {
    pub ppqn: u16,
    pub tempos: Vec<TempoEvent>,
    pub time_signatures: Vec<TimeSignatureEvent>,
    pub hit_points: Vec<HitPoint>,
}

impl TempoMap {
    pub fn constant_120() -> Self {
        Self {
            ppqn: DEFAULT_PPQN,
            tempos: vec![TempoEvent { at: Tick::ZERO, microseconds_per_quarter: DEFAULT_US_PER_QUARTER }],
            time_signatures: vec![TimeSignatureEvent { at: Tick::ZERO, signature: TimeSignature::default() }],
            hit_points: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), MidiError> {
        if self.ppqn == 0 || self.ppqn > 0x7FFF {
            return Err(MidiError::range("ppqn", self.ppqn.to_string()));
        }
        if self.tempos.is_empty() {
            return Err(MidiError::invalid("tempo map", "at least one tempo event is required"));
        }
        for tempo in &self.tempos {
            if tempo.microseconds_per_quarter == 0 {
                return Err(MidiError::Time("tempo of 0 microseconds per quarter".into()));
            }
            if tempo.at.0 < 0 {
                return Err(MidiError::range("tempo tick", tempo.at.0.to_string()));
            }
        }
        for ts in &self.time_signatures {
            TimeSignature::checked(ts.signature.numerator, ts.signature.denominator)?;
        }
        for hp in &self.hit_points {
            if hp.bar == 0 || hp.beat == 0 {
                return Err(MidiError::range("hit-point bar/beat", format!("{}:{}", hp.bar, hp.beat)));
            }
            if hp.video.0 < 0 {
                return Err(MidiError::range("hit-point video tick", hp.video.0.to_string()));
            }
        }
        Ok(())
    }

    fn tempos_sorted(&self) -> Vec<TempoEvent> {
        let mut t = self.tempos.clone();
        t.sort_by_key(|e| e.at);
        t
    }

    /// Tempo in force at `at` (the last event at or before `at`).
    pub fn tempo_at(&self, at: Tick) -> Result<TempoEvent, MidiError> {
        self.validate()?;
        let sorted = self.tempos_sorted();
        let mut current = *sorted.first().ok_or_else(|| MidiError::invalid("tempo map", "empty"))?;
        for event in sorted {
            if event.at.0 <= at.0 {
                current = event;
            } else {
                break;
            }
        }
        Ok(current)
    }

    /// Convert a score [`Tick`] to MIDI ticks from the origin, rounding to nearest.
    pub fn tick_to_midi(&self, at: Tick) -> Result<u64, MidiError> {
        self.validate()?;
        if at.0 < 0 {
            return Err(MidiError::range("tick", at.0.to_string()));
        }
        let ppqn = i128::from(self.ppqn);
        let sorted = self.tempos_sorted();
        let mut midi: i128 = 0;
        let mut cursor = Tick::ZERO;
        let mut us = sorted.first().map(|e| e.microseconds_per_quarter).unwrap_or(DEFAULT_US_PER_QUARTER);
        for event in sorted.iter().skip(1) {
            if event.at.0 >= at.0 {
                break;
            }
            midi = midi.checked_add(span_to_midi(event.at.0 - cursor.0, us, ppqn)?).ok_or_else(|| MidiError::Time("MIDI tick overflow".into()))?;
            cursor = event.at;
            us = event.microseconds_per_quarter;
        }
        midi = midi.checked_add(span_to_midi(at.0 - cursor.0, us, ppqn)?).ok_or_else(|| MidiError::Time("MIDI tick overflow".into()))?;
        u64::try_from(midi).map_err(|_| MidiError::Time("MIDI tick overflow".into()))
    }

    /// Convert MIDI ticks from the origin to a score [`Tick`].
    pub fn midi_to_tick(&self, midi: u64) -> Result<Tick, MidiError> {
        self.validate()?;
        let ppqn = i128::from(self.ppqn);
        let sorted = self.tempos_sorted();
        let mut remaining = i128::from(midi);
        let mut cursor_tick = 0i128;
        let mut us = i128::from(sorted.first().map(|e| e.microseconds_per_quarter).unwrap_or(DEFAULT_US_PER_QUARTER));
        for (i, event) in sorted.iter().enumerate() {
            let next_boundary = if let Some(next) = sorted.get(i + 1) {
                let span_ticks = i128::from(next.at.0 - event.at.0);
                Some(span_to_midi_i128(span_ticks, i128::from(event.microseconds_per_quarter), ppqn)?)
            } else {
                None
            };
            let take = match next_boundary {
                Some(limit) if remaining > limit => limit,
                _ => remaining,
            };
            let add = midi_span_to_ticks(take, us, ppqn)?;
            cursor_tick = cursor_tick.checked_add(add).ok_or_else(|| MidiError::Time("tick overflow".into()))?;
            remaining -= take;
            if remaining == 0 {
                break;
            }
            if let Some(next) = sorted.get(i + 1) {
                us = i128::from(next.microseconds_per_quarter);
                cursor_tick = i128::from(next.at.0);
            }
        }
        if remaining > 0 {
            let add = midi_span_to_ticks(remaining, us, ppqn)?;
            cursor_tick = cursor_tick.checked_add(add).ok_or_else(|| MidiError::Time("tick overflow".into()))?;
        }
        let clamped = if cursor_tick > i128::from(i64::MAX) {
            i64::MAX
        } else if cursor_tick < 0 {
            0
        } else {
            cursor_tick as i64
        };
        Ok(Tick(clamped))
    }

    /// Map a video tick to bar/beat using the tempo and metre maps.
    pub fn musical_position(&self, at: Tick) -> Result<MusicalPosition, MidiError> {
        self.validate()?;
        let midi = self.tick_to_midi(at)?;
        let mut ts_events = self.time_signatures.clone();
        if ts_events.is_empty() {
            ts_events.push(TimeSignatureEvent { at: Tick::ZERO, signature: TimeSignature::default() });
        }
        ts_events.sort_by_key(|e| e.at);
        let ppqn = u64::from(self.ppqn);
        let mut midi_cursor = 0u64;
        let mut bar = 1u32;
        let mut current = ts_events.first().copied().unwrap_or(TimeSignatureEvent { at: Tick::ZERO, signature: TimeSignature::default() });
        for (i, event) in ts_events.iter().enumerate() {
            let event_midi = self.tick_to_midi(event.at)?;
            if event_midi > midi {
                break;
            }
            if i > 0 {
                let spanned = event_midi.saturating_sub(midi_cursor);
                let beats_per_bar = u64::from(current.signature.numerator.max(1));
                let ticks_per_beat = ticks_per_beat(ppqn, current.signature.denominator)?;
                let ticks_per_bar = ticks_per_beat.saturating_mul(beats_per_bar);
                if ticks_per_bar == 0 {
                    return Err(MidiError::Time("zero ticks per bar".into()));
                }
                let bars = spanned / ticks_per_bar;
                bar = bar.saturating_add(u32::try_from(bars).unwrap_or(u32::MAX));
                midi_cursor = event_midi;
            }
            current = *event;
        }
        let into = midi.saturating_sub(midi_cursor);
        let ticks_per_beat = ticks_per_beat(ppqn, current.signature.denominator)?;
        if ticks_per_beat == 0 {
            return Err(MidiError::Time("zero ticks per beat".into()));
        }
        let beats_per_bar = u64::from(current.signature.numerator.max(1));
        let ticks_per_bar = ticks_per_beat.saturating_mul(beats_per_bar);
        if ticks_per_bar == 0 {
            return Err(MidiError::Time("zero ticks per bar".into()));
        }
        let bar_add = into / ticks_per_bar;
        let rem = into % ticks_per_bar;
        let beat_add = rem / ticks_per_beat;
        let tick_in_beat = rem % ticks_per_beat;
        Ok(MusicalPosition {
            bar: bar.saturating_add(u32::try_from(bar_add).unwrap_or(u32::MAX)),
            beat: 1u32.saturating_add(u32::try_from(beat_add).unwrap_or(u32::MAX)),
            tick_in_beat: u32::try_from(tick_in_beat).unwrap_or(u32::MAX),
        })
    }

    /// Frame index of a hit-point on a video rate.
    pub fn hit_point_frame(hit: &HitPoint, rate: FrameRate) -> i64 {
        rate.sane().frame_at(hit.video)
    }

    /// Microseconds-per-quarter that places `later` on its bar/beat after `earlier`.
    pub fn tempo_between_hit_points(&self, earlier: &HitPoint, later: &HitPoint) -> Result<u32, MidiError> {
        self.validate()?;
        if later.video.0 <= earlier.video.0 {
            return Err(MidiError::Time("hit-points must increase in video time".into()));
        }
        let beats = musical_beats_between(self, earlier, later)?;
        if beats <= 0 {
            return Err(MidiError::Time("hit-points must span a positive beat count".into()));
        }
        let elapsed = i128::from(later.video.0 - earlier.video.0);
        // us_per_quarter = elapsed_ticks * 1_000_000 / (TICKS_PER_SECOND * beats)
        let num = elapsed.checked_mul(1_000_000).ok_or_else(|| MidiError::Time("tempo overflow".into()))?;
        let den = i128::from(TICKS_PER_SECOND).checked_mul(i128::from(beats)).ok_or_else(|| MidiError::Time("tempo overflow".into()))?;
        if den == 0 {
            return Err(MidiError::Time("zero tempo denominator".into()));
        }
        let us = (num + den / 2) / den;
        let us_u32 = u32::try_from(us).map_err(|_| MidiError::Time("tempo does not fit u32".into()))?;
        if us_u32 == 0 {
            return Err(MidiError::Time("computed tempo is zero".into()));
        }
        Ok(us_u32)
    }
}

fn ticks_per_beat(ppqn: u64, denominator: u8) -> Result<u64, MidiError> {
    let den = u64::from(denominator.max(1));
    // A quarter note is `ppqn` MIDI ticks; a beat is a `1/denominator` note.
    ppqn.checked_mul(4).and_then(|v| v.checked_div(den)).ok_or_else(|| MidiError::Time("ticks per beat overflow".into()))
}

fn musical_beats_between(map: &TempoMap, a: &HitPoint, b: &HitPoint) -> Result<i64, MidiError> {
    let ts = map.time_signatures.first().map(|e| e.signature).unwrap_or_default();
    let beats_per_bar = i64::from(ts.numerator.max(1));
    let a_beats = i64::from(a.bar.saturating_sub(1)).saturating_mul(beats_per_bar).saturating_add(i64::from(a.beat.saturating_sub(1)));
    let b_beats = i64::from(b.bar.saturating_sub(1)).saturating_mul(beats_per_bar).saturating_add(i64::from(b.beat.saturating_sub(1)));
    Ok(b_beats - a_beats)
}

fn span_to_midi(span_ticks: i64, us_per_quarter: u32, ppqn: i128) -> Result<i128, MidiError> {
    span_to_midi_i128(i128::from(span_ticks), i128::from(us_per_quarter), ppqn)
}

fn span_to_midi_i128(span_ticks: i128, us_per_quarter: i128, ppqn: i128) -> Result<i128, MidiError> {
    if us_per_quarter <= 0 || ppqn <= 0 {
        return Err(MidiError::Time("non-positive tempo or PPQN".into()));
    }
    // midi = span_ticks * ppqn * 1_000_000 / (TICKS_PER_SECOND * us)
    let num = span_ticks.checked_mul(ppqn).and_then(|v| v.checked_mul(1_000_000)).ok_or_else(|| MidiError::Time("MIDI conversion overflow".into()))?;
    let den = i128::from(TICKS_PER_SECOND).checked_mul(us_per_quarter).ok_or_else(|| MidiError::Time("MIDI conversion overflow".into()))?;
    if den == 0 {
        return Err(MidiError::Time("zero conversion denominator".into()));
    }
    // Round to nearest, halves away from zero for non-negative spans.
    let adj = if num >= 0 { den / 2 } else { -(den / 2) };
    Ok((num + adj) / den)
}

fn midi_span_to_ticks(midi: i128, us_per_quarter: i128, ppqn: i128) -> Result<i128, MidiError> {
    if us_per_quarter <= 0 || ppqn <= 0 {
        return Err(MidiError::Time("non-positive tempo or PPQN".into()));
    }
    // ticks = midi * TICKS_PER_SECOND * us / (1_000_000 * ppqn)
    let num = midi
        .checked_mul(i128::from(TICKS_PER_SECOND))
        .and_then(|v| v.checked_mul(us_per_quarter))
        .ok_or_else(|| MidiError::Time("tick conversion overflow".into()))?;
    let den = 1_000_000i128.checked_mul(ppqn).ok_or_else(|| MidiError::Time("tick conversion overflow".into()))?;
    if den == 0 {
        return Err(MidiError::Time("zero conversion denominator".into()));
    }
    let adj = if num >= 0 { den / 2 } else { -(den / 2) };
    Ok((num + adj) / den)
}
