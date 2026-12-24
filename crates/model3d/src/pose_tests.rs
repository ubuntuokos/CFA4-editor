//! AN-2 acceptance E-5: deformed vertices against values computed by hand from the glTF rules.

use crate::validate_tests::{b64, file};
use crate::{Limits, Pose, PoseAsset};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

const HALF: Tick = Tick(TICKS_PER_SECOND / 2);
const ONE: Tick = Tick(TICKS_PER_SECOND);

/// A leg: the knee joint sits at y = 1. Vertices at the hip, on the foot (y = 2) and at the knee
/// (half and half). The knee turns 90° about Z in one second; a morph target pushes +X.
fn leg(interpolation: &str, rotations: &[[f32; 4]]) -> Value {
    let mut buf = Vec::new();
    let (mut views, mut accessors) = (Vec::new(), Vec::new());
    let mut add = |bytes: Vec<u8>, component: u32, kind: &str, count: usize| {
        views.push(json!({"buffer": 0, "byteOffset": buf.len(), "byteLength": bytes.len()}));
        accessors.push(json!({"bufferView": views.len() - 1, "componentType": component, "type": kind, "count": count}));
        buf.extend(bytes);
        while !buf.len().is_multiple_of(4) {
            buf.push(0);
        }
    };
    let f = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut down = identity;
    down[13] = -1.0;
    add(f(&[0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0]), 5126, "VEC3", 3);
    add(vec![0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0], 5121, "VEC4", 3);
    add(f(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0]), 5126, "VEC4", 3);
    add(f(&[identity, down].concat()), 5126, "MAT4", 2);
    add(f(&[0.0, 1.0]), 5126, "SCALAR", 2);
    add(f(&rotations.concat()), 5126, "VEC4", rotations.len());
    add(f(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), 5126, "VEC3", 3);
    add(f(&[0.0, 1.0]), 5126, "SCALAR", 2);
    json!({
        "asset": {"version": "2.0"},
        "nodes": [
            {"name": "hip", "children": [1]},
            {"name": "knee", "translation": [0, 1, 0]},
            {"name": "Body", "mesh": 0, "skin": 0, "translation": [100, 0, 0]},
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}, "targets": [{"POSITION": 6}]}]}],
        "skins": [{"joints": [0, 1], "inverseBindMatrices": 3}],
        "animations": [
            {"name": "Bend", "samplers": [{"input": 4, "output": 5, "interpolation": interpolation}],
             "channels": [{"sampler": 0, "target": {"node": 1, "path": "rotation"}}]},
            {"name": "Bend", "samplers": [{"input": 4, "output": 7}],
             "channels": [{"sampler": 0, "target": {"node": 2, "path": "weights"}}]},
        ],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": buf.len(), "uri": format!("data:application/octet-stream;base64,{}", b64(&buf))}],
    })
}

fn turns() -> [[f32; 4]; 2] {
    let h = std::f32::consts::FRAC_1_SQRT_2;
    [[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, h, h]]
}

fn load(v: &Value) -> PoseAsset {
    let (_d, p) = file("a.gltf", v.to_string().as_bytes());
    PoseAsset::load(&p, &Limits::default()).unwrap()
}

#[track_caller]
fn close(pose: &Pose, want: [[f32; 3]; 3]) {
    let got = &pose.meshes[0].positions;
    for (g, w) in got.iter().zip(want) {
        for (g, w) in g.iter().zip(w) {
            assert!((g - w).abs() < 1e-4, "{got:?} != {want:?}");
        }
    }
    assert_eq!(got.len(), 3);
}

#[test]
fn skinning_follows_the_rotating_joint() {
    let a = load(&leg("LINEAR", &turns()));
    assert_eq!(a.animation_count(), 2);
    // the skinned mesh ignores its own node's translation
    let rest = [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 1.0, 0.0]];
    close(&a.evaluate(None, HALF).unwrap(), rest);
    close(&a.evaluate(Some(0), Tick(-5)).unwrap(), rest);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    close(&a.evaluate(Some(0), HALF).unwrap(), [[0.0, 0.0, 0.0], [-h, 1.0 + h, 0.0], [0.0, 1.0, 0.0]]);
    let end = [[0.0, 0.0, 0.0], [-1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    close(&a.evaluate(Some(0), ONE).unwrap(), end);
    close(&a.evaluate(Some(0), Tick(ONE.0 * 9)).unwrap(), end);
    assert_eq!(a.evaluate(Some(0), HALF).unwrap(), a.evaluate(Some(0), HALF).unwrap());
    assert!(a.evaluate(Some(2), HALF).is_err());
}

#[test]
fn morph_is_applied_before_skinning_and_clips_with_one_name_stay_apart() {
    let a = load(&leg("LINEAR", &turns()));
    close(&a.evaluate(Some(1), HALF).unwrap(), [[0.5, 0.0, 0.0], [0.5, 2.0, 0.0], [0.5, 1.0, 0.0]]);
}

#[test]
fn step_holds_and_cubic_spline_eases() {
    let step = load(&leg("STEP", &turns()));
    close(&step.evaluate(Some(0), HALF).unwrap(), [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 1.0, 0.0]]);
    // zero tangents: at the middle both keys weigh one half, then the quaternion is normalized
    let [a, b] = turns();
    let zero = [0.0; 4];
    let cubic = load(&leg("CUBICSPLINE", &[zero, a, zero, zero, b, zero]));
    let h = std::f32::consts::FRAC_1_SQRT_2;
    close(&cubic.evaluate(Some(0), HALF).unwrap(), [[0.0, 0.0, 0.0], [-h, 1.0 + h, 0.0], [0.0, 1.0, 0.0]]);
}

#[test]
fn incomplete_or_wrong_data_is_refused() {
    let good = leg("LINEAR", &turns());
    let refused = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        let (_d, p) = file("a.gltf", v.to_string().as_bytes());
        PoseAsset::load(&p, &Limits::default()).and_then(|a| a.evaluate(Some(0), HALF)).is_err()
    };
    assert!(refused(&|v| v["nodes"][1]["children"] = json!([0])));
    assert!(refused(&|v| v["accessors"][0]["count"] = json!(900)));
    assert!(refused(&|v| v["skins"][0]["joints"] = json!([0])));
    assert!(refused(&|v| v["skins"][0]["joints"] = json!([0, 77])));
    assert!(refused(&|v| v["nodes"][2]["skin"] = json!(4)));
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]
    #[test]
    fn mutated_files_never_panic(edits in proptest::collection::vec((0usize..5000, proptest::prelude::any::<u8>()), 1..12), t in proptest::prelude::any::<i64>()) {
        let mut bytes = leg("CUBICSPLINE", &[[0.5; 4]; 6]).to_string().into_bytes();
        for (at, b) in edits {
            let n = bytes.len();
            bytes[at % n] = b;
        }
        let (_d, p) = file("a.gltf", &bytes);
        if let Ok(a) = PoseAsset::load(&p, &Limits::default()) {
            let _ = a.evaluate(Some(0), Tick(t));
        }
    }
}
