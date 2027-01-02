//! The Lottie model CFA4 keeps after reading: only what it draws, every number checked.

use std::collections::BTreeMap;

/// An animated (or static) property: keyframes in Lottie frames. A static value is one key.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub keys: Vec<Key>,
}

/// One keyframe of a [`Prop`].
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// Lottie frame.
    pub time: f64,
    pub value: Vec<f64>,
    /// Hold until the next key.
    pub hold: bool,
    /// Outgoing and incoming easing handles (x, y in 0..1), per dimension; empty = linear.
    pub ease_out: Vec<(f64, f64)>,
    pub ease_in: Vec<(f64, f64)>,
    /// Spatial tangents of a position (out of this key, into the next), relative to the values.
    pub tangent_out: Option<Vec<f64>>,
    pub tangent_in: Option<Vec<f64>>,
}

impl Prop {
    pub fn constant(value: Vec<f64>) -> Prop {
        Prop { keys: vec![Key { time: 0.0, value, hold: false, ease_out: Vec::new(), ease_in: Vec::new(), tangent_out: None, tangent_in: None }] }
    }
}

/// One Bézier outline: vertices with their in and out tangents (relative to the vertex).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bezier {
    pub closed: bool,
    pub vertices: Vec<[f64; 2]>,
    pub in_tangents: Vec<[f64; 2]>,
    pub out_tangents: Vec<[f64; 2]>,
}

/// An animated [`Bezier`].
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeProp {
    pub keys: Vec<ShapeKey>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeKey {
    pub time: f64,
    pub value: Bezier,
    pub hold: bool,
    pub ease_out: (f64, f64),
    pub ease_in: (f64, f64),
    /// No easing was written (linear).
    pub linear: bool,
}

/// A layer or shape-group transform.
#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    pub anchor: Prop,
    pub position: Position,
    pub scale: Prop,
    pub rotation: Prop,
    pub opacity: Prop,
    pub skew: Prop,
    pub skew_axis: Prop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Position {
    Combined(Prop),
    Split(Prop, Prop),
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            anchor: Prop::constant(vec![0.0, 0.0]),
            position: Position::Combined(Prop::constant(vec![0.0, 0.0])),
            scale: Prop::constant(vec![100.0, 100.0]),
            rotation: Prop::constant(vec![0.0]),
            opacity: Prop::constant(vec![100.0]),
            skew: Prop::constant(vec![0.0]),
            skew_axis: Prop::constant(vec![0.0]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
}

/// A gradient: its kind, end points, and `count` colour stops (offset, r, g, b) followed by
/// optional opacity stops (offset, a).
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub start: Prop,
    pub end: Prop,
    pub highlight_length: Prop,
    pub highlight_angle: Prop,
    pub count: usize,
    pub stops: Prop,
}

/// A stroke's look.
#[derive(Clone, Debug, PartialEq)]
pub struct StrokeStyle {
    pub width: Prop,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter: f64,
}

/// One item of a shape list (Lottie `shapes` / group `it`).
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Group {
        name: String,
        items: Vec<Shape>,
    },
    Rect {
        position: Prop,
        size: Prop,
        roundness: Prop,
    },
    Ellipse {
        position: Prop,
        size: Prop,
    },
    /// `star: true` for a star, else a polygon.
    Star {
        star: bool,
        position: Prop,
        points: Prop,
        rotation: Prop,
        outer_radius: Prop,
        inner_radius: Prop,
    },
    Path {
        shape: ShapeProp,
    },
    Fill {
        name: String,
        color: Prop,
        opacity: Prop,
        rule: FillRule,
    },
    Stroke {
        name: String,
        color: Prop,
        opacity: Prop,
        style: StrokeStyle,
    },
    GradientFill {
        name: String,
        gradient: Gradient,
        opacity: Prop,
        rule: FillRule,
    },
    GradientStroke {
        name: String,
        gradient: Gradient,
        opacity: Prop,
        style: StrokeStyle,
    },
    Transform(Transform),
    /// Trim path (fractions 0..100 and an offset in degrees, as written).
    Trim {
        start: Prop,
        end: Prop,
        offset: Prop,
    },
    Repeater {
        copies: Prop,
        offset: Prop,
        transform: Transform,
        start_opacity: Prop,
        end_opacity: Prop,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskMode {
    Add,
    Subtract,
    Intersect,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub mode: MaskMode,
    pub inverted: bool,
    pub shape: ShapeProp,
    pub opacity: Prop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatteMode {
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}

/// A text layer's document at one keyframe.
#[derive(Clone, Debug, PartialEq)]
pub struct TextValue {
    pub text: String,
    pub font: String,
    pub size: f64,
    pub color: [f64; 4],
    /// 0 left, 1 right, 2 centre (Lottie's `j`).
    pub justify: u8,
    pub line_height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LayerKind {
    Precomp {
        id: String,
        width: f64,
        height: f64,
        time_remap: Option<Prop>,
    },
    Solid {
        color: [f64; 4],
        width: f64,
        height: f64,
    },
    Image {
        id: String,
    },
    Null,
    Shapes(Vec<Shape>),
    /// Keyframed documents (frame, value).
    Text(Vec<(f64, TextValue)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub index: Option<i64>,
    pub parent: Option<i64>,
    pub kind: LayerKind,
    pub in_frame: f64,
    pub out_frame: f64,
    pub start: f64,
    pub stretch: f64,
    pub transform: Transform,
    pub masks: Vec<Mask>,
    pub matte: Option<MatteMode>,
    /// `tp`: the index of the layer used as this one's matte (else the layer before it).
    pub matte_parent: Option<i64>,
    /// `td`: this layer is a matte for another one and is not drawn itself.
    pub matte_source: bool,
    /// Lottie blend mode number (`bm`).
    pub blend: u8,
}

/// An embedded image (`data:` URI bytes, not decoded here).
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: f64,
    pub height: f64,
    pub mime: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub name: String,
    pub start: f64,
    pub duration: f64,
}

/// A read animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub frame_rate: f64,
    pub in_frame: f64,
    pub out_frame: f64,
    pub layers: Vec<Layer>,
    pub precomps: BTreeMap<String, Vec<Layer>>,
    pub images: BTreeMap<String, Image>,
    pub markers: Vec<Marker>,
}

impl Animation {
    /// Every text layer (name, first document's text) and every named fill or stroke, for editing.
    pub fn text_layers(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let all = self.layers.iter().chain(self.precomps.values().flatten());
        for l in all {
            if let LayerKind::Text(docs) = &l.kind
                && let Some((_, d)) = docs.first()
            {
                out.push((l.name.clone(), d.text.clone()));
            }
        }
        out
    }

    /// The names of the fills and strokes with a solid colour (for colour editing), in order, once each.
    pub fn color_names(&self) -> Vec<String> {
        fn walk(items: &[Shape], out: &mut Vec<String>, depth: usize) {
            if depth > crate::MAX_GROUP_DEPTH {
                return;
            }
            for s in items {
                match s {
                    Shape::Group { items, .. } => walk(items, out, depth + 1),
                    Shape::Fill { name, .. } | Shape::Stroke { name, .. } if !name.is_empty() && !out.contains(name) => out.push(name.clone()),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for l in self.layers.iter().chain(self.precomps.values().flatten()) {
            if let LayerKind::Shapes(s) = &l.kind {
                walk(s, &mut out, 0);
            }
        }
        out
    }
}
