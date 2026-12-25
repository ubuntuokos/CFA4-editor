use std::sync::Arc;

use serde_json::{Value, json};

use super::CameraHost;
use crate::Session;

struct Fake;

impl CameraHost for Fake {
    fn list(&self) -> Result<Value, String> {
        Ok(json!([{ "id": "cam" }]))
    }
    fn modes(&self, device: &str) -> Result<Value, String> {
        Err(format!("{device} was disconnected"))
    }
    fn controls(&self, _: &str) -> Result<Value, String> {
        Ok(json!([{ "name": "Brightness" }]))
    }
    fn set(&self, _: &str, _: u32, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn camera_queries_go_to_the_host() {
    let mut s = Session::default();
    assert!(s.execute("devices.camera.list", json!({})).is_err(), "no host installed");
    s.camera_host = Some(Arc::new(Fake));
    assert_eq!(s.execute("devices.camera.list", json!({})).unwrap()["cameras"][0]["id"], "cam");
    assert_eq!(s.execute("devices.camera.controls", json!({ "device": "cam" })).unwrap()["controls"][0]["name"], "Brightness");
    let e = s.execute("devices.camera.modes", json!({ "device": "cam" })).unwrap_err();
    assert!(e.to_string().contains("disconnected"), "{e}");
    assert!(s.execute("devices.camera.controls", json!({})).is_err());
    assert!(s.execute("devices.camera.controls", json!({ "device": "" })).is_err());
    assert!(s.journal.is_empty(), "queries are not journaled");
}
