// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! SF2 and SFZ playback with instruments built here (no third-party samples).

use cfa4_midi::{BankSampler, MidiNote, MidiTrack, PlanarAudio, SamplerEngine, ScoreDocument, open_instrument, planar_energy, write_wav};
use cfa4_time::Tick;

const RATE: u32 = 48_000;
const SECOND: i64 = 254_016_000_000;

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn record(size: usize, fields: &[(usize, &[u8])]) -> Vec<u8> {
    let mut out = vec![0u8; size];
    for (at, bytes) in fields {
        out[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    out
}

/// A period of 100 frames, at 48 kHz: 480 Hz.
fn wave() -> Vec<i16> {
    (0..1000).map(|i| ((i as f32 / 100.0 * std::f32::consts::TAU).sin() * 16000.0) as i16).collect()
}

/// One preset (0:0), one instrument, one looped sample with root key 60.
fn sf2() -> Vec<u8> {
    let le = |v: u16| v.to_le_bytes();
    let bags = |a: u16, b: u16| [le(a), le(0), le(b), le(0)].concat();
    let smpl: Vec<u8> = wave().iter().flat_map(|s| s.to_le_bytes()).collect();
    let phdr = [record(38, &[(0, b"Test")]), record(38, &[(0, b"EOP"), (24, &le(1))])].concat();
    let inst = [record(22, &[(0, b"Test")]), record(22, &[(0, b"EOI"), (20, &le(1))])].concat();
    let shdr = [
        record(46, &[(24, &1000u32.to_le_bytes()), (28, &100u32.to_le_bytes()), (32, &900u32.to_le_bytes()), (36, &RATE.to_le_bytes()), (40, &[60])]),
        record(46, &[(0, b"EOS")]),
    ]
    .concat();
    let pgen = [le(41), le(0), le(0), le(0)].concat();
    let igen = [le(54), le(1), le(53), le(0), le(0), le(0)].concat();
    let mut pdta = b"pdta".to_vec();
    for (id, body) in [(b"phdr", phdr), (b"pbag", bags(0, 1)), (b"pgen", pgen), (b"inst", inst), (b"ibag", bags(0, 2)), (b"igen", igen), (b"shdr", shdr)] {
        pdta.extend(chunk(id, &body));
    }
    let mut sdta = b"sdta".to_vec();
    sdta.extend(chunk(b"smpl", &smpl));
    let mut body = b"sfbk".to_vec();
    body.extend(chunk(b"LIST", &sdta));
    body.extend(chunk(b"LIST", &pdta));
    chunk(b"RIFF", &body)
}

fn wav16() -> Vec<u8> {
    let data: Vec<u8> = wave().iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut format = Vec::new();
    for part in [&1u16.to_le_bytes()[..], &1u16.to_le_bytes(), &RATE.to_le_bytes(), &(RATE * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()] {
        format.extend_from_slice(part);
    }
    let mut body = b"WAVE".to_vec();
    body.extend(chunk(b"fmt ", &format));
    body.extend(chunk(b"data", &data));
    chunk(b"RIFF", &body)
}

fn score(pitch: u8, seconds: i64) -> ScoreDocument {
    let mut score = ScoreDocument::new("t");
    let mut track = MidiTrack::new("t", 0);
    track.notes.push(MidiNote::checked(pitch, 127, Tick(0), Tick(seconds * SECOND), 0).unwrap());
    score.tracks.push(track);
    score
}

fn rising_crossings(audio: &PlanarAudio, frames: usize) -> usize {
    audio.channels[0][..frames].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

#[test]
fn an_sf2_preset_plays_at_pitch_loops_and_stops() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sf2");
    std::fs::write(&path, sf2()).unwrap();
    let mut sampler = BankSampler::new(open_instrument(&path, 0, 0).unwrap(), RATE).unwrap();
    let audio = sampler.render_offline(&score(60, 1), 2 * RATE as usize).unwrap();
    assert!((478..=481).contains(&rising_crossings(&audio, RATE as usize)), "480 Hz at the root key");
    assert_eq!(planar_energy(&PlanarAudio { sample_rate: RATE, channels: vec![audio.channels[0][50_000..].to_vec()] }), 0.0);
    let octave = sampler.render_offline(&score(72, 1), RATE as usize).unwrap();
    assert!((956..=962).contains(&rising_crossings(&octave, RATE as usize)), "an octave up doubles it");
    assert!(open_instrument(&path, 0, 5).is_err(), "no such preset");
}

#[test]
fn an_sfz_file_plays_its_region_and_cannot_reach_outside_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a wave.wav"), wav16()).unwrap();
    let path = dir.path().join("t.sfz");
    std::fs::write(&path, "// test\n<group> ampeg_release=0.1\n<region> sample=a wave.wav lokey=c3 hikey=72 pitch_keycenter=c4 loop_mode=loop_continuous\n")
        .unwrap();
    let mut sampler = BankSampler::new(open_instrument(&path, 0, 0).unwrap(), RATE).unwrap();
    let audio = sampler.render_offline(&score(60, 1), RATE as usize).unwrap();
    assert!((478..=481).contains(&rising_crossings(&audio, RATE as usize)));
    let outside = sampler.render_offline(&score(100, 1), 1000).unwrap();
    assert_eq!(planar_energy(&outside), 0.0, "no zone for this key");

    for name in ["../a.wav", "/etc/passwd"] {
        std::fs::write(&path, format!("<region> sample={name}\n")).unwrap();
        assert!(open_instrument(&path, 0, 0).unwrap_err().to_string().contains("outside"), "{name}");
    }
    let wav = write_wav(&audio).unwrap();
    assert_eq!(wav.len(), 44 + RATE as usize * 8);
}

#[test]
fn damaged_banks_are_errors_not_panics() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sf2");
    let good = sf2();
    for cut in (0..good.len()).step_by(97) {
        std::fs::write(&path, &good[..cut]).unwrap();
        assert!(open_instrument(&path, 0, 0).is_err());
    }
    // every 16-bit field of the tables set to its largest value in turn
    for at in (good.len() - 400..good.len() - 1).step_by(2) {
        let mut broken = good.clone();
        broken[at..at + 2].copy_from_slice(&[0xff, 0xff]);
        std::fs::write(&path, &broken).unwrap();
        if let Ok(instrument) = open_instrument(&path, 0, 0) {
            let mut sampler = BankSampler::new(instrument, RATE).unwrap();
            sampler.render_offline(&score(60, 1), 4800).unwrap();
        }
    }
}

#[test]
fn the_synth_follows_the_pedal_the_levels_the_pan_and_the_bend() {
    use cfa4_midi::score::PitchBend;
    use cfa4_midi::{BuiltinSynth, ControlChange};
    let cc = |controller, value, at| ControlChange { at: Tick(at), channel: 0, controller, value };
    let frames = 4 * RATE as usize;
    let play = |score: &ScoreDocument| BuiltinSynth::new(RATE).unwrap().render_offline(score, frames).unwrap();
    let energy = |a: &PlanarAudio, channel: usize, from: usize, to: usize| {
        a.channels[channel][from * RATE as usize / 10..to * RATE as usize / 10].iter().map(|s| f64::from(*s).powi(2)).sum::<f64>()
    };
    let plain = play(&score(69, 1));

    let mut pedal = score(69, 1);
    pedal.tracks[0].controls = vec![cc(64, 127, 0), cc(64, 0, 3 * SECOND)];
    let held = play(&pedal);
    assert_eq!(energy(&plain, 0, 15, 25), 0.0);
    assert!(energy(&held, 0, 15, 25) > 1.0, "the pedal holds the note");
    assert_eq!(energy(&held, 0, 31, 40), 0.0, "and lets go when lifted");

    let mut level = score(69, 1);
    level.tracks[0].controls = vec![cc(7, 0, SECOND / 2), cc(10, 127, 0)];
    let shaped = play(&level);
    assert_eq!(energy(&shaped, 0, 0, 5), 0.0, "panned hard right");
    assert!(energy(&shaped, 1, 0, 5) > 1.0);
    assert_eq!(energy(&shaped, 1, 6, 10), 0.0, "volume zero");

    let mut bent = score(69, 1);
    bent.tracks[0].bends = vec![PitchBend { at: Tick(0), channel: 0, value: 8191 }];
    let rate = RATE as usize;
    let (low, high) = (rising_crossings(&plain, rate), rising_crossings(&play(&bent), rate));
    assert!((438..=441).contains(&low), "{low}");
    assert!((492..=495).contains(&high), "two semitones up: {high}");
}
