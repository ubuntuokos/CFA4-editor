//! Subtitle Studio model extensions for caption tracks and cues (SUBTITLE-STUDIO-PLAN-001, F1
//! specification §2, chapter 16 of `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md`).
//!
//! Every field added here is optional on disk: older project files have none of them (serde
//! default), and a value equal to its default is not written, so an untouched track serialises
//! exactly as before (AC-23). Values read from a file are hostile: [`CueExt::check`],
//! [`ExtraStore::check`] and [`is_valid_language_tag`] bound them (never-crash rule R2.4).

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::ClipId;
use crate::caption::CaptionStyle;

/// Most word/syllable times one cue may carry.
pub const MAX_WORD_TIMES: usize = 4096;
/// Most named styles on one track.
pub const MAX_NAMED_STYLES: usize = 1024;
/// Most items in each list of the [`ExtraStore`].
pub const MAX_EXTRA_ITEMS: usize = 100_000;
/// Most bytes the [`ExtraStore`] may hold in total.
pub const MAX_EXTRA_BYTES: usize = 8 * 1024 * 1024;
/// Longest accepted BCP 47 tag, in bytes (RFC 5646 recommends 35).
pub const MAX_LANGUAGE_TAG: usize = 35;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// What a caption track is for (a track *role*, not a file format).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptionRole {
    #[default]
    Normal,
    /// Subtitles for the deaf and hard of hearing.
    Sdh,
    ForcedNarrative,
    Alternative,
    Commentary,
}

/// How a track's time relates to the sequence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackBinding {
    /// Fixed to the project time (the only behaviour older files have).
    #[default]
    Project,
    /// Bound to a clip: cue times are relative to the clip's source time `source_time_origin`.
    Clip { clip_id: ClipId, source_time_origin: Tick },
}

/// A named style of a track (ASS-compatible).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedStyle {
    pub name: String,
    pub style: CaptionStyle,
}

/// Format-specific data kept so a round trip loses nothing (AC-02): ASS `[Script Info]`, lines no
/// reader understands, TTML attributes. Bounded by [`MAX_EXTRA_ITEMS`] and [`MAX_EXTRA_BYTES`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraStore {
    /// ASS `[Script Info]` key/value lines, in file order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ass_script_info: Vec<(String, String)>,
    /// ASS lines that no reader interprets, verbatim.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ass_unknown_lines: Vec<String>,
    /// TTML attributes that have no model field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ttml_attrs: Vec<(String, String)>,
}

/// Why an [`ExtraStore`] refused an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraLimit {
    Items,
    Bytes,
}

impl std::fmt::Display for ExtraLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExtraLimit::Items => write!(f, "too many preserved items (limit {MAX_EXTRA_ITEMS})"),
            ExtraLimit::Bytes => write!(f, "preserved data too large (limit {MAX_EXTRA_BYTES} bytes)"),
        }
    }
}

impl ExtraStore {
    pub fn is_empty(&self) -> bool {
        self.ass_script_info.is_empty() && self.ass_unknown_lines.is_empty() && self.ttml_attrs.is_empty()
    }
    /// Total bytes held (saturating).
    pub fn bytes(&self) -> usize {
        let pairs = |v: &[(String, String)]| v.iter().fold(0usize, |a, (k, x)| a.saturating_add(k.len()).saturating_add(x.len()));
        let lines = self.ass_unknown_lines.iter().fold(0usize, |a, l| a.saturating_add(l.len()));
        pairs(&self.ass_script_info).saturating_add(lines).saturating_add(pairs(&self.ttml_attrs))
    }
    fn room_for(&self, extra_bytes: usize) -> Result<(), ExtraLimit> {
        let items = self.ass_script_info.len().saturating_add(self.ass_unknown_lines.len()).saturating_add(self.ttml_attrs.len());
        if items >= MAX_EXTRA_ITEMS {
            return Err(ExtraLimit::Items);
        }
        if self.bytes().saturating_add(extra_bytes) > MAX_EXTRA_BYTES {
            return Err(ExtraLimit::Bytes);
        }
        Ok(())
    }
    pub fn try_push_script_info(&mut self, key: String, value: String) -> Result<(), ExtraLimit> {
        self.room_for(key.len().saturating_add(value.len()))?;
        self.ass_script_info.push((key, value));
        Ok(())
    }
    pub fn try_push_unknown_line(&mut self, line: String) -> Result<(), ExtraLimit> {
        self.room_for(line.len())?;
        self.ass_unknown_lines.push(line);
        Ok(())
    }
    pub fn try_push_ttml_attr(&mut self, name: String, value: String) -> Result<(), ExtraLimit> {
        self.room_for(name.len().saturating_add(value.len()))?;
        self.ttml_attrs.push((name, value));
        Ok(())
    }
    /// Limits only (a file written by a newer build may hold more than this build would add).
    pub fn check(&self) -> Result<(), ExtraLimit> {
        let items = self.ass_script_info.len().saturating_add(self.ass_unknown_lines.len()).saturating_add(self.ttml_attrs.len());
        if items > MAX_EXTRA_ITEMS {
            return Err(ExtraLimit::Items);
        }
        if self.bytes() > MAX_EXTRA_BYTES {
            return Err(ExtraLimit::Bytes);
        }
        Ok(())
    }
}

/// Editorial state of a cue. Separate from [`CueExt::edit_lock`] (edit protection).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReviewState {
    #[default]
    Draft,
    NeedsReview,
    NeedsFix,
    Approved,
}

/// Whether a translated cue still matches its source text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TranslationState {
    #[default]
    NotApplicable,
    Current,
    Stale,
}

/// Whether a cue's timing is still current. Independent of [`TranslationState`]: a plain time
/// shift must not make unchanged text need translating again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimingState {
    #[default]
    Current,
    Stale,
}

/// One word or syllable time range (carried over from a transcript or an ASS karaoke tag).
///
/// `start` and `end` are **offsets from the start of the cue** (not sequence time), so moving a
/// cue, a ripple or a retime of the whole track keeps its word times valid. Cutting a cue
/// (split, trim, overwrite) goes through [`CueExt::clip_words`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordTime {
    pub start: Tick,
    pub end: Tick,
    /// Recogniser confidence, 0..=1.
    pub confidence: f32,
}

/// Per-cue style override on top of the named style (ASS-compatible subset).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CueStyleOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_l: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_r: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_v: Option<f32>,
    /// Absolute position in 0..1 frame coordinates (ASS `\pos`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<[u8; 4]>,
}

/// Where an automatic edit came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub engine: String,
    pub model: String,
    /// Hash of the settings used.
    pub settings_hash: String,
    /// Revision of the source the engine read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<u64>,
}

/// The Subtitle Studio fields of one cue. Flattened into [`crate::Caption`]'s JSON; every field is
/// skipped when it holds its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CueExt {
    /// Stable cue identity (UUID) across round trips; empty until assigned. Distinct from
    /// `Caption::cue_id` (the WebVTT identifier) and from the in-engine `Caption::id`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cue_uuid: String,
    /// Name of a style in the track's `styles`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_override: Option<CueStyleOverride>,
    /// ASS layer.
    #[serde(default, skip_serializing_if = "is_default")]
    pub layer: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_times: Vec<WordTime>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub review: ReviewState,
    /// Edit protection, separate from `review`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub edit_lock: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub translation_state: TranslationState,
    #[serde(default, skip_serializing_if = "is_default")]
    pub timing_state: TimingState,
    /// The text changed after a narration was made from it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub narration_stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

/// A fresh stable cue identity (UUIDv7, lower-case hyphenated).
pub fn new_cue_uuid() -> String {
    uuid::Uuid::now_v7().to_string()
}

impl CueExt {
    /// Gives the cue a new identity (copies and the right half of a split are new cues).
    pub fn renew_uuid(&mut self) {
        self.cue_uuid = new_cue_uuid();
    }

    /// Gives the cue an identity when it has none.
    pub fn ensure_uuid(&mut self) {
        if self.cue_uuid.is_empty() {
            self.renew_uuid();
        }
    }

    /// Appends `other` word times shifted by `by` (joining two cues); stops at [`MAX_WORD_TIMES`].
    pub fn append_words(&mut self, other: &[crate::WordTime], by: Tick) {
        for w in other {
            if self.word_times.len() >= MAX_WORD_TIMES {
                break;
            }
            self.word_times.push(crate::WordTime {
                start: Tick(w.start.0.saturating_add(by.0)),
                end: Tick(w.end.0.saturating_add(by.0)),
                confidence: w.confidence,
            });
        }
    }

    /// Keeps the word times inside the window `head .. head + len` of the cue and rebases them to
    /// the start of that window: used when a cue is cut, trimmed or split. A word partly outside
    /// the window is clamped to it; a word wholly outside goes.
    pub fn clip_words(&mut self, head: Tick, len: Tick) {
        if self.word_times.is_empty() {
            return;
        }
        let tail = head.0.saturating_add(len.0.max(0));
        self.word_times = std::mem::take(&mut self.word_times)
            .into_iter()
            .filter_map(|w| {
                let (s, e) = (w.start.0.max(head.0), w.end.0.min(tail));
                (e > s).then(|| crate::WordTime { start: Tick(s.saturating_sub(head.0)), end: Tick(e.saturating_sub(head.0)), confidence: w.confidence })
            })
            .collect();
    }

    /// Validates what a file could have damaged. `cue` names the cue in the message.
    pub fn check(&self, cue: &str) -> Result<(), String> {
        if self.word_times.len() > MAX_WORD_TIMES {
            return Err(format!("{cue}: more than {MAX_WORD_TIMES} word times"));
        }
        let mut prev_end = Tick(i64::MIN);
        for w in &self.word_times {
            if !crate::bounded_time_range(w.start, Tick(w.end.0.saturating_sub(w.start.0))) || w.end < w.start {
                return Err(format!("{cue}: word time outside supported bounds or reversed"));
            }
            if w.start < prev_end {
                return Err(format!("{cue}: word times overlap or are out of order"));
            }
            prev_end = w.end;
            if !finite_in(w.confidence, 0.0, 1.0) {
                return Err(format!("{cue}: word confidence outside 0..1"));
            }
        }
        if let Some(o) = &self.style_override {
            for m in [o.margin_l, o.margin_r, o.margin_v].into_iter().flatten() {
                if !finite_in(m, -16.0, 16.0) {
                    return Err(format!("{cue}: style override margin out of range"));
                }
            }
            if let Some([x, y]) = o.pos
                && !(finite_in(x, -16.0, 16.0) && finite_in(y, -16.0, 16.0))
            {
                return Err(format!("{cue}: style override position out of range"));
            }
        }
        Ok(())
    }
}

/// RFC 5646-shaped check of a BCP 47 tag: 1–8 alphanumeric subtags separated by `-`, the first
/// alphabetic and 2–8 long (or `x`/`i` for private-use and grandfathered tags), total at most
/// [`MAX_LANGUAGE_TAG`] bytes. It does not consult the IANA registry.
pub fn is_valid_language_tag(tag: &str) -> bool {
    if tag.is_empty() || tag.len() > MAX_LANGUAGE_TAG {
        return false;
    }
    let mut subtags = tag.split('-');
    let Some(first) = subtags.next() else { return false };
    let first_ok = first.bytes().all(|b| b.is_ascii_alphabetic())
        && ((2..=8).contains(&first.len()) || first.eq_ignore_ascii_case("x") || first.eq_ignore_ascii_case("i"));
    first_ok && subtags.all(|s| (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags() {
        for ok in ["en", "hu", "fr-CA", "zh-Hant-TW", "sr-Latn-RS", "x-private", "en-US-x-twain"] {
            assert!(is_valid_language_tag(ok), "{ok}");
        }
        for bad in ["", "e", "en_US", "en--US", "-en", "en-", "12", "en-US-123456789", &"a".repeat(40)] {
            assert!(!is_valid_language_tag(bad), "{bad}");
        }
    }

    #[test]
    fn extra_store_is_bounded() {
        let mut s = ExtraStore::default();
        assert!(s.is_empty());
        s.try_push_script_info("Title".into(), "x".into()).unwrap();
        s.try_push_unknown_line("Comment: a".into()).unwrap();
        s.try_push_ttml_attr("xml:space".into(), "preserve".into()).unwrap();
        assert!(!s.is_empty());
        assert_eq!(s.check(), Ok(()));
        let big = "x".repeat(MAX_EXTRA_BYTES);
        assert_eq!(s.try_push_unknown_line(big), Err(ExtraLimit::Bytes));
        assert_eq!(s.ass_unknown_lines.len(), 1, "a refused item is not stored");
        let mut many = ExtraStore { ass_unknown_lines: vec![String::new(); MAX_EXTRA_ITEMS], ..Default::default() };
        assert_eq!(many.try_push_unknown_line(String::new()), Err(ExtraLimit::Items));
        many.ass_unknown_lines.push(String::new());
        assert_eq!(many.check(), Err(ExtraLimit::Items));
    }

    #[test]
    fn default_cue_ext_writes_nothing() {
        assert_eq!(serde_json::to_string(&CueExt::default()).unwrap(), "{}");
        assert!(serde_json::from_str::<CueExt>("{}").unwrap() == CueExt::default());
    }

    #[test]
    fn hostile_cue_ext_is_refused_without_panicking() {
        let t = |s: i64, e: i64, c: f32| WordTime { start: Tick(s), end: Tick(e), confidence: c };
        let ext = |w: Vec<WordTime>| CueExt { word_times: w, ..Default::default() };
        assert!(ext(vec![t(0, 10, 0.5), t(10, 20, 1.0)]).check("c").is_ok());
        assert!(ext(vec![t(10, 5, 0.5)]).check("c").is_err(), "reversed");
        assert!(ext(vec![t(0, 10, 0.5), t(5, 20, 0.5)]).check("c").is_err(), "overlap");
        assert!(ext(vec![t(0, 10, f32::NAN)]).check("c").is_err(), "NaN");
        assert!(ext(vec![t(0, 10, 1.5)]).check("c").is_err(), "confidence");
        assert!(ext(vec![t(i64::MIN, i64::MAX, 0.5)]).check("c").is_err(), "bounds");
        assert!(ext(vec![t(0, 1, 0.5); MAX_WORD_TIMES + 1]).check("c").is_err(), "too many");
        let o = CueStyleOverride { margin_v: Some(f32::INFINITY), ..Default::default() };
        assert!(CueExt { style_override: Some(o), ..Default::default() }.check("c").is_err());
    }
}
