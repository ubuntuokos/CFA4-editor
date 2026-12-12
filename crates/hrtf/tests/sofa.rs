// SPDX-License-Identifier: GPL-3.0-or-later
//! SOFA loading. A real file comes from `CFA4_SOFA_FILE` (for example libmysofa's
//! `MIT_KEMAR_normal_pinna.sofa`, never committed); without it that test skips.

use cfa4_hrtf::{Error, HrtfSet, SofaInfo, sofa_to_maudhrtf};

const INFO: SofaInfo<'static> = SofaInfo { name: "test set", license: "test licence" };

#[test]
fn hostile_bytes_are_errors() {
    for bytes in [&b""[..], b"\x89HDF\r\n\x1a\n", &[0u8; 4096], &[0xFF; 100]] {
        assert!(matches!(sofa_to_maudhrtf(bytes, INFO), Err(Error::Format(_))), "{bytes:?}");
    }
    // a truncated real header prefix never panics
    let mut v = b"\x89HDF\r\n\x1a\n".to_vec();
    v.extend(std::iter::repeat_n(0x7F, 600));
    assert!(sofa_to_maudhrtf(&v, INFO).is_err());
}

#[test]
fn a_real_sofa_file_becomes_a_working_set() {
    let Some(path) = std::env::var_os("CFA4_SOFA_FILE") else {
        assert!(std::env::var_os("CFA4_REQUIRE_ORACLES").is_none(), "CFA4_SOFA_FILE is required");
        eprintln!("CFA4_SOFA_FILE not set: skipped");
        return;
    };
    let bytes = std::fs::read(path).expect("sofa file");
    let set = HrtfSet::from_sofa(&bytes, Some(48_000), INFO).expect("set");
    assert_eq!(set.name(), "test set");
    assert_eq!(set.license(), "test licence");
    assert!(set.direction_count() > 1000);
    // straight ahead is nearly symmetric, a source on the left reaches the left ear first and louder
    let mut left = vec![0.0f32; set.taps()];
    let mut right = vec![0.0f32; set.taps()];
    let n = set.neighbours(90.0, 0.0);
    let dl = set.blend(&n, 0, &mut left);
    let dr = set.blend(&n, 1, &mut right);
    assert!(dl < dr, "left ear first: {dl} {dr}");
    let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
    assert!(energy(&left) > energy(&right));
    let n = set.neighbours(0.0, 0.0);
    let (a, b) = (set.blend(&n, 0, &mut left), set.blend(&n, 1, &mut right));
    assert!((a - b).abs() < 2.0, "front delays {a} {b}");
    let (el, er) = (energy(&left), energy(&right));
    assert!((el / er).ln().abs() < 0.5, "front energies {el} {er}");
    // also at another rate
    assert!(HrtfSet::from_sofa(&bytes, Some(44_100), INFO).is_ok());
}
