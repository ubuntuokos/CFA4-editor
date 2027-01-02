use serde_json::{Value, json};

use crate::eval::{self, Node, Paint, Style};
use crate::model::*;
use crate::{Error, dotlottie, parse};

fn anim(layers: Value) -> Value {
    json!({"v": "5.7.0", "fr": 25, "ip": 0, "op": 50, "w": 200, "h": 100, "nm": "test", "layers": layers})
}

fn shape_layer(shapes: Value) -> Value {
    json!({"ty": 4, "nm": "shapes", "ind": 1, "ip": 0, "op": 50, "st": 0, "ks": {}, "shapes": shapes})
}

fn read(v: &Value) -> crate::Parsed {
    match parse(v.to_string().as_bytes()) {
        Ok(p) => p,
        Err(e) => panic!("parse failed: {e}"),
    }
}

fn frame(v: &Value, f: f64) -> eval::Frame {
    eval::frame(&read(v).animation, f)
}

/// The shape draws of the first layer, bottom to top.
fn draws(fr: &eval::Frame) -> Vec<eval::ShapeNode> {
    fn walk(n: &[Node], out: &mut Vec<eval::ShapeNode>) {
        for x in n {
            match x {
                Node::Layer(l) => walk(&l.children, out),
                Node::Shape(s) => out.push(s.clone()),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&fr.nodes, &mut out);
    out
}

fn bbox(s: &eval::ShapeNode) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for c in &s.path {
        for p in std::iter::once(&c.start).chain(c.cubics.iter().map(|q| &q[2])) {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
    }
    b
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn red_fill() -> Value {
    json!({"ty": "fl", "nm": "Red", "c": {"a": 0, "k": [1, 0, 0, 1]}, "o": {"a": 0, "k": 100}, "r": 1})
}

#[test]
fn reads_the_header_and_a_rect() {
    let v = anim(json!([shape_layer(json!([{"ty": "rc", "p": {"a": 0, "k": [50, 40]}, "s": {"a": 0, "k": [20, 10]}, "r": {"a": 0, "k": 0}}, red_fill()]))]));
    let p = read(&v);
    assert_eq!((p.animation.width, p.animation.height, p.animation.frame_rate), (200.0, 100.0, 25.0));
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let d = draws(&eval::frame(&p.animation, 0.0));
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].paint, Paint::Solid([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(d[0].style, Style::Fill(FillRule::NonZero));
    let b = bbox(&d[0]);
    assert!(close(b[0], 40.0) && close(b[1], 35.0) && close(b[2], 60.0) && close(b[3], 45.0), "{b:?}");
}

#[test]
fn keyframes_interpolate_linearly_eased_and_held() {
    let lin = json!({"a": 1, "k": [{"t": 0, "s": [0, 0], "o": {"x": [0.0], "y": [0.0]}, "i": {"x": [1.0], "y": [1.0]}}, {"t": 10, "s": [100, 0]}]});
    let p = Prop { keys: Vec::new() };
    assert!(eval::value(&p, 3.0).is_empty());
    let v = anim(json!([shape_layer(json!([{"ty": "el", "p": lin, "s": {"a": 0, "k": [10, 10]}}, red_fill()]))]));
    let b = bbox(&draws(&frame(&v, 5.0))[0]);
    assert!(close((b[0] + b[2]) / 2.0, 50.0), "{b:?}");
    // Ease in-out: slower at the start.
    let eased = json!({"a": 1, "k": [{"t": 0, "s": [0], "o": {"x": [0.42], "y": [0.0]}, "i": {"x": [0.58], "y": [1.0]}}, {"t": 10, "s": [100]}]});
    let mut cx = read(&anim(json!([{"ty": 3, "ks": {"o": eased}}]))).animation;
    let LayerKind::Null = cx.layers[0].kind else { panic!("null") };
    let op = std::mem::take(&mut cx.layers[0].transform.opacity);
    let at2 = eval::value(&op, 2.0)[0];
    assert!(at2 < 20.0 && at2 > 0.0, "{at2}");
    assert!(close(eval::value(&op, 5.0)[0], 50.0));
    let held = json!({"a": 1, "k": [{"t": 0, "s": [10], "h": 1}, {"t": 10, "s": [90]}]});
    let a = read(&anim(json!([{"ty": 3, "ks": {"o": held}}]))).animation;
    assert_eq!(eval::value(&a.layers[0].transform.opacity, 9.0), vec![10.0]);
    assert_eq!(eval::value(&a.layers[0].transform.opacity, 10.0), vec![90.0]);
    // Old files: the end value in `e`, the last key has only `t`.
    let old = json!({"a": 1, "k": [{"t": 0, "s": [0], "e": [40]}, {"t": 10}]});
    let a = read(&anim(json!([{"ty": 3, "ks": {"o": old}}]))).animation;
    assert!(close(eval::value(&a.layers[0].transform.opacity, 5.0)[0], 20.0));
}

impl Default for Prop {
    fn default() -> Self {
        Prop::constant(vec![100.0])
    }
}

#[test]
fn layer_transform_and_parent_chain() {
    let child = json!({"ty": 4, "ind": 2, "parent": 1, "ip": 0, "op": 50, "ks": {"p": {"a": 0, "k": [10, 0]}},
        "shapes": [{"ty": "rc", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [2, 2]}, "r": {"a": 0, "k": 0}}, red_fill()]});
    let parent = json!({"ty": 3, "ind": 1, "ip": 0, "op": 50, "ks": {"p": {"a": 0, "k": [100, 50]}, "s": {"a": 0, "k": [200, 200]}}});
    let b = bbox(&draws(&frame(&anim(json!([child, parent])), 0.0))[0]);
    // Parent scales 2× around its origin then moves by (100, 50): child centre (10, 0) → (120, 50).
    assert!(close(b[0], 118.0) && close(b[2], 122.0) && close(b[1], 48.0), "{b:?}");
    // A parent cycle ends at the chain limit instead of looping.
    let a = json!({"ty": 4, "ind": 1, "parent": 2, "ks": {}, "shapes": [{"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}}, red_fill()]});
    let b = json!({"ty": 3, "ind": 2, "parent": 1, "ks": {}});
    assert_eq!(draws(&frame(&anim(json!([a, b])), 0.0)).len(), 1);
}

#[test]
fn split_position_rotation_and_anchor() {
    let l = json!({"ty": 4, "ip": 0, "op": 50, "ks": {"p": {"s": true, "x": {"a": 0, "k": 100}, "y": {"a": 0, "k": 50}}, "a": {"k": [5, 0]}, "r": {"k": 90}},
        "shapes": [{"ty": "rc", "p": {"k": [5, 0]}, "s": {"k": [10, 2]}, "r": {"k": 0}}, red_fill()]});
    let b = bbox(&draws(&frame(&anim(json!([l])), 0.0))[0]);
    // A 10×2 bar centred on the anchor, turned 90°: 2 wide, 10 tall around (100, 50).
    assert!(close(b[0], 99.0) && close(b[2], 101.0) && close(b[1], 45.0) && close(b[3], 55.0), "{b:?}");
}

#[test]
fn groups_styles_and_draw_order() {
    // Lottie lists the top item first: the green fill (first) is drawn above the red one.
    let items = json!([
        {"ty": "gr", "nm": "top", "it": [
            {"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [10, 10]}},
            {"ty": "fl", "c": {"k": [0, 1, 0, 1]}, "o": {"k": 100}},
            {"ty": "tr", "p": {"k": [50, 50]}, "o": {"k": 50}}
        ]},
        {"ty": "rc", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}, "r": {"k": 0}},
        red_fill()
    ]);
    let d = draws(&frame(&anim(json!([shape_layer(items)])), 0.0));
    assert_eq!(d.len(), 2);
    // The red fill covers both the group's ellipse and the rect; it is drawn first (bottom).
    assert_eq!(d[0].paint, Paint::Solid([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(d[0].path.len(), 2);
    assert_eq!(d[1].paint, Paint::Solid([0.0, 1.0, 0.0, 1.0]));
    assert!(close(d[1].opacity, 0.5));
    let b = bbox(&d[1]);
    assert!(close(b[0], 45.0) && close(b[2], 55.0), "{b:?}");
}

#[test]
fn paths_stars_polygons_and_strokes() {
    let path =
        json!({"ty": "sh", "ks": {"a": 0, "k": {"c": true, "v": [[0, 0], [10, 0], [10, 10]], "i": [[0, 0], [0, 0], [0, 0]], "o": [[0, 0], [0, 0], [0, 0]]}}});
    let star = json!({"ty": "sr", "sy": 1, "p": {"k": [50, 50]}, "pt": {"k": 5}, "r": {"k": 0}, "or": {"k": 20}, "ir": {"k": 10}});
    let poly = json!({"ty": "sr", "sy": 2, "p": {"k": [50, 50]}, "pt": {"k": 6}, "r": {"k": 0}, "or": {"k": 20}});
    let stroke = json!({"ty": "st", "c": {"k": [0, 0, 1, 1]}, "o": {"k": 100}, "w": {"k": 3}, "lc": 1, "lj": 3, "ml": 4});
    let d = draws(&frame(
        &anim(json!([shape_layer(
            json!([{"ty": "gr", "it": [path, stroke]}, {"ty": "gr", "it": [star, red_fill()]}, {"ty": "gr", "it": [poly, red_fill()]}])
        )])),
        0.0,
    ));
    assert_eq!(d.len(), 3);
    let stroke = d.iter().find(|s| matches!(s.style, Style::Stroke { .. })).unwrap_or_else(|| panic!("stroke"));
    assert_eq!(stroke.style, Style::Stroke { width: 3.0, cap: LineCap::Butt, join: LineJoin::Bevel, miter: 4.0 });
    assert_eq!(stroke.path[0].cubics.len(), 3);
    let counts: Vec<usize> = d.iter().filter(|s| matches!(s.style, Style::Fill(_))).map(|s| s.path[0].cubics.len()).collect();
    assert!(counts.contains(&10) && counts.contains(&6), "{counts:?}");
}

#[test]
fn animated_path_morphs() {
    let k = json!({"a": 1, "k": [
        {"t": 0, "s": [{"c": false, "v": [[0, 0], [10, 0]], "i": [[0, 0], [0, 0]], "o": [[0, 0], [0, 0]]}], "o": {"x": 0, "y": 0}, "i": {"x": 1, "y": 1}},
        {"t": 10, "s": [{"c": false, "v": [[0, 0], [30, 0]], "i": [[0, 0], [0, 0]], "o": [[0, 0], [0, 0]]}]}
    ]});
    let d = draws(&frame(&anim(json!([shape_layer(json!([{"ty": "sh", "ks": k}, red_fill()]))])), 5.0));
    assert!(close(bbox(&d[0])[2], 20.0));
}

#[test]
fn gradients_trim_and_repeater() {
    let gf = json!({"ty": "gf", "t": 1, "s": {"k": [0, 0]}, "e": {"k": [100, 0]}, "o": {"k": 100}, "r": 1,
        "g": {"p": 2, "k": {"k": [0, 1, 0, 0, 1, 0, 0, 1, 0, 1, 1, 0.5]}}});
    let d = draws(&frame(&anim(json!([shape_layer(json!([{"ty": "rc", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}, "r": {"k": 0}}, gf]))])), 0.0));
    let Paint::Linear { start, end, stops } = &d[0].paint else { panic!("linear") };
    assert_eq!((*start, *end), ([0.0, 0.0], [100.0, 0.0]));
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[0].1, [1.0, 0.0, 0.0, 1.0]);
    assert!(close(stops[1].1[3], 0.5));
    let rg = json!({"ty": "gf", "t": 2, "s": {"k": [0, 0]}, "e": {"k": [10, 0]}, "h": {"k": 0}, "a": {"k": 0}, "o": {"k": 100}, "g": {"p": 2, "k": {"k": [0, 1, 1, 1, 1, 0, 0, 0]}}});
    let d = draws(&frame(&anim(json!([shape_layer(json!([{"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}}, rg]))])), 0.0));
    assert!(matches!(&d[0].paint, Paint::Radial { radius, .. } if close(*radius, 10.0)));
    let trim = json!({"ty": "tm", "s": {"k": 0}, "e": {"k": 50}, "o": {"k": 90}, "m": 1});
    let st = json!({"ty": "st", "c": {"k": [0, 0, 0, 1]}, "o": {"k": 100}, "w": {"k": 1}});
    let d = draws(&frame(&anim(json!([shape_layer(json!([{"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}}, trim, st]))])), 0.0));
    assert_eq!(d[0].trim, Some(eval::Trim { start: 0.0, end: 0.5, offset: 0.25 }));
    let rp = json!({"ty": "rp", "c": {"k": 3}, "o": {"k": 0}, "tr": {"p": {"k": [10, 0]}, "a": {"k": [0, 0]}, "s": {"k": [100, 100]}, "r": {"k": 0}, "so": {"k": 100}, "eo": {"k": 50}}});
    let d = draws(&frame(&anim(json!([shape_layer(json!([{"ty": "rc", "p": {"k": [0, 0]}, "s": {"k": [2, 2]}, "r": {"k": 0}}, red_fill(), rp]))])), 0.0));
    assert_eq!(d.len(), 3);
    let xs: Vec<f64> = d.iter().map(|s| (bbox(s)[0] + bbox(s)[2]) / 2.0).collect();
    assert_eq!(xs, vec![0.0, 10.0, 20.0]);
    assert!(close(d[0].opacity, 1.0) && close(d[2].opacity, 0.5));
}

#[test]
fn precomps_solids_masks_mattes_and_blend() {
    let v = json!({"fr": 25, "ip": 0, "op": 50, "w": 200, "h": 100, "layers": [
        {"ty": 1, "nm": "matte", "td": 1, "ind": 1, "ks": {}, "sc": "#ffffff", "sw": 50, "sh": 50},
        {"ty": 0, "nm": "pre", "ind": 2, "tt": 1, "bm": 1, "refId": "c1", "w": 100, "h": 100, "st": 0, "ks": {"p": {"k": [20, 0]}},
         "masksProperties": [{"mode": "s", "inv": true, "o": {"k": 50}, "pt": {"k": {"c": true, "v": [[0, 0], [5, 0], [5, 5]], "i": [[0,0],[0,0],[0,0]], "o": [[0,0],[0,0],[0,0]]}}}]}
    ], "assets": [{"id": "c1", "layers": [{"ty": 1, "sc": "#ff0000", "sw": 10, "sh": 10, "ks": {}, "ip": 0, "op": 100}]}]});
    let f = frame(&v, 0.0);
    assert_eq!(f.nodes.len(), 1, "the matte source is not drawn itself");
    let Node::Layer(l) = &f.nodes[0] else { panic!("layer") };
    assert_eq!(l.blend, 1);
    let Some((MatteMode::Alpha, m)) = &l.matte else { panic!("matte") };
    assert_eq!(m.len(), 1);
    assert_eq!(l.masks.len(), 2, "precomp bounds + the mask");
    assert_eq!((l.masks[1].mode, l.masks[1].inverted, l.masks[1].opacity), (MaskMode::Subtract, true, 0.5));
    let Node::Layer(inner) = &l.children[0] else { panic!("inner") };
    let Node::Shape(s) = &inner.children[0] else { panic!("solid") };
    assert_eq!(s.paint, Paint::Solid([1.0, 0.0, 0.0, 1.0]));
    assert!(close(bbox(s)[0], 20.0) && close(bbox(s)[2], 30.0));
    // A precomp that includes itself ends at the depth limit.
    let v = json!({"fr": 25, "ip": 0, "op": 50, "w": 10, "h": 10, "layers": [{"ty": 0, "refId": "x", "ks": {}}],
        "assets": [{"id": "x", "layers": [{"ty": 0, "refId": "x", "ks": {}}, {"ty": 0, "refId": "x", "ks": {}}]}]});
    let _ = frame(&v, 0.0);
}

#[test]
fn time_remap_stretch_and_layer_range() {
    let inner = json!([{"ty": 4, "ks": {"o": {"a": 1, "k": [{"t": 0, "s": [0]}, {"t": 100, "s": [100]}]}}, "shapes": [{"ty": "el", "p": {"k": [0,0]}, "s": {"k": [2,2]}}, red_fill()]}]);
    let v = json!({"fr": 25, "ip": 0, "op": 50, "w": 10, "h": 10,
        "layers": [{"ty": 0, "refId": "p", "ks": {}, "tm": {"a": 0, "k": 2}, "ip": 0, "op": 20}],
        "assets": [{"id": "p", "layers": inner}]});
    let f = frame(&v, 5.0);
    let Node::Layer(l) = &f.nodes[0] else { panic!("layer") };
    let Node::Layer(i) = &l.children[0] else { panic!("inner") };
    assert!(close(i.opacity, 0.5), "time remap 2 s × 25 fps = frame 50: {}", i.opacity);
    assert!(frame(&v, 30.0).nodes.is_empty(), "outside the layer's range");
}

#[test]
fn text_layers_images_and_markers() {
    let png = "iVBORw0KGgo=";
    let v = json!({"fr": 30, "ip": 0, "op": 60, "w": 100, "h": 100,
    "assets": [{"id": "img", "w": 4, "h": 4, "e": 1, "p": format!("data:image/png;base64,{png}")}, {"id": "ext", "w": 4, "h": 4, "p": "a.png", "u": "images/"}],
    "markers": [{"cm": "intro", "tm": 5, "dr": 10}],
    "layers": [
        {"ty": 5, "nm": "Title", "ks": {}, "t": {"d": {"k": [{"t": 0, "s": {"t": "Hello\rWorld", "f": "Sans", "s": 24, "fc": [1, 1, 1], "j": 2}}]}}},
        {"ty": 2, "refId": "img", "ks": {}}
    ]});
    let p = read(&v);
    assert_eq!(p.animation.images["img"].data, vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert!(p.warnings.iter().any(|w| w.message.contains("outside the file")));
    assert_eq!(p.animation.markers, vec![Marker { name: "intro".into(), start: 5.0, duration: 10.0 }]);
    assert_eq!(p.animation.text_layers(), vec![("Title".into(), "Hello\nWorld".into())]);
    let f = eval::frame(&p.animation, 0.0);
    let kinds: Vec<&str> = f
        .nodes
        .iter()
        .filter_map(|n| if let Node::Layer(l) = n { l.children.first() } else { None })
        .map(|c| match c {
            Node::Image(_) => "image",
            Node::Text(t) if t.justify == 2 && t.size == 24.0 => "text",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, vec!["image", "text"]);
}

#[test]
fn unsupported_items_warn_and_the_rest_draws() {
    let v = anim(json!([
        {"ty": 4, "nm": "L", "ks": {}, "ef": [{"ty": 5}], "shapes": [
            {"ty": "rd", "r": {"k": 5}}, {"ty": "zz"}, {"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [4, 4]}},
            {"ty": "st", "c": {"k": [0,0,0,1]}, "o": {"k": 100}, "w": {"k": 1}, "d": [{"n": "d", "v": {"k": 2}}]}
        ]},
        {"ty": 13, "nm": "cam", "ks": {}},
        {"ty": 4, "ks": {"o": {"k": 100, "x": "wiggle(1,2)"}}, "shapes": []}
    ]));
    let p = read(&v);
    let msgs: Vec<&str> = p.warnings.iter().map(|w| w.message.as_str()).collect();
    for needle in ["(rounded corners)", "(zig-zag)", "dashed", "effects", "camera", "expressions"] {
        assert!(msgs.iter().any(|m| m.contains(needle)), "{needle}: {msgs:?}");
    }
    assert!(p.warnings.iter().any(|w| w.at == "L"));
    assert_eq!(draws(&eval::frame(&p.animation, 0.0)).len(), 1);
}

#[test]
fn color_names_and_frame_at() {
    let v = anim(json!([shape_layer(
        json!([{"ty": "gr", "it": [{"ty": "el", "p": {"k": [0,0]}, "s": {"k": [1,1]}}, red_fill()]}, {"ty": "st", "nm": "Outline", "c": {"k": [0,0,0,1]}, "o": {"k": 100}, "w": {"k": 1}}])
    )]));
    let a = read(&v).animation;
    assert_eq!(a.color_names(), vec!["Red".to_string(), "Outline".to_string()]);
    assert!(close(eval::frame_at(&a, cfa4_time::Tick(cfa4_time::TICKS_PER_SECOND)), 25.0));
    // Colours written 0..255 (old files) are read as 0..1.
    assert_eq!(crate::parse::color4(&[255.0, 0.0, 127.5]), [1.0, 0.0, 0.5, 1.0]);
}

#[test]
fn hostile_input_is_refused_or_bounded() {
    for bad in [
        &b"not json"[..],
        b"[]",
        b"{}",
        br#"{"layers": [], "w": 0, "h": 10}"#,
        br#"{"layers": [], "w": 10, "h": 10, "fr": 0}"#,
        br#"{"layers": [], "w": 10, "h": 10, "ip": 5, "op": 5}"#,
    ] {
        assert!(parse(bad).is_err(), "{}", String::from_utf8_lossy(bad));
    }
    let big = vec![b' '; crate::MAX_FILE_BYTES + 1];
    assert!(matches!(parse(&big), Err(Error::TooLarge { .. })));
    let many: Vec<Value> = (0..crate::MAX_LAYERS + 1).map(|_| json!({"ty": 3, "ks": {}})).collect();
    assert!(matches!(parse(anim(Value::Array(many)).to_string().as_bytes()), Err(Error::Limit(_))));
    let keys: Vec<Value> = (0..crate::MAX_KEYS + 1).map(|i| json!({"t": i, "s": [0]})).collect();
    assert!(matches!(parse(anim(json!([{"ty": 3, "ks": {"o": {"a": 1, "k": keys}}}])).to_string().as_bytes()), Err(Error::Limit(_))));
    // Deep groups, huge repeaters nested in each other, odd numbers: bounded, no panic.
    let mut g = json!([{"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [1, 1]}}, red_fill()]);
    for _ in 0..40 {
        g = json!([{"ty": "gr", "it": g}]);
    }
    let deep = read(&anim(json!([shape_layer(g.clone())])));
    assert!(deep.warnings.iter().any(|w| w.message.contains("nested deeper")));
    assert!(draws(&eval::frame(&deep.animation, 0.0)).is_empty());
    for _ in 0..100 {
        g = json!([{"ty": "gr", "it": g}]);
    }
    assert!(matches!(parse(anim(json!([shape_layer(g)])).to_string().as_bytes()), Err(Error::Json(_))), "JSON nesting is bounded by the reader");
    let mut r = json!([{"ty": "el", "p": {"k": [0, 0]}, "s": {"k": [1, 1]}}, red_fill(), {"ty": "rp", "c": {"k": 1e9}, "o": {"k": -1e9}, "tr": {"s": {"k": [1e300, -5]}}}]);
    for _ in 0..4 {
        r = json!([{"ty": "gr", "it": r}, {"ty": "rp", "c": {"k": 1000}, "tr": {}}]);
    }
    let d = draws(&frame(&anim(json!([shape_layer(r)])), 0.0));
    assert!(d.len() <= crate::eval::FRAME_BUDGET);
    let odd = anim(json!([{"ty": 4, "sr": 0, "ks": {"s": {"k": "x"}, "r": {"k": [1e308]}, "p": {"a": 1, "k": [{"t": 1e308, "s": [1]}, {"t": -1e308}]}},
        "shapes": [{"ty": "sr", "pt": {"k": 1e12}, "or": {"k": 1}}, {"ty": "sh", "ks": {"k": {"v": [[1], "x", [0, 0]], "i": 5}}}, {"ty": "gf", "g": {"p": 1e9, "k": {"k": [1]}}}, red_fill()]}]));
    let a = read(&odd).animation;
    for f in [f64::NAN, f64::INFINITY, -1e300, 0.0, 49.0] {
        let _ = eval::frame(&a, f);
    }
    assert!(crate::parse::base64("a*b").is_none());
}

#[test]
fn dotlottie_picks_the_animation() {
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let v2 = br#"{"version": "2", "animations": [{"id": "a1"}, {"id": "b2"}], "initial": {"animation": "b2"}}"#;
    let n = names(&["manifest.json", "a/a1.json", "a/b2.json", "i/img.png"]);
    let p = dotlottie::pick(Some(v2), &n, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((p.entry.as_str(), p.id.as_str(), p.images.as_str()), ("a/b2.json", "b2", "i/"));
    assert_eq!(dotlottie::pick(Some(v2), &n, Some("a1")).map(|p| p.entry).ok(), Some("a/a1.json".to_string()));
    assert!(dotlottie::pick(Some(v2), &n, Some("zz")).is_err());
    let v1 = br#"{"version": "1.0", "animations": [{"id": "x"}], "activeAnimationId": "x"}"#;
    let p = dotlottie::pick(Some(v1), &names(&["manifest.json", "animations/x.json"]), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((p.entry.as_str(), p.images.as_str()), ("animations/x.json", "images/"));
    let p = dotlottie::pick(None, &names(&["a/z.json", "a/y.json"]), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(p.id, "y");
    assert!(dotlottie::pick(None, &names(&["readme.txt"]), None).is_err());
    assert!(dotlottie::pick(Some(b"{"), &n, None).is_err());
}
