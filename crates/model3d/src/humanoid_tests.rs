//! AN-3 acceptance E-6, E-7: reversed knee or elbow warns, a correct one passes, no roles is
//! not verifiable.

use crate::validate_tests::{b64, file};
use crate::{HUMANOID_BONES, Humanoid, Limits, Status, Validation, validate_humanoid};
use serde_json::{Value, json};

/// A stick figure facing +Z with legs down and arms out. One animation bends one middle joint by
/// 45°: `node` turns by `quat`.
fn figure(node: usize, quat: [f32; 4], shin: f64) -> Value {
    let mut buf = Vec::new();
    for t in [0.0f32, 1.0] {
        buf.extend(t.to_le_bytes());
    }
    for q in [[0.0, 0.0, 0.0, 1.0], quat] {
        for x in q {
            buf.extend(x.to_le_bytes());
        }
    }
    let n = |name: &str, t: [f64; 3], children: &[usize]| json!({"name": name, "translation": t, "children": children});
    json!({
        "asset": {"version": "2.0"},
        "nodes": [
            n("hips", [0.0, 1.0, 0.0], &[1, 3, 6, 9, 12]),
            n("spine", [0.0, 0.3, 0.0], &[2]),
            n("head", [0.0, 0.4, 0.0], &[]),
            n("leftUpperArm", [0.2, 0.5, 0.0], &[4]),
            n("leftLowerArm", [0.3, 0.0, 0.0], &[5]),
            n("leftHand", [0.3, 0.0, 0.0], &[]),
            n("rightUpperArm", [-0.2, 0.5, 0.0], &[7]),
            n("rightLowerArm", [-0.3, 0.0, 0.0], &[8]),
            n("rightHand", [-0.3, 0.0, 0.0], &[]),
            n("leftUpperLeg", [0.1, 0.0, 0.0], &[10]),
            n("leftLowerLeg", [0.0, -0.5, 0.0], &[11]),
            n("leftFoot", [0.0, -0.5, 0.0], &[]),
            n("rightUpperLeg", [-0.1, 0.0, 0.0], &[13]),
            n("rightLowerLeg", [0.0, -shin, 0.0], &[14]),
            n("rightFoot", [0.0, -0.5, 0.0], &[]),
        ],
        "animations": [{"samplers": [{"input": 0, "output": 1}], "channels": [{"sampler": 0, "target": {"node": node, "path": "rotation"}}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "type": "SCALAR", "count": 2},
            {"bufferView": 1, "componentType": 5126, "type": "VEC4", "count": 2},
        ],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 8}, {"buffer": 0, "byteOffset": 8, "byteLength": 32}],
        "buffers": [{"byteLength": 40, "uri": format!("data:application/octet-stream;base64,{}", b64(&buf))}],
    })
}

/// 45° about X or Y.
fn about(axis: usize, sign: f32) -> [f32; 4] {
    let half = std::f32::consts::FRAC_PI_8;
    let mut q = [0.0, 0.0, 0.0, half.cos()];
    q[axis] = sign * half.sin();
    q
}

fn roles() -> Humanoid {
    let roles = HUMANOID_BONES.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect();
    Humanoid { roles, ..Humanoid::default() }
}

fn run(v: &Value, h: &Humanoid) -> Validation {
    let (_d, p) = file("a.gltf", v.to_string().as_bytes());
    validate_humanoid(&p, &Limits::default(), h).unwrap()
}

fn status(v: &Validation, id: &str) -> Status {
    v.report.rules.iter().find(|r| r.id == id).unwrap().status
}

#[test]
fn a_natural_bend_passes_and_a_reversed_one_warns() {
    // the shin swings back (+X rotation); the forearm swings forward (left: -Y, right: +Y)
    for (node, natural, rule) in
        [(10, about(0, 1.0), "humanoid.knee-direction"), (4, about(1, -1.0), "humanoid.elbow-direction"), (7, about(1, 1.0), "humanoid.elbow-direction")]
    {
        let good = run(&figure(node, natural, 0.5), &roles());
        assert_eq!(status(&good, rule), Status::Pass, "{node}: {:?}", good.report.rules);
        let reversed = [-natural[0], -natural[1], -natural[2], natural[3]];
        let bad = run(&figure(node, reversed, 0.5), &roles());
        assert_eq!(status(&bad, rule), Status::Warning, "{node}: {:?}", bad.report.rules);
    }
}

#[test]
fn facing_the_other_way_turns_the_verdict() {
    let mut h = roles();
    h.forward = [0.0, 0.0, -1.0];
    assert_eq!(status(&run(&figure(10, about(0, 1.0), 0.5), &h), "humanoid.knee-direction"), Status::Warning);
}

#[test]
fn asymmetry_and_missing_bones_warn_and_no_roles_is_not_verifiable() {
    let v = figure(10, about(0, 1.0), 0.6);
    assert_eq!(status(&run(&v, &roles()), "humanoid.segment-symmetry"), Status::Warning);
    let mut partial = roles();
    partial.roles.remove("head");
    partial.roles.remove("leftFoot");
    let r = run(&v, &partial);
    assert_eq!(status(&r, "humanoid.required-bones"), Status::Warning);
    assert_eq!(status(&r, "humanoid.knee-direction"), Status::NotVerifiable);
    // names are never guessed
    let r = run(&v, &Humanoid::default());
    for rule in r.report.rules.iter().filter(|x| x.id.starts_with("humanoid.")) {
        assert_eq!(rule.status, Status::NotVerifiable, "{rule:?}");
    }
}

#[test]
fn the_vrm_mapping_of_the_file_is_used_and_the_user_wins() {
    let mut v = figure(10, about(0, 1.0), 0.5);
    let bones: serde_json::Map<String, Value> = HUMANOID_BONES.iter().enumerate().map(|(i, n)| (n.to_string(), json!({"node": i}))).collect();
    v["extensions"] = json!({"VRMC_vrm": {"humanoid": {"humanBones": bones}}});
    let r = run(&v, &Humanoid::default());
    assert_eq!(status(&r, "humanoid.required-bones"), Status::Pass);
    assert_eq!(r.report.profile, "humanoid");
    let mut h = Humanoid::default();
    h.roles.insert("head".into(), 1);
    assert!(run(&v, &h).report.roles.contains(&("head".to_string(), 1)));
}
