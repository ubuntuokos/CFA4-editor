//! The explainer templates (CFA4-EXPLAINER-VIDEO-001 EX-4, AC-9): with long text in every field
//! and everything shown they pass the legibility check in 16:9 and 9:16.

use serde_json::{Map, Value, json};

use crate::Session;

/// About 40 characters of long words, the length a caption-like field is meant for.
const LONG: &str = "Összehasonlíthatatlan teljesítményadatok";

fn session(width: u32, height: u32) -> Session {
    let mut s = Session::default();
    s.execute("file.newProject", json!({})).unwrap();
    s.execute("file.newSequence", json!({"name": "Explain", "width": width, "height": height, "fps": 30})).unwrap();
    s
}

fn long_values(controls: &[Value]) -> Map<String, Value> {
    controls
        .iter()
        .filter_map(|c| {
            let id = c["id"].as_str()?;
            match c["kind"].as_str()? {
                // the big figure is a short field
                "text" if id == "number" => Some((id.to_string(), json!("1 234 567 %"))),
                "text" => Some((id.to_string(), json!(LONG))),
                "checkbox" => Some((id.to_string(), json!(true))),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn explainer_templates_stay_readable_with_long_text() {
    let ids: Vec<String> = cfa4_project::gtemplate::builtin_templates().into_iter().filter(|t| t.category == "Explainers").map(|t| t.id).collect();
    assert_eq!(ids.len(), 6);
    let mut failures = Vec::new();
    for (w, h) in [(1920, 1080), (1080, 1920), (1280, 720)] {
        for id in &ids {
            let mut s = session(w, h);
            let made = s.execute("graphics.template.apply", json!({"template": id})).unwrap();
            let values = long_values(made["controls"].as_array().unwrap());
            s.execute("graphics.template.set", json!({"clip": made["clip"], "values": values})).unwrap();
            let report = s.execute("graphics.checkLegibility", json!({"markers": false})).unwrap();
            let issues = report["issues"].as_array().cloned().unwrap_or_else(|| panic!("{report}"));
            failures.extend(issues.iter().map(|i| format!("{id} {w}x{h}: {} {} {}", i["kind"], i["name"], i["title"])));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Pictures of the templates, to look at by hand: `CFA4_TEMPLATE_SHOTS=dir cargo test … -- --ignored`.
#[test]
#[ignore = "writes pictures for a person to look at"]
fn explainer_template_pictures() {
    let Ok(dir) = std::env::var("CFA4_TEMPLATE_SHOTS") else { return };
    for t in cfa4_project::gtemplate::builtin_templates().into_iter().filter(|t| t.category == "Explainers") {
        for (name, w, h) in [("wide", 1920u32, 1080u32), ("tall", 1080, 1920)] {
            let mut shown = t.clone();
            let (layers, _) = t.instantiate((w, h));
            shown.layers = layers;
            shown.canvas = [w, h];
            let (tw, th, px) = crate::graphic_templates::thumbnail(&shown, w / 3);
            let mut data = format!("P6 {tw} {th} 255\n").into_bytes();
            data.extend(px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(format!("{dir}/{}-{name}.ppm", t.id.trim_start_matches("builtin:")), data).unwrap();
        }
    }
}
