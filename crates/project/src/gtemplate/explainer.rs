//! The built-in explainer templates (CFA4-EXPLAINER-VIDEO-001 EX-4): process, comparison,
//! timeline, big number, bullet list and architecture. Original designs in code.
//!
//! Every item is a group (`Step 2`, `Box 3`, …), so one reveal in an explainer build list shows
//! the item together with the arrow that leads to it. Each template is laid out twice, for a
//! landscape (16:9) and a portrait (9:16) frame, with the same layers and controls.

use cfa4_geom::Vec2;

use super::{GraphicsTemplate, TemplateControl, builtin, ctl, rgb, set, shape, text};
use crate::effect::EffectInstance;
use crate::graphic::{SHAPE_LINE, new_group_layer, new_shape_layer};
use crate::graphic_design::{Connector, LayerExtra, LineEnd};
use crate::keyframe::ParamValue;

/// Ids (after `builtin:`) of the templates that have a portrait layout.
const IDS: [&str; 6] = ["explain-process", "explain-comparison", "explain-timeline", "explain-number", "explain-list", "explain-architecture"];

const BOX: u32 = 0x1d4ed8;
const ACCENT: u32 = 0xfacc15;
const INK: u32 = 0xffffff;
const SOFT: u32 = 0xdbeafe;

// Sides of a box, as `LINE_SIDE_OPTS` numbers them.
const LEFT: u32 = 1;
const TOP: u32 = 2;
const RIGHT: u32 = 3;
const BOTTOM: u32 = 4;

/// The portrait layers of built-in template `id` (the full `builtin:` id), if it has any.
pub(super) fn portrait_layers(id: &str) -> Option<Vec<EffectInstance>> {
    let id = id.strip_prefix("builtin:")?;
    IDS.contains(&id).then(|| build(id, true).layers)
}

/// The explainer templates, in their landscape layout.
pub(super) fn templates() -> Vec<GraphicsTemplate> {
    IDS.iter().map(|id| build(id, false)).collect()
}

/// A paragraph text layer whose box starts at `(x, y)` and wraps at `width`.
#[allow(clippy::too_many_arguments)]
fn area(uid: u64, name: &str, words: &str, x: f64, y: f64, width: f64, size: f64, style: &str, centred: bool) -> EffectInstance {
    let mut e = text(uid, name, words, (x, y), size, style);
    set(&mut e, "box_width", ParamValue::Float(width));
    set(&mut e, "fill_color", rgb(INK));
    if centred {
        set(&mut e, "align", ParamValue::Choice(1));
    }
    e
}

/// Give a text layer a rounded card behind its words.
fn card(e: &mut EffectInstance) {
    set(e, "background", ParamValue::Bool(true));
    set(e, "background_color", rgb(BOX));
    set(e, "background_opacity", ParamValue::Float(100.0));
    set(e, "background_size", ParamValue::Float(18.0));
    set(e, "background_radius", ParamValue::Float(12.0));
}

/// A group named `name` around the layers `members`; returns the group followed by them.
fn group(uid: u64, name: &str, canvas: (f64, f64), shown: bool, mut members: Vec<EffectInstance>) -> Vec<EffectInstance> {
    let mut g = new_group_layer(Vec2::new(canvas.0 / 2.0, canvas.1 / 2.0));
    set(&mut g, "name", ParamValue::Text(name.into()));
    g.layer = Some(Box::new(LayerExtra { uid, ..Default::default() }));
    g.enabled = shown;
    for m in &mut members {
        m.layer.get_or_insert_with(Default::default).group = uid;
    }
    members.insert(0, g);
    members
}

/// An arrow that follows the box `from` and the box `to`.
fn arrow(uid: u64, name: &str, from: (u64, u32), to: (u64, u32), elbow: bool) -> EffectInstance {
    let mut e = new_shape_layer(SHAPE_LINE, Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), vec![[-50.0, 0.0], [50.0, 0.0]]);
    set(&mut e, "name", ParamValue::Text(name.into()));
    set(&mut e, "fill_color", rgb(ACCENT));
    set(&mut e, "line_width", ParamValue::Float(6.0));
    set(&mut e, "end_cap", ParamValue::Choice(1));
    set(&mut e, "route", ParamValue::Choice(u32::from(elbow)));
    let connect = Connector { from: Some(LineEnd { uid: from.0, side: from.1 }), to: Some(LineEnd { uid: to.0, side: to.1 }) };
    e.layer = Some(Box::new(LayerExtra { uid, connect: Some(connect), ..Default::default() }));
    e
}

fn bar(uid: u64, name: &str, pos: (f64, f64), size: (f64, f64)) -> EffectInstance {
    shape(uid, name, 0, pos, size, ACCENT)
}

/// The heading every template but the big number starts with.
fn title(words: &str, portrait: bool) -> EffectInstance {
    if portrait { area(1, "Title", words, 120.0, 220.0, 840.0, 68.0, "Bold", true) } else { area(1, "Title", words, 200.0, 140.0, 1520.0, 60.0, "Bold", true) }
}

/// The text control of item `n` and the switch that shows it.
fn item_controls(controls: &mut Vec<TemplateControl>, word: &str, n: u64, group: u64, label: u64) {
    let key = word.to_ascii_lowercase();
    controls.push(ctl(&format!("{key}_{n}"), &format!("{word} {n}"), label, "text"));
    controls.push(ctl(&format!("show_{n}"), &format!("Show {word} {n}"), group, "enabled"));
}

fn build(id: &str, portrait: bool) -> GraphicsTemplate {
    let canvas = if portrait { (1080.0, 1920.0) } else { (1920.0, 1080.0) };
    let (name, description, mut layers, controls) = match id {
        "explain-process" => process(canvas, portrait),
        "explain-comparison" => comparison(canvas, portrait),
        "explain-timeline" => stack(canvas, portrait, true),
        "explain-number" => number(portrait),
        "explain-list" => stack(canvas, portrait, false),
        _ => architecture(canvas, portrait),
    };
    // lines are painted under the boxes they join
    layers.sort_by_key(|e| !e.params.contains_key("end_cap"));
    let mut t = builtin(id, name, "Explainers", description, 8, layers, controls);
    if portrait {
        t.canvas = [1080, 1920];
    }
    t
}

type Parts = (&'static str, &'static str, Vec<EffectInstance>, Vec<TemplateControl>);

/// Three to six numbered steps joined by arrows.
fn process(canvas: (f64, f64), portrait: bool) -> Parts {
    const WORDS: [&str; 6] = ["1. Collect", "2. Sort", "3. Cut", "4. Grade", "5. Mix", "6. Deliver"];
    let mut layers = vec![title("How it works", portrait)];
    let mut controls = vec![ctl("title", "Title", 1, "text")];
    for (i, words) in (0u64..).zip(WORDS) {
        let n = i + 1;
        let (col, row) = ((i % 3) as f64, (i / 3) as f64);
        let mut label = if portrait {
            area(10 * n + 1, &format!("Step {n} Text"), words, 140.0, 520.0 + 200.0 * i as f64, 800.0, 50.0, "SemiBold", true)
        } else {
            area(10 * n + 1, &format!("Step {n} Text"), words, 220.0 + 530.0 * col, 420.0 + 300.0 * row, 420.0, 34.0, "SemiBold", true)
        };
        card(&mut label);
        let mut members = Vec::new();
        if i > 0 {
            let from = 10 * i + 1;
            let to = 10 * n + 1;
            let (a, b, elbow) = if portrait {
                (BOTTOM, TOP, false)
            } else if i % 3 == 0 {
                (BOTTOM, TOP, true)
            } else {
                (RIGHT, LEFT, false)
            };
            members.push(arrow(10 * n + 2, &format!("Arrow {i}"), (from, a), (to, b), elbow));
        }
        members.push(label);
        layers.extend(group(10 * n, &format!("Step {n}"), canvas, n <= 3, members));
        item_controls(&mut controls, "Step", n, 10 * n, 10 * n + 1);
    }
    ("Explainer – Process", "Three to six steps joined by arrows.", layers, controls)
}

/// Two columns (portrait: two blocks) with a heading and three points each.
fn comparison(canvas: (f64, f64), portrait: bool) -> Parts {
    let mut layers = vec![title("Before and after", portrait)];
    let mut controls = vec![ctl("title", "Title", 1, "text")];
    let sides = [("Left", "Before", ["Slow", "Manual", "Easy to break"]), ("Right", "After", ["Fast", "Automatic", "Repeatable"])];
    for (s, (side, heading, points)) in (0u64..).zip(sides) {
        let base = 10 * (s + 1);
        let right = s as f64;
        let mut head = if portrait {
            area(base + 1, &format!("{side} Heading"), heading, 140.0, 420.0 + 620.0 * right, 800.0, 54.0, "Bold", true)
        } else {
            area(base + 1, &format!("{side} Heading"), heading, 220.0 + 800.0 * right, 340.0, 680.0, 48.0, "Bold", true)
        };
        card(&mut head);
        layers.extend(group(base, side, canvas, true, vec![head]));
        controls.push(ctl(&format!("{}_heading", side.to_ascii_lowercase()), &format!("{side} Heading"), base + 1, "text"));
        for (j, words) in (0u64..).zip(points) {
            let n = j + 1;
            let gid = 100 * (s + 1) + 10 * n;
            let point = if portrait {
                area(gid + 1, &format!("{side} {n} Text"), words, 140.0, 580.0 + 620.0 * right + 140.0 * j as f64, 800.0, 50.0, "Regular", true)
            } else {
                area(gid + 1, &format!("{side} {n} Text"), words, 220.0 + 800.0 * right, 500.0 + 150.0 * j as f64, 680.0, 36.0, "Regular", true)
            };
            layers.extend(group(gid, &format!("{side} {n}"), canvas, true, vec![point]));
            controls.push(ctl(&format!("{}_{n}", side.to_ascii_lowercase()), &format!("{side} Point {n}"), gid + 1, "text"));
        }
    }
    layers.push(if portrait { bar(2, "Divider", (540.0, 1010.0), (600.0, 4.0)) } else { bar(2, "Divider", (960.0, 620.0), (4.0, 540.0)) });
    ("Explainer – Comparison", "Two sides with a heading and three points each.", layers, controls)
}

/// Up to five entries under each other: a timeline (with its rule) or a bullet list.
fn stack(canvas: (f64, f64), portrait: bool, timeline: bool) -> Parts {
    let (word, words): (&str, [&str; 5]) = if timeline {
        ("Event", ["2024 – Idea", "2025 – Prototype", "2026 – Release", "2027 – Growth", "2028 – Next"])
    } else {
        ("Point", ["Local first", "Open formats", "No subscriptions", "Works offline", "Free software"])
    };
    let mut layers = vec![title(if timeline { "Timeline" } else { "Key points" }, portrait)];
    let mut controls = vec![ctl("title", "Title", 1, "text")];
    for (i, words) in (0u64..).zip(words) {
        let n = i + 1;
        let (x, y, width, size) = if portrait { (240.0, 520.0 + 210.0 * i as f64, 720.0, 50.0) } else { (420.0, 330.0 + 130.0 * i as f64, 1200.0, 36.0) };
        let label = area(10 * n + 1, &format!("{word} {n} Text"), words, x, y, width, size, "Regular", false);
        let mut dot = shape(10 * n + 2, &format!("{word} {n} Dot"), 1, (x - 60.0, y + size * 0.6), (26.0, 26.0), ACCENT);
        set(&mut dot, "name", ParamValue::Text(format!("{word} {n} Dot")));
        layers.extend(group(10 * n, &format!("{word} {n}"), canvas, n <= 3, vec![dot, label]));
        item_controls(&mut controls, word, n, 10 * n, 10 * n + 1);
    }
    if timeline {
        layers.insert(1, if portrait { bar(2, "Rule", (180.0, 980.0), (6.0, 960.0)) } else { bar(2, "Rule", (360.0, 630.0), (6.0, 600.0)) });
        ("Explainer – Timeline", "Up to five dated events down a line.", layers, controls)
    } else {
        ("Explainer – List", "Up to five points that can appear one by one.", layers, controls)
    }
}

/// One large figure between a heading and an explanation.
fn number(portrait: bool) -> Parts {
    let (head, figure, note) = if portrait {
        (
            area(1, "Title", "Time saved", 120.0, 240.0, 840.0, 68.0, "Bold", true),
            area(2, "Number", "75 %", 120.0, 620.0, 840.0, 220.0, "Bold", true),
            area(3, "Caption", "less time spent on the same edit", 140.0, 1300.0, 800.0, 56.0, "Regular", true),
        )
    } else {
        (
            area(1, "Title", "Time saved", 200.0, 160.0, 1520.0, 60.0, "Bold", true),
            area(2, "Number", "75 %", 200.0, 380.0, 1520.0, 220.0, "Bold", true),
            area(3, "Caption", "less time spent on the same edit", 260.0, 760.0, 1400.0, 48.0, "Regular", true),
        )
    };
    let mut figure = figure;
    set(&mut figure, "fill_color", rgb(ACCENT));
    let mut note = note;
    set(&mut note, "fill_color", rgb(SOFT));
    let controls = vec![
        ctl("title", "Title", 1, "text"),
        ctl("number", "Number", 2, "text"),
        ctl("caption", "Caption", 3, "text"),
        ctl("color", "Number Color", 2, "fill_color"),
    ];
    ("Explainer – Big Number", "A large figure with a heading and an explanation.", vec![head, figure, note], controls)
}

/// Four boxes: a client, a service, and the two things the service talks to.
fn architecture(canvas: (f64, f64), portrait: bool) -> Parts {
    const WORDS: [&str; 4] = ["Client", "Service", "Database", "Cache"];
    // x, y, width of each box
    let places: [(f64, f64, f64); 4] = if portrait {
        [(240.0, 520.0, 600.0), (240.0, 860.0, 600.0), (110.0, 1230.0, 600.0), (370.0, 1510.0, 600.0)]
    } else {
        [(220.0, 540.0, 340.0), (780.0, 540.0, 340.0), (1340.0, 340.0, 340.0), (1340.0, 740.0, 340.0)]
    };
    let size = if portrait { 50.0 } else { 36.0 };
    let mut layers = vec![title("Architecture", portrait)];
    let mut controls = vec![ctl("title", "Title", 1, "text")];
    for (i, (words, (x, y, width))) in (0u64..).zip(WORDS.into_iter().zip(places)) {
        let n = i + 1;
        let mut label = area(10 * n + 1, &format!("Box {n} Text"), words, x, y, width, size, "SemiBold", true);
        card(&mut label);
        let mut members = Vec::new();
        if i > 0 {
            // boxes 3 and 4 both hang off the service
            let from = if i == 1 { 1 } else { 2 };
            let (a, b, elbow) = match (portrait, i) {
                (false, 1) => (RIGHT, LEFT, false),
                (false, _) => (RIGHT, LEFT, true),
                (true, 1) => (BOTTOM, TOP, false),
                (true, 2) => (LEFT, TOP, true),
                (true, _) => (RIGHT, TOP, true),
            };
            members.push(arrow(10 * n + 2, &format!("Link {i}"), (10 * from + 1, a), (10 * n + 1, b), elbow));
        }
        members.push(label);
        layers.extend(group(10 * n, &format!("Box {n}"), canvas, true, members));
        item_controls(&mut controls, "Box", n, 10 * n, 10 * n + 1);
    }
    ("Explainer – Architecture", "Four boxes joined by connectors that follow them.", layers, controls)
}
