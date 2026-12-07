//! glTF 2.0 (JSON and GLB). Statistics come from accessor metadata (count, min, max), so the binary
//! buffers are not read: a hostile buffer cannot hurt, and the project only needs the summary.

use crate::{AnimationInfo, Camera, Dependency, Error, Format, IDENTITY, Limits, MeshInfo, Node, Projection, Scene3d, invalid};
use serde_json::Value;

const GLB_MAGIC: &[u8; 4] = b"glTF";
const CHUNK_JSON: u32 = 0x4E4F_534A;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?]))
}

/// The JSON chunk of a GLB container.
fn glb_json(bytes: &[u8]) -> Result<&[u8], Error> {
    let bad = |m: &str| invalid(Format::Glb, m);
    if bytes.get(0..4) != Some(&GLB_MAGIC[..]) {
        return Err(bad("missing glTF magic"));
    }
    let version = u32_at(bytes, 4).ok_or_else(|| bad("truncated header"))?;
    if version != 2 {
        return Err(bad("only GLB version 2 is supported"));
    }
    let total = u32_at(bytes, 8).ok_or_else(|| bad("truncated header"))? as usize;
    if total > bytes.len() || total < 20 {
        return Err(bad("declared length does not fit the file"));
    }
    let len = u32_at(bytes, 12).ok_or_else(|| bad("truncated chunk"))? as usize;
    let kind = u32_at(bytes, 16).ok_or_else(|| bad("truncated chunk"))?;
    if kind != CHUNK_JSON {
        return Err(bad("first chunk is not JSON"));
    }
    let end = 20usize.checked_add(len).ok_or_else(|| bad("chunk length overflow"))?;
    if end > total {
        return Err(bad("JSON chunk exceeds the file"));
    }
    bytes.get(20..end).ok_or_else(|| bad("JSON chunk exceeds the file"))
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn idx(v: &Value, key: &str) -> Option<usize> {
    v.get(key).and_then(Value::as_u64).and_then(|x| usize::try_from(x).ok())
}

fn name_of(v: &Value, fallback: &str, i: usize) -> String {
    v.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("{fallback} {i}"))
}

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
    Some([g(0)?, g(1)?, g(2)?])
}

fn mat_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a.get(k * 4 + r).copied().unwrap_or(0.0) * b.get(c * 4 + k).copied().unwrap_or(0.0);
            }
            if let Some(slot) = o.get_mut(c * 4 + r) {
                *slot = s;
            }
        }
    }
    o
}

/// Local matrix of a node: `matrix`, or translation × rotation × scale (glTF order).
fn local_matrix(n: &Value) -> [f64; 16] {
    if let Some(a) = n.get("matrix").and_then(Value::as_array) {
        let mut m = IDENTITY;
        let ok = a.len() == 16 && a.iter().all(|x| x.as_f64().is_some_and(f64::is_finite));
        if ok {
            for (slot, x) in m.iter_mut().zip(a) {
                *slot = x.as_f64().unwrap_or(0.0);
            }
            return m;
        }
        return IDENTITY;
    }
    let t = vec3(n.get("translation")).unwrap_or([0.0; 3]);
    let s = vec3(n.get("scale")).unwrap_or([1.0; 3]);
    let q = n
        .get("rotation")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 4)
        .and_then(|a| {
            let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
            Some([g(0)?, g(1)?, g(2)?, g(3)?])
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (x, y, z, w) = if len > 1e-12 { (q[0] / len, q[1] / len, q[2] / len, q[3] / len) } else { (0.0, 0.0, 0.0, 1.0) };
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        0.0,
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        0.0,
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ];
    let tm = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0];
    let sm = [s[0], 0.0, 0.0, 0.0, 0.0, s[1], 0.0, 0.0, 0.0, 0.0, s[2], 0.0, 0.0, 0.0, 0.0, 1.0];
    mat_mul(&tm, &mat_mul(&r, &sm))
}

fn check_count(what: &'static str, n: usize, limits: &Limits) -> Result<(), Error> {
    if n > limits.max_items { Err(Error::TooLarge { what, limit: limits.max_items as u64 }) } else { Ok(()) }
}

pub(crate) fn parse(bytes: &[u8], format: Format, limits: &Limits) -> Result<Scene3d, Error> {
    let json_bytes = if format == Format::Glb { glb_json(bytes)? } else { bytes };
    let root: Value = serde_json::from_slice(json_bytes).map_err(|e| invalid(format, e.to_string()))?;
    if !root.is_object() {
        return Err(invalid(format, "top level is not an object"));
    }
    let version = root.get("asset").and_then(|a| a.get("version")).and_then(Value::as_str).unwrap_or("");
    if !version.starts_with("2.") {
        return Err(invalid(format, format!("asset.version is {version:?}, expected 2.x")));
    }
    let mut scene = Scene3d::new(format);

    for e in arr(&root, "extensionsRequired") {
        let name = e.as_str().unwrap_or("?");
        scene.unsupported("extension-required", format!("required extension {name} is not interpreted"));
    }

    let nodes = arr(&root, "nodes");
    let meshes = arr(&root, "meshes");
    let cameras = arr(&root, "cameras");
    let accessors = arr(&root, "accessors");
    check_count("node count", nodes.len(), limits)?;
    check_count("mesh count", meshes.len(), limits)?;
    check_count("camera count", cameras.len(), limits)?;
    check_count("accessor count", accessors.len(), limits)?;

    // Hierarchy: parent links from `children`; a node with two parents or a cycle is invalid.
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in arr(n, "children") {
            let ci = c
                .as_u64()
                .and_then(|x| usize::try_from(x).ok())
                .filter(|&ci| ci < nodes.len())
                .ok_or_else(|| invalid(format, format!("node {i} has an invalid child index")))?;
            let slot = parent.get_mut(ci).ok_or_else(|| invalid(format, "child index out of range"))?;
            if slot.is_some() || ci == i {
                return Err(invalid(format, format!("node {ci} has more than one parent or is its own parent")));
            }
            *slot = Some(i);
        }
    }
    for start in 0..nodes.len() {
        let (mut cur, mut steps) = (start, 0usize);
        while let Some(p) = parent.get(cur).copied().flatten() {
            cur = p;
            steps += 1;
            if steps > nodes.len() {
                return Err(invalid(format, "node hierarchy contains a cycle"));
            }
        }
    }

    for (i, n) in nodes.iter().enumerate() {
        let mesh = idx(n, "mesh").filter(|&m| m < meshes.len());
        let camera = idx(n, "camera").filter(|&c| c < cameras.len());
        if n.get("skin").is_some() {
            scene.unsupported("skin", "skinned meshes are not interpreted");
        }
        if n.get("extensions").and_then(|e| e.get("KHR_lights_punctual")).is_some() {
            scene.unsupported("light", "punctual lights are not interpreted");
        }
        scene.nodes.push(Node { name: name_of(n, "Node", i), parent: parent.get(i).copied().flatten(), matrix: local_matrix(n), mesh, camera });
    }

    for (i, c) in cameras.iter().enumerate() {
        let projection = match c.get("type").and_then(Value::as_str) {
            Some("perspective") => {
                let p = c.get("perspective").unwrap_or(&Value::Null);
                Projection::Perspective {
                    yfov: num(p, "yfov").unwrap_or(0.0),
                    aspect: num(p, "aspectRatio"),
                    znear: num(p, "znear").unwrap_or(0.0),
                    zfar: num(p, "zfar"),
                }
            }
            Some("orthographic") => {
                let p = c.get("orthographic").unwrap_or(&Value::Null);
                Projection::Orthographic {
                    xmag: num(p, "xmag").unwrap_or(0.0),
                    ymag: num(p, "ymag").unwrap_or(0.0),
                    znear: num(p, "znear").unwrap_or(0.0),
                    zfar: num(p, "zfar").unwrap_or(0.0),
                }
            }
            _ => {
                scene.unsupported("camera-type", format!("camera {i} has an unknown type"));
                continue;
            }
        };
        scene.cameras.push(Camera { name: name_of(c, "Camera", i), projection });
    }

    let accessor_count = |a: usize| accessors.get(a).and_then(|x| x.get("count")).and_then(Value::as_u64).unwrap_or(0);
    for (i, m) in meshes.iter().enumerate() {
        let (mut vertices, mut triangles) = (0u64, 0u64);
        let mut bounds: Option<([f64; 3], [f64; 3])> = None;
        for p in arr(m, "primitives") {
            let pos = p.get("attributes").and_then(|a| idx(a, "POSITION"));
            let pc = pos.map(accessor_count).unwrap_or(0);
            vertices = vertices.saturating_add(pc);
            let count = idx(p, "indices").map(accessor_count).unwrap_or(pc);
            let mode = p.get("mode").and_then(Value::as_u64).unwrap_or(4);
            match mode {
                4 => triangles = triangles.saturating_add(count / 3),
                5 | 6 => triangles = triangles.saturating_add(count.saturating_sub(2)),
                _ => scene.unsupported("primitive-mode", format!("mesh {i} has a point or line primitive (mode {mode})")),
            }
            if p.get("targets").is_some() {
                scene.unsupported("morph-targets", "morph targets are not interpreted");
            }
            if p.get("extensions").and_then(|e| e.get("KHR_draco_mesh_compression")).is_some() {
                scene.unsupported("draco", "Draco-compressed geometry is not decoded");
            }
            if let Some(a) = pos.and_then(|a| accessors.get(a)) {
                if a.get("sparse").is_some() {
                    scene.unsupported("sparse-accessor", "sparse accessors are not interpreted");
                }
                if let (Some(lo), Some(hi)) = (vec3(a.get("min")), vec3(a.get("max"))) {
                    bounds = Some(match bounds {
                        None => (lo, hi),
                        Some((l, h)) => ([l[0].min(lo[0]), l[1].min(lo[1]), l[2].min(lo[2])], [h[0].max(hi[0]), h[1].max(hi[1]), h[2].max(hi[2])]),
                    });
                }
            }
        }
        scene.meshes.push(MeshInfo { name: name_of(m, "Mesh", i), vertices, triangles, bounds });
    }

    scene.materials = arr(&root, "materials").len();

    let animations = arr(&root, "animations");
    check_count("animation count", animations.len(), limits)?;
    for (i, a) in animations.iter().enumerate() {
        let mut duration = 0.0f64;
        for s in arr(a, "samplers") {
            if let Some(max) = idx(s, "input")
                .and_then(|x| accessors.get(x))
                .and_then(|x| x.get("max"))
                .and_then(Value::as_array)
                .and_then(|m| m.first())
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
            {
                duration = duration.max(max);
            }
        }
        scene.animations.push(AnimationInfo { name: name_of(a, "Animation", i), channels: arr(a, "channels").len(), duration_secs: duration });
    }

    for (kind, list) in [("buffers", arr(&root, "buffers")), ("images", arr(&root, "images"))] {
        check_count("dependency count", list.len(), limits)?;
        for d in list {
            if let Some(uri) = d.get("uri").and_then(Value::as_str).filter(|u| !u.starts_with("data:")) {
                if scene.dependencies.len() >= limits.max_items {
                    return Err(Error::TooLarge { what: "dependency count", limit: limits.max_items as u64 });
                }
                let _ = kind;
                scene.dependencies.push(Dependency { uri: uri.to_string(), sha256: None, missing: false });
            }
        }
    }
    Ok(scene)
}
