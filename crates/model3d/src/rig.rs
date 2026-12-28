//! Skins, vertex weights, morph targets and animation samplers of a glTF asset
//! (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-1). The reader keeps what it finds, wrong values
//! included, so the validator can report them; it fails only past a limit. Data that cannot be read
//! is noted in [`Rig::broken`] (the asset is wrong) or [`Rig::unread`] (CFA4 cannot read it yet).

use crate::gltf::{accessor_bytes, arr, check_count, idx, name_of};
use crate::{Error, Format, Limits};
use serde_json::Value;

/// Most distinct joint nodes of one asset.
pub const MAX_JOINTS: usize = 4096;
/// Most morph targets of one mesh.
pub const MAX_MORPH_TARGETS: usize = 256;

pub(crate) struct Skin {
    pub name: String,
    pub joints: Vec<Option<usize>>,
    /// `None`: the skin gives no matrices (identity).
    pub inverse_bind: Option<Vec<[f64; 16]>>,
}

/// One primitive of a mesh that some node draws with a skin.
pub(crate) struct SkinnedPrimitive {
    pub mesh: String,
    pub skin: usize,
    pub vertices: usize,
    pub joints: Vec<[u32; 4]>,
    pub weights: Vec<[f64; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Path {
    Translation,
    Rotation,
    Scale,
    Weights,
}

pub(crate) struct Channel {
    pub animation: String,
    /// Position of the animation in the file.
    pub clip: usize,
    pub index: usize,
    pub node: Option<usize>,
    pub path: Option<Path>,
    pub cubic: bool,
    /// STEP interpolation: the value holds until the next key.
    pub step: bool,
    pub times: Vec<f64>,
    pub values: Vec<f64>,
}

#[derive(Default)]
pub(crate) struct Rig {
    pub skins: Vec<Skin>,
    pub primitives: Vec<SkinnedPrimitive>,
    pub channels: Vec<Channel>,
    /// `(element, value)` of every morph target delta that is not finite.
    pub morph_non_finite: Vec<String>,
    pub broken: Vec<(String, String)>,
    pub unread: Vec<(String, String)>,
}

pub(crate) struct Reader<'a> {
    root: &'a Value,
    buffers: &'a [Vec<u8>],
    limits: &'a Limits,
    format: Format,
    decoded: u64,
}

pub(crate) enum Fail {
    /// Past a limit: the whole read stops.
    Limit(Error),
    Broken(String),
    Unread(String),
}

impl<'a> Reader<'a> {
    pub(crate) fn new(root: &'a Value, buffers: &'a [Vec<u8>], limits: &'a Limits, format: Format) -> Self {
        Self { root, buffers, limits, format, decoded: 0 }
    }

    /// All components of accessor `a` as numbers (normalized integers mapped to their range).
    pub(crate) fn numbers(&mut self, a: usize) -> Result<(usize, Vec<f64>), Fail> {
        let acc = arr(self.root, "accessors").get(a).ok_or_else(|| Fail::Broken(format!("accessor {a} is missing")))?;
        if acc.get("sparse").is_some() || acc.get("bufferView").is_none() {
            return Err(Fail::Unread(format!("accessor {a} is sparse or has no buffer view")));
        }
        let comps = match acc.get("type").and_then(Value::as_str) {
            Some("SCALAR") => 1,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            _ => return Err(Fail::Broken(format!("accessor {a} has an unexpected type"))),
        };
        let component = idx(acc, "componentType").unwrap_or(0);
        let size = match component {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(Fail::Broken(format!("accessor {a} has an unknown component type"))),
        };
        let normalized = acc.get("normalized").and_then(Value::as_bool).unwrap_or(false);
        let (data, stride, count) = accessor_bytes(self.root, self.buffers, a, comps, size, self.format).map_err(|e| Fail::Broken(e.to_string()))?;
        // accessors may share bytes, so what they expand to is counted too
        let total = (count as u64).saturating_mul(comps as u64);
        self.decoded = self.decoded.saturating_add(total.saturating_mul(8));
        if self.decoded > self.limits.max_bytes {
            return Err(Fail::Limit(Error::TooLarge { what: "skin and animation data", limit: self.limits.max_bytes }));
        }
        let mut out = Vec::new();
        for i in 0..count {
            for c in 0..comps {
                let at = i.saturating_mul(stride).saturating_add(c.saturating_mul(size));
                let mut b = [0u8; 4];
                let src = data.get(at..at.saturating_add(size)).ok_or_else(|| Fail::Broken(format!("accessor {a} is truncated")))?;
                for (slot, x) in b.iter_mut().zip(src) {
                    *slot = *x;
                }
                let int = |v: f64, max: f64| if normalized { (v / max).max(-1.0) } else { v };
                out.push(match component {
                    5120 => int(f64::from(i8::from_le_bytes([b[0]])), 127.0),
                    5121 => int(f64::from(b[0]), 255.0),
                    5122 => int(f64::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                    5123 => int(f64::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                    5125 => f64::from(u32::from_le_bytes(b)),
                    _ => f64::from(f32::from_le_bytes(b)),
                });
            }
        }
        Ok((comps, out))
    }

    pub(crate) fn vec4(&mut self, a: usize) -> Result<Vec<[f64; 4]>, Fail> {
        let (comps, v) = self.numbers(a)?;
        if comps != 4 {
            return Err(Fail::Broken(format!("accessor {a} must be VEC4")));
        }
        Ok(v.chunks_exact(4).filter_map(|c| <[f64; 4]>::try_from(c).ok()).collect())
    }
}

impl Fail {
    /// For a caller that needs the data: every failure stops it.
    pub(crate) fn into_error(self, format: Format) -> Error {
        match self {
            Fail::Limit(e) => e,
            Fail::Broken(m) | Fail::Unread(m) => crate::invalid(format, m),
        }
    }
}

impl Rig {
    /// Stores a failure under `element`; a limit is returned.
    fn note(&mut self, element: &str, fail: Fail) -> Result<(), Error> {
        match fail {
            Fail::Limit(e) => return Err(e),
            Fail::Broken(m) => self.broken.push((element.to_string(), m)),
            Fail::Unread(m) => self.unread.push((element.to_string(), m)),
        }
        Ok(())
    }
}

fn node_index(v: &Value, key: &str, nodes: usize) -> Option<usize> {
    idx(v, key).filter(|&n| n < nodes)
}

pub(crate) fn read(root: &Value, buffers: &[Vec<u8>], limits: &Limits, format: Format) -> Result<Rig, Error> {
    let mut r = Reader::new(root, buffers, limits, format);
    let mut rig = Rig::default();
    let nodes = arr(root, "nodes");
    let meshes = arr(root, "meshes");
    let skins = arr(root, "skins");
    let animations = arr(root, "animations");
    check_count("skin count", skins.len(), limits)?;
    check_count("animation count", animations.len(), limits)?;

    let mut all_joints = std::collections::BTreeSet::new();
    let mut joint_refs = 0usize;
    for (i, s) in skins.iter().enumerate() {
        let name = name_of(s, "Skin", i);
        let list = arr(s, "joints");
        joint_refs = joint_refs.saturating_add(list.len());
        if list.len() > MAX_JOINTS || joint_refs > MAX_JOINTS.saturating_mul(16) {
            return Err(Error::TooLarge { what: "joint count", limit: MAX_JOINTS as u64 });
        }
        let joints: Vec<Option<usize>> = list.iter().map(|j| j.as_u64().and_then(|x| usize::try_from(x).ok()).filter(|&x| x < nodes.len())).collect();
        all_joints.extend(joints.iter().flatten().copied());
        if all_joints.len() > MAX_JOINTS {
            return Err(Error::TooLarge { what: "joint count", limit: MAX_JOINTS as u64 });
        }
        let inverse_bind = match idx(s, "inverseBindMatrices") {
            None => None,
            Some(a) => match r.numbers(a) {
                Ok((16, v)) => Some(v.chunks_exact(16).filter_map(|c| <[f64; 16]>::try_from(c).ok()).collect()),
                Ok(_) => {
                    rig.broken.push((name.clone(), "inverse bind matrices must be MAT4".into()));
                    None
                }
                Err(f) => {
                    rig.note(&name, f)?;
                    None
                }
            },
        };
        rig.skins.push(Skin { name, joints, inverse_bind });
    }

    for (i, m) in meshes.iter().enumerate() {
        let mesh = name_of(m, "Mesh", i);
        let primitives = arr(m, "primitives");
        check_count("primitive count", primitives.len(), limits)?;
        for p in primitives {
            let targets = arr(p, "targets");
            if targets.len() > MAX_MORPH_TARGETS {
                return Err(Error::TooLarge { what: "morph target count", limit: MAX_MORPH_TARGETS as u64 });
            }
            for (t, target) in targets.iter().enumerate() {
                for key in ["POSITION", "NORMAL", "TANGENT"] {
                    let Some(a) = idx(target, key) else { continue };
                    let element = format!("{mesh}, morph target {t} {key}");
                    match r.numbers(a) {
                        Ok((_, v)) if v.iter().all(|x| x.is_finite()) => {}
                        Ok(_) => rig.morph_non_finite.push(element),
                        Err(f) => rig.note(&element, f)?,
                    }
                }
            }
        }
    }

    // each mesh and skin pair once, however many nodes draw it
    let mut drawn = std::collections::BTreeSet::new();
    for n in nodes {
        if let (Some(m), Some(s)) = (node_index(n, "mesh", meshes.len()), node_index(n, "skin", skins.len())) {
            drawn.insert((m, s));
        }
    }
    check_count("skinned mesh count", drawn.len(), limits)?;
    for (m, skin) in drawn {
        let Some(mv) = meshes.get(m) else { continue };
        let mesh = name_of(mv, "Mesh", m);
        for p in arr(mv, "primitives") {
            let attr = |key: &str| p.get("attributes").and_then(|a| idx(a, key));
            if attr("JOINTS_1").is_some() || attr("WEIGHTS_1").is_some() {
                rig.unread.push((mesh.clone(), "more than four joints per vertex (JOINTS_1) is not read".into()));
                continue;
            }
            let vertices = attr("POSITION").and_then(|a| arr(root, "accessors").get(a)).and_then(|a| idx(a, "count")).unwrap_or(0);
            let (joints, weights) = match (attr("JOINTS_0"), attr("WEIGHTS_0")) {
                (Some(j), Some(w)) => match (r.vec4(j), r.vec4(w)) {
                    (Ok(j), Ok(w)) => {
                        if j.len() != w.len() || j.len() != vertices {
                            rig.broken.push((mesh.clone(), "joint, weight and position counts differ".into()));
                            continue;
                        }
                        // `as` saturates, so a wrong value stays out of range
                        (j.into_iter().map(|v| v.map(|x| x as u32)).collect(), w)
                    }
                    (Err(f), _) | (_, Err(f)) => {
                        rig.note(&mesh, f)?;
                        continue;
                    }
                },
                _ => (Vec::new(), Vec::new()),
            };
            rig.primitives.push(SkinnedPrimitive { mesh: mesh.clone(), skin, vertices, joints, weights });
        }
    }

    let mut channel_count = 0usize;
    for (i, a) in animations.iter().enumerate() {
        let animation = name_of(a, "Animation", i);
        let samplers = arr(a, "samplers");
        let channels = arr(a, "channels");
        channel_count = channel_count.saturating_add(channels.len());
        check_count("animation channel count", channel_count, limits)?;
        for (c, ch) in channels.iter().enumerate() {
            let element = format!("{animation}, channel {c}");
            let target = ch.get("target").unwrap_or(&Value::Null);
            let path = match target.get("path").and_then(Value::as_str) {
                Some("translation") => Some(Path::Translation),
                Some("rotation") => Some(Path::Rotation),
                Some("scale") => Some(Path::Scale),
                Some("weights") => Some(Path::Weights),
                // KHR_animation_pointer names no node
                Some("pointer") => {
                    rig.unread.push((element, "animation pointers are not read".into()));
                    continue;
                }
                _ => None,
            };
            let mut node = node_index(target, "node", nodes.len());
            if path == Some(Path::Weights) {
                node = node.filter(|&n| {
                    nodes
                        .get(n)
                        .and_then(|n| node_index(n, "mesh", meshes.len()))
                        .and_then(|m| meshes.get(m))
                        .is_some_and(|m| arr(m, "primitives").iter().any(|p| !arr(p, "targets").is_empty()))
                });
            }
            let Some(sampler) = idx(ch, "sampler").and_then(|s| samplers.get(s)) else {
                rig.broken.push((element, "the channel has no sampler".into()));
                continue;
            };
            let cubic = sampler.get("interpolation").and_then(Value::as_str) == Some("CUBICSPLINE");
            let step = sampler.get("interpolation").and_then(Value::as_str) == Some("STEP");
            let read = |r: &mut Reader<'_>, key: &str| match idx(sampler, key) {
                Some(a) => r.numbers(a).map(|x| x.1),
                None => Err(Fail::Broken(format!("the sampler has no {key}"))),
            };
            let times = read(&mut r, "input");
            let values = read(&mut r, "output");
            match (times, values) {
                (Ok(times), Ok(values)) => {
                    let width = match path {
                        Some(Path::Translation | Path::Scale) => Some(3),
                        Some(Path::Rotation) => Some(4),
                        _ => None,
                    };
                    let keys = times.len().saturating_mul(if cubic { 3 } else { 1 });
                    if width.is_some_and(|w| keys.checked_mul(w) != Some(values.len())) {
                        rig.broken.push((element, "the number of values does not match the number of keys".into()));
                        continue;
                    }
                    rig.channels.push(Channel { animation: animation.clone(), clip: i, index: c, node, path, cubic, step, times, values });
                }
                (Err(f), _) | (_, Err(f)) => rig.note(&element, f)?,
            }
        }
    }
    Ok(rig)
}
