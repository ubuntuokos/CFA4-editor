//! CFA4 style packages (layer L2), phase F6c of `CFA4-FINAL-PLAN` (decisions W-5 and D-23).
//!
//! A **style** is a folder: a `STYLE.md` (a small header, then prose) and any files that belong to it.
//! The header names the style's `roles`, its `motifs` and its `tokens` (a token is a recipe parameter
//! the style sets: `<recipe-id>.<parameter>: value`). Every file of the folder counts into one
//! SHA-256 identity ([`package::read_package`]), so a style that changed is a different style. The
//! project's `TASTE.md` says which style it follows with `extends: <style-id>@<hash>` ([`taste`]) and
//! may override tokens.
//!
//! * Reading never fails on a bad field: the field is left out and a [`Diagnostic`] says so
//!   ([`header`]). Only a folder that cannot be trusted (a symlink, a missing or oversized `STYLE.md`,
//!   too many files) is refused.
//! * The format is CFA4's own (D-23): no compatibility with any other tool is promised, and no code
//!   or text of another project is used.
//! * The style's prose is a description of a taste, never a template: nothing here copies it into a
//!   project.
//! * The application only reads styles; nothing here writes a file.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod header;
pub mod limits;
pub mod package;
pub mod taste;

pub use header::{Diagnostic, Style, TokenValue, parse_style};
pub use package::{StyleError, read_library, read_package};
pub use taste::{Taste, parse_taste};
