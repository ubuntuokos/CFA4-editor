//! Known-value and hostile-parameter tests for the light looks.

use cfa4_project::{ParamValue, find_effect};

use super::*;

fn cx(seconds: f64) -> FxCtx<'static> {
    FxCtx {
        t: cfa4_time::Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds,
        timecode: "01:00:00:00",
        clip_name: "clip",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    }
}

fn inst(id: &str) -> EffectInstance {
    find_effect(id).unwrap_or_else(|| panic!("no effect {id}")).instance()
}

fn setf(e: &mut EffectInstance, k: &str, v: f64) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("{}: no param {k}", e.effect)).value = ParamValue::Float(v);
}

fn run(e: &EffectInstance, img: &Image, seconds: f64) -> Image {
    let mut o = img.clone();
    crate::effects::apply(&mut o, e, &cx(seconds));
    o
}

fn solid(w: usize, h: usize, c: [f32; 3]) -> Image {
    let mut img = Image::new(w, h);
    for p in img.px.as_chunks_mut::<4>().0 {
        *p = [c[0], c[1], c[2], 1.0];
    }
    img
}

const IDS: [&str; 5] = ["starburst", "diffraction", "light_trails", "neon", "hue_drift"];

#[test]
fn light_looks_sit_in_creative_looks() {
    for id in IDS {
        let d = find_effect(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(d.category, cfa4_project::effect::CREATIVE_LOOKS, "{id}");
    }
}

#[test]
fn starburst_streaks_from_a_bright_point_along_the_rays() {
    let mut img = solid(41, 41, [0.0; 3]);
    let i = (20 * 41 + 20) * 4;
    img.px[i..i + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    let mut e = inst("starburst");
    setf(&mut e, "angle", 0.0);
    setf(&mut e, "length", 10.0);
    let o = run(&e, &img, 0.0);
    // four rays at 0°, 90°, 180°, 270°: lit along the axes, dark on the diagonals
    assert!(o.get(25, 20)[0] > 0.01 && o.get(15, 20)[0] > 0.01 && o.get(20, 25)[0] > 0.01 && o.get(20, 15)[0] > 0.01);
    assert_eq!(o.get(25, 25), [0.0, 0.0, 0.0, 1.0]);
    // fading with distance; nothing past the length
    assert!(o.get(22, 20)[0] > o.get(28, 20)[0]);
    assert_eq!(o.get(32, 20), [0.0, 0.0, 0.0, 1.0]);
    // a dark picture under the threshold is left alone
    let dim = solid(9, 9, [0.2; 3]);
    assert_eq!(run(&e, &dim, 0.0).px, dim.px);
    // Diffraction colours the streak: red near the source end differs from violet at the far end
    let mut d = inst("diffraction");
    setf(&mut d, "length", 10.0);
    let o = run(&d, &img, 0.0);
    let (near, far) = (o.get(21, 20), o.get(29, 20));
    assert!(near[0] > near[2] && far[2] > far[1], "{near:?} {far:?}");
}

#[test]
fn neon_lights_edges_and_dims_the_rest() {
    let mut img = solid(20, 10, [0.05, 0.05, 0.05]);
    for y in 0..10 {
        for x in 10..20 {
            let i = (y * 20 + x) * 4;
            img.px[i..i + 4].copy_from_slice(&[0.6, 0.1, 0.05, 1.0]);
        }
    }
    let o = run(&inst("neon"), &img, 0.0);
    // the edge column is brighter than the flat red area, which is dimmed
    assert!(o.get(10, 5)[0] > img.get(10, 5)[0]);
    assert!(o.get(16, 5)[0] < img.get(16, 5)[0]);
}

#[test]
fn hue_drift_turns_hue_and_keeps_grey() {
    let red = solid(8, 2, [0.8, 0.0, 0.0]);
    let mut e = inst("hue_drift");
    setf(&mut e, "speed", 0.0);
    setf(&mut e, "spread", 0.0);
    setf(&mut e, "hue", 120.0);
    let o = run(&e, &red, 0.0);
    let p = o.get(3, 1);
    // a third of a turn takes red to green
    assert!(p[1] > 0.5 && p[0] < 0.05 && p[2] < 0.05, "{p:?}");
    let grey = solid(8, 2, [0.3; 3]);
    let g = run(&e, &grey, 0.0);
    assert!(g.px.iter().zip(&grey.px).all(|(a, b)| (a - b).abs() < 1e-4));
    // a full turn is the identity
    setf(&mut e, "hue", 360.0);
    assert_eq!(run(&e, &red, 0.0).px, red.px);
}

#[test]
fn hostile_parameters_and_tiny_frames_stay_finite() {
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0e300, 1.0e300, 1.0e30, -1.0e30, 3.0e9, 0.0];
    for id in IDS {
        let d = find_effect(id).unwrap_or_else(|| panic!("{id}"));
        for (w, h) in [(1, 1), (1, 5), (5, 1), (3, 2), (17, 9)] {
            let img = solid(w, h, [0.9, 0.7, 0.2]);
            for v in bad {
                let mut e = d.instance();
                for p in &d.params {
                    if matches!(p.default, ParamValue::Float(_)) {
                        setf(&mut e, p.id, v);
                    }
                }
                for t in [0.0, 1.0e12, f64::NAN] {
                    let o = run(&e, &img, t);
                    assert_eq!((o.w, o.h), (w, h));
                    assert!(o.px.iter().all(|v| v.is_finite()), "{id} {w}x{h} {v} {t}");
                }
            }
        }
    }
}
