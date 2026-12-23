//! Universal Subtitle Format (USF, `<USFSubtitles>`), the XML subtitle format of Matroska's
//! `S_TEXT/USF` tracks and of stand-alone `.usf` files.
//!
//! ```xml
//! <USFSubtitles version="1.0">
//!   <metadata><title>Film</title><language code="eng">English</language></metadata>
//!   <styles><style name="Default"><fontstyle italic="no" bold="no" underline="no"/></style></styles>
//!   <subtitles>
//!     <subtitle start="00:00:01.000" stop="00:00:03.500" style="Default">
//!       <text>First line<br/><i>second line</i></text>
//!     </subtitle>
//!   </subtitles>
//! </USFSubtitles>
//! ```
//!
//! Two entry points:
//!
//! - [`parse`] / [`parse_bytes`] read a whole `.usf` file into a [`Document`] of text cues.
//! - [`Header::parse`] reads the Matroska `CodecPrivate` (the USF document without `<subtitles>`)
//!   and [`Header::decode_block`] turns one Matroska block (a `<subtitle>` element, its `start` and
//!   `stop` attributes removed) plus the block's time and duration into a [`Cue`].
//!
//! A cue's text is its `<text>` elements in document order, one line each. `<br/>` is a line
//! break, `<b>`, `<i>` and `<u>` (and the `bold`, `italic` and `underline` attributes of the
//! referenced `<style>`'s `<fontstyle>`) become the same inline tags SubRip uses, karaoke markers
//! (`<k>`) and `<font>` / other wrappers keep their text only, and white space inside the text is
//! collapsed as in XML. Image subtitles (`<image>`) have no text and are skipped with a warning.
//! Positions, colours, fonts, effects and karaoke timing are not carried into the cue.
//!
//! Hostile input is bounded: [`MAX_INPUT_BYTES`], an element nesting limit, a node limit, no DTDs
//! (so no entity expansion), [`MAX_CUES`] cues and [`MAX_CUE_TEXT_BYTES`] per cue.

use std::collections::HashMap;

use cfa4_time::{TICKS_PER_SECOND, Tick};

use crate::{Cue, Document, Error, Result, decode_text, parse_clock};

/// Largest USF document or Matroska block read.
pub const MAX_INPUT_BYTES: usize = 32 << 20;
/// Most cues read from one document; later ones are dropped with a warning.
pub const MAX_CUES: usize = 1_000_000;
/// Longest text of one cue in bytes; the rest is dropped.
pub const MAX_CUE_TEXT_BYTES: usize = 64 << 10;
const MAX_NODES: u32 = 4_000_000;
const MAX_STYLES: usize = 10_000;
const MAX_WARNINGS: usize = 100;
/// The walkers below recurse; this keeps them far from the native stack limit.
const MAX_DEPTH: usize = 128;

/// Inline emphasis a USF `<style>` switches on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Emphasis {
    italic: bool,
    bold: bool,
    underline: bool,
}

/// The header of a USF document: metadata and the named styles, as stored in the Matroska
/// `CodecPrivate` of an `S_TEXT/USF` track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    pub title: Option<String>,
    /// Language code of the first `<language>` element (`code` attribute, usually ISO 639-2).
    pub language: Option<String>,
    styles: HashMap<String, Emphasis>,
}

impl Header {
    /// Read a header from the bytes of a `CodecPrivate` (or of a whole USF file; its subtitles are
    /// ignored). An empty header (no `CodecPrivate`) gives the default header.
    pub fn parse(bytes: &[u8]) -> Result<Header> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(Error::Syntax { line: 1, msg: format!("USF input exceeds {MAX_INPUT_BYTES} bytes") });
        }
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Header::default());
        }
        let text = checked_text(bytes)?;
        let xml = parse_xml(&text)?;
        let root = xml.root_element();
        if root.tag_name().name() != "USFSubtitles" {
            return Err(Error::NotFormat("USF"));
        }
        Ok(header_of(root))
    }

    /// Decode one Matroska `S_TEXT/USF` block. `data` is the `<subtitle>` element (or just its
    /// content), `start` the block time and `duration` the block duration. Without a duration the
    /// fragment's own `stop` / `duration` attribute is used.
    pub fn decode_block(&self, data: &[u8], start: Tick, duration: Option<Tick>) -> Result<Cue> {
        let text = checked_text(data)?;
        let trimmed = text.trim();
        let wrapped;
        let source: &str = if trimmed.starts_with("<subtitle") {
            trimmed
        } else {
            wrapped = format!("<subtitle>{trimmed}</subtitle>");
            &wrapped
        };
        let xml = parse_xml(source)?;
        let node = xml.root_element();
        if node.tag_name().name() != "subtitle" {
            return Err(Error::NotFormat("USF"));
        }
        let end = match duration.filter(|d| d.0 > 0) {
            Some(d) => Tick(start.0.saturating_add(d.0)),
            None => end_of(node, start).ok_or_else(|| Error::Syntax { line: 1, msg: "USF block without a duration".into() })?,
        };
        let mut warnings = Vec::new();
        let text = subtitle_text(node, self, &mut warnings).ok_or_else(|| Error::Syntax { line: 1, msg: "USF block without text".into() })?;
        Ok(Cue { start, end, text, ..Default::default() })
    }
}

fn checked_text(bytes: &[u8]) -> Result<String> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::Syntax { line: 1, msg: format!("USF input exceeds {MAX_INPUT_BYTES} bytes") });
    }
    Ok(decode_text(bytes))
}

fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>> {
    crate::ttml::check_xml_depth(text)?;
    let options = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: MAX_NODES, ..Default::default() };
    roxmltree::Document::parse_with_options(text, options).map_err(|_| Error::NotFormat("USF"))
}

fn flag(v: Option<&str>) -> bool {
    matches!(v.map(str::trim), Some(s) if s.eq_ignore_ascii_case("yes") || s.eq_ignore_ascii_case("true") || s == "1")
}

fn header_of(root: roxmltree::Node<'_, '_>) -> Header {
    let mut h = Header::default();
    for meta in root.children().filter(|n| n.has_tag_name("metadata")) {
        for n in meta.children().filter(roxmltree::Node::is_element) {
            match n.tag_name().name() {
                "title" if h.title.is_none() => {
                    let t = n.text().unwrap_or("").trim();
                    if !t.is_empty() {
                        h.title = Some(t.chars().take(1024).collect());
                    }
                }
                "language" if h.language.is_none() => {
                    h.language = n.attribute("code").map(|c| c.trim().chars().take(32).collect()).filter(|c: &String| !c.is_empty());
                }
                _ => {}
            }
        }
    }
    for styles in root.children().filter(|n| n.has_tag_name("styles")) {
        for style in styles.children().filter(|n| n.has_tag_name("style")) {
            let Some(name) = style.attribute("name") else { continue };
            if h.styles.len() >= MAX_STYLES {
                break;
            }
            let mut e = Emphasis::default();
            if let Some(f) = style.children().find(|n| n.has_tag_name("fontstyle")) {
                e = Emphasis { italic: flag(f.attribute("italic")), bold: flag(f.attribute("bold")), underline: flag(f.attribute("underline")) };
            }
            h.styles.entry(name.to_string()).or_insert(e);
        }
    }
    h
}

/// `[H:]MM:SS[.fff]` as in SubRip, or plain seconds (`12.5`).
fn parse_time(s: &str) -> Option<Tick> {
    let s = s.trim();
    if let Some(t) = parse_clock(s) {
        return Some(t);
    }
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() || whole.len() > 9 || !whole.bytes().all(|b| b.is_ascii_digit()) || frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let secs: i64 = whole.parse().ok()?;
    let mut ticks = secs.checked_mul(TICKS_PER_SECOND)?;
    if !frac.is_empty() {
        let d: i64 = frac.parse().ok()?;
        ticks = ticks.checked_add((i128::from(d) * i128::from(TICKS_PER_SECOND) / 10i128.pow(frac.len() as u32)) as i64)?;
    }
    Some(Tick(ticks))
}

fn end_of(node: roxmltree::Node<'_, '_>, start: Tick) -> Option<Tick> {
    if let Some(stop) = node.attribute("stop").and_then(parse_time) {
        return Some(stop);
    }
    let d = node.attribute("duration").and_then(parse_time)?;
    Some(Tick(start.0.saturating_add(d.0)))
}

/// The cue text of a `<subtitle>`, or `None` when it has no `<text>` at all.
fn subtitle_text(sub: roxmltree::Node<'_, '_>, header: &Header, warnings: &mut Vec<String>) -> Option<String> {
    let sub_style = sub.attribute("style").and_then(|s| header.styles.get(s)).copied().unwrap_or_default();
    let mut out = String::new();
    let mut any = false;
    for n in sub.children().filter(roxmltree::Node::is_element) {
        match n.tag_name().name() {
            "text" => {
                any = true;
                let base = n.attribute("style").and_then(|s| header.styles.get(s)).copied().unwrap_or(sub_style);
                let mut line = String::new();
                let mut last_space = true;
                open_tags(&mut line, base);
                inline(n, &mut line, &mut last_space, 0);
                close_tags(&mut line, base);
                let line = tidy(&line);
                if line.is_empty() {
                    continue;
                }
                if !out.is_empty() {
                    out.push('\n');
                }
                if out.len() + line.len() > MAX_CUE_TEXT_BYTES {
                    push_warning(warnings, "a cue's text was cut at the size limit".into());
                    break;
                }
                out.push_str(&line);
            }
            "image" => push_warning(warnings, "image subtitle skipped".into()),
            _ => {}
        }
    }
    any.then_some(out)
}

fn open_tags(s: &mut String, e: Emphasis) {
    if e.bold {
        s.push_str("<b>");
    }
    if e.italic {
        s.push_str("<i>");
    }
    if e.underline {
        s.push_str("<u>");
    }
}

fn close_tags(s: &mut String, e: Emphasis) {
    if e.underline {
        s.push_str("</u>");
    }
    if e.italic {
        s.push_str("</i>");
    }
    if e.bold {
        s.push_str("</b>");
    }
}

fn inline(node: roxmltree::Node<'_, '_>, out: &mut String, last_space: &mut bool, depth: usize) {
    if depth > MAX_DEPTH || out.len() > MAX_CUE_TEXT_BYTES {
        return;
    }
    for c in node.children() {
        if c.is_text() {
            for ch in c.text().unwrap_or("").chars() {
                if ch.is_whitespace() {
                    if !*last_space {
                        out.push(' ');
                        *last_space = true;
                    }
                } else if !ch.is_control() {
                    out.push(ch);
                    *last_space = false;
                }
            }
        } else if c.is_element() {
            let name = c.tag_name().name();
            match name {
                "br" => {
                    out.push('\n');
                    *last_space = true;
                }
                "b" | "i" | "u" => {
                    out.push('<');
                    out.push_str(name);
                    out.push('>');
                    inline(c, out, last_space, depth + 1);
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                }
                // `<k>` karaoke markers, `<font>`, `<s>` and unknown wrappers: their text only.
                _ => inline(c, out, last_space, depth + 1),
            }
        }
    }
}

/// Trim every line and drop empty ones.
fn tidy(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn push_warning(w: &mut Vec<String>, msg: String) {
    match w.len().cmp(&MAX_WARNINGS) {
        std::cmp::Ordering::Less => w.push(msg),
        std::cmp::Ordering::Equal => w.push("more warnings omitted".into()),
        std::cmp::Ordering::Greater => {}
    }
}

/// Parse a whole USF file (`.usf`).
pub fn parse_bytes(bytes: &[u8]) -> Result<Document> {
    parse(&checked_text(bytes)?)
}

/// Parse a whole USF file given as text. `Err` when it is not a `<USFSubtitles>` document.
pub fn parse(text: &str) -> Result<Document> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(Error::Syntax { line: 1, msg: format!("USF input exceeds {MAX_INPUT_BYTES} bytes") });
    }
    let xml = parse_xml(text)?;
    let root = xml.root_element();
    if root.tag_name().name() != "USFSubtitles" {
        return Err(Error::NotFormat("USF"));
    }
    let header = header_of(root);
    let mut doc = Document::default();
    'all: for subs in root.children().filter(|n| n.has_tag_name("subtitles")) {
        for sub in subs.children().filter(|n| n.has_tag_name("subtitle")) {
            if doc.cues.len() >= MAX_CUES {
                push_warning(&mut doc.warnings, format!("more than {MAX_CUES} cues; the rest was dropped"));
                break 'all;
            }
            let pos = xml.text_pos_at(sub.range().start);
            let Some(start) = sub.attribute("start").and_then(parse_time) else {
                push_warning(&mut doc.warnings, format!("line {}: subtitle without a valid start; skipped", pos.row));
                continue;
            };
            let Some(end) = end_of(sub, start) else {
                push_warning(&mut doc.warnings, format!("line {}: subtitle without a valid stop or duration; skipped", pos.row));
                continue;
            };
            if end <= start {
                push_warning(&mut doc.warnings, format!("line {}: subtitle ends before it starts; skipped", pos.row));
                continue;
            }
            match subtitle_text(sub, &header, &mut doc.warnings) {
                Some(text) if !text.is_empty() => doc.cues.push(Cue { start, end, text, ..Default::default() }),
                Some(_) => {}
                None => push_warning(&mut doc.warnings, format!("line {}: subtitle without text; skipped", pos.row)),
            }
        }
    }
    doc.cues.sort_by_key(|c| (c.start, c.end));
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = TICKS_PER_SECOND / 1000;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<USFSubtitles version="1.0">
  <metadata>
    <title>Test film</title>
    <language code="eng">English</language>
  </metadata>
  <styles>
    <style name="Default"><fontstyle italic="no" bold="no" underline="no"/></style>
    <style name="Thought"><fontstyle italic="yes"/></style>
  </styles>
  <subtitles>
    <subtitle start="00:00:04.000" stop="00:00:06.000" style="Thought">
      <text>Late &amp; <b>loud</b></text>
    </subtitle>
    <subtitle start="00:00:01.000" stop="00:00:03.500" style="Default">
      <text>First line<br/>second   line</text>
      <text style="Thought">Another
        text</text>
    </subtitle>
    <subtitle start="7.5" duration="1.25"><text><k t="10"/>Ka<k t="20"/>ra</text></subtitle>
    <subtitle start="00:00:09.000" stop="00:00:10.000"><image>x.png</image></subtitle>
    <subtitle start="00:00:11.000" stop="00:00:10.000"><text>backwards</text></subtitle>
  </subtitles>
</USFSubtitles>"#;

    #[test]
    fn reads_a_whole_file() {
        let d = parse(SAMPLE).unwrap();
        let texts: Vec<&str> = d.cues.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["First line\nsecond line\n<i>Another text</i>", "<i>Late & <b>loud</b></i>", "Kara"]);
        assert_eq!(d.cues[0].start, Tick(1000 * MS));
        assert_eq!(d.cues[0].end, Tick(3500 * MS));
        assert_eq!(d.cues[2].start, Tick(7500 * MS));
        assert_eq!(d.cues[2].end, Tick(8750 * MS));
        assert!(d.warnings.iter().any(|w| w.contains("ends before it starts")), "{:?}", d.warnings);
    }

    #[test]
    fn header_and_block_decode_like_matroska() {
        let h = Header::parse(
            br#"<USFSubtitles version="1.0"><metadata><title>T</title><language code="fre"/></metadata><styles><style name="S"><fontstyle bold="yes"/></style></styles></USFSubtitles>"#,
        )
        .unwrap();
        assert_eq!(h.title.as_deref(), Some("T"));
        assert_eq!(h.language.as_deref(), Some("fre"));
        let c = h.decode_block(br#"<subtitle style="S"><text>Bonjour<br/>le monde</text></subtitle>"#, Tick(2000 * MS), Some(Tick(1500 * MS))).unwrap();
        assert_eq!(c.text, "<b>Bonjour\nle monde</b>");
        assert_eq!((c.start, c.end), (Tick(2000 * MS), Tick(3500 * MS)));
        // Only the content of the element, as some muxers store it.
        let c = h.decode_block(b"<text>Hi</text>", Tick(0), Some(Tick(MS))).unwrap();
        assert_eq!(c.text, "Hi");
        // Without a block duration the fragment's own stop is used.
        let c = h.decode_block(br#"<subtitle stop="00:00:05.000"><text>x</text></subtitle>"#, Tick(0), None).unwrap();
        assert_eq!(c.end, Tick(5000 * MS));
        assert!(h.decode_block(b"<text>x</text>", Tick(0), None).is_err());
        assert!(h.decode_block(b"<image/>", Tick(0), Some(Tick(MS))).is_err());
    }

    #[test]
    fn an_empty_codec_private_is_the_default_header() {
        assert_eq!(Header::parse(b"").unwrap(), Header::default());
        assert_eq!(Header::parse(b" \n").unwrap(), Header::default());
    }

    #[test]
    fn rejects_other_documents() {
        assert!(parse("1\n00:00:01,000 --> 00:00:02,000\nhi\n").is_err());
        assert!(parse("<tt/>").is_err());
        assert!(Header::parse(b"<tt/>").is_err());
        let _ = Header::parse(b"\xff\xfe\x00");
    }

    #[test]
    fn hostile_input_is_bounded() {
        let deep = format!("<USFSubtitles>{}{}</USFSubtitles>", "<a>".repeat(200), "</a>".repeat(200));
        assert!(parse(&deep).is_err());
        // DTD entity expansion is refused, not expanded.
        let bomb = "<!DOCTYPE USFSubtitles [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;\">]><USFSubtitles><subtitles><subtitle start=\"0\" stop=\"1\"><text>&b;</text></subtitle></subtitles></USFSubtitles>";
        assert!(parse(bomb).is_err());
        let huge = vec![b' '; MAX_INPUT_BYTES + 1];
        assert!(parse_bytes(&huge).is_err());
        assert!(Header::parse(&huge).is_err());
        let long = format!(
            "<USFSubtitles><subtitles><subtitle start=\"0\" stop=\"1\"><text>{}</text></subtitle></subtitles></USFSubtitles>",
            "x ".repeat(MAX_CUE_TEXT_BYTES)
        );
        let d = parse(&long).unwrap();
        assert!(d.cues.iter().all(|c| c.text.len() <= MAX_CUE_TEXT_BYTES + 16));
        // Odd times never panic.
        for t in ["", "99999999999", "1.", ".5", "00:99:00.000", "-1", "1e9", "00:00:01.0000000000"] {
            let x = format!("<USFSubtitles><subtitles><subtitle start=\"{t}\" stop=\"{t}\"><text>x</text></subtitle></subtitles></USFSubtitles>");
            let _ = parse(&x);
        }
    }

    #[test]
    fn damaged_samples_never_panic() {
        let bytes = SAMPLE.as_bytes();
        for cut in 0..bytes.len() {
            let _ = parse_bytes(&bytes[..cut]);
            let _ = Header::parse(&bytes[..cut]);
            let _ = Header::default().decode_block(&bytes[cut..], Tick(0), Some(Tick(MS)));
        }
        for i in 0..bytes.len() {
            let mut b = bytes.to_vec();
            b[i] = b[i].wrapping_add(1 + (i % 250) as u8);
            let _ = parse_bytes(&b);
        }
    }

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn arbitrary_text_never_panics(s in ".{0,400}") {
            let r = std::panic::catch_unwind(|| {
                let _ = parse(&s);
                let _ = Header::parse(s.as_bytes());
                let _ = Header::default().decode_block(s.as_bytes(), Tick(0), Some(Tick(MS)));
            });
            prop_assert!(r.is_ok());
        }
    }
}
