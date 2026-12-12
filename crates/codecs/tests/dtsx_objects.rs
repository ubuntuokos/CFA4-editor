// SPDX-License-Identifier: GPL-3.0-or-later
//! DTS:X objects from a Matroska file (`MediaSource::object_audio`, binaural monitor plan B-06).
//! Needs a real DTS:X file, which is never committed: set `CFA4_DTSX_MKV` to one (e.g. the
//! Altitude16 DTS-X sample). Without it the test says so and passes, unless `CFA4_REQUIRE_ORACLES`
//! is set.

use std::sync::Arc;

use cfa4_media::MediaSource;

fn source() -> Option<cfa4_codecs::mkv::MkvSource> {
    let Ok(path) = std::env::var("CFA4_DTSX_MKV") else {
        assert!(std::env::var_os("CFA4_REQUIRE_ORACLES").is_none(), "CFA4_DTSX_MKV is required");
        eprintln!("CFA4_DTSX_MKV is not set: skipped");
        return None;
    };
    let bytes: Arc<[u8]> = std::fs::read(&path).expect("read the DTS:X file").into();
    Some(cfa4_codecs::mkv::MkvSource::open("dtsx.mkv", bytes).expect("open the DTS:X file"))
}

fn energy(v: &[Vec<f32>]) -> f64 {
    v.iter().flatten().map(|x| f64::from(*x) * f64::from(*x)).sum()
}

#[test]
fn dtsx_objects_have_beds_heights_and_objects_and_the_bed_energy_is_kept() {
    let Some(src) = source() else { return };
    let rate = src.info().audio().expect("audio").sample_rate;
    let at = 20 * i64::from(rate);
    let n = 48_000;
    let a = src.object_audio(at, n).expect("a DTS:X programme has objects").expect("decode");
    assert_eq!(a.format, "DTS:X");
    assert_eq!(a.sample_rate, rate);
    assert!(a.objects.len() >= 12, "a bed and the extension feeds: {}", a.objects.len());
    assert!(a.objects.iter().all(|o| o.len() == n));
    assert!(a.objects.iter().any(|o| o.iter().any(|x| x.abs() > 1e-4)), "sound at 20 s");
    assert!(a.current.len() >= a.objects.len() - 1, "every slot has a place: {} of {}", a.current.len(), a.objects.len());
    // the channels the plain decode gives hold the same energy as the signals here: the folds
    // are taken out of the bed and added back as their own signals (within the fit's accuracy)
    let plain = src.audio(at, n, rate).expect("the channels");
    let (p, o) = (energy(&plain.channels), energy(&a.objects));
    let ratio = o / p.max(1e-12);
    println!("{} signals, {} updates; energy ratio objects/channels {ratio:.3}", a.objects.len(), a.events.len());
    assert!((0.8..1.25).contains(&ratio), "energy ratio {ratio}");
    // a jump back and the same block again: the same sound (the fit settles within the warm-up)
    let _ = src.object_audio(0, 480).expect("objects").expect("decode");
    let b = src.object_audio(at, n).expect("objects").expect("decode");
    assert_eq!(a.objects.len(), b.objects.len());
    let (ea, eb) = (energy(&a.objects), energy(&b.objects));
    assert!((ea / eb - 1.0).abs() < 0.02, "after a seek {ea} vs {eb}");
}
