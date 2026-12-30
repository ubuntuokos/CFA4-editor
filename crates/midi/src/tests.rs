// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

#![cfg(test)]

use cfa4_time::{FrameRate, Tick};

use crate::edit::{align_hit_points, quantize, transpose, velocity_scale};
use crate::host::{CrashSimulatingHost, IsolatedPluginHost, PluginKind};
use crate::musicxml::{read_musicxml, write_musicxml};
use crate::piano_roll::{hit_test, insert_note, move_note};
use crate::sampler::{BuiltinSynth, SamplerEngine, load_instrument, planar_energy, planar_is_finite, sha256_hex};
use crate::score::{MidiNote, MidiTrack, ScoreDocument};
use crate::smf::{read_smf, write_smf};
use crate::tempo::{HitPoint, TempoMap};

fn quarter() -> Tick {
    TempoMap::constant_120().midi_to_tick(480).expect("quarter")
}

fn sample_score() -> ScoreDocument {
    let q = quarter();
    let mut score = ScoreDocument::new("Roundtrip");
    let mut track = MidiTrack::new("Piano", 0);
    track.notes.push(MidiNote::checked(60, 100, Tick::ZERO, q, 0).expect("c4"));
    track.notes.push(MidiNote::checked(64, 90, q, q, 0).expect("e4"));
    track.notes.push(MidiNote::checked(67, 80, q + q, q, 0).expect("g4"));
    score.tracks.push(track);
    score
}

#[test]
fn smf_write_read_round_trip() {
    let score = sample_score();
    let bytes = write_smf(&score).expect("write");
    assert!(bytes.starts_with(b"MThd"));
    let back = read_smf(&bytes).expect("read");
    assert_eq!(back.tracks.len(), 1);
    assert_eq!(back.tracks[0].notes.len(), 3);
    for (a, b) in score.tracks[0].notes.iter().zip(back.tracks[0].notes.iter()) {
        assert_eq!(a.pitch, b.pitch);
        assert_eq!(a.velocity, b.velocity);
        assert_eq!(a.channel, b.channel);
        assert!((a.start.0 - b.start.0).abs() <= 1, "start {} vs {}", a.start.0, b.start.0);
        assert!((a.duration.0 - b.duration.0).abs() <= quarter().0 / 480 + 2);
    }
}

#[test]
fn smf_format1_two_tracks() {
    let mut score = sample_score();
    let mut t2 = MidiTrack::new("Bass", 1);
    t2.notes.push(MidiNote::checked(36, 110, Tick::ZERO, quarter() + quarter(), 1).expect("c2"));
    score.tracks.push(t2);
    let bytes = write_smf(&score).expect("write");
    let back = read_smf(&bytes).expect("read");
    assert_eq!(back.tracks.len(), 2);
    assert_eq!(back.tracks[1].notes[0].pitch, 36);
}

#[test]
fn truncated_smf_is_error() {
    let err = read_smf(b"MThd").expect_err("truncated");
    let _ = err;
}

#[test]
fn musicxml_export_import_round_trip() {
    let score = sample_score();
    let xml = write_musicxml(&score).expect("xml");
    assert!(xml.contains("score-partwise"));
    let back = read_musicxml(&xml).expect("import");
    assert!(!back.tracks.is_empty());
    let pitches: Vec<u8> = back.tracks[0].notes.iter().map(|n| n.pitch).collect();
    assert!(pitches.contains(&60) && pitches.contains(&64) && pitches.contains(&67), "{pitches:?}");
}

#[test]
fn tempo_map_and_hit_point_sync() {
    let mut map = TempoMap::constant_120();
    let q = map.midi_to_tick(480).expect("q");
    assert_eq!(map.tick_to_midi(Tick::ZERO).expect("0"), 0);
    let midi = map.tick_to_midi(q).expect("midi");
    assert_eq!(midi, 480);
    let pos = map.musical_position(Tick::ZERO).expect("pos");
    assert_eq!(pos.bar, 1);
    assert_eq!(pos.beat, 1);

    let bar = map.midi_to_tick(480 * 4).expect("bar");
    map.hit_points.push(HitPoint { id: "h1".into(), video: Tick::ZERO, bar: 1, beat: 1 });
    map.hit_points.push(HitPoint { id: "h2".into(), video: bar, bar: 2, beat: 1 });
    let us = map.tempo_between_hit_points(&map.hit_points[0], &map.hit_points[1]).expect("tempo");
    // One bar of 4/4 at 120 BPM is 2 seconds → 500_000 µs/quarter.
    assert!((i64::from(us) - 500_000).abs() < 2_000, "us={us}");
    assert_eq!(TempoMap::hit_point_frame(&map.hit_points[1], FrameRate::FPS_24), FrameRate::FPS_24.frame_at(bar));
}

#[test]
fn quantize_and_transpose() {
    let mut score = sample_score();
    let q = quarter();
    score.tracks[0].notes[0].start = Tick(q.0 / 10);
    let grid = Tick(q.0 / 4);
    let quantized = quantize(&score, grid, 1, 1).expect("quantize");
    assert_eq!(quantized.tracks[0].notes[0].start.0 % grid.0, 0);
    let up = transpose(&score, 2).expect("transpose");
    assert_eq!(up.tracks[0].notes[1].pitch, 66);
    let loud = velocity_scale(&score, 2, 1).expect("vel");
    assert_eq!(loud.tracks[0].notes[0].velocity, 127);
}

#[test]
fn hit_point_align_rebuilds_tempo() {
    let mut score = sample_score();
    let bar = score.tempo_map.midi_to_tick(480 * 4).expect("bar");
    score.tempo_map.hit_points.push(HitPoint { id: "a".into(), video: Tick::ZERO, bar: 1, beat: 1 });
    score.tempo_map.hit_points.push(HitPoint { id: "b".into(), video: bar, bar: 2, beat: 1 });
    let aligned = align_hit_points(&score).expect("align");
    // the hit-point at the origin replaces the opening tempo: one event per tick
    assert_eq!(aligned.tempo_map.tempos.len(), 1);
    assert_eq!(aligned.tempo_map.tempos.first().map(|t| t.at), Some(Tick::ZERO));
}

#[test]
fn piano_roll_hit_and_move() {
    let score = sample_score();
    let hit = hit_test(&score, 60, Tick::ZERO).expect("hit").expect("note");
    assert_eq!(hit.note.pitch, 60);
    let moved = move_note(&score, 0, 0, quarter(), 1).expect("move");
    assert_eq!(moved.tracks[0].notes.iter().find(|n| n.pitch == 61).map(|n| n.start), Some(quarter()));
    let inserted = insert_note(&moved, 0, MidiNote::checked(72, 70, Tick::ZERO, quarter(), 0).expect("c5")).expect("ins");
    assert!(inserted.tracks[0].notes.iter().any(|n| n.pitch == 72));
}

#[test]
fn offline_render_is_deterministic_finite_and_nonzero() {
    let score = sample_score();
    let frames = 48_000; // 1 s at 48 kHz
    let mut a = BuiltinSynth::new(48_000).expect("48k");
    let mut b = BuiltinSynth::default_48k();
    let out_a = a.render_offline(&score, frames).expect("render a");
    let out_b = b.render_offline(&score, frames).expect("render b");
    assert_eq!(out_a.sample_rate, 48_000);
    assert_eq!(out_a.channels.len(), 2);
    assert_eq!(out_a.channels[0].len(), frames);
    assert!(planar_is_finite(&out_a));
    assert!(planar_energy(&out_a) > 0.0);
    assert_eq!(out_a.channels, out_b.channels);
}

#[test]
fn supported_sample_rates() {
    for rate in [44_100, 48_000, 88_200, 96_000, 176_400] {
        BuiltinSynth::new(rate).expect("rate");
    }
    assert!(BuiltinSynth::new(22_050).is_err());
}

#[test]
fn instrument_sha256_and_no_download() {
    let dir = tempfile::tempdir().expect("tmp");
    let path = dir.path().join("preview.sfz");
    std::fs::write(&path, b"<region> sample=*sine\n").expect("write");
    let desc = load_instrument(&path, None).expect("load");
    assert_eq!(desc.sha256, sha256_hex(b"<region> sample=*sine\n"));
    let again = load_instrument(&path, Some(&desc.sha256)).expect("match");
    assert_eq!(again.name, desc.name);
    assert!(load_instrument(&path, Some("00")).is_err());
    assert!(load_instrument(std::path::Path::new("https://example.invalid/bank.sf2"), None).is_err());
}

#[test]
fn isolated_host_crash_does_not_panic() {
    let mut host = CrashSimulatingHost::crashing();
    let id = host.load(PluginKind::Clap, std::path::Path::new("/tmp/fake.clap")).expect("load");
    let input = crate::sampler::PlanarAudio { sample_rate: 48_000, channels: vec![vec![0.0; 8], vec![0.0; 8]] };
    let err = host.process(id, &input).expect_err("crash");
    let msg = err.to_string();
    assert!(msg.contains("crashed"), "{msg}");
}

#[test]
fn hostile_score_pitch_rejected() {
    assert!(MidiNote::checked(200, 100, Tick::ZERO, Tick(1), 0).is_err());
}
