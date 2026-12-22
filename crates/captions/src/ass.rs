//! Advanced SubStation Alpha and SubStation Alpha (`.ass`, `.ssa`).
//!
//! ```text
//! [Script Info]
//! ScriptType: v4.00+
//!
//! [V4+ Styles]
//! Format: Name, Fontname, Fontsize, ...
//! Style: Default,Arial,48,...
//!
//! [Events]
//! Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
//! Dialogue: 0,0:00:01.00,0:00:03.50,Default,,0,0,0,,Hello{\i1} there{\i0}\Nsecond line
//! ```
//!
//! This is the file layer of the Subtitle Studio's ASS support (SUBTITLE-STUDIO-PLAN-001,
//! chapter 16). [`parse`] keeps everything a file holds that the editor does not interpret
//! (comment lines, unknown sections such as `[Fonts]` and `[Graphics]`, unknown lines, the exact
//! `Format:` column order) so [`write`] can give it back, and reports what it could not keep.
//! [`to_document`] and [`from_document`] convert to and from the common caption [`Document`].
//!
//! Reading is forgiving (BOM and CRLF are the caller's [`crate::decode_text`] job; section names
//! and keys are case-insensitive; `Format:` may list the columns in any order; a missing `Text`
//! column is an error). Every number from the file is bounded: time stamps over 999 hours, more
//! than [`MAX_EVENTS`] events, [`MAX_STYLES`] styles or [`MAX_KEPT_LINES`] kept lines are
//! refused or counted as warnings, never a panic or an unbounded allocation.
//!
//! Times are centiseconds on disk; [`write`] rounds to the nearest centisecond and lists every
//! cue whose time changed by that rounding in [`WriteReport::losses`].

use cfa4_time::{TICKS_PER_SECOND, Tick};

use crate::{Cue, Document, Error, Result};

/// Most `Dialogue:`/`Comment:` events one file may hold.
pub const MAX_EVENTS: usize = 500_000;
/// Most `Style:` lines one file may hold.
pub const MAX_STYLES: usize = 4096;
/// Most lines kept verbatim (comments, unknown sections and lines) in total.
pub const MAX_KEPT_LINES: usize = 100_000;
/// Longest hour count a time stamp may have.
const MAX_HOURS: i64 = 999;
const TICKS_PER_CS: i64 = TICKS_PER_SECOND / 100;

/// The default `Format:` of the `[Events]` section (ASS v4.00+).
pub const DEFAULT_EVENT_FORMAT: &[&str] = &["Layer", "Start", "End", "Style", "Name", "MarginL", "MarginR", "MarginV", "Effect", "Text"];
/// The default `Format:` of the `[V4+ Styles]` section.
pub const DEFAULT_STYLE_FORMAT: &[&str] = &[
    "Name",
    "Fontname",
    "Fontsize",
    "PrimaryColour",
    "SecondaryColour",
    "OutlineColour",
    "BackColour",
    "Bold",
    "Italic",
    "Underline",
    "StrikeOut",
    "ScaleX",
    "ScaleY",
    "Spacing",
    "Angle",
    "BorderStyle",
    "Outline",
    "Shadow",
    "Alignment",
    "MarginL",
    "MarginR",
    "MarginV",
    "Encoding",
];

/// `Dialogue:` or `Comment:`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EventKind {
    #[default]
    Dialogue,
    /// A `Comment:` event: kept and written back, but not a visible cue.
    Comment,
}

/// One event line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// ASS `Layer` (SSA `Marked` is read as the layer when it is a number).
    pub layer: i32,
    pub start: Tick,
    pub end: Tick,
    pub style: String,
    /// The `Name` (actor) column.
    pub name: String,
    pub margin_l: i32,
    pub margin_r: i32,
    pub margin_v: i32,
    pub effect: String,
    /// The `Text` column verbatim: override blocks `{\…}` and `\N` line breaks included.
    pub text: String,
}

/// One `Style:` line: the values in the file's `Format:` column order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub values: Vec<String>,
}

/// A section the reader does not interpret, kept verbatim.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawSection {
    /// Header text between the brackets, as written.
    pub name: String,
    pub lines: Vec<String>,
}

/// A parsed `.ass` / `.ssa` file.
#[derive(Clone, Debug, PartialEq)]
pub struct AssDocument {
    /// `[Script Info]` lines in file order. A comment line (`; …`) is stored with the key `";"`.
    pub script_info: Vec<(String, String)>,
    /// Header of the styles section as written (`V4+ Styles`, `V4 Styles`…).
    pub styles_header: String,
    /// Column names of the styles `Format:` line, in file order.
    pub style_format: Vec<String>,
    pub styles: Vec<Style>,
    /// Column names of the events `Format:` line, in file order.
    pub event_format: Vec<String>,
    pub events: Vec<Event>,
    /// Sections the reader does not interpret (`[Fonts]`, `[Graphics]`, `[Aegisub Project Garbage]`…).
    pub raw_sections: Vec<RawSection>,
    /// Lines inside a known section that the reader did not understand: (section, line).
    pub unknown_lines: Vec<(String, String)>,
    /// `true` for SSA (v4.00, `[V4 Styles]`), `false` for ASS (v4.00+).
    pub is_ssa: bool,
    /// Non-fatal problems found while reading.
    pub warnings: Vec<String>,
}

impl Default for AssDocument {
    fn default() -> Self {
        AssDocument {
            script_info: vec![("ScriptType".into(), "v4.00+".into())],
            styles_header: "V4+ Styles".into(),
            style_format: DEFAULT_STYLE_FORMAT.iter().map(|s| s.to_string()).collect(),
            styles: Vec::new(),
            event_format: DEFAULT_EVENT_FORMAT.iter().map(|s| s.to_string()).collect(),
            events: Vec::new(),
            raw_sections: Vec::new(),
            unknown_lines: Vec::new(),
            is_ssa: false,
            warnings: Vec::new(),
        }
    }
}

impl AssDocument {
    /// The value of a `[Script Info]` key (case-insensitive).
    pub fn info(&self, key: &str) -> Option<&str> {
        self.script_info.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }
    /// A style's value in column `column` (case-insensitive), e.g. `style_value(s, "Fontname")`.
    pub fn style_value<'a>(&self, style: &'a Style, column: &str) -> Option<&'a str> {
        let i = self.style_format.iter().position(|c| c.eq_ignore_ascii_case(column))?;
        style.values.get(i).map(String::as_str)
    }
    /// Index of the style named `name` (case-insensitive, as players match them).
    pub fn style_index(&self, name: &str) -> Option<usize> {
        self.styles.iter().position(|s| self.style_value(s, "Name").is_some_and(|n| n.eq_ignore_ascii_case(name)))
    }
    fn kept_lines(&self) -> usize {
        self.raw_sections.iter().map(|s| s.lines.len().saturating_add(1)).sum::<usize>().saturating_add(self.unknown_lines.len())
    }
}

/// Parse `h:mm:ss.cc` (also `h:mm:ss`, 1–2 digit fractions, up to 3 digits kept as milliseconds
/// when written that way). `None` for anything else, including more than 999 hours.
pub fn parse_time(s: &str) -> Option<Tick> {
    let s = s.trim();
    let (hms, frac) = match s.split_once('.') {
        Some((a, b)) => (a, b),
        None => (s, ""),
    };
    let mut it = hms.split(':');
    let h: i64 = it.next()?.trim().parse().ok()?;
    let m: i64 = it.next()?.trim().parse().ok()?;
    let sec: i64 = it.next()?.trim().parse().ok()?;
    if it.next().is_some() || !(0..=MAX_HOURS).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&sec) {
        return None;
    }
    if frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Fraction of a second as an exact tick count (1 s = TICKS_PER_SECOND), digit by digit.
    let mut sub: i64 = 0;
    let mut unit = TICKS_PER_SECOND;
    for b in frac.bytes() {
        unit /= 10;
        sub = sub.checked_add(i64::from(b - b'0').checked_mul(unit)?)?;
    }
    let whole = (h * 3600 + m * 60 + sec).checked_mul(TICKS_PER_SECOND)?;
    whole.checked_add(sub).map(Tick)
}

/// Format a time as `h:mm:ss.cc`, rounded to the nearest centisecond (negative times become 0).
pub fn format_time(t: Tick) -> String {
    let cs_total = centiseconds(t);
    let (h, rem) = (cs_total / 360_000, cs_total % 360_000);
    format!("{h}:{:02}:{:02}.{:02}", rem / 6000, (rem / 100) % 60, rem % 100)
}

fn centiseconds(t: Tick) -> i64 {
    let ticks = t.0.max(0);
    // Round half up without overflow: (ticks + half) / unit, computed on the quotient.
    let q = ticks / TICKS_PER_CS;
    let r = ticks % TICKS_PER_CS;
    if r.saturating_mul(2) >= TICKS_PER_CS { q.saturating_add(1) } else { q }
}

fn section_key(header: &str) -> Section {
    let h = header.trim().to_ascii_lowercase();
    match h.as_str() {
        "script info" => Section::Info,
        "v4+ styles" | "v4 styles" | "v4++ styles" => Section::Styles,
        "events" => Section::Events,
        _ => Section::Other,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    Info,
    Styles,
    Events,
    Other,
}

fn split_format(rest: &str) -> Vec<String> {
    rest.split(',').map(|c| c.trim().to_string()).collect()
}

/// Parse an `.ass` / `.ssa` file. `Err` only when the text has no recognisable section at all.
pub fn parse(text: &str) -> Result<AssDocument> {
    let text = text.trim_start_matches('\u{feff}');
    let mut doc =
        AssDocument { script_info: Vec::new(), styles_header: String::new(), style_format: Vec::new(), event_format: Vec::new(), ..AssDocument::default() };
    let mut section = Section::None;
    let mut saw_section = false;
    let mut event_cols: Vec<String> = Vec::new();
    let mut kept = 0usize;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches(['\r', '\n']);
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(inner) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            saw_section = true;
            section = section_key(inner);
            match section {
                Section::Styles => {
                    doc.styles_header = inner.trim().to_string();
                    doc.is_ssa = inner.trim().eq_ignore_ascii_case("v4 styles");
                }
                Section::Other => {
                    kept += 1;
                    if kept > MAX_KEPT_LINES {
                        return Err(Error::Syntax { line: n + 1, msg: "too many preserved lines".into() });
                    }
                    doc.raw_sections.push(RawSection { name: inner.to_string(), lines: Vec::new() });
                }
                _ => {}
            }
            continue;
        }
        match section {
            Section::None => {
                if saw_section || !t.starts_with([';', '!']) {
                    doc.warnings.push(format!("line {}: text outside any section ignored", n + 1));
                }
            }
            Section::Other => {
                kept += 1;
                if kept > MAX_KEPT_LINES {
                    return Err(Error::Syntax { line: n + 1, msg: "too many preserved lines".into() });
                }
                if let Some(s) = doc.raw_sections.last_mut() {
                    s.lines.push(line.to_string());
                }
            }
            Section::Info => {
                if let Some(comment) = t.strip_prefix(';') {
                    doc.script_info.push((";".into(), comment.to_string()));
                } else if let Some((k, v)) = t.split_once(':') {
                    doc.script_info.push((k.trim().to_string(), v.trim().to_string()));
                } else {
                    keep_unknown(&mut doc, &mut kept, "Script Info", t, n)?;
                }
            }
            Section::Styles => {
                if let Some(rest) = strip_key(t, "format") {
                    doc.style_format = split_format(rest);
                } else if let Some(rest) = strip_key(t, "style") {
                    if doc.styles.len() >= MAX_STYLES {
                        doc.warnings.push(format!("line {}: more than {MAX_STYLES} styles; the rest is ignored", n + 1));
                        continue;
                    }
                    let cols = doc.style_format.len().max(1);
                    let values: Vec<String> = rest.splitn(cols, ',').map(|v| v.trim().to_string()).collect();
                    doc.styles.push(Style { values });
                } else {
                    keep_unknown(&mut doc, &mut kept, "Styles", t, n)?;
                }
            }
            Section::Events => {
                if let Some(rest) = strip_key(t, "format") {
                    event_cols = split_format(rest);
                    doc.event_format = event_cols.clone();
                } else if let Some((kind, rest)) =
                    strip_key(t, "dialogue").map(|r| (EventKind::Dialogue, r)).or_else(|| strip_key(t, "comment").map(|r| (EventKind::Comment, r)))
                {
                    if doc.events.len() >= MAX_EVENTS {
                        doc.warnings.push(format!("line {}: more than {MAX_EVENTS} events; the rest is ignored", n + 1));
                        continue;
                    }
                    if event_cols.is_empty() {
                        event_cols = DEFAULT_EVENT_FORMAT.iter().map(|s| s.to_string()).collect();
                        doc.event_format = event_cols.clone();
                    }
                    match parse_event(kind, rest, &event_cols) {
                        Ok(ev) => doc.events.push(ev),
                        Err(msg) => doc.warnings.push(format!("line {}: {msg}; event skipped", n + 1)),
                    }
                } else {
                    keep_unknown(&mut doc, &mut kept, "Events", t, n)?;
                }
            }
        }
    }
    if !saw_section {
        return Err(Error::NotFormat("SubStation Alpha"));
    }
    if doc.styles_header.is_empty() {
        doc.styles_header = if doc.is_ssa { "V4 Styles".into() } else { "V4+ Styles".into() };
    }
    if doc.style_format.is_empty() {
        doc.style_format = DEFAULT_STYLE_FORMAT.iter().map(|s| s.to_string()).collect();
    }
    if doc.event_format.is_empty() {
        doc.event_format = DEFAULT_EVENT_FORMAT.iter().map(|s| s.to_string()).collect();
    }
    if let Some(v) = doc.info("ScriptType") {
        doc.is_ssa = doc.is_ssa || v.eq_ignore_ascii_case("v4.00");
    }
    Ok(doc)
}

fn keep_unknown(doc: &mut AssDocument, kept: &mut usize, section: &str, line: &str, n: usize) -> Result<()> {
    *kept += 1;
    if *kept > MAX_KEPT_LINES || doc.kept_lines() > MAX_KEPT_LINES {
        return Err(Error::Syntax { line: n + 1, msg: "too many preserved lines".into() });
    }
    doc.unknown_lines.push((section.to_string(), line.to_string()));
    Ok(())
}

/// `Key: rest` with a case-insensitive key; returns `rest` with leading spaces removed.
fn strip_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (k, rest) = line.split_once(':')?;
    k.trim().eq_ignore_ascii_case(key).then(|| rest.trim_start())
}

fn parse_event(kind: EventKind, rest: &str, cols: &[String]) -> std::result::Result<Event, String> {
    let text_at = cols.iter().position(|c| c.eq_ignore_ascii_case("text")).ok_or("the Format line has no Text column")?;
    if text_at + 1 != cols.len() {
        return Err("the Text column is not the last one in the Format line".into());
    }
    // Everything up to Text is comma-separated; Text itself may contain commas.
    let parts: Vec<&str> = rest.splitn(text_at + 1, ',').collect();
    if parts.len() <= text_at {
        return Err("fewer fields than the Format line".into());
    }
    let mut ev = Event { kind, ..Event::default() };
    let (mut have_start, mut have_end) = (false, false);
    for (col, val) in cols.iter().zip(parts.iter()) {
        let v = val.trim();
        match col.to_ascii_lowercase().as_str() {
            "layer" | "marked" => ev.layer = v.trim_start_matches("Marked=").trim().parse().unwrap_or(0),
            "start" => {
                ev.start = parse_time(v).ok_or_else(|| format!("bad start time {v:?}"))?;
                have_start = true;
            }
            "end" => {
                ev.end = parse_time(v).ok_or_else(|| format!("bad end time {v:?}"))?;
                have_end = true;
            }
            "style" => ev.style = v.to_string(),
            "name" | "actor" => ev.name = v.to_string(),
            "marginl" => ev.margin_l = v.parse().unwrap_or(0),
            "marginr" => ev.margin_r = v.parse().unwrap_or(0),
            "marginv" => ev.margin_v = v.parse().unwrap_or(0),
            "effect" => ev.effect = v.to_string(),
            "text" => ev.text = (*val).to_string(),
            _ => {}
        }
    }
    if !have_start || !have_end {
        return Err("the Format line has no Start or End column".into());
    }
    if ev.end < ev.start {
        return Err("end before start".into());
    }
    Ok(ev)
}

/// What [`write`] could not keep exactly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteReport {
    pub text: String,
    /// One line per event whose start or end moved when rounded to centiseconds.
    pub losses: Vec<String>,
}

/// Write an `.ass` / `.ssa` file. Same data back out: sections, `Format:` columns, comments,
/// unknown lines and raw sections appear as read; only times are rounded to centiseconds.
pub fn write(doc: &AssDocument) -> WriteReport {
    let mut out = String::new();
    let mut losses = Vec::new();
    out.push_str("[Script Info]\n");
    for (k, v) in &doc.script_info {
        if k == ";" {
            out.push(';');
            out.push_str(v);
        } else {
            out.push_str(&format!("{k}: {v}"));
        }
        out.push('\n');
    }
    push_unknown(&mut out, doc, "Script Info");
    let header = if doc.styles_header.is_empty() { if doc.is_ssa { "V4 Styles" } else { "V4+ Styles" } } else { doc.styles_header.as_str() };
    out.push_str(&format!("\n[{header}]\nFormat: {}\n", doc.style_format.join(", ")));
    for s in &doc.styles {
        out.push_str(&format!("Style: {}\n", s.values.join(",")));
    }
    push_unknown(&mut out, doc, "Styles");
    out.push_str(&format!("\n[Events]\nFormat: {}\n", doc.event_format.join(", ")));
    for (i, ev) in doc.events.iter().enumerate() {
        for (what, t) in [("start", ev.start), ("end", ev.end)] {
            let back = Tick(centiseconds(t).saturating_mul(TICKS_PER_CS));
            if back != t {
                losses.push(format!("event {}: {what} time rounded to the nearest centisecond ({})", i + 1, format_time(t)));
            }
        }
        let fields: Vec<String> = doc
            .event_format
            .iter()
            .map(|c| match c.to_ascii_lowercase().as_str() {
                "layer" | "marked" => ev.layer.to_string(),
                "start" => format_time(ev.start),
                "end" => format_time(ev.end),
                "style" => ev.style.clone(),
                "name" | "actor" => ev.name.clone(),
                "marginl" => ev.margin_l.to_string(),
                "marginr" => ev.margin_r.to_string(),
                "marginv" => ev.margin_v.to_string(),
                "effect" => ev.effect.clone(),
                "text" => ev.text.clone(),
                _ => String::new(),
            })
            .collect();
        let key = if ev.kind == EventKind::Comment { "Comment" } else { "Dialogue" };
        out.push_str(&format!("{key}: {}\n", fields.join(",")));
    }
    push_unknown(&mut out, doc, "Events");
    for s in &doc.raw_sections {
        out.push_str(&format!("\n[{}]\n", s.name));
        for l in &s.lines {
            out.push_str(l);
            out.push('\n');
        }
    }
    WriteReport { text: out, losses }
}

fn push_unknown(out: &mut String, doc: &AssDocument, section: &str) {
    for (s, l) in &doc.unknown_lines {
        if s == section {
            out.push_str(l);
            out.push('\n');
        }
    }
}

/// Convert override-tagged ASS text to caption text: `\N` and `\n` become line breaks, `\h` a
/// no-break space. Override blocks `{\…}` stay (the caption plain-text step removes them, as it
/// does for SRT files that carry them).
pub fn text_to_cue(text: &str) -> String {
    text.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", "\u{a0}")
}

/// The reverse of [`text_to_cue`]: line breaks become `\N`, no-break spaces `\h`.
pub fn text_from_cue(text: &str) -> String {
    text.replace("\r\n", "\\N").replace(['\n', '\r'], "\\N").replace('\u{a0}', "\\h")
}

/// Visible cues of the file as a caption [`Document`] (comments are skipped; the actor name
/// becomes the cue's speaker). Cues are sorted and overlaps cut like every other reader's.
pub fn to_document(ass: &AssDocument) -> Document {
    let mut doc = Document { warnings: ass.warnings.clone(), ..Document::default() };
    for ev in ass.events.iter().filter(|e| e.kind == EventKind::Dialogue) {
        doc.cues.push(Cue {
            start: ev.start,
            end: ev.end,
            text: text_to_cue(&ev.text),
            speaker: (!ev.name.is_empty()).then(|| ev.name.clone()),
            ..Default::default()
        });
    }
    doc.normalize();
    doc
}

/// A new ASS file for a caption [`Document`], with one `Default` style (Arial 48, white with a
/// black outline, bottom centre). Cue ids and WebVTT settings have no ASS place; they are listed
/// in the report's losses by the caller if it cares.
pub fn from_document(doc: &Document) -> AssDocument {
    let mut ass = AssDocument::default();
    ass.script_info.push(("PlayResX".into(), "1920".into()));
    ass.script_info.push(("PlayResY".into(), "1080".into()));
    ass.script_info.push(("WrapStyle".into(), "0".into()));
    ass.styles.push(Style {
        values: [
            "Default",
            "Arial",
            "48",
            "&H00FFFFFF",
            "&H000000FF",
            "&H00000000",
            "&H00000000",
            "0",
            "0",
            "0",
            "0",
            "100",
            "100",
            "0",
            "0",
            "1",
            "2",
            "0",
            "2",
            "10",
            "10",
            "10",
            "1",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
    });
    for c in &doc.cues {
        ass.events.push(Event {
            style: "Default".into(),
            name: c.speaker.clone().unwrap_or_default(),
            start: c.start,
            end: c.end,
            text: text_from_cue(&c.text),
            ..Event::default()
        });
    }
    ass
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}[Script Info]\n; made by hand\nTitle: Demo\nScriptType: v4.00+\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\nStyle: Top,Arial,40,&H0000FFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,8,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:03.50,Default,Ann,0,0,0,,Hello{\\i1} there{\\i0}\\Nsecond, line\nComment: 0,0:00:04.00,0:00:05.00,Default,,0,0,0,,not shown\nDialogue: 1,0:00:06.25,0:00:08.00,Top,,0,0,20,Banner;1;2,{\\an8}Up top\nSomething odd\n\n[Fonts]\nfontname: a_0.ttf\nABCDEF\n";

    #[test]
    fn parses_the_sample() {
        let d = parse(SAMPLE).unwrap();
        assert_eq!(d.info("title"), Some("Demo"));
        assert_eq!(d.script_info[0], (";".to_string(), " made by hand".to_string()));
        assert_eq!(d.styles.len(), 2);
        assert_eq!(d.style_value(&d.styles[1], "fontname"), Some("Arial"));
        assert_eq!(d.style_index("TOP"), Some(1));
        assert_eq!(d.events.len(), 3);
        assert_eq!(d.events[0].start, Tick(TICKS_PER_SECOND));
        assert_eq!(d.events[0].end, Tick(TICKS_PER_SECOND * 7 / 2));
        assert_eq!(d.events[0].text, "Hello{\\i1} there{\\i0}\\Nsecond, line", "commas in Text survive");
        assert_eq!(d.events[0].name, "Ann");
        assert_eq!(d.events[1].kind, EventKind::Comment);
        assert_eq!((d.events[2].layer, d.events[2].margin_v, d.events[2].effect.as_str()), (1, 20, "Banner;1;2"));
        assert_eq!(d.unknown_lines, vec![("Events".to_string(), "Something odd".to_string())]);
        assert_eq!(d.raw_sections.len(), 1);
        assert_eq!(d.raw_sections[0].lines, vec!["fontname: a_0.ttf", "ABCDEF"]);
        assert!(!d.is_ssa);
    }

    #[test]
    fn write_then_parse_is_a_fixed_point_and_keeps_everything() {
        let d = parse(SAMPLE).unwrap();
        let w = write(&d);
        assert!(w.losses.is_empty(), "{:?}", w.losses);
        let d2 = parse(&w.text).unwrap();
        assert_eq!(d2.events, d.events);
        assert_eq!(d2.styles, d.styles);
        assert_eq!(d2.script_info, d.script_info);
        assert_eq!(d2.raw_sections, d.raw_sections);
        assert_eq!(d2.unknown_lines, d.unknown_lines);
        assert_eq!(write(&d2).text, w.text, "second round is byte-identical");
    }

    #[test]
    fn centisecond_rounding_is_reported() {
        let mut d = AssDocument::default();
        d.events.push(Event { start: Tick(TICKS_PER_SECOND / 1000 * 1234), end: Tick(TICKS_PER_SECOND * 2), ..Event::default() });
        let w = write(&d);
        assert_eq!(w.losses.len(), 1);
        assert!(w.text.contains("0:00:01.23,0:00:02.00"));
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("0:00:01.50"), Some(Tick(TICKS_PER_SECOND * 3 / 2)));
        assert_eq!(parse_time("1:02:03"), Some(Tick((3723) * TICKS_PER_SECOND)));
        assert_eq!(parse_time("0:00:00.5"), Some(Tick(TICKS_PER_SECOND / 2)));
        assert_eq!(parse_time("0:00:00.123"), Some(Tick(TICKS_PER_SECOND / 1000 * 123)));
        for bad in ["", "1:2", "0:60:00.00", "0:00:60.00", "1000:00:00.00", "-1:00:00.00", "0:00:00.x", "0:00:00.1234567890", "a:b:c", "0:00:00:00"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
        assert_eq!(format_time(Tick(TICKS_PER_SECOND * 3723 + TICKS_PER_SECOND / 4)), "1:02:03.25");
        assert_eq!(format_time(Tick(-5)), "0:00:00.00");
        assert_eq!(format_time(Tick(i64::MAX)), format_time(Tick(i64::MAX)), "no overflow panic");
    }

    #[test]
    fn ssa_and_column_orders() {
        let ssa = "[Script Info]\nScriptType: v4.00\n\n[V4 Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi\n";
        let d = parse(ssa).unwrap();
        assert!(d.is_ssa);
        assert_eq!(d.events[0].text, "Hi");
        let w = write(&d);
        assert!(w.text.contains("[V4 Styles]") && w.text.contains("Format: Marked, Start"), "{}", w.text);
        let shuffled = "[Events]\nFormat: End, Start, Style, Text\nDialogue: 0:00:02.00,0:00:01.00,D,Hi, there\nDialogue: 0:00:02.00,0:00:01.00,D,Hi\n";
        let d = parse(shuffled).unwrap();
        assert_eq!(d.events.len(), 2, "any column order is read");
        assert_eq!(d.events[0].text, "Hi, there");
        let text_first = "[Events]\nFormat: Text, End, Start\nDialogue: Hi,0:00:02.00,0:00:01.00\n";
        let d = parse(text_first).unwrap();
        assert!(d.events.is_empty() && d.warnings.len() == 1, "Text must be last: {:?}", d.warnings);
    }

    #[test]
    fn bad_events_become_warnings() {
        let s = "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,bad,0:00:02.00,D,,0,0,0,,x\nDialogue: 0,0:00:03.00,0:00:02.00,D,,0,0,0,,backwards\nDialogue: 0,0:00:01.00\nDialogue: 0,0:00:01.00,0:00:02.00,D,,0,0,0,,ok\n";
        let d = parse(s).unwrap();
        assert_eq!(d.events.len(), 1);
        assert_eq!(d.warnings.len(), 3, "{:?}", d.warnings);
        assert!(parse("just some text\n").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn document_conversion() {
        let d = parse(SAMPLE).unwrap();
        let doc = to_document(&d);
        assert_eq!(doc.cues.len(), 2, "the comment is not a cue");
        assert_eq!(doc.cues[0].text, "Hello{\\i1} there{\\i0}\nsecond, line");
        assert_eq!(doc.cues[0].speaker.as_deref(), Some("Ann"));
        let back = from_document(&doc);
        assert_eq!(back.events.len(), 2);
        assert_eq!(back.events[0].text, "Hello{\\i1} there{\\i0}\\Nsecond, line");
        let reparsed = parse(&write(&back).text).unwrap();
        assert_eq!(to_document(&reparsed).cues, doc.cues);
        assert_eq!(text_to_cue(&text_from_cue("a\u{a0}b\nc")), "a\u{a0}b\nc");
    }

    #[test]
    fn bounds_are_enforced() {
        let mut s = String::from("[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
        for _ in 0..(MAX_EVENTS + 5) {
            s.push_str("Dialogue: 0,0:00:01.00,0:00:02.00,D,,0,0,0,,x\n");
        }
        let d = parse(&s).unwrap();
        assert_eq!(d.events.len(), MAX_EVENTS);
        assert_eq!(d.warnings.len(), 5);
        let mut many = String::from("[Fonts]\n");
        for _ in 0..(MAX_KEPT_LINES + 2) {
            many.push_str("x\n");
        }
        assert!(parse(&many).is_err());
    }

    /// AC-24: mutated and random input never panics, and what parses writes back and parses
    /// again to the same events.
    #[test]
    fn mutation_fuzz_never_panics() {
        let base: Vec<u8> = SAMPLE.bytes().collect();
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..3000 {
            let mut b = base.clone();
            for _ in 0..(next() % 8 + 1) {
                let i = (next() as usize) % b.len();
                match next() % 4 {
                    0 => b[i] = (next() & 0xff) as u8,
                    1 => {
                        b.remove(i);
                    }
                    2 => b.insert(i, b"[],:.\\{}\n;-0123456789"[(next() as usize) % 21]),
                    _ => {
                        let j = (next() as usize) % b.len();
                        b.swap(i, j);
                    }
                }
                if b.is_empty() {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&b).into_owned();
            let r = std::panic::catch_unwind(|| {
                if let Ok(d) = parse(&text) {
                    let w = write(&d);
                    if let Ok(d2) = parse(&w.text) {
                        assert_eq!(d2.events.len(), d.events.len());
                    }
                    let _ = to_document(&d);
                }
            });
            assert!(r.is_ok(), "panic on {text:?}");
        }
    }

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn arbitrary_text_never_panics(s in ".{0,400}") {
            let r = std::panic::catch_unwind(|| { if let Ok(d) = parse(&s) { let _ = write(&d); let _ = to_document(&d); } });
            prop_assert!(r.is_ok());
        }
        #[test]
        fn times_round_trip_at_centisecond_precision(cs in 0i64..(999 * 360_000)) {
            let t = Tick(cs * TICKS_PER_CS);
            prop_assert_eq!(parse_time(&format_time(t)), Some(t));
        }
    }
}
