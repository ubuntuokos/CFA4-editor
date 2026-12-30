//! `score.record.start` / `score.record.stop`: MIDI recording from the ALSA sequencer
//! (CFA4-AUDIO-LAYER-MASTER-PLAN-001, AC-21). The host reads the keyboards with the control
//! surfaces' reader; the engine command `score.recordTake` turns the take into notes.

use std::cell::RefCell;
use std::time::Instant;

use cfa4_engine::Session;
use cfa4_surface::midi_in::{MidiMessage, MidiReader};
use serde_json::{Value, json};

/// Messages taken from the reader in one pass.
const BATCH: usize = 1024;

struct Take {
    reader: MidiReader,
    started: Instant,
    track: u64,
    at: i64,
    sequence: u64,
    events: Vec<[u64; 4]>,
}

thread_local! {
    static TAKE: RefCell<Option<Take>> = const { RefCell::new(None) };
}

/// The notes, controllers, pitch bends and aftertouch of `messages`, as `score.recordTake` reads
/// them.
fn keys(messages: &[MidiMessage], events: &mut Vec<[u64; 4]>) {
    for m in messages {
        let (status, one, two) = match *m.raw.as_slice() {
            [status, one, two] if matches!(status & 0xf0, 0x80 | 0x90 | 0xa0 | 0xb0 | 0xe0) => (status, one, two),
            [status, one] if status & 0xf0 == 0xd0 => (status, one, 0),
            _ => continue,
        };
        if events.len() < cfa4_midi::MAX_TAKE_EVENTS {
            events.push([m.at.0, u64::from(status), u64::from(one), u64::from(two)]);
        }
    }
}

fn drain(take: &mut Take) {
    loop {
        let messages = take.reader.drain(BATCH);
        keys(&messages, &mut take.events);
        if messages.len() < BATCH {
            break;
        }
    }
    // the mapping lane is not used here, but a full one would stall the reading thread
    let _ = take.reader.inputs();
}

/// Starts a take on `track`, its first note placed from `at`.
pub fn start(s: &mut Session, p: &Value) -> Result<Value, String> {
    let track = p.get("track").and_then(Value::as_u64).ok_or("need `track`")?;
    let at = p.get("at").and_then(Value::as_i64).filter(|t| *t >= 0).ok_or("need `at` (ticks)")?;
    let score = s.execute("score.get", json!({})).map_err(|e| e.to_string())?;
    let tracks = score.pointer("/score/tracks").and_then(Value::as_array).map_or(0, Vec::len);
    if u64::try_from(tracks).is_ok_and(|n| track >= n) {
        return Err("no such track".into());
    }
    let sequence = score.get("sequence").and_then(Value::as_u64).ok_or("no active sequence")?;
    let reader = MidiReader::start()?;
    let devices = reader.devices().len();
    if devices == 0 {
        return Err("no MIDI input device is connected".into());
    }
    TAKE.with(|t| *t.borrow_mut() = Some(Take { reader, started: Instant::now(), track, at, sequence, events: Vec::new() }));
    Ok(json!({"recording": true, "devices": devices}))
}

/// Ends the take and adds its notes to the score.
pub fn stop(s: &mut Session) -> Result<Value, String> {
    let mut take = TAKE.with(|t| t.borrow_mut().take()).ok_or("nothing is being recorded")?;
    let end = u64::try_from(take.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    drain(&mut take);
    let params = json!({"track": take.track, "at": take.at, "end": end, "events": take.events, "sequence": take.sequence});
    s.execute("score.recordTake", params).map_err(|e| e.to_string())
}

/// Called by the serve loop: empties the reader's queues while a take runs.
pub fn upkeep() {
    TAKE.with(|t| {
        if let Some(take) = t.borrow_mut().as_mut() {
            drain(take);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_playing_messages_are_kept() {
        let message = |raw: &[u8]| MidiMessage {
            device: cfa4_surface_model::DeviceId("midi:k".into()),
            at: cfa4_surface_model::MonoNs(7),
            raw: raw.to_vec(),
            len: raw.len(),
            seq: 0,
        };
        let mut events = Vec::new();
        keys(&[message(&[0x90, 60, 90]), message(&[0xf8]), message(&[0xb0, 1, 2]), message(&[0x80, 60, 0])], &mut events);
        assert_eq!(events, vec![[7, 0x90, 60, 90], [7, 0xb0, 1, 2], [7, 0x80, 60, 0]]);
    }

    #[test]
    fn stopping_without_a_take_is_an_error() {
        assert!(stop(&mut Session::default()).is_err());
        upkeep();
    }
}
