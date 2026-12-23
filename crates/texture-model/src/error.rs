use serde::{Deserialize, Serialize};

/// Stable machine-readable code of one rule violation (never renamed once released).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationCode {
    SchemaVersion,
    BadId,
    BadHash,
    BadUri,
    BadText,
    Count,
    Dimension,
    Duplicate,
    OutOfRange,
    ColorSpace,
    NormalConvention,
    AlphaMode,
    MipPolicy,
    MissingFallback,
    UnknownChannel,
    NotFinite,
    Inconsistent,
}

impl ViolationCode {
    /// Stable name used in diagnostics and tests.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SchemaVersion => "schema_version",
            Self::BadId => "bad_id",
            Self::BadHash => "bad_hash",
            Self::BadUri => "bad_uri",
            Self::BadText => "bad_text",
            Self::Count => "count",
            Self::Dimension => "dimension",
            Self::Duplicate => "duplicate",
            Self::OutOfRange => "out_of_range",
            Self::ColorSpace => "color_space",
            Self::NormalConvention => "normal_convention",
            Self::AlphaMode => "alpha_mode",
            Self::MipPolicy => "mip_policy",
            Self::MissingFallback => "missing_fallback",
            Self::UnknownChannel => "unknown_channel",
            Self::NotFinite => "not_finite",
            Self::Inconsistent => "inconsistent",
        }
    }
}

/// One broken rule: where (a JSON-pointer-like path) and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub code: ViolationCode,
    pub path: String,
    pub message: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}: {}", self.code.as_str(), self.path, self.message)
    }
}

/// Why a manifest was refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("manifest is {len} bytes, the limit is {max}")]
    TooLarge { len: usize, max: usize },
    #[error("manifest JSON: {0}")]
    Json(String),
    #[error("manifest has no usable schema_version")]
    MissingVersion,
    #[error("manifest schema_version {found} is not supported (this build writes {supported}); a newer CFA4 is needed")]
    UnsupportedVersion { found: u64, supported: u32 },
    #[error("manifest breaks {} rule(s): {}", .0.len(), summary(.0))]
    Invalid(Vec<Violation>),
}

fn summary(v: &[Violation]) -> String {
    v.iter().take(3).map(ToString::to_string).collect::<Vec<_>>().join("; ")
}

impl Error {
    /// The violations, when this is a rule failure.
    pub fn violations(&self) -> &[Violation] {
        match self {
            Self::Invalid(v) => v,
            _ => &[],
        }
    }

    /// True when `code` is among the violations.
    pub fn has(&self, code: ViolationCode) -> bool {
        self.violations().iter().any(|v| v.code == code)
    }
}
