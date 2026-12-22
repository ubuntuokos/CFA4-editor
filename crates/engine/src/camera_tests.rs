use super::*;
use cfa4_camera_core::{CameraEntity, CameraId};
use serde_json::json;

fn session() -> Session {
    Session::default()
}

fn camera_json(id: Option<u64>, name: &str) -> Value {
    let mut cam = CameraEntity::new(CameraId(id.unwrap_or(0)));
    cam.identity.name = name.into();
    let mut v = serde_json::to_value(&cam).unwrap();
    if id.is_none() {
        v.as_object_mut().unwrap().remove("id");
    }
    v
}

#[test]
fn camera_list_empty_then_lists_set_cameras() {
    let mut s = session();
    let listed = s.execute("camera.list", json!({})).unwrap();
    assert_eq!(listed["cameras"].as_array().unwrap().len(), 0);

    let id = s.execute("camera.set", json!({"camera": camera_json(None, "A")})).unwrap()["id"].as_u64().unwrap();
    let listed = s.execute("camera.list", json!({})).unwrap();
    let cams = listed["cameras"].as_array().unwrap();
    assert_eq!(cams.len(), 1);
    assert_eq!(cams[0]["id"], id);
    assert_eq!(cams[0]["name"], "A");
}

#[test]
fn camera_get_missing_id_is_an_error() {
    let mut s = session();
    let err = s.execute("camera.get", json!({"id": 99})).unwrap_err().to_string();
    assert!(err.contains("unknown camera id"), "{err}");
}

#[test]
fn camera_set_without_id_allocates_and_get_roundtrips() {
    let mut s = session();
    let before = s.project.next_id;
    let out = s.execute("camera.set", json!({"camera": camera_json(None, "Rig")})).unwrap();
    let id = out["id"].as_u64().unwrap();
    assert!(id >= before);
    assert_eq!(s.project.camera.cameras[&CameraId(id)].identity.name, "Rig");
    assert_eq!(s.project.camera.cameras[&CameraId(id)].provenance.revision, 1);

    let got = s.execute("camera.get", json!({"id": id})).unwrap();
    assert_eq!(got["camera"]["identity"]["name"], "Rig");
    assert_eq!(got["camera"]["id"], id);
}

#[test]
fn camera_set_update_increments_revision() {
    let mut s = session();
    let id = s.execute("camera.set", json!({"camera": camera_json(None, "A")})).unwrap()["id"].as_u64().unwrap();
    assert_eq!(s.project.camera.cameras[&CameraId(id)].provenance.revision, 1);

    let mut updated = camera_json(Some(id), "B");
    updated["provenance"]["revision"] = json!(1);
    s.execute("camera.set", json!({"camera": updated})).unwrap();
    assert_eq!(s.project.camera.cameras[&CameraId(id)].identity.name, "B");
    assert_eq!(s.project.camera.cameras[&CameraId(id)].provenance.revision, 2);
}

#[test]
fn camera_set_rejects_invalid_entity() {
    let mut s = session();
    let mut bad = camera_json(None, "bad");
    bad["intrinsics"]["focal_length_mm"] = json!(-1.0);
    let err = s.execute("camera.set", json!({"camera": bad})).unwrap_err().to_string();
    assert!(err.contains("validation") || err.contains("invalid"), "{err}");
    assert!(s.project.camera.cameras.is_empty());

    let mut nan = camera_json(None, "nan");
    nan["extrinsics"]["rotation"] = json!([2.0, 0.0, 0.0, 0.0]);
    assert!(s.execute("camera.set", json!({"camera": nan})).is_err());
    assert!(s.project.camera.cameras.is_empty());
}

#[test]
fn camera_delete_resets_active_camera() {
    let mut s = session();
    let id = s.execute("camera.set", json!({"camera": camera_json(None, "A")})).unwrap()["id"].as_u64().unwrap();
    assert_eq!(s.project.camera.active_camera, Some(CameraId(id)));
    s.execute("camera.delete", json!({"id": id})).unwrap();
    assert!(s.project.camera.cameras.is_empty());
    assert_eq!(s.project.camera.active_camera, None);

    let err = s.execute("camera.delete", json!({"id": id})).unwrap_err().to_string();
    assert!(err.contains("unknown camera id"), "{err}");
}

#[test]
fn camera_exchange_json_and_csv_roundtrip() {
    let mut s = session();
    let id = s.execute("camera.set", json!({"camera": camera_json(None, "Rig")})).unwrap()["id"].as_u64().unwrap();
    for format in ["json", "csv"] {
        let trip = s.execute("camera.exchange.roundtrip", json!({"format": format})).unwrap();
        assert_eq!(trip["identical"], true, "{format}: {trip}");
        assert_eq!(trip["implemented"], true);
    }
    let exported = s.execute("camera.exchange.export", json!({"format": "json"})).unwrap();
    assert_eq!(exported["exported"], true);
    let doc = exported["document"].as_str().unwrap().to_string();
    s.execute("camera.delete", json!({"id": id})).unwrap();
    let imported = s.execute("camera.exchange.import", json!({"format": "json", "document": doc, "replace": true})).unwrap();
    assert_eq!(imported["imported"], true);
    let listed = s.execute("camera.list", json!({})).unwrap();
    assert_eq!(listed["cameras"].as_array().unwrap().len(), 1);
}

#[test]
fn camera_exchange_unsupported_formats_report_and_do_not_change_project() {
    let mut s = session();
    s.execute("camera.set", json!({"camera": camera_json(None, "Keep")})).unwrap();
    let formats = s.execute("camera.exchange.formats", json!({})).unwrap();
    assert_eq!(formats["formats"].as_array().unwrap().len(), 7);
    for format in ["usd", "alembic", "fbx", "blender", "nuke"] {
        let imported = s.execute("camera.exchange.import", json!({"format": format, "document": "payload"})).unwrap();
        assert_eq!(imported["imported"], false, "{format}");
        assert!(imported["report"]["entries"].as_array().unwrap().iter().any(|e| e["class"] == "unsupported"), "{imported}");
        let exported = s.execute("camera.exchange.export", json!({"format": format})).unwrap();
        assert_eq!(exported["exported"], false, "{format}");
        assert_eq!(s.project.camera.cameras.len(), 1);
    }
}

#[test]
fn camera_exchange_hostile_document_is_an_error() {
    let mut s = session();
    s.execute("camera.set", json!({"camera": camera_json(None, "Keep")})).unwrap();
    assert!(s.execute("camera.exchange.import", json!({"format": "json", "document": "{"})).is_err());
    assert!(s.execute("camera.exchange.import", json!({"format": "csv", "document": "nope"})).is_err());
    assert!(s.execute("camera.exchange.import", json!({"format": "nope", "document": "{}"})).is_err());
    assert_eq!(s.project.camera.cameras.len(), 1);
}

#[test]
fn camera_ids_from_alloc_are_unique_and_monotonic() {
    let mut s = session();
    let a = s.execute("camera.set", json!({"camera": camera_json(None, "A")})).unwrap()["id"].as_u64().unwrap();
    let b = s.execute("camera.set", json!({"camera": camera_json(None, "B")})).unwrap()["id"].as_u64().unwrap();
    assert!(b > a);
    assert_eq!(s.project.camera.cameras.len(), 2);
}
