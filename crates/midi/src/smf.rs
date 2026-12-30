// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Standard MIDI File (SMF) Format 0/1 reader and writer. Pure Rust, no external MIDI crate.

use cfa4_time::Tick;

use crate::error::MidiError;
use crate::limits::{DEFAULT_US_PER_QUARTER, MAX_DOCUMENT_BYTES, MAX_EVENTS, MAX_TRACKS};
use crate::score::{ControlChange, KeySignature, KeySignatureEvent, MidiNote, MidiTrack, PitchBend, Pressure, ScoreDocument, TimeSignature};
use crate::tempo::{TempoEvent, TempoMap, TimeSignatureEvent};

/// Read an SMF from memory.
pub fn read_smf(bytes: &[u8]) -> Result<ScoreDocument, MidiError> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(MidiError::range("SMF size", bytes.len().to_string()));
    }
    let mut cur = Cursor { bytes, pos: 0 };
    let magic = cur.take(4)?;
    if magic != b"MThd" {
        return Err(MidiError::invalid("SMF", "missing MThd"));
    }
    let hdr_len = cur.u32()?;
    if hdr_len < 6 {
        return Err(MidiError::invalid("SMF header", "length < 6"));
    }
    let format = cur.u16()?;
    let ntrks = cur.u16()?;
    let division = cur.u16()?;
    if hdr_len > 6 {
        cur.skip((hdr_len - 6) as usize)?;
    }
    if format > 1 {
        return Err(MidiError::invalid("SMF format", format.to_string()));
    }
    if ntrks == 0 || usize::from(ntrks) > MAX_TRACKS {
        return Err(MidiError::range("SMF track count", ntrks.to_string()));
    }
    if format == 0 && ntrks != 1 {
        return Err(MidiError::invalid("SMF format 0", "must contain exactly one track"));
    }
    if division & 0x8000 != 0 {
        return Err(MidiError::invalid("SMF division", "SMPTE time division is not supported"));
    }
    if division == 0 {
        return Err(MidiError::invalid("SMF division", "PPQN is zero"));
    }

    let mut raw_tracks = Vec::new();
    for _ in 0..ntrks {
        raw_tracks.push(read_track(&mut cur)?);
    }

    assemble(format, division, raw_tracks)
}

/// Write `score` as SMF. Format 0 if there is at most one track, otherwise Format 1.
pub fn write_smf(score: &ScoreDocument) -> Result<Vec<u8>, MidiError> {
    score.validate()?;
    let format: u16 = if score.tracks.len() <= 1 { 0 } else { 1 };
    let ntrks: u16 = if format == 0 { 1 } else { u16::try_from(score.tracks.len() + 1).map_err(|_| MidiError::range("track count", "overflow"))? };
    let mut out = Vec::new();
    out.extend_from_slice(b"MThd");
    write_u32(&mut out, 6);
    write_u16(&mut out, format);
    write_u16(&mut out, ntrks);
    write_u16(&mut out, score.ppqn);

    if format == 0 {
        let track = if let Some(t) = score.tracks.first() { write_track_events(score, Some(t), true)? } else { write_track_events(score, None, true)? };
        write_chunk(&mut out, &track)?;
    } else {
        let meta = write_track_events(score, None, true)?;
        write_chunk(&mut out, &meta)?;
        for track in &score.tracks {
            let body = write_track_events(score, Some(track), false)?;
            write_chunk(&mut out, &body)?;
        }
    }
    if out.len() > MAX_DOCUMENT_BYTES {
        return Err(MidiError::range("SMF size", out.len().to_string()));
    }
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], MidiError> {
        let end = self.pos.checked_add(n).ok_or(MidiError::Truncated { offset: self.pos })?;
        let slice = self.bytes.get(self.pos..end).ok_or(MidiError::Truncated { offset: self.pos })?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, MidiError> {
        Ok(*self.take(1)?.first().ok_or(MidiError::Truncated { offset: self.pos })?)
    }

    fn u16(&mut self) -> Result<u16, MidiError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, MidiError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn skip(&mut self, n: usize) -> Result<(), MidiError> {
        self.take(n).map(|_| ())
    }

    fn vlq(&mut self) -> Result<u32, MidiError> {
        let mut value = 0u32;
        for _ in 0..4 {
            let b = self.u8()?;
            value = (value << 7) | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(MidiError::invalid("VLQ", "longer than 4 bytes"))
    }
}

#[derive(Clone, Debug)]
enum RawEvent {
    NoteOn { tick: u64, channel: u8, pitch: u8, velocity: u8 },
    NoteOff { tick: u64, channel: u8, pitch: u8 },
    Control { tick: u64, channel: u8, controller: u8, value: u8 },
    Bend { tick: u64, channel: u8, value: i16 },
    Pressure { tick: u64, channel: u8, key: Option<u8>, value: u8 },
    Tempo { tick: u64, us: u32 },
    TimeSig { tick: u64, num: u8, den: u8 },
    KeySig { tick: u64, fifths: i8, minor: bool },
    TrackName { name: String },
    Other,
}

fn read_track(cur: &mut Cursor<'_>) -> Result<Vec<RawEvent>, MidiError> {
    let magic = cur.take(4)?;
    if magic != b"MTrk" {
        return Err(MidiError::invalid("SMF", "missing MTrk"));
    }
    let len = cur.u32()? as usize;
    if len > MAX_DOCUMENT_BYTES {
        return Err(MidiError::range("MTrk length", len.to_string()));
    }
    let body = cur.take(len)?;
    let mut inner = Cursor { bytes: body, pos: 0 };
    let mut tick = 0u64;
    let mut running: Option<u8> = None;
    let mut events = Vec::new();
    let mut ended = false;
    while inner.pos < body.len() {
        if events.len() > MAX_EVENTS {
            return Err(MidiError::range("SMF events", events.len().to_string()));
        }
        let delta = u64::from(inner.vlq()?);
        tick = tick.checked_add(delta).ok_or_else(|| MidiError::Time("SMF tick overflow".into()))?;
        let status_byte = *body.get(inner.pos).ok_or(MidiError::Truncated { offset: inner.pos })?;
        let status = if status_byte < 0x80 {
            running.ok_or_else(|| MidiError::invalid("SMF", "running status without a previous status"))?
        } else {
            inner.pos += 1;
            if status_byte < 0xF0 {
                running = Some(status_byte);
            }
            status_byte
        };
        match status {
            0x80..=0x8F => {
                let pitch = inner.u8()? & 0x7F;
                let _vel = inner.u8()?;
                events.push(RawEvent::NoteOff { tick, channel: status & 0x0F, pitch });
            }
            0x90..=0x9F => {
                let pitch = inner.u8()? & 0x7F;
                let vel = inner.u8()? & 0x7F;
                if vel == 0 {
                    events.push(RawEvent::NoteOff { tick, channel: status & 0x0F, pitch });
                } else {
                    events.push(RawEvent::NoteOn { tick, channel: status & 0x0F, pitch, velocity: vel });
                }
            }
            0xA0..=0xAF => {
                let key = inner.u8()? & 0x7F;
                let value = inner.u8()? & 0x7F;
                events.push(RawEvent::Pressure { tick, channel: status & 0x0F, key: Some(key), value });
            }
            0xE0..=0xEF => {
                let low = i16::from(inner.u8()? & 0x7F);
                let high = i16::from(inner.u8()? & 0x7F);
                events.push(RawEvent::Bend { tick, channel: status & 0x0F, value: ((high << 7) | low) - 8192 });
            }
            0xB0..=0xBF => {
                let controller = inner.u8()? & 0x7F;
                let value = inner.u8()? & 0x7F;
                events.push(RawEvent::Control { tick, channel: status & 0x0F, controller, value });
            }
            0xD0..=0xDF => {
                let value = inner.u8()? & 0x7F;
                events.push(RawEvent::Pressure { tick, channel: status & 0x0F, key: None, value });
            }
            0xC0..=0xCF => {
                inner.skip(1)?;
                events.push(RawEvent::Other);
            }
            0xF0 | 0xF7 => {
                let n = inner.vlq()? as usize;
                inner.skip(n)?;
                events.push(RawEvent::Other);
            }
            0xFF => {
                let meta = inner.u8()?;
                let n = inner.vlq()? as usize;
                let data = inner.take(n)?;
                match meta {
                    0x2F => {
                        ended = true;
                        break;
                    }
                    0x51 if data.len() == 3 => {
                        let us = (u32::from(data[0]) << 16) | (u32::from(data[1]) << 8) | u32::from(data[2]);
                        events.push(RawEvent::Tempo { tick, us });
                    }
                    0x58 if data.len() >= 2 => {
                        let den_pow = data[1];
                        if den_pow > 5 {
                            return Err(MidiError::invalid("time signature", "denominator exponent too large"));
                        }
                        events.push(RawEvent::TimeSig { tick, num: data[0], den: 1u8 << den_pow });
                    }
                    0x59 if data.len() >= 2 => {
                        events.push(RawEvent::KeySig { tick, fifths: data[0] as i8, minor: data[1] != 0 });
                    }
                    0x03 => {
                        let name = String::from_utf8_lossy(data).into_owned();
                        events.push(RawEvent::TrackName { name });
                    }
                    _ => events.push(RawEvent::Other),
                }
            }
            _ => return Err(MidiError::invalid("SMF status", format!("{status:#04x}"))),
        }
    }
    if !ended {
        // Truncated tracks without End-of-Track are accepted if the body is fully consumed.
    }
    Ok(events)
}

fn assemble(format: u16, ppqn: u16, raw_tracks: Vec<Vec<RawEvent>>) -> Result<ScoreDocument, MidiError> {
    let mut tempos = Vec::new();
    let mut signatures = Vec::new();
    let mut keys = Vec::new();
    for track in &raw_tracks {
        for ev in track {
            match ev {
                RawEvent::Tempo { tick, us } => tempos.push((*tick, *us)),
                RawEvent::TimeSig { tick, num, den } => signatures.push((*tick, *num, *den)),
                RawEvent::KeySig { tick, fifths, minor } => keys.push((*tick, *fifths, *minor)),
                _ => {}
            }
        }
    }
    if tempos.is_empty() {
        tempos.push((0, DEFAULT_US_PER_QUARTER));
    }
    tempos.sort_by_key(|t| t.0);
    signatures.sort_by_key(|t| t.0);
    keys.sort_by_key(|t| t.0);

    // First convert with a provisional map at tick 0 = Tick 0 using PPQN, then rebuild with Tick times.
    let mut map = TempoMap {
        ppqn,
        tempos: vec![TempoEvent { at: Tick::ZERO, microseconds_per_quarter: tempos[0].1 }],
        time_signatures: vec![TimeSignatureEvent { at: Tick::ZERO, signature: TimeSignature::default() }],
        hit_points: Vec::new(),
    };
    // Build Tick-based tempo events by walking MIDI ticks.
    let mut tick_tempos = Vec::new();
    for (midi, us) in &tempos {
        let at = map.midi_to_tick(*midi)?;
        tick_tempos.push(TempoEvent { at, microseconds_per_quarter: *us });
        map.tempos = tick_tempos.clone();
    }
    if tick_tempos.first().map(|t| t.at) != Some(Tick::ZERO) {
        tick_tempos.insert(0, TempoEvent { at: Tick::ZERO, microseconds_per_quarter: DEFAULT_US_PER_QUARTER });
    }
    map.tempos = tick_tempos;

    let mut ts_events = Vec::new();
    for (midi, num, den) in signatures {
        ts_events.push(TimeSignatureEvent { at: map.midi_to_tick(midi)?, signature: TimeSignature::checked(num, den)? });
    }
    if ts_events.is_empty() {
        ts_events.push(TimeSignatureEvent { at: Tick::ZERO, signature: TimeSignature::default() });
    }
    map.time_signatures = ts_events;

    let mut key_events = Vec::new();
    for (midi, fifths, minor) in keys {
        key_events.push(KeySignatureEvent {
            at: map.midi_to_tick(midi)?,
            signature: KeySignature::checked(fifths, minor).unwrap_or(KeySignature { fifths: fifths.clamp(-7, 7), minor }),
        });
    }
    if key_events.is_empty() {
        key_events.push(KeySignatureEvent { at: Tick::ZERO, signature: KeySignature::default() });
    }

    let musical_tracks: Vec<&Vec<RawEvent>> = if format == 0 { raw_tracks.iter().collect() } else { raw_tracks.iter().skip(1).collect() };

    let mut tracks = Vec::new();
    for raw in musical_tracks {
        tracks.push(pair_notes(raw, &map)?);
    }
    if format == 0 && tracks.is_empty() {
        tracks.push(MidiTrack::new("Track 1", 0));
    }

    let title = raw_tracks
        .first()
        .and_then(|t| {
            t.iter().find_map(|e| match e {
                RawEvent::TrackName { name } => Some(name.clone()),
                _ => None,
            })
        })
        .unwrap_or_else(|| "Untitled".into());

    let score = ScoreDocument { title, ppqn, tempo_map: map, key_signatures: key_events, tracks };
    score.validate()?;
    Ok(score)
}

fn pair_notes(raw: &[RawEvent], map: &TempoMap) -> Result<MidiTrack, MidiError> {
    let mut name = String::from("Track");
    let mut channel = 0u8;
    let mut pending: Vec<(u64, u8, u8, u8)> = Vec::new(); // tick, ch, pitch, vel
    let mut notes = Vec::new();
    let mut controls = Vec::new();
    let mut bends = Vec::new();
    let mut pressures = Vec::new();
    for ev in raw {
        match ev {
            RawEvent::TrackName { name: n } => name = n.clone(),
            RawEvent::NoteOn { tick, channel: ch, pitch, velocity } => {
                channel = *ch;
                pending.push((*tick, *ch, *pitch, *velocity));
            }
            RawEvent::NoteOff { tick, channel: ch, pitch } => {
                if let Some(i) = pending.iter().rposition(|p| p.1 == *ch && p.2 == *pitch) {
                    let (start_m, ch, pitch, vel) = pending.remove(i);
                    let start = map.midi_to_tick(start_m)?;
                    let end = map.midi_to_tick(*tick)?;
                    let duration = if end.0 > start.0 { end - start } else { map.midi_to_tick(1)? };
                    notes.push(MidiNote::checked(pitch, vel, start, duration, ch)?);
                }
            }
            RawEvent::Control { tick, channel: ch, controller, value } => {
                controls.push(ControlChange { at: map.midi_to_tick(*tick)?, channel: *ch, controller: *controller, value: *value });
            }
            RawEvent::Bend { tick, channel: ch, value } => {
                bends.push(PitchBend { at: map.midi_to_tick(*tick)?, channel: *ch, value: *value });
            }
            RawEvent::Pressure { tick, channel: ch, key, value } => {
                pressures.push(Pressure { at: map.midi_to_tick(*tick)?, channel: *ch, key: *key, value: *value });
            }
            _ => {}
        }
    }
    // Notes still held at the end of the track get a one-quarter duration.
    for (start_m, ch, pitch, vel) in pending {
        let start = map.midi_to_tick(start_m)?;
        let duration = map.midi_to_tick(u64::from(map.ppqn))?;
        notes.push(MidiNote::checked(pitch, vel, start, duration, ch)?);
    }
    notes.sort_by_key(|n| (n.start, n.pitch));
    Ok(MidiTrack { name, channel, notes, controls, bends, pressures })
}

fn write_track_events(score: &ScoreDocument, track: Option<&MidiTrack>, meta: bool) -> Result<Vec<u8>, MidiError> {
    let mut timed: Vec<(u64, Vec<u8>)> = Vec::new();
    if meta {
        timed.push((0, meta_text(0x03, score.title.as_bytes())?));
        for tempo in &score.tempo_map.tempos {
            let midi = score.tempo_map.tick_to_midi(tempo.at)?;
            let us = tempo.microseconds_per_quarter;
            timed.push((midi, vec![0xFF, 0x51, 0x03, ((us >> 16) & 0xFF) as u8, ((us >> 8) & 0xFF) as u8, (us & 0xFF) as u8]));
        }
        for ts in &score.tempo_map.time_signatures {
            let midi = score.tempo_map.tick_to_midi(ts.at)?;
            let den_pow = denominator_power(ts.signature.denominator)?;
            timed.push((midi, vec![0xFF, 0x58, 0x04, ts.signature.numerator, den_pow, 24, 8]));
        }
        for key in &score.key_signatures {
            let midi = score.tempo_map.tick_to_midi(key.at)?;
            timed.push((midi, vec![0xFF, 0x59, 0x02, key.signature.fifths as u8, u8::from(key.signature.minor)]));
        }
    }
    if let Some(track) = track {
        timed.push((0, meta_text(0x03, track.name.as_bytes())?));
        for cc in &track.controls {
            let midi = score.tempo_map.tick_to_midi(cc.at)?;
            timed.push((midi, vec![0xB0 | (cc.channel & 0x0F), cc.controller & 0x7F, cc.value & 0x7F]));
        }
        for bend in &track.bends {
            let midi = score.tempo_map.tick_to_midi(bend.at)?;
            let raw = u16::try_from(i32::from(bend.value) + 8192).unwrap_or(8192).min(0x3FFF);
            timed.push((midi, vec![0xE0 | (bend.channel & 0x0F), (raw & 0x7F) as u8, ((raw >> 7) & 0x7F) as u8]));
        }
        for pressure in &track.pressures {
            let midi = score.tempo_map.tick_to_midi(pressure.at)?;
            let value = pressure.value & 0x7F;
            let bytes = match pressure.key {
                Some(key) => vec![0xA0 | (pressure.channel & 0x0F), key & 0x7F, value],
                None => vec![0xD0 | (pressure.channel & 0x0F), value],
            };
            timed.push((midi, bytes));
        }
        for note in &track.notes {
            let on = score.tempo_map.tick_to_midi(note.start)?;
            let off = score.tempo_map.tick_to_midi(note.end())?;
            timed.push((on, vec![0x90 | (note.channel & 0x0F), note.pitch & 0x7F, note.velocity & 0x7F]));
            timed.push((off.max(on + 1), vec![0x80 | (note.channel & 0x0F), note.pitch & 0x7F, 0x40]));
        }
    }
    timed.sort_by_key(|e| e.0);
    let mut body = Vec::new();
    let mut last = 0u64;
    for (tick, bytes) in timed {
        let delta = tick.saturating_sub(last);
        write_vlq(&mut body, u32::try_from(delta).map_err(|_| MidiError::Time("delta overflow".into()))?);
        body.extend_from_slice(&bytes);
        last = tick;
    }
    write_vlq(&mut body, 0);
    body.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    Ok(body)
}

fn meta_text(kind: u8, text: &[u8]) -> Result<Vec<u8>, MidiError> {
    let clipped = if text.len() > 127 { &text[..127] } else { text };
    let mut v = vec![0xFF, kind];
    write_vlq(&mut v, clipped.len() as u32);
    v.extend_from_slice(clipped);
    Ok(v)
}

fn denominator_power(den: u8) -> Result<u8, MidiError> {
    match den {
        1 => Ok(0),
        2 => Ok(1),
        4 => Ok(2),
        8 => Ok(3),
        16 => Ok(4),
        32 => Ok(5),
        _ => Err(MidiError::invalid("time signature", "denominator is not a power of two")),
    }
}

fn write_chunk(out: &mut Vec<u8>, body: &[u8]) -> Result<(), MidiError> {
    out.extend_from_slice(b"MTrk");
    write_u32(out, u32::try_from(body.len()).map_err(|_| MidiError::range("MTrk", "too large"))?);
    out.extend_from_slice(body);
    Ok(())
}

fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn write_vlq(out: &mut Vec<u8>, mut value: u32) {
    let mut buf = [0u8; 4];
    let mut i = 3;
    buf[i] = (value & 0x7F) as u8;
    value >>= 7;
    while value > 0 && i > 0 {
        i -= 1;
        buf[i] = ((value & 0x7F) as u8) | 0x80;
        value >>= 7;
    }
    out.extend_from_slice(&buf[i..]);
}
