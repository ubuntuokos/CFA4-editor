//! Export (plan CFA4-OPENUSD-3D-EXPORT-001, U3a): glTF 2.0 (GLB or glTF + BIN), OBJ and binary STL.
//!
//! [`plan_export`] decides what the target can hold and lists everything it cannot ([`LossItem`]):
//! nothing is lost silently, and the caller shows the list before [`write_export`] writes. The
//! output is deterministic (no time stamps; the same input gives the same bytes), written to a
//! temporary file first and renamed, never over the source and never over an existing file unless
//! told to.

use crate::{Camera, Error, Format, IDENTITY, MeshGeometry, Node, Projection, Scene3d, SceneGeometry};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// glTF 2.0 binary container (the default).
    Glb,
    /// glTF 2.0 JSON plus a `.bin` file.
    Gltf,
    Obj,
    /// Binary STL.
    Stl,
}

impl ExportFormat {
    pub fn from_name(s: &str) -> Option<ExportFormat> {
        match s {
            "glb" => Some(ExportFormat::Glb),
            "gltf" => Some(ExportFormat::Gltf),
            "obj" => Some(ExportFormat::Obj),
            "stl" => Some(ExportFormat::Stl),
            _ => None,
        }
    }
}

impl ExportFormat {
    /// The file extensions an export of this format may write.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            ExportFormat::Glb => &["glb"],
            ExportFormat::Gltf => &["gltf", "bin"],
            ExportFormat::Obj => &["obj"],
            ExportFormat::Stl => &["stl"],
        }
    }
}

/// Node-level changes kept in the project (the asset file stays untouched).
#[derive(Clone, Debug, Default)]
pub struct ExportOptions {
    /// `(node, visible, replacement local matrix)`.
    pub overrides: Vec<(usize, Option<bool>, Option<[f64; 16]>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LossItem {
    pub code: String,
    pub detail: String,
}

/// What an export would write: the (edited) scene, its geometry, the target and the loss report.
#[derive(Clone, Debug)]
pub struct ExportPlan {
    pub format: ExportFormat,
    pub scene: Scene3d,
    pub meshes: Vec<MeshGeometry>,
    pub loss: Vec<LossItem>,
}

fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}

/// The world matrix of node `i` (parents multiplied in, bounded by the node count).
pub(crate) fn world(nodes: &[Node], i: usize) -> [f64; 16] {
    let mut m = nodes.get(i).map(|n| n.matrix).unwrap_or(IDENTITY);
    let mut cur = nodes.get(i).and_then(|n| n.parent);
    let mut steps = 0;
    while let Some(p) = cur {
        if steps > nodes.len() {
            break;
        }
        steps += 1;
        let Some(pn) = nodes.get(p) else { break };
        m = mul(&pn.matrix, &m);
        cur = pn.parent;
    }
    m
}

fn apply(m: &[f64; 16], p: [f32; 3]) -> [f32; 3] {
    let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    [(m[0] * x + m[4] * y + m[8] * z + m[12]) as f32, (m[1] * x + m[5] * y + m[9] * z + m[13]) as f32, (m[2] * x + m[6] * y + m[10] * z + m[14]) as f32]
}

fn loss(code: &str, detail: impl Into<String>) -> LossItem {
    LossItem { code: code.to_string(), detail: detail.into() }
}

fn is_identity(m: &[f64; 16]) -> bool {
    m.iter().zip(IDENTITY.iter()).all(|(a, b)| a == b)
}

/// Decide what the target holds and what it cannot.
pub fn plan_export(src: &SceneGeometry, format: ExportFormat, opts: &ExportOptions) -> ExportPlan {
    let mut scene = src.scene.clone();
    let mut meshes = src.meshes.clone();
    meshes.resize(scene.meshes.len(), MeshGeometry::default());
    let mut report = Vec::new();
    // project overrides: a new local matrix, and hidden nodes (with everything below them)
    let mut hidden = vec![false; scene.nodes.len()];
    for (node, visible, matrix) in &opts.overrides {
        if let Some(n) = scene.nodes.get_mut(*node) {
            if let Some(m) = matrix {
                n.matrix = *m;
            }
            if *visible == Some(false)
                && let Some(h) = hidden.get_mut(*node)
            {
                *h = true;
            }
        }
    }
    for i in 0..scene.nodes.len() {
        let mut cur = Some(i);
        let mut steps = 0;
        while let Some(c) = cur {
            if steps > scene.nodes.len() {
                break;
            }
            steps += 1;
            if hidden.get(c).copied().unwrap_or(false) {
                if let Some(n) = scene.nodes.get_mut(i) {
                    n.mesh = None;
                    n.camera = None;
                }
                break;
            }
            cur = scene.nodes.get(c).and_then(|n| n.parent);
        }
    }
    if hidden.iter().any(|h| *h) {
        report.push(loss("hidden-nodes", "nodes hidden in the project are not written, with their meshes and cameras"));
    }
    // empty meshes cannot be written
    let empty: Vec<usize> = meshes.iter().enumerate().filter(|(_, m)| m.indices.len() < 3).map(|(i, _)| i).collect();
    if !empty.is_empty() {
        for n in scene.nodes.iter_mut() {
            if n.mesh.is_some_and(|m| empty.contains(&m)) {
                n.mesh = None;
            }
        }
        report.push(loss("empty-meshes", format!("{} mesh(es) without triangles are not written", empty.len())));
    }
    // what the reader never takes from any source
    report.push(loss("vertex-attributes", "normals, texture coordinates and vertex colours are not carried"));
    if scene.materials > 0 {
        report.push(loss("materials", format!("{} material(s) are not written", scene.materials)));
    }
    if scene.dependencies.iter().any(|d| !d.uri.to_ascii_lowercase().ends_with(".mtl") && !d.uri.to_ascii_lowercase().ends_with(".bin")) {
        report.push(loss("textures", "texture images are not copied or referenced"));
    }
    if !scene.animations.is_empty() {
        report.push(loss("animations", format!("{} animation clip(s) are not written", scene.animations.len())));
    }
    for u in &src.scene.unsupported {
        report.push(loss(&format!("source-{}", u.code), format!("not read from the source, so not written: {}", u.detail)));
    }
    let moving = scene.nodes.iter().any(|n| n.parent.is_some() || !is_identity(&n.matrix));
    match format {
        ExportFormat::Glb | ExportFormat::Gltf => {}
        ExportFormat::Obj | ExportFormat::Stl => {
            if moving {
                report.push(loss("hierarchy-flattened", "the format has no hierarchy: node transforms are applied to the vertices"));
            }
            if !scene.cameras.is_empty() {
                report.push(loss("cameras", format!("{} camera(s) are not written", scene.cameras.len())));
            }
            report.push(loss("units", "the format stores no unit and no axis convention; glTF metres, Y up, are assumed"));
        }
    }
    if format == ExportFormat::Stl {
        let used = scene.nodes.iter().filter(|n| n.mesh.is_some()).count();
        if used > 1 {
            report.push(loss("meshes-merged", format!("{used} meshes are merged into one; names are not stored")));
        }
    }
    ExportPlan { format, scene, meshes, loss: report }
}

// ---------------------------------------------------------------------------------------------
// glTF

fn pad(v: &mut Vec<u8>, with: u8) {
    while !v.len().is_multiple_of(4) {
        v.push(with);
    }
}

fn camera_json(c: &Camera) -> Value {
    match &c.projection {
        Projection::Perspective { yfov, aspect, znear, zfar } => {
            let mut p = Map::new();
            p.insert("yfov".into(), json!(yfov));
            p.insert("znear".into(), json!(znear));
            if let Some(a) = aspect {
                p.insert("aspectRatio".into(), json!(a));
            }
            if let Some(f) = zfar {
                p.insert("zfar".into(), json!(f));
            }
            json!({"name": c.name, "type": "perspective", "perspective": p})
        }
        Projection::Orthographic { xmag, ymag, znear, zfar } => {
            json!({"name": c.name, "type": "orthographic", "orthographic": {"xmag": xmag, "ymag": ymag, "znear": znear, "zfar": zfar}})
        }
    }
}

/// `(json, binary)` of a glTF; `bin_uri` names the buffer when it is a separate file.
fn gltf_parts(plan: &ExportPlan, bin_uri: Option<&str>) -> (Value, Vec<u8>) {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut gl_meshes = Vec::new();
    let mut mesh_map: Vec<Option<usize>> = vec![None; plan.scene.meshes.len()];
    for (i, g) in plan.meshes.iter().enumerate() {
        if g.indices.len() < 3 || g.positions.is_empty() {
            continue;
        }
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        let pos_at = bin.len();
        for p in &g.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
                bin.extend(p[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_at;
        let idx_at = bin.len();
        for i in &g.indices {
            bin.extend(i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_at;
        let (v0, a0) = (views.len(), accessors.len());
        views.push(json!({"buffer": 0, "byteOffset": pos_at, "byteLength": pos_len, "target": 34962}));
        views.push(json!({"buffer": 0, "byteOffset": idx_at, "byteLength": idx_len, "target": 34963}));
        accessors.push(json!({"bufferView": v0, "componentType": 5126, "count": g.positions.len(), "type": "VEC3", "min": lo, "max": hi}));
        accessors.push(json!({"bufferView": v0 + 1, "componentType": 5125, "count": g.indices.len(), "type": "SCALAR"}));
        mesh_map[i] = Some(gl_meshes.len());
        let name = plan.scene.meshes.get(i).map(|m| m.name.clone()).unwrap_or_default();
        gl_meshes.push(json!({"name": name, "primitives": [{"attributes": {"POSITION": a0}, "indices": a0 + 1, "mode": 4}]}));
    }
    let mut nodes = Vec::new();
    for (i, n) in plan.scene.nodes.iter().enumerate() {
        let mut o = Map::new();
        o.insert("name".into(), json!(n.name));
        let children: Vec<usize> = plan.scene.nodes.iter().enumerate().filter(|(_, c)| c.parent == Some(i)).map(|(k, _)| k).collect();
        if !children.is_empty() {
            o.insert("children".into(), json!(children));
        }
        if let Some(m) = n.mesh.and_then(|m| mesh_map.get(m).copied().flatten()) {
            o.insert("mesh".into(), json!(m));
        }
        if let Some(c) = n.camera.filter(|c| *c < plan.scene.cameras.len()) {
            o.insert("camera".into(), json!(c));
        }
        if !is_identity(&n.matrix) {
            o.insert("matrix".into(), json!(n.matrix));
        }
        nodes.push(Value::Object(o));
    }
    let roots: Vec<usize> = plan.scene.nodes.iter().enumerate().filter(|(_, n)| n.parent.is_none()).map(|(i, _)| i).collect();
    let mut asset = Map::new();
    asset.insert("version".into(), json!("2.0"));
    asset.insert("generator".into(), json!(format!("CFA4 {}", env!("CARGO_PKG_VERSION"))));
    if let Some(c) = &plan.scene.copyright {
        asset.insert("copyright".into(), json!(c));
    }
    let mut root = Map::new();
    root.insert("asset".into(), Value::Object(asset));
    root.insert("scene".into(), json!(0));
    root.insert("scenes".into(), json!([{"nodes": roots}]));
    root.insert("nodes".into(), Value::Array(nodes));
    if !plan.scene.cameras.is_empty() {
        root.insert("cameras".into(), Value::Array(plan.scene.cameras.iter().map(camera_json).collect()));
    }
    if !gl_meshes.is_empty() {
        root.insert("meshes".into(), Value::Array(gl_meshes));
        root.insert("accessors".into(), Value::Array(accessors));
        root.insert("bufferViews".into(), Value::Array(views));
        let mut buffer = Map::new();
        if let Some(u) = bin_uri {
            buffer.insert("uri".into(), json!(u));
        }
        buffer.insert("byteLength".into(), json!(bin.len()));
        root.insert("buffers".into(), json!([buffer]));
    }
    (Value::Object(root), bin)
}

fn glb_bytes(json: &Value, mut bin: Vec<u8>) -> Vec<u8> {
    let mut j = serde_json::to_vec(json).unwrap_or_default();
    pad(&mut j, b' ');
    pad(&mut bin, 0);
    let has_bin = !bin.is_empty();
    let total = 12 + 8 + j.len() + if has_bin { 8 + bin.len() } else { 0 };
    let mut out = Vec::with_capacity(total);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((j.len() as u32).to_le_bytes());
    out.extend(0x4E4F_534Au32.to_le_bytes());
    out.extend(j);
    if has_bin {
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E_4942u32.to_le_bytes());
        out.extend(bin);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// OBJ and STL

fn clean_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if t.is_empty() { "object".to_string() } else { t }
}

fn obj_bytes(plan: &ExportPlan) -> Vec<u8> {
    let mut s = format!("# CFA4 {}\n", env!("CARGO_PKG_VERSION"));
    let mut base = 1usize;
    for (i, n) in plan.scene.nodes.iter().enumerate() {
        let Some(g) = n.mesh.and_then(|m| plan.meshes.get(m)) else { continue };
        let w = world(&plan.scene.nodes, i);
        s.push_str(&format!("o {}\n", clean_name(&n.name)));
        for p in &g.positions {
            let q = apply(&w, *p);
            s.push_str(&format!("v {} {} {}\n", q[0], q[1], q[2]));
        }
        for t in g.indices.chunks_exact(3) {
            s.push_str(&format!("f {} {} {}\n", base + t[0] as usize, base + t[1] as usize, base + t[2] as usize));
        }
        base += g.positions.len();
    }
    s.into_bytes()
}

fn stl_bytes(plan: &ExportPlan) -> Vec<u8> {
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    for (i, n) in plan.scene.nodes.iter().enumerate() {
        let Some(g) = n.mesh.and_then(|m| plan.meshes.get(m)) else { continue };
        let w = world(&plan.scene.nodes, i);
        for t in g.indices.chunks_exact(3) {
            let v = |k: usize| g.positions.get(t[k] as usize).map(|p| apply(&w, *p)).unwrap_or([0.0; 3]);
            tris.push([v(0), v(1), v(2)]);
        }
    }
    let mut out = vec![0u8; 80];
    let head = format!("CFA4 {}", env!("CARGO_PKG_VERSION"));
    out[..head.len().min(80)].copy_from_slice(&head.as_bytes()[..head.len().min(80)]);
    out.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        let (a, b) = ([t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]], [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]]);
        let mut nrm = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
        if len > 0.0 && len.is_finite() {
            nrm = [nrm[0] / len, nrm[1] / len, nrm[2] / len];
        } else {
            nrm = [0.0; 3];
        }
        for c in nrm.iter().chain(t.iter().flatten()) {
            out.extend(c.to_le_bytes());
        }
        out.extend([0u8; 2]);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// writing

/// The files an export writes, as `(extension, bytes)`. `stem` names the `.bin` of a `.gltf`.
pub fn export_files(plan: &ExportPlan, stem: &str) -> Vec<(&'static str, Vec<u8>)> {
    match plan.format {
        ExportFormat::Glb => {
            let (j, bin) = gltf_parts(plan, None);
            vec![("glb", glb_bytes(&j, bin))]
        }
        ExportFormat::Gltf => {
            let (j, bin) = gltf_parts(plan, Some(&format!("{stem}.bin")));
            let mut text = serde_json::to_vec_pretty(&j).unwrap_or_default();
            text.push(b'\n');
            let mut v = vec![("gltf", text)];
            if !bin.is_empty() {
                v.push(("bin", bin));
            }
            v
        }
        ExportFormat::Obj => vec![("obj", obj_bytes(plan))],
        ExportFormat::Stl => vec![("stl", stl_bytes(plan))],
    }
}

fn io_err(path: &Path, e: &std::io::Error) -> Error {
    Error::Io { path: path.display().to_string(), msg: e.to_string() }
}

/// A file name without a folder part.
fn plain_stem(stem: &str) -> bool {
    !stem.is_empty() && stem.len() <= 200 && !stem.starts_with('.') && !stem.contains(['/', '\\', ':', '\0']) && !stem.contains("..")
}

/// Write the export into `dir` as `<stem>.<ext>`. Nothing is overwritten unless `overwrite`; each
/// file is written to a temporary name and renamed, and on an error nothing half-written is left.
/// Returns the written paths.
pub fn write_export(plan: &ExportPlan, dir: &Path, stem: &str, overwrite: bool) -> Result<Vec<PathBuf>, Error> {
    if !plain_stem(stem) {
        return Err(Error::Invalid { format: Format::Glb, msg: format!("{stem:?} is not a plain file name") });
    }
    if !dir.is_dir() {
        return Err(Error::Io { path: dir.display().to_string(), msg: "the output folder does not exist".into() });
    }
    let files = export_files(plan, stem);
    let targets: Vec<PathBuf> = files.iter().map(|(ext, _)| dir.join(format!("{stem}.{ext}"))).collect();
    if !overwrite && let Some(t) = targets.iter().find(|t| t.exists()) {
        return Err(Error::Io { path: t.display().to_string(), msg: "the file exists".into() });
    }
    let temps: Vec<PathBuf> =
        targets.iter().map(|t| t.with_extension(format!("{}.cfa4tmp", t.extension().and_then(|e| e.to_str()).unwrap_or("out")))).collect();
    let cleanup = |temps: &[PathBuf]| temps.iter().for_each(|t| drop(std::fs::remove_file(t)));
    for ((_, bytes), tmp) in files.iter().zip(&temps) {
        if let Err(e) = std::fs::write(tmp, bytes) {
            cleanup(&temps);
            return Err(io_err(tmp, &e));
        }
    }
    for (tmp, target) in temps.iter().zip(&targets) {
        if let Err(e) = std::fs::rename(tmp, target) {
            cleanup(&temps);
            return Err(io_err(target, &e));
        }
    }
    Ok(targets)
}
