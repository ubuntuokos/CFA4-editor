// SPDX-License-Identifier: GPL-3.0-or-later
//! The format requirements of a `cfa4-qc-profile/2` file: `[target]` (container, video, audio,
//! loudness) and `[tolerance]`.
//!
//! The sections do not add a second verdict logic. Loading a profile turns them into the
//! `[checks."…"]` rows the evaluator already knows (`pass` inside: PASS, inside `accept`: WARN,
//! outside: FAIL, nothing measurable: NOT_RUN), see [`crate::profile::QcProfile`]; the four
//! format checks (`probe.container`, `probe.videoFormat`, `probe.colorTarget`,
//! `probe.audioFormat`) read the [`Target`] through the functions below.
//!
//! Every list and number comes from a file: lists are bounded, numbers are finite, and an
//! unreadable pixel format label is "unknown" (NOT_RUN), never a guess.

use cfa4_media::{AudioStreamInfo, MediaInfo, VideoStreamInfo};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::expect::label_matches;
use crate::profile::Bounds;

/// Most entries of one list in a profile.
pub const MAX_LIST: usize = 32;
/// Longest label in a list.
pub const MAX_LABEL: usize = 64;
/// Longest `source` text of a target.
pub const MAX_SOURCE: usize = 512;

/// Bounds that grade a number: inside `pass` is PASS, inside `accept` only is WARN.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    #[serde(default)]
    pub pass: Bounds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<Bounds>,
}

/// A list of allowed values: `pass` is PASS, `accept` is WARN, anything else FAIL.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de>"))]
pub struct Choice<T> {
    #[serde(default)]
    pub pass: Vec<T>,
    #[serde(default)]
    pub accept: Vec<T>,
}

/// How a check grades one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Pass,
    Warn,
    Fail,
}

impl Levels {
    pub fn grade(&self, v: f64) -> Grade {
        if self.pass.contains(v) {
            Grade::Pass
        } else if self.accept.as_ref().is_some_and(|a| a.contains(v)) {
            Grade::Warn
        } else {
            Grade::Fail
        }
    }

    fn validate(&self, what: &str) -> Result<(), String> {
        self.pass.validate().map_err(|e| format!("{what}: {e}"))?;
        if let Some(a) = &self.accept {
            a.validate().map_err(|e| format!("{what}: {e}"))?;
            if !self.pass.within(a) {
                return Err(format!("{what}: `pass` must lie inside `accept`"));
            }
        }
        Ok(())
    }
}

impl<T: PartialEq> Choice<T> {
    pub fn grade(&self, v: &T) -> Grade {
        if self.pass.contains(v) {
            Grade::Pass
        } else if self.accept.contains(v) {
            Grade::Warn
        } else {
            Grade::Fail
        }
    }

    fn validate(&self, what: &str) -> Result<(), String> {
        if self.pass.is_empty() && self.accept.is_empty() {
            return Err(format!("{what}: no allowed value"));
        }
        if self.pass.len() > MAX_LIST || self.accept.len() > MAX_LIST {
            return Err(format!("{what}: more than {MAX_LIST} entries"));
        }
        Ok(())
    }
}

/// Whether a picture may, must or must not carry alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alpha {
    #[default]
    Ignore,
    Forbid,
    Require,
}

/// Allowed colour descriptions, compared case-insensitively with the stream's (`bt709`, `pq`,
/// `hlg`, `limited`, `full`, …). An empty list is not checked.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorTarget {
    #[serde(default)]
    pub primaries: Vec<String>,
    #[serde(default)]
    pub transfer: Vec<String>,
    #[serde(default)]
    pub matrix: Vec<String>,
    #[serde(default)]
    pub range: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerTarget {
    /// Start of the container label (`Matroska`, `QuickTime`), case-insensitive.
    pub allow: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoTarget {
    /// Start of the codec label (`FFV1`, `Apple ProRes`), case-insensitive.
    #[serde(default)]
    pub codec: Vec<String>,
    #[serde(default)]
    pub width: Option<Levels>,
    #[serde(default)]
    pub height: Option<Levels>,
    #[serde(default)]
    pub bit_depth: Option<Levels>,
    /// `4:2:0`, `4:2:2`, `4:4:4`, `4:0:0`.
    #[serde(default)]
    pub chroma: Option<Choice<String>>,
    #[serde(default)]
    pub alpha: Alpha,
    #[serde(default)]
    pub color: Option<ColorTarget>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioTarget {
    #[serde(default)]
    pub codec: Vec<String>,
    #[serde(default)]
    pub sample_rate: Option<Choice<u32>>,
    #[serde(default)]
    pub bit_depth: Option<Levels>,
    #[serde(default)]
    pub channels: Option<Levels>,
}

/// Loudness goals, only when the user asks: they become the bounds of `audio.truePeak` and
/// `audio.loudness`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoudnessTarget {
    #[serde(default)]
    pub true_peak_max: Option<f64>,
    #[serde(default)]
    pub integrated: Option<Levels>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(default)]
    pub container: Option<ContainerTarget>,
    #[serde(default)]
    pub video: Option<VideoTarget>,
    #[serde(default)]
    pub audio: Option<AudioTarget>,
    #[serde(default)]
    pub loudness: Option<LoudnessTarget>,
    /// Where the requirements come from (a document, a web page). Without it the target is CFA4's
    /// own default and says nothing about what a platform or a broadcaster accepts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The day `source` was last checked, `YYYY-MM-DD`. Given together with `source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<String>,
}

/// A tolerance in milliseconds: `pass` and `accept` are the largest absolute differences.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MsTolerance {
    pub pass: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<f64>,
}

/// What an unexpected stream (audio track or subtitle beyond the render plan) does to the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamPolicy {
    Fail,
    Warn,
    Ignore,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tolerance {
    /// Decode errors allowed. Only `0` is supported: the full decode has to be clean.
    #[serde(default)]
    pub decode_errors: Option<u32>,
    /// Largest frame count difference from the render plan.
    #[serde(default)]
    pub frame_count: Option<u32>,
    #[serde(default)]
    pub duration_ms: Option<MsTolerance>,
    #[serde(default)]
    pub av_offset_ms: Option<MsTolerance>,
    #[serde(default)]
    pub unexpected_streams: Option<StreamPolicy>,
}

fn labels(what: &str, v: &[String]) -> Result<(), String> {
    if v.len() > MAX_LIST {
        return Err(format!("{what}: more than {MAX_LIST} entries"));
    }
    if v.iter().any(|s| s.trim().is_empty() || s.len() > MAX_LABEL) {
        return Err(format!("{what}: an empty or too long entry"));
    }
    Ok(())
}

impl Target {
    pub fn is_empty(&self) -> bool {
        self.container.is_none() && self.video.is_none() && self.audio.is_none() && self.loudness.is_none()
    }

    pub fn validate(&self) -> Result<(), Error> {
        self.check().map_err(|m| Error::InvalidProfile(format!("target: {m}")))
    }

    fn check(&self) -> Result<(), String> {
        match (&self.source, &self.checked) {
            (None, None) => {}
            (Some(s), Some(d)) => {
                if s.trim().is_empty() || s.len() > MAX_SOURCE {
                    return Err(format!("source: empty or longer than {MAX_SOURCE} bytes"));
                }
                // chrono alone also takes `2027-1-2` or `+2027-1-01`, so the shape is checked too
                let shaped = d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
                if !shaped || chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
                    return Err("checked: not a date written as YYYY-MM-DD".into());
                }
            }
            _ => return Err("source and checked: give both or neither".into()),
        }
        if let Some(c) = &self.container {
            if c.allow.is_empty() {
                return Err("container.allow: no container".into());
            }
            labels("container.allow", &c.allow)?;
        }
        if let Some(v) = &self.video {
            labels("video.codec", &v.codec)?;
            for (n, l) in [("video.width", &v.width), ("video.height", &v.height), ("video.bit_depth", &v.bit_depth)] {
                if let Some(l) = l {
                    l.validate(n)?;
                }
            }
            if let Some(c) = &v.chroma {
                c.validate("video.chroma")?;
                for s in c.pass.iter().chain(&c.accept) {
                    if !matches!(s.as_str(), "4:0:0" | "4:2:0" | "4:2:2" | "4:4:4") {
                        return Err(format!("video.chroma: `{}` is not 4:0:0, 4:2:0, 4:2:2 or 4:4:4", s.chars().take(MAX_LABEL).collect::<String>()));
                    }
                }
            }
            if let Some(c) = &v.color {
                for (n, l) in [("primaries", &c.primaries), ("transfer", &c.transfer), ("matrix", &c.matrix), ("range", &c.range)] {
                    labels(&format!("video.color.{n}"), l)?;
                }
            }
        }
        if let Some(a) = &self.audio {
            labels("audio.codec", &a.codec)?;
            if let Some(c) = &a.sample_rate {
                c.validate("audio.sample_rate")?;
            }
            for (n, l) in [("audio.bit_depth", &a.bit_depth), ("audio.channels", &a.channels)] {
                if let Some(l) = l {
                    l.validate(n)?;
                }
            }
        }
        if let Some(l) = &self.loudness {
            if l.true_peak_max.is_some_and(|v| !v.is_finite()) {
                return Err("loudness.true_peak_max: not a finite number".into());
            }
            if let Some(i) = &l.integrated {
                i.validate("loudness.integrated")?;
            }
        }
        Ok(())
    }
}

impl Tolerance {
    pub fn validate(&self) -> Result<(), Error> {
        let bad = |m: String| Error::InvalidProfile(format!("tolerance: {m}"));
        if self.decode_errors.is_some_and(|n| n != 0) {
            return Err(bad("decode_errors: only 0 is supported, the full decode has to be clean".into()));
        }
        for (n, t) in [("duration_ms", &self.duration_ms), ("av_offset_ms", &self.av_offset_ms)] {
            let Some(t) = t else { continue };
            let ok = |v: f64| v.is_finite() && v >= 0.0;
            if !ok(t.pass) || t.accept.is_some_and(|a| !ok(a) || a < t.pass) {
                return Err(bad(format!("{n}: needs finite, non-negative numbers with accept >= pass")));
            }
        }
        Ok(())
    }
}

/// A pixel format label (`"YUV 4:2:2 10-bit"`) read into its parts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PixelFormat {
    /// `4:2:0`, `4:2:2`, `4:4:4`, `4:0:0`; `None` when the label does not say (`4:2:x`, RGBA).
    pub chroma: Option<String>,
    /// Bits per sample; `None` when the label does not say.
    pub bits: Option<u32>,
}

/// Reads `YUV|RGB|Gray [4:a:b] N-bit[, …]`. Anything else gives no chroma and no bits: the
/// checks then report NOT_RUN instead of guessing.
pub fn parse_pixel_label(label: &str) -> PixelFormat {
    let mut out = PixelFormat::default();
    let mut tokens = label.split_whitespace();
    let family = tokens.next().map(str::to_ascii_lowercase);
    if !matches!(family.as_deref(), Some("yuv" | "rgb" | "gray")) {
        return out;
    }
    for t in tokens {
        let t = t.trim_end_matches(',');
        if let Some(b) = t.strip_suffix("-bit")
            && let Ok(n) = b.parse::<u32>()
            && (1..=32).contains(&n)
        {
            out.bits = Some(n);
            break;
        }
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() == 3 && parts[0] == "4" && parts.iter().all(|p| p.len() == 1 && p.bytes().all(|b| b.is_ascii_digit())) {
            out.chroma = Some(t.to_string());
        }
    }
    if family.as_deref() == Some("gray") && out.chroma.is_none() {
        out.chroma = Some("4:0:0".into());
    }
    out
}

/// The outcome of one format check: failures and warnings in words, and what could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub fails: Vec<String>,
    pub warns: Vec<String>,
    /// Aspects the file does not let us read (an unreadable pixel format label, no bit depth).
    pub unknown: Vec<String>,
}

impl Verdict {
    fn grade(&mut self, g: Grade, ok: impl FnOnce() -> String) {
        match g {
            Grade::Pass => {}
            Grade::Warn => self.warns.push(ok()),
            Grade::Fail => self.fails.push(ok()),
        }
    }
}

fn listed(label: &str, wanted: &[String]) -> bool {
    wanted.is_empty() || wanted.iter().any(|w| label_matches(label, w))
}

pub fn container(info: &MediaInfo, t: &ContainerTarget) -> Verdict {
    let mut v = Verdict::default();
    if !listed(&info.container, &t.allow) {
        v.fails.push(format!("container `{}` is not one of: {}", info.container, t.allow.join(", ")));
    }
    v
}

pub fn video_format(s: &VideoStreamInfo, t: &VideoTarget) -> Verdict {
    let mut v = Verdict::default();
    if !listed(&s.codec, &t.codec) {
        v.fails.push(format!("video codec `{}` is not one of: {}", s.codec, t.codec.join(", ")));
    }
    if let Some(l) = &t.width {
        v.grade(l.grade(f64::from(s.width)), || format!("width {} outside the allowed range", s.width));
    }
    if let Some(l) = &t.height {
        v.grade(l.grade(f64::from(s.height)), || format!("height {} outside the allowed range", s.height));
    }
    let fmt = parse_pixel_label(&s.pixel_format);
    if let Some(l) = &t.bit_depth {
        match fmt.bits {
            Some(b) => v.grade(l.grade(f64::from(b)), || format!("{b}-bit outside the allowed range")),
            None => v.unknown.push(format!("bit depth: the pixel format label `{}` does not give it", s.pixel_format)),
        }
    }
    if let Some(c) = &t.chroma {
        match &fmt.chroma {
            Some(ch) => v.grade(c.grade(ch), || format!("chroma subsampling {ch} is not allowed")),
            None => v.unknown.push(format!("chroma subsampling: the pixel format label `{}` does not give it", s.pixel_format)),
        }
    }
    match t.alpha {
        Alpha::Ignore => {}
        Alpha::Forbid if s.has_alpha => v.fails.push("the picture carries alpha".into()),
        Alpha::Require if !s.has_alpha => v.fails.push("the picture carries no alpha".into()),
        _ => {}
    }
    v
}

fn color_name<T: std::fmt::Debug>(x: &T) -> String {
    format!("{x:?}").to_ascii_lowercase()
}

pub fn color(s: &VideoStreamInfo, t: &ColorTarget) -> Verdict {
    let mut v = Verdict::default();
    for (what, have, wanted) in [
        ("primaries", color_name(&s.color.primaries), &t.primaries),
        ("transfer", color_name(&s.color.transfer), &t.transfer),
        ("matrix", color_name(&s.color.matrix), &t.matrix),
        ("range", color_name(&s.color.range), &t.range),
    ] {
        if wanted.is_empty() {
            continue;
        }
        if have.contains("unspecified") || have.contains("unknown") {
            v.unknown.push(format!("colour {what}: the stream does not say"));
        } else if !wanted.iter().any(|w| w.trim().eq_ignore_ascii_case(&have)) {
            v.fails.push(format!("colour {what} `{have}` is not one of: {}", wanted.join(", ")));
        }
    }
    v
}

pub fn audio_format(streams: &[AudioStreamInfo], t: &AudioTarget) -> Verdict {
    let mut v = Verdict::default();
    if streams.is_empty() {
        v.fails.push("no audio stream".into());
        return v;
    }
    for (i, a) in streams.iter().enumerate() {
        if !listed(&a.codec, &t.codec) {
            v.fails.push(format!("audio stream {i}: codec `{}` is not one of: {}", a.codec, t.codec.join(", ")));
        }
        if let Some(c) = &t.sample_rate {
            v.grade(c.grade(&a.sample_rate), || format!("audio stream {i}: {} Hz is not allowed", a.sample_rate));
        }
        if let Some(l) = &t.channels {
            v.grade(l.grade(f64::from(a.channels)), || format!("audio stream {i}: {} channel(s) outside the allowed range", a.channels));
        }
        if let Some(l) = &t.bit_depth {
            match a.bits_per_sample {
                Some(b) => v.grade(l.grade(f64::from(b)), || format!("audio stream {i}: {b}-bit outside the allowed range")),
                None => v.unknown.push(format!("audio stream {i}: the file does not say its bit depth")),
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_labels() {
        let p = |s| parse_pixel_label(s);
        assert_eq!(p("YUV 4:2:2 10-bit"), PixelFormat { chroma: Some("4:2:2".into()), bits: Some(10) });
        assert_eq!(p("YUV 4:2:0 8-bit, full range, progressive"), PixelFormat { chroma: Some("4:2:0".into()), bits: Some(8) });
        assert_eq!(p("RGB 4:4:4 10-bit"), PixelFormat { chroma: Some("4:4:4".into()), bits: Some(10) });
        assert_eq!(p("Gray 12-bit"), PixelFormat { chroma: Some("4:0:0".into()), bits: Some(12) });
        // labels that do not give the parts are unknown, never guessed
        assert_eq!(p("YUV 4:2:x 8-bit"), PixelFormat { chroma: None, bits: Some(8) });
        assert_eq!(p("RGBA"), PixelFormat::default());
        assert_eq!(p("PAL8"), PixelFormat::default());
        assert_eq!(p("YUV 4:2:2 0-bit"), PixelFormat { chroma: Some("4:2:2".into()), bits: None });
        assert_eq!(p("YUV 4:2:2 99-bit"), PixelFormat { chroma: Some("4:2:2".into()), bits: None });
        assert_eq!(p(""), PixelFormat::default());
    }

    #[test]
    fn levels_and_choices_grade() {
        let l = Levels { pass: Bounds { min: Some(10.0), max: None }, accept: Some(Bounds { min: Some(8.0), max: None }) };
        assert_eq!((l.grade(12.0), l.grade(8.0), l.grade(7.0), l.grade(f64::NAN)), (Grade::Pass, Grade::Warn, Grade::Fail, Grade::Fail));
        let c = Choice { pass: vec![48_000u32, 96_000], accept: vec![44_100] };
        assert_eq!((c.grade(&48_000), c.grade(&44_100), c.grade(&22_050)), (Grade::Pass, Grade::Warn, Grade::Fail));
    }

    #[test]
    fn rejects_bad_targets() {
        let t = Target { container: Some(ContainerTarget { allow: vec![] }), ..Target::default() };
        assert!(t.validate().is_err());
        let t = Target {
            video: Some(VideoTarget { chroma: Some(Choice { pass: vec!["4:2:5".into()], accept: vec![] }), ..VideoTarget::default() }),
            ..Target::default()
        };
        assert!(t.validate().is_err());
        let t = Target { video: Some(VideoTarget { codec: vec!["x".into(); MAX_LIST + 1], ..VideoTarget::default() }), ..Target::default() };
        assert!(t.validate().is_err());
        let t = Target { loudness: Some(LoudnessTarget { true_peak_max: Some(f64::NAN), integrated: None }), ..Target::default() };
        assert!(t.validate().is_err());
        assert!(Tolerance { decode_errors: Some(1), ..Tolerance::default() }.validate().is_err());
        assert!(Tolerance { duration_ms: Some(MsTolerance { pass: 84.0, accept: Some(42.0) }), ..Tolerance::default() }.validate().is_err());
        assert!(Tolerance { av_offset_ms: Some(MsTolerance { pass: f64::INFINITY, accept: None }), ..Tolerance::default() }.validate().is_err());
    }
}
