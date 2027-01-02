//! CFA4 sound-effect catalogue and Sound Design (layer L2).
//!
//! The file catalogue is phase F7 of `CFA4-FINAL-PLAN` (decision C-11): a folder with an
//! `sfx.json` manifest and the sound files it lists. **No sound is shipped with CFA4** (R6.4;
//! the donor's sound library was removed, nothing of it is used): the person downloads sounds
//! from a source whose licence allows it and lists each one with its source and licence, so the
//! licence can be shown and checked later.
//!
//! * An entry is only usable when its file exists inside the folder (no `..`, no symbolic link) and
//!   matches its recorded SHA-256; the licence is checked against the application's open list by the
//!   engine ([`manifest::License`] only carries it).
//! * One bad entry never takes the catalogue down: it comes back as a [`Rejected`] with the reason.
//! * The application only reads catalogues; nothing here writes a file.
//!
//! Sound Design (`CFA4-AUDIO-LAYER-MASTER-PLAN-001` M5) adds deterministic, AI-free procedural
//! Foley / nature / machine synthesis ([`scene::SoundDesignScene`]), a `pgvector`-ready
//! [`catalog::AudioSearchDescriptor`] and an optional [`ai::AiFoleyProvider`] hook that defaults
//! to offline with zero network calls (R4.7, AC-03, AC-22). Existing catalogue types stay
//! backward compatible.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod ai;
pub mod catalog;
pub mod dsp;
pub mod error;
pub mod generators;
pub mod library;
pub mod limits;
pub mod manifest;
pub mod pcm;
pub mod rng;
pub mod scene;

pub use ai::{AiFoleyProvider, AiFoleyRequest, OfflineAiFoley, default_ai_foley_provider, render_ai_or_procedural};
pub use catalog::{
    AudioSearchDescriptor, CatalogQuery, EmbeddingMeta, SfxCatalogEntry, SfxCategory, SpectralFeatures, analyze_features, check_descriptor, search_catalog,
};
pub use error::DesignError;
pub use generators::{
    ClothParams, EngineParams, FootstepParams, GENERATORS, HumParams, ImpactParams, ParamSpec, ProceduralKind, RainParams, WaterParams, WindParams,
    render_duration, render_mono,
};
pub use library::{Library, SfxError, hash_file, verify};
pub use manifest::{Entry, License, ManifestError, Rejected, parse_manifest, safe_relative};
pub use pcm::{DEFAULT_SAMPLE_RATE, MAX_LAYERS, PlanarAudio, SUPPORTED_SAMPLE_RATES};
pub use scene::{FoleyLayer, SoundDesignScene};

/// Exact media time used by every Sound Design timestamp (AC-05).
pub use cfa4_time::Tick;
