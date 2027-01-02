// SPDX-License-Identifier: GPL-3.0-or-later
//! KDN-14 slice S3: the slice files of a sliced render are joined into one verified file.

use std::io::Cursor;
use std::path::PathBuf;

use cfa4_isobmff::{Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_render_slices::join::verify;
use cfa4_render_slices::{JoinError, join_slices};

/// A small AAC MP4: `n` samples whose bytes are `seed`, `seed + 1`, ….
fn part(seed: u8, n: usize, channels: u32) -> Vec<u8> {
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = w.add_track(TrackConfig::new(SampleEntry::aac(vec![0x12, 0x10], channels, 44100), 44100)).unwrap();
    for i in 0..n {
        let data = vec![seed.wrapping_add(i as u8); 20 + i];
        w.write_sample(t, WriteSample { data: &data, duration: 1024, composition_offset: 0, is_sync: true }).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn write(dir: &std::path::Path, name: &str, b: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, b).unwrap();
    p
}

#[test]
fn slices_join_into_one_verified_file_without_a_temporary_left() {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "s0.mp4", &part(1, 3, 2));
    let b = write(dir.path(), "s1.mp4", &part(50, 4, 2));
    let out = dir.path().join("final.mp4");
    let r = join_slices(&[a, b], &out, Brand::Mp4).unwrap();
    assert_eq!((r.slices, r.samples), (2, 7));
    assert_eq!(r.bytes, std::fs::metadata(&out).unwrap().len());
    assert!(!dir.path().join(".final.mp4.part").exists());
    let f = cfa4_isobmff::open(std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(f.tracks[0].samples.len(), 7);
}

#[test]
fn a_changed_payload_byte_fails_the_read_back_check() {
    let (p0, p1) = (part(1, 3, 2), part(50, 4, 2));
    let joined = cfa4_isobmff::concat(&[&p0, &p1], Brand::Mp4).unwrap();
    assert_eq!(verify(&joined, &[&p0, &p1]).unwrap(), 7);
    // the same bytes checked against slices whose payload differs: refused with a named sample
    let other = part(9, 3, 2);
    let err = verify(&joined, &[&other, &p1]).unwrap_err();
    assert!(matches!(&err, JoinError::Verify(m) if m.contains("payload")), "{err}");
    // fewer slices than were joined: the sample counts differ
    assert!(matches!(verify(&joined, &[&p0]).unwrap_err(), JoinError::Verify(_)));
}

#[test]
fn slices_of_different_streams_are_refused_and_no_file_appears() {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "s0.mp4", &part(1, 3, 2));
    let b = write(dir.path(), "s1.mp4", &part(50, 3, 1));
    let out = dir.path().join("final.mp4");
    assert!(matches!(join_slices(&[a, b], &out, Brand::Mp4).unwrap_err(), JoinError::Join(_)));
    assert!(!out.exists());
    assert!(!dir.path().join(".final.mp4.part").exists());
}

#[test]
fn hostile_requests_are_refused_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("final.mp4");
    assert_eq!(join_slices(&[], &out, Brand::Mp4).unwrap_err(), JoinError::SliceCount(0));
    let missing = dir.path().join("nope.mp4");
    assert!(matches!(join_slices(&[missing], &out, Brand::Mp4).unwrap_err(), JoinError::Read { .. }));
    let junk = write(dir.path(), "junk.mp4", &[0u8; 64]);
    assert!(matches!(join_slices(&[junk], &out, Brand::Mp4).unwrap_err(), JoinError::Join(_)));
    assert!(!out.exists());
    // a destination with no file name
    let a = write(dir.path(), "s0.mp4", &part(1, 2, 2));
    assert!(matches!(join_slices(&[a], std::path::Path::new("/"), Brand::Mp4).unwrap_err(), JoinError::Write(_)));
    // more slices than the limit
    let many: Vec<PathBuf> = (0..=cfa4_render_slices::join::MAX_SLICES).map(|i| dir.path().join(format!("x{i}"))).collect();
    assert!(matches!(join_slices(&many, &out, Brand::Mp4).unwrap_err(), JoinError::SliceCount(_)));
}
