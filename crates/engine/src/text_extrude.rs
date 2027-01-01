//! 3D text extrusion (N-6, CFA4-UNREAL-CAPABILITY-ADAPTATION-001 §31): a title's glyph outlines
//! become a triangle mesh (`cfa4_motion::extrude`) that the software 3D rasteriser of N-5 draws.
//!
//! The outlines come from the font the title already uses (`cfa4-text`); no font file is added to
//! the repository (R4.5). The mesh is built here as a pure function of the text and the numbers;
//! the command `text.extrude3d` reports its size and bounds so agents can check it. Drawing it is
//! N-5's rasteriser, not this module. `text.extrude3dRender` (N-6b) is the step that joins the two:
//! it poses the mesh with a turntable angle and draws one picture with the built-in preview.

use cfa4_motion::{ExtrudeParams, ExtrudedMesh, MotionError, extrude};
use cfa4_text::{ParagraphStyle, TextStyle, layout, render};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, f64_p, str_p};
use crate::{Result, Session};

/// Longest text one extrusion accepts (characters); the triangulation work grows with the outline.
pub const MAX_EXTRUDE_CHARS: usize = 200;
/// Font size limits in pixels.
pub const MIN_SIZE: f32 = 1.0;
pub const MAX_SIZE: f32 = 10_000.0;

/// Extrude `text` set in `style`. The baseline of the first line is at y = 0 and the text starts
/// at x = 0; the mesh has y up and z from 0 (back) to `params.depth` (front), in pixels.
pub fn extrude_text(text: &str, style: &TextStyle, params: &ExtrudeParams) -> std::result::Result<ExtrudedMesh, MotionError> {
    if text.chars().count() > MAX_EXTRUDE_CHARS {
        return Err(MotionError { code: "MOTION_EXTRUDE_TOO_BIG", message: format!("more than {MAX_EXTRUDE_CHARS} characters") });
    }
    if !style.size.is_finite() || !(MIN_SIZE..=MAX_SIZE).contains(&style.size) {
        return Err(MotionError { code: "MOTION_EXTRUDE_PARAM", message: format!("font size must be between {MIN_SIZE} and {MAX_SIZE}") });
    }
    let l = layout(text, style, &ParagraphStyle::default());
    let path = render::layout_path(&l, &render::at(0.0, 0.0));
    extrude(&path.contours, params)
}

/// Largest side of the picture `text.extrude3dRender` draws, and its default.
const MAX_RENDER_SIDE: i64 = 4096;
const DEFAULT_RENDER: (i64, i64) = (640, 360);
/// Turntable angles are taken modulo a turn, so any finite number is fine; this keeps `f64` exact enough.
const MAX_ANGLE: f64 = 1.0e6;

/// The extruded mesh as a one-node scene, turned `yaw` about the vertical and `pitch` about the horizontal axis
/// (degrees, through the mesh's own centre), so the built-in preview can frame and draw it.
pub fn mesh_scene(mesh: &ExtrudedMesh, yaw: f64, pitch: f64) -> cfa4_model3d::SceneGeometry {
    use cfa4_model3d::{Camera, Format, IDENTITY, MeshGeometry, MeshInfo, Node, Scene3d, mat_mul};
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let c = if mesh.positions.is_empty() { [0.0; 3] } else { [0, 1, 2].map(|k| f64::from(lo[k] + hi[k]) / 2.0) };
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sx, cx) = pitch.to_radians().sin_cos();
    // column-major: rotation about Y, then about X (the picture's right and up)
    let mut ry = IDENTITY;
    (ry[0], ry[2], ry[8], ry[10]) = (cy, -sy, sy, cy);
    let mut rx = IDENTITY;
    (rx[5], rx[6], rx[9], rx[10]) = (cx, sx, -sx, cx);
    let mut to_origin = IDENTITY;
    (to_origin[12], to_origin[13], to_origin[14]) = (-c[0], -c[1], -c[2]);
    let matrix = mat_mul(&mat_mul(&rx, &ry), &to_origin);
    let geo = MeshGeometry { positions: mesh.positions.clone(), indices: mesh.indices.clone() };
    let scene = Scene3d {
        format: Format::Gltf,
        nodes: vec![Node { name: "title".into(), parent: None, matrix, mesh: Some(0), camera: None }],
        meshes: vec![MeshInfo { name: "title".into(), vertices: geo.positions.len() as u64, triangles: (geo.indices.len() / 3) as u64, bounds: None }],
        cameras: Vec::<Camera>::new(),
        animations: Vec::new(),
        materials: 0,
        dependencies: Vec::new(),
        unsupported: Vec::new(),
        copyright: None,
    };
    cfa4_model3d::SceneGeometry { scene, meshes: vec![geo], animations: Vec::new() }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "text.extrude3dRender",
            label: "Render Extruded Text Preview",
            menu: &[],
            shortcut: None,
            params: r#"{"text":str,"size":n?,"depth":n,"bevel":n?,"family":str?,"style":str?,"yaw":n?,"pitch":n?,"width":n?,"height":n?,"out":str?}"#,
            enabled: always,
            run: extrude3d_render,
            journal: false,
        },
        CommandSpec {
            id: "text.extrude3d",
            label: "Extrude Text to 3D Mesh",
            menu: &[],
            shortcut: None,
            params: r#"{"text":str,"size":n?,"depth":n,"bevel":n?,"family":str?,"style":str?}"#,
            enabled: always,
            run: extrude3d,
            journal: false,
        },
    ]
}

fn num(p: &Value, cmd: &str, key: &str, default: Option<f64>) -> Result<f32> {
    let v = match (f64_p(p, key), default) {
        (Some(v), _) => v,
        (None, Some(d)) => d,
        (None, None) => return Err(bad(cmd, format!("`{key}` is required"))),
    };
    if !v.is_finite() || v.abs() > 1.0e6 {
        return Err(bad(cmd, format!("`{key}` must be a finite number")));
    }
    Ok(v as f32)
}

fn style_and_params(p: &Value, cmd: &str) -> Result<(String, TextStyle, ExtrudeParams)> {
    let text = str_p(p, "text").ok_or_else(|| bad(cmd, "`text` is required"))?;
    let mut style = TextStyle { size: num(p, cmd, "size", Some(100.0))?, ..Default::default() };
    if let Some(f) = str_p(p, "family") {
        style.family = f.into();
    }
    if let Some(f) = str_p(p, "style") {
        style.style = f.into();
    }
    let params = ExtrudeParams { depth: num(p, cmd, "depth", None)?, bevel: num(p, cmd, "bevel", Some(0.0))? };
    Ok((text.to_string(), style, params))
}

fn side(p: &Value, key: &str, default: i64) -> Result<i64> {
    const CMD: &str = "text.extrude3dRender";
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => match v.as_i64() {
            Some(n) if (1..=MAX_RENDER_SIDE).contains(&n) => Ok(n),
            _ => Err(bad(CMD, format!("`{key}` must be an integer from 1 to {MAX_RENDER_SIDE}"))),
        },
    }
}

/// `text.extrude3dRender`: the extruded title as one picture drawn by the built-in preview (N-5), turned by
/// `yaw` and `pitch` degrees (default 25° and −10°, so the depth shows). A preview: flat shading, no
/// textures or shadows. With `out` the picture is written as a PNG.
fn extrude3d_render(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "text.extrude3dRender";
    let (text, style, params) = style_and_params(p, CMD)?;
    let angle = |key: &str, default: f64| -> Result<f64> {
        let v = f64_p(p, key).unwrap_or(default);
        if v.is_finite() && v.abs() <= MAX_ANGLE { Ok(v) } else { Err(bad(CMD, format!("`{key}` must be a finite number of degrees"))) }
    };
    let (yaw, pitch) = (angle("yaw", 25.0)?, angle("pitch", -10.0)?);
    let (w, h) = (side(p, "width", DEFAULT_RENDER.0)?, side(p, "height", DEFAULT_RENDER.1)?);
    let mesh = extrude_text(&text, &style, &params).map_err(|e| bad(CMD, e.to_string()))?;
    if mesh.triangle_count() == 0 {
        return Err(bad(CMD, "the text has no outline to extrude"));
    }
    let geo = mesh_scene(&mesh, yaw, pitch);
    let img = cfa4_render::raster3d::render_view(&geo, None, None, w as usize, h as usize, &cfa4_render::raster3d::Raster3dLimits::default())
        .map_err(|e| bad(CMD, e.to_string()))?;
    let covered = img.px.chunks_exact(4).filter(|q| q[3] > 0.0).count();
    let mut v = json!({
        "engine": "builtin", "rendered": true, "width": w, "height": h, "triangles": mesh.triangle_count(),
        "coveredPixels": covered, "yaw": yaw, "pitch": pitch,
        "note": "preview: flat shading, no textures or shadows",
    });
    if let Some(out) = str_p(p, "out").filter(|o| !o.is_empty()) {
        let png = cfa4_export::still::encode(&img, cfa4_export::still::StillFormat::Png, 8).map_err(|e| bad(CMD, e.to_string()))?;
        std::fs::write(out, &png).map_err(|e| bad(CMD, format!("cannot write {out}: {e}")))?;
        v["out"] = json!(out);
        v["bytes"] = json!(png.len());
    }
    Ok(v)
}

fn extrude3d(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "text.extrude3d";
    let text = str_p(p, "text").ok_or_else(|| bad(CMD, "`text` is required"))?;
    let mut style = TextStyle { size: num(p, CMD, "size", Some(100.0))?, ..Default::default() };
    if let Some(f) = str_p(p, "family") {
        style.family = f.into();
    }
    if let Some(f) = str_p(p, "style") {
        style.style = f.into();
    }
    let params = ExtrudeParams { depth: num(p, CMD, "depth", None)?, bevel: num(p, CMD, "bevel", Some(0.0))? };
    let mesh = extrude_text(text, &style, &params).map_err(|e| bad(CMD, e.to_string()))?;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    Ok(json!({
        "vertices": mesh.positions.len(),
        "triangles": mesh.triangle_count(),
        "min": lo,
        "max": hi,
        "depth": params.depth,
        "bevel": params.bevel,
        "note": "preview geometry: flat-shaded faces, no textures or shadows",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(size: f32) -> TextStyle {
        TextStyle { size, ..Default::default() }
    }

    fn p(depth: f32, bevel: f32) -> ExtrudeParams {
        ExtrudeParams { depth, bevel }
    }

    #[test]
    fn a_title_becomes_a_mesh_with_the_requested_depth() {
        let m = extrude_text("CFA4 Title", &style(96.0), &p(20.0, 0.0)).unwrap();
        assert!(m.triangle_count() > 100, "{}", m.triangle_count());
        let (lo, hi) = m.positions.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v[2]), b.max(v[2])));
        assert_eq!((lo, hi), (0.0, 20.0));
        // glyphs sit above the baseline: y is up
        assert!(m.positions.iter().any(|v| v[1] > 30.0));
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
    }

    fn fresh_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-extrude-render-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_extruded_title_is_drawn_and_turns_with_the_angle() {
        let mut s = Session::default();
        let d = fresh_dir("draw");
        let png = d.join("t.png");
        let r = s
            .execute("text.extrude3dRender", json!({"text": "CFA4", "size": 96, "depth": 30, "width": 160, "height": 90, "out": png.to_string_lossy()}))
            .unwrap();
        assert_eq!(r["rendered"], true);
        let covered = r["coveredPixels"].as_u64().unwrap();
        assert!(covered > 300 && covered < 160 * 90, "covered {covered}");
        assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
        // a different turntable angle draws a different silhouette
        let side_on = s.execute("text.extrude3dRender", json!({"text": "CFA4", "size": 96, "depth": 30, "width": 160, "height": 90, "yaw": 80})).unwrap();
        assert_ne!(side_on["coveredPixels"], r["coveredPixels"]);
        // the same request twice is the same picture (deterministic)
        let again = s.execute("text.extrude3dRender", json!({"text": "CFA4", "size": 96, "depth": 30, "width": 160, "height": 90})).unwrap();
        assert_eq!(again["coveredPixels"], r["coveredPixels"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hostile_render_requests_are_refused_not_crashed() {
        let mut s = Session::default();
        let base = json!({"text": "A", "depth": 5});
        let with = |k: &str, v: Value| {
            let mut b = base.clone();
            b[k] = v;
            b
        };
        for bad_req in [
            with("width", json!(0)),
            with("width", json!(100_000)),
            with("height", json!(-3)),
            with("width", json!("wide")),
            with("yaw", json!(1.0e300)),
            with("depth", json!(0)),
            with("depth", json!(-1)),
            with("size", json!(0)),
            with("out", json!("/nonexistent-dir-cfa4/x.png")),
            json!({"depth": 5}),
            json!({"text": " ", "depth": 5}),
            json!({"text": "A".repeat(500), "depth": 5}),
        ] {
            assert!(s.execute("text.extrude3dRender", bad_req.clone()).is_err(), "{bad_req}");
        }
    }

    #[test]
    fn an_empty_mesh_scene_is_framed_without_panic() {
        let g = mesh_scene(&ExtrudedMesh::default(), 0.0, 0.0);
        let img = cfa4_render::raster3d::render_view(&g, None, None, 8, 8, &cfa4_render::raster3d::Raster3dLimits::default()).unwrap();
        assert_eq!(img.px.chunks_exact(4).filter(|q| q[3] > 0.0).count(), 0);
    }

    #[test]
    fn a_letter_with_a_counter_has_a_hole() {
        // "O" has one counter, "I" none: the ring of O needs more triangles than a bar of the same size
        let o = extrude_text("O", &style(100.0), &p(10.0, 0.0)).unwrap();
        let i = extrude_text("I", &style(100.0), &p(10.0, 0.0)).unwrap();
        assert!(o.triangle_count() > i.triangle_count() * 3, "{} vs {}", o.triangle_count(), i.triangle_count());
        // the counter shows in the cap: no front-cap triangle covers the centre of the O
        let (cx, cy) = {
            let xs = o.positions.iter().map(|v| v[0]);
            let ys = o.positions.iter().map(|v| v[1]);
            (
                (xs.clone().fold(f32::MAX, f32::min) + xs.fold(f32::MIN, f32::max)) / 2.0,
                (ys.clone().fold(f32::MAX, f32::min) + ys.fold(f32::MIN, f32::max)) / 2.0,
            )
        };
        for t in o.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|k| o.positions[k as usize]);
            if a[2] == 10.0 && b[2] == 10.0 && c[2] == 10.0 {
                let s = |p: [f32; 3], q: [f32; 3]| (q[0] - p[0]) * (cy - p[1]) - (q[1] - p[1]) * (cx - p[0]);
                let (d1, d2, d3) = (s(a, b), s(b, c), s(c, a));
                let inside = (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0);
                assert!(!inside, "the counter of the O is filled");
            }
        }
    }

    #[test]
    fn bevelled_text_and_empty_text() {
        let m = extrude_text("Hi", &style(80.0), &p(12.0, 2.0)).unwrap();
        assert!(m.triangle_count() > 0);
        // blank text has no outline: a clear error, not an empty mesh
        assert_eq!(extrude_text("   ", &style(80.0), &p(12.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_EMPTY");
    }

    #[test]
    fn hostile_input_is_refused() {
        assert_eq!(extrude_text(&"A".repeat(MAX_EXTRUDE_CHARS + 1), &style(50.0), &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_TOO_BIG");
        for size in [f32::NAN, f32::INFINITY, 0.0, -5.0, 1.0e9] {
            assert_eq!(extrude_text("A", &style(size), &p(1.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_PARAM", "{size}");
        }
        assert_eq!(extrude_text("A", &style(50.0), &p(0.0, 0.0)).unwrap_err().code, "MOTION_EXTRUDE_PARAM");
    }

    #[test]
    fn the_command_reports_size_and_bounds() {
        let mut s = Session::default();
        let r = s.execute("text.extrude3d", json!({"text":"Go","size":64,"depth":8,"bevel":1})).unwrap();
        assert!(r["triangles"].as_u64().unwrap() > 0);
        assert_eq!(r["max"][2].as_f64(), Some(8.0));
        assert_eq!(r["min"][2].as_f64(), Some(0.0));
        assert!(s.execute("text.extrude3d", json!({"text":"Go"})).is_err(), "depth is required");
        assert!(s.execute("text.extrude3d", json!({"text":"Go","depth":-1})).is_err());
        assert!(s.execute("text.extrude3d", json!({"depth":1})).is_err());
    }
}
