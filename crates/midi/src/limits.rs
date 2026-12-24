// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Caps for hostile MIDI, MusicXML and bank files.

/// Largest SMF or MusicXML document accepted from disk or memory.
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// Largest SF2/SFZ bank accepted for hashing and descriptor parse.
pub const MAX_BANK_BYTES: u64 = 512 * 1024 * 1024;
/// Track count cap (SMF Format 1).
pub const MAX_TRACKS: usize = 256;
/// Event count cap across a score.
pub const MAX_EVENTS: usize = 1_000_000;
/// Note count cap on one track.
pub const MAX_NOTES_PER_TRACK: usize = 250_000;
/// Default MIDI pulses per quarter note.
pub const DEFAULT_PPQN: u16 = 480;
/// Default tempo: 120 BPM = 500_000 microseconds per quarter.
pub const DEFAULT_US_PER_QUARTER: u32 = 500_000;
/// Default project sample rate (D8).
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
/// Sample rates accepted by the offline renderer (D8).
pub const SUPPORTED_SAMPLE_RATES: &[u32] = &[44_100, 48_000, 88_200, 96_000, 176_400];
/// Recursion / nesting cap for MusicXML.
pub const MAX_XML_DEPTH: usize = 64;
