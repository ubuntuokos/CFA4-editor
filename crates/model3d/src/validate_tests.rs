//! AN-1 acceptance E-2, E-3, E-4: a good and a bad generated glTF for every rule.

use crate::{Limits, Status, Validation, validate_file};
use serde_json::{Value, json};

pub(crate) fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What a sample holds: two joints under an armature, one skinned triangle, one rotation clip.
struct Sample {
    weights: [[f32; 4]; 3],
    joints: [[u8; 4]; 3],
    bind: Vec<[f32; 16]>,
    times: Vec<f32>,
    rotations: Vec<[f32; 4]>,
}

impl Default for Sample {
    fn default() -> Self {
        let mut id = [0.0; 16];
        for i in [0, 5, 10, 15] {
            id[i] = 1.0;
        }
        Self {
            weights: [[1.0, 0.0, 0.0, 0.0], [0.5, 0.5, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]],
            joints: [[0, 1, 0, 0]; 3],
            bind: vec![id; 2],
            times: vec![0.0, 1.0],
            rotations: vec![[0.0, 0.0, 0.0, 1.0]; 2],
        }
    }
}

impl Sample {
    fn json(&self) -> Value {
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
        add(f(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]), 5126, "VEC3", 3);
        add(self.joints.concat(), 5121, "VEC4", 3);
        add(f(&self.weights.concat()), 5126, "VEC4", 3);
        add(f(&self.bind.concat()), 5126, "MAT4", self.bind.len());
        add(f(&self.times), 5126, "SCALAR", self.times.len());
        add(f(&self.rotations.concat()), 5126, "VEC4", self.rotations.len());
        json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0, 3]}],
            "nodes": [
                {"name": "Armature", "children": [1]},
                {"name": "hip", "children": [2]},
                {"name": "knee"},
                {"name": "Body", "mesh": 0, "skin": 0},
            ],
            "meshes": [{"name": "Body", "primitives": [{"attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}}]}],
            "skins": [{"name": "Skin", "joints": [1, 2], "inverseBindMatrices": 3}],
            "animations": [{"name": "Bend", "samplers": [{"input": 4, "output": 5}],
                "channels": [{"sampler": 0, "target": {"node": 2, "path": "rotation"}}]}],
            "accessors": accessors,
            "bufferViews": views,
            "buffers": [{"byteLength": buf.len(), "uri": format!("data:application/octet-stream;base64,{}", b64(&buf))}],
        })
    }
}

pub(crate) struct Dir(std::path::PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn file(name: &str, bytes: &[u8]) -> (Dir, std::path::PathBuf) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cfa4-an1-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    (Dir(dir), path)
}

fn run(v: &Value) -> Validation {
    let (_d, p) = file("a.gltf", v.to_string().as_bytes());
    validate_file(&p, &Limits::default()).unwrap()
}

fn status(v: &Validation, id: &str) -> Status {
    v.report.rules.iter().find(|r| r.id == id).unwrap().status
}

fn expect(v: &Value, id: &str, want: Status) {
    let got = run(v);
    assert_eq!(status(&got, id), want, "{id}: {:?}", got.report.rules);
}

#[test]
fn a_good_asset_passes_every_rule_and_the_report_repeats() {
    let v = Sample::default().json();
    let a = run(&v);
    for r in &a.report.rules {
        assert_eq!(r.status, Status::Pass, "{r:?}");
    }
    assert_eq!(serde_json::to_string(&a.report).unwrap(), serde_json::to_string(&run(&v).report).unwrap());
    assert_eq!(a.joints.iter().map(|j| (j.name.as_str(), j.parent)).collect::<Vec<_>>(), [("hip", None), ("knee", Some(1))]);
}

#[test]
fn every_rule_has_a_bad_sample() {
    let good = Sample::default().json();
    let patch = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        v
    };
    expect(&patch(&|v| v["accessors"][2]["count"] = json!(999)), "asset.data", Status::Fail);
    expect(&patch(&|v| v["nodes"][2]["children"] = json!([1])), "skeleton.hierarchy", Status::Fail);
    expect(&patch(&|v| v["scenes"][0]["nodes"] = json!([3])), "skeleton.hierarchy", Status::Fail);
    expect(&patch(&|v| v["skins"][0]["joints"] = json!([1, 99])), "skeleton.hierarchy", Status::Fail);
    expect(&patch(&|v| v["nodes"][0]["children"] = json!([])), "skeleton.single-root", Status::Pass);
    expect(&patch(&|v| v["nodes"][1]["children"] = json!([])), "skeleton.single-root", Status::Fail);
    let flat = Sample { bind: vec![[0.0; 16]; 2], ..Sample::default() };
    expect(&flat.json(), "skeleton.bind-matrix", Status::Fail);
    expect(&patch(&|v| v["nodes"][2]["name"] = json!("hip")), "skeleton.joint-names", Status::Warning);
    let bad_index = Sample { joints: [[0, 7, 0, 0]; 3], ..Sample::default() };
    expect(&bad_index.json(), "skin.joint-index", Status::Fail);
    let bad_sum = Sample { weights: [[0.5, 0.0, 0.0, 0.0]; 3], ..Sample::default() };
    expect(&bad_sum.json(), "skin.weight-sum", Status::Fail);
    let none = Sample { weights: [[0.0; 4]; 3], ..Sample::default() };
    expect(&none.json(), "skin.unweighted-vertex", Status::Fail);
    expect(&none.json(), "skin.weight-sum", Status::Pass);
    expect(&patch(&|v| v["animations"][0]["channels"][0]["target"]["node"] = json!(50)), "animation.target", Status::Fail);
    let back = Sample { times: vec![1.0, 1.0], ..Sample::default() };
    expect(&back.json(), "animation.time", Status::Fail);
    let nan = Sample { times: vec![0.0, f32::NAN], ..Sample::default() };
    expect(&nan.json(), "values.finite", Status::Fail);
    let long = Sample { rotations: vec![[0.0, 0.0, 0.0, 2.0]; 2], ..Sample::default() };
    expect(&long.json(), "values.quaternion", Status::Warning);
}

#[test]
fn missing_data_is_not_a_pass() {
    let mut v = Sample::default().json();
    v.as_object_mut().unwrap().remove("skins");
    v.as_object_mut().unwrap().remove("animations");
    let r = run(&v);
    for id in ["skeleton.single-root", "skin.weight-sum", "animation.time"] {
        assert_eq!(status(&r, id), Status::NotVerifiable, "{id}");
    }
    let mut v = Sample::default().json();
    v["accessors"][2]["sparse"] = json!({"count": 1});
    let r = run(&v);
    assert_eq!(status(&r, "skin.weight-sum"), Status::NotVerifiable);
    assert_eq!(status(&r, "asset.data"), Status::NotVerifiable);
    let (_d, p) = file("a.obj", b"v 0 0 0\n");
    let r = validate_file(&p, &Limits::default()).unwrap();
    assert!(r.report.rules.iter().all(|x| x.status == Status::NotVerifiable));
}

#[test]
fn unusual_anatomy_is_not_an_error() {
    // five limbs, two heads, different lengths, all under one root
    let mut v = Sample::default().json();
    let nodes = v["nodes"].as_array_mut().unwrap();
    let names = ["arm", "arm 2", "arm 3", "head", "head 2"];
    for (i, n) in names.iter().enumerate() {
        nodes.push(json!({"name": n, "translation": [i, i * 3, 0]}));
    }
    nodes[1]["children"] = json!([2, 4, 5, 6, 7, 8]);
    v["skins"][0]["joints"] = json!([1, 2, 4, 5, 6, 7, 8]);
    v["skins"][0].as_object_mut().unwrap().remove("inverseBindMatrices");
    let r = run(&v);
    assert!(r.report.rules.iter().all(|x| x.status == Status::Pass), "{:?}", r.report.rules);
}

#[test]
fn limits_and_broken_files_are_errors_not_crashes() {
    let mut v = Sample::default().json();
    v["skins"][0]["joints"] = json!(vec![1; 5000]);
    let (_d, p) = file("a.gltf", v.to_string().as_bytes());
    assert!(validate_file(&p, &Limits::default()).is_err());
    let mut v = Sample::default().json();
    v["meshes"][0]["primitives"][0]["targets"] = json!(vec![json!({}); 300]);
    let (_d, p) = file("a.gltf", v.to_string().as_bytes());
    assert!(validate_file(&p, &Limits::default()).is_err());
    let (_d, p) = file("a.glb", b"glTF\x02\0\0\0\xff\xff\xff\xff");
    assert!(validate_file(&p, &Limits::default()).is_err());
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]
    #[test]
    fn mutated_files_never_panic(edits in proptest::collection::vec((0usize..4000, proptest::prelude::any::<u8>()), 1..12)) {
        let mut bytes = Sample::default().json().to_string().into_bytes();
        for (at, b) in edits {
            let n = bytes.len();
            bytes[at % n] = b;
        }
        let (_d, p) = file("a.gltf", &bytes);
        if let Ok(v) = validate_file(&p, &Limits::default()) {
            proptest::prop_assert!(v.report.rules.iter().all(|r| r.status != Status::Error));
        }
    }

    #[test]
    fn hostile_numbers_never_panic(at in 0usize..40, key in 0usize..4, value in proptest::prelude::any::<u64>()) {
        let mut v = Sample::default().json();
        let key = ["count", "byteOffset", "byteLength", "componentType"][key];
        let list = if at % 2 == 0 { "accessors" } else { "bufferViews" };
        let i = (at / 2) % v[list].as_array().map_or(1, Vec::len);
        v[list][i][key] = json!(value);
        let (_d, p) = file("a.gltf", v.to_string().as_bytes());
        let _ = validate_file(&p, &Limits::default());
    }
}
