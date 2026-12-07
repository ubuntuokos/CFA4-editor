//! Errors as values with a stable class and code.

use thiserror::Error;

/// What kind of problem a rejected input had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorClass {
    /// Over a size or count limit.
    TooLarge,
    /// Nested deeper than the limit.
    TooDeep,
    /// Not valid UTF-8 or JSON.
    Syntax,
    /// Valid JSON that does not match the schema.
    Schema,
    /// Matches the schema but breaks a rule (ranges, ordering, determinism).
    Semantic,
    /// Missing, unknown or non-open licence.
    Licence,
    /// Unsafe path: traversal, absolute, symlink, not a plain file.
    Path,
    /// Same content already registered under another id.
    Duplicate,
    /// Registry capacity or state problem.
    Storage,
}

impl ErrorClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorClass::TooLarge => "too_large",
            ErrorClass::TooDeep => "too_deep",
            ErrorClass::Syntax => "syntax",
            ErrorClass::Schema => "schema",
            ErrorClass::Semantic => "semantic",
            ErrorClass::Licence => "licence",
            ErrorClass::Path => "path",
            ErrorClass::Duplicate => "duplicate",
            ErrorClass::Storage => "storage",
        }
    }
}

/// A rejected recipe, file or request. `code` is stable (`RECIPE_*`); `path` names the offending
/// field (`steps[2].keys[1].at`) or file when there is one.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{code}: {message}{}", path.as_deref().map(|p| format!(" (at {p})")).unwrap_or_default())]
pub struct RecipeError {
    pub class: ErrorClass,
    pub code: &'static str,
    pub message: String,
    pub path: Option<String>,
}

impl RecipeError {
    pub fn new(class: ErrorClass, code: &'static str, message: impl Into<String>) -> Self {
        RecipeError { class, code, message: message.into(), path: None }
    }

    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}
