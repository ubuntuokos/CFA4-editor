//! DTS:X objects from a Matroska file (`MediaSource::object_audio`, binaural monitor plan B-06).
//! Needs a real DTS:X file, which is never committed: set `CFA4_DTSX_MKV` to one (e.g. the
//! Altitude16 DTS:X sample); without it the test says so and passes.

use std::sync::Arc;

use cfa4_media::MediaSource;

fn source() -> Option<cfa4_codecs::mkv::MkvSource> {
    let Ok(path) = std::env::var("CFA4_DTSX_MKV") else {
        eprintln!("CFA4_DTSX_MKV is not set: skipped");
        return None;
    };
    let bytes: Arc<[u8]> = std::fs::read(&path).expect("read the DTS:X file").into();
    Some(cfa4_codecs::mkv::MkvSource::open("dtsx.mkv", bytes).expect("open the DTS:X file"))
}

fn energy(v: &[f32]) -> f64 {
    v.iter().map(|x| f64::from(*x) * f64::from(*x)).sum()
}

#[test]
fn dtsx_objects_are_the_bed_taken_apart_and_play_alike_after_a_seek() {
    let Some(src) = source() else { return };
    let rate = src.info().audio().expect("audio").sample_rate;
    let at = 60 * i64::from(rate);
    let n = 48_000;
    let a = src.object_audio(at, n).expect("a DTS:X stream has objects").expect("decode");
    assert_eq!(a.format, "DTS:X");
    assert!(a.objects.iter().all(|o| o.len() == n));
    assert!(a.objects.len() >= 9, "a bed and extension waveforms: {}", a.objects.len());
    assert!(!a.current.is_empty() || !a.events.is_empty(), "objects have states");
    let k = a.objects.len() - 8;
    for e in a.current.iter().chain(&a.events).filter(|e| e.object >= k) {
        println!("waveform {}: gain {} {:?} (energy {:.2})", e.object - k, e.state.gain, e.state.source, energy(&a.objects[e.object]));
    }
    // nothing sounds twice: what the objects hold is not more than the bed they were folded into
    let bed = src.audio(at, n, rate).expect("the rendered bed");
    let folded: f64 = bed.channels.iter().map(|c| energy(c)).sum();
    let apart: f64 = a.objects.iter().map(|o| energy(o)).sum();
    println!("{} objects, {} updates; energy {apart:.1} apart vs {folded:.1} folded (ratio {:.3})", a.objects.len(), a.events.len(), apart / folded);
    assert!(apart > 0.0 && apart < folded * 1.5, "the waveforms are not played on top of the bed again");
    // the next block follows on, and a jump back to the same place gives the same samples
    let a2 = src.object_audio(at + n as i64, n).expect("objects").expect("decode");
    let _ = src.object_audio(0, 480).expect("objects").expect("decode");
    let b = src.object_audio(at, n).expect("objects").expect("decode");
    assert_eq!(a.objects.len(), b.objects.len());
    let worst = a.objects.iter().zip(&b.objects).flat_map(|(x, y)| x.iter().zip(y).map(|(p, q)| (p - q).abs())).fold(0.0f32, f32::max);
    println!("largest difference after a seek: {worst}");
    assert!(worst < 1e-3, "the same samples after a seek: {worst}");
    assert!(a2.objects.iter().any(|o| o.iter().any(|x| x.abs() > 1e-4)));
}
