// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Musical MIDI, score and Piano Roll model for CFA4 (`cfa4-midi`, layer L1).
//!
//! Hardware control-surface MIDI stays in `crates/surface*` (U8 / `CONTROL-SURFACE-001`).
//! This crate owns the musical sequencer path: Tick-based scores, SMF and MusicXML I/O,
//! non-destructive edits, the SF2/SFZ sampler contract and the isolated CLAP/LV2 host trait.
//!
//! No `unsafe`, no panics on hostile input, no automatic soundfont or model download (R4.7).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod automation;
pub mod bank;
pub mod edit;
pub mod error;
pub mod host;
pub mod limits;
pub mod musicxml;
pub mod piano_roll;
pub mod sampler;
pub mod score;
pub mod smf;
pub mod take;
mod tempo;

#[cfg(test)]
mod tests;

pub use bank::{BankSampler, Instrument, MAX_RENDER_FRAMES, Zone, open_instrument, write_wav};
pub use edit::{
    EventKind, add_hit_point, align_hit_points, change_event, humanize, quantize, replace_note, set_event, set_hit_point_video, transpose, velocity_scale,
};
pub use error::MidiError;
pub use host::{ContractPluginHost, CrashSimulatingHost, HostError, IsolatedPluginHost, PluginId, PluginKind};
pub use limits::{DEFAULT_PPQN, DEFAULT_SAMPLE_RATE, DEFAULT_US_PER_QUARTER, SUPPORTED_SAMPLE_RATES};
pub use musicxml::{read_musicxml, write_musicxml};
pub use piano_roll::{PianoRollHit, PianoRollView, add_track, delete_note, hit_test, insert_note, move_note, notes_in_view, resize_note};
pub use sampler::{
    BankFormat, BuiltinSynth, InstrumentDescriptor, PlanarAudio, PresetInfo, SamplerEngine, load_instrument, planar_energy, planar_is_finite, sha256_hex,
};
pub use score::{ControlChange, KeySignature, KeySignatureEvent, MidiNote, MidiTrack, ScoreDocument, TimeSignature};
pub use smf::{read_smf, write_smf};
pub use take::{MAX_TAKE_EVENTS, MAX_TAKE_NS, TakeEvent, add_take_events, notes_from_take};
pub use tempo::{HitPoint, MusicalPosition, TempoEvent, TempoMap, TimeSignatureEvent};
