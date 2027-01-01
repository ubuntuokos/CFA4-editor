//! K3: healing and followed strokes.

use super::*;
use cfa4_project::paint::{PAINT_VERSION, PaintBrush, PaintData, TrackKey};
use std::sync::Arc;

const W: usize = 96;
const H: usize = 64;

/// A deterministic texture value in -0.5..0.5.
fn grain(x: usize, y: usize, seed: u32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    v ^= v >> 15;
    v = v.wrapping_mul(0x2C1B_3C6D);
    v ^= v >> 12;
    (v & 0xFFFF) as f32 / 65_535.0 - 0.5
}

/// Uneven light (brighter to the right and down) with fine grain.
fn lit(seed: u32) -> Image {
    let mut img = Image::new(W, H);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % W, i / W);
        let light = 0.15 + 0.6 * x as f32 / W as f32 + 0.2 * y as f32 / H as f32;
        let v = light + 0.03 * grain(x, y, seed);
        p.copy_from_slice(&[v, v * 0.9, v * 0.8, 1.0]);
    }
    img
}

fn spot(img: &mut Image, cx: usize, cy: usize) {
    for y in cy - 3..=cy + 3 {
        for x in cx - 3..=cx + 3 {
            let i = (y * W + x) * 4;
            img.px[i..i + 4].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
        }
    }
}

fn stroke(tool: PaintTool, at: (f32, f32), source: (f32, f32)) -> PaintStroke {
    let clone = CloneSource {
        anchor: [at.0, at.1],
        source: [source.0, source.1],
        scale: 1.0,
        rotation: 0.0,
        mirror: false,
        time: CloneTime::Same,
        include_strokes: false,
    };
    PaintStroke {
        id: 1,
        tool,
        brush: PaintBrush { size: 16.0, hardness: 1.0, spacing: 0.1, ..PaintBrush::default() },
        points: vec![PaintPoint { x: at.0, y: at.1, pressure: 1.0, time: Tick::ZERO }],
        range: None,
        clone: Some(clone),
        enabled: true,
        symmetry: None,
        follow: None,
    }
}

fn run(strokes: Vec<PaintStroke>, tracks: Vec<PaintTrack>, img: &Image, t: Tick) -> Image {
    let mut e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("paint is registered");
    let strokes = strokes.into_iter().map(Arc::new).collect();
    let tracks = tracks.into_iter().map(Arc::new).collect();
    e.paint = Some(Arc::new(PaintData { version: PAINT_VERSION, next_id: 2, strokes, tracks }));
    let mut out = img.clone();
    let cx = FxCtx {
        t,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
        timecode: "",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 25.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    crate::effects::apply(&mut out, &e, &cx);
    out
}

/// Mean colour distance to `want` around `(cx, cy)`.
fn error(img: &Image, want: &Image, cx: usize, cy: usize) -> f32 {
    let mut sum = 0.0;
    for y in cy - 6..=cy + 6 {
        for x in cx - 6..=cx + 6 {
            let (a, b) = (img.get(x, y), want.get(x, y));
            sum += (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>().sqrt();
        }
    }
    sum / 169.0
}

#[test]
fn healing_fits_the_surrounding_light_where_cloning_does_not() {
    let clean = lit(1);
    let mut dirty = clean.clone();
    spot(&mut dirty, 60, 32);
    let heal = run(vec![stroke(PaintTool::Heal, (60.0, 32.0), (20.0, 32.0))], vec![], &dirty, Tick::ZERO);
    let clone = run(vec![stroke(PaintTool::Clone, (60.0, 32.0), (20.0, 32.0))], vec![], &dirty, Tick::ZERO);
    let (heal_error, clone_error) = (error(&heal, &clean, 60, 32), error(&clone, &clean, 60, 32));
    assert!(heal_error * 4.0 < clone_error, "heal {heal_error} clone {clone_error}");
    assert!(heal_error < 0.03, "heal {heal_error}");
    // the texture is the source's, and nothing outside the stroke changes
    assert_eq!(heal.get(20, 32), dirty.get(20, 32));
    assert_eq!(heal.get(80, 32), dirty.get(80, 32));
    // the same input gives the same pixels
    assert_eq!(heal, run(vec![stroke(PaintTool::Heal, (60.0, 32.0), (20.0, 32.0))], vec![], &dirty, Tick::ZERO));
}

#[test]
fn healing_a_noisy_still_sequence_does_not_flicker_more_than_its_surroundings() {
    let frames: Vec<Image> = (0..8)
        .map(|n| {
            let mut f = lit(100 + n);
            spot(&mut f, 60, 32);
            run(vec![stroke(PaintTool::Heal, (60.0, 32.0), (20.0, 32.0))], vec![], &f, Tick::ZERO)
        })
        .collect();
    // mean change of a pixel between neighbouring frames
    let change = |x0: usize, y0: usize| {
        let mut sum = 0.0;
        for pair in frames.windows(2) {
            for y in y0..y0 + 8 {
                for x in x0..x0 + 8 {
                    sum += (pair[0].get(x, y)[0] - pair[1].get(x, y)[0]).abs();
                }
            }
        }
        sum / (64.0 * 7.0)
    };
    let (healed, around) = (change(56, 28), change(76, 28));
    assert!(healed <= around * 1.25, "healed {healed} around {around}");
}

#[test]
fn healing_at_the_edge_and_without_a_source_does_not_fail() {
    let img = lit(3);
    // over the corner, and with a source outside the picture
    let out = run(vec![stroke(PaintTool::Heal, (0.0, 0.0), (40.0, 40.0))], vec![], &img, Tick::ZERO);
    assert!(out.px.iter().all(|v| v.is_finite()));
    assert_eq!(run(vec![stroke(PaintTool::Heal, (40.0, 30.0), (-500.0, -500.0))], vec![], &img, Tick::ZERO), img);
    // a NaN in the picture does not spread
    let mut bad = img.clone();
    bad.px[(30 * W + 32) * 4] = f32::NAN;
    let out = run(vec![stroke(PaintTool::Heal, (40.0, 30.0), (70.0, 30.0))], vec![], &bad, Tick::ZERO);
    assert_eq!(out.px.iter().filter(|v| !v.is_finite()).count(), 1);
}

fn quad(x: f32, y: f32) -> [[f32; 2]; 4] {
    [[x, y], [x + 20.0, y], [x + 20.0, y + 20.0], [x, y + 20.0]]
}

/// Keys at frames 0, 1, 2 and 5 (3 and 4 were lost), moving 7 px right per frame.
fn track() -> PaintTrack {
    let keys = [0, 1, 2, 5].into_iter().map(|n| TrackKey { t: Tick(n * 100), quad: quad(20.0 + 7.0 * n as f32, 20.0) }).collect();
    PaintTrack { id: 1, step: Tick(100), reference: quad(20.0, 20.0), keys }
}

#[test]
fn a_followed_clone_moves_with_the_track_and_stops_where_it_is_lost() {
    let img = lit(5);
    let mut s = stroke(PaintTool::Clone, (30.0, 30.0), (30.0, 50.0));
    s.follow = Some(1);
    // at the reference frame it is the plain clone
    let still = stroke(PaintTool::Clone, (30.0, 30.0), (30.0, 50.0));
    assert_eq!(run(vec![s.clone()], vec![track()], &img, Tick(0)), run(vec![still], vec![], &img, Tick(0)));
    // two frames later everything, source too, is 14 px to the right
    let moved = stroke(PaintTool::Clone, (44.0, 30.0), (44.0, 50.0));
    let (a, b) = (run(vec![s.clone()], vec![track()], &img, Tick(200)), run(vec![moved], vec![], &img, Tick(200)));
    let worst = a.px.iter().zip(&b.px).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(worst < 1e-3, "{worst}");
    // lost (frames 3 and 4), after the end, or a track that is gone: nothing is painted
    for t in [300, 400, 700] {
        assert_eq!(run(vec![s.clone()], vec![track()], &img, Tick(t)), img, "{t}");
    }
    assert_eq!(run(vec![s], vec![], &img, Tick(0)), img);
}

#[test]
fn a_track_interpolates_only_between_neighbouring_keys() {
    let t = track();
    assert_eq!(t.quad_at(Tick(50)).map(|q| q[0][0]), Some(23.5));
    assert_eq!(t.quad_at(Tick(250)).map(|q| q[0][0]), Some(34.0), "the last key before the loss holds for less than a frame");
    assert_eq!(t.quad_at(Tick(300)), None);
    assert_eq!(t.quad_at(Tick(-100)), None);
    assert_eq!(t.quad_at(Tick(i64::MIN)), None);
    assert_eq!(t.quad_at(Tick(i64::MAX)), None);
}

#[test]
fn a_hostile_track_paints_nothing_and_does_not_fail() {
    let img = lit(7);
    let mut s = stroke(PaintTool::Heal, (30.0, 30.0), (60.0, 30.0));
    s.follow = Some(1);
    for bad in [[[f32::NAN; 2]; 4], [[1.0, 1.0]; 4], [[1.0e30, 0.0], [0.0, 1.0e30], [1.0, 1.0], [0.0, 0.0]]] {
        let mut tr = track();
        tr.reference = bad;
        assert_eq!(run(vec![s.clone()], vec![tr], &img, Tick(0)), img);
        let mut tr = track();
        tr.keys = vec![TrackKey { t: Tick(0), quad: bad }];
        tr.step = Tick(i64::MIN);
        assert_eq!(run(vec![s.clone()], vec![tr], &img, Tick(0)), img);
    }
}
