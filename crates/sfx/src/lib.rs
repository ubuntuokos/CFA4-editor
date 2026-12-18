//! CFA4 sound-effect catalogue (layer L2), phase F7 of `CFA4-FINAL-PLAN` (decision C-11).
//!
//! A catalogue is a folder with an `sfx.json` manifest and the sound files it lists. **No sound is
//! shipped with CFA4** (R6.4; the donor's sound library was removed, nothing of it is used): the
//! person downloads sounds from a source whose licence allows it and lists each one with its source
//! and licence, so the licence can be shown and checked later.
//!
//! * An entry is only usable when its file exists inside the folder (no `..`, no symbolic link) and
//!   matches its recorded SHA-256; the licence is checked against the application's open list by the
//!   engine ([`manifest::License`] only carries it).
//! * One bad entry never takes the catalogue down: it comes back as a [`Rejected`] with the reason.
//! * The application only reads catalogues; nothing here writes a file.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod library;
pub mod limits;
pub mod manifest;

pub use library::{Library, SfxError, hash_file, verify};
pub use manifest::{Entry, License, ManifestError, Rejected, parse_manifest, safe_relative};
