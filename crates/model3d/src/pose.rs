//! The pose of an animated glTF asset at one time (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-2):
//! node transforms and deformed vertex positions (morph targets, then linear blend skinning, as
//! glTF 2.0 defines them). Pure CPU code, no renderer. The same asset and [`Tick`] give the same
//! result. Unlike the validator it refuses an asset whose data it cannot read completely.

use crate::gltf::{arr, check_count, glb_chunks, idx, load_buffers, local_matrix, mat_mul, primitive_triangles};
use crate::rig::{Channel, Path as Target, Reader, Rig};
use crate::{Error, Format, IDENTITY, Limits, invalid};
use cfa4_time::Tick;
use serde_json::Value;
use std::path::Path;

/// Deformed vertices of one mesh instance, in asset world coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct PosedMesh {
    pub node: usize,
    pub mesh: usize,
    /// All primitives of the mesh, one after the other.
    pub positions: Vec<[f32; 3]>,
    /// Triangles into `positions`; points and lines have none.
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    /// World matrix of every node, column-major 4×4.
    pub world: Vec<[f64; 16]>,
    pub meshes: Vec<PosedMesh>,
}

struct Node {
    parent: Option<usize>,
    matrix: [f64; 16],
    translation: [f64; 3],
    rotation: [f64; 4],
    scale: [f64; 3],
    mesh: Option<usize>,
    skin: Option<usize>,
    weights: Option<Vec<f64>>,
}

struct Primitive {
    positions: Vec<[f64; 3]>,
    /// Position deltas, one list per morph target.
    targets: Vec<Vec<[f64; 3]>>,
    /// Empty when the primitive is not skinned.
    joints: Vec<[u32; 4]>,
    weights: Vec<[f64; 4]>,
    triangles: Vec<u32>,
}

struct Mesh {
    primitives: Vec<Primitive>,
    weights: Vec<f64>,
}

pub(crate) type NodeState = (Vec<[f64; 16]>, Vec<Option<Vec<f64>>>);

/// An asset read once, to be posed at any number of times.
pub struct PoseAsset {
    nodes: Vec<Node>,
    /// Every node after its parent.
    order: Vec<usize>,
    meshes: Vec<Mesh>,
    rig: Rig,
    /// Key times of `rig.channels`, converted once.
    times: Vec<Vec<Tick>>,
    animations: usize,
    format: Format,
    max_vertices: u64,
}

fn finite<const N: usize>(v: &Value, key: &str) -> Option<[f64; N]> {
    let a: Vec<f64> = v.get(key)?.as_array()?.iter().filter_map(Value::as_f64).filter(|x| x.is_finite()).collect();
    a.try_into().ok()
}

fn vectors(r: &mut Reader<'_>, a: usize, count: usize, format: Format) -> Result<Vec<[f64; 3]>, Error> {
    let (width, values) = r.numbers(a).map_err(|f| f.into_error(format))?;
    if width != 3 || values.len() != count.saturating_mul(3) || values.iter().any(|x| !x.is_finite()) {
        return Err(invalid(format, format!("accessor {a}: expected {count} finite VEC3 values")));
    }
    Ok(values.chunks_exact(3).filter_map(|c| <[f64; 3]>::try_from(c).ok()).collect())
}

fn read_mesh(m: &Value, root: &Value, r: &mut Reader<'_>, buffers: &[Vec<u8>], limits: &Limits, format: Format) -> Result<Mesh, Error> {
    let mut primitives = Vec::new();
    let mut target_count = None;
    for p in arr(m, "primitives") {
        let attr = |key: &str| p.get("attributes").and_then(|a| idx(a, key));
        let position = attr("POSITION").ok_or_else(|| invalid(format, "a primitive has no positions"))?;
        let count = arr(root, "accessors").get(position).and_then(|a| idx(a, "count")).unwrap_or(0);
        let positions = vectors(r, position, count, format)?;
        let list = arr(p, "targets");
        if *target_count.get_or_insert(list.len()) != list.len() {
            return Err(invalid(format, "the primitives of a mesh have different morph target counts"));
        }
        let mut targets = Vec::new();
        for t in list {
            targets.push(match idx(t, "POSITION") {
                Some(a) => vectors(r, a, count, format)?,
                None => Vec::new(),
            });
        }
        if attr("JOINTS_1").is_some() || attr("WEIGHTS_1").is_some() {
            return Err(invalid(format, "more than four joints per vertex (JOINTS_1) is not read"));
        }
        let (joints, weights) = match (attr("JOINTS_0"), attr("WEIGHTS_0")) {
            (Some(j), Some(w)) => {
                let j = r.vec4(j).map_err(|f| f.into_error(format))?;
                let w = r.vec4(w).map_err(|f| f.into_error(format))?;
                if j.len() != positions.len() || w.len() != positions.len() || w.iter().flatten().any(|x| !x.is_finite()) {
                    return Err(invalid(format, "joint, weight and position data do not match"));
                }
                // `as` saturates, so a wrong value stays out of range
                (j.into_iter().map(|v| v.map(|x| x as u32)).collect(), w)
            }
            _ => (Vec::new(), Vec::new()),
        };
        let triangles = primitive_triangles(p, positions.len(), root, buffers, limits, format)?;
        primitives.push(Primitive { positions, targets, joints, weights, triangles });
    }
    let targets = target_count.unwrap_or(0);
    let mut weights: Vec<f64> = arr(m, "weights").iter().filter_map(Value::as_f64).filter(|x| x.is_finite()).collect();
    weights.resize(targets, 0.0);
    Ok(Mesh { primitives, weights })
}

impl PoseAsset {
    /// Reads a `.gltf` or `.glb` file.
    ///
    /// # Errors
    /// Another format, unreadable or incomplete data, a broken hierarchy or a limit passed.
    pub fn load(path: &Path, limits: &Limits) -> Result<Self, Error> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let format = Format::from_extension(ext).filter(|f| matches!(f, Format::Gltf | Format::Glb)).ok_or_else(|| Error::UnsupportedType(ext.to_string()))?;
        let io = |e: std::io::Error| Error::Io { path: path.display().to_string(), msg: e.to_string() };
        if std::fs::metadata(path).map_err(io)?.len() > limits.max_bytes {
            return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
        }
        let bytes = std::fs::read(path).map_err(io)?;
        let (json, bin) = if format == Format::Glb { glb_chunks(&bytes)? } else { (bytes.as_slice(), None) };
        let root: Value = serde_json::from_slice(json).map_err(|e| invalid(format, e.to_string()))?;
        for key in ["nodes", "meshes", "accessors", "scenes", "animations", "skins"] {
            check_count("item count", arr(&root, key).len(), limits)?;
        }
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let buffers = load_buffers(&root, bin, Some(dir), limits, format)?;
        let h = crate::validate::hierarchy(&root);
        if let Some((element, reason)) = h.faults.first() {
            return Err(invalid(format, format!("{element}: {reason}")));
        }
        let rig = crate::rig::read(&root, &buffers, limits, format)?;
        if let Some((element, reason)) = rig.broken.first().or_else(|| rig.unread.first()) {
            return Err(invalid(format, format!("{element}: {reason}")));
        }
        for c in &rig.channels {
            if c.times.is_empty() || c.times.iter().chain(&c.values).any(|x| !x.is_finite()) || c.times.windows(2).any(|w| matches!(w, [a, b] if b <= a)) {
                return Err(invalid(format, format!("{}, channel {}: bad key data", c.animation, c.index)));
            }
        }
        let times = rig.channels.iter().map(|c| c.times.iter().map(|&s| Tick::from_seconds_f64(s)).collect()).collect();
        let mut reader = Reader::new(&root, &buffers, limits, format);
        let meshes = arr(&root, "meshes").iter().map(|m| read_mesh(m, &root, &mut reader, &buffers, limits, format)).collect::<Result<Vec<_>, _>>()?;
        let nodes: Vec<Node> = arr(&root, "nodes")
            .iter()
            .enumerate()
            .map(|(i, n)| Node {
                parent: h.parent.get(i).copied().flatten(),
                matrix: local_matrix(n),
                translation: finite(n, "translation").unwrap_or([0.0; 3]),
                rotation: finite(n, "rotation").unwrap_or([0.0, 0.0, 0.0, 1.0]),
                scale: finite(n, "scale").unwrap_or([1.0; 3]),
                mesh: idx(n, "mesh").filter(|&m| m < meshes.len()),
                skin: idx(n, "skin"),
                weights: n.get("weights").and_then(Value::as_array).map(|w| w.iter().filter_map(Value::as_f64).collect()),
            })
            .collect();
        // parents first; the hierarchy has no cycle, so every node is reached
        let mut children = vec![Vec::new(); nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            if let Some(list) = n.parent.and_then(|p| children.get_mut(p)) {
                list.push(i);
            }
        }
        let mut order: Vec<usize> = (0..nodes.len()).filter(|&i| nodes.get(i).is_some_and(|n| n.parent.is_none())).collect();
        let mut at = 0;
        while let Some(&n) = order.get(at) {
            order.extend(children.get(n).into_iter().flatten().copied());
            at += 1;
        }
        let animations = arr(&root, "animations").len();
        let mut nodes = nodes;
        for (node, v) in nodes.iter_mut().zip(arr(&root, "nodes")) {
            if v.get("matrix").is_none() {
                node.matrix = compose(node.translation, node.rotation, node.scale);
            }
        }
        Ok(Self { nodes, order, meshes, rig, times, animations, format, max_vertices: limits.max_bytes / 12 })
    }

    pub fn animation_count(&self) -> usize {
        self.animations
    }

    /// The pose at `tick` of animation number `animation`; `None` gives the rest pose. Times before
    /// the first or after the last key hold that key.
    ///
    /// # Errors
    /// No such animation, a wrong skin or joint reference, or too many vertices.
    pub fn evaluate(&self, animation: Option<usize>, tick: Tick) -> Result<Pose, Error> {
        self.evaluate_overridden(animation, tick, &[])
    }

    /// [`Self::evaluate`] with the local matrix of some nodes replaced (the project's node
    /// overrides); an override wins over the animation.
    ///
    /// # Errors
    /// As [`Self::evaluate`].
    pub fn evaluate_overridden(&self, animation: Option<usize>, tick: Tick, local: &[(usize, [f64; 16])]) -> Result<Pose, Error> {
        let (world, weights) = self.nodes_at_with(animation, tick, local)?;
        self.deform(world, &weights)
    }

    pub fn parent(&self, node: usize) -> Option<usize> {
        self.nodes.get(node).and_then(|n| n.parent)
    }

    /// The key times of one animation, sorted, each once.
    pub(crate) fn key_times(&self, animation: usize) -> Vec<Tick> {
        let set: std::collections::BTreeSet<Tick> =
            self.rig.channels.iter().zip(&self.times).filter(|(c, _)| c.clip == animation).flat_map(|(_, t)| t.iter().copied()).collect();
        set.into_iter().collect()
    }

    /// World matrices and animated morph weights of every node.
    pub(crate) fn nodes_at(&self, animation: Option<usize>, tick: Tick) -> Result<NodeState, Error> {
        self.nodes_at_with(animation, tick, &[])
    }

    fn nodes_at_with(&self, animation: Option<usize>, tick: Tick, replaced: &[(usize, [f64; 16])]) -> Result<NodeState, Error> {
        let bad = |m: &str| invalid(self.format, m);
        let count = self.nodes.len();
        let mut translation: Vec<[f64; 3]> = self.nodes.iter().map(|n| n.translation).collect();
        let mut rotation: Vec<[f64; 4]> = self.nodes.iter().map(|n| n.rotation).collect();
        let mut scale: Vec<[f64; 3]> = self.nodes.iter().map(|n| n.scale).collect();
        let mut weights: Vec<Option<Vec<f64>>> = self.nodes.iter().map(|n| n.weights.clone()).collect();
        let mut moved = vec![false; count];
        if let Some(a) = animation {
            if a >= self.animations {
                return Err(bad("no such animation"));
            }
            for (c, times) in self.rig.channels.iter().zip(&self.times).filter(|(c, _)| c.clip == a) {
                let (Some(node), Some(target)) = (c.node, c.path) else { continue };
                match target {
                    Target::Translation => {
                        if let (Some(slot), Ok(v)) = (translation.get_mut(node), <[f64; 3]>::try_from(sample(c, times, tick, 3, false))) {
                            *slot = v;
                        }
                    }
                    Target::Scale => {
                        if let (Some(slot), Ok(v)) = (scale.get_mut(node), <[f64; 3]>::try_from(sample(c, times, tick, 3, false))) {
                            *slot = v;
                        }
                    }
                    Target::Rotation => {
                        if let (Some(slot), Ok(v)) = (rotation.get_mut(node), <[f64; 4]>::try_from(sample(c, times, tick, 4, true))) {
                            *slot = v;
                        }
                    }
                    Target::Weights => {
                        let targets = self.nodes.get(node).and_then(|n| n.mesh).and_then(|m| self.meshes.get(m)).map_or(0, |m| m.weights.len());
                        if let Some(slot) = weights.get_mut(node) {
                            *slot = Some(sample(c, times, tick, targets, false));
                        }
                        continue;
                    }
                }
                if let Some(m) = moved.get_mut(node) {
                    *m = true;
                }
            }
        }
        let mut world = vec![IDENTITY; count];
        for &i in &self.order {
            let Some(n) = self.nodes.get(i) else { continue };
            let local = if let Some(&(_, m)) = replaced.iter().find(|(n, _)| *n == i) {
                m
            } else if moved.get(i) == Some(&true) {
                match (translation.get(i), rotation.get(i), scale.get(i)) {
                    (Some(&t), Some(&r), Some(&s)) => compose(t, r, s),
                    _ => n.matrix,
                }
            } else {
                n.matrix
            };
            let global = n.parent.and_then(|p| world.get(p)).map_or(local, |p| mat_mul(p, &local));
            if let Some(slot) = world.get_mut(i) {
                *slot = global;
            }
        }
        Ok((world, weights))
    }

    fn deform(&self, world: Vec<[f64; 16]>, weights: &[Option<Vec<f64>>]) -> Result<Pose, Error> {
        let bad = |m: &str| invalid(self.format, m);
        let mut meshes = Vec::new();
        let mut vertices = 0u64;
        for (i, n) in self.nodes.iter().enumerate() {
            let Some((m, mesh)) = n.mesh.and_then(|m| self.meshes.get(m).map(|mesh| (m, mesh))) else { continue };
            // many nodes may draw one big mesh
            vertices = vertices.saturating_add(mesh.primitives.iter().map(|p| p.positions.len() as u64).sum());
            if vertices > self.max_vertices {
                return Err(Error::TooLarge { what: "posed vertex count", limit: self.max_vertices });
            }
            let joint_matrices: Option<Vec<[f64; 16]>> = match n.skin {
                None => None,
                Some(s) => {
                    let skin = self.rig.skins.get(s).ok_or_else(|| bad("a node names a skin that does not exist"))?;
                    let mut out = Vec::with_capacity(skin.joints.len());
                    for (k, j) in skin.joints.iter().enumerate() {
                        let joint = j.and_then(|j| world.get(j)).ok_or_else(|| bad("a joint names no existing node"))?;
                        let bind = match &skin.inverse_bind {
                            None => IDENTITY,
                            Some(b) => *b.get(k).ok_or_else(|| bad("fewer inverse bind matrices than joints"))?,
                        };
                        out.push(mat_mul(joint, &bind));
                    }
                    Some(out)
                }
            };
            let morph = weights.get(i).and_then(Option::as_ref).unwrap_or(&mesh.weights);
            let node_world = world.get(i).copied().unwrap_or(IDENTITY);
            let mut positions = Vec::new();
            let mut indices = Vec::new();
            for p in &mesh.primitives {
                let base = u32::try_from(positions.len()).map_err(|_| bad("too many vertices"))?;
                indices.extend(p.triangles.iter().map(|&i| i.saturating_add(base)));
                for (v, base) in p.positions.iter().enumerate() {
                    let mut q = *base;
                    for (w, deltas) in morph.iter().zip(&p.targets) {
                        if let Some(d) = deltas.get(v) {
                            for (slot, d) in q.iter_mut().zip(d) {
                                *slot += w * d;
                            }
                        }
                    }
                    let out = match (&joint_matrices, p.joints.get(v), p.weights.get(v)) {
                        (Some(matrices), Some(joints), Some(w)) => {
                            let mut sum = [0.0; 3];
                            for (&j, &w) in joints.iter().zip(w) {
                                if w == 0.0 {
                                    continue;
                                }
                                let matrix = matrices.get(j as usize).ok_or_else(|| bad("a weight points past the joints of the skin"))?;
                                for (slot, x) in sum.iter_mut().zip(point(matrix, q)) {
                                    *slot += w * x;
                                }
                            }
                            sum
                        }
                        _ => point(&node_world, q),
                    };
                    positions.push(out.map(|x| x as f32));
                }
            }
            meshes.push(PosedMesh { node: i, mesh: m, positions, indices });
        }
        Ok(Pose { world, meshes })
    }
}

fn point(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    let [a, b, c, _, d, e, f, _, g, h, i, _, x, y, z, _] = *m;
    let [px, py, pz] = p;
    [a * px + d * py + g * pz + x, b * px + e * py + h * pz + y, c * px + f * py + i * pz + z]
}

/// Translation × rotation × scale.
fn compose(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let [x, y, z, w] = unit(q);
    let [sx, sy, sz] = s;
    let [tx, ty, tz] = t;
    [
        (1.0 - 2.0 * (y * y + z * z)) * sx,
        2.0 * (x * y + z * w) * sx,
        2.0 * (x * z - y * w) * sx,
        0.0,
        2.0 * (x * y - z * w) * sy,
        (1.0 - 2.0 * (x * x + z * z)) * sy,
        2.0 * (y * z + x * w) * sy,
        0.0,
        2.0 * (x * z + y * w) * sz,
        2.0 * (y * z - x * w) * sz,
        (1.0 - 2.0 * (x * x + y * y)) * sz,
        0.0,
        tx,
        ty,
        tz,
        1.0,
    ]
}

fn unit(q: [f64; 4]) -> [f64; 4] {
    let len = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if len > 1e-12 { q.map(|x| x / len) } else { [0.0, 0.0, 0.0, 1.0] }
}

fn slerp(a: [f64; 4], b: [f64; 4], u: f64) -> [f64; 4] {
    let (a, mut b) = (unit(a), unit(b));
    let mut dot: f64 = a.iter().zip(&b).map(|(a, b)| a * b).sum();
    // the short way round
    if dot < 0.0 {
        b = b.map(|x| -x);
        dot = -dot;
    }
    let (wa, wb) = if dot > 0.9995 {
        (1.0 - u, u)
    } else {
        let theta = dot.min(1.0).acos();
        (((1.0 - u) * theta).sin() / theta.sin(), (u * theta).sin() / theta.sin())
    };
    let mut out = [0.0; 4];
    for ((slot, a), b) in out.iter_mut().zip(a).zip(b) {
        *slot = wa * a + wb * b;
    }
    unit(out)
}

/// The `width` values of one channel at `tick`. The reader has checked that the value count fits
/// the key count for transforms; a short weights list reads as zeros.
fn sample(c: &Channel, times: &[Tick], tick: Tick, width: usize, quaternion: bool) -> Vec<f64> {
    // a cubic spline key is in-tangent, value, out-tangent
    let per_key = if c.cubic { 3 } else { 1 };
    let value = |key: usize, part: usize, i: usize| {
        let at = key.saturating_mul(per_key).saturating_add(part).saturating_mul(width).saturating_add(i);
        c.values.get(at).copied().unwrap_or(0.0)
    };
    let middle = usize::from(c.cubic);
    let next = times.partition_point(|&t| t <= tick);
    let hold = |key: usize| (0..width).map(|i| value(key, middle, i)).collect::<Vec<_>>();
    let out = if next == 0 {
        hold(0)
    } else if next >= times.len() {
        hold(times.len().saturating_sub(1))
    } else {
        let key = next - 1;
        let (Some(&t0), Some(&t1)) = (times.get(key), times.get(next)) else { return hold(key) };
        let span = t1.0.saturating_sub(t0.0);
        if c.step || span <= 0 {
            hold(key)
        } else {
            let u = tick.0.saturating_sub(t0.0) as f64 / span as f64;
            if c.cubic {
                let dt = Tick(span).seconds();
                let (u2, u3) = (u * u, u * u * u);
                (0..width)
                    .map(|i| {
                        (2.0 * u3 - 3.0 * u2 + 1.0) * value(key, 1, i)
                            + dt * (u3 - 2.0 * u2 + u) * value(key, 2, i)
                            + (-2.0 * u3 + 3.0 * u2) * value(next, 1, i)
                            + dt * (u3 - u2) * value(next, 0, i)
                    })
                    .collect()
            } else if quaternion {
                let q = |k: usize| [value(k, 0, 0), value(k, 0, 1), value(k, 0, 2), value(k, 0, 3)];
                slerp(q(key), q(next), u).to_vec()
            } else {
                (0..width).map(|i| value(key, 0, i) * (1.0 - u) + value(next, 0, i) * u).collect()
            }
        }
    };
    if quaternion && let Ok(q) = <[f64; 4]>::try_from(out.as_slice()) {
        return unit(q).to_vec();
    }
    out
}
