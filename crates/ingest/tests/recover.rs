//! Fault injection for recovery (plan IN-3): cut a finished recording at EVERY byte offset and
//! check that recovery never panics, keeps every intact frame and never touches the input.

use std::io::Cursor;

use cfa4_ingest::{RecoverError, recover, recover_file};
use cfa4_matroska::{MkvWriter, MuxOptions, TrackKind, TrackSpec};

fn frame(i: usize) -> Vec<u8> {
    (0..64u8).map(|b| b.wrapping_add(i as u8)).collect()
}

fn mkv(frames: usize) -> Vec<u8> {
    let mut spec = TrackSpec::new(TrackKind::Video, "V_UNCOMPRESSED");
    spec.video_size = Some((8, 8));
    let opts = MuxOptions { cluster_duration_ns: 100_000_000, ..MuxOptions::default() };
    let mut w = MkvWriter::new(Cursor::new(Vec::new()), vec![spec], opts).unwrap();
    for i in 0..frames {
        w.write_frame(0, i as i64 * 40_000_000, true, &frame(i), None).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn frames_of(bytes: &[u8]) -> Vec<Vec<u8>> {
    let f = cfa4_matroska::open(bytes.to_vec()).unwrap();
    let n = f.tracks[0].samples.len();
    (0..n).map(|i| f.read_sample(&bytes.to_vec(), 0, i).unwrap()).collect()
}

#[test]
fn mkv_cut_at_every_offset_keeps_all_intact_frames() {
    let full = mkv(30);
    assert_eq!(frames_of(&full).len(), 30);
    let mut last_blocks = 0u64;
    let mut recovered_any = false;
    for cut in 0..=full.len() {
        let input = full[..cut].to_vec();
        let mut out = Vec::new();
        match recover(&mut Cursor::new(&input), &mut out) {
            Ok(rep) => {
                recovered_any = true;
                let got = frames_of(&out);
                assert_eq!(got.len() as u64, rep.blocks_kept, "cut {cut}");
                for (i, g) in got.iter().enumerate() {
                    assert_eq!(*g, frame(i), "cut {cut} frame {i}");
                }
                assert!(rep.blocks_kept >= last_blocks, "monotone at cut {cut}");
                last_blocks = rep.blocks_kept;
                assert_eq!(rep.bytes_out, out.len() as u64);
            }
            Err(RecoverError::Unrecoverable(_)) => assert_eq!(last_blocks, 0, "gave up after recovering at cut {cut}"),
            Err(e) => panic!("cut {cut}: {e}"),
        }
    }
    assert!(recovered_any);
    assert_eq!(last_blocks, 30, "the uncut file keeps every frame");
}

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut v = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(payload);
    v
}

fn fmp4(fragments: usize) -> Vec<u8> {
    let mut v = boxed(b"ftyp", b"iso5\0\0\0\0iso5");
    v.extend(boxed(b"moov", &[0u8; 40]));
    for i in 0..fragments {
        v.extend(boxed(b"moof", &[i as u8; 24]));
        v.extend(boxed(b"mdat", &[i as u8; 100]));
    }
    v
}

#[test]
fn fmp4_cut_at_every_offset_keeps_whole_fragments() {
    let full = fmp4(6);
    let frag = (24 + 8) + (100 + 8);
    let head = full.len() - 6 * frag;
    for cut in 0..=full.len() {
        let input = full[..cut].to_vec();
        let mut out = Vec::new();
        match recover(&mut Cursor::new(&input), &mut out) {
            Ok(rep) => {
                let expect = cut.saturating_sub(head) / frag;
                assert_eq!(rep.units_kept as usize, expect, "cut {cut}");
                assert_eq!(out.len(), head + expect * frag, "cut {cut}");
                assert_eq!(&out[..], &full[..head + expect * frag]);
            }
            Err(RecoverError::Unrecoverable(_)) => assert!(cut < head + frag, "cut {cut}"),
            Err(e) => panic!("cut {cut}: {e}"),
        }
    }
}

#[test]
fn plain_mp4_without_moov_is_unrecoverable() {
    let mut v = boxed(b"ftyp", b"isom\0\0\0\0isom");
    v.extend(boxed(b"mdat", &[1u8; 500]));
    let r = recover(&mut Cursor::new(&v), &mut Vec::new());
    assert!(matches!(r, Err(RecoverError::Unrecoverable(_))));
}

#[test]
fn garbage_is_unrecoverable_not_a_panic() {
    for len in [0usize, 1, 7, 100] {
        let v = vec![0xFFu8; len];
        assert!(recover(&mut Cursor::new(&v), &mut Vec::new()).is_err());
    }
}

#[test]
fn recover_file_writes_new_file_and_leaves_input_byte_identical() {
    let dir = std::env::temp_dir().join(format!("cfa4-ingest-rec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let full = mkv(30);
    let input = dir.join("take.mkv");
    std::fs::write(&input, &full[..full.len() - 17]).unwrap();
    let before = std::fs::read(&input).unwrap();
    let output = dir.join("take.recovered.mkv");
    let rep = recover_file(&input, &output).unwrap();
    assert_eq!(std::fs::read(&input).unwrap(), before, "original untouched");
    assert!(rep.blocks_kept >= 25, "{rep:?}");
    assert_eq!(frames_of(&std::fs::read(&output).unwrap()).len() as u64, rep.blocks_kept);
    // refuses to overwrite, and never writes onto the input
    assert!(matches!(recover_file(&input, &output), Err(RecoverError::OutputExists(_))));
    assert!(matches!(recover_file(&input, &input), Err(RecoverError::OutputIsInput)));
    assert!(!dir.join("take.recovering").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
