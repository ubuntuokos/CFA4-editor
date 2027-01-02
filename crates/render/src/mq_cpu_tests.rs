//! F3-8 (CFA4-RENDER-INTEGRATION-PLAN-001): the CPU reference backend against the cinema quality
//! gates MQ-1 (precision), MQ-6 (determinism) and MQ-8 (blend in linear light).

use super::*;
use crate::tests::{place, setup};
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{Generator, MediaSource};
use cfa4_project::{Label, MediaClip, MediaRef};
use cfa4_time::{FrameRate, TICKS_PER_SECOND};

fn with_threads<R: Send>(n: usize, f: impl FnOnce() -> R + Send) -> R {
    rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("a thread pool").install(f)
}

fn bits(img: &Image) -> Vec<u32> {
    img.px.iter().map(|v| v.to_bits()).collect()
}

/// A flat colour clip, so the expected value is known exactly.
fn matte(p: &mut Project, map: &mut SourceMap, color: [f32; 4]) -> ItemId {
    let g = GeneratorSource::new(Generator::ColorMatte { color }, 320, 180, FrameRate::FPS_24, Tick(10 * TICKS_PER_SECOND));
    let info = g.info().clone();
    let generator = g.generator.clone();
    let id = p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(MediaClip {
            media: MediaRef::Generator(generator),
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
    map.0.insert(id, Arc::new(g) as SharedSource);
    id
}

/// A source that gives one flat colour as linear f32 (not 8 bits like the matte generator).
struct FlatF32 {
    info: cfa4_media::MediaInfo,
    linear: [f32; 4],
}

impl MediaSource for FlatF32 {
    fn info(&self) -> &cfa4_media::MediaInfo {
        &self.info
    }
    fn video_frame(&self, _: cfa4_media::FrameRequest) -> cfa4_media::Result<Arc<cfa4_frame::VideoFrame>> {
        let (w, h) = (320usize, 180usize);
        Ok(Arc::new(cfa4_frame::VideoFrame::rgba_f32(w as u32, h as u32, self.linear.repeat(w * h))))
    }
    fn audio(&self, _: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        Ok(cfa4_frame::AudioBuffer::silence(sample_rate, 2, frames))
    }
}

/// MQ-6: the same frame is the same bits, run after run and at 1, 2 and 4 threads, with layers,
/// opacity and a moving clip in the picture.
#[test]
fn mq6_cpu_frames_are_bit_identical_across_runs_and_thread_counts() {
    let (mut p, red, ocean, seq, map) = setup();
    place(&mut p, seq, 0, ocean, 0, 48);
    let top = place(&mut p, seq, 1, red, 0, 48);
    let s = p.sequence_mut(seq).unwrap();
    let (_, it) = s.find_item_mut(top).unwrap();
    it.effect_mut("opacity").unwrap().params.get_mut("opacity").unwrap().value = ParamValue::Float(37.5);
    for t in [0, 1000, 17 * TICKS_PER_SECOND / 24, 40 * TICKS_PER_SECOND / 24] {
        let reference = bits(&render_sequence(&p, seq, Tick(t), RenderOptions::default(), &map));
        assert!(!reference.is_empty());
        for threads in [1, 2, 4, 4, 1] {
            let got = with_threads(threads, || bits(&render_sequence(&p, seq, Tick(t), RenderOptions::default(), &map)));
            assert_eq!(got, reference, "frame at {t} differs with {threads} threads");
        }
    }
}

/// MQ-1: the working image is f32 and a linear value finer than 8 bits goes through the whole
/// compositor within 8 ulp (the gate), so there is no hidden 8-bit step. (The matte generator
/// rounds its colour to 8 bits itself: that is the source, not the compositor, so the source
/// here gives linear f32.)
#[test]
fn mq1_a_value_finer_than_8_bits_survives_the_compositor() {
    let (mut p, _, _, seq, mut map) = setup();
    let linear = [0.013_456_79_f32, 0.765_432_1, 0.000_123_45, 1.0];
    let m = matte(&mut p, &mut map, [0.0, 0.0, 0.0, 1.0]);
    let info = map.0.get(&m).expect("the matte").info().clone();
    map.0.insert(m, Arc::new(FlatF32 { info, linear }) as SharedSource);
    place(&mut p, seq, 0, m, 0, 48);
    let img = render_sequence(&p, seq, Tick(1000), RenderOptions::default(), &map);
    let px = img.get(160, 90);
    for k in 0..3 {
        let ulps = (px[k].to_bits() as i64 - linear[k].to_bits() as i64).unsigned_abs();
        assert!(ulps <= 8, "channel {k}: {} vs {} is {ulps} ulp", px[k], linear[k]);
        // an 8-bit step would put the encoded value on a multiple of 1/255
        let code = cfa4_color::linear_to_srgb(px[k]) * 255.0;
        assert!((code - code.round()).abs() > 1e-3, "channel {k} sits on 8-bit code {code}");
    }
}

/// MQ-8: blending is done in linear light. White at 50 % opacity over nothing is 0.5 in the
/// (premultiplied linear) working image; the sRGB output then shows the encoded 0.5 (about 188),
/// not the 128 of a blend done on encoded values.
#[test]
fn mq8_opacity_blends_in_linear_light() {
    let (mut p, _, _, seq, mut map) = setup();
    let white = matte(&mut p, &mut map, [1.0, 1.0, 1.0, 1.0]);
    let top = place(&mut p, seq, 0, white, 0, 48);
    let s = p.sequence_mut(seq).unwrap();
    let (_, it) = s.find_item_mut(top).unwrap();
    it.effect_mut("opacity").unwrap().params.get_mut("opacity").unwrap().value = ParamValue::Float(50.0);
    let img = render_sequence(&p, seq, Tick(1000), RenderOptions::default(), &map);
    let px = img.get(160, 90);
    assert!((px[0] - 0.5).abs() <= 1e-6 && (px[3] - 0.5).abs() <= 1e-6, "premultiplied linear 0.5 expected, got {px:?}");
    let (w, _, rgba) = render_sequence_rgba8(&p, seq, Tick(1000), RenderOptions::default(), &map);
    let i = (90 * w + 160) * 4;
    let encoded = f32::from(rgba[i]) / 255.0;
    let straight_encoded = cfa4_color::linear_to_srgb(0.5);
    assert!(
        (encoded - straight_encoded).abs() <= 1.5 / 255.0 || (f32::from(rgba[i]) / 255.0 - straight_encoded * 0.5).abs() <= 1.5 / 255.0,
        "sRGB code {} is neither the encoded 0.5 nor its premultiplied form",
        rgba[i]
    );
    assert!(rgba[i] > 140, "a blend on encoded values would be near 128: {}", rgba[i]);
}
