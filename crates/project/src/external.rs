//! Where imported external data came from (CFA4-VIDEO-EXTERNAL-SOURCES-001 §4, phase F1).
//!
//! An [`ExternalRecord`] says what was imported into a project item (a caption file, a transcript,
//! oEmbed metadata, a downloaded file), from where, when, under which licence and which terms of
//! service, and what it created in the project. The records live in `Project::external`, keyed by
//! the item they belong to (schema v18).
//!
//! Everything here is read from project files, so nothing is trusted: [`repair_external`] drops
//! what cannot be used and clips what is too long, and the bounds below keep a hostile file from
//! growing the project without limit. The oEmbed `html` field is never kept (oembed.com §3), and a
//! URL that is not `https://` is never kept (plan §4.4). This module opens no connection and reads
//! no file.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{ItemId, ProjectItem};

/// Most records of one project item.
pub const MAX_RECORDS_PER_ITEM: usize = 32;
/// Most keys in [`ExternalRecord::fields`].
pub const MAX_FIELDS: usize = 32;
/// Longest field value and licence text (characters); the live studio's text bound.
pub const MAX_FIELD_CHARS: usize = 10_000;
/// Longest URL (bytes); the live studio's path bound.
pub const MAX_URL_BYTES: usize = 4096;
/// Longest identifier (characters).
pub const MAX_ID_CHARS: usize = 256;
/// Longest provider identifier (characters).
pub const MAX_PROVIDER_CHARS: usize = 64;

/// The keys [`ExternalRecord::fields`] may hold (plan §4.4): the oEmbed fields of oembed.com §2.3.4
/// without `html`, and what an offline import knows about its file.
pub const ALLOWED_FIELDS: &[&str] = &[
    "type",
    "version",
    "title",
    "author_name",
    "author_url",
    "provider_name",
    "provider_url",
    "cache_age",
    "thumbnail_url",
    "thumbnail_width",
    "thumbnail_height",
    "width",
    "height",
    "file_name",
    "language",
    "format",
];

/// The allowed fields that hold a URL: kept only when they start with `https://`.
pub const URL_FIELDS: &[&str] = &["author_url", "provider_url", "thumbnail_url"];

/// Where one piece of imported data came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalRecord {
    /// Provider id: `file:srt`, `file:vtt`, `file:transcript-json`, `file:oembed-json`,
    /// `oembed:<id>` or `download:<id>`.
    pub provider: String,
    /// The provider's own id of the video, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// `https://` only, at most [`MAX_URL_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The oEmbed `version` or the version of the file format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
    /// How the data arrived.
    pub retrieval: Retrieval,
    /// SHA-256 of the bytes read (a file, a response or a downloaded file): 64 lowercase hex digits.
    pub content_sha256: String,
    /// The licence of the content, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    /// The provider's terms of service as checked when the data was fetched (none for a user file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tos: Option<TosRef>,
    /// The allowed fields ([`ALLOWED_FIELDS`]), as text.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// What the import created in the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub produced: Vec<Produced>,
    /// Counts from 1 for the same (provider, external id); the old record stays.
    #[serde(default = "one")]
    pub revision: u32,
}

fn one() -> u32 {
    1
}

/// How the data arrived.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Retrieval {
    /// The user's own file (offline import).
    UserFile { file_name: String },
    /// oEmbed metadata fetched after the user approved the request.
    OEmbed { request_id: String, approved_at_utc_ms: i64 },
    /// A file downloaded after the user approved the request.
    Download { request_id: String, approved_at_utc_ms: i64, bytes: u64 },
}

/// The provider's terms of service as they were checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TosRef {
    /// The exact URL of the terms.
    pub source: String,
    /// The date of the version checked, `YYYY-MM-DD`.
    pub date: String,
}

/// What an import created in the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Produced {
    Transcript,
    Captions,
    Metadata { keys: Vec<String> },
    MediaFile,
}

/// True for a provider id of the form `^[a-z0-9][a-z0-9:._-]{0,63}$`.
pub fn valid_provider(s: &str) -> bool {
    let mut chars = s.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first_ok && s.len() <= MAX_PROVIDER_CHARS && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '.' | '_' | '-'))
}

/// True for 64 lowercase hex digits.
pub fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// True for a URL this version keeps: `https://` and at most [`MAX_URL_BYTES`].
pub fn valid_https_url(s: &str) -> bool {
    s.len() <= MAX_URL_BYTES && s.len() > "https://".len() && s.starts_with("https://") && !s.chars().any(|c| c.is_control())
}

/// True for the shape `YYYY-MM-DD` with a month 01–12 and a day 01–31 (the calendar itself is not
/// checked here).
fn valid_date_shape(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month = (b[5] - b'0') * 10 + (b[6] - b'0');
    let day = (b[8] - b'0') * 10 + (b[9] - b'0');
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn clip_chars(s: &mut String, max: usize) {
    if let Some((i, _)) = s.char_indices().nth(max) {
        s.truncate(i);
    }
}

impl ExternalRecord {
    /// The record made usable, or `None` when it cannot be kept at all (an unknown provider shape or a
    /// hash that is not SHA-256). Plan §4.3, rules 2–5 and 8.
    fn repaired(mut self) -> Option<Self> {
        if !valid_provider(&self.provider) || !valid_sha256(&self.content_sha256) {
            return None;
        }
        if let Some(id) = &mut self.external_id {
            clip_chars(id, MAX_ID_CHARS);
        }
        if self.url.as_deref().is_some_and(|u| !valid_https_url(u)) {
            self.url = None;
        }
        if let Some(v) = &mut self.api_version {
            clip_chars(v, MAX_ID_CHARS);
        }
        if let Some(l) = &mut self.licence {
            clip_chars(l, MAX_FIELD_CHARS);
        }
        if self.tos.as_ref().is_some_and(|t| !valid_date_shape(&t.date)) {
            self.tos = None;
        }
        if let Some(t) = &mut self.tos {
            clip_chars(&mut t.source, MAX_URL_BYTES);
        }
        match &mut self.retrieval {
            Retrieval::UserFile { file_name } => clip_chars(file_name, MAX_ID_CHARS),
            Retrieval::OEmbed { request_id, .. } | Retrieval::Download { request_id, .. } => clip_chars(request_id, MAX_ID_CHARS),
        }
        // only the allowed keys (never `html`), URLs only as https, and at most MAX_FIELDS of them
        let mut fields = BTreeMap::new();
        for (key, mut value) in std::mem::take(&mut self.fields) {
            if fields.len() >= MAX_FIELDS || !ALLOWED_FIELDS.contains(&key.as_str()) {
                continue;
            }
            if URL_FIELDS.contains(&key.as_str()) && !valid_https_url(&value) {
                continue;
            }
            clip_chars(&mut value, MAX_FIELD_CHARS);
            fields.insert(key, value);
        }
        self.fields = fields;
        for p in &mut self.produced {
            if let Produced::Metadata { keys } = p {
                keys.retain(|k| ALLOWED_FIELDS.contains(&k.as_str()));
            }
        }
        Some(self)
    }
}

/// Repairs the external records of a loaded project and returns how many records were dropped.
///
/// Plan §4.3: records of an item that does not exist, of a damaged provider id or hash are dropped;
/// a bad URL, date or field is cleared; a second record with the same (provider, external id,
/// revision) is dropped; at most [`MAX_RECORDS_PER_ITEM`] records per item stay, the ones with the
/// highest revisions. Entries left without records disappear.
pub fn repair_external(external: &mut BTreeMap<ItemId, Vec<ExternalRecord>>, items: &BTreeMap<ItemId, ProjectItem>) -> usize {
    let mut dropped = 0;
    external.retain(|id, records| {
        if !items.contains_key(id) {
            dropped += records.len();
            return false;
        }
        let before = records.len();
        let mut seen = BTreeSet::new();
        let mut kept: Vec<ExternalRecord> = Vec::new();
        for record in std::mem::take(records) {
            let Some(record) = record.repaired() else { continue };
            if seen.insert((record.provider.clone(), record.external_id.clone(), record.revision)) {
                kept.push(record);
            }
        }
        if kept.len() > MAX_RECORDS_PER_ITEM {
            // keep the highest revisions (the earlier record wins a tie), in their original order
            let mut order: Vec<usize> = (0..kept.len()).collect();
            order.sort_by(|a, b| kept[*b].revision.cmp(&kept[*a].revision).then(a.cmp(b)));
            let keep: BTreeSet<usize> = order.into_iter().take(MAX_RECORDS_PER_ITEM).collect();
            let mut index = 0;
            kept.retain(|_| {
                index += 1;
                keep.contains(&(index - 1))
            });
        }
        dropped += before - kept.len();
        *records = kept;
        !records.is_empty()
    });
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn record(provider: &str, external_id: Option<&str>, revision: u32) -> ExternalRecord {
        ExternalRecord {
            provider: provider.into(),
            external_id: external_id.map(Into::into),
            url: Some("https://example.org/v/1".into()),
            api_version: Some("1.0".into()),
            retrieval: Retrieval::UserFile { file_name: "a.srt".into() },
            content_sha256: SHA.into(),
            licence: None,
            tos: Some(TosRef { source: "https://example.org/terms".into(), date: "2026-11-15".into() }),
            fields: BTreeMap::new(),
            produced: vec![Produced::Captions],
            revision,
        }
    }

    /// A project with one item, and that item's id.
    fn project_with_item() -> (Project, ItemId) {
        let mut p = Project::new("External");
        let id = p.new_sequence("Seq", crate::SequenceSettings::default(), 1, 1, None);
        (p, id)
    }

    fn run(records: Vec<ExternalRecord>) -> (Vec<ExternalRecord>, usize) {
        let (p, id) = project_with_item();
        let mut map = BTreeMap::from([(id, records)]);
        let dropped = repair_external(&mut map, &p.items);
        (map.remove(&id).unwrap_or_default(), dropped)
    }

    #[test]
    fn a_good_record_is_kept_as_it_is() {
        let r = record("oembed:example", Some("abc"), 1);
        let (kept, dropped) = run(vec![r.clone()]);
        assert_eq!((kept, dropped), (vec![r], 0));
    }

    #[test]
    fn records_of_a_missing_item_are_dropped() {
        let (p, _) = project_with_item();
        let mut map = BTreeMap::from([(ItemId(999_999), vec![record("file:srt", None, 1), record("file:vtt", None, 1)])]);
        assert_eq!(repair_external(&mut map, &p.items), 2);
        assert!(map.is_empty());
    }

    #[test]
    fn a_damaged_provider_id_drops_the_record() {
        let long = "a".repeat(65);
        for bad in ["", "Upper", ":x", "-x", "has space", "sl/ash", long.as_str()] {
            let (kept, dropped) = run(vec![record(bad, None, 1)]);
            assert!(kept.is_empty() && dropped == 1, "provider {bad:?} must be refused");
        }
        for good in ["file:srt", "oembed:pelda", "download:hf-openai-whisper", "0a", "a.b_c-d:e"] {
            assert!(valid_provider(good), "{good}");
        }
    }

    #[test]
    fn a_url_that_is_not_https_is_cleared_but_the_record_stays() {
        for bad in ["http://example.org/", "ftp://x/", "javascript:alert(1)", "https://", &format!("https://{}", "a".repeat(MAX_URL_BYTES))] {
            let mut r = record("file:srt", None, 1);
            r.url = Some(bad.to_string());
            let (kept, dropped) = run(vec![r]);
            assert_eq!((kept.len(), dropped), (1, 0));
            assert_eq!(kept[0].url, None, "{bad:?}");
        }
    }

    #[test]
    fn a_hash_that_is_not_sha256_drops_the_record() {
        for bad in ["", "abc", &SHA.to_uppercase(), &format!("{}g", &SHA[..63]), &format!("{SHA}0")] {
            let mut r = record("file:srt", None, 1);
            r.content_sha256 = bad.to_string();
            let (kept, dropped) = run(vec![r]);
            assert!(kept.is_empty() && dropped == 1, "{bad:?}");
        }
    }

    #[test]
    fn long_texts_are_clipped_and_fields_limited_to_the_allowed_keys() {
        let mut r = record("oembed:example", Some(&"é".repeat(MAX_ID_CHARS + 50)), 1);
        r.licence = Some("l".repeat(MAX_FIELD_CHARS + 10));
        r.fields.insert("title".into(), "t".repeat(MAX_FIELD_CHARS + 10));
        r.fields.insert("html".into(), "<iframe src=\"https://evil\"></iframe>".into());
        r.fields.insert("script".into(), "x".into());
        r.fields.insert("thumbnail_url".into(), "http://example.org/t.jpg".into());
        r.fields.insert("author_url".into(), "https://example.org/a".into());
        r.produced = vec![Produced::Metadata { keys: vec!["title".into(), "html".into()] }];
        let (kept, _) = run(vec![r]);
        let k = &kept[0];
        assert_eq!(k.external_id.as_deref().map(|s| s.chars().count()), Some(MAX_ID_CHARS));
        assert_eq!(k.licence.as_deref().map(|s| s.chars().count()), Some(MAX_FIELD_CHARS));
        assert_eq!(k.fields["title"].chars().count(), MAX_FIELD_CHARS);
        assert!(!k.fields.contains_key("html") && !k.fields.contains_key("script"));
        assert!(!k.fields.contains_key("thumbnail_url"), "an http URL is never kept");
        assert!(k.fields.contains_key("author_url"));
        assert_eq!(k.produced, vec![Produced::Metadata { keys: vec!["title".into()] }]);
    }

    #[test]
    fn at_most_max_fields_keys_stay() {
        // MAX_FIELDS is the bound; the allowed list is the only source of keys, so it must fit.
        assert!(ALLOWED_FIELDS.len() <= MAX_FIELDS);
        let mut r = record("oembed:example", None, 1);
        for key in ALLOWED_FIELDS {
            r.fields.insert((*key).into(), "https://example.org/x".into());
        }
        let (kept, _) = run(vec![r]);
        assert_eq!(kept[0].fields.len(), ALLOWED_FIELDS.len());
    }

    #[test]
    fn the_same_provider_id_and_revision_is_kept_once() {
        let mut second = record("oembed:example", Some("abc"), 1);
        second.licence = Some("second".into());
        let (kept, dropped) =
            run(vec![record("oembed:example", Some("abc"), 1), second, record("oembed:example", Some("abc"), 2), record("oembed:example", Some("other"), 1)]);
        assert_eq!(dropped, 1);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0].licence, None, "the first one stays");
    }

    #[test]
    fn at_most_max_records_per_item_stay_the_highest_revisions() {
        let records: Vec<_> = (1..=(MAX_RECORDS_PER_ITEM as u32 + 5)).map(|n| record("oembed:example", Some("abc"), n)).collect();
        let (kept, dropped) = run(records);
        assert_eq!((kept.len(), dropped), (MAX_RECORDS_PER_ITEM, 5));
        assert_eq!(kept.iter().map(|r| r.revision).min(), Some(6));
        assert_eq!(kept.first().map(|r| r.revision), Some(6), "the original order is kept");
    }

    #[test]
    fn a_date_that_is_not_yyyy_mm_dd_clears_the_tos() {
        for bad in ["", "2026-13-01", "2026-00-10", "2026-11-32", "2026/11/15", "26-11-15", "2026-1-15", "2026-11-1x"] {
            let mut r = record("file:srt", None, 1);
            r.tos = Some(TosRef { source: "https://example.org/terms".into(), date: bad.into() });
            let (kept, _) = run(vec![r]);
            assert_eq!(kept[0].tos, None, "{bad:?}");
        }
    }

    #[test]
    fn the_records_survive_a_round_trip_and_an_empty_map_writes_nothing() {
        let r = ExternalRecord {
            retrieval: Retrieval::Download { request_id: "01890f2e-0000-7000-8000-000000000000".into(), approved_at_utc_ms: 1, bytes: 42 },
            produced: vec![Produced::MediaFile, Produced::Metadata { keys: vec!["title".into()] }],
            ..record("download:example", Some("v1"), 3)
        };
        let json = serde_json::to_string(&r).expect("serialize");
        assert_eq!(serde_json::from_str::<ExternalRecord>(&json).expect("parse"), r);
        let empty: BTreeMap<ItemId, Vec<ExternalRecord>> = BTreeMap::new();
        assert_eq!(serde_json::to_string(&empty).expect("serialize"), "{}");
    }
}
