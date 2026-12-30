// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! The host process against the test synth, including the ways a plugin can go wrong.

use std::path::PathBuf;
use std::time::Duration;

use cfa4_midi::{MidiNote, MidiTrack, PlanarAudio, ScoreDocument};
use cfa4_plugin_host_client::{Error, Host};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const RATE: u32 = 48_000;

/// The example plugin as a `.clap` file in its own folder.
fn synth() -> (tempfile::TempDir, PathBuf) {
    let exe = std::env::current_exe().unwrap();
    let built = exe.parent().and_then(|d| d.parent()).unwrap().join("examples/libcfa4_test_synth.so");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.clap");
    std::fs::copy(&built, &path).unwrap();
    (dir, path)
}

fn host() -> Host {
    Host::new(env!("CARGO_BIN_EXE_cfa4-plugin-host"))
}

/// One note on `key` from 0.25 s to 0.75 s.
fn score(key: u8) -> ScoreDocument {
    let mut score = ScoreDocument::new("t");
    let mut track = MidiTrack::new("t", 0);
    let quarter = TICKS_PER_SECOND / 4;
    track.notes.push(MidiNote::checked(key, 100, Tick(quarter), Tick(2 * quarter), 0).unwrap());
    score.tracks.push(track);
    score
}

fn peak(audio: &PlanarAudio, from: usize, to: usize) -> f32 {
    audio.channels.iter().flat_map(|c| &c[from..to]).fold(0.0, |m, s| m.max(s.abs()))
}

fn check_sound(audio: &PlanarAudio) {
    assert_eq!(audio.channels.len(), 2);
    assert_eq!(audio.channels[0].len(), RATE as usize);
    assert_eq!(peak(audio, 0, 11_999), 0.0, "silent before the note");
    assert!(peak(audio, 12_000, 36_000) > 0.2);
    assert_eq!(peak(audio, 36_001, 48_000), 0.0, "silent after the note");
    let crossings = audio.channels[0][12_000..36_000].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    assert!((218..=221).contains(&crossings), "440 Hz for half a second: {crossings}");
}

#[test]
fn a_confined_plugin_plays_the_score_at_the_right_time_and_pitch() {
    let (_dir, path) = synth();
    let first = host().render(&path, None, &score(69), RATE, RATE as usize).unwrap();
    check_sound(&first);
    let again = host().render(&path, Some("org.cfa4.test-synth"), &score(69), RATE, RATE as usize).unwrap();
    assert_eq!(first, again, "deterministic");
}

#[test]
fn a_wrong_file_or_plugin_is_an_error() {
    let (dir, path) = synth();
    let missing = host().render(&path, Some("nobody"), &score(69), RATE, 100);
    assert!(matches!(missing, Err(Error::Refused(m)) if m.contains("no such plugin")));
    let junk = dir.path().join("junk.clap");
    std::fs::write(&junk, b"not a library").unwrap();
    assert!(matches!(host().render(&junk, None, &score(69), RATE, 100), Err(Error::Refused(_))));
}

#[test]
fn a_crashing_hanging_or_flooding_plugin_is_an_error() {
    let (_dir, path) = synth();
    let render = |key, host: Host| host.render(&path, None, &score(key), RATE, RATE as usize);
    assert!(matches!(render(0, host()), Err(Error::Crashed(_))));
    assert!(matches!(render(1, host().with_timeout(Duration::from_secs(3))), Err(Error::Timeout)));
    assert!(matches!(render(2, host().with_timeout(Duration::from_secs(30))), Err(Error::TooMuchOutput)));
    check_sound(&render(69, host()).unwrap());
}

#[test]
fn a_plugin_cannot_open_a_socket() {
    let (_dir, path) = synth();
    let open = host().without_confinement_for_tests().render(&path, None, &score(3), RATE, RATE as usize).unwrap();
    assert!(peak(&open, 12_000, 36_000) > 0.0, "the probe works unconfined");
    let confined = host().render(&path, None, &score(3), RATE, RATE as usize).unwrap();
    assert_eq!(peak(&confined, 0, 48_000), 0.0);
}

#[test]
fn score_render_plays_through_the_plugin() {
    let (dir, path) = synth();
    // the engine finds the host next to the running program
    let beside = std::env::current_exe().unwrap().with_file_name("cfa4-plugin-host");
    std::fs::copy(env!("CARGO_BIN_EXE_cfa4-plugin-host"), &beside).unwrap();
    let mut s = cfa4_engine::Session::default();
    let call = |s: &mut cfa4_engine::Session, id: &str, params| s.execute(id, params).unwrap();
    call(&mut s, "file.openDemoProject", serde_json::json!({}));
    call(&mut s, "score.new", serde_json::json!({}));
    call(&mut s, "score.track.add", serde_json::json!({}));
    call(&mut s, "score.note.add", serde_json::json!({"track": 0, "pitch": 69, "start": 0, "duration": TICKS_PER_SECOND}));
    let wav = dir.path().join("out.wav");
    call(&mut s, "score.render", serde_json::json!({"path": wav, "instrument": path}));
    let bytes = std::fs::read(&wav).unwrap();
    assert!(bytes[44..].iter().any(|b| *b != 0), "not silent");
    let gone = s.execute("score.render", serde_json::json!({"path": wav, "instrument": path, "plugin": "nobody"}));
    assert!(gone.unwrap_err().to_string().contains("no such plugin"));
}

/// The LV2 path against a real instrument: `mda ePiano` from Ubuntu's `mda-lv2`.
#[test]
fn a_confined_lv2_instrument_plays_the_score() {
    let bundle = std::path::Path::new("/usr/lib/lv2/mda.lv2");
    if !bundle.is_dir() {
        assert!(std::env::var_os("CFA4_REQUIRE_ORACLES").is_none(), "mda-lv2 is not installed");
        eprintln!("skipped: mda-lv2 is not installed");
        return;
    }
    let piano = Some("http://drobilla.net/plugins/mda/EPiano");
    let audio = host().render(bundle, piano, &score(69), RATE, RATE as usize).unwrap();
    assert_eq!(audio.channels[0].len(), RATE as usize);
    assert!(peak(&audio, 0, 11_999) < 1e-4, "quiet before the note");
    assert!(peak(&audio, 12_000, 36_000) > 0.01, "the note sounds");
    // without a URI the first instrument of the bundle plays
    assert!(peak(&host().render(bundle, None, &score(69), RATE, RATE as usize).unwrap(), 12_000, 36_000) > 0.0);
    let missing = host().render(bundle, Some("urn:nobody"), &score(69), RATE, 100);
    assert!(matches!(missing, Err(Error::Refused(m)) if m.contains("no such instrument")));
}
