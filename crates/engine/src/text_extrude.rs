//! 3D text extrusion (N-6, CFA4-UNREAL-CAPABILITY-ADAPTATION-001 §31): a title's glyph outlines
//! become a triangle mesh (`cfa4_motion::extrude`) that the software 3D rasteriser of N-5 draws.
//!
//! The outlines come from the font the title already uses (`cfa4-text`); no font file is added to
//! the repository (R4.5). The mesh is built here as a pure function of the text and the numbers;
//! the command `text.extrude3d` reports its size and bounds so agents can check it. Drawing it is
//! N-5's rasteriser, not this module.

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

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "text.extrude3d",
        label: "Extrude Text to 3D Mesh",
        menu: &[],
        shortcut: None,
        params: r#"{"text":str,"size":n?,"depth":n,"bevel":n?,"family":str?,"style":str?}"#,
        enabled: always,
        run: extrude3d,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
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
