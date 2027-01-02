//! `lens.importCalibration`: a calibration file fills in the Lens Distortion effect, in one undo
//! step, and a refused file changes nothing.

use super::*;
use serde_json::json;
use std::path::PathBuf;

const GOOD: &str = r#"{"image_width":3840,"image_height":2160,
    "camera_matrix":[[3000.0,0,1930.0],[0,3000.0,1075.0],[0,0,1]],
    "dist_coeffs":[-0.25,0.08,0.001,-0.002,-0.01]}"#;

fn demo() -> (Session, u64) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let clip = s.active_sequence().unwrap().video_tracks[0].items[1].id.0;
    s.execute("effects.apply", json!({"clips": [clip], "effect": "lens_distortion"})).unwrap();
    (s, clip)
}

fn file(name: &str, body: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cfa4-lens-cal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn value(s: &mut Session, clip: u64, param: &str) -> Value {
    let v = s.execute("effects.inspect", json!({"clip": clip})).unwrap();
    let e = v["effects"].as_array().unwrap().iter().find(|e| e["effect"] == "lens_distortion").unwrap();
    e["params"].as_array().unwrap().iter().find(|p| p["id"] == param).unwrap()["value"].clone()
}

fn import(s: &mut Session, clip: u64, path: &std::path::Path) -> Result<Value> {
    s.execute("lens.importCalibration", json!({"clip": clip, "path": path.to_str().unwrap()}))
}

#[test]
fn imports_the_coefficients_focal_length_and_principal_point() {
    let (mut s, clip) = demo();
    let width = f64::from(s.active_sequence().unwrap().settings.width);
    let r = import(&mut s, clip, &file("good.json", GOOD)).unwrap();
    let scale = width / 3840.0;
    assert_eq!(value(&mut s, clip, "model"), json!(1));
    for (param, want) in [("k1", -0.25), ("k2", 0.08), ("k3", -0.01), ("p1", 0.001), ("p2", -0.002)] {
        let got = value(&mut s, clip, param).as_f64().unwrap();
        assert!((got - want).abs() < 1e-6, "{param}: {got}");
    }
    let focal = value(&mut s, clip, "focal").as_f64().unwrap();
    assert!((focal - 3000.0 * scale).abs() < 1e-3, "{focal}");
    let pp = value(&mut s, clip, "principal_point");
    assert!((pp[0].as_f64().unwrap() - 1930.0 * scale).abs() < 1e-3 && (pp[1].as_f64().unwrap() - 1075.0 * scale).abs() < 1e-3, "{pp}");
    assert!(r["effect"].is_u64(), "{r}");
    assert!(r["warnings"].as_array().unwrap().is_empty(), "{r}");
}

#[test]
fn the_whole_import_is_one_undo_step() {
    let (mut s, clip) = demo();
    import(&mut s, clip, &file("undo.json", GOOD)).unwrap();
    assert_eq!(value(&mut s, clip, "model"), json!(1));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(value(&mut s, clip, "model"), json!(0));
    assert_eq!(value(&mut s, clip, "k1").as_f64(), Some(0.0));
    assert_eq!(value(&mut s, clip, "focal").as_f64(), Some(0.0));
}

#[test]
fn warns_about_what_it_cannot_apply() {
    let (mut s, clip) = demo();
    let body = r#"{"camera_matrix":[[900,0,10],[0,1000,20],[0,0,1]],"dist_coeffs":[0.1,0,0,0,0,0.5,0,0]}"#;
    let r = import(&mut s, clip, &file("warn.json", body)).unwrap();
    let w: Vec<String> = r["warnings"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    assert_eq!(w.len(), 3, "{w:?}");
    // no image size: taken as sequence pixels
    assert_eq!(value(&mut s, clip, "focal").as_f64(), Some(900.0));
}

#[test]
fn a_refused_file_changes_nothing() {
    let (mut s, clip) = demo();
    let cases = [
        file("empty.json", ""),
        file("nan.json", r#"{"camera_matrix":[[1,0,0],[0,1,0],[0,0,1]],"dist_coeffs":[1e999,0,0,0]}"#),
        file("huge_k.json", r#"{"camera_matrix":[[1,0,0],[0,1,0],[0,0,1]],"dist_coeffs":[50,0,0,0]}"#),
        file("size.json", &" ".repeat(300 * 1024)),
        file("bin.json", "\u{0}"),
        PathBuf::from("/nonexistent/lens.json"),
        std::env::temp_dir(),
    ];
    for c in &cases {
        assert!(import(&mut s, clip, c).is_err(), "{c:?}");
    }
    assert_eq!(value(&mut s, clip, "model"), json!(0));
    // a focal length that does not fit once scaled to the sequence
    let big = file("big.json", r#"{"image_width":1,"image_height":1,"camera_matrix":[[90000,0,0],[0,90000,0],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#);
    assert!(import(&mut s, clip, &big).is_err());
    assert_eq!(value(&mut s, clip, "model"), json!(0));
    let _ = std::fs::write(std::env::temp_dir().join("x"), "");
}

#[test]
fn needs_a_lens_distortion_effect_and_a_path() {
    let (mut s, clip) = demo();
    let f = file("ok.json", GOOD);
    let other = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
    assert!(import(&mut s, other, &f).is_err(), "a clip without the effect");
    assert!(s.execute("lens.importCalibration", json!({"clip": clip})).is_err());
    assert!(s.execute("lens.importCalibration", json!({"path": f.to_str().unwrap()})).is_err());
    assert!(s.execute("lens.importCalibration", json!({"clip": clip, "effect": 99, "path": f.to_str().unwrap()})).is_err());
    assert!(s.execute("lens.importCalibration", json!({"clip": clip, "effect": "x", "path": f.to_str().unwrap()})).is_err());
    // an effect that is not a lens distortion
    s.execute("effects.apply", json!({"clips": [clip], "effect": "gaussian_blur"})).unwrap();
    let n = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects.len();
    assert!(s.execute("lens.importCalibration", json!({"clip": clip, "effect": n - 1, "path": f.to_str().unwrap()})).is_err());
}

#[test]
fn the_imported_model_reaches_the_render() {
    use cfa4_render::{
        Image,
        effects::{FxCtx, apply},
    };
    let (mut s, clip) = demo();
    // a barrel lens (k1 < 0) in a 64 px frame: the corners move, the centre stays
    import(
        &mut s,
        clip,
        &file("render.json", r#"{"image_width":64,"image_height":64,"camera_matrix":[[40,0,32],[0,40,32],[0,0,1]],"dist_coeffs":[-0.3,0,0,0]}"#),
    )
    .unwrap();
    let e =
        s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap().1.effects.iter().find(|e| e.effect == "lens_distortion").unwrap().clone();
    let mut img = Image::filled(64, 64, [0.0, 0.0, 0.0, 1.0]);
    for y in 0..64 {
        for x in 0..64 {
            let i = (y * 64 + x) * 4;
            img.px[i..i + 4].copy_from_slice(&[x as f32 / 63.0, y as f32 / 63.0, 0.0, 1.0]);
        }
    }
    let before = img.clone();
    let px_scale = 64.0 / s.active_sequence().unwrap().settings.width as f32;
    let cx = FxCtx {
        t: cfa4_time::Tick::ZERO,
        px_scale,
        mask_scale: px_scale,
        seconds: 0.0,
        timecode: "",
        clip_name: "",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    apply(&mut img, &e, &cx);
    assert_ne!(img.get(6, 6), before.get(6, 6), "the corner moved");
}
