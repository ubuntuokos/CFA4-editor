//! ASC Color Decision List interchange (ASC CDL Transfer Functions and Interchange Syntax 1.2):
//! `.cc` (one `ColorCorrection`), `.ccc` (`ColorCorrectionCollection`) and `.cdl`
//! (`ColorDecisionList`).

use roxmltree::{Document, Node, ParsingOptions};
use std::fmt::Write as _;

/// Largest file read.
pub const MAX_CDL_BYTES: usize = 4 << 20;
/// Most corrections read from one file.
const MAX_CORRECTIONS: usize = 10_000;
const NAMESPACE: &str = "urn:ASC:CDL:v1.01";

/// One colour correction: `out = clamp(in · slope + offset) ^ power`, then saturation.
#[derive(Clone, Debug, PartialEq)]
pub struct Cdl {
    pub id: String,
    pub slope: [f32; 3],
    pub offset: [f32; 3],
    pub power: [f32; 3],
    pub saturation: f32,
}

impl Default for Cdl {
    fn default() -> Self {
        Cdl { id: String::new(), slope: [1.0; 3], offset: [0.0; 3], power: [1.0; 3], saturation: 1.0 }
    }
}

/// The three file kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdlFormat {
    Cc,
    Ccc,
    Cdl,
}

impl CdlFormat {
    pub fn from_path(path: &str) -> Option<CdlFormat> {
        match path.rsplit('.').next()?.to_ascii_lowercase().as_str() {
            "cc" => Some(CdlFormat::Cc),
            "ccc" => Some(CdlFormat::Ccc),
            "cdl" => Some(CdlFormat::Cdl),
            _ => None,
        }
    }
}

fn child<'a, 'i>(n: Node<'a, 'i>, names: &[&str]) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && names.iter().any(|x| c.tag_name().name().eq_ignore_ascii_case(x)))
}

fn numbers<const N: usize>(n: Node<'_, '_>, name: &str) -> Result<Option<[f32; N]>, String> {
    let Some(e) = child(n, &[name]) else { return Ok(None) };
    let mut out = [0.0; N];
    let mut it = e.text().unwrap_or("").split_whitespace();
    for v in &mut out {
        *v = it.next().and_then(|t| t.parse::<f32>().ok()).filter(|v| v.is_finite()).ok_or_else(|| format!("CDL: {name} needs {N} finite numbers"))?;
    }
    if it.next().is_some() {
        return Err(format!("CDL: {name} needs {N} finite numbers"));
    }
    Ok(Some(out))
}

fn correction(n: Node<'_, '_>) -> Result<Cdl, String> {
    let mut cdl = Cdl { id: n.attribute("id").unwrap_or("").to_string(), ..Cdl::default() };
    let sop = child(n, &["SOPNode"]);
    let sat = child(n, &["SatNode", "SATNode"]);
    if sop.is_none() && sat.is_none() {
        return Err("CDL: a ColorCorrection has neither a SOPNode nor a SatNode".into());
    }
    if let Some(s) = sop {
        cdl.slope = numbers(s, "Slope")?.unwrap_or(cdl.slope);
        cdl.offset = numbers(s, "Offset")?.unwrap_or(cdl.offset);
        cdl.power = numbers(s, "Power")?.unwrap_or(cdl.power);
    }
    if let Some(s) = sat {
        cdl.saturation = numbers::<1>(s, "Saturation")?.map_or(cdl.saturation, |v| v[0]);
    }
    if cdl.slope.iter().any(|v| *v < 0.0) || cdl.power.iter().any(|v| *v <= 0.0) || cdl.saturation < 0.0 {
        return Err("CDL: slope and saturation must not be negative, power must be above zero".into());
    }
    Ok(cdl)
}

/// Every correction of a CDL file, in file order.
pub fn parse(text: &str) -> Result<Vec<Cdl>, String> {
    if text.len() > MAX_CDL_BYTES {
        return Err(format!("CDL: file exceeds the {MAX_CDL_BYTES} byte limit"));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let opts = ParsingOptions { allow_dtd: false, nodes_limit: 500_000, ..ParsingOptions::default() };
    let doc = Document::parse_with_options(text, opts).map_err(|e| format!("CDL: invalid XML: {e}"))?;
    let root = doc.root_element();
    if !["ColorCorrection", "ColorCorrectionCollection", "ColorDecisionList"].contains(&root.tag_name().name()) {
        return Err(format!("CDL: unexpected root element {:?}", root.tag_name().name()));
    }
    let mut out = Vec::new();
    // `descendants` includes the root itself, which covers a `.cc` file
    for n in root.descendants().filter(|n| n.is_element() && n.tag_name().name() == "ColorCorrection") {
        if out.len() >= MAX_CORRECTIONS {
            return Err(format!("CDL: more than {MAX_CORRECTIONS} corrections"));
        }
        out.push(correction(n)?);
    }
    if out.is_empty() {
        return Err("CDL: no ColorCorrection (references to other files are not followed)".into());
    }
    Ok(out)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn write_correction(s: &mut String, c: &Cdl, indent: &str, ns: &str) {
    let three = |v: [f32; 3]| format!("{} {} {}", v[0], v[1], v[2]);
    let _ = writeln!(s, "{indent}<ColorCorrection{ns} id=\"{}\">", escape(&c.id));
    let _ = writeln!(s, "{indent}  <SOPNode>");
    let _ = writeln!(s, "{indent}    <Slope>{}</Slope>", three(c.slope));
    let _ = writeln!(s, "{indent}    <Offset>{}</Offset>", three(c.offset));
    let _ = writeln!(s, "{indent}    <Power>{}</Power>", three(c.power));
    let _ = writeln!(s, "{indent}  </SOPNode>");
    let _ = writeln!(s, "{indent}  <SatNode>");
    let _ = writeln!(s, "{indent}    <Saturation>{}</Saturation>", c.saturation);
    let _ = writeln!(s, "{indent}  </SatNode>");
    let _ = writeln!(s, "{indent}</ColorCorrection>");
}

/// The corrections as a file of `format`. A `.cc` holds exactly one.
pub fn to_xml(list: &[Cdl], format: CdlFormat) -> Result<String, String> {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let ns = format!(" xmlns=\"{NAMESPACE}\"");
    match format {
        CdlFormat::Cc => {
            let [c] = list else { return Err("a .cc file holds exactly one correction".into()) };
            write_correction(&mut s, c, "", &ns);
        }
        CdlFormat::Ccc => {
            let _ = writeln!(s, "<ColorCorrectionCollection{ns}>");
            list.iter().for_each(|c| write_correction(&mut s, c, "  ", ""));
            s.push_str("</ColorCorrectionCollection>\n");
        }
        CdlFormat::Cdl => {
            let _ = writeln!(s, "<ColorDecisionList{ns}>");
            for c in list {
                s.push_str("  <ColorDecision>\n");
                write_correction(&mut s, c, "    ", "");
                s.push_str("  </ColorDecision>\n");
            }
            s.push_str("</ColorDecisionList>\n");
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Cdl {
        Cdl { id: "shot <1> & \"2\"".into(), slope: [1.2, 0.9, 1.0], offset: [-0.1, 0.0, 0.05], power: [1.0, 2.2, 0.45], saturation: 0.7 }
    }

    #[test]
    fn round_trips_every_format() {
        for f in [CdlFormat::Cc, CdlFormat::Ccc, CdlFormat::Cdl] {
            let text = to_xml(&[sample()], f).unwrap();
            assert_eq!(parse(&text).unwrap(), vec![sample()], "{f:?}: {text}");
        }
        let two = [sample(), Cdl { id: "b".into(), ..Cdl::default() }];
        assert_eq!(parse(&to_xml(&two, CdlFormat::Ccc).unwrap()).unwrap().len(), 2);
        assert!(to_xml(&two, CdlFormat::Cc).is_err());
    }

    #[test]
    fn reads_without_namespace_and_the_upper_case_sat_node() {
        let c = parse("<ColorCorrection id='x'><SATNode><Saturation>0.5</Saturation></SATNode></ColorCorrection>").unwrap();
        assert_eq!((c[0].saturation, c[0].slope), (0.5, [1.0; 3]));
    }

    #[test]
    fn hostile_input_is_an_error() {
        for bad in [
            "",
            "<a/>",
            "<ColorDecisionList/>",
            "<ColorCorrection/>",
            "<ColorCorrection><SOPNode><Slope>1 1</Slope></SOPNode></ColorCorrection>",
            "<ColorCorrection><SOPNode><Slope>1 1 1 1</Slope></SOPNode></ColorCorrection>",
            "<ColorCorrection><SOPNode><Slope>NaN 1 1</Slope></SOPNode></ColorCorrection>",
            "<ColorCorrection><SOPNode><Slope>-1 1 1</Slope></SOPNode></ColorCorrection>",
            "<ColorCorrection><SOPNode><Power>0 1 1</Power></SOPNode></ColorCorrection>",
            "<!DOCTYPE x [<!ENTITY a 'b'>]><ColorCorrection><SatNode/></ColorCorrection>",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(parse(&" ".repeat(MAX_CDL_BYTES + 1)).is_err());
    }

    #[test]
    fn mutated_files_never_panic() {
        let good = to_xml(&[sample()], CdlFormat::Cdl).unwrap().into_bytes();
        let mut seed = 0x9E37_79B9u64;
        for _ in 0..5000 {
            let mut m = good.clone();
            for _ in 0..4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let at = (seed as usize) % m.len();
                m[at] = (seed >> 32) as u8;
            }
            m.truncate(((seed >> 16) as usize) % (m.len() + 1));
            let _ = parse(&String::from_utf8_lossy(&m));
        }
    }
}
