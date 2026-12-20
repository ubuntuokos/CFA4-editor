//! `qc.generateCalibrationNoise`: the ST 2095-1 noise in a 24-bit WAV, the limits, the project untouched.

use serde_json::json;

use crate::Session;
use crate::media_test_util::tmp_dir;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[test]
fn writes_the_standards_noise_bit_for_bit_at_both_rates() {
    let dir = tmp_dir("calibration-noise");
    let mut s = demo();
    let before = s.project.clone();
    for rate in [48_000u32, 96_000] {
        let path = dir.join(format!("noise-{rate}.wav"));
        let r = s.execute("qc.generateCalibrationNoise", json!({"path": path.to_string_lossy(), "rate": rate, "channels": 2, "seconds": 1})).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u32_at(&bytes, 24), rate);
        assert_eq!(bytes.len() as u64, r["bytes"].as_u64().unwrap());
        let want = cfa4_qc::pink2095::pink_st2095_24bit(rate, 1.0).unwrap();
        assert_eq!(r["frames"].as_u64().unwrap() as usize, want.len());
        // data chunk: 44-byte header for two channels, then 3 bytes per channel per frame
        assert_eq!(&bytes[36..40], b"data");
        for (i, v) in want.iter().enumerate().step_by(997) {
            let o = 44 + i * 6;
            let got = i32::from_le_bytes([0, bytes[o], bytes[o + 1], bytes[o + 2]]) >> 8;
            assert_eq!(got, *v, "frame {i}");
            assert_eq!(&bytes[o..o + 3], &bytes[o + 3..o + 6], "channels are identical");
        }
    }
    assert!(std::sync::Arc::ptr_eq(&before, &s.project), "the project is untouched");
}

#[test]
fn more_than_two_channels_use_the_extensible_header() {
    let dir = tmp_dir("calibration-noise-multi");
    let path = dir.join("six.wav");
    let mut s = demo();
    s.execute("qc.generateCalibrationNoise", json!({"path": path.to_string_lossy(), "channels": 6, "seconds": 1})).unwrap();
    let b = std::fs::read(&path).unwrap();
    assert_eq!(u32_at(&b, 16), 40);
    assert_eq!(u16::from_le_bytes([b[20], b[21]]), 0xFFFE);
    assert_eq!(u16::from_le_bytes([b[22], b[23]]), 6);
    assert_eq!(&b[60..64], b"data");
    assert_eq!(u32_at(&b, 4) as usize, b.len() - 8);
}

#[test]
fn bad_parameters_and_existing_files_are_refused() {
    let dir = tmp_dir("calibration-noise-bad");
    let p = dir.join("x.wav").to_string_lossy().into_owned();
    let mut s = demo();
    let bad = |s: &mut Session, v: serde_json::Value| s.execute("qc.generateCalibrationNoise", v).is_err();
    assert!(bad(&mut s, json!({})), "no path");
    assert!(bad(&mut s, json!({"path": dir.join("x.mp3").to_string_lossy()})));
    assert!(bad(&mut s, json!({"path": p, "rate": 44_100})));
    assert!(bad(&mut s, json!({"path": p, "channels": 0})));
    assert!(bad(&mut s, json!({"path": p, "channels": 65})));
    assert!(bad(&mut s, json!({"path": p, "seconds": 0})));
    assert!(bad(&mut s, json!({"path": p, "seconds": 601})));
    assert!(bad(&mut s, json!({"path": p, "seconds": -1})));
    // within the generator's limits but over this command's file-size limit
    assert!(bad(&mut s, json!({"path": p, "rate": 96_000, "channels": 64, "seconds": 600})));
    assert!(!std::path::Path::new(&p).exists(), "a refused call writes nothing");
    s.execute("qc.generateCalibrationNoise", json!({"path": p, "seconds": 1})).unwrap();
    assert!(bad(&mut s, json!({"path": p, "seconds": 1})), "exists without overwrite");
    s.execute("qc.generateCalibrationNoise", json!({"path": p, "seconds": 1, "overwrite": true})).unwrap();
}
