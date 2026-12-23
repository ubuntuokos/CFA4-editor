//! Structured import/export report for Camera Tracking Exchange (F5).
//!
//! Same idea as AAF/USD: nothing is dropped silently. Every conversion, omitted
//! field and unsupported format is a named entry.

use serde::{Deserialize, Serialize};

/// How one source element fared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExchangeClass {
    /// Came through, but the mapping is approximate or a unit/axis conversion ran.
    Converted,
    /// Left out because CFA4 cannot represent it, or the format is not implemented.
    Unsupported,
    /// Left out on purpose (documented decision).
    Skipped,
}

impl ExchangeClass {
    pub fn name(self) -> &'static str {
        match self {
            Self::Converted => "converted",
            Self::Unsupported => "unsupported",
            Self::Skipped => "skipped",
        }
    }
}

/// One report row. `code` is stable; `detail` is for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeEntry {
    pub class: ExchangeClass,
    pub code: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// What an import or export could not keep exactly.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeReport {
    pub entries: Vec<ExchangeEntry>,
}

impl ExchangeReport {
    pub fn converted(&mut self, code: impl Into<String>, detail: impl Into<String>) {
        self.push(ExchangeClass::Converted, code, detail, None);
    }

    pub fn converted_at(&mut self, location: impl Into<String>, code: impl Into<String>, detail: impl Into<String>) {
        self.push(ExchangeClass::Converted, code, detail, Some(location.into()));
    }

    pub fn unsupported(&mut self, code: impl Into<String>, detail: impl Into<String>) {
        self.push(ExchangeClass::Unsupported, code, detail, None);
    }

    pub fn unsupported_at(&mut self, location: impl Into<String>, code: impl Into<String>, detail: impl Into<String>) {
        self.push(ExchangeClass::Unsupported, code, detail, Some(location.into()));
    }

    pub fn skipped(&mut self, code: impl Into<String>, detail: impl Into<String>) {
        self.push(ExchangeClass::Skipped, code, detail, None);
    }

    fn push(&mut self, class: ExchangeClass, code: impl Into<String>, detail: impl Into<String>, location: Option<String>) {
        self.entries.push(ExchangeEntry { class, code: code.into(), detail: detail.into(), location });
    }

    pub fn count_class(&self, class: ExchangeClass) -> usize {
        self.entries.iter().filter(|e| e.class == class).count()
    }

    pub fn has_unsupported(&self) -> bool {
        self.entries.iter().any(|e| e.class == ExchangeClass::Unsupported)
    }

    pub fn class_summary(&self) -> String {
        [ExchangeClass::Converted, ExchangeClass::Unsupported, ExchangeClass::Skipped]
            .into_iter()
            .filter_map(|c| match self.count_class(c) {
                0 => None,
                n => Some(format!("{n} {}", c.name())),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn mentions(&self, needle: &str) -> bool {
        self.entries.iter().any(|e| e.code.contains(needle) || e.detail.contains(needle))
    }
}
