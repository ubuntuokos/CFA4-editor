//! glTF 2.0 (JSON and GLB). Statistics come from accessor metadata (count, min, max), so the binary
//! buffers are not read: a hostile buffer cannot hurt, and the project only needs the summary.

use crate::{
    AnimationInfo, AnimationTracks, Camera, Dependency, Error, Format, IDENTITY, Interpolation, Limits, MeshGeometry, MeshInfo, Node, NodeTrack, Projection,
    Scene3d, TrackPath, invalid,
};
use serde_json::Value;
use std::path::Path;

const GLB_MAGIC: &[u8; 4] = b"glTF";
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?]))
}

/// The JSON chunk and the optional BIN chunk of a GLB container.
pub(crate) fn glb_chunks(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), Error> {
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
    let json = bytes.get(20..end).ok_or_else(|| bad("JSON chunk exceeds the file"))?;
    // the next chunk, when it is the binary one
    let next = end.checked_add(3).map(|e| e & !3).filter(|&e| e <= total);
    let bin = next.and_then(|at| {
        let l = u32_at(bytes, at)? as usize;
        let k = u32_at(bytes, at.checked_add(4)?)?;
        let from = at.checked_add(8)?;
        let to = from.checked_add(l)?;
        (k == CHUNK_BIN && to <= total).then(|| bytes.get(from..to)).flatten()
    });
    Ok((json, bin))
}

pub(crate) fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

pub(crate) fn idx(v: &Value, key: &str) -> Option<usize> {
    v.get(key).and_then(Value::as_u64).and_then(|x| usize::try_from(x).ok())
}

pub(crate) fn name_of(v: &Value, fallback: &str, i: usize) -> String {
    v.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("{fallback} {i}"))
}

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
    Some([g(0)?, g(1)?, g(2)?])
}

pub(crate) fn mat_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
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
pub(crate) fn local_matrix(n: &Value) -> [f64; 16] {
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

pub(crate) fn check_count(what: &'static str, n: usize, limits: &Limits) -> Result<(), Error> {
    if n > limits.max_items { Err(Error::TooLarge { what, limit: limits.max_items as u64 }) } else { Ok(()) }
}

/// `geo`: `Some(base_dir)` also reads the geometry (the folder external buffers are taken from).
pub(crate) fn parse(
    bytes: &[u8],
    format: Format,
    limits: &Limits,
    geo: Option<Option<&Path>>,
) -> Result<(Scene3d, Vec<MeshGeometry>, Vec<AnimationTracks>), Error> {
    let (json_bytes, glb_bin) = if format == Format::Glb { glb_chunks(bytes)? } else { (bytes, None) };
    let root: Value = serde_json::from_slice(json_bytes).map_err(|e| invalid(format, e.to_string()))?;
    if !root.is_object() {
        return Err(invalid(format, "top level is not an object"));
    }
    let version = root.get("asset").and_then(|a| a.get("version")).and_then(Value::as_str).unwrap_or("");
    if !version.starts_with("2.") {
        return Err(invalid(format, format!("asset.version is {version:?}, expected 2.x")));
    }
    let mut scene = Scene3d::new(format);
    scene.copyright = root.get("asset").and_then(|a| a.get("copyright")).and_then(Value::as_str).map(|c| c.chars().take(4096).collect());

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
            scene.unsupported("skin", "skins are read for validation only; skinned meshes are not drawn or exported");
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
                scene.unsupported("morph-targets", "morph targets are read for validation only; they are not drawn or exported");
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
    let (geometry, tracks) = match geo {
        Some(base) => {
            let buffers = load_buffers(&root, glb_bin, base, limits, format)?;
            let mut out = Vec::with_capacity(meshes.len());
            for m in meshes {
                out.push(mesh_geometry(m, accessors, &root, &buffers, limits, format)?);
            }
            let mut anims = Vec::with_capacity(animations.len());
            for a in animations {
                anims.push(animation_tracks(a, &root, &buffers, nodes.len(), limits, format));
            }
            (out, anims)
        }
        None => (Vec::new(), Vec::new()),
    };
    Ok((scene, geometry, tracks))
}

/// Read the translation, rotation and scale channels of one animation. A channel that cannot be read (a
/// cubic-spline sampler, quantized values, a bad accessor) is left out; the picture then keeps the node's
/// own pose, and the importer's report already lists animation as not fully carried over.
fn animation_tracks(a: &Value, root: &Value, buffers: &[Vec<u8>], node_count: usize, limits: &Limits, format: Format) -> AnimationTracks {
    let samplers = arr(a, "samplers");
    let mut out = AnimationTracks::default();
    for ch in arr(a, "channels").iter().take(limits.max_items) {
        let (Some(sampler), Some(target)) = (idx(ch, "sampler").and_then(|i| samplers.get(i)), ch.get("target")) else { continue };
        let (Some(node), Some(path)) = (idx(target, "node").filter(|&n| n < node_count), target.get("path").and_then(Value::as_str)) else { continue };
        let path = match path {
            "translation" => TrackPath::Translation,
            "rotation" => TrackPath::Rotation,
            "scale" => TrackPath::Scale,
            _ => continue,
        };
        let interpolation = match sampler.get("interpolation").and_then(Value::as_str).unwrap_or("LINEAR") {
            "LINEAR" => Interpolation::Linear,
            "STEP" => Interpolation::Step,
            _ => continue,
        };
        let (Some(input), Some(output)) = (idx(sampler, "input"), idx(sampler, "output")) else { continue };
        let Some(times) = read_floats(root, buffers, input, 1, limits, format) else { continue };
        let comps = if path == TrackPath::Rotation { 4 } else { 3 };
        let Some(raw) = read_floats(root, buffers, output, comps, limits, format) else { continue };
        let times: Vec<f32> = times.iter().map(|t| t[0]).collect();
        if times.len() != raw.len() || times.is_empty() || times.windows(2).any(|w| w[1] <= w[0]) {
            continue;
        }
        let values = raw.iter().map(|v| [v[0], v[1], v[2], if comps == 4 { v[3] } else { 0.0 }]).collect();
        out.tracks.push(NodeTrack { node, path, interpolation, times, values });
    }
    out
}

/// A float accessor with `comps` components per element (4 floats at most), finite values only.
fn read_floats(root: &Value, buffers: &[Vec<u8>], a: usize, comps: usize, limits: &Limits, format: Format) -> Option<Vec<[f32; 4]>> {
    let acc = arr(root, "accessors").get(a)?;
    let want = match comps {
        1 => "SCALAR",
        3 => "VEC3",
        _ => "VEC4",
    };
    if acc.get("type").and_then(Value::as_str) != Some(want) || idx(acc, "componentType") != Some(5126) {
        return None;
    }
    let (data, stride, count) = accessor_bytes(root, buffers, a, comps, 4, format).ok()?;
    if (count as u64).saturating_mul(16) > limits.max_bytes {
        return None;
    }
    let f = |at: usize| data.get(at..at + 4).map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let mut v = [0.0f32; 4];
        for (c, slot) in v.iter_mut().take(comps).enumerate() {
            *slot = f(i * stride + c * 4).filter(|x| x.is_finite())?;
        }
        out.push(v);
    }
    Some(out)
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The bytes of every buffer: the GLB BIN chunk, a data URI or a file next to the asset.
pub(crate) fn load_buffers(root: &Value, glb_bin: Option<&[u8]>, base: Option<&Path>, limits: &Limits, format: Format) -> Result<Vec<Vec<u8>>, Error> {
    let mut out = Vec::new();
    let mut total = 0u64;
    for (i, b) in arr(root, "buffers").iter().enumerate() {
        let data = match b.get("uri").and_then(Value::as_str) {
            None => glb_bin.map(<[u8]>::to_vec).filter(|_| i == 0).ok_or_else(|| invalid(format, "buffer without uri and no GLB binary chunk"))?,
            Some(u) if u.starts_with("data:") => {
                let (_, payload) = u.split_once(";base64,").ok_or_else(|| invalid(format, "only base64 data URIs are supported"))?;
                b64(payload).ok_or_else(|| invalid(format, "bad base64 in a data URI"))?
            }
            Some(u) => {
                let dir = base.ok_or_else(|| invalid(format, "an external buffer needs the asset's folder"))?;
                let path = crate::deps::safe_join(dir, u).ok_or_else(|| invalid(format, format!("buffer path {u:?} leaves the asset folder")))?;
                let meta = std::fs::metadata(&path).map_err(|e| Error::Io { path: path.display().to_string(), msg: e.to_string() })?;
                if meta.len() > limits.max_bytes {
                    return Err(Error::TooLarge { what: "buffer", limit: limits.max_bytes });
                }
                std::fs::read(&path).map_err(|e| Error::Io { path: path.display().to_string(), msg: e.to_string() })?
            }
        };
        // one file named by many buffers must not multiply in memory
        total = total.saturating_add(data.len() as u64);
        if total > limits.max_bytes {
            return Err(Error::TooLarge { what: "buffer", limit: limits.max_bytes });
        }
        out.push(data);
    }
    Ok(out)
}

/// The byte range of accessor `a` elements: `(slice, stride, count)`.
pub(crate) fn accessor_bytes<'a>(
    root: &Value,
    buffers: &'a [Vec<u8>],
    a: usize,
    comps: usize,
    comp_size: usize,
    format: Format,
) -> Result<(&'a [u8], usize, usize), Error> {
    let bad = |m: &str| invalid(format, format!("accessor {a}: {m}"));
    let acc = arr(root, "accessors").get(a).ok_or_else(|| bad("missing"))?;
    if acc.get("sparse").is_some() {
        return Err(bad("sparse accessors are not supported"));
    }
    let count = idx(acc, "count").ok_or_else(|| bad("no count"))?;
    let view = arr(root, "bufferViews").get(idx(acc, "bufferView").ok_or_else(|| bad("no bufferView"))?).ok_or_else(|| bad("bad bufferView"))?;
    let buf = buffers.get(idx(view, "buffer").ok_or_else(|| bad("view has no buffer"))?).ok_or_else(|| bad("bad buffer"))?;
    let elem = comps.checked_mul(comp_size).ok_or_else(|| bad("size overflow"))?;
    let stride = idx(view, "byteStride").unwrap_or(elem);
    if stride < elem || stride > 252 {
        return Err(bad("bad byteStride"));
    }
    let start = idx(view, "byteOffset").unwrap_or(0).checked_add(idx(acc, "byteOffset").unwrap_or(0)).ok_or_else(|| bad("offset overflow"))?;
    let used = if count == 0 { 0 } else { (count - 1).checked_mul(stride).and_then(|v| v.checked_add(elem)).ok_or_else(|| bad("size overflow"))? };
    let end = start.checked_add(used).ok_or_else(|| bad("size overflow"))?;
    let view_end = idx(view, "byteOffset").unwrap_or(0).saturating_add(idx(view, "byteLength").unwrap_or(usize::MAX));
    if end > buf.len() || end > view_end {
        return Err(bad("reads past the end of its buffer"));
    }
    Ok((buf.get(start..end).ok_or_else(|| bad("range"))?, stride, count))
}

fn read_positions(root: &Value, buffers: &[Vec<u8>], a: usize, limits: &Limits, format: Format) -> Result<Vec<[f32; 3]>, Error> {
    let acc = arr(root, "accessors").get(a).ok_or_else(|| invalid(format, "missing position accessor"))?;
    if acc.get("type").and_then(Value::as_str) != Some("VEC3") || idx(acc, "componentType") != Some(5126) {
        return Err(invalid(format, format!("accessor {a}: positions must be float VEC3 (quantized positions are not supported)")));
    }
    let (data, stride, count) = accessor_bytes(root, buffers, a, 3, 4, format)?;
    if (count as u64).saturating_mul(12) > limits.max_bytes {
        return Err(Error::TooLarge { what: "vertex data", limit: limits.max_bytes });
    }
    let f = |at: usize| data.get(at..at + 4).map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        match (f(o), f(o + 4), f(o + 8)) {
            (Some(x), Some(y), Some(z)) if x.is_finite() && y.is_finite() && z.is_finite() => out.push([x, y, z]),
            _ => return Err(invalid(format, format!("accessor {a}: a non-finite position"))),
        }
    }
    Ok(out)
}

fn read_indices(root: &Value, buffers: &[Vec<u8>], a: usize, limits: &Limits, format: Format) -> Result<Vec<u32>, Error> {
    let acc = arr(root, "accessors").get(a).ok_or_else(|| invalid(format, "missing index accessor"))?;
    let size = match idx(acc, "componentType") {
        Some(5121) => 1,
        Some(5123) => 2,
        Some(5125) => 4,
        _ => return Err(invalid(format, format!("accessor {a}: bad index component type"))),
    };
    if acc.get("type").and_then(Value::as_str) != Some("SCALAR") {
        return Err(invalid(format, format!("accessor {a}: indices must be SCALAR")));
    }
    let (data, stride, count) = accessor_bytes(root, buffers, a, 1, size, format)?;
    if (count as u64).saturating_mul(4) > limits.max_bytes {
        return Err(Error::TooLarge { what: "index data", limit: limits.max_bytes });
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let s = data.get(i * stride..i * stride + size).ok_or_else(|| invalid(format, "index out of the buffer"))?;
        out.push(match size {
            1 => u32::from(s[0]),
            2 => u32::from(u16::from_le_bytes([s[0], s[1]])),
            _ => u32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        });
    }
    Ok(out)
}

/// The triangle list of one primitive; empty for points and lines.
fn triangulate(mode: u64, list: &[u32]) -> Vec<u32> {
    let mut tri: Vec<u32> = Vec::new();
    match mode {
        4 => tri.extend(list.chunks_exact(3).flatten()),
        5 => {
            for (k, w) in list.windows(3).enumerate() {
                if let &[a, b, c] = w {
                    if k % 2 == 0 { tri.extend([a, b, c]) } else { tri.extend([b, a, c]) }
                }
            }
        }
        6 => {
            if let Some((&first, rest)) = list.split_first() {
                for w in rest.windows(2) {
                    if let &[b, c] = w {
                        tri.extend([first, b, c]);
                    }
                }
            }
        }
        _ => {}
    }
    tri
}

/// The triangles of the primitive `p`, as indices into its `vertices` positions.
pub(crate) fn primitive_triangles(p: &Value, vertices: usize, root: &Value, buffers: &[Vec<u8>], limits: &Limits, format: Format) -> Result<Vec<u32>, Error> {
    let mode = p.get("mode").and_then(Value::as_u64).unwrap_or(4);
    if !(4..=6).contains(&mode) {
        return Ok(Vec::new());
    }
    let list = match idx(p, "indices") {
        Some(i) => read_indices(root, buffers, i, limits, format)?,
        None => (0..vertices as u32).collect(),
    };
    if list.iter().any(|&i| i as usize >= vertices) {
        return Err(invalid(format, "an index points past the vertices"));
    }
    Ok(triangulate(mode, &list))
}

/// All triangle primitives of one mesh merged into one position list and one triangle list.
fn mesh_geometry(m: &Value, _accessors: &[Value], root: &Value, buffers: &[Vec<u8>], limits: &Limits, format: Format) -> Result<MeshGeometry, Error> {
    let mut g = MeshGeometry::default();
    for p in arr(m, "primitives") {
        let mode = p.get("mode").and_then(Value::as_u64).unwrap_or(4);
        if !(4..=6).contains(&mode) {
            continue;
        }
        let Some(pos) = p.get("attributes").and_then(|a| idx(a, "POSITION")) else { continue };
        let positions = read_positions(root, buffers, pos, limits, format)?;
        let list = match idx(p, "indices") {
            Some(i) => read_indices(root, buffers, i, limits, format)?,
            None => (0..positions.len() as u32).collect(),
        };
        if list.iter().any(|&i| i as usize >= positions.len()) {
            return Err(invalid(format, "an index points past the vertices"));
        }
        let base = g.positions.len() as u32;
        let tri = triangulate(mode, &list);
        let next = (g.positions.len() as u64).saturating_add(positions.len() as u64);
        if next > u64::from(u32::MAX) || next.saturating_mul(12) > limits.max_bytes {
            return Err(Error::TooLarge { what: "vertex data", limit: limits.max_bytes });
        }
        g.indices.extend(tri.iter().map(|i| i + base));
        g.positions.extend(positions);
    }
    Ok(g)
}
