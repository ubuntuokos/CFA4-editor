//! SMPTE-TT (SMPTE ST 2052-1): the SMPTE profile of TTML, written from the public standard.
//!
//! SMPTE-TT is TTML plus a small vocabulary in the `smpte:` namespace:
//!
//! - `smpte:image`: a pre-rendered PNG, Base64 in the document, referenced from a `div` by the
//!   `smpte:backgroundImage="#id"` attribute (image captions, for example converted DVB subtitles);
//! - `smpte:data`: a tunnelled binary payload (for example the original CEA-608 data), with a
//!   `datatype` and `encoding="Base64"`;
//! - `smpte:information`: how the document was produced (`origin`, `threshold`, `mode`).
//!
//! The text cues are plain TTML, so [`crate::ttml::parse`] reads them from a SMPTE-TT file
//! unchanged. This module adds what TTML does not know: [`read`] returns the SMPTE additions of a
//! document ([`SmpteTt`]), [`write`] writes a document with them under the SMPTE-TT profile
//! designator. The RP 2052-10 CEA-608 mapping that fills `smpte:data` is a separate step.
//!
//! Untrusted input: images and data blocks are bounded in size and number, Base64 is checked, and
//! an unusable element is skipped with a warning; reading never panics.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cfa4_time::{FrameRate, Tick};

use crate::ttml::{self, Flavor};
use crate::{Document, Error, Result};

/// The `smpte:` namespace of the 2013 edition of ST 2052-1.
pub const NS_SMPTE: &str = "http://www.smpte-ra.org/schemas/2052-1/2013/smpte-tt";
/// The namespace of the 2010 edition; accepted on reading.
const NS_SMPTE_2010: &str = "http://www.smpte-ra.org/schemas/2052-1/2010/smpte-tt";
/// The profile designator of a conforming SMPTE-TT document (ST 2052-1 §5.8).
pub const PROFILE_SMPTE_TT_FULL: &str = "http://www.smpte-ra.org/schemas/2052-1/2013/profiles/smpte-tt-full";

const IMSC1_TEXT_PROFILE: &str = "http://www.w3.org/ns/ttml/profile/imsc1/text";
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Largest decoded image or data block accepted (a 4K caption bitmap is well below this).
pub const MAX_BLOCK_BYTES: usize = 8 * 1024 * 1024;
/// Most images plus data blocks in one document.
pub const MAX_BLOCKS: usize = 4096;

/// A pre-rendered PNG image (`smpte:image`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmpteImage {
    /// The `xml:id` a `smpte:backgroundImage="#id"` refers to.
    pub id: String,
    /// The PNG file.
    pub png: Vec<u8>,
}

/// A tunnelled binary payload (`smpte:data`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmpteData {
    pub id: Option<String>,
    /// The format of the payload; `x-` marks a private one.
    pub datatype: String,
    pub bytes: Vec<u8>,
}

/// `smpte:information@mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConversionMode {
    /// The document is a faithful copy of the source (the default).
    #[default]
    Preserved,
    /// The document was changed to use SMPTE-TT features.
    Enhanced,
}

/// The namespace of the `m608:` attributes (RP 2052-10 §5.2); it is also the `origin` URI of a
/// document converted from CEA-608 and the `datatype` of its tunnelled data.
pub const NS_M608: &str = "http://www.smpte-ra.org/schemas/2052-1/2013/smpte-tt#cea608";
/// The `smpte:data@datatype` (and `smpte:information@origin`) of CEA-608 data (RP 2052-10 §5.10).
pub const DATATYPE_CEA608: &str = NS_M608;

/// The CEA-608 caption channel a document was converted from (`m608:channel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cea608Channel {
    Cc1,
    Cc2,
    Cc3,
    Cc4,
}

impl Cea608Channel {
    fn name(self) -> &'static str {
        match self {
            Self::Cc1 => "CC1",
            Self::Cc2 => "CC2",
            Self::Cc3 => "CC3",
            Self::Cc4 => "CC4",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "CC1" => Some(Self::Cc1),
            "CC2" => Some(Self::Cc2),
            "CC3" => Some(Self::Cc3),
            "CC4" => Some(Self::Cc4),
            _ => None,
        }
    }
}

/// The `m608:` attributes of `smpte:information` (RP 2052-10 §5.3). Every field is the text of the
/// attribute; the XDS values keep the form the recommended practice gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cea608Info {
    /// `m608:channel` (default CC1 when absent).
    pub channel: Option<Cea608Channel>,
    /// `m608:fieldStart`: the field (1 or 2) of the first byte pair of tunnelled data; required
    /// when the document tunnels CEA-608 data.
    pub field_start: Option<u8>,
    /// `m608:programName`: ASCII text of the XDS program name.
    pub program_name: Option<String>,
    /// `m608:programType`: space-separated 2-character hex codes.
    pub program_type: Option<String>,
    /// `m608:contentAdvisory`: 4 hex characters.
    pub content_advisory: Option<String>,
    /// `m608:captionService`: 1 to 7 of `F1C1CC F1C1TX F1C2CC F1C2TX F2C1CC F2C1TX F2C2CC F2C2TX`.
    pub caption_service: Option<String>,
    /// `m608:copyAndRedistributionControl`: 4 hex characters.
    pub copy_and_redistribution_control: Option<String>,
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_caption_service(s: &str) -> bool {
    const FIELDS: [&str; 8] = ["F1C1CC", "F1C1TX", "F1C2CC", "F1C2TX", "F2C1CC", "F2C1TX", "F2C2CC", "F2C2TX"];
    let n = s.split_whitespace().count();
    (1..=7).contains(&n) && s.split_whitespace().all(|t| FIELDS.contains(&t))
}

impl Cea608Info {
    /// Checks the attribute values against RP 2052-10 §5.3.
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.field_start.is_some_and(|f| !(1..=2).contains(&f)) {
            return Err("m608:fieldStart must be 1 or 2".into());
        }
        if let Some(n) = &self.program_name
            && !(n.is_ascii() && n.bytes().all(|b| (0x20..0x7F).contains(&b)))
        {
            return Err("m608:programName must be printable ASCII".into());
        }
        if let Some(t) = &self.program_type
            && !(t.split_whitespace().count() > 0 && t.split_whitespace().all(|c| is_hex(c, 2)))
        {
            return Err("m608:programType must be 2-character hex codes".into());
        }
        for (name, v) in [("contentAdvisory", &self.content_advisory), ("copyAndRedistributionControl", &self.copy_and_redistribution_control)] {
            if v.as_deref().is_some_and(|v| !is_hex(v, 4)) {
                return Err(format!("m608:{name} must be 4 hex characters"));
            }
        }
        if self.caption_service.as_deref().is_some_and(|c| !valid_caption_service(c)) {
            return Err("m608:captionService must be 1 to 7 field values (F1C1CC, F1C1TX, …)".into());
        }
        Ok(())
    }
}

/// Builds the `smpte:data` block that tunnels CEA-608 byte pairs (RP 2052-10 §5.10): the pairs in
/// order (field 1, field 2, field 1, …, starting at the field named by `m608:fieldStart`). The bytes
/// are kept as given (with their parity bits).
pub fn cea608_tunnel(pairs: &[[u8; 2]]) -> SmpteData {
    SmpteData { id: None, datatype: DATATYPE_CEA608.to_string(), bytes: pairs.iter().flatten().copied().collect() }
}

/// The byte pairs of a CEA-608 tunnel block; `None` when the block is not CEA-608 data or has an
/// odd length.
pub fn cea608_pairs(data: &SmpteData) -> Option<Vec<[u8; 2]>> {
    if data.datatype != DATATYPE_CEA608 || !data.bytes.len().is_multiple_of(2) {
        return None;
    }
    Some(data.bytes.chunks_exact(2).map(|c| [c[0], c[1]]).collect())
}

/// The caption cues carried by the CEA-608 tunnel blocks of `ext` (RP 2052-10 §5.4 to §5.9): the
/// byte pairs alternate between field 1 and field 2, starting at `m608:fieldStart`, one pair of each
/// field per frame; the pairs of the field of `m608:channel` (CC1/CC2: field 1, CC3/CC4: field 2;
/// CC1/CC3: data channel 1, CC2/CC4: data channel 2) are decoded to cues at `rate`. Without an
/// `m608:channel` the document is read as CC1. Returns no cues when there is no tunnel block.
pub fn cea608_cues(ext: &SmpteTt, rate: FrameRate) -> Vec<crate::Cue> {
    let info = ext.information.as_ref().and_then(|i| i.cea608.as_ref());
    let channel = info.and_then(|c| c.channel).unwrap_or(Cea608Channel::Cc1);
    let first_field = info.and_then(|c| c.field_start).filter(|f| (1..=2).contains(f)).unwrap_or(1);
    let (field, second_channel) = match channel {
        Cea608Channel::Cc1 => (1, false),
        Cea608Channel::Cc2 => (1, true),
        Cea608Channel::Cc3 => (2, false),
        Cea608Channel::Cc4 => (2, true),
    };
    let mut frame = 0_i64;
    let mut pairs = Vec::new();
    for block in &ext.data {
        let Some(block_pairs) = cea608_pairs(block) else { continue };
        for (i, pair) in block_pairs.iter().enumerate() {
            // Even positions are `first_field`, odd ones the other field; two pairs per frame.
            let pair_field = if i % 2 == 0 { first_field } else { 3 - first_field };
            let pair_frame = frame + (i / 2) as i64;
            if pair_field == field {
                pairs.push((pair_frame, pair[0], pair[1]));
            }
        }
        frame = frame.saturating_add(block_pairs.len().div_ceil(2) as i64);
    }
    crate::scc::decode_channel(pairs, rate, second_channel)
}

/// `smpte:information`: details of the conversion that produced the document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmpteInformation {
    /// The source format URI; `None` is the standard's `NONE` (authored, not converted).
    pub origin: Option<String>,
    /// The suppression threshold in seconds, as the decimal text of the file (a metadata value,
    /// not edit time).
    pub threshold: Option<String>,
    pub mode: ConversionMode,
    /// The `m608:` attributes of a document converted from CEA-608 (RP 2052-10). Present, the
    /// `origin` is the CEA-608 URI.
    pub cea608: Option<Cea608Info>,
}

/// An image caption: a `div` that shows image `image` between `start` and `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmpteImageCue {
    /// The `xml:id` of the [`SmpteImage`] shown.
    pub image: String,
    /// `None` when the div has no timing (it is shown for the whole document).
    pub start: Option<Tick>,
    pub end: Option<Tick>,
    /// The text of the (hidden) paragraph inside, usually the caption's words or a description.
    pub alt: String,
}

/// The SMPTE additions of a SMPTE-TT document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmpteTt {
    pub information: Option<SmpteInformation>,
    pub images: Vec<SmpteImage>,
    pub data: Vec<SmpteData>,
    pub image_cues: Vec<SmpteImageCue>,
    /// Non-fatal problems found while reading (skipped elements).
    pub warnings: Vec<String>,
}

fn is_smpte_ns(ns: Option<&str>) -> bool {
    matches!(ns, Some(NS_SMPTE | NS_SMPTE_2010))
}

fn smpte_attr<'a>(n: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name && is_smpte_ns(a.namespace())).map(|a| a.value())
}

fn plain_attr<'a>(n: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name().eq_ignore_ascii_case(name) && (a.namespace().is_none() || is_smpte_ns(a.namespace()))).map(|a| a.value())
}

fn xml_id<'a>(n: roxmltree::Node<'a, '_>) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == "id" && a.namespace() == Some("http://www.w3.org/XML/1998/namespace")).map(|a| a.value())
}

/// Whether `text` is a SMPTE-TT document: a TTML `tt` that declares the SMPTE-TT profile or uses
/// the `smpte:` namespace.
pub fn is_smpte_tt(text: &str) -> bool {
    if ttml::check_xml_depth(text).is_err() {
        return false;
    }
    let Ok(xml) = roxmltree::Document::parse(text) else { return false };
    let root = xml.root_element();
    if root.tag_name().name() != "tt" {
        return false;
    }
    root.attributes().any(|a| a.name() == "profile" && a.value().trim() == PROFILE_SMPTE_TT_FULL)
        || root.descendants().any(|n| (n.is_element() && is_smpte_ns(n.tag_name().namespace())) || n.attributes().any(|a| is_smpte_ns(a.namespace())))
}

/// Decodes the Base64 text of an element (whitespace between the groups is allowed).
fn decode_block(text: &str) -> std::result::Result<Vec<u8>, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // 4 characters carry at most 3 bytes: refuse before allocating the result.
    if compact.len() / 4 * 3 > MAX_BLOCK_BYTES + 3 {
        return Err(format!("block larger than {MAX_BLOCK_BYTES} bytes"));
    }
    let bytes = STANDARD.decode(compact.as_bytes()).map_err(|e| format!("invalid Base64: {e}"))?;
    if bytes.len() > MAX_BLOCK_BYTES {
        return Err(format!("block larger than {MAX_BLOCK_BYTES} bytes"));
    }
    Ok(bytes)
}

fn element_text(n: roxmltree::Node<'_, '_>) -> String {
    n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect()
}

/// Reads the SMPTE additions of a SMPTE-TT (or any TTML) document. A document without any yields
/// an empty [`SmpteTt`].
pub fn read(text: &str) -> Result<SmpteTt> {
    ttml::check_xml_depth(text)?;
    let xml = roxmltree::Document::parse(text).map_err(|_| Error::NotFormat("TTML"))?;
    let root = xml.root_element();
    if root.tag_name().name() != "tt" {
        return Err(Error::NotFormat("TTML"));
    }
    let tm = ttml::timing(root)?;
    let mut out = SmpteTt::default();
    let mut blocks = 0usize;
    for n in root.descendants().filter(|n| n.is_element() && is_smpte_ns(n.tag_name().namespace())) {
        match n.tag_name().name() {
            "image" | "data" if blocks >= MAX_BLOCKS => {
                out.warnings.push(format!("more than {MAX_BLOCKS} smpte image/data blocks; the rest is skipped"));
                break;
            }
            "image" => {
                blocks += 1;
                let Some(id) = xml_id(n).filter(|i| !i.is_empty()) else {
                    out.warnings.push("smpte:image without xml:id skipped".into());
                    continue;
                };
                if plain_attr(n, "imageType").is_some_and(|t| !t.trim().eq_ignore_ascii_case("PNG")) {
                    out.warnings.push(format!("smpte:image \"{id}\": only PNG is defined; skipped"));
                    continue;
                }
                if plain_attr(n, "encoding").is_some_and(|e| !e.trim().eq_ignore_ascii_case("Base64")) {
                    out.warnings.push(format!("smpte:image \"{id}\": only Base64 encoding is defined; skipped"));
                    continue;
                }
                if out.images.iter().any(|i| i.id == id) {
                    out.warnings.push(format!("duplicate smpte:image id \"{id}\" skipped"));
                    continue;
                }
                match decode_block(&element_text(n)) {
                    Ok(png) if png.starts_with(&PNG_SIGNATURE) => out.images.push(SmpteImage { id: id.to_string(), png }),
                    Ok(_) => out.warnings.push(format!("smpte:image \"{id}\" is not a PNG file; skipped")),
                    Err(e) => out.warnings.push(format!("smpte:image \"{id}\": {e}; skipped")),
                }
            }
            "data" => {
                blocks += 1;
                let datatype = plain_attr(n, "datatype").unwrap_or("").trim().to_string();
                if datatype.is_empty() {
                    out.warnings.push("smpte:data without datatype skipped".into());
                    continue;
                }
                if plain_attr(n, "encoding").is_some_and(|e| !e.trim().eq_ignore_ascii_case("Base64")) {
                    out.warnings.push(format!("smpte:data \"{datatype}\": only Base64 encoding is defined; skipped"));
                    continue;
                }
                match decode_block(&element_text(n)) {
                    Ok(bytes) => out.data.push(SmpteData { id: xml_id(n).map(str::to_string), datatype, bytes }),
                    Err(e) => out.warnings.push(format!("smpte:data \"{datatype}\": {e}; skipped")),
                }
            }
            "information" => {
                if out.information.is_some() {
                    out.warnings.push("more than one smpte:information; the first is used".into());
                    continue;
                }
                let origin =
                    smpte_attr(n, "origin").or_else(|| plain_attr(n, "origin")).map(str::trim).filter(|o| !o.is_empty() && *o != "NONE").map(str::to_string);
                let threshold = plain_attr(n, "threshold").map(str::trim).filter(|t| is_decimal(t)).map(str::to_string);
                let mode = match plain_attr(n, "mode").map(str::trim) {
                    Some(m) if m.eq_ignore_ascii_case("Enhanced") => ConversionMode::Enhanced,
                    _ => ConversionMode::Preserved,
                };
                let m = |name: &str| n.attributes().find(|a| a.name() == name && a.namespace() == Some(NS_M608)).map(|a| a.value().trim().to_string());
                let cea608 = if n.attributes().any(|a| a.namespace() == Some(NS_M608)) {
                    let info = Cea608Info {
                        channel: m("channel").and_then(|c| Cea608Channel::parse(&c)),
                        field_start: m("fieldStart").and_then(|f| f.parse().ok()),
                        program_name: m("programName").filter(|v| v != "none"),
                        program_type: m("programType").filter(|v| v != "none"),
                        content_advisory: m("contentAdvisory").filter(|v| v != "none"),
                        caption_service: m("captionService"),
                        copy_and_redistribution_control: m("copyAndRedistributionControl"),
                    };
                    match info.validate() {
                        Ok(()) => Some(info),
                        Err(e) => {
                            out.warnings.push(format!("smpte:information: {e}; the m608 attributes are skipped"));
                            None
                        }
                    }
                } else {
                    None
                };
                out.information = Some(SmpteInformation { origin, threshold, mode, cea608 });
            }
            _ => {}
        }
    }
    for div in root.descendants().filter(|n| n.is_element() && n.tag_name().name() == "div") {
        let Some(target) = smpte_attr(div, "backgroundImage") else { continue };
        let Some(image) = target.trim().strip_prefix('#').filter(|i| !i.is_empty()) else {
            out.warnings.push(format!("smpte:backgroundImage \"{target}\" is not a #fragment of this document; skipped"));
            continue;
        };
        if !out.images.iter().any(|i| i.id == image) {
            out.warnings.push(format!("smpte:backgroundImage refers to missing image \"{image}\""));
        }
        let (start, end) = div_times(div, tm);
        let alt = div.descendants().filter(|n| n.is_element() && n.tag_name().name() == "p").map(|p| element_text_deep(p)).collect::<Vec<_>>().join("\n");
        out.image_cues.push(SmpteImageCue { image: image.to_string(), start, end, alt });
    }
    Ok(out)
}

fn element_text_deep(n: roxmltree::Node<'_, '_>) -> String {
    n.descendants().filter(|c| c.is_text()).filter_map(|c| c.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_decimal(s: &str) -> bool {
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    !int.is_empty() && int.bytes().all(|b| b.is_ascii_digit()) && frac.bytes().all(|b| b.is_ascii_digit()) && int.len() + frac.len() <= 18
}

/// Begin and end of a div, offset by the begins of the containers around it.
fn div_times(div: roxmltree::Node<'_, '_>, tm: ttml::Timing) -> (Option<Tick>, Option<Tick>) {
    let mut base = Tick::ZERO;
    for a in div.ancestors().skip(1).filter(|a| a.is_element()) {
        if let Some(b) = ttml::attr(a, "begin").and_then(|v| ttml::parse_time(v, tm)) {
            base += b;
        }
    }
    let begin = ttml::attr(div, "begin").and_then(|v| ttml::parse_time(v, tm)).map(|b| base + b);
    let dur_end = ttml::attr(div, "dur").and_then(|v| ttml::parse_time(v, tm)).map(|d| begin.unwrap_or(base) + d);
    let end = ttml::attr(div, "end").and_then(|v| ttml::parse_time(v, tm)).map(|e| base + e);
    let end = match (end, dur_end) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    (begin, end)
}

fn bad(msg: String) -> Error {
    Error::Syntax { line: 0, msg }
}

/// Writes `doc` and the SMPTE additions `ext` as a SMPTE-TT document (the text cues as in the
/// IMSC1 writer, under the SMPTE-TT profile designator and the `smpte:` namespace).
///
/// Fails when an image is not a PNG, an id is not a valid `xml:id`, or an image caption refers to
/// an image that is not in `ext.images`.
pub fn write(doc: &Document, rate: Option<FrameRate>, lang: &str, ext: &SmpteTt) -> Result<String> {
    if ext.images.len() + ext.data.len() > MAX_BLOCKS {
        return Err(bad(format!("more than {MAX_BLOCKS} smpte image/data blocks")));
    }
    let mut seen: Vec<&str> = Vec::new();
    for i in &ext.images {
        if !ttml::is_ncname(&i.id) {
            return Err(bad(format!("smpte:image id \"{}\" is not a valid xml:id", i.id)));
        }
        if seen.contains(&i.id.as_str()) {
            return Err(bad(format!("duplicate smpte:image id \"{}\"", i.id)));
        }
        seen.push(&i.id);
        if !i.png.starts_with(&PNG_SIGNATURE) {
            return Err(bad(format!("smpte:image \"{}\" is not a PNG file", i.id)));
        }
        if i.png.len() > MAX_BLOCK_BYTES {
            return Err(bad(format!("smpte:image \"{}\" is larger than {MAX_BLOCK_BYTES} bytes", i.id)));
        }
    }
    for d in &ext.data {
        if d.datatype.trim().is_empty() {
            return Err(bad("smpte:data without datatype".into()));
        }
        if d.id.as_deref().is_some_and(|id| !ttml::is_ncname(id)) {
            return Err(bad("smpte:data id is not a valid xml:id".into()));
        }
        if d.bytes.len() > MAX_BLOCK_BYTES {
            return Err(bad(format!("smpte:data \"{}\" is larger than {MAX_BLOCK_BYTES} bytes", d.datatype)));
        }
    }
    for c in &ext.image_cues {
        if !seen.contains(&c.image.as_str()) {
            return Err(bad(format!("image caption refers to missing image \"{}\"", c.image)));
        }
    }
    if let Some(t) = ext.information.as_ref().and_then(|i| i.threshold.as_deref())
        && !is_decimal(t)
    {
        return Err(bad(format!("smpte:information threshold \"{t}\" is not a decimal number")));
    }

    let tunnels = ext.data.iter().filter(|d| d.datatype == DATATYPE_CEA608).count();
    if tunnels > 0 || ext.information.as_ref().is_some_and(|i| i.cea608.is_some()) {
        let info = ext.information.as_ref().and_then(|i| i.cea608.as_ref());
        let Some(info) = info else {
            return Err(bad("CEA-608 data needs smpte:information with m608:fieldStart".into()));
        };
        info.validate().map_err(bad)?;
        if tunnels > 0 && info.field_start.is_none() {
            return Err(bad("tunnelled CEA-608 data needs m608:fieldStart".into()));
        }
        if ext.information.as_ref().and_then(|i| i.origin.as_deref()).is_some_and(|o| o != NS_M608) {
            return Err(bad("the origin of a CEA-608 conversion must be the CEA-608 URI".into()));
        }
        if ext.data.iter().any(|d| d.datatype == DATATYPE_CEA608 && !d.bytes.len().is_multiple_of(2)) {
            return Err(bad("CEA-608 data must be whole byte pairs".into()));
        }
    }

    let base = ttml::write(doc, Flavor::Imsc1, rate, lang);
    let mut metadata = String::new();
    if let Some(info) = &ext.information {
        metadata.push_str("      <smpte:information");
        let origin = if info.cea608.is_some() { NS_M608 } else { info.origin.as_deref().unwrap_or("NONE") };
        metadata.push_str(&format!(" origin=\"{}\"", ttml::esc(origin)));
        if let Some(t) = &info.threshold {
            metadata.push_str(&format!(" threshold=\"{t}\""));
        }
        metadata.push_str(&format!(" mode=\"{}\"", if info.mode == ConversionMode::Enhanced { "Enhanced" } else { "Preserved" }));
        if let Some(c) = &info.cea608 {
            let mut attr = |name: &str, v: Option<String>| {
                if let Some(v) = v {
                    metadata.push_str(&format!(" m608:{name}=\"{}\"", ttml::esc(&v)));
                }
            };
            attr("channel", c.channel.map(|c| c.name().to_string()));
            attr("fieldStart", c.field_start.map(|f| f.to_string()));
            attr("programName", c.program_name.clone());
            attr("programType", c.program_type.clone());
            attr("contentAdvisory", c.content_advisory.clone());
            attr("captionService", c.caption_service.clone());
            attr("copyAndRedistributionControl", c.copy_and_redistribution_control.clone());
        }
        metadata.push_str("/>\n");
    }
    for i in &ext.images {
        metadata.push_str(&format!("      <smpte:image xml:id=\"{}\" imageType=\"PNG\" encoding=\"Base64\">{}</smpte:image>\n", i.id, STANDARD.encode(&i.png)));
    }
    for d in &ext.data {
        let id = d.id.as_deref().map(|id| format!(" xml:id=\"{id}\"")).unwrap_or_default();
        metadata.push_str(&format!(
            "      <smpte:data{id} encoding=\"Base64\" datatype=\"{}\">{}</smpte:data>\n",
            ttml::esc(d.datatype.trim()),
            STANDARD.encode(&d.bytes)
        ));
    }
    let mut divs = String::new();
    for c in &ext.image_cues {
        let times = match (c.start, c.end) {
            (Some(s), Some(e)) => format!(" begin=\"{}\" end=\"{}\"", ttml::time_expr(s, rate), ttml::time_expr(e, rate)),
            (Some(s), None) => format!(" begin=\"{}\"", ttml::time_expr(s, rate)),
            (None, Some(e)) => format!(" end=\"{}\"", ttml::time_expr(e, rate)),
            (None, None) => String::new(),
        };
        divs.push_str(&format!(
            "    <div smpte:backgroundImage=\"#{}\"{times}>\n      <p tts:display=\"none\">{}</p>\n    </div>\n",
            c.image,
            ttml::esc(&c.alt)
        ));
    }

    let m608 = if ext.information.as_ref().is_some_and(|i| i.cea608.is_some()) { format!(" xmlns:m608=\"{NS_M608}\"") } else { String::new() };
    let mut o = base.replacen("<tt xmlns=", &format!("<tt xmlns:smpte=\"{NS_SMPTE}\"{m608} xmlns="), 1).replacen(IMSC1_TEXT_PROFILE, PROFILE_SMPTE_TT_FULL, 1);
    if !metadata.is_empty() {
        o = o.replacen("  <head>\n", &format!("  <head>\n    <metadata>\n{metadata}    </metadata>\n"), 1);
    }
    if !divs.is_empty() {
        o = o.replacen("  </body>\n", &format!("{divs}  </body>\n"), 1);
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cue;
    use crate::Format;

    fn tick(s: i64) -> Tick {
        Tick::from_units(s, 1)
    }

    fn png() -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend_from_slice(b"\0\0\0\rIHDR-test-body");
        v
    }

    fn doc() -> Document {
        Document { cues: vec![Cue { start: tick(1), end: tick(3), text: "Hello".into(), ..Cue::default() }], ..Document::default() }
    }

    #[test]
    fn round_trip_images_data_information_and_image_cues() {
        let ext = SmpteTt {
            information: Some(SmpteInformation {
                origin: Some("http://example.org/dvb".into()),
                threshold: Some("0.05".into()),
                mode: ConversionMode::Enhanced,
                cea608: None,
            }),
            images: vec![SmpteImage { id: "logo".into(), png: png() }],
            data: vec![SmpteData { id: Some("d1".into()), datatype: "x-private".into(), bytes: vec![0, 1, 2, 254, 255] }],
            image_cues: vec![SmpteImageCue { image: "logo".into(), start: Some(tick(4)), end: Some(tick(6)), alt: "A logo".into() }],
            warnings: vec![],
        };
        let text = write(&doc(), None, "en", &ext).expect("write");
        assert!(text.contains(PROFILE_SMPTE_TT_FULL));
        assert!(is_smpte_tt(&text));
        let back = read(&text).expect("read");
        assert_eq!(back, ext);
        // the text cue is still plain TTML
        let cues = ttml::parse(&text).expect("ttml");
        assert!(cues.cues.iter().any(|c| c.text == "Hello" && c.start == tick(1) && c.end == tick(3)));
    }

    #[test]
    fn plain_ttml_has_no_smpte_additions() {
        let text = ttml::write(&doc(), Flavor::Imsc1, None, "en");
        assert!(!is_smpte_tt(&text));
        assert_eq!(read(&text).expect("read"), SmpteTt::default());
    }

    #[test]
    fn frame_timed_image_caption_round_trips() {
        let rate = FrameRate::new(25, 1);
        let ext = SmpteTt {
            images: vec![SmpteImage { id: "i".into(), png: png() }],
            image_cues: vec![SmpteImageCue { image: "i".into(), start: Some(tick(2)), end: Some(tick(5)), alt: String::new() }],
            ..SmpteTt::default()
        };
        let text = write(&doc(), Some(rate), "en", &ext).expect("write");
        assert!(text.contains("begin=\"50f\""));
        assert_eq!(read(&text).expect("read").image_cues, ext.image_cues);
    }

    #[test]
    fn reads_the_2010_namespace_and_whitespace_wrapped_base64() {
        let b64 = STANDARD.encode(png());
        let (a, b) = b64.split_at(8);
        let text = format!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:smpte=\"{NS_SMPTE_2010}\"><head><metadata><smpte:image xml:id=\"x\" imageType=\"PNG\" encoding=\"Base64\">\n  {a}\n  {b}\n</smpte:image></metadata></head><body><div smpte:backgroundImage=\"#x\"><p>t</p></div></body></tt>"
        );
        let r = read(&text).expect("read");
        assert_eq!(r.images.len(), 1);
        assert_eq!(r.images[0].png, png());
        assert_eq!(r.image_cues.len(), 1);
        assert!(r.image_cues[0].start.is_none());
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn nested_container_begin_offsets_image_times() {
        let text = format!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:smpte=\"{NS_SMPTE}\"><body begin=\"10s\"><div smpte:backgroundImage=\"#x\" begin=\"2s\" dur=\"3s\"/></body></tt>"
        );
        let r = read(&text).expect("read");
        assert_eq!((r.image_cues[0].start, r.image_cues[0].end), (Some(tick(12)), Some(tick(15))));
        // the image itself is missing: noted, the caption is kept
        assert!(r.warnings.iter().any(|w| w.contains("missing image")));
    }

    #[test]
    fn hostile_blocks_are_skipped_with_a_warning() {
        let big = "A".repeat(MAX_BLOCK_BYTES * 2);
        let text = format!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:smpte=\"{NS_SMPTE}\"><head><metadata>\
             <smpte:image xml:id=\"a\" imageType=\"PNG\" encoding=\"Base64\">!!!not base64</smpte:image>\
             <smpte:image xml:id=\"b\" imageType=\"PNG\" encoding=\"Base64\">{big}</smpte:image>\
             <smpte:image xml:id=\"c\" imageType=\"JPEG\" encoding=\"Base64\">AAAA</smpte:image>\
             <smpte:image imageType=\"PNG\" encoding=\"Base64\">AAAA</smpte:image>\
             <smpte:image xml:id=\"d\" imageType=\"PNG\" encoding=\"Base64\">AAAA</smpte:image>\
             <smpte:data encoding=\"Base64\">AAAA</smpte:data>\
             <smpte:data encoding=\"Hex\" datatype=\"x-a\">00</smpte:data>\
             </metadata></head><body><div smpte:backgroundImage=\"http://example.org/a.png\"/></body></tt>"
        );
        let r = read(&text).expect("read");
        assert!(r.images.is_empty() && r.data.is_empty() && r.image_cues.is_empty());
        assert_eq!(r.warnings.len(), 8, "{:?}", r.warnings);
    }

    #[test]
    fn rejects_non_ttml_and_deep_nesting() {
        assert!(read("not xml").is_err());
        assert!(read("<html/>").is_err());
        let deep = format!("{}{}", "<a>".repeat(5000), "</a>".repeat(5000));
        assert!(read(&deep).is_err());
        assert!(!is_smpte_tt(&deep));
    }

    #[test]
    fn write_refuses_inconsistent_input() {
        let d = doc();
        let img = |id: &str, png: Vec<u8>| SmpteImage { id: id.into(), png };
        let with = |images: Vec<SmpteImage>, image_cues| SmpteTt { images, image_cues, ..SmpteTt::default() };
        assert!(write(&d, None, "en", &with(vec![img("a", b"GIF89a".to_vec())], vec![])).is_err());
        assert!(write(&d, None, "en", &with(vec![img("1 bad", png())], vec![])).is_err());
        assert!(write(&d, None, "en", &with(vec![img("a", png()), img("a", png())], vec![])).is_err());
        let cue = SmpteImageCue { image: "nope".into(), start: None, end: None, alt: String::new() };
        assert!(write(&d, None, "en", &with(vec![img("a", png())], vec![cue])).is_err());
        let info = SmpteTt { information: Some(SmpteInformation { threshold: Some("1e9".into()), ..SmpteInformation::default() }), ..SmpteTt::default() };
        assert!(write(&d, None, "en", &info).is_err());
    }

    #[test]
    fn xml_special_characters_in_alt_and_origin_are_escaped() {
        let ext = SmpteTt {
            information: Some(SmpteInformation { origin: Some("http://x/?a=1&b=<2>".into()), ..SmpteInformation::default() }),
            images: vec![SmpteImage { id: "i".into(), png: png() }],
            image_cues: vec![SmpteImageCue { image: "i".into(), start: None, end: None, alt: "a < b & \"c\"".into() }],
            ..SmpteTt::default()
        };
        let back = read(&write(&doc(), None, "en", &ext).expect("write")).expect("read");
        assert_eq!(back.information, ext.information);
        assert_eq!(back.image_cues[0].alt, ext.image_cues[0].alt);
    }

    fn info608() -> SmpteInformation {
        SmpteInformation {
            origin: None,
            threshold: None,
            mode: ConversionMode::Preserved,
            cea608: Some(Cea608Info {
                channel: Some(Cea608Channel::Cc1),
                field_start: Some(1),
                program_name: Some("News & Weather".into()),
                program_type: Some("20 21".into()),
                content_advisory: Some("0A1B".into()),
                caption_service: Some("F1C1CC F1C2TX".into()),
                copy_and_redistribution_control: Some("ff00".into()),
            }),
        }
    }

    #[test]
    fn cea608_attributes_and_tunnel_round_trip() {
        let pairs = [[0x94, 0x20], [0x94, 0xAE], [0xC8, 0xE5], [0x80, 0x80]];
        let ext = SmpteTt { information: Some(info608()), data: vec![cea608_tunnel(&pairs)], ..SmpteTt::default() };
        let text = write(&doc(), None, "en", &ext).expect("write");
        assert!(text.contains("m608:fieldStart=\"1\""));
        assert!(text.contains(&format!("origin=\"{NS_M608}\"")));
        let back = read(&text).expect("read");
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.information.as_ref().and_then(|i| i.cea608.clone()), info608().cea608);
        assert_eq!(back.information.as_ref().and_then(|i| i.origin.as_deref()), Some(NS_M608));
        assert_eq!(cea608_pairs(&back.data[0]), Some(pairs.to_vec()));
    }

    #[test]
    fn cea608_writer_refuses_inconsistent_input() {
        let d = doc();
        // tunnel without information
        let ext = SmpteTt { data: vec![cea608_tunnel(&[[1, 2]])], ..SmpteTt::default() };
        assert!(write(&d, None, "en", &ext).is_err());
        // tunnel without fieldStart
        let mut info = info608();
        if let Some(c) = info.cea608.as_mut() {
            c.field_start = None;
        }
        let ext = SmpteTt { information: Some(info), data: vec![cea608_tunnel(&[[1, 2]])], ..SmpteTt::default() };
        assert!(write(&d, None, "en", &ext).is_err());
        // odd byte count, wrong origin, bad attribute values
        let odd = SmpteData { id: None, datatype: DATATYPE_CEA608.into(), bytes: vec![1, 2, 3] };
        assert!(write(&d, None, "en", &SmpteTt { information: Some(info608()), data: vec![odd], ..SmpteTt::default() }).is_err());
        let mut wrong = info608();
        wrong.origin = Some("http://example.org/other".into());
        assert!(write(&d, None, "en", &SmpteTt { information: Some(wrong), ..SmpteTt::default() }).is_err());
        for edit in [
            |c: &mut Cea608Info| c.field_start = Some(3),
            |c: &mut Cea608Info| c.content_advisory = Some("12".into()),
            |c: &mut Cea608Info| c.caption_service = Some("F3C1CC".into()),
            |c: &mut Cea608Info| c.caption_service = Some("F1C1CC F1C1TX F1C2CC F1C2TX F2C1CC F2C1TX F2C2CC F2C2TX".into()),
            |c: &mut Cea608Info| c.program_type = Some("2".into()),
            |c: &mut Cea608Info| c.program_name = Some("caf\u{e9}".into()),
        ] {
            let mut i = info608();
            if let Some(c) = i.cea608.as_mut() {
                edit(c);
            }
            assert!(write(&d, None, "en", &SmpteTt { information: Some(i), ..SmpteTt::default() }).is_err());
        }
    }

    #[test]
    fn bad_m608_attributes_on_read_are_skipped_with_a_warning() {
        let text = format!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:smpte=\"{NS_SMPTE}\" xmlns:m608=\"{NS_M608}\"><head><metadata>\
             <smpte:information origin=\"{NS_M608}\" m608:fieldStart=\"9\"/></metadata></head><body/></tt>"
        );
        let r = read(&text).expect("read");
        assert_eq!(r.information.as_ref().map(|i| i.cea608.is_none()), Some(true));
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(cea608_pairs(&SmpteData { id: None, datatype: "x".into(), bytes: vec![1, 2] }), None);
    }

    fn field1_stream(pairs: &[[u8; 2]]) -> Vec<[u8; 2]> {
        // One pair of each field per frame; field 2 carries null pairs.
        pairs.iter().flat_map(|p| [*p, [0, 0]]).collect()
    }

    #[test]
    fn cea608_tunnel_decodes_to_cues() {
        let (p1, p2) = crate::cea608::encode_pac(14, 0);
        let stream = field1_stream(&[[0x14, 0x20], [0x14, 0x20], [p1, p2], [0x48, 0x49], [0x14, 0x2f], [0x14, 0x2f], [0, 0], [0x14, 0x2c], [0x14, 0x2c]]);
        let ext = SmpteTt { information: Some(info608()), data: vec![cea608_tunnel(&stream)], ..SmpteTt::default() };
        let cues = cea608_cues(&ext, FrameRate::FPS_30);
        assert_eq!(cues.len(), 1);
        assert!(cues[0].text.contains("HI"));
        assert!(cues[0].end > cues[0].start);
    }

    #[test]
    fn cea608_cues_ignore_the_other_field_and_other_blocks() {
        let (p1, p2) = crate::cea608::encode_pac(14, 0);
        let stream = field1_stream(&[[0x14, 0x20], [p1, p2], [0x48, 0x49], [0x14, 0x2f], [0x14, 0x2c]]);
        let mut info = info608();
        if let Some(c) = info.cea608.as_mut() {
            c.channel = Some(Cea608Channel::Cc3); // field 2: only the null pairs
        }
        let ext = SmpteTt {
            information: Some(info),
            data: vec![cea608_tunnel(&stream), SmpteData { id: None, datatype: "x".into(), bytes: vec![1, 2] }],
            ..SmpteTt::default()
        };
        assert!(cea608_cues(&ext, FrameRate::FPS_30).is_empty());
        assert!(cea608_cues(&SmpteTt::default(), FrameRate::FPS_30).is_empty());
    }

    #[test]
    fn the_smpte_tt_format_reads_text_and_the_608_tunnel() {
        // text cues: written and read back, and found by content
        let bytes = crate::write(&doc(), Format::SmpteTt, crate::WriteOptions::default());
        assert_eq!(crate::detect(&bytes, Some("xml")), Some(Format::SmpteTt));
        assert_eq!(crate::detect(&bytes, Some("smptett")), Some(Format::SmpteTt));
        let back = crate::parse(&bytes, Format::SmpteTt).unwrap();
        assert_eq!(back.cues.len(), 1);
        assert_eq!(back.cues[0].text, "Hello");
        // a document of only the CEA-608 tunnel gives the cues of the tunnel, at the given rate
        let (p1, p2) = crate::cea608::encode_pac(14, 0);
        let stream = field1_stream(&[[0x14, 0x20], [0x14, 0x20], [p1, p2], [0x48, 0x49], [0x14, 0x2f], [0x14, 0x2f], [0, 0], [0x14, 0x2c], [0x14, 0x2c]]);
        let ext = SmpteTt { information: Some(info608()), data: vec![cea608_tunnel(&stream)], ..SmpteTt::default() };
        let xml = write(&Document::default(), Some(FrameRate::FPS_30), "en", &ext).unwrap();
        assert_eq!(crate::detect(xml.as_bytes(), Some("xml")), Some(Format::SmpteTt));
        let at30 = crate::parse_with_rate(xml.as_bytes(), Format::SmpteTt, Some(FrameRate::FPS_30)).unwrap();
        assert_eq!(at30.cues.len(), 1);
        assert!(at30.cues[0].text.contains("HI"));
        let at25 = crate::parse_with_rate(xml.as_bytes(), Format::SmpteTt, Some(FrameRate::FPS_25)).unwrap();
        assert!(at25.cues[0].end > at30.cues[0].end, "the same frames last longer at a lower rate");
        // a plain TTML file is not SMPTE-TT
        let ttml = crate::write(&doc(), Format::Ttml, crate::WriteOptions::default());
        assert_eq!(crate::detect(&ttml, Some("ttml")), Some(Format::Ttml));
        assert_eq!(Format::from_name("smpte-tt"), Some(Format::SmpteTt));
        assert_eq!(Format::from_name("st2052"), Some(Format::SmpteTt));
        assert!(Format::ALL.contains(&Format::SmpteTt));
        assert_eq!(Format::SmpteTt.extension(), "smptett");
    }

    #[test]
    fn the_smpte_tt_format_survives_hostile_input() {
        let ok = write(&doc(), None, "en", &SmpteTt::default()).unwrap().into_bytes();
        for cut in [0, 1, 7, 40, ok.len() / 2, ok.len() - 1] {
            let r = std::panic::catch_unwind(|| {
                let _ = crate::parse(&ok[..cut], Format::SmpteTt);
                let _ = crate::detect(&ok[..cut], Some("xml"));
            });
            assert!(r.is_ok(), "cut at {cut}");
        }
        let mut flipped = ok.clone();
        for i in (0..flipped.len()).step_by(7) {
            flipped[i] ^= 0x55;
        }
        let r = std::panic::catch_unwind(|| {
            let _ = crate::parse(&flipped, Format::SmpteTt);
            let _ = crate::detect(&flipped, None);
        });
        assert!(r.is_ok());
    }
}
