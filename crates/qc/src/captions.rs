//! Caption (subtitle) quality control (plan CFA4-TV-EDITING-STUDIO-001, TV-02): timing and layout
//! rules checked on a parsed [`cfa4_captions::Document`]. Rule-based, no recognition involved.
//!
//! The defaults follow public broadcast and streaming guidance (reading speed 17 characters per
//! second, 42 characters per line, two lines, 0.83 s to 7 s on screen); every limit is a field, so
//! a profile can set its own. The check never changes the document.

use cfa4_captions::{Cue, Document};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde::Serialize;

/// Limits of the rules. Times are in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLimits {
    pub min_duration_ms: u32,
    pub max_duration_ms: u32,
    /// Characters per second a reader can follow.
    pub max_chars_per_second: f64,
    pub max_chars_per_line: u32,
    pub max_lines: u32,
}

impl Default for CaptionLimits {
    fn default() -> Self {
        CaptionLimits { min_duration_ms: 833, max_duration_ms: 7000, max_chars_per_second: 17.0, max_chars_per_line: 42, max_lines: 2 }
    }
}

/// The rule a finding belongs to; the strings are stable (report format).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rule {
    #[serde(rename = "captions.empty")]
    Empty,
    #[serde(rename = "captions.order")]
    Order,
    #[serde(rename = "captions.overlap")]
    Overlap,
    #[serde(rename = "captions.duration")]
    Duration,
    #[serde(rename = "captions.readingSpeed")]
    ReadingSpeed,
    #[serde(rename = "captions.lineLength")]
    LineLength,
    #[serde(rename = "captions.lineCount")]
    LineCount,
}

/// One finding, at a cue.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CaptionFinding {
    pub rule: Rule,
    /// Cue number, from 0.
    pub cue: usize,
    pub start: i64,
    pub end: i64,
    pub measured: f64,
    pub limit: f64,
    pub message: String,
}

/// The result: findings and what was looked at.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct CaptionReport {
    pub cues: usize,
    pub findings: Vec<CaptionFinding>,
}

/// Visible text: inline tags (`<i>`, `<c.red>`, `{\an8}`) removed.
fn visible(text: &str) -> String {
    let (mut out, mut angle, mut brace) = (String::new(), false, false);
    for ch in text.chars() {
        match ch {
            '<' => angle = true,
            '>' if angle => angle = false,
            '{' => brace = true,
            '}' if brace => brace = false,
            c if !angle && !brace => out.push(c),
            _ => {}
        }
    }
    out
}

fn ms(t: Tick) -> f64 {
    t.0 as f64 * 1000.0 / TICKS_PER_SECOND as f64
}

fn finding(rule: Rule, i: usize, c: &Cue, measured: f64, limit: f64, message: String) -> CaptionFinding {
    CaptionFinding { rule, cue: i, start: c.start.0, end: c.end.0, measured, limit, message }
}

/// Check a document against `limits`.
pub fn check(doc: &Document, limits: &CaptionLimits) -> CaptionReport {
    let mut rep = CaptionReport { cues: doc.cues.len(), findings: Vec::new() };
    for (i, c) in doc.cues.iter().enumerate() {
        let text = visible(&c.text);
        let lines: Vec<&str> = text.lines().collect();
        if text.trim().is_empty() {
            rep.findings.push(finding(Rule::Empty, i, c, 0.0, 1.0, "cue without visible text".into()));
        }
        if c.end <= c.start {
            rep.findings.push(finding(Rule::Order, i, c, ms(c.end) - ms(c.start), 0.0, "cue ends before or when it starts".into()));
            continue;
        }
        if let Some(next) = doc.cues.get(i + 1) {
            if next.start < c.start {
                rep.findings.push(finding(Rule::Order, i + 1, next, ms(next.start) - ms(c.start), 0.0, "cue starts before the one before it".into()));
            } else if next.start < c.end {
                rep.findings.push(finding(
                    Rule::Overlap,
                    i,
                    c,
                    ms(c.end) - ms(next.start),
                    0.0,
                    format!("overlaps cue {} by {:.0} ms", i + 1, ms(c.end) - ms(next.start)),
                ));
            }
        }
        let dur = ms(Tick(c.end.0 - c.start.0));
        if dur < f64::from(limits.min_duration_ms) {
            rep.findings.push(finding(
                Rule::Duration,
                i,
                c,
                dur,
                f64::from(limits.min_duration_ms),
                format!("on screen {dur:.0} ms, shorter than {} ms", limits.min_duration_ms),
            ));
        } else if dur > f64::from(limits.max_duration_ms) {
            rep.findings.push(finding(
                Rule::Duration,
                i,
                c,
                dur,
                f64::from(limits.max_duration_ms),
                format!("on screen {dur:.0} ms, longer than {} ms", limits.max_duration_ms),
            ));
        }
        let chars = lines.iter().map(|l| l.trim().chars().count()).sum::<usize>() as f64;
        let cps = chars / (dur / 1000.0);
        if cps > limits.max_chars_per_second {
            rep.findings.push(finding(
                Rule::ReadingSpeed,
                i,
                c,
                cps,
                limits.max_chars_per_second,
                format!("{cps:.1} characters per second, over {}", limits.max_chars_per_second),
            ));
        }
        if lines.len() as u32 > limits.max_lines {
            rep.findings.push(finding(
                Rule::LineCount,
                i,
                c,
                lines.len() as f64,
                f64::from(limits.max_lines),
                format!("{} lines, over {}", lines.len(), limits.max_lines),
            ));
        }
        if let Some(longest) = lines.iter().map(|l| l.trim().chars().count()).max()
            && longest as u32 > limits.max_chars_per_line
        {
            rep.findings.push(finding(
                Rule::LineLength,
                i,
                c,
                longest as f64,
                f64::from(limits.max_chars_per_line),
                format!("a line of {longest} characters, over {}", limits.max_chars_per_line),
            ));
        }
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(s_ms: i64, e_ms: i64, text: &str) -> Cue {
        let t = |m: i64| Tick(m * TICKS_PER_SECOND / 1000);
        Cue { start: t(s_ms), end: t(e_ms), text: text.into(), ..Cue::default() }
    }
    fn rules(d: &Document) -> Vec<(Rule, usize)> {
        check(d, &CaptionLimits::default()).findings.iter().map(|f| (f.rule, f.cue)).collect()
    }

    #[test]
    fn clean_document_has_no_findings() {
        let d = Document { cues: vec![cue(0, 2000, "Hello there."), cue(2100, 4500, "<i>Second</i>\nline")], ..Default::default() };
        assert!(rules(&d).is_empty());
    }

    #[test]
    fn every_rule_fires() {
        let long = "x".repeat(50);
        let d = Document {
            cues: vec![
                cue(0, 300, "Short"),                          // 0: too short
                cue(1000, 9000, "Long on screen"),             // 1: too long
                cue(9500, 10_000 + 1000, "a\nb\nc"),           // 2: three lines
                cue(11_000, 13_000, &long),                    // 3: line length + reading speed
                cue(12_500, 15_000, "overlaps the one above"), // 4: overlap on 3
                cue(16_000, 16_000, ""),                       // 5: empty and zero length
            ],
            ..Default::default()
        };
        let r = rules(&d);
        for want in [
            (Rule::Duration, 0),
            (Rule::Duration, 1),
            (Rule::LineCount, 2),
            (Rule::LineLength, 3),
            (Rule::ReadingSpeed, 3),
            (Rule::Overlap, 3),
            (Rule::Empty, 5),
            (Rule::Order, 5),
        ] {
            assert!(r.contains(&want), "missing {want:?} in {r:?}");
        }
    }

    #[test]
    fn tags_do_not_count() {
        assert_eq!(visible("<i>Hi</i> {\\an8}there"), "Hi there");
    }

    #[test]
    fn empty_document_is_clean() {
        assert_eq!(check(&Document::default(), &CaptionLimits::default()), CaptionReport::default());
    }
}
