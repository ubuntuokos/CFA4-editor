//! Normalising an oEmbed answer (oembed.com §2.3.4; plan §4.4, §5.1 point 9 and §14 DP-1).
//!
//! `cfa4-fetch` runs [`normalize`] on the answer, so the engine never sees the raw body: only the
//! allowed fields come back, as text. `html` and every unknown key are dropped, an address that is
//! not `https://` is dropped, a text is cut at [`MAX_FIELD_CHARS`], and the total normalised fields
//! are bounded so the resulting [`crate::Event::OEmbed`] JSON line always fits within
//! [`crate::MAX_LINE`]. The engine checks the result again (`repair_external`).

use std::collections::BTreeMap;

use serde_json::Value;

/// The oEmbed fields that are kept (the oEmbed part of `cfa4_project::external::ALLOWED_FIELDS`).
pub const FIELDS: &[&str] = &[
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
];

/// The fields that hold an address: kept only as `https://`, and never truncated mid-URL.
const URL_FIELDS: &[&str] = &["author_url", "provider_url", "thumbnail_url"];

/// Free-text fields that may be truncated to fit within the total event line budget.
const TRUNCATABLE_TEXT_FIELDS: &[&str] = &["title", "author_name", "provider_name"];

/// The oEmbed `type` values (§2.3.4).
const TYPES: &[&str] = &["photo", "video", "link", "rich"];

/// The longest text kept per field (characters).
pub const MAX_FIELD_CHARS: usize = 10_000;

/// Byte length of the empty `Event::OEmbed` envelope: `{"event":"oEmbed","fields":{}}` plus `\n`.
const EVENT_ENVELOPE_BYTES: usize = 31;

/// Exact JSON-encoded byte length of a control-character-free string (including surrounding quotes).
fn json_str_bytes(s: &str) -> usize {
    let inner: usize = s.chars().map(|c| if matches!(c, '"' | '\\') { 2 } else { c.len_utf8() }).sum();
    inner + 2
}

/// Truncate a control-character-free string to the longest prefix whose JSON-encoded form
/// (including surrounding quotes) is at most `max_json_bytes`.
fn truncate_to_json_bytes(s: &str, max_json_bytes: usize) -> String {
    if max_json_bytes < 2 {
        return String::new();
    }
    let limit = max_json_bytes - 2;
    let mut used = 0usize;
    let mut out = String::new();
    for c in s.chars() {
        let w = if matches!(c, '"' | '\\') { 2 } else { c.len_utf8() };
        if used + w > limit {
            break;
        }
        used += w;
        out.push(c);
    }
    out
}

/// The kept fields of the oEmbed answer `body`, or why it is refused.
pub fn normalize(body: &[u8]) -> Result<BTreeMap<String, String>, String> {
    if body.len() as u64 > crate::MAX_OEMBED {
        return Err("the oEmbed answer is larger than 1 MiB".into());
    }
    let Value::Object(map) = serde_json::from_slice::<Value>(body).map_err(|e| format!("the oEmbed answer is not JSON: {e}"))? else {
        return Err("the oEmbed answer is not a JSON object".into());
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    // Remaining byte budget for `"key":"value"` entries (with separating commas) so that
    // `Event::OEmbed { fields: out }.to_line().len() + 1 <= crate::MAX_LINE`.
    let mut remaining = (crate::MAX_LINE as usize).saturating_sub(EVENT_ENVELOPE_BYTES);
    for key in FIELDS {
        let Some(v) = map.get(*key) else { continue };
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        if text.chars().any(char::is_control) {
            continue;
        }
        if URL_FIELDS.contains(key) && !text.starts_with("https://") {
            continue;
        }
        let capped: String = text.chars().take(MAX_FIELD_CHARS).collect();
        // Overhead for this entry: optional comma + `"key":`
        let key_overhead = usize::from(!out.is_empty()) + json_str_bytes(key) + 1;
        let val_bytes = json_str_bytes(&capped);
        if key_overhead + val_bytes <= remaining {
            remaining -= key_overhead + val_bytes;
            out.insert((*key).to_string(), capped);
        } else if TRUNCATABLE_TEXT_FIELDS.contains(key) && remaining > key_overhead + 2 {
            let trimmed = truncate_to_json_bytes(&capped, remaining - key_overhead);
            if !trimmed.is_empty() {
                remaining -= key_overhead + json_str_bytes(&trimmed);
                out.insert((*key).to_string(), trimmed);
            }
        }
    }
    match out.get("type") {
        Some(t) if TYPES.contains(&t.as_str()) => Ok(out),
        _ => Err("the oEmbed answer has no valid `type` (photo, video, link or rich)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_allowed_fields_stay() {
        let body = br#"{"type":"video","version":"1.0","title":"T","html":"<iframe src='x'></iframe>","width":640,"height":360,
            "thumbnail_url":"https://i.example/t.jpg","author_url":"http://a.example","evil":"x","cache_age":"3600","author_name":null}"#;
        let f = normalize(body).unwrap();
        assert_eq!(f["type"], "video");
        assert_eq!(f["width"], "640");
        assert_eq!(f["thumbnail_url"], "https://i.example/t.jpg");
        for gone in ["html", "evil", "author_url", "author_name"] {
            assert!(!f.contains_key(gone), "{gone}");
        }
    }

    #[test]
    fn a_bad_answer_is_refused() {
        assert!(normalize(b"not json").unwrap_err().contains("not JSON"));
        assert!(normalize(b"[1]").unwrap_err().contains("object"));
        assert!(normalize(br#"{"type":"audio"}"#).unwrap_err().contains("type"));
        assert!(normalize(br#"{"title":"x"}"#).unwrap_err().contains("type"));
        let big = vec![b' '; (crate::MAX_OEMBED + 1) as usize];
        assert!(normalize(&big).unwrap_err().contains("1 MiB"));
    }

    #[test]
    fn long_text_is_cut_and_control_characters_drop_the_field() {
        let long = "ü".repeat(MAX_FIELD_CHARS + 5);
        let body = format!(r#"{{"type":"link","title":"{long}","author_name":"a\u0007b"}}"#);
        let f = normalize(body.as_bytes()).unwrap();
        assert_eq!(f["title"].chars().count(), MAX_FIELD_CHARS);
        assert!(!f.contains_key("author_name"));
    }

    #[test]
    fn total_normalised_fields_always_fit_inside_max_line() {
        // Multi-byte UTF-8 and JSON-escaped quotes across many fields would otherwise exceed the
        // 64 KiB event line limit (DP-1).
        let emoji = "😀".repeat(MAX_FIELD_CHARS);
        let quoted = "\\\"".repeat(MAX_FIELD_CHARS / 2);
        let long_url = format!("https://example.org/{}", "a".repeat(MAX_FIELD_CHARS - 20));
        let body = serde_json::json!({
            "type": "video",
            "version": "1.0",
            "title": emoji,
            "author_name": quoted,
            "provider_name": emoji,
            "author_url": long_url,
            "provider_url": long_url,
            "thumbnail_url": long_url,
            "width": 1920,
            "height": 1080,
        });
        let raw = serde_json::to_vec(&body).unwrap();
        let fields = normalize(&raw).unwrap();
        assert_eq!(fields["type"], "video");
        assert_eq!(fields["version"], "1.0");
        let line = crate::Event::OEmbed { fields }.to_line();
        assert!((line.len() + 1) as u64 <= crate::MAX_LINE, "normalised oEmbed line ({} bytes + newline) exceeded MAX_LINE ({})", line.len(), crate::MAX_LINE);
    }
}
