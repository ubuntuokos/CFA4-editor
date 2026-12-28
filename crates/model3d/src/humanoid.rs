//! The optional humanoid profile (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-3): a technical animation
//! check, not a medical or biomechanical one. Every finding is a warning.
//!
//! Bone roles come from the VRM 1.0 `VRMC_vrm.humanoid` mapping of the file or from the caller's
//! own assignment, which wins. Node names are never guessed. Without a role the rules that need it
//! are NOT_VERIFIABLE.

use crate::gltf::{arr, glb_chunks, idx};
use crate::validate::Found;
use crate::{Error, Format, Limits, PoseAsset, RuleResult, Status, Validation, validate_file};
use cfa4_time::Tick;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// VRM 1.0 bone names the profile uses; all of them are required for a full check.
pub const HUMANOID_BONES: [&str; 15] = [
    "hips",
    "spine",
    "head",
    "leftUpperArm",
    "leftLowerArm",
    "leftHand",
    "rightUpperArm",
    "rightLowerArm",
    "rightHand",
    "leftUpperLeg",
    "leftLowerLeg",
    "leftFoot",
    "rightUpperLeg",
    "rightLowerLeg",
    "rightFoot",
];

/// Most animation key times looked at.
const MAX_SAMPLES: usize = 10_000;
/// Printed with every humanoid report.
pub const HUMANOID_NOTE: &str = "technical animation check, not a medical or biomechanical assessment";
/// Below this the bend points sideways and its direction cannot be judged.
const CLEAR: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Humanoid {
    /// Role name to node index, set by the user.
    pub roles: BTreeMap<String, usize>,
    /// Where the character faces in the rest pose.
    pub forward: [f64; 3],
    /// Share by which the two sides' segment lengths may differ.
    pub symmetry: f64,
    /// A joint bent less than this counts as straight for the direction rules.
    pub bent_degrees: f64,
}

impl Default for Humanoid {
    /// glTF assets face +Z.
    fn default() -> Self {
        Self { roles: BTreeMap::new(), forward: [0.0, 0.0, 1.0], symmetry: 0.05, bent_degrees: 10.0 }
    }
}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: V) -> Option<V> {
    let len = dot(a, a).sqrt();
    (len > 1e-9).then(|| a.map(|x| x / len))
}

fn origin(m: &[f64; 16]) -> V {
    [m[12], m[13], m[14]]
}

/// The three axes of a world matrix without their scale.
fn axes(m: &[f64; 16]) -> Option<[V; 3]> {
    Some([unit([m[0], m[1], m[2]])?, unit([m[4], m[5], m[6]])?, unit([m[8], m[9], m[10]])?])
}

/// The bend of a two-segment limb: angle in degrees and the unit direction the middle joint sticks
/// out to.
fn bend(top: V, middle: V, end: V) -> Option<(f64, V)> {
    let a = unit(sub(middle, top))?;
    let b = unit(sub(end, middle))?;
    let angle = dot(a, b).clamp(-1.0, 1.0).acos().to_degrees();
    let line = unit(sub(end, top))?;
    let m = sub(middle, top);
    let along = dot(m, line);
    let out = unit([m[0] - line[0] * along, m[1] - line[1] * along, m[2] - line[2] * along])?;
    Some((angle, out))
}

struct Limb {
    names: [&'static str; 3],
    /// +1: the middle joint sticks out forwards (knee); -1: backwards (elbow).
    side: f64,
}

const KNEES: [Limb; 2] =
    [Limb { names: ["leftUpperLeg", "leftLowerLeg", "leftFoot"], side: 1.0 }, Limb { names: ["rightUpperLeg", "rightLowerLeg", "rightFoot"], side: 1.0 }];
const ELBOWS: [Limb; 2] =
    [Limb { names: ["leftUpperArm", "leftLowerArm", "leftHand"], side: -1.0 }, Limb { names: ["rightUpperArm", "rightLowerArm", "rightHand"], side: -1.0 }];

fn vrm_roles(path: &Path, limits: &Limits) -> Result<BTreeMap<String, usize>, Error> {
    let format = path.extension().and_then(|e| e.to_str()).and_then(Format::from_extension);
    if !matches!(format, Some(Format::Gltf | Format::Glb)) || std::fs::metadata(path).is_ok_and(|m| m.len() > limits.max_bytes) {
        return Ok(BTreeMap::new());
    }
    let bytes = std::fs::read(path).map_err(|e| Error::Io { path: path.display().to_string(), msg: e.to_string() })?;
    let json = if format == Some(Format::Glb) { glb_chunks(&bytes)?.0 } else { bytes.as_slice() };
    let Ok(root) = serde_json::from_slice::<Value>(json) else { return Ok(BTreeMap::new()) };
    let bones = root.pointer("/extensions/VRMC_vrm/humanoid/humanBones");
    let nodes = arr(&root, "nodes").len();
    Ok(HUMANOID_BONES
        .iter()
        .filter_map(|&name| {
            let node = idx(bones?.get(name)?, "node").filter(|&n| n < nodes)?;
            Some((name.to_string(), node))
        })
        .collect())
}

/// What one rule found; `None` when nothing could be judged.
type Ran = (Found, Option<()>);

fn required(roles: &BTreeMap<String, usize>) -> Ran {
    let mut found = Found::default();
    if roles.is_empty() {
        return (found, None);
    }
    for name in HUMANOID_BONES {
        if !roles.contains_key(name) {
            found.add(name, "no bone has this role");
        }
    }
    (found, Some(()))
}

fn symmetry(roles: &BTreeMap<String, usize>, rest: Option<&[[f64; 16]]>, allowed: f64) -> Ran {
    let mut found = Found::default();
    let mut compared = 0;
    for limb in ["UpperArm", "UpperLeg"] {
        let chain = if limb == "UpperArm" { ["UpperArm", "LowerArm", "Hand"] } else { ["UpperLeg", "LowerLeg", "Foot"] };
        for pair in chain.windows(2) {
            let length = |side: &str| -> Option<f64> {
                let at = |bone: &str| Some(origin(rest?.get(*roles.get(&format!("{side}{bone}"))?)?));
                let d = sub(at(pair.first()?)?, at(pair.get(1)?)?);
                Some(dot(d, d).sqrt())
            };
            let (Some(l), Some(r)) = (length("left"), length("right")) else { continue };
            compared += 1;
            let longer = l.max(r);
            if longer > 0.0 && (l - r).abs() / longer > allowed {
                let name = pair.first().copied().unwrap_or("");
                found.add(name, format!("left is {l:.4} long, right {r:.4}"));
            }
        }
    }
    (found, (compared == 4).then_some(()))
}

fn direction(limbs: &[Limb], humanoid: &Humanoid, roles: &BTreeMap<String, usize>, asset: Option<&PoseAsset>) -> Ran {
    let mut found = Found::default();
    let judged = (|| {
        let asset = asset?;
        let forward = unit(humanoid.forward)?;
        let rest = asset.nodes_at(None, Tick::ZERO).ok()?.0;
        // per limb: its nodes and the natural bend direction in the upper bone's own axes
        let mut set = Vec::new();
        for limb in limbs {
            let [a, b, c] = limb.names.map(|n| roles.get(n).copied());
            let (a, b, c) = (a?, b?, c?);
            let frame = axes(rest.get(a)?)?;
            let natural = forward.map(|x| x * limb.side);
            set.push((limb, [a, b, c], frame.map(|axis| dot(axis, natural))));
        }
        let mut samples = 0usize;
        let mut unclear = false;
        for animation in 0..asset.animation_count() {
            for tick in asset.key_times(animation) {
                samples += 1;
                if samples > MAX_SAMPLES {
                    return None;
                }
                let world = asset.nodes_at(Some(animation), tick).ok()?.0;
                for (limb, [a, b, c], local) in &set {
                    let at = |n: usize| world.get(n).map(origin);
                    let Some((angle, out)) = bend(at(*a)?, at(*b)?, at(*c)?) else { continue };
                    if angle <= humanoid.bent_degrees {
                        continue;
                    }
                    let frame = axes(world.get(*a)?)?;
                    let mut natural = [0.0; 3];
                    for (axis, l) in frame.iter().zip(local) {
                        for (slot, x) in natural.iter_mut().zip(axis) {
                            *slot += x * l;
                        }
                    }
                    let agreement = dot(out, natural);
                    if agreement < -CLEAR {
                        found.add(
                            limb.names.get(1).copied().unwrap_or(""),
                            format!("bends the wrong way by {angle:.0}° in animation {animation} at {:.3} s", tick.seconds()),
                        );
                    } else if agreement < CLEAR {
                        unclear = true;
                    }
                }
            }
        }
        (samples > 0 && !unclear).then_some(())
    })();
    (found, judged)
}

fn result(id: &str, (found, ran): Ran) -> RuleResult {
    // a finding stands even when other parts could not be judged
    let status = match ran {
        _ if !found.list.is_empty() => Status::Warning,
        Some(()) => Status::Pass,
        None => Status::NotVerifiable,
    };
    RuleResult { id: id.to_string(), status, findings: found.list, omitted: found.omitted }
}

/// The technical rules plus the humanoid ones.
///
/// # Errors
/// As [`validate_file`].
pub fn validate_humanoid(path: &Path, limits: &Limits, humanoid: &Humanoid) -> Result<Validation, Error> {
    let mut out = validate_file(path, limits)?;
    let mut roles = vrm_roles(path, limits)?;
    roles.extend(humanoid.roles.iter().filter(|(k, _)| HUMANOID_BONES.contains(&k.as_str())).map(|(k, v)| (k.clone(), *v)));
    // an asset that cannot be posed leaves the geometric rules not verifiable
    let asset = PoseAsset::load(path, limits).ok();
    let rest = asset.as_ref().and_then(|a| a.nodes_at(None, Tick::ZERO).ok()).map(|s| s.0);
    out.report.profile = "humanoid".into();
    out.report.rules.extend([
        result("humanoid.required-bones", required(&roles)),
        result("humanoid.segment-symmetry", symmetry(&roles, rest.as_deref(), humanoid.symmetry)),
        result("humanoid.knee-direction", direction(&KNEES, humanoid, &roles, asset.as_ref())),
        result("humanoid.elbow-direction", direction(&ELBOWS, humanoid, &roles, asset.as_ref())),
    ]);
    out.report.roles = roles.into_iter().collect();
    out.report.forward = Some(humanoid.forward);
    out.report.thresholds = Some((humanoid.symmetry, humanoid.bent_degrees));
    out.report.note = HUMANOID_NOTE.into();
    Ok(out)
}
