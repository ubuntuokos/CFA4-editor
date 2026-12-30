//! ASS ↔ [`CaptionTrack`]: the file's styles, script info and unknown lines live in the track's
//! [`NamedStyle`]s and [`ExtraStore`], so a track written back as ASS keeps what the model has no
//! field for (AC-02). Style colours, size, alignment, outline and margin are mapped to the model
//! style; the other style columns, the column order, raw sections and unknown lines are kept as
//! tagged lines in `ExtraStore::ass_unknown_lines` (`@@…`) and put back on write.

use crate::ass::{AssDocument, Event, EventKind, RawSection, Style};
use cfa4_project::caption_model::MAX_WORD_TIMES;
use cfa4_project::{Caption, CaptionAlign, CaptionAnchor, CaptionFormat, CaptionStyle, CaptionTrack, ClipId, ExtraStore, NamedStyle, TrackId, WordTime};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const T_STYLE: &str = "@@style:";
const T_STYLE_FORMAT: &str = "@@style-format:";
const T_EVENT_FORMAT: &str = "@@event-format:";
const T_UNKNOWN: &str = "@@unknown:";
const T_SECTION: &str = "@@section:";
const T_RAW: &str = "@@raw:";
const T_HEADER: &str = "@@styles-header:";

/// `&HAABBGGRR` / `&HBBGGRR` / decimal to `[r, g, b, a]` (ASS alpha 0 = opaque).
pub fn parse_colour(s: &str) -> Option<[u8; 4]> {
    let t = s.trim();
    let v: u32 = if let Some(h) = t.strip_prefix("&H").or_else(|| t.strip_prefix("&h")) {
        u32::from_str_radix(h.trim_end_matches('&'), 16).ok()?
    } else if let Some(h) = t.strip_prefix("0x") {
        u32::from_str_radix(h, 16).ok()?
    } else {
        t.parse::<i64>().ok().map(|n| n as u32)?
    };
    let [aa, bb, gg, rr] = v.to_be_bytes();
    Some([rr, gg, bb, 255 - aa])
}

/// `[r, g, b, a]` to `&HAABBGGRR`.
pub fn format_colour(c: [u8; 4]) -> String {
    format!("&H{:02X}{:02X}{:02X}{:02X}", 255 - c[3], c[2], c[1], c[0])
}

fn num(s: Option<&str>, default: f32, lo: f32, hi: f32) -> f32 {
    s.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(lo, hi)).unwrap_or(default)
}

fn fmt_num(v: f32) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

fn style_from_ass(doc: &AssDocument, s: &Style) -> NamedStyle {
    let g = |c: &str| doc.style_value(s, c);
    let base = CaptionStyle::default();
    let align = g("Alignment").and_then(|a| a.trim().parse::<u8>().ok()).unwrap_or(2);
    // SSA used a different alignment encoding (1 left, 2 centre, 3 right, +4 top, +8 middle).
    let (h, v) = if doc.is_ssa {
        (
            match align & 3 {
                1 => CaptionAlign::Left,
                3 => CaptionAlign::Right,
                _ => CaptionAlign::Center,
            },
            if align & 4 != 0 {
                CaptionAnchor::Top
            } else if align & 8 != 0 {
                CaptionAnchor::Middle
            } else {
                CaptionAnchor::Bottom
            },
        )
    } else {
        (
            match (align.max(1) - 1) % 3 {
                0 => CaptionAlign::Left,
                2 => CaptionAlign::Right,
                _ => CaptionAlign::Center,
            },
            match (align.max(1) - 1) / 3 {
                1 => CaptionAnchor::Middle,
                2 => CaptionAnchor::Top,
                _ => CaptionAnchor::Bottom,
            },
        )
    };
    let border_box = g("BorderStyle").is_some_and(|b| b.trim() == "3");
    let back = g("BackColour").and_then(parse_colour);
    let outline = num(g("Outline"), 0.0, 0.0, 1000.0);
    NamedStyle {
        name: g("Name").unwrap_or("Default").to_string(),
        style: CaptionStyle {
            font_style: Default::default(),
            font: g("Fontname").filter(|f| !f.is_empty()).map(str::to_string).unwrap_or(base.font),
            size: num(g("Fontsize"), base.size, 1.0, 1000.0),
            color: g("PrimaryColour").and_then(parse_colour).unwrap_or(base.color),
            background: border_box,
            background_color: if border_box {
                g("OutlineColour").and_then(parse_colour).or(back).unwrap_or(base.background_color)
            } else {
                back.unwrap_or(base.background_color)
            },
            align: h,
            anchor: v,
            margin: (num(g("MarginV"), 0.0, 0.0, 10_000.0) / 1080.0).clamp(0.0, 0.5),
            line_spacing: base.line_spacing,
            outline,
            outline_color: g("OutlineColour").and_then(parse_colour).unwrap_or(base.outline_color),
        },
    }
}

/// The values of one `Style:` line for `ns`, starting from `raw` (the file's own columns) so
/// columns the model does not map are written back unchanged.
fn style_values(format: &[String], raw: Option<&[String]>, ns: &NamedStyle, ssa: bool) -> Vec<String> {
    let st = &ns.style;
    let a = match (st.align, st.anchor) {
        (h, v) if ssa => {
            (match h {
                CaptionAlign::Left => 1,
                CaptionAlign::Center => 2,
                CaptionAlign::Right => 3,
            }) + match v {
                CaptionAnchor::Top => 4,
                CaptionAnchor::Middle => 8,
                CaptionAnchor::Bottom => 0,
            }
        }
        (h, v) => {
            (match v {
                CaptionAnchor::Bottom => 0,
                CaptionAnchor::Middle => 3,
                CaptionAnchor::Top => 6,
            }) + match h {
                CaptionAlign::Left => 1,
                CaptionAlign::Center => 2,
                CaptionAlign::Right => 3,
            }
        }
    };
    format
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let kept = raw.and_then(|r| r.get(i)).cloned();
            match c.to_ascii_lowercase().as_str() {
                "name" => ns.name.clone(),
                "fontname" => st.font.clone(),
                "fontsize" => fmt_num(st.size),
                "primarycolour" => format_colour(st.color),
                "backcolour" if !st.background => format_colour(st.background_color),
                "outlinecolour" => format_colour(if st.background { st.background_color } else { st.outline_color }),
                "borderstyle" => (if st.background { "3" } else { "1" }).to_string(),
                "outline" => fmt_num(st.outline),
                "alignment" => a.to_string(),
                "marginv" => format!("{}", (st.margin * 1080.0).round() as i64),
                _ => kept.unwrap_or_else(|| default_for(c)),
            }
        })
        .collect()
}

fn default_for(col: &str) -> String {
    match col.to_ascii_lowercase().as_str() {
        "secondarycolour" => "&H000000FF".into(),
        "backcolour" => "&H00000000".into(),
        "scalex" | "scaley" => "100".into(),
        "marginl" | "marginr" => "10".into(),
        "encoding" => "1".into(),
        "name" => "Default".into(),
        "fontname" => "Arial".into(),
        _ => "0".into(),
    }
}

/// A caption track from a parsed ASS file. Ids come from `alloc`; every cue gets its style name,
/// layer and actor. Items over the store limit are dropped with a warning in the returned list.
pub fn track_from_ass(ass: &AssDocument, id: TrackId, name: &str, alloc: &mut dyn FnMut() -> u64) -> (CaptionTrack, Vec<String>) {
    let mut warnings = ass.warnings.clone();
    let mut t = CaptionTrack::new(id, name.to_string(), CaptionFormat::Subtitle);
    let mut extra = ExtraStore::default();
    let push = |extra: &mut ExtraStore, line: String, warnings: &mut Vec<String>| {
        if let Err(e) = extra.try_push_unknown_line(line) {
            warnings.push(format!("ASS: {e}; some preserved lines were dropped"));
        }
    };
    for (k, v) in &ass.script_info {
        if let Err(e) = extra.try_push_script_info(k.clone(), v.clone()) {
            warnings.push(format!("ASS: {e}; some script info was dropped"));
            break;
        }
    }
    push(&mut extra, format!("{T_STYLE_FORMAT}{}", ass.style_format.join(",")), &mut warnings);
    push(&mut extra, format!("{T_EVENT_FORMAT}{}", ass.event_format.join(",")), &mut warnings);
    push(&mut extra, format!("{T_HEADER}{}", ass.styles_header), &mut warnings);
    for s in &ass.styles {
        push(&mut extra, format!("{T_STYLE}{}", s.values.join(",")), &mut warnings);
    }
    for (sec, line) in &ass.unknown_lines {
        push(&mut extra, format!("{T_UNKNOWN}{sec}\u{1f}{line}"), &mut warnings);
    }
    for sec in &ass.raw_sections {
        push(&mut extra, format!("{T_SECTION}{}", sec.name), &mut warnings);
        for l in &sec.lines {
            push(&mut extra, format!("{T_RAW}{l}"), &mut warnings);
        }
    }
    t.extra = extra;
    t.styles = ass.styles.iter().map(|s| style_from_ass(ass, s)).collect();
    if let Some(first) = t.styles.first() {
        t.style = first.style.clone();
    }
    let mut seen = std::collections::HashSet::new();
    t.styles.retain(|s| seen.insert(s.name.to_ascii_lowercase()));
    // Typesetting files overlap events; a caption track holds sequential cues, so overlaps are
    // cut like every other reader does (the later event wins) and reported.
    let mut evs: Vec<&Event> = ass.events.iter().filter(|e| e.kind == EventKind::Dialogue && e.end > e.start).collect();
    evs.sort_by_key(|e| (e.start, e.end));
    let mut spans: Vec<(Tick, Tick, &Event)> = Vec::with_capacity(evs.len());
    let mut cut = 0usize;
    for e in evs {
        let mut start = e.start;
        if let Some(prev) = spans.last_mut()
            && start < prev.1
        {
            cut += 1;
            if start > prev.0 {
                prev.1 = start;
            } else {
                start = prev.1;
            }
        }
        if e.end > start {
            spans.push((start, e.end, e));
        }
    }
    if cut > 0 {
        warnings.push(format!("ASS: {cut} overlapping events were cut to fit a sequential caption track"));
    }
    t.captions = spans
        .into_iter()
        .map(|(start, end, e)| {
            let mut c = Caption {
                id: ClipId(alloc()),
                start,
                duration: end - start,
                text: crate::ass::text_to_cue(&e.text),
                speaker: (!e.name.is_empty()).then(|| e.name.clone()),
                cue_id: None,
                settings: String::new(),
                ext: Default::default(),
            };
            c.ext.cue_uuid = cfa4_project::new_cue_uuid();
            c.ext.word_times = karaoke_word_times(&e.text);
            // the cue may have been cut (overlap) or started later than the event: words stay
            // offsets from the cue start, clipped to the cue
            c.ext.clip_words(start - e.start, end - start);
            c.ext.style_name = t.styles.iter().find(|s| s.name.eq_ignore_ascii_case(&e.style)).map(|s| s.name.clone());
            c.ext.layer = e.layer;
            c
        })
        .collect();
    t.sort();
    (t, warnings)
}

/// Syllable times of an event text from its karaoke tags (`\k`, `\K`, `\kf`, `\ko`, in
/// centiseconds): offsets from the start of the event, one per syllable with a duration, in order.
/// Empty when the text has no karaoke tag. At most [`MAX_WORD_TIMES`] syllables are read.
pub fn karaoke_word_times(text: &str) -> Vec<WordTime> {
    // one centisecond in ticks
    const CS: i64 = TICKS_PER_SECOND / 100;
    let mut out = Vec::new();
    let mut at: i64 = 0;
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        for piece in after[..close].split('\\').skip(1) {
            // `\kf50`, `\ko50`, `\K50`, `\k50`; `\kt` and every other tag are not syllables
            let digits = match piece.as_bytes() {
                [b'k', b'f' | b'o', ..] => &piece[2..],
                [b'K' | b'k', ..] => &piece[1..],
                _ => continue,
            };
            let n: String = digits.trim_start().chars().take_while(char::is_ascii_digit).take(9).collect();
            let Ok(cs) = n.parse::<i64>() else { continue };
            let len = cs.saturating_mul(CS);
            let end = at.saturating_add(len);
            if len > 0 && out.len() < MAX_WORD_TIMES {
                out.push(WordTime { start: Tick(at), end: Tick(end), confidence: 1.0 });
            }
            at = end;
        }
        rest = &after[close + 1..];
    }
    out
}

/// An ASS file for `t`: script info, style columns, raw sections and unknown lines come back from
/// the track's store; times are exact ticks (rounded to centiseconds by [`crate::ass::write`]).
pub fn ass_from_track(t: &CaptionTrack, offset: Tick) -> AssDocument {
    let mut ass = AssDocument::default();
    let mut raw_styles: Vec<Vec<String>> = Vec::new();
    let has_info = !t.extra.ass_script_info.is_empty();
    if has_info {
        ass.script_info = t.extra.ass_script_info.clone();
    } else {
        ass.script_info.push(("PlayResX".into(), "1920".into()));
        ass.script_info.push(("PlayResY".into(), "1080".into()));
        ass.script_info.push(("WrapStyle".into(), "0".into()));
    }
    for l in &t.extra.ass_unknown_lines {
        if let Some(r) = l.strip_prefix(T_STYLE_FORMAT) {
            ass.style_format = r.split(',').map(str::to_string).filter(|c| !c.is_empty()).collect();
        } else if let Some(r) = l.strip_prefix(T_EVENT_FORMAT) {
            let cols: Vec<String> = r.split(',').map(str::to_string).filter(|c| !c.is_empty()).collect();
            if !cols.is_empty() {
                ass.event_format = cols;
            }
        } else if let Some(r) = l.strip_prefix(T_HEADER) {
            ass.styles_header = r.to_string();
            ass.is_ssa = r.eq_ignore_ascii_case("v4 styles");
        } else if let Some(r) = l.strip_prefix(T_STYLE) {
            raw_styles.push(r.split(',').map(str::to_string).collect());
        } else if let Some(r) = l.strip_prefix(T_UNKNOWN) {
            if let Some((s, line)) = r.split_once('\u{1f}') {
                ass.unknown_lines.push((s.to_string(), line.to_string()));
            }
        } else if let Some(r) = l.strip_prefix(T_SECTION) {
            ass.raw_sections.push(RawSection { name: r.to_string(), lines: Vec::new() });
        } else if let Some(r) = l.strip_prefix(T_RAW)
            && let Some(s) = ass.raw_sections.last_mut()
        {
            s.lines.push(r.to_string());
        }
    }
    if ass.style_format.is_empty() {
        ass.style_format = crate::ass::DEFAULT_STYLE_FORMAT.iter().map(|s| s.to_string()).collect();
    }
    let name_col = ass.style_format.iter().position(|c| c.eq_ignore_ascii_case("name"));
    let named: Vec<NamedStyle> = if t.styles.is_empty() { vec![NamedStyle { name: "Default".into(), style: t.style.clone() }] } else { t.styles.clone() };
    for ns in &named {
        let raw = name_col.and_then(|i| raw_styles.iter().find(|r| r.get(i).is_some_and(|n| n.eq_ignore_ascii_case(&ns.name)))).map(Vec::as_slice);
        ass.styles.push(Style { values: style_values(&ass.style_format, raw, ns, ass.is_ssa) });
    }
    for c in t.captions.iter().filter(|c| c.end() > offset) {
        ass.events.push(Event {
            kind: EventKind::Dialogue,
            layer: c.ext.layer,
            start: (c.start - offset).max(Tick::ZERO),
            end: c.end() - offset,
            style: c
                .ext
                .style_name
                .clone()
                .filter(|n| named.iter().any(|s| &s.name == n))
                .unwrap_or_else(|| named.first().map(|s| s.name.clone()).unwrap_or_default()),
            name: c.speaker.clone().unwrap_or_default(),
            margin_l: 0,
            margin_r: 0,
            margin_v: 0,
            effect: String::new(),
            text: crate::ass::text_from_cue(&c.text),
        });
    }
    ass
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[Script Info]\nTitle: T\nScriptType: v4.00+\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,-1,0,0,0,100,100,0,0,1,2,1,8,10,10,30,1\nStyle: Sign,Courier,30,&H0000FFFF,&H000000FF,&H00000000,&H00000000,0,1,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 1,0:00:01.00,0:00:02.50,Default,Bob,0,0,0,,Hello\\Nworld\nDialogue: 0,0:00:03.00,0:00:04.00,Sign,,0,0,0,,Sign\n\n[Fonts]\nfontname: x.ttf\n";

    fn alloc() -> impl FnMut() -> u64 {
        let mut n = 0;
        move || {
            n += 1;
            n
        }
    }

    #[test]
    fn colours_round_trip() {
        assert_eq!(parse_colour("&H00FFFFFF"), Some([255, 255, 255, 255]));
        assert_eq!(parse_colour("&H80112233"), Some([0x33, 0x22, 0x11, 127]));
        assert_eq!(format_colour([0x33, 0x22, 0x11, 127]), "&H80112233");
        assert_eq!(parse_colour("junk"), None);
    }

    #[test]
    fn track_keeps_styles_info_and_raw_sections() {
        let ass = crate::ass::parse(SAMPLE).unwrap();
        let (t, w) = track_from_ass(&ass, TrackId(1), "S", &mut alloc());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(t.styles.len(), 2);
        assert_eq!(t.styles[0].style.anchor, CaptionAnchor::Top);
        assert_eq!(t.styles[1].style.anchor, CaptionAnchor::Middle);
        assert_eq!(t.captions.len(), 2);
        assert_eq!(t.captions[0].ext.layer, 1);
        assert_eq!(t.captions[0].ext.style_name.as_deref(), Some("Default"));
        assert_eq!(t.captions[0].speaker.as_deref(), Some("Bob"));
        assert!(t.check_model().is_ok());
        let back = ass_from_track(&t, Tick::ZERO);
        let out = crate::ass::write(&back).text;
        let again = crate::ass::parse(&out).unwrap();
        assert_eq!(again.script_info, ass.script_info);
        assert_eq!(again.style_format, ass.style_format);
        assert_eq!(again.styles, ass.styles, "unmapped columns (bold, italic, shadow…) survive");
        assert_eq!(again.raw_sections, ass.raw_sections);
        assert_eq!(again.events.len(), 2);
        assert_eq!(again.events[0].text, ass.events[0].text);
        assert_eq!(again.events[0].layer, 1);
        assert_eq!(again.events[0].style, "Default");
    }

    #[test]
    fn overlapping_events_are_cut_and_reported() {
        let text = SAMPLE.replace("0:00:03.00,0:00:04.00", "0:00:02.00,0:00:04.00");
        let ass = crate::ass::parse(&text).unwrap();
        let (t, w) = track_from_ass(&ass, TrackId(1), "S", &mut alloc());
        assert!(w.iter().any(|m| m.contains("overlapping")), "{w:?}");
        assert!(t.check().is_ok(), "{:?}", t.check());
        assert_eq!(t.captions.len(), 2);
    }

    #[test]
    fn plain_track_gets_a_default_style() {
        let mut t = CaptionTrack::new(TrackId(1), "S".into(), CaptionFormat::Subtitle);
        t.captions.push(Caption {
            id: ClipId(1),
            start: Tick(0),
            duration: Tick(crate::TICKS_PER_MS * 1000),
            text: "a\nb".into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
        let out = crate::ass::write(&ass_from_track(&t, Tick::ZERO)).text;
        let back = crate::ass::parse(&out).unwrap();
        assert_eq!(back.styles.len(), 1);
        assert_eq!(back.events[0].text, "a\\Nb");
    }

    #[test]
    fn hostile_values_do_not_panic() {
        let mut ass = crate::ass::parse(SAMPLE).unwrap();
        for s in &mut ass.styles {
            for v in &mut s.values {
                *v = "NaN".into();
            }
        }
        let (t, _) = track_from_ass(&ass, TrackId(1), "S", &mut alloc());
        assert!(t.styles.iter().all(|s| s.style.size.is_finite() && s.style.margin.is_finite()));
        let _ = ass_from_track(&t, Tick::ZERO);
    }

    #[test]
    fn imported_cues_get_distinct_uuids_and_karaoke_word_times() {
        let text = SAMPLE.replace("Hello\\Nworld", "{\\k50}Hel{\\kf25}lo {\\ko0}{\\K100}world");
        let ass = crate::ass::parse(&text).unwrap();
        let mut n = 0;
        let (t, _) = track_from_ass(&ass, TrackId(1), "t", &mut || {
            n += 1;
            n
        });
        let ids: std::collections::HashSet<_> = t.captions.iter().map(|c| c.ext.cue_uuid.clone()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.iter().all(|i| !i.is_empty()));
        let cs = TICKS_PER_SECOND / 100;
        let w = &t.captions[0].ext.word_times;
        // the zero-length `\ko0` makes no syllable; the cue is 1.5 s long, so the last one is cut at 1.5 s
        assert_eq!(w.len(), 3);
        assert_eq!((w[0].start, w[0].end), (Tick::ZERO, Tick(cs * 50)));
        assert_eq!((w[1].start, w[1].end), (Tick(cs * 50), Tick(cs * 75)));
        assert_eq!((w[2].start, w[2].end), (Tick(cs * 75), Tick(cs * 150)));
        assert!(t.captions[1].ext.word_times.is_empty());
        assert!(t.captions[0].ext.check("c").is_ok());
    }

    #[test]
    fn karaoke_reader_ignores_other_tags_and_hostile_numbers() {
        assert!(karaoke_word_times("plain {\\an8\\kt50\\fad(1,2)} text").is_empty());
        assert!(karaoke_word_times("{\\k}{\\kfx}{\\k99999999999999999999}").len() <= 1);
        assert_eq!(karaoke_word_times("{\\k10}a{\\k20}b").len(), 2);
        assert!(karaoke_word_times("{\\k10").is_empty(), "unclosed block");
        let many = "{\\k1}".repeat(MAX_WORD_TIMES + 50);
        assert_eq!(karaoke_word_times(&many).len(), MAX_WORD_TIMES);
    }
}
