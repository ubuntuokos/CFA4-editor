//! Normalising an oEmbed answer (oembed.com §2.3.4; plan §4.4 and §5.1 point 9).
//!
//! `cfa4-fetch` runs [`normalize`] on the answer, so the engine never sees the raw body: only the
//! allowed fields come back, as text. `html` and every unknown key are dropped, an address that is
//! not `https://` is dropped, a text is cut at [`MAX_FIELD_CHARS`]. The engine checks the result
//! again (`repair_external`).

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

/// The fields that hold an address: kept only as `https://`.
const URL_FIELDS: &[&str] = &["author_url", "provider_url", "thumbnail_url"];

/// The oEmbed `type` values (§2.3.4).
const TYPES: &[&str] = &["photo", "video", "link", "rich"];

/// The longest text kept per field (characters).
pub const MAX_FIELD_CHARS: usize = 10_000;

/// The kept fields of the oEmbed answer `body`, or why it is refused.
pub fn normalize(body: &[u8]) -> Result<BTreeMap<String, String>, String> {
    if body.len() as u64 > crate::MAX_OEMBED {
        return Err("the oEmbed answer is larger than 1 MiB".into());
    }
    let Value::Object(map) = serde_json::from_slice::<Value>(body).map_err(|e| format!("the oEmbed answer is not JSON: {e}"))? else {
        return Err("the oEmbed answer is not a JSON object".into());
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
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
        out.insert((*key).to_string(), text.chars().take(MAX_FIELD_CHARS).collect());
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
}
