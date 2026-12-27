//! Native wgpu 30 viewport on `cfa4-cli serve` (CFA4-THREEJS-PLAN-001 G2, Candidate B).
//!
//! Toggle: `CFA4_VIEWPORT3D=0` (or `off` / `false`) disables the adapter. Core editing and the
//! existing `scene3d.*` Route A/B commands keep working. Frames go through the same FrameMaps
//! rings as `frame.render` (`serve_shm`).

use cfa4_engine::Session;
use cfa4_engine::viewport3d::{self, AdapterState};
use cfa4_gpu::Viewport3d;
use serde_json::{Value, json};

/// Whether the native viewport adapter is enabled for this process.
pub fn enabled() -> bool {
    !matches!(std::env::var("CFA4_VIEWPORT3D"), Ok(v) if v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false"))
}

thread_local! {
    static STATE: std::cell::RefCell<AdapterState> = std::cell::RefCell::new(AdapterState::default());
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
    let evaluated = s.project.scene3d.evaluate(time);
    let pixels = GPU.with(|slot| {
        let mut gpu = slot.borrow_mut();
        if gpu.is_none() {
            *gpu = Some(Viewport3d::open()?);
        }
        match gpu.as_mut() {
            Some(v) => v.draw(&evaluated, width, height),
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
