// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Tick-based musical score: tracks, notes, controllers, signatures.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::error::MidiError;
use crate::limits::{DEFAULT_PPQN, MAX_EVENTS, MAX_NOTES_PER_TRACK, MAX_TRACKS};
use crate::tempo::TempoMap;

/// MIDI channel in `0..=15`.
pub type Channel = u8;

/// A complete musical document. All times are [`Tick`]s from the score origin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreDocument {
    pub title: String,
    pub ppqn: u16,
    pub tempo_map: TempoMap,
    pub key_signatures: Vec<KeySignatureEvent>,
    pub tracks: Vec<MidiTrack>,
}

/// One MIDI / score track.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiTrack {
    pub name: String,
    pub channel: Channel,
    pub notes: Vec<MidiNote>,
    pub controls: Vec<ControlChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<PitchBend>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pressures: Vec<Pressure>,
}

/// A sounding note. `duration` is exclusive of the end tick (`start + duration`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiNote {
    pub pitch: u8,
    pub velocity: u8,
    pub start: Tick,
    pub duration: Tick,
    pub channel: Channel,
}

/// A control-change event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlChange {
    pub at: Tick,
    pub channel: Channel,
    pub controller: u8,
    pub value: u8,
}

/// A pitch-bend event, `value` from -8192 to 8191 (0 is the centre).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PitchBend {
    pub at: Tick,
    pub channel: Channel,
    pub value: i16,
}

/// Aftertouch: of one `key`, or of the whole channel when `key` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pressure {
    pub at: Tick,
    pub channel: Channel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<u8>,
    pub value: u8,
}

/// Time signature (`numerator` / `denominator`, denominator a power of two).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSignature {
    pub numerator: u8,
    pub denominator: u8,
}

/// Key signature: circle-of-fifths count and mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeySignature {
    /// `-7..=7` (flats negative, sharps positive).
    pub fifths: i8,
    pub minor: bool,
}

/// A key signature change at a score tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeySignatureEvent {
    pub at: Tick,
    pub signature: KeySignature,
}

impl Default for TimeSignature {
    fn default() -> Self {
        Self { numerator: 4, denominator: 4 }
    }
}

impl TimeSignature {
    /// Validates numerator and a power-of-two denominator.
    pub fn checked(numerator: u8, denominator: u8) -> Result<Self, MidiError> {
        if numerator == 0 || numerator > 32 {
            return Err(MidiError::range("time signature numerator", numerator.to_string()));
        }
        if !matches!(denominator, 1 | 2 | 4 | 8 | 16 | 32) {
            return Err(MidiError::range("time signature denominator", denominator.to_string()));
        }
        Ok(Self { numerator, denominator })
    }
}

impl KeySignature {
    pub fn checked(fifths: i8, minor: bool) -> Result<Self, MidiError> {
        if !(-7..=7).contains(&fifths) {
            return Err(MidiError::range("key signature fifths", fifths.to_string()));
        }
        Ok(Self { fifths, minor })
    }
}

impl MidiNote {
    pub fn checked(pitch: u8, velocity: u8, start: Tick, duration: Tick, channel: Channel) -> Result<Self, MidiError> {
        if pitch > 127 {
            return Err(MidiError::range("pitch", pitch.to_string()));
        }
        if velocity == 0 || velocity > 127 {
            return Err(MidiError::range("velocity", velocity.to_string()));
        }
        if channel > 15 {
            return Err(MidiError::range("channel", channel.to_string()));
        }
        if start.0 < 0 {
            return Err(MidiError::range("note start", start.0.to_string()));
        }
        if duration.0 <= 0 {
            return Err(MidiError::range("note duration", duration.0.to_string()));
        }
        Ok(Self { pitch, velocity, start, duration, channel })
    }

    pub fn end(self) -> Tick {
        self.start + self.duration
    }
}

impl ScoreDocument {
    /// Empty score at 120 BPM, 4/4, C major, default PPQN.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ppqn: DEFAULT_PPQN,
            tempo_map: TempoMap::constant_120(),
            key_signatures: vec![KeySignatureEvent { at: Tick::ZERO, signature: KeySignature::default() }],
            tracks: Vec::new(),
        }
    }

    /// Rejects a document that exceeds the hostile-input caps.
    pub fn validate(&self) -> Result<(), MidiError> {
        if self.ppqn == 0 || self.ppqn > 0x7FFF {
            return Err(MidiError::range("ppqn", self.ppqn.to_string()));
        }
        if self.tracks.len() > MAX_TRACKS {
            return Err(MidiError::range("track count", self.tracks.len().to_string()));
        }
        let mut events = 0usize;
        for track in &self.tracks {
            if track.channel > 15 {
                return Err(MidiError::range("channel", track.channel.to_string()));
            }
            if track.notes.len() > MAX_NOTES_PER_TRACK {
                return Err(MidiError::range("notes per track", track.notes.len().to_string()));
            }
            events = [track.notes.len(), track.controls.len(), track.bends.len(), track.pressures.len()].iter().fold(events, |a, n| a.saturating_add(*n));
            if events > MAX_EVENTS {
                return Err(MidiError::range("event count", events.to_string()));
            }
            for note in &track.notes {
                MidiNote::checked(note.pitch, note.velocity, note.start, note.duration, note.channel)?;
            }
            for cc in &track.controls {
                if cc.channel > 15 || cc.controller > 127 || cc.value > 127 {
                    return Err(MidiError::range("control change", format!("{}/{}/{}", cc.channel, cc.controller, cc.value)));
                }
            }
            for bend in &track.bends {
                if bend.channel > 15 || !(-8192..=8191).contains(&bend.value) || bend.at.0 < 0 {
                    return Err(MidiError::range("pitch bend", format!("{}/{}", bend.channel, bend.value)));
                }
            }
            for pressure in &track.pressures {
                if pressure.channel > 15 || pressure.value > 127 || pressure.key.is_some_and(|k| k > 127) || pressure.at.0 < 0 {
                    return Err(MidiError::range("aftertouch", format!("{}/{}", pressure.channel, pressure.value)));
                }
            }
        }
        self.tempo_map.validate()?;
        Ok(())
    }

    /// Latest note-off tick, or zero for an empty score.
    pub fn duration(&self) -> Tick {
        let mut end = Tick::ZERO;
        for track in &self.tracks {
            for note in &track.notes {
                end = end.max(note.end());
            }
            for at in track.controls.iter().map(|c| c.at).chain(track.bends.iter().map(|b| b.at)).chain(track.pressures.iter().map(|a| a.at)) {
                end = end.max(at);
            }
        }
        end
    }
}

impl MidiTrack {
    pub fn new(name: impl Into<String>, channel: Channel) -> Self {
        Self { name: name.into(), channel, notes: Vec::new(), controls: Vec::new(), bends: Vec::new(), pressures: Vec::new() }
    }
}
