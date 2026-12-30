//! Camera hardware (CFA4-PRO-CAMERA-SYSTEM-001 P1, P2): `devices.camera.*`.
//!
//! The engine does not touch hardware: the host that has a camera backend installs a
//! [`CameraHost`] in [`crate::Session::camera_host`] (`cfa4-cli`, through `cfa4-platform`).

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session};

/// The camera backend of a host. Every answer is JSON; errors are messages for a person.
/// `device` is an `id` that [`CameraHost::list`] returned; hosts reject anything else.
pub trait CameraHost: Send + Sync {
    fn list(&self) -> std::result::Result<Value, String>;
    fn modes(&self, device: &str) -> std::result::Result<Value, String>;
    fn controls(&self, device: &str) -> std::result::Result<Value, String>;
    /// Write one control: a whole number, or a string for a string control. The engine has
    /// checked it against [`CameraHost::controls`].
    fn set(&self, device: &str, control: u32, value: &Value) -> std::result::Result<(), String>;
}

/// Longest device id accepted.
const MAX_ID_BYTES: usize = 1024;

pub(crate) fn host<'a>(s: &'a Session, cmd: &str) -> Result<&'a dyn CameraHost> {
    s.camera_host.as_deref().ok_or_else(|| bad(cmd, "camera control is not available in this program"))
}

pub(crate) fn device<'a>(cmd: &str, p: &'a Value) -> Result<&'a str> {
    p.get("device")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty() && d.len() <= MAX_ID_BYTES && !d.contains('\0'))
        .ok_or_else(|| bad(cmd, "`device` must be a camera id (see devices.camera.list)"))
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.list";
    let cameras = host(s, CMD)?.list().map_err(|e| bad(CMD, e))?;
    Ok(json!({ "cameras": cameras }))
}

fn modes(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.modes";
    let id = device(CMD, p)?;
    let formats = host(s, CMD)?.modes(id).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "device": id, "formats": formats }))
}

fn controls(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "devices.camera.controls";
    let id = device(CMD, p)?;
    let controls = host(s, CMD)?.controls(id).map_err(|e| bad(CMD, e))?;
    Ok(json!({ "device": id, "controls": controls }))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let q = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    let mut all = vec![
        q("devices.camera.list", "List Cameras", "{}", list),
        q("devices.camera.modes", "Camera Capture Modes", r#"{"device":"<camera id>"}"#, modes),
        q("devices.camera.controls", "Camera Controls", r#"{"device":"<camera id>"}"#, controls),
    ];
    all.extend(crate::camera_profiles::commands());
    all
}

#[cfg(test)]
#[path = "camera_hw_tests.rs"]
mod tests;
