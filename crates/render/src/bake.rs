//! Baking a clip's per-pixel colour operations into a 3D LUT ("grade as LUT").
//!
//! The grid runs through the same effect code as a render, so the LUT holds what the clip's
//! colour effects do to the signal. Its input and output are the grading signal Lumetri's LUT
//! slots read (see [`cfa4_color::GradeSpace`]; HDR sequences use the default HDR White), so the
//! file can be put back as an Input LUT. Operations that depend on the neighbouring pixels, the
//! position in the frame or time cannot be a LUT: they are left out and reported.

use cfa4_color::{GradeSpace, Lut3d, grade::DEFAULT_HDR_WHITE_NITS};
use cfa4_project::{EffectInstance, MaskMode, Param, ParamValue, Project, Sequence, TrackItem};
use cfa4_time::Tick;

use crate::effects::{self, FxCtx};
use crate::image::Image;

/// The video effects that are baked.
const BAKED: [&str; 3] = ["lumetri", "asc_cdl", "tint"];

/// Something of the clip the LUT does not hold (or holds only for one frame).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The effect id.
    pub effect: String,
    /// `not_color` (the whole effect), `mask` (the whole effect), `vignette`, `sharpen`,
    /// `hsl_denoise`, `hsl_blur`, `hsl_show_mask` (that part of Lumetri), or `keyframes` (baked
    /// with the values of the current frame).
    pub reason: &'static str,
}

/// A baked grade.
#[derive(Clone, Debug)]
pub struct Baked {
    pub lut: Lut3d,
    /// The effects that went into the LUT, in order.
    pub baked: Vec<String>,
    pub skipped: Vec<Skipped>,
}

/// Switch off the parts of a Lumetri instance a LUT cannot hold, reporting those in use.
fn per_pixel_lumetri(e: &mut EffectInstance, t: Tick, skipped: &mut Vec<Skipped>) {
    let on = |e: &EffectInstance, id: &str, default: bool| e.param(id).and_then(|p| p.value.as_bool()).unwrap_or(default);
    let mut note = |reason| skipped.push(Skipped { effect: "lumetri".into(), reason });
    let parts: [(&str, &str, bool); 4] = [
        ("vignette", "vignette_amount", on(e, "vignette_on", true)),
        ("sharpen", "sharpen", on(e, "creative_on", true)),
        ("hsl_denoise", "hsl_denoise", on(e, "hsl_on", false)),
        ("hsl_blur", "hsl_blur", on(e, "hsl_on", false)),
    ];
    let mut off = Vec::new();
    for (reason, id, section_on) in parts {
        if section_on && e.f64_at(id, t).abs() > 1e-3 {
            note(reason);
        }
        off.push((id, ParamValue::Float(0.0)));
    }
    if on(e, "hsl_on", false) && matches!(e.param("hsl_show_mask").map(|p| &p.value), Some(ParamValue::Choice(c)) if *c != 0) {
        note("hsl_show_mask");
    }
    off.push(("hsl_show_mask", ParamValue::Choice(0)));
    for (id, v) in off {
        e.params.insert(id.to_string(), Param::new(v));
    }
}

/// Bake the colour effects of `clip` as they are at media time `t` into a `size`³ cube.
/// `None` when the clip has no colour effect to bake.
pub fn bake_grade(project: &Project, sequence: &Sequence, clip: &TrackItem, t: Tick, size: usize) -> Option<Baked> {
    let mut skipped = Vec::new();
    let mut chain = Vec::new();
    for e in clip.effects.iter().filter(|e| e.enabled && e.def().is_some_and(|d| !d.intrinsic) && !cfa4_project::graphic::is_layer(e)) {
        if !BAKED.contains(&e.effect.as_str()) {
            skipped.push(Skipped { effect: e.effect.clone(), reason: "not_color" });
            continue;
        }
        // a masked effect changes only part of the picture: applying it everywhere would be wrong
        if e.masks.iter().any(|m| m.mode != MaskMode::None) {
            skipped.push(Skipped { effect: e.effect.clone(), reason: "mask" });
            continue;
        }
        let mut e = e.clone();
        if e.params.values().any(Param::is_animated) {
            skipped.push(Skipped { effect: e.effect.clone(), reason: "keyframes" });
        }
        if e.effect == "lumetri" {
            per_pixel_lumetri(&mut e, t, &mut skipped);
        }
        chain.push(e);
    }
    if chain.is_empty() {
        return None;
    }
    let working = sequence.settings.color.working;
    let gs = GradeSpace::new(working, DEFAULT_HDR_WHITE_NITS);
    let grid = Lut3d::identity(size);
    // one row per blue slice: any layout does, the baked operations are per pixel
    let mut img = Image::new(size * size, size);
    for (px, c) in img.px.chunks_exact_mut(4).zip(&grid.data) {
        let lin = gs.decode(*c);
        px.copy_from_slice(&[lin[0], lin[1], lin[2], 1.0]);
    }
    let cx = FxCtx {
        t,
        px_scale: 1.0,
        mask_scale: 1.0,
        seconds: (t - clip.start).seconds(),
        timecode: "",
        clip_name: &clip.name,
        project: Some(project),
        env: None,
        frame_rate: sequence.settings.frame_rate.as_f64(),
        working,
    };
    for e in &chain {
        effects::apply(&mut img, e, &cx);
    }
    // six decimals, as `.cube` text has: finer digits are noise and would make a 65³ file too
    // large to import
    let tidy = |v: f32| if v.is_finite() { ((f64::from(v) * 1e6).round() / 1e6) as f32 } else { 0.0 };
    let data = img.px.chunks_exact(4).map(|p| gs.encode([p[0], p[1], p[2]]).map(tidy)).collect();
    let lut = Lut3d { data, ..grid };
    Some(Baked { lut, baked: chain.into_iter().map(|e| e.effect).collect(), skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_color::{Lut, WorkingSpace};
    use cfa4_project::{ItemKind, Label, SequenceSettings, TrackKind, find_effect};
    use cfa4_time::{FrameRate, TimeRange};

    fn effect(id: &str, params: &[(&str, ParamValue)]) -> EffectInstance {
        let mut e = find_effect(id).unwrap().instance();
        for (k, v) in params {
            e.params.insert((*k).to_string(), Param::new(v.clone()));
        }
        e
    }

    /// A sequence with one clip (an adjustment layer: the bake reads only its effects).
    fn clip_with(effects: Vec<EffectInstance>) -> (Project, Sequence, TrackItem) {
        let rate = FrameRate::FPS_24;
        let mut p = Project::new("bake");
        let seq = p.new_sequence("s", SequenceSettings { width: 320, height: 180, frame_rate: rate, ..Default::default() }, 1, 0, None);
        let kind = ItemKind::AdjustmentLayer { width: 320, height: 180, rate, duration: rate.tick_of(48) };
        let item = p.add_item("a", Label::Lavender, kind, None);
        let mut clip = p.make_track_item(item, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, rate.tick_of(48)), rate).unwrap();
        clip.effects = effects;
        let seq = p.sequence(seq).unwrap().clone();
        (p, seq, clip)
    }

    fn graded() -> Vec<EffectInstance> {
        let f = ParamValue::Float;
        vec![
            effect("lumetri", &[("exposure", f(0.4)), ("temperature", f(20.0)), ("contrast", f(25.0)), ("saturation", f(120.0))]),
            effect("asc_cdl", &[("r_slope", f(1.1)), ("g_offset", f(-0.03)), ("b_power", f(1.2)), ("saturation", f(0.9))]),
            effect("tint", &[("amount", f(20.0))]),
        ]
    }

    /// A picture with smooth ramps and saturated patches, in the grading signal.
    fn picture(gs: GradeSpace) -> Image {
        let (w, h) = (96, 64);
        let mut img = Image::new(w, h);
        for (i, px) in img.px.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
            let lin = gs.decode([x, y, ((i * 37) % 101) as f32 / 100.0]);
            px.copy_from_slice(&[lin[0], lin[1], lin[2], 1.0]);
        }
        img
    }

    fn srgb8(img: &Image, gs: GradeSpace) -> Vec<u8> {
        img.px.chunks_exact(4).flat_map(|p| gs.encode([p[0], p[1], p[2]]).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
    }

    #[test]
    fn a_baked_65_cube_matches_the_direct_render() {
        let (project, seq, clip) = clip_with(graded());
        let baked = bake_grade(&project, &seq, &clip, Tick(0), 65).unwrap();
        assert_eq!(baked.baked, ["lumetri", "asc_cdl", "tint"]);
        assert!(baked.skipped.is_empty(), "{:?}", baked.skipped);
        let gs = GradeSpace::new(WorkingSpace::Rec709, DEFAULT_HDR_WHITE_NITS);
        let cx = FxCtx {
            t: Tick(0),
            px_scale: 1.0,
            mask_scale: 1.0,
            seconds: 0.0,
            timecode: "",
            clip_name: "",
            project: Some(&project),
            env: None,
            frame_rate: 25.0,
            working: WorkingSpace::Rec709,
        };
        let mut direct = picture(gs);
        for e in &clip.effects {
            effects::apply(&mut direct, e, &cx);
        }
        let lut = Lut::from_cube(baked.lut);
        let mut via = picture(gs);
        via.map_rgb(|c, _, _| gs.decode(lut.apply(gs.encode(c).map(|v| v.clamp(0.0, 1.0)))));
        let de = cfa4_metrics::delta_e_srgb8(&srgb8(&direct, gs), &srgb8(&via, gs), direct.w, direct.h, 3).unwrap();
        assert!(de.mean <= 1.0, "mean ΔE2000 {}", de.mean);
    }

    #[test]
    fn parts_a_lut_cannot_hold_are_left_out_and_listed() {
        let f = ParamValue::Float;
        let mut lumetri = effect("lumetri", &[("exposure", f(0.5)), ("vignette_amount", f(-2.0)), ("sharpen", f(50.0))]);
        let plain = bake_grade_of(vec![effect("lumetri", &[("exposure", f(0.5))])]);
        let mut animated = Param::new(f(0.5));
        animated.put_keyframe(Tick(0), f(0.5));
        lumetri.params.insert("exposure".into(), animated);
        let blur = effect("gaussian_blur", &[]);
        let b = bake_grade_of(vec![lumetri, blur]);
        let reasons: Vec<_> = b.skipped.iter().map(|s| (s.effect.as_str(), s.reason)).collect();
        assert_eq!(reasons, [("lumetri", "keyframes"), ("lumetri", "vignette"), ("lumetri", "sharpen"), ("gaussian_blur", "not_color")]);
        assert_eq!(b.lut.data, plain.lut.data, "vignette and sharpening do not reach the LUT");

        let (project, seq, clip) = clip_with(vec![effect("gaussian_blur", &[])]);
        assert!(bake_grade(&project, &seq, &clip, Tick(0), 17).is_none());
    }

    fn bake_grade_of(e: Vec<EffectInstance>) -> Baked {
        let (project, seq, clip) = clip_with(e);
        bake_grade(&project, &seq, &clip, Tick(0), 17).unwrap()
    }
}
