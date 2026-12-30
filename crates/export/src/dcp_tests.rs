//! DCP export (#115): the package read back with our MXF reader and JPEG 2000 decoder, the
//! hashes in the packing list checked, and ffprobe / ffmpeg as external oracles.

use std::path::Path;
use std::process::Command;

use super::*;
use crate::dcp_out::{Sha1, sha1};
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{Generator, MediaSource};
use cfa4_project::{ItemKind, Label, MediaClip, MediaRef, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::TICKS_PER_SECOND;

fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}

#[test]
fn sha1_test_vectors() {
    // FIPS 180-4 examples
    assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    // a million `a`, fed in uneven pieces
    let mut s = Sha1::new();
    let mut left = 1_000_000usize;
    let mut k = 1;
    while left > 0 {
        let n = (k * 37 % 1000 + 1).min(left);
        s.update(&vec![b'a'; n]);
        left -= n;
        k += 1;
    }
    assert_eq!(hex(&s.finish()), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
}

#[test]
fn dcdm_encoding_matches_st428_1() {
    // ST 428-1 annex B: the RP 431-2 calibration white (X 42.94, Y 48, Z 45.82 cd/m²)
    assert_eq!([dcdm_code(42.94 / 48.0), dcdm_code(1.0), dcdm_code(45.82 / 48.0)], [3794, 3960, 3890]);
    // and one JND above black of a 2000:1 projector (X 0.00043, Y 0.00048, Z 0.00046 cd/m²)
    // (the annex rounds: Z 0.00046 is code 46.53)
    assert_eq!([dcdm_code(0.00043 / 48.0), dcdm_code(0.00048 / 48.0), dcdm_code(0.00046 / 48.0)], [45, 47, 47]);
    assert_eq!(dcdm_code(0.0), 0);
    assert_eq!(dcdm_code(-1.0), 0);
    assert_eq!(dcdm_code(10.0), 4095);
    assert_eq!(dcdm_code(f32::NAN), 0);
    // sRGB white is D65: Y' 3960, X' and Z' from x 0.3127 y 0.3290
    let [x, y, z] = rgba_to_xyz12(&[255, 255, 255, 255, 0, 0, 0, 255], 2, 1);
    assert_eq!((x[0], y[0], z[0]), (dcdm_code(0.950_47), 3960, dcdm_code(1.088_83)));
    assert_eq!((x[1], y[1], z[1]), (0, 0, 0));
    // mid grey: sRGB 128 is 21.6 % linear
    let [_, y, _] = rgba_to_xyz12(&[128, 128, 128, 255], 1, 1);
    assert_eq!(y[0], dcdm_code(0.215_861));
    // short input never panics
    let [x, _, _] = rgba_to_xyz12(&[255, 255], 2, 2);
    assert_eq!(x.len(), 4);
}

#[test]
fn rates_containers_and_names() {
    let r = |n, d| FrameRate::new(n, d);
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(24000, 1001)), r(24, 1));
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(30000, 1001)), r(30, 1));
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(60000, 1001)), r(60, 1));
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(50, 1)), r(50, 1));
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(120, 1)), r(120, 1), "ST 428-11 AFR level 9");
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(97, 1)), r(96, 1));
    assert_eq!(dcp_rate(DcpResolution::TwoK, r(110, 1)), r(100, 1), "the lower one on a tie");
    assert_eq!(dcp_rate(DcpResolution::FourK, r(60, 1)), r(30, 1));
    assert_eq!(dcp_rate(DcpResolution::FourK, r(120, 1)), r(30, 1), "no 4K high frame rate in ST 428-11");
    assert_eq!(dcp_rate(DcpResolution::FourK, r(0, 0)), r(24, 1), "a broken rate falls back to the default (24)");
    for res in DcpResolution::ALL {
        assert_eq!(DcpResolution::from_name(res.id()), Some(res));
    }
    for a in DcpAspect::ALL {
        assert_eq!(DcpAspect::from_name(a.id()), Some(a));
    }
    assert_eq!(DcpAspect::from_name("2.39:1"), Some(DcpAspect::Scope));
    assert_eq!(DcpAspect::Scope.size(DcpResolution::FourK), (4096, 1716));
    assert_eq!(DcpAspect::Flat.size(DcpResolution::TwoK), (1998, 1080));
    assert_eq!(Format::from_name("DCP"), Some(Format::Dcp));
    assert_eq!(Format::Dcp.extension(), "");
    let mut s = ExportSettings { format: Format::Dcp, ..Default::default() };
    assert!(s.validate().is_ok());
    s.dcp_resolution = "8k".into();
    assert!(s.validate().is_err());
    s.dcp_resolution = "4K".into();
    s.dcp_aspect = "imax".into();
    assert!(s.validate().is_err());
    s.dcp_aspect = "scope".into();
    s.dcp_content_kind = "Trailer".into();
    assert!(s.validate().is_ok());
    assert_eq!(dcp_content_kind(&s), Some("trailer"));
    s.dcp_content_kind = "movie".into();
    assert!(s.validate().is_err());
    // the summary and estimate use what the export writes, whatever the settings ask
    s.dcp_content_kind.clear();
    s.frame_rate = Some(r(24000, 1001));
    s.audio.channels = 2;
    let sum = s.summary(1920, 1080, r(25, 1), 48_000, Tick(10 * TICKS_PER_SECOND));
    assert!(sum.video.starts_with("4096x1716 (1.0), 24 fps"), "{}", sum.video);
    assert!(sum.video.contains("JPEG 2000 DCI 4K"), "{}", sum.video);
    assert_eq!(sum.audio, "Uncompressed 24-bit PCM, 48000 Hz, 5.1");
    assert!(sum.format.contains("Scope"), "{}", sum.format);
    assert!(sum.estimated_bytes > 200_000_000, "{}", sum.estimated_bytes);
}

/// SD-04: the 3D settings (ST 429-10): names, 2K only, 24/25/30 per eye, the summary and the
/// DCNC `3D` content type.
#[test]
fn stereoscopic_settings() {
    for st in DcpStereo::ALL {
        assert_eq!(DcpStereo::from_name(st.id()), Some(st));
    }
    assert_eq!(DcpStereo::from_name("SBS"), Some(DcpStereo::SideBySide));
    assert_eq!(DcpStereo::from_name("Over/Under"), Some(DcpStereo::OverUnder));
    assert_eq!(DcpStereo::from_name(""), Some(DcpStereo::Off));
    assert_eq!(DcpStereo::SideBySide.eye_size(3840, 1080), (1920, 1080));
    assert_eq!(DcpStereo::OverUnder.eye_size(1920, 2160), (1920, 1080));
    let r = |n, d| FrameRate::new(n, d);
    let mut s = ExportSettings { format: Format::Dcp, dcp_stereo: "side-by-side".into(), ..Default::default() };
    assert!(s.validate().is_ok());
    assert_eq!(crate::dcp_out::dcp_export_rate(&s, r(48, 1)), r(30, 1), "48 per eye is not a 3D rate; 30 is the nearest");
    assert_eq!(crate::dcp_out::dcp_export_rate(&s, r(24000, 1001)), r(24, 1));
    let sum = s.summary(3840, 1080, r(24, 1), 48_000, Tick(TICKS_PER_SECOND));
    assert!(sum.format.contains("3D"), "{}", sum.format);
    assert!(sum.video.starts_with("1998x1080 (1.0), 24 fps"), "{}", sum.video);
    assert!(crate::dcp_isdcf_name(&s, "Film", "20261129").starts_with("Film_FTR-1-3D_F_"));
    s.dcp_resolution = "4k".into();
    assert!(s.validate().is_err(), "no 4K 3D");
    s.dcp_resolution.clear();
    s.burn_captions = true;
    assert!(s.validate().is_err(), "burned captions would sit on the packed frame");
    s.burn_captions = false;
    s.dcp_stereo = "anaglyph".into();
    assert!(s.validate().is_err());
    // not a DCP: the setting does nothing
    let other = ExportSettings { format: Format::Imf, dcp_stereo: "side-by-side".into(), ..Default::default() };
    assert_eq!(DcpStereo::of(&other), DcpStereo::Off);
}

/// A white 320×180 matte centred in a `w`×`h` sequence at 24 fps (its own size, black around).
fn stereo_project(w: u32, h: u32) -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("dcp-3d");
    let r = FrameRate::new(24, 1);
    let white = GeneratorSource::new(Generator::ColorMatte { color: [1.0, 1.0, 1.0, 1.0] }, 320, 180, r, Tick(2 * TICKS_PER_SECOND));
    let info = white.info().clone();
    let v = p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(MediaClip {
            media: MediaRef::Generator(white.generator.clone()),
            info,
            interpret: Default::default(),
            mark_in: None,
            mark_out: None,
            markers: vec![],
            offline: false,
            proxy: None,
            proxy_source: None,
            identity: None,
        }),
        None,
    );
    let seq = p.new_sequence("Stereo", SequenceSettings { width: w, height: h, frame_rate: r, ..Default::default() }, 1, 1, None);
    let vi = p.make_track_item(v, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(48)), r).unwrap();
    p.sequence_mut(seq).unwrap().video_tracks[0].items.push(vi.into());
    let mut m = SourceMap::default();
    m.0.insert(v, Arc::new(white));
    (Arc::new(p), seq, m)
}

/// SD-04: a side-by-side and an over/under sequence become stereoscopic DCPs (ST 429-10): the
/// picture track file alternates left and right frames, each eye fitted into the container on
/// its own, and the CPL has a MainStereoscopicPicture (FrameRate twice the edit rate) and no
/// MainPicture.
#[test]
fn stereoscopic_packages() {
    // the matte is centred: in a side-by-side frame it covers the inner half of each eye, in an
    // over/under frame the bottom of the left (top) eye and the top of the right (bottom) eye
    for (layout, (w, h)) in [("side-by-side", (640u32, 180u32)), ("over-under", (320, 360))] {
        let (p, seq, m) = stereo_project(w, h);
        let dir = tmp(&format!("3d-{layout}"));
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(24, 1).tick_of(3))),
            dcp_content_kind: "test".into(),
            dcp_stereo: layout.into(),
            ..Default::default()
        };
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(r.frames, 3, "{layout}");
        let pic = std::fs::read(file(&dir, "j2c_")).unwrap();
        let mxf = cfa4_mxf::open(&pic).unwrap();
        assert!(mxf.warnings.is_empty(), "{:?}", mxf.warnings);
        let t = &mxf.tracks[0];
        assert_eq!(t.edit_rate, cfa4_mxf::Rational::new(24, 1));
        assert_eq!(t.duration, Some(3), "{layout}: three left/right pairs");
        assert_eq!(t.samples.len(), 6, "{layout}");
        for (k, frame) in (0..6).map(|i| (i, mxf.read_sample(&pic, 0, i).unwrap())) {
            // the DCI cap counts both eyes: 250 Mbit/s over 48 images
            assert!(frame.len() <= 250_000_000 / 8 / 48, "{layout} frame {k}: {}", frame.len());
        }
        let decode = |i: usize| cfa4_j2k::decode(&mxf.read_sample(&pic, 0, i).unwrap()).unwrap();
        let (left, right) = (decode(2), decode(3));
        assert_eq!((left.width, left.height), (1998, 1080));
        let y = |img: &cfa4_j2k::Image, x: usize, row: usize| img.components[1].data[row * 1998 + x];
        let white = 3960;
        let near = |v: i32, want: i32| (v - want).abs() <= 8;
        match layout {
            "side-by-side" => {
                // each 320×180 eye fitted into 1998×1080: 1920×1080 from x = 39; the matte is
                // on the right half of the left eye and the left half of the right eye
                assert!(near(y(&left, 1500, 540), white) && near(y(&left, 400, 540), 0), "{layout} left: {} {}", y(&left, 1500, 540), y(&left, 400, 540));
                assert!(near(y(&right, 400, 540), white) && near(y(&right, 1500, 540), 0), "{layout} right: {} {}", y(&right, 400, 540), y(&right, 1500, 540));
            }
            _ => {
                assert!(near(y(&left, 999, 900), white) && near(y(&left, 999, 200), 0), "{layout} left: {} {}", y(&left, 999, 900), y(&left, 999, 200));
                assert!(near(y(&right, 999, 200), white) && near(y(&right, 999, 900), 0), "{layout} right: {} {}", y(&right, 999, 200), y(&right, 999, 900));
            }
        }
        // the pillarbox bars of each eye stay black: the eyes are fitted one by one
        assert!(near(y(&left, 10, 540), 0) && near(y(&right, 1990, 540), 0), "{layout} bars");
        let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
        assert!(!cpl.contains("<MainPicture>"), "{layout}: ST 429-10 7.1");
        let stereo = block(&cpl, "msp-cpl:MainStereoscopicPicture").expect("MainStereoscopicPicture");
        assert!(cpl.contains("xmlns:msp-cpl=\"http://www.smpte-ra.org/schemas/429-10/2008/Main-Stereo-Picture-CPL\""));
        assert_eq!(element(stereo, "EditRate"), Some("24 1"));
        assert_eq!(element(stereo, "FrameRate"), Some("48 1"), "{layout}: the sample rate, both eyes");
        assert_eq!(element(stereo, "Duration"), Some("3"));
        // an extension element: after the standard assets (ST 429-7 AssetList)
        assert!(cpl.find("<MainMarkers>") < cpl.find("<msp-cpl:MainStereoscopicPicture"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 320×180 at 25 fps: a white matte over V1, a 440 Hz tone on A1.
/// #309: the spoken language tag and the ISDCF (DCNC) package name.
#[test]
fn language_and_isdcf_name() {
    let mut s = ExportSettings { format: Format::Dcp, ..Default::default() };
    assert_eq!(crate::dcp_language(&s), Some(""));
    for ok in ["en-US", "hu", "zh-Hans-CN", "es-419", " de-DE "] {
        s.dcp_language = ok.into();
        assert_eq!(crate::dcp_language(&s), Some(ok.trim()), "{ok}");
        assert!(s.validate().is_ok());
    }
    for bad in ["english", "e", "en_US", "en-", "en--US", "1a", "en-abcdefghi", "hu-HU\"x"] {
        s.dcp_language = bad.into();
        assert_eq!(crate::dcp_language(&s), None, "{bad}");
        assert!(s.validate().is_err(), "{bad}");
    }
    // as DCP-o-matic names the reference packages in samples/dcp/
    s.dcp_language = "en-US".into();
    s.dcp_content_kind = "trailer".into();
    assert_eq!(crate::dcp_isdcf_name(&s, "Trinnov Mach1", "2024-03-22"), "TrinnovMach1_TLR-1_F_EN-XX_51_2K_20240322_SMPTE_OV");
    s.dcp_language.clear();
    s.dcp_aspect = "scope".into();
    s.dcp_resolution = "4k".into();
    assert_eq!(crate::dcp_isdcf_name(&s, "le repeater", "20240622"), "LeRepeater_TLR-1_S_XX-XX_51_4K_20240622_SMPTE_OV");
    // immersive audio: the IAB audio type; a long title is cut to 14; no title at all
    s.dcp_immersive = "bed".into();
    s.dcp_aspect = "full".into();
    s.dcp_content_kind.clear();
    assert_eq!(crate::dcp_isdcf_name(&s, "The Extraordinarily Long Title", "20261031"), "TheExtraordina_FTR-1_C_XX-XX_IAB_4K_20261031_SMPTE_OV");
    assert!(crate::dcp_isdcf_name(&s, "Árvíztűrő", "20261031").starts_with("Rvztr_"), "ASCII letters only");
    assert!(crate::dcp_isdcf_name(&s, "", "20261031").starts_with("Untitled_FTR-1_"));
}

fn project() -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("dcp");
    let r = FrameRate::new(25, 1);
    let white = GeneratorSource::new(Generator::ColorMatte { color: [1.0, 1.0, 1.0, 1.0] }, 320, 180, r, Tick(2 * TICKS_PER_SECOND));
    let tone = GeneratorSource::new(Generator::Tone { hz: 440.0, db: -6.0 }, 320, 180, r, Tick(2 * TICKS_PER_SECOND));
    let add = |p: &mut Project, g: &GeneratorSource| {
        let info = g.info().clone();
        p.add_item(
            &info.name.clone(),
            Label::Iris,
            ItemKind::Media(MediaClip {
                media: MediaRef::Generator(g.generator.clone()),
                info,
                interpret: Default::default(),
                mark_in: None,
                mark_out: None,
                markers: vec![],
                offline: false,
                proxy: None,
                proxy_source: None,
                identity: None,
            }),
            None,
        )
    };
    let v = add(&mut p, &white);
    let a = add(&mut p, &tone);
    let seq = p.new_sequence("DCP <Test> & Co", SequenceSettings { width: 320, height: 180, frame_rate: r, ..Default::default() }, 1, 1, None);
    let vi = p.make_track_item(v, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(50)), r).unwrap();
    let ai = p.make_track_item(a, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(50)), r).unwrap();
    let q = p.sequence_mut(seq).unwrap();
    q.video_tracks[0].items.push(vi.into());
    q.audio_tracks[0].items.push(ai.into());
    let mut m = SourceMap::default();
    m.0.insert(v, Arc::new(white));
    m.0.insert(a, Arc::new(tone));
    (Arc::new(p), seq, m)
}

fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("fc-export-dcp-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&d);
    d.to_string_lossy().to_string()
}

/// The text of the first `<tag>` element in `xml`.
fn element<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{tag}>"))? + start;
    Some(&xml[start..end])
}

/// The files of the package by prefix.
fn file(dir: &str, prefix: &str) -> String {
    let mut found: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.starts_with(prefix)).collect();
    assert_eq!(found.len(), 1, "{prefix} in {dir}");
    Path::new(dir).join(found.remove(0)).to_string_lossy().to_string()
}

/// A 2K Flat DCP of ten frames: the track files, the playlist, packing list and asset map agree,
/// the picture is the pillarboxed white in X'Y'Z', the sound 5.1 24-bit.
#[test]
fn two_k_flat_package() {
    let (p, seq, m) = project();
    let dir = tmp("flat");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(10))),
        dcp_content_kind: "test".into(),
        dcp_language: "hu-HU".into(),
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!((r.path.as_str(), r.frames), (dir.as_str(), 10));
    assert_eq!(r.extra_files.len(), 5, "{:?}", r.extra_files);
    let total: u64 = r.extra_files.iter().map(|f| std::fs::metadata(f).unwrap().len()).sum();
    assert_eq!(r.bytes, total);

    // picture track file
    let pic_path = file(&dir, "j2c_");
    let pic = std::fs::read(&pic_path).unwrap();
    let mxf = cfa4_mxf::open(&pic).unwrap();
    assert!(mxf.warnings.is_empty(), "{:?}", mxf.warnings);
    assert_eq!(mxf.operational_pattern, cfa4_mxf::OperationalPattern::Atom);
    let t = &mxf.tracks[0];
    assert_eq!(t.codec, cfa4_mxf::Codec::Jpeg2000);
    assert_eq!(t.edit_rate, cfa4_mxf::Rational::new(25, 1));
    assert_eq!(t.samples.len(), 10);
    let frame = mxf.read_sample(&pic, 0, 4).unwrap();
    assert!(frame.len() <= 250_000_000 / 8 / 25);
    let img = cfa4_j2k::decode(&frame).unwrap();
    assert_eq!((img.width, img.height, img.components.len()), (1998, 1080, 3));
    assert!(img.components.iter().all(|c| c.precision == 12));
    // 320×180 fitted into 1998×1080: 1920×1080 with 39-pixel bars left and right
    let at = |c: usize, x: usize, y: usize| img.components[c].data[y * 1998 + x];
    let white = [dcdm_code(0.950_47), 3960, dcdm_code(1.088_83)];
    for c in 0..3 {
        assert!(at(c, 10, 540) <= 8, "bar {c}: {}", at(c, 10, 540));
        assert!(at(c, 1990, 100) <= 8);
        assert!((at(c, 999, 540) - white[c]).abs() <= 4, "white {c}: {} vs {}", at(c, 999, 540), white[c]);
        assert!((at(c, 60, 20) - white[c]).abs() <= 4);
    }

    // sound track file
    let snd_path = file(&dir, "pcm_");
    let snd = std::fs::read(&snd_path).unwrap();
    let mxf_s = cfa4_mxf::open(&snd).unwrap();
    assert!(mxf_s.warnings.is_empty(), "{:?}", mxf_s.warnings);
    let a = &mxf_s.tracks[0];
    assert_eq!(a.kind, cfa4_mxf::TrackKind::Sound);
    assert_eq!(a.duration, Some(10));
    assert_eq!(a.stored_sample_frames(), 10 * 1920);
    let info = a.sound.as_ref().unwrap();
    assert_eq!((info.bits, info.channels, info.sample_rate), (24, 6, cfa4_mxf::Rational::new(48_000, 1)));
    let pcm = mxf_s.read_pcm(&snd, 0, 0, 10 * 1920).unwrap();
    let rms = |c: &[f32]| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
    assert!(rms(&pcm[0]) > 0.05 && rms(&pcm[1]) > 0.05, "the tone is on L and R");

    // playlist, packing list, asset map
    let cpl_path = file(&dir, "cpl_");
    let cpl = std::fs::read_to_string(&cpl_path).unwrap();
    assert!(cpl.contains("xmlns=\"http://www.smpte-ra.org/schemas/429-7/2006/CPL\""));
    assert_eq!(element(&cpl, "ContentTitleText"), Some("DCP &lt;Test&gt; &amp; Co"));
    assert_eq!(element(&cpl, "ContentKind"), Some("test"));
    assert_eq!(element(&cpl, "EditRate"), Some("25 1"));
    assert_eq!(element(&cpl, "Duration"), Some("10"));
    assert_eq!(element(&cpl, "ScreenAspectRatio"), Some("1998 1080"));
    assert!(cpl.contains("<MainSound>"));
    // RDD 52: first and last frame of composition markers
    let markers = block(&cpl, "MainMarkers").expect("MainMarkers");
    assert!(cpl.find("<MainMarkers>") < cpl.find("<MainPicture>"));
    assert!(markers.contains("<Label>FFOC</Label>\n              <Offset>1</Offset>"), "{markers}");
    assert!(markers.contains("<Label>LFOC</Label>\n              <Offset>9</Offset>"), "{markers}");
    // no EntryPoint or Duration in the markers: libdcp's dcpverify rejects them (plan v1.1 D6)
    assert!(!markers.contains("<EntryPoint>") && !markers.contains("<Duration>"), "{markers}");
    // ST 429-16 composition metadata with the RDD 52 constraints profile and the 5.1 MCA labels
    let meta = block(&cpl, "meta:CompositionMetadataAsset").expect("composition metadata");
    assert_eq!(element(meta, "meta:MainSoundConfiguration"), Some("51/L,R,C,LFE,Ls,Rs"));
    assert_eq!(element(meta, "meta:MainSoundSampleRate"), Some("48000 1"));
    assert_eq!(element(meta, "IntrinsicDuration"), Some("10"));
    assert!(meta.contains("<meta:FullContentTitleText language=\"hu-HU\">DCP &lt;Test&gt; &amp; Co</meta:FullContentTitleText>"));
    assert!(meta.contains("<meta:Name>DCP Constraints Profile</meta:Name>") && meta.contains("<meta:Value>SMPTE-RDD-52:2020-Bv2.1</meta:Value>"));
    assert!(!meta.contains("IAB Profile"));
    let labels = block(meta, "mca:MCASubDescriptors").expect("MCA labels");
    let syms: Vec<&str> = labels.split("<r1:MCATagSymbol>").skip(1).filter_map(|t| t.split('<').next()).collect();
    assert_eq!(syms, ["sg51", "chL", "chR", "chC", "chLFE", "chLs", "chRs"]);
    assert_eq!(labels.matches("<r1:RFC5646SpokenLanguage>hu-HU</r1:RFC5646SpokenLanguage>").count(), 7);
    assert!(labels.contains("<r1:MCAChannelID>6</r1:MCAChannelID>\n              <r1:RFC5646SpokenLanguage>"), "libdcp order");
    // the labels are the sound track file's (instance ids), on ST 429-2 configuration 4
    assert!(snd.windows(16).any(|w| w == crate::dcp_iab::CHANNEL_CONFIG_4));
    for id in labels.split("<r1:InstanceID>urn:uuid:").skip(1).filter_map(|t| t.split('<').next()) {
        let hex = id.replace('-', "");
        let bytes: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert!(snd.windows(16).any(|w| w == bytes.as_slice()), "label {id} in the sound track file");
    }
    if let Ok(tool) = std::env::var("CFA4_ASDCP_INFO") {
        let out = std::process::Command::new(&tool).args(["-H", &snd_path]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("MCATagSymbol = sg51") && text.contains("MCATagSymbol = chRs"), "{text}");
        assert!(text.contains("RFC5646SpokenLanguage = hu-HU"), "{text}");
        assert!(text.contains("ChannelAssignment = 060e2b34.0401010b.04020210.03010400"), "{text}");
    }
    // stored: the 2K Flat container; active: the 16:9 picture between the pillarbox bars
    let area = |name| {
        let a = block(meta, name).unwrap();
        (element(a, "meta:Width").unwrap().to_string(), element(a, "meta:Height").unwrap().to_string())
    };
    assert_eq!(area("meta:MainPictureStoredArea"), ("1998".into(), "1080".into()));
    assert_eq!(area("meta:MainPictureActiveArea"), ("1920".into(), "1080".into()));
    assert_eq!(crate::dcp_out::active_area((1919, 1081), (1998, 1080)), (1918, 1080), "even, inside the container");
    assert_eq!(crate::dcp_out::active_area((1, 0), (1998, 1080)), (1998, 1080), "nothing left: the whole container");
    // the asset ids are the UUIDs of the file packages
    let pic_id = element(element(&cpl, "MainPicture").unwrap(), "Id").unwrap().trim_start_matches("urn:uuid:").replace('-', "");
    let pic_uuid: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&pic_id[2 * i..2 * i + 2], 16).unwrap()).collect();
    assert_eq!(pic_uuid[6] >> 4, 4, "version 4");
    assert!(
        pic.windows(32).any(|w| w[..16] == [0x06, 0x0A, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x05, 0x01, 0x01, 0x0F, 0x20, 0x13, 0, 0, 0] && w[16..] == pic_uuid[..])
    );
    assert!(pic_path.ends_with(&format!("j2c_{}.mxf", element(element(&cpl, "MainPicture").unwrap(), "Id").unwrap().trim_start_matches("urn:uuid:"))));

    let pkl_path = file(&dir, "pkl_");
    let pkl = std::fs::read_to_string(&pkl_path).unwrap();
    assert!(pkl.contains("xmlns=\"http://www.smpte-ra.org/schemas/429-8/2007/PKL\""));
    let assets: Vec<&str> = pkl.split("<Asset>").skip(1).collect();
    assert_eq!(assets.len(), 3, "CPL and both track files");
    for a in assets {
        let name = element(a, "OriginalFileName").unwrap();
        let data = std::fs::read(Path::new(&dir).join(name)).unwrap();
        assert_eq!(element(a, "Size").unwrap(), data.len().to_string(), "{name}");
        assert_eq!(element(a, "Hash").unwrap(), cfa4_project::gtemplate::base64_encode(&sha1(&data)), "{name}");
        assert_eq!(element(a, "Type").unwrap(), if name.ends_with(".xml") { "text/xml" } else { "application/mxf" });
    }
    // the playlist's own hashes of the track files are the packing list's
    let pic_text_id = element(element(&cpl, "MainPicture").unwrap(), "Id").unwrap();
    let pic_asset = pkl.split("<Asset>").find(|a| a.contains(pic_text_id)).unwrap();
    assert_eq!(element(element(&cpl, "MainPicture").unwrap(), "Hash"), element(pic_asset, "Hash"));

    let am = std::fs::read_to_string(Path::new(&dir).join("ASSETMAP.xml")).unwrap();
    assert!(am.contains("xmlns=\"http://www.smpte-ra.org/schemas/429-9/2007/AM\""));
    assert_eq!(am.matches("<Asset>").count(), 4);
    assert_eq!(am.matches("<PackingList>true</PackingList>").count(), 1);
    for f in [&pic_path, &snd_path, &cpl_path, &pkl_path] {
        let name = Path::new(f).file_name().unwrap().to_string_lossy();
        assert!(am.contains(&format!("<Path>{name}</Path>")), "{name}");
    }
    assert!(!Path::new(&dir).join("VOLINDEX.xml").exists(), "ST 429-9:2014 8: the volume index is not used");
    if Command::new("xmllint").arg("--version").output().is_ok() {
        for f in [&cpl_path, &pkl_path, &Path::new(&dir).join("ASSETMAP.xml").to_string_lossy().to_string()] {
            let out = Command::new("xmllint").args(["--noout", f]).output().unwrap();
            assert!(out.status.success(), "{f}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    // ffprobe / ffmpeg (oracles only): J2K 12-bit X'Y'Z' 1998×1080, the pixels our decoder gives
    if Command::new("ffprobe").arg("-version").output().is_ok() {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,width,height,pix_fmt,nb_frames", "-of", "csv=p=0", &pic_path])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.starts_with("jpeg2000,1998,1080,xyz12le"), "{text}");
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels,bits_per_sample", "-of", "csv=p=0", &snd_path])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "pcm_s24le,48000,6,24");
        // every frame found (frame-wrapped essence, not taken for clip-wrapped OP-Atom)
        let out = Command::new("ffprobe")
            .args(["-v", "warning", "-count_frames", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0", &pic_path])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "10");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("failed"), "{}", String::from_utf8_lossy(&out.stderr));
        let raw = Command::new("ffmpeg")
            .args(["-v", "error", "-i", &pic_path, "-vf", "select=eq(n\\,4)", "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "xyz12le", "-"])
            .output()
            .unwrap();
        assert!(raw.status.success(), "{}", String::from_utf8_lossy(&raw.stderr));
        let theirs: Vec<i32> = raw.stdout.chunks_exact(2).map(|b| i32::from(u16::from_le_bytes([b[0], b[1]]) >> 4)).collect();
        assert_eq!(theirs.len(), 1998 * 1080 * 3);
        let worst = (0..1998 * 1080).map(|i| (0..3).map(|c| (theirs[i * 3 + c] - img.components[c].data[i]).abs()).max().unwrap()).max().unwrap();
        assert!(worst <= 2, "ffmpeg and our decoder differ by {worst}");
    }
}

/// 4K Scope: one frame of the DCI 4K profile at 4096×1716; 23.976 fps becomes 24; no sound when
/// audio is off.
#[test]
fn four_k_scope_without_sound() {
    let (p, seq, m) = project();
    let dir = tmp("scope4k");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(1))),
        dcp_resolution: "4k".into(),
        dcp_aspect: "scope".into(),
        frame_rate: Some(FrameRate::new(24000, 1001)),
        include_audio: false,
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.extra_files.len(), 4, "no sound file: {:?}", r.extra_files);
    let pic = std::fs::read(file(&dir, "j2c_")).unwrap();
    let mxf = cfa4_mxf::open(&pic).unwrap();
    assert_eq!(mxf.tracks[0].edit_rate, cfa4_mxf::Rational::new(24, 1));
    let p = mxf.tracks[0].picture.as_ref().unwrap();
    assert_eq!((p.stored_width, p.stored_height), (4096, 1716));
    let cs = mxf.read_sample(&pic, 0, 0).unwrap();
    // SIZ: Rsiz 4 (DCI 4K)
    assert_eq!(&cs[..6], &[0xFF, 0x4F, 0xFF, 0x51, 0x00, 0x2F]);
    assert_eq!(u16::from_be_bytes([cs[6], cs[7]]), 4);
    let img = cfa4_j2k::decode(&cs).unwrap();
    assert_eq!((img.width, img.height), (4096, 1716));
    let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
    assert_eq!(element(&cpl, "ContentKind"), Some("feature"));
    assert_eq!(element(&cpl, "EditRate"), Some("24 1"));
    assert_eq!(element(&cpl, "ScreenAspectRatio"), Some("4096 1716"));
    assert!(!cpl.contains("<MainSound>"));
}

/// Exports into memory (an output sink) hand every file of the package to the sink.
#[test]
fn sink_receives_every_file() {
    let (p, seq, m) = project();
    let got: Arc<Mutex<Vec<(String, usize)>>> = Arc::default();
    let g = got.clone();
    let s = ExportSettings {
        format: Format::Dcp,
        path: "pkg".into(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(2))),
        sink: Some(OutputSink(Arc::new(move |path: &str, data: Vec<u8>| {
            g.lock().unwrap().push((path.to_string(), data.len()));
            Ok(())
        }))),
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let got = got.lock().unwrap();
    assert_eq!(got.len(), 5);
    assert!(got.iter().all(|(p, n)| p.starts_with("pkg") && *n > 0));
    assert_eq!(r.bytes, got.iter().map(|(_, n)| *n as u64).sum::<u64>());
    assert!(!Path::new("pkg").exists(), "nothing written to disk");
}

// ---------------------------------------------------------------------------------------------
// Immersive audio (#343)

/// Demodulate the 48 kHz FSK of ST 430-12: four samples a bit, a one changes sign in the symbol.
fn fsk_bits(s: &[f32]) -> Vec<bool> {
    s.chunks_exact(4).map(|c| (c[0] > 0.0) != (c[3] > 0.0)).collect()
}

fn bits_value(b: &[bool]) -> u64 {
    b.iter().fold(0, |v, x| v << 1 | u64::from(*x))
}

/// The UUID in an asset `<Id>urn:uuid:…</Id>`.
fn asset_uuid(xml: &str) -> [u8; 16] {
    let id = element(xml, "Id").unwrap().trim_start_matches("urn:uuid:").replace('-', "");
    let mut u = [0u8; 16];
    for (i, b) in u.iter_mut().enumerate() {
        *b = u8::from_str_radix(&id[2 * i..2 * i + 2], 16).unwrap();
    }
    u
}

/// The text between `<tag …>` and `</tag>` (a tag with attributes or a prefix).
fn block<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{tag}"))?;
    let end = xml[start..].find(&format!("</{tag}>"))? + start;
    Some(&xml[start..end])
}

/// Checks shared by the immersive packages: the IAB track file, the 16-channel main sound with
/// the FSK, the `AuxData` in the playlist and the packing list. Returns (IAB file bytes, main
/// sound PCM).
fn check_immersive_package(dir: &str, frames: usize, spu: usize) -> (Vec<u8>, Vec<Vec<f32>>) {
    let iab_path = file(dir, "iab_");
    let iab = std::fs::read(&iab_path).unwrap();
    let m = cfa4_mxf::open(&iab).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    assert_eq!(m.operational_pattern, cfa4_mxf::OperationalPattern::Atom);
    let t = &m.tracks[0];
    assert_eq!(t.codec, cfa4_mxf::Codec::Iab);
    assert_eq!(t.samples.len(), frames);
    for i in 0..frames {
        let f = cfa4_iab::parse(&m.read_sample(&iab, 0, i).unwrap()).unwrap();
        // ST 429-18 7.2: DLC only, 24 bit, no UserData; Profile 1: no AuthoringToolInfo, 48 kHz
        assert!(f.audio.iter().all(|a| a.coding == cfa4_iab::Coding::Dlc), "frame {i}");
        assert_eq!((f.bit_depth, f.sample_rate), (24, 48_000));
        assert!(f.user_data.is_empty() && f.authoring_tool.is_none());
        assert_eq!(f.samples(), spu);
    }

    let cpl = std::fs::read_to_string(file(dir, "cpl_")).unwrap();
    let aux = block(&cpl, "axd:AuxData").expect("an AuxData asset");
    assert!(aux.contains("xmlns:axd=\"http://www.dolby.com/schemas/2012/AD\""));
    assert_eq!(element(aux, "axd:DataType"), Some("urn:smpte:ul:060e2b34.04010105.0e090604.00000000"));
    assert_eq!(element(aux, "Duration"), Some(frames.to_string().as_str()));
    assert_eq!(element(aux, "IntrinsicDuration"), Some(frames.to_string().as_str()));
    assert!(iab_path.ends_with(&format!("iab_{}.mxf", element(aux, "Id").unwrap().trim_start_matches("urn:uuid:"))));
    let pkl = std::fs::read_to_string(file(dir, "pkl_")).unwrap();
    assert_eq!(pkl.matches("<Asset>").count(), 4, "CPL, picture, sound, IAB");
    let iab_asset = pkl.split("<Asset>").find(|a| a.contains(element(aux, "Id").unwrap())).unwrap();
    assert_eq!(element(aux, "Hash"), element(iab_asset, "Hash"));
    assert_eq!(element(iab_asset, "Hash").unwrap(), cfa4_project::gtemplate::base64_encode(&sha1(&iab)));
    let am = std::fs::read_to_string(Path::new(dir).join("ASSETMAP.xml")).unwrap();
    assert_eq!(am.matches("<Asset>").count(), 5);
    if Command::new("xmllint").arg("--version").output().is_ok() {
        let out = Command::new("xmllint").args(["--noout", &file(dir, "cpl_")]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    // composition metadata: ISDCF Doc 15 4.2 IAB Profile 1, FSKSync on channel 14 (ST 429-19
    // 6.4), the main sound's MCA labels as the track file has them
    let meta = block(&cpl, "meta:CompositionMetadataAsset").expect("composition metadata");
    assert!(meta.contains("scope=\"http://isdcf.com/ns/cplmd/app\""));
    assert_eq!(element(meta, "meta:Value"), Some("SMPTE-ST-2098-2:2019-P1"));
    let config = element(meta, "meta:MainSoundConfiguration").unwrap();
    assert_eq!(config.split(',').nth(13), Some("FSKSync"), "{config}");
    let labels = meta.matches("<r1:InstanceID>").count();
    assert!(meta.contains("<r1:MCATagSymbol>FSKSync</r1:MCATagSymbol>") && meta.contains("<r1:MCAChannelID>14</r1:MCAChannelID>"));
    assert_eq!(labels, if config.starts_with("51/L,") { 8 } else { 1 });

    // main sound: 16 channels, Configuration 4, FSK sync in channel 14 naming the sound asset
    let snd = std::fs::read(file(dir, "pcm_")).unwrap();
    for inst in meta.split("<r1:InstanceID>urn:uuid:").skip(1) {
        let hex: String = inst.chars().take(36).filter(|c| *c != '-').collect();
        let uid: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert!(snd.windows(16).any(|w| w == uid), "MCA label {hex} in the sound track file");
    }
    if let Ok(info) = std::env::var("CFA4_ASDCP_INFO") {
        // the reference reader (cinecert asdcplib) on the sound track file: labels and channels
        let out = Command::new(&info).args(["-H", &file(dir, "pcm_")]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{text}");
        assert_eq!(text.matches("(AudioChannelLabelSubDescriptor)").count() + text.matches("(SoundfieldGroupLabelSubDescriptor)").count(), labels, "{text}");
        assert!(text.contains("MCATagSymbol = FSKSync") && text.contains("MCAChannelID = 14"), "{text}");
        let out = Command::new(&info).args(["-d", &iab_path]).output().unwrap();
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("ContainerDuration: "));
    }
    let ms = cfa4_mxf::open(&snd).unwrap();
    let info = ms.tracks[0].sound.as_ref().unwrap();
    assert_eq!((info.channels, info.bits), (16, 24));
    assert!(snd.windows(16).any(|w| w == crate::dcp_iab::CHANNEL_CONFIG_4));
    assert_eq!(ms.tracks[0].stored_sample_frames(), (frames * spu) as u64);
    let pcm = ms.read_pcm(&snd, 0, 0, frames * spu).unwrap();
    let sound_id = asset_uuid(block(&cpl, "MainSound").unwrap());
    let bits = fsk_bits(&pcm[13]);
    let per_unit = bits.len() / frames;
    let packets = if spu >= 1600 { 4 } else { 2 };
    for (p, pk) in bits.chunks_exact(per_unit / packets).enumerate() {
        assert_eq!(bits_value(&pk[..16]), 0x4D56, "packet {p}");
        let sub = bits_value(&pk[22..24]) as usize;
        assert_eq!(sub, p % 4);
        assert_eq!(bits_value(&pk[24..56]), u64::from(u32::from_be_bytes(sound_id[sub * 4..sub * 4 + 4].try_into().unwrap())));
        assert_eq!(bits_value(&pk[56..80]), (p / packets) as u64);
    }
    for c in [6, 7, 8, 9, 10, 11, 12, 14, 15] {
        assert!(pcm[c].iter().all(|v| *v == 0.0), "channel {}", c + 1);
    }
    (iab, pcm)
}

/// `bed`: the 5.1 mix as a 7.1 DS bed, sample for sample the 5.1 fallback in channels 1-6.
#[test]
fn immersive_bed_package() {
    let (p, seq, m) = project();
    let dir = tmp("iab-bed");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(6))),
        dcp_immersive: "bed".into(),
        dcp_iab_fallback: "5.1".into(),
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.extra_files.len(), 6, "{:?}", r.extra_files);
    let (iab, pcm) = check_immersive_package(&dir, 6, 1920);
    let mi = cfa4_mxf::open(&iab).unwrap();
    for i in 0..6 {
        let f = cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap();
        assert_eq!(f.beds.len(), 1);
        assert!(f.objects.is_empty());
        let ids: Vec<u32> = f.beds[0].channels.iter().map(|c| c.id).collect();
        assert_eq!(ids, [0x00, 0x04, 0x02, 0x0D, 0x05, 0x09, 0x07, 0x08], "7.1 DS");
        // bed L and R are the main sound's L and R
        for (asset, ch) in [(0, 0), (1, 1)] {
            let bed: Vec<f32> = f.audio[asset].samples.iter().map(|v| *v as f32 / 2_147_483_648.0).collect();
            assert_eq!(&bed[..], &pcm[ch][i * 1920..(i + 1) * 1920], "frame {i} channel {ch}");
        }
    }
    let rms = |c: &[f32]| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
    assert!(rms(&pcm[0]) > 0.05 && rms(&pcm[1]) > 0.05, "the tone is on L and R");
    // the descriptor counts the bed's channels
    let sub = [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53, 0x01, 0x05, 0x0E, 0x09, 0x06, 0x06];
    assert!(iab.windows(12).any(|w| w == sub));
}

/// `bed` from a 7.1.2 Mix (#374): a 9.1OH bed channel for channel, the 5.1 fold of the Mix as the
/// fallback; a 7.1 Mix gives a 7.1 DS bed channel for channel.
#[test]
fn immersive_bed_from_a_712_and_a_71_mix() {
    for (master, ids) in [
        (cfa4_project::AudioChannels::Surround712, vec![0x00, 0x04, 0x02, 0x0D, 0x05, 0x09, 0x07, 0x08, 0x0B, 0x0C]),
        (cfa4_project::AudioChannels::Surround71, vec![0x00, 0x04, 0x02, 0x0D, 0x05, 0x09, 0x07, 0x08]),
    ] {
        let (p, seq, m) = project();
        let mut p = (*p).clone();
        p.sequence_mut(seq).unwrap().settings.audio_master = master;
        let p = Arc::new(p);
        let dir = tmp(&format!("iab-bed-{}", ids.len()));
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(3))),
            dcp_immersive: "bed".into(),
            dcp_iab_fallback: "5.1".into(),
            ..Default::default()
        };
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let (iab, pcm) = check_immersive_package(&dir, 3, 1920);
        let mi = cfa4_mxf::open(&iab).unwrap();
        for i in 0..3 {
            let f = cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap();
            assert_eq!(f.beds.len(), 1);
            let got: Vec<u32> = f.beds[0].channels.iter().map(|c| c.id).collect();
            assert_eq!(got, ids, "frame {i}");
            assert_eq!(f.max_rendered as usize, ids.len());
            // the stereo track sits on L and R of the Mix: bed L / R = fallback L / R, the rest silent
            for (asset, ch) in [(0, 0), (1, 1)] {
                let bed: Vec<f32> = f.audio[asset].samples.iter().map(|v| *v as f32 / 2_147_483_648.0).collect();
                assert_eq!(&bed[..], &pcm[ch][i * 1920..(i + 1) * 1920], "frame {i} channel {ch}");
            }
            for a in &f.audio[2..] {
                assert!(a.samples.iter().all(|v| *v == 0), "frame {i} asset {}", a.id);
            }
        }
        let rms = |c: &[f32]| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
        assert!(rms(&pcm[0]) > 0.05 && rms(&pcm[1]) > 0.05, "the tone is on L and R");
    }
}

/// A 7.1 DS bed frame at `rate` with PCM assets and an authoring tool, as a source file.
fn source_frames(rate: cfa4_iab::FrameRate, n: usize) -> Vec<Vec<u8>> {
    (0..n)
        .map(|i| {
            let spu = rate.samples(false, 0);
            let planar: Vec<Vec<f32>> = (0..6).map(|c| (0..spu).map(|k| ((k + i * spu) as f32 * 0.02 * (c + 1) as f32).sin() * 0.3).collect()).collect();
            let mut f = crate::dcp_iab::bed_frame(rate, &planar);
            f.audio.iter_mut().for_each(|a| a.coding = cfa4_iab::Coding::Pcm);
            f.authoring_tool = Some("https://example.org/tool".into());
            cfa4_iab::write(&f).unwrap()
        })
        .collect()
}

/// `file`: a raw IABitstream with PCM assets is re-coded (DLC, no AuthoringToolInfo), padded
/// with silence, and rendered to 5.1 for the fallback; a source already fit for a DCP (an IAB
/// MXF) is copied byte for byte.
#[test]
fn immersive_file_package() {
    let (p, seq, m) = project();
    let src_dir = tmp("iab-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let raw = Path::new(&src_dir).join("three.iab");
    let frames = source_frames(cfa4_iab::FrameRate::R25, 3);
    std::fs::write(&raw, frames.concat()).unwrap();

    let info = probe_iab_source(&raw.to_string_lossy()).unwrap();
    assert_eq!((info.container.as_str(), info.frames, info.frame_rate, info.sample_rate), ("iab", 3, (25, 1), 48_000));
    assert_eq!((info.max_bed_channels, info.max_objects, info.scanned), (8, 0, 3));
    assert!(info.needs_conform && info.profile_notes.is_empty());

    let dir = tmp("iab-file");
    let mut s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(5))),
        dcp_immersive: "file".into(),
        dcp_iab_source: raw.to_string_lossy().to_string(),
        dcp_iab_fallback: "5.1".into(),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let (iab, pcm) = check_immersive_package(&dir, 5, 1920);
    let mi = cfa4_mxf::open(&iab).unwrap();
    for (i, src) in frames.iter().enumerate() {
        let mut want = cfa4_iab::parse(src).unwrap();
        want.audio.iter_mut().for_each(|a| a.coding = cfa4_iab::Coding::Dlc);
        want.authoring_tool = None;
        let got = cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap();
        assert_eq!(got, want, "frame {i}: the same audio and metadata, re-coded");
        // the fallback is the frame rendered to 5.1
        let r = cfa4_iab::render(&want, &cfa4_iab::Layout::surround_5_1()).unwrap();
        for c in 0..6 {
            for k in (0..1920).step_by(97) {
                assert!((pcm[c][i * 1920 + k] - r[c][k]).abs() < 2e-7, "frame {i} channel {c}");
            }
        }
    }
    for i in 3..5 {
        let got = cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap();
        assert!(got.audio.iter().all(|a| a.samples.iter().all(|v| *v == 0)), "padding frame {i} is silent");
        assert!(pcm.iter().take(6).all(|c| c[i * 1920..(i + 1) * 1920].iter().all(|v| *v == 0.0)));
    }

    // the package's own IAB track file as the next source: frames copied byte for byte, no fallback
    let src_mxf = Path::new(&src_dir).join("track.mxf");
    std::fs::copy(file(&dir, "iab_"), &src_mxf).unwrap();
    let dir2 = tmp("iab-file2");
    s.path = dir2.clone();
    s.dcp_iab_source = src_mxf.to_string_lossy().to_string();
    s.dcp_iab_fallback = "none".into();
    s.range = Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(4)));
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let (iab2, pcm2) = check_immersive_package(&dir2, 4, 1920);
    let m2 = cfa4_mxf::open(&iab2).unwrap();
    for i in 0..4 {
        assert_eq!(m2.read_sample(&iab2, 0, i).unwrap(), mi.read_sample(&iab, 0, i).unwrap(), "frame {i}");
    }
    assert!(pcm2.iter().take(6).all(|c| c.iter().all(|v| *v == 0.0)), "fallback off: channels 1-6 silent");
    let info = probe_iab_source(&src_mxf.to_string_lossy()).unwrap();
    assert_eq!((info.container.as_str(), info.frames, info.needs_conform), ("mxf", 5, false));

    // the material package's program: pre-charge skipped, a trimmed tail dropped, a duration
    // longer than the stored frames refused
    let mut t = m2.tracks[0].clone();
    assert_eq!(crate::dcp_iab::program(&t), Ok((0, 4)));
    (t.origin, t.start_position, t.duration) = (1, 1, Some(2));
    assert_eq!(crate::dcp_iab::program(&t), Ok((2, 2)));
    t.duration = Some(3);
    assert!(crate::dcp_iab::program(&t).unwrap_err().contains("declares 3 frames"));
    t.origin = 9;
    assert!(crate::dcp_iab::program(&t).is_err());
    // an index claiming a huge frame is refused before anything is allocated
    let mut big = m2.clone();
    big.tracks[0].samples[1].size = u32::MAX;
    let e = crate::dcp_iab::read_frame_checked(&big, &iab2, 0, 1).unwrap_err().to_string();
    assert!(e.contains("more than an IAB frame"), "{e}");
    // a track file cut inside its essence is refused, not padded with silence
    let bytes = std::fs::read(&src_mxf).unwrap();
    let cut = Path::new(&src_dir).join("cut.mxf");
    let at = (0..bytes.len().saturating_sub(16))
        .rev()
        .find(|&i| bytes[i..i + 16] == [0x06, 0x0E, 0x2B, 0x34, 0x01, 0x02, 0x01, 0x05, 0x0E, 0x09, 0x06, 0x01, 0x00, 0x00, 0x00, 0x01])
        .unwrap();
    std::fs::write(&cut, &bytes[..at + 40]).unwrap();
    let e = probe_iab_source(&cut.to_string_lossy()).unwrap_err().to_string();
    assert!(e.contains("cut.mxf") && e.contains("truncated"), "{e}");
    // a run-in before the header partition (ST 377-1 6.5) is still an MXF source
    let run_in = Path::new(&src_dir).join("run_in.mxf");
    std::fs::write(&run_in, [vec![0u8; 1000], bytes.clone()].concat()).unwrap();
    let info = probe_iab_source(&run_in.to_string_lossy()).unwrap();
    assert_eq!((info.container.as_str(), info.frames, info.needs_conform), ("mxf", 5, false));

    // a source at another rate is refused
    std::fs::write(&raw, source_frames(cfa4_iab::FrameRate::R24, 2).concat()).unwrap();
    s.dcp_iab_source = raw.to_string_lossy().to_string();
    s.path = tmp("iab-rate");
    let e = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
    assert!(e.to_string().contains("24 fps"), "{e}");
}

/// The main sound's channels 1-6: silent by default (ST 429-19:2023 7.1.2), the export's own
/// 5.1 mix with `mix` (for a file source, made apart from the IAB), or the IAB rendered to 5.1.
#[test]
fn immersive_fallback_choices() {
    let (p, seq, m) = project();
    let src_dir = tmp("iab-fb-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let raw = Path::new(&src_dir).join("three.iab");
    std::fs::write(&raw, source_frames(cfa4_iab::FrameRate::R25, 3).concat()).unwrap();
    let run = |name: &str, mode: &str, fallback: &str| {
        let dir = tmp(name);
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(4))),
            dcp_immersive: mode.into(),
            dcp_iab_source: raw.to_string_lossy().to_string(),
            dcp_iab_fallback: fallback.into(),
            ..Default::default()
        };
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        check_immersive_package(&dir, 4, 1920).1
    };
    let silent = |pcm: &[Vec<f32>]| pcm.iter().take(6).all(|c| c.iter().all(|v| *v == 0.0));
    assert!(silent(&run("iab-fb-default", "bed", "")), "no fallback unless asked");
    assert!(silent(&run("iab-fb-file", "file", "")));
    let mix = run("iab-fb-bed", "bed", "5.1");
    assert!(!silent(&mix));
    // a file source with the timeline mix as fallback: the same channels as the bed's mix
    let file_mix = run("iab-fb-file-mix", "file", "mix");
    for c in 0..6 {
        assert_eq!(file_mix[c], mix[c], "channel {c}");
    }
    let rendered = run("iab-fb-file-51", "file", "5.1");
    assert_ne!(rendered[0], mix[0], "rendered from the IAB, not the mix");
}

/// Cancelling while the IAB source is copied stops the export instead of finishing it.
#[test]
fn immersive_copy_honours_cancel() {
    use crate::dcp_out::{DcpMux, DcpSetup};
    let src_dir = tmp("iab-cancel-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let raw = Path::new(&src_dir).join("four.iab");
    std::fs::write(&raw, source_frames(cfa4_iab::FrameRate::R25, 4).concat()).unwrap();
    let settings = ExportSettings {
        format: Format::Dcp,
        path: tmp("iab-cancel"),
        dcp_immersive: "file".into(),
        dcp_iab_source: raw.to_string_lossy().to_string(),
        ..Default::default()
    };
    let setup = || DcpSetup {
        settings: &settings,
        title: "Cancel".into(),
        width: 1998,
        height: 1080,
        rate: FrameRate::new(25, 1),
        audio: false,
        active: (1998, 1080),
        subtitles: None,
        extra_subtitles: Vec::new(),
    };
    for after in [0, 2, 5] {
        let mut mux = DcpMux::new(setup()).unwrap();
        mux.set_frames(8);
        let polls = std::cell::Cell::new(0);
        let cancelled = || {
            polls.set(polls.get() + 1);
            polls.get() > after
        };
        // 4 source frames, then 4 silent ones up to the picture's 8
        let e = mux.finish(&settings, &cancelled).unwrap_err();
        assert!(matches!(e, ExportError::Cancelled), "after {after} polls: {e}");
    }
}

/// A real IAB source (`CFA4_IAB_SOURCE`: an IAB MXF such as samples/iab/mxf/sounds_imf_iab.mxf
/// of the project samples, Dolby Atmos frames wrapped by the reference tool, or a raw
/// IABitstream) re-wrapped into a 24 fps DCP.
#[test]
fn immersive_real_iab_source() {
    let Ok(path) = std::env::var("CFA4_IAB_SOURCE") else { return };
    let info = probe_iab_source(&path).unwrap();
    assert_eq!(info.frame_rate, (24, 1));
    assert!(info.profile_notes.is_empty(), "{info:?}");
    let (p, seq, m) = project();
    let dir = tmp("iab-real");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        frame_rate: Some(FrameRate::new(24, 1)),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(12))),
        dcp_immersive: "file".into(),
        dcp_iab_source: path.clone(),
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let (iab, pcm) = check_immersive_package(&dir, r.frames as usize, 2000);
    let src = std::fs::read(&path).unwrap();
    let source: Vec<Vec<u8>> = match cfa4_mxf::open(&src) {
        Ok(ms) => (0..r.frames as usize).map(|i| ms.read_sample(&src, 0, i).unwrap()).collect(),
        Err(_) => cfa4_iab::split(&src).into_iter().map(<[u8]>::to_vec).collect(),
    };
    let mi = cfa4_mxf::open(&iab).unwrap();
    for i in 0..r.frames as usize {
        let mut want = cfa4_iab::parse(&source[i]).unwrap();
        want.audio.iter_mut().for_each(|a| a.coding = cfa4_iab::Coding::Dlc);
        want.authoring_tool = None;
        want.user_data.clear();
        want.bit_depth = 24;
        assert_eq!(cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap(), want, "frame {i}");
    }
    assert!(pcm.iter().take(6).any(|c| c.iter().any(|v| *v != 0.0)), "the rendered fallback is not silent");
}

/// `file` with a Dolby Atmos TrueHD source (#347; `CFA4_ATMOS_THD`, e.g. the Altitude trailer;
/// skipped when unset): its objects become IAB objects in a 24 fps DCP, with the IAB rendered to
/// 5.1 as the fallback.
#[test]
fn immersive_atmos_truehd_source() {
    let Ok(path) = std::env::var("CFA4_ATMOS_THD") else { return };
    let info = probe_iab_source(&path).unwrap();
    assert_eq!((info.container.as_str(), info.sample_rate), ("truehd", 48_000), "{info:?}");
    assert!(info.seconds > 1.0 && info.max_objects > 0 && info.max_bed_channels <= 10, "{info:?}");
    let (p, seq, m) = project();
    let dir = tmp("iab-atmos");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        frame_rate: Some(FrameRate::new(24, 1)),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(48))),
        dcp_immersive: "file".into(),
        dcp_iab_source: path.clone(),
        dcp_iab_fallback: "5.1".into(),
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let (iab, _pcm) = check_immersive_package(&dir, r.frames as usize, 2000);
    let mi = cfa4_mxf::open(&iab).unwrap();
    let mut objects = 0;
    for i in 0..r.frames as usize {
        let f = cfa4_iab::parse(&mi.read_sample(&iab, 0, i).unwrap()).unwrap();
        assert_eq!(f.beds.len(), 1);
        assert!(matches!(f.beds[0].channels.len(), 8 | 10));
        objects = objects.max(f.objects.len());
    }
    assert!(objects > 0, "the Atmos objects are IAB objects");
}

/// A TrueHD stream without an object presentation is refused as an Atmos source.
/// A Matroska file is taken as a Dolby Atmos source and looked into: one without a TrueHD
/// track says so instead of failing as a broken IAB stream (#411).
#[test]
fn a_matroska_file_without_truehd_is_not_an_atmos_source() {
    use cfa4_matroska::{MkvWriter, MuxOptions, TrackKind, TrackSpec};
    let dir = tmp("iab-mkv-no-truehd");
    std::fs::create_dir_all(&dir).unwrap();
    let mkv = Path::new(&dir).join("pcm.mkv");
    let mut t = TrackSpec::new(TrackKind::Audio, "A_PCM/INT/LIT");
    t.audio = Some((48_000.0, 2, Some(16)));
    let mut w = MkvWriter::new(std::fs::File::create(&mkv).unwrap(), vec![t], MuxOptions { doc_type: "matroska".into(), ..Default::default() }).unwrap();
    for i in 0..4 {
        w.write_frame(0, i * 20_000_000, true, &[0u8; 3840], None).unwrap();
    }
    w.finish().unwrap();
    let err = probe_iab_source(&mkv.to_string_lossy()).unwrap_err().to_string();
    assert!(err.contains("no Dolby TrueHD track"), "{err}");
}

#[test]
fn a_truehd_stream_without_objects_is_not_an_atmos_source() {
    let dir = tmp("iab-not-atmos");
    std::fs::create_dir_all(&dir).unwrap();
    let thd = Path::new(&dir).join("plain.thd");
    std::fs::write(&thd, cfa4_truehd::process::EXAMPLE_DATA).unwrap();
    let thd = thd.to_string_lossy().to_string();
    let err = probe_iab_source(&thd).unwrap_err().to_string();
    assert!(err.contains("not a Dolby Atmos stream"), "{err}");
    let (p, seq, m) = project();
    let out = tmp("iab-not-atmos-out");
    let s = ExportSettings {
        format: Format::Dcp,
        path: out,
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(2))),
        dcp_immersive: "file".into(),
        dcp_iab_source: thd,
        ..Default::default()
    };
    let err = export(&p, seq, &s, &m, &Progress::default()).unwrap_err().to_string();
    assert!(err.contains("not a Dolby Atmos stream"), "{err}");
}

/// The DCP test project with a caption track: cues at frames 2-6 (two lines, italics), 8-15 (cut
/// at the last exported frame) and 20-30 (after the export, left out).
fn project_with_captions() -> (Arc<Project>, ItemId, SourceMap) {
    let (p, seq, m) = project();
    let mut p = Arc::unwrap_or_clone(p);
    let r = FrameRate::new(25, 1);
    let tid = cfa4_project::TrackId(p.alloc_id());
    let mut ct = cfa4_project::CaptionTrack::new(tid, "Feliratok".into(), cfa4_project::CaptionFormat::Subtitle);
    for (from, to, text) in [(2, 6, "Helló <i>világ</i>\nmásodik sor"), (8, 15, "levágva & a < b"), (20, 30, "kimarad")] {
        let id = cfa4_project::ClipId(p.alloc_id());
        ct.captions.push(cfa4_project::Caption {
            id,
            start: r.tick_of(from),
            duration: r.tick_of(to - from),
            text: text.into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
    }
    p.sequence_mut(seq).unwrap().caption_tracks.push(ct);
    (Arc::new(p), seq, m)
}

/// #938: subtitles as an ST 428-7 reel in an ST 429-5 timed text track file with the font
/// embedded, the CPL's `MainSubtitle` and the ST 429-16 subtitle language list.
#[test]
fn subtitles_in_a_timed_text_track_file() {
    let (p, seq, m) = project_with_captions();
    let dir = tmp("subtitles");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(10))),
        dcp_language: "en-US".into(),
        dcp_subtitle_language: "hu-HU".into(),
        dcp_subtitles: true,
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.extra_files.len(), 6, "{:?}", r.extra_files);
    let sub_path = file(&dir, "sub_");
    let sub = std::fs::read(&sub_path).unwrap();
    assert!(cfa4_mxf::is_timed_text(&sub));
    let tt = cfa4_mxf::open_timed_text(&sub).unwrap();
    assert!(tt.warnings.is_empty(), "{:?}", tt.warnings);
    assert_eq!((tt.edit_rate, tt.duration), (cfa4_mxf::Rational::new(25, 1), Some(10)));
    assert_eq!(tt.namespace.as_deref(), Some(cfa4_captions::dcst::NAMESPACE_2010));
    assert_eq!(tt.resources.len(), 1);
    assert_eq!(tt.resources[0].mime.as_deref(), Some("application/x-font-opentype"));
    assert_eq!(tt.read_resource(&sub, 0).unwrap(), cfa4_text::fonts::INTER_REGULAR, "the bundled font");
    let xml = String::from_utf8(tt.read_document(&sub).unwrap()).unwrap();
    let reel = cfa4_captions::dcst::parse_reel(&xml).unwrap();
    assert_eq!(reel.language.as_deref(), Some("hu-HU"));
    let uuid_bytes = |text: &str| -> Vec<u8> {
        let hex = text.trim_start_matches("urn:uuid:").replace('-', "");
        (0..16).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
    };
    // the reel's Id is the descriptor's resource id, the LoadFont the font resource's id
    assert_eq!(tt.resource_id.map(|u| u.to_vec()), Some(uuid_bytes(reel.id.as_deref().unwrap())));
    let font_urn = xml.split("<LoadFont ID=\"font1\">").nth(1).and_then(|t| t.split('<').next()).unwrap();
    assert_eq!(uuid_bytes(font_urn), tt.resources[0].id.to_vec());
    let f = |n: i64| FrameRate::new(25, 1).tick_of(n);
    let cues: Vec<(Tick, Tick, &str)> = reel.document.cues.iter().map(|c| (c.start, c.end, c.text.as_str())).collect();
    assert_eq!(cues, [(f(2), f(6), "Helló <i>világ</i>\nmásodik sor"), (f(8), f(10), "levágva & a < b")]);

    let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
    let main = block(&cpl, "MainSubtitle").expect("MainSubtitle");
    assert_eq!(element(main, "Language"), Some("hu-HU"));
    assert_eq!(element(main, "Duration"), Some("10"));
    assert_eq!(element(main, "EditRate"), Some("25 1"));
    assert_eq!(
        uuid_bytes(element(main, "Id").unwrap()),
        sub[..].windows(32).find(|w| w[..12] == [0x06, 0x0A, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x05, 0x01, 0x01, 0x0F, 0x20]).map(|w| w[16..].to_vec()).unwrap(),
        "the file package UMID"
    );
    assert!(sub_path.ends_with(&format!("sub_{}.mxf", element(main, "Id").unwrap().trim_start_matches("urn:uuid:"))));
    assert!(element(main, "Hash").is_some());
    assert!(cpl.find("</MainSound>") < cpl.find("<MainSubtitle>") && cpl.find("</MainSubtitle>") < cpl.find("<meta:CompositionMetadataAsset"));
    let meta = block(&cpl, "meta:CompositionMetadataAsset").unwrap();
    assert_eq!(element(meta, "meta:MainSubtitleLanguageList"), Some("hu-HU"));
    assert!(meta.find("</meta:MainPictureActiveArea>") < meta.find("<meta:MainSubtitleLanguageList>"));
    let pkl = std::fs::read_to_string(file(&dir, "pkl_")).unwrap();
    assert_eq!(pkl.split("<Asset>").count() - 1, 4, "CPL, picture, sound, subtitles");
    let am = std::fs::read_to_string(Path::new(&dir).join("ASSETMAP.xml")).unwrap();
    assert_eq!(am.matches("<Asset>").count(), 5);
    if Command::new("xmllint").arg("--version").output().is_ok() {
        let x = Path::new(&dir).join("reel.xml");
        std::fs::write(&x, &xml).unwrap();
        let out = Command::new("xmllint").args(["--noout"]).arg(&x).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_file(&x);
    }
}

/// `project_with_captions` with a German and a French caption track after the primary one.
fn project_with_language_versions() -> (Arc<Project>, ItemId, SourceMap) {
    let (p, seq, m) = project_with_captions();
    let mut p = Arc::unwrap_or_clone(p);
    let r = FrameRate::new(25, 1);
    for (name, language, text) in [("Untertitel", "de", "Hallo Welt"), ("Sous-titres", "fr-FR", "Bonjour")] {
        let tid = cfa4_project::TrackId(p.alloc_id());
        let mut ct = cfa4_project::CaptionTrack::new(tid, name.into(), cfa4_project::CaptionFormat::Subtitle);
        ct.language = language.into();
        let id = cfa4_project::ClipId(p.alloc_id());
        ct.captions.push(cfa4_project::Caption {
            id,
            start: r.tick_of(1),
            duration: r.tick_of(5),
            text: text.into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
        p.sequence_mut(seq).unwrap().caption_tracks.push(ct);
    }
    (Arc::new(p), seq, m)
}

/// ISDCF-13: language versions: each extra subtitle language is a track file and a `MainSubtitle`
/// of its own in the one reel, the language list of the CPL metadata names all of them, the
/// ISDCF name stays the primary language's.
#[test]
fn subtitle_language_versions() {
    let (p, seq, m) = project_with_language_versions();
    let dir = tmp("language-versions");
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.clone(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(10))),
        dcp_language: "en-US".into(),
        dcp_subtitles: true,
        dcp_extra_subtitle_languages: vec!["de".into(), " fr-FR ".into()],
        ..Default::default()
    };
    let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
    assert_eq!(r.extra_files.len(), 8, "{:?}", r.extra_files);
    let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
    assert_eq!(cpl.matches("<MainSubtitle>").count(), 3);
    let languages: Vec<&str> = cpl.split("<MainSubtitle>").skip(1).map(|b| element(b, "Language").unwrap()).collect();
    assert_eq!(languages, ["en-US", "de", "fr-FR"]);
    let meta = block(&cpl, "meta:CompositionMetadataAsset").unwrap();
    assert_eq!(element(meta, "meta:MainSubtitleLanguageList"), Some("en-US de fr-FR"));
    // every CPL subtitle is a track file of its own with the language of its reel
    let mut ids = Vec::new();
    for (n, b) in cpl.split("<MainSubtitle>").skip(1).enumerate() {
        let id = element(b, "Id").unwrap().trim_start_matches("urn:uuid:").to_string();
        assert!(!ids.contains(&id), "track file ids differ");
        let path = Path::new(&dir).join(format!("sub_{id}.mxf"));
        let sub = std::fs::read(&path).unwrap();
        let tt = cfa4_mxf::open_timed_text(&sub).unwrap();
        let xml = String::from_utf8(tt.read_document(&sub).unwrap()).unwrap();
        let reel = cfa4_captions::dcst::parse_reel(&xml).unwrap();
        assert_eq!(reel.language.as_deref(), Some(["en-US", "de", "fr-FR"][n]));
        assert_eq!(reel.document.cues.len(), if n == 0 { 2 } else { 1 });
        ids.push(id);
    }
    let pkl = std::fs::read_to_string(file(&dir, "pkl_")).unwrap();
    assert_eq!(pkl.split("<Asset>").count() - 1, 6, "CPL, picture, sound, three subtitles");
    assert!(
        crate::dcp_isdcf_name(&s, "Film", "20261114").contains("_EN-EN_") || crate::dcp_isdcf_name(&s, "Film", "20261114").contains("_EN-"),
        "the name keeps the primary language"
    );
}

/// ISDCF-13: the language versions need a caption track of that language, the subtitles on and
/// well-formed, different tags.
#[test]
fn subtitle_language_versions_checked() {
    let mut s = ExportSettings { format: Format::Dcp, dcp_language: "en-US".into(), dcp_subtitles: true, ..Default::default() };
    s.dcp_extra_subtitle_languages = vec!["de".into(), "".into()];
    assert!(s.validate().is_ok());
    assert_eq!(crate::dcp_extra_subtitle_languages(&s), Some(vec!["de"]));
    for bad in [vec!["magyar nyelv"], vec!["de", "DE"], vec!["en-US"], vec!["x"]] {
        s.dcp_extra_subtitle_languages = bad.iter().map(|t| t.to_string()).collect();
        assert!(s.validate().is_err(), "{bad:?}");
    }
    s.dcp_extra_subtitle_languages = (0..16).map(|n| format!("a{}", char::from(b'a' + n))).collect();
    assert!(s.validate().is_err(), "more than {}", crate::MAX_DCP_EXTRA_SUBTITLES);
    s.dcp_extra_subtitle_languages = vec!["de".into()];
    s.dcp_subtitles = false;
    assert!(s.validate().is_err(), "needs the subtitles");

    // no caption track of that language
    let (p, seq, m) = project_with_captions();
    let s = ExportSettings {
        format: Format::Dcp,
        path: tmp("language-missing"),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(2))),
        dcp_language: "en-US".into(),
        dcp_subtitles: true,
        dcp_extra_subtitle_languages: vec!["de".into()],
        ..Default::default()
    };
    let e = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
    assert!(e.to_string().contains("no further enabled caption track"), "{e}");
}

/// #938: the subtitle settings: the language falls back to the package's and is needed; a font
/// file of the user's is embedded, anything else is refused; no caption track is an error.
#[test]
fn subtitle_settings() {
    let mut s = ExportSettings { format: Format::Dcp, dcp_subtitles: true, ..Default::default() };
    assert!(s.validate().is_err(), "subtitles need a language");
    s.dcp_language = "hu-HU".into();
    assert!(s.validate().is_ok());
    assert_eq!(crate::dcp_subtitle_language(&s), Some("hu-HU"));
    s.dcp_subtitle_language = "en".into();
    assert_eq!(crate::dcp_subtitle_language(&s), Some("en"));
    assert_eq!(crate::dcp_isdcf_name(&s, "Film", "20261114"), "Film_FTR-1_F_HU-EN_51_2K_20261114_SMPTE_OV");
    s.dcp_subtitles = false;
    assert_eq!(crate::dcp_isdcf_name(&s, "Film", "20261114"), "Film_FTR-1_F_HU-XX_51_2K_20261114_SMPTE_OV");
    s.dcp_subtitle_language = "magyar nyelv".into();
    assert!(s.validate().is_err(), "a malformed tag is refused even when off");

    // the font: a TrueType file of the user's, else refused
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter-Italic.ttf");
    s.dcp_subtitle_font = font.to_string_lossy().into_owned();
    assert_eq!(crate::dcp_out::subtitle_font(&s).unwrap(), std::fs::read(&font).unwrap());
    s.dcp_subtitle_font = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml").to_string_lossy().into_owned();
    assert!(matches!(crate::dcp_out::subtitle_font(&s), Err(ExportError::Unsupported(m)) if m.contains("not an OpenType")));
    s.dcp_subtitle_font = "/nonexistent/font.ttf".into();
    assert!(crate::dcp_out::subtitle_font(&s).is_err());

    // a sequence without a caption track
    let (p, seq, m) = project();
    let s = ExportSettings {
        format: Format::Dcp,
        path: tmp("nosubs"),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(2))),
        dcp_language: "hu-HU".into(),
        dcp_subtitles: true,
        ..Default::default()
    };
    let e = export(&p, seq, &s, &m, &Progress::default()).unwrap_err();
    assert!(e.to_string().contains("no caption track"), "{e}");
}

/// SD-06 (ST 428-7:2014): the subtitle depth of a 3D DCP is validated, and with a depth the
/// subtitle track file carries the 2014 namespace and a `Zposition` on every text line, while
/// without it the 2010 namespace stays.
#[test]
fn subtitle_depth_of_a_stereoscopic_package() {
    let mut s = ExportSettings {
        format: Format::Dcp,
        dcp_stereo: "side-by-side".into(),
        dcp_subtitles: true,
        dcp_subtitle_language: "hu-HU".into(),
        ..Default::default()
    };
    s.dcp_subtitle_depth = Some(-1.5);
    assert!(s.validate().is_ok());
    for bad in [f64::NAN, f64::INFINITY, 100.5, -101.0] {
        s.dcp_subtitle_depth = Some(bad);
        assert!(s.validate().is_err(), "{bad}");
    }
    s.dcp_subtitle_depth = Some(1.0);
    s.dcp_subtitles = false;
    assert!(s.validate().is_err(), "a depth needs subtitles");
    s.dcp_subtitles = true;
    s.dcp_stereo.clear();
    assert!(s.validate().is_err(), "a depth needs a 3D DCP");

    let (p, seq, m) = stereo_project(640, 180);
    let mut p = Arc::unwrap_or_clone(p);
    let r = FrameRate::new(24, 1);
    let tid = cfa4_project::TrackId(p.alloc_id());
    let mut ct = cfa4_project::CaptionTrack::new(tid, "Feliratok".into(), cfa4_project::CaptionFormat::Subtitle);
    let id = cfa4_project::ClipId(p.alloc_id());
    ct.captions.push(cfa4_project::Caption {
        id,
        start: r.tick_of(1),
        duration: r.tick_of(5),
        text: "Mélység".into(),
        speaker: None,
        cue_id: None,
        settings: String::new(),
        ext: Default::default(),
    });
    p.sequence_mut(seq).unwrap().caption_tracks.push(ct);
    let p = Arc::new(p);
    for (depth, namespace) in [(Some(-1.5), cfa4_captions::dcst::NAMESPACE_2014), (None, cfa4_captions::dcst::NAMESPACE_2010)] {
        let dir = tmp(&format!("3d-subtitles-{}", depth.is_some()));
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, r.tick_of(8))),
            dcp_language: "en-US".into(),
            dcp_subtitle_language: "hu-HU".into(),
            dcp_subtitles: true,
            dcp_stereo: "side-by-side".into(),
            dcp_subtitle_depth: depth,
            ..Default::default()
        };
        export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let sub = std::fs::read(file(&dir, "sub_")).unwrap();
        let tt = cfa4_mxf::open_timed_text(&sub).unwrap();
        assert!(tt.warnings.is_empty(), "{:?}", tt.warnings);
        assert_eq!(tt.namespace.as_deref(), Some(namespace));
        let xml = String::from_utf8(tt.read_document(&sub).unwrap()).unwrap();
        assert!(xml.contains(&format!("xmlns=\"{namespace}\"")), "{xml}");
        assert_eq!(xml.contains("Zposition=\"-1.5\""), depth.is_some(), "{xml}");
        assert_eq!(cfa4_captions::dcst::parse_reel(&xml).unwrap().document.cues.len(), 1);
    }
}

/// SD-05 (ST 428-10, ST 429-12): closed caption / closed subtitle in their own track file with
/// the CPL's `ClosedCaption` / `ClosedSubtitle` element (ST 429-12 namespace) and a language;
/// the open subtitles stay out unless asked for.
#[test]
fn closed_text_in_its_own_track_file() {
    assert!(ExportSettings { format: Format::Dcp, dcp_closed_text: "braille".into(), ..Default::default() }.validate().is_err());
    assert!(ExportSettings { format: Format::Dcp, dcp_closed_text: "caption".into(), ..Default::default() }.validate().is_err(), "needs a language");
    for (kind, element) in [("caption", "ClosedCaption"), ("subtitle", "ClosedSubtitle")] {
        let (p, seq, m) = project_with_captions();
        let dir = tmp(&format!("closed-{kind}"));
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(10))),
            dcp_language: "en-US".into(),
            dcp_subtitle_language: "hu-HU".into(),
            dcp_closed_text: kind.into(),
            ..Default::default()
        };
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(r.extra_files.len(), 6, "{:?}: picture, sound, closed text, CPL, PKL, ASSETMAP (no VOLINDEX by default, SD-09)", r.extra_files);
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("sub_")), "no open subtitles");
        let cc = std::fs::read(file(&dir, "cc_")).unwrap();
        let tt = cfa4_mxf::open_timed_text(&cc).unwrap();
        assert!(tt.warnings.is_empty(), "{:?}", tt.warnings);
        assert!(tt.resources.is_empty(), "no font in a closed text track file");
        let xml = String::from_utf8(tt.read_document(&cc).unwrap()).unwrap();
        let reel = cfa4_captions::dcst::parse_reel(&xml).unwrap();
        assert_eq!(reel.language.as_deref(), Some("hu-HU"));
        assert_eq!(reel.document.cues.len(), 2, "the third cue starts after the range");
        assert!(xml.contains("Vposition=\"20\"") && xml.contains("Vposition=\"10\""), "{xml}");
        let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
        assert!(cpl.contains(&format!("<tt:{element} xmlns:tt=\"http://www.smpte-ra.org/schemas/429-12/2008/TT\">")), "{cpl}");
        assert!(!cpl.contains("<MainSubtitle>"), "{cpl}");
    }
}

/// SD-09 (ST 429-9:2014 §8): no `VOLINDEX.xml` by default; `dcp_volindex` writes the legacy one
/// (single volume, index 1) for older servers.
#[test]
fn volume_index_is_a_switch() {
    let (p, seq, m) = project();
    for (on, name) in [(false, "volindex-off"), (true, "volindex-on")] {
        let dir = tmp(name);
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(3))),
            dcp_volindex: on,
            ..Default::default()
        };
        let r = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        let vol = Path::new(&dir).join("VOLINDEX.xml");
        assert_eq!(vol.exists(), on, "{name}");
        assert_eq!(r.extra_files.iter().any(|f| f.ends_with("VOLINDEX.xml")), on, "{:?}", r.extra_files);
        if on {
            let x = std::fs::read_to_string(&vol).unwrap();
            assert!(x.contains("<Index>1</Index>"), "{x}");
        }
        let am = std::fs::read_to_string(Path::new(&dir).join("ASSETMAP.xml")).unwrap();
        assert!(am.contains("<VolumeCount>1</VolumeCount>"), "{am}");
    }
}

/// SD-08 (ST 428-11:2013): 2K high frame rates 96, 100 and 120 fps export with the audio edit
/// units of table 2 (500, 480 and 400 samples at 48 kHz) and the per-image DCI cap scaled to the
/// rate; the picture and sound track files carry the rate as their edit rate.
#[test]
fn high_frame_rates_96_100_120() {
    let (p, seq, m) = project();
    for (fps, spu) in [(96i64, 500usize), (100, 480), (120, 400)] {
        let dir = tmp(&format!("hfr-{fps}"));
        let r = FrameRate::new(fps, 1);
        let s = ExportSettings {
            format: Format::Dcp,
            path: dir.clone(),
            frame_rate: Some(r),
            range: Some(TimeRange::new(Tick::ZERO, r.tick_of(6))),
            ..Default::default()
        };
        let res = export(&p, seq, &s, &m, &Progress::default()).unwrap();
        assert_eq!(res.frames, 6, "{fps}");
        let pic = std::fs::read(file(&dir, "j2c_")).unwrap();
        let mxf = cfa4_mxf::open(&pic).unwrap();
        assert!(mxf.warnings.is_empty(), "{:?}", mxf.warnings);
        assert_eq!(mxf.tracks[0].edit_rate, cfa4_mxf::Rational::new(fps as i32, 1), "{fps}");
        assert_eq!(mxf.tracks[0].samples.len(), 6);
        for i in 0..6 {
            let len = mxf.read_sample(&pic, 0, i).unwrap().len();
            assert!(len <= 250_000_000 / 8 / fps as usize, "{fps}: frame {i} has {len} bytes");
        }
        let snd = std::fs::read(file(&dir, "pcm_")).unwrap();
        let sm = cfa4_mxf::open(&snd).unwrap();
        assert_eq!(sm.tracks[0].edit_rate, cfa4_mxf::Rational::new(fps as i32, 1), "{fps}");
        // table 2: the audio samples per edit unit
        assert_eq!(sm.tracks[0].duration, Some(6), "{fps}");
        assert_eq!(sm.tracks[0].stored_sample_frames(), (6 * spu) as u64, "{fps}: {spu} samples per edit unit");
        let cpl = std::fs::read_to_string(file(&dir, "cpl_")).unwrap();
        assert!(cpl.contains(&format!("<EditRate>{fps} 1</EditRate>")), "{cpl}");
    }
}
