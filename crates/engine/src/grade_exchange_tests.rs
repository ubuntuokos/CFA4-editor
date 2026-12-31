use serde_json::{Value, json};

use crate::Session;
use cfa4_project::{ClipId, ParamValue};

fn demo() -> (Session, ClipId) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let id = q.video_tracks[0].item_at(s.playhead()).unwrap().id;
    s.state.selection = vec![id];
    (s, id)
}

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-grade-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn path(d: &std::path::Path, name: &str) -> String {
    d.join(name).to_string_lossy().into_owned()
}

fn param(s: &Session, clip: ClipId, effect: &str, id: &str) -> Option<ParamValue> {
    let (_, it) = s.active_sequence().unwrap().find_item(clip).unwrap();
    it.effects.iter().find(|e| e.effect == effect).and_then(|e| e.param(id)).map(|p| p.value.clone())
}

#[test]
fn identity_hald_round_trips_at_8_and_16_bit() {
    let (mut s, _) = demo();
    let d = dir("hald");
    for (depth, tolerance) in [(8, 1.0 / 255.0), (16, 1.0 / 65535.0)] {
        let png = path(&d, &format!("id{depth}.png"));
        let r = s.execute("lut.exportHald", json!({"path": png, "level": 8, "bitDepth": depth})).unwrap();
        assert_eq!(r["width"], json!(512));
        let r = s.execute("lut.import", json!({"path": png})).unwrap();
        assert_eq!(r["lut"]["size3d"], json!(64), "{r}");
        let lut = cfa4_render::luts::resolve(Some(&s.project), r["ref"].as_str().unwrap()).unwrap();
        for c in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.13, 0.5, 0.87], [0.9, 0.02, 0.4]] {
            let o = lut.apply(c);
            assert!((0..3).all(|k| (o[k] - c[k]).abs() <= tolerance), "{depth} bit: {c:?} → {o:?}");
        }
    }
}

#[test]
fn hald_and_cdl_errors_are_messages() {
    let (mut s, _) = demo();
    let d = dir("bad");
    let not_png = path(&d, "x.png");
    std::fs::write(&not_png, b"not a picture").unwrap();
    assert!(s.execute("lut.import", json!({"path": not_png})).is_err());
    // a PNG that is not the size of a Hald image
    let small = path(&d, "small.png");
    image::RgbImage::new(10, 10).save(&small).unwrap();
    assert!(s.execute("lut.import", json!({"path": small})).is_err());
    assert!(s.execute("lut.exportHald", json!({"path": path(&d, "a.png"), "level": 99})).is_err());
    assert!(s.execute("lut.exportHald", json!({"path": path(&d, "a.png"), "bitDepth": 12})).is_err());
    assert!(s.execute("lut.exportHald", json!({"path": path(&d, "a.cube")})).is_err());
    let cdl = path(&d, "bad.cc");
    std::fs::write(&cdl, "<ColorCorrection><SOPNode><Offset>5 0 0</Offset></SOPNode></ColorCorrection>").unwrap();
    let e = s.execute("cdl.import", json!({"path": cdl})).unwrap_err().to_string();
    assert!(e.contains("r_offset"), "{e}");
    std::fs::write(&cdl, "<ColorCorr").unwrap();
    assert!(s.execute("cdl.import", json!({"path": cdl})).is_err());
    assert!(s.execute("cdl.export", json!({"path": path(&d, "none.cc")})).is_err(), "no ASC CDL on the clip");
}

#[test]
fn mutated_hald_pictures_are_errors_not_panics() {
    let (mut s, _) = demo();
    let d = dir("mutated-hald");
    let good = path(&d, "id.png");
    s.execute("lut.exportHald", json!({"path": good, "level": 2, "bitDepth": 8})).unwrap();
    let good = std::fs::read(&good).unwrap();
    assert!(!good.is_empty());
    let bad = path(&d, "m.png");
    let mut seed = 0x9E37_79B9u64;
    for _ in 0..1000 {
        let mut m = good.clone();
        for _ in 0..4 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let at = (seed as usize) % m.len();
            m[at] = (seed >> 32) as u8;
        }
        m.truncate(((seed >> 16) as usize) % (good.len() + 1));
        std::fs::write(&bad, &m).unwrap();
        // either a LUT or a message
        let _ = super::read_hald(&bad);
    }
}

#[test]
fn cdl_import_is_one_undo_step_and_exports_the_same_values() {
    let (mut s, clip) = demo();
    let d = dir("cdl");
    let ccc = path(&d, "grade.ccc");
    std::fs::write(
        &ccc,
        "<ColorCorrectionCollection xmlns='urn:ASC:CDL:v1.01'>\\
         <ColorCorrection id='a'><SatNode><Saturation>0.5</Saturation></SatNode></ColorCorrection>\\
         <ColorCorrection id='b'><SOPNode><Slope>1.2 0.9 1</Slope><Offset>-0.1 0 0.05</Offset><Power>1 2.2 0.45</Power></SOPNode></ColorCorrection>\\
         </ColorCorrectionCollection>",
    )
    .unwrap();
    let r = s.execute("cdl.read", json!({"path": ccc})).unwrap();
    assert_eq!(r["corrections"].as_array().map(Vec::len), Some(2));
    let undo = s.history.undo.len();
    let r = s.execute("cdl.import", json!({"path": ccc, "id": "b"})).unwrap();
    assert_eq!(r["corrections"], json!(2));
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    assert_eq!(param(&s, clip, "asc_cdl", "g_power"), Some(ParamValue::Float(f64::from(2.2f32))));
    let out = path(&d, "out.cdl");
    let r = s.execute("cdl.export", json!({"path": out})).unwrap();
    let again = cfa4_color::cdl::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!((again[0].slope, again[0].offset, again[0].power, again[0].saturation), ([1.2, 0.9, 1.0], [-0.1, 0.0, 0.05], [1.0, 2.2, 0.45], 1.0), "{r}");
    s.execute("edit.undo", Value::Null).unwrap();
    assert_eq!(param(&s, clip, "asc_cdl", "g_power"), None, "the added effect is undone");
}

#[test]
fn bake_writes_a_lut_that_loads_and_lists_what_it_left_out() {
    let (mut s, clip) = demo();
    let d = dir("bake");
    assert!(s.execute("lut.bakeGrade", json!({"path": path(&d, "none.cube")})).is_err(), "nothing to save");
    s.execute("effects.apply", json!({"clips": [clip.0], "effect": "lumetri"})).unwrap();
    let (_, it) = s.active_sequence().unwrap().find_item(clip).unwrap();
    let idx = it.effects.iter().position(|e| e.effect == "lumetri").unwrap();
    for (p, v) in [("exposure", 0.5), ("sharpen", 40.0)] {
        s.execute("effects.setParam", json!({"clip": clip.0, "effect": idx, "param": p, "value": v})).unwrap();
    }
    for (file, size) in [("g.cube", 33), ("g.clf", 65)] {
        let out = path(&d, file);
        let r = s.execute("lut.bakeGrade", json!({"path": out, "size": size})).unwrap();
        assert_eq!(r["baked"], json!(["lumetri"]), "{r}");
        assert_eq!(r["skipped"], json!([{"effect": "lumetri", "reason": "sharpen"}]), "{r}");
        let r = s.execute("lut.import", json!({"path": out})).unwrap();
        assert_eq!(r["lut"]["size3d"], json!(size), "{r}");
    }
    assert!(s.execute("lut.bakeGrade", json!({"path": path(&d, "g.3dl")})).is_err());
    assert!(s.execute("lut.bakeGrade", json!({"path": path(&d, "g.cube"), "size": 17})).is_err());
}

#[test]
fn the_user_lut_folder_lists_luts_and_using_one_copies_it_into_the_project() {
    let (mut s, clip) = demo();
    let d = dir("folder");
    std::fs::create_dir_all(d.join("vendor")).unwrap();
    let cube = cfa4_color::Lut::from_cube(cfa4_color::Lut3d::from_fn(5, |c| [c[2], c[1], c[0]])).to_cube();
    std::fs::write(d.join("vendor/swap.cube"), cube).unwrap();
    std::fs::write(d.join("readme.txt"), "x").unwrap();
    image::RgbImage::new(10, 10).save(d.join("photo.png")).unwrap();
    image::RgbImage::new(64, 64).save(d.join("black.png")).unwrap();
    assert_eq!(s.execute("lut.folder", json!({"wait": true})).unwrap()["luts"], json!([]), "no folder set");
    s.execute("prefs.set", json!({"key": "color.lutFolder", "value": d.to_string_lossy()})).unwrap();
    let r = s.execute("lut.folder", json!({"wait": true})).unwrap();
    let names: Vec<&str> = r["luts"].as_array().unwrap().iter().filter_map(|l| l["name"].as_str()).collect();
    assert_eq!(names, ["black", "vendor/swap"], "{r}");
    assert!(s.project.luts.is_empty(), "listing copies nothing");
    let r = s.execute("lumetri.setInputLut", json!({"clip": clip.0, "path": r["luts"][1]["path"]})).unwrap();
    assert_eq!(r["name"], json!("swap"));
    assert_eq!(s.project.luts.len(), 1);
}

/// C7: a command that writes a file is not a read-only query (agents need approval for it).
#[test]
fn the_colour_exports_are_writing_commands_that_leave_the_project_alone() {
    for id in ["lut.export", "lut.exportHald", "lut.bakeGrade", "cdl.export"] {
        let spec = crate::commands::find(id).unwrap();
        assert!(spec.journal && !spec.meta().read_only, "{id}");
    }
    let d = std::env::temp_dir().join(format!("cfa4-c7-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut s = Session::default();
    let (revision, undo, dirty) = (s.revision, s.history.undo.len(), s.is_dirty());
    s.execute("lut.exportHald", json!({"path": d.join("identity.png").to_string_lossy(), "level": 2})).unwrap();
    assert_eq!((s.revision, s.history.undo.len(), s.is_dirty()), (revision, undo, dirty));
    std::fs::remove_dir_all(&d).unwrap();
}
