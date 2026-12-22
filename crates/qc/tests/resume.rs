//! Resumable QC (TV-F1): a run hands out a checkpoint after every finished stream; a run given the
//! checkpoint of the same file continues from it and ends with the same report, and a checkpoint of
//! another file is ignored.

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::expect::Rate;
use cfa4_qc::{Checkpoint, Expectation, Options, QcProfile};
use common::{FPS, Spec};

fn plan(spec: &Spec) -> Expectation {
    Expectation { video: Some(true), frames: Some(u64::from(spec.frames)), frame_rate: Some(Rate { num: i64::from(FPS), den: 1 }), ..Expectation::default() }
}

fn run(bytes: Vec<u8>, spec: &Spec, resume: Option<Checkpoint>) -> (cfa4_qc::Checked, Vec<Checkpoint>) {
    let p = QcProfile::builtin("delivery-web").unwrap();
    let mut seen = Vec::new();
    let c = cfa4_qc::check_resumable("/exports/a.mp4", common::reader(bytes), &p, &plan(spec), Options::default(), &AtomicBool::new(false), resume, &mut |c| {
        seen.push(c.clone());
    })
    .unwrap();
    (c, seen)
}

#[test]
fn a_run_hands_out_a_checkpoint_per_stream_and_survives_json() {
    let spec = Spec { frames: 48, ..Spec::default() };
    let (_, seen) = run(common::mp4(&spec), &spec, None);
    assert_eq!(seen.len(), 2, "one video stream and one audio stream");
    assert!(seen[0].video_done && seen[0].audio_done == 0);
    assert!(seen[1].video_done && seen[1].audio_done == 1);
    // digital silence is −∞ dB, which JSON cannot hold as a number: it must still round-trip
    let json = seen[1].to_json().unwrap();
    assert_eq!(Checkpoint::from_json(&json).unwrap(), seen[1]);
}

#[test]
fn a_resumed_run_ends_with_the_same_report_and_decodes_only_the_rest() {
    let spec = Spec { frames: 48, ..Spec::default() };
    let bytes = common::mp4(&spec);
    let (full, seen) = run(bytes.clone(), &spec, None);
    // resume after the video stream; the audio stream is decoded again
    let (again, rest) = run(bytes.clone(), &spec, Some(seen[0].clone()));
    assert_eq!(rest.len(), 1, "only the audio stream was left to do: {}", rest.len());
    assert_eq!(full.report.checks, again.report.checks);
    assert_eq!(full.report.summary.verdict, again.report.summary.verdict);
    // resume from the last checkpoint: nothing left to decode, still the same report
    let (done, none) = run(bytes.clone(), &spec, seen.last().cloned());
    assert!(none.is_empty());
    assert_eq!(full.report.checks, done.report.checks);
    // a checkpoint is really used: one carrying a different decoded count shows in the result
    let mut doctored = seen[0].clone();
    if let Some(v) = doctored.decode.video.as_mut() {
        v.decoded = 7;
    }
    let (used, _) = run(bytes, &spec, Some(doctored));
    let r = used.report.checks.iter().find(|r| r.id == "integrity.frameCount").expect("frame count result");
    assert_ne!(r.status, full.report.checks.iter().find(|r| r.id == "integrity.frameCount").unwrap().status, "{r:?}");
}

#[test]
fn a_checkpoint_of_another_file_is_ignored() {
    let a = Spec { frames: 48, ..Spec::default() };
    let b = Spec { frames: 72, ..Spec::default() };
    let (_, seen) = run(common::mp4(&a), &a, None);
    let (fresh, _) = run(common::mp4(&b), &b, None);
    let (with_foreign, got) = run(common::mp4(&b), &b, seen.last().cloned());
    assert_eq!(got.len(), 2, "the foreign checkpoint was ignored: everything decoded again");
    assert_eq!(fresh.report.checks, with_foreign.report.checks);
}
