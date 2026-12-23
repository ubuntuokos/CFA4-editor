//! `audio.spectrogram` is a bounded, non-destructive view of the sequence mix.

use super::*;
use serde_json::json;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

#[test]
fn spectrogram_reads_the_mix_without_changing_the_project() {
    let mut s = demo();
    let before = s.project.clone();
    let dirty = s.is_dirty();
    let r = s.execute("audio.spectrogram", json!({"seconds": 0.25, "fftSize": 512, "hop": 128})).unwrap();
    assert_eq!(r["fftSize"], 512);
    assert_eq!(r["hop"], 128);
    assert_eq!(r["bins"], 257);
    let frames = r["frames"].as_array().unwrap();
    assert!(!frames.is_empty());
    assert!(frames.len() <= 128);
    assert_eq!(frames[0].as_array().unwrap().len(), 257);
    assert_eq!(s.project, before);
    assert_eq!(s.is_dirty(), dirty);
}

#[test]
fn spectrogram_refuses_hostile_parameters() {
    let mut s = demo();
    for p in [json!({"fftSize": 3}), json!({"fftSize": 4096}), json!({"hop": 0}), json!({"seconds": -1}), json!({"seconds": "x"})] {
        assert!(s.execute("audio.spectrogram", p.clone()).is_err(), "{p}");
    }
}
