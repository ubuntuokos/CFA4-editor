//! `paint.addPatch` and the AI brush source (CFA4-IMAGE-INTELLIGENCE-001 K5).

use serde_json::{Value, json};

use crate::Session;

/// A session with the demo project and its own data folder (so its own media cache).
fn demo(tag: &str) -> (Session, u64, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("cfa4-paint-ai-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session { prefs_path: Some(dir.join("preferences.json")), ..Session::default() };
    s.execute("file.openDemoProject", json!({})).unwrap();
    let item = &s.active_sequence().unwrap().video_tracks[0].items[1];
    let (clip, start) = (item.id.0, item.start.0);
    s.execute("playhead.set", json!({"time": start})).unwrap();
    (s, clip, dir)
}

fn png(dir: &std::path::Path, rgb: [u8; 3]) -> String {
    let path = dir.join("result.png");
    let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    img.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn listed(s: &mut Session, clip: u64) -> Value {
    s.execute("paint.list", json!({"clip": clip})).unwrap()
}

#[test]
fn a_patch_survives_saving_and_its_removal_restores_the_picture() {
    let (mut s, clip, dir) = demo("save");
    let before = s.render_program(0.5).unwrap();
    let file = png(&dir, [255, 0, 255]);
    let params = json!({"clip": clip, "file": file, "x": 100, "y": 100, "model": "lama", "modelVersion": "1", "range": "clip"});
    let r = s.execute("paint.addPatch", params).unwrap();
    let painted = s.render_program(0.5).unwrap();
    assert_ne!(painted, before, "the patch is visible");
    let l = listed(&mut s, clip);
    assert_eq!(l["strokes"][0]["tool"], "patch");
    assert_eq!(l["strokes"][0]["patch"]["model"], "lama");
    assert_eq!(l["strokes"][0]["missing"], false);

    // the project holds the reference: the picture is the same after reopening
    std::fs::remove_file(&file).unwrap();
    let proj = dir.join("p.cfa4proj");
    s.execute("file.saveAs", json!({"path": proj.to_string_lossy()})).unwrap();
    s.execute("file.open", json!({"path": proj.to_string_lossy()})).unwrap();
    assert_eq!(s.render_program(0.5).unwrap(), painted);

    s.execute("paint.removeStroke", json!({"clip": clip, "id": r["id"]})).unwrap();
    assert_eq!(s.render_program(0.5).unwrap(), before);
    s.execute("edit.undo", json!({})).unwrap();

    // a lost file is reported, and the picture is left alone
    let kept = s.media_cache_dir().unwrap().join("AiPatches").join(format!("{}.png", r["sha256"].as_str().unwrap()));
    std::fs::remove_file(kept).unwrap();
    assert_eq!(listed(&mut s, clip)["strokes"][0]["missing"], true);
    assert_eq!(s.render_program(0.5).unwrap(), before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bad_patches_are_refused() {
    let (mut s, clip, dir) = demo("bad");
    let good = png(&dir, [1, 2, 3]);
    let text = dir.join("not.png");
    std::fs::write(&text, b"hello").unwrap();
    let base = json!({"clip": clip, "file": good, "x": 0, "y": 0, "model": "m", "modelVersion": "1"});
    for (key, value) in [
        ("file", json!(text.to_string_lossy())),
        ("file", json!(dir.join("absent.png").to_string_lossy())),
        ("x", json!("left")),
        ("model", json!("")),
        ("modelVersion", json!("v".repeat(201))),
        ("settings", json!(1)),
        ("opacity", json!(2)),
    ] {
        let mut p = base.clone();
        p[key] = value;
        assert!(s.execute("paint.addPatch", p).is_err(), "{key}");
    }
    assert!(listed(&mut s, clip)["strokes"].as_array().unwrap().is_empty(), "refusals change nothing");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_ai_brush_reads_another_media_item() {
    let (mut s, clip, dir) = demo("brush");
    let before = s.render_program(0.5).unwrap();
    let sources = listed(&mut s, clip)["sources"].as_array().unwrap().clone();
    let (_, it) = s.active_sequence().unwrap().find_item(cfa4_project::ClipId(clip)).unwrap();
    let own = it.item.0;
    assert!(sources.iter().all(|m| m["id"] != own), "not the clip's own media");
    let other = sources[0]["id"].as_u64().unwrap();
    let centre = [960, 540];
    s.execute("paint.addStroke", json!({"clip": clip, "points": [centre], "size": 400, "hardness": 1, "sourceMedia": other, "range": "clip"})).unwrap();
    assert_ne!(s.render_program(0.5).unwrap(), before, "the other picture shows where painted");
    let stroke = &listed(&mut s, clip)["strokes"][0];
    assert_eq!(
        (stroke["clone"]["media"].clone(), stroke["clone"]["source"].clone(), stroke["missing"].clone()),
        (json!(other), json!([960.0, 540.0]), json!(false))
    );
    for bad in [json!(999_999), json!("x")] {
        assert!(s.execute("paint.addStroke", json!({"clip": clip, "points": [centre], "sourceMedia": bad})).is_err());
    }
    let _ = std::fs::remove_dir_all(dir);
}
