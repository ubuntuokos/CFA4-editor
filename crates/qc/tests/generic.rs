//! Sample-level analysis of containers without an MP4 sample index (MXF, Matroska, WAV, …): the
//! full decode runs through the playback reader, so `integrity.decode` and the audio checks
//! measure instead of reporting NOT_RUN ("covers MP4 / MOV only").

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::{Expectation, Options, QcProfile, Status};

const RATE: u32 = 48_000;
const PROFILE: &str = "schema = \"cfa4-qc-profile/1\"\nid = \"generic-test\"\nversion = 1\ntitle = \"t\"\n\
    [checks.\"probe.open\"]\n[checks.\"integrity.decode\"]\n[checks.\"audio.loudness\"]\npass = { min = -40.0, max = 0.0 }\naccept = { min = -50.0, max = 5.0 }\n";

fn wav(seconds: u32, amp: f32) -> Vec<u8> {
    let frames = (RATE * seconds) as usize;
    let data_len = (frames * 4) as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        let v = ((i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * amp * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn run(bytes: Vec<u8>) -> cfa4_qc::Checked {
    let p = QcProfile::from_toml(PROFILE).unwrap();
    let expect = Expectation { video: Some(false), ..Expectation::default() };
    cfa4_qc::check_with_outputs("/exports/a.wav", common::reader(bytes), &p, &expect, Options::default(), &AtomicBool::new(false)).unwrap()
}

fn result<'a>(c: &'a cfa4_qc::Checked, id: &str) -> &'a cfa4_qc::CheckResult {
    c.report.checks.iter().find(|r| r.id == id).expect("result")
}

#[test]
fn a_non_mp4_file_is_decoded_and_measured() {
    let c = run(wav(4, 0.25));
    assert_eq!(result(&c, "integrity.decode").status, Status::Pass, "{:?}", result(&c, "integrity.decode"));
    let l = result(&c, "audio.loudness");
    assert_ne!(l.status, Status::NotRun, "{l:?}");
    // a -12 dBFS stereo sine measures near -15 LUFS; the point is that it is measured at all
    let v = l.value.expect("a measured value");
    assert!((-25.0..-5.0).contains(&v), "{v}");
}

const Y4M_PROFILE: &str = "schema = \"cfa4-qc-profile/1\"\nid = \"generic-video\"\nversion = 1\ntitle = \"t\"\n\
    [checks.\"probe.open\"]\n[checks.\"integrity.decode\"]\n[checks.\"video.black\"]\n[checks.\"video.frozen\"]\n";

/// 16x16 4:2:0 at 25 fps; `luma(i)` is the grey level of picture `i`.
fn y4m(frames: usize, luma: impl Fn(usize) -> u8) -> Vec<u8> {
    let mut out = b"YUV4MPEG2 W16 H16 F25:1 Ip A1:1 C420jpeg\n".to_vec();
    for i in 0..frames {
        out.extend_from_slice(b"FRAME\n");
        out.extend(std::iter::repeat_n(luma(i), 256));
        out.extend(std::iter::repeat_n(128u8, 128));
    }
    out
}

fn run_y4m(bytes: Vec<u8>) -> cfa4_qc::Checked {
    let p = QcProfile::from_toml(Y4M_PROFILE).unwrap();
    let expect = Expectation { video: Some(true), ..Expectation::default() };
    cfa4_qc::check_with_outputs("/exports/a.y4m", common::reader(bytes), &p, &expect, Options::default(), &AtomicBool::new(false)).unwrap()
}

#[test]
fn a_non_mp4_video_gets_the_picture_checks() {
    // pictures that always change: decoded and measured, nothing frozen
    let c = run_y4m(y4m(100, |i| if i % 2 == 0 { 20 } else { 200 }));
    assert_eq!(result(&c, "integrity.decode").status, Status::Pass, "{:?}", result(&c, "integrity.decode"));
    assert_eq!(result(&c, "video.frozen").status, Status::Pass, "{:?}", result(&c, "video.frozen"));
    // a picture held for four seconds is frozen
    let c = run_y4m(y4m(100, |_| 90));
    let f = result(&c, "video.frozen");
    assert_eq!(f.status, Status::Warn, "{f:?}");
    assert!(!f.events.is_empty());
    // all-black pictures fail video.black
    let c = run_y4m(y4m(50, |_| 16));
    assert_eq!(result(&c, "video.black").status, Status::Fail, "{:?}", result(&c, "video.black"));
}
