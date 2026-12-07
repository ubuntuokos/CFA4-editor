//! CFA4 Recipe & Motion Engine core (layer L2), phase F1 of `CFA4-FINAL-PLAN` (layer A).
//!
//! A recipe is declarative data: a named, parameterised motion description made of timed steps with
//! keyframes, a licence record and a provenance record. This crate defines the schema ([`schema`]),
//! reads and validates untrusted bytes ([`parse`], [`validate`]), keeps recipes in a versioned
//! registry with search and duplicate detection ([`registry`]) and loads a folder of recipe files
//! without following symlinks or leaving the folder ([`fsload`]). It has no UI, no database and no
//! donor code; every time is an exact [`cfa4_time::Tick`] and nothing in a recipe can depend on a
//! clock, a random source or other external state (the determinism rule, G-8 of the plan).
//!
//! Errors are values with a stable class and code ([`RecipeError`]); a failed import never changes
//! the registry.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod artifact;
pub mod error;
pub mod fsload;
pub mod limits;
pub mod parse;
pub mod registry;
pub mod schema;
pub mod search;
pub mod validate;

pub use artifact::{ApprovalStatus, ArtifactMeta, RecipeUse};
pub use error::{ErrorClass, RecipeError};
pub use parse::parse_recipe;
pub use registry::{ImportOutcome, Registry};
pub use schema::Recipe;
