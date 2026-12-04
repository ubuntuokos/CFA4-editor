//! Plan intake: validate a submitted plan and fill the structured fields.
//!
//! **Not Provided rule:** a field that is not given is [`Field::NotProvided`], never an inferred value.
//! A structured field comes only from (1) the explicit field of the submission, (2) a `key: value` line of
//! the leading metadata block, or (3) an exact, case-insensitive match of a section heading with the fixed
//! alias table below (the section's text is the value). Nothing else counts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::blocks::{BlockKind, BlockModel, parse_blocks};
use crate::canon::{content_sha256, normalize_newlines};
use crate::limits::{MAX_CONTENT_BYTES, MAX_FIELD_CHARS, MAX_TITLE_CHARS};

/// A value that is either given or `Not Provided`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Field {
    /// The submitter gave this value.
    Provided(String),
    /// Nothing was given. Serialised as the string `Not Provided`.
    #[default]
    NotProvided,
}

impl Field {
    /// The text, or `None` for `Not Provided`.
    pub fn value(&self) -> Option<&str> {
        match self {
            Field::Provided(s) => Some(s),
            Field::NotProvided => None,
        }
    }
}

impl Serialize for Field {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.value().unwrap_or("Not Provided"))
    }
}

/// The structured fields in their fixed order, with the heading aliases (lower case).
pub const FIELDS: &[(&str, &[&str])] = &[
    ("plan_id", &[]),
    ("project_id", &[]),
    ("agent_id", &[]),
    ("session_id", &[]),
    ("task_id", &[]),
    ("title", &[]),
    ("created_at", &[]),
    ("goal", &["goal", "cél", "célkitűzés"]),
    ("scope", &["scope", "hatókör"]),
    ("exclusions", &["exclusions", "out of scope", "kizárások", "nem része"]),
    ("dependencies", &["dependencies", "függőségek"]),
    ("risks", &["risks", "kockázatok"]),
    ("acceptance_criteria", &["acceptance criteria", "átvételi feltételek", "elfogadási feltételek"]),
    ("expected_output", &["expected output", "elvárt kimenet"]),
];

/// What an agent or a person submits.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSubmission {
    /// The plan as Markdown (required).
    pub content: String,
    /// Explicit structured fields by name (see [`FIELDS`]); unknown names are refused.
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

/// Why an intake was refused; every variant has a stable code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IntakeError {
    /// Empty (or whitespace-only) content.
    #[error("PLAN_CONTENT_EMPTY: the plan content is empty")]
    ContentEmpty,
    /// Content over the limit.
    #[error("PLAN_CONTENT_TOO_LARGE: {0} bytes, the limit is {1}")]
    ContentTooLarge(usize, usize),
    /// Content with a NUL character.
    #[error("PLAN_CONTENT_NUL: the plan content contains a NUL character")]
    ContentNul,
    /// No explicit title and no first-level heading.
    #[error("PLAN_TITLE_MISSING: neither an explicit title nor a first-level heading")]
    TitleMissing,
    /// Title longer than the limit.
    #[error("PLAN_TITLE_TOO_LONG: {0} characters, the limit is {1}")]
    TitleTooLong(usize, usize),
    /// A structured field longer than the limit.
    #[error("PLAN_FIELD_TOO_LONG: field `{0}` is {1} characters, the limit is {2}")]
    FieldTooLong(String, usize, usize),
    /// An explicit field name that is not in the table.
    #[error("PLAN_FIELD_UNKNOWN: unknown field `{0}`")]
    FieldUnknown(String),
}

impl IntakeError {
    /// The stable error code.
    pub fn code(&self) -> &'static str {
        match self {
            IntakeError::ContentEmpty => "PLAN_CONTENT_EMPTY",
            IntakeError::ContentTooLarge(..) => "PLAN_CONTENT_TOO_LARGE",
            IntakeError::ContentNul => "PLAN_CONTENT_NUL",
            IntakeError::TitleMissing => "PLAN_TITLE_MISSING",
            IntakeError::TitleTooLong(..) => "PLAN_TITLE_TOO_LONG",
            IntakeError::FieldTooLong(..) => "PLAN_FIELD_TOO_LONG",
            IntakeError::FieldUnknown(_) => "PLAN_FIELD_UNKNOWN",
        }
    }
}

/// A checked plan, ready to become a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidatedPlan {
    /// Newline-normalised content.
    pub content: String,
    /// Lower-case hex SHA-256 of [`Self::content`].
    pub content_sha256: String,
    /// Lower-case hex SHA-256 of the scope fields ([`scope_sha256`]).
    pub scope_sha256: String,
    /// The structured fields in [`FIELDS`] order.
    pub fields: BTreeMap<String, Field>,
    /// The block model of the content.
    pub model: BlockModel,
}

fn section_text(model: &BlockModel, aliases: &[&str]) -> Option<String> {
    let sec = model.sections.iter().find(|s| s.level > 0 && aliases.contains(&s.title.trim().to_lowercase().as_str()))?;
    let text: Vec<&str> = sec.blocks.iter().filter(|b| b.kind != BlockKind::HtmlSource).map(|b| b.text.as_str()).collect();
    let joined = text.join("\n");
    (!joined.trim().is_empty()).then_some(joined)
}

fn metadata_pairs(model: &BlockModel) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let meta = model.sections.first().and_then(|s| s.blocks.iter().find(|b| b.kind == BlockKind::Metadata));
    if let Some(b) = meta {
        for line in b.text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let k = k.trim().to_lowercase().replace(['-', ' '], "_");
                let v = v.trim().trim_matches('"');
                if !k.is_empty() && !v.is_empty() {
                    out.entry(k).or_insert_with(|| v.to_owned());
                }
            }
        }
    }
    out
}

/// The fields that define what the plan promises; identity, time and title are not part of the scope.
pub const SCOPE_FIELDS: &[&str] = &["goal", "scope", "exclusions", "dependencies", "risks", "acceptance_criteria", "expected_output"];

/// Lower-case hex SHA-256 of the scope fields in canonical form: a JSON object with sorted keys,
/// `Not Provided` for a missing field, hashed under the domain `cfa4-plan-review/scope/v1`.
pub fn scope_sha256(fields: &BTreeMap<String, Field>) -> String {
    use sha2::{Digest, Sha256};
    let mut obj = serde_json::Map::new();
    for name in SCOPE_FIELDS {
        let v = fields.get(*name).and_then(Field::value).unwrap_or("Not Provided");
        obj.insert((*name).to_owned(), serde_json::Value::String(v.to_owned()));
    }
    let mut keys: Vec<&String> = obj.keys().collect();
    keys.sort();
    let mut text = String::from("{");
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        text.push_str(&serde_json::Value::String((*k).clone()).to_string());
        text.push(':');
        text.push_str(&obj[*k].to_string());
    }
    text.push('}');
    let mut h = Sha256::new();
    h.update(b"cfa4-plan-review/scope/v1");
    h.update([0u8]);
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Check a submission and build the validated plan.
pub fn validate_submission(sub: &PlanSubmission) -> Result<ValidatedPlan, IntakeError> {
    if sub.content.len() > MAX_CONTENT_BYTES {
        return Err(IntakeError::ContentTooLarge(sub.content.len(), MAX_CONTENT_BYTES));
    }
    if sub.content.contains('\0') {
        return Err(IntakeError::ContentNul);
    }
    let content = normalize_newlines(&sub.content);
    if content.trim().is_empty() {
        return Err(IntakeError::ContentEmpty);
    }
    for k in sub.fields.keys() {
        if !FIELDS.iter().any(|(n, _)| n == k) {
            return Err(IntakeError::FieldUnknown(k.clone()));
        }
    }
    let model = parse_blocks(&content);
    let meta = metadata_pairs(&model);
    let mut fields = BTreeMap::new();
    for (name, aliases) in FIELDS {
        let explicit = sub.fields.get(*name).filter(|v| !v.trim().is_empty()).cloned();
        let from_meta = || meta.get(*name).cloned();
        let from_heading = || if aliases.is_empty() { None } else { section_text(&model, aliases) };
        let from_h1 = || {
            if *name == "title" { model.sections.iter().find(|s| s.level == 1).map(|s| s.title.clone()).filter(|t| !t.is_empty()) } else { None }
        };
        let value = explicit.or_else(from_meta).or_else(from_heading).or_else(from_h1);
        let field = match value {
            Some(v) => {
                let limit = if *name == "title" { MAX_TITLE_CHARS } else { MAX_FIELD_CHARS };
                let n = v.chars().count();
                if n > limit {
                    return Err(if *name == "title" { IntakeError::TitleTooLong(n, limit) } else { IntakeError::FieldTooLong((*name).to_owned(), n, limit) });
                }
                Field::Provided(v)
            }
            None => Field::NotProvided,
        };
        fields.insert((*name).to_owned(), field);
    }
    if fields.get("title") == Some(&Field::NotProvided) {
        return Err(IntakeError::TitleMissing);
    }
    Ok(ValidatedPlan { content_sha256: content_sha256(&content), scope_sha256: scope_sha256(&fields), content, fields, model })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(content: &str) -> PlanSubmission {
        PlanSubmission { content: content.to_owned(), fields: BTreeMap::new() }
    }

    #[test]
    fn missing_fields_are_not_provided() {
        let p = validate_submission(&sub("# Plan\n\ntext\n")).unwrap();
        assert_eq!(p.fields["title"], Field::Provided("Plan".into()));
        assert_eq!(p.fields["goal"], Field::NotProvided);
        assert_eq!(p.fields["risks"], Field::NotProvided);
        let json = serde_json::to_value(&p.fields).unwrap();
        assert_eq!(json["goal"], "Not Provided");
    }

    #[test]
    fn exact_heading_alias_only() {
        let p = validate_submission(&sub("# P\n\n## Goal\n\nship it\n\n## Goals and more\n\nx\n\n## Scope notes\n\ny\n")).unwrap();
        assert_eq!(p.fields["goal"], Field::Provided("ship it".into()));
        assert_eq!(p.fields["scope"], Field::NotProvided);
    }

    #[test]
    fn explicit_wins_and_metadata_works() {
        let mut s = sub("---\nagent_id: a1\ngoal: from meta\n---\n\n# T\n\n## Goal\n\nfrom heading\n");
        s.fields.insert("goal".into(), "explicit".into());
        let p = validate_submission(&s).unwrap();
        assert_eq!(p.fields["goal"], Field::Provided("explicit".into()));
        assert_eq!(p.fields["agent_id"], Field::Provided("a1".into()));
    }

    #[test]
    fn refusals() {
        assert_eq!(validate_submission(&sub("  \n")).unwrap_err().code(), "PLAN_CONTENT_EMPTY");
        assert_eq!(validate_submission(&sub("# a\0")).unwrap_err().code(), "PLAN_CONTENT_NUL");
        assert_eq!(validate_submission(&sub("no heading\n")).unwrap_err().code(), "PLAN_TITLE_MISSING");
        let big = "x".repeat(MAX_CONTENT_BYTES + 1);
        assert_eq!(validate_submission(&sub(&big)).unwrap_err().code(), "PLAN_CONTENT_TOO_LARGE");
        let mut s = sub("# t\n");
        s.fields.insert("bogus".into(), "v".into());
        assert_eq!(validate_submission(&s).unwrap_err().code(), "PLAN_FIELD_UNKNOWN");
    }

    #[test]
    fn scope_hash_ignores_title_but_not_goal() {
        let a = validate_submission(&sub("# A\n\n## Goal\n\nx\n")).unwrap();
        let b = validate_submission(&sub("# B\n\n## Goal\n\nx\n")).unwrap();
        let c = validate_submission(&sub("# A\n\n## Goal\n\ny\n")).unwrap();
        assert_eq!(a.scope_sha256, b.scope_sha256);
        assert_ne!(a.scope_sha256, c.scope_sha256);
    }

    #[test]
    fn crlf_hash_equals_lf_hash() {
        let a = validate_submission(&sub("# t\r\n\r\nx\r\n")).unwrap();
        let b = validate_submission(&sub("# t\n\nx\n")).unwrap();
        assert_eq!(a.content_sha256, b.content_sha256);
        assert_eq!(a.content_sha256.len(), 64);
    }
}
