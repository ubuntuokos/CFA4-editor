// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! CFA4 Humanizer core (`CFA4-HUMANIZER-001` H1a text, H2 delivery, H3 consistency). No model, no I/O: it checks that a
//! rewritten text kept what must not change, gives advisory style hints, and tidies whitespace.
//!
//! The check is fail-closed: [`verify`] returns a [`VerifiedRewrite`] only when nothing protected
//! was lost or added. Names are recognised only where they are capitalised inside a sentence;
//! names that only ever open a sentence must be passed as `terms`.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod check;
mod delivery;
mod protect;
mod style;

pub use check::{CheckInput, Finding, Timed, Verdict, check};
pub use delivery::{DeliveryPlan, LENGTH_SCALE, Phrase, Refit, Say, plan_delivery};
pub use protect::{Change, Kind, Span, VerifiedRewrite, Violation, extract_protected, verify};
pub use style::{Hint, hints, normalize};

/// Longest text accepted, in bytes.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
/// Most glossary terms accepted.
pub const MAX_TERMS: usize = 500;
/// Longest glossary term, in bytes.
pub const MAX_TERM_BYTES: usize = 200;

/// Why a text could not be checked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HumanizeError {
    #[error("the text is longer than {MAX_TEXT_BYTES} bytes")]
    TooLarge,
    #[error("too many or too long glossary terms")]
    BadTerms,
    #[error("{0}")]
    Delivery(String),
    #[error("the rewrite changed protected content")]
    Violations(Vec<Violation>),
}

pub(crate) fn check_size(text: &str, terms: &[String]) -> Result<(), HumanizeError> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(HumanizeError::TooLarge);
    }
    if terms.len() > MAX_TERMS || terms.iter().any(|t| t.len() > MAX_TERM_BYTES) {
        return Err(HumanizeError::BadTerms);
    }
    Ok(())
}
