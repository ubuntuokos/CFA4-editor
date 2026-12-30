//! Blur & Sharpen effects.

use cfa4_project::EffectInstance;
use rayon::prelude::*;

use super::*;
use crate::effects::gaussian;

/// Radius of a regular `n`-gon (circumradius 1, rotated by `rot`) in direction `theta`;
/// `n == 0` is a circle.
pub(super) fn poly_radius(n: u32, theta: f32, rot: f32) -> f32 {
    if n == 0 {
        return 1.0;
    }
    let seg = std::f32::consts::TAU / n as f32;
    let a = (theta - rot).rem_euclid(seg) - seg / 2.0;
    (std::f32::consts::PI / n as f32).cos() / a.cos()
}

/// Bokeh Blur: a lens-iris shaped gather blur with highlight boost (bright points bloom into
/// iris-shaped discs). Large radii run on a reduced image (the result is smooth).
pub fn bokeh(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let r = fv(e, "amount", cx) * cx.px_scale;
    if r < 0.5 {
        return;
    }
    let sides = [0u32, 3, 4, 5, 6, 8][chv(e, "shape").min(5) as usize];
    let rot = fv(e, "rotation", cx).to_radians();
    let boost = fv(e, "highlight", cx) / 100.0 * 6.0;
    let th = fv(e, "threshold", cx) / 100.0;
    let (fw, fh) = (img.w, img.h);
    let mut work = img.clone();
    let mut down = 1.0f32;
    while r / down > 12.0 && work.w >= 8 && work.h >= 8 {
        work = work.downsample2();
        down *= 2.0;
    }
    let rr = r / down;
    // boost highlights (energy, not weight: bright points stay bright after averaging)
    if boost > 0.0 {
        work.px.par_chunks_mut(4).for_each(|p| {
            if p[3] <= 1e-6 {
                return;
            }
            let l = luma(enc(Image::unpremul([p[0], p[1], p[2], p[3]])));
            let k = 1.0 + boost * smoothstep(th, 1.0, l);
            for v in &mut p[..3] {
                *v *= k;
            }
        });
    }
    let rings = (rr.ceil() as u32).clamp(1, 12);
    let kernel = bokeh_kernel(sides, rot, rr, rings);
    let src = work.clone();
    let w = work.w;
    work.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let mut acc = [0f32; 4];
            for &(dx, dy, wt) in &kernel {
                let p = src.get_clamped((x as isize).saturating_add(dx as isize), (y as isize).saturating_add(dy as isize));
                for k in 0..4 {
                    acc[k] += p[k] * wt;
                }
            }
            row[x * 4..x * 4 + 4].copy_from_slice(&acc);
        }
    });
    *img = if down > 1.0 { work.transformed(fw, fh, &Affine::scale(fw as f64 / work.w as f64, fh as f64 / work.h as f64)) } else { work };
}

/// How far (pixels) a Bokeh kernel offset reaches at most: more than any image is wide. A radius
/// can be far larger (a huge amount on an image too small to halve).
pub(crate) const KERNEL_REACH: i32 = 1 << 20;

/// Bokeh Blur's iris gather as whole-pixel weights (`dx`, `dy`, weight; sorted by row, then
/// column; the weights sum to 1): the mean of bilinear taps (`Image::sample_bilinear_clamped`) on
/// `rings` rings out to radius `rr` around each pixel, the shape a regular `sides`-gon rotated by
/// `rot` (`sides` 0: a circle).
///
/// A pixel's centre is a whole number and a half, so where a tap's four bilinear weights fall
/// relative to the pixel, and how much each gets, is the same for every pixel; so is clamping at
/// the image's edge, which moves a weight onto the edge pixel either way. Summing the weights per
/// offset once gives each pixel about a fifth of the reads: 441 taps at radius 10 read 1764
/// pixels, the kernel about 330. At most 4 entries a tap (2500 at 12 rings), however large `rr`;
/// offsets stay within ±[`KERNEL_REACH`], so adding one to a pixel position can't overflow.
pub(crate) fn bokeh_kernel(sides: u32, rot: f32, rr: f32, rings: u32) -> Vec<(i32, i32, f32)> {
    let rings = rings.min(12) as usize;
    let mut taps: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    for ring in 1..=rings {
        let rad = rr * ring as f32 / rings as f32;
        let n = (ring * 8).max(6);
        for i in 0..n {
            let th = std::f32::consts::TAU * (i as f32 + 0.5 * (ring % 2) as f32) / n as f32;
            let pr = rad * poly_radius(sides, th, rot);
            taps.push((th.cos() * pr, th.sin() * pr));
        }
    }
    let inv = 1.0 / taps.len() as f32;
    let mut cells: Vec<(i32, i32, f32)> = Vec::with_capacity(taps.len() * 4);
    for (dx, dy) in taps {
        // a tap off at a non-finite offset reads the pixel itself
        let (dx, dy) = if dx.is_finite() && dy.is_finite() { (dx, dy) } else { (0.0, 0.0) };
        let (fx, fy) = (dx.floor(), dy.floor());
        let (tx, ty) = (dx - fx, dy - fy);
        // farther than any image is wide reads its edge pixel either way
        let reach = KERNEL_REACH as f32;
        let (x0, y0) = (fx.clamp(-reach, reach) as i32, fy.clamp(-reach, reach) as i32);
        let (x1, y1) = ((x0 + 1).min(KERNEL_REACH), (y0 + 1).min(KERNEL_REACH));
        cells.extend([(x0, y0, (1.0 - tx) * (1.0 - ty) * inv), (x1, y0, tx * (1.0 - ty) * inv), (x0, y1, (1.0 - tx) * ty * inv), (x1, y1, tx * ty * inv)]);
    }
    cells.sort_by_key(|c| (c.1, c.0));
    let mut kernel: Vec<(i32, i32, f32)> = Vec::with_capacity(cells.len());
    for (x, y, wt) in cells {
        match kernel.last_mut() {
            Some(last) if (last.0, last.1) == (x, y) => last.2 += wt,
            _ => kernel.push((x, y, wt)),
        }
    }
    kernel.retain(|c| c.2 != 0.0);
    kernel
}

/// Blur one channel of an image (0..3) with a Gaussian.
fn blur_channel(img: &mut Image, ch: usize, sx: f32, sy: f32, repeat: bool) {
    if sx <= 0.3 && sy <= 0.3 {
        return;
    }
    let mut plane = Image { w: img.w, h: img.h, px: img.px.as_chunks::<4>().0.iter().flat_map(|p| [p[ch], 0.0, 0.0, 0.0]).collect() };
    gaussian(&mut plane, sx, sy, repeat);
    img.px.par_chunks_mut(4).zip(plane.px.par_chunks(4)).for_each(|(p, q)| p[ch] = q[0]);
}

/// Channel Blur: independent Gaussian blur per R, G, B and alpha.
pub fn channel_blur(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let dims = chv(e, "dimensions");
    let repeat = bv(e, "repeat_edge");
    for (ch, id) in ["red", "green", "blue", "alpha"].iter().enumerate() {
        let s = fv(e, id, cx) * cx.px_scale * 0.5;
        blur_channel(img, ch, if dims == 2 { 0.0 } else { s }, if dims == 1 { 0.0 } else { s }, repeat);
    }
}

/// Mix between a stack of increasingly blurred copies by a per-pixel amount 0..1.
fn variable_blur(img: &mut Image, max_sigma: f32, amount: impl Fn(usize, usize) -> f32 + Sync) {
    if max_sigma <= 0.3 {
        return;
    }
    let levels = [0.0f32, 0.125, 0.25, 0.5, 1.0];
    let stack: Vec<Image> = levels
        .par_iter()
        .map(|&k| {
            let mut c = img.clone();
            if k > 0.0 {
                gaussian(&mut c, max_sigma * k, max_sigma * k, true);
            }
            c
        })
        .collect();
    let w = img.w;
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let a = amount(x, y).clamp(0.0, 1.0);
            let i = levels.partition_point(|&l| l <= a).clamp(1, levels.len() - 1);
            let (l0, l1) = (levels[i - 1], levels[i]);
            let t = ((a - l0) / (l1 - l0)).clamp(0.0, 1.0);
            let (p0, p1) = (stack[i - 1].get(x, y), stack[i].get(x, y));
            for k in 0..4 {
                row[x * 4 + k] = p0[k] + (p1[k] - p0[k]) * t;
            }
        }
    });
}

/// Compound Blur: blur amount per pixel from a blur layer's luminance (another track, or this
/// layer's own luminance when the Blur Layer is None).
pub fn compound(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let max = fv(e, "max", cx) * cx.px_scale * 0.5;
    let invert = bv(e, "invert");
    let layer = chv(e, "layer") as usize;
    let track = if layer > 0 { cx.env.and_then(|env| env.track(layer - 1).map(|t| (t, env.layer_to_output()))) } else { None };
    let stretch = bv(e, "stretch");
    let own = img.clone();
    let (iw, ih) = (img.w as f64, img.h as f64);
    variable_blur(img, max, |x, y| {
        let l = match &track {
            Some((t, m)) => {
                let p = if stretch {
                    m.apply(Vec2::new(x as f64 + 0.5, y as f64 + 0.5))
                } else {
                    Vec2::new((x as f64 + 0.5) / iw * t.w as f64, (y as f64 + 0.5) / ih * t.h as f64)
                };
                let s = t.sample_bilinear_clamped(p.x as f32, p.y as f32);
                cfa4_color::linear_to_srgb(luma([s[0], s[1], s[2]]).clamp(0.0, 1.0))
            }
            None => {
                let s = own.get(x, y);
                cfa4_color::linear_to_srgb(luma([s[0], s[1], s[2]]).clamp(0.0, 1.0))
            }
        };
        if invert { 1.0 - l } else { l }
    });
}

/// Background Blur: the foreground matte of another track (alpha or luminance, optionally
/// feathered) keeps the picture sharp; everything outside it is blurred up to `max`. Without a
/// matte track the effect does nothing (the picture is all foreground).
pub fn background(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let max = fv(e, "max", cx) * cx.px_scale * 0.5;
    let layer = chv(e, "layer") as usize;
    let Some(env) = cx.env else { return };
    if layer == 0 {
        return;
    }
    let Some(track) = env.track(layer - 1) else { return };
    let m = env.layer_to_output();
    let plane = matte_plane(img, &track, &m, bv(e, "stretch"), chv(e, "source") == 1, fv(e, "feather", cx) * cx.px_scale);
    let invert = bv(e, "invert");
    // amount 0 = sharp (foreground), 1 = fully blurred (background)
    variable_blur(img, max, |x, y| {
        let fg = plane.get(x, y)[3].clamp(0.0, 1.0);
        if invert { fg } else { 1.0 - fg }
    });
}

/// The matte of `track` as an image-sized plane in `.a` (alpha or luminance), feathered by
/// `feather` pixels. `stretch` maps the plane through the layer-to-output transform, otherwise it
/// is stretched over the whole picture.
pub(super) fn matte_plane(img: &Image, track: &Image, m: &Affine, stretch: bool, luma_src: bool, feather: f32) -> Image {
    let (iw, ih) = (img.w, img.h);
    let mut plane = Image::new(iw, ih);
    plane.px.par_chunks_mut(iw * 4).enumerate().for_each(|(y, row)| {
        for x in 0..iw {
            let p = if stretch {
                m.apply(Vec2::new(x as f64 + 0.5, y as f64 + 0.5))
            } else {
                Vec2::new((x as f64 + 0.5) / iw as f64 * track.w as f64, (y as f64 + 0.5) / ih as f64 * track.h as f64)
            };
            let s = track.sample_bilinear_clamped(p.x as f32, p.y as f32);
            let v = if luma_src { cfa4_color::linear_to_srgb(luma([s[0], s[1], s[2]]).clamp(0.0, 1.0)) } else { s[3] };
            row[x * 4 + 3] = v.clamp(0.0, 1.0);
        }
    });
    if feather > 0.3 {
        gaussian(&mut plane, feather, feather, true);
    }
    plane
}

/// Background Replace: the foreground matte of one track keeps the picture; everything outside
/// it shows the Replacement Layer. Without a matte or replacement track the picture is unchanged.
pub fn background_replace(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let (layer, repl) = (chv(e, "layer") as usize, chv(e, "replacement") as usize);
    let Some(env) = cx.env else { return };
    if layer == 0 || repl == 0 {
        return;
    }
    let (Some(matte), Some(back)) = (env.track(layer - 1), env.track(repl - 1)) else { return };
    let m = env.layer_to_output();
    let stretch = bv(e, "stretch");
    let plane = matte_plane(img, &matte, &m, stretch, chv(e, "source") == 1, fv(e, "feather", cx) * cx.px_scale);
    let invert = bv(e, "invert");
    let (iw, ih) = (img.w, img.h);
    img.px.par_chunks_mut(iw * 4).enumerate().for_each(|(y, row)| {
        for x in 0..iw {
            let fg = plane.get(x, y)[3].clamp(0.0, 1.0);
            let k = if invert { 1.0 - fg } else { fg };
            let p = if stretch {
                m.apply(Vec2::new(x as f64 + 0.5, y as f64 + 0.5))
            } else {
                Vec2::new((x as f64 + 0.5) / iw as f64 * back.w as f64, (y as f64 + 0.5) / ih as f64 * back.h as f64)
            };
            let b = back.sample_bilinear_clamped(p.x as f32, p.y as f32);
            // premultiplied "over": foreground (weighted by the matte) on top of the new background
            let fa = row[x * 4 + 3] * k;
            for c in 0..4 {
                row[x * 4 + c] = row[x * 4 + c] * k + b[c] * (1.0 - fa);
            }
        }
    });
}

/// Light Wrap: the replacement track's colour, blurred by Wrap Width, bleeds into the foreground
/// near its edge (weighted by the blurred outside-of-matte, so only the rim is touched).
pub fn light_wrap(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let (layer, repl) = (chv(e, "layer") as usize, chv(e, "replacement") as usize);
    let Some(env) = cx.env else { return };
    if layer == 0 || repl == 0 {
        return;
    }
    let (Some(matte), Some(back)) = (env.track(layer - 1), env.track(repl - 1)) else { return };
    let m = env.layer_to_output();
    let stretch = bv(e, "stretch");
    let plane = matte_plane(img, &matte, &m, stretch, chv(e, "source") == 1, fv(e, "feather", cx) * cx.px_scale);
    let (iw, ih) = (img.w, img.h);
    let width = fv(e, "width", cx) * cx.px_scale;
    let strength = (fv(e, "intensity", cx) / 100.0).clamp(0.0, 1.0);
    if width < 0.3 || strength <= 0.0 {
        return;
    }
    // the replacement picture at image size, and the outside of the matte, both blurred by the width
    let mut wrap = Image::new(iw, ih);
    let mut outside = Image::new(iw, ih);
    for y in 0..ih {
        for x in 0..iw {
            let p = if stretch {
                m.apply(Vec2::new(x as f64 + 0.5, y as f64 + 0.5))
            } else {
                Vec2::new((x as f64 + 0.5) / iw as f64 * back.w as f64, (y as f64 + 0.5) / ih as f64 * back.h as f64)
            };
            let b = back.sample_bilinear_clamped(p.x as f32, p.y as f32);
            wrap.px[(y * iw + x) * 4..(y * iw + x) * 4 + 4].copy_from_slice(&b);
            outside.px[(y * iw + x) * 4 + 3] = 1.0 - plane.get(x, y)[3].clamp(0.0, 1.0);
        }
    }
    gaussian(&mut wrap, width, width, true);
    gaussian(&mut outside, width, width, true);
    img.px.par_chunks_mut(iw * 4).enumerate().for_each(|(y, row)| {
        for x in 0..iw {
            let fg = plane.get(x, y)[3].clamp(0.0, 1.0);
            // strongest where the matte is opaque but the surroundings are mostly outside it
            let k = strength * fg * outside.get(x, y)[3].clamp(0.0, 1.0) * row[x * 4 + 3];
            let w = wrap.get(x, y);
            for c in 0..3 {
                row[x * 4 + c] += w[c] * k;
            }
        }
    });
}

/// Focus Blur: sharp inside a radial or linear focus area, blurring smoothly outside it.
pub fn focus(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let amount = fv(e, "amount", cx) * cx.px_scale * 0.5;
    let c = pv(e, "center", cx, img);
    let linear = chv(e, "shape") == 1;
    let (s, co) = (fv(e, "angle", cx) as f64).to_radians().sin_cos();
    let size = fv(e, "size", cx) as f64 * cx.px_scale as f64 * 0.5;
    let feather = (fv(e, "feather", cx) as f64 * cx.px_scale as f64).max(1.0);
    let show = bv(e, "show");
    let dist = |x: usize, y: usize| -> f32 {
        let (dx, dy) = (x as f64 + 0.5 - c.x, y as f64 + 0.5 - c.y);
        let d = if linear { (-dx * s + dy * co).abs() } else { dx.hypot(dy) };
        (((d - size) / feather).clamp(0.0, 1.0)) as f32
    };
    variable_blur(img, amount, dist);
    if show {
        let w = img.w;
        img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let k = (1.0 - dist(x, y)) * 0.35;
                let p = &mut row[x * 4..x * 4 + 4];
                over(p, [k, 0.0, 0.0, k]);
            }
        });
    }
}

/// Rack Focus (CFA4's own): two focus areas, A and B; as Rack goes 0 → 100 % (eased) the sharp
/// area moves from A to B. Each pixel's blur is the eased mix of its out-of-focus amount for A
/// and for B, so halfway through both subjects are half soft, as when the focus ring is turned
/// between two distances.
pub fn rack_focus(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let amount = fv(e, "amount", cx) * cx.px_scale * 0.5;
    let amount = if amount.is_finite() { amount.clamp(0.0, 1000.0) } else { 0.0 };
    let a = pv(e, "focus_a", cx, img);
    let b = pv(e, "focus_b", cx, img);
    let r = fv(e, "rack", cx) as f64 / 100.0;
    let r = if r.is_finite() { r.clamp(0.0, 1.0) } else { 0.0 };
    let k = r * r * (3.0 - 2.0 * r);
    let linear = chv(e, "shape") == 1;
    let (s, co) = (fv(e, "angle", cx) as f64).to_radians().sin_cos();
    let finite = |v: f64, d: f64| if v.is_finite() { v } else { d };
    let size = finite(fv(e, "size", cx) as f64 * cx.px_scale as f64 * 0.5, 0.0);
    let feather = finite(fv(e, "feather", cx) as f64 * cx.px_scale as f64, 1.0).max(1.0);
    let show = bv(e, "show");
    let off = |x: usize, y: usize, c: Vec2| -> f64 {
        let (dx, dy) = (x as f64 + 0.5 - c.x, y as f64 + 0.5 - c.y);
        let d = if linear { (-dx * s + dy * co).abs() } else { dx.hypot(dy) };
        let v = (d - size) / feather;
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }
    };
    let dist = |x: usize, y: usize| -> f32 { (off(x, y, a) * (1.0 - k) + off(x, y, b) * k) as f32 };
    variable_blur(img, amount, dist);
    if show {
        let w = img.w;
        img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let k = (1.0 - dist(x, y)) * 0.35;
                if let Some(p) = row.get_mut(x * 4..x * 4 + 4) {
                    over(p, [k, 0.0, 0.0, k]);
                }
            }
        });
    }
}

/// Reduce Interlace Flicker: a vertical-only softening across fields.
pub fn interlace_flicker(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let s = fv(e, "softness", cx) * cx.px_scale.max(0.25);
    gaussian(img, 0.0, s, true);
}

/// Most samples the bilateral window takes on each side of a pixel; a larger radius is sampled with
/// a coarser step, so the cost stays bounded.
const BILATERAL_TAPS: usize = 8;

/// Bilateral Blur (CFA4-VFX-001, E9): a Gaussian-weighted average in which a neighbour counts less
/// the more its display-encoded colour and alpha differ from the centre's, so edges stay sharp.
/// Threshold sets how large a difference still blends.
pub(super) fn bilateral(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    let radius = fv(e, "radius", cx) * cx.px_scale;
    let radius = if radius.is_finite() { radius.clamp(0.0, 400.0).round() as usize } else { 0 };
    let threshold = fv(e, "threshold", cx);
    let threshold = if threshold.is_finite() { threshold.clamp(0.0, 100.0) / 100.0 } else { 0.0 };
    let (w, h) = (img.w, img.h);
    if radius == 0 || threshold <= 0.0 || w == 0 || h == 0 {
        return;
    }
    let step = radius.div_ceil(BILATERAL_TAPS);
    let taps = (radius / step) as isize;
    let spatial: Vec<f32> = (-taps..=taps).map(|i| (-2.0 * (i as f32 * step as f32 / radius as f32).powi(2)).exp()).collect();
    // encoded straight colour and alpha, computed once: what the difference is measured on
    let guide: Vec<[f32; 4]> = img
        .px
        .par_chunks(4)
        .map(|p| {
            let &[r, g, b, a] = p else { return [0.0; 4] };
            let c = if a > 1e-6 { enc([r / a, g / a, b / a]) } else { [0.0; 3] };
            [c[0], c[1], c[2], a]
        })
        .collect();
    let src = img.px.clone();
    let k = -0.5 / (threshold * threshold);
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let Some(centre) = guide.get(y * w + x).copied() else { continue };
            let (mut sum, mut total) = ([0.0f32; 4], 0.0f32);
            for (j, wy) in (-taps..=taps).zip(&spatial) {
                let Some(yy) = y.checked_add_signed(j * step as isize).filter(|v| *v < h) else { continue };
                for (i, wx) in (-taps..=taps).zip(&spatial) {
                    let Some(xx) = x.checked_add_signed(i * step as isize).filter(|v| *v < w) else { continue };
                    let n = yy * w + xx;
                    let (Some(g), Some(s)) = (guide.get(n), src.get(n * 4..n * 4 + 4)) else { continue };
                    let d: f32 = g.iter().zip(&centre).map(|(a, b)| (a - b) * (a - b)).sum();
                    let weight = wx * wy * (d * k).exp();
                    sum.iter_mut().zip(s).for_each(|(acc, v)| *acc += v * weight);
                    total += weight;
                }
            }
            if total > 0.0 {
                *p = sum.map(|v| v / total);
            }
        }
    });
}
