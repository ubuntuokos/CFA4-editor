// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Piano Roll data operations. The Qt view lives elsewhere; this module is the model.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::error::MidiError;
use crate::score::{MidiNote, MidiTrack, ScoreDocument};

/// Visible window of a Piano Roll (inclusive pitch, half-open time).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PianoRollView {
    pub start: Tick,
    pub end: Tick,
    pub low_pitch: u8,
    pub high_pitch: u8,
}

/// A note addressed by track and index, as shown in the roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PianoRollHit {
    pub track: usize,
    pub index: usize,
    pub note: MidiNote,
}

impl PianoRollView {
    pub fn checked(start: Tick, end: Tick, low_pitch: u8, high_pitch: u8) -> Result<Self, MidiError> {
        if end.0 < start.0 {
            return Err(MidiError::range("piano roll window", "end before start"));
        }
        if low_pitch > 127 || high_pitch > 127 || low_pitch > high_pitch {
            return Err(MidiError::range("piano roll pitch", format!("{low_pitch}..={high_pitch}")));
        }
        Ok(Self { start, end, low_pitch, high_pitch })
    }

    pub fn contains_note(self, note: MidiNote) -> bool {
        note.pitch >= self.low_pitch && note.pitch <= self.high_pitch && note.end().0 > self.start.0 && note.start.0 < self.end.0
    }
}

/// Notes that intersect `view` on `track`.
pub fn notes_in_view(score: &ScoreDocument, track: usize, view: PianoRollView) -> Result<Vec<PianoRollHit>, MidiError> {
    score.validate()?;
    let t = score.tracks.get(track).ok_or_else(|| MidiError::range("track", track.to_string()))?;
    let mut hits = Vec::new();
    for (index, note) in t.notes.iter().copied().enumerate() {
        if view.contains_note(note) {
            hits.push(PianoRollHit { track, index, note });
        }
    }
    Ok(hits)
}

/// Topmost note under `(pitch, at)`, searching tracks from last to first.
pub fn hit_test(score: &ScoreDocument, pitch: u8, at: Tick) -> Result<Option<PianoRollHit>, MidiError> {
    score.validate()?;
    if pitch > 127 {
        return Err(MidiError::range("pitch", pitch.to_string()));
    }
    for (track, t) in score.tracks.iter().enumerate().rev() {
        for (index, note) in t.notes.iter().copied().enumerate().rev() {
            if note.pitch == pitch && note.start.0 <= at.0 && at.0 < note.end().0 {
                return Ok(Some(PianoRollHit { track, index, note }));
            }
        }
    }
    Ok(None)
}

/// Insert a note on `track` (creates the track list slot; does not invent tracks).
pub fn insert_note(score: &ScoreDocument, track: usize, note: MidiNote) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    MidiNote::checked(note.pitch, note.velocity, note.start, note.duration, note.channel)?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    t.notes.push(note);
    t.notes.sort_by_key(|n| (n.start, n.pitch));
    out.validate()?;
    Ok(out)
}

/// Move a note by a Tick delta and a pitch delta.
pub fn move_note(score: &ScoreDocument, track: usize, index: usize, delta_tick: Tick, delta_pitch: i16) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let current = score.tracks.get(track).and_then(|t| t.notes.get(index)).copied().ok_or_else(|| MidiError::Edit("note index out of range".into()))?;
    let start = Tick(current.start.0.saturating_add(delta_tick.0).max(0));
    let pitch_i = i16::from(current.pitch).saturating_add(delta_pitch);
    if !(0..=127).contains(&pitch_i) {
        return Err(MidiError::Edit("move would leave the MIDI pitch range".into()));
    }
    let note = MidiNote::checked(pitch_i as u8, current.velocity, start, current.duration, current.channel)?;
    crate::edit::replace_note(score, track, index, note)
}

/// Change a note's duration, keeping start and pitch.
pub fn resize_note(score: &ScoreDocument, track: usize, index: usize, duration: Tick) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let current = score.tracks.get(track).and_then(|t| t.notes.get(index)).copied().ok_or_else(|| MidiError::Edit("note index out of range".into()))?;
    let note = MidiNote::checked(current.pitch, current.velocity, current.start, duration, current.channel)?;
    crate::edit::replace_note(score, track, index, note)
}

/// Delete a note.
pub fn delete_note(score: &ScoreDocument, track: usize, index: usize) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    let t = out.tracks.get_mut(track).ok_or_else(|| MidiError::Edit("track index out of range".into()))?;
    if index >= t.notes.len() {
        return Err(MidiError::Edit("note index out of range".into()));
    }
    t.notes.remove(index);
    out.validate()?;
    Ok(out)
}

/// Append an empty track.
pub fn add_track(score: &ScoreDocument, track: MidiTrack) -> Result<ScoreDocument, MidiError> {
    score.validate()?;
    let mut out = score.clone();
    out.tracks.push(track);
    out.validate()?;
    Ok(out)
}
