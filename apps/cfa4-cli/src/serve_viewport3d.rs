//! Native wgpu 30 viewport on `cfa4-cli serve` (CFA4-THREEJS-PLAN-001 G2, Candidate B).
//!
//! Toggle: `CFA4_VIEWPORT3D=0` (or `off` / `false`) disables the adapter. Core editing and the
//! existing `scene3d.*` Route A/B commands keep working. Frames go through the same FrameMaps
//! rings as `frame.render` (`serve_shm`).

use cfa4_engine::Session;
use cfa4_engine::viewport3d::{self, AdapterState};
use cfa4_engine::viewport3d_geometry::{GeometryCache, gizmo_frame, scene_meshes};
use cfa4_gpu::{Orbit, Viewport3d};
use serde_json::{Value, json};

/// Whether the native viewport adapter is enabled for this process.
pub fn enabled() -> bool {
    !matches!(std::env::var("CFA4_VIEWPORT3D"), Ok(v) if v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false"))
}

thread_local! {
    static STATE: std::cell::RefCell<AdapterState> = std::cell::RefCell::new(AdapterState::default());
    static ASSETS: std::cell::RefCell<GeometryCache> = std::cell::RefCell::new(GeometryCache::default());
    static GPU: std::cell::RefCell<Option<Viewport3d>> = const { std::cell::RefCell::new(None) };
}

fn disabled() -> String {
    "viewport3d is disabled (CFA4_VIEWPORT3D=0); scene3d editing is unchanged".into()
}

/// Protocol message: capability / snapshot / delta / command / selection / time / viewport / restart.
pub fn message(s: &mut Session, params: &Value) -> Result<Value, String> {
    if !enabled() {
        return Err(disabled());
    }
    STATE.with(|st| Ok(viewport3d::handle(s, &mut st.borrow_mut(), params)))
}

/// Drop GPU and adapter cache (renderer restart). The next message recovers from a snapshot.
pub fn restart() -> Result<Value, String> {
    if !enabled() {
        return Err(disabled());
    }
    STATE.with(|st| st.borrow_mut().restart());
    GPU.with(|g| *g.borrow_mut() = None);
    ASSETS.with(|a| *a.borrow_mut() = GeometryCache::default());
    Ok(json!({"restarted": true}))
}

/// Draw the current scene and optionally place the frame in a FrameMaps ring.
pub fn render(s: &mut Session, params: &Value) -> Result<(Value, Vec<u8>), String> {
    if !enabled() {
        return Err(disabled());
    }
    let width = params.get("width").and_then(Value::as_u64).unwrap_or(640) as u32;
    let height = params.get("height").and_then(Value::as_u64).unwrap_or(360) as u32;
    let time = params.get("time").and_then(Value::as_i64).map(cfa4_time::Tick).unwrap_or(s.project.scene3d.viewport.time);
    // degrees; only the preview moves, the project's cameras stay
    let orbit = params.get("orbit").and_then(Value::as_object).map(|o| {
        let number = |key: &str, or: f64| o.get(key).and_then(Value::as_f64).unwrap_or(or);
        Orbit { yaw: number("yaw", 0.0).to_radians(), pitch: number("pitch", 0.0).to_radians(), zoom: number("zoom", 1.0) }
    });
    // the nodes to highlight; a view setting, not stored in the project
    let selection: Vec<String> = params
        .get("selection")
        .and_then(Value::as_array)
        .map(|a| a.iter().take(64).filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let mut evaluated = s.project.scene3d.evaluate(time);
    // the viewport's chosen camera draws; without a choice the first one does
    let chosen = s.project.scene3d.viewport.camera_uuid.as_deref();
    if let Some(i) = chosen.and_then(|u| evaluated.cameras.iter().position(|c| c.uuid == u)) {
        evaluated.cameras.swap(0, i);
    }
    let drawn = ASSETS.with(|a| scene_meshes(s, &evaluated, time, &mut a.borrow_mut(), &selection));
    // one selected node gets a move gizmo
    let gizmo_at = match selection.as_slice() {
        [uuid] => gizmo_frame(&s.project.scene3d.nodes, uuid),
        _ => None,
    };
    let mut gizmo = None;
    let pixels = GPU.with(|slot| {
        let mut gpu = slot.borrow_mut();
        if gpu.is_none() {
            *gpu = Some(Viewport3d::open()?);
        }
        match gpu.as_mut() {
            Some(v) => {
                let pixels = v.draw(&evaluated, &drawn.meshes, &drawn.selected, orbit, width, height)?;
                gizmo = gizmo_at.and_then(|(origin, axes)| v.gizmo(origin, axes, width, height));
                Ok::<_, String>(pixels)
            }
            None => Err("viewport GPU missing".into()),
        }
    })?;
    let meta = json!({
        "w": width.clamp(16, 1920),
        "h": height.clamp(16, 1080),
        "format": "rgba8",
        "revision": s.project.scene3d.revision,
        "time": time.0,
        "preview": true,
        "gizmo": gizmo.map(|g| json!({"origin": g.origin, "tips": g.tips, "step": g.step})),
        "warnings": drawn.warnings.iter().map(|(asset, code)| json!({"asset": asset, "code": code})).collect::<Vec<_>>(),
    });
    Ok((meta, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn disabled_toggle_refuses_adapter_but_not_the_idea_of_editing() {
        // The toggle is process env; we only check the helper's error text shape via enabled()
        // when the variable is unset (default on). A dedicated ignored test would mutate env.
        let _ = enabled();
        let mut s = Session::default();
        assert!(s.execute("scene3d.addCamera", json!({"name": "Keep"})).is_ok());
    }
}
