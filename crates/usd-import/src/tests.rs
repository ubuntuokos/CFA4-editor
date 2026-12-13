use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-usd-import-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn script(dir: &Path, body: &str) -> Worker {
    let p = dir.join("w.sh");
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    Worker::at(p).with_timeout(Duration::from_millis(500))
}

const ID: &str = "[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1]";

fn scene(nodes: &str) -> String {
    format!(
        r#"{{"format":"usd","nodes":{nodes},"meshes":[{{"name":"m","vertices":3,"triangles":1,"bounds":null}}],"cameras":[],"animations":[],"materials":0,"dependencies":[{{"uri":"tex.png","sha256":null,"missing":false}}],"unsupported":[]}}"#
    )
}

#[test]
fn good_answer_becomes_a_scene_with_hashes() {
    let d = tmp("good");
    let file = d.join("a.usda");
    fs::write(&file, "#usda 1.0\n").unwrap();
    fs::write(d.join("tex.png"), b"png").unwrap();
    let body = scene(&format!(r#"[{{"name":"a","parent":null,"matrix":{ID},"mesh":0,"camera":null}}]"#));
    let w = script(&d, &format!("echo '{body}'"));
    let (s, hash) = import_file(&w, &file, &Limits::default()).unwrap();
    assert_eq!(s.format, Format::Usd);
    assert_eq!(s.nodes.len(), 1);
    assert_eq!(hash.len(), 64);
    assert_eq!(s.dependencies[0].sha256.as_deref().map(str::len), Some(64));
    assert!(!s.dependencies[0].missing);
}

#[test]
fn missing_dependency_is_reported_missing() {
    let d = tmp("missing");
    let file = d.join("a.usda");
    fs::write(&file, "#usda 1.0\n").unwrap();
    let w = script(&d, &format!("echo '{}'", scene("[]")));
    let (s, _) = import_file(&w, &file, &Limits::default()).unwrap();
    assert!(s.dependencies[0].missing);
}

#[test]
fn hostile_answers_are_errors_not_panics() {
    let l = Limits::default();
    for bad in [
        "not json",
        r#"{"format":"gltf","nodes":[],"meshes":[],"cameras":[],"animations":[],"materials":0,"dependencies":[],"unsupported":[]}"#,
        &scene(&format!(r#"[{{"name":"a","parent":0,"matrix":{ID},"mesh":null,"camera":null}}]"#)),
        &scene(&format!(r#"[{{"name":"a","parent":null,"matrix":{ID},"mesh":5,"camera":null}}]"#)),
        &scene(&format!(r#"[{{"name":"a","parent":null,"matrix":{ID},"mesh":null,"camera":2}}]"#)),
        &scene(r#"[{"name":"a","parent":null,"matrix":[1],"mesh":null,"camera":null}]"#),
    ] {
        assert!(matches!(parse_scene(bad, &l), Err(Error::BadScene(_))), "{bad}");
    }
}

#[test]
fn too_many_items_is_an_error() {
    let l = Limits { max_bytes: 1 << 20, max_items: 1 };
    let two =
        format!(r#"[{{"name":"a","parent":null,"matrix":{ID},"mesh":null,"camera":null}},{{"name":"b","parent":0,"matrix":{ID},"mesh":null,"camera":null}}]"#);
    assert!(matches!(parse_scene(&scene(&two), &l), Err(Error::BadScene(_))));
}

#[test]
fn missing_worker_is_unavailable() {
    let w = Worker::at("/nonexistent/cfa4-usd-import");
    assert!(matches!(import_file(&w, Path::new("x.usda"), &Limits::default()), Err(Error::Unavailable)));
}

#[test]
fn reported_error_and_crash_are_errors() {
    let d = tmp("err");
    let file = d.join("a.usda");
    fs::write(&file, "x").unwrap();
    let w = script(&d, r#"echo '{"error":"cannot open the stage"}'; exit 2"#);
    assert!(matches!(import_file(&w, &file, &Limits::default()), Err(Error::Worker(_))));
    let w = script(&d, "kill -SEGV $$");
    assert!(matches!(import_file(&w, &file, &Limits::default()), Err(Error::Worker(_))));
}

/// The real worker, when `CFA4_USD_IMPORT` (and `CFA4_USD_ROOT`) name a build; skipped otherwise.
fn real() -> Option<Worker> {
    let w = discover().ok()?;
    Some(match std::env::var_os("CFA4_USD_ROOT") {
        Some(r) => w.with_usd_root(r),
        None => w,
    })
}

const SCENE: &str = r#"#usda 1.0
(
    upAxis = "Z"
    metersPerUnit = 0.01
    startTimeCode = 0
    endTimeCode = 48
    timeCodesPerSecond = 24
)
def Xform "World"
{
    double3 xformOp:translate = (1, 2, 3)
    uniform token[] xformOpOrder = ["xformOp:translate"]
    def Mesh "Tri"
    {
        point3f[] points = [(0, 0, 0), (2, 0, 0), (0, 4, 0), (2, 4, 0)]
        int[] faceVertexCounts = [4]
        int[] faceVertexIndices = [0, 1, 3, 2]
    }
    def Camera "Cam"
    {
        float focalLength = 50
        float verticalAperture = 24
        float horizontalAperture = 36
    }
    def Xform "Spin"
    {
        double xformOp:rotateZ.timeSamples = {0: 0, 48: 90}
        uniform token[] xformOpOrder = ["xformOp:rotateZ"]
    }
    def Sphere "Ball" { }
    def DomeLight "Sky" { }
}
def Xform "Ref" (references = @missing.usda@)
{
}
"#;

#[test]
fn real_worker_reads_a_scene() {
    let Some(w) = real() else { return };
    let d = tmp("real");
    let file = d.join("scene.usda");
    fs::write(&file, SCENE).unwrap();
    let (s, hash) = import_file(&w, &file, &Limits::default()).unwrap();
    assert_eq!(hash.len(), 64);
    assert_eq!(s.format, Format::Usd);
    let names: Vec<&str> = s.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names[0], "World");
    assert!(names.contains(&"Tri") && names.contains(&"Cam") && names.contains(&"Spin"));
    let world = &s.nodes[0];
    assert_eq!(&world.matrix[12..15], &[1.0, 2.0, 3.0], "translation sits in elements 12..15 like a column-major matrix");
    let tri = s.nodes.iter().find(|n| n.name == "Tri").unwrap();
    assert_eq!(tri.parent, Some(0));
    let m = &s.meshes[tri.mesh.unwrap()];
    assert_eq!((m.vertices, m.triangles), (4, 2), "a quad is two triangles");
    assert_eq!(m.bounds, Some(([0.0, 0.0, 0.0], [2.0, 4.0, 0.0])));
    assert_eq!(s.cameras.len(), 1);
    assert_eq!(s.animations.len(), 1);
    assert!((s.animations[0].duration_secs - 2.0).abs() < 1e-9);
    let codes: Vec<&str> = s.unsupported.iter().map(|u| u.code.as_str()).collect();
    for c in ["usd.up_axis", "usd.units", "usd.light", "usd.unresolved_reference"] {
        assert!(codes.contains(&c), "{c} missing from {codes:?}");
    }
    assert!(s.dependencies.iter().any(|d| d.uri.ends_with("missing.usda") && d.missing));
}

#[test]
fn real_worker_refuses_garbage_files() {
    let Some(w) = real() else { return };
    let d = tmp("garbage");
    for (name, bytes) in [("a.usda", b"#usda 1.0\n(((".as_slice()), ("b.usdc", b"PXR-USDC\xff\xff\xff\xff\xff\xff\xff\xff"), ("c.usd", b"")] {
        let file = d.join(name);
        fs::write(&file, bytes).unwrap();
        assert!(import_file(&w, &file, &Limits::default()).is_err(), "{name}");
    }
}

/// U2-A2 (the fuzz gate of SB-G6, for `import`): truncations, byte flips and wrong sizes of a USDA seed and, when the
/// probe worker (`CFA4_USD_PROBE`) is there to write them, USDC and USDZ seeds. Always `Ok` or `Err`, never a host
/// panic, never a hang; a scene that comes back is valid. `CFA4_USD_FUZZ_ITERS=7500` for the long run.
#[test]
fn real_worker_survives_hostile_files() {
    let Some(w) = real() else { return };
    let w = w.with_timeout(Duration::from_secs(20));
    let d = tmp("hostile");
    assert!(import_file(&w, &d.join("missing.usda"), &Limits::default()).is_err());
    let iters: u32 = std::env::var("CFA4_USD_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    let mut seed = 0x9e37_79b9_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed
    };
    let mut seeds = vec![("s.usda", SCENE.as_bytes().to_vec())];
    if let Ok(probe) = cfa4_usd_probe::Worker::discover() {
        let probe = match std::env::var_os("CFA4_USD_ROOT") {
            Some(r) => probe.with_usd_root(r),
            None => probe,
        };
        for name in ["s.usdc", "s.usdz"] {
            let f = d.join(name);
            if probe.write_selftest(&f).is_ok() {
                if let Ok(b) = fs::read(&f) {
                    seeds.push((name, b));
                }
            }
        }
    }
    for i in 0..iters {
        let (name, good) = &seeds[(i as usize) % seeds.len()];
        let mut bytes = good.clone();
        match i % 3 {
            0 => bytes.truncate((next() as usize) % bytes.len()),
            1 => {
                for _ in 0..8 {
                    let at = (next() as usize) % bytes.len();
                    bytes[at] ^= (next() >> 24) as u8 | 1;
                }
            }
            _ => {
                let at = (next() as usize) % bytes.len();
                let end = (at + 8).min(bytes.len());
                bytes[at..end].fill(0xff);
            }
        }
        let f = d.join(format!("m-{name}"));
        fs::write(&f, &bytes).unwrap();
        let _ = import_file(&w, &f, &Limits::default());
    }
}
