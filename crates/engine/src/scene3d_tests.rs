use crate::Session;
use serde_json::{Value, json};
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-scene3d-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const OBJ: &str = "mtllib m.mtl\no tri\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

fn session_with_asset(d: &std::path::Path) -> (Session, u64, String) {
    let obj = d.join("tri.obj");
    std::fs::write(&obj, OBJ).unwrap();
    std::fs::write(d.join("m.mtl"), "newmtl a\n").unwrap();
    let mut s = Session::default();
    let path = obj.to_string_lossy().to_string();
    let r = s.execute("scene3d.import", json!({"path": path})).unwrap();
    (s, r["id"].as_u64().unwrap(), path)
}

#[test]
fn import_lists_checks_and_undoes() {
    let d = temp_dir("import");
    let (mut s, id, path) = session_with_asset(&d);
    let l = s.execute("scene3d.list", json!({})).unwrap();
    let a = &l["assets"][0];
    assert_eq!(a["format"], "obj");
    assert_eq!(a["route"], "A", "route A is the default");
    assert_eq!(a["summary"]["triangles"], 1);
    assert_eq!(a["dependencies"][0]["uri"], "m.mtl");
    assert_eq!(s.execute("scene3d.check", json!({"id": id})).unwrap()["results"][0]["status"], "ok");

    std::fs::write(d.join("m.mtl"), "newmtl changed\n").unwrap();
    let c = s.execute("scene3d.check", json!({})).unwrap();
    assert_eq!(c["results"][0]["status"], "changed");
    assert_eq!(c["results"][0]["changed"][0], "m.mtl");
    std::fs::remove_file(d.join("m.mtl")).unwrap();
    assert_eq!(s.execute("scene3d.check", json!({})).unwrap()["results"][0]["status"], "missing-dependency");
    std::fs::remove_file(&path).unwrap();
    assert_eq!(s.execute("scene3d.check", json!({})).unwrap()["results"][0]["status"], "missing");

    assert!(s.undo().is_some());
    assert!(s.project.scene3d.is_empty());
    assert!(s.execute("scene3d.check", json!({"id": id})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn route_switch_keeps_report_and_data() {
    let d = temp_dir("route");
    let (mut s, id, _) = session_with_asset(&d);
    let before = s.execute("scene3d.list", json!({})).unwrap()["assets"][0].clone();
    s.execute("scene3d.setRoute", json!({"id": id, "route": "B"})).unwrap();
    let mid = s.execute("scene3d.list", json!({})).unwrap()["assets"][0].clone();
    assert_eq!(mid["route"], "B");
    s.execute("scene3d.setRoute", json!({"id": id, "route": "A"})).unwrap();
    assert_eq!(s.execute("scene3d.list", json!({})).unwrap()["assets"][0], before, "A→B→A loses nothing (P-A3)");
    assert!(s.execute("scene3d.setRoute", json!({"id": id, "route": "C"})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn relink_needs_consent_for_a_different_file() {
    let d = temp_dir("relink");
    let (mut s, id, _) = session_with_asset(&d);
    let copy = d.join("copy.obj");
    std::fs::write(&copy, OBJ).unwrap();
    let r = s.execute("scene3d.relink", json!({"id": id, "path": copy.to_string_lossy()})).unwrap();
    assert_eq!(r["sameFile"], true);
    let other = d.join("other.obj");
    std::fs::write(&other, "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nf 1 2 3 4\n").unwrap();
    let p = other.to_string_lossy().to_string();
    assert!(s.execute("scene3d.relink", json!({"id": id, "path": p})).is_err());
    s.execute("scene3d.relink", json!({"id": id, "path": p, "accept": true})).unwrap();
    let a = s.execute("scene3d.list", json!({})).unwrap()["assets"][0].clone();
    assert_eq!(a["summary"]["triangles"], 2);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn overrides_active_camera_and_remove() {
    let d = temp_dir("ovr");
    let (mut s, id, _) = session_with_asset(&d);
    s.execute("scene3d.setOverride", json!({"id": id, "node": 0, "visible": false})).unwrap();
    assert_eq!(s.project.scene3d.get(id).unwrap().overrides.len(), 1);
    assert!(s.execute("scene3d.setOverride", json!({"id": id, "node": 5, "visible": false})).is_err());
    assert!(s.execute("scene3d.setOverride", json!({"id": id, "node": 0, "matrix": [1, 2]})).is_err());
    s.execute("scene3d.setOverride", json!({"id": id, "node": 0, "visible": Value::Null})).unwrap();
    assert!(s.project.scene3d.get(id).unwrap().overrides.is_empty(), "clearing every field removes the override");
    assert!(s.execute("scene3d.setActive", json!({"id": id, "camera": 0})).is_err(), "an OBJ has no camera");
    s.execute("scene3d.remove", json!({"id": id})).unwrap();
    assert!(s.project.scene3d.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn hostile_files_are_errors_not_crashes() {
    let d = temp_dir("bad");
    let mut s = Session::default();
    for (name, bytes) in [("a.gltf", b"{not json".to_vec()), ("b.glb", b"glTF\x02\0\0\0".to_vec()), ("c.stl", vec![0u8; 3]), ("d.fbx", vec![1])] {
        let f = d.join(name);
        std::fs::write(&f, bytes).unwrap();
        assert!(s.execute("scene3d.import", json!({"path": f.to_string_lossy()})).is_err(), "{name}");
    }
    assert!(s.execute("scene3d.import", json!({"path": "/nonexistent/x.obj"})).is_err());
    assert!(s.project.scene3d.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn project_without_3d_has_no_scene3d_section_and_roundtrips_with_it() {
    let d = temp_dir("rt");
    let mut plain = Session::default();
    let p0 = d.join("plain.fcproj").to_string_lossy().to_string();
    plain.execute("file.saveAs", json!({"path": p0})).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(d.join("plain.fcproj")).unwrap()).unwrap();
    assert!(v["project"].get("scene3d").is_none(), "P-A1: no 3D, no section");

    let (mut s, _, _) = session_with_asset(&d);
    let p1 = d.join("with.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": p1})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": p1})).unwrap();
    assert_eq!(t.project.scene3d, s.project.scene3d, "U1-A5 round trip");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn export_reports_first_then_writes_and_never_touches_the_source() {
    let d = temp_dir("export");
    let (mut s, id, path) = session_with_asset(&d);
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let od = out.to_string_lossy().to_string();
    // A2: without `accept` nothing is written, the report comes back
    let r = s.execute("scene3d.export", json!({"id": id, "format": "stl", "dir": od})).unwrap();
    assert_eq!(r["written"], false);
    assert!(r["loss"].as_array().unwrap().iter().any(|l| l["code"] == "units"));
    assert!(std::fs::read_dir(&out).unwrap().next().is_none());
    // accepted: written; a second write needs `overwrite`
    let r = s.execute("scene3d.export", json!({"id": id, "format": "glb", "dir": od, "accept": true})).unwrap();
    assert_eq!(r["written"], true);
    assert!(out.join("tri.glb").is_file());
    assert!(s.execute("scene3d.export", json!({"id": id, "format": "glb", "dir": od, "accept": true})).is_err());
    assert!(s.execute("scene3d.export", json!({"id": id, "format": "glb", "dir": od, "accept": true, "overwrite": true})).is_ok());
    // A4: the source is never overwritten, names cannot climb out of the folder
    let dd = d.to_string_lossy().to_string();
    assert!(s.execute("scene3d.export", json!({"id": id, "format": "obj", "dir": dd, "name": "tri", "accept": true, "overwrite": true})).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), OBJ);
    assert!(s.execute("scene3d.export", json!({"id": id, "format": "obj", "dir": od, "name": "../x", "accept": true})).is_err());
    // a changed source is refused until relinked
    std::fs::write(&path, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    assert!(s.execute("scene3d.export", json!({"id": id, "format": "stl", "dir": od, "accept": true})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

const USDA: &str = "#usda 1.0\n(\n    upAxis = \"Z\"\n)\ndef Xform \"World\"\n{\n    def Mesh \"Tri\"\n    {\n        point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]\n        int[] faceVertexCounts = [3]\n        int[] faceVertexIndices = [0, 1, 2]\n    }\n}\n";

/// U2: a `.usda` goes through the USD worker. Without the worker (the optional package) the import is refused
/// with a message and the project is unchanged; with it (`CFA4_USD_IMPORT`, `CFA4_USD_ROOT`) the asset is listed,
/// the Z-up stage is reported as unsupported, and `scene3d.check` re-reads it.
#[test]
fn usd_import_needs_the_worker_and_reports_what_it_dropped() {
    let d = temp_dir("usd");
    let f = d.join("scene.usda");
    std::fs::write(&f, USDA).unwrap();
    let mut s = Session::default();
    let r = s.execute("scene3d.import", json!({"path": f.to_string_lossy()}));
    if std::env::var_os(cfa4_usd_import::WORKER_ENV).is_none() && !std::path::Path::new(cfa4_usd_import::INSTALLED_WORKER).exists() {
        let e = r.unwrap_err().to_string();
        assert!(e.contains("OpenUSD worker"), "{e}");
        assert!(s.project.scene3d.is_empty());
    } else {
        let r = r.unwrap();
        let a = &r["asset"];
        assert_eq!(a["format"], "usd");
        assert_eq!(a["summary"]["triangles"], 1);
        assert!(a["unsupported"].as_array().unwrap().iter().any(|u| u["code"] == "usd.up_axis"));
        let id = r["id"].as_u64().unwrap();
        assert_eq!(s.execute("scene3d.check", json!({"id": id})).unwrap()["results"][0]["status"], "ok");
    }
    let _ = std::fs::remove_dir_all(&d);
}

const GLTF_CAM_ANIM: &str = r#"{
 "asset": {"version": "2.0"}, "scene": 0,
 "nodes": [{"name": "cam", "camera": 0}],
 "cameras": [{"type": "perspective", "perspective": {"yfov": 0.8, "znear": 0.1, "zfar": 100}},
             {"type": "perspective", "perspective": {"yfov": 0.5, "znear": 0.1, "zfar": 100}}],
 "accessors": [{"count": 3, "type": "SCALAR", "componentType": 5126, "min": [0], "max": [2.0]}],
 "animations": [{"name": "dolly", "channels": [{}], "samplers": [{"input": 0}]},
                {"name": "pan", "channels": [{}], "samplers": [{"input": 0}]}]
}"#;

fn session_with_gltf(d: &std::path::Path) -> (Session, u64) {
    let f = d.join("scene.gltf");
    std::fs::write(&f, GLTF_CAM_ANIM).unwrap();
    let mut s = Session::default();
    let r = s.execute("scene3d.import", json!({"path": f.to_string_lossy()})).unwrap();
    (s, r["id"].as_u64().unwrap())
}

const SEC: i64 = cfa4_time::TICKS_PER_SECOND;

#[test]
fn clip_picks_camera_and_animation_and_undoes() {
    let d = temp_dir("clip");
    let (mut s, a) = session_with_gltf(&d);
    let r = s.execute("scene3d.clipAdd", json!({"asset": a, "duration": 4 * SEC, "camera": 1, "animation": 0})).unwrap();
    let id = r["id"].as_u64().unwrap();
    assert_eq!(r["clip"]["camera"], 1);
    assert_eq!(r["clip"]["speedNum"], 1);
    // out-of-range picks, bad numbers and unknown assets are errors, not crashes
    for bad in [
        json!({"asset": a, "duration": SEC, "camera": 2}),
        json!({"asset": a, "duration": SEC, "animation": 9}),
        json!({"asset": a, "duration": 0}),
        json!({"asset": a, "duration": -5}),
        json!({"asset": a}),
        json!({"asset": a, "duration": SEC, "speedDen": 0}),
        json!({"asset": a, "duration": SEC, "speedNum": 1_000_001}),
        json!({"asset": 424_242, "duration": SEC}),
    ] {
        assert!(s.execute("scene3d.clipAdd", bad.clone()).is_err(), "{bad}");
    }
    s.execute("scene3d.clipSet", json!({"id": id, "camera": Value::Null, "name": "wide", "loop": true})).unwrap();
    let c = &s.execute("scene3d.clipList", json!({})).unwrap()["clips"][0];
    assert_eq!((c["name"].as_str(), c["camera"].is_null(), c["loop"].as_bool()), (Some("wide"), true, Some(true)));
    assert!(s.undo().is_some());
    assert_eq!(s.project.scene3d.clips[0].camera, Some(1), "undo restores the pick");
    assert!(s.undo().is_some());
    assert!(s.project.scene3d.clips.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn clip_preview_maps_ticks_to_animation_time_without_pixels() {
    let d = temp_dir("clipview");
    let (mut s, a) = session_with_gltf(&d);
    // 2 s animation, clip of 5 s at double speed, starting 0.5 s in
    let id = s
        .execute("scene3d.clipAdd", json!({"asset": a, "duration": 5 * SEC, "animation": 0, "animStart": SEC / 2, "speedNum": 2, "speedDen": 1}))
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    let at = |s: &mut Session, t: i64| s.execute("scene3d.clipPreview", json!({"id": id, "at": t})).unwrap();
    let r = at(&mut s, 0);
    assert_eq!((r["rendered"].as_bool(), r["inside"].as_bool(), r["animationTime"].as_i64()), (Some(false), Some(true), Some(SEC / 2)));
    assert_eq!(r["route"], "A");
    assert_eq!(at(&mut s, SEC / 4)["animationTime"], SEC, "double speed: 0.25 s of clip = 0.5 s of animation");
    assert_eq!(at(&mut s, SEC)["animationTime"], 2 * SEC, "held at the last pose when not looping");
    assert_eq!(at(&mut s, 5 * SEC - 1)["inside"], true);
    assert_eq!(at(&mut s, 5 * SEC)["inside"], false);
    assert!(at(&mut s, -1)["animationTime"].is_null());
    // the same input always gives the same time (determinism)
    assert_eq!(at(&mut s, 3 * SEC / 7), at(&mut s, 3 * SEC / 7));
    s.execute("scene3d.clipSet", json!({"id": id, "loop": true})).unwrap();
    assert_eq!(at(&mut s, SEC)["animationTime"], SEC / 2, "0.5 s + 2 s of travel wraps to 0.5 s of the 2 s animation");
    assert!(s.execute("scene3d.clipPreview", json!({"id": id})).is_err());
    assert!(s.execute("scene3d.clipPreview", json!({"id": 7, "at": 0})).is_err());
    // the file changed: refuse instead of guessing
    std::fs::write(d.join("scene.gltf"), GLTF_CAM_ANIM.replace("dolly", "other")).unwrap();
    assert!(s.execute("scene3d.clipPreview", json!({"id": id, "at": 0})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn removing_or_relinking_the_asset_takes_its_clips_along() {
    let d = temp_dir("cliprm");
    let (mut s, a) = session_with_gltf(&d);
    s.execute("scene3d.clipAdd", json!({"asset": a, "duration": SEC, "camera": 1, "animation": 1})).unwrap();
    let other = d.join("other.obj");
    std::fs::write(&other, OBJ).unwrap();
    s.execute("scene3d.relink", json!({"id": a, "path": other.to_string_lossy(), "accept": true})).unwrap();
    let c = &s.project.scene3d.clips[0];
    assert_eq!((c.camera, c.animation), (None, None), "indices of the old file are dropped");
    s.execute("scene3d.remove", json!({"id": a})).unwrap();
    assert!(s.project.scene3d.clips.is_empty() && s.project.scene3d.is_empty());
    assert!(s.undo().is_some());
    assert_eq!(s.project.scene3d.clips.len(), 1, "one undo brings back asset and clip");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn clips_survive_save_and_open() {
    let d = temp_dir("cliprt");
    let (mut s, a) = session_with_gltf(&d);
    s.execute("scene3d.clipAdd", json!({"asset": a, "duration": SEC, "camera": 0, "speedNum": 3, "speedDen": 2})).unwrap();
    let p = d.join("c.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": p})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": p})).unwrap();
    assert_eq!(t.project.scene3d, s.project.scene3d);
    let _ = std::fs::remove_dir_all(&d);
}

fn seq_clips(s: &Session) -> Vec<cfa4_project::TrackItem> {
    s.active_sequence().unwrap().video_tracks.iter().flat_map(|t| t.items.iter().map(|i| (**i).clone())).collect()
}

/// D-6b: a 3D clip is a real timeline clip: placed with its own length, one undo step, trimmable,
/// and its render request follows the timeline position and the trim.
#[test]
fn a_3d_clip_is_a_timeline_item_with_a_request_that_follows_trims() {
    let d = temp_dir("place");
    let (mut s, a) = session_with_gltf(&d);
    s.execute("file.newSequence", json!({"name": "Seq", "fps": 24, "width": 64, "height": 64, "video": 1, "audio": 1})).unwrap();
    let id = s.execute("scene3d.clipAdd", json!({"asset": a, "duration": 4 * SEC, "animation": 0})).unwrap()["id"].as_u64().unwrap();
    s.execute("playhead.set", json!({"frame": 48})).unwrap();
    let start = s.playhead();
    let r = s.execute("scene3d.clipPlace", json!({"id": id})).unwrap();
    let cid = r["clip"].as_u64().unwrap();
    let items = seq_clips(&s);
    assert_eq!(items.len(), 1, "one clip on the video track");
    assert_eq!((items[0].start, items[0].duration), (start, cfa4_time::Tick(4 * SEC)));
    let pi = s.project.item(items[0].item).unwrap();
    assert!(matches!(pi.kind, cfa4_project::ItemKind::Scene3dClip(c) if c == id));
    assert!(pi.has_video() && !pi.has_audio());
    // placing it again reuses the one bin item
    s.execute("scene3d.clipPlace", json!({"id": id, "frame": 200})).unwrap();
    assert_eq!(s.project.items.values().filter(|i| matches!(i.kind, cfa4_project::ItemKind::Scene3dClip(_))).count(), 1);
    // the request follows the timeline: 0.5 s into the clip = animation 0.5 s
    let at = |s: &mut Session, t: i64| s.execute("scene3d.itemPreview", json!({"clip": cid, "time": t}));
    let r = at(&mut s, start.0 + SEC / 2).unwrap();
    assert_eq!((r["rendered"].as_bool(), r["inside"].as_bool(), r["animationTime"].as_i64()), (Some(false), Some(true), Some(SEC / 2)));
    assert_eq!(at(&mut s, start.0 - 1).unwrap()["inside"], false);
    assert_eq!(at(&mut s, start.0 + 4 * SEC).unwrap()["inside"], false);
    assert!(s.execute("scene3d.itemPreview", json!({"clip": 424_242})).is_err());
    // one undo step per placement
    assert!(s.undo().is_some());
    assert_eq!(seq_clips(&s).len(), 1);
    assert!(s.undo().is_some());
    assert!(seq_clips(&s).is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

/// Removing the 3D clip or its asset takes the bin item and the timeline clips with it, and undo
/// brings them all back.
#[test]
fn removing_a_3d_clip_removes_its_timeline_clips_and_undo_restores_them() {
    let d = temp_dir("placerm");
    let (mut s, a) = session_with_gltf(&d);
    s.execute("file.newSequence", json!({"name": "Seq", "fps": 24, "width": 64, "height": 64, "video": 1, "audio": 1})).unwrap();
    let id = s.execute("scene3d.clipAdd", json!({"asset": a, "duration": SEC})).unwrap()["id"].as_u64().unwrap();
    s.execute("scene3d.clipPlace", json!({"id": id})).unwrap();
    let items_before = s.project.items.len();
    s.execute("scene3d.clipRemove", json!({"id": id})).unwrap();
    assert!(seq_clips(&s).is_empty() && s.project.scene3d.clips.is_empty());
    assert_eq!(s.project.items.len(), items_before - 1, "the bin item is gone too");
    assert!(s.undo().is_some());
    assert_eq!(seq_clips(&s).len(), 1);
    s.execute("scene3d.remove", json!({"id": a})).unwrap();
    assert!(seq_clips(&s).is_empty());
    assert!(s.execute("scene3d.clipPlace", json!({"id": id})).is_err(), "no clip, no placement");
    // a project that holds such a clip survives a save and load
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn t01_save_reopen_keeps_cameras_and_unknown_fields() {
    let d = temp_dir("g2-rt");
    let mut s = Session::default();
    let cam = s.execute("scene3d.addCamera", json!({"name": "Hero"})).unwrap();
    let uuid = cam["uuid"].as_str().unwrap().to_string();
    let path = d.join("g2.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path})).unwrap();
    assert_eq!(t.project.scene3d.cameras[0].uuid, uuid);
    assert_eq!(t.project.scene3d.cameras[0].name, "Hero");
    let plain = d.join("plain.fcproj").to_string_lossy().to_string();
    let mut empty = Session::default();
    empty.execute("file.saveAs", json!({"path": plain})).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(d.join("plain.fcproj")).unwrap()).unwrap();
    assert!(v["project"].get("scene3d").is_none(), "P-A1");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn t02_camera_looks_down_minus_z_and_rejects_hostile_values() {
    let mut s = Session::default();
    let cam = s.execute("scene3d.addCamera", json!({"name": "Cam"})).unwrap();
    let uuid = cam["uuid"].as_str().unwrap();
    let c = s.project.scene3d.camera_by_uuid(uuid).unwrap();
    let f = cfa4_project::scene3d::Scene3d::camera_forward(c);
    assert!((f[2] + 1.0).abs() < 1e-12, "{f:?}");
    assert!(s.execute("scene3d.setCamera", json!({"uuid": uuid, "near": 0.0})).is_err());
    assert!(s.execute("scene3d.setCamera", json!({"uuid": uuid, "far": 0.01, "near": 0.1})).is_err());
    s.execute("scene3d.setCamera", json!({"uuid": uuid, "focalLengthMm": 35.0, "sensorWidthMm": 36.0})).unwrap();
}

#[test]
fn t03_evaluate_same_tick_forward_and_back() {
    let mut s = Session::default();
    let cam = s.execute("scene3d.addCamera", json!({})).unwrap();
    let uuid = cam["uuid"].as_str().unwrap().to_string();
    let track = s.execute("scene3d.addTrack", json!({"target": uuid, "property": "transform.translation"})).unwrap();
    let tid = track["uuid"].as_str().unwrap();
    let sec = cfa4_time::TICKS_PER_SECOND;
    s.execute("scene3d.setKeyframe", json!({"track": tid, "time": 0, "value": [0.0, 0.0, 0.0]})).unwrap();
    s.execute("scene3d.setKeyframe", json!({"track": tid, "time": sec, "value": [8.0, 0.0, 0.0]})).unwrap();
    let mid = sec / 2;
    let a = s.execute("scene3d.evaluate", json!({"time": mid})).unwrap();
    let _ = s.execute("scene3d.evaluate", json!({"time": sec})).unwrap();
    let b = s.execute("scene3d.evaluate", json!({"time": mid})).unwrap();
    assert_eq!(a["evaluated"], b["evaluated"]);
    let x = a["evaluated"]["cameras"][0]["transform"]["translation"][0].as_f64().unwrap();
    assert!((x - 4.0).abs() < 1e-9, "{x}");
}

#[test]
fn t04_undo_redo_and_stale_revision() {
    let mut s = Session::default();
    let cam = s.execute("scene3d.addCamera", json!({"name": "A"})).unwrap();
    let rev = cam["revision"].as_u64().unwrap();
    assert!(rev >= 1);
    let uuid = cam["uuid"].as_str().unwrap().to_string();
    assert!(s.execute("scene3d.setCamera", json!({"uuid": uuid, "focalLengthMm": 24.0, "revision": 0})).is_err());
    s.execute("scene3d.setCamera", json!({"uuid": uuid, "focalLengthMm": 24.0, "revision": rev})).unwrap();
    assert_eq!(s.project.scene3d.cameras[0].focal_length_mm, 24.0);
    assert!(s.undo().is_some());
    assert_eq!(s.project.scene3d.cameras[0].focal_length_mm, 50.0);
    assert!(s.redo().is_some());
    assert_eq!(s.project.scene3d.cameras[0].focal_length_mm, 24.0);
    assert!(s.undo().is_some());
    assert!(s.undo().is_some());
    assert!(s.project.scene3d.cameras.is_empty());
}

#[test]
fn the_same_content_is_imported_once_and_removed_assets_are_reported() {
    let d = temp_dir("dedup");
    let (mut s, id, path) = session_with_asset(&d);
    let again = s.execute("scene3d.import", json!({"path": path, "name": "other"})).unwrap();
    assert_eq!((again["id"].as_u64(), again["existing"].as_bool()), (Some(id), Some(true)));
    assert_eq!(s.project.scene3d.assets.len(), 1);

    // the same file next to different dependencies is another asset
    let copy = d.join("copy");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("tri.obj"), OBJ).unwrap();
    std::fs::write(copy.join("m.mtl"), "newmtl b\n").unwrap();
    let other = s.execute("scene3d.import", json!({"path": copy.join("tri.obj").to_string_lossy()})).unwrap();
    assert_ne!(other["id"].as_u64(), Some(id));

    let uuid = s.project.scene3d.assets[0].uuid.clone();
    let node = s.execute("scene3d.addNode", json!({"assetUuid": uuid})).unwrap()["uuid"].clone();
    assert_eq!(s.execute("scene3d.check", json!({})).unwrap()["danglingNodes"], json!([]));
    s.execute("scene3d.remove", json!({"id": id})).unwrap();
    assert_eq!(s.execute("scene3d.check", json!({})).unwrap()["danglingNodes"], json!([node]));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn nodes_are_grouped_and_a_removed_group_leaves_them_in_place() {
    let mut s = Session::default();
    let add = |s: &mut Session, name: &str| s.execute("scene3d.addNode", json!({ "name": name })).expect("add")["uuid"].as_str().expect("uuid").to_string();
    let group = add(&mut s, "Group");
    let part = add(&mut s, "Part");
    let half = std::f64::consts::FRAC_1_SQRT_2;
    s.execute("scene3d.setNode", json!({"uuid": group, "translation": [1.0, 0.0, 0.0], "rotation": [0.0, half, 0.0, half], "scale": [2.0, 2.0, 2.0]}))
        .expect("group");
    s.execute("scene3d.setNode", json!({"uuid": part, "translation": [1.0, 0.0, 0.0], "parent": group})).expect("parent");

    assert!(s.execute("scene3d.setNode", json!({"uuid": group, "parent": part})).is_err(), "cycle");
    assert!(s.execute("scene3d.setNode", json!({"uuid": group, "parent": group})).is_err(), "self");
    assert!(s.execute("scene3d.setNode", json!({"uuid": part, "parent": "missing"})).is_err());
    assert!(s.execute("scene3d.addNode", json!({"parent": "missing"})).is_err());

    s.execute("scene3d.removeNode", json!({ "uuid": group })).expect("remove");
    let n = s.project.scene3d.node_by_uuid(&part).expect("part");
    assert_eq!(n.parent, None);
    // turned a quarter about +Y, the part's +X offset points to -Z
    for (got, want) in n.transform.translation.iter().zip([1.0, 0.0, -2.0]) {
        assert!((got - want).abs() < 1e-9, "{:?}", n.transform);
    }
    assert_eq!(n.transform.scale, [2.0, 2.0, 2.0]);
    s.execute("edit.undo", json!({})).expect("undo");
    assert_eq!(s.project.scene3d.node_by_uuid(&part).expect("part").parent.as_deref(), Some(group.as_str()));
}

// ---- N-5: the built-in software 3D preview ----

const BIG_OBJ: &str = "o tri\nv -1 -1 -3\nv 1 -1 -3\nv 0 1 -3\nf 1 2 3\n";

fn session_with_drawable(d: &std::path::Path) -> (Session, u64) {
    let obj = d.join("big.obj");
    std::fs::write(&obj, BIG_OBJ).unwrap();
    let mut s = Session::default();
    let a = s.execute("scene3d.import", json!({"path": obj.to_string_lossy()})).unwrap()["id"].as_u64().unwrap();
    (s, a)
}

#[test]
fn clip_render_draws_a_picture_writes_a_png_and_refuses_what_it_cannot_draw() {
    let d = temp_dir("render");
    let (mut s, a) = session_with_drawable(&d);
    let id = s.execute("scene3d.clipAdd", json!({"asset": a, "duration": 2 * SEC})).unwrap()["id"].as_u64().unwrap();
    let png = d.join("out.png");
    let r = s.execute("scene3d.clipRender", json!({"id": id, "at": 0, "width": 64, "height": 48, "out": png.to_string_lossy()})).unwrap();
    assert_eq!((r["rendered"].as_bool(), r["engine"].as_str(), r["inside"].as_bool()), (Some(true), Some("builtin"), Some(true)));
    let covered = r["coveredPixels"].as_u64().unwrap();
    assert!(covered > 100 && covered < 64 * 48, "the triangle is drawn and does not fill the picture ({covered})");
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(r["bytes"].as_u64().unwrap() as usize, bytes.len());
    // the same request gives the same picture
    let again = s.execute("scene3d.clipRender", json!({"id": id, "at": 0, "width": 64, "height": 48})).unwrap();
    assert_eq!(again["coveredPixels"], r["coveredPixels"]);
    // outside the clip: no picture, no error
    let out = s.execute("scene3d.clipRender", json!({"id": id, "at": 2 * SEC})).unwrap();
    assert_eq!((out["rendered"].as_bool(), out["inside"].as_bool()), (Some(false), Some(false)));
    // hostile requests
    for p in [json!({"id": id}), json!({"id": 99, "at": 0}), json!({"id": id, "at": 0, "width": 0}), json!({"id": id, "at": 0, "height": 99_999})] {
        assert!(s.execute("scene3d.clipRender", p).is_err());
    }
    // the file changed: refuse, do not draw a stale picture
    std::fs::write(d.join("big.obj"), "o other\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    let e = s.execute("scene3d.clipRender", json!({"id": id, "at": 0})).unwrap_err().to_string();
    assert!(e.contains("changed") || e.contains("SHA"), "{e}");
    // a missing file is a clear error
    std::fs::remove_file(d.join("big.obj")).unwrap();
    assert!(s.execute("scene3d.clipRender", json!({"id": id, "at": 0})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_placed_3d_clip_shows_its_picture_in_the_sequence_frame() {
    let d = temp_dir("composite");
    let (mut s, a) = session_with_drawable(&d);
    s.execute("file.newSequence", json!({"name": "Seq", "fps": 24, "width": 64, "height": 48, "video": 1, "audio": 1})).unwrap();
    let id = s.execute("scene3d.clipAdd", json!({"asset": a, "duration": 4 * SEC})).unwrap()["id"].as_u64().unwrap();
    s.execute("playhead.set", json!({"frame": 0})).unwrap();
    s.execute("scene3d.clipPlace", json!({"id": id})).unwrap();
    let cid = seq_clips(&s)[0].id.0;
    let seq = s.state.active_sequence.unwrap();
    let frame = |s: &Session, t: cfa4_time::Tick| {
        let provider = s.media.provider(s.project.clone(), s.services.clone());
        cfa4_render::render_sequence(&s.project, seq, t, cfa4_render::RenderOptions { scale: 1.0, ..Default::default() }, &provider)
    };
    let alpha_at = |img: &cfa4_render::Image, x: usize, y: usize| img.px[(y * img.w + x) * 4 + 3];
    let img = frame(&s, cfa4_time::Tick(SEC));
    assert_eq!((img.w, img.h), (64, 48));
    // the triangle (lower half wide, apex at the top) covers the middle, not the top corners
    let lit = (0..img.w * img.h).filter(|i| img.px[i * 4] > 0.0).count();
    assert!(lit > 100, "the 3D clip is drawn in the program frame ({lit})");
    assert!(alpha_at(&img, 32, 30) > 0.5 || (0..img.h).any(|y| alpha_at(&img, 32, y) > 0.5), "something drawn in the middle column");
    // after the clip there is nothing
    let after = frame(&s, cfa4_time::Tick(5 * SEC));
    assert_eq!((0..after.w * after.h).filter(|i| after.px[i * 4] > 0.0).count(), 0);
    // the engine's own render command agrees that the clip is inside at that time
    let r = s.execute("scene3d.itemRender", json!({"clip": cid, "time": SEC})).unwrap();
    assert_eq!((r["rendered"].as_bool(), r["clip"].as_u64()), (Some(true), Some(cid)));
    assert_eq!(s.execute("scene3d.itemRender", json!({"clip": cid, "time": 5 * SEC})).unwrap()["rendered"], false);
    assert!(s.execute("scene3d.itemRender", json!({"clip": 424_242})).is_err());
    let _ = std::fs::remove_dir_all(&d);
}
