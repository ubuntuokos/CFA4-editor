use super::*;
use proptest::prelude::*;

const GLTF: &str = r#"{
 "asset": {"version": "2.0"},
 "scene": 0,
 "nodes": [
  {"name": "root", "children": [1, 2], "translation": [1, 2, 3]},
  {"name": "cube", "mesh": 0, "scale": [2, 2, 2]},
  {"name": "cam", "camera": 0}
 ],
 "meshes": [{"name": "Cube", "primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
 "cameras": [{"type": "perspective", "perspective": {"yfov": 0.8, "znear": 0.1, "zfar": 100}}],
 "materials": [{}, {}],
 "accessors": [
  {"count": 8, "type": "VEC3", "componentType": 5126, "min": [-1, -1, -1], "max": [1, 1, 1]},
  {"count": 36, "type": "SCALAR", "componentType": 5123},
  {"count": 3, "type": "SCALAR", "componentType": 5126, "min": [0], "max": [2.5]}
 ],
 "animations": [{"name": "spin", "channels": [{}, {}], "samplers": [{"input": 2}]}],
 "buffers": [{"uri": "cube.bin", "byteLength": 10}, {"uri": "data:application/octet-stream;base64,AAAA", "byteLength": 3}],
 "images": [{"uri": "tex%20a.png"}]
}"#;

fn read(src: &str, f: Format) -> Result<Scene3d, Error> {
    parse(src.as_bytes(), f, &Limits::default())
}

#[test]
fn gltf_hierarchy_camera_mesh_animation() {
    let s = read(GLTF, Format::Gltf).unwrap();
    assert_eq!(s.nodes.len(), 3);
    assert_eq!(s.nodes[1].parent, Some(0));
    assert_eq!(s.nodes[0].matrix[12..15], [1.0, 2.0, 3.0]);
    assert_eq!(s.nodes[1].matrix[0], 2.0);
    assert_eq!(s.nodes[1].mesh, Some(0));
    assert_eq!(s.nodes[2].camera, Some(0));
    assert_eq!(s.meshes[0].triangles, 12);
    assert_eq!(s.meshes[0].vertices, 8);
    assert_eq!(s.meshes[0].bounds, Some(([-1.0; 3], [1.0; 3])));
    assert!(matches!(s.cameras[0].projection, Projection::Perspective { .. }));
    assert_eq!(s.animations[0].channels, 2);
    assert_eq!(s.animations[0].duration_secs, 2.5);
    assert_eq!(s.materials, 2);
    let uris: Vec<_> = s.dependencies.iter().map(|d| d.uri.as_str()).collect();
    assert_eq!(uris, ["cube.bin", "tex%20a.png"]);
    assert!(s.unsupported.is_empty());
}

#[test]
fn gltf_reports_unsupported_instead_of_dropping() {
    let src = r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"],
      "nodes":[{"skin":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"mode":1,"targets":[{}]}]}],
      "accessors":[{"count":2}]}"#;
    let s = read(src, Format::Gltf).unwrap();
    let codes: Vec<_> = s.unsupported.iter().map(|u| u.code.as_str()).collect();
    for c in ["extension-required", "skin", "primitive-mode", "morph-targets"] {
        assert!(codes.contains(&c), "{c} missing in {codes:?}");
    }
}

#[test]
fn gltf_rejects_cycles_double_parents_and_wrong_version() {
    let cyc = r#"{"asset":{"version":"2.0"},"nodes":[{"children":[1]},{"children":[0]}]}"#;
    assert!(read(cyc, Format::Gltf).is_err());
    let two = r#"{"asset":{"version":"2.0"},"nodes":[{"children":[2]},{"children":[2]},{}]}"#;
    assert!(read(two, Format::Gltf).is_err());
    assert!(read(r#"{"asset":{"version":"1.0"}}"#, Format::Gltf).is_err());
    assert!(read("[1,2]", Format::Gltf).is_err());
}

fn glb(json: &str) -> Vec<u8> {
    let mut j = json.as_bytes().to_vec();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    let total = 12 + 8 + j.len();
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((j.len() as u32).to_le_bytes());
    out.extend(0x4E4F534Au32.to_le_bytes());
    out.extend(j);
    out
}

#[test]
fn glb_container() {
    let g = glb(GLTF);
    assert_eq!(parse(&g, Format::Glb, &Limits::default()).unwrap().meshes.len(), 1);
    let mut cut = g.clone();
    cut.truncate(30);
    assert!(parse(&cut, Format::Glb, &Limits::default()).is_err());
    let mut lie = g;
    lie[12] = 0xff;
    lie[13] = 0xff;
    assert!(parse(&lie, Format::Glb, &Limits::default()).is_err());
}

const OBJ: &str = "mtllib a.mtl\no quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nusemtl m1\nf 1 2 3 4\no tri\nf -4 -3 -2\n";

#[test]
fn obj_groups_fan_triangulation_and_deps() {
    let s = read(OBJ, Format::Obj).unwrap();
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(s.meshes[0].triangles, 2);
    assert_eq!(s.meshes[0].vertices, 4);
    assert_eq!(s.meshes[1].triangles, 1);
    assert_eq!(s.materials, 1);
    assert_eq!(s.dependencies[0].uri, "a.mtl");
    assert!(read("v 0 0 0\nf 1 2 3\n", Format::Obj).is_err());
    assert!(read("v 0 0 nan\n", Format::Obj).is_err());
    let ff = read("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nsurf 0 1 0 1\n", Format::Obj).unwrap();
    assert_eq!(ff.unsupported[0].code, "free-form");
}

fn binary_stl(n: u32) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b.extend(n.to_le_bytes());
    for t in 0..n {
        b.extend([0u8; 12]);
        for v in 0..3u32 {
            for c in [t as f32, v as f32, 1.0f32] {
                b.extend(c.to_le_bytes());
            }
        }
        b.extend([0u8; 2]);
    }
    b
}

#[test]
fn stl_binary_and_ascii() {
    let s = parse(&binary_stl(4), Format::Stl, &Limits::default()).unwrap();
    assert_eq!(s.meshes[0].triangles, 4);
    assert_eq!(s.meshes[0].bounds.unwrap().1, [3.0, 2.0, 1.0]);
    let mut bad = binary_stl(4);
    bad.push(0);
    assert!(parse(&bad, Format::Stl, &Limits::default()).is_err());
    let ascii = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
    assert_eq!(read(ascii, Format::Stl).unwrap().meshes[0].triangles, 1);
    assert!(read("solid x\nfacet\nvertex 0 0 0\nendfacet\n", Format::Stl).is_err());
    assert!(read("", Format::Stl).is_err());
}

#[test]
fn limits_are_enforced() {
    let tight = Limits { max_bytes: 10, max_items: 2 };
    assert!(matches!(parse(GLTF.as_bytes(), Format::Gltf, &tight), Err(Error::TooLarge { .. })));
    let l = Limits { max_bytes: 1 << 20, max_items: 2 };
    assert!(matches!(parse(GLTF.as_bytes(), Format::Gltf, &l), Err(Error::TooLarge { .. })));
}

#[test]
fn read_file_hashes_main_and_dependencies() {
    let dir = std::env::temp_dir().join(format!("cfa4-model3d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m.obj"), "mtllib m.mtl\nmtllib ../escape.mtl\nmtllib gone.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    std::fs::write(dir.join("m.mtl"), "newmtl a\n").unwrap();
    let (s, hash) = read_file(&dir.join("m.obj"), &Limits::default()).unwrap();
    assert_eq!(hash.len(), 64);
    assert_eq!(s.dependencies[0].sha256.as_deref().map(str::len), Some(64));
    assert!(!s.dependencies[0].missing);
    assert!(s.dependencies[1].missing && s.dependencies[2].missing);
    assert!(s.unsupported.iter().any(|u| u.code == "dependency-outside-folder"));
    assert!(matches!(read_file(&dir.join("x.fbx"), &Limits::default()), Err(Error::UnsupportedType(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn known_hash_vector() {
    assert_eq!(deps::sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

// U1-A2: hostile input never panics. Random bytes and byte-level mutations of valid files.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn random_bytes_never_panic(data in proptest::collection::vec(any::<u8>(), 0..400)) {
        for f in [Format::Gltf, Format::Glb, Format::Obj, Format::Stl] {
            let _ = parse(&data, f, &Limits::default());
        }
    }

    #[test]
    fn mutated_valid_files_never_panic(pos in 0usize..4000, byte in any::<u8>(), cut in 0usize..4000) {
        let seeds: [(Vec<u8>, Format); 4] = [
            (GLTF.as_bytes().to_vec(), Format::Gltf),
            (glb(GLTF), Format::Glb),
            (OBJ.as_bytes().to_vec(), Format::Obj),
            (binary_stl(3), Format::Stl),
        ];
        for (mut data, f) in seeds {
            let at = pos % data.len(); if let Some(b) = data.get_mut(at) { *b = byte; }
            let _ = parse(&data, f, &Limits::default());
            data.truncate(cut % (data.len() + 1));
            let _ = parse(&data, f, &Limits::default());
        }
    }
}
