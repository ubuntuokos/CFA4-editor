//! Technical validation of a 3D character asset (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-1).
//!
//! The rules check that the file holds together: skeleton, skin, animation data. They say nothing
//! about anatomy: extra limbs, several heads or asymmetry are not findings. Each rule has its own
//! status, there is no total score, and the same input gives the same [`Report`].

use crate::gltf::{arr, glb_chunks, idx, load_buffers, name_of};
use crate::rig::{Path as AnimPath, Rig};
use crate::{Error, Format, IMPORTER_VERSION, Limits, Scene3d, deps, gltf, invalid};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// Version of the rule set; part of every report.
pub const RULESET_VERSION: u32 = 1;
/// Findings listed per rule; the rest is only counted.
const MAX_FINDINGS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Pass,
    Warning,
    Fail,
    /// The data the rule needs is absent or not readable. Never counts as a pass.
    NotVerifiable,
    /// The validator itself failed; says nothing about the asset.
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub element: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleResult {
    pub id: String,
    pub status: Status,
    pub findings: Vec<Finding>,
    /// Findings beyond the listed ones.
    pub omitted: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: String,
    pub asset_sha256: String,
    /// `(uri, sha256)` of the files the asset needs.
    pub dependencies: Vec<(String, Option<String>)>,
    pub importer_version: u32,
    pub ruleset_version: u32,
    pub profile: String,
    /// Humanoid profile only: the bone roles and the facing the rules used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<(String, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<[f64; 3]>,
    /// Humanoid profile only: allowed left/right length share and the straight-joint angle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thresholds: Option<(f64, f64)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub rules: Vec<RuleResult>,
}

/// One joint of the skeleton, for display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Joint {
    pub node: usize,
    pub name: String,
    /// Nearest ancestor that is a joint too.
    pub parent: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Validation {
    pub report: Report,
    pub joints: Vec<Joint>,
    /// Names of all nodes, by node index, for assigning roles.
    pub nodes: Vec<String>,
}

const RULES: [&str; 12] = [
    "asset.data",
    "skeleton.hierarchy",
    "skeleton.single-root",
    "skeleton.bind-matrix",
    "skeleton.joint-names",
    "skin.joint-index",
    "skin.weight-sum",
    "skin.unweighted-vertex",
    "animation.target",
    "animation.time",
    "values.finite",
    "values.quaternion",
];

/// Collects the findings of one rule.
#[derive(Default)]
pub(crate) struct Found {
    pub list: Vec<Finding>,
    pub omitted: u64,
}

impl Found {
    pub(crate) fn add(&mut self, element: impl Into<String>, reason: impl Into<String>) {
        if self.list.len() < MAX_FINDINGS {
            self.list.push(Finding { element: element.into(), reason: reason.into() });
        } else {
            self.omitted = self.omitted.saturating_add(1);
        }
    }
}

pub(crate) struct Hierarchy {
    pub parent: Vec<Option<usize>>,
    /// Root of each node's tree; `None` inside a cycle.
    root: Vec<Option<usize>>,
    names: Vec<String>,
    /// Nodes that belong to a scene; `None` when the file lists no scene.
    in_scene: Option<Vec<bool>>,
    pub faults: Vec<(String, String)>,
}

impl Hierarchy {
    fn name(&self, n: usize) -> String {
        self.names.get(n).cloned().unwrap_or_else(|| format!("Node {n}"))
    }
}

/// Parent links, read leniently: a cycle or a second parent is noted, not fatal. Linear time.
pub(crate) fn hierarchy(root: &Value) -> Hierarchy {
    let nodes = arr(root, "nodes");
    let n = nodes.len();
    let names: Vec<String> = nodes.iter().enumerate().map(|(i, v)| name_of(v, "Node", i)).collect();
    let mut faults = Vec::new();
    let mut parent = vec![None; n];
    let mut children = vec![Vec::new(); n];
    for (i, v) in nodes.iter().enumerate() {
        for c in arr(v, "children") {
            let Some(c) = c.as_u64().and_then(|x| usize::try_from(x).ok()).filter(|&c| c < n) else {
                faults.push((names.get(i).cloned().unwrap_or_default(), "a child index is invalid".to_string()));
                continue;
            };
            match parent.get_mut(c) {
                Some(slot @ None) if c != i => {
                    *slot = Some(i);
                    if let Some(list) = children.get_mut(i) {
                        list.push(c);
                    }
                }
                _ => faults.push((names.get(c).cloned().unwrap_or_default(), "the node has two parents or is its own child".to_string())),
            }
        }
    }
    // walk down from the roots; what is not reached lies in a cycle
    let mut tree_root: Vec<Option<usize>> = vec![None; n];
    let mut stack: Vec<(usize, usize)> = (0..n).filter(|&i| parent.get(i) == Some(&None)).map(|i| (i, i)).collect();
    while let Some((node, top)) = stack.pop() {
        if let Some(slot) = tree_root.get_mut(node) {
            *slot = Some(top);
        }
        stack.extend(children.get(node).into_iter().flatten().map(|&c| (c, top)));
    }
    for (i, r) in tree_root.iter().enumerate() {
        if r.is_none() {
            faults.push((names.get(i).cloned().unwrap_or_default(), "the node is part of or below a cycle".to_string()));
        }
    }
    let scenes = arr(root, "scenes");
    let in_scene = (!scenes.is_empty()).then(|| {
        let mut seen = vec![false; n];
        let mut stack: Vec<usize> = scenes.iter().flat_map(|s| arr(s, "nodes")).filter_map(|x| x.as_u64().and_then(|x| usize::try_from(x).ok())).collect();
        while let Some(node) = stack.pop() {
            if let Some(slot) = seen.get_mut(node)
                && !*slot
            {
                *slot = true;
                stack.extend(children.get(node).into_iter().flatten().copied());
            }
        }
        seen
    });
    Hierarchy { parent, root: tree_root, names, in_scene, faults }
}

/// Determinant of the upper-left 3×3 of a column-major 4×4.
fn det3(m: &[f64; 16]) -> f64 {
    let [a, d, g, _, b, e, h, _, c, f, i, ..] = *m;
    a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
}

/// What a rule found, or `None` when the asset has nothing the rule can check.
fn run_rule(id: &str, root: &Value, h: &Hierarchy, rig: &Rig, out: &mut Found) -> Option<()> {
    let has_skin = !rig.skins.is_empty();
    let has_animation = !arr(root, "animations").is_empty();
    match id {
        "asset.data" => {
            for (e, r) in &rig.broken {
                out.add(e, r);
            }
        }
        "skeleton.hierarchy" => {
            for (e, r) in &h.faults {
                out.add(e, r);
            }
            for s in &rig.skins {
                for (k, j) in s.joints.iter().enumerate() {
                    match j {
                        None => out.add(format!("{}, joint {k}", s.name), "the joint names no existing node"),
                        Some(j) if h.in_scene.as_ref().is_some_and(|v| v.get(*j) == Some(&false)) => out.add(h.name(*j), "the joint is not part of any scene"),
                        Some(_) => {}
                    }
                }
            }
            if !has_skin && h.faults.is_empty() {
                return None;
            }
        }
        "skeleton.single-root" => {
            for s in &rig.skins {
                let mut roots = std::collections::BTreeSet::new();
                for j in s.joints.iter().flatten() {
                    roots.insert(h.root.get(*j).copied().flatten()?);
                }
                if roots.len() != 1 {
                    out.add(&s.name, format!("the joints have {} separate roots, one is needed", roots.len()));
                }
            }
            return has_skin.then_some(());
        }
        "skeleton.bind-matrix" => {
            for s in &rig.skins {
                let Some(m) = &s.inverse_bind else { continue };
                if m.len() < s.joints.len() {
                    out.add(&s.name, "there are fewer inverse bind matrices than joints");
                }
                for (k, m) in m.iter().take(s.joints.len()).enumerate() {
                    let joint = s.joints.get(k).copied().flatten().map_or_else(|| format!("{}, joint {k}", s.name), |j| h.name(j));
                    if m.iter().any(|x| !x.is_finite()) {
                        out.add(joint, "the inverse bind matrix has a non-finite value");
                    } else if det3(m).abs() < 1e-18 {
                        out.add(joint, "the inverse bind matrix cannot be inverted");
                    }
                }
            }
            return has_skin.then_some(());
        }
        "skeleton.joint-names" => {
            for s in &rig.skins {
                let mut seen = std::collections::BTreeSet::new();
                let mut nodes = std::collections::BTreeSet::new();
                for &j in s.joints.iter().flatten() {
                    if !nodes.insert(j) {
                        out.add(h.name(j), format!("listed twice in {}", s.name));
                    } else if !seen.insert(h.name(j)) {
                        out.add(h.name(j), format!("two joints of {} share this name", s.name));
                    }
                }
            }
            return has_skin.then_some(());
        }
        "skin.joint-index" | "skin.weight-sum" | "skin.unweighted-vertex" => {
            for p in &rig.primitives {
                let joints = rig.skins.get(p.skin).map_or(0, |s| s.joints.len());
                if p.weights.is_empty() {
                    if id == "skin.unweighted-vertex" && p.vertices > 0 {
                        out.add(&p.mesh, format!("skinned, but none of its {} vertices has weights", p.vertices));
                    }
                    continue;
                }
                for (v, (j, w)) in p.joints.iter().zip(&p.weights).enumerate() {
                    let sum: f64 = w.iter().sum();
                    let element = || format!("{}, vertex {v}", p.mesh);
                    match id {
                        "skin.joint-index" => {
                            if j.iter().zip(w).any(|(&j, &w)| w > 0.0 && j as usize >= joints) {
                                out.add(element(), format!("a weight points past the {joints} joints of the skin"));
                            }
                        }
                        "skin.weight-sum" => {
                            if w.iter().any(|&x| x < 0.0) {
                                out.add(element(), "a weight is negative");
                            } else if sum > 0.0 && (sum - 1.0).abs() > 0.01 {
                                out.add(element(), format!("the weights add up to {sum:.3}, not 1"));
                            }
                        }
                        _ => {
                            if sum == 0.0 {
                                out.add(element(), "the vertex has no weight");
                            }
                        }
                    }
                }
            }
            return (!rig.primitives.is_empty()).then_some(());
        }
        "animation.target" => {
            for c in &rig.channels {
                if c.node.is_none() || c.path.is_none() {
                    out.add(format!("{}, channel {}", c.animation, c.index), "the channel targets something that does not exist");
                }
            }
            return has_animation.then_some(());
        }
        "animation.time" => {
            for c in &rig.channels {
                let element = || format!("{}, channel {}", c.animation, c.index);
                if c.times.first().is_some_and(|&t| t < 0.0) {
                    out.add(element(), "a key time is negative");
                }
                if c.times.windows(2).any(|w| matches!(w, [a, b] if b <= a)) {
                    out.add(element(), "key times do not strictly increase");
                }
            }
            return has_animation.then_some(());
        }
        "values.finite" => {
            for p in &rig.primitives {
                if p.weights.iter().flatten().any(|x| !x.is_finite()) {
                    out.add(&p.mesh, "a vertex weight is not finite");
                }
            }
            for c in &rig.channels {
                if c.times.iter().chain(&c.values).any(|x| !x.is_finite()) {
                    out.add(format!("{}, channel {}", c.animation, c.index), "a key time or value is not finite");
                }
            }
            for e in &rig.morph_non_finite {
                out.add(e, "a morph value is not finite");
            }
        }
        "values.quaternion" => {
            let off = |q: &[f64]| (q.iter().map(|x| x * x).sum::<f64>().sqrt() - 1.0).abs() > 0.01;
            let mut checked = false;
            for (i, n) in arr(root, "nodes").iter().enumerate() {
                let q: Vec<f64> = arr(n, "rotation").iter().filter_map(Value::as_f64).collect();
                if !q.is_empty() {
                    checked = true;
                    if q.len() != 4 || off(&q) {
                        out.add(h.name(i), "the node rotation is not a unit quaternion");
                    }
                }
            }
            for c in rig.channels.iter().filter(|c| c.path == Some(AnimPath::Rotation)) {
                checked = true;
                // a cubic spline key is in-tangent, value, out-tangent
                let (skip, step) = if c.cubic { (1, 3) } else { (0, 1) };
                if c.values.chunks_exact(4).skip(skip).step_by(step).any(off) {
                    out.add(format!("{}, channel {}", c.animation, c.index), "a rotation key is not a unit quaternion");
                }
            }
            return checked.then_some(());
        }
        _ => return None,
    }
    Some(())
}

fn outcome(id: &str, root: &Value, h: &Hierarchy, rig: &Rig) -> RuleResult {
    let mut found = Found { list: Vec::new(), omitted: 0 };
    let ran = catch_unwind(AssertUnwindSafe(|| run_rule(id, root, h, rig, &mut found)));
    let mut status = match ran {
        Err(_) => Status::Error,
        Ok(_) if !found.list.is_empty() => {
            if matches!(id, "skeleton.joint-names" | "values.quaternion") {
                Status::Warning
            } else {
                Status::Fail
            }
        }
        Ok(None) => Status::NotVerifiable,
        Ok(Some(())) => Status::Pass,
    };
    // data that could not be read may hide what the rule looks for
    if status == Status::Pass && !(rig.unread.is_empty() && rig.broken.is_empty()) {
        status = Status::NotVerifiable;
    }
    if id == "asset.data" && found.list.is_empty() {
        for (e, r) in &rig.unread {
            found.add(e, r);
        }
    }
    RuleResult { id: id.to_string(), status, findings: found.list, omitted: found.omitted }
}

fn all_not_verifiable(reason: &str) -> Vec<RuleResult> {
    RULES
        .iter()
        .map(|&id| RuleResult {
            id: id.to_string(),
            status: Status::NotVerifiable,
            findings: if id == "asset.data" { vec![Finding { element: "file".into(), reason: reason.into() }] } else { Vec::new() },
            omitted: 0,
        })
        .collect()
}

fn joints_of(h: &Hierarchy, rig: &Rig) -> Vec<Joint> {
    let set: std::collections::BTreeSet<usize> = rig.skins.iter().flat_map(|s| s.joints.iter().flatten().copied()).collect();
    set.iter()
        .map(|&node| {
            let mut parent = h.parent.get(node).copied().flatten();
            // bounded: a cycle must not loop
            for _ in 0..h.parent.len() {
                match parent {
                    Some(p) if !set.contains(&p) => parent = h.parent.get(p).copied().flatten(),
                    _ => break,
                }
            }
            Joint { node, name: h.name(node), parent: parent.filter(|p| *p != node && set.contains(p)) }
        })
        .collect()
}

/// Validates the asset at `path` with the technical rules. The file is only read.
///
/// # Errors
/// An unsupported extension, a file that cannot be read or is not glTF at all, or a limit passed.
pub fn validate_file(path: &Path, limits: &Limits) -> Result<Validation, Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let format = Format::from_extension(ext).ok_or_else(|| Error::UnsupportedType(ext.to_string()))?;
    let io = |e: std::io::Error| Error::Io { path: path.display().to_string(), msg: e.to_string() };
    if std::fs::metadata(path).map_err(io)?.len() > limits.max_bytes {
        return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
    }
    let bytes = std::fs::read(path).map_err(io)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut report = Report {
        schema: "cfa4.scene3d.validation/1".into(),
        asset_sha256: deps::sha256_hex(&bytes),
        dependencies: Vec::new(),
        importer_version: IMPORTER_VERSION,
        ruleset_version: RULESET_VERSION,
        profile: "technical".into(),
        roles: Vec::new(),
        forward: None,
        thresholds: None,
        note: String::new(),
        rules: Vec::new(),
    };
    if !matches!(format, Format::Gltf | Format::Glb) {
        report.rules = all_not_verifiable("this format carries no skeleton that CFA4 reads");
        return Ok(Validation { report, joints: Vec::new(), nodes: Vec::new() });
    }
    let (json, bin) = if format == Format::Glb { glb_chunks(&bytes)? } else { (bytes.as_slice(), None) };
    let root: Value = serde_json::from_slice(json).map_err(|e| invalid(format, e.to_string()))?;
    let version = root.get("asset").and_then(|a| a.get("version")).and_then(Value::as_str).unwrap_or("");
    if !version.starts_with("2.") {
        return Err(invalid(format, format!("asset.version is {version:?}, expected 2.x")));
    }
    for key in ["nodes", "meshes", "accessors", "scenes"] {
        gltf::check_count("item count", arr(&root, key).len(), limits)?;
    }
    let mut scene = Scene3d::new(format);
    for d in arr(&root, "buffers").iter().chain(arr(&root, "images")) {
        if let Some(uri) = d.get("uri").and_then(Value::as_str).filter(|u| !u.starts_with("data:"))
            && scene.dependencies.len() < limits.max_items
        {
            scene.dependencies.push(crate::Dependency { uri: uri.to_string(), sha256: None, missing: false });
        }
    }
    deps::resolve_dependencies(&mut scene, dir, limits);
    report.dependencies = scene.dependencies.into_iter().map(|d| (d.uri, d.sha256)).collect();
    let h = hierarchy(&root);
    let rig = match load_buffers(&root, bin, Some(dir), limits, format) {
        Ok(buffers) => crate::rig::read(&root, &buffers, limits, format)?,
        Err(e @ Error::TooLarge { .. }) => return Err(e),
        Err(e) => {
            let mut rig = crate::rig::read(&root, &[], limits, format)?;
            rig.broken = vec![("buffers".into(), e.to_string())];
            rig
        }
    };
    report.rules = RULES.iter().map(|&id| outcome(id, &root, &h, &rig)).collect();
    // `idx` of a skin that does not exist would silently skip the mesh
    let skins = arr(&root, "skins").len();
    if arr(&root, "nodes").iter().any(|n| idx(n, "skin").is_some_and(|s| s >= skins))
        && let Some(r) = report.rules.iter_mut().find(|r| r.id == "asset.data")
    {
        r.status = Status::Fail;
        r.findings.push(Finding { element: "nodes".into(), reason: "a node names a skin that does not exist".into() });
    }
    let joints = joints_of(&h, &rig);
    let nodes = arr(&root, "nodes").iter().enumerate().map(|(i, v)| name_of(v, "Node", i)).collect();
    Ok(Validation { report, joints, nodes })
}
