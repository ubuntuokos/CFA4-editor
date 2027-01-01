//! Healing (CFA4-IMAGE-INTELLIGENCE-001 K3): seamless cloning after Pérez, Gangnet and Blake,
//! "Poisson Image Editing" (2003). The result keeps the gradients of the cloned texture and takes
//! the picture's values on the rim of the stroke. With `f = source + u` that is a membrane: `u` is
//! harmonic inside the stroke and `picture − source` around it. No contrast adjustment.
//!
//! The solver is coarse to fine relaxation with a fixed number of sweeps in a fixed order, so the
//! same input always gives the same pixels (no flicker between frames of a still picture).

use cfa4_project::paint::MAX_HEAL_SIDE;
use rayon::prelude::*;

use super::{Coverage, sample};
use crate::Image;

/// Over-relaxation factor of the sweeps.
const OMEGA: f32 = 1.8;
/// Sweeps on each level above the coarsest.
const SWEEPS: usize = 40;
/// Sweeps on the coarsest level, which starts from nothing.
const COARSE_SWEEPS: usize = 100;
/// A level this small on its shorter side is not halved again.
const COARSEST: usize = 8;
/// Work of healing one pixel, in dab pixels of the effect's budget.
const COST: u64 = 64;

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    /// Outside the problem (no source, or not next to the stroke): neighbours ignore it.
    Absent,
    /// A boundary value.
    Fixed,
    /// Solved for.
    Free,
}

/// The healed patch of the stroke `cov`, laid out over the returned box (the stroke's box grown by
/// the rim). `None` when the stroke is larger than [`MAX_HEAL_SIDE`] or the budget is spent: then
/// nothing is painted.
pub(super) fn patch(
    dst: &Image,
    from: &Image,
    cov: &Coverage,
    read: &(impl Fn(f32, f32) -> Option<(f32, f32)> + Sync),
    work: &mut u64,
) -> Option<(Coverage, Vec<Option<[f32; 4]>>)> {
    let cw = cov.w;
    let ch = cov.a.len() / cw;
    let (x0, y0) = (cov.x0.saturating_sub(1), cov.y0.saturating_sub(1));
    let (x1, y1) = ((cov.x0 + cw + 1).min(dst.w), (cov.y0 + ch + 1).min(dst.h));
    let (w, h) = (x1.checked_sub(x0)?, y1.checked_sub(y0)?);
    if w == 0 || h == 0 || w > MAX_HEAL_SIDE || h > MAX_HEAL_SIDE {
        return None;
    }
    let cost = (w as u64 * h as u64).checked_mul(COST)?;
    if cost > *work {
        return None;
    }
    *work -= cost;

    // the stroke and the pixels around it
    let inside = |x: usize, y: usize| {
        x >= cov.x0 && y >= cov.y0 && x - cov.x0 < cw && y - cov.y0 < ch && cov.a.get((y - cov.y0) * cw + (x - cov.x0)).is_some_and(|&f| f > 0.0)
    };
    let mut ring = Coverage { x0, y0, w, a: vec![0.0; w * h] };
    ring.a.par_chunks_mut(w).enumerate().for_each(|(row, out)| {
        let y = y0 + row;
        for (i, o) in out.iter_mut().enumerate() {
            let x = x0 + i;
            let near = inside(x, y) || (x > 0 && inside(x - 1, y)) || inside(x + 1, y) || (y > 0 && inside(x, y - 1)) || inside(x, y + 1);
            *o = f32::from(near);
        }
    });
    let mut patch = sample(from, &ring, read);

    let mut grid = Grid { w, h, cell: vec![Cell::Absent; w * h], v: vec![[0.0; 4]; w * h] };
    for (k, ((cell, v), source)) in grid.cell.iter_mut().zip(&mut grid.v).zip(&patch).enumerate() {
        let Some(source) = source else { continue };
        let (x, y) = (x0 + k % w, y0 + k / w);
        if inside(x, y) {
            *cell = Cell::Free;
        } else if ring.a.get(k).is_some_and(|&f| f > 0.0) {
            *cell = Cell::Fixed;
            let d = dst.get(x, y);
            *v = std::array::from_fn(|c| {
                let u = d[c] - source[c];
                if u.is_finite() { u } else { 0.0 }
            });
        }
    }
    solve(&mut grid);
    for ((source, cell), u) in patch.iter_mut().zip(&grid.cell).zip(&grid.v) {
        match (source, cell) {
            (Some(s), Cell::Free) => {
                for (s, u) in s.iter_mut().zip(u) {
                    *s += u;
                }
            }
            // the rim keeps the picture
            (source, _) => *source = None,
        }
    }
    Some((ring, patch))
}

struct Grid {
    w: usize,
    h: usize,
    cell: Vec<Cell>,
    v: Vec<[f32; 4]>,
}

/// Solve on a grid half as large first and start from its answer.
fn solve(g: &mut Grid) {
    if g.w.min(g.h) <= COARSEST {
        relax(g, COARSE_SWEEPS);
        return;
    }
    let (w, h) = (g.w.div_ceil(2), g.h.div_ceil(2));
    let mut coarse = Grid { w, h, cell: vec![Cell::Absent; w * h], v: vec![[0.0; 4]; w * h] };
    let mut fixed = vec![0u8; w * h];
    for (k, (&cell, v)) in g.cell.iter().zip(&g.v).enumerate() {
        let c = (k / g.w / 2) * w + k % g.w / 2;
        let (Some(into), Some(sum), Some(n)) = (coarse.cell.get_mut(c), coarse.v.get_mut(c), fixed.get_mut(c)) else { continue };
        match cell {
            Cell::Fixed => {
                *into = Cell::Fixed;
                *n += 1;
                for (s, v) in sum.iter_mut().zip(v) {
                    *s += v;
                }
            }
            Cell::Free if *into == Cell::Absent => *into = Cell::Free,
            _ => {}
        }
    }
    for (v, &n) in coarse.v.iter_mut().zip(&fixed) {
        if n > 0 {
            for c in v {
                *c /= f32::from(n);
            }
        }
    }
    solve(&mut coarse);
    for (k, (&cell, v)) in g.cell.iter().zip(&mut g.v).enumerate() {
        if cell == Cell::Free
            && let Some(from) = coarse.v.get((k / g.w / 2) * w + k % g.w / 2)
        {
            *v = *from;
        }
    }
    relax(g, SWEEPS);
}

/// Red-black successive over-relaxation of the Laplace equation.
fn relax(g: &mut Grid, sweeps: usize) {
    let (w, h) = (g.w, g.h);
    for _ in 0..sweeps {
        for colour in 0..2 {
            for y in 0..h {
                for x in ((y + colour) % 2..w).step_by(2) {
                    let k = y * w + x;
                    if g.cell.get(k) != Some(&Cell::Free) {
                        continue;
                    }
                    let mut sum = [0.0f32; 4];
                    let mut n = 0u8;
                    let around = [(x > 0).then(|| k - 1), (x + 1 < w).then(|| k + 1), (y > 0).then(|| k - w), (y + 1 < h).then(|| k + w)];
                    for j in around.into_iter().flatten() {
                        if g.cell.get(j).is_some_and(|&c| c != Cell::Absent)
                            && let Some(v) = g.v.get(j)
                        {
                            n += 1;
                            for (s, v) in sum.iter_mut().zip(v) {
                                *s += v;
                            }
                        }
                    }
                    if n > 0
                        && let Some(v) = g.v.get_mut(k)
                    {
                        for (v, s) in v.iter_mut().zip(sum) {
                            *v += OMEGA * (s / f32::from(n) - *v);
                        }
                    }
                }
            }
        }
    }
}
