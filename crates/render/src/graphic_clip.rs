//! Graphic clips: text and shape layers drawn as vectors straight into the output (no resampling),
//! with fill, up to two strokes (outer / centre / inner), a background box and a drop shadow.
//! Each layer is rasterised into a tight premultiplied linear-light image that is cached while
//! the layer and its transform stay the same.
//!
//! [`item_layer_specs`] evaluates a graphic clip's layers the way they are shown: keyframes read
//! through Responsive Design – Time, per-character style runs, responsive pins resolved (pinned
//! layers move, pinned shapes resize), and the roll / crawl offset applied to every layer.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use crate::blend::Blend;
use cfa4_geom::{Affine, Vec2};
use cfa4_project::graphic::{LayerContent, LayerSpec, LinearGradient, Reveal, ShapeProps, Stroke, StrokeStyle, TextProps, eval_layer};
use cfa4_project::graphic_design::{GraphicMeta, PinNode, remap_time, resolve_pins, roll_offset};
use cfa4_project::{EffectInstance, TrackItem};
use cfa4_text::charfx::{self, CharAnim, GlyphFx, Order, Unit};
use cfa4_text::raster::{Xform, apply, fill_into, xform_scale};
use cfa4_text::{Align, Caps, Layout, Mask, ParagraphStyle, StrokeKind, StyleRun, TextStyle, Warp, WarpFrame, layout_rich, mask, render, warp};
use cfa4_time::Tick;
use rayon::prelude::*;

use crate::graphics::{premul_linear, premul_linear_lerp};
use crate::image::Image;
use crate::open_line::OpenLines;

/// f64 affine → the text crate's f32 transform.
pub fn xform(a: &Affine) -> Xform {
    [a.a as f32, a.b as f32, a.c as f32, a.d as f32, a.e as f32, a.f as f32]
}

/// Layer pixels → graphic canvas pixels (position / anchor / scale / rotation).
pub fn layer_matrix(spec: &LayerSpec) -> Affine {
    let t = &spec.transform;
    let own = Affine::motion(t.position, t.scale, t.rotation, t.anchor);
    // a group member also moves with its group (F10-C19c)
    spec.parent.map_or(own, |p| p.then_apply(&own))
}

/// Text style + paragraph style of a text layer.
pub fn text_styles(t: &TextProps) -> (TextStyle, ParagraphStyle) {
    (
        TextStyle {
            family: if t.font.is_empty() { cfa4_text::fonts::DEFAULT_FAMILY.into() } else { t.font.clone() },
            style: if t.style.is_empty() { "Regular".into() } else { t.style.clone() },
            size: t.size,
            tracking: t.tracking,
            kerning: t.kerning,
            ligatures: t.ligatures,
            baseline_shift: t.baseline_shift,
            faux_bold: t.faux_bold,
            faux_italic: t.faux_italic,
            caps: caps_of(t.caps),
            underline: t.underline,
            strikethrough: t.strikethrough,
        },
        ParagraphStyle {
            align: match t.align {
                1 => Align::Center,
                2 => Align::Right,
                3 => Align::Justify,
                _ => Align::Left,
            },
            leading: t.leading,
            width: (t.box_width > 0.0 && !t.vertical).then_some(t.box_width),
            height: (t.box_width > 0.0 && t.box_height > 0.0 && !t.vertical).then_some(t.box_height),
            rtl: None,
            vertical: t.vertical,
        },
    )
}

fn caps_of(c: u32) -> Caps {
    match c {
        1 => Caps::All,
        2 => Caps::Small,
        _ => Caps::Normal,
    }
}

/// The per-character style runs of a text layer as text-engine runs (overrides applied to the
/// layer's style).
pub fn text_runs(t: &TextProps, base: &TextStyle) -> Vec<StyleRun> {
    t.runs
        .iter()
        .map(|(r, c)| StyleRun {
            range: r.clone(),
            style: TextStyle {
                family: c.font.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| base.family.clone()),
                style: c.font_style.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| base.style.clone()),
                size: c.size.map_or(base.size, |s| s.max(0.1)),
                tracking: c.tracking.unwrap_or(base.tracking),
                baseline_shift: c.baseline_shift.unwrap_or(base.baseline_shift),
                faux_bold: c.faux_bold.unwrap_or(base.faux_bold),
                faux_italic: c.faux_italic.unwrap_or(base.faux_italic),
                caps: c.caps.map_or(base.caps, caps_of),
                underline: c.underline.unwrap_or(base.underline),
                strikethrough: c.strikethrough.unwrap_or(base.strikethrough),
                ..base.clone()
            },
        })
        .collect()
}

/// The laid-out text of a text layer (cached by the text engine).
pub fn text_layout(t: &TextProps) -> Arc<Layout> {
    let (st, ps) = text_styles(t);
    let runs = text_runs(t, &st);
    layout_rich(&t.text, &st, &runs, &ps)
}

/// The arc / perspective warp of a text layer (F10-C18).
pub fn text_warp(t: &TextProps) -> Warp {
    Warp { arc: t.arc, tilt: t.persp_tilt, turn: t.persp_turn, distance: t.persp_distance }
}

/// The warp of a text layer fitted to its layout (None: straight text).
pub fn text_warp_frame(t: &TextProps, l: &Layout) -> Option<WarpFrame> {
    text_warp(t).frame(l)
}

/// The per-character animation of a text layer for the text engine (F10-C18c).
pub fn char_anim(t: &TextProps) -> Option<CharAnim> {
    let a = t.char_anim.as_ref()?;
    Some(CharAnim {
        unit: match a.unit {
            2 => Unit::Word,
            3 => Unit::Line,
            _ => Unit::Letter,
        },
        order: match a.order {
            1 => Order::Backward,
            2 => Order::FromCenter,
            3 => Order::Random,
            _ => Order::Forward,
        },
        progress: a.progress,
        overlap: a.overlap,
        offset: a.offset,
        scale: a.scale,
        rotation: a.rotation,
        opacity: a.opacity,
    })
}

/// How a text layer's glyphs are drawn: warped (C18a) and per-glyph animated (C18c).
#[derive(Default)]
struct TextFx {
    frame: Option<WarpFrame>,
    glyphs: Option<Vec<GlyphFx>>,
}

/// Draw the glyphs of style `run` (all with None), warped and animated as `tfx` says.
fn draw_text_run(l: &Layout, tfx: &TextFx, m: &Xform, out: &mut Mask, origin: (i32, i32), run: Option<u16>) {
    match (&tfx.glyphs, &tfx.frame) {
        (Some(fx), frame) => charfx::draw_run(l, fx, frame.as_ref(), m, out, origin, run),
        (None, Some(f)) => warp::draw_run(l, f, m, out, origin, run),
        (None, None) => render::draw_run(l, m, out, origin, run),
    }
}

/// A shape layer's outline in layer pixels (centred on the layer origin). With Trim Path on, the
/// outline is drawn as a line of the trim's width, and only the trimmed part of it shows.
pub fn shape_path(s: &ShapeProps) -> cfa4_text::Path {
    match &s.trim {
        Some(t) => crate::shape_trim::trimmed_line(&shape_outline(s), t),
        None => shape_outline(s),
    }
}

/// The untrimmed outline of a shape layer.
fn shape_outline(s: &ShapeProps) -> cfa4_text::Path {
    let (w, h) = (s.size.0 / 2.0, s.size.1 / 2.0);
    match s.shape {
        1 => cfa4_text::Path::ellipse(0.0, 0.0, w, h),
        2 => {
            let n = s.sides.max(3);
            let pts: Vec<(f32, f32)> = (0..n)
                .map(|i| {
                    let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                    (a.cos() * w, a.sin() * h)
                })
                .collect();
            cfa4_text::Path::polygon(&pts)
        }
        3 if s.points.len() >= 3 => cfa4_text::Path::polygon(&s.points.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>()),
        cfa4_project::graphic::SHAPE_LINE => crate::line::line_path(s),
        _ => cfa4_text::Path::round_rect(-w, -h, w, h, s.corner_radius),
    }
}

/// Content bounds `[x0, y0, x1, y1]` of a layer in layer pixels (text box or shape box).
pub fn layer_local_bounds(spec: &LayerSpec) -> [f32; 4] {
    match &spec.content {
        LayerContent::Text(t) => {
            let l = text_layout(t);
            match text_warp_frame(t, &l) {
                Some(f) => f.bounds(l.bounds, 0.0),
                None => l.bounds,
            }
        }
        // the box does not follow the trim, so a moving trim does not move pinned layouts
        LayerContent::Shape(s) => match shape_outline(s).bounds() {
            Some(b) => {
                let g = s.trim.map_or(0.0, |t| t.width / 2.0);
                [b.0 - g, b.1 - g, b.2 + g, b.3 + g]
            }
            None => [0.0; 4],
        },
        LayerContent::Media(md) => [-md.size.0 / 2.0, -md.size.1 / 2.0, md.size.0 / 2.0, md.size.1 / 2.0],
        // a group has no box of its own: a point at its anchor
        LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_) => [0.0; 4],
    }
}

/// Pictures for media layers (F10-C19b): the renderer that has the project's media asks for the
/// frame of `item` at media time `time` (from the start again when `looped` and the video is
/// shorter), about `want` pixels wide and high on the output. Linear-light premultiplied RGBA in
/// the sequence's working space, at the source's pixel aspect already.
pub trait LayerMedia: Sync {
    fn picture(&self, item: cfa4_project::ItemId, time: Tick, looped: bool, want: (u32, u32)) -> Option<Arc<Image>>;
}

/// Where a media layer's picture goes in layer pixels (`[x0, y0, x1, y1]`) for a `pw`×`ph`
/// picture: whole inside the box (Fit), covering it (Fill) or stretched to it.
pub fn media_rect(md: &cfa4_project::graphic::MediaProps, pw: f32, ph: f32) -> [f32; 4] {
    let (bw, bh) = md.size;
    if pw <= 0.0 || ph <= 0.0 || md.fit == 2 {
        return [-bw / 2.0, -bh / 2.0, bw / 2.0, bh / 2.0];
    }
    let k = if md.fit == 1 { (bw / pw).max(bh / ph) } else { (bw / pw).min(bh / ph) };
    let (w, h) = (pw * k, ph * k);
    [-w / 2.0, -h / 2.0, w / 2.0, h / 2.0]
}

/// The four corners of a layer's content box in graphic canvas pixels (selection boxes, hit
/// testing, alignment), clockwise from the top-left.
pub fn layer_quad(spec: &LayerSpec) -> [Vec2; 4] {
    let b = layer_local_bounds(spec);
    let m = layer_matrix(spec);
    [Vec2::new(b[0] as f64, b[1] as f64), Vec2::new(b[2] as f64, b[1] as f64), Vec2::new(b[2] as f64, b[3] as f64), Vec2::new(b[0] as f64, b[3] as f64)]
        .map(|p| m.apply(p))
}

/// A rendered layer: premultiplied linear RGBA at device position (`x`, `y`).
#[derive(Debug)]
pub struct LayerRaster {
    pub x: i32,
    pub y: i32,
    pub img: Image,
}

fn stroke_kind(k: u32) -> StrokeKind {
    match k {
        1 => StrokeKind::Center,
        2 => StrokeKind::Inner,
        _ => StrokeKind::Outer,
    }
}

fn bbox_of(m: &Xform, b: [f32; 4], pad: f32) -> [f32; 4] {
    let pts = [(b[0] - pad, b[1] - pad), (b[2] + pad, b[1] - pad), (b[0] - pad, b[3] + pad), (b[2] + pad, b[3] + pad)];
    let mut o = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in pts {
        let (a, c) = apply(m, x, y);
        o = [o[0].min(a), o[1].min(c), o[2].max(a), o[3].max(c)];
    }
    o
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Over-composite `c` (premultiplied) through `m` into `px` (premultiplied RGBA, same size).
fn over_mask(px: &mut [f32], m: &Mask, c: [f32; 4]) {
    if c[3] <= 0.0 || m.w == 0 {
        return;
    }
    px.par_chunks_mut(4 * m.w).zip(m.a.par_chunks(m.w)).for_each(|(row, mrow)| {
        for (p, &a) in row.as_chunks_mut::<4>().0.iter_mut().zip(mrow) {
            if a > 0.0 {
                let k = 1.0 - c[3] * a;
                for i in 0..4 {
                    p[i] = c[i] * a + p[i] * k;
                }
            }
        }
    });
}

fn invert_xform(m: &Xform) -> Option<Xform> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    let a = m[3] * inv;
    let b = -m[1] * inv;
    let c = -m[2] * inv;
    let d = m[0] * inv;
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

/// Paint `grad` through `msk`. 0° runs left to right across `lb` in layer space; the angle is
/// clockwise on screen and turns with `inv` (the device→layer transform).
fn over_linear_gradient(px: &mut [f32], msk: &Mask, grad: &LinearGradient, lb: [f32; 4], inv: &Xform, origin: (i32, i32)) {
    if msk.w == 0 {
        return;
    }
    let (cx, cy) = ((lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5);
    let (sin, cos) = grad.angle.to_radians().sin_cos();
    let (ax, ay) = (cos, sin);
    let corners = [(lb[0], lb[1]), (lb[2], lb[1]), (lb[0], lb[3]), (lb[2], lb[3])];
    let half = corners.iter().map(|(x, y)| ((x - cx) * ax + (y - cy) * ay).abs()).fold(1e-3_f32, f32::max);
    let w = msk.w;
    let (start, end) = (grad.start, grad.end);
    let stops = grad.stops.as_slice();
    px.par_chunks_mut(4 * w).enumerate().for_each(|(row, dest)| {
        let py = origin.1 as f32 + row as f32 + 0.5;
        let mrow = &msk.a[row * w..(row + 1) * w];
        for (col, (p, &cov)) in dest.as_chunks_mut::<4>().0.iter_mut().zip(mrow).enumerate() {
            if cov <= 0.0 {
                continue;
            }
            let (lx, ly) = apply(inv, origin.0 as f32 + col as f32 + 0.5, py);
            let t = (((((lx - cx) * ax + (ly - cy) * ay) / half) + 1.0) * 0.5).clamp(0.0, 1.0);
            let c = gradient_at(stops, start, end, t);
            let k = 1.0 - c[3] * cov;
            for i in 0..4 {
                p[i] = c[i] * cov + p[i] * k;
            }
        }
    });
}

/// The style runs that own at least one glyph or decoration (run 0, the base style, always counts).
/// Runs without any cannot paint, so they must not cost a colour group and its full-size mask.
fn used_runs(layout: &Layout) -> Vec<bool> {
    let owned = || layout.glyphs.iter().map(|g| g.run).chain(layout.underline_runs.iter().copied());
    let mut used = vec![false; owned().max().map_or(1, |m| usize::from(m) + 1)];
    used[0] = true;
    for r in owned() {
        used[usize::from(r)] = true;
    }
    used
}

/// Most colour groups (each a full-size mask and a pass over it) painted for one layer: about a
/// billion pixel visits. Groups past it are not painted.
fn max_groups(cover: &Mask) -> usize {
    ((1usize << 30) / cover.w.saturating_mul(cover.h).max(1)).max(1)
}

/// Group text runs by their effective colour, including unstyled text (run 0). Only `used` runs
/// are grouped, at most `max` groups.
fn color_groups(color: [f32; 4], overrides: &[Option<[f32; 4]>], used: &[bool], max: usize) -> Vec<([f32; 4], Vec<u16>)> {
    let mut groups: Vec<([f32; 4], Vec<u16>)> = Vec::new();
    let mut index: HashMap<[u32; 4], usize> = HashMap::new();
    for (r, col) in std::iter::once(color).chain(overrides.iter().map(|c| c.unwrap_or(color))).enumerate() {
        let Ok(run) = u16::try_from(r) else { break };
        if !used.get(r).copied().unwrap_or(false) {
            continue;
        }
        match index.get(&col.map(f32::to_bits)) {
            Some(&g) => groups[g].1.push(run),
            None if groups.len() < max => {
                index.insert(col.map(f32::to_bits), groups.len());
                groups.push((col, vec![run]));
            }
            None => {}
        }
    }
    groups
}

/// The ramp's colour at `t` (premultiplied linear): between the two stops around `t`, the end
/// stops' colours outside them; without stops, from `start` to `end`.
fn gradient_at(stops: &[[f32; 5]], start: [f32; 4], end: [f32; 4], t: f32) -> [f32; 4] {
    let Some((first, rest)) = stops.split_first() else {
        return premul_linear_lerp(start, end, t);
    };
    let rgba = |s: &[f32; 5]| [s[1], s[2], s[3], s[4]];
    let mut below = first;
    for above in rest {
        if t < above[0] {
            let span = above[0] - below[0];
            let f = if span > 1e-6 { ((t - below[0]) / span).clamp(0.0, 1.0) } else { 1.0 };
            return premul_linear_lerp(rgba(below), rgba(above), f);
        }
        below = above;
    }
    premul_linear(rgba(below))
}

/// Solid fill, one mask per distinct colour when text runs carry their own.
fn paint_solid(
    px: &mut [f32],
    cover: &Mask,
    color: [f32; 4],
    text: Option<&Layout>,
    tfx: &TextFx,
    m: &Xform,
    run_fills: &[Option<[f32; 4]>],
    origin: (i32, i32),
) {
    let Some(layout) = text.filter(|_| run_fills.iter().any(Option::is_some)) else {
        over_mask(px, cover, premul_linear(color));
        return;
    };
    for (col, runs) in color_groups(color, run_fills, &used_runs(layout), max_groups(cover)) {
        let mut m_run = Mask::new(cover.w, cover.h);
        for r in runs {
            draw_text_run(layout, tfx, m, &mut m_run, origin, Some(r));
        }
        over_mask(px, &m_run, premul_linear(col));
    }
}

/// Shared coverage and coordinates for both strokes. Colour groups are rasterised one at a time,
/// keeping memory bounded even when every character has a distinct stroke colour.
struct StrokeCoverage<'a> {
    cover: &'a Mask,
    text: Option<&'a Layout>,
    transform: &'a Xform,
    origin: (i32, i32),
    scale: f32,
    filled: bool,
}

struct StrokeGroup {
    style: StrokeStyle,
    runs: Vec<u16>,
}

struct StrokePlan {
    groups: Vec<StrokeGroup>,
    /// A uniform layer keeps the existing one-mask fast path.
    whole: Option<Mask>,
}

impl StrokeCoverage<'_> {
    fn mask(&self, source: &Mask, stroke: &StrokeStyle) -> Mask {
        let mut sm = mask::stroke(source, stroke.width * self.scale, stroke_kind(stroke.kind));
        // Outer coverage includes the glyph for a seamless fill. With Fill off, retain only
        // the ring outside all glyphs, including neighbours with another stroke colour.
        if !self.filled && stroke.kind != 1 && stroke.kind != 2 {
            sm.a.iter_mut().zip(&self.cover.a).for_each(|(v, c)| *v = v.min(1.0 - c));
        }
        sm
    }

    fn prepare(&self, stroke: &Stroke) -> StrokePlan {
        if self.text.is_none() || stroke.runs.iter().all(|s| *s == stroke.style) {
            return StrokePlan { groups: vec![StrokeGroup { style: stroke.style, runs: Vec::new() }], whole: Some(self.mask(self.cover, &stroke.style)) };
        }
        let mut groups: Vec<StrokeGroup> = Vec::new();
        for (r, style) in std::iter::once(stroke.style).chain(stroke.runs.iter().copied()).enumerate() {
            let Ok(run) = u16::try_from(r) else { break };
            if !style.active() {
                continue;
            }
            match groups.iter_mut().find(|g| g.style == style) {
                Some(g) => g.runs.push(run),
                None => groups.push(StrokeGroup { style, runs: vec![run] }),
            }
        }
        StrokePlan { groups, whole: None }
    }

    /// Visit one coverage mask at a time, grouping independently of unrelated fill/font runs.
    fn visit(&self, plan: &StrokePlan, keep: impl Fn(u32) -> bool, mut paint: impl FnMut(&Mask, StrokeStyle)) {
        for group in &plan.groups {
            if !group.style.active() || !keep(group.style.kind) {
                continue;
            }
            if let Some(whole) = &plan.whole {
                paint(whole, group.style);
                continue;
            }
            let Some(layout) = self.text else { continue };
            let mut coverage = Mask::new(self.cover.w, self.cover.h);
            for &run in &group.runs {
                render::draw_run(layout, self.transform, &mut coverage, self.origin, Some(run));
            }
            paint(&self.mask(&coverage, &group.style), group.style);
        }
    }
}

/// Gradient for runs that have no fill of their own; runs with a fill stay that solid colour.
fn paint_mixed_gradient(
    px: &mut [f32],
    cover: &Mask,
    grad: &LinearGradient,
    lb: [f32; 4],
    inv: &Xform,
    origin: (i32, i32),
    layout: &Layout,
    tfx: &TextFx,
    m: &Xform,
    run_fills: &[Option<[f32; 4]>],
) {
    let mut grad_mask = Mask::new(cover.w, cover.h);
    draw_text_run(layout, tfx, m, &mut grad_mask, origin, Some(0));
    let mut solids: Vec<([f32; 4], Vec<u16>)> = Vec::new();
    let used = used_runs(layout);
    let max = max_groups(cover);
    for (i, fill) in run_fills.iter().enumerate() {
        let Ok(run) = u16::try_from(i + 1) else { break };
        if !used.get(i + 1).copied().unwrap_or(false) {
            continue; // owns no glyph: nothing to paint
        }
        if let Some(col) = fill {
            match solids.iter().position(|g| g.0 == *col) {
                Some(g) => solids[g].1.push(run),
                None if solids.len() < max => solids.push((*col, vec![run])),
                None => {}
            }
        } else {
            draw_text_run(layout, tfx, m, &mut grad_mask, origin, Some(run));
        }
    }
    over_linear_gradient(px, &grad_mask, grad, lb, inv, origin);
    for (col, runs) in solids {
        let mut m_run = Mask::new(cover.w, cover.h);
        for r in runs {
            draw_text_run(layout, tfx, m, &mut m_run, origin, Some(r));
        }
        over_mask(px, &m_run, premul_linear(col));
    }
}

/// Rasterise one layer with layer→device transform `m`, clipped to a `cw`×`ch` canvas.
pub fn raster_layer(spec: &LayerSpec, m: &Xform, cw: usize, ch: usize) -> Option<LayerRaster> {
    raster_layer_with(spec, m, cw, ch, None)
}

/// [`raster_layer`] with the picture of a media layer (F10-C19b); a media layer without one draws
/// nothing.
pub fn raster_layer_with(spec: &LayerSpec, m: &Xform, cw: usize, ch: usize, pic: Option<&Image>) -> Option<LayerRaster> {
    raster_layer_core(spec, m, cw, ch, pic, None)
}

/// Rasterise open lines (CFA4-LINEART-001 L2b) as a layer: `lines` replaces the layer's own
/// content (text, shape or picture), and the rest of `spec` styles it as it styles a shape: the
/// fill is the colour of the lines, strokes outline them, then the background, shadow, glow,
/// reveal, opacity and transform apply as for any layer. Without a fill the lines are not drawn.
pub fn raster_open_lines(spec: &LayerSpec, lines: &OpenLines, m: &Xform, cw: usize, ch: usize) -> Option<LayerRaster> {
    raster_layer_core(spec, m, cw, ch, None, Some(lines))
}

/// [`raster_open_lines`] through the small cache of [`raster_layer_cached`].
pub fn raster_open_lines_cached(spec: &LayerSpec, lines: &OpenLines, m: &Xform, cw: usize, ch: usize) -> Option<Arc<LayerRaster>> {
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    format!("{spec:?}").hash(&mut hs);
    format!("{lines:?}").hash(&mut hs);
    m.iter().for_each(|v| v.to_bits().hash(&mut hs));
    (cw, ch).hash(&mut hs);
    cached(hs.finish(), || raster_open_lines(spec, lines, m, cw, ch))
}

fn raster_layer_core(spec: &LayerSpec, m: &Xform, cw: usize, ch: usize, pic: Option<&Image>, open: Option<&OpenLines>) -> Option<LayerRaster> {
    if !spec.enabled || spec.transform.opacity <= 0.0 {
        return None;
    }
    // a media layer: where its picture goes, and the part of it its box shows
    let media = match (&spec.content, pic) {
        _ if open.is_some() => None,
        (LayerContent::Media(md), Some(pic)) if pic.w > 0 && pic.h > 0 => {
            let r = media_rect(md, pic.w as f32, pic.h as f32);
            let (bw, bh) = (md.size.0 / 2.0, md.size.1 / 2.0);
            let shown = [r[0].max(-bw), r[1].max(-bh), r[2].min(bw), r[3].min(bh)];
            if shown[2] <= shown[0] || shown[3] <= shown[1] {
                return None;
            }
            Some((pic, r, shown, md.corner_radius))
        }
        (LayerContent::Media(_), _) | (LayerContent::Group(_), _) | (LayerContent::Camera(_), _) | (LayerContent::Ink(_), _) => return None,
        _ => None,
    };
    let s = xform_scale(m).max(1e-6);
    let ap = &spec.appearance;
    let text = match &spec.content {
        _ if open.is_some() => None,
        LayerContent::Text(t) => {
            let l = text_layout(t);
            if l.glyphs.is_empty() && l.underlines.is_empty() && ap.background.is_none() {
                return None;
            }
            Some(l)
        }
        LayerContent::Shape(_) | LayerContent::Media(_) | LayerContent::Group(_) | LayerContent::Camera(_) | LayerContent::Ink(_) => None,
    };
    let frame = match (&spec.content, &text) {
        (LayerContent::Text(t), Some(l)) => text_warp_frame(t, l),
        _ => None,
    };
    let glyph_fx = match (&spec.content, &text) {
        // a finished animation draws exactly like the plain text (glyph cache)
        (LayerContent::Text(t), Some(l)) => char_anim(t).map(|a| charfx::glyph_fx(l, &t.text, &a)).filter(|fx| fx.iter().any(|f| *f != GlyphFx::NONE)),
        _ => None,
    };
    // animated letters can move outside the laid-out text
    let reach = match (&text, &glyph_fx) {
        (Some(l), Some(fx)) => charfx::reach(l, fx),
        _ => 0.0,
    };
    let overhang = text.as_ref().map_or(0.0, |l| l.glyphs.iter().map(|g| g.size).fold(0.0f32, f32::max) * 0.35).max(reach);
    // a warped text's box (background, gradient) is the box of the warped text
    let (lb, ink) = match (&text, &frame) {
        (Some(l), Some(f)) => (f.bounds(l.bounds, 0.0), f.bounds(l.bounds, overhang)),
        (Some(l), None) => (l.bounds, l.bounds),
        (None, _) => {
            let b = open.map_or_else(|| layer_local_bounds(spec), OpenLines::bounds);
            (b, b)
        }
    };
    let shape = match (&spec.content, &media) {
        _ if open.is_some() => open.map(|o| o.path().transformed(m)),
        (LayerContent::Shape(sh), _) => Some(shape_path(sh).transformed(m)),
        (_, Some((_, _, b, r))) => Some(cfa4_text::Path::round_rect(b[0], b[1], b[2], b[3], *r).transformed(m)),
        _ => None,
    };
    let solid = ap.fill.is_some() || media.is_some();
    let stroke_out = ap
        .strokes
        .iter()
        .flat_map(|stroke| std::iter::once(stroke.style).chain(stroke.runs.iter().copied()))
        .filter(StrokeStyle::active)
        .map(|stroke| {
            if stroke.kind == 2 {
                0.0
            } else if stroke.kind == 1 {
                stroke.width / 2.0
            } else {
                stroke.width
            }
        })
        .fold(0.0f32, f32::max);
    let mut bb = if frame.is_some() { bbox_of(m, ink, stroke_out + 2.0 / s) } else { bbox_of(m, lb, overhang + stroke_out + 2.0 / s) };
    if let Some((_, pad, _)) = ap.background {
        bb = union(bb, bbox_of(m, lb, pad + 1.0 / s));
    }
    let mut shadow_dev = (0.0f32, 0.0f32);
    if let Some(sh) = &ap.shadow {
        // the offset is in layer space, so it turns and scales with the layer
        shadow_dev = (m[0] * sh.offset.0 + m[2] * sh.offset.1, m[1] * sh.offset.0 + m[3] * sh.offset.1);
        let grow = (sh.size + sh.blur) * s + 2.0;
        bb = union(bb, [bb[0] + shadow_dev.0 - grow, bb[1] + shadow_dev.1 - grow, bb[2] + shadow_dev.0 + grow, bb[3] + shadow_dev.1 + grow]);
    }
    if let Some(gl) = &ap.glow {
        let grow = (gl.size + gl.blur) * s + 2.0;
        bb = [bb[0] - grow, bb[1] - grow, bb[2] + grow, bb[3] + grow];
    }
    // clip to the canvas, keeping enough margin for blur to read content just outside it
    let margin = ap.shadow.as_ref().map_or(2.0, |sh| (sh.blur + sh.size) * s + shadow_dev.0.abs().max(shadow_dev.1.abs()) + 2.0);
    let margin = ap.glow.as_ref().map_or(margin, |gl| margin.max((gl.blur + gl.size) * s + 2.0));
    let x0 = bb[0].floor().max(-margin) as i32;
    let y0 = bb[1].floor().max(-margin) as i32;
    let x1 = bb[2].ceil().min(cw as f32 + margin) as i32;
    let y1 = bb[3].ceil().min(ch as f32 + margin) as i32;
    if x1 <= x0 || y1 <= y0 || x1 <= 0 || y1 <= 0 || x0 >= cw as i32 || y0 >= ch as i32 {
        return None;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if w * h > 64 << 20 {
        return None;
    }
    let tfx = TextFx { frame, glyphs: glyph_fx };
    let mut cover = Mask::new(w, h);
    if let Some(l) = &text {
        draw_text_run(l, &tfx, m, &mut cover, (x0, y0), None);
    }
    if let Some(p) = &shape {
        fill_into(p, &mut cover, -x0 as f32, -y0 as f32);
    }
    let stroke_cover = StrokeCoverage { cover: &cover, text: text.as_deref(), transform: m, origin: (x0, y0), scale: s, filled: solid };
    let strokes: Vec<_> = ap.strokes.iter().map(|stroke| stroke_cover.prepare(stroke)).collect();
    let outer = |k: u32| k != 1 && k != 2;
    let bg = ap.background.map(|(c, pad, r)| {
        let p = cfa4_text::Path::round_rect(lb[0] - pad, lb[1] - pad, lb[2] + pad, lb[3] + pad, r).transformed(m);
        let mut bm = Mask::new(w, h);
        fill_into(&p, &mut bm, -x0 as f32, -y0 as f32);
        (bm, c)
    });
    let mut px = vec![0.0f32; w * h * 4];
    if let Some(sh) = &ap.shadow {
        let mut u = if solid { cover.clone() } else { Mask::new(w, h) };
        for stroke in &strokes {
            stroke_cover.visit(stroke, |_| true, |sm, _| u.max_with(sm));
        }
        if let Some((bm, _)) = &bg {
            u.max_with(bm);
        }
        if sh.size > 0.0 {
            u = mask::stroke(&u, sh.size * s, StrokeKind::Outer);
        }
        let u = mask::offset(&u, shadow_dev.0.round() as i32, shadow_dev.1.round() as i32);
        let u = mask::blur(&u, sh.blur * s / 3.0);
        over_mask(&mut px, &u, premul_linear(sh.color));
    }
    // the glow: the layer's ink spread and blurred, over the shadow and under everything else
    if let Some(gl) = &ap.glow {
        let mut u = if solid { cover.clone() } else { Mask::new(w, h) };
        for stroke in &strokes {
            stroke_cover.visit(stroke, |_| true, |sm, _| u.max_with(sm));
        }
        if let Some((bm, _)) = &bg {
            u.max_with(bm);
        }
        if gl.size > 0.0 {
            u = mask::stroke(&u, gl.size * s, StrokeKind::Outer);
        }
        let u = mask::blur(&u, gl.blur * s / 3.0);
        over_mask(&mut px, &u, premul_linear(gl.color));
    }
    if let Some((bm, c)) = &bg {
        over_mask(&mut px, bm, premul_linear(*c));
    }
    // outer strokes sit under the fill; centre and inner strokes are drawn over it
    for stroke in strokes.iter().rev() {
        stroke_cover.visit(stroke, outer, |sm, style| over_mask(&mut px, sm, premul_linear(style.color)));
    }
    let run_fills: Vec<Option<[f32; 4]>> = match &spec.content {
        LayerContent::Text(t) => t.runs.iter().map(|(_, s)| s.fill).collect(),
        _ => Vec::new(),
    };
    if let Some((pic, r, _, _)) = &media {
        // picture pixels → layer pixels → raster pixels
        let (sx, sy) = ((r[2] - r[0]) / pic.w as f32, (r[3] - r[1]) / pic.h as f32);
        let to_layer = Affine { a: f64::from(sx), b: 0.0, c: 0.0, d: f64::from(sy), e: f64::from(r[0]), f: f64::from(r[1]) };
        let lm = Affine {
            a: f64::from(m[0]),
            b: f64::from(m[1]),
            c: f64::from(m[2]),
            d: f64::from(m[3]),
            e: f64::from(m[4] - x0 as f32),
            f: f64::from(m[5] - y0 as f32),
        };
        let placed = pic.transformed(w, h, &lm.then_apply(&to_layer));
        over_image_masked(&mut px, &placed, &cover);
    } else if let Some(grad) = &ap.gradient
        && let Some(inv) = invert_xform(m)
    {
        if run_fills.iter().any(Option::is_some)
            && let Some(layout) = &text
        {
            paint_mixed_gradient(&mut px, &cover, grad, lb, &inv, (x0, y0), layout, &tfx, m, &run_fills);
        } else {
            over_linear_gradient(&mut px, &cover, grad, lb, &inv, (x0, y0));
        }
    } else if let Some(c) = ap.fill {
        paint_solid(&mut px, &cover, c, text.as_deref(), &tfx, m, &run_fills, (x0, y0));
    }
    for stroke in strokes.iter().rev() {
        stroke_cover.visit(stroke, |k| !outer(k), |sm, style| over_mask(&mut px, sm, premul_linear(style.color)));
    }
    if let Some(rv) = &spec.reveal
        && let Some(inv) = invert_xform(m)
    {
        apply_reveal(&mut px, w, rv, lb, &inv, (x0, y0));
    }
    let op = spec.transform.opacity;
    if op < 1.0 {
        px.iter_mut().for_each(|v| *v *= op);
    }
    Some(LayerRaster { x: x0, y: y0, img: Image { w, h, px } })
}

/// Over-composite premultiplied `img` (same size as `px`) through coverage `m`.
fn over_image_masked(px: &mut [f32], img: &Image, m: &Mask) {
    if m.w == 0 || img.w != m.w || img.px.len() != px.len() {
        return;
    }
    px.par_chunks_mut(4 * m.w).zip(img.px.par_chunks(4 * m.w)).zip(m.a.par_chunks(m.w)).for_each(|((row, irow), mrow)| {
        for ((p, s), &a) in row.as_chunks_mut::<4>().0.iter_mut().zip(irow.as_chunks::<4>().0).zip(mrow) {
            if a <= 0.0 || s[3] <= 0.0 {
                continue;
            }
            let k = 1.0 - s[3] * a;
            for c in 0..4 {
                p[c] = s[c] * a + p[c] * k;
            }
        }
    });
}

/// How much of a point at `(lx, ly)` (layer pixels) a reveal shows: 0 hidden … 1 shown. `lb` is
/// the layer's box; the soft edge is `softness` layer pixels wide.
pub fn reveal_factor(rv: &Reveal, lb: [f32; 4], lx: f32, ly: f32) -> f32 {
    let (w, h) = ((lb[2] - lb[0]).max(1e-3), (lb[3] - lb[1]).max(1e-3));
    // position along the wipe (0 where it starts, 1 where it ends) and the wipe's length
    let (u, len) = match rv.kind {
        1 => ((lx - lb[0]) / w, w),
        2 => ((lb[2] - lx) / w, w),
        3 => ((ly - lb[1]) / h, h),
        4 => ((lb[3] - ly) / h, h),
        5 => (((lx - (lb[0] + lb[2]) * 0.5) / (w * 0.5)).abs(), w * 0.5),
        _ => return 1.0,
    };
    let soft = (rv.softness / len).max(0.0);
    let p = rv.progress.clamp(0.0, 1.0);
    if soft <= 1e-6 {
        return if u < p || p >= 1.0 { 1.0 } else { 0.0 };
    }
    // the soft edge travels from before the start (nothing shown at 0 %) to past the end (all
    // shown at 100 %)
    ((p * (1.0 + soft) - u) / soft).clamp(0.0, 1.0)
}

/// Fade the premultiplied pixels `px` (`w` wide, device position `origin`) by the reveal.
fn apply_reveal(px: &mut [f32], w: usize, rv: &Reveal, lb: [f32; 4], inv: &Xform, origin: (i32, i32)) {
    if w == 0 {
        return;
    }
    px.par_chunks_mut(4 * w).enumerate().for_each(|(row, dest)| {
        let py = origin.1 as f32 + row as f32 + 0.5;
        for (col, p) in dest.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if p[3] <= 0.0 {
                continue;
            }
            let (lx, ly) = apply(inv, origin.0 as f32 + col as f32 + 0.5, py);
            let k = reveal_factor(rv, lb, lx, ly);
            if k < 1.0 {
                p.iter_mut().for_each(|v| *v *= k);
            }
        }
    });
}

/// Keep (`invert` false) or cut away (`invert` true) the pixels of `img` by the coverage of mask
/// raster `r` placed at offset (`dx`, `dy`): Mask with Layer (F10-C18b).
pub fn apply_layer_mask(img: &mut Image, r: &LayerRaster, dx: i32, dy: i32, invert: bool) {
    let (rx, ry) = (r.x + dx, r.y + dy);
    let iw = img.w;
    if iw == 0 {
        return;
    }
    img.px.par_chunks_mut(iw * 4).enumerate().for_each(|(y, row)| {
        let sy = y as i32 - ry;
        for x in 0..iw {
            let sx = x as i32 - rx;
            let cov = if sy >= 0 && sx >= 0 && (sy as usize) < r.img.h && (sx as usize) < r.img.w {
                r.img.px.get((sy as usize * r.img.w + sx as usize) * 4 + 3).copied().unwrap_or(0.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let k = if invert { 1.0 - cov } else { cov };
            if k < 1.0
                && let Some(d) = row.get_mut(x * 4..x * 4 + 4)
            {
                d.iter_mut().for_each(|v| *v *= k);
            }
        }
    });
}

/// A layer raster on its way into the graphic: `mask` is `Some(invert)` for a mask layer, and
/// `blend` its blend mode with the layers below it (F10-C19a).
struct Placed {
    r: Arc<LayerRaster>,
    mask: Option<bool>,
    blend: Blend,
}

/// Composite layer rasters in paint order into `img` (offset `dx`, `dy`); a mask layer keeps or
/// cuts away what is below it instead of being drawn.
fn compose_rasters(img: &mut Image, rasters: &[Placed], dx: i32, dy: i32) {
    for p in rasters {
        match p.mask {
            Some(invert) => apply_layer_mask(img, &p.r, dx, dy, invert),
            None => composite_raster_blend(img, &p.r, dx, dy, p.blend),
        }
    }
}

/// [`composite_raster`] with a blend mode (F10-C19a).
pub fn composite_raster_blend(img: &mut Image, r: &LayerRaster, dx: i32, dy: i32, mode: Blend) {
    if mode == Blend::Normal {
        return composite_raster(img, r, dx, dy);
    }
    let (rx, ry) = (r.x + dx, r.y + dy);
    let (w, h) = (img.w as i32, img.h as i32);
    let ys = ry.max(0)..(ry + r.img.h as i32).min(h);
    let xs = rx.max(0)..(rx + r.img.w as i32).min(w);
    if ys.is_empty() || xs.is_empty() || r.img.px.len() != r.img.w * r.img.h * 4 {
        return;
    }
    let iw = img.w;
    img.px[ys.start as usize * iw * 4..ys.end as usize * iw * 4].par_chunks_mut(iw * 4).enumerate().for_each(|(row_i, row)| {
        let y = ys.start + row_i as i32;
        let sy = (y - ry) as usize;
        for x in xs.clone() {
            let si = (sy * r.img.w + (x - rx) as usize) * 4;
            let (Some(s), Some(d)) = (r.img.px.get(si..si + 4), row.get_mut(x as usize * 4..x as usize * 4 + 4)) else { continue };
            crate::blend::mix_px(d, [s[0], s[1], s[2], s[3]], x as usize, y as usize, mode);
        }
    });
}

type Cache = Mutex<HashMap<u64, (u64, Option<Arc<LayerRaster>>)>>;

fn raster_cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// [`raster_layer`] through a small cache (static titles re-composite without re-rasterising).
pub fn raster_layer_cached(spec: &LayerSpec, m: &Xform, cw: usize, ch: usize) -> Option<Arc<LayerRaster>> {
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    format!("{spec:?}").hash(&mut hs);
    m.iter().for_each(|v| v.to_bits().hash(&mut hs));
    (cw, ch).hash(&mut hs);
    let key = hs.finish();
    cached(key, || raster_layer(spec, m, cw, ch))
}

fn cached(key: u64, draw: impl FnOnce() -> Option<LayerRaster>) -> Option<Arc<LayerRaster>> {
    static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now = CLOCK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(e) = raster_cache().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&key) {
        e.0 = now;
        return e.1.clone();
    }
    let r = draw().map(Arc::new);
    cache_put(key, now, r.clone());
    r
}

fn cache_put(key: u64, now: u64, r: Option<Arc<LayerRaster>>) {
    let mut c = raster_cache().lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= 96
        && let Some(k) = c.iter().min_by_key(|(_, v)| v.0).map(|(k, _)| *k)
    {
        c.remove(&k);
    }
    c.insert(key, (now, r));
}

/// Over-composite a raster at (`r.x` + `dx`, `r.y` + `dy`) onto `img`.
pub fn composite_raster(img: &mut Image, r: &LayerRaster, dx: i32, dy: i32) {
    let (rx, ry) = (r.x + dx, r.y + dy);
    let (w, h) = (img.w as i32, img.h as i32);
    let ys = ry.max(0)..(ry + r.img.h as i32).min(h);
    let xs = rx.max(0)..(rx + r.img.w as i32).min(w);
    if ys.is_empty() || xs.is_empty() {
        return;
    }
    let iw = img.w;
    img.px[ys.start as usize * iw * 4..ys.end as usize * iw * 4].par_chunks_mut(iw * 4).enumerate().for_each(|(row_i, row)| {
        let sy = (ys.start + row_i as i32 - ry) as usize;
        for x in xs.clone() {
            let si = (sy * r.img.w + (x - rx) as usize) * 4;
            let s = &r.img.px[si..si + 4];
            if s[3] <= 0.0 {
                continue;
            }
            let d = &mut row[x as usize * 4..x as usize * 4 + 4];
            let k = 1.0 - s[3];
            for c in 0..4 {
                d[c] = s[c] + d[c] * k;
            }
        }
    });
}

/// Axis-aligned bounds `[x0, y0, x1, y1]` of a layer's content box in canvas pixels.
pub fn layer_bounds(spec: &LayerSpec) -> [f64; 4] {
    let q = layer_quad(spec);
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in q {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    b
}

/// Resolve responsive pins of evaluated layers in place: pinned layers move, shapes pinned on
/// opposite edges resize.
pub fn apply_pins(specs: &mut [LayerSpec], canvas: (u32, u32)) {
    if !specs.iter().any(|s| s.pin.is_some()) {
        return;
    }
    let nodes: Vec<PinNode> = specs
        .iter()
        .map(|s| PinNode {
            uid: s.uid,
            pin: s.pin.clone(),
            bounds: layer_bounds(s),
            resizable: matches!(s.content, LayerContent::Shape(_) | LayerContent::Media(_)),
        })
        .collect();
    let out = resolve_pins(&nodes, [0.0, 0.0, canvas.0 as f64, canvas.1 as f64]);
    for ((s, n), b) in specs.iter_mut().zip(&nodes).zip(out) {
        if b == n.bounds {
            continue;
        }
        let (ow, oh) = (n.bounds[2] - n.bounds[0], n.bounds[3] - n.bounds[1]);
        let (nw, nh) = (b[2] - b[0], b[3] - b[1]);
        if let LayerContent::Shape(sh) = &mut s.content {
            let kx = if ow > 1e-9 { nw / ow } else { 1.0 };
            let ky = if oh > 1e-9 { nh / oh } else { 1.0 };
            if (kx - 1.0).abs() > 1e-12 || (ky - 1.0).abs() > 1e-12 {
                sh.size = ((sh.size.0 as f64 * kx) as f32, (sh.size.1 as f64 * ky) as f32);
                sh.points.iter_mut().for_each(|p| *p = [(p[0] as f64 * kx) as f32, (p[1] as f64 * ky) as f32]);
            }
        }
        if let LayerContent::Media(md) = &mut s.content {
            let kx = if ow > 1e-9 { nw / ow } else { 1.0 };
            let ky = if oh > 1e-9 { nh / oh } else { 1.0 };
            md.size = ((md.size.0 as f64 * kx) as f32, (md.size.1 as f64 * ky) as f32);
        }
        let now = layer_bounds(s);
        s.transform.position = Vec2::new(s.transform.position.x + b[0] - now[0], s.transform.position.y + b[1] - now[1]);
    }
}

/// Evaluated layers of a graphic clip's effect list at clip time `t`, in paint order, with pins
/// resolved.
pub fn graphic_specs(effects: &[EffectInstance], t: Tick, canvas: (u32, u32)) -> Vec<LayerSpec> {
    let mut v: Vec<LayerSpec> = effects.iter().filter(|e| cfa4_project::graphic::is_layer(e)).filter_map(|e| eval_layer(e, t, canvas)).collect();
    apply_pins(&mut v, canvas);
    v
}

/// The media time at which a graphic clip's layers are read at media time `mt` (Responsive Design
/// – Time), and the clip-relative time and clip length (media time) for rolls.
pub fn graphic_time(item: &TrackItem, mt: Tick) -> (Tick, Tick, Tick) {
    let u = mt - item.source_in;
    let d = Tick((item.duration.0 as f64 * item.speed.abs().max(1e-9)).round() as i64);
    let t = match item.graphic.as_deref() {
        Some(m) if m.has_responsive_time() => remap_time(m, u, d),
        _ => mt,
    };
    (t, u, d)
}

/// Union of the layers' bounds (with background padding) for rolls and crawls.
fn content_bounds(specs: &[LayerSpec]) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    for s in specs.iter().filter(|s| s.enabled && !matches!(s.content, LayerContent::Group(_) | LayerContent::Camera(_))) {
        let mut lb = layer_bounds(s);
        if let Some((_, pad, _)) = s.appearance.background {
            let k = s.transform.scale.x.abs().max(s.transform.scale.y.abs());
            let p = pad as f64 * k;
            lb = [lb[0] - p, lb[1] - p, lb[2] + p, lb[3] + p];
        }
        b = Some(match b {
            Some(a) => [a[0].min(lb[0]), a[1].min(lb[1]), a[2].max(lb[2]), a[3].max(lb[3])],
            None => lb,
        });
    }
    b
}

/// A graphic clip's layers at media time `mt` as shown: `(effect index, layer)` in paint order,
/// with Responsive Design – Time, pins and the roll / crawl offset applied. Includes hidden
/// layers (their `enabled` is false).
pub fn item_layer_specs(item: &TrackItem, mt: Tick, canvas: (u32, u32)) -> Vec<(usize, LayerSpec)> {
    let (_, u, d) = graphic_time(item, mt);
    let (idx, mut specs) = unrolled_specs(item, mt, canvas);
    if let Some(meta) = item.graphic.as_deref() {
        apply_roll(meta, &mut specs, u, d, canvas);
    }
    idx.into_iter().zip(specs).collect()
}

/// The layers before the roll / crawl offset (responsive timing and pins applied).
fn unrolled_specs(item: &TrackItem, mt: Tick, canvas: (u32, u32)) -> (Vec<usize>, Vec<LayerSpec>) {
    let (t, _, _) = graphic_time(item, mt);
    let mut idx = Vec::new();
    let mut specs = Vec::new();
    for (i, e) in item.effects.iter().enumerate() {
        if cfa4_project::graphic::is_layer(e)
            && let Some(s) = eval_layer(e, t, canvas)
        {
            idx.push(i);
            specs.push(s);
        }
    }
    stagger_groups(&item.effects, &idx, &mut specs, t, canvas);
    apply_pins(&mut specs, canvas);
    apply_groups(&mut specs);
    apply_camera(&mut specs, canvas);
    crate::line::resolve_connectors(&mut specs);
    (idx, specs)
}

/// The groups of a graphic's layers (F10-C19c): `(index of the group layer, its members' indices
/// in paint order)`, for groups with at least one member.
fn group_members(specs: &[LayerSpec]) -> Vec<(usize, Vec<usize>)> {
    specs
        .iter()
        .enumerate()
        .filter(|(_, g)| matches!(g.content, LayerContent::Group(_)) && g.uid != 0)
        .map(|(gi, g)| (gi, (0..specs.len()).filter(|&i| i != gi && specs.get(i).is_some_and(|m| m.group == g.uid)).collect::<Vec<_>>()))
        .filter(|(_, m)| !m.is_empty())
        .collect()
}

/// How many stagger steps the member at `rank` (of `n`, in paint order) waits: Forward,
/// Backward, From Center or Random (a fixed shuffle by the members' uids).
fn stagger_steps(order: u32, rank: usize, n: usize, uids: &[u64]) -> usize {
    match order {
        1 => n.saturating_sub(1).saturating_sub(rank),
        2 => (2 * rank).abs_diff(n.saturating_sub(1)) / 2,
        3 => {
            let key = |u: u64| u.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17);
            let me = uids.get(rank).copied().unwrap_or(0);
            uids.iter().enumerate().filter(|&(j, u)| (key(*u), j) < (key(me), rank)).count()
        }
        _ => rank,
    }
}

/// Re-evaluate group members at their staggered (earlier) times: the `k`-th to start is shown as
/// it was `k` × Stagger ago, so keyframes and text animators run one member after another.
fn stagger_groups(effects: &[EffectInstance], idx: &[usize], specs: &mut [LayerSpec], t: Tick, canvas: (u32, u32)) {
    for (gi, members) in group_members(specs) {
        let Some(LayerContent::Group(gp)) = specs.get(gi).map(|g| g.content.clone()) else { continue };
        if gp.stagger.0 <= 0 {
            continue;
        }
        let uids: Vec<u64> = members.iter().filter_map(|&i| specs.get(i).map(|m| m.uid)).collect();
        for (rank, &mi) in members.iter().enumerate() {
            let k = stagger_steps(gp.order, rank, members.len(), &uids);
            let delay = gp.stagger.0.saturating_mul(i64::try_from(k).unwrap_or(i64::MAX));
            let Some(e) = idx.get(mi).and_then(|&ei| effects.get(ei)) else { continue };
            if delay > 0
                && let Some(s) = eval_layer(e, Tick(t.0.saturating_sub(delay)), canvas)
                && let Some(slot) = specs.get_mut(mi)
            {
                *slot = s;
            }
        }
    }
}

/// Put each group's transform on its members: they move, turn and scale with the group, take its
/// opacity, and are hidden with it.
fn apply_groups(specs: &mut [LayerSpec]) {
    for (gi, members) in group_members(specs) {
        let Some(g) = specs.get(gi) else { continue };
        let gt = &g.transform;
        let m = Affine::motion(gt.position, gt.scale, gt.rotation, gt.anchor);
        let (opacity, enabled, gdepth) = (gt.opacity, g.enabled, if g.depth.is_finite() { g.depth } else { 0.0 });
        if !(m.a.is_finite() && m.b.is_finite() && m.c.is_finite() && m.d.is_finite() && m.e.is_finite() && m.f.is_finite()) {
            continue;
        }
        for mi in members {
            if let Some(s) = specs.get_mut(mi) {
                s.parent = Some(m);
                s.transform.opacity *= opacity;
                s.enabled &= enabled;
                // a group's Depth carries its layers (F10-C19d)
                s.depth += gdepth;
            }
        }
    }
}

/// The nearest a layer may come to the camera (px): closer, or behind it, it is not shown.
const NEAR: f64 = 1.0;

/// See the layers through the graphic's camera (F10-C19d), the first visible camera layer: a
/// layer at Depth `z` is `Perspective Distance + z − Z Position` from it and shrinks or grows by
/// Perspective Distance over that, about the camera's Position, which is shown at the frame's
/// centre (turned by its Rotation). Moving the camera moves near layers more than far ones.
/// Without a camera, Depth does nothing. The layers keep their stacking order.
fn apply_camera(specs: &mut [LayerSpec], canvas: (u32, u32)) {
    let Some(cam) = specs.iter().find(|s| s.enabled && matches!(s.content, LayerContent::Camera(_))) else { return };
    let LayerContent::Camera(cp) = cam.content else { return };
    let (pos, roll) = (cam.transform.position, cam.transform.rotation);
    let f = cp.distance.clamp(50.0, 100_000.0);
    if !(f.is_finite() && cp.z.is_finite() && pos.x.is_finite() && pos.y.is_finite() && roll.is_finite()) {
        return;
    }
    let centre = Affine::translate(f64::from(canvas.0) / 2.0, f64::from(canvas.1) / 2.0).then_apply(&Affine::rotate_deg(-roll));
    for s in specs.iter_mut().filter(|s| !matches!(s.content, LayerContent::Group(_) | LayerContent::Camera(_))) {
        let z = if s.depth.is_finite() { s.depth } else { 0.0 };
        let d = f + z - cp.z;
        if d.is_nan() || d < NEAR {
            // at or behind the camera
            s.enabled = false;
            continue;
        }
        let k = f / d;
        let view = centre.then_apply(&Affine::scale(k, k)).then_apply(&Affine::translate(-pos.x, -pos.y));
        s.parent = Some(view.then_apply(&s.parent.unwrap_or(Affine::IDENTITY)));
    }
}

/// The roll / crawl offset [`item_layer_specs`] adds to every layer's position at media time
/// `mt`: an editor subtracts it to get the position the layer was given.
pub fn item_roll_offset(item: &TrackItem, mt: Tick, canvas: (u32, u32)) -> (f64, f64) {
    let Some(meta) = item.graphic.as_deref().filter(|m| m.roll.mode != cfa4_project::RollMode::Off) else { return (0.0, 0.0) };
    let (_, u, d) = graphic_time(item, mt);
    let (_, specs) = unrolled_specs(item, mt, canvas);
    content_bounds(&specs).map_or((0.0, 0.0), |cb| roll_offset(&meta.roll, u, d, canvas, cb))
}

/// Move every layer by the roll / crawl offset at clip time `u` of a clip `d` long.
pub fn apply_roll(meta: &GraphicMeta, specs: &mut [LayerSpec], u: Tick, d: Tick, canvas: (u32, u32)) {
    if meta.roll.mode == cfa4_project::RollMode::Off {
        return;
    }
    let Some(cb) = content_bounds(specs) else { return };
    let (dx, dy) = roll_offset(&meta.roll, u, d, canvas, cb);
    for s in specs.iter_mut() {
        match &mut s.parent {
            // a group member rolls with its group: the offset goes after the group's turn and scale
            Some(p) => *p = Affine::translate(dx, dy).then_apply(p),
            None => s.transform.position = Vec2::new(s.transform.position.x + dx, s.transform.position.y + dy),
        }
    }
}

/// Draw all layers of a graphic clip at media time `mt` onto `out`; `m` maps graphic canvas
/// pixels to `out` pixels.
pub fn render_graphic(item: &TrackItem, mt: Tick, canvas: (u32, u32), m: &Affine, out: &mut Image) {
    render_graphic_with(item, mt, canvas, m, out, None);
}

/// [`render_graphic`] with the pictures of media layers from `media` (F10-C19b).
pub fn render_graphic_with(item: &TrackItem, mt: Tick, canvas: (u32, u32), m: &Affine, out: &mut Image, media: Option<&dyn LayerMedia>) {
    let specs: Vec<LayerSpec> = item_layer_specs(item, mt, canvas).into_iter().map(|(_, s)| s).collect();
    draw_specs(&specs, m, out, media);
}

/// Draw a graphic's layers (an effect list, without clip settings) at time `t` onto `out`.
pub fn render_graphic_layers(effects: &[EffectInstance], t: Tick, canvas: (u32, u32), m: &Affine, out: &mut Image) {
    draw_specs(&graphic_specs(effects, t, canvas), m, out, None);
}

/// A layer's raster: through the cache, or for a media layer with its picture from `media`.
fn layer_raster(spec: &LayerSpec, lm: &Xform, cw: usize, ch: usize, media: Option<&dyn LayerMedia>) -> Option<Arc<LayerRaster>> {
    let LayerContent::Media(md) = &spec.content else { return raster_layer_cached(spec, lm, cw, ch) };
    if !spec.enabled || spec.transform.opacity <= 0.0 {
        return None;
    }
    let (media, item) = (media?, md.item?);
    // about as many pixels as the box covers on the output (a covering picture is cut, so a
    // little more is asked for)
    let s = xform_scale(lm).max(1e-6);
    let k = if md.fit == 1 { 1.5 } else { 1.0 };
    let want = ((md.size.0 * s * k).clamp(1.0, 16_384.0) as u32, (md.size.1 * s * k).clamp(1.0, 16_384.0) as u32);
    let pic = media.picture(item, md.time, md.looped, want)?;
    raster_layer_with(spec, lm, cw, ch, Some(&pic)).map(Arc::new)
}

fn draw_specs(specs: &[LayerSpec], m: &Affine, out: &mut Image, media: Option<&dyn LayerMedia>) {
    // masks and blend modes act only on the layers below them in the graphic, so the graphic is
    // then put together on its own and never reaches what is under the clip
    let own = specs.iter().any(|s| s.enabled && (s.mask.is_some() || s.blend != 0));
    let mut rasters = Vec::new();
    for spec in specs {
        let lm = xform(&m.then_apply(&layer_matrix(spec)));
        match layer_raster(spec, &lm, out.w, out.h, media) {
            Some(r) if own => rasters.push(Placed { r, mask: spec.mask, blend: Blend::from_index(spec.blend) }),
            Some(r) => composite_raster(out, &r, 0, 0),
            // a mask with no ink keeps nothing (an inverted one cuts nothing)
            None if spec.enabled && spec.mask == Some(false) => {
                rasters.push(Placed { r: Arc::new(LayerRaster { x: 0, y: 0, img: Image::new(0, 0) }), mask: Some(false), blend: Blend::Normal })
            }
            None => {}
        }
    }
    if own {
        let mut img = Image::new(out.w, out.h);
        compose_rasters(&mut img, &rasters, 0, 0);
        let whole = LayerRaster { x: 0, y: 0, img };
        composite_raster(out, &whole, 0, 0);
    }
}

/// All layers composed into one tight image (for the GPU plan): `(image, x, y)` in output pixels.
pub fn render_graphic_tight(item: &TrackItem, mt: Tick, canvas: (u32, u32), m: &Affine, w: usize, h: usize) -> Option<(Image, i32, i32)> {
    render_graphic_tight_with(item, mt, canvas, m, w, h, None)
}

/// [`render_graphic_tight`] with the pictures of media layers from `media` (F10-C19b).
pub fn render_graphic_tight_with(
    item: &TrackItem,
    mt: Tick,
    canvas: (u32, u32),
    m: &Affine,
    w: usize,
    h: usize,
    media: Option<&dyn LayerMedia>,
) -> Option<(Image, i32, i32)> {
    let mut rasters: Vec<Placed> = Vec::new();
    for (_, spec) in item_layer_specs(item, mt, canvas) {
        match layer_raster(&spec, &xform(&m.then_apply(&layer_matrix(&spec))), w, h, media) {
            Some(r) => rasters.push(Placed { r, mask: spec.mask, blend: Blend::from_index(spec.blend) }),
            // a mask with no ink keeps nothing below it
            None if spec.enabled && spec.mask == Some(false) => rasters.clear(),
            None => {}
        }
    }
    // only drawn layers decide the extent: a mask can only take away
    let drawn = || rasters.iter().filter(|p| p.mask.is_none()).map(|p| &p.r);
    let x0 = drawn().map(|r| r.x).min()?.max(0);
    let y0 = drawn().map(|r| r.y).min()?.max(0);
    let x1 = drawn().map(|r| r.x + r.img.w as i32).max()?.min(w as i32);
    let y1 = drawn().map(|r| r.y + r.img.h as i32).max()?.min(h as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut img = Image::new((x1 - x0) as usize, (y1 - y0) as usize);
    compose_rasters(&mut img, &rasters, -x0, -y0);
    Some((img, x0, y0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_project::graphic::{new_shape_layer, new_text_layer};
    use cfa4_project::{ParamValue, find_effect};

    fn set(e: &mut EffectInstance, k: &str, v: ParamValue) {
        e.params.get_mut(k).unwrap_or_else(|| panic!("{k}")).value = v;
    }

    /// A 5 s graphic clip holding `layers` (canvas 400×300 at 25 fps).
    fn graphic_item(layers: Vec<EffectInstance>) -> TrackItem {
        let mut p = cfa4_project::Project::new("t");
        let rate = cfa4_time::FrameRate::FPS_25;
        let g = p.add_item("G", cfa4_project::Label::Rose, cfa4_project::ItemKind::Graphic { width: 400, height: 300, rate }, None);
        let mut it =
            p.make_track_item(g, cfa4_project::TrackKind::Video, Tick::ZERO, cfa4_time::TimeRange::new(Tick::ZERO, Tick::from_seconds_f64(5.0)), rate).unwrap();
        it.effects.extend(layers);
        it
    }

    fn ink_box(img: &Image) -> Option<[usize; 4]> {
        let mut b: Option<[usize; 4]> = None;
        for y in 0..img.h {
            for x in 0..img.w {
                if img.get(x, y)[3] > 0.5 {
                    b = Some(match b {
                        Some(a) => [a[0].min(x), a[1].min(y), a[2].max(x), a[3].max(y)],
                        None => [x, y, x, y],
                    });
                }
            }
        }
        b
    }

    #[test]
    fn arc_and_perspective_warp_the_text() {
        let draw = |arc: f64, tilt: f64| {
            let mut e = new_text_layer("CURVED TITLE", Vec2::new(40.0, 200.0), 48.0);
            set(&mut e, "arc", ParamValue::Float(arc));
            set(&mut e, "persp_tilt", ParamValue::Float(tilt));
            let mut img = Image::new(600, 400);
            render_graphic_layers(&[e.clone()], Tick::ZERO, (600, 400), &Affine::IDENTITY, &mut img);
            let spec = eval_layer(&e, Tick::ZERO, (600, 400)).unwrap();
            (ink_box(&img).expect("ink"), layer_local_bounds(&spec), img)
        };
        let (flat, flat_b, _) = draw(0.0, 0.0);
        let (arched, arched_b, img) = draw(120.0, 0.0);
        // the ends fall below the straight baseline, so the ink grows taller and narrower
        assert!(arched[3] > flat[3] + 10, "{arched:?} vs {flat:?}");
        assert!(arched[2] - arched[0] < flat[2] - flat[0], "{arched:?} vs {flat:?}");
        assert!(arched_b[3] > flat_b[3] + 10.0, "the selection box follows the arc: {arched_b:?}");
        // the middle letters stay up, the outer ones come down: no ink in the bottom centre
        let mid = (arched[0] + arched[2]) / 2;
        assert!((arched[3] - 5..=arched[3]).all(|y| img.get(mid, y)[3] < 0.5));
        let (tilted, _, _) = draw(0.0, 60.0);
        assert!(tilted[3] - tilted[1] < flat[3] - flat[1], "tilting back flattens the text: {tilted:?} vs {flat:?}");
    }

    #[test]
    fn glow_lights_around_the_ink() {
        let draw = |glow: bool| {
            let mut e = new_shape_layer(0, Vec2::new(200.0, 150.0), Vec2::new(100.0, 60.0), vec![]);
            set(&mut e, "glow", ParamValue::Bool(glow));
            set(&mut e, "glow_color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
            set(&mut e, "glow_opacity", ParamValue::Float(100.0));
            let mut img = Image::new(400, 300);
            render_graphic_layers(&[e], Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        let (plain, lit) = (draw(false), draw(true));
        // just outside the right edge (x 250): dark without the glow, green with it
        assert_eq!(plain.get(256, 150)[3], 0.0);
        let p = lit.get(256, 150);
        assert!(p[3] > 0.2 && p[1] > p[0] && p[1] > p[2], "{p:?}");
        // the fill itself is unchanged
        assert_eq!(lit.get(200, 150), plain.get(200, 150));
    }

    #[test]
    fn a_layer_masks_the_layers_below_it() {
        let backdrop = || {
            let mut e = new_shape_layer(0, Vec2::new(200.0, 150.0), Vec2::new(400.0, 300.0), vec![]);
            set(&mut e, "fill_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
            e
        };
        let mask = |invert: bool| {
            let mut e = new_shape_layer(1, Vec2::new(200.0, 150.0), Vec2::new(100.0, 100.0), vec![]);
            set(&mut e, "mask", ParamValue::Bool(true));
            set(&mut e, "mask_invert", ParamValue::Bool(invert));
            e
        };
        let above = || {
            let mut e = new_shape_layer(0, Vec2::new(20.0, 20.0), Vec2::new(20.0, 20.0), vec![]);
            set(&mut e, "fill_color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
            e
        };
        let draw = |layers: Vec<EffectInstance>| {
            // what is under the clip (blue) is never touched by a mask
            let mut img = Image::new(400, 300);
            img.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.0, 0.0, 1.0, 1.0]));
            render_graphic_layers(&layers, Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        let red = |p: [f32; 4]| p[0] > 0.9 && p[2] < 0.05;
        let blue = |p: [f32; 4]| p[2] > 0.9 && p[0] < 0.05 && p[1] < 0.05;
        let img = draw(vec![backdrop(), mask(false), above()]);
        assert!(red(img.get(200, 150)), "kept inside the ellipse");
        assert!(blue(img.get(30, 280)), "cut away outside it, showing what is under the clip");
        assert!(img.get(20, 20)[1] > 0.9, "a layer above the mask is not masked");
        let img = draw(vec![backdrop(), mask(true)]);
        assert!(blue(img.get(200, 150)) && red(img.get(30, 280)), "an inverted mask cuts the ellipse out");
        // the GPU path's tight image agrees
        let it = graphic_item(vec![backdrop(), mask(false)]);
        let (tight, x, y) = render_graphic_tight(&it, Tick::ZERO, (400, 300), &Affine::IDENTITY, 400, 300).unwrap();
        let at = |px: usize, py: usize| tight.get(px - x as usize, py - y as usize);
        assert!(red(at(200, 150)) && at(30, 280)[3] == 0.0);
    }

    #[test]
    fn a_layer_blends_with_the_layers_below_it_in_the_graphic() {
        // grey backdrop over the left half, then a full-frame half-red layer in Multiply
        let backdrop = || {
            let mut e = new_shape_layer(0, Vec2::new(100.0, 150.0), Vec2::new(200.0, 300.0), vec![]);
            set(&mut e, "fill_color", ParamValue::Color([0.5, 0.5, 0.5, 1.0]));
            e
        };
        let top = |blend: u32| {
            let mut e = new_shape_layer(0, Vec2::new(200.0, 150.0), Vec2::new(400.0, 300.0), vec![]);
            set(&mut e, "fill_color", ParamValue::Color([1.0, 0.5, 0.5, 1.0]));
            set(&mut e, "blend", ParamValue::Choice(blend));
            e
        };
        let multiply = cfa4_project::effect::BLEND_MODES.iter().position(|m| *m == "Multiply").unwrap() as u32;
        assert_eq!(Blend::from_index(multiply), Blend::Multiply);
        let draw = |layers: Vec<EffectInstance>| {
            // what is under the clip (blue) is never blended with: the graphic is put together first
            let mut img = Image::new(400, 300);
            img.px.chunks_mut(4).for_each(|p| p.copy_from_slice(&[0.0, 0.0, 1.0, 1.0]));
            render_graphic_layers(&layers, Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        let normal = draw(vec![backdrop(), top(0)]);
        let mixed = draw(vec![backdrop(), top(multiply)]);
        let (n, m) = (normal.get(100, 150), mixed.get(100, 150));
        assert!((n[0] - 1.0).abs() < 1e-3, "normal covers the grey: {n:?}");
        // multiply (on display values: grey 0.5 × 1 and × 0.5): red keeps the grey, green and
        // blue darken it; stored in linear light
        let lin = |v: f32| cfa4_color::srgb_to_linear(v);
        assert!((m[0] - lin(0.5)).abs() < 1e-3 && (m[1] - lin(0.25)).abs() < 1e-3 && (m[2] - m[1]).abs() < 1e-5, "{m:?}");
        // where only the clip's picture is below, the layer is drawn as it is
        assert_eq!(mixed.get(300, 150), normal.get(300, 150));
        // the GPU path's tight image agrees
        let it = graphic_item(vec![backdrop(), top(multiply)]);
        let (tight, x, y) = render_graphic_tight(&it, Tick::ZERO, (400, 300), &Affine::IDENTITY, 400, 300).unwrap();
        let t = tight.get(100 - x as usize, 150 - y as usize);
        assert!(t.iter().zip(m).all(|(a, b)| (a - b).abs() < 1e-5), "{t:?} {m:?}");
        // an unknown mode (hostile file) is Normal
        let mut e = top(0);
        e.params.get_mut("blend").unwrap().value = ParamValue::Choice(9_999);
        assert_eq!(draw(vec![backdrop(), e]).get(100, 150), n);
    }

    #[test]
    fn a_reveal_uncovers_the_layer() {
        let draw = |kind: u32, progress: f64| {
            let mut e = new_shape_layer(0, Vec2::new(200.0, 150.0), Vec2::new(200.0, 100.0), vec![]);
            set(&mut e, "reveal", ParamValue::Choice(kind));
            set(&mut e, "reveal_progress", ParamValue::Float(progress));
            set(&mut e, "reveal_softness", ParamValue::Float(0.0));
            let mut img = Image::new(400, 300);
            render_graphic_layers(&[e], Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        // the box runs from x 100 to 300 and y 100 to 200
        let half = draw(1, 50.0);
        assert!(half.get(150, 150)[3] > 0.9 && half.get(250, 150)[3] == 0.0, "left to right, half way");
        let half = draw(2, 50.0);
        assert!(half.get(150, 150)[3] == 0.0 && half.get(250, 150)[3] > 0.9, "right to left");
        let half = draw(3, 50.0);
        assert!(half.get(200, 120)[3] > 0.9 && half.get(200, 180)[3] == 0.0, "top to bottom");
        let half = draw(5, 50.0);
        assert!(half.get(200, 150)[3] > 0.9 && half.get(110, 150)[3] == 0.0, "from the centre");
        assert!(draw(1, 0.0).px.iter().all(|v| *v == 0.0), "nothing at 0 %");
        assert!(draw(1, 100.0).get(299, 150)[3] > 0.9, "everything at 100 %");
        // a soft edge fades
        let rv = Reveal { kind: 1, progress: 0.5, softness: 40.0 };
        let lb = [100.0, 100.0, 300.0, 200.0];
        let (a, b, c) = (reveal_factor(&rv, lb, 120.0, 150.0), reveal_factor(&rv, lb, 200.0, 150.0), reveal_factor(&rv, lb, 290.0, 150.0));
        assert!(a == 1.0 && b > 0.0 && b < 1.0 && c == 0.0, "{a} {b} {c}");
        assert_eq!(reveal_factor(&Reveal { progress: 0.0, ..rv.clone() }, lb, 100.0, 150.0), 0.0);
        assert_eq!(reveal_factor(&Reveal { progress: 1.0, ..rv }, lb, 300.0, 150.0), 1.0);
    }

    #[test]
    fn letters_animate_in_one_after_another() {
        let draw = |progress: f64, unit: u32| {
            let mut e = new_text_layer("ABCDEF", Vec2::new(40.0, 150.0), 48.0);
            set(&mut e, "char_anim", ParamValue::Choice(unit));
            set(&mut e, "char_progress", ParamValue::Float(progress));
            set(&mut e, "char_overlap", ParamValue::Float(0.0));
            set(&mut e, "char_offset", ParamValue::Vec2(Vec2::new(0.0, 80.0)));
            let mut img = Image::new(400, 300);
            render_graphic_layers(&[e], Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        let plain = {
            let e = new_text_layer("ABCDEF", Vec2::new(40.0, 150.0), 48.0);
            let mut img = Image::new(400, 300);
            render_graphic_layers(&[e], Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img);
            img
        };
        assert!(draw(0.0, 1).px.iter().all(|v| *v == 0.0), "every letter starts transparent");
        assert!(draw(100.0, 1).px == plain.px, "at 100 % the text is as laid out");
        // half way: the first letters are in place, the last ones not yet
        let half = draw(50.0, 1);
        let b = ink_box(&plain).unwrap();
        let cols =
            |img: &Image, x0: usize, x1: usize| (x0..x1).flat_map(|x| (b[1]..=b[3]).map(move |y| (x, y))).filter(|&(x, y)| img.get(x, y)[3] > 0.5).count();
        let third = (b[2] - b[0]) / 3;
        assert!(cols(&half, b[0], b[0] + third) > cols(&plain, b[0], b[0] + third) * 9 / 10, "the first letters are in");
        assert_eq!(cols(&half, b[2] - third / 2, b[2] + 1), 0, "the last letter has not arrived");
        // one word moves as one: at 0 % nothing, at 100 % everything
        assert!(draw(0.0, 2).px.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn per_character_fill_and_size() {
        use cfa4_project::graphic_design::{CharStyle, LayerExtra, StyleRun};
        let mut e = new_text_layer("AAAA", Vec2::new(20.0, 100.0), 60.0);
        set(&mut e, "fill_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        let red = CharStyle { fill: Some([1.0, 0.0, 0.0, 1.0]), ..Default::default() };
        e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 2, end: 4, style: red }], ..Default::default() }));
        let mut img = Image::new(400, 200);
        render_graphic_layers(&[e.clone()], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img);
        let l = text_layout(match &eval_layer(&e, Tick::ZERO, (400, 200)).unwrap().content {
            LayerContent::Text(t) => t,
            _ => unreachable!(),
        });
        let split = 20.0 + l.caret(2).0;
        let (mut white, mut red_px) = (0, 0);
        for y in 0..200 {
            for x in 0..400 {
                let p = img.get(x, y);
                if p[3] > 0.9 {
                    if p[1] > 0.9 {
                        white += 1;
                        assert!((x as f32) < split + 1.0, "white only in the first half at {x}");
                    } else if p[0] > 0.9 && p[1] < 0.05 {
                        red_px += 1;
                        assert!((x as f32) > split - 1.0, "red only in the second half at {x}");
                    }
                }
            }
        }
        assert!(white > 200 && red_px > 200, "{white} {red_px}");
        // a bigger run is taller and sits on the same baseline
        let big = CharStyle { size: Some(120.0), ..Default::default() };
        e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 3, end: 4, style: big }], ..Default::default() }));
        let mut img2 = Image::new(400, 200);
        render_graphic_layers(&[e], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img2);
        let (b1, b2) = (ink_box(&img).unwrap(), ink_box(&img2).unwrap());
        assert!(b2[1] + 30 < b1[1], "the big letter rises higher: {b1:?} {b2:?}");
        assert!(b2[3].abs_diff(b1[3]) <= 1, "same baseline: {b1:?} {b2:?}");
    }

    #[test]
    fn pinned_box_follows_text_growth() {
        use cfa4_project::graphic_design::{LayerExtra, Pin, PinTarget};
        let mut t = new_text_layer("Hi", Vec2::new(50.0, 100.0), 40.0);
        t.layer = Some(Box::new(LayerExtra { uid: 1, ..Default::default() }));
        let mut bx = new_shape_layer(0, Vec2::new(60.0, 90.0), Vec2::new(40.0, 40.0), vec![]);
        let tb = layer_bounds(&eval_layer(&t, Tick::ZERO, (400, 300)).unwrap());
        let padded = [tb[0] - 10.0, tb[1] - 10.0, tb[2] + 10.0, tb[3] + 10.0];
        let pin = Pin::new(PinTarget::Layer(1), [true; 4], padded, tb);
        bx.layer = Some(Box::new(LayerExtra { uid: 2, pin: Some(pin), ..Default::default() }));
        for text in ["Hi", "Hello there, world"] {
            set(&mut t, "text", ParamValue::Text(text.into()));
            let specs = graphic_specs(&[bx.clone(), t.clone()], Tick::ZERO, (400, 300));
            let (b, tt) = (layer_bounds(&specs[0]), layer_bounds(&specs[1]));
            for k in 0..4 {
                let want = tt[k] + if k < 2 { -10.0 } else { 10.0 };
                assert!((b[k] - want).abs() < 1e-3, "{text}: edge {k}: {b:?} vs {tt:?}");
            }
        }
    }

    #[test]
    fn roll_moves_the_whole_graphic() {
        use cfa4_project::graphic_design::{GraphicMeta, Roll, RollMode};
        let e = new_shape_layer(0, Vec2::new(200.0, 150.0), Vec2::new(100.0, 100.0), vec![]);
        let mut item = graphic_item(vec![e]);
        item.graphic = Some(Box::new(GraphicMeta {
            roll: Roll { mode: RollMode::Roll, start_off_screen: true, end_off_screen: true, ..Default::default() },
            ..Default::default()
        }));
        let at = |item: &TrackItem, s: f64| {
            let sp = item_layer_specs(item, Tick::from_seconds_f64(s), (400, 300));
            layer_bounds(&sp[0].1)
        };
        // the box (y 100..200) starts with its top at the frame bottom and ends above the frame
        assert!((at(&item, 0.0)[1] - 300.0).abs() < 1e-6);
        assert!(at(&item, 5.0)[3].abs() < 1e-6);
        // half way: offset (200 + (-200)) / 2 = 0 → back where it was laid out
        assert!((at(&item, 2.5)[1] - 100.0).abs() < 1e-6, "{:?}", at(&item, 2.5));
        let mut img = Image::new(400, 300);
        render_graphic(&item, Tick::from_seconds_f64(2.5), (400, 300), &Affine::IDENTITY, &mut img);
        assert!(img.get(200, 150)[3] > 0.9, "centre at mid-roll");
        let mut img0 = Image::new(400, 300);
        render_graphic(&item, Tick::ZERO, (400, 300), &Affine::IDENTITY, &mut img0);
        assert!(ink_box(&img0).is_none(), "off screen at the start");
    }

    #[test]
    fn text_layer_renders_white_text_at_position() {
        let e = new_text_layer("HELLO", Vec2::new(100.0, 150.0), 60.0);
        let mut img = Image::new(400, 200);
        render_graphic_layers(&[e], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img);
        let ink: Vec<(usize, usize)> = (0..200).flat_map(|y| (0..400).map(move |x| (x, y))).filter(|&(x, y)| img.get(x, y)[3] > 0.5).collect();
        assert!(ink.len() > 500);
        let minx = ink.iter().map(|p| p.0).min().unwrap();
        let maxy = ink.iter().map(|p| p.1).max().unwrap();
        assert!((98..=106).contains(&minx), "starts at the position: {minx}");
        assert!((145..=152).contains(&maxy), "sits on the baseline: {maxy}");
        assert!(img.get(ink[0].0, ink[0].1)[0] > 0.4, "white");
    }

    #[test]
    fn shape_appearance_layers() {
        let mut e = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(80.0, 40.0), vec![]);
        set(&mut e, "fill_color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        set(&mut e, "stroke", ParamValue::Bool(true));
        set(&mut e, "stroke_width", ParamValue::Float(6.0));
        set(&mut e, "stroke_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        set(&mut e, "shadow", ParamValue::Bool(true));
        set(&mut e, "shadow_distance", ParamValue::Float(20.0));
        set(&mut e, "shadow_blur", ParamValue::Float(0.0));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[e], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        let p = img.get(100, 100);
        assert!(p[2] > 0.9 && p[0] < 0.05, "blue fill {p:?}");
        let s = img.get(100, 78);
        assert!(s[0] > 0.9 && s[2] < 0.05, "red outer stroke above the box {s:?}");
        // shadow: below-right of the box, outside the stroke
        let sh = img.get(150, 135);
        assert!(sh[3] > 0.5 && sh[0] < 0.05 && sh[2] < 0.05, "black shadow {sh:?}");
        assert_eq!(img.get(20, 20)[3], 0.0);
    }

    /// The number of pixels a trimmed rectangle layer lights, and which ones.
    fn trim_lit(start: f64, end: f64, offset: f64, width: f64) -> Vec<(usize, usize)> {
        let mut e = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(80.0, 40.0), vec![]);
        set(&mut e, "fill_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        set(&mut e, "trim", ParamValue::Bool(true));
        set(&mut e, "trim_start", ParamValue::Float(start));
        set(&mut e, "trim_end", ParamValue::Float(end));
        set(&mut e, "trim_offset", ParamValue::Float(offset));
        set(&mut e, "trim_width", ParamValue::Float(width));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[e], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        (0..200).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|&(x, y)| img.get(x, y)[3] > 0.5).collect()
    }

    #[test]
    fn trim_path_draws_only_the_asked_part_of_the_outline_as_a_line() {
        let full = trim_lit(0.0, 100.0, 0.0, 4.0);
        let quarter = trim_lit(0.0, 25.0, 0.0, 4.0);
        // the outline is a line, not a filled box
        assert!(!full.contains(&(100, 100)) && !quarter.contains(&(100, 100)));
        assert!(full.len() > 800, "the whole outline lights {} px", full.len());
        let ratio = quarter.len() as f64 / full.len() as f64;
        assert!((0.2..0.32).contains(&ratio), "a quarter of the length lights about a quarter: {ratio}");
        // moving the window moves the lit part; a wrapped window (0.9 + 0.25) is still a quarter
        let moved = trim_lit(0.0, 25.0, 50.0, 4.0);
        assert!(moved.iter().filter(|p| quarter.contains(p)).count() < moved.len() / 4);
        let wrapped = trim_lit(0.0, 25.0, 90.0, 4.0);
        assert!((wrapped.len() as f64 / quarter.len() as f64 - 1.0).abs() < 0.15, "{} vs {}", wrapped.len(), quarter.len());
        // nothing to show, and a hostile width, draw nothing without panicking
        assert!(trim_lit(30.0, 30.0, 0.0, 4.0).is_empty());
        assert!(trim_lit(0.0, 100.0, 0.0, 0.0).is_empty());
        let _ = trim_lit(-1e9, f64::NAN, 1e30, 1e12);
    }

    #[test]
    fn linear_gradient_runs_left_to_right_on_a_shape_and_on_text() {
        let mut shape = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(80.0, 40.0), vec![]);
        set(&mut shape, "fill_kind", ParamValue::Choice(1));
        set(&mut shape, "gradient_start", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        set(&mut shape, "gradient_end", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        set(&mut shape, "gradient_angle", ParamValue::Float(0.0));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[shape], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        let left = img.get(70, 100);
        let right = img.get(130, 100);
        assert!(left[3] > 0.9 && left[0] > left[2], "redder on the left {left:?}");
        assert!(right[3] > 0.9 && right[2] > right[0], "bluer on the right {right:?}");

        let mut text = new_text_layer("HHHHHHHH", Vec2::new(16.0, 90.0), 64.0);
        set(&mut text, "fill_kind", ParamValue::Choice(1));
        set(&mut text, "gradient_start", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        set(&mut text, "gradient_end", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        let mut img = Image::new(500, 180);
        render_graphic_layers(&[text], Tick::ZERO, (500, 180), &Affine::IDENTITY, &mut img);
        let ink: Vec<(usize, usize)> = (0..img.h).flat_map(|y| (0..img.w).map(move |x| (x, y))).filter(|&(x, y)| img.get(x, y)[3] > 0.8).collect();
        let minx = ink.iter().map(|p| p.0).min().unwrap();
        let maxx = ink.iter().map(|p| p.0).max().unwrap();
        let span = (maxx - minx).max(1);
        let (mut ln, mut rn, mut ls, mut rs) = (0.0_f32, 0.0, 0.0, 0.0);
        for &(x, y) in &ink {
            let p = img.get(x, y)[0];
            if x < minx + span / 3 {
                ls += p;
                ln += 1.0;
            } else if x > maxx - span / 3 {
                rs += p;
                rn += 1.0;
            }
        }
        assert!(ln > 30.0 && rn > 30.0, "ink on both ends of the title: {ln} {rn} x {minx}..{maxx}");
        assert!(ls / ln > rs / rn + 0.15, "text ramps from red to blue: {} {}", ls / ln, rs / rn);
    }

    #[test]
    fn a_gradient_with_stops_passes_through_every_stop() {
        let mut shape = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(80.0, 40.0), vec![]);
        set(&mut shape, "fill_kind", ParamValue::Choice(1));
        // red, green in the middle, blue: the stops win over gradient_start / gradient_end
        set(&mut shape, "gradient_start", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        let stops = vec![[0.0, 1.0, 0.0, 0.0, 1.0], [0.5, 0.0, 1.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0, 1.0]];
        shape.params.insert("gradient_stops".into(), cfa4_project::Param::new(ParamValue::Gradient(stops)));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[shape.clone()], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        let (left, mid, right) = (img.get(62, 100), img.get(100, 100), img.get(138, 100));
        assert!(left[0] > 0.8 && left[2] < 0.05, "red first {left:?}");
        assert!(mid[1] > 0.9 && mid[0] < 0.05 && mid[2] < 0.05, "green in the middle {mid:?}");
        assert!(right[2] > 0.8 && right[0] < 0.05, "blue last {right:?}");

        // one stop, or numbers that are not numbers, draw the two-colour ramp instead of failing
        for bad in [vec![[0.5, 0.0, 1.0, 0.0, 1.0]], vec![[f32::NAN; 5], [f32::INFINITY; 5]]] {
            shape.params.insert("gradient_stops".into(), cfa4_project::Param::new(ParamValue::Gradient(bad)));
            let mut img = Image::new(200, 200);
            render_graphic_layers(&[shape.clone()], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
            assert!(img.get(62, 100)[2] > 0.5, "white-to-grey ramp: {:?}", img.get(62, 100));
        }
    }

    #[test]
    fn linear_gradient_blends_in_linear_light_and_turns_with_the_layer() {
        let mut shape = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(80.0, 40.0), vec![]);
        set(&mut shape, "fill_kind", ParamValue::Choice(1));
        set(&mut shape, "gradient_start", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        set(&mut shape, "gradient_end", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[shape.clone()], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        let mid = img.get(100, 100)[0];
        // Linear-light midpoint is ~0.5. An sRGB midpoint converted to linear is ~0.21.
        assert!(mid > 0.4 && mid < 0.6, "centre of black→white is linear 0.5, got {mid}");
        assert!(img.get(70, 100)[0] < mid && mid < img.get(130, 100)[0]);

        set(&mut shape, "gradient_start", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        set(&mut shape, "gradient_end", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        set(&mut shape, "rotation", ParamValue::Float(90.0));
        let mut turned = Image::new(200, 200);
        render_graphic_layers(&[shape], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut turned);
        let top = turned.get(100, 70);
        let bot = turned.get(100, 130);
        assert!(top[3] > 0.9 && bot[3] > 0.9, "the rotated ramp is inside the shape: {top:?} {bot:?}");
        assert!(top[0] > top[2], "clockwise 90° carries the start colour to the top {top:?}");
        assert!(bot[2] > bot[0], "and the end colour to the bottom {bot:?}");
    }

    #[test]
    fn linear_gradient_keeps_a_per_character_fill_solid() {
        use cfa4_project::graphic_design::{CharStyle, LayerExtra, StyleRun};
        let mut e = new_text_layer("AAAA", Vec2::new(20.0, 100.0), 60.0);
        set(&mut e, "fill_kind", ParamValue::Choice(1));
        set(&mut e, "gradient_start", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        set(&mut e, "gradient_end", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        let red = CharStyle { fill: Some([1.0, 0.0, 0.0, 1.0]), ..Default::default() };
        e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 2, end: 4, style: red }], ..Default::default() }));
        let mut img = Image::new(400, 200);
        render_graphic_layers(&[e.clone()], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img);
        let l = text_layout(match &eval_layer(&e, Tick::ZERO, (400, 200)).unwrap().content {
            LayerContent::Text(t) => t,
            _ => unreachable!(),
        });
        let split = 20.0 + l.caret(2).0;
        let (mut green, mut red_px) = (0, 0);
        for y in 0..200 {
            for x in 0..400 {
                let p = img.get(x, y);
                if p[3] < 0.8 {
                    continue;
                }
                if (x as f32) < split - 1.0 && p[1] > p[0] && p[1] > p[2] {
                    green += 1;
                } else if (x as f32) > split + 1.0 && p[0] > 0.9 && p[1] < 0.05 {
                    red_px += 1;
                }
            }
        }
        assert!(green > 80 && red_px > 80, "gradient on the plain letters, solid red on the styled ones: {green} {red_px}");
    }

    #[test]
    fn inner_and_centre_strokes() {
        for (kind, inside, outside) in [(2u32, true, false), (1, true, true)] {
            let mut e = new_shape_layer(2, Vec2::new(100.0, 100.0), Vec2::new(120.0, 120.0), vec![]);
            set(&mut e, "sides", ParamValue::Float(4.0));
            set(&mut e, "stroke", ParamValue::Bool(true));
            set(&mut e, "stroke_width", ParamValue::Float(6.0));
            set(&mut e, "stroke_type", ParamValue::Choice(kind));
            set(&mut e, "stroke_color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
            let mut img = Image::new(200, 200);
            render_graphic_layers(&[e], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
            // diamond: top vertex at y = 40; probe straight below/above the right vertex (160, 100)
            let green = |x: usize| {
                let p = img.get(x, 100);
                p[1] > 0.9 && p[0] < 0.1
            };
            assert_eq!(green(157), inside, "kind {kind} inside");
            assert_eq!(green(161), outside, "kind {kind} outside");
            assert!(!green(120), "fill in the middle");
        }
    }

    #[test]
    fn outer_stroke_without_fill_leaves_the_inside_empty() {
        let mut e = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(100.0, 100.0), vec![]);
        set(&mut e, "fill", ParamValue::Bool(false));
        set(&mut e, "stroke", ParamValue::Bool(true));
        set(&mut e, "stroke_width", ParamValue::Float(6.0));
        set(&mut e, "stroke_type", ParamValue::Choice(0));
        set(&mut e, "stroke_color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[e], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        // rectangle spans 50..150: the ring is 150..156, everything left of the edge stays clear
        let p = img.get(153, 100);
        assert!(p[1] > 0.9 && p[0] < 0.1 && p[3] > 0.9, "ring is stroke-coloured: {p:?}");
        for x in [100, 140, 148] {
            assert_eq!(img.get(x, 100)[3], 0.0, "inside at x = {x}");
        }
    }

    #[test]
    fn rotation_scale_and_opacity() {
        let mut e = new_shape_layer(0, Vec2::new(100.0, 100.0), Vec2::new(100.0, 10.0), vec![]);
        set(&mut e, "rotation", ParamValue::Float(90.0));
        set(&mut e, "opacity", ParamValue::Float(50.0));
        let mut img = Image::new(200, 200);
        render_graphic_layers(&[e.clone()], Tick::ZERO, (200, 200), &Affine::IDENTITY, &mut img);
        assert!((img.get(100, 60)[3] - 0.5).abs() < 0.02, "vertical after 90°");
        assert_eq!(img.get(60, 100)[3], 0.0);
        // a 2× output transform (e.g. Motion scale) draws vectors crisply at the larger size
        let mut big = Image::new(400, 400);
        render_graphic_layers(&[e], Tick::ZERO, (200, 200), &Affine::scale(2.0, 2.0), &mut big);
        assert!((big.get(200, 110)[3] - 0.5).abs() < 0.02);
        let q = layer_quad(&eval_layer(&find_effect("graphic_shape").unwrap().instance(), Tick::ZERO, (200, 200)).unwrap());
        assert!((q[0].x - (100.0 - 200.0)).abs() < 1e-6 && (q[2].y - (100.0 + 100.0)).abs() < 1e-6);
    }

    #[test]
    fn tight_image_matches_full_render() {
        let a = new_text_layer("Tight", Vec2::new(50.0, 80.0), 40.0);
        let b = new_shape_layer(1, Vec2::new(150.0, 120.0), Vec2::new(60.0, 60.0), vec![]);
        let fx = vec![b, a];
        let mut full = Image::new(220, 160);
        let item = graphic_item(fx);
        render_graphic(&item, Tick::ZERO, (220, 160), &Affine::IDENTITY, &mut full);
        let (tight, x, y) = render_graphic_tight(&item, Tick::ZERO, (220, 160), &Affine::IDENTITY, 220, 160).unwrap();
        assert!(tight.w < 220 && tight.h < 160);
        for yy in 0..tight.h {
            for xx in 0..tight.w {
                let (p, q) = (tight.get(xx, yy), full.get(xx + x as usize, yy + y as usize));
                assert!((p[3] - q[3]).abs() < 1e-5);
            }
        }
    }

    /// A 200×100 picture: red on the left half, green on the right; records what was asked.
    struct Pic(std::sync::Mutex<Vec<(cfa4_project::ItemId, Tick, bool)>>);

    impl LayerMedia for Pic {
        fn picture(&self, item: cfa4_project::ItemId, time: Tick, looped: bool, _want: (u32, u32)) -> Option<Arc<Image>> {
            self.0.lock().unwrap().push((item, time, looped));
            let mut img = Image::new(200, 100);
            for (i, p) in img.px.chunks_mut(4).enumerate() {
                p.copy_from_slice(if i % 200 < 100 { &[1.0, 0.0, 0.0, 1.0] } else { &[0.0, 1.0, 0.0, 1.0] });
            }
            Some(Arc::new(img))
        }
    }

    fn media_layer(fit: u32) -> EffectInstance {
        // a 100×100 box centred at (200, 150): x 150..250, y 100..200
        let mut e = cfa4_project::graphic::new_media_layer(cfa4_project::ItemId(7), Vec2::new(200.0, 150.0), Vec2::new(100.0, 100.0));
        set(&mut e, "fit", ParamValue::Choice(fit));
        e
    }

    fn draw_media(layers: Vec<EffectInstance>, t: Tick, media: Option<&dyn LayerMedia>) -> Image {
        let it = graphic_item(layers);
        let mut img = Image::new(400, 300);
        render_graphic_with(&it, t, (400, 300), &Affine::IDENTITY, &mut img, media);
        img
    }

    #[test]
    fn a_media_layer_fits_fills_or_stretches_its_picture_in_the_box() {
        let pic = Pic(Default::default());
        let red = |p: [f32; 4]| p[3] > 0.9 && p[0] > 0.9 && p[1] < 0.05;
        let green = |p: [f32; 4]| p[3] > 0.9 && p[1] > 0.9 && p[0] < 0.05;
        // Fit: the whole 2:1 picture, 100×50, letterboxed in the box (y 125..175)
        let img = draw_media(vec![media_layer(0)], Tick::ZERO, Some(&pic));
        assert!(red(img.get(170, 150)) && green(img.get(230, 150)));
        assert_eq!(img.get(200, 110)[3], 0.0, "above the picture the box stays empty");
        assert_eq!(img.get(140, 150)[3], 0.0, "nothing outside the box");
        // Fill: 200×100, cropped to the box: the box is covered, the middle of the picture shows
        let img = draw_media(vec![media_layer(1)], Tick::ZERO, Some(&pic));
        assert!(red(img.get(155, 110)) && green(img.get(245, 190)));
        assert_eq!(img.get(140, 150)[3], 0.0, "the picture is cut at the box");
        assert_eq!(img.get(260, 150)[3], 0.0);
        // Stretch: the picture is squeezed into the box
        let img = draw_media(vec![media_layer(2)], Tick::ZERO, Some(&pic));
        assert!(red(img.get(155, 105)) && green(img.get(245, 195)));
        // a corner radius rounds the picture's corners
        let mut e = media_layer(2);
        set(&mut e, "corner_radius", ParamValue::Float(50.0));
        let img = draw_media(vec![e], Tick::ZERO, Some(&pic));
        assert_eq!(img.get(152, 102)[3], 0.0, "the corner is cut away");
        assert!(red(img.get(160, 150)));
        // the GPU path's tight image agrees
        let it = graphic_item(vec![media_layer(1)]);
        let (tight, x, y) = render_graphic_tight_with(&it, Tick::ZERO, (400, 300), &Affine::IDENTITY, 400, 300, Some(&pic)).unwrap();
        assert!(red(tight.get(155 - x as usize, 110 - y as usize)));
    }

    #[test]
    fn a_media_layer_asks_for_its_item_at_its_own_time() {
        let pic = Pic(Default::default());
        let mut e = media_layer(0);
        set(&mut e, "media_start", ParamValue::Float(2.0));
        set(&mut e, "media_loop", ParamValue::Bool(true));
        draw_media(vec![e], Tick::from_seconds_f64(1.0), Some(&pic));
        let asked = pic.0.lock().unwrap().clone();
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|a| *a == (cfa4_project::ItemId(7), Tick::from_seconds_f64(3.0), true)), "{asked:?}");
        assert_eq!(cfa4_project::graphic::media_items(&graphic_item(vec![media_layer(0)]).effects), vec![cfa4_project::ItemId(7)]);
    }

    #[test]
    fn a_media_layer_without_a_picture_or_with_hostile_values_draws_nothing_and_never_panics() {
        let pic = Pic(Default::default());
        let empty = |img: &Image| img.px.chunks(4).all(|p| p[3] == 0.0);
        // no media source (a template preview) or a missing item: nothing, not a grey box
        assert!(empty(&draw_media(vec![media_layer(0)], Tick::ZERO, None)));
        struct NoPic;
        impl LayerMedia for NoPic {
            fn picture(&self, _: cfa4_project::ItemId, _: Tick, _: bool, _: (u32, u32)) -> Option<Arc<Image>> {
                None
            }
        }
        assert!(empty(&draw_media(vec![media_layer(1)], Tick::ZERO, Some(&NoPic))));
        // hostile sizes, fit, start and radius from a damaged file
        for (size, fit, start, radius) in [
            (Vec2::new(0.0, 0.0), 0, 0.0, 0.0),
            (Vec2::new(-50.0, 1e9), 9_999, -1e12, f64::NAN),
            (Vec2::new(f64::NAN, f64::INFINITY), 1, f64::INFINITY, 1e30),
            (Vec2::new(1e7, 1e7), 2, f64::NAN, -5.0),
        ] {
            let mut e = media_layer(0);
            set(&mut e, "size", ParamValue::Vec2(size));
            e.params.get_mut("fit").unwrap().value = ParamValue::Choice(fit);
            set(&mut e, "media_start", ParamValue::Float(start));
            set(&mut e, "corner_radius", ParamValue::Float(radius));
            let _ = draw_media(vec![e.clone()], Tick(i64::MAX), Some(&pic));
            let it = graphic_item(vec![e]);
            let _ = render_graphic_tight_with(&it, Tick(i64::MIN), (400, 300), &Affine::IDENTITY, 400, 300, Some(&pic));
        }
    }

    /// A 40×40 shape at `x`, in group `group` (0 = none), with uid `uid`.
    fn member(x: f64, uid: u64, group: u64) -> EffectInstance {
        let mut e = new_shape_layer(0, Vec2::new(x, 150.0), Vec2::new(40.0, 40.0), vec![]);
        set(&mut e, "fill_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let x = e.layer.get_or_insert_with(Default::default);
        x.uid = uid;
        x.group = group;
        e
    }

    fn group_layer(uid: u64, center: Vec2) -> EffectInstance {
        let mut g = cfa4_project::graphic::new_group_layer(center);
        g.layer.get_or_insert_with(Default::default).uid = uid;
        g
    }

    fn draw_at(layers: Vec<EffectInstance>, t: Tick) -> Image {
        let it = graphic_item(layers);
        let mut img = Image::new(400, 300);
        render_graphic(&it, t, (400, 300), &Affine::IDENTITY, &mut img);
        img
    }

    #[test]
    fn a_group_moves_turns_fades_and_hides_its_layers_together() {
        let layers = |g: EffectInstance| vec![member(100.0, 1, 9), member(300.0, 2, 9), member(200.0, 3, 0), g];
        // untouched, the group changes nothing
        let plain = draw_at(layers(group_layer(9, Vec2::new(200.0, 150.0))), Tick::ZERO);
        assert!(plain.get(100, 150)[3] > 0.9 && plain.get(300, 150)[3] > 0.9 && plain.get(200, 150)[3] > 0.9);
        // moved 50 px down: both members go, the layer outside the group stays
        let mut g = group_layer(9, Vec2::new(200.0, 150.0));
        set(&mut g, "position", ParamValue::Vec2(Vec2::new(200.0, 200.0)));
        let img = draw_at(layers(g), Tick::ZERO);
        assert!(img.get(100, 150)[3] == 0.0 && img.get(100, 200)[3] > 0.9 && img.get(300, 200)[3] > 0.9);
        assert!(img.get(200, 150)[3] > 0.9, "a layer outside the group does not move");
        // turned 180° about its anchor: the two members swap sides (a half-turn about (200, 150))
        let mut g = group_layer(9, Vec2::new(200.0, 150.0));
        set(&mut g, "rotation", ParamValue::Float(180.0));
        set(&mut g, "scale", ParamValue::Float(50.0));
        let img = draw_at(layers(g.clone()), Tick::ZERO);
        // at half size the members sit 50 px from the anchor, and are 20 px wide
        assert!(img.get(150, 150)[3] > 0.9 && img.get(250, 150)[3] > 0.9 && img.get(100, 150)[3] == 0.0);
        // the GPU path's tight image agrees
        let it = graphic_item(layers(g));
        let (tight, x, y) = render_graphic_tight(&it, Tick::ZERO, (400, 300), &Affine::IDENTITY, 400, 300).unwrap();
        assert!(tight.get(150 - x as usize, 150 - y as usize)[3] > 0.9);
        // the group's opacity fades its members; a hidden group hides them
        let mut g = group_layer(9, Vec2::new(200.0, 150.0));
        set(&mut g, "opacity", ParamValue::Float(50.0));
        let img = draw_at(layers(g), Tick::ZERO);
        let a = img.get(100, 150)[3];
        assert!((a - 0.5).abs() < 0.02 && img.get(200, 150)[3] > 0.9, "{a}");
        let mut g = group_layer(9, Vec2::new(200.0, 150.0));
        g.enabled = false;
        let img = draw_at(layers(g), Tick::ZERO);
        assert!(img.get(100, 150)[3] == 0.0 && img.get(300, 150)[3] == 0.0 && img.get(200, 150)[3] > 0.9);
    }

    #[test]
    fn a_group_staggers_its_layers_one_after_another() {
        // each member fades in over its first second
        let fading = |x: f64, uid: u64| {
            let mut e = member(x, uid, 9);
            let p = e.params.get_mut("opacity").unwrap();
            p.toggle_animation(Tick::ZERO);
            p.set_at(Tick::ZERO, ParamValue::Float(0.0));
            p.set_at(Tick::from_seconds_f64(1.0), ParamValue::Float(100.0));
            e
        };
        let draw = |order: u32, t: f64| {
            let mut g = group_layer(9, Vec2::new(200.0, 150.0));
            set(&mut g, "stagger", ParamValue::Float(1.0));
            set(&mut g, "stagger_order", ParamValue::Choice(order));
            let img = draw_at(vec![fading(60.0, 1), fading(200.0, 2), fading(340.0, 3), g], Tick::from_seconds_f64(t));
            [img.get(60, 150)[3], img.get(200, 150)[3], img.get(340, 150)[3]]
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02);
        // Forward: the first layer is in at 1 s, the second half way at 1.5 s, the third at 3 s
        assert!(near(draw(0, 1.0), [1.0, 0.0, 0.0]), "{:?}", draw(0, 1.0));
        assert!(near(draw(0, 1.5), [1.0, 0.5, 0.0]), "{:?}", draw(0, 1.5));
        assert!(near(draw(0, 3.0), [1.0, 1.0, 1.0]));
        // Backward starts with the last; From Center with the middle one, then both ends
        assert!(near(draw(1, 1.0), [0.0, 0.0, 1.0]), "{:?}", draw(1, 1.0));
        assert!(near(draw(2, 1.0), [0.0, 1.0, 0.0]), "{:?}", draw(2, 1.0));
        assert!(near(draw(2, 2.0), [1.0, 1.0, 1.0]));
        // Random: a fixed order, each layer once
        let r = draw(3, 1.0);
        assert_eq!(r.iter().filter(|a| **a > 0.98).count(), 1, "{r:?}");
        assert_eq!(draw(3, 1.0), r, "the same every time");
        assert!(near(draw(3, 3.0), [1.0, 1.0, 1.0]));
        // without a stagger they all run together
        assert!(near(
            {
                let g = group_layer(9, Vec2::new(200.0, 150.0));
                let img = draw_at(vec![fading(60.0, 1), fading(200.0, 2), g], Tick::from_seconds_f64(0.5));
                [img.get(60, 150)[3], img.get(200, 150)[3], 0.5]
            },
            [0.5, 0.5, 0.5]
        ));
    }

    #[test]
    fn groups_with_hostile_values_never_panic_and_a_lost_group_changes_nothing() {
        // a member of a group that is gone (deleted, damaged file) is drawn as it is
        let img = draw_at(vec![member(100.0, 1, 77)], Tick::ZERO);
        assert!(img.get(100, 150)[3] > 0.9);
        for (pos, scale, rot, stagger, order) in [
            (Vec2::new(f64::NAN, f64::INFINITY), f64::NAN, f64::INFINITY, f64::NAN, 9_999),
            (Vec2::new(1e300, -1e300), 1e12, -1e12, 1e12, 3),
            (Vec2::new(0.0, 0.0), 0.0, 0.0, -5.0, 2),
        ] {
            let mut g = group_layer(9, Vec2::new(200.0, 150.0));
            set(&mut g, "position", ParamValue::Vec2(pos));
            set(&mut g, "scale", ParamValue::Float(scale));
            set(&mut g, "rotation", ParamValue::Float(rot));
            set(&mut g, "stagger", ParamValue::Float(stagger));
            g.params.get_mut("stagger_order").unwrap().value = ParamValue::Choice(order);
            let layers = vec![member(100.0, 1, 9), member(300.0, 2, 9), g];
            for t in [Tick(i64::MIN), Tick::ZERO, Tick(i64::MAX)] {
                let _ = draw_at(layers.clone(), t);
                let it = graphic_item(layers.clone());
                let _ = render_graphic_tight(&it, t, (400, 300), &Affine::IDENTITY, 400, 300);
            }
        }
        // a group never takes another group in, and nobody's uid 0 makes a group
        let mut g2 = group_layer(8, Vec2::new(0.0, 0.0));
        g2.layer.get_or_insert_with(Default::default).group = 9;
        assert_eq!(cfa4_project::graphic::layer_group(&g2), 0);
        let mut g0 = group_layer(0, Vec2::new(0.0, 0.0));
        set(&mut g0, "opacity", ParamValue::Float(0.0));
        let img = draw_at(vec![member(100.0, 1, 0), g0], Tick::ZERO);
        assert!(img.get(100, 150)[3] > 0.9);
    }

    fn camera(set_up: impl FnOnce(&mut EffectInstance)) -> EffectInstance {
        let mut c = cfa4_project::graphic::new_camera_layer(Vec2::new(200.0, 150.0));
        set_up(&mut c);
        c
    }

    fn at_depth(x: f64, depth: f64) -> EffectInstance {
        let mut e = member(x, 0, 0);
        set(&mut e, "depth", ParamValue::Float(depth));
        e
    }

    #[test]
    fn the_camera_sees_layers_at_their_depth_in_perspective() {
        let ink = |img: &Image| ink_box(img).unwrap();
        // a camera that has not moved changes nothing, nor does Depth without a camera
        let plain = draw_at(vec![member(100.0, 0, 0)], Tick::ZERO);
        assert_eq!(draw_at(vec![member(100.0, 0, 0), camera(|_| {})], Tick::ZERO).px, plain.px);
        assert_eq!(draw_at(vec![at_depth(100.0, 1000.0)], Tick::ZERO).px, plain.px);
        // twice the Perspective Distance away: half size, half as far from the centre
        // (the 40 px square at x 80..120 → 20 px at 140..160)
        let far = ink(&draw_at(vec![at_depth(100.0, 1000.0), camera(|_| {})], Tick::ZERO));
        assert!(far[0].abs_diff(140) <= 1 && far[2].abs_diff(159) <= 1 && far[1].abs_diff(140) <= 1, "{far:?}");
        // parallax: the camera looks 100 px to the right; the near layer moves 100 px left, the far one 50
        let pan =
            |depth: f64| ink(&draw_at(vec![at_depth(200.0, depth), camera(|c| set(c, "position", ParamValue::Vec2(Vec2::new(300.0, 150.0))))], Tick::ZERO));
        assert!(pan(0.0)[0].abs_diff(80) <= 1, "{:?}", pan(0.0));
        assert!(pan(1000.0)[0].abs_diff(140) <= 1, "{:?}", pan(1000.0));
        // a dolly: Z Position 500 brings a layer at Depth 0 to half the distance, twice the size
        let near = ink(&draw_at(vec![at_depth(200.0, 0.0), camera(|c| set(c, "cam_z", ParamValue::Float(500.0)))], Tick::ZERO));
        assert!((near[2] - near[0]).abs_diff(79) <= 2, "{near:?}");
        // a roll turns the view: 90° turns a layer right of the centre to above it
        let rolled = ink(&draw_at(vec![at_depth(300.0, 0.0), camera(|c| set(c, "rotation", ParamValue::Float(90.0)))], Tick::ZERO));
        assert!(rolled[1] < 100 && rolled[0].abs_diff(180) <= 1, "{rolled:?}");
        // at or behind the camera a layer is not drawn
        assert!(ink_box(&draw_at(vec![at_depth(200.0, -1000.0), camera(|_| {})], Tick::ZERO)).is_none());
        assert!(ink_box(&draw_at(vec![at_depth(200.0, -5000.0), camera(|_| {})], Tick::ZERO)).is_none());
        // a hidden camera is no camera
        let mut off = camera(|c| set(c, "cam_z", ParamValue::Float(500.0)));
        off.enabled = false;
        assert_eq!(draw_at(vec![member(100.0, 0, 0), off], Tick::ZERO).px, plain.px);
        // a group's Depth carries its layers; the GPU path's tight image agrees
        let mut g = group_layer(9, Vec2::new(200.0, 150.0));
        set(&mut g, "depth", ParamValue::Float(1000.0));
        let layers = vec![member(100.0, 1, 9), g, camera(|_| {})];
        let grouped = ink(&draw_at(layers.clone(), Tick::ZERO));
        assert_eq!(grouped, far);
        let it = graphic_item(layers);
        let (tight, x, y) = render_graphic_tight(&it, Tick::ZERO, (400, 300), &Affine::IDENTITY, 400, 300).unwrap();
        assert!(tight.get(150 - x as usize, 150 - y as usize)[3] > 0.9);
    }

    #[test]
    fn a_camera_with_hostile_values_never_panics() {
        for (pos, rot, z, dist, depth) in [
            (Vec2::new(f64::NAN, f64::INFINITY), f64::NAN, f64::NAN, f64::NAN, f64::NAN),
            (Vec2::new(1e300, -1e300), 1e12, 1e12, 0.0, -1e12),
            (Vec2::new(0.0, 0.0), 0.0, -1e300, 1e300, 1e300),
            (Vec2::new(200.0, 150.0), 0.0, 999.0, 50.0, 0.0),
        ] {
            let cam = camera(|c| {
                set(c, "position", ParamValue::Vec2(pos));
                set(c, "rotation", ParamValue::Float(rot));
                set(c, "cam_z", ParamValue::Float(z));
                set(c, "persp_distance", ParamValue::Float(dist));
            });
            let layers = vec![at_depth(100.0, depth), at_depth(300.0, 0.0), cam.clone(), cam];
            for t in [Tick(i64::MIN), Tick::ZERO, Tick(i64::MAX)] {
                let _ = draw_at(layers.clone(), t);
                let it = graphic_item(layers.clone());
                let _ = render_graphic_tight(&it, t, (400, 300), &Affine::IDENTITY, 400, 300);
            }
        }
        // a camera is never in a group
        let mut c = camera(|_| {});
        c.layer.get_or_insert_with(Default::default).group = 9;
        assert_eq!(cfa4_project::graphic::layer_group(&c), 0);
    }

    #[test]
    fn style_runs_that_own_no_glyph_cost_no_colour_group() {
        use cfa4_project::graphic_design::{CharStyle, LayerExtra, StyleRun};
        let mut e = new_text_layer("A", Vec2::new(20.0, 100.0), 60.0);
        set(&mut e, "fill_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        // 3000 runs over the one character, each with its own fill: only the last one wins it, and
        // the rest own nothing, so they must not each cost a full-size mask and pass
        let runs: Vec<StyleRun> = (0..3000)
            .map(|i| StyleRun { start: 0, end: 1, style: CharStyle { fill: Some([1.0, i as f32 / 3000.0, 0.0, 1.0]), ..Default::default() } })
            .collect();
        e.layer = Some(Box::new(LayerExtra { runs, ..Default::default() }));
        let mut img = Image::new(2000, 1000);
        let t = std::time::Instant::now();
        render_graphic_layers(&[e], Tick::ZERO, (2000, 1000), &Affine::IDENTITY, &mut img);
        assert!(t.elapsed() < std::time::Duration::from_secs(15), "{:?}", t.elapsed());
        assert!(ink_box(&img).is_some(), "the letter is still drawn");
    }

    #[test]
    fn character_stroke_kind_colour_and_width_match_their_individual_references() {
        use cfa4_project::graphic_design::{LayerExtra, StyleRun};
        for slot in ["stroke", "stroke2"] {
            let mut e = new_text_layer("HH", Vec2::new(30.0, 110.0), 70.0);
            set(&mut e, "tracking", ParamValue::Float(2000.0));
            set(&mut e, slot, ParamValue::Bool(true));
            set(&mut e, &format!("{slot}_color"), ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
            set(&mut e, &format!("{slot}_width"), ParamValue::Float(2.0));
            let render = |e| {
                let mut image = Image::new(400, 200);
                render_graphic_layers(&[e], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut image);
                image
            };
            let outer = render(e.clone());
            let mut inner_layer = e.clone();
            set(&mut inner_layer, &format!("{slot}_type"), ParamValue::Choice(2));
            set(&mut inner_layer, &format!("{slot}_width"), ParamValue::Float(10.0));
            set(&mut inner_layer, &format!("{slot}_color"), ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
            let inner = render(inner_layer);
            let (colour, width, kind) =
                if slot == "stroke" { ("strokeColor", "strokeWidth", "strokeType") } else { ("stroke2Color", "stroke2Width", "stroke2Type") };
            let style = serde_json::from_value(serde_json::json!({colour: [0.0, 0.0, 1.0, 1.0], width: 10.0, kind: 2})).unwrap();
            e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 0, end: 1, style }], ..Default::default() }));
            let mixed = render(e);
            for y in 0..mixed.h {
                for x in 0..mixed.w {
                    let reference = if x < 150 { inner.get(x, y) } else { outer.get(x, y) };
                    let actual = mixed.get(x, y);
                    assert!(actual.iter().zip(reference).all(|(a, b)| (a - b).abs() < 1e-5), "{slot} at {x},{y}: {actual:?} vs {reference:?}");
                }
            }
        }
    }

    #[test]
    fn per_character_stroke_width_and_enablement_render_independently() {
        use cfa4_project::graphic_design::{LayerExtra, StyleRun};
        for slot in ["stroke", "stroke2"] {
            for kind in [0, 1, 2] {
                let mut e = new_text_layer("HH", Vec2::new(60.0, 100.0), 60.0);
                set(&mut e, "fill", ParamValue::Bool(false));
                set(&mut e, "tracking", ParamValue::Float(2000.0));
                set(&mut e, slot, ParamValue::Bool(true));
                set(&mut e, &format!("{slot}_width"), ParamValue::Float(2.0));
                set(&mut e, &format!("{slot}_type"), ParamValue::Choice(kind));
                let key = if slot == "stroke" { "strokeWidth" } else { "stroke2Width" };
                let style = serde_json::from_value(serde_json::json!({key: 40.0})).unwrap();
                e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 0, end: 1, style }], ..Default::default() }));
                let mut img = Image::new(400, 200);
                render_graphic_layers(&[e], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img);
                let (mut left, mut right, mut min_x) = (0, 0, 400);
                for y in 0..img.h {
                    for x in 0..img.w {
                        if img.get(x, y)[3] > 0.5 {
                            min_x = min_x.min(x);
                            if x < 170 { left += 1 } else { right += 1 }
                        }
                    }
                }
                // An inner stroke saturates once it fills the glyph's narrow stems.
                let thicker = if kind == 2 { left > right * 6 / 5 } else { left > right * 3 / 2 };
                assert!(right > 50 && thicker, "{slot}, kind {kind}: selected {left}, inherited {right}");
                if kind == 0 {
                    assert!(min_x <= 28, "a wide character stroke must not be clipped to the layer's narrow width: {min_x}");
                }
            }
            for enabled in [false, true] {
                let mut e = new_text_layer("HH", Vec2::new(30.0, 100.0), 60.0);
                set(&mut e, "fill", ParamValue::Bool(false));
                set(&mut e, "tracking", ParamValue::Float(2000.0));
                set(&mut e, slot, ParamValue::Bool(enabled));
                let style = serde_json::from_value(serde_json::json!({slot: !enabled})).unwrap();
                e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 0, end: 1, style }], ..Default::default() }));
                let mut img = Image::new(400, 200);
                render_graphic_layers(&[e], Tick::ZERO, (400, 200), &Affine::IDENTITY, &mut img);
                let visible = |start, end| (start..end).any(|x| (0..img.h).any(|y| img.get(x, y)[3] > 0.5));
                assert_eq!(visible(0, 140), !enabled, "{slot}: selected character's switch");
                assert_eq!(visible(140, 400), enabled, "{slot}: unselected character's switch");
            }
        }
    }

    #[test]
    fn per_character_stroke_colours_render_independently() {
        use cfa4_project::graphic_design::{LayerExtra, StyleRun};
        for slot in ["stroke", "stroke2"] {
            for kind in [0, 1, 2] {
                for filled in [false, true] {
                    let mut e = new_text_layer("AAAA", Vec2::new(30.0, 110.0), 70.0);
                    set(&mut e, "fill", ParamValue::Bool(filled));
                    set(&mut e, slot, ParamValue::Bool(true));
                    set(&mut e, &format!("{slot}_color"), ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
                    set(&mut e, &format!("{slot}_width"), ParamValue::Float(5.0));
                    set(&mut e, &format!("{slot}_type"), ParamValue::Choice(kind));
                    let key = if slot == "stroke" { "strokeColor" } else { "stroke2Color" };
                    let style = serde_json::from_value(serde_json::json!({key: [1.0, 0.0, 0.0, 1.0]})).unwrap();
                    e.layer = Some(Box::new(LayerExtra { runs: vec![StyleRun { start: 2, end: 4, style }], ..Default::default() }));
                    let mut img = Image::new(300, 160);
                    render_graphic_layers(&[e.clone()], Tick::ZERO, (300, 160), &Affine::IDENTITY, &mut img);
                    let spec = eval_layer(&e, Tick::ZERO, (300, 160)).unwrap();
                    let LayerContent::Text(t) = &spec.content else { panic!() };
                    let split = 30.0 + text_layout(t).caret(2).0;
                    let (mut red, mut blue) = (0, 0);
                    for y in 0..img.h {
                        for x in 0..img.w {
                            let p = img.get(x, y);
                            if p[3] > 0.9 && p[1] < 0.05 {
                                if p[0] > 0.9 && p[2] < 0.05 {
                                    red += 1;
                                    assert!(x as f32 > split - 6.0, "red stays on the selected half");
                                } else if p[2] > 0.9 && p[0] < 0.05 {
                                    blue += 1;
                                    assert!((x as f32) < split + 6.0, "blue stays on the unselected half");
                                }
                            }
                        }
                    }
                    assert!(red > 50 && blue > 50, "{slot} kind={kind} filled={filled}: red={red}, blue={blue}");
                }
            }
        }
    }
}
