//! The camera backend behind `devices.camera.*` (CFA4-PRO-CAMERA-SYSTEM-001 P1, P2): the camera list
//! of the live studio (stable ids) with what `cfa4_platform::v4l2` reads from each node.

use std::io;
use std::path::{Path, PathBuf};

use cfa4_engine::camera_hw::CameraHost;
use cfa4_platform::v4l2;
use serde_json::{Value, json};

pub(crate) struct V4l2Cameras;

/// The node of a listed camera. Only ids from the list are opened, never a path a caller made up.
fn node(id: &str) -> Result<PathBuf, String> {
    if !cfa4_obs::sources::camera_devices(Path::new("/")).iter().any(|d| d.id == id) {
        return Err("no camera has this id; it may have been unplugged".to_string());
    }
    std::fs::canonicalize(id).map_err(explain)
}

fn explain(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => "permission to use the camera was denied".to_string(),
        io::ErrorKind::NotFound => "the camera was disconnected".to_string(),
        io::ErrorKind::ResourceBusy => "the camera is busy".to_string(),
        _ => format!("the camera did not answer: {e}"),
    }
}

fn open(id: &str) -> Result<v4l2::Device, String> {
    v4l2::Device::open(&node(id)?).map_err(explain)
}

impl CameraHost for V4l2Cameras {
    fn list(&self) -> Result<Value, String> {
        let cameras = cfa4_obs::sources::camera_devices(Path::new("/")).into_iter().map(|d| {
            let path = std::fs::canonicalize(&d.id).ok();
            let usb = path.as_deref().and_then(Path::file_name).and_then(|n| n.to_str()).and_then(|n| v4l2::usb_identity(Path::new("/"), n));
            // a camera that cannot be opened stays listed, with the reason
            let (info, error) = match open(&d.id).and_then(|dev| v4l2::info(&dev).map_err(explain)) {
                Ok(info) => (Some(info), None),
                Err(e) => (None, Some(e)),
            };
            // without a by-id or by-path link the id is the node number, which can change
            let stable = d.id.starts_with("/dev/v4l/");
            json!({ "id": d.id, "name": d.name, "stable": stable, "node": path, "usb": usb, "info": info, "error": error })
        });
        Ok(Value::Array(cameras.collect()))
    }

    fn modes(&self, device: &str) -> Result<Value, String> {
        let formats = v4l2::formats(&open(device)?).map_err(explain)?;
        serde_json::to_value(formats).map_err(|e| e.to_string())
    }

    fn controls(&self, device: &str) -> Result<Value, String> {
        let controls = v4l2::controls(&open(device)?).map_err(explain)?;
        serde_json::to_value(controls).map_err(|e| e.to_string())
    }

    fn set(&self, device: &str, control: u32, value: &Value) -> Result<(), String> {
        let value = match value {
            Value::String(s) => v4l2::RawValue::Bytes(s.clone().into_bytes()),
            v => v4l2::RawValue::Number(v.as_i64().ok_or("the value is not a whole number")?),
        };
        use v4l2::Ioctl as _;
        open(device)?.set(control, &value).map_err(explain)
    }
}
