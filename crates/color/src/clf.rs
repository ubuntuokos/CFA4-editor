//! Common LUT Format (CLF): SMPTE ST 2136-1, the XML colour-transform interchange format that
//! grew out of the Academy / ASC CLF v3 (ACES) specification.
//!
//! A CLF file is a `ProcessList`: an ordered chain of process nodes. This module reads and writes
//! the nodes `LUT1D` (including `halfDomain` and `rawHalfs`), `LUT3D`, `Matrix`, `Range`,
//! `Exponent`, `Log` and `ASC_CDL`, and applies the chain to RGB triples. Every node works on
//! values normalised by its bit depth (`8i` … `16i` divide by the full scale, `16f` and `32f` are
//! used as they are), so the chain is a plain function from normalised input to normalised output.
//!
//! Not supported (a clear error, never a guess): `IndexMap`, `Reference`, `ACES`, `Gamma`,
//! `FixedFunction`, `Function` and `Lut3D`/`Lut1D` with unknown interpolation names.
//! The file's namespace is ignored when reading (older CLF files have none) and written as
//! `http://www.smpte-ra.org/ns/2136-1/2024`.
//!
//! Written clean-room from the public Academy CLF specification and the ST 2136-1 committee
//! draft's structure; no SMPTE text, schema or sample file is copied into the repository.

use crate::lut::{Lut, Lut1d, Lut3d};
use roxmltree::{Document, Node, ParsingOptions};
use std::fmt::Write as _;

/// XML namespace written by [`Lut::to_clf`].
pub const NAMESPACE: &str = "http://www.smpte-ra.org/ns/2136-1/2024";

/// Longest 1D table accepted (`halfDomain` tables have exactly this many entries).
const MAX_1D: usize = 65536;
/// Largest 3D cube edge accepted.
const MAX_3D: usize = 129;
/// Most process nodes accepted in one file.
const MAX_NODES: usize = 64;
/// Largest file accepted, in bytes.
const MAX_TEXT: usize = 128 << 20;

/// Bit depth of a node's input or output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitDepth {
    I8,
    I10,
    I12,
    I16,
    F16,
    F32,
}

impl BitDepth {
    /// Parse `8i`, `10i`, `12i`, `16i`, `16f` or `32f`.
    pub fn parse(s: &str) -> Result<BitDepth, String> {
        Ok(match s.trim() {
            "8i" => BitDepth::I8,
            "10i" => BitDepth::I10,
            "12i" => BitDepth::I12,
            "16i" => BitDepth::I16,
            "16f" => BitDepth::F16,
            "32f" => BitDepth::F32,
            other => return Err(format!("unknown bit depth {other:?}")),
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            BitDepth::I8 => "8i",
            BitDepth::I10 => "10i",
            BitDepth::I12 => "12i",
            BitDepth::I16 => "16i",
            BitDepth::F16 => "16f",
            BitDepth::F32 => "32f",
        }
    }

    /// The code value that means 1.0 (1 for the floating-point depths).
    pub fn full_scale(self) -> f32 {
        match self {
            BitDepth::I8 => 255.0,
            BitDepth::I10 => 1023.0,
            BitDepth::I12 => 4095.0,
            BitDepth::I16 => 65535.0,
            BitDepth::F16 | BitDepth::F32 => 1.0,
        }
    }
}

/// `style` of a `Range` node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeStyle {
    Clamp,
    NoClamp,
}

/// `style` of an `Exponent` node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExponentStyle {
    BasicFwd,
    BasicRev,
    BasicMirrorFwd,
    BasicMirrorRev,
    BasicPassThruFwd,
    BasicPassThruRev,
    MonCurveFwd,
    MonCurveRev,
    MonCurveMirrorFwd,
    MonCurveMirrorRev,
}

impl ExponentStyle {
    fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {
            "basicFwd" => Self::BasicFwd,
            "basicRev" => Self::BasicRev,
            "basicMirrorFwd" => Self::BasicMirrorFwd,
            "basicMirrorRev" => Self::BasicMirrorRev,
            "basicPassThruFwd" => Self::BasicPassThruFwd,
            "basicPassThruRev" => Self::BasicPassThruRev,
            "monCurveFwd" => Self::MonCurveFwd,
            "monCurveRev" => Self::MonCurveRev,
            "monCurveMirrorFwd" => Self::MonCurveMirrorFwd,
            "monCurveMirrorRev" => Self::MonCurveMirrorRev,
            other => return Err(format!("unknown Exponent style {other:?}")),
        })
    }
    fn is_mon_curve(self) -> bool {
        matches!(self, Self::MonCurveFwd | Self::MonCurveRev | Self::MonCurveMirrorFwd | Self::MonCurveMirrorRev)
    }
}

/// `style` of a `Log` node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogStyle {
    Log10,
    AntiLog10,
    Log2,
    AntiLog2,
    LinToLog,
    LogToLin,
    CameraLinToLog,
    CameraLogToLin,
}

impl LogStyle {
    fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {
            "log10" => Self::Log10,
            "antiLog10" => Self::AntiLog10,
            "log2" => Self::Log2,
            "antiLog2" => Self::AntiLog2,
            "linToLog" => Self::LinToLog,
            "logToLin" => Self::LogToLin,
            "cameraLinToLog" => Self::CameraLinToLog,
            "cameraLogToLin" => Self::CameraLogToLin,
            other => return Err(format!("unknown Log style {other:?}")),
        })
    }
}

/// `style` of an `ASC_CDL` node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdlStyle {
    Fwd,
    Rev,
    FwdNoClamp,
    RevNoClamp,
}

/// Parameters of one channel of a `Log` node (`LogParams`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogParams {
    pub base: f32,
    pub log_side_slope: f32,
    pub log_side_offset: f32,
    pub lin_side_slope: f32,
    pub lin_side_offset: f32,
    pub lin_side_break: Option<f32>,
    pub linear_slope: Option<f32>,
}

impl Default for LogParams {
    fn default() -> Self {
        LogParams { base: 2.0, log_side_slope: 1.0, log_side_offset: 0.0, lin_side_slope: 1.0, lin_side_offset: 0.0, lin_side_break: None, linear_slope: None }
    }
}

/// `halfDomain` 1D table: one entry per 16-bit half-float pattern, per channel.
#[derive(Clone, Debug, PartialEq)]
pub struct HalfTable {
    /// Indexed by the half-float bit pattern; values already normalised by the output depth.
    pub data: Vec<[f32; 3]>,
}

/// What a process node does.
#[derive(Clone, Debug, PartialEq)]
pub enum ClfOp {
    /// 1D table over 0..1 (linear interpolation, input clamped).
    Lut1d(Lut1d),
    /// 1D table indexed by half-float values (`halfDomain="true"`).
    Lut1dHalf(HalfTable),
    /// 3D cube over 0..1; `tetrahedral` selects the interpolation.
    Lut3d { cube: Lut3d, tetrahedral: bool },
    /// 3×3 matrix (row-major, `out = m · in`) and a per-channel offset, offsets already normalised
    /// by the output depth.
    Matrix { m: [[f32; 3]; 3], offset: [f32; 3] },
    /// `Range`: values already normalised by the node's bit depths.
    Range { min_in: Option<f32>, max_in: Option<f32>, min_out: Option<f32>, max_out: Option<f32>, style: RangeStyle },
    /// `Exponent`: exponent and (monitor curve) offset per channel.
    Exponent { style: ExponentStyle, exponent: [f32; 3], offset: [f32; 3] },
    /// `Log`: parameters per channel (unused for the four fixed-base styles).
    Log { style: LogStyle, params: [LogParams; 3] },
    /// `ASC_CDL`.
    Cdl { style: CdlStyle, slope: [f32; 3], offset: [f32; 3], power: [f32; 3], saturation: f32 },
}

/// One node of the chain with its bit depths.
#[derive(Clone, Debug, PartialEq)]
pub struct ClfNode {
    pub id: String,
    pub name: String,
    pub in_depth: BitDepth,
    pub out_depth: BitDepth,
    pub op: ClfOp,
}

/// A parsed CLF file.
#[derive(Clone, Debug, PartialEq)]
pub struct Clf {
    pub id: String,
    pub name: String,
    pub descriptions: Vec<String>,
    pub nodes: Vec<ClfNode>,
}

// ───────────────────────────── parsing ─────────────────────────────

fn tag<'a>(n: Node<'a, 'a>) -> &'a str {
    n.tag_name().name()
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.is_element() && tag(*c) == name)
}

fn text_of(n: Node<'_, '_>) -> String {
    n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect::<Vec<_>>().join(" ")
}

fn num(s: &str, what: &str) -> Result<f32, String> {
    s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{what}: not a finite number: {s:?}"))
}

fn opt_attr(n: Node<'_, '_>, name: &str) -> Result<Option<f32>, String> {
    n.attribute(name).map(|v| num(v, name)).transpose()
}

fn attr_or(n: Node<'_, '_>, name: &str, default: f32) -> Result<f32, String> {
    Ok(opt_attr(n, name)?.unwrap_or(default))
}

fn numbers(text: &str, what: &str) -> Result<Vec<f32>, String> {
    text.split_whitespace().map(|t| num(t, what)).collect()
}

/// Read an `Array` child: its `dim` attribute and values.
fn array(node: Node<'_, '_>, matrix: bool) -> Result<(Vec<usize>, Vec<f32>), String> {
    let a = child(node, "Array").ok_or_else(|| format!("{}: missing Array", tag(node)))?;
    let dim: Vec<usize> = a
        .attribute("dim")
        .ok_or("Array: missing dim")?
        .split_whitespace()
        .map(|d| d.parse::<usize>().map_err(|_| format!("Array: bad dim {d:?}")))
        .collect::<Result<_, _>>()?;
    if dim.is_empty() || dim.len() > 4 {
        return Err("Array: bad dim".into());
    }
    let mut total = 1usize;
    // A Matrix array is rows x columns x 3: only rows x columns values are stored.
    for d in dim.iter().take(if matrix { 2 } else { dim.len() }) {
        if *d == 0 {
            return Err("Array: zero dimension".into());
        }
        total = total.checked_mul(*d).filter(|t| *t <= 3 * MAX_1D.max(MAX_3D * MAX_3D * MAX_3D)).ok_or("Array: too large")?;
    }
    let values = numbers(&text_of(a), "Array")?;
    if values.len() != total {
        return Err(format!("Array: dim {dim:?} needs {total} values, found {}", values.len()));
    }
    Ok((dim, values))
}

fn parse_lut1d(n: Node<'_, '_>, out_max: f32) -> Result<ClfOp, String> {
    if child(n, "IndexMap").is_some() {
        return Err("LUT1D: IndexMap is not supported".into());
    }
    let (dim, values) = array(n, false)?;
    let (len, channels) = match dim.as_slice() {
        [len, c] if *c == 1 || *c == 3 => (*len, *c),
        _ => return Err(format!("LUT1D: bad Array dim {dim:?}")),
    };
    let half = n.attribute("halfDomain") == Some("true");
    let raw = n.attribute("rawHalfs") == Some("true");
    if raw && !half {
        return Err("LUT1D: rawHalfs needs halfDomain".into());
    }
    if len > MAX_1D || (half && len != MAX_1D) {
        return Err(format!("LUT1D: {len} entries (halfDomain needs exactly {MAX_1D}, others at most {MAX_1D})"));
    }
    if !half && len < 2 {
        return Err("LUT1D: needs at least 2 entries".into());
    }
    let conv = |v: f32| if raw { half_to_f32(v as u16) } else { v / out_max };
    let data: Vec<[f32; 3]> = values
        .chunks(channels)
        .map(|c| {
            let r = c.first().copied().unwrap_or(0.0);
            let g = c.get(1).copied().unwrap_or(r);
            let b = c.get(2).copied().unwrap_or(r);
            [conv(r), conv(g), conv(b)]
        })
        .collect();
    if half { Ok(ClfOp::Lut1dHalf(HalfTable { data })) } else { Ok(ClfOp::Lut1d(Lut1d { domain_min: [0.0; 3], domain_max: [1.0; 3], data })) }
}

fn parse_lut3d(n: Node<'_, '_>, out_max: f32) -> Result<ClfOp, String> {
    if child(n, "IndexMap").is_some() {
        return Err("LUT3D: IndexMap is not supported".into());
    }
    let (dim, values) = array(n, false)?;
    let size = match dim.as_slice() {
        [a, b, c, 3] if a == b && b == c => *a,
        _ => return Err(format!("LUT3D: bad Array dim {dim:?}")),
    };
    if !(2..=MAX_3D).contains(&size) {
        return Err(format!("LUT3D: size {size} outside 2..={MAX_3D}"));
    }
    let tetrahedral = match n.attribute("interpolation").unwrap_or("trilinear") {
        "trilinear" => false,
        "tetrahedral" => true,
        other => return Err(format!("LUT3D: unknown interpolation {other:?}")),
    };
    // CLF stores the blue index fastest; Lut3d wants red fastest.
    let mut data = vec![[0.0f32; 3]; size * size * size];
    for r in 0..size {
        for g in 0..size {
            for b in 0..size {
                let src = ((r * size + g) * size + b) * 3;
                let px = values.get(src..src + 3).ok_or("LUT3D: short Array")?;
                if let Some(slot) = data.get_mut(r + g * size + b * size * size) {
                    *slot = [px[0] / out_max, px[1] / out_max, px[2] / out_max];
                }
            }
        }
    }
    Ok(ClfOp::Lut3d { cube: Lut3d { title: String::new(), size, domain_min: [0.0; 3], domain_max: [1.0; 3], data }, tetrahedral })
}

fn parse_matrix(n: Node<'_, '_>, out_max: f32) -> Result<ClfOp, String> {
    let (dim, v) = array(n, true)?;
    let (cols, has_offset) = match dim.as_slice() {
        [3, 3, 3] | [3, 3] => (3, false),
        [3, 4, 3] | [3, 4] => (4, true),
        _ => return Err(format!("Matrix: bad Array dim {dim:?}")),
    };
    let mut m = [[0.0f32; 3]; 3];
    let mut offset = [0.0f32; 3];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, slot) in row.iter_mut().enumerate() {
            *slot = v.get(r * cols + c).copied().ok_or("Matrix: short Array")?;
        }
        if has_offset {
            offset[r] = v.get(r * cols + 3).copied().ok_or("Matrix: short Array")? / out_max;
        }
    }
    Ok(ClfOp::Matrix { m, offset })
}

fn parse_range(n: Node<'_, '_>, in_max: f32, out_max: f32) -> Result<ClfOp, String> {
    let val = |name: &str, scale: f32| -> Result<Option<f32>, String> { child(n, name).map(|c| num(&text_of(c), name).map(|v| v / scale)).transpose() };
    let (min_in, max_in) = (val("minInValue", in_max)?, val("maxInValue", in_max)?);
    let (min_out, max_out) = (val("minOutValue", out_max)?, val("maxOutValue", out_max)?);
    if min_in.is_some() != min_out.is_some() || max_in.is_some() != max_out.is_some() {
        return Err("Range: min and max values must come in in/out pairs".into());
    }
    if min_in.is_none() && max_in.is_none() {
        return Err("Range: no values".into());
    }
    if let (Some(a), Some(b)) = (min_in, max_in)
        && b <= a
    {
        return Err("Range: maxInValue must exceed minInValue".into());
    }
    let style = match n.attribute("style").unwrap_or("Clamp") {
        "Clamp" => RangeStyle::Clamp,
        "noClamp" => RangeStyle::NoClamp,
        other => return Err(format!("Range: unknown style {other:?}")),
    };
    Ok(ClfOp::Range { min_in, max_in, min_out, max_out, style })
}

/// Per-channel values from elements carrying an optional `channel` attribute (`R`, `G`, `B`);
/// an element without one applies to all channels.
fn per_channel<'a, T: Copy>(n: Node<'a, 'a>, elem: &str, default: T, mut read: impl FnMut(Node<'a, 'a>) -> Result<T, String>) -> Result<[T; 3], String> {
    let mut out = [default; 3];
    for e in n.children().filter(|c| c.is_element() && tag(*c) == elem) {
        let v = read(e)?;
        match e.attribute("channel") {
            None => out = [v; 3],
            Some("R") => out[0] = v,
            Some("G") => out[1] = v,
            Some("B") => out[2] = v,
            Some(other) => return Err(format!("{elem}: bad channel {other:?}")),
        }
    }
    Ok(out)
}

fn parse_exponent(n: Node<'_, '_>) -> Result<ClfOp, String> {
    let style = ExponentStyle::parse(n.attribute("style").ok_or("Exponent: missing style")?)?;
    let params = per_channel(n, "ExponentParams", (1.0f32, 0.0f32), |e| {
        let g = opt_attr(e, "exponent")?.ok_or("ExponentParams: missing exponent")?;
        Ok((g, attr_or(e, "offset", 0.0)?))
    })?;
    let exponent = [params[0].0, params[1].0, params[2].0];
    let offset = [params[0].1, params[1].1, params[2].1];
    for g in exponent {
        if g <= 0.0 || (style.is_mon_curve() && g <= 1.0) {
            return Err(format!("Exponent: unusable exponent {g}"));
        }
    }
    if style.is_mon_curve() && offset.iter().any(|o| *o <= 0.0) {
        return Err("Exponent: a monitor curve needs a positive offset".into());
    }
    Ok(ClfOp::Exponent { style, exponent, offset })
}

fn parse_log(n: Node<'_, '_>) -> Result<ClfOp, String> {
    let style = LogStyle::parse(n.attribute("style").ok_or("Log: missing style")?)?;
    let params = per_channel(n, "LogParams", LogParams::default(), |e| {
        Ok(LogParams {
            base: attr_or(e, "base", 2.0)?,
            log_side_slope: attr_or(e, "logSideSlope", 1.0)?,
            log_side_offset: attr_or(e, "logSideOffset", 0.0)?,
            lin_side_slope: attr_or(e, "linSideSlope", 1.0)?,
            lin_side_offset: attr_or(e, "linSideOffset", 0.0)?,
            lin_side_break: opt_attr(e, "linSideBreak")?,
            linear_slope: opt_attr(e, "linearSlope")?,
        })
    })?;
    if matches!(style, LogStyle::LinToLog | LogStyle::LogToLin | LogStyle::CameraLinToLog | LogStyle::CameraLogToLin) {
        for p in &params {
            if p.base <= 0.0 || p.base == 1.0 || p.log_side_slope == 0.0 || p.lin_side_slope == 0.0 {
                return Err("Log: unusable LogParams (base, logSideSlope and linSideSlope must be usable)".into());
            }
            if matches!(style, LogStyle::CameraLinToLog | LogStyle::CameraLogToLin) && p.lin_side_break.is_none() {
                return Err("Log: camera styles need linSideBreak".into());
            }
        }
    }
    Ok(ClfOp::Log { style, params })
}

fn triple(n: Node<'_, '_>, name: &str) -> Result<[f32; 3], String> {
    let v = numbers(&text_of(child(n, name).ok_or_else(|| format!("ASC_CDL: missing {name}"))?), name)?;
    match v.as_slice() {
        [r, g, b] => Ok([*r, *g, *b]),
        _ => Err(format!("ASC_CDL: {name} needs 3 values")),
    }
}

fn parse_cdl(n: Node<'_, '_>) -> Result<ClfOp, String> {
    let style = match n.attribute("style").ok_or("ASC_CDL: missing style")? {
        "Fwd" => CdlStyle::Fwd,
        "Rev" => CdlStyle::Rev,
        "FwdNoClamp" => CdlStyle::FwdNoClamp,
        "RevNoClamp" => CdlStyle::RevNoClamp,
        other => return Err(format!("ASC_CDL: unknown style {other:?}")),
    };
    let (mut slope, mut offset, mut power) = ([1.0; 3], [0.0; 3], [1.0; 3]);
    if let Some(sop) = child(n, "SOPNode") {
        if child(sop, "Slope").is_some() {
            slope = triple(sop, "Slope")?;
        }
        if child(sop, "Offset").is_some() {
            offset = triple(sop, "Offset")?;
        }
        if child(sop, "Power").is_some() {
            power = triple(sop, "Power")?;
        }
    }
    let saturation = match child(n, "SatNode").and_then(|s| child(s, "Saturation")) {
        Some(s) => num(&text_of(s), "Saturation")?,
        None => 1.0,
    };
    if matches!(style, CdlStyle::Rev | CdlStyle::RevNoClamp) && (slope.iter().any(|s| *s <= 0.0) || power.iter().any(|p| *p <= 0.0) || saturation <= 0.0) {
        return Err("ASC_CDL: a reverse style needs positive slope, power and saturation".into());
    }
    if power.iter().any(|p| *p < 0.0) {
        return Err("ASC_CDL: negative power".into());
    }
    Ok(ClfOp::Cdl { style, slope, offset, power, saturation })
}

impl Clf {
    /// Parse a CLF document.
    pub fn parse(text: &str) -> Result<Clf, String> {
        if text.len() > MAX_TEXT {
            return Err("CLF file too large".into());
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let opts = ParsingOptions { allow_dtd: false, nodes_limit: 4_000_000, ..ParsingOptions::default() };
        let doc = Document::parse_with_options(text, opts).map_err(|e| format!("CLF: invalid XML: {e}"))?;
        let root = doc.root_element();
        if tag(root) != "ProcessList" {
            return Err(format!("CLF: root element is {:?}, expected ProcessList", tag(root)));
        }
        let mut clf = Clf {
            id: root.attribute("id").unwrap_or("").into(),
            name: root.attribute("name").unwrap_or("").into(),
            descriptions: Vec::new(),
            nodes: Vec::new(),
        };
        for c in root.children().filter(|c| c.is_element()) {
            let t = tag(c);
            match t {
                "Description" => clf.descriptions.push(text_of(c).trim().into()),
                "InputDescriptor" | "OutputDescriptor" | "Info" => {}
                "Id" => {
                    if clf.id.is_empty() {
                        clf.id = text_of(c).trim().into();
                    }
                }
                "LUT1D" | "LUT3D" | "Matrix" | "Range" | "Exponent" | "Log" | "ASC_CDL" => {
                    if clf.nodes.len() >= MAX_NODES {
                        return Err(format!("CLF: more than {MAX_NODES} process nodes"));
                    }
                    let depth = |name: &str| BitDepth::parse(c.attribute(name).unwrap_or("32f"));
                    let (in_depth, out_depth) = (depth("inBitDepth")?, depth("outBitDepth")?);
                    let (in_max, out_max) = (in_depth.full_scale(), out_depth.full_scale());
                    let op = match t {
                        "LUT1D" => parse_lut1d(c, out_max)?,
                        "LUT3D" => parse_lut3d(c, out_max)?,
                        "Matrix" => parse_matrix(c, out_max)?,
                        "Range" => parse_range(c, in_max, out_max)?,
                        "Exponent" => parse_exponent(c)?,
                        "Log" => parse_log(c)?,
                        _ => parse_cdl(c)?,
                    };
                    clf.nodes.push(ClfNode {
                        id: c.attribute("id").unwrap_or("").into(),
                        name: c.attribute("name").unwrap_or("").into(),
                        in_depth,
                        out_depth,
                        op,
                    });
                }
                other => return Err(format!("CLF: unsupported process node {other:?}")),
            }
        }
        if clf.nodes.is_empty() {
            return Err("CLF: the ProcessList has no process nodes".into());
        }
        Ok(clf)
    }

    /// Run the chain on a normalised RGB value (each node's input normalised by its input depth).
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        self.nodes.iter().fold(rgb, |c, n| n.op.apply(c))
    }

    /// The chain as a [`Lut`]: exact for `LUT3D`, `LUT1D` + `LUT3D` or `LUT1D` alone (a unit
    /// domain); any other chain is sampled into a `size³` cube (`size` 2..=129), which is lossy
    /// for transforms with sharp features.
    pub fn to_lut(&self, size: usize) -> Result<Lut, String> {
        let title = if self.name.is_empty() { self.id.clone() } else { self.name.clone() };
        match self.nodes.as_slice() {
            [ClfNode { op: ClfOp::Lut3d { cube, tetrahedral: _ }, .. }] => {
                return Ok(Lut { title, shaper: None, cube: Some(Lut3d { title: String::new(), ..cube.clone() }) });
            }
            [ClfNode { op: ClfOp::Lut1d(s), .. }] => return Ok(Lut { title, shaper: Some(s.clone()), cube: None }),
            [ClfNode { op: ClfOp::Lut1d(s), .. }, ClfNode { op: ClfOp::Lut3d { cube, .. }, .. }] => {
                return Ok(Lut { title, shaper: Some(s.clone()), cube: Some(Lut3d { title: String::new(), ..cube.clone() }) });
            }
            _ => {}
        }
        if !(2..=MAX_3D).contains(&size) {
            return Err(format!("cube size {size} outside 2..={MAX_3D}"));
        }
        let mut cube = Lut3d::from_fn(size, |c| self.apply(c));
        cube.title = title.clone();
        Ok(Lut { title, shaper: None, cube: Some(cube) })
    }
}

// ───────────────────────────── applying ─────────────────────────────

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn map3(c: [f32; 3], f: impl Fn(usize, f32) -> f32) -> [f32; 3] {
    [f(0, c[0]), f(1, c[1]), f(2, c[2])]
}

fn pick(a: [f32; 3], i: usize) -> f32 {
    a.get(i).copied().unwrap_or(0.0)
}

fn pow_pos(x: f32, g: f32) -> f32 {
    x.max(0.0).powf(g)
}

/// Monitor-curve constants: the break point (in the encoded domain), the linear slope and the
/// linear-light value at the break, for exponent `g` and offset `off`.
fn mon_curve(g: f32, off: f32) -> (f32, f32, f32) {
    let x_break = off / (g - 1.0);
    let y_break = ((x_break + off) / (1.0 + off)).powf(g);
    let slope = if x_break > 0.0 { y_break / x_break } else { 1.0 };
    (x_break, slope, y_break)
}

fn exponent_channel(style: ExponentStyle, x: f32, g: f32, off: f32) -> f32 {
    use ExponentStyle::*;
    match style {
        BasicFwd => pow_pos(x, g),
        BasicRev => pow_pos(x, 1.0 / g),
        BasicMirrorFwd => x.signum() * x.abs().powf(g),
        BasicMirrorRev => x.signum() * x.abs().powf(1.0 / g),
        BasicPassThruFwd => {
            if x < 0.0 {
                x
            } else {
                x.powf(g)
            }
        }
        BasicPassThruRev => {
            if x < 0.0 {
                x
            } else {
                x.powf(1.0 / g)
            }
        }
        MonCurveFwd | MonCurveMirrorFwd => {
            let (xb, slope, _) = mon_curve(g, off);
            let f = |v: f32| if v >= xb { ((v + off) / (1.0 + off)).powf(g) } else { v * slope };
            if style == MonCurveMirrorFwd { x.signum() * f(x.abs()) } else { f(x) }
        }
        MonCurveRev | MonCurveMirrorRev => {
            let (_, slope, yb) = mon_curve(g, off);
            let f = |v: f32| if v >= yb { (1.0 + off) * v.powf(1.0 / g) - off } else { v / slope };
            if style == MonCurveMirrorRev { x.signum() * f(x.abs()) } else { f(x) }
        }
    }
}

const TINY: f32 = 1e-10;

fn log_b(x: f32, base: f32) -> f32 {
    x.max(TINY).ln() / base.ln()
}

fn lin_to_log(p: &LogParams, x: f32) -> f32 {
    p.log_side_slope * log_b(p.lin_side_slope * x + p.lin_side_offset, p.base) + p.log_side_offset
}

fn log_to_lin(p: &LogParams, y: f32) -> f32 {
    (p.base.powf((y - p.log_side_offset) / p.log_side_slope) - p.lin_side_offset) / p.lin_side_slope
}

/// Slope and offset of the linear segment below the break of a camera curve.
fn camera_linear(p: &LogParams, brk: f32) -> (f32, f32) {
    let slope = p.linear_slope.unwrap_or_else(|| {
        let arg = (p.lin_side_slope * brk + p.lin_side_offset).max(TINY);
        p.log_side_slope * p.lin_side_slope / (arg * p.base.ln())
    });
    (slope, lin_to_log(p, brk) - slope * brk)
}

fn log_channel(style: LogStyle, p: &LogParams, x: f32) -> f32 {
    match style {
        LogStyle::Log10 => x.max(TINY).log10(),
        LogStyle::AntiLog10 => 10f32.powf(x),
        LogStyle::Log2 => x.max(TINY).log2(),
        LogStyle::AntiLog2 => 2f32.powf(x),
        LogStyle::LinToLog => lin_to_log(p, x),
        LogStyle::LogToLin => log_to_lin(p, x),
        LogStyle::CameraLinToLog => match p.lin_side_break {
            Some(brk) if x < brk => {
                let (slope, offset) = camera_linear(p, brk);
                slope * x + offset
            }
            _ => lin_to_log(p, x),
        },
        LogStyle::CameraLogToLin => match p.lin_side_break {
            Some(brk) if x < lin_to_log(p, brk) => {
                let (slope, offset) = camera_linear(p, brk);
                if slope == 0.0 { 0.0 } else { (x - offset) / slope }
            }
            _ => log_to_lin(p, x),
        },
    }
}

fn saturate(c: [f32; 3], sat: f32) -> [f32; 3] {
    let l = c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2];
    map3(c, |_, v| l + (v - l) * sat)
}

impl ClfOp {
    /// Apply this node to a normalised RGB value.
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        match self {
            ClfOp::Lut1d(l) => l.apply(c),
            ClfOp::Lut1dHalf(t) => map3(c, |ch, v| half_lookup(&t.data, ch, v)),
            ClfOp::Lut3d { cube, tetrahedral } => {
                if *tetrahedral {
                    cube.apply(c)
                } else {
                    cube.apply_trilinear(c)
                }
            }
            ClfOp::Matrix { m, offset } => map3(c, |i, _| {
                let row = m.get(i).copied().unwrap_or([0.0; 3]);
                row[0] * c[0] + row[1] * c[1] + row[2] * c[2] + pick(*offset, i)
            }),
            ClfOp::Range { min_in, max_in, min_out, max_out, style } => map3(c, |_, x| {
                let clamp = *style == RangeStyle::Clamp;
                match (min_in, max_in, min_out, max_out) {
                    (Some(a), Some(b), Some(lo), Some(hi)) => {
                        let y = (x - a) * ((hi - lo) / (b - a)) + lo;
                        if clamp { y.clamp(lo.min(*hi), lo.max(*hi)) } else { y }
                    }
                    (Some(a), None, Some(lo), None) => {
                        let y = x - a + lo;
                        if clamp { y.max(*lo) } else { y }
                    }
                    (None, Some(b), None, Some(hi)) => {
                        let y = x - b + hi;
                        if clamp { y.min(*hi) } else { y }
                    }
                    _ => x,
                }
            }),
            ClfOp::Exponent { style, exponent, offset } => map3(c, |i, x| exponent_channel(*style, x, pick(*exponent, i), pick(*offset, i))),
            ClfOp::Log { style, params } => map3(c, |i, x| log_channel(*style, params.get(i).unwrap_or(&LogParams::default()), x)),
            ClfOp::Cdl { style, slope, offset, power, saturation } => cdl(*style, c, *slope, *offset, *power, *saturation),
        }
    }
}

fn cdl(style: CdlStyle, c: [f32; 3], slope: [f32; 3], offset: [f32; 3], power: [f32; 3], sat: f32) -> [f32; 3] {
    let clamp = matches!(style, CdlStyle::Fwd | CdlStyle::Rev);
    let c01 = |v: f32| v.clamp(0.0, 1.0);
    match style {
        CdlStyle::Fwd | CdlStyle::FwdNoClamp => {
            let mut o = map3(c, |i, x| {
                let y = x * pick(slope, i) + pick(offset, i);
                let y = if clamp { c01(y) } else { y };
                // A negative base with a fractional power is undefined; "no clamp" leaves it alone.
                if y < 0.0 { y } else { y.powf(pick(power, i)) }
            });
            o = saturate(o, sat);
            if clamp { map3(o, |_, v| c01(v)) } else { o }
        }
        CdlStyle::Rev | CdlStyle::RevNoClamp => {
            let mut o = if clamp { map3(c, |_, v| c01(v)) } else { c };
            o = saturate(o, 1.0 / sat);
            if clamp {
                o = map3(o, |_, v| c01(v));
            }
            map3(o, |i, y| {
                let x = if y < 0.0 { y } else { y.powf(1.0 / pick(power, i)) };
                (x - pick(offset, i)) / pick(slope, i)
            })
            .map(|v| if clamp { c01(v) } else { v })
        }
    }
}

// ───────────────────────────── half floats ─────────────────────────────

/// Exact conversion of an IEEE 754 binary16 bit pattern.
pub fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let frac = f32::from(h & 0x3ff);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => {
            if frac == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// Position of a half pattern in value order (0x0400 = -65504 … 0xFBFF = +65504).
#[cfg(test)]
fn half_rank(bits: u16) -> u32 {
    if bits & 0x8000 == 0 { u32::from(bits) + 0x8000 } else { 0x7FFF - u32::from(bits & 0x7FFF) }
}

fn half_bits(rank: u32) -> u16 {
    if rank >= 0x8000 { (rank - 0x8000) as u16 } else { (0x7FFF - rank) as u16 | 0x8000 }
}

const RANK_LO: u32 = 0x0400;
const RANK_HI: u32 = 0xFBFF;

/// Look `v` up in a `halfDomain` table, interpolating linearly between the two half-float values
/// that bracket it. Non-finite input reads as 0; values beyond the half range clamp.
fn half_lookup(data: &[[f32; 3]], ch: usize, v: f32) -> f32 {
    let v = if v.is_finite() { v } else { 0.0 };
    let at = |rank: u32| data.get(usize::from(half_bits(rank))).map(|e| pick(*e, ch)).unwrap_or(0.0);
    let value = |rank: u32| half_to_f32(half_bits(rank));
    // Largest rank in range whose value is <= v.
    let (mut lo, mut hi) = (RANK_LO, RANK_HI);
    if v <= value(lo) {
        return at(lo);
    }
    if v >= value(hi) {
        return at(hi);
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if value(mid) <= v { lo = mid } else { hi = mid }
    }
    let (v0, v1) = (value(lo), value(hi));
    if v1 == v0 {
        return at(lo);
    }
    let t = (v - v0) / (v1 - v0);
    at(lo) + (at(hi) - at(lo)) * t
}

// ───────────────────────────── writing ─────────────────────────────

fn xml_escape(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c if c.is_control() && c != '\t' => " ".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn uniform(a: [f32; 3], b: [f32; 3]) -> Option<(f32, f32)> {
    (a[0] == a[1] && a[1] == a[2] && b[0] == b[1] && b[1] == b[2]).then_some((a[0], b[0]))
}

fn write_range(s: &mut String, id: &str, min: [f32; 3], max: [f32; 3]) -> Result<(), String> {
    if min == [0.0; 3] && max == [1.0; 3] {
        return Ok(());
    }
    let (lo, hi) = uniform(min, max).ok_or("CLF cannot express a different domain per channel")?;
    let _ = writeln!(s, "    <Range id=\"{id}\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"Clamp\">");
    let _ = writeln!(
        s,
        "        <minInValue>{lo}</minInValue>\n        <maxInValue>{hi}</maxInValue>\n        <minOutValue>0</minOutValue>\n        <maxOutValue>1</maxOutValue>"
    );
    let _ = writeln!(s, "    </Range>");
    Ok(())
}

impl Lut {
    /// Parse a CLF file into a [`Lut`] (see [`Clf::to_lut`]); chains that are not a plain LUT
    /// are sampled into a 33³ cube.
    pub fn parse_clf(text: &str) -> Result<Lut, String> {
        Clf::parse(text)?.to_lut(33)
    }

    /// Write the LUT as a CLF `ProcessList` (32-bit float, a `Range` node for a non-unit
    /// domain, `LUT1D` for the shaper, `LUT3D` with tetrahedral interpolation for the cube).
    pub fn to_clf(&self) -> Result<String, String> {
        if self.shaper.is_none() && self.cube.is_none() {
            return Err("empty LUT".into());
        }
        let mut s = String::new();
        let _ = writeln!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
        let _ = writeln!(s, "<ProcessList xmlns=\"{NAMESPACE}\" id=\"cfa4-lut\" name=\"{}\" compCLFversion=\"3.0\">", xml_escape(&self.title));
        if let Some(l) = &self.shaper {
            write_range(&mut s, "shaper-domain", l.domain_min, l.domain_max)?;
            let _ = writeln!(s, "    <LUT1D id=\"shaper\" inBitDepth=\"32f\" outBitDepth=\"32f\" interpolation=\"linear\">");
            let _ = writeln!(s, "        <Array dim=\"{} 3\">", l.data.len());
            for e in &l.data {
                let _ = writeln!(s, "            {} {} {}", e[0], e[1], e[2]);
            }
            let _ = writeln!(s, "        </Array>\n    </LUT1D>");
        }
        if let Some(c) = &self.cube {
            write_range(&mut s, "cube-domain", c.domain_min, c.domain_max)?;
            let n = c.size;
            let _ = writeln!(s, "    <LUT3D id=\"cube\" inBitDepth=\"32f\" outBitDepth=\"32f\" interpolation=\"tetrahedral\">");
            let _ = writeln!(s, "        <Array dim=\"{n} {n} {n} 3\">");
            for r in 0..n {
                for g in 0..n {
                    for b in 0..n {
                        let e = c.data.get(r + g * n + b * n * n).ok_or("cube data shorter than its size")?;
                        // no indent: a 65³ table must stay within the project's LUT size limit
                        let _ = writeln!(s, "{} {} {}", e[0], e[1], e[2]);
                    }
                }
            }
            let _ = writeln!(s, "        </Array>\n    </LUT3D>");
        }
        let _ = writeln!(s, "</ProcessList>");
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= eps)
    }

    fn wrap(body: &str) -> String {
        format!("<ProcessList id=\"t\" compCLFversion=\"3.0\">{body}</ProcessList>")
    }

    #[test]
    fn lut3d_blue_fastest_and_depth_scaling() {
        // 2x2x2 cube, 10-bit output; blue changes fastest, so entry 1 is (r0,g0,b1).
        let vals = (0..8).flat_map(|i| [i * 100, 0, 0]).map(|v| v.to_string()).collect::<Vec<_>>().join(" ");
        let xml = wrap(&format!("<LUT3D inBitDepth=\"32f\" outBitDepth=\"10i\" interpolation=\"tetrahedral\"><Array dim=\"2 2 2 3\">{vals}</Array></LUT3D>"));
        let clf = Clf::parse(&xml).unwrap();
        assert!(close(clf.apply([0.0, 0.0, 1.0]), [100.0 / 1023.0, 0.0, 0.0], 1e-6));
        assert!(close(clf.apply([0.0, 1.0, 0.0]), [200.0 / 1023.0, 0.0, 0.0], 1e-6));
        assert!(close(clf.apply([1.0, 0.0, 0.0]), [400.0 / 1023.0, 0.0, 0.0], 1e-6));
    }

    #[test]
    fn matrix_with_offset_and_range() {
        let xml = wrap(
            "<Matrix inBitDepth=\"32f\" outBitDepth=\"32f\"><Array dim=\"3 4 3\">2 0 0 0.1  0 1 0 0  0 0 0.5 0</Array></Matrix>\
             <Range inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"Clamp\"><minInValue>0</minInValue><maxInValue>1</maxInValue><minOutValue>0</minOutValue><maxOutValue>1</maxOutValue></Range>",
        );
        let clf = Clf::parse(&xml).unwrap();
        assert!(close(clf.apply([0.25, 0.5, 0.5]), [0.6, 0.5, 0.25], 1e-6));
        assert!(close(clf.apply([0.9, 0.5, 0.5]), [1.0, 0.5, 0.25], 1e-6), "clamped");
    }

    #[test]
    fn lut1d_half_domain_identity() {
        // Identity table: entry i holds the value of the half pattern i.
        let vals =
            (0..65536u32).map(|i| half_to_f32(i as u16)).map(|v| if v.is_finite() { v } else { 0.0 }).map(|v| v.to_string()).collect::<Vec<_>>().join(" ");
        let xml = wrap(&format!("<LUT1D inBitDepth=\"16f\" outBitDepth=\"16f\" halfDomain=\"true\"><Array dim=\"65536 1\">{vals}</Array></LUT1D>"));
        let clf = Clf::parse(&xml).unwrap();
        for v in [0.0f32, 0.18, 1.0, 4.5, -0.25, 1000.0] {
            let o = clf.apply([v, v, v]);
            assert!((o[0] - v).abs() <= v.abs() * 1e-3 + 1e-6, "{v} -> {}", o[0]);
        }
    }

    #[test]
    fn half_ordering_round_trips() {
        for bits in (0..=0xFFFFu32).map(|b| b as u16).filter(|b| (b & 0x7C00) != 0x7C00) {
            assert_eq!(half_bits(half_rank(bits)), bits);
        }
        assert!(half_to_f32(0x3C00) == 1.0 && half_to_f32(0xC000) == -2.0);
    }

    #[test]
    fn exponent_and_mon_curve_round_trip() {
        let fwd = wrap("<Exponent style=\"monCurveFwd\"><ExponentParams exponent=\"2.4\" offset=\"0.055\"/></Exponent>");
        let rev = wrap("<Exponent style=\"monCurveRev\"><ExponentParams exponent=\"2.4\" offset=\"0.055\"/></Exponent>");
        let (f, r) = (Clf::parse(&fwd).unwrap(), Clf::parse(&rev).unwrap());
        // sRGB decode of 0.5 is about 0.2140; 0.02 sits on the linear segment (1/12.92).
        assert!((f.apply([0.5; 3])[0] - 0.2140).abs() < 1e-3);
        assert!((f.apply([0.02; 3])[0] - 0.02 / 12.92).abs() < 1e-4);
        for v in [0.0f32, 0.01, 0.04, 0.3, 0.9, 1.0] {
            assert!((r.apply(f.apply([v; 3]))[0] - v).abs() < 1e-4, "{v}");
        }
        let basic = Clf::parse(&wrap("<Exponent style=\"basicFwd\"><ExponentParams exponent=\"2\"/></Exponent>")).unwrap();
        assert!(close(basic.apply([0.5, -0.5, 1.0]), [0.25, 0.0, 1.0], 1e-6));
    }

    #[test]
    fn log_styles_invert() {
        let to = wrap(
            "<Log style=\"cameraLinToLog\"><LogParams base=\"10\" logSideSlope=\"0.25\" logSideOffset=\"0.4\" linSideSlope=\"5\" linSideOffset=\"0.05\" linSideBreak=\"0.01\"/></Log>",
        );
        let from = wrap(
            "<Log style=\"cameraLogToLin\"><LogParams base=\"10\" logSideSlope=\"0.25\" logSideOffset=\"0.4\" linSideSlope=\"5\" linSideOffset=\"0.05\" linSideBreak=\"0.01\"/></Log>",
        );
        let (a, b) = (Clf::parse(&to).unwrap(), Clf::parse(&from).unwrap());
        for v in [-0.02f32, 0.0, 0.005, 0.01, 0.18, 1.0, 8.0] {
            assert!((b.apply(a.apply([v; 3]))[0] - v).abs() < 1e-3, "{v}");
        }
        // Continuous at the break.
        let below = a.apply([0.0099999; 3])[0];
        let above = a.apply([0.0100001; 3])[0];
        assert!((below - above).abs() < 1e-3);
        let l2 = Clf::parse(&wrap("<Log style=\"log2\"/>")).unwrap();
        assert!((l2.apply([8.0; 3])[0] - 3.0).abs() < 1e-5);
    }

    #[test]
    fn cdl_identity_and_inverse() {
        let fwd = wrap(
            "<ASC_CDL style=\"FwdNoClamp\"><SOPNode><Slope>1.2 1 0.9</Slope><Offset>0.01 0 -0.01</Offset><Power>1.1 1 0.9</Power></SOPNode><SatNode><Saturation>0.8</Saturation></SatNode></ASC_CDL>",
        );
        let rev = wrap(
            "<ASC_CDL style=\"RevNoClamp\"><SOPNode><Slope>1.2 1 0.9</Slope><Offset>0.01 0 -0.01</Offset><Power>1.1 1 0.9</Power></SOPNode><SatNode><Saturation>0.8</Saturation></SatNode></ASC_CDL>",
        );
        let (f, r) = (Clf::parse(&fwd).unwrap(), Clf::parse(&rev).unwrap());
        let src = [0.3, 0.5, 0.7];
        assert!(close(r.apply(f.apply(src)), src, 1e-4));
        let ident = Clf::parse(&wrap("<ASC_CDL style=\"Fwd\"/>")).unwrap();
        assert!(close(ident.apply(src), src, 1e-6));
    }

    #[test]
    fn cube_round_trips_through_clf() {
        let cube = Lut3d::from_fn(5, |c| [c[0] * 0.5 + 0.1, c[1] * c[1], 1.0 - c[2]]);
        let lut = Lut { title: "a & <b>".into(), shaper: Some(Lut1d::identity(9)), cube: Some(cube) };
        let text = lut.to_clf().unwrap();
        let back = Lut::parse_clf(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(back.cube.as_ref().map(|c| &c.data), lut.cube.as_ref().map(|c| &c.data));
        assert_eq!(back.shaper.as_ref().map(|s| &s.data), lut.shaper.as_ref().map(|s| &s.data));
        assert_eq!(back.title, "a & <b>");
    }

    #[test]
    fn non_unit_domain_becomes_a_range_node() {
        let mut cube = Lut3d::identity(3);
        cube.domain_min = [-0.5; 3];
        cube.domain_max = [2.0; 3];
        let lut = Lut::from_cube(cube);
        let clf = Clf::parse(&lut.to_clf().unwrap()).unwrap();
        for v in [[-0.5, 0.0, 2.0], [0.7, 0.2, 1.1], [-1.0, 5.0, 0.0]] {
            assert!(close(clf.apply(v), lut.apply(v), 1e-5), "{v:?}");
        }
        // A chain that is not a plain LUT is sampled.
        assert!(Lut::parse_clf(&lut.to_clf().unwrap()).unwrap().cube.is_some());
    }

    #[test]
    fn unsupported_and_hostile_input_is_an_error() {
        for xml in [
            "",
            "<nope/>",
            "<ProcessList/>",
            "<ProcessList><Gamma/></ProcessList>",
            "<ProcessList><LUT3D><Array dim=\"2 2 2 3\">1 2 3</Array></LUT3D></ProcessList>",
            "<ProcessList><LUT3D><Array dim=\"100000 100000 100000 3\">1</Array></LUT3D></ProcessList>",
            "<ProcessList><LUT1D inBitDepth=\"9i\"><Array dim=\"2 1\">0 1</Array></LUT1D></ProcessList>",
            "<ProcessList><LUT1D><IndexMap dim=\"2\">0 1</IndexMap><Array dim=\"2 1\">0 1</Array></LUT1D></ProcessList>",
            "<ProcessList><Exponent style=\"basicFwd\"><ExponentParams exponent=\"0\"/></Exponent></ProcessList>",
            "<ProcessList><Log style=\"linToLog\"><LogParams base=\"1\"/></Log></ProcessList>",
            "<ProcessList><Range><minInValue>1</minInValue><maxInValue>1</maxInValue><minOutValue>0</minOutValue><maxOutValue>1</maxOutValue></Range></ProcessList>",
            "<ProcessList><Matrix><Array dim=\"3 3 3\">1 0 0 0 1 0 0 0 nan</Array></Matrix></ProcessList>",
            "<!DOCTYPE x [<!ENTITY a \"b\">]><ProcessList/>",
        ] {
            assert!(Clf::parse(xml).is_err(), "{xml:?}");
        }
    }

    #[test]
    fn mutated_files_never_panic() {
        let lut = Lut { title: "t".into(), shaper: Some(Lut1d::identity(4)), cube: Some(Lut3d::from_fn(3, |c| c)) };
        let text = lut.to_clf().unwrap();
        let bytes = text.as_bytes();
        for cut in (0..bytes.len()).step_by(7) {
            let part = String::from_utf8_lossy(bytes.get(..cut).unwrap_or(&[])).into_owned();
            let _ = std::panic::catch_unwind(|| Clf::parse(&part)).expect("parse panicked");
        }
        for i in (0..bytes.len()).step_by(11) {
            let mut b = bytes.to_vec();
            if let Some(x) = b.get_mut(i) {
                *x ^= 0x5a;
            }
            let s = String::from_utf8_lossy(&b).into_owned();
            let _ = std::panic::catch_unwind(|| Clf::parse(&s)).expect("parse panicked");
        }
    }
}
