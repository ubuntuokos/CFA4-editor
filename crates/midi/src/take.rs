//! A recorded MIDI take (CFA4-AUDIO-LAYER-MASTER-PLAN-001, AC-21): timed channel messages
//! become score notes. No device is read here.

use cfa4_time::{TICKS_PER_SECOND, Tick};

use crate::error::MidiError;
use crate::score::{ControlChange, MidiNote, MidiTrack, PitchBend, Pressure};

/// Most messages one take may hold.
pub const MAX_TAKE_EVENTS: usize = 100_000;
/// Longest take: one hour.
pub const MAX_TAKE_NS: u64 = 3_600_000_000_000;

/// One channel message, `ns` nanoseconds after the recording started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeEvent {
    pub ns: u64,
    pub status: u8,
    pub data1: u8,
    pub data2: u8,
}

fn ticks_of(ns: u64) -> i64 {
    let ticks = i128::from(ns.min(MAX_TAKE_NS)) * i128::from(TICKS_PER_SECOND) / 1_000_000_000;
    i64::try_from(ticks).unwrap_or(i64::MAX)
}

/// The notes of a take that began at `start` and was stopped `end_ns` later, on `channel`, in
/// start order. A key still held at the end stops there; other messages are ignored.
pub fn notes_from_take(events: &[TakeEvent], end_ns: u64, start: Tick, channel: u8) -> Result<Vec<MidiNote>, MidiError> {
    if events.len() > MAX_TAKE_EVENTS {
        return Err(MidiError::range("take events", events.len().to_string()));
    }
    // (input channel, key) → (when pressed, velocity)
    let mut held = std::collections::BTreeMap::<(u8, u8), (u64, u8)>::new();
    let mut out = Vec::new();
    let mut close = |key: u8, from: u64, velocity: u8, to: u64| -> Result<(), MidiError> {
        let begin = start.0.saturating_add(ticks_of(from));
        let length = ticks_of(to.saturating_sub(from)).max(1);
        out.push(MidiNote::checked(key, velocity, Tick(begin), Tick(length), channel)?);
        Ok(())
    };
    for e in events {
        let key = (e.status & 0x0f, e.data1 & 0x7f);
        let velocity = e.data2 & 0x7f;
        match e.status & 0xf0 {
            0x90 if velocity > 0 => {
                if let Some((from, v)) = held.insert(key, (e.ns, velocity)) {
                    close(key.1, from, v, e.ns)?;
                }
            }
            0x80 | 0x90 => {
                if let Some((from, v)) = held.remove(&key) {
                    close(key.1, from, v, e.ns)?;
                }
            }
            _ => {}
        }
    }
    for ((_, key), (from, velocity)) in held {
        close(key, from, velocity, end_ns)?;
    }
    out.sort_by_key(|n| (n.start, n.pitch));
    Ok(out)
}

/// Adds a take's controller, pitch-bend and aftertouch messages to `track`; returns how many.
pub fn add_take_events(events: &[TakeEvent], start: Tick, track: &mut MidiTrack) -> Result<usize, MidiError> {
    if events.len() > MAX_TAKE_EVENTS {
        return Err(MidiError::range("take events", events.len().to_string()));
    }
    let channel = track.channel;
    let mut added = 0usize;
    for e in events {
        let at = Tick(start.0.saturating_add(ticks_of(e.ns)));
        let (one, two) = (e.data1 & 0x7f, e.data2 & 0x7f);
        match e.status & 0xf0 {
            0xa0 => track.pressures.push(Pressure { at, channel, key: Some(one), value: two }),
            0xb0 => track.controls.push(ControlChange { at, channel, controller: one, value: two }),
            0xd0 => track.pressures.push(Pressure { at, channel, key: None, value: one }),
            0xe0 => track.bends.push(PitchBend { at, channel, value: ((i16::from(two) << 7) | i16::from(one)) - 8192 }),
            _ => continue,
        }
        added = added.saturating_add(1);
    }
    track.controls.sort_by_key(|c| (c.at, c.controller));
    track.bends.sort_by_key(|b| b.at);
    track.pressures.sort_by_key(|p| (p.at, p.key));
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(ns: u64, key: u8, velocity: u8) -> TakeEvent {
        TakeEvent { ns, status: 0x93, data1: key, data2: velocity }
    }

    #[test]
    fn keys_become_notes_and_held_keys_end_with_the_take() {
        let half = 500_000_000;
        let events = [on(0, 60, 90), on(half, 60, 0), on(half, 64, 80), TakeEvent { ns: half, status: 0xb0, data1: 64, data2: 127 }];
        let notes = notes_from_take(&events, 2 * half, Tick(10), 2).expect("notes");
        let q = TICKS_PER_SECOND / 2;
        assert_eq!(notes.len(), 2);
        assert_eq!(notes.first().map(|n| (n.pitch, n.start.0, n.duration.0, n.channel)), Some((60, 10, q, 2)));
        assert_eq!(notes.get(1).map(|n| (n.pitch, n.start.0, n.duration.0)), Some((64, 10 + q, q)));
    }

    #[test]
    fn hostile_takes_do_not_panic() {
        let odd = [on(u64::MAX, 200, 255), on(0, 200, 255), TakeEvent { ns: 5, status: 0x80, data1: 1, data2: 0 }];
        assert!(notes_from_take(&odd, 0, Tick(i64::MAX), 0).is_ok());
        assert!(notes_from_take(&odd, 0, Tick(-5), 0).is_err());
        assert!(notes_from_take(&vec![on(0, 1, 1); MAX_TAKE_EVENTS + 1], 0, Tick::ZERO, 0).is_err());
    }
}
