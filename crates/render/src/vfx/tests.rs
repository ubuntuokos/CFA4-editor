//! Tests for the M5.11 video effects: every effect runs, stays finite and in range, and is
//! deterministic; neutral parameters are the identity; each effect has a known-value check; the
//! frame/track environment works through the real compositor.

use std::sync::Arc;

use cfa4_project::{EffectKind, Interpolation, Keyframe, Param, ParamKind, find_effect};

use super::*;

fn cx() -> FxCtx<'static> {
    FxCtx {
        t: Tick::ZERO,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: 0.0,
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

fn set(e: &mut EffectInstance, k: &str, v: ParamValue) {
    e.params.get_mut(k).unwrap_or_else(|| panic!("{}: no param {k}", e.effect)).value = v;
}
fn setf(e: &mut EffectInstance, k: &str, v: f64) {
    set(e, k, ParamValue::Float(v));
}

/// A deterministic textured test picture (straight sRGB-ish values in linear premultiplied form).
fn picture(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let n = noise3(x as f32 / 6.0, y as f32 / 6.0, 0.5, 9) * 0.25;
            let c = [(0.2 + 0.6 * u + n).clamp(0.0, 1.0), (0.3 + 0.5 * v - n).clamp(0.0, 1.0), (0.5 + 0.4 * (u - v) + n * 0.5).clamp(0.0, 1.0)];
            let l = dec(c);
            img.px[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    img
}

fn run(id: &str, e: &EffectInstance, img: &Image, cx: &FxCtx<'_>) -> Image {
    let mut o = img.clone();
    crate::effects::apply(&mut o, e, cx);
    let _ = id;
    o
}

fn max_diff(a: &Image, b: &Image) -> f32 {
    a.px.iter().zip(&b.px).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

/// The ids this milestone added or rebuilt.
const NEW_IDS: &[&str] = &[
    "fill",
    "lighting_effects",
    "bilateral_blur",
    "minimax",
    "duotone",
    "gradient_map",
    "night_vision",
    "bokeh_blur",
    // CFA4-SHADERS-001 SP2
    "adaptive_sharpen",
    "channel_blur",
    "compound_blur",
    "background_blur",
    "background_replace",
    "light_wrap",
    "focus_blur",
    "rack_focus",
    "quick_glitch",
    "kaleidoscope_mirror",
    "reduce_interlace_flicker",
    "skin_smoothing",
    "low_light",
    "asc_cdl",
    "video_limiter",
    "vignette",
    "corner_pin",
    "magnify",
    "spherize",
    "turbulent_displace",
    "warp_stabilizer",
    "gradient",
    "channel_mix",
    "color_replace",
    "rounded_crop",
    "vr_blur",
    "vr_chromatic_aberrations",
    "vr_color_gradients",
    "vr_denoise",
    "vr_digital_glitch",
    "vr_fractal_noise",
    "vr_glow",
    "vr_plane_to_sphere",
    "vr_projection",
    "vr_rotate_sphere",
    "vr_sharpen",
    "alpha_adjust",
    "logo_cutout",
    "echo_glow",
    "edge_glow",
    "glint",
    "light_leaks",
    "rgb_split",
    "volumetric_rays",
    "wonder_glow",
    "long_shadow",
    "brush_strokes",
    "color_emboss",
    "roughen_edges",
    "posterize_time",
    "rotate_3d",
    "auto_reframe",
    "camera_shake",
    "film_gate",
    "particles",
    "grow",
    "shrink",
    "move",
    "spin",
    "spacer",
    "wiggle",
    "auto_align",
    "cineon_converter",
    "clone",
    "stroke",
    "metadata_burnin",
    "echo",
    "slit_scan",
    "temporal_denoise",
    "bit_crush",
    "block_glitch",
    "databend",
    "vhs",
    "vertical_sync_roll",
    "tv_reception",
    "old_tv",
    "scan_line_jitter",
    "tile_jitter",
    "screen_jump",
    "wave_jitter",
    "line_block",
    "analog_noise",
    "digital_stripe",
    "pixel_sort",
    "starburst",
    "diffraction",
    "light_trails",
    "neon",
    "hue_drift",
    "lightning",
    "cell_pattern",
    "checkerboard",
    "ellipse",
    "paint_bucket",
    "write_on",
    "auto_color",
    "auto_contrast",
    "auto_levels",
    "alpha_glow",
    "block_dissolve",
    "directional_blur_legacy",
    "gaussian_blur_legacy",
    "gradient_wipe_legacy",
    "linear_wipe_legacy",
    "magnify_legacy",
    "mosaic_legacy",
    "noise_legacy",
    "twirl_legacy",
    // rebuilt
    "ultra_key",
    "lens_flare",
    "track_matte",
    "simple_text",
    "noise",
    "mosaic",
    // CFA4-SHADERS-001 SP1
    "tone_map",
];

#[test]
fn every_new_effect_is_defined_as_video() {
    for id in NEW_IDS {
        let d = find_effect(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(d.kind, EffectKind::Video, "{id}");
        assert!(!d.category.is_empty(), "{id}");
        for p in &d.params {
            if let ParamKind::Float { min, max, .. } = p.kind {
                let v = p.default.as_f64().unwrap();
                assert!(v >= min && v <= max, "{id}.{} default {v} outside {min}..{max}", p.id);
            }
        }
    }
}

/// Push every float parameter towards its soft maximum so the code paths run.
fn pushed(id: &str) -> EffectInstance {
    let def = find_effect(id).unwrap();
    let mut e = def.instance();
    for (pid, p) in e.params.iter_mut() {
        if let ParamValue::Float(v) = &mut p.value
            && let Some(ParamKind::Float { soft_max, soft_min, .. }) = def.param(pid).map(|d| &d.kind)
        {
            *v = (*v + (soft_max - soft_min) * 0.3).min(*soft_max);
        }
    }
    e
}

#[test]
fn every_effect_is_finite_in_range_and_deterministic() {
    let img = picture(40, 28);
    let c = FxCtx { seconds: 0.4, ..cx() };
    for id in NEW_IDS {
        for e in [inst(id), pushed(id)] {
            let a = run(id, &e, &img, &c);
            let b = run(id, &e, &img, &c);
            assert_eq!(a.px, b.px, "{id} not deterministic");
            assert_eq!((a.w, a.h), (img.w, img.h), "{id} changed size");
            for p in a.px.as_chunks::<4>().0 {
                assert!(p.iter().all(|v| v.is_finite()), "{id}: {p:?}");
                assert!(p[3] >= -1e-4 && p[3] <= 1.0 + 1e-3, "{id}: alpha {}", p[3]);
                assert!(p[..3].iter().all(|v| *v >= -1e-3), "{id}: negative {p:?}");
            }
        }
    }
}

#[test]
fn fill_replaces_colour_and_keeps_alpha() {
    let img = picture(32, 24);
    let mut e = inst("fill");
    set(&mut e, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    let full = run("fill", &e, &img, &cx());
    for (o, s) in full.px.as_chunks::<4>().0.iter().zip(img.px.as_chunks::<4>().0) {
        assert_eq!(o[3], s[3], "alpha changed");
        assert!(o[0].abs() < 1e-4 && o[2].abs() < 1e-4 && (o[1] - o[3]).abs() < 1e-4, "{o:?}");
    }
    setf(&mut e, "opacity", 0.0);
    assert_eq!(run("fill", &e, &img, &cx()).px, img.px);
    set(&mut e, "color", ParamValue::Color([f32::NAN, 2.0, -1.0, f32::INFINITY]));
    setf(&mut e, "opacity", f64::NAN);
    assert!(run("fill", &e, &img, &cx()).px.iter().all(|v| v.is_finite()));
}

#[test]
fn every_choice_value_runs() {
    let img = picture(24, 16);
    for id in NEW_IDS {
        let def = find_effect(id).unwrap();
        for p in &def.params {
            if let ParamKind::Choice(opts) = p.kind {
                for i in 0..opts.len() {
                    let mut e = pushed(id);
                    set(&mut e, p.id, ParamValue::Choice(i as u32));
                    let o = run(id, &e, &img, &cx());
                    assert!(o.px.iter().all(|v| v.is_finite()), "{id}.{}={i}", p.id);
                }
            }
        }
    }
}

#[test]
fn neutral_parameters_are_identity() {
    let img = picture(32, 24);
    let cases: Vec<(&str, Vec<(&str, ParamValue)>)> = vec![
        ("asc_cdl", vec![]),
        ("channel_mix", vec![]),
        ("vignette", vec![("amount", ParamValue::Float(0.0))]),
        ("corner_pin", vec![]),
        ("spherize", vec![]),
        ("quick_glitch", vec![("amount", ParamValue::Float(0.0)), ("channel", ParamValue::Float(0.0))]),
        ("turbulent_displace", vec![("amount", ParamValue::Float(0.0))]),
        ("rotate_3d", vec![]),
        ("grow", vec![]),
        ("spin", vec![]),
        ("alpha_adjust", vec![]),
        ("rounded_crop", vec![("radius", ParamValue::Float(0.0))]),
        ("block_dissolve", vec![]),
        ("duotone", vec![("blend", ParamValue::Float(100.0))]),
        ("gradient_map", vec![("blend", ParamValue::Float(100.0))]),
        ("gradient_wipe_legacy", vec![]),
        ("linear_wipe_legacy", vec![]),
        ("channel_blur", vec![]),
        ("bokeh_blur", vec![("amount", ParamValue::Float(0.0))]),
        ("reduce_interlace_flicker", vec![]),
        ("skin_smoothing", vec![("amount", ParamValue::Float(0.0))]),
        ("skin_smoothing", vec![("texture", ParamValue::Float(100.0))]),
        ("skin_smoothing", vec![("radius", ParamValue::Float(0.0))]),
        ("low_light", vec![("amount", ParamValue::Float(0.0))]),
        ("auto_color", vec![("blend", ParamValue::Float(100.0))]),
        ("auto_contrast", vec![("blend", ParamValue::Float(100.0))]),
        ("auto_levels", vec![("blend", ParamValue::Float(100.0))]),
        ("vr_blur", vec![]),
        ("vr_sharpen", vec![]),
        ("vr_denoise", vec![]),
        ("vr_digital_glitch", vec![]),
        ("vr_chromatic_aberrations", vec![]),
        ("vr_rotate_sphere", vec![]),
        ("vr_projection", vec![]),
        ("rgb_split", vec![("amount", ParamValue::Float(0.0))]),
        ("color_replace", vec![("target", ParamValue::Color([0.0, 0.0, 0.0, 1.0])), ("similarity", ParamValue::Float(0.0))]),
        ("clone", vec![("columns", ParamValue::Float(1.0))]),
        ("auto_align", vec![("horizontal", ParamValue::Choice(0)), ("vertical", ParamValue::Choice(0))]),
        ("auto_align", vec![]),
        ("magnify", vec![("magnification", ParamValue::Float(100.0))]),
        ("stroke", vec![("width", ParamValue::Float(0.0))]),
        ("long_shadow", vec![("length", ParamValue::Float(0.0))]),
        ("roughen_edges", vec![("border", ParamValue::Float(0.0))]),
        ("posterize_time", vec![]),
        ("echo", vec![]),
        ("starburst", vec![("intensity", ParamValue::Float(0.0))]),
        ("diffraction", vec![("length", ParamValue::Float(0.0))]),
        ("light_trails", vec![]),
        ("hue_drift", vec![("spread", ParamValue::Float(0.0))]),
        ("slit_scan", vec![]),
        ("temporal_denoise", vec![]),
        ("film_gate", vec![("weave", ParamValue::Float(0.0)), ("weave_rotation", ParamValue::Float(0.0)), ("flicker", ParamValue::Float(0.0))]),
        ("bit_crush", vec![("bits", ParamValue::Float(16.0))]),
        ("block_glitch", vec![("count", ParamValue::Float(0.0))]),
        ("databend", vec![("shift", ParamValue::Float(0.0)), ("color", ParamValue::Float(0.0))]),
        ("vhs", ["bleed", "wobble", "snow", "tracking", "head", "scanlines"].iter().map(|k| (*k, ParamValue::Float(0.0))).collect()),
        ("vertical_sync_roll", vec![("speed", ParamValue::Float(0.0)), ("bar", ParamValue::Float(0.0)), ("tear", ParamValue::Float(0.0))]),
        ("tv_reception", ["ghost", "snow", "interference"].iter().map(|k| (*k, ParamValue::Float(0.0))).collect()),
        (
            "old_tv",
            vec![
                ("vignette", ParamValue::Float(0.0)),
                ("noise", ParamValue::Float(0.0)),
                ("flicker", ParamValue::Float(0.0)),
                ("saturation", ParamValue::Float(100.0)),
            ],
        ),
        ("scan_line_jitter", vec![("amount", ParamValue::Float(0.0))]),
        ("tile_jitter", vec![("amount", ParamValue::Float(0.0))]),
        ("screen_jump", vec![("amount", ParamValue::Float(0.0))]),
        ("wave_jitter", vec![("amplitude", ParamValue::Float(0.0)), ("split", ParamValue::Float(0.0))]),
        ("line_block", vec![("amount", ParamValue::Float(0.0))]),
        ("analog_noise", vec![("amount", ParamValue::Float(0.0)), ("flicker", ParamValue::Float(0.0))]),
        ("digital_stripe", vec![("density", ParamValue::Float(0.0))]),
        ("warp_stabilizer", vec![]),
        ("track_matte", vec![]),
        ("noise", vec![]),
        ("noise_legacy", vec![]),
        ("gaussian_blur_legacy", vec![]),
        ("directional_blur_legacy", vec![]),
        ("video_limiter", vec![("compression", ParamValue::Choice(0))]),
        ("cineon_converter", vec![("conversion", ParamValue::Choice(2)), ("black10", ParamValue::Float(95.0)), ("white10", ParamValue::Float(685.0))]),
        ("light_leaks", vec![("intensity", ParamValue::Float(0.0))]),
        ("lens_flare", vec![("brightness", ParamValue::Float(0.0))]),
        ("simple_text", vec![("text", ParamValue::Text(String::new()))]),
    ];
    for (id, params) in cases {
        let mut e = inst(id);
        for (k, v) in params {
            set(&mut e, k, v);
        }
        let o = run(id, &e, &img, &cx());
        let d = max_diff(&o, &img);
        // in-range values pass the limiter's knee untouched; Cineon log→log at the default points
        assert!(d < 2e-3, "{id} not identity: max diff {d}");
    }
}

fn enc_px(img: &Image, x: usize, y: usize) -> [f32; 4] {
    let p = img.get(x, y);
    let c = enc(Image::unpremul(p));
    [c[0], c[1], c[2], p[3]]
}
fn solid(w: usize, h: usize, c: [f32; 3]) -> Image {
    let l = dec(c);
    Image::filled(w, h, [l[0], l[1], l[2], 1.0])
}
fn close(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn asc_cdl_known_values() {
    // slope 2, offset 0.1, power 2 on 0.2 → (0.5)² = 0.25; saturation 0 → luma
    let out = color::cdl([0.2, 0.2, 0.2], [2.0; 3], [0.1; 3], [2.0; 3], 1.0);
    assert!(out.iter().all(|v| close(*v, 0.25, 1e-6)), "{out:?}");
    let grey = color::cdl([1.0, 0.0, 0.0], [1.0; 3], [0.0; 3], [1.0; 3], 0.0);
    assert!(grey.iter().all(|v| close(*v, 0.2126, 1e-5)), "{grey:?}");
    let mut e = inst("asc_cdl");
    setf(&mut e, "r_slope", 2.0);
    let o = run("asc_cdl", &e, &solid(4, 4, [0.25, 0.25, 0.25]), &cx());
    let p = enc_px(&o, 1, 1);
    assert!(close(p[0], 0.5, 2e-3) && close(p[1], 0.25, 2e-3), "{p:?}");
}

#[test]
fn channel_mix_swaps_channels() {
    let mut e = inst("channel_mix");
    for (k, v) in [("rr", 0.0), ("rb", 100.0), ("bb", 0.0), ("br", 100.0)] {
        setf(&mut e, k, v);
    }
    let o = run("channel_mix", &e, &solid(4, 4, [0.8, 0.4, 0.1]), &cx());
    let p = enc_px(&o, 0, 0);
    assert!(close(p[0], 0.1, 2e-3) && close(p[1], 0.4, 2e-3) && close(p[2], 0.8, 2e-3), "{p:?}");
}

#[test]
fn video_limiter_clips_super_whites() {
    let img = Image::filled(4, 4, [3.0, 3.0, 3.0, 1.0]);
    let o = run("video_limiter", &inst("video_limiter"), &img, &cx());
    let p = o.get(0, 0);
    assert!(p[0] <= 1.0 + 1e-4 && p[0] > 0.9, "{p:?}");
    // 105 IRE allows a little more
    let mut e = inst("video_limiter");
    set(&mut e, "clip_level", ParamValue::Choice(5));
    set(&mut e, "compression", ParamValue::Choice(0));
    let o = run("video_limiter", &e, &img, &cx());
    assert!(o.get(0, 0)[0] > 1.0, "{:?}", o.get(0, 0));
    // gamut warning paints the clipped pixels
    let mut e = inst("video_limiter");
    set(&mut e, "gamut_warning", ParamValue::Bool(true));
    let o = run("video_limiter", &e, &img, &cx());
    let p = o.get(0, 0);
    assert!(p[0] > 0.9 && p[1] < 0.01, "{p:?}");
    // the limiter keeps legal R′G′B′ and the luma knee
    let v = color::limit([1.2, 0.2, -0.1], 1.0, 0.0, 2);
    assert!(v.iter().all(|c| *c >= 0.0 && *c <= 1.0), "{v:?}");
}

#[test]
fn vignette_darkens_corners_only() {
    let img = solid(64, 36, [0.6, 0.6, 0.6]);
    let o = run("vignette", &inst("vignette"), &img, &cx());
    assert!(enc_px(&o, 0, 0)[0] < 0.45, "corner {:?}", enc_px(&o, 0, 0));
    assert!(close(enc_px(&o, 32, 18)[0], 0.6, 2e-3), "centre {:?}", enc_px(&o, 32, 18));
}

#[test]
fn corner_pin_maps_corners() {
    let img = picture(40, 30);
    let mut e = inst("corner_pin");
    // shrink the right half to the middle: UR (40,0)→(20,0), LR (40,30)→(20,30)
    set(&mut e, "upper_left", ParamValue::Vec2(Vec2::new(0.0, 0.0)));
    set(&mut e, "lower_left", ParamValue::Vec2(Vec2::new(0.0, 30.0)));
    set(&mut e, "upper_right", ParamValue::Vec2(Vec2::new(20.0, 0.0)));
    set(&mut e, "lower_right", ParamValue::Vec2(Vec2::new(20.0, 30.0)));
    let o = run("corner_pin", &e, &img, &cx());
    assert_eq!(o.get(30, 15)[3], 0.0, "outside the pinned quad is clear");
    // output x maps to source 2x
    let a = o.get(5, 10);
    let b = img.sample_bilinear(11.0, 10.5);
    for k in 0..4 {
        assert!(close(a[k], b[k], 1e-3), "{a:?} {b:?}");
    }
    // the homography helpers invert exactly
    let q = [Vec2::new(3.0, 1.0), Vec2::new(30.0, 5.0), Vec2::new(28.0, 25.0), Vec2::new(1.0, 20.0)];
    let h = distort::square_to_quad(q);
    for (i, (u, v)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].iter().enumerate() {
        let (x, y) = distort::h_apply(&h, *u, *v).unwrap();
        assert!((x - q[i].x).abs() < 1e-9 && (y - q[i].y).abs() < 1e-9);
    }
}

#[test]
fn magnify_and_spherize_enlarge_the_centre() {
    let img = picture(60, 60);
    let o = run("magnify", &inst("magnify"), &img, &cx());
    // 200 %: the pixel 10 px right of centre shows the source 5 px right of centre
    let a = o.get(40, 30);
    let b = img.sample_bilinear(35.25, 30.5);
    for k in 0..3 {
        assert!(close(a[k], b[k], 0.02), "{a:?} {b:?}");
    }
    let mut e = inst("spherize");
    setf(&mut e, "radius", 25.0);
    let o = run("spherize", &e, &img, &cx());
    assert!(max_diff(&o, &img) > 0.01);
    // outside the radius nothing moves
    assert_eq!(o.get(1, 1), img.get(1, 1));
}

#[test]
fn turbulent_displace_moves_pixels_and_pins_edges() {
    let img = picture(48, 48);
    let o = run("turbulent_displace", &inst("turbulent_displace"), &img, &cx());
    assert!(max_diff(&o, &img) > 0.01);
    // Pin All: the corners stay
    for (x, y) in [(0, 0), (47, 0), (0, 47), (47, 47)] {
        let (a, b) = (o.get(x, y), img.get(x, y));
        assert!((0..4).all(|k| close(a[k], b[k], 0.03)), "{x},{y}: {a:?} {b:?}");
    }
    // evolution changes the pattern; seed too
    let mut e = inst("turbulent_displace");
    setf(&mut e, "evolution", 90.0);
    assert!(max_diff(&run("t", &e, &img, &cx()), &o) > 1e-3);
}

#[test]
fn rotate_3d_z_matches_a_2d_rotation() {
    let img = picture(41, 41);
    let mut e = inst("rotate_3d");
    setf(&mut e, "rot_z", 90.0);
    let o = run("rotate_3d", &e, &img, &cx());
    // rotating 90° clockwise about the centre: output (x,y) samples source (y, 41−x)
    let a = o.get(30, 10);
    let b = img.sample_bilinear(10.5, 41.0 - 30.5);
    for k in 0..3 {
        assert!(close(a[k], b[k], 0.02), "{a:?} {b:?}");
    }
    // a Y rotation past 90° shows the back face; Hide Back Face clears it
    setf(&mut e, "rot_z", 0.0);
    setf(&mut e, "rot_y", 180.0);
    set(&mut e, "hide_back", ParamValue::Bool(true));
    assert!(run("r", &e, &img, &cx()).px.iter().all(|v| *v == 0.0));
}

#[test]
fn track_matte_uses_the_other_tracks_alpha_and_luma() {
    struct Env(Image);
    impl FxEnv for Env {
        fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
            None
        }
        fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
            None
        }
        fn track(&self, i: usize) -> Option<Image> {
            (i == 1).then(|| self.0.clone())
        }
        fn layer_to_output(&self) -> Affine {
            Affine::IDENTITY
        }
        fn clip_seconds(&self) -> f64 {
            1.0
        }
        fn clip_offset(&self) -> f64 {
            0.0
        }
        fn frame_rate(&self) -> f64 {
            24.0
        }
        fn media_timecode(&self) -> String {
            String::new()
        }
        fn file_name(&self) -> String {
            String::new()
        }
        fn sequence_name(&self) -> String {
            String::new()
        }
        fn sequence_size(&self) -> (u32, u32) {
            (8, 4)
        }
        fn source_size(&self) -> (u32, u32) {
            (8, 4)
        }
        fn clip_key(&self) -> u64 {
            1
        }
    }
    // matte: left half opaque white, right half transparent
    let mut matte = Image::new(8, 4);
    for y in 0..4 {
        for x in 0..4 {
            matte.px[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let env = Env(matte);
    let c = FxCtx { env: Some(&env), ..cx() };
    let img = solid(8, 4, [0.5, 0.5, 0.5]);
    let mut e = inst("track_matte");
    set(&mut e, "matte", ParamValue::Choice(2));
    let o = run("track_matte", &e, &img, &c);
    assert!(close(o.get(1, 1)[3], 1.0, 1e-4) && close(o.get(6, 1)[3], 0.0, 1e-4));
    set(&mut e, "reverse", ParamValue::Bool(true));
    let o = run("track_matte", &e, &img, &c);
    assert!(close(o.get(1, 1)[3], 0.0, 1e-4) && close(o.get(6, 1)[3], 1.0, 1e-4));
    set(&mut e, "reverse", ParamValue::Bool(false));
    set(&mut e, "composite", ParamValue::Choice(1));
    let o = run("track_matte", &e, &img, &c);
    assert!(close(o.get(1, 1)[3], 1.0, 1e-3) && close(o.get(6, 1)[3], 0.0, 1e-4));
}

#[test]
fn background_blur_keeps_the_matte_sharp_and_blurs_the_rest() {
    struct Env(Image);
    impl FxEnv for Env {
        fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
            None
        }
        fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
            None
        }
        fn track(&self, i: usize) -> Option<Image> {
            (i == 0).then(|| self.0.clone())
        }
        fn layer_to_output(&self) -> Affine {
            Affine::IDENTITY
        }
        fn clip_seconds(&self) -> f64 {
            1.0
        }
        fn clip_offset(&self) -> f64 {
            0.0
        }
        fn frame_rate(&self) -> f64 {
            24.0
        }
        fn media_timecode(&self) -> String {
            String::new()
        }
        fn file_name(&self) -> String {
            String::new()
        }
        fn sequence_name(&self) -> String {
            String::new()
        }
        fn sequence_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn source_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn clip_key(&self) -> u64 {
            1
        }
    }
    // foreground matte: the left half is opaque, the right half transparent
    let mut matte = Image::new(64, 64);
    for y in 0..64 {
        for x in 0..32 {
            matte.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let env = Env(matte);
    let c = FxCtx { env: Some(&env), ..cx() };
    let pic = picture(64, 64);
    let mut e = inst("background_blur");
    set(&mut e, "layer", ParamValue::Choice(1));
    setf(&mut e, "max", 24.0);
    setf(&mut e, "feather", 0.0);
    let o = run("background_blur", &e, &pic, &c);
    // deep inside the foreground: untouched; deep inside the background: blurred
    let (fg, bg) = (o.get(8, 32), o.get(56, 32));
    assert!((0..4).all(|k| close(fg[k], pic.get(8, 32)[k], 1e-4)), "foreground changed {fg:?}");
    assert!((0..4).any(|k| !close(bg[k], pic.get(56, 32)[k], 1e-3)), "background not blurred {bg:?}");
    // Invert Matte swaps the roles
    set(&mut e, "invert", ParamValue::Bool(true));
    let o = run("background_blur", &e, &pic, &c);
    assert!((0..4).all(|k| close(o.get(56, 32)[k], pic.get(56, 32)[k], 1e-4)));
    assert!((0..4).any(|k| !close(o.get(8, 32)[k], pic.get(8, 32)[k], 1e-3)));
    // no matte layer chosen: the picture is all foreground
    set(&mut e, "layer", ParamValue::Choice(0));
    assert!(max_diff(&run("background_blur", &e, &pic, &c), &pic) == 0.0);
    // hostile input: a zero-sized matte plane must not panic
    let tiny = Env(Image::new(1, 1));
    let c2 = FxCtx { env: Some(&tiny), ..cx() };
    set(&mut e, "layer", ParamValue::Choice(1));
    let _ = run("background_blur", &e, &pic, &c2);
}

#[test]
fn background_replace_puts_the_other_track_behind_the_matte() {
    struct Env(Vec<Image>);
    impl FxEnv for Env {
        fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
            None
        }
        fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
            None
        }
        fn track(&self, i: usize) -> Option<Image> {
            self.0.get(i).cloned()
        }
        fn layer_to_output(&self) -> Affine {
            Affine::IDENTITY
        }
        fn clip_seconds(&self) -> f64 {
            1.0
        }
        fn clip_offset(&self) -> f64 {
            0.0
        }
        fn frame_rate(&self) -> f64 {
            24.0
        }
        fn media_timecode(&self) -> String {
            String::new()
        }
        fn file_name(&self) -> String {
            String::new()
        }
        fn sequence_name(&self) -> String {
            String::new()
        }
        fn sequence_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn source_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn clip_key(&self) -> u64 {
            1
        }
    }
    // track 1: foreground matte (left half opaque); track 2: a flat green replacement
    let mut matte = Image::new(64, 64);
    for y in 0..64 {
        for x in 0..32 {
            matte.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let green = solid(64, 64, [0.0, 1.0, 0.0]);
    let env = Env(vec![matte, green.clone()]);
    let c = FxCtx { env: Some(&env), ..cx() };
    let pic = picture(64, 64);
    let mut e = inst("background_replace");
    set(&mut e, "layer", ParamValue::Choice(1));
    set(&mut e, "replacement", ParamValue::Choice(2));
    setf(&mut e, "feather", 0.0);
    let o = run("background_replace", &e, &pic, &c);
    assert!((0..4).all(|k| close(o.get(8, 32)[k], pic.get(8, 32)[k], 1e-4)), "foreground changed");
    assert!((0..4).all(|k| close(o.get(56, 32)[k], green.get(56, 32)[k], 1e-4)), "background not replaced {:?}", o.get(56, 32));
    // Invert Matte swaps the roles
    set(&mut e, "invert", ParamValue::Bool(true));
    let o = run("background_replace", &e, &pic, &c);
    assert!((0..4).all(|k| close(o.get(56, 32)[k], pic.get(56, 32)[k], 1e-4)));
    assert!((0..4).all(|k| close(o.get(8, 32)[k], green.get(8, 32)[k], 1e-4)));
    // a missing matte or replacement track leaves the picture alone
    set(&mut e, "replacement", ParamValue::Choice(0));
    assert!(max_diff(&run("background_replace", &e, &pic, &c), &pic) == 0.0);
    set(&mut e, "replacement", ParamValue::Choice(5));
    assert!(max_diff(&run("background_replace", &e, &pic, &c), &pic) == 0.0);
    // hostile input: a 1x1 matte and a 1x1 replacement plane must not panic
    let tiny = Env(vec![Image::new(1, 1), Image::new(1, 1)]);
    let c2 = FxCtx { env: Some(&tiny), ..cx() };
    set(&mut e, "replacement", ParamValue::Choice(2));
    let _ = run("background_replace", &e, &pic, &c2);
}

#[test]
fn light_wrap_tints_only_the_foreground_rim_with_the_background() {
    struct Env(Vec<Image>);
    impl FxEnv for Env {
        fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
            None
        }
        fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
            None
        }
        fn track(&self, i: usize) -> Option<Image> {
            self.0.get(i).cloned()
        }
        fn layer_to_output(&self) -> Affine {
            Affine::IDENTITY
        }
        fn clip_seconds(&self) -> f64 {
            1.0
        }
        fn clip_offset(&self) -> f64 {
            0.0
        }
        fn frame_rate(&self) -> f64 {
            24.0
        }
        fn media_timecode(&self) -> String {
            String::new()
        }
        fn file_name(&self) -> String {
            String::new()
        }
        fn sequence_name(&self) -> String {
            String::new()
        }
        fn sequence_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn source_size(&self) -> (u32, u32) {
            (64, 64)
        }
        fn clip_key(&self) -> u64 {
            1
        }
    }
    // foreground matte: the left half; replacement: flat green
    let mut matte = Image::new(64, 64);
    for y in 0..64 {
        for x in 0..32 {
            matte.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let env = Env(vec![matte, solid(64, 64, [0.0, 1.0, 0.0])]);
    let c = FxCtx { env: Some(&env), ..cx() };
    let pic = solid(64, 64, [0.5, 0.5, 0.5]);
    let mut e = inst("light_wrap");
    set(&mut e, "layer", ParamValue::Choice(1));
    set(&mut e, "replacement", ParamValue::Choice(2));
    setf(&mut e, "width", 6.0);
    setf(&mut e, "feather", 0.0);
    let o = run("light_wrap", &e, &pic, &c);
    // at the rim (x = 30) green is added, deep inside (x = 4) nothing changes, red/blue never change
    assert!(o.get(30, 32)[1] > pic.get(30, 32)[1] + 1e-3, "rim not wrapped {:?}", o.get(30, 32));
    assert!((0..4).all(|k| close(o.get(4, 32)[k], pic.get(4, 32)[k], 1e-3)), "interior changed {:?}", o.get(4, 32));
    assert!(close(o.get(30, 32)[0], pic.get(30, 32)[0], 1e-6) && close(o.get(30, 32)[3], 1.0, 1e-6));
    // intensity 0 and a missing replacement track leave the picture alone
    setf(&mut e, "intensity", 0.0);
    assert!(max_diff(&run("light_wrap", &e, &pic, &c), &pic) == 0.0);
    setf(&mut e, "intensity", 60.0);
    set(&mut e, "replacement", ParamValue::Choice(0));
    assert!(max_diff(&run("light_wrap", &e, &pic, &c), &pic) == 0.0);
    // hostile input: 1x1 planes must not panic
    let tiny = Env(vec![Image::new(1, 1), Image::new(1, 1)]);
    let c2 = FxCtx { env: Some(&tiny), ..cx() };
    set(&mut e, "replacement", ParamValue::Choice(2));
    let _ = run("light_wrap", &e, &pic, &c2);
}

#[test]
fn keyers_known_values() {
    // Ultra Key: pure green screen → transparent, grey foreground → opaque
    let mut img = solid(8, 2, [0.0, 0.8, 0.2]);
    let grey = dec([0.5, 0.45, 0.42]);
    for x in 4..8 {
        for y in 0..2 {
            img.px[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4].copy_from_slice(&[grey[0], grey[1], grey[2], 1.0]);
        }
    }
    let o = run("ultra_key", &inst("ultra_key"), &img, &cx());
    assert!(o.get(1, 0)[3] < 0.05, "screen {:?}", o.get(1, 0));
    assert!(o.get(6, 0)[3] > 0.95, "fg {:?}", o.get(6, 0));
    let mut e = inst("ultra_key");
    set(&mut e, "output", ParamValue::Choice(1));
    let m = run("ultra_key", &e, &img, &cx());
    assert!(m.get(1, 0)[0] < 0.05 && m.get(6, 0)[0] > 0.9 && m.get(1, 0)[3] == 1.0);
    let mut aggressive = inst("ultra_key");
    set(&mut aggressive, "setting", ParamValue::Choice(2));
    let ag = run("ultra_key", &aggressive, &img, &cx());
    let def = run("ultra_key", &inst("ultra_key"), &img, &cx());
    let delta = (0..img.w * img.h).map(|i| (ag.px[i * 4 + 3] - def.px[i * 4 + 3]).abs()).fold(0.0f32, f32::max);
    assert!(delta > 1e-4, "Aggressive Setting left the Default matte unchanged");
    // Alpha Adjust: invert and opacity
    let mut a = Image::filled(2, 2, [0.1, 0.1, 0.1, 0.25]);
    let mut e = inst("alpha_adjust");
    set(&mut e, "invert", ParamValue::Bool(true));
    setf(&mut e, "opacity", 50.0);
    crate::effects::apply(&mut a, &e, &cx());
    assert!(close(a.get(0, 0)[3], 0.375, 1e-5), "{:?}", a.get(0, 0));
    // Logo Cutout: the white background goes, a black logo stays black and opaque
    let mut img = solid(4, 1, [1.0, 1.0, 1.0]);
    img.px[0..4].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
    let o = run("logo_cutout", &inst("logo_cutout"), &img, &cx());
    assert_eq!(o.get(2, 0)[3], 0.0);
    assert!(close(o.get(0, 0)[3], 1.0, 1e-4) && o.get(0, 0)[0] < 1e-4);
    // 50 % grey over white un-multiplies to black at alpha 0.5
    let mut e = inst("logo_cutout");
    setf(&mut e, "threshold", 0.0);
    setf(&mut e, "softness", 100.0);
    let o = run("logo_cutout", &e, &solid(1, 1, [0.5, 0.5, 0.5]), &cx());
    let p = o.get(0, 0);
    assert!(close(p[3], 0.5, 1e-3) && p[0] < 1e-3, "{p:?}");
}

#[test]
fn colour_replace_and_cineon() {
    let o = run("color_replace", &inst("color_replace"), &solid(2, 2, [1.0, 0.0, 0.0]), &cx());
    let p = enc_px(&o, 0, 0);
    assert!(p[2] > 0.9 && p[0] < 0.1, "{p:?}");
    // Cineon: code 685 → white, 95 → black; log→lin→log round trip
    let (b, w) = (95.0, 685.0);
    assert!(close(color::cineon_value(685.0 / 1023.0, 0, b, w, 0.0, 1.0, 1.7, 0.0), 1.0, 1e-4));
    assert!(close(color::cineon_value(95.0 / 1023.0, 0, b, w, 0.0, 1.0, 1.7, 0.0), 0.0, 1e-4));
    for v in [0.2f32, 0.4, 0.6] {
        let l = color::cineon_value(v, 0, b, w, 0.0, 1.0, 1.7, 0.0);
        let back = color::cineon_value(l, 1, b, w, 0.0, 1.0, 1.7, 0.0);
        assert!(close(back, v, 2e-3), "{v} → {l} → {back}");
    }
}

#[test]
fn lights_add_light_around_highlights() {
    let mut img = solid(48, 48, [0.05, 0.05, 0.05]);
    for y in 22..26 {
        for x in 22..26 {
            img.px[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let total = |i: &Image| i.px.as_chunks::<4>().0.iter().map(|p| p[0] as f64).sum::<f64>();
    for id in ["echo_glow", "glint", "wonder_glow", "volumetric_rays", "edge_glow"] {
        let o = run(id, &inst(id), &img, &cx());
        let added = total(&o) - total(&img);
        assert!(added > 0.5, "{id}: added only {added}");
        assert!(o.get(2, 2)[0] < 0.2, "{id}: lit the far corner {:?}", o.get(2, 2));
    }
    // Glint with 4 rays at 0°: light along the horizontal, not the diagonal
    let mut e = inst("glint");
    setf(&mut e, "rotation", 0.0);
    let o = run("glint", &e, &img, &cx());
    assert!(o.get(38, 24)[0] > o.get(34, 34)[0], "{:?} {:?}", o.get(38, 24), o.get(34, 34));
    // RGB Split: red sampled from the left
    let mut s = Image::new(9, 1);
    s.px[4 * 4..4 * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    let mut e = inst("rgb_split");
    setf(&mut e, "amount", 2.0);
    let o = run("rgb_split", &e, &s, &cx());
    assert!(close(o.get(6, 0)[0], 1.0, 1e-4) && close(o.get(2, 0)[2], 1.0, 1e-4) && close(o.get(4, 0)[1], 1.0, 1e-4));
}

#[test]
fn long_shadow_and_stroke_geometry() {
    // a 4×4 opaque square at (4,4) on a transparent 24×24 layer
    let mut img = Image::new(24, 24);
    for y in 4..8 {
        for x in 4..8 {
            img.px[(y * 24 + x) * 4..(y * 24 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let mut e = inst("long_shadow");
    setf(&mut e, "angle", 90.0); // to the right
    setf(&mut e, "length", 10.0);
    set(&mut e, "fade", ParamValue::Bool(false));
    setf(&mut e, "opacity", 100.0);
    let o = run("long_shadow", &e, &img, &cx());
    assert!(o.get(14, 5)[3] > 0.8, "shadow to the right {:?}", o.get(14, 5));
    assert!(o.get(20, 5)[3] < 0.2, "ends after Length {:?}", o.get(20, 5));
    assert!(o.get(5, 14)[3] < 0.05, "not below {:?}", o.get(5, 14));
    // Stroke outside 2 px
    let mut e = inst("stroke");
    setf(&mut e, "width", 2.0);
    set(&mut e, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    let o = run("stroke", &e, &img, &cx());
    assert!(o.get(9, 5)[0] > 0.9 && o.get(9, 5)[1] < 0.05, "stroke {:?}", o.get(9, 5));
    assert!(o.get(12, 5)[3] < 0.01, "beyond the stroke {:?}", o.get(12, 5));
    assert_eq!(o.get(5, 5), [1.0, 1.0, 1.0, 1.0], "inside untouched");
    // exact distance transform
    let mut inside = vec![false; 7 * 5];
    inside[2 * 7 + 3] = true;
    let d = stylize::distance_to(&inside, 7, 5);
    assert!(close(d[2 * 7 + 3], 0.0, 1e-6) && close(d[0], (9.0f32 + 4.0).sqrt(), 1e-5));
}

#[test]
fn generators_known_values() {
    let img = solid(40, 20, [0.5, 0.5, 0.5]);
    // Gradient: black at the top centre, white at the bottom centre
    let mut e = inst("gradient");
    set(&mut e, "start", ParamValue::Vec2(Vec2::new(20.0, 0.0)));
    set(&mut e, "end", ParamValue::Vec2(Vec2::new(20.0, 20.0)));
    let o = run("gradient", &e, &img, &cx());
    assert!(enc_px(&o, 20, 0)[0] < 0.05 && enc_px(&o, 20, 19)[0] > 0.95 && close(enc_px(&o, 20, 10)[0], 0.525, 0.03));
    // Checkerboard: alternating cells
    let mut e = inst("checkerboard");
    setf(&mut e, "width", 10.0);
    set(&mut e, "anchor", ParamValue::Vec2(Vec2::new(0.0, 0.0)));
    let o = run("checkerboard", &e, &img, &cx());
    assert!(o.get(5, 5)[3] < 0.01 && o.get(15, 5)[3] > 0.99 && o.get(15, 15)[3] < 0.01);
    // Ellipse ring: on the ring opaque, at the centre clear
    let mut e = inst("ellipse");
    setf(&mut e, "width", 16.0);
    setf(&mut e, "height", 16.0);
    setf(&mut e, "thickness", 2.0);
    let o = run("ellipse", &e, &img, &cx());
    assert!(o.get(28, 10)[3] > 0.8 && o.get(20, 10)[3] < 0.01, "{:?} {:?}", o.get(28, 10), o.get(20, 10));
    // Cell Pattern is opaque grey in 0..1
    let o = run("cell_pattern", &inst("cell_pattern"), &img, &cx());
    assert!(o.px.as_chunks::<4>().0.iter().all(|p| p[3] == 1.0 && p[0] >= 0.0 && p[0] <= 1.0 && p[0] == p[1]));
    // Lightning: deterministic per seed, different across seeds and strikes
    let a = run("lightning", &inst("lightning"), &img, &cx());
    let mut e = inst("lightning");
    setf(&mut e, "seed", 5.0);
    assert!(max_diff(&a, &run("lightning", &e, &img, &cx())) > 0.01);
    let later = FxCtx { seconds: 2.0, ..cx() };
    assert!(max_diff(&a, &run("lightning", &inst("lightning"), &img, &later)) > 0.01);
}

#[test]
fn paint_bucket_fills_the_connected_region() {
    // left half red, right half blue; fill at the left
    let mut img = solid(10, 4, [1.0, 0.0, 0.0]);
    let blue = dec([0.0, 0.0, 1.0]);
    for y in 0..4 {
        for x in 5..10 {
            img.px[(y * 10 + x) * 4..(y * 10 + x) * 4 + 4].copy_from_slice(&[blue[0], blue[1], blue[2], 1.0]);
        }
    }
    let mut e = inst("paint_bucket");
    set(&mut e, "point", ParamValue::Vec2(Vec2::new(1.0, 1.0)));
    set(&mut e, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    let o = run("paint_bucket", &e, &img, &cx());
    assert!(enc_px(&o, 1, 1)[1] > 0.95 && enc_px(&o, 1, 1)[0] < 0.05);
    assert!(enc_px(&o, 8, 1)[2] > 0.95 && enc_px(&o, 8, 1)[1] < 0.05);
}

#[test]
fn write_on_follows_the_animated_brush() {
    use cfa4_project::{Interpolation, Keyframe};
    let img = solid(40, 20, [0.0, 0.0, 0.0]);
    let mut e = inst("write_on");
    let p = e.params.get_mut("brush").unwrap();
    p.keyframes = vec![
        Keyframe {
            time: Tick::ZERO,
            value: ParamValue::Vec2(Vec2::new(5.0, 10.0)),
            interp: Interpolation::Linear,
            out_influence: 1.0 / 3.0,
            in_influence: 1.0 / 3.0,
        },
        Keyframe {
            time: Tick::from_seconds_f64(1.0),
            value: ParamValue::Vec2(Vec2::new(35.0, 10.0)),
            interp: Interpolation::Linear,
            out_influence: 1.0 / 3.0,
            in_influence: 1.0 / 3.0,
        },
    ];
    // half way: painted from x=5 to x=20, not beyond
    let c = FxCtx { t: Tick::from_seconds_f64(0.5), seconds: 0.5, ..cx() };
    let o = run("write_on", &e, &img, &c);
    assert!(enc_px(&o, 12, 10)[0] > 0.9, "{:?}", enc_px(&o, 12, 10));
    assert!(enc_px(&o, 30, 10)[0] < 0.05, "{:?}", enc_px(&o, 30, 10));
}

#[test]
fn transform_presets_animate_over_the_clip() {
    struct Env;
    impl FxEnv for Env {
        fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
            None
        }
        fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
            None
        }
        fn track(&self, _: usize) -> Option<Image> {
            None
        }
        fn layer_to_output(&self) -> Affine {
            Affine::IDENTITY
        }
        fn clip_seconds(&self) -> f64 {
            2.0
        }
        fn clip_offset(&self) -> f64 {
            0.0
        }
        fn frame_rate(&self) -> f64 {
            24.0
        }
        fn media_timecode(&self) -> String {
            "00:00:10:00".into()
        }
        fn sequence_time(&self, display: cfa4_time::TimeDisplay) -> Option<String> {
            let r = cfa4_time::FrameRate::FPS_24;
            Some(cfa4_time::format_time(r.tick_of(40), r, false, display, 48_000))
        }
        fn media_time(&self, display: cfa4_time::TimeDisplay) -> Option<String> {
            let r = cfa4_time::FrameRate::FPS_24;
            Some(cfa4_time::format_time(r.tick_of(240), r, false, display, 48_000))
        }
        fn file_name(&self) -> String {
            "A001.mov".into()
        }
        fn sequence_name(&self) -> String {
            "Seq".into()
        }
        fn sequence_size(&self) -> (u32, u32) {
            (40, 40)
        }
        fn source_size(&self) -> (u32, u32) {
            (40, 40)
        }
        fn clip_key(&self) -> u64 {
            2
        }
    }
    let env = Env;
    let img = picture(40, 40);
    let end = FxCtx { seconds: 2.0, env: Some(&env), ..cx() };
    // Grow ends at 120 %
    let o = run("grow", &inst("grow"), &img, &end);
    let a = o.get(30, 20);
    let b = img.sample_bilinear(20.0 + 10.5 / 1.2, 20.0 + 0.5 / 1.2);
    assert!((0..3).all(|k| close(a[k], b[k], 0.02)), "{a:?} {b:?}");
    // Spin ends at 360° (identity again); half way it is upside down
    let o = run("spin", &inst("spin"), &img, &end);
    assert!(max_diff(&o, &img) < 0.02);
    let mid = FxCtx { seconds: 1.0, env: Some(&env), ..cx() };
    let o = run("spin", &inst("spin"), &img, &mid);
    let (a, b) = (o.get(10, 10), img.get(29, 29));
    assert!((0..3).all(|k| close(a[k], b[k], 0.03)), "{a:?} {b:?}");
    // Move from (−100, 0) to (0, 0): at the end identity, at the start shifted out
    assert!(max_diff(&run("move", &inst("move"), &img, &end), &img) < 1e-4);
    // burn-in text sources
    let e = inst("metadata_burnin");
    assert_eq!(text::burnin_text(&e, &end), "01:00:00:00");
    let mut e2 = e.clone();
    set(&mut e2, "source", ParamValue::Choice(1));
    assert_eq!(text::burnin_text(&e2, &end), "00:00:10:00");
    set(&mut e2, "source", ParamValue::Choice(3));
    set(&mut e2, "prefix", ParamValue::Text("FILE".into()));
    assert_eq!(text::burnin_text(&e2, &end), "FILE A001.mov");
    set(&mut e2, "source", ParamValue::Choice(4));
    assert_eq!(text::burnin_text(&e2, &mid), "FILE 24");
    // Time Format: the film formats replace the timecode of the timecode sources only
    let mut e3 = e.clone();
    set(&mut e3, "time_format", ParamValue::Choice(1));
    assert_eq!(text::burnin_text(&e3, &end), "2+08");
    set(&mut e3, "time_format", ParamValue::Choice(2));
    assert_eq!(text::burnin_text(&e3, &end), "1+00");
    set(&mut e3, "time_format", ParamValue::Choice(3));
    assert_eq!(text::burnin_text(&e3, &end), "40");
    set(&mut e3, "source", ParamValue::Choice(1));
    assert_eq!(text::burnin_text(&e3, &end), "240");
    set(&mut e3, "source", ParamValue::Choice(2));
    assert_eq!(text::burnin_text(&e3, &end), "clip", "clip name is unaffected");
    // an out-of-range choice (a newer file) clamps instead of panicking
    set(&mut e3, "source", ParamValue::Choice(0));
    set(&mut e3, "time_format", ParamValue::Choice(99));
    assert_eq!(text::burnin_text(&e3, &end), "40");
    // a project from before Time Format has no such parameter: Timecode
    let mut old = e.clone();
    old.params.remove("time_format");
    assert_eq!(text::burnin_text(&old, &end), "01:00:00:00");
}

#[test]
fn transform_shutter_override_blurs_moving_position() {
    let mut e = inst("transform");
    set(&mut e, "shutter_override", ParamValue::Bool(true));
    setf(&mut e, "shutter_angle", 180.0);
    let a = Keyframe::new(Tick::ZERO, ParamValue::Vec2(cfa4_geom::Vec2::new(8.0, 16.0)));
    let mut b = Keyframe::new(Tick::from_seconds_f64(1.0), ParamValue::Vec2(cfa4_geom::Vec2::new(40.0, 16.0)));
    b.interp = Interpolation::Linear;
    e.params.insert("position".into(), Param { value: ParamValue::Vec2(cfa4_geom::Vec2::new(8.0, 16.0)), keyframes: vec![a, b] });
    let img = picture(32, 32);
    let cx = FxCtx { t: Tick::from_seconds_f64(0.5), seconds: 0.5, ..cx() };
    let sharp = {
        let mut off = e.clone();
        set(&mut off, "shutter_override", ParamValue::Bool(false));
        run("transform", &off, &img, &cx)
    };
    let blurred = run("transform", &e, &img, &cx);
    let delta = max_diff(&sharp, &blurred);
    assert!(delta > 1e-3, "shutter override left the Transform picture unchanged ({delta})");
}

#[test]
fn clone_auto_align_and_rounded_crop() {
    let img = picture(40, 20);
    let mut e = inst("clone");
    setf(&mut e, "columns", 2.0);
    let o = run("clone", &e, &img, &cx());
    // two half-size copies side by side, letterboxed vertically
    assert_eq!(o.get(10, 1)[3], 0.0);
    let (a, b) = (o.get(10, 10), o.get(30, 10));
    assert!((0..4).all(|k| close(a[k], b[k], 1e-5)));
    // Auto Align left: content moves to x = 0
    let mut layer = Image::new(20, 10);
    for y in 3..6 {
        for x in 10..14 {
            layer.px[(y * 20 + x) * 4..(y * 20 + x) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }
    let mut e = inst("auto_align");
    set(&mut e, "horizontal", ParamValue::Choice(1));
    set(&mut e, "vertical", ParamValue::Choice(1));
    let o = run("auto_align", &e, &layer, &cx());
    assert_eq!(o.get(0, 0)[3], 1.0);
    assert_eq!(o.get(4, 0)[3], 0.0);
    // Rounded Crop: corners are cut, the centre stays
    let o = run("rounded_crop", &inst("rounded_crop"), &picture(100, 100), &cx());
    assert_eq!(o.get(0, 0)[3], 0.0);
    assert_eq!(o.get(50, 50)[3], 1.0);
}

#[test]
fn vr_rotate_sphere_pans_exactly() {
    let img = picture(64, 32);
    let mut e = inst("vr_rotate_sphere");
    setf(&mut e, "pan", 360.0);
    assert!(max_diff(&run("vr", &e, &img, &cx()), &img) < 1e-4);
    setf(&mut e, "pan", 90.0);
    let o = run("vr", &e, &img, &cx());
    // a quarter turn is a 16-pixel horizontal shift (with wrap)
    let mut moved = 0.0f32;
    for y in 4..28 {
        for x in 0..64 {
            let a = o.get(x, y);
            let b = img.get((x + 64 - 16) % 64, y);
            let c = img.get((x + 16) % 64, y);
            moved = moved.max((0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max).min((0..3).map(|k| (a[k] - c[k]).abs()).fold(0.0, f32::max)));
        }
    }
    assert!(moved < 2e-3, "{moved}");
    // VR Blur is seamless across the ±180° edge
    let mut e = inst("vr_blur");
    setf(&mut e, "blurriness", 8.0);
    let o = run("vr_blur", &e, &img, &cx());
    let seam = |i: &Image| (0..3).map(|k| (i.get(0, 16)[k] - i.get(63, 16)[k]).abs()).fold(0.0, f32::max);
    assert!(seam(&o) < seam(&img) * 0.3, "{} vs {}", seam(&o), seam(&img));
    // Plane to Sphere: the flat picture lands in front (lon 0), nothing behind
    let o = run("vr_plane_to_sphere", &inst("vr_plane_to_sphere"), &img, &cx());
    assert!(o.get(32, 16)[3] > 0.99 && o.get(0, 16)[3] == 0.0);
    // stereoscopic layouts process each half
    let mut e = inst("vr_rotate_sphere");
    setf(&mut e, "pan", 90.0);
    set(&mut e, "frame_layout", ParamValue::Choice(1));
    let o = run("vr", &e, &img, &cx());
    assert_eq!((o.w, o.h), (64, 32));
}

#[test]
fn bokeh_and_focus_blur() {
    let mut img = solid(48, 48, [0.0, 0.0, 0.0]);
    img.px[(24 * 48 + 24) * 4..(24 * 48 + 24) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    let mut e = inst("bokeh_blur");
    setf(&mut e, "amount", 8.0);
    set(&mut e, "shape", ParamValue::Choice(2)); // square
    setf(&mut e, "rotation", 45.0); // axis-aligned, half-side 8/√2
    let o = run("bokeh", &e, &img, &cx());
    // the bright point becomes a square: lit at (+5, +5), dark at (+7, 0) where a disc would be lit
    assert!(o.get(29, 29)[0] > 1e-4 && o.get(31, 24)[0] < 1e-6, "{:?} {:?}", o.get(29, 29), o.get(31, 24));
    set(&mut e, "shape", ParamValue::Choice(0));
    let o = run("bokeh", &e, &img, &cx());
    assert!(o.get(31, 24)[0] > 1e-4);
    // Focus Blur: the focus point stays sharp
    let pic = picture(64, 64);
    let mut e = inst("focus_blur");
    setf(&mut e, "size", 20.0);
    setf(&mut e, "feather", 10.0);
    setf(&mut e, "amount", 20.0);
    let o = run("focus", &e, &pic, &cx());
    assert!(max_diff(&o, &pic) > 0.01);
    let (a, b) = (o.get(32, 32), pic.get(32, 32));
    assert!((0..4).all(|k| close(a[k], b[k], 1e-4)));
}

#[test]
fn rack_focus_moves_the_sharp_area_from_a_to_b() {
    let pic = picture(96, 48);
    let mut e = inst("rack_focus");
    set(&mut e, "focus_a", ParamValue::Vec2(Vec2::new(24.0, 24.0)));
    set(&mut e, "focus_b", ParamValue::Vec2(Vec2::new(72.0, 24.0)));
    setf(&mut e, "size", 16.0);
    setf(&mut e, "feather", 12.0);
    setf(&mut e, "amount", 16.0);
    let same = |o: &Image, x: usize, y: usize| (0..4).all(|k| close(o.get(x, y)[k], pic.get(x, y)[k], 1e-4));
    // Rack 0 %: A sharp, B soft; 100 %: the other way round
    let o = run("rack", &e, &pic, &cx());
    assert!(same(&o, 24, 24) && !same(&o, 72, 24));
    setf(&mut e, "rack", 100.0);
    let o = run("rack", &e, &pic, &cx());
    assert!(!same(&o, 24, 24) && same(&o, 72, 24));
    // halfway both are soft
    setf(&mut e, "rack", 50.0);
    let mid = run("rack", &e, &pic, &cx());
    assert!(!same(&mid, 24, 24) && !same(&mid, 72, 24));
    // hostile values never panic or leave NaN
    for v in [f64::NAN, f64::INFINITY, -1e9, 1e9] {
        setf(&mut e, "rack", v);
        setf(&mut e, "feather", v);
        setf(&mut e, "size", v);
        setf(&mut e, "amount", if v.is_finite() { v.clamp(-1e3, 1e3) } else { v });
        let o = run("rack", &e, &pic, &cx());
        assert!(o.px.iter().all(|c| c.is_finite()), "v={v}");
    }
}

/// Bokeh Blur gathers through a kernel of whole-pixel weights (`bokeh_kernel`). It must give what
/// the mean of the bilinear taps it replaced gave (that gather, kept here), at the image's edges
/// too, for every shape, rotation and radius, and radii larger than the image (3e9: offsets past
/// `i32`, which the kernel keeps within its reach).
#[test]
fn bokeh_kernel_matches_the_bilinear_taps() {
    use super::blur::{KERNEL_REACH, bokeh_kernel};
    let img = picture(37, 23);
    for (sides, rot, rr, rings) in
        [(0u32, 0.0f32, 0.7f32, 1u32), (6, 0.35, 10.0, 10), (3, -1.3, 4.5, 5), (5, 7.0, 6.2, 7), (8, 2.0, 12.0, 12), (4, 0.0, 60.0, 12), (6, 0.3, 3e9, 12)]
    {
        let mut taps: Vec<(f32, f32)> = vec![(0.0, 0.0)];
        for ring in 1..=rings as usize {
            let rad = rr * ring as f32 / rings as f32;
            let n = (ring * 8).max(6);
            for i in 0..n {
                let th = std::f32::consts::TAU * (i as f32 + 0.5 * (ring % 2) as f32) / n as f32;
                let pr = rad * blur::poly_radius(sides, th, rot);
                taps.push((th.cos() * pr, th.sin() * pr));
            }
        }
        let kernel = bokeh_kernel(sides, rot, rr, rings);
        assert!(kernel.len() <= taps.len() * 4);
        assert!(kernel.iter().all(|c| c.0.abs() <= KERNEL_REACH && c.1.abs() <= KERNEL_REACH), "offsets past the reach");
        assert!(close(kernel.iter().map(|c| c.2).sum::<f32>(), 1.0, 1e-5));
        let mut worst = 0f32;
        for y in 0..img.h {
            for x in 0..img.w {
                let mut want = [0f32; 4];
                for &(dx, dy) in &taps {
                    let p = img.sample_bilinear_clamped(x as f32 + 0.5 + dx, y as f32 + 0.5 + dy);
                    for k in 0..4 {
                        want[k] += p[k] / taps.len() as f32;
                    }
                }
                let mut got = [0f32; 4];
                for &(dx, dy, wt) in &kernel {
                    let p = img.get_clamped(x as isize + dx as isize, y as isize + dy as isize);
                    for k in 0..4 {
                        got[k] += p[k] * wt;
                    }
                }
                worst = (0..4).map(|k| (want[k] - got[k]).abs()).fold(worst, f32::max);
            }
        }
        assert!(worst < 2e-5, "{sides} sides, {rot} rad, radius {rr}: off by {worst}");
    }
}

#[test]
fn echo_combines_operators() {
    let a = Image::filled(1, 1, [0.2, 0.4, 0.1, 1.0]);
    let b = Image::filled(1, 1, [0.6, 0.1, 0.3, 1.0]);
    let layers = vec![(a.clone(), 1.0), (b.clone(), 0.5)];
    let add = temporal::combine_echoes(&layers, 0);
    assert!(close(add.get(0, 0)[0], 0.5, 1e-6) && close(add.get(0, 0)[3], 1.0, 1e-6));
    let max = temporal::combine_echoes(&layers, 1);
    assert!(close(max.get(0, 0)[0], 0.3, 1e-6) && close(max.get(0, 0)[1], 0.4, 1e-6));
    let back = temporal::combine_echoes(&layers, 4);
    assert_eq!(back.get(0, 0), a.get(0, 0), "the current frame stays in front");
}

/// A clip environment over a synthetic moving picture (for the analysis effects).
struct ClipEnv {
    w: usize,
    h: usize,
    fps: f64,
    secs: f64,
    now: f64,
    key: u64,
    seq: (u32, u32),
    pic: fn(f64, f64, f64) -> [f32; 3],
}
impl ClipEnv {
    fn render(&self, t: f64, scale: f32) -> Image {
        let (w, h) = (((self.w as f32 * scale).round() as usize).max(1), ((self.h as f32 * scale).round() as usize).max(1));
        let k = self.w as f64 / w as f64;
        let mut img = Image::new(w, h);
        img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let c = (self.pic)((x as f64 + 0.5) * k, (y as f64 + 0.5) * k, t);
                row[x * 4..x * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 1.0]);
            }
        });
        img
    }
}
impl FxEnv for ClipEnv {
    fn frame(&self, dt: f64, _: &EffectInstance) -> Option<Image> {
        Some(self.render(((self.now + dt) * self.fps).round() / self.fps, 1.0))
    }
    fn source_frame(&self, dt: f64, scale: f32) -> Option<Image> {
        Some(self.render(((self.now + dt) * self.fps).round() / self.fps, scale))
    }
    fn track(&self, _: usize) -> Option<Image> {
        None
    }
    fn layer_to_output(&self) -> Affine {
        Affine::IDENTITY
    }
    fn clip_seconds(&self) -> f64 {
        self.secs
    }
    fn clip_offset(&self) -> f64 {
        self.now
    }
    fn frame_rate(&self) -> f64 {
        self.fps
    }
    fn media_timecode(&self) -> String {
        String::new()
    }
    fn file_name(&self) -> String {
        String::new()
    }
    fn sequence_name(&self) -> String {
        String::new()
    }
    fn sequence_size(&self) -> (u32, u32) {
        self.seq
    }
    fn source_size(&self) -> (u32, u32) {
        (self.w as u32, self.h as u32)
    }
    fn clip_key(&self) -> u64 {
        self.key
    }
    fn media_key(&self) -> Option<u64> {
        Some(self.key.rotate_left(7) ^ 0xA11A)
    }
}

fn texture(x: f64, y: f64) -> [f32; 3] {
    let v = 0.5 + 0.45 * fbm(x as f32 / 9.0, y as f32 / 9.0, 0.3, 4.0, 11);
    let l = cfa4_color::srgb_to_linear(v.clamp(0.0, 1.0));
    [l, l, l]
}
/// Camera jitter at time t: a few pixels, changing every frame.
fn jitter(t: f64) -> (f64, f64) {
    let f = (t * 24.0).round() as i64;
    ((hash01(f, 0, 0, 3) as f64 - 0.5) * 8.0, (hash01(f, 1, 0, 3) as f64 - 0.5) * 8.0)
}
fn shaky(x: f64, y: f64, t: f64) -> [f32; 3] {
    let (dx, dy) = jitter(t);
    texture(x + dx, y + dy)
}

#[test]
fn posterize_time_and_echo_read_other_frames() {
    fn moving(x: f64, _y: f64, t: f64) -> [f32; 3] {
        let v = if (x - t * 100.0).abs() < 4.0 { 1.0 } else { 0.0 };
        [v, v, v]
    }
    let mk = |now: f64| ClipEnv { w: 64, h: 8, fps: 24.0, secs: 1.0, now, key: 77, seq: (64, 8), pic: moving };
    // 12 fps: frames 0.0 and 1/24 show the same picture; 2/24 is new
    let e = inst("posterize_time");
    let at = |now: f64| {
        let env = mk(now);
        let mut img = env.render(now, 1.0);
        crate::effects::apply(&mut img, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
        img
    };
    assert_eq!(at(0.0).px, at(1.0 / 24.0).px);
    assert_ne!(at(0.0).px, at(2.0 / 24.0).px);
    // Echo (one echo a frame back, Add): two bars
    let env = mk(0.5);
    let mut img = env.render(0.5, 1.0);
    let mut e = inst("echo");
    setf(&mut e, "time", -0.1);
    setf(&mut e, "decay", 0.5);
    crate::effects::apply(&mut img, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    assert!(close(img.get(50, 4)[0], 1.0, 1e-5), "current bar {:?}", img.get(50, 4));
    assert!(close(img.get(40, 4)[0], 0.5, 1e-5), "echo bar {:?}", img.get(40, 4));
}

#[test]
fn particle_trails_and_a_missing_sprite_source() {
    let img = solid(64, 48, [0.0, 0.0, 0.0]);
    let mut e = inst("particles");
    set(&mut e, "emitter", ParamValue::Vec2(cfa4_geom::Vec2::new(32.0, 40.0)));
    setf(&mut e, "gravity", 0.0);
    setf(&mut e, "speed", 20.0);
    let at = |e: &EffectInstance| run("particles", e, &img, &FxCtx { seconds: 1.0, ..cx() });
    let lit = |i: &Image| i.px.chunks(4).filter(|p| p[0] > 0.01).count();
    let plain = at(&e);
    setf(&mut e, "trail", 0.5);
    let tail = at(&e);
    assert!(lit(&tail) > lit(&plain), "a trail lights more pixels: {} and {}", lit(&tail), lit(&plain));
    assert_eq!(max_diff(&tail, &at(&e)), 0.0);
    // a sprite source that cannot be read is shown in magenta, never silently replaced by dots
    set(&mut e, "sprite_source", ParamValue::Choice(2));
    let marked = at(&e);
    assert!(marked.px.chunks(4).any(|p| p[0] > 0.5 && p[1] < 0.01 && p[2] > 0.5));
}

#[test]
fn particles_are_a_pure_function_of_time() {
    let img = solid(64, 48, [0.0, 0.0, 0.0]);
    let mut e = inst("particles");
    set(&mut e, "emitter", ParamValue::Vec2(cfa4_geom::Vec2::new(32.0, 40.0)));
    setf(&mut e, "gravity", 0.0);
    setf(&mut e, "speed", 20.0);
    let at = |e: &EffectInstance, s: f64| run("particles", e, &img, &FxCtx { seconds: s, ..cx() });
    // nothing before the first birth, something after
    assert_eq!(max_diff(&at(&e, -1.0), &img), 0.0);
    let one = at(&e, 1.0);
    assert!(max_diff(&one, &img) > 0.1, "particles drawn after a second");
    // deterministic: the same time gives the same frame, without rendering earlier frames
    assert_eq!(max_diff(&one, &at(&e, 1.0)), 0.0);
    // direction 0 sends them up: everything lit sits above the emitter (plus the dot radius)
    for y in 45..48 {
        for x in 0..64 {
            assert_eq!(one.get(x, y)[3], 1.0);
            assert!(one.get(x, y)[0] < 1e-6, "below the emitter at ({x},{y}): {:?}", one.get(x, y));
        }
    }
    // without compositing the background is transparent
    set(&mut e, "composite", ParamValue::Bool(false));
    let alone = at(&e, 1.0);
    assert_eq!(alone.get(0, 47)[3], 0.0);
    assert!(alone.px.chunks(4).any(|p| p[3] > 0.5), "the particles stay opaque");
}

/// N-7: the new controls. The defaults keep the old look (constant size and colour, no wind).
#[test]
fn particles_basic_emitter_controls() {
    let img = solid(96, 64, [0.0, 0.0, 0.0]);
    let mut e = inst("particles");
    set(&mut e, "emitter", ParamValue::Vec2(cfa4_geom::Vec2::new(48.0, 32.0)));
    set(&mut e, "composite", ParamValue::Bool(false));
    setf(&mut e, "gravity", 0.0);
    setf(&mut e, "speed", 0.0);
    setf(&mut e, "spread", 0.0);
    setf(&mut e, "rate", 2.0);
    setf(&mut e, "life", 4.0);
    setf(&mut e, "size", 20.0);
    let at = |e: &EffectInstance| run("particles", e, &img, &FxCtx { seconds: 1.25, ..cx() });
    let lit = |o: &Image| o.px.chunks(4).filter(|p| p[3] > 0.0).count();
    // standing still: births at 0, 0.5 and 1 s, so stacked sprites of 20 px
    let steady = lit(&at(&e));
    assert!(steady > 250, "{steady}");
    // the same emitter, but the sprite shrinks to nothing: smaller at 1 s of a 4 s life
    setf(&mut e, "size_end", 0.0);
    assert!(lit(&at(&e)) < steady);
    setf(&mut e, "size_end", 100.0);
    // a point is one dot, wherever the size is set
    set(&mut e, "shape", ParamValue::Choice(1));
    let dots = lit(&at(&e));
    assert!((1..=9).contains(&dots), "{dots}");
    set(&mut e, "shape", ParamValue::Choice(0));
    // colour over life: the end colour only counts when it is switched on
    let before = at(&e);
    set(&mut e, "color_end", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    assert_eq!(max_diff(&before, &at(&e)), 0.0);
    set(&mut e, "use_end_color", ParamValue::Bool(true));
    let after = at(&e);
    assert!(max_diff(&before, &after) > 0.01);
    let c = after.get(48, 32);
    assert!(c[2] > before.get(48, 32)[2], "bluer than before: {c:?}");
    // wind pushes sideways: the centre of mass moves right
    let centre = |o: &Image| -> f32 {
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for y in 0..o.h {
            for x in 0..o.w {
                let a = o.get(x, y)[3];
                sum += a * x as f32;
                n += a;
            }
        }
        sum / n.max(1e-6)
    };
    let still = centre(&at(&e));
    setf(&mut e, "wind", 100.0);
    assert!(centre(&at(&e)) > still + 5.0);
}

#[test]
fn particles_survive_hostile_values() {
    let img = picture(16, 12);
    let mut e = inst("particles");
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e9, 1e9] {
        for k in [
            "rate",
            "life",
            "direction",
            "spread",
            "speed",
            "speed_random",
            "gravity",
            "wind",
            "drag",
            "floor_height",
            "bounce",
            "friction",
            "size",
            "size_end",
            "seed",
        ] {
            setf(&mut e, k, v);
        }
        set(&mut e, "emitter", ParamValue::Vec2(cfa4_geom::Vec2::new(v, v)));
        for s in [f64::NAN, -5.0, 0.0, 3.0, 1e12] {
            let o = run("particles", &e, &img, &FxCtx { seconds: s, ..cx() });
            assert!(o.px.iter().all(|c| c.is_finite()), "{v} at {s}s");
        }
    }
}

#[test]
fn film_gate_holds_each_frame_and_changes_between_frames() {
    let env = ClipEnv { w: 32, h: 24, fps: 24.0, secs: 10.0, now: 5.0, key: 79, seq: (32, 24), pic: |x, y, _| [x as f32 / 32.0, y as f32 / 24.0, 0.5] };
    let img = picture(32, 24);
    let mut e = inst("film_gate");
    setf(&mut e, "weave", 4.0);
    setf(&mut e, "flicker", 30.0);
    let at = |e: &EffectInstance, s: f64| run("film_gate", e, &img, &FxCtx { seconds: s, env: Some(&env), ..cx() });
    // held for the whole frame (frame 120 spans 5.0..5.0417 s)
    assert_eq!(max_diff(&at(&e, 5.001), &at(&e, 5.04)), 0.0, "one frame, one gate position");
    // and different from frame to frame
    let changes = (0..12).filter(|i| max_diff(&at(&e, 5.0 + *i as f64 / 24.0), &at(&e, 5.0 + (*i + 1) as f64 / 24.0)) > 1e-3).count();
    assert!(changes >= 10, "the gate moves or flickers on most frames: {changes}/12");
    // a different seed gives a different film
    let a = at(&e, 5.0);
    setf(&mut e, "seed", 7.0);
    assert!(max_diff(&a, &at(&e, 5.0)) > 1e-3);
}

#[test]
fn film_gate_uses_the_sequence_rate_without_an_environment() {
    // an adjustment layer at 60 fps: consecutive 60 fps frames differ
    let img = picture(32, 24);
    let mut e = inst("film_gate");
    setf(&mut e, "weave", 4.0);
    let at = |s: f64| run("film_gate", &e, &img, &FxCtx { seconds: s, env: None, frame_rate: 60.0, ..cx() });
    let changes = (0..12).filter(|i| max_diff(&at(5.0 + (*i as f64 + 0.5) / 60.0), &at(5.0 + (*i as f64 + 1.5) / 60.0)) > 1e-3).count();
    assert!(changes >= 10, "a new gate position on most 60 fps frames: {changes}/12");
}

#[test]
fn film_gate_keeps_wide_frames_covered() {
    // 16:9, strong weave and the largest rotation: no transparent corners on any frame
    let img = solid(96, 54, [0.5, 0.5, 0.5]);
    for (weave, rot) in [(0.0, 5.0), (10.0, 5.0), (10.0, 0.0)] {
        let mut e = inst("film_gate");
        setf(&mut e, "weave", weave);
        setf(&mut e, "weave_rotation", rot);
        setf(&mut e, "flicker", 0.0);
        for f in 0..120 {
            let o = run("film_gate", &e, &img, &FxCtx { seconds: f as f64 / 24.0, env: None, frame_rate: 24.0, ..cx() });
            let min_alpha = o.px.chunks(4).map(|p| p[3]).fold(1.0f32, f32::min);
            assert!(min_alpha > 0.999, "weave {weave} rotation {rot} frame {f}: alpha {min_alpha}");
        }
    }
}

#[test]
fn film_gate_survives_hostile_values() {
    let img = picture(16, 12);
    let mut e = inst("film_gate");
    for v in [f64::NAN, f64::INFINITY, -1e9, 1e9] {
        for k in ["weave", "weave_rotation", "flicker", "seed"] {
            setf(&mut e, k, v);
        }
        for s in [f64::NAN, -5.0, 1e12] {
            let o = run("film_gate", &e, &img, &FxCtx { seconds: s, ..cx() });
            assert!(o.px.iter().all(|c| c.is_finite()), "weave/flicker {v} at {s}s");
        }
    }
}

/// Hostile project values must finish in bounded time (each case is a few seconds of CPU at worst).
mod hostile_work {
    use super::super::temporal::{StabilizerPath, corrections};
    use super::*;
    use cfa4_geom::Affine;
    use std::time::{Duration, Instant};

    fn finishes_quickly(id: &str, e: &EffectInstance, c: &FxCtx<'_>) {
        let img = solid(64, 48, [0.1, 0.1, 0.1]);
        let t = Instant::now();
        let o = run(id, e, &img, c);
        assert!(t.elapsed() < Duration::from_secs(20), "{id} took {:?}", t.elapsed());
        assert!(o.px.iter().all(|v| v.is_finite()), "{id}");
    }

    #[test]
    fn lightning_with_huge_width_and_branching() {
        let mut e = inst("lightning");
        setf(&mut e, "width", 1e9);
        setf(&mut e, "branching", 1e9);
        setf(&mut e, "segments", 100.0);
        setf(&mut e, "detail", 6.0);
        finishes_quickly("lightning", &e, &cx());
    }

    #[test]
    fn write_on_with_a_stationary_brush_and_a_long_history() {
        let mut e = inst("write_on");
        setf(&mut e, "spacing", 0.001);
        setf(&mut e, "size", 4000.0);
        let c = FxCtx { t: Tick::from_seconds_f64(600.0), seconds: 600.0, ..cx() };
        finishes_quickly("write_on", &e, &c);
    }

    #[test]
    fn simple_text_with_an_enormous_size_is_skipped_not_allocated() {
        let mut e = inst("simple_text");
        set(&mut e, "text", ParamValue::Text("Wide text".into()));
        setf(&mut e, "size", 1e7);
        let img = solid(64, 48, [0.1, 0.1, 0.1]);
        assert_eq!(run("simple_text", &e, &img, &cx()), img);
    }

    #[test]
    fn write_on_with_a_long_off_canvas_path_is_bounded() {
        use cfa4_project::{Interpolation, Keyframe};
        let mut e = inst("write_on");
        setf(&mut e, "spacing", 0.001);
        setf(&mut e, "size", 2.0);
        let key = |t: f64, x: f64| Keyframe {
            time: Tick::from_seconds_f64(t),
            value: ParamValue::Vec2(Vec2::new(x, -1e7)),
            interp: Interpolation::Linear,
            out_influence: 1.0 / 3.0,
            in_influence: 1.0 / 3.0,
        };
        e.params.get_mut("brush").unwrap().keyframes = vec![key(0.0, -1e7), key(20.0, 1e7)];
        let c = FxCtx { t: Tick::from_seconds_f64(20.0), seconds: 20.0, ..cx() };
        finishes_quickly("write_on", &e, &c);
    }

    #[test]
    fn simple_text_at_a_huge_position_is_skipped_not_overflowed() {
        let img = solid(64, 48, [0.1, 0.1, 0.1]);
        for pos in [1e10, -1e10, 3e9] {
            let mut e = inst("simple_text");
            set(&mut e, "text", ParamValue::Text("Hi".into()));
            set(&mut e, "position", ParamValue::Vec2(Vec2::new(pos, pos)));
            assert_eq!(run("simple_text", &e, &img, &cx()), img, "position {pos}");
        }
    }

    #[test]
    fn stabilizer_with_a_nan_smoothness_stays_finite() {
        let path = StabilizerPath { w: 8, h: 8, steps: vec![Affine::translate(1.0, 0.5); 5], fps: 24.0 };
        for a in corrections(&path, f64::NAN, false, false) {
            assert!([a.a, a.b, a.c, a.d, a.e, a.f].iter().all(|v| v.is_finite()), "{a:?}");
        }
    }

    #[test]
    fn stabilizer_smoothing_radius_is_bounded() {
        let path = StabilizerPath { w: 8, h: 8, steps: vec![Affine::IDENTITY; 3], fps: 24.0 };
        let t = Instant::now();
        let c = corrections(&path, 1e12, false, false);
        assert_eq!(c.len(), 4);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }
}

#[test]
fn slit_scan_shows_a_different_time_in_each_band() {
    // the picture's grey level is its time / 10
    fn clock(_x: f64, _y: f64, t: f64) -> [f32; 3] {
        let v = (t / 10.0) as f32;
        [v, v, v]
    }
    let env = ClipEnv { w: 16, h: 8, fps: 24.0, secs: 10.0, now: 5.0, key: 78, seq: (16, 8), pic: clock };
    let run_ss = |e: &EffectInstance| {
        let mut img = env.render(5.0, 1.0);
        crate::effects::apply(&mut img, e, &FxCtx { seconds: 5.0, env: Some(&env), ..cx() });
        img
    };
    // two hard slices, now at the top, a second earlier at the bottom
    let mut e = inst("slit_scan");
    setf(&mut e, "time", -1.0);
    setf(&mut e, "slices", 2.0);
    set(&mut e, "smooth", ParamValue::Bool(false));
    let img = run_ss(&e);
    assert!(close(img.get(3, 0)[0], 0.5, 1e-6), "top {:?}", img.get(3, 0));
    assert!(close(img.get(3, 3)[0], 0.5, 1e-6), "upper half {:?}", img.get(3, 3));
    assert!(close(img.get(3, 4)[0], 0.4, 1e-6), "lower half {:?}", img.get(3, 4));
    assert!(close(img.get(3, 7)[0], 0.4, 1e-6), "bottom {:?}", img.get(3, 7));
    assert!(close(img.get(3, 7)[3], 1.0, 1e-6), "alpha {:?}", img.get(3, 7));
    // blended: a smooth gradient in time from left (now) to right (a second earlier)
    set(&mut e, "smooth", ParamValue::Bool(true));
    set(&mut e, "direction", ParamValue::Choice(2));
    let img = run_ss(&e);
    for x in 0..16 {
        let p = (x as f32 + 0.5) / 16.0;
        assert!(close(img.get(x, 2)[0], 0.5 - 0.1 * p, 1e-5), "x {x}: {:?}", img.get(x, 2));
    }
    // future frames from the Right edge
    setf(&mut e, "time", 1.0);
    set(&mut e, "smooth", ParamValue::Bool(false));
    set(&mut e, "direction", ParamValue::Choice(3));
    let img = run_ss(&e);
    assert!(close(img.get(15, 0)[0], 0.5, 1e-6) && close(img.get(0, 0)[0], 0.6, 1e-6), "{:?} {:?}", img.get(0, 0), img.get(15, 0));
    // hostile parameters leave the picture finite (NaN span: unchanged; NaN slices: two)
    let plain = env.render(5.0, 1.0);
    setf(&mut e, "time", f64::NAN);
    assert_eq!(run_ss(&e).px, plain.px);
    setf(&mut e, "time", -1.0);
    setf(&mut e, "slices", f64::NAN);
    assert!(run_ss(&e).px.iter().all(|v| v.is_finite()));
}

#[test]
fn warp_stabilizer_removes_camera_jitter() {
    let (w, h) = (192, 128);
    let mk = |now: f64| ClipEnv { w, h, fps: 24.0, secs: 1.0, now, key: 0xC0FFEE, seq: (w as u32, h as u32), pic: shaky };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "result", ParamValue::Choice(1)); // No Motion
    set(&mut e, "framing", ParamValue::Choice(0)); // Stabilize Only
    clear_stabilizer_cache();
    let frames: Vec<(Image, Image)> = [3usize, 9, 15, 21]
        .iter()
        .map(|&f| {
            let now = f as f64 / 24.0;
            let env = mk(now);
            let raw = env.render(now, 1.0);
            let mut st = raw.clone();
            crate::effects::apply(&mut st, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
            (raw, st)
        })
        .collect();
    // compare the interior of every pair of frames: stabilised frames agree, raw ones don't
    let interior = |a: &Image, b: &Image| {
        let mut s = 0.0f64;
        let mut n = 0;
        for y in 24..h - 24 {
            for x in 24..w - 24 {
                s += (a.get(x, y)[0] - b.get(x, y)[0]).abs() as f64;
                n += 1;
            }
        }
        s / n as f64
    };
    let (mut raw_err, mut st_err) = (0.0, 0.0);
    for i in 1..frames.len() {
        raw_err += interior(&frames[0].0, &frames[i].0);
        st_err += interior(&frames[0].1, &frames[i].1);
    }
    assert!(st_err < raw_err * 0.25, "stabilised {st_err} vs raw {raw_err}");
    // Auto-scale framing hides the borders
    set(&mut e, "framing", ParamValue::Choice(2));
    let env = mk(9.0 / 24.0);
    let mut st = env.render(9.0 / 24.0, 1.0);
    crate::effects::apply(&mut st, &e, &FxCtx { seconds: 9.0 / 24.0, env: Some(&env), ..cx() });
    assert!(st.px.as_chunks::<4>().0.iter().all(|p| p[3] > 0.99), "auto-scale leaves no border");
    // the path cache is reused
    assert!(stabilizer_path(&env, 0.0, cfa4_project::TrackMethod::Position, false).is_some());
}

/// A camera that also pitches and yaws: a few pixels of shift and a little keystone (a perspective
/// term of up to ±3e-4 per pixel, about 3 % across a 192 px frame), different every frame.
fn persp_shaky(x: f64, y: f64, t: f64) -> [f32; 3] {
    let f = (t * 24.0).round() as i64;
    let r = |i: i64| hash01(f, i, 0, 5) as f64 - 0.5;
    let (cx, cy) = (96.0, 64.0);
    let wgt = 1.0 + r(2) * 6.0e-4 * (x - cx) + r(3) * 6.0e-4 * (y - cy);
    texture((x - cx) / wgt + cx + r(0) * 6.0, (y - cy) / wgt + cy + r(1) * 6.0)
}

/// Warp Stabilizer (No Motion, Stabilize Only) with `method` over `pic`: the raw and stabilised
/// frames at `frames`, and the mean absolute difference of their interiors to the first pair.
fn stabilise_frames(method: usize, pic: fn(f64, f64, f64) -> [f32; 3], key: u64) -> (f64, f64) {
    let (w, h) = (192, 128);
    let mk = |now: f64| ClipEnv { w, h, fps: 24.0, secs: 1.0, now, key, seq: (w as u32, h as u32), pic };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "result", ParamValue::Choice(1)); // No Motion
    set(&mut e, "framing", ParamValue::Choice(0)); // Stabilize Only
    set(&mut e, "method", ParamValue::Choice(method as u32));
    clear_stabilizer_cache();
    let frames: Vec<(Image, Image)> = [3usize, 9, 15, 21]
        .iter()
        .map(|&f| {
            let now = f as f64 / 24.0;
            let env = mk(now);
            let raw = env.render(now, 1.0);
            let mut st = raw.clone();
            crate::effects::apply(&mut st, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
            (raw, st)
        })
        .collect();
    let interior = |a: &Image, b: &Image| {
        let (mut s, mut n) = (0.0f64, 0);
        for y in 24..h - 24 {
            for x in 24..w - 24 {
                s += (a.get(x, y)[0] - b.get(x, y)[0]).abs() as f64;
                n += 1;
            }
        }
        s / n as f64
    };
    let (mut raw_err, mut st_err) = (0.0, 0.0);
    for i in 1..frames.len() {
        raw_err += interior(&frames[0].0, &frames[i].0);
        st_err += interior(&frames[0].1, &frames[i].1);
    }
    (raw_err, st_err)
}

#[test]
fn perspective_stabilizer_beats_the_similarity_methods_on_keystone_shake() {
    let (raw, persp) = stabilise_frames(2, persp_shaky, 0x9E25);
    let (_, similarity) = stabilise_frames(1, persp_shaky, 0x9E26);
    // measured: raw 0.150, similarity 0.059, perspective 0.008
    assert!(persp < raw * 0.1, "perspective {persp} vs raw {raw}");
    assert!(persp < similarity * 0.3, "perspective {persp} vs similarity {similarity}");
}

#[test]
fn perspective_stabilizer_leaves_a_steady_or_featureless_clip_alone() {
    fn steady(x: f64, y: f64, _t: f64) -> [f32; 3] {
        texture(x, y)
    }
    fn flat(_x: f64, _y: f64, _t: f64) -> [f32; 3] {
        [0.4, 0.4, 0.4]
    }
    let (w, h) = (192, 128);
    for (pic, key) in [(steady as fn(f64, f64, f64) -> [f32; 3], 0x9E27u64), (flat, 0x9E28)] {
        let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.5, key, seq: (w as u32, h as u32), pic };
        let mut e = inst("warp_stabilizer");
        set(&mut e, "method", ParamValue::Choice(2));
        set(&mut e, "framing", ParamValue::Choice(0));
        clear_stabilizer_cache();
        let raw = env.render(0.5, 1.0);
        let mut st = raw.clone();
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
        let worst = (8..h - 8).flat_map(|y| (8..w - 8).map(move |x| (x, y))).map(|(x, y)| (raw.get(x, y)[0] - st.get(x, y)[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.02, "key {key:#x}: a steady shot moved by {worst}");
        assert!(st.px.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn perspective_stabilizer_framing_hides_the_borders_and_corrections_are_sane() {
    let (w, h) = (192, 128);
    let mk = |now: f64| ClipEnv { w, h, fps: 24.0, secs: 1.0, now, key: 0x9E29, seq: (w as u32, h as u32), pic: persp_shaky };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "method", ParamValue::Choice(2));
    set(&mut e, "result", ParamValue::Choice(1));
    set(&mut e, "framing", ParamValue::Choice(2)); // Stabilize, Crop, Auto-scale
    setf(&mut e, "max_scale", 300.0);
    clear_stabilizer_cache();
    for f in [3usize, 12, 20] {
        let now = f as f64 / 24.0;
        let env = mk(now);
        let mut st = env.render(now, 1.0);
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
        assert!(st.px.as_chunks::<4>().0.iter().all(|p| p[3] > 0.99), "frame {f}: auto-scale leaves no border");
    }
    // Synthesize Edges never leaves a hole either, and a crop keeps the size
    set(&mut e, "framing", ParamValue::Choice(3));
    let env = mk(0.5);
    let mut st = env.render(0.5, 1.0);
    crate::effects::apply(&mut st, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    assert!(st.px.as_chunks::<4>().0.iter().all(|p| p[3] > 0.99), "synthesised edges fill the frame");
    // corrections: one per frame, finite, and the identity for a path with no motion
    let still = perspective::PerspectivePath { w: 64, h: 48, steps: vec![crate::homography::Homography::IDENTITY; 9], fps: 24.0, band_residuals: Vec::new() };
    let c = perspective::corrections(&still, 3.0, false);
    assert_eq!(c.len(), 10);
    for m in &c {
        for p in [cfa4_geom::Vec2::new(0.0, 0.0), cfa4_geom::Vec2::new(64.0, 48.0)] {
            assert!((m.apply(p).unwrap() - p).length() < 1e-6, "{m:?}");
        }
    }
    assert_eq!(perspective::cover_scale(&crate::homography::Homography::IDENTITY, 64.0, 48.0, 3.0), 1.0);
    // a unit shift needs a small zoom; an impossible one stops at the cap
    let shift = crate::homography::Homography::from_affine(&cfa4_geom::Affine::translate(6.4, 0.0));
    let z = perspective::cover_scale(&shift, 64.0, 48.0, 3.0);
    assert!(z > 1.05 && z < 1.3, "{z}");
    let far = crate::homography::Homography::from_affine(&cfa4_geom::Affine::translate(1e4, 0.0));
    assert_eq!(perspective::cover_scale(&far, 64.0, 48.0, 3.0), 3.0);
}

/// A shaky camera over a scene with depth that is not a plane: the shift of a point is the shake
/// times a depth factor that grows with the square of `x` (no homography follows it).
fn parallax_shaky(x: f64, y: f64, t: f64) -> [f32; 3] {
    let f = (t * 24.0).round() as i64;
    let r = |i: i64| hash01(f, i, 0, 7) as f64 - 0.5;
    let u = x / 192.0;
    let depth = 0.4 + 1.6 * u * u;
    texture(x + r(0) * 10.0 * depth, y + r(1) * 10.0 * depth)
}

#[test]
fn subspace_warp_follows_scene_depth_better_than_the_global_models() {
    let (raw, sim) = stabilise_frames(1, parallax_shaky, 0x5B01);
    let (_, persp) = stabilise_frames(2, parallax_shaky, 0x5B01);
    let (_, sub) = stabilise_frames(3, parallax_shaky, 0x5B01);
    // measured: raw 0.177, similarity 0.107, perspective 0.030, subspace 0.022
    assert!(sub < raw * 0.25, "subspace {sub} vs raw {raw}");
    assert!(sub < sim * 0.35 && sub < persp * 0.95, "subspace {sub} vs similarity {sim}, perspective {persp}");
}

#[test]
fn subspace_warp_leaves_a_steady_or_featureless_clip_alone_and_hides_the_borders() {
    fn steady(x: f64, y: f64, _t: f64) -> [f32; 3] {
        texture(x, y)
    }
    fn flat(_x: f64, _y: f64, _t: f64) -> [f32; 3] {
        [0.4, 0.4, 0.4]
    }
    let (w, h) = (192, 128);
    for (pic, key) in [(steady as fn(f64, f64, f64) -> [f32; 3], 0x5B02u64), (flat, 0x5B03)] {
        let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.5, key, seq: (w as u32, h as u32), pic };
        let mut e = inst("warp_stabilizer");
        set(&mut e, "method", ParamValue::Choice(3));
        set(&mut e, "framing", ParamValue::Choice(0));
        clear_stabilizer_cache();
        let raw = env.render(0.5, 1.0);
        let mut st = raw.clone();
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
        let worst = (8..h - 8).flat_map(|y| (8..w - 8).map(move |x| (x, y))).map(|(x, y)| (raw.get(x, y)[0] - st.get(x, y)[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.02, "key {key:#x}: a steady shot moved by {worst}");
        assert!(st.px.iter().all(|v| v.is_finite()));
    }
    let mk = |now: f64| ClipEnv { w, h, fps: 24.0, secs: 1.0, now, key: 0x5B04, seq: (w as u32, h as u32), pic: parallax_shaky };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "method", ParamValue::Choice(3));
    set(&mut e, "result", ParamValue::Choice(1));
    set(&mut e, "framing", ParamValue::Choice(2));
    setf(&mut e, "max_scale", 300.0);
    clear_stabilizer_cache();
    for f in [3usize, 12, 20] {
        let now = f as f64 / 24.0;
        let env = mk(now);
        let mut st = env.render(now, 1.0);
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
        assert!(st.px.as_chunks::<4>().0.iter().all(|p| p[3] > 0.99), "frame {f}: auto-scale leaves no border");
    }
    set(&mut e, "framing", ParamValue::Choice(3));
    let env = mk(0.5);
    let mut st = env.render(0.5, 1.0);
    crate::effects::apply(&mut st, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    assert!(st.px.as_chunks::<4>().0.iter().all(|p| p[3] > 0.99), "synthesised edges fill the frame");
}

/// A scratch folder under the system temp dir, removed on drop.
struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("cfa4-stab-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Scratch(p)
    }
    fn files(&self) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(&self.0).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn stabilizer_analysis_is_kept_on_disk_and_reused() {
    use cfa4_project::TrackMethod::Position;
    let (w, h) = (192, 128);
    let mk = |key: u64, pic: fn(f64, f64, f64) -> [f32; 3]| ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.25, key, seq: (w as u32, h as u32), pic };
    let dir = Scratch::new("reuse");
    let shaky_env = mk(0x5AB1, shaky);
    let first = temporal::stabilizer_path_in(&shaky_env, 0.25, Position, false, Some(&dir.0)).expect("analysis");
    assert!(first.steps.iter().any(|m| (m.e.abs() + m.f.abs()) > 0.05), "the shaky clip has motion");
    assert_eq!(dir.files().len(), 1, "one file, no leftover temporary: {:?}", dir.files());
    // a fresh run (memory cleared) over a picture that would analyse to *no* motion: the same
    // media key must bring back the stored motion, not a new analysis
    clear_stabilizer_cache();
    let still = mk(0x5AB1, |x, y, _| [x as f32 / 192.0, y as f32 / 128.0, 0.5]);
    let again = temporal::stabilizer_path_in(&still, 0.25, Position, false, Some(&dir.0)).expect("loaded");
    assert_eq!((again.w, again.h, again.fps), (first.w, first.h, first.fps));
    assert_eq!(again.steps.len(), first.steps.len());
    assert!(again.steps.iter().zip(&first.steps).all(|(a, b)| a == b), "loaded exactly as stored");
    // another method, another file: the settings are part of the key
    clear_stabilizer_cache();
    let other = temporal::stabilizer_path_in(&shaky_env, 0.25, cfa4_project::TrackMethod::PositionScaleRotation, false, Some(&dir.0)).expect("analysis");
    assert_eq!(other.steps.len(), first.steps.len());
    assert_eq!(dir.files().len(), 2);
    // without a folder nothing is written
    clear_stabilizer_cache();
    let none = Scratch::new("none");
    assert!(temporal::stabilizer_path_in(&shaky_env, 0.25, Position, true, None).is_some());
    assert!(none.files().is_empty());
}

#[test]
fn stabilizer_ignores_damaged_or_foreign_analysis_files() {
    use cfa4_project::TrackMethod::Position;
    let (w, h) = (192, 128);
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.25, key: 0x5AB2, seq: (w as u32, h as u32), pic: shaky };
    let dir = Scratch::new("damaged");
    let good = temporal::stabilizer_path_in(&env, 0.25, Position, false, Some(&dir.0)).expect("analysis");
    let file = dir.files().pop().expect("stored");
    let bytes = std::fs::read(&file).unwrap();
    // truncated, extended, wrong magic, a NaN step, empty: each is re-analysed (and the file healed)
    let mut nan = bytes.clone();
    let off = 36 + 8 * 4; // first step's `e`
    nan[off..off + 8].copy_from_slice(&f64::NAN.to_le_bytes());
    let mut magic = bytes.clone();
    magic[0] ^= 0xFF;
    let mut longer = bytes.clone();
    longer.extend_from_slice(&[0; 8]);
    for bad in [bytes[..bytes.len() - 5].to_vec(), longer, magic, nan, Vec::new(), vec![7; 3]] {
        std::fs::write(&file, &bad).unwrap();
        clear_stabilizer_cache();
        let p = temporal::stabilizer_path_in(&env, 0.25, Position, false, Some(&dir.0)).expect("re-analysed");
        assert_eq!(p.steps.len(), good.steps.len());
        assert!(p.steps.iter().zip(&good.steps).all(|(a, b)| a == b), "the analysis is deterministic");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "the damaged file was replaced by a good one");
    }
    // a file stored for another key is refused even under this name
    assert!(temporal::decode(1, &bytes).is_none());
    assert!(temporal::decode(u64::from_le_bytes(bytes[8..16].try_into().unwrap()), &bytes).is_some());
    // clips without a media identity (generators) are never stored
    struct NoIdentity(ClipEnv);
    impl FxEnv for NoIdentity {
        fn frame(&self, dt: f64, e: &EffectInstance) -> Option<Image> {
            self.0.frame(dt, e)
        }
        fn source_frame(&self, dt: f64, scale: f32) -> Option<Image> {
            self.0.source_frame(dt, scale)
        }
        fn track(&self, i: usize) -> Option<Image> {
            self.0.track(i)
        }
        fn layer_to_output(&self) -> Affine {
            self.0.layer_to_output()
        }
        fn clip_seconds(&self) -> f64 {
            self.0.clip_seconds()
        }
        fn clip_offset(&self) -> f64 {
            self.0.clip_offset()
        }
        fn frame_rate(&self) -> f64 {
            self.0.frame_rate()
        }
        fn media_timecode(&self) -> String {
            self.0.media_timecode()
        }
        fn file_name(&self) -> String {
            self.0.file_name()
        }
        fn sequence_name(&self) -> String {
            self.0.sequence_name()
        }
        fn sequence_size(&self) -> (u32, u32) {
            self.0.sequence_size()
        }
        fn source_size(&self) -> (u32, u32) {
            self.0.source_size()
        }
        fn clip_key(&self) -> u64 {
            self.0.clip_key()
        }
    }
    let generated = Scratch::new("generated");
    clear_stabilizer_cache();
    let g = NoIdentity(ClipEnv { key: 0x5AB3, ..env });
    assert!(temporal::stabilizer_path_in(&g, 0.25, Position, false, Some(&generated.0)).is_some());
    assert!(generated.files().is_empty());
}

#[test]
fn auto_reframe_follows_the_subject() {
    fn subject(x: f64, y: f64, _t: f64) -> [f32; 3] {
        // a textured blob on the right third of a flat frame
        let d = ((x - 150.0).powi(2) + (y - 45.0).powi(2)).sqrt();
        if d < 20.0 { texture(x, y) } else { [0.2, 0.2, 0.2] }
    }
    // 16:9 source in a 9:16 sequence → zoom to fill the height and pan to the subject
    let env = ClipEnv { w: 160, h: 90, fps: 24.0, secs: 1.0, now: 0.5, key: 0xBEEF, seq: (90, 160), pic: subject };
    let mut img = env.render(0.5, 1.0);
    crate::effects::apply(&mut img, &inst("auto_reframe"), &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    // the layer centre now shows the subject side of the frame (texture, not the flat grey)
    let c = img.get(80, 45);
    assert!((c[0] - 0.2).abs() > 1e-3 || (img.get(85, 40)[0] - 0.2).abs() > 1e-3, "{c:?}");
    // same aspect → nothing to do
    let env = ClipEnv { seq: (160, 90), key: 0xBEF0, ..env };
    let raw = env.render(0.5, 1.0);
    let mut img = raw.clone();
    crate::effects::apply(&mut img, &inst("auto_reframe"), &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    assert_eq!(img.px, raw.px);
}

#[test]
fn auto_reframe_follows_a_face_and_falls_back_to_the_saliency_centroid() {
    // a flat "face" (pure red, no texture) on the left, a textured blob on the right: the saliency
    // centroid goes right, the face finder left
    fn two_subjects(x: f64, y: f64, _t: f64) -> [f32; 3] {
        if ((x - 20.0).powi(2) + (y - 45.0).powi(2)).sqrt() < 12.0 {
            return [1.0, 0.0, 0.0];
        }
        if ((x - 150.0).powi(2) + (y - 45.0).powi(2)).sqrt() < 20.0 { texture(x, y) } else { [0.2, 0.2, 0.2] }
    }
    fn no_face(x: f64, y: f64, t: f64) -> [f32; 3] {
        let p = two_subjects(x, y, t);
        if p == [1.0, 0.0, 0.0] { [0.2, 0.2, 0.2] } else { p }
    }
    /// Finds the red pixels' box as one face.
    struct Red;
    impl temporal::FaceFinder for Red {
        fn faces(&self, img: &Image) -> Vec<cfa4_face::Face> {
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for y in 0..img.h {
                for x in 0..img.w {
                    let p = img.get(x, y);
                    if p[0] > 0.8 && p[1] < 0.2 {
                        (x0, y0, x1, y1) = (x0.min(x as f32), y0.min(y as f32), x1.max(x as f32), y1.max(y as f32));
                    }
                }
            }
            if x0 > x1 {
                return Vec::new();
            }
            vec![cfa4_face::Face { x: x0, y: y0, w: x1 - x0 + 1.0, h: y1 - y0 + 1.0, score: 0.9, landmarks: [[0.0; 2]; 5] }]
        }
    }
    let red = |p: [f32; 4]| p[0] > 0.8 && p[1] < 0.2;
    let mut face = inst("auto_reframe");
    set(&mut face, "subject", ParamValue::Choice(1));
    let reframe = |env: &ClipEnv, e: &EffectInstance| {
        let mut img = env.render(0.5, 1.0);
        crate::effects::apply(&mut img, e, &FxCtx { seconds: 0.5, env: Some(env), ..cx() });
        img
    };
    // 16:9 source in a 9:16 sequence
    let env = ClipEnv { w: 160, h: 90, fps: 24.0, secs: 1.0, now: 0.5, key: 0xFACE, seq: (90, 160), pic: two_subjects };
    // without a finder the Face subject is the saliency centroid: the textured blob, not the red face
    temporal::set_face_finder(None);
    assert!(!red(reframe(&env, &face).get(80, 45)), "no finder: saliency");
    temporal::set_face_finder(Some(Arc::new(Red)));
    assert!(temporal::face_finder_installed());
    // the Saliency subject ignores the finder
    assert!(!red(reframe(&ClipEnv { key: 0xFACF, ..env }, &inst("auto_reframe")).get(80, 45)));
    // the Face subject centres the face
    assert!(red(reframe(&ClipEnv { key: 0xFAD0, ..env }, &face).get(80, 45)), "the face is in the middle");
    // no face in any frame of the window: back to the saliency centroid (the textured blob)
    let env = ClipEnv { key: 0xFAD1, pic: no_face, ..env };
    let out = reframe(&env, &face);
    let c = out.get(80, 45);
    assert!((c[0] - 0.2).abs() > 1e-3 || (out.get(85, 40)[0] - 0.2).abs() > 1e-3, "fallback: {c:?}");
    // a Custom aspect: the 1:2 window pans to the face as well
    let mut square = face.clone();
    set(&mut square, "aspect", ParamValue::Choice(5));
    setf(&mut square, "custom_aspect", 0.5);
    let env = ClipEnv { key: 0xFAD2, pic: two_subjects, ..env };
    assert!(red(reframe(&env, &square).get(80, 45)));
    temporal::set_face_finder(None);
}

// ------------------------------------------------------------------ through the compositor

mod pipeline {
    use super::*;
    use crate::{RenderOptions, SourceMap, render_sequence};
    use cfa4_media::generators::GeneratorSource;
    use cfa4_media::{DemoScene, Generator, MediaSource, SharedSource};
    use cfa4_project::{ItemId, ItemKind, Label, MediaClip, MediaRef, SequenceSettings, TrackKind};
    use cfa4_time::{FrameRate, TICKS_PER_SECOND, TimeRange};

    fn add(p: &mut Project, map: &mut SourceMap, g: GeneratorSource) -> ItemId {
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

    fn place(p: &mut Project, seq: ItemId, track: usize, item: ItemId, fx: Vec<EffectInstance>) {
        let r = FrameRate::FPS_24;
        let mut ti = p.make_track_item(item, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(48)), r).unwrap();
        ti.scale_to_frame = true;
        for (i, e) in fx.into_iter().enumerate() {
            ti.effects.insert(i, e);
        }
        p.sequence_mut(seq).unwrap().video_tracks[track].items.push(ti.into());
    }

    #[test]
    fn temporal_and_track_effects_render_through_the_sequence() {
        let mut p = Project::new("vfx");
        let mut map = SourceMap::default();
        let ocean = add(&mut p, &mut map, GeneratorSource::demo(DemoScene::OceanSunset));
        let white = add(
            &mut p,
            &mut map,
            GeneratorSource::new(Generator::ColorMatte { color: [1.0, 1.0, 1.0, 1.0] }, 64, 36, FrameRate::FPS_24, Tick(10 * TICKS_PER_SECOND)),
        );
        let seq = p.new_sequence("s", SequenceSettings { width: 64, height: 36, frame_rate: FrameRate::FPS_24, ..Default::default() }, 2, 0, None);
        let mut pt = inst("posterize_time");
        setf(&mut pt, "rate", 6.0);
        place(&mut p, seq, 0, ocean, vec![pt]);
        let r = FrameRate::FPS_24;
        let a = render_sequence(&p, seq, r.tick_of(1), RenderOptions::default(), &map);
        let b = render_sequence(&p, seq, r.tick_of(3), RenderOptions::default(), &map);
        assert_eq!(a.px, b.px, "frames 1 and 3 share the 6 fps frame");
        let c0 = render_sequence(&p, seq, r.tick_of(0), RenderOptions::default(), &map);
        assert_eq!(a.px, c0.px);
        // Track Matte Key on V2 (white) using V1's luma
        let mut tm = inst("track_matte");
        set(&mut tm, "matte", ParamValue::Choice(1));
        set(&mut tm, "composite", ParamValue::Choice(1));
        place(&mut p, seq, 1, white, vec![tm]);
        let img = render_sequence(&p, seq, r.tick_of(0), RenderOptions::default(), &map);
        assert!(img.px.iter().all(|v| v.is_finite()));
        assert!(max_diff(&img, &c0) > 1e-3, "the matted white layer shows over V1");
        // Echo through the compositor stays finite and differs from the plain frame
        let mut p2 = Project::new("echo");
        let mut map2 = SourceMap::default();
        let ocean2 = add(&mut p2, &mut map2, GeneratorSource::demo(DemoScene::OceanSunset));
        let seq2 = p2.new_sequence("s", SequenceSettings { width: 64, height: 36, frame_rate: FrameRate::FPS_24, ..Default::default() }, 1, 0, None);
        let mut echo = inst("echo");
        setf(&mut echo, "time", -0.5);
        setf(&mut echo, "count", 2.0);
        set(&mut echo, "operator", ParamValue::Choice(6));
        place(&mut p2, seq2, 0, ocean2, vec![echo]);
        let e = render_sequence(&p2, seq2, r.tick_of(30), RenderOptions::default(), &map2);
        assert!(e.px.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn transform_shutter_uses_the_sequence_frame_rate_without_env() {
    // An adjustment layer has no env: the shutter must still span one 60 fps frame at 360°, so
    // the frames just before the motion starts and just after it ends stay sharp (#1088).
    let mut e = inst("transform");
    set(&mut e, "shutter_override", ParamValue::Bool(true));
    setf(&mut e, "shutter_angle", 360.0);
    let mut a = Keyframe::new(Tick::from_seconds_f64(1.0), ParamValue::Vec2(cfa4_geom::Vec2::new(8.0, 16.0)));
    a.interp = Interpolation::Linear;
    let mut b = Keyframe::new(Tick::from_seconds_f64(2.0), ParamValue::Vec2(cfa4_geom::Vec2::new(40.0, 16.0)));
    b.interp = Interpolation::Linear;
    e.params.insert("position".into(), Param { value: ParamValue::Vec2(cfa4_geom::Vec2::new(8.0, 16.0)), keyframes: vec![a, b] });
    let img = picture(32, 32);
    let mut off = e.clone();
    set(&mut off, "shutter_override", ParamValue::Bool(false));
    let delta = |frame: i32| {
        let s = f64::from(frame) / 60.0;
        let cx = FxCtx { t: Tick::from_seconds_f64(s), seconds: s, frame_rate: 60.0, ..cx() };
        max_diff(&run("transform", &off, &img, &cx), &run("transform", &e, &img, &cx))
    };
    for frame in [59, 121] {
        assert!(delta(frame) < 1e-4, "frame {frame} is blurred outside the motion ({})", delta(frame));
    }
    for frame in [60, 90, 120] {
        assert!(delta(frame) > 1e-3, "frame {frame} moves but is sharp");
    }
}

/// The corrections of an analysed path are worked out once per set of settings, not for every
/// rendered frame: smoothing the whole path took 0.8 ms per frame for a 30 s clip, 7 ms for 2
/// minutes and 15 ms for 10 minutes.
mod stabilizer_corrections_cache {
    use super::super::temporal::{CorrectedCache, StabilizerPath, corrections, cover_scale};
    use cfa4_geom::Affine;
    use std::sync::Arc;

    fn path(n: usize, seed: usize) -> Arc<StabilizerPath> {
        // a shaky path: small steps with a drift and some turning, so the borders do get exposed
        let steps = (0..n - 1)
            .map(|k| {
                let j = (k * 7919 + seed) % 13;
                Affine::translate(j as f64 * 0.4 - 2.0, ((k * 104_729 + seed) % 11) as f64 * 0.3 - 1.4)
            })
            .collect();
        Arc::new(StabilizerPath { w: 480, h: 270, steps, fps: 30.0 })
    }

    #[test]
    fn the_same_path_and_settings_are_worked_out_once_and_match_the_direct_result() {
        let p = path(400, 1);
        let cache = CorrectedCache::default();
        let a = cache.get(&p, 15.0, false, false);
        let b = cache.get(&p, 15.0, false, false);
        assert!(Arc::ptr_eq(&a, &b), "a second frame reuses the first frame's corrections");
        let direct = corrections(&p, 15.0, false, false);
        assert_eq!(a.corr.len(), direct.len());
        assert!(a.corr.iter().zip(&direct).all(|(x, y)| (x.a, x.b, x.c, x.d, x.e, x.f) == (y.a, y.b, y.c, y.d, y.e, y.f)), "same numbers as `corrections`");
    }

    #[test]
    fn other_settings_or_another_path_get_their_own_corrections() {
        let p = path(300, 2);
        let cache = CorrectedCache::default();
        let base = cache.get(&p, 15.0, false, false);
        for other in [
            cache.get(&p, 16.0, false, false),
            cache.get(&p, 15.0, true, false),
            cache.get(&p, 15.0, false, true),
            cache.get(&path(300, 2), 15.0, false, false),
        ] {
            assert!(!Arc::ptr_eq(&base, &other));
        }
        assert!(Arc::ptr_eq(&base, &cache.get(&p, 15.0, false, false)), "and the first set is still there");
    }

    #[test]
    fn the_worst_border_matches_a_direct_scan_for_each_zoom_limit() {
        let p = path(500, 3);
        let c = CorrectedCache::default().get(&p, 4.0, false, false);
        for max in [1.0, 1.2, 1.5, 4.0] {
            let direct = c.corr.iter().map(|x| cover_scale(x, 480.0, 270.0, max)).fold(1.0, f64::max);
            assert_eq!(c.worst_cover(480.0, 270.0, max), direct, "max {max}");
            assert_eq!(c.worst_cover(480.0, 270.0, max), direct, "max {max}, again");
        }
        assert!(c.worst_cover(480.0, 270.0, 4.0) > 1.0, "the test path does expose borders");
    }

    #[test]
    fn an_animated_smoothness_does_not_grow_the_cache_without_bound() {
        let p = path(120, 4);
        let cache = CorrectedCache::default();
        for k in 0..100 {
            let smooth = 5.0 + k as f64 * 0.1;
            let c = cache.get(&p, smooth, false, false);
            let direct = corrections(&p, smooth, false, false);
            assert_eq!(c.corr[60].e, direct[60].e, "smooth {smooth}");
        }
    }
}

/// A picture of skin-coloured noise on the left half and a saturated blue, equally noisy, right
/// half: smoothing has to quieten the left half and leave the right one alone.
fn skin_and_blue(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let n = (noise3(x as f32 * 1.7, y as f32 * 1.3, 0.25, 3) - 0.5) * 0.2;
            let base = if x < w / 2 { [0.86, 0.67, 0.56] } else { [0.1, 0.2, 0.9] };
            let c = [(base[0] + n).clamp(0.0, 1.0), (base[1] + n).clamp(0.0, 1.0), (base[2] + n).clamp(0.0, 1.0)];
            let l = dec(c);
            img.px[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    img
}

/// Mean absolute difference between neighbouring pixels of a column band: how noisy it is.
fn roughness(img: &Image, x0: usize, x1: usize) -> f32 {
    let mut sum = 0.0;
    let mut n = 0.0;
    for y in 0..img.h {
        for x in x0..x1.min(img.w).saturating_sub(1) {
            sum += (img.get(x, y)[1] - img.get(x + 1, y)[1]).abs();
            n += 1.0;
        }
    }
    if n == 0.0 { 0.0 } else { sum / n }
}

#[test]
fn skin_smoothing_quietens_skin_and_leaves_other_colours() {
    let img = skin_and_blue(80, 24);
    let mut e = inst("skin_smoothing");
    setf(&mut e, "amount", 100.0);
    setf(&mut e, "texture", 0.0);
    setf(&mut e, "radius", 6.0);
    let o = run("skin_smoothing", &e, &img, &cx());
    let (w, h) = (img.w, img.h);
    // bands kept clear of the colour boundary, which the filter window straddles
    let skin = (roughness(&img, 2, w / 2 - 10), roughness(&o, 2, w / 2 - 10));
    let blue = (roughness(&img, w / 2 + 10, w - 2), roughness(&o, w / 2 + 10, w - 2));
    assert!(skin.1 < skin.0 * 0.5, "skin not smoothed: {} → {}", skin.0, skin.1);
    assert!(blue.1 > blue.0 * 0.9, "the blue half was smoothed too: {} → {}", blue.0, blue.1);
    // the skin keeps its colour: the smoothed half's mean is within a hair of the original's
    let mean = |i: &Image, x0: usize, x1: usize| {
        let mut s = 0.0;
        for y in 0..h {
            for x in x0..x1 {
                s += i.get(x, y)[1];
            }
        }
        s / ((x1 - x0) * h) as f32
    };
    let (a, b) = (mean(&img, 2, w / 2 - 10), mean(&o, 2, w / 2 - 10));
    assert!((a - b).abs() < 0.02, "skin brightness drifted: {a} → {b}");
}

#[test]
fn skin_smoothing_keeps_an_edge_inside_the_skin() {
    // a hard light/dark edge in skin tones: a guided filter keeps it, a plain blur would not
    let (w, h) = (32, 16);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = if x < w / 2 { [0.86, 0.67, 0.56] } else { [0.43, 0.33, 0.28] };
            let l = dec(c);
            img.px[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    let mut e = inst("skin_smoothing");
    setf(&mut e, "amount", 100.0);
    setf(&mut e, "texture", 0.0);
    let o = run("skin_smoothing", &e, &img, &cx());
    let step = |i: &Image| enc_px(i, w / 2 - 1, h / 2)[1] - enc_px(i, w / 2, h / 2)[1];
    // the same radius as a plain Gaussian, which is what an edge-preserving filter must beat
    let mut plain = img.clone();
    crate::effects::gaussian(&mut plain, 10.0, 10.0, true);
    assert!(step(&o) > step(&img) * 0.5, "the edge was blurred away: {} → {}", step(&img), step(&o));
    assert!(step(&o) > step(&plain) * 3.0, "no better than a Gaussian: {} vs {}", step(&o), step(&plain));
}

#[test]
fn skin_smoothing_show_mask_marks_the_skin_only() {
    let img = skin_and_blue(24, 8);
    let mut e = inst("skin_smoothing");
    set(&mut e, "show_mask", ParamValue::Bool(true));
    let o = run("skin_smoothing", &e, &img, &cx());
    assert!(enc_px(&o, 4, 4)[0] > 0.8, "skin is not in the mask: {:?}", enc_px(&o, 4, 4));
    assert!(enc_px(&o, 20, 4)[0] < 0.1, "the blue half is in the mask: {:?}", enc_px(&o, 20, 4));
    // Smooth Entire Image drops the mask
    set(&mut e, "whole_image", ParamValue::Bool(true));
    let o = run("skin_smoothing", &e, &img, &cx());
    assert!(enc_px(&o, 20, 4)[0] > 0.8, "the mask is not everywhere: {:?}", enc_px(&o, 20, 4));
}

#[test]
fn low_light_lifts_the_dark_side_and_keeps_the_lit_one() {
    // left half in deep shadow, right half lit; both the same orange hue
    let (w, h) = (48, 16);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = if x < w / 2 { [0.16, 0.08, 0.04] } else { [0.96, 0.48, 0.24] };
            let l = dec(c);
            img.px[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    let mut e = inst("low_light");
    setf(&mut e, "amount", 100.0);
    let o = run("low_light", &e, &img, &cx());
    let (dark_in, dark_out) = (enc_px(&img, 4, 8), enc_px(&o, 4, 8));
    let (lit_in, lit_out) = (enc_px(&img, w - 4, 8), enc_px(&o, w - 4, 8));
    assert!(dark_out[0] > dark_in[0] * 2.0, "shadow not lifted: {dark_in:?} → {dark_out:?}");
    // 0.96 gets a gain of 0.96^-0.85 ≈ 1.035: a lit pixel moves by a few percent at most
    assert!((lit_out[0] - lit_in[0]).abs() < 0.05, "lit side changed: {lit_in:?} → {lit_out:?}");
    // one gain for all channels: the hue (channel ratios) stays
    assert!(close(dark_out[1] / dark_out[0], 0.5, 0.02) && close(dark_out[2] / dark_out[0], 0.25, 0.02), "hue shifted: {dark_out:?}");
    // the lamp edge between the halves survives the smoothing of the illumination
    let step = enc_px(&o, w / 2, 8)[0] - enc_px(&o, w / 2 - 1, 8)[0];
    assert!(step > 0.1, "edge lost: {step}");
}

#[test]
fn low_light_caps_the_gain_in_near_black() {
    let img = solid(8, 8, [0.01, 0.01, 0.01]);
    let mut e = inst("low_light");
    setf(&mut e, "amount", 100.0);
    setf(&mut e, "max_gain", 200.0);
    let o = run("low_light", &e, &img, &cx());
    let v = enc_px(&o, 4, 4)[0];
    assert!(v <= 0.02 + 1e-3 && v > 0.015, "gain not capped at 2×: {v}");
    // Show Illumination draws the estimate, even with Amount at 0
    let mut e = inst("low_light");
    setf(&mut e, "amount", 0.0);
    set(&mut e, "show_illumination", ParamValue::Bool(true));
    let o = run("low_light", &e, &solid(8, 8, [0.5, 0.2, 0.1]), &cx());
    assert!(close(enc_px(&o, 4, 4)[1], 0.5, 0.01), "{:?}", enc_px(&o, 4, 4));
}

#[test]
fn film_gate_counts_exact_frame_boundaries_as_their_own_frame() {
    // ticks per frame at 25 fps and at 30000/1001 fps are whole numbers
    for (num, den) in [(25i64, 1i64), (24, 1), (30000, 1001), (60000, 1001), (50, 1)] {
        let tpf = cfa4_time::TICKS_PER_SECOND / num * den;
        let fps = num as f64 / den as f64;
        for n in 0..2000i64 {
            let t = cfa4_time::Tick(tpf * n);
            assert_eq!(super::distort::gate_frame(t.seconds(), fps), n as f64, "frame {n} at {num}/{den}");
            // the middle of the frame stays in it too
            assert_eq!(super::distort::gate_frame(cfa4_time::Tick(tpf * n + tpf / 2).seconds(), fps), n as f64);
        }
    }
    assert_eq!(super::distort::gate_frame(f64::NAN, 24.0), 0.0);
}

/// A horizontal ramp in display values from `a` (left) to `b` (right).
fn ramp(w: usize, h: usize, a: [f32; 3], b: [f32; 3]) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let t = x as f32 / (w - 1) as f32;
            let l = dec([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
            img.px[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    img
}

#[test]
fn auto_contrast_stretches_and_keeps_the_cast() {
    // a dull, bluish ramp
    let img = ramp(64, 4, [0.2, 0.25, 0.35], [0.6, 0.65, 0.75]);
    let o = run("auto_contrast", &inst("auto_contrast"), &img, &cx());
    let (l, r) = (enc_px(&o, 0, 2), enc_px(&o, 63, 2));
    assert!(l[0] < 0.02 && r[2] > 0.98, "not stretched: {l:?} … {r:?}");
    // one map for all channels: the blue cast is still there in the middle
    let m = enc_px(&o, 32, 2);
    assert!(m[2] - m[0] > 0.2, "cast removed: {m:?}");
    // Blend With Original 50 %: halfway between the input and the full correction (display space)
    let mut e = inst("auto_contrast");
    setf(&mut e, "blend", 50.0);
    let half = run("auto_contrast", &e, &img, &cx());
    let (i, f, h) = (enc_px(&img, 10, 2)[1], enc_px(&o, 10, 2)[1], enc_px(&half, 10, 2)[1]);
    assert!(close(h, (i + f) / 2.0, 2e-3), "blend: {i} {f} {h}");
}

#[test]
fn auto_levels_stretches_each_channel() {
    let img = ramp(64, 4, [0.2, 0.25, 0.35], [0.6, 0.65, 0.75]);
    let o = run("auto_levels", &inst("auto_levels"), &img, &cx());
    let (l, r, m) = (enc_px(&o, 0, 2), enc_px(&o, 63, 2), enc_px(&o, 32, 2));
    assert!(l[..3].iter().all(|v| *v < 0.02), "black not neutral: {l:?}");
    assert!(r[..3].iter().all(|v| *v > 0.98), "white not neutral: {r:?}");
    assert!((m[2] - m[0]).abs() < 0.03, "cast kept: {m:?}");
}

#[test]
fn auto_color_neutralises_the_ends_and_snaps_midtones() {
    // shadows and highlights carry a warm cast, a red patch sits in the middle
    let mut img = ramp(64, 8, [0.12, 0.08, 0.05], [0.95, 0.9, 0.82]);
    for y in 0..8 {
        for x in 28..36 {
            let l = dec([0.8, 0.2, 0.2]);
            img.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[l[0], l[1], l[2], 1.0]);
        }
    }
    let o = run("auto_color", &inst("auto_color"), &img, &cx());
    let (d, b) = (enc_px(&o, 0, 4), enc_px(&o, 63, 4));
    assert!(d[0].max(d[1]).max(d[2]) - d[0].min(d[1]).min(d[2]) < 0.03, "shadows not neutral: {d:?}");
    assert!(b[0].max(b[1]).max(b[2]) - b[0].min(b[1]).min(b[2]) < 0.03, "highlights not neutral: {b:?}");
    let red = enc_px(&o, 32, 4);
    assert!(red[0] > red[1] + 0.4, "the red patch lost its colour: {red:?}");

    // neutral black and white, bluish greys between: only Snap Neutral Midtones fixes the greys
    let mut img = solid(64, 8, [0.45, 0.5, 0.6]);
    for y in 0..8 {
        for (x, v) in [(0, 0.0), (1, 0.0), (62, 1.0), (63, 1.0)] {
            img.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[v, v, v, 1.0]);
        }
    }
    let mut e = inst("auto_color");
    setf(&mut e, "black_clip", 0.0);
    setf(&mut e, "white_clip", 0.0);
    let plain = enc_px(&run("auto_color", &e, &img, &cx()), 32, 4);
    assert!(plain[2] - plain[0] > 0.1, "midtones changed without the switch: {plain:?}");
    set(&mut e, "snap_neutral", ParamValue::Bool(true));
    let snapped = enc_px(&run("auto_color", &e, &img, &cx()), 32, 4);
    assert!((snapped[2] - snapped[0]).abs() < 0.02 && (snapped[1] - snapped[0]).abs() < 0.02, "grey not snapped: {snapped:?}");
}

#[test]
fn auto_effects_leave_a_flat_frame_alone() {
    // a flat frame has no range to stretch: no noise blown up, no change
    let img = solid(16, 16, [0.4, 0.3, 0.2]);
    for id in ["auto_color", "auto_contrast", "auto_levels"] {
        let o = run(id, &inst(id), &img, &cx());
        assert!(max_diff(&o, &img) < 1e-6, "{id} changed a flat frame");
    }
    // and an empty or fully transparent one
    for id in ["auto_color", "auto_contrast", "auto_levels"] {
        let mut z = Image::new(4, 4);
        crate::effects::apply(&mut z, &inst(id), &cx());
        assert!(z.px.iter().all(|v| *v == 0.0), "{id}");
        let mut none = Image::new(0, 0);
        crate::effects::apply(&mut none, &inst(id), &cx());
    }
}

#[test]
fn auto_contrast_smoothing_stops_at_a_scene_cut() {
    // a dark shot until 0.4 s, then a brighter one; the effect is looked at 0.5 s in
    fn cut(x: f64, _y: f64, t: f64) -> [f32; 3] {
        let u = (x / 63.0) as f32;
        let v = if t < 0.4 { 0.1 + 0.3 * u } else { 0.3 + 0.6 * u };
        let l = cfa4_color::srgb_to_linear(v);
        [l, l, l]
    }
    let env = ClipEnv { w: 64, h: 4, fps: 24.0, secs: 2.0, now: 0.5, key: 5, seq: (64, 4), pic: cut };
    let at = |smoothing: f64, scene: bool| {
        let mut e = inst("auto_contrast");
        setf(&mut e, "smoothing", smoothing);
        set(&mut e, "scene_detect", ParamValue::Bool(scene));
        let mut img = env.render(0.5, 1.0);
        crate::effects::apply(&mut img, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
        img
    };
    let alone = at(0.0, false);
    // the window reaches back into the dark shot and drags the correction off
    assert!(max_diff(&at(0.5, false), &alone) > 0.02, "smoothing had no effect");
    // Scene Detect keeps the window inside the current shot (all its frames are the same)
    assert!(max_diff(&at(0.5, true), &alone) < 1e-5, "smoothing crossed the cut");
}

/// Grey 0.5 with fresh noise every frame (±0.08 in display space).
fn noisy(x: f64, y: f64, t: f64) -> [f32; 3] {
    let f = (t * 24.0).round() as i64;
    let v = 0.5 + (hash01(x as i64, y as i64, f, 21) - 0.5) * 0.16;
    let l = cfa4_color::srgb_to_linear(v);
    [l, l, l]
}

fn display_std(img: &Image) -> f32 {
    let v: Vec<f32> = (0..img.h).flat_map(|y| (0..img.w).map(move |x| (x, y))).map(|(x, y)| enc_px(img, x, y)[0]).collect();
    let n = v.len().max(1) as f32;
    let mean = v.iter().sum::<f32>() / n;
    (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n).sqrt()
}

#[test]
fn temporal_denoise_settles_noise_that_changes_every_frame() {
    let env = ClipEnv { w: 48, h: 32, fps: 24.0, secs: 2.0, now: 1.0, key: 9, seq: (48, 32), pic: noisy };
    let src = env.render(1.0, 1.0);
    let mut e = inst("temporal_denoise");
    setf(&mut e, "amount", 100.0);
    // the noise (±0.08) is well inside a generous threshold: every neighbour counts
    setf(&mut e, "threshold", 30.0);
    let mut img = src.clone();
    crate::effects::apply(&mut img, &e, &FxCtx { seconds: 1.0, env: Some(&env), ..cx() });
    let (before, after) = (display_std(&src), display_std(&img));
    // five frames averaged: ideally √5 ≈ 2.2× quieter
    assert!(after < before / 1.8, "noise {before} → {after}");
    // Amount 0: untouched; no environment (adjustment layer, isolated render): untouched
    setf(&mut e, "amount", 0.0);
    let mut same = src.clone();
    crate::effects::apply(&mut same, &e, &FxCtx { seconds: 1.0, env: Some(&env), ..cx() });
    assert_eq!(max_diff(&same, &src), 0.0);
}

#[test]
fn temporal_denoise_does_not_ghost_moving_things() {
    fn moving(x: f64, _y: f64, t: f64) -> [f32; 3] {
        let v = if (x - t * 100.0).abs() < 4.0 { 1.0 } else { 0.05 };
        [v, v, v]
    }
    let env = ClipEnv { w: 96, h: 8, fps: 24.0, secs: 1.0, now: 0.5, key: 10, seq: (96, 8), pic: moving };
    let src = env.render(0.5, 1.0);
    let mut e = inst("temporal_denoise");
    setf(&mut e, "amount", 100.0);
    let mut img = src.clone();
    crate::effects::apply(&mut img, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    // the bar is at x ≈ 50 now and moves ~4 px a frame: no trail before or behind it
    assert!(max_diff(&img, &src) < 1e-3, "ghosting: {}", max_diff(&img, &src));
    // Show Motion: white where the bar moves, black where the frame stands still
    set(&mut e, "show_motion", ParamValue::Bool(true));
    let mut m = src.clone();
    crate::effects::apply(&mut m, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    assert!(enc_px(&m, 50, 4)[0] > 0.9, "bar not marked: {:?}", enc_px(&m, 50, 4));
    assert!(enc_px(&m, 10, 4)[0] < 0.05, "still area marked: {:?}", enc_px(&m, 10, 4));
}

#[test]
fn subspace_warp_trajectories_are_kept_on_disk_and_reused() {
    let (w, h) = (192, 128);
    let mk = |key: u64, pic: fn(f64, f64, f64) -> [f32; 3]| ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.25, key, seq: (w as u32, h as u32), pic };
    let dir = Scratch::new("subspace-reuse");
    let env = mk(0x5B11, parallax_shaky);
    let (first, _) = subspace_warp::trajectories_in(&env, 0.25, false, Some(&dir.0)).expect("analysis");
    assert!(!first.tracks.is_empty());
    assert_eq!(dir.files().len(), 1, "one file, no leftover temporary: {:?}", dir.files());
    // a fresh run (memory cleared) over a picture that would track nothing: the same media key
    // brings back the stored trajectories, exactly
    clear_stabilizer_cache();
    let blank = mk(0x5B11, |_, _, _| [0.4, 0.4, 0.4]);
    let (again, _) = subspace_warp::trajectories_in(&blank, 0.25, false, Some(&dir.0)).expect("loaded");
    assert_eq!(*again, *first, "loaded exactly as stored");
    // another setting, another file
    clear_stabilizer_cache();
    assert!(subspace_warp::trajectories_in(&env, 0.25, true, Some(&dir.0)).is_some());
    assert_eq!(dir.files().len(), 2);
    // without a folder nothing is written
    clear_stabilizer_cache();
    let none = Scratch::new("subspace-none");
    assert!(subspace_warp::trajectories_in(&env, 0.25, false, None).is_some());
    assert!(none.files().is_empty());
}

#[test]
fn subspace_warp_ignores_damaged_or_foreign_trajectory_files() {
    let (w, h) = (192, 128);
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.25, key: 0x5B12, seq: (w as u32, h as u32), pic: parallax_shaky };
    let dir = Scratch::new("subspace-damaged");
    let (good, _) = subspace_warp::trajectories_in(&env, 0.25, false, Some(&dir.0)).expect("analysis");
    let file = dir.files().pop().expect("stored");
    let bytes = std::fs::read(&file).unwrap();
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    // header: magic 8, key 8, w, h, frames, tracks (4 each), then 8 bytes per track
    let (frames, tracks) = (u32_at(&bytes, 24), u32_at(&bytes, 28) as usize);
    assert!(tracks > 0 && frames > 0);
    let mut cases: Vec<Vec<u8>> = vec![bytes[..bytes.len() - 5].to_vec(), Vec::new(), vec![7; 3]];
    let mut longer = bytes.clone();
    longer.extend_from_slice(&[0; 16]);
    cases.push(longer);
    let mut magic = bytes.clone();
    magic[0] ^= 0xFF;
    cases.push(magic);
    let mut nan = bytes.clone();
    let first_point = 32 + tracks * 8;
    nan[first_point..first_point + 8].copy_from_slice(&f64::NAN.to_le_bytes());
    cases.push(nan);
    // a track claiming to run past the last frame, a huge track count, an absurd frame size
    let mut past = bytes.clone();
    past[32 + 4..32 + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    cases.push(past);
    let mut many = bytes.clone();
    many[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
    cases.push(many);
    let mut wide = bytes.clone();
    wide[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    cases.push(wide);
    for bad in cases {
        std::fs::write(&file, &bad).unwrap();
        clear_stabilizer_cache();
        let (t, _) = subspace_warp::trajectories_in(&env, 0.25, false, Some(&dir.0)).expect("re-analysed");
        assert_eq!(*t, *good, "the analysis is deterministic");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "the damaged file was replaced by a good one");
    }
    // a file stored for another key is refused even under this name
    assert!(subspace_warp::decode(1, &bytes).is_none());
    assert!(subspace_warp::decode(u64::from_le_bytes(bytes[8..16].try_into().unwrap()), &bytes).is_some());
}

/// One stabilised frame (Smooth Motion, Stabilize Only) of the shaky clip, at the given size.
fn smooth_frame(method: u32, w: usize, h: usize, key: u64, edit: impl Fn(&mut EffectInstance)) -> Image {
    let now = 12.0 / 24.0;
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now, key, seq: (w as u32, h as u32), pic: shaky };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "result", ParamValue::Choice(0));
    set(&mut e, "framing", ParamValue::Choice(0));
    set(&mut e, "method", ParamValue::Choice(method));
    edit(&mut e);
    clear_stabilizer_cache();
    let mut img = env.render(now, 1.0);
    crate::effects::apply(&mut img, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
    img
}

fn mean_abs_diff(a: &Image, b: &Image) -> f64 {
    a.px.iter().zip(&b.px).map(|(x, y)| f64::from((x - y).abs())).sum::<f64>() / a.px.len().max(1) as f64
}

/// CFA4-STABILIZER-001 S5: `Crop Less <-> Smooth More` changes the result of every method.
#[test]
fn crop_less_changes_the_result_of_every_stabilizer_method() {
    for method in 0..4u32 {
        let key = 0x5A50 + u64::from(method);
        let loose = smooth_frame(method, 192, 128, key, |e| setf(e, "crop_less", 0.0));
        let tight = smooth_frame(method, 192, 128, key, |e| setf(e, "crop_less", 100.0));
        let d = mean_abs_diff(&loose, &tight);
        eprintln!("S5 crop_less, method {method}: mean difference {d:.5}");
        assert!(loose.px.iter().chain(&tight.px).all(|v| v.is_finite()), "method {method}");
        assert!(d > 1e-4, "method {method}: Crop Less has no effect ({d})");
    }
}

/// CFA4-STABILIZER-001 S5: `Detailed Analysis` analyses at 960 px instead of 480 px, so it only
/// matters for clips wider than 480 px; there it changes the result of every method.
#[test]
fn detailed_analysis_changes_the_result_of_every_method_on_a_wide_clip() {
    for method in 0..4u32 {
        let key = 0x5A60 + u64::from(method);
        let plain = smooth_frame(method, 960, 540, key, |_| {});
        let detailed = smooth_frame(method, 960, 540, key, |e| set(e, "detailed", ParamValue::Bool(true)));
        let d = mean_abs_diff(&plain, &detailed);
        eprintln!("S5 detailed, method {method}: mean difference {d:.6}");
        assert!(plain.px.iter().chain(&detailed.px).all(|v| v.is_finite()), "method {method}");
        assert!(d > 1e-6, "method {method}: Detailed Analysis has no effect ({d})");
    }
}

/// A static scene seen through a rolling shutter: the camera wobbles (a few px at ~7 Hz) and row `y`
/// is read `0.9 · y / 128` of a frame later than row 0, so the wobble bends the picture.
fn rolling_shaky(x: f64, y: f64, t: f64) -> [f32; 3] {
    let tt = t + 0.9 * (y / 128.0) / 24.0;
    let w = |f: f64, p: f64| (std::f64::consts::TAU * f * tt + p).sin();
    texture(x + 2.0 * w(7.0, 0.3) + 1.0 * w(11.0, 1.7), y + 1.2 * w(5.0, 0.9))
}

/// Frame-to-frame disagreement of the stabilised clip's interior (No Motion, Perspective).
fn rolling_error(method: u32, edit: impl Fn(&mut EffectInstance)) -> (f64, f64) {
    let (w, h) = (192, 128);
    let mk = |now: f64| ClipEnv { w, h, fps: 24.0, secs: 2.0, now, key: 0xA50 + u64::from(method), seq: (w as u32, h as u32), pic: rolling_shaky };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "result", ParamValue::Choice(1));
    set(&mut e, "framing", ParamValue::Choice(0));
    set(&mut e, "method", ParamValue::Choice(method));
    edit(&mut e);
    clear_stabilizer_cache();
    let frames: Vec<(Image, Image)> = [6usize, 13, 20, 27, 34, 41]
        .iter()
        .map(|&f| {
            let now = f as f64 / 24.0;
            let env = mk(now);
            let raw = env.render(now, 1.0);
            let mut st = raw.clone();
            crate::effects::apply(&mut st, &e, &FxCtx { seconds: now, env: Some(&env), ..cx() });
            (raw, st)
        })
        .collect();
    let interior = |a: &Image, b: &Image| {
        let (mut s, mut n) = (0.0f64, 0);
        for y in 24..h - 24 {
            for x in 24..w - 24 {
                s += (a.get(x, y)[0] - b.get(x, y)[0]).abs() as f64;
                n += 1;
            }
        }
        s / n as f64
    };
    let (mut raw_err, mut st_err) = (0.0, 0.0);
    for i in 1..frames.len() {
        raw_err += interior(&frames[0].0, &frames[i].0);
        st_err += interior(&frames[0].1, &frames[i].1);
    }
    (raw_err, st_err)
}

/// CFA4-STABILIZER-001 S6: Rolling Shutter Repair brings the frames of a rolling-shutter clip
/// closer to each other than the global-shutter Perspective method can.
#[test]
fn rolling_shutter_repair_straightens_a_clip_the_global_model_cannot() {
    let (raw, global) = rolling_error(2, |_| {});
    let (_, repaired) = rolling_error(2, |e| set(e, "rolling_shutter", ParamValue::Bool(true)));
    let (_, subspace) = rolling_error(3, |_| {});
    let (_, subspace_repaired) = rolling_error(3, |e| set(e, "rolling_shutter", ParamValue::Bool(true)));
    eprintln!(
        "S6 rolling shutter: raw {raw:.4}, perspective {global:.4}, with repair {repaired:.4}, subspace warp {subspace:.4}, with repair {subspace_repaired:.4}"
    );
    assert!(global < raw, "perspective {global} vs raw {raw}");
    assert!(repaired < global * 0.85, "repair {repaired} vs perspective {global}");
    // Subspace Warp is worse on this clip (its mesh does not follow the row-dependent skew); the repair helps it too
    assert!(subspace_repaired < subspace * 0.95, "subspace repair {subspace_repaired} vs {subspace}");
}

/// With Rolling Shutter Repair off (the default) the output is exactly what it was without the switch.
#[test]
fn rolling_shutter_repair_off_changes_nothing() {
    let a = smooth_frame(2, 192, 128, 0xA51, |_| {});
    let b = smooth_frame(2, 192, 128, 0xA51, |e| set(e, "rolling_shutter", ParamValue::Bool(false)));
    assert_eq!(a.px, b.px);
    let on = smooth_frame(2, 192, 128, 0xA51, |e| set(e, "rolling_shutter", ParamValue::Bool(true)));
    assert!(on.px.iter().all(|v| v.is_finite()));
}

static COUNTED_FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A picture that counts the frames drawn (one per frame: its first pixel).
fn counted(x: f64, y: f64, _: f64) -> [f32; 3] {
    if x == 0.5 && y == 0.5 {
        COUNTED_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    [0.5, 0.5, 0.5]
}

/// The analysis pool threads see the job's cancel flag (CFA4-STABILIZER-001, S8): a stopped
/// analysis decodes no more frames. Before,
/// only the calling thread knew the flag, so every frame was decoded before the stop was noticed.
#[test]
fn a_cancelled_stabilizer_analysis_decodes_no_more_frames() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let env = ClipEnv { w: 32, h: 24, fps: 24.0, secs: 2.0, now: 0.0, key: 8801, seq: (32, 24), pic: counted };
    clear_stabilizer_cache();
    COUNTED_FRAMES.store(0, Ordering::Relaxed);
    let stop = std::sync::Arc::new(AtomicBool::new(true));
    let path = cfa4_media::cancel::with_cancel(&stop, || temporal::stabilizer_path(&env, 0.0, cfa4_project::TrackMethod::Position, false));
    assert!(path.is_none(), "a cancelled analysis gives no path");
    assert_eq!(COUNTED_FRAMES.load(Ordering::Relaxed), 0, "no frame is decoded after the stop");

    // not cancelled: every frame is decoded once and the progress reaches the total
    COUNTED_FRAMES.store(0, Ordering::Relaxed);
    let running = std::sync::Arc::new(AtomicBool::new(false));
    let path = cfa4_media::cancel::with_cancel(&running, || temporal::stabilizer_path(&env, 0.0, cfa4_project::TrackMethod::Position, false));
    assert!(path.is_some());
    assert_eq!(COUNTED_FRAMES.load(Ordering::Relaxed), 48);
    // (the progress counter is one per process, so other analyses running beside this test may
    // move it: only that it counts something is checked here; the engine test pins the numbers)
    assert!(crate::vfx::analysis_progress().1 > 0);
}

#[test]
fn extreme_long_shadow_and_glint_lengths_finish() {
    let mut img = Image::new(16, 16);
    img.px[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    // an infinite Long Shadow length used to keep its doubling loop running forever
    for len in [f64::INFINITY, f64::MAX, 1e30] {
        for id in ["long_shadow", "glint"] {
            let mut e = inst(id);
            setf(&mut e, "length", len);
            let o = run(id, &e, &img, &cx());
            assert!(o.px.iter().all(|v| !v.is_nan()), "{id} at {len}");
        }
    }
}

/// A length beyond the picture's extent still sets the weighting: only the work is capped.
#[test]
fn lengths_past_the_picture_keep_their_fade_and_weighting() {
    let mut img = Image::new(16, 16);
    img.px[(8 * 16 + 8) * 4..(8 * 16 + 8) * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    let render = |id: &str, len: f64| {
        let mut e = inst(id);
        setf(&mut e, "length", len);
        run(id, &e, &img, &cx())
    };
    let total = |o: &Image| o.px.iter().map(|&v| v as f64).sum::<f64>();
    // 32 is the extent of this 16 x 16 picture
    let (shadow_320, shadow_far) = (total(&render("long_shadow", 320.0)), total(&render("long_shadow", 1e9)));
    assert!(shadow_320 > 0.9 * shadow_far, "fade over the requested 320 px ({shadow_320}) must stay near the unfaded shadow ({shadow_far})");
    assert!(shadow_320 < shadow_far, "the fade still follows the requested length: {shadow_320} vs {shadow_far}");
    let (glint_32, glint_320) = (total(&render("glint", 32.0)), total(&render("glint", 320.0)));
    assert!((glint_32 - glint_320).abs() > 0.01 * glint_32.abs(), "glint weighting follows the requested length: {glint_32} vs {glint_320}");
}

/// #1381: the stabilizer's analysis kept the pyramid of every frame of the clip until all steps
/// were known, so a long clip took tens of gigabytes. It now works through the clip a block at a
/// time and gives the same steps whatever the block size.
mod stabilizer_analysis {
    use super::super::temporal::{ANALYSIS_BLOCK, chunked_steps};
    use cfa4_geom::Affine;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A decoded frame that counts how many exist at once.
    struct Frame<'a> {
        id: usize,
        w: usize,
        live: &'a AtomicUsize,
        most: &'a AtomicUsize,
    }
    impl<'a> Frame<'a> {
        fn new(id: usize, w: usize, live: &'a AtomicUsize, most: &'a AtomicUsize) -> Self {
            most.fetch_max(live.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            Frame { id, w, live, most }
        }
    }
    impl Drop for Frame<'_> {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::SeqCst);
            let _ = self.most;
        }
    }

    /// Steps of an `n`-frame clip where frames in `missing` can't be read and frames from
    /// `narrow_from` on are narrower. Returns the steps, the size, and the most frames alive at once.
    fn run(n: usize, block: usize, missing: &[usize], narrow_from: usize) -> (Option<(Vec<Affine>, (usize, usize), bool)>, usize) {
        let (live, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let r = chunked_steps(
            n,
            block,
            |k| (!missing.contains(&k)).then(|| Frame::new(k, if k >= narrow_from { 30 } else { 40 }, &live, &most)),
            |f: &Frame<'_>| (f.w, 10 + f.w),
            // a step that tells which two frames it joins
            |a: &Frame<'_>, b: &Frame<'_>, d| Affine::translate((a.id * 1000 + b.id) as f64, (d.0 * 7 + d.1) as f64),
            || false,
        );
        assert_eq!(live.load(Ordering::SeqCst), 0, "every frame is dropped");
        (r, most.load(Ordering::SeqCst))
    }

    #[test]
    fn the_steps_do_not_depend_on_the_block_size() {
        let (reference, _) = run(37, 1000, &[], 1000);
        let (steps, size) = reference.map(|(s, d, _)| (s, d)).unwrap();
        assert_eq!((steps.len(), size), (36, (40, 50)));
        for block in [1, 2, 3, 5, 8, 36, 37, 38] {
            let (r, _) = run(37, block, &[], 1000);
            let (s, d, _) = r.unwrap();
            assert_eq!(d, size, "block {block}");
            assert_eq!(s.len(), steps.len(), "block {block}");
            assert!(s.iter().zip(&steps).all(|(a, b)| (a.e - b.e).abs() < 1e-12 && (a.f - b.f).abs() < 1e-12), "block {block}");
        }
    }

    #[test]
    fn unreadable_and_resized_frames_give_identity_steps_and_the_first_size_is_used() {
        // frames 0..=2 can't be read, so the size comes from frame 3; 6 is unreadable too; from
        // frame 8 on the frames are narrower than their neighbour
        let missing = [0, 1, 2, 6];
        for block in [1, 3, 4, 100] {
            let (r, _) = run(12, block, &missing, 8);
            let (steps, size, complete) = r.unwrap();
            assert!(!complete);
            assert_eq!(size, (40, 50), "block {block}");
            assert_eq!(steps.len(), 11);
            let identity: Vec<bool> = steps.iter().map(|s| s.e == 0.0 && s.f == 0.0).collect();
            // steps 0..=2 touch an unreadable frame, 3 and 4 are real, 5 and 6 touch frame 6, 7 joins
            // frames of different widths, 8..=10 are real again
            assert_eq!(identity, [true, true, true, false, false, true, true, true, false, false, false], "block {block}: {identity:?}");
            assert_eq!(steps[3].e, 3004.0, "block {block}");
        }
    }

    #[test]
    fn a_clip_with_no_readable_frame_has_no_analysis() {
        let (r, _) = run(5, 2, &[0, 1, 2, 3, 4], 100);
        assert!(r.is_none());
    }

    #[test]
    fn only_a_block_of_frames_is_alive_at_once() {
        let (r, most) = run(2_000, ANALYSIS_BLOCK, &[], 100_000);
        assert_eq!(r.unwrap().0.len(), 1_999);
        assert!(most <= ANALYSIS_BLOCK + 1, "{most} frames alive at once for a block of {ANALYSIS_BLOCK}");
        // reading every frame first, as the analysis did, would have held all of them
        let (_, all) = run(300, 300, &[], 100_000);
        assert!(all > 250, "{all}");
    }

    #[test]
    fn cancelling_stops_the_analysis() {
        let calls = AtomicUsize::new(0);
        let r = chunked_steps(1_000, 10, Some, |_: &usize| (1, 1), |_: &usize, _: &usize, _| Affine::IDENTITY, || calls.fetch_add(1, Ordering::SeqCst) >= 12);
        assert!(r.is_none());
    }
}

#[test]
fn camera_3d_method_stabilises_or_falls_back_and_never_breaks_the_other_methods() {
    let (raw, sub) = stabilise_frames(3, parallax_shaky, 0x5B10);
    let (_, cam) = stabilise_frames(4, parallax_shaky, 0x5B10);
    eprintln!("3-D camera test: raw {raw}, subspace {sub}, 3-D camera {cam}, fallback {:?}", camera_fallback());
    assert!(cam.is_finite() && cam < raw * 0.5, "3-D camera {cam} vs raw {raw}");
    // the Field of View is read by the 3-D method only: the others render the same for any value
    let (w, h) = (96, 64);
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.5, key: 0x5B11, seq: (w as u32, h as u32), pic: parallax_shaky };
    for method in [1u32, 2, 3] {
        let mut e = inst("warp_stabilizer");
        set(&mut e, "method", ParamValue::Choice(method));
        let render = |e: &EffectInstance| {
            clear_stabilizer_cache();
            let mut st = env.render(0.5, 1.0);
            crate::effects::apply(&mut st, e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
            st
        };
        let a = render(&e);
        setf(&mut e, "fov", 120.0);
        assert_eq!(a.px, render(&e).px, "method {method} ignores Field of View");
    }
}

#[test]
fn camera_3d_method_falls_back_on_a_steady_clip_and_keeps_it_still() {
    fn steady(x: f64, y: f64, _t: f64) -> [f32; 3] {
        texture(x, y)
    }
    let (w, h) = (192, 128);
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.5, key: 0x5B12, seq: (w as u32, h as u32), pic: steady };
    let mut e = inst("warp_stabilizer");
    set(&mut e, "method", ParamValue::Choice(4));
    set(&mut e, "framing", ParamValue::Choice(0));
    clear_stabilizer_cache();
    let raw = env.render(0.5, 1.0);
    let mut st = raw.clone();
    crate::effects::apply(&mut st, &e, &FxCtx { seconds: 0.5, env: Some(&env), ..cx() });
    let worst = (8..h - 8).flat_map(|y| (8..w - 8).map(move |x| (x, y))).map(|(x, y)| (raw.get(x, y)[0] - st.get(x, y)[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.02, "a steady shot moved by {worst}");
    assert!(camera_fallback().is_some(), "no parallax: the Subspace Warp's smoothing is used");
    assert!(st.px.iter().all(|v| v.is_finite()));
}

#[test]
fn camera_path_file_round_trips_and_refuses_anything_else() {
    use crate::camera_path::{CameraPath, Step};
    let id = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let p = CameraPath {
        rotations: vec![id; 3],
        centers: vec![[0.0; 3], [0.1, 0.0, 0.2], [0.2, 0.1, 0.4]],
        steps: vec![Step { ok: true, low_parallax: false, inliers: 40, scale: 1.0 }, Step { ok: false, low_parallax: true, inliers: 3, scale: 0.5 }],
    };
    let key = 0xABCDu64;
    let b = subspace_warp::encode_camera(key, &p);
    let back = subspace_warp::decode_camera(key, &b).expect("round trip");
    assert_eq!((back.rotations, back.centers, back.steps), (p.rotations.clone(), p.centers.clone(), p.steps.clone()));
    assert!(subspace_warp::decode_camera(key + 1, &b).is_none(), "another key");
    for cut in [0, 7, 8, 15, 20, b.len() - 1] {
        assert!(subspace_warp::decode_camera(key, &b[..cut]).is_none(), "truncated at {cut}");
    }
    let mut long = b.clone();
    long.push(0);
    assert!(subspace_warp::decode_camera(key, &long).is_none(), "trailing bytes");
    let mut nan = b.clone();
    nan[20..28].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(subspace_warp::decode_camera(key, &nan).is_none(), "non-finite number");
    let mut huge = b.clone();
    huge[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(subspace_warp::decode_camera(key, &huge).is_none(), "absurd frame count");
    let mut flag = b;
    let last_flags = flag.len() - 14;
    flag[last_flags] = 7;
    assert!(subspace_warp::decode_camera(key, &flag).is_none(), "bad flag byte");
}

/// A camera that shakes sideways in front of two walls at different depths (the near one moves
/// three times as far as the far one): a scene a single homography cannot follow, with a real
/// translation parallax for the 3-D path.
fn two_walls_shaky(x: f64, y: f64, t: f64) -> [f32; 3] {
    let f = (t * 24.0).round() as i64;
    let r = |i: i64| hash01(f, i, 0, 9) as f64 - 0.5;
    if x < 96.0 { texture(x + r(0) * 18.0, y + r(1) * 18.0) } else { texture(x + r(0) * 6.0 + 400.0, y + r(1) * 6.0 + 400.0) }
}

#[test]
fn camera_3d_method_uses_the_3d_path_on_a_clip_with_translation_parallax() {
    let (raw, sub) = stabilise_frames(3, two_walls_shaky, 0x5B20);
    let (_, cam) = stabilise_frames(4, two_walls_shaky, 0x5B20);
    // measured: raw 0.147, subspace 0.067, 3-D camera 0.109. On this rendered clip the 3-D path is
    // used (no fallback) and still stabilises, but does not beat the Subspace Warp: the seam between
    // the walls is fixed on screen, which no camera model explains. The pair-level gain is in
    // `camera_warp`'s tests; real footage is an R1.15 row.
    assert!(camera_fallback().is_none(), "the 3-D path is used");
    assert!(cam < raw * 0.85, "3-D camera {cam} vs raw {raw} (subspace {sub})");
}

#[test]
fn camera_path_is_stored_once_reused_and_healed_when_the_file_is_damaged() {
    let (w, h) = (192, 128);
    let env = ClipEnv { w, h, fps: 24.0, secs: 1.0, now: 0.25, key: 0x5B30, seq: (w as u32, h as u32), pic: two_walls_shaky };
    let dir = Scratch::new("camera");
    clear_stabilizer_cache();
    let (tr, _) = subspace_warp::trajectories_in(&env, 0.25, false, Some(&dir.0)).expect("trajectories");
    let cam = |d: Option<&std::path::Path>| subspace_warp::camera_path_in(&env, &tr, 50.0, false, false, d).expect("camera path");
    let first = cam(Some(&dir.0));
    let camera_files =
        || dir.files().into_iter().filter(|f| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("stabilizer-camera-"))).collect::<Vec<_>>();
    assert_eq!(camera_files().len(), 1, "one camera file: {:?}", dir.files());
    // a fresh run reads the stored path back exactly; another field of view is another file
    clear_stabilizer_cache();
    let again = cam(Some(&dir.0));
    assert_eq!((&again.rotations, &again.centers, &again.steps), (&first.rotations, &first.centers, &first.steps));
    let other = subspace_warp::camera_path_in(&env, &tr, 70.0, false, false, Some(&dir.0)).expect("another field of view");
    assert_eq!(other.rotations.len(), first.rotations.len());
    assert_eq!(camera_files().len(), 2);
    // a damaged file is re-estimated and healed
    let file = camera_files().remove(0);
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, &good[..good.len() - 3]).unwrap();
    clear_stabilizer_cache();
    let healed = cam(Some(&dir.0)).clone();
    assert_eq!(healed.rotations.len(), first.rotations.len());
    assert!(std::fs::read(&file).unwrap().len() >= good.len() - 3);
    // without a folder nothing is written
    clear_stabilizer_cache();
    let none = Scratch::new("camera-none");
    let _ = cam(None);
    assert!(none.files().is_empty());
}

#[test]
fn camera_3d_plan_time_is_measured_on_a_300_frame_clip() {
    let (w, h) = (192, 128);
    let env = ClipEnv { w, h, fps: 24.0, secs: 12.0, now: 6.0, key: 0x5B40, seq: (w as u32, h as u32), pic: two_walls_shaky };
    let mut e = inst("warp_stabilizer");
    let mut time = |method: u32| {
        set(&mut e, "method", ParamValue::Choice(method));
        clear_stabilizer_cache();
        let mut st = env.render(6.0, 1.0);
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: 6.0, env: Some(&env), ..cx() }); // warms the analysis
        let t = std::time::Instant::now();
        // the plan (smoothing, meshes) is what a method adds on top of the shared analysis
        subspace_warp::drop_plans();
        let mut st = env.render(6.0, 1.0);
        crate::effects::apply(&mut st, &e, &FxCtx { seconds: 6.0, env: Some(&env), ..cx() });
        t.elapsed().as_secs_f64()
    };
    let (sub, cam) = (time(3), time(4));
    // the camera path is estimated once per clip and setting, then kept (memory and disk)
    let (tr, _) = subspace_warp::trajectories_in(&env, 6.0, false, None).expect("trajectories");
    let t = std::time::Instant::now();
    let path = crate::camera_path::estimate(&tr, 50.0, &|| false).expect("path");
    let est = t.elapsed().as_secs_f64();
    eprintln!(
        "S7e: 288 frames at 192x128: first plan+frame subspace {sub:.3} s, 3-D camera {cam:.3} s (path already estimated); camera path estimate {est:.3} s for {} frames",
        path.rotations.len()
    );
    assert!(sub.is_finite() && cam.is_finite() && est.is_finite());
}

#[test]
fn minimax_grows_and_shrinks_a_dot() {
    let mut img = solid(9, 9, [0.0; 3]);
    img.px[(4 * 9 + 4) * 4..][..3].copy_from_slice(&[1.0; 3]);
    let with = |operation: u32, direction: u32, radius: f64| {
        let mut e = inst("minimax");
        setf(&mut e, "radius", radius);
        e.params.get_mut("operation").unwrap().value = ParamValue::Choice(operation);
        e.params.get_mut("direction").unwrap().value = ParamValue::Choice(direction);
        let o = run("minimax", &e, &img, &cx());
        o.px.as_chunks::<4>().0.iter().filter(|p| p[0] > 0.5).count()
    };
    assert_eq!(with(1, 0, 2.0), 25);
    assert_eq!(with(1, 1, 2.0), 5);
    assert_eq!(with(1, 2, 3.0), 7);
    assert_eq!(with(0, 0, 1.0), 0);
    assert_eq!(with(3, 0, 2.0), 1, "closing keeps the dot");
    assert_eq!(with(1, 0, 0.0), 1);
    assert_eq!(with(1, 0, 1.0e9), 81);
}

#[test]
fn minimax_matches_the_plain_window_search() {
    let img = picture(23, 17);
    for radius in [1usize, 3, 8, 30] {
        let mut e = inst("minimax");
        setf(&mut e, "radius", radius as f64);
        let out = run("minimax", &e, &img, &cx());
        for y in 0..17usize {
            for x in 0..23usize {
                for c in 0..4 {
                    let mut want = 0.0f32;
                    for yy in y.saturating_sub(radius)..=(y + radius).min(16) {
                        for xx in x.saturating_sub(radius)..=(x + radius).min(22) {
                            want = want.max(img.px[(yy * 23 + xx) * 4 + c]);
                        }
                    }
                    assert_eq!(out.px[(y * 23 + x) * 4 + c], want, "r={radius} at {x},{y},{c}");
                }
            }
        }
    }
}

#[test]
fn bilateral_blur_smooths_noise_and_keeps_edges() {
    // two flat halves with a small checker pattern on each
    let mut img = Image::new(32, 8);
    for (i, p) in img.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % 32, i / 32);
        let v = if x < 16 { 0.2 } else { 0.8 } + if (x + y) % 2 == 0 { 0.02 } else { -0.02 };
        let l = dec([v; 3]);
        *p = [l[0], l[1], l[2], 1.0];
    }
    let mut e = inst("bilateral_blur");
    setf(&mut e, "radius", 4.0);
    let out = run("bilateral_blur", &e, &img, &cx());
    for (x, want) in [(8, 0.2), (15, 0.2), (16, 0.8), (24, 0.8)] {
        let p = enc_px(&out, x, 4);
        assert!(close(p[0], want, 6e-3), "{x}: {p:?}");
    }
    setf(&mut e, "radius", 0.0);
    assert_eq!(run("bilateral_blur", &e, &img, &cx()).px, img.px);
}
