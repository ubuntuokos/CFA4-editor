//! `.dsf` and `.dff` files read through the media source: the same 88.2 kHz PCM as
//! `cfa4_dsd::decimate::to_pcm`, with the DSD rate and container in the media info.

use cfa4_dsd::{DSD64, decimate, dff, dsf, modulate};

fn sine(freq: f64, n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 * (2.0 * std::f64::consts::PI * freq * i as f64 / 88_200.0).sin()) as f32).collect()
}

#[test]
fn dsd_files_read_through_the_media_source() {
    let pcm = vec![sine(997.0, 30_000), sine(1500.0, 30_000)];
    let (dsd, _) = modulate::encode(&pcm, 88_200, DSD64).unwrap();
    let (_, want) = decimate::to_pcm(&dsd).unwrap();
    for (name, bytes, container) in [("tone.dsf", dsf::write(&dsd).unwrap(), "DSF"), ("tone.DFF", dff::write(&dsd).unwrap(), "DSDIFF")] {
        let s = cfa4_codecs::open_bytes(name, bytes.into()).unwrap();
        let info = s.info();
        assert_eq!(info.container, container);
        let a = info.audio().unwrap();
        assert_eq!((a.sample_rate, a.channels, a.codec.as_str(), a.bits_per_sample), (88_200, 2, "DSD64", Some(1)));
        let read = |from: usize, n: usize| s.audio(from as i64, n, 88_200).unwrap().channels;
        assert_eq!(read(0, want[0].len()), want);
        assert_eq!(read(12_345, 4000)[1], want[1][12_345..16_345]);
    }
}

#[test]
fn damaged_dsd_is_an_error_not_a_panic() {
    assert!(cfa4_codecs::open_bytes("bad.dsf", b"DSD \x1c\0\0\0".to_vec().into()).is_err());
    assert!(cfa4_codecs::open_bytes("bad.dff", b"FRM8".to_vec().into()).is_err());
}
