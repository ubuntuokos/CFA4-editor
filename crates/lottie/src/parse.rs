//! Lottie JSON → [`Animation`], with the limits of 21.7 and a warning for everything left out.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::model::*;
use crate::{Error, MAX_FILE_BYTES, MAX_GROUP_DEPTH, MAX_IMAGE_BYTES, MAX_KEYS, MAX_LAYERS, MAX_TEXT_CHARS, MAX_VERTICES, Parsed, Warning};

/// Reads a Lottie JSON document.
pub fn parse(bytes: &[u8]) -> Result<Parsed, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge { bytes: bytes.len() });
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|e| Error::Json(e.to_string()))?;
    let obj = root.as_object().ok_or_else(|| Error::NotLottie("the top level is not an object".into()))?;
    let mut cx = Cx::default();
    cx.read(obj)
}

#[derive(Default)]
struct Cx {
    warnings: Vec<Warning>,
    layers: usize,
    vertices: usize,
    at: Vec<String>,
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn num_or(v: Option<&Value>, d: f64) -> f64 {
    num(v).unwrap_or(d)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        _ => false,
    }
}

fn text(v: Option<&Value>) -> String {
    let s = v.and_then(Value::as_str).unwrap_or("");
    s.chars().take(MAX_TEXT_CHARS).collect()
}

fn numbers(v: &Value) -> Option<Vec<f64>> {
    match v {
        Value::Number(_) => num(Some(v)).map(|x| vec![x]),
        Value::Array(a) => {
            let mut out = Vec::with_capacity(a.len().min(64));
            for x in a.iter().take(64) {
                out.push(num(Some(x))?);
            }
            Some(out)
        }
        _ => None,
    }
}

fn point(v: Option<&Value>) -> Option<[f64; 2]> {
    let a = v?.as_array()?;
    Some([num(a.first())?, num(a.get(1))?])
}

fn ease(v: Option<&Value>) -> Vec<(f64, f64)> {
    let Some(o) = v.and_then(Value::as_object) else { return Vec::new() };
    let xs = o.get("x").and_then(numbers).unwrap_or_default();
    let ys = o.get("y").and_then(numbers).unwrap_or_default();
    xs.into_iter().zip(ys).map(|(x, y)| (x.clamp(0.0, 1.0), y)).collect()
}

impl Cx {
    fn warn(&mut self, message: impl Into<String>) {
        let at = self.at.join(" › ");
        let w = Warning { at, message: message.into() };
        if self.warnings.len() < 1000 && !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }

    fn read(&mut self, obj: &Map<String, Value>) -> Result<Parsed, Error> {
        let layers_v = obj.get("layers").and_then(Value::as_array).ok_or_else(|| Error::NotLottie("there is no `layers` list".into()))?;
        let width = num(obj.get("w")).ok_or_else(|| Error::NotLottie("there is no width (`w`)".into()))?;
        let height = num(obj.get("h")).ok_or_else(|| Error::NotLottie("there is no height (`h`)".into()))?;
        if !(1.0..=16384.0).contains(&width) || !(1.0..=16384.0).contains(&height) {
            return Err(Error::Limit(format!("the size {width}×{height} is outside 1–16384")));
        }
        let frame_rate = num(obj.get("fr")).unwrap_or(30.0);
        if !(0.1..=1000.0).contains(&frame_rate) {
            return Err(Error::NotLottie(format!("the frame rate {frame_rate} is outside 0.1–1000")));
        }
        let in_frame = num_or(obj.get("ip"), 0.0);
        let out_frame = num_or(obj.get("op"), in_frame + frame_rate);
        if out_frame <= in_frame {
            return Err(Error::NotLottie("the animation ends before it starts (`op` ≤ `ip`)".into()));
        }
        let mut precomps = BTreeMap::new();
        let mut images = BTreeMap::new();
        for a in obj.get("assets").and_then(Value::as_array).into_iter().flatten() {
            let Some(a) = a.as_object() else { continue };
            let id = match a.get("id") {
                Some(Value::String(s)) => s.chars().take(200).collect::<String>(),
                Some(Value::Number(n)) => n.to_string(),
                _ => continue,
            };
            if let Some(ls) = a.get("layers").and_then(Value::as_array) {
                self.at.push(format!("precomp {id}"));
                let list = self.layers(ls)?;
                self.at.pop();
                precomps.insert(id, list);
            } else if let Some(img) = self.image(&id, a) {
                images.insert(id, img);
            }
        }
        let layers = self.layers(layers_v)?;
        let mut markers = Vec::new();
        for m in obj.get("markers").and_then(Value::as_array).into_iter().flatten().take(10_000) {
            let Some(m) = m.as_object() else { continue };
            markers.push(Marker { name: text(m.get("cm")), start: num_or(m.get("tm"), 0.0), duration: num_or(m.get("dr"), 0.0).max(0.0) });
        }
        if obj.contains_key("fonts") && obj.get("chars").is_some_and(|c| c.as_array().is_some_and(|a| !a.is_empty())) {
            self.warn("glyph outlines (`chars`) are not used; text is drawn with CFA4's own fonts");
        }
        let animation = Animation { name: text(obj.get("nm")), width, height, frame_rate, in_frame, out_frame, layers, precomps, images, markers };
        let mut warnings = std::mem::take(&mut self.warnings);
        warnings.sort();
        Ok(Parsed { animation, warnings })
    }

    fn image(&mut self, id: &str, a: &Map<String, Value>) -> Option<Image> {
        let p = a.get("p").and_then(Value::as_str)?;
        let width = num_or(a.get("w"), 0.0).max(0.0);
        let height = num_or(a.get("h"), 0.0).max(0.0);
        let Some(rest) = p.strip_prefix("data:") else {
            self.at.push(format!("image {id}"));
            self.warn("an image outside the file is not loaded (only embedded `data:` PNG and JPEG images)");
            self.at.pop();
            return None;
        };
        let (head, data) = rest.split_once(',')?;
        let mime = head.split(';').next().unwrap_or("").to_ascii_lowercase();
        if !head.ends_with(";base64") || !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/jpg") {
            self.at.push(format!("image {id}"));
            self.warn(format!("the embedded image type `{mime}` is not supported (PNG and JPEG are)"));
            self.at.pop();
            return None;
        }
        if data.len() / 4 * 3 > MAX_IMAGE_BYTES {
            self.at.push(format!("image {id}"));
            self.warn("the embedded image is too large");
            self.at.pop();
            return None;
        }
        let Some(bytes) = base64(data) else {
            self.at.push(format!("image {id}"));
            self.warn("the embedded image data is not valid base64");
            self.at.pop();
            return None;
        };
        Some(Image { width, height, mime, data: bytes })
    }

    fn layers(&mut self, list: &[Value]) -> Result<Vec<Layer>, Error> {
        let mut out = Vec::new();
        for v in list {
            self.layers += 1;
            if self.layers > MAX_LAYERS {
                return Err(Error::Limit(format!("more than {MAX_LAYERS} layers")));
            }
            let Some(o) = v.as_object() else { continue };
            let name = text(o.get("nm"));
            self.at.push(if name.is_empty() { "layer".into() } else { name.clone() });
            let layer = self.layer(name, o);
            self.at.pop();
            if let Some(l) = layer? {
                out.push(l);
            }
        }
        Ok(out)
    }

    fn layer(&mut self, name: String, o: &Map<String, Value>) -> Result<Option<Layer>, Error> {
        if truthy(o.get("hd")) {
            return Ok(None);
        }
        if truthy(o.get("ddd")) {
            self.warn("3D layers are drawn flat");
        }
        if o.get("ef").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            self.warn("layer effects (`ef`) are not supported and are left out");
        }
        let ty = num(o.get("ty")).map(|t| t as i64).unwrap_or(-1);
        let kind = match ty {
            0 => {
                let id = match o.get("refId") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                let time_remap = o.get("tm").map(|v| self.prop(Some(v), vec![0.0])).transpose()?;
                LayerKind::Precomp { id, width: num_or(o.get("w"), 0.0).max(0.0), height: num_or(o.get("h"), 0.0).max(0.0), time_remap }
            }
            1 => LayerKind::Solid {
                color: hex_color(o.get("sc").and_then(Value::as_str).unwrap_or("#000000")),
                width: num_or(o.get("sw"), 0.0).max(0.0),
                height: num_or(o.get("sh"), 0.0).max(0.0),
            },
            2 => LayerKind::Image {
                id: match o.get("refId") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                },
            },
            3 => LayerKind::Null,
            4 => LayerKind::Shapes(self.shapes(o.get("shapes"), 0)?),
            5 => LayerKind::Text(self.text_docs(o.get("t"))?),
            other => {
                let what = match other {
                    6 => "audio",
                    13 => "camera",
                    15 => "data",
                    _ => "unknown",
                };
                self.warn(format!("a layer of type {other} ({what}) is not drawn"));
                return Ok(None);
            }
        };
        let transform = self.transform(o.get("ks"))?;
        let mut masks = Vec::new();
        for m in o.get("masksProperties").and_then(Value::as_array).into_iter().flatten() {
            let Some(m) = m.as_object() else { continue };
            let mode = match m.get("mode").and_then(Value::as_str).unwrap_or("a") {
                "a" => MaskMode::Add,
                "s" => MaskMode::Subtract,
                "i" => MaskMode::Intersect,
                "n" => MaskMode::None,
                other => {
                    self.warn(format!("the mask mode `{other}` is not supported; the mask adds"));
                    MaskMode::Add
                }
            };
            if m.get("x").is_some_and(prop_is_animated_or_nonzero) {
                self.warn("mask expansion (`x`) is not supported");
            }
            let shape = self.shape_prop(m.get("pt"))?;
            let opacity = self.prop(m.get("o"), vec![100.0])?;
            masks.push(Mask { mode, inverted: truthy(m.get("inv")), shape, opacity });
        }
        let matte = match num(o.get("tt")).map(|t| t as i64) {
            Some(1) => Some(MatteMode::Alpha),
            Some(2) => Some(MatteMode::AlphaInverted),
            Some(3) => Some(MatteMode::Luma),
            Some(4) => Some(MatteMode::LumaInverted),
            Some(0) | None => None,
            Some(other) => {
                self.warn(format!("the track matte mode {other} is not supported"));
                None
            }
        };
        let blend = num(o.get("bm")).map(|b| b.clamp(0.0, 255.0) as u8).unwrap_or(0);
        if blend > 15 {
            self.warn(format!("the blend mode {blend} is not supported; it draws normally"));
        }
        let stretch = num_or(o.get("sr"), 1.0);
        Ok(Some(Layer {
            name,
            index: num(o.get("ind")).map(|i| i as i64),
            parent: num(o.get("parent")).map(|i| i as i64),
            kind,
            in_frame: num_or(o.get("ip"), f64::MIN),
            out_frame: num_or(o.get("op"), f64::MAX),
            start: num_or(o.get("st"), 0.0),
            stretch: if stretch.abs() < 1e-6 { 1.0 } else { stretch },
            transform,
            masks,
            matte,
            matte_parent: num(o.get("tp")).map(|i| i as i64),
            matte_source: truthy(o.get("td")),
            blend: if blend > 15 { 0 } else { blend },
        }))
    }

    fn text_docs(&mut self, v: Option<&Value>) -> Result<Vec<(f64, TextValue)>, Error> {
        let Some(t) = v.and_then(Value::as_object) else { return Ok(Vec::new()) };
        if t.get("a").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            self.warn("text animators (`a`) are not supported; the text is drawn without them");
        }
        if t.get("p").and_then(Value::as_object).is_some_and(|p| !p.is_empty()) {
            self.warn("text on a path is not supported");
        }
        let keys = t.get("d").and_then(|d| d.get("k")).and_then(Value::as_array);
        let mut out = Vec::new();
        for k in keys.into_iter().flatten().take(MAX_KEYS) {
            let Some(s) = k.get("s").and_then(Value::as_object) else { continue };
            let fc = s.get("fc").and_then(numbers).unwrap_or_else(|| vec![0.0, 0.0, 0.0]);
            let color = color4(&fc);
            let size = num_or(s.get("s"), 12.0).clamp(0.0, 10_000.0);
            out.push((
                num_or(k.get("t"), 0.0),
                TextValue {
                    text: text(s.get("t")).replace(['\u{3}', '\r'], "\n"),
                    font: text(s.get("f")),
                    size,
                    color,
                    justify: num(s.get("j")).map(|j| j.clamp(0.0, 6.0) as u8).unwrap_or(0),
                    line_height: num_or(s.get("lh"), size * 1.2).clamp(0.0, 100_000.0),
                },
            ));
        }
        Ok(out)
    }

    fn transform(&mut self, v: Option<&Value>) -> Result<Transform, Error> {
        let Some(o) = v.and_then(Value::as_object) else { return Ok(Transform::default()) };
        let position = match o.get("p") {
            Some(p) if truthy(p.get("s")) => Position::Split(self.prop(p.get("x"), vec![0.0])?, self.prop(p.get("y"), vec![0.0])?),
            p => Position::Combined(self.prop(p, vec![0.0, 0.0])?),
        };
        let rotation = if o.contains_key("r") { self.prop(o.get("r"), vec![0.0])? } else { self.prop(o.get("rz"), vec![0.0])? };
        if o.contains_key("rx") || o.contains_key("ry") || o.contains_key("or") {
            self.warn("3D rotation is drawn flat");
        }
        Ok(Transform {
            anchor: self.prop(o.get("a"), vec![0.0, 0.0])?,
            position,
            scale: self.prop(o.get("s"), vec![100.0, 100.0])?,
            rotation,
            opacity: self.prop(o.get("o"), vec![100.0])?,
            skew: self.prop(o.get("sk"), vec![0.0])?,
            skew_axis: self.prop(o.get("sa"), vec![0.0])?,
        })
    }

    /// An animated number or vector; a missing or broken value is `default`.
    fn prop(&mut self, v: Option<&Value>, default: Vec<f64>) -> Result<Prop, Error> {
        let Some(v) = v else { return Ok(Prop::constant(default)) };
        if v.get("x").and_then(Value::as_str).is_some() {
            self.warn("expressions are not run; the keyframed value is used");
        }
        let k = match v {
            Value::Object(o) => match o.get("k") {
                Some(k) => k,
                None => return Ok(Prop::constant(default)),
            },
            other => other,
        };
        let Value::Array(items) = k else {
            return Ok(Prop::constant(numbers(k).unwrap_or(default)));
        };
        if !items.first().is_some_and(Value::is_object) {
            return Ok(Prop::constant(numbers(k).unwrap_or(default)));
        }
        if items.len() > MAX_KEYS {
            return Err(Error::Limit(format!("a property has more than {MAX_KEYS} keyframes")));
        }
        let mut keys: Vec<Key> = Vec::with_capacity(items.len());
        let mut prev_end: Option<Vec<f64>> = None;
        for it in items {
            let Some(o) = it.as_object() else { continue };
            let Some(time) = num(o.get("t")) else { continue };
            let value = o.get("s").and_then(numbers).or_else(|| prev_end.clone()).or_else(|| keys.last().map(|k| k.value.clone()));
            let Some(value) = value else { continue };
            prev_end = o.get("e").and_then(numbers);
            let spatial = |name: &str| o.get(name).and_then(numbers).filter(|t| t.iter().any(|x| *x != 0.0));
            keys.push(Key {
                time,
                value,
                hold: truthy(o.get("h")),
                ease_out: ease(o.get("o")),
                ease_in: ease(o.get("i")),
                tangent_out: spatial("to"),
                tangent_in: spatial("ti"),
            });
        }
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        if keys.is_empty() {
            return Ok(Prop::constant(default));
        }
        Ok(Prop { keys })
    }

    fn bezier(&mut self, v: &Value) -> Result<Option<Bezier>, Error> {
        let v = match v {
            Value::Array(a) => match a.first() {
                Some(f) => f,
                None => return Ok(None),
            },
            o => o,
        };
        let Some(o) = v.as_object() else { return Ok(None) };
        let pts = |name: &str| -> Vec<[f64; 2]> {
            o.get(name).and_then(Value::as_array).map(|a| a.iter().filter_map(|p| point(Some(p))).collect()).unwrap_or_default()
        };
        let vertices = pts("v");
        self.vertices = self.vertices.saturating_add(vertices.len());
        if self.vertices > MAX_VERTICES {
            return Err(Error::Limit(format!("more than {MAX_VERTICES} path vertices")));
        }
        let n = vertices.len();
        let fit = |mut t: Vec<[f64; 2]>| {
            t.resize(n, [0.0, 0.0]);
            t
        };
        Ok(Some(Bezier { closed: truthy(o.get("c")), in_tangents: fit(pts("i")), out_tangents: fit(pts("o")), vertices }))
    }

    fn shape_prop(&mut self, v: Option<&Value>) -> Result<ShapeProp, Error> {
        let empty =
            ShapeProp { keys: vec![ShapeKey { time: 0.0, value: Bezier::default(), hold: false, ease_out: (0.0, 0.0), ease_in: (1.0, 1.0), linear: true }] };
        let Some(k) = v.and_then(|v| v.get("k")) else { return Ok(empty) };
        let animated = k.as_array().is_some_and(|a| a.first().is_some_and(|f| f.get("t").is_some()));
        if !animated {
            let value = self.bezier(k)?.unwrap_or_default();
            return Ok(ShapeProp { keys: vec![ShapeKey { time: 0.0, value, hold: false, ease_out: (0.0, 0.0), ease_in: (1.0, 1.0), linear: true }] });
        }
        let items = k.as_array().map(Vec::as_slice).unwrap_or(&[]);
        if items.len() > MAX_KEYS {
            return Err(Error::Limit(format!("a path has more than {MAX_KEYS} keyframes")));
        }
        let mut keys: Vec<ShapeKey> = Vec::new();
        let mut prev_end: Option<Bezier> = None;
        for it in items {
            let Some(time) = num(it.get("t")) else { continue };
            let value = match it.get("s") {
                Some(s) => self.bezier(s)?,
                None => None,
            };
            let Some(value) = value.or_else(|| prev_end.clone()).or_else(|| keys.last().map(|k| k.value.clone())) else { continue };
            prev_end = match it.get("e") {
                Some(e) => self.bezier(e)?,
                None => None,
            };
            let o = ease(it.get("o"));
            let i = ease(it.get("i"));
            keys.push(ShapeKey {
                time,
                value,
                hold: truthy(it.get("h")),
                linear: o.is_empty() || i.is_empty(),
                ease_out: o.first().copied().unwrap_or((0.0, 0.0)),
                ease_in: i.first().copied().unwrap_or((1.0, 1.0)),
            });
        }
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        if keys.is_empty() {
            return Ok(empty);
        }
        Ok(ShapeProp { keys })
    }

    fn stroke_style(&mut self, o: &Map<String, Value>) -> Result<StrokeStyle, Error> {
        if o.get("d").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            self.warn("dashed strokes are not supported; the stroke is drawn solid");
        }
        Ok(StrokeStyle {
            width: self.prop(o.get("w"), vec![1.0])?,
            cap: match num(o.get("lc")).map(|x| x as i64) {
                Some(1) => LineCap::Butt,
                Some(3) => LineCap::Square,
                _ => LineCap::Round,
            },
            join: match num(o.get("lj")).map(|x| x as i64) {
                Some(1) => LineJoin::Miter,
                Some(3) => LineJoin::Bevel,
                _ => LineJoin::Round,
            },
            miter: num_or(o.get("ml"), 4.0).clamp(1.0, 100.0),
        })
    }

    fn gradient(&mut self, o: &Map<String, Value>) -> Result<Gradient, Error> {
        let g = o.get("g");
        let count = num(g.and_then(|g| g.get("p"))).map(|p| p.clamp(0.0, 256.0) as usize).unwrap_or(0);
        Ok(Gradient {
            kind: if num(o.get("t")).is_some_and(|t| t as i64 == 2) { GradientKind::Radial } else { GradientKind::Linear },
            start: self.prop(o.get("s"), vec![0.0, 0.0])?,
            end: self.prop(o.get("e"), vec![100.0, 0.0])?,
            highlight_length: self.prop(o.get("h"), vec![0.0])?,
            highlight_angle: self.prop(o.get("a"), vec![0.0])?,
            count,
            stops: self.prop(g.and_then(|g| g.get("k")), vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0])?,
        })
    }

    fn shapes(&mut self, v: Option<&Value>, depth: usize) -> Result<Vec<Shape>, Error> {
        if depth > MAX_GROUP_DEPTH {
            self.warn(format!("shape groups nested deeper than {MAX_GROUP_DEPTH} are left out"));
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for item in v.and_then(Value::as_array).into_iter().flatten() {
            let Some(o) = item.as_object() else { continue };
            if truthy(o.get("hd")) {
                continue;
            }
            let name = text(o.get("nm"));
            let ty = o.get("ty").and_then(Value::as_str).unwrap_or("");
            let rule = |o: &Map<String, Value>| if num(o.get("r")).is_some_and(|r| r as i64 == 2) { FillRule::EvenOdd } else { FillRule::NonZero };
            let shape = match ty {
                "gr" => {
                    self.at.push(if name.is_empty() { "group".into() } else { name.clone() });
                    let items = self.shapes(o.get("it"), depth + 1);
                    self.at.pop();
                    Shape::Group { name, items: items? }
                }
                "rc" => Shape::Rect {
                    position: self.prop(o.get("p"), vec![0.0, 0.0])?,
                    size: self.prop(o.get("s"), vec![0.0, 0.0])?,
                    roundness: self.prop(o.get("r"), vec![0.0])?,
                },
                "el" => Shape::Ellipse { position: self.prop(o.get("p"), vec![0.0, 0.0])?, size: self.prop(o.get("s"), vec![0.0, 0.0])? },
                "sr" => {
                    let star = num(o.get("sy")).is_none_or(|s| s as i64 != 2);
                    if o.get("os").is_some_and(prop_is_animated_or_nonzero) || o.get("is").is_some_and(prop_is_animated_or_nonzero) {
                        self.warn("star roundness is not supported; the corners are sharp");
                    }
                    Shape::Star {
                        star,
                        position: self.prop(o.get("p"), vec![0.0, 0.0])?,
                        points: self.prop(o.get("pt"), vec![5.0])?,
                        rotation: self.prop(o.get("r"), vec![0.0])?,
                        outer_radius: self.prop(o.get("or"), vec![0.0])?,
                        inner_radius: self.prop(o.get("ir"), vec![0.0])?,
                    }
                }
                "sh" => Shape::Path { shape: self.shape_prop(o.get("ks"))? },
                "fl" => {
                    Shape::Fill { color: self.prop(o.get("c"), vec![0.0, 0.0, 0.0, 1.0])?, opacity: self.prop(o.get("o"), vec![100.0])?, rule: rule(o), name }
                }
                "st" => Shape::Stroke {
                    color: self.prop(o.get("c"), vec![0.0, 0.0, 0.0, 1.0])?,
                    opacity: self.prop(o.get("o"), vec![100.0])?,
                    style: self.stroke_style(o)?,
                    name,
                },
                "gf" => Shape::GradientFill { gradient: self.gradient(o)?, opacity: self.prop(o.get("o"), vec![100.0])?, rule: rule(o), name },
                "gs" => Shape::GradientStroke { gradient: self.gradient(o)?, opacity: self.prop(o.get("o"), vec![100.0])?, style: self.stroke_style(o)?, name },
                "tr" => Shape::Transform(self.transform(Some(item))?),
                "tm" => {
                    if num(o.get("m")).is_some_and(|m| m as i64 == 2) {
                        self.warn("trim paths “individually” are trimmed together");
                    }
                    Shape::Trim {
                        start: self.prop(o.get("s"), vec![0.0])?,
                        end: self.prop(o.get("e"), vec![100.0])?,
                        offset: self.prop(o.get("o"), vec![0.0])?,
                    }
                }
                "rp" => {
                    let tr = o.get("tr");
                    Shape::Repeater {
                        copies: self.prop(o.get("c"), vec![1.0])?,
                        offset: self.prop(o.get("o"), vec![0.0])?,
                        transform: self.transform(tr)?,
                        start_opacity: self.prop(tr.and_then(|t| t.get("so")), vec![100.0])?,
                        end_opacity: self.prop(tr.and_then(|t| t.get("eo")), vec![100.0])?,
                    }
                }
                other => {
                    let what = match other {
                        "rd" => "rounded corners",
                        "pb" => "pucker and bloat",
                        "tw" => "twist",
                        "zz" => "zig-zag",
                        "op" => "offset path",
                        "mm" => "merge paths",
                        "no" => "no style",
                        _ => "an unknown shape item",
                    };
                    self.warn(format!("`{other}` ({what}) is not supported and is left out"));
                    continue;
                }
            };
            out.push(shape);
        }
        Ok(out)
    }
}

fn prop_is_animated_or_nonzero(v: &Value) -> bool {
    match v.get("k") {
        Some(Value::Array(a)) => a.first().is_some_and(Value::is_object) || a.iter().any(|x| x.as_f64().is_some_and(|x| x != 0.0)),
        Some(k) => k.as_f64().is_some_and(|x| x != 0.0),
        None => v.as_f64().is_some_and(|x| x != 0.0),
    }
}

/// `[r, g, b(, a)]` in 0..1 (or 0..255 in old files) → RGBA 0..1.
pub(crate) fn color4(c: &[f64]) -> [f64; 4] {
    let scale = if c.iter().take(3).any(|x| *x > 1.0) { 255.0 } else { 1.0 };
    let g = |i: usize, d: f64| (c.get(i).copied().unwrap_or(d) / scale).clamp(0.0, 1.0);
    let a = c.get(3).copied().unwrap_or(1.0);
    [g(0, 0.0), g(1, 0.0), g(2, 0.0), if a > 1.0 { (a / 255.0).clamp(0.0, 1.0) } else { a.clamp(0.0, 1.0) }]
}

fn hex_color(s: &str) -> [f64; 4] {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).map(|b| f64::from(b) / 255.0).unwrap_or(0.0);
    [byte(0), byte(2), byte(4), 1.0]
}

/// Standard base64 (RFC 4648 §4); whitespace is skipped, padding optional.
pub(crate) fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
