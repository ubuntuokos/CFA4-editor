use super::*;

fn h(n: u8) -> GraphHash {
    GraphHash([n; 32])
}

fn cp(done: u64) -> Checkpoint {
    Checkpoint::new(h(1), h(2), 100, done, done * 1000)
}

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-ckpt-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn encode_decode_round_trip() {
    let c = cp(40);
    assert_eq!(decode(&encode(&c).unwrap()).unwrap(), c);
}

#[test]
fn graph_hash_hex_round_trip_and_rejects_bad_text() {
    let x = GraphHash([0xab; 32]);
    assert_eq!(GraphHash::from_hex(&x.to_hex()), Some(x));
    assert_eq!(GraphHash::from_hex(""), None);
    assert_eq!(GraphHash::from_hex(&"A".repeat(64)), None, "upper case is not canonical");
    assert_eq!(GraphHash::from_hex(&"g".repeat(64)), None);
    assert_eq!(GraphHash::from_hex(&"a".repeat(63)), None);
}

#[test]
fn every_single_bit_flip_is_detected() {
    let bytes = encode(&cp(40)).unwrap();
    for i in 0..bytes.len() {
        for bit in 0..8 {
            let mut b = bytes.clone();
            b[i] ^= 1 << bit;
            assert!(decode(&b).is_err(), "flip of byte {i} bit {bit} went unnoticed");
        }
    }
}

#[test]
fn every_truncation_is_detected() {
    let bytes = encode(&cp(40)).unwrap();
    for n in 0..bytes.len() {
        assert!(decode(&bytes[..n]).is_err(), "cut at {n} went unnoticed");
    }
}

#[test]
fn appended_garbage_and_empty_input_are_errors() {
    let mut bytes = encode(&cp(40)).unwrap();
    bytes.extend_from_slice(b"junk");
    assert!(decode(&bytes).is_err());
    assert_eq!(decode(b""), Err(CheckpointError::Truncated));
    assert_eq!(decode(b"hello world, this is not a checkpoint at all............................................"), Err(CheckpointError::BadMagic));
}

#[test]
fn oversized_input_is_refused_without_parsing() {
    assert_eq!(decode(&vec![0u8; MAX_BYTES as usize + 1]), Err(CheckpointError::TooLarge));
}

#[test]
fn a_valid_checksum_over_nonsense_is_still_rejected() {
    // Correct framing and checksum, but the numbers contradict each other.
    let bad = Checkpoint { frames_done: 101, ..cp(40) };
    assert!(matches!(decode(&encode(&bad).unwrap()), Err(CheckpointError::Malformed(_))));
    let old = Checkpoint { version: 0, ..cp(40) };
    assert_eq!(decode(&encode(&old).unwrap()), Err(CheckpointError::UnsupportedVersion(0)));
}

#[test]
fn save_load_round_trip_and_missing_file() {
    let d = tmp_dir("rt");
    let p = d.join("job.ckpt");
    assert_eq!(load(&p), Ok(None));
    save(&p, &cp(10)).unwrap();
    assert_eq!(load(&p), Ok(Some(cp(10))));
    save(&p, &cp(20)).unwrap();
    assert_eq!(load(&p), Ok(Some(cp(20))), "a newer checkpoint replaces the older one");
    assert!(!d.join("job.ckpt.tmp").exists(), "no temp file is left behind");
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_crash_between_temp_write_and_rename_keeps_the_previous_checkpoint() {
    let d = tmp_dir("crash");
    let p = d.join("job.ckpt");
    save(&p, &cp(10)).unwrap();
    // A killed writer leaves a half-written temp file; the real file is untouched.
    fs::write(d.join("job.ckpt.tmp"), b"CFA4CKPT1\n{\"vers").unwrap();
    assert_eq!(load(&p), Ok(Some(cp(10))));
    save(&p, &cp(30)).unwrap();
    assert_eq!(load(&p), Ok(Some(cp(30))));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_damaged_file_on_disk_is_an_error_not_a_panic() {
    let d = tmp_dir("bad");
    let p = d.join("job.ckpt");
    save(&p, &cp(10)).unwrap();
    let mut b = fs::read(&p).unwrap();
    let mid = b.len() / 2;
    b[mid] ^= 0xff;
    fs::write(&p, &b).unwrap();
    assert!(load(&p).is_err());
    fs::write(&p, vec![0u8; MAX_BYTES as usize + 1]).unwrap();
    assert_eq!(load(&p), Err(CheckpointError::TooLarge));
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn resume_continues_only_on_a_full_match() {
    assert_eq!(resume_decision(Ok(Some(cp(40))), h(1), h(2), 100), Resume::From { frame: 40, output_bytes: 40_000 });
}

#[test]
fn any_mismatch_restarts_from_the_beginning() {
    let r = |loaded, g, s, n| resume_decision(loaded, h(g), h(s), n);
    assert_eq!(r(Ok(None), 1, 2, 100), Resume::Restart(RestartReason::NoCheckpoint));
    assert_eq!(r(Ok(Some(cp(40))), 9, 2, 100), Resume::Restart(RestartReason::GraphChanged));
    assert_eq!(r(Ok(Some(cp(40))), 1, 9, 100), Resume::Restart(RestartReason::SettingsChanged));
    assert_eq!(r(Ok(Some(cp(40))), 1, 2, 99), Resume::Restart(RestartReason::FrameCountChanged));
    assert_eq!(r(Ok(Some(cp(0))), 1, 2, 100), Resume::Restart(RestartReason::NothingDone));
    assert!(matches!(r(Err(CheckpointError::ChecksumMismatch), 1, 2, 100), Resume::Restart(RestartReason::Corrupt(_))));
    // A checkpoint that claims more frames than the job has is never trusted, even if it got past
    // `decode` (built by hand here).
    let weird = Checkpoint { frames_done: 200, frame_count: 100, ..cp(0) };
    assert_eq!(r(Ok(Some(weird)), 1, 2, 100), Resume::Restart(RestartReason::FrameCountChanged));
}

#[test]
fn a_finished_job_reports_complete() {
    assert_eq!(resume_decision(Ok(Some(cp(100))), h(1), h(2), 100), Resume::Complete { output_bytes: 100_000 });
}
