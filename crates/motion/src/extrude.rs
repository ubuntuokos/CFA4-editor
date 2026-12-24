//! 3D text extrusion (N-6, CFA4-UNREAL-CAPABILITY-ADAPTATION-001 §31): closed outline contours
//! (a title's glyph outlines) become a triangle mesh with a front cap, a back cap and side walls,
//! with an optional 45° bevel (chamfer) on both cap edges.
//!
//! This is *not* a general 3D engine. It is a pure function of numbers:
//!
//! - **Input:** flattened contours in screen space (x right, y *down*, as `cfa4-text` paths), in any
//!   winding. Which contour is an outer boundary and which is a hole is decided by nesting depth
//!   (even-odd), not by winding, so a font's own winding does not matter.
//! - **Output:** [`ExtrudedMesh`], positions (x right, y *up*, z from 0 at the back to `depth` at the
//!   front) and a triangle list, wound counter-clockwise seen from outside. Every face has its own
//!   vertices, so a rasteriser can shade the faces flat from their triangle normals.
//! - **Caps** are triangulated by ear clipping after each hole is bridged into its outer boundary.
//! - **Bevel:** both caps are inset by `bevel` (mitred, limited to [`MITER_LIMIT`] times the bevel)
//!   and joined to the straight wall by a 45° band. A bevel so large that an inset contour turns
//!   over or crosses a contour it did not cross before is refused, not drawn wrongly.
//!
//! Nothing here reads a font, a file or the clock. The input is hostile (rule R2): every number is
//! checked, sizes and work are bounded, and every failure is a [`MotionError`] value, never a panic.
//! Contours that overlap without nesting (some fonts draw a glyph from overlapping strokes) give
//! overlapping coplanar caps and hidden inner walls: it draws correctly, but that mesh is not a
//! single watertight shell.

use crate::error::MotionError;
use crate::limits::MAX_COORD;

/// Most points of all contours together.
pub const MAX_EXTRUDE_POINTS: usize = 8192;
/// Most contours.
pub const MAX_EXTRUDE_CONTOURS: usize = 512;
/// A bevel corner is moved at most this many bevel widths from its edge (sharp spikes are cut off).
pub const MITER_LIMIT: f64 = 4.0;
/// Elementary steps (edge tests, ear tests) one extrusion may spend before it is refused.
const WORK_BUDGET: u64 = 200_000_000;
/// A contour whose area is below this is degenerate and dropped.
const MIN_AREA: f64 = 1e-12;

/// Size of the extrusion, in the units of the contour coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeParams {
    /// Thickness along z; finite and greater than 0.
    pub depth: f32,
    /// Chamfer width on both cap edges; finite, 0 for none, and at most `depth / 2`.
    pub bevel: f32,
}

/// An extruded mesh: `indices` has three entries per triangle, into `positions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtrudedMesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl ExtrudedMesh {
    /// Number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

type P = [f64; 2];

fn err(code: &'static str, msg: impl Into<String>) -> MotionError {
    MotionError::new(code, msg)
}

struct Budget(u64);

impl Budget {
    fn spend(&mut self, n: u64) -> Result<(), MotionError> {
        match self.0.checked_sub(n) {
            Some(left) => {
                self.0 = left;
                Ok(())
            }
            None => Err(err("MOTION_EXTRUDE_BUDGET", "the outline is too complex to extrude")),
        }
    }
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Signed area of a closed polygon (positive = counter-clockwise, y up).
fn area(c: &[P]) -> f64 {
    let n = c.len();
    let mut s = 0.0;
    for i in 0..n {
        let a = c[i];
        let b = c[(i + 1) % n];
        s += cross(a, b);
    }
    s * 0.5
}

/// Ray-casting point in polygon.
fn inside(pt: P, poly: &[P]) -> bool {
    let n = poly.len();
    let mut ins = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > pt[1]) != (b[1] > pt[1]) {
            let x = (b[0] - a[0]) * (pt[1] - a[1]) / (b[1] - a[1]) + a[0];
            if pt[0] < x {
                ins = !ins;
            }
        }
        j = i;
    }
    ins
}

fn orient(a: P, b: P, c: P) -> f64 {
    cross(sub(b, a), sub(c, a))
}

fn on_segment(a: P, b: P, p: P) -> bool {
    p[0] >= a[0].min(b[0]) && p[0] <= a[0].max(b[0]) && p[1] >= a[1].min(b[1]) && p[1] <= a[1].max(b[1])
}

/// Do the closed segments `p1p2` and `p3p4` share a point (touching counts)?
fn segments_meet(p1: P, p2: P, p3: P, p4: P) -> bool {
    let o1 = orient(p1, p2, p3);
    let o2 = orient(p1, p2, p4);
    let o3 = orient(p3, p4, p1);
    let o4 = orient(p3, p4, p2);
    if ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0)) && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0)) {
        return true;
    }
    (o1 == 0.0 && on_segment(p1, p2, p3))
        || (o2 == 0.0 && on_segment(p1, p2, p4))
        || (o3 == 0.0 && on_segment(p3, p4, p1))
        || (o4 == 0.0 && on_segment(p3, p4, p2))
}

/// Is direction `t` (from `v`) strictly inside the interior wedge at `v`, for a ring that runs
/// `prev -> v -> next` with its interior on the left?
fn in_wedge(prev: P, v: P, next: P, t: P) -> bool {
    let e1 = sub(next, v);
    let e2 = sub(prev, v);
    let d = sub(t, v);
    let c = cross(e1, e2);
    if c > 0.0 {
        cross(e1, d) > 0.0 && cross(d, e2) > 0.0
    } else if c < 0.0 {
        !(cross(e2, d) >= 0.0 && cross(d, e1) >= 0.0)
    } else if dot(e1, e2) > 0.0 {
        false
    } else {
        cross(e1, d) > 0.0
    }
}

/// Extrude `contours` (closed polylines, y down) into a mesh. See the module comment.
pub fn extrude(contours: &[Vec<(f32, f32)>], params: &ExtrudeParams) -> Result<ExtrudedMesh, MotionError> {
    let depth = f64::from(params.depth);
    let bevel = f64::from(params.bevel);
    if !depth.is_finite() || depth <= 0.0 || depth > MAX_COORD {
        return Err(err("MOTION_EXTRUDE_PARAM", "depth must be finite, greater than 0 and within range"));
    }
    if !bevel.is_finite() || bevel < 0.0 || bevel * 2.0 > depth {
        return Err(err("MOTION_EXTRUDE_PARAM", "bevel must be finite, not negative and at most half the depth"));
    }
    if contours.len() > MAX_EXTRUDE_CONTOURS {
        return Err(err("MOTION_EXTRUDE_TOO_BIG", format!("more than {MAX_EXTRUDE_CONTOURS} contours")));
    }
    let mut total = 0usize;
    for c in contours {
        total = total.saturating_add(c.len());
    }
    if total > MAX_EXTRUDE_POINTS {
        return Err(err("MOTION_EXTRUDE_TOO_BIG", format!("more than {MAX_EXTRUDE_POINTS} contour points")));
    }
    let mut budget = Budget(WORK_BUDGET);

    // Clean: finite and bounded coordinates, y up, no repeated points, no degenerate contours.
    let mut polys: Vec<Vec<P>> = Vec::with_capacity(contours.len());
    for c in contours {
        let mut v: Vec<P> = Vec::with_capacity(c.len());
        for &(x, y) in c {
            let (x, y) = (f64::from(x), -f64::from(y));
            if !x.is_finite() || !y.is_finite() || x.abs() > MAX_COORD || y.abs() > MAX_COORD {
                return Err(err("MOTION_EXTRUDE_COORD", "a contour point is not finite or lies out of range"));
            }
            if v.last() != Some(&[x, y]) {
                v.push([x, y]);
            }
        }
        while v.len() > 1 && v.first() == v.last() {
            v.pop();
        }
        if v.len() >= 3 && area(&v).abs() > MIN_AREA {
            polys.push(v);
        }
    }
    if polys.is_empty() {
        return Err(err("MOTION_EXTRUDE_EMPTY", "no contour with an area"));
    }

    // Nesting by containment of the first point: even depth = outer boundary, odd = hole.
    let n = polys.len();
    let areas: Vec<f64> = polys.iter().map(|p| area(p).abs()).collect();
    let mut level = vec![0usize; n];
    let mut parent: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        let mut best: Option<usize> = None;
        for j in 0..n {
            if i == j {
                continue;
            }
            budget.spend(polys[j].len() as u64)?;
            if areas[j] > areas[i] && inside(polys[i][0], &polys[j]) {
                level[i] += 1;
                if best.is_none_or(|b| areas[j] < areas[b]) {
                    best = Some(j);
                }
            }
        }
        parent[i] = best;
    }
    // Outer boundaries counter-clockwise, holes clockwise: the material is always on the left.
    for i in 0..n {
        let want_ccw = level[i].is_multiple_of(2);
        if (area(&polys[i]) > 0.0) != want_ccw {
            polys[i].reverse();
        }
    }

    // The cap contours: the outlines themselves, or the outlines inset by the bevel.
    let caps: Vec<Vec<P>> = if bevel > 0.0 { inset_all(&polys, &parent, bevel, &mut budget)? } else { polys.clone() };

    // Cap triangles, per outer boundary with its holes.
    let mut base = Vec::with_capacity(n);
    let mut flat: Vec<P> = Vec::new();
    for c in &caps {
        base.push(flat.len());
        flat.extend_from_slice(c);
    }
    let ring_of = |i: usize| -> Vec<usize> { (base[i]..base[i] + caps[i].len()).collect() };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for i in 0..n {
        if !level[i].is_multiple_of(2) {
            continue;
        }
        let holes: Vec<Vec<usize>> = (0..n).filter(|&h| !level[h].is_multiple_of(2) && parent[h] == Some(i)).map(ring_of).collect();
        triangulate(&flat, &ring_of(i), &holes, &mut budget, &mut tris)?;
    }

    // Emit.
    let mut mesh = ExtrudedMesh::default();
    let z_top = depth as f32;
    for t in &tris {
        let top = mesh.positions.len() as u32;
        for &k in t {
            mesh.positions.push([flat[k][0] as f32, flat[k][1] as f32, z_top]);
        }
        mesh.indices.extend_from_slice(&[top, top + 1, top + 2]);
        let back = mesh.positions.len() as u32;
        for &k in t {
            mesh.positions.push([flat[k][0] as f32, flat[k][1] as f32, 0.0]);
        }
        mesh.indices.extend_from_slice(&[back, back + 2, back + 1]);
    }
    // Wall bands from the bottom up: (contour, z).
    let mut bands: Vec<(&Vec<Vec<P>>, f64, &Vec<Vec<P>>, f64)> = Vec::new();
    if bevel > 0.0 {
        bands.push((&caps, 0.0, &polys, bevel));
        if depth - 2.0 * bevel > 0.0 {
            bands.push((&polys, bevel, &polys, depth - bevel));
        }
        bands.push((&polys, depth - bevel, &caps, depth));
    } else {
        bands.push((&polys, 0.0, &polys, depth));
    }
    for (lo, z0, hi, z1) in bands {
        for i in 0..n {
            let (lc, hc) = (&lo[i], &hi[i]);
            let m = lc.len();
            for k in 0..m {
                let k2 = (k + 1) % m;
                let q = mesh.positions.len() as u32;
                mesh.positions.push([lc[k][0] as f32, lc[k][1] as f32, z0 as f32]);
                mesh.positions.push([lc[k2][0] as f32, lc[k2][1] as f32, z0 as f32]);
                mesh.positions.push([hc[k2][0] as f32, hc[k2][1] as f32, z1 as f32]);
                mesh.positions.push([hc[k][0] as f32, hc[k][1] as f32, z1 as f32]);
                mesh.indices.extend_from_slice(&[q, q + 1, q + 2, q, q + 2, q + 3]);
            }
        }
    }
    Ok(mesh)
}

/// Inset every contour by `b` towards its material side (left), and refuse a result that turned over
/// or newly crosses a contour.
fn inset_all(polys: &[Vec<P>], parent: &[Option<usize>], b: f64, budget: &mut Budget) -> Result<Vec<Vec<P>>, MotionError> {
    let mut out = Vec::with_capacity(polys.len());
    for p in polys {
        let m = p.len();
        let mut q = Vec::with_capacity(m);
        for k in 0..m {
            let prev = p[(k + m - 1) % m];
            let cur = p[k];
            let next = p[(k + 1) % m];
            let n1 = left_normal(prev, cur);
            let n2 = left_normal(cur, next);
            let sum = [n1[0] + n2[0], n1[1] + n2[1]];
            let denom = 1.0 + dot(n1, n2);
            let mut off = if denom > 1e-9 { [b * sum[0] / denom, b * sum[1] / denom] } else { [b * n1[0], b * n1[1]] };
            let len = (off[0] * off[0] + off[1] * off[1]).sqrt();
            if len > b * MITER_LIMIT {
                let s = b * MITER_LIMIT / len;
                off = [off[0] * s, off[1] * s];
            }
            q.push([cur[0] + off[0], cur[1] + off[1]]);
        }
        let (a0, a1) = (area(p), area(&q));
        // an inset that turned over keeps its winding (a point reflection), so every edge must also keep its direction
        let reversed = (0..m).any(|k| dot(sub(p[(k + 1) % m], p[k]), sub(q[(k + 1) % m], q[k])) <= 0.0);
        if reversed || !q.iter().all(|v| v[0].is_finite() && v[1].is_finite()) || a0.signum() != a1.signum() || a1.abs() <= MIN_AREA {
            return Err(err("MOTION_EXTRUDE_BEVEL", "the bevel is wider than the outline allows"));
        }
        out.push(q);
    }
    // a hole that grew past the inset of its outline, or an island that left its hole, has no cap shape
    for (i, par) in parent.iter().enumerate() {
        if let Some(j) = *par {
            budget.spend(out[j].len() as u64)?;
            if !inside(out[i][0], &out[j]) {
                return Err(err("MOTION_EXTRUDE_BEVEL", "the bevel is wider than the outline allows"));
            }
        }
    }
    let before = crossing_pairs(polys, budget)?;
    let after = crossing_pairs(&out, budget)?;
    if after.iter().any(|pair| !before.contains(pair)) {
        return Err(err("MOTION_EXTRUDE_BEVEL", "the bevel is wider than the outline allows"));
    }
    Ok(out)
}

fn left_normal(a: P, b: P) -> P {
    let d = sub(b, a);
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if l > 0.0 { [-d[1] / l, d[0] / l] } else { [0.0, 0.0] }
}

/// The pairs `(i, j)`, `i <= j`, of contours with edges that meet (for `i == j`: non-adjacent edges).
fn crossing_pairs(polys: &[Vec<P>], budget: &mut Budget) -> Result<Vec<(usize, usize)>, MotionError> {
    let bbox = |p: &Vec<P>| {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for v in p {
            b = [b[0].min(v[0]), b[1].min(v[1]), b[2].max(v[0]), b[3].max(v[1])];
        }
        b
    };
    let boxes: Vec<[f64; 4]> = polys.iter().map(bbox).collect();
    let mut found = Vec::new();
    for i in 0..polys.len() {
        for j in i..polys.len() {
            let (a, b) = (boxes[i], boxes[j]);
            if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                continue;
            }
            let (pi, pj) = (&polys[i], &polys[j]);
            let (mi, mj) = (pi.len(), pj.len());
            budget.spend((mi as u64).saturating_mul(mj as u64))?;
            'pair: for k in 0..mi {
                let (a1, a2) = (pi[k], pi[(k + 1) % mi]);
                for l in 0..mj {
                    if i == j {
                        // an edge meets itself and its two neighbours at shared vertices
                        let d = (l + mi - k) % mi;
                        if d == 0 || d == 1 || d == mi - 1 {
                            continue;
                        }
                    }
                    if segments_meet(a1, a2, pj[l], pj[(l + 1) % mj]) {
                        found.push((i, j));
                        break 'pair;
                    }
                }
            }
        }
    }
    Ok(found)
}

/// Triangulate the polygon `outer` (counter-clockwise) with `holes` (clockwise) into `out`.
/// All rings are index lists into `pts`.
fn triangulate(pts: &[P], outer: &[usize], holes: &[Vec<usize>], budget: &mut Budget, out: &mut Vec<[usize; 3]>) -> Result<(), MotionError> {
    let ring = bridge_holes(pts, outer, holes, budget)?;
    clip_ears(pts, &ring, budget, out)
}

/// Join each hole to the outer ring by a bridge (a doubled edge), giving one weakly simple ring.
fn bridge_holes(pts: &[P], outer: &[usize], holes: &[Vec<usize>], budget: &mut Budget) -> Result<Vec<usize>, MotionError> {
    let mut ring: Vec<usize> = outer.to_vec();
    if holes.is_empty() {
        return Ok(ring);
    }
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for r in std::iter::once(outer).chain(holes.iter().map(|h| h.as_slice())) {
        for k in 0..r.len() {
            segs.push((r[k], r[(k + 1) % r.len()]));
        }
    }
    let outer_poly: Vec<P> = outer.iter().map(|&i| pts[i]).collect();
    let hole_polys: Vec<Vec<P>> = holes.iter().map(|h| h.iter().map(|&i| pts[i]).collect()).collect();
    // The hole with the largest x first: its bridge cannot be blocked by a hole still to come.
    let mut order: Vec<usize> = (0..holes.len()).collect();
    let max_x = |h: &Vec<usize>| h.iter().map(|&i| pts[i][0]).fold(f64::MIN, f64::max);
    order.sort_by(|&a, &b| max_x(&holes[b]).partial_cmp(&max_x(&holes[a])).unwrap_or(std::cmp::Ordering::Equal));
    for hi in order {
        let hole = &holes[hi];
        let m = hole.len();
        let mut hp = 0;
        for k in 0..m {
            if pts[hole[k]][0] > pts[hole[hp]][0] {
                hp = k;
            }
        }
        let h = hole[hp];
        let (h_prev, h_next) = (hole[(hp + m - 1) % m], hole[(hp + 1) % m]);
        let mut cands: Vec<usize> = ring.clone();
        cands.sort_unstable();
        cands.dedup();
        let d2 = |v: usize| {
            let d = sub(pts[v], pts[h]);
            dot(d, d)
        };
        cands.sort_by(|&a, &b| d2(a).partial_cmp(&d2(b)).unwrap_or(std::cmp::Ordering::Equal));
        let mut joined = false;
        for v in cands {
            if d2(v) <= 0.0 || !in_wedge(pts[h_prev], pts[h], pts[h_next], pts[v]) {
                continue;
            }
            // the place on the ring where the bridge leaves in the interior
            let rl = ring.len();
            let pos = (0..rl).find(|&p| ring[p] == v && in_wedge(pts[ring[(p + rl - 1) % rl]], pts[v], pts[ring[(p + 1) % rl]], pts[h]));
            let Some(pos) = pos else { continue };
            let mid = [(pts[h][0] + pts[v][0]) * 0.5, (pts[h][1] + pts[v][1]) * 0.5];
            budget.spend(outer_poly.len() as u64)?;
            if !inside(mid, &outer_poly) || hole_polys.iter().any(|hp| inside(mid, hp)) {
                continue;
            }
            budget.spend(segs.len() as u64)?;
            let blocked = segs.iter().any(|&(a, b)| a != h && a != v && b != h && b != v && segments_meet(pts[h], pts[v], pts[a], pts[b]));
            if blocked {
                continue;
            }
            let mut merged = Vec::with_capacity(rl + m + 2);
            merged.extend_from_slice(&ring[..=pos]);
            merged.extend((0..m).map(|k| hole[(hp + k) % m]));
            merged.push(h);
            merged.push(v);
            merged.extend_from_slice(&ring[pos + 1..]);
            ring = merged;
            segs.push((h, v));
            joined = true;
            break;
        }
        if !joined {
            return Err(err("MOTION_EXTRUDE_TRIANGULATION", "a hole could not be joined to its outline"));
        }
    }
    Ok(ring)
}

/// Ear clipping of a weakly simple counter-clockwise ring. Bounded: every step removes a vertex or
/// moves on, and the work is counted.
fn clip_ears(pts: &[P], ring: &[usize], budget: &mut Budget, out: &mut Vec<[usize; 3]>) -> Result<(), MotionError> {
    let m = ring.len();
    let mut prev: Vec<usize> = (0..m).map(|i| (i + m - 1) % m).collect();
    let mut next: Vec<usize> = (0..m).map(|i| (i + 1) % m).collect();
    let pt = |i: usize| pts[ring[i]];
    let mut remaining = m;
    let mut cur = 0usize;
    let mut stalls = 0usize;
    let remove = |i: usize, prev: &mut Vec<usize>, next: &mut Vec<usize>| {
        let (p, n) = (prev[i], next[i]);
        next[p] = n;
        prev[n] = p;
    };
    while remaining > 3 {
        let (p, n) = (prev[cur], next[cur]);
        budget.spend(remaining as u64)?;
        let convex = cross(sub(pt(cur), pt(p)), sub(pt(n), pt(cur))) > 0.0;
        let ear = convex && {
            let (a, b, c) = (pt(p), pt(cur), pt(n));
            let mut q = next[n];
            let mut free = true;
            while q != p {
                let v = pt(q);
                if v != a && v != b && v != c && orient(a, b, v) >= 0.0 && orient(b, c, v) >= 0.0 && orient(c, a, v) >= 0.0 {
                    free = false;
                    break;
                }
                q = next[q];
            }
            free
        };
        if ear {
            out.push([ring[p], ring[cur], ring[n]]);
            remove(cur, &mut prev, &mut next);
            remaining -= 1;
            cur = n;
            stalls = 0;
            continue;
        }
        cur = n;
        stalls += 1;
        if stalls > remaining {
            // No ear (a degenerate or self-touching outline): drop a flat vertex, or cut the first convex one.
            let mut q = cur;
            let mut pick: Option<(usize, bool)> = None;
            for _ in 0..remaining {
                let c = cross(sub(pt(q), pt(prev[q])), sub(pt(next[q]), pt(q)));
                if c == 0.0 {
                    pick = Some((q, false));
                    break;
                }
                if c > 0.0 && pick.is_none_or(|(_, clip)| !clip) {
                    pick = Some((q, true));
                } else if pick.is_none() {
                    pick = Some((q, false));
                }
                q = next[q];
            }
            let Some((q, clip)) = pick else { break };
            if clip {
                out.push([ring[prev[q]], ring[q], ring[next[q]]]);
            }
            cur = next[q];
            remove(q, &mut prev, &mut next);
            remaining -= 1;
            stalls = 0;
        }
    }
    if remaining == 3 {
        let (a, b, c) = (cur, next[cur], next[next[cur]]);
        if cross(sub(pt(b), pt(a)), sub(pt(c), pt(b))) > 0.0 {
            out.push([ring[a], ring[b], ring[c]]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
        vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    }

    fn p(depth: f32, bevel: f32) -> ExtrudeParams {
        ExtrudeParams { depth, bevel }
    }

    /// Signed volume of the mesh (positive when the triangles face outwards).
    fn volume(m: &ExtrudedMesh) -> f64 {
        let mut v = 0.0;
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize].map(f64::from));
            v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        v / 6.0
    }

    /// Every directed edge occurs once and its reverse once (a closed, consistently wound shell).
    fn assert_watertight(m: &ExtrudedMesh) {
        let key = |i: u32| m.positions[i as usize].map(f32::to_bits);
        let mut edges: HashMap<([u32; 3], [u32; 3]), u32> = HashMap::new();
        for t in m.indices.chunks(3) {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            assert_eq!(n, 1, "directed edge used {n} times");
            assert_eq!(edges.get(&(b, a)), Some(&1), "edge has no opposite partner");
        }
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
    }

    #[test]
    fn square_is_a_box() {
        let m = extrude(&[rect(0.0, 0.0, 10.0, 10.0)], &p(4.0, 0.0)).unwrap();
        assert_watertight(&m);
        assert!((volume(&m) - 400.0).abs() < 1e-3, "{}", volume(&m));
        // 2 cap triangles per cap + 4 wall quads
        assert_eq!(m.triangle_count(), 2 + 2 + 8);
        // y is flipped to y up, z spans 0..depth
        assert!(m.positions.iter().all(|v| v[1] <= 0.0 && v[1] >= -10.0 && (0.0..=4.0).contains(&v[2])));
    }

    #[test]
    fn winding_does_not_matter() {
        let mut c = rect(0.0, 0.0, 10.0, 10.0);
        let a = extrude(std::slice::from_ref(&c), &p(2.0, 0.0)).unwrap();
        c.reverse();
        let b = extrude(&[c], &p(2.0, 0.0)).unwrap();
        assert!((volume(&a) - 200.0).abs() < 1e-3 && (volume(&b) - 200.0).abs() < 1e-3);
        assert_watertight(&b);
    }

    #[test]
    fn hole_is_cut_out() {
        let m = extrude(&[rect(0.0, 0.0, 10.0, 10.0), rect(3.0, 3.0, 6.0, 7.0)], &p(2.0, 0.0)).unwrap();
        assert_watertight(&m);
        assert!((volume(&m) - (100.0 - 12.0) * 2.0).abs() < 1e-3, "{}", volume(&m));
    }

    #[test]
    fn island_inside_a_hole_is_solid_again() {
        let c = [rect(0.0, 0.0, 20.0, 20.0), rect(2.0, 2.0, 18.0, 18.0), rect(6.0, 6.0, 14.0, 14.0)];
        let m = extrude(&c, &p(1.0, 0.0)).unwrap();
        assert_watertight(&m);
        assert!((volume(&m) - (400.0 - 256.0 + 64.0)).abs() < 1e-2, "{}", volume(&m));
    }

    #[test]
    fn two_holes_and_a_concave_outline() {
        // a "U" with two holes
        let u = vec![(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (20.0, 20.0), (20.0, 8.0), (10.0, 8.0), (10.0, 20.0), (0.0, 20.0)];
        let area_u = 30.0 * 20.0 - 10.0 * 12.0;
        let c = [u, rect(2.0, 2.0, 6.0, 6.0), rect(24.0, 2.0, 28.0, 14.0)];
        let m = extrude(&c, &p(3.0, 0.0)).unwrap();
        assert_watertight(&m);
        assert!((volume(&m) - (area_u - 16.0 - 48.0) * 3.0).abs() < 1e-2, "{}", volume(&m));
    }

    #[test]
    fn bevel_volume_matches_the_chamfer_formula() {
        let m = extrude(&[rect(0.0, 0.0, 10.0, 10.0)], &p(4.0, 1.0)).unwrap();
        assert_watertight(&m);
        // straight part 2 high, two frusta of height 1 from 8x8 to 10x10
        let frustum = (64.0 + 100.0 + 80.0) / 3.0;
        assert!((volume(&m) - (200.0 + 2.0 * frustum)).abs() < 1e-2, "{}", volume(&m));
        // the caps are the inset square
        let top: Vec<_> = m.positions.iter().filter(|v| v[2] == 4.0).collect();
        assert!(top.iter().all(|v| v[0] >= 1.0 && v[0] <= 9.0));
    }

    #[test]
    fn bevel_with_hole_and_full_depth_bevel() {
        let m = extrude(&[rect(0.0, 0.0, 20.0, 20.0), rect(8.0, 8.0, 12.0, 12.0)], &p(2.0, 1.0)).unwrap();
        assert_watertight(&m);
        assert!(volume(&m) > 0.0);
    }

    #[test]
    fn too_wide_bevel_is_refused() {
        let e = extrude(&[rect(0.0, 0.0, 10.0, 10.0)], &p(12.0, 6.0)).unwrap_err();
        assert_eq!(e.code, "MOTION_EXTRUDE_BEVEL");
        // a hole that would grow into the outer wall
        let e = extrude(&[rect(0.0, 0.0, 10.0, 10.0), rect(1.0, 1.0, 9.0, 9.0)], &p(4.0, 1.5)).unwrap_err();
        assert_eq!(e.code, "MOTION_EXTRUDE_BEVEL");
    }

    #[test]
    fn bad_parameters_and_input_are_errors_not_panics() {
        let sq = [rect(0.0, 0.0, 1.0, 1.0)];
        for (d, b) in [(0.0, 0.0), (-1.0, 0.0), (f32::NAN, 0.0), (f32::INFINITY, 0.0), (1.0, -0.1), (1.0, f32::NAN), (1.0, 0.6)] {
            assert_eq!(extrude(&sq, &p(d, b)).unwrap_err().code, "MOTION_EXTRUDE_PARAM", "{d} {b}");
        }
        for bad in [f32::NAN, f32::INFINITY, 2.0e6] {
            let c = [vec![(0.0, 0.0), (bad, 0.0), (1.0, 1.0)]];
            assert_eq!(extrude(&c, &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_COORD");
        }
        assert_eq!(extrude(&[], &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_EMPTY");
        // a line, a point and a repeated point have no area
        let flat = [vec![(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)], vec![(1.0, 1.0)], vec![(2.0, 2.0), (2.0, 2.0), (2.0, 2.0)]];
        assert_eq!(extrude(&flat, &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_EMPTY");
    }

    #[test]
    fn size_limits() {
        let many: Vec<Vec<(f32, f32)>> = (0..=MAX_EXTRUDE_CONTOURS).map(|_| rect(0.0, 0.0, 1.0, 1.0)).collect();
        assert_eq!(extrude(&many, &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_TOO_BIG");
        let big: Vec<(f32, f32)> = (0..=MAX_EXTRUDE_POINTS).map(|i| ((i % 100) as f32, (i / 100) as f32)).collect();
        assert_eq!(extrude(&[big], &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_TOO_BIG");
    }

    #[test]
    fn closing_duplicate_and_repeated_points_are_ignored() {
        let c = vec![(0.0, 0.0), (0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0), (0.0, 0.0)];
        let m = extrude(&[c], &p(1.0, 0.0)).unwrap();
        assert_watertight(&m);
        assert!((volume(&m) - 16.0).abs() < 1e-3);
    }

    #[test]
    fn the_same_input_gives_the_same_mesh() {
        let c = [rect(0.0, 0.0, 10.0, 10.0), rect(3.0, 3.0, 6.0, 7.0)];
        assert_eq!(extrude(&c, &p(2.0, 0.5)).unwrap(), extrude(&c, &p(2.0, 0.5)).unwrap());
    }

    fn splitmix(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(state: &mut u64) -> f32 {
        (splitmix(state) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A star-shaped (hence simple) polygon around `(cx, cy)`.
    fn star(state: &mut u64, cx: f32, cy: f32, r0: f32, r1: f32, n: usize) -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| {
                let a = (i as f32 + 0.5 * unit(state)) / n as f32 * std::f32::consts::TAU;
                let r = r0 + (r1 - r0) * unit(state);
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }

    #[test]
    fn random_stars_with_holes_are_watertight_with_the_exact_volume() {
        let mut s = 7u64;
        for case in 0..300 {
            // at least 12 corners: the outline then always contains the hole's largest radius
            let n = 12 + (splitmix(&mut s) % 40) as usize;
            let outer = star(&mut s, 0.0, 0.0, 50.0, 100.0, n);
            let hn = 3 + (splitmix(&mut s) % 20) as usize;
            let hole = star(&mut s, 0.0, 0.0, 5.0, 40.0, hn);
            let with_hole = case % 2 == 0;
            let mut c = vec![outer.clone()];
            if with_hole {
                c.push(hole.clone());
            }
            let m = extrude(&c, &p(7.0, 0.0)).unwrap_or_else(|e| panic!("case {case}: {e}"));
            assert_watertight(&m);
            let a = |poly: &[(f32, f32)]| area(&poly.iter().map(|&(x, y)| [f64::from(x), f64::from(y)]).collect::<Vec<_>>()).abs();
            let want = (a(&outer) - if with_hole { a(&hole) } else { 0.0 }) * 7.0;
            assert!((volume(&m) - want).abs() < want * 1e-4, "case {case}: {} vs {want}", volume(&m));
        }
    }

    #[test]
    fn hostile_random_contours_never_panic() {
        let mut s = 99u64;
        for _ in 0..400 {
            let count = (splitmix(&mut s) % 6) as usize;
            let contours: Vec<Vec<(f32, f32)>> = (0..count)
                .map(|_| {
                    let n = (splitmix(&mut s) % 12) as usize;
                    (0..n)
                        .map(|_| {
                            let pick = splitmix(&mut s) % 20;
                            let v = |st: &mut u64| match pick {
                                0 => f32::NAN,
                                1 => f32::INFINITY,
                                2 => 0.0,
                                _ => (unit(st) - 0.5) * 100.0,
                            };
                            (v(&mut s), v(&mut s))
                        })
                        .collect()
                })
                .collect();
            let bevel = if splitmix(&mut s).is_multiple_of(2) { 0.0 } else { unit(&mut s) * 3.0 };
            let _ = extrude(&contours, &p(6.0, bevel));
        }
    }

    #[test]
    fn random_bevelled_stars_are_watertight_or_refused() {
        let mut s = 5u64;
        let mut built = 0;
        for _ in 0..200 {
            let on = 3 + (splitmix(&mut s) % 30) as usize;
            let outer = star(&mut s, 0.0, 0.0, 40.0, 100.0, on);
            match extrude(&[outer], &p(8.0, 2.0)) {
                Ok(m) => {
                    assert_watertight(&m);
                    assert!(volume(&m) > 0.0);
                    built += 1;
                }
                Err(e) => assert_eq!(e.code, "MOTION_EXTRUDE_BEVEL"),
            }
        }
        assert!(built > 100, "{built}");
    }
}
