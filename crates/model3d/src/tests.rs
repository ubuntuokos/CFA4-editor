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

// ---------------------------------------------------------------------------- U3a export

fn full_gltf() -> (Vec<u8>, String) {
    // a quad (two triangles) with a parent, a child camera and a translated child mesh
    let mut bin = Vec::new();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.5]] {
        for c in p {
            bin.extend(c.to_le_bytes());
        }
    }
    for i in [0u16, 1, 2, 0, 2, 3] {
        bin.extend(i.to_le_bytes());
    }
    let b64 = {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in bin.chunks(3) {
            let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
            for k in 0..4 {
                if k <= c.len() { s.push(T[((n >> (18 - 6 * k)) & 63) as usize] as char) } else { s.push('=') }
            }
        }
        s
    };
    let json = format!(
        r#"{{"asset":{{"version":"2.0","copyright":"(c) test"}},"scene":0,"scenes":[{{"nodes":[0]}}],
        "nodes":[{{"name":"root","children":[1,2],"translation":[1,0,0]}},
                 {{"name":"quad","mesh":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,2,0,1]}},
                 {{"name":"cam","camera":0}}],
        "meshes":[{{"name":"Quad","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
        "cameras":[{{"name":"C","type":"perspective","perspective":{{"yfov":0.5,"znear":0.1,"zfar":50,"aspectRatio":1.5}}}}],
        "materials":[{{}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[1,1,0.5]}},
                     {{"bufferView":1,"componentType":5123,"count":6,"type":"SCALAR"}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":12}}],
        "buffers":[{{"byteLength":60,"uri":"data:application/octet-stream;base64,{b64}"}}]}}"#
    );
    (json.clone().into_bytes(), json)
}

fn geo(bytes: &[u8], f: Format) -> SceneGeometry {
    parse_geometry(bytes, f, None, &Limits::default()).unwrap()
}

#[test]
fn gltf_geometry_is_read_through_accessors() {
    let (bytes, _) = full_gltf();
    let g = geo(&bytes, Format::Gltf);
    assert_eq!(g.meshes[0].positions.len(), 4);
    assert_eq!(g.meshes[0].indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(g.meshes[0].positions[3], [0.0, 1.0, 0.5]);
    assert_eq!(g.scene.copyright.as_deref(), Some("(c) test"));
    // a buffer that is too short is an error, not a panic
    let short =
        String::from_utf8(bytes).unwrap().replace("\"byteLength\":60,\"uri\"", "\"byteLength\":99,\"uri\"").replace("\"byteLength\":12", "\"byteLength\":4");
    assert!(parse_geometry(short.as_bytes(), Format::Gltf, None, &Limits::default()).is_err());
}

fn same_geometry(a: &SceneGeometry, b: &SceneGeometry) {
    assert_eq!(a.meshes, b.meshes, "vertex and index data");
    assert_eq!(a.scene.nodes, b.scene.nodes, "hierarchy and transforms");
    assert_eq!(a.scene.cameras, b.scene.cameras);
}

#[test]
fn glb_and_gltf_round_trip_exactly_and_deterministically() {
    let (bytes, _) = full_gltf();
    let g = geo(&bytes, Format::Gltf);
    for (fmt, back) in [(ExportFormat::Glb, Format::Glb), (ExportFormat::Gltf, Format::Gltf)] {
        let plan = plan_export(&g, fmt, &ExportOptions::default());
        let files = export::export_files(&plan, "out");
        assert_eq!(files, export::export_files(&plan, "out"), "A5: byte-identical");
        // re-read through the real reader (the .bin of a .gltf is a file next to it)
        let dir = std::env::temp_dir().join(format!("cfa4-m3d-rt-{}-{:?}", std::process::id(), fmt));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let written = write_export(&plan, &dir, "out", false).unwrap();
        let (again, _) = read_geometry_file(&written[0], &Limits::default()).unwrap();
        assert_eq!(again.scene.format, back);
        same_geometry(&g, &again);
        assert_eq!(again.scene.copyright.as_deref(), Some("(c) test"));
        // A4: no overwrite unless asked, no folder escape, no temp files left
        assert!(write_export(&plan, &dir, "out", false).is_err());
        assert!(write_export(&plan, &dir, "out", true).is_ok());
        for bad in ["../x", "a/b", ".hidden", "", "a\\b"] {
            assert!(write_export(&plan, &dir, bad, true).is_err(), "{bad:?}");
        }
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with("cfa4tmp")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn loss_report_names_everything_the_target_cannot_hold() {
    let (bytes, _) = full_gltf();
    let g = geo(&bytes, Format::Gltf);
    let codes = |f| plan_export(&g, f, &ExportOptions::default()).loss.into_iter().map(|l| l.code).collect::<Vec<_>>();
    let glb = codes(ExportFormat::Glb);
    assert!(glb.contains(&"materials".to_string()) && glb.contains(&"vertex-attributes".to_string()));
    assert!(!glb.contains(&"cameras".to_string()) && !glb.contains(&"hierarchy-flattened".to_string()));
    let obj = codes(ExportFormat::Obj);
    for c in ["cameras", "hierarchy-flattened", "units", "materials"] {
        assert!(obj.contains(&c.to_string()), "{c}");
    }
    assert!(!codes(ExportFormat::Stl).contains(&"meshes-merged".to_string()), "one mesh instance");
}

#[test]
fn obj_and_stl_round_trip_geometry_and_flatten_transforms() {
    let obj_src = "o a\nv 0.1 0.2 0.3\nv 1 0 0\nv 0 1 0\nf 1 2 3\no b\nv 0 0 5\nv 1 0 5\nv 0 1 5\nf 4 5 6\n";
    let g = geo(obj_src.as_bytes(), Format::Obj);
    let plan = plan_export(&g, ExportFormat::Obj, &ExportOptions::default());
    let out = export::export_files(&plan, "x").remove(0).1;
    let back = geo(&out, Format::Obj);
    same_geometry(&g, &back);
    // STL: two objects merge into one mesh of two triangles
    let s = export::export_files(&plan_export(&g, ExportFormat::Stl, &ExportOptions::default()), "x").remove(0).1;
    let sg = geo(&s, Format::Stl);
    assert_eq!(sg.meshes[0].indices.len(), 6);
    assert_eq!(sg.meshes[0].positions[0], [0.1, 0.2, 0.3]);
    // a node override moves the vertices of OBJ output (hierarchy flattened) and can hide a node
    let mut m = IDENTITY;
    m[12] = 10.0;
    let opts = ExportOptions { overrides: vec![(0, None, Some(m)), (1, Some(false), None)] };
    let plan = plan_export(&g, ExportFormat::Obj, &opts);
    assert!(plan.loss.iter().any(|l| l.code == "hidden-nodes"));
    let moved = geo(&export::export_files(&plan, "x").remove(0).1, Format::Obj);
    assert_eq!(moved.meshes.len(), 1);
    assert_eq!(moved.meshes[0].positions[1], [11.0, 0.0, 0.0]);
}

#[test]
fn export_is_total_on_hostile_scenes() {
    // nodes whose parent points at themselves or past the end must not hang or panic
    let (bytes, _) = full_gltf();
    let mut g = geo(&bytes, Format::Gltf);
    g.scene.nodes[1].parent = Some(1);
    g.scene.nodes[2].parent = Some(99);
    g.meshes.clear();
    for f in [ExportFormat::Glb, ExportFormat::Gltf, ExportFormat::Obj, ExportFormat::Stl] {
        let _ = export::export_files(&plan_export(&g, f, &ExportOptions::default()), "x");
    }
}
