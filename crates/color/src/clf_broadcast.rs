//! SMPTE ST 2136-10 CLF broadcast profiles (`Live_Broadcast_LUT33`, `Live_Broadcast_LUT65`,
//! `Live_Broadcast_Advanced`): a validator and the real-time 10-bit evaluation path
//! (CFA4-SMPTE-GAP-002 SG-02).
//!
//! Written from the committee draft of 2026-03-31 (the rules, not its text; the draft is
//! copyrighted and not in this repository). Until the standard is published this is a check only:
//! [`check`] names every rule a file breaks and never panics on hostile input.
//!
//! What is checked: the ProcessList header (`id`, `Id`, `Description`, `inverseOf`), the `Info`
//! elements the profiles require, the exact node chain of the declared profile (order, bit
//! depths, LUT3D size and interpolation, the two `Range` nodes with their scaling values, no
//! half-domain tables), the decimal precision of the data and the language attributes. What is
//! not checked: that a symbol is in the ST 2123 labels register (the register is not here; only
//! the symbol's family prefix is), blue-fastest ordering and "Type III" contents of a LUT3D (they
//! cannot be told from the numbers), and the UUID being unique.

use crate::clf::{Clf, ClfOp, NAMESPACE};
use roxmltree::{Document, Node, ParsingOptions};

/// Namespace of the profile elements (`clfbp:`).
pub const PROFILE_NAMESPACE: &str = "http://www.smpte-ra.org/ns/2136-10/2026";
/// Largest file [`check`] reads (the 65-cube example files are about 10 MB).
pub const MAX_BYTES: usize = 64 << 20;

const NARROW_LOW: f64 = 64.0 / 1023.0;
const NARROW_HIGH: f64 = 940.0 / 1023.0;
const RANGE_TOLERANCE: f64 = 1e-7;

/// A broadcast profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    Lut33,
    Lut65,
    Advanced,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::Lut33, Profile::Lut65, Profile::Advanced];

    /// The profile name.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Lut33 => "Live_Broadcast_LUT33",
            Profile::Lut65 => "Live_Broadcast_LUT65",
            Profile::Advanced => "Live_Broadcast_Advanced",
        }
    }

    /// The URI the `Profile` element carries.
    pub fn uri(self) -> String {
        format!("{PROFILE_NAMESPACE}#{}", self.name())
    }

    /// The profile a `Profile` element value names.
    pub fn from_uri(uri: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| p.uri() == uri.trim())
    }
}

/// How serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The file does not conform.
    Error,
    /// The standard asks the processor to carry on and warn (a malformed UUID, an unknown symbol family).
    Warning,
}

/// One broken rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub message: String,
}

/// The result of [`check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The profile the `Profile` element names, if it names a known one.
    pub profile: Option<Profile>,
    pub findings: Vec<Finding>,
}

impl Report {
    /// No error (warnings allowed).
    pub fn conforms(&self) -> bool {
        self.profile.is_some() && !self.findings.iter().any(|f| f.severity == Severity::Error)
    }

    fn error(&mut self, m: impl Into<String>) {
        self.findings.push(Finding { severity: Severity::Error, message: m.into() });
    }

    fn warn(&mut self, m: impl Into<String>) {
        self.findings.push(Finding { severity: Severity::Warning, message: m.into() });
    }
}

fn local<'a>(n: Node<'a, 'a>) -> &'a str {
    n.tag_name().name()
}

fn elements<'a>(n: Node<'a, 'a>) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(|c| c.is_element())
}

fn text(n: Node<'_, '_>) -> String {
    n.text().unwrap_or("").trim().to_string()
}

fn is_uuid_urn(s: &str) -> bool {
    let Some(u) = s.strip_prefix("urn:uuid:") else { return false };
    let b = u.as_bytes();
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

/// Checks a CLF document against the broadcast profile it declares. `Err` only when the text is
/// not a readable XML ProcessList; every rule violation is a [`Finding`].
pub fn check(xml: &str) -> Result<Report, String> {
    check_inner(xml, None)
}

/// Checks a CLF document against `profile` whatever it declares (a missing or different
/// `Profile` element is still reported).
pub fn check_as(xml: &str, profile: Profile) -> Result<Report, String> {
    check_inner(xml, Some(profile))
}

fn check_inner(xml: &str, force: Option<Profile>) -> Result<Report, String> {
    if xml.len() > MAX_BYTES {
        return Err("CLF: file too large".into());
    }
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let opts = ParsingOptions { allow_dtd: false, nodes_limit: 4_000_000, ..ParsingOptions::default() };
    let doc = Document::parse_with_options(xml, opts).map_err(|e| format!("CLF: invalid XML: {e}"))?;
    let root = doc.root_element();
    if local(root) != "ProcessList" {
        return Err(format!("CLF: root element is {:?}, expected ProcessList", local(root)));
    }
    let mut r = Report { profile: None, findings: Vec::new() };
    if root.tag_name().namespace() != Some(NAMESPACE) {
        r.error(format!("ProcessList is not in the namespace {NAMESPACE}"));
    }
    header(root, &mut r);
    let declared = info(root, &mut r);
    r.profile = declared;
    let profile = force.or(declared);
    if let Some(p) = profile {
        chain(root, p, &mut r);
    }
    languages(root, &mut r);
    Ok(r)
}

// ---- header ------------------------------------------------------------------------------------

fn header(root: Node<'_, '_>, r: &mut Report) {
    match root.attribute("id") {
        None => r.error("ProcessList has no id attribute"),
        Some(id) if !is_uuid_urn(id) => r.warn(format!("ProcessList id {id:?} is not a urn:uuid UUID")),
        Some(_) => {}
    }
    let ids: Vec<Node<'_, '_>> = elements(root).filter(|c| local(*c) == "Id").collect();
    if ids.len() > 1 {
        r.error("ProcessList has more than one Id element");
    }
    if let (Some(id), Some(attr)) = (ids.first(), root.attribute("id"))
        && text(*id) != attr
    {
        r.error("the Id element differs from the id attribute");
    }
    if !elements(root).any(|c| local(c) == "Description") {
        r.error("ProcessList has no Description");
    }
    if let Some(inv) = root.attribute("inverseOf")
        && !is_uuid_urn(inv)
    {
        r.warn(format!("inverseOf {inv:?} is not a urn:uuid UUID"));
    }
    if elements(root).filter(|c| local(*c) == "Info").count() != 1 {
        r.error("ProcessList needs exactly one Info element");
    }
}

// ---- Info --------------------------------------------------------------------------------------

const CLIPPING: [&str; 4] = ["noClip", "sdiClip", "narrowClip", "ebur103Clip"];

fn info(root: Node<'_, '_>, r: &mut Report) -> Option<Profile> {
    let info = elements(root).find(|c| local(*c) == "Info")?;
    let mut profile = None;
    match elements(info).find(|c| local(*c) == "Profile") {
        None => r.error("Info has no Profile element"),
        Some(p) => match Profile::from_uri(&text(p)) {
            Some(known) => profile = Some(known),
            None => r.error(format!("Profile {:?} is not a broadcast profile URI", text(p))),
        },
    }
    for (name, family) in [("InputCharacteristics", "input"), ("OutputCharacteristics", "output")] {
        match elements(info).find(|c| local(*c) == name) {
            None => r.error(format!("Info has no {name}")),
            Some(c) => {
                if c.tag_name().namespace() != Some(PROFILE_NAMESPACE) {
                    r.error(format!("{name} is not in the profile namespace"));
                }
                signal(c, family, r);
            }
        }
    }
    match elements(info).find(|c| local(*c) == "OutputVideoSignalClipping") {
        None => r.error("Info has no OutputVideoSignalClipping"),
        Some(c) => {
            if !CLIPPING.contains(&text(c).as_str()) {
                r.error(format!("OutputVideoSignalClipping {:?} is not noClip, sdiClip, narrowClip or ebur103Clip", text(c)));
            }
        }
    }
    profile
}

fn signal(c: Node<'_, '_>, family: &str, r: &mut Report) {
    // the three elements of SignalCharacteristicsType, in this order
    let want = [("ColorPrimaries", "ColorPrimaries_"), ("TransferCharacteristic", "TransferCharacteristic_"), ("CodingEquations", "CodingEquations_")];
    let found: Vec<&str> = elements(c).map(local).collect();
    if found != ["ColorPrimaries", "TransferCharacteristic", "CodingEquations"] {
        r.error(format!("the {family} characteristics need ColorPrimaries, TransferCharacteristic and CodingEquations, in this order"));
    }
    for (name, prefix) in want {
        let Some(e) = elements(c).find(|x| local(*x) == name) else { continue };
        let value = text(e);
        if value.is_empty() {
            r.error(format!("{family} {name} is empty"));
        } else if !value.starts_with(prefix) {
            r.warn(format!("{family} {name} {value:?} does not look like a ST 2123 symbol ({prefix}...; the register is not checked)"));
        }
        if let Some(scope) = e.attribute("scope")
            && scope != "http://www.smpte-ra.org/reg/400/2012"
        {
            r.error(format!("{family} {name}: only the default scope is defined"));
        }
    }
}

// ---- the node chain ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Range,
    Lut1d,
    Lut3d,
    Matrix,
}

fn pattern(p: Profile) -> &'static [(Kind, bool)] {
    // (kind, mandatory)
    match p {
        Profile::Lut33 | Profile::Lut65 => &[(Kind::Range, true), (Kind::Lut1d, false), (Kind::Lut3d, true), (Kind::Lut1d, false), (Kind::Range, true)],
        Profile::Advanced => &[
            (Kind::Range, true),
            (Kind::Lut1d, false),
            (Kind::Matrix, false),
            (Kind::Lut1d, false),
            (Kind::Lut3d, true),
            (Kind::Lut1d, false),
            (Kind::Matrix, false),
            (Kind::Lut1d, false),
            (Kind::Range, true),
        ],
    }
}

fn kind_of(n: Node<'_, '_>) -> Option<Kind> {
    match local(n) {
        "Range" => Some(Kind::Range),
        "LUT1D" => Some(Kind::Lut1d),
        "LUT3D" => Some(Kind::Lut3d),
        "Matrix" => Some(Kind::Matrix),
        _ => None,
    }
}

fn chain(root: Node<'_, '_>, p: Profile, r: &mut Report) {
    let nodes: Vec<Node<'_, '_>> =
        elements(root).filter(|c| matches!(local(*c), "LUT1D" | "LUT3D" | "Matrix" | "Range" | "Exponent" | "Log" | "ASC_CDL")).collect();
    for n in &nodes {
        if kind_of(*n).is_none() {
            r.error(format!("{} nodes are not allowed in {}", local(*n), p.name()));
        }
    }
    let kinds: Vec<Kind> = nodes.iter().filter_map(|n| kind_of(*n)).collect();
    if kinds.len() == nodes.len() && !matches_pattern(&kinds, pattern(p)) {
        r.error(format!("the process nodes are not in the order of {}: {}", p.name(), describe(pattern(p))));
    }
    for (i, n) in nodes.iter().enumerate() {
        for a in ["inBitDepth", "outBitDepth"] {
            if n.attribute(a) != Some("32f") {
                r.error(format!("node {} ({}) needs {a}=\"32f\"", i + 1, local(*n)));
            }
        }
        match kind_of(*n) {
            Some(Kind::Range) => range_node(*n, i, i + 1 == nodes.len(), r),
            Some(Kind::Lut1d) => {
                for flag in ["halfDomain", "rawHalfs"] {
                    if n.attribute(flag) == Some("true") {
                        r.error(format!("LUT1D node {} uses {flag}, which the profiles forbid", i + 1));
                    }
                }
            }
            Some(Kind::Lut3d) => lut3d_node(*n, i, p, r),
            _ => {}
        }
        precision(*n, i, r);
    }
    if kinds.first() == Some(&Kind::Range) && kinds.last() == Some(&Kind::Range) && kinds.len() == 1 {
        r.error("the two Range nodes are the first and the last node, not one node");
    }
}

fn describe(p: &[(Kind, bool)]) -> String {
    p.iter().map(|(k, m)| format!("{:?}{}", k, if *m { "" } else { "?" })).collect::<Vec<_>>().join(", ")
}

/// Whether `kinds` is the pattern with its optional entries left out.
fn matches_pattern(kinds: &[Kind], pat: &[(Kind, bool)]) -> bool {
    fn go(kinds: &[Kind], pat: &[(Kind, bool)]) -> bool {
        match (kinds.split_first(), pat.split_first()) {
            (None, None) => true,
            (None, Some(((_, mandatory), rest))) => !mandatory && go(kinds, rest),
            (Some(_), None) => false,
            (Some((k, krest)), Some(((pk, mandatory), prest))) => (k == pk && go(krest, prest)) || (!mandatory && go(kinds, prest)),
        }
    }
    go(kinds, pat)
}

fn num(n: Node<'_, '_>, name: &str) -> Option<f64> {
    elements(n).find(|c| local(*c) == name).and_then(|c| text(c).parse::<f64>().ok())
}

fn range_node(n: Node<'_, '_>, index: usize, last: bool, r: &mut Report) {
    if n.attribute("style") != Some("noClamp") {
        r.error(format!("Range node {} needs style=\"noClamp\"", index + 1));
    }
    let first = index == 0;
    if !first && !last {
        return;
    }
    let want = if first { [0.0, 1.0, NARROW_LOW, NARROW_HIGH] } else { [NARROW_LOW, NARROW_HIGH, 0.0, 1.0] };
    let got = ["minInValue", "maxInValue", "minOutValue", "maxOutValue"].map(|k| num(n, k));
    for ((name, w), g) in ["minInValue", "maxInValue", "minOutValue", "maxOutValue"].into_iter().zip(want).zip(got) {
        match g {
            Some(v) if (v - w).abs() <= RANGE_TOLERANCE => {}
            _ => r.error(format!("the {} Range node needs {name} = {w:.17}", if first { "first" } else { "last" })),
        }
    }
}

fn lut3d_node(n: Node<'_, '_>, index: usize, p: Profile, r: &mut Report) {
    if n.attribute("interpolation") != Some("tetrahedral") {
        r.error(format!("LUT3D node {} needs interpolation=\"tetrahedral\"", index + 1));
    }
    let dim = elements(n).find(|c| local(*c) == "Array").and_then(|a| a.attribute("dim")).unwrap_or("");
    let dims: Vec<&str> = dim.split_whitespace().collect();
    let ok = |size: &str| dims == [size, size, size, "3"];
    let allowed = match p {
        Profile::Lut33 => ok("33"),
        Profile::Lut65 => ok("65"),
        Profile::Advanced => ok("33") || ok("65"),
    };
    if !allowed {
        let want = match p {
            Profile::Lut33 => "33 33 33 3",
            Profile::Lut65 => "65 65 65 3",
            Profile::Advanced => "33 33 33 3 or 65 65 65 3",
        };
        r.error(format!("LUT3D array dim is {dim:?}, {} needs {want}", p.name()));
    }
}

/// Every number with a decimal point has at least 6 decimals (exponent notation is accepted).
fn precision(n: Node<'_, '_>, index: usize, r: &mut Report) {
    let Some(array) = elements(n).find(|c| local(*c) == "Array") else { return };
    for tok in array.text().unwrap_or("").split_whitespace() {
        if tok.contains(['e', 'E']) {
            continue;
        }
        if let Some((_, frac)) = tok.split_once('.')
            && frac.len() < 6
        {
            r.error(format!("node {} stores {tok:?} with fewer than 6 decimal places", index + 1));
            return;
        }
    }
}

// ---- languages ---------------------------------------------------------------------------------

fn languages(root: Node<'_, '_>, r: &mut Report) {
    let info = elements(root).find(|c| local(*c) == "Info");
    for (name, scope) in [("Description", Some(root)), ("InputDescriptor", Some(root)), ("OutputDescriptor", Some(root)), ("Keywords", info)] {
        let Some(scope) = scope else { continue };
        let all: Vec<Node<'_, '_>> = elements(scope).filter(|c| local(*c) == name).collect();
        if all.len() > 1 {
            for e in &all {
                if e.attribute("language").is_none_or(|l| l.trim().is_empty()) {
                    r.error(format!("{name}: with several instances each needs a language attribute"));
                    break;
                }
            }
        }
    }
}

// ---- the 10-bit real-time path -----------------------------------------------------------------

/// The video range of a signal at the CLF processor's interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoRange {
    /// 64..940 at 10 bits; the processor ignores the Range node at that end.
    Narrow,
    /// 0..1023; the Range node at that end applies.
    Full,
}

/// `OutputVideoSignalClipping`: the 10-bit low and high clip code values.
pub fn clip_10bit(symbol: &str) -> Option<(u16, u16)> {
    Some(match symbol {
        "noClip" => (0, 1023),
        "sdiClip" => (4, 1019),
        "narrowClip" => (64, 940),
        "ebur103Clip" => (20, 984),
        _ => return None,
    })
}

/// Runs a broadcast-profile chain the way the real-time hardware does for 10-bit R'G'B' code
/// values: codes are normalised by 1023, the first Range node is skipped for a narrow-range input
/// and the last one for a narrow-range output, and the result is rounded to 10 bits and clipped to
/// `clip` (low, high). `None` when the chain does not start and end with a Range node.
pub fn process_10bit(clf: &Clf, rgb: [u16; 3], input: VideoRange, output: VideoRange, clip: (u16, u16)) -> Option<[u16; 3]> {
    let n = clf.nodes.len();
    let is_range = |i: usize| clf.nodes.get(i).is_some_and(|x| matches!(x.op, ClfOp::Range { .. }));
    if n < 2 || !is_range(0) || !is_range(n - 1) {
        return None;
    }
    let skip_first = input == VideoRange::Narrow;
    let skip_last = output == VideoRange::Narrow;
    let mut c = rgb.map(|v| f32::from(v.min(1023)) / 1023.0);
    for (i, node) in clf.nodes.iter().enumerate() {
        if (i == 0 && skip_first) || (i == n - 1 && skip_last) {
            continue;
        }
        c = node.op.apply(c);
    }
    let (lo, hi) = (clip.0.min(1023), clip.1.min(1023));
    Some(c.map(|v| {
        let code = (f64::from(v) * 1023.0).round();
        let code = if code.is_finite() { code.clamp(0.0, 1023.0) as u16 } else { 0 };
        code.clamp(lo.min(hi), hi)
    }))
}
