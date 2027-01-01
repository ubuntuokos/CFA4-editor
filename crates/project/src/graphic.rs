//! Graphic clips: text and shape layers.
//!
//! A graphic clip is a track item whose project item is an [`ItemKind::Graphic`](crate::ItemKind)
//! source (a transparent canvas the size of the sequence frame). Its **layers** are effect
//! instances of the hidden effects [`TEXT_LAYER`] and [`SHAPE_LAYER`] in the clip's effect list,
//! in paint order (first = back). Being effect instances, layers serialize with the project, get
//! keyframes for every animatable property (Source Text holds), show in Effect Controls, and copy
//! with the clip — like Premiere's Text / Shape components. Standard effects on the clip apply to
//! the composed graphic; Motion and Opacity apply last.
//!
//! [`eval_layer`] evaluates a layer at a clip time into a plain [`LayerSpec`] that renderers and
//! editors use.

use cfa4_geom::Vec2;
use cfa4_time::Tick;

use crate::effect::{EffectDef, EffectInstance, EffectKind, ParamDef, ParamKind};
use crate::keyframe::{Param, ParamValue};

pub const TEXT_LAYER: &str = "graphic_text";
pub const SHAPE_LAYER: &str = "graphic_shape";
/// A picture or video from the project inside the graphic (F10-C19b).
pub const MEDIA_LAYER: &str = "graphic_media";
/// How a media layer's picture sits in its box: whole inside it, covering it (cut to the box),
/// or stretched to it.
pub const FIT_OPTS: &[&str] = &["Fit", "Fill", "Stretch"];
/// A group of layers that move, fade and start together (F10-C19c). It draws nothing itself.
pub const GROUP_LAYER: &str = "graphic_group";
/// The graphic's 2.5D camera (F10-C19d): layers at a Depth are seen through it in perspective.
/// It draws nothing itself; the first visible one is used.
pub const CAMERA_LAYER: &str = "graphic_camera";
/// A layer of pen strokes (CFA4-DIGITAL-DRAWING-001 D4): non-destructive, kept as plain data in the layer.
pub const INK_LAYER: &str = "graphic_ink";

pub const ALIGN_OPTS: &[&str] = &["Left", "Center", "Right", "Justify"];
pub const CAPS_OPTS: &[&str] = &["Normal", "All Caps", "Small Caps"];
pub const STROKE_OPTS: &[&str] = &["Outer", "Center", "Inner"];
pub const SHAPE_OPTS: &[&str] = &["Rectangle", "Ellipse", "Polygon", "Path", "Line"];
/// The index of the open line (polyline) in [`SHAPE_OPTS`] (CFA4-EXPLAINER-VIDEO-001 EX-1).
pub const SHAPE_LINE: u32 = 4;
/// What a line ends with.
pub const LINE_CAP_OPTS: &[&str] = &["None", "Arrow", "Circle"];
/// How a two-point line gets from one end to the other.
pub const LINE_ROUTE_OPTS: &[&str] = &["Straight", "Elbow"];
/// The most vertices a line has; more are not drawn.
pub const LINE_MAX_POINTS: usize = 64;
pub const FILL_KIND_OPTS: &[&str] = &["Solid", "Linear Gradient"];
/// What a per-character animation moves as one (F10-C18c).
pub const CHAR_ANIM_OPTS: &[&str] = &["None", "Letters", "Words", "Lines"];
/// The order of a per-character animation.
pub const CHAR_ORDER_OPTS: &[&str] = &["Forward", "Backward", "From Center", "Random"];
/// How a layer is uncovered (F10-C18b): Reveal Progress runs from 0 % (hidden) to 100 % (shown).
pub const REVEAL_OPTS: &[&str] = &["None", "Left to Right", "Right to Left", "Top to Bottom", "Bottom to Top", "From Center"];

/// Whether an effect instance is a graphic layer.
pub fn is_layer_id(id: &str) -> bool {
    id == TEXT_LAYER || id == SHAPE_LAYER || id == MEDIA_LAYER || id == GROUP_LAYER || id == CAMERA_LAYER || id == INK_LAYER
}

/// The uid of the group layer `e` belongs to (0 = none). A group is never in a group.
pub fn layer_group(e: &EffectInstance) -> u64 {
    if e.effect == GROUP_LAYER || e.effect == CAMERA_LAYER { 0 } else { e.layer.as_ref().map_or(0, |x| x.group) }
}

/// The project items the media layers of `effects` show (F10-C19b), so they count as used.
pub fn media_items(effects: &[EffectInstance]) -> Vec<crate::ItemId> {
    effects.iter().filter(|e| e.effect == MEDIA_LAYER).filter_map(|e| e.layer.as_ref()?.item).collect()
}

pub fn is_layer(e: &EffectInstance) -> bool {
    is_layer_id(&e.effect)
}

fn p(id: &'static str, label: &'static str, kind: ParamKind, default: ParamValue, animatable: bool, group: &'static str) -> ParamDef {
    ParamDef { id, label, kind, default, animatable, group: if group.is_empty() { None } else { Some(group) } }
}
fn fl(id: &'static str, label: &'static str, def: f64, (min, max): (f64, f64), (smin, smax): (f64, f64), unit: &'static str, group: &'static str) -> ParamDef {
    p(id, label, ParamKind::Float { min, max, soft_min: smin, soft_max: smax, unit, decimals: 1 }, ParamValue::Float(def), true, group)
}
fn bo(id: &'static str, label: &'static str, v: bool, group: &'static str) -> ParamDef {
    p(id, label, ParamKind::Bool, ParamValue::Bool(v), false, group)
}
fn co(id: &'static str, label: &'static str, c: [f32; 4], group: &'static str) -> ParamDef {
    p(id, label, ParamKind::Color, ParamValue::Color(c), true, group)
}
fn chc(id: &'static str, label: &'static str, opts: &'static [&'static str], def: u32, group: &'static str) -> ParamDef {
    p(id, label, ParamKind::Choice(opts), ParamValue::Choice(def), false, group)
}
fn tx(id: &'static str, label: &'static str, def: &str, animatable: bool, group: &'static str) -> ParamDef {
    p(id, label, ParamKind::Text, ParamValue::Text(def.into()), animatable, group)
}

fn appearance() -> Vec<ParamDef> {
    const A: &str = "Appearance";
    vec![
        bo("fill", "Fill", true, A),
        co("fill_color", "Fill Color", [1.0, 1.0, 1.0, 1.0], A),
        chc("fill_kind", "Fill Type", FILL_KIND_OPTS, 0, A),
        co("gradient_start", "Gradient Start", [1.0, 1.0, 1.0, 1.0], A),
        co("gradient_end", "Gradient End", [0.15, 0.15, 0.15, 1.0], A),
        p("gradient_stops", "Gradient Stops", ParamKind::Gradient, ParamValue::Gradient(Vec::new()), false, A),
        p("gradient_angle", "Gradient Angle", ParamKind::Angle, ParamValue::Float(0.0), true, A),
        bo("stroke", "Stroke", false, A),
        co("stroke_color", "Stroke Color", [0.0, 0.0, 0.0, 1.0], A),
        fl("stroke_width", "Stroke Width", 4.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        chc("stroke_type", "Stroke Type", STROKE_OPTS, 0, A),
        bo("stroke2", "Stroke 2", false, A),
        co("stroke2_color", "Stroke 2 Color", [1.0, 0.85, 0.2, 1.0], A),
        fl("stroke2_width", "Stroke 2 Width", 10.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        chc("stroke2_type", "Stroke 2 Type", STROKE_OPTS, 0, A),
        bo("background", "Background", false, A),
        co("background_color", "Background Color", [0.0, 0.0, 0.0, 1.0], A),
        fl("background_opacity", "Background Opacity", 75.0, (0.0, 100.0), (0.0, 100.0), "%", A),
        fl("background_size", "Background Size", 12.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        fl("background_radius", "Background Corner Radius", 0.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        bo("shadow", "Shadow", false, A),
        co("shadow_color", "Shadow Color", [0.0, 0.0, 0.0, 1.0], A),
        fl("shadow_opacity", "Shadow Opacity", 75.0, (0.0, 100.0), (0.0, 100.0), "%", A),
        p("shadow_angle", "Shadow Angle", ParamKind::Angle, ParamValue::Float(135.0), true, A),
        fl("shadow_distance", "Shadow Distance", 10.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        fl("shadow_size", "Shadow Size", 0.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        fl("shadow_blur", "Shadow Blur", 40.0, (0.0, 1000.0), (0.0, 200.0), "", A),
        // F10-C18: a soft light around the layer, under its fill and strokes
        bo("glow", "Glow", false, A),
        co("glow_color", "Glow Color", [1.0, 0.9, 0.6, 1.0], A),
        fl("glow_opacity", "Glow Opacity", 80.0, (0.0, 100.0), (0.0, 100.0), "%", A),
        fl("glow_size", "Glow Size", 4.0, (0.0, 1000.0), (0.0, 100.0), "", A),
        fl("glow_blur", "Glow Blur", 24.0, (0.0, 1000.0), (0.0, 200.0), "", A),
    ]
}

fn transform() -> Vec<ParamDef> {
    const T: &str = "Transform";
    vec![
        p("position", "Position", ParamKind::Point, ParamValue::Vec2(Vec2::new(f64::NAN, f64::NAN)), true, T),
        p("anchor", "Anchor Point", ParamKind::Point, ParamValue::Vec2(Vec2::new(0.0, 0.0)), true, T),
        fl("scale", "Scale", 100.0, (0.0, 100_000.0), (0.0, 400.0), "%", T),
        fl("scale_width", "Scale Width", 100.0, (0.0, 100_000.0), (0.0, 400.0), "%", T),
        bo("uniform_scale", "Uniform Scale", true, T),
        p("rotation", "Rotation", ParamKind::Angle, ParamValue::Float(0.0), true, T),
        fl("opacity", "Opacity", 100.0, (0.0, 100.0), (0.0, 100.0), "%", T),
        // F10-C19d: how far behind the frame the layer is, as the graphic's camera sees it
        fl("depth", "Depth", 0.0, (-100_000.0, 100_000.0), (-5000.0, 5000.0), "", T),
        // F10-C19a: how the layer mixes with the layers below it in the graphic
        chc("blend", "Blend Mode", crate::effect::BLEND_MODES, 0, T),
    ]
}

/// F10-C18b: the layer as a mask for the layers below it, and its reveal.
fn mask_and_reveal() -> Vec<ParamDef> {
    const M: &str = "Mask and Reveal";
    vec![
        bo("mask", "Mask with Layer", false, M),
        bo("mask_invert", "Invert Mask", false, M),
        chc("reveal", "Reveal", REVEAL_OPTS, 0, M),
        fl("reveal_progress", "Reveal Progress", 100.0, (0.0, 100.0), (0.0, 100.0), "%", M),
        fl("reveal_softness", "Reveal Softness", 20.0, (0.0, 10_000.0), (0.0, 400.0), "", M),
    ]
}

/// F10-C19c: a group layer: its name, how its members start one after another, and a transform
/// (without a blend mode: the members keep their own).
fn group_def() -> EffectDef {
    const G: &str = "Group";
    let mut params = vec![
        tx("name", "Layer Name", "", false, ""),
        p(
            "stagger",
            "Stagger",
            ParamKind::Float { min: 0.0, max: 600.0, soft_min: 0.0, soft_max: 5.0, unit: "s", decimals: 2 },
            ParamValue::Float(0.0),
            false,
            G,
        ),
        chc("stagger_order", "Order", CHAR_ORDER_OPTS, 0, G),
    ];
    params.extend(transform().into_iter().filter(|d| d.id != "blend"));
    EffectDef { id: GROUP_LAYER, name: "Group", kind: EffectKind::Video, category: &[], params, intrinsic: false, accelerated: true, float32: true, yuv: false }
}

/// F10-C19d: the camera layer: where it looks (Position), its roll (Rotation), how near it is
/// (Z Position, toward the layers as it grows) and its Perspective Distance (focal length in px).
fn camera_def() -> EffectDef {
    const C: &str = "Camera";
    let params = vec![
        tx("name", "Layer Name", "", false, ""),
        p("position", "Position", ParamKind::Point, ParamValue::Vec2(Vec2::new(f64::NAN, f64::NAN)), true, C),
        p("rotation", "Rotation", ParamKind::Angle, ParamValue::Float(0.0), true, C),
        fl("cam_z", "Z Position", 0.0, (-100_000.0, 100_000.0), (-5000.0, 5000.0), "", C),
        fl("persp_distance", "Perspective Distance", 1000.0, (50.0, 100_000.0), (200.0, 5000.0), "", C),
    ];
    EffectDef {
        id: CAMERA_LAYER,
        name: "Camera",
        kind: EffectKind::Video,
        category: &[],
        params,
        intrinsic: false,
        accelerated: true,
        float32: true,
        yuv: false,
    }
}

fn layer_def(id: &'static str, name: &'static str, mut params: Vec<ParamDef>) -> EffectDef {
    params.extend(appearance());
    params.extend(mask_and_reveal());
    params.extend(transform());
    EffectDef { id, name, kind: EffectKind::Video, category: &[], params, intrinsic: false, accelerated: true, float32: true, yuv: false }
}

/// Definitions of the two layer kinds (appended to the effect registry; not in the Effects panel).
pub(crate) fn layer_defs() -> Vec<EffectDef> {
    const X: &str = "Text";
    const S: &str = "Shape";
    const ANIM: &str = "Text Animator";
    const WARP: &str = "Text Warp";
    const CHAR: &str = "Character Animation";
    const MEDIA: &str = "Media";
    vec![
        layer_def(
            TEXT_LAYER,
            "Text",
            vec![
                tx("name", "Layer Name", "", false, ""),
                tx("text", "Source Text", "", true, ""),
                tx("font", "Font", "Inter", false, X),
                tx("font_style", "Font Style", "Regular", false, X),
                fl("size", "Font Size", 100.0, (1.0, 2000.0), (6.0, 400.0), "", X),
                chc("align", "Alignment", ALIGN_OPTS, 0, X),
                fl("tracking", "Tracking", 0.0, (-1000.0, 10_000.0), (-200.0, 1000.0), "", X),
                bo("kerning", "Metrics Kerning", true, X),
                bo("ligatures", "Ligatures", true, X),
                fl("leading", "Leading", 0.0, (-5000.0, 5000.0), (-100.0, 400.0), "", X),
                fl("baseline_shift", "Baseline Shift", 0.0, (-5000.0, 5000.0), (-100.0, 100.0), "", X),
                bo("faux_bold", "Faux Bold", false, X),
                bo("faux_italic", "Faux Italic", false, X),
                chc("caps", "Capitalisation", CAPS_OPTS, 0, X),
                bo("underline", "Underline", false, X),
                bo("strikethrough", "Strikethrough", false, X),
                fl("box_width", "Text Box Width", 0.0, (0.0, 100_000.0), (0.0, 3840.0), "", X),
                fl("box_height", "Text Box Height", 0.0, (0.0, 100_000.0), (0.0, 2160.0), "", X),
                bo("vertical", "Vertical Text", false, X),
                // F10-C18: text along an arc and in perspective (cfa4_text::warp)
                fl("arc", "Arc", 0.0, (-360.0, 360.0), (-180.0, 180.0), "°", WARP),
                fl("persp_tilt", "Perspective Tilt", 0.0, (-80.0, 80.0), (-80.0, 80.0), "°", WARP),
                fl("persp_turn", "Perspective Turn", 0.0, (-80.0, 80.0), (-80.0, 80.0), "°", WARP),
                fl("persp_distance", "Perspective Distance", 1000.0, (50.0, 100_000.0), (200.0, 5000.0), "", WARP),
                chc("anim", "Animator", crate::text_animator::ANIMATOR_OPTS, 0, ANIM),
                p(
                    "anim_duration",
                    "Animator Duration",
                    ParamKind::Float { min: 0.0, max: 600.0, soft_min: 0.0, soft_max: 10.0, unit: "s", decimals: 2 },
                    ParamValue::Float(1.0),
                    false,
                    ANIM,
                ),
                p(
                    "anim_delay",
                    "Animator Delay",
                    ParamKind::Float { min: 0.0, max: 600.0, soft_min: 0.0, soft_max: 10.0, unit: "s", decimals: 2 },
                    ParamValue::Float(0.0),
                    false,
                    ANIM,
                ),
                // F10-C18c: letters / words / lines ease in from a start state as Progress runs
                chc("char_anim", "Animate", CHAR_ANIM_OPTS, 0, CHAR),
                chc("char_order", "Order", CHAR_ORDER_OPTS, 0, CHAR),
                fl("char_progress", "Progress", 100.0, (0.0, 100.0), (0.0, 100.0), "%", CHAR),
                fl("char_overlap", "Overlap", 50.0, (0.0, 100.0), (0.0, 100.0), "%", CHAR),
                p("char_offset", "Start Offset", ParamKind::Point, ParamValue::Vec2(Vec2::new(0.0, 0.0)), true, CHAR),
                fl("char_scale", "Start Scale", 100.0, (0.0, 10_000.0), (0.0, 400.0), "%", CHAR),
                p("char_rotation", "Start Rotation", ParamKind::Angle, ParamValue::Float(0.0), true, CHAR),
                fl("char_opacity", "Start Opacity", 0.0, (0.0, 100.0), (0.0, 100.0), "%", CHAR),
            ],
        ),
        layer_def(
            SHAPE_LAYER,
            "Shape",
            vec![
                tx("name", "Layer Name", "", false, ""),
                chc("shape", "Shape", SHAPE_OPTS, 0, S),
                p("size", "Size", ParamKind::Point, ParamValue::Vec2(Vec2::new(400.0, 200.0)), true, S),
                fl("sides", "Polygon Sides", 6.0, (3.0, 64.0), (3.0, 16.0), "", S),
                fl("corner_radius", "Corner Radius", 0.0, (0.0, 10_000.0), (0.0, 200.0), "", S),
                p("points", "Path Points", ParamKind::Curve { hue: false }, ParamValue::Curve(vec![]), false, S),
                // D-3b: trim path on the closed outline (the outline is then drawn as a line)
                bo("trim", "Trim Path", false, S),
                fl("trim_start", "Start", 0.0, (0.0, 100.0), (0.0, 100.0), "%", S),
                fl("trim_end", "End", 100.0, (0.0, 100.0), (0.0, 100.0), "%", S),
                fl("trim_offset", "Offset", 0.0, (-1000.0, 1000.0), (-100.0, 100.0), "%", S),
                fl("trim_width", "Width", 4.0, (0.0, 10_000.0), (0.0, 100.0), "px", S),
                fl("line_width", "Line Width", 8.0, (0.0, 1000.0), (0.0, 100.0), "", S),
                chc("start_cap", "Start Cap", LINE_CAP_OPTS, 0, S),
                chc("end_cap", "End Cap", LINE_CAP_OPTS, 0, S),
                chc("route", "Route", LINE_ROUTE_OPTS, 0, S),
            ],
        ),
        layer_def(INK_LAYER, "Ink", vec![tx("name", "Layer Name", "", false, "")]),
        layer_def(
            MEDIA_LAYER,
            "Media",
            vec![
                tx("name", "Layer Name", "", false, ""),
                p("size", "Size", ParamKind::Point, ParamValue::Vec2(Vec2::new(640.0, 360.0)), true, MEDIA),
                chc("fit", "Fit", FIT_OPTS, 0, MEDIA),
                fl("corner_radius", "Corner Radius", 0.0, (0.0, 10_000.0), (0.0, 200.0), "", MEDIA),
                p(
                    "media_start",
                    "Media Start",
                    ParamKind::Float { min: 0.0, max: 86_400.0, soft_min: 0.0, soft_max: 60.0, unit: "s", decimals: 2 },
                    ParamValue::Float(0.0),
                    false,
                    MEDIA,
                ),
                bo("media_loop", "Loop", false, MEDIA),
            ],
        ),
        group_def(),
        camera_def(),
    ]
}

/// A linear fill across the layer's local bounds. Colours are sRGB-encoded straight RGBA.
/// Angle is degrees clockwise on screen (y down); 0 runs left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    pub start: [f32; 4],
    pub end: [f32; 4],
    pub angle: f32,
    /// Two to [`GRADIENT_STOPS_MAX`] colour stops `[position, r, g, b, a]` sorted by position;
    /// empty: the ramp from `start` to `end`.
    pub stops: Vec<[f32; 5]>,
}

/// The most colour stops a gradient holds.
pub const GRADIENT_STOPS_MAX: usize = 32;

/// `stops` made safe to draw: finite, inside 0..1, sorted by position, at most
/// [`GRADIENT_STOPS_MAX`]; fewer than two usable stops give none (a damaged or hand-edited file).
pub fn usable_stops(stops: &[[f32; 5]]) -> Vec<[f32; 5]> {
    let mut out: Vec<[f32; 5]> =
        stops.iter().filter(|s| s.iter().all(|v| v.is_finite())).take(GRADIENT_STOPS_MAX).map(|s| s.map(|v| v.clamp(0.0, 1.0))).collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// Fill / strokes / background / shadow of a layer (colours are sRGB-encoded straight RGBA).
#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    pub fill: Option<[f32; 4]>,
    /// Set when Fill Type is Linear Gradient. Replaces the solid fill. A text run with its own
    /// fill colour stays solid; the other characters keep the ramp.
    pub gradient: Option<LinearGradient>,
    /// Enabled strokes, outermost last.
    pub strokes: Vec<Stroke>,
    /// (colour with opacity in alpha, padding px, corner radius px).
    pub background: Option<([f32; 4], f32, f32)>,
    pub shadow: Option<Shadow>,
    pub glow: Option<Glow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub style: StrokeStyle,
    /// Resolved styles in the same order as `TextProps::runs`.
    pub runs: Vec<StrokeStyle>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    pub enabled: bool,
    pub color: [f32; 4],
    /// Width in layer pixels.
    pub width: f32,
    /// 0 outer, 1 centre, 2 inner.
    pub kind: u32,
}

impl StrokeStyle {
    pub fn active(&self) -> bool {
        self.enabled && self.width.is_finite() && self.width > 0.0
    }

    fn with_char_style(self, c: &crate::graphic_design::CharStyle, second: bool) -> Self {
        let (enabled, color, width, kind) =
            if second { (c.stroke2, c.stroke2_color, c.stroke2_width, c.stroke2_type) } else { (c.stroke, c.stroke_color, c.stroke_width, c.stroke_type) };
        Self {
            enabled: enabled.unwrap_or(self.enabled),
            color: color.unwrap_or(self.color),
            width: width.filter(|v| v.is_finite()).map_or(self.width, |v| v.clamp(0.0, 1000.0)),
            kind: kind.filter(|v| *v <= 2).unwrap_or(self.kind),
        }
    }
}

/// A soft light around the layer's ink (F10-C18).
#[derive(Clone, Debug, PartialEq)]
pub struct Glow {
    /// Colour with opacity in alpha.
    pub color: [f32; 4],
    /// Spread in layer pixels before the blur.
    pub size: f32,
    pub blur: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    /// Colour with opacity in alpha.
    pub color: [f32; 4],
    /// Offset in layer pixels (from angle and distance; 135° casts down-right).
    pub offset: (f32, f32),
    pub size: f32,
    pub blur: f32,
}

/// How a layer is uncovered (F10-C18b).
#[derive(Clone, Debug, PartialEq)]
pub struct Reveal {
    /// Index into [`REVEAL_OPTS`] (1 left to right … 5 from the centre).
    pub kind: u32,
    /// 0 hidden … 1 shown.
    pub progress: f32,
    /// Width of the soft edge in layer pixels.
    pub softness: f32,
}

/// Layer → graphic-source transform parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerTransform {
    pub position: Vec2,
    pub anchor: Vec2,
    pub scale: Vec2,
    pub rotation: f64,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextProps {
    pub text: String,
    pub font: String,
    pub style: String,
    pub size: f32,
    /// 0 left, 1 centre, 2 right, 3 justify.
    pub align: u32,
    pub tracking: f32,
    pub kerning: bool,
    pub ligatures: bool,
    pub leading: f32,
    pub baseline_shift: f32,
    pub faux_bold: bool,
    pub faux_italic: bool,
    /// 0 normal, 1 all caps, 2 small caps.
    pub caps: u32,
    pub underline: bool,
    pub strikethrough: bool,
    /// Paragraph-text box width (0 = point text).
    pub box_width: f32,
    /// Paragraph-text box height: lines that do not fit are not shown (0 = as tall as the text).
    pub box_height: f32,
    /// Vertical text (characters stacked top to bottom; columns right to left).
    pub vertical: bool,
    /// Degrees of arc the text's width spans (0 = straight; F10-C18).
    pub arc: f32,
    /// Perspective: degrees about the horizontal axis (top away from the viewer when positive).
    pub persp_tilt: f32,
    /// Perspective: degrees about the vertical axis (right side away when positive).
    pub persp_turn: f32,
    /// Perspective viewing distance in pixels.
    pub persp_distance: f32,
    /// Per-character animation (F10-C18c), when one is set.
    pub char_anim: Option<CharAnimProps>,
    /// Per-character style overrides as *byte* ranges of `text` (sorted, non-overlapping).
    pub runs: Vec<(std::ops::Range<usize>, crate::graphic_design::CharStyle)>,
}

/// A per-character animation evaluated at one time (F10-C18c).
#[derive(Clone, Debug, PartialEq)]
pub struct CharAnimProps {
    /// 1 letters, 2 words, 3 lines ([`CHAR_ANIM_OPTS`]).
    pub unit: u32,
    /// Index into [`CHAR_ORDER_OPTS`].
    pub order: u32,
    /// 0 every unit in its start state … 1 the text as laid out.
    pub progress: f32,
    /// 0 one after another … 1 all together.
    pub overlap: f32,
    /// Start offset in layer pixels.
    pub offset: (f32, f32),
    /// Start scale (1 = unchanged).
    pub scale: f32,
    /// Start rotation in degrees.
    pub rotation: f32,
    /// Start opacity (0 … 1).
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeProps {
    /// 0 rectangle, 1 ellipse, 2 polygon, 3 path, 4 line.
    pub shape: u32,
    pub size: (f32, f32),
    pub sides: u32,
    pub corner_radius: f32,
    /// Path vertices in layer pixels: closed for a path (shape 3), open for a line (shape 4).
    pub points: Vec<[f32; 2]>,
    /// Trim Path (D-3b): the outline drawn as a line of which only a part shows (`None` = off).
    pub trim: Option<TrimProps>,
    /// What only a line has (shape 4).
    pub line: LineProps,
}

/// A shape layer's trim path: a window on its closed outline, as fractions of the outline length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimProps {
    /// Where the visible part starts (`0..=1`, `start <= end`).
    pub start: f64,
    /// Where it ends (`0..=1`).
    pub end: f64,
    /// How far the window is moved along the outline (a fraction; wraps round the closed outline).
    pub offset: f64,
    /// The line's width in layer pixels.
    pub width: f32,
}

/// The line's own settings, evaluated at one time (CFA4-EXPLAINER-VIDEO-001 EX-1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineProps {
    /// Thickness in layer pixels.
    pub width: f32,
    /// Index into [`LINE_CAP_OPTS`].
    pub start_cap: u32,
    pub end_cap: u32,
    /// A two-point line turns at right angles.
    pub elbow: bool,
    /// The layers its ends are tied to.
    pub connect: crate::graphic_design::Connector,
}

/// A media layer (F10-C19b): a project item's picture in a box centred on the layer origin.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaProps {
    /// The project item shown (`None` = not chosen yet, or the layer came from elsewhere).
    pub item: Option<crate::ItemId>,
    /// The box, in layer pixels.
    pub size: (f32, f32),
    /// Index into [`FIT_OPTS`].
    pub fit: u32,
    pub corner_radius: f32,
    /// Media time shown: the clip time plus the layer's Media Start.
    pub time: Tick,
    /// A video shorter than the clip starts again from its beginning (else it holds its last frame).
    pub looped: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LayerContent {
    Text(TextProps),
    Shape(ShapeProps),
    Media(MediaProps),
    /// A group layer (F10-C19c): nothing to draw.
    Group(GroupProps),
    /// The camera (F10-C19d): nothing to draw.
    Camera(CameraProps),
    /// Pen strokes (CFA4-DIGITAL-DRAWING-001 D4); drawn from D5.
    Ink(InkProps),
}

/// The strokes of an Ink layer (the layer's own data, not a parameter).
#[derive(Clone, Debug, PartialEq)]
pub struct InkProps {
    pub strokes: Vec<crate::graphic_ink::InkStroke>,
}

/// The graphic's camera (F10-C19d). Its Position (the point it looks at, shown at the frame's
/// centre) and Rotation (roll) are in the layer's transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraProps {
    /// How far the camera has moved toward the layers (px); a layer at Depth `z` is
    /// `distance + z - z_position` from it.
    pub z: f64,
    /// Perspective Distance: a layer this far from the camera is shown at its own size.
    pub distance: f64,
}

/// What a group layer does to its members' timing (F10-C19c).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupProps {
    /// How much later each member starts than the one before it.
    pub stagger: Tick,
    /// The members' start order: an index into [`CHAR_ORDER_OPTS`].
    pub order: u32,
}

/// A layer evaluated at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerSpec {
    pub name: String,
    pub enabled: bool,
    /// Stable layer id within the clip (0 = none).
    pub uid: u64,
    /// Responsive Design – Position.
    pub pin: Option<crate::graphic_design::Pin>,
    pub content: LayerContent,
    pub appearance: Appearance,
    pub transform: LayerTransform,
    /// Mask with Layer (F10-C18b): the layer is not drawn; it keeps (or, with `true` = inverted,
    /// cuts away) the layers below it in the graphic where it has ink.
    pub mask: Option<bool>,
    /// Set when the layer is revealed with a wipe (F10-C18b).
    pub reveal: Option<Reveal>,
    /// Blend mode with the layers below it in the graphic (F10-C19a): index into
    /// [`crate::effect::BLEND_MODES`], 0 = Normal.
    pub blend: u32,
    /// The uid of the group layer this layer belongs to (F10-C19c; 0 = none).
    pub group: u64,
    /// The group's transform, applied after the layer's own (F10-C19c; set when the graphic's
    /// layers are put together, `None` for a layer evaluated on its own).
    pub parent: Option<cfa4_geom::Affine>,
    /// Depth behind the frame (F10-C19d); only a camera layer makes it count.
    pub depth: f64,
}

fn val(e: &EffectInstance, id: &str, t: Tick) -> ParamValue {
    match e.params.get(id) {
        Some(p) => p.value_at(t),
        None => crate::effect::find_effect(&e.effect).and_then(|d| d.param(id)).map(|d| d.default.clone()).unwrap_or(ParamValue::Float(0.0)),
    }
}
fn ff(e: &EffectInstance, id: &str, t: Tick) -> f32 {
    val(e, id, t).as_f64().unwrap_or(0.0) as f32
}
fn bb(e: &EffectInstance, id: &str, t: Tick) -> bool {
    val(e, id, t).as_bool().unwrap_or(false)
}
fn cc(e: &EffectInstance, id: &str, t: Tick) -> [f32; 4] {
    val(e, id, t).as_color().unwrap_or([1.0, 1.0, 1.0, 1.0])
}
fn ch(e: &EffectInstance, id: &str, t: Tick) -> u32 {
    match val(e, id, t) {
        ParamValue::Choice(c) => c,
        v => v.as_f64().unwrap_or(0.0) as u32,
    }
}
fn ss(e: &EffectInstance, id: &str, t: Tick) -> String {
    match val(e, id, t) {
        ParamValue::Text(s) => s,
        _ => String::new(),
    }
}
fn vv(e: &EffectInstance, id: &str, t: Tick) -> Vec2 {
    val(e, id, t).as_vec2().unwrap_or_default()
}

/// Largest shadow distance, size or blur, in layer pixels (the parameters' range).
const MAX_SHADOW_PX: f32 = 1000.0;

/// Evaluate a layer at clip (media) time `t`. `frame` is the graphic's canvas size; a NaN position
/// means the canvas centre.
pub fn eval_layer(e: &EffectInstance, t: Tick, frame: (u32, u32)) -> Option<LayerSpec> {
    eval(e, t, frame, true)
}

/// [`eval_layer`] with the whole Source Text, whatever a text animator shows at `t`: for editing
/// the text (what is written back must never be the animator's partial text).
pub fn eval_layer_source(e: &EffectInstance, t: Tick, frame: (u32, u32)) -> Option<LayerSpec> {
    eval(e, t, frame, false)
}

fn eval(e: &EffectInstance, t: Tick, frame: (u32, u32), animate: bool) -> Option<LayerSpec> {
    // Glitch Pop (CFA4-SHADERS-001 H6): a sideways jolt (in font sizes) and a skew for this frame
    let pop = if animate && e.effect == TEXT_LAYER && ch(e, "anim", t) == crate::text_animator::GLITCH_POP {
        let pr = crate::text_animator::progress(t.seconds(), ff(e, "anim_delay", t) as f64, ff(e, "anim_duration", t) as f64);
        crate::text_animator::glitch_pop(pr, t.seconds(), e.layer.as_ref().map_or(0, |x| x.uid))
    } else {
        (0.0, false)
    };
    let content = match e.effect.as_str() {
        TEXT_LAYER => LayerContent::Text({
            let source = ss(e, "text", t);
            let style_runs = e.layer.as_ref().map_or(&[][..], |x| &x.runs[..]);
            // a text animator changes what is shown, not the Source Text
            let (text, runs) = match if animate { ch(e, "anim", t) } else { 0 } {
                0 => {
                    let runs = byte_runs(&source, style_runs);
                    (source, runs)
                }
                kind => {
                    let pr = crate::text_animator::progress(t.seconds(), ff(e, "anim_delay", t) as f64, ff(e, "anim_duration", t) as f64);
                    let shown = crate::text_animator::animate(kind, &source, pr);
                    let runs = byte_runs(&shown, &crate::graphic_design::adjust_runs(&source, &shown, style_runs));
                    (shown, runs)
                }
            };
            TextProps {
                text,
                runs,
                font: ss(e, "font", t),
                style: ss(e, "font_style", t),
                size: ff(e, "size", t).max(0.1),
                align: ch(e, "align", t),
                tracking: ff(e, "tracking", t),
                kerning: bb(e, "kerning", t),
                ligatures: bb(e, "ligatures", t),
                leading: ff(e, "leading", t),
                baseline_shift: ff(e, "baseline_shift", t),
                faux_bold: bb(e, "faux_bold", t),
                faux_italic: bb(e, "faux_italic", t) || pop.1,
                caps: ch(e, "caps", t),
                underline: bb(e, "underline", t),
                strikethrough: bb(e, "strikethrough", t),
                box_width: ff(e, "box_width", t).max(0.0),
                box_height: ff(e, "box_height", t).max(0.0),
                vertical: bb(e, "vertical", t),
                arc: ff(e, "arc", t),
                persp_tilt: ff(e, "persp_tilt", t),
                persp_turn: ff(e, "persp_turn", t),
                persp_distance: ff(e, "persp_distance", t),
                char_anim: match ch(e, "char_anim", t) {
                    unit @ 1..=3 => {
                        let off = vv(e, "char_offset", t);
                        Some(CharAnimProps {
                            unit,
                            order: ch(e, "char_order", t).min(3),
                            progress: (ff(e, "char_progress", t) / 100.0).clamp(0.0, 1.0),
                            overlap: (ff(e, "char_overlap", t) / 100.0).clamp(0.0, 1.0),
                            offset: (off.x as f32, off.y as f32),
                            scale: (ff(e, "char_scale", t) / 100.0).max(0.0),
                            rotation: ff(e, "char_rotation", t),
                            opacity: (ff(e, "char_opacity", t) / 100.0).clamp(0.0, 1.0),
                        })
                    }
                    _ => None,
                },
            }
        }),
        SHAPE_LAYER => {
            let sz = vv(e, "size", t);
            LayerContent::Shape(ShapeProps {
                shape: ch(e, "shape", t),
                size: (sz.x.max(0.0) as f32, sz.y.max(0.0) as f32),
                sides: ff(e, "sides", t).round().clamp(3.0, 64.0) as u32,
                corner_radius: ff(e, "corner_radius", t).max(0.0),
                points: val(e, "points", t).as_curve().map(<[_]>::to_vec).unwrap_or_default(),
                trim: bb(e, "trim", t).then(|| {
                    let unit = |id: &str| (f64::from(ff(e, id, t)) / 100.0).clamp(0.0, 1.0);
                    let (a, b) = (unit("trim_start"), unit("trim_end"));
                    TrimProps {
                        start: a.min(b),
                        end: a.max(b),
                        offset: (f64::from(ff(e, "trim_offset", t)) / 100.0).clamp(-10.0, 10.0),
                        width: ff(e, "trim_width", t).clamp(0.0, 10_000.0),
                    }
                }),
                line: LineProps {
                    width: ff(e, "line_width", t).clamp(0.0, 1000.0),
                    start_cap: ch(e, "start_cap", t).min(2),
                    end_cap: ch(e, "end_cap", t).min(2),
                    elbow: ch(e, "route", t) == 1,
                    connect: e.layer.as_ref().and_then(|x| x.connect.clone()).unwrap_or_default(),
                },
            })
        }
        MEDIA_LAYER => {
            let sz = vv(e, "size", t);
            let start = ff(e, "media_start", t).clamp(0.0, 86_400.0);
            LayerContent::Media(MediaProps {
                item: e.layer.as_ref().and_then(|x| x.item),
                size: (sz.x.max(0.0) as f32, sz.y.max(0.0) as f32),
                fit: ch(e, "fit", t).min(2),
                corner_radius: ff(e, "corner_radius", t).max(0.0),
                time: Tick(t.0.max(0).saturating_add(Tick::from_seconds_f64(f64::from(start)).0)),
                looped: bb(e, "media_loop", t),
            })
        }
        GROUP_LAYER => LayerContent::Group(GroupProps {
            stagger: Tick::from_seconds_f64(f64::from(ff(e, "stagger", t)).clamp(0.0, 600.0)),
            order: ch(e, "stagger_order", t).min(3),
        }),
        INK_LAYER => LayerContent::Ink(InkProps { strokes: e.layer.as_ref().map(|x| x.ink.clone()).unwrap_or_default() }),
        CAMERA_LAYER => LayerContent::Camera(CameraProps { z: f64::from(ff(e, "cam_z", t)), distance: f64::from(ff(e, "persp_distance", t)) }),
        _ => return None,
    };
    let mut strokes = Vec::new();
    for (on, c, w, k) in [("stroke", "stroke_color", "stroke_width", "stroke_type"), ("stroke2", "stroke2_color", "stroke2_width", "stroke2_type")] {
        let style = StrokeStyle { enabled: bb(e, on, t), color: cc(e, c, t), width: ff(e, w, t).clamp(0.0, 1000.0), kind: ch(e, k, t) };
        let runs: Vec<_> = match &content {
            LayerContent::Text(text) => text.runs.iter().map(|(_, s)| style.with_char_style(s, on == "stroke2")).collect(),
            _ => Vec::new(),
        };
        if style.active() || runs.iter().any(StrokeStyle::active) {
            strokes.push(Stroke { style, runs });
        }
    }
    let background = bb(e, "background", t).then(|| {
        let mut c = cc(e, "background_color", t);
        c[3] *= (ff(e, "background_opacity", t) / 100.0).clamp(0.0, 1.0);
        (c, ff(e, "background_size", t).max(0.0), ff(e, "background_radius", t).max(0.0))
    });
    let shadow = bb(e, "shadow", t).then(|| {
        let mut c = cc(e, "shadow_color", t);
        c[3] *= (ff(e, "shadow_opacity", t) / 100.0).clamp(0.0, 1.0);
        // Premiere: 135° casts the shadow down and to the right.
        let a = (ff(e, "shadow_angle", t) - 90.0).to_radians();
        // Distance, size and blur size the layer's raster (and its blur kernel): keep them within
        // the parameters' own 0..1000 range, whatever a stored project or template says.
        // clamped as stored (f64): converting first would turn a huge finite value into infinity
        let d = val(e, "shadow_distance", t).as_f64().unwrap_or(0.0);
        let d = if d.is_finite() { d.clamp(0.0, f64::from(MAX_SHADOW_PX)) as f32 } else { 0.0 };
        let extent = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, MAX_SHADOW_PX) };
        Shadow { color: c, offset: (a.cos() * d, a.sin() * d), size: extent(ff(e, "shadow_size", t)), blur: extent(ff(e, "shadow_blur", t)) }
    });
    let glow = bb(e, "glow", t).then(|| {
        let mut c = cc(e, "glow_color", t);
        c[3] *= (ff(e, "glow_opacity", t) / 100.0).clamp(0.0, 1.0);
        Glow { color: c, size: ff(e, "glow_size", t).max(0.0), blur: ff(e, "glow_blur", t).max(0.0) }
    });
    let pos = vv(e, "position", t);
    let position = if pos.x.is_nan() || pos.y.is_nan() { Vec2::new(frame.0 as f64 / 2.0, frame.1 as f64 / 2.0) } else { pos };
    let jolt = pop.0 * f64::from(ff(e, "size", t).max(0.1));
    let position = if jolt.is_finite() && jolt != 0.0 { Vec2::new(position.x + jolt, position.y) } else { position };
    let s = ff(e, "scale", t) as f64 / 100.0;
    let sw = if bb(e, "uniform_scale", t) { s } else { ff(e, "scale_width", t) as f64 / 100.0 };
    Some(LayerSpec {
        name: ss(e, "name", t),
        enabled: e.enabled,
        uid: e.layer.as_ref().map_or(0, |x| x.uid),
        pin: e.layer.as_ref().and_then(|x| x.pin.clone()).filter(|p| p.any()),
        content,
        appearance: Appearance {
            fill: bb(e, "fill", t).then(|| cc(e, "fill_color", t)),
            gradient: (bb(e, "fill", t) && ch(e, "fill_kind", t) == 1).then(|| LinearGradient {
                start: cc(e, "gradient_start", t),
                end: cc(e, "gradient_end", t),
                angle: ff(e, "gradient_angle", t),
                stops: usable_stops(val(e, "gradient_stops", t).as_gradient().unwrap_or(&[])),
            }),
            strokes,
            background,
            shadow,
            glow,
        },
        transform: LayerTransform {
            position,
            anchor: vv(e, "anchor", t),
            scale: Vec2::new(sw, s),
            rotation: ff(e, "rotation", t) as f64,
            opacity: (ff(e, "opacity", t) / 100.0).clamp(0.0, 1.0),
        },
        mask: bb(e, "mask", t).then(|| bb(e, "mask_invert", t)),
        reveal: match ch(e, "reveal", t) {
            k @ 1..=5 => {
                Some(Reveal { kind: k, progress: (ff(e, "reveal_progress", t) / 100.0).clamp(0.0, 1.0), softness: ff(e, "reveal_softness", t).max(0.0) })
            }
            _ => None,
        },
        blend: {
            let b = ch(e, "blend", t);
            if (b as usize) < crate::effect::BLEND_MODES.len() { b } else { 0 }
        },
        group: layer_group(e),
        parent: None,
        depth: f64::from(ff(e, "depth", t)),
    })
}

/// Character-offset style runs → byte ranges of `text` (clamped; empty runs dropped).
pub fn byte_runs(text: &str, runs: &[crate::graphic_design::StyleRun]) -> Vec<(std::ops::Range<usize>, crate::graphic_design::CharStyle)> {
    if runs.is_empty() {
        return Vec::new();
    }
    let offs: Vec<usize> = text.char_indices().map(|(b, _)| b).chain(std::iter::once(text.len())).collect();
    let at = |c: usize| offs[c.min(offs.len() - 1)];
    runs.iter().map(|r| (at(r.start)..at(r.end), r.style.clone())).filter(|(r, s)| r.start < r.end && !s.is_empty()).collect()
}

/// Character count of a text layer's source text at time `t` (for style-run commands).
pub fn text_chars(e: &EffectInstance, t: Tick) -> usize {
    ss(e, "text", t).chars().count()
}

fn set(e: &mut EffectInstance, id: &str, v: ParamValue) {
    e.params.insert(id.to_string(), Param::new(v));
}

/// A fresh instance of a built-in layer effect (bare, with no parameters, if it were ever
/// missing from the registry; `set` adds the ones the constructors fill in).
fn layer_instance(id: &str) -> EffectInstance {
    crate::effect::find_effect(id).map(crate::effect::EffectDef::instance).unwrap_or_else(|| EffectInstance {
        effect: id.to_string(),
        enabled: true,
        params: Default::default(),
        masks: Vec::new(),
        paint: None,
        post_fader: false,
        essential: false,
        layer: None,
    })
}

/// A new text layer at `position` (graphic canvas pixels).
pub fn new_text_layer(text: &str, position: Vec2, size: f64) -> EffectInstance {
    let mut e = layer_instance(TEXT_LAYER);
    set(&mut e, "text", ParamValue::Text(text.into()));
    set(&mut e, "position", ParamValue::Vec2(position));
    set(&mut e, "size", ParamValue::Float(size));
    e
}

/// A new vertical text layer (Graphics ▸ New Layer ▸ Vertical Text).
pub fn new_vertical_text_layer(text: &str, position: Vec2, size: f64) -> EffectInstance {
    let mut e = new_text_layer(text, position, size);
    set(&mut e, "vertical", ParamValue::Bool(true));
    e
}

/// Reset a layer's parameters to their defaults, keeping its content (name, text, shape kind,
/// geometry and path) — Graphics ▸ Reset All Parameters.
pub fn reset_layer_params(e: &mut EffectInstance) {
    const KEEP: &[&str] = &["name", "text", "shape", "size", "sides", "points", "vertical", "box_width", "box_height"];
    let Some(def) = crate::effect::find_effect(&e.effect) else { return };
    let mut fresh = def.instance();
    for k in KEEP {
        if let Some(p) = e.params.remove(*k) {
            fresh.params.insert((*k).to_string(), p);
        }
    }
    e.params = fresh.params;
}

/// A new shape layer centred at `position`.
pub fn new_shape_layer(shape: u32, position: Vec2, size: Vec2, points: Vec<[f32; 2]>) -> EffectInstance {
    let mut e = layer_instance(SHAPE_LAYER);
    set(&mut e, "shape", ParamValue::Choice(shape.min(SHAPE_LINE)));
    set(&mut e, "position", ParamValue::Vec2(position));
    set(&mut e, "size", ParamValue::Vec2(size));
    set(&mut e, "points", ParamValue::Curve(points));
    // shapes default to a red fill (Premiere's new-shape default is a coloured fill)
    set(&mut e, "fill_color", ParamValue::Color([0.85, 0.2, 0.25, 1.0]));
    e
}

/// A new group layer turning about `center` (graphic canvas pixels) (F10-C19c): its position and
/// anchor are both `center`, so it moves nothing until it is changed.
pub fn new_group_layer(center: Vec2) -> EffectInstance {
    let mut e = layer_instance(GROUP_LAYER);
    set(&mut e, "position", ParamValue::Vec2(center));
    set(&mut e, "anchor", ParamValue::Vec2(center));
    e
}

/// A new camera looking at `center` (graphic canvas pixels) from the default distance (F10-C19d):
/// it changes nothing until it moves or a layer gets a Depth.
pub fn new_camera_layer(center: Vec2) -> EffectInstance {
    let mut e = layer_instance(CAMERA_LAYER);
    set(&mut e, "position", ParamValue::Vec2(center));
    e
}

/// A new, empty Ink layer (CFA4-DIGITAL-DRAWING-001 D4): it changes nothing until it holds strokes.
pub fn new_ink_layer() -> EffectInstance {
    layer_instance(INK_LAYER)
}

/// A new media layer showing project `item` in a `size` box at `position` (graphic canvas
/// pixels) (F10-C19b).
pub fn new_media_layer(item: crate::ItemId, position: Vec2, size: Vec2) -> EffectInstance {
    let mut e = layer_instance(MEDIA_LAYER);
    set(&mut e, "position", ParamValue::Vec2(position));
    set(&mut e, "size", ParamValue::Vec2(size));
    e.layer.get_or_insert_with(Default::default).item = Some(item);
    e
}

/// Display name of a layer: its name, else the text (first line), else "Shape 01"-style.
pub fn layer_display_name(e: &EffectInstance, index: usize) -> String {
    let name = ss(e, "name", Tick::ZERO);
    if !name.is_empty() {
        return name;
    }
    if e.effect == TEXT_LAYER {
        let t = ss(e, "text", Tick::ZERO);
        let first = t.lines().next().unwrap_or("").trim().to_string();
        if first.is_empty() { "Text".into() } else { first.chars().take(40).collect() }
    } else if e.effect == MEDIA_LAYER {
        format!("Media {:02}", index + 1)
    } else if e.effect == GROUP_LAYER {
        format!("Group {:02}", index + 1)
    } else if e.effect == CAMERA_LAYER {
        "Camera".into()
    } else if e.effect == INK_LAYER {
        format!("Ink {:02}", index + 1)
    } else {
        format!("Shape {:02}", index + 1)
    }
}

/// Indices (into `effects`) of the graphic layers, in paint order.
pub fn layer_indices(effects: &[EffectInstance]) -> Vec<usize> {
    effects.iter().enumerate().filter(|(_, e)| is_layer(e)).map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_round_trip_and_evaluate() {
        let mut e = new_text_layer("Hello", Vec2::new(100.0, 200.0), 72.0);
        e.params.get_mut("fill_color").unwrap().value = ParamValue::Color([1.0, 0.0, 0.0, 1.0]);
        let json = serde_json::to_string(&e).unwrap();
        let back: EffectInstance = serde_json::from_str(&json).unwrap();
        assert_eq!(back, e);
        let s = eval_layer(&back, Tick::ZERO, (1920, 1080)).unwrap();
        let LayerContent::Text(t) = &s.content else { panic!() };
        assert_eq!(t.text, "Hello");
        assert_eq!(t.size, 72.0);
        assert_eq!(t.font, "Inter");
        assert_eq!(s.appearance.fill, Some([1.0, 0.0, 0.0, 1.0]));
        assert!(s.appearance.gradient.is_none(), "solid fill stays solid");
        assert_eq!(s.transform.position, Vec2::new(100.0, 200.0));
        assert!(s.appearance.strokes.is_empty() && s.appearance.shadow.is_none());
        e.params.get_mut("fill_kind").unwrap().value = ParamValue::Choice(1);
        e.params.get_mut("gradient_start").unwrap().value = ParamValue::Color([1.0, 0.0, 0.0, 1.0]);
        e.params.get_mut("gradient_end").unwrap().value = ParamValue::Color([0.0, 0.0, 1.0, 1.0]);
        e.params.get_mut("gradient_angle").unwrap().value = ParamValue::Float(90.0);
        let g = eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap().appearance.gradient.expect("linear fill");
        assert_eq!(g.start, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(g.end, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(g.angle, 90.0);
        assert!(is_layer(&e));
        assert_eq!(layer_display_name(&e, 0), "Hello");
    }

    #[test]
    fn hostile_shadow_values_are_held_to_the_parameter_range() {
        let mut e = crate::effect::find_effect(SHAPE_LAYER).unwrap().instance();
        e.params.get_mut("shadow").unwrap().value = ParamValue::Bool(true);
        for (name, v) in [("shadow_distance", 1e30), ("shadow_size", f64::INFINITY), ("shadow_blur", 1e9)] {
            e.params.get_mut(name).unwrap().value = ParamValue::Float(v);
        }
        let sh = eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap().appearance.shadow.unwrap();
        assert!(sh.offset.0.abs() <= MAX_SHADOW_PX && sh.offset.1.abs() <= MAX_SHADOW_PX);
        assert_eq!((sh.size, sh.blur), (MAX_SHADOW_PX, MAX_SHADOW_PX));
        // below the parameter's range the shadow must not flip to the opposite side of its angle
        e.params.get_mut("shadow_distance").unwrap().value = ParamValue::Float(-50.0);
        assert_eq!(eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap().appearance.shadow.unwrap().offset, (0.0, 0.0));
        // a finite value beyond f32 range is capped, not dropped
        e.params.get_mut("shadow_distance").unwrap().value = ParamValue::Float(f64::MAX);
        let (ox, oy) = eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap().appearance.shadow.unwrap().offset;
        assert!((ox.hypot(oy) - MAX_SHADOW_PX).abs() < 0.01, "{ox} {oy}");
        e.params.get_mut("shadow_distance").unwrap().value = ParamValue::Float(f64::NAN);
        assert_eq!(eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap().appearance.shadow.unwrap().offset, (0.0, 0.0));
    }

    #[test]
    fn defaults_centre_and_shadow_direction() {
        let mut e = crate::effect::find_effect(SHAPE_LAYER).unwrap().instance();
        e.params.get_mut("shadow").unwrap().value = ParamValue::Bool(true);
        let s = eval_layer(&e, Tick::ZERO, (1920, 1080)).unwrap();
        assert_eq!(s.transform.position, Vec2::new(960.0, 540.0));
        let sh = s.appearance.shadow.unwrap();
        assert!(sh.offset.0 > 5.0 && sh.offset.1 > 5.0, "135° casts down-right: {:?}", sh.offset);
        assert_eq!(layer_display_name(&e, 2), "Shape 03");
    }

    #[test]
    fn warp_and_glow_evaluate() {
        let mut e = new_text_layer("Arc", Vec2::new(0.0, 0.0), 50.0);
        let s = eval_layer(&e, Tick::ZERO, (100, 100)).unwrap();
        let LayerContent::Text(t) = &s.content else { panic!() };
        assert_eq!((t.arc, t.persp_tilt, t.persp_turn, t.persp_distance), (0.0, 0.0, 0.0, 1000.0), "straight by default");
        assert!(s.appearance.glow.is_none());
        let p = e.params.get_mut("arc").unwrap();
        p.toggle_animation(Tick(0));
        p.set_at(Tick(100), ParamValue::Float(90.0));
        e.params.get_mut("glow").unwrap().value = ParamValue::Bool(true);
        e.params.get_mut("glow_opacity").unwrap().value = ParamValue::Float(50.0);
        let s = eval_layer(&e, Tick(50), (100, 100)).unwrap();
        let LayerContent::Text(t) = &s.content else { panic!() };
        assert!((t.arc - 45.0).abs() < 1.0, "the arc animates: {}", t.arc);
        let g = s.appearance.glow.unwrap();
        assert!((g.color[3] - 0.5).abs() < 1e-6 && g.size == 4.0 && g.blur == 24.0);
        // a layer saved before C18 has none of the parameters and stays straight
        e.params.retain(|k, _| !k.starts_with("persp") && k != "arc" && !k.starts_with("glow"));
        let s = eval_layer(&e, Tick(50), (100, 100)).unwrap();
        let LayerContent::Text(t) = &s.content else { panic!() };
        assert_eq!((t.arc, t.persp_distance), (0.0, 1000.0));
        assert!(s.appearance.glow.is_none());
    }

    #[test]
    fn mask_and_reveal_evaluate() {
        let mut e = new_text_layer("Mask", Vec2::new(0.0, 0.0), 50.0);
        let s = eval_layer(&e, Tick::ZERO, (100, 100)).unwrap();
        assert!(s.mask.is_none() && s.reveal.is_none(), "a plain layer by default");
        e.params.get_mut("mask").unwrap().value = ParamValue::Bool(true);
        assert_eq!(eval_layer(&e, Tick::ZERO, (100, 100)).unwrap().mask, Some(false));
        e.params.get_mut("mask_invert").unwrap().value = ParamValue::Bool(true);
        assert_eq!(eval_layer(&e, Tick::ZERO, (100, 100)).unwrap().mask, Some(true));
        e.params.get_mut("reveal").unwrap().value = ParamValue::Choice(5);
        let p = e.params.get_mut("reveal_progress").unwrap();
        p.toggle_animation(Tick(0));
        p.set_at(Tick(0), ParamValue::Float(0.0));
        p.set_at(Tick(100), ParamValue::Float(100.0));
        let r = eval_layer(&e, Tick(50), (100, 100)).unwrap().reveal.unwrap();
        assert_eq!(r.kind, 5);
        assert!((r.progress - 0.5).abs() < 0.02, "the reveal animates: {}", r.progress);
        assert_eq!(r.softness, 20.0);
        // an unknown kind from a hostile file is no reveal
        e.params.get_mut("reveal").unwrap().value = ParamValue::Choice(99);
        assert!(eval_layer(&e, Tick(50), (100, 100)).unwrap().reveal.is_none());
        // a layer saved before C18b has none of the parameters
        e.params.retain(|k, _| !k.starts_with("mask") && !k.starts_with("reveal"));
        let s = eval_layer(&e, Tick(50), (100, 100)).unwrap();
        assert!(s.mask.is_none() && s.reveal.is_none());
    }

    #[test]
    fn character_animation_evaluates() {
        let mut e = new_text_layer("Letters", Vec2::new(0.0, 0.0), 50.0);
        let text = |e: &EffectInstance, t: i64| match eval_layer(e, Tick(t), (100, 100)).unwrap().content {
            LayerContent::Text(x) => x,
            _ => unreachable!(),
        };
        assert!(text(&e, 0).char_anim.is_none(), "off by default");
        e.params.get_mut("char_anim").unwrap().value = ParamValue::Choice(2);
        e.params.get_mut("char_offset").unwrap().value = ParamValue::Vec2(Vec2::new(0.0, 40.0));
        let p = e.params.get_mut("char_progress").unwrap();
        p.toggle_animation(Tick(0));
        p.set_at(Tick(0), ParamValue::Float(0.0));
        p.set_at(Tick(100), ParamValue::Float(100.0));
        let a = text(&e, 50).char_anim.unwrap();
        assert_eq!((a.unit, a.order, a.offset, a.scale, a.opacity), (2, 0, (0.0, 40.0), 1.0, 0.0));
        assert!((a.progress - 0.5).abs() < 0.02 && (a.overlap - 0.5).abs() < 1e-6, "{a:?}");
        // hostile choices and a layer saved before C18c
        e.params.get_mut("char_order").unwrap().value = ParamValue::Choice(77);
        assert_eq!(text(&e, 50).char_anim.unwrap().order, 3);
        e.params.get_mut("char_anim").unwrap().value = ParamValue::Choice(9);
        assert!(text(&e, 50).char_anim.is_none());
        e.params.retain(|k, _| !k.starts_with("char_"));
        assert!(text(&e, 50).char_anim.is_none());
    }

    #[test]
    fn source_text_keyframes_hold() {
        let mut e = new_text_layer("A", Vec2::new(0.0, 0.0), 50.0);
        let p = e.params.get_mut("text").unwrap();
        p.toggle_animation(Tick(0));
        p.set_at(Tick(100), ParamValue::Text("B".into()));
        let at = |t| match eval_layer(&e, Tick(t), (10, 10)).unwrap().content {
            LayerContent::Text(x) => x.text,
            _ => unreachable!(),
        };
        assert_eq!(at(50), "A");
        assert_eq!(at(150), "B");
    }
}
