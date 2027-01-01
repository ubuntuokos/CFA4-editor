use std::io::Cursor;

use cfa4_color::Transfer;
use cfa4_color::spaces::{Gamut, apply3, gamut_matrix, to_f32};
use cfa4_frame::PixelData;
use image::ImageEncoder;
use moxcms::{ColorProfile, ToneReprCurve};

use super::*;
use crate::still::{IccStatus, StillSource};
use crate::{FrameRequest, MediaSource};

fn profile_bytes(p: &ColorProfile) -> Vec<u8> {
    p.encode().expect("encode profile")
}

/// Display P3 as an ICC profile without the CICP tag (a plain matrix profile).
fn p3() -> Vec<u8> {
    let mut p = ColorProfile::new_display_p3();
    p.cicp = None;
    profile_bytes(&p)
}

fn png(rgba: &[u8], w: u32, h: u32, icc: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = image::codecs::png::PngEncoder::new(Cursor::new(&mut out));
    if let Some(icc) = icc {
        e.set_icc_profile(icc.to_vec()).expect("set profile");
    }
    e.write_image(rgba, w, h, image::ExtendedColorType::Rgba8).expect("encode");
    out
}

fn jpeg(rgb: &[u8], w: u32, h: u32, icc: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 100);
    e.set_icc_profile(icc.to_vec()).expect("set profile");
    e.write_image(rgb, w, h, image::ExtendedColorType::Rgb8).expect("encode");
    out
}

fn frame(s: &dyn MediaSource) -> std::sync::Arc<cfa4_frame::VideoFrame> {
    s.video_frame(FrameRequest::full(cfa4_time::Tick::ZERO)).expect("frame")
}

fn linear(s: &dyn MediaSource) -> Vec<f32> {
    match &frame(s).data {
        PixelData::RgbaF32(p) => p.to_vec(),
        other => panic!("not converted: {other:?}"),
    }
}

/// CIE ΔE2000 (with L*a*b* from linear Rec.709, D65 white).
fn delta_e(a: [f32; 3], b: [f32; 3]) -> f64 {
    cfa4_metrics::ciede2000(&lab(a), &lab(b))
}

fn lab(c: [f32; 3]) -> cfa4_metrics::Lab {
    let [r, g, b] = c.map(f64::from);
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    cfa4_metrics::Lab { l: 116.0 * f(y) - 16.0, a: 500.0 * (f(x) - f(y)), b: 200.0 * (f(y) - f(z)) }
}

const SAMPLES: [[u8; 3]; 8] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0], [128, 128, 128], [200, 90, 40], [12, 20, 30]];

fn rgba_samples() -> Vec<u8> {
    SAMPLES.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect()
}

/// Check the converted pixels against `decode` (curve) and `matrix` (to Rec.709), ΔE2000 ≤ 1.
fn check(out: &[f32], decode: impl Fn(f32) -> f32, matrix: [[f32; 3]; 3]) {
    for (i, (o, c)) in out.chunks_exact(4).zip(SAMPLES).enumerate() {
        let want = apply3(&matrix, c.map(|v| decode(f32::from(v) / 255.0)));
        let got = [o[0], o[1], o[2]];
        let e = delta_e(got, want);
        assert!(e <= 1.0, "pixel {i}: got {got:?}, want {want:?}, ΔE {e}");
    }
}

#[test]
fn display_p3_png_converts_to_the_working_primaries() {
    let file = png(&rgba_samples(), 8, 1, Some(&p3()));
    let s = StillSource::decode("p3.png", &file).expect("decode");
    assert!(matches!(s.icc_status(), Some(IccStatus::Applied(_))));
    let out = linear(&s);
    let m = to_f32(&gamut_matrix(Gamut::P3D65, Gamut::Bt709));
    check(&out, |v| cfa4_color::to_linear(v, Transfer::Srgb), m);
    // P3 red lies outside Rec.709: it is kept, not clipped
    assert!(out[1] < -0.02, "{:?}", &out[..4]);
    assert_eq!(s.info().video.as_ref().expect("video").color.transfer, Transfer::Linear);
}

#[test]
fn adobe_rgb_and_a_linear_wide_profile_reach_the_reference_values() {
    // Adobe RGB (1998): gamma 563/256 and these xy primaries, D65
    let mut adobe = ColorProfile::new_adobe_rgb();
    adobe.cicp = None;
    let s = StillSource::decode("a.png", &png(&rgba_samples(), 8, 1, Some(&profile_bytes(&adobe)))).expect("decode");
    let npm = |p: [[f64; 2]; 3]| cfa4_color::spaces::npm(p, cfa4_color::spaces::D65);
    let src = npm([[0.64, 0.33], [0.21, 0.71], [0.15, 0.06]]);
    let dst = npm(Gamut::Bt709.primaries());
    let m = to_f32(&cfa4_color::spaces::mul(&cfa4_color::spaces::inverse(&dst), &src));
    check(&linear(&s), |v| v.powf(563.0 / 256.0), m);

    // a wider space with a linear curve still matches its own colorant matrix
    let mut wide = ColorProfile::new_bt2020();
    wide.cicp = None;
    let one = ToneReprCurve::Parametric(vec![1.0]);
    wide.red_trc = Some(one.clone());
    wide.green_trc = Some(one.clone());
    wide.blue_trc = Some(one);
    let s = StillSource::decode("w.png", &png(&rgba_samples(), 8, 1, Some(&profile_bytes(&wide)))).expect("decode");
    check(&linear(&s), |v| v, to_f32(&gamut_matrix(Gamut::Bt2020, Gamut::Bt709)));
}

#[test]
fn jpeg_and_greyscale_profiles_are_applied() {
    let grey: Vec<u8> = [128u8; 64 * 3].to_vec();
    let mut adobe = ColorProfile::new_adobe_rgb();
    adobe.cicp = None;
    let s = StillSource::decode("g.jpg", &jpeg(&grey, 8, 8, &profile_bytes(&adobe))).expect("decode");
    let v = linear(&s)[0];
    assert!((v - (128.0f32 / 255.0).powf(563.0 / 256.0)).abs() < 0.005, "{v}");

    let gamma18 = profile_bytes(&ColorProfile::new_gray_with_gamma(1.8));
    let s = StillSource::decode("y.png", &png(&[128, 128, 128, 255], 1, 1, Some(&gamma18))).expect("decode");
    let v = linear(&s)[0];
    assert!((v - (128.0f32 / 255.0).powf(1.8)).abs() < 0.005, "{v}");
    // a greyscale profile cannot describe a colour picture
    let s = StillSource::decode("c.png", &png(&[200, 10, 10, 255], 1, 1, Some(&gamma18))).expect("decode");
    assert_eq!(s.icc_status(), Some(IccStatus::Unusable));
    assert!(matches!(frame(&s).data, PixelData::Rgba8(_)));
}

#[test]
fn an_srgb_profile_changes_nothing_and_no_profile_has_no_status() {
    let file = png(&rgba_samples(), 8, 1, Some(&profile_bytes(&ColorProfile::new_srgb())));
    let s = StillSource::decode("s.png", &file).expect("decode");
    assert!(matches!(s.icc_status(), Some(IccStatus::Applied(_))));
    assert!(matches!(&frame(&s).data, PixelData::Rgba8(p) if p[..] == rgba_samples()[..]));
    let off = s.without_icc().expect("can be switched off");
    assert_eq!(off.icc_status(), Some(IccStatus::NotUsed));

    let s = StillSource::decode("n.png", &png(&rgba_samples(), 8, 1, None)).expect("decode");
    assert_eq!(s.icc_status(), None);
    assert!(s.without_icc().is_none());
}

#[test]
fn switching_off_gives_the_samples_as_before() {
    let s = StillSource::decode("p3.png", &png(&rgba_samples(), 8, 1, Some(&p3()))).expect("decode");
    let off = s.without_icc().expect("unmanaged");
    assert!(matches!(&frame(&*off).data, PixelData::Rgba8(p) if p[..] == rgba_samples()[..]));
    assert_eq!(off.info().video.as_ref().expect("video").color, cfa4_color::ColorInfo::SRGB_FULL);
}

/// The PNG with a `cICP` chunk after its header.
fn with_cicp(mut file: Vec<u8>, code: [u8; 4]) -> Vec<u8> {
    let mut chunk = 4u32.to_be_bytes().to_vec();
    chunk.extend(b"cICP");
    chunk.extend(code);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in &chunk[4..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    chunk.extend((!crc).to_be_bytes());
    // signature (8) + IHDR (25)
    file.splice(33..33, chunk);
    file
}

#[test]
fn cicp_takes_precedence_over_the_profile() {
    let file = with_cicp(png(&rgba_samples(), 8, 1, Some(&p3())), [9, 16, 0, 1]);
    let s = StillSource::decode("hdr.png", &file).expect("decode");
    assert_eq!(s.icc_status(), Some(IccStatus::NotUsed));
    let f = frame(&s);
    assert_eq!((f.color.transfer, f.color.primaries), (Transfer::Pq, cfa4_color::Primaries::Bt2020));
    assert!(matches!(&f.data, PixelData::Rgba8(_)));
    let off = s.without_icc().expect("unmanaged");
    assert_eq!(frame(&*off).color, cfa4_color::ColorInfo::SRGB_FULL);
}

#[test]
fn damaged_profiles_show_as_srgb() {
    let good = p3();
    let mut bad: Vec<Vec<u8>> = vec![vec![0; 10], b"not a profile".to_vec(), good[..100].to_vec(), vec![0xFF; 5000]];
    // truncations and single-byte damage all over the profile
    for i in (0..good.len()).step_by(7) {
        bad.push(good[..i].to_vec());
        for v in [0x00, 0x7F, 0xFF] {
            let mut b = good.clone();
            b[i] = v;
            bad.push(b);
        }
    }
    for icc in &bad {
        if icc.is_empty() {
            continue;
        }
        let s = StillSource::decode("d.png", &png(&rgba_samples(), 8, 1, Some(icc))).expect("the picture still decodes");
        for v in match &frame(&s).data {
            PixelData::RgbaF32(p) => p.to_vec(),
            _ => Vec::new(),
        } {
            assert!(v.is_finite());
        }
    }
    let s = StillSource::decode("d.png", &png(&rgba_samples(), 8, 1, Some(b"not a profile"))).expect("decode");
    assert_eq!(s.icc_status(), Some(IccStatus::Unusable));
    assert!(matches!(&frame(&s).data, PixelData::Rgba8(p) if p[..] == rgba_samples()[..]));
    assert!(Profile::parse(&vec![0; MAX_PROFILE_BYTES + 1], false).is_none());
}

#[test]
fn an_image_sequence_applies_and_switches_off_profiles() {
    let file = std::sync::Arc::<[u8]>::from(png(&rgba_samples(), 8, 1, Some(&p3())));
    let loader: crate::sequence::FrameLoader = std::sync::Arc::new(move |_: &str| Ok(file.to_vec()));
    let s = crate::sequence::ImageSequenceSource::new("seq", vec![Some("a0.png".into()), Some("a1.png".into())], cfa4_time::FrameRate::FPS_25, loader)
        .expect("open");
    assert!(matches!(frame(&s).data, PixelData::RgbaF32(_)));
    let off = s.without_icc().expect("unmanaged");
    assert!(matches!(frame(&*off).data, PixelData::Rgba8(_)));
}

/// Load time of large stills with and without a profile (reference-machine measurement,
/// docs/development/deferred-physical-tests.md).
#[test]
#[ignore = "measurement"]
fn icc_load_times() {
    for (w, h) in [(6000u32, 4000u32), (8000, 6000)] {
        let rgba: Vec<u8> = (0..w as usize * h as usize).flat_map(|i| [(i % 251) as u8, (i / 7 % 253) as u8, (i / 6000 % 241) as u8, 255]).collect();
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let icc = p3();
        let mut plain = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut plain, 90).write_image(&rgb, w, h, image::ExtendedColorType::Rgb8).expect("encode");
        let inputs = [
            ("png", png(&rgba, w, h, None), png(&rgba, w, h, Some(&icc))),
            ("jpeg", plain, {
                let mut out = Vec::new();
                let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
                e.set_icc_profile(icc.clone()).expect("set profile");
                e.write_image(&rgb, w, h, image::ExtendedColorType::Rgb8).expect("encode");
                out
            }),
        ];
        for (kind, without, with) in &inputs {
            let time = |b: &[u8]| {
                let mut best = f64::MAX;
                for _ in 0..3 {
                    let t = std::time::Instant::now();
                    StillSource::decode("m", b).expect("decode");
                    best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                }
                best
            };
            println!("{kind} {w}x{h}: without {:.0} ms, with {:.0} ms", time(without), time(with));
        }
    }
}
