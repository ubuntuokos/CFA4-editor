//! `.fcproj` project files.
//!
//! A project file is UTF-8 JSON with an explicit schema version:
//!
//! ```json
//! { "format": "cfa4.project", "schema_version": 2, "generator": "CFA4 0.1.0", "project": { … } }
//! ```
//!
//! - **Versioning.** [`SCHEMA_VERSION`] is the version this build writes. Older files are upgraded on
//!   load by a chain of single-step migrations ([`MIGRATIONS`]: v1→v2, v2→v3, …) operating on the
//!   JSON document, so every historical shape only needs one small function. Newer files are refused
//!   with [`FormatError::TooNew`] instead of being half-read (and later overwritten with data loss).
//! - **Atomic saves.** [`atomic_write`] writes a temp file in the destination directory, fsyncs it,
//!   renames it over the target and fsyncs the directory: a crash or power cut during a save leaves
//!   either the old file or the new one, never a torn mix.
//! - **Auto-save naming/rotation** lives in [`autosave`] (`<name>-YYYY-MM-DD_HH-MM-SS.fcproj` in an
//!   `Auto-Save` folder next to the project, oldest pruned beyond the version limit).
//!
//! Schema history:
//! - **v1** (M0–M11): the bare serialized `Project` object with a `"version": 1` field.
//! - **v2** (M11.1): the envelope above; `Project.version` dropped (the envelope carries it).
//! - **v3** (M10.2): graphic clips (`ItemKind::Graphic`, text/shape layers). The shape of older
//!   data is unchanged (no-op step); the bump makes builds without graphics refuse such files
//!   cleanly instead of failing to parse them.
//! - **v4** (M7.4): Essential Sound (clip audio types and settings, `EffectInstance::essential`).
//!   No-op step; older builds would otherwise drop these fields silently when saving.
//! - **v5** (M8.8): colour management (sequence working space, Interpret Footage colour space,
//!   project LUT library). No-op step, for the same reason.
//! - **v6** (M11.7/M11.9): media identity fingerprints and ingest settings. No-op step.
//! - **v7** (M5.5): effect masks (keyframable Bézier mask paths on effect instances). No-op step.
//! - **v8** (M12): multi-camera source sequences, multi-camera clips and merged clips. No-op step;
//!   older builds would drop the camera data when saving.
//! - **v12** (M10.7): graphics templates, rolls / crawls, responsive design (pins, intro / outro),
//!   per-character text styles (`TrackItem::graphic`, `EffectInstance::layer`) and source graphics
//!   (`Project::source_graphics`). No-op step; older builds would drop these fields when saving.
//! - **v13**: all container audio streams, and per-timeline-clip stream selection. Old single-stream
//!   `audio` objects read as stream zero; older builds must refuse new multi-stream projects.
//! - **v14** (M7.9): narrations (`Project::narrations`, Text to Speech). No-op step; older builds
//!   would drop them when saving.
//! - **v15**: project notes (`Project::notes`, Window ▸ Project Notes). No-op step; older builds
//!   would drop them when saving.
//! - **v16** (CFA4-LIVE-STUDIO-001 S1): the live studio's scenes and sources (`Project::studio`).
//!   No-op step; older builds would drop them when saving.
//! - **v17** (CFA4-OBJECT-MASK-PLAN-001 OM-A1b): tracked objects (`Project::objects`). No-op step;
//!   older builds would drop them when saving.
//! - **v18** (CFA4-VIDEO-EXTERNAL-SOURCES-001 F1): where imported external data came from
//!   (`Project::external`). No-op step; older builds would drop the records when saving.
//! - **v19** (CFA4-OPENUSD-3D-001 U1): 3D assets (`Project::scene3d`). No-op step; older builds
//!   would drop them when saving.
//! - **v20** (CFA4-AX-INTERPRETER-001 X3): CFX expressions (`Project::expressions`), source and
//!   parameters only, never the approval. No-op step; older builds would drop them when saving.
//! - **v21** (SUBTITLE-STUDIO-PLAN-001 F2): the Subtitle Studio caption model (track role, named
//!   styles, preserved format data, revision; per cue a stable `cue_uuid`, review state, word times…).
//!   Every field has a default; the step gives each existing cue a UUIDv7 `cue_uuid` and changes
//!   nothing else, so old caption tracks open and save back with their content unchanged (AC-23).
//!   Older builds would drop the new fields when saving.
//! - **v22** (CFA4-THREEJS-PLAN-001 G2): scene core on `Project::scene3d` (cameras, lights, nodes,
//!   Tick keyframes, viewport, stable UUIDs next to `u64` asset ids). The step fills missing asset
//!   UUIDs; older builds would drop the new fields when saving.
//! - **v23** (CFA4-UNREAL-CAPABILITY-ADAPTATION-001 PS-2): a marker's shot reference
//!   (`Marker::shot_ref`). No-op step; older builds would drop it when saving.
//! - **v24** (CFA4-CAMERA-INTELLIGENCE-001 F1): Camera Core (`Project::camera`). No-op step; older
//!   files have no `camera` section and open with an empty default. Older builds would drop the
//!   camera data when saving.
//! - **v25** (CFA4-IMAGE-INTELLIGENCE-001 K2): the strokes of the Paint effect
//!   (`EffectInstance::paint`). No-op step; older builds would drop them when saving.
//! - **v26** (CFA4-AGENTIC-INTELLIGENCE-001 E1): a stable project identity (`Project::project_uuid`).
//!   No-op step; an older file gets its id at its first save.
//! - **v27** (CFA4-EXPLAINER-VIDEO-001 EX3): which clips an explainer build made
//!   (`Project::explainers`). No-op step; older builds would drop the records when saving.
//! - **v28** (CFA4-CONTROL-SURFACE-001 F1b-D): the project's control surface assignments
//!   (`Project::surface_profile`). No-op step; older files have none and open without a project
//!   layer. Older builds would drop it when saving.
//! - **v29** (CFA4-AUDIO-LAYER-MASTER-PLAN-001 M4): the musical score of a sequence
//!   (`Project::scores`). No-op step; older builds would drop the scores when saving.
//! - **v30** (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4): zones and lines on a sequence's picture
//!   (`Sequence::zones`). No-op step; older builds would drop them when saving.
//! - **v35** (CFA4-UPSTREAM-SYNC-001, upstream #1435): marker address, author and exact colour, custom
//!   label colours and the project's saved colours. No-op step; older builds would drop them when saving.
//! - **v36** (CFA4-UPSTREAM-SYNC-001, upstream #2726): Script Project items with linked takes, marks and
//!   thumbnails. No-op step; older builds would drop them when saving.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod atomic;
pub mod autosave;

use cfa4_project::{Project, ProjectView};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use atomic::{atomic_write, atomic_write_new};

/// The `format` tag written in every envelope.
pub const FORMAT_ID: &str = "cfa4.project";

/// Largest project file this build will read (256 MiB, matching the rest of the family). A
/// `.fcproj` is JSON and is read whole, so a larger file would commit several times its size in
/// memory before any validation (audit: CFA4 F1).
pub const MAX_PROJECT_BYTES: u64 = 256 << 20;

/// A migration upgrades a whole document from schema `n` to `n + 1`.
pub type Migration = fn(Value) -> Result<Value, String>;

/// `MIGRATIONS[i]` upgrades schema `i + 1` to `i + 2`. Append one function per schema bump; never
/// edit a shipped one.
pub const MIGRATIONS: &[Migration] = &[
    v1_to_v2, v2_to_v3, v3_to_v4, v4_to_v5, v5_to_v6, v6_to_v7, v7_to_v8, v8_to_v9, v9_to_v10, v10_to_v11, v11_to_v12, v12_to_v13, v13_to_v14, v14_to_v15,
    v15_to_v16, v16_to_v17, v17_to_v18, v18_to_v19, v19_to_v20, v20_to_v21, v21_to_v22, v22_to_v23, v23_to_v24, v24_to_v25, v25_to_v26, v26_to_v27, v27_to_v28,
    v28_to_v29, v29_to_v30, v30_to_v31, v31_to_v32, v32_to_v33, v33_to_v34, v34_to_v35, v35_to_v36,
];

/// The schema version this build writes (and the newest it reads).
pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32 + 1;

/// Oldest schema this build can still upgrade.
pub const OLDEST_SCHEMA: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("not a CFA4 project: {0}")]
    NotAProject(String),
    #[error("this project was saved by a newer version of CFA4 (project schema v{found}); this build reads up to v{supported}. Update CFA4 to open it.")]
    TooNew { found: u32, supported: u32 },
    #[error("project schema v{found} is too old for this build (oldest supported: v{oldest})")]
    TooOld { found: u32, oldest: u32 },
    #[error("upgrading project from schema v{from} to v{}: {msg}", from + 1)]
    Migration { from: u32, msg: String },
    #[error("project file is damaged: {0}")]
    Corrupt(String),
}

/// A project read from disk.
#[derive(Debug)]
pub struct Loaded {
    pub project: Project,
    /// Schema version found in the file (before migration).
    pub schema_version: u32,
    /// The `generator` string of the writer, if recorded.
    pub generator: Option<String>,
    /// What was open when the file was saved (sequence tabs and how each was shown), when the
    /// file records it and it can be read.
    pub view: Option<ProjectView>,
}

impl Loaded {
    /// True when the file was written in an older schema and upgraded on load.
    pub fn migrated(&self) -> bool {
        self.schema_version < SCHEMA_VERSION
    }
}

/// Writer identification stored in the envelope.
pub fn generator() -> String {
    format!("CFA4 {}", env!("CARGO_PKG_VERSION"))
}

#[derive(Serialize)]
struct EnvelopeOut<'a> {
    format: &'static str,
    schema_version: u32,
    generator: String,
    project: &'a Project,
    #[serde(skip_serializing_if = "Option::is_none")]
    view: Option<&'a ProjectView>,
}

#[derive(Deserialize)]
struct EnvelopeIn {
    #[serde(default)]
    generator: Option<String>,
    project: Project,
    /// Kept as JSON until the project itself has loaded: a view that cannot be read is dropped,
    /// it never stops a project from opening.
    #[serde(default)]
    view: Option<Value>,
}

impl EnvelopeIn {
    fn loaded(self, schema_version: u32) -> Loaded {
        let view = self.view.and_then(|v| serde_json::from_value(v).ok());
        let mut project = self.project;
        // The id is file input: anything that is not a UUID is dropped, never used as a key.
        if !project.project_uuid.is_empty() && uuid::Uuid::try_parse(&project.project_uuid).is_err() {
            log::warn!("project id is not a UUID; dropped, a new one is assigned at the next save");
            project.project_uuid.clear();
        }
        Loaded { project, schema_version, generator: self.generator, view }
    }
}

/// Just enough of a document to know which schema it is.
#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    schema_version: Option<u32>,
    /// Bare (pre-envelope) project: its `version` field.
    #[serde(default)]
    version: Option<u32>,
    #[serde(default)]
    items: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    root: Option<serde::de::IgnoredAny>,
}

/// Serialize a project in the current schema. `pretty` = indented (human-diffable; used for the
/// project file itself), compact otherwise (recovery snapshots).
pub fn encode(project: &Project, pretty: bool) -> Vec<u8> {
    encode_with_view(project, None, pretty)
}

/// [`encode`], with what is open in the editor (`view`) stored beside the project. The view is
/// outside the schema's promises: builds that do not know it ignore it, and it is dropped rather
/// than migrated when it cannot be read.
pub fn encode_with_view(project: &Project, view: Option<&ProjectView>, pretty: bool) -> Vec<u8> {
    let env = EnvelopeOut { format: FORMAT_ID, schema_version: SCHEMA_VERSION, generator: generator(), project, view };
    let r = if pretty { serde_json::to_vec_pretty(&env) } else { serde_json::to_vec(&env) };
    // Serializing plain data (string keys, finite numbers or null) cannot fail.
    r.unwrap_or_default()
}

/// Detect the schema version of a parsed document.
pub fn detect_version(doc: &Value) -> Result<u32, FormatError> {
    let probe: Probe = serde_json::from_value(doc.clone()).map_err(|e| FormatError::NotAProject(e.to_string()))?;
    probe_version(&probe)
}

fn probe_version(p: &Probe) -> Result<u32, FormatError> {
    if let Some(v) = p.schema_version {
        if let Some(f) = &p.format
            && !cfa4_project::legacy::format_matches(f, FORMAT_ID)
        {
            return Err(FormatError::NotAProject(format!("format is `{f}`, expected `{FORMAT_ID}`")));
        }
        return Ok(v);
    }
    // Before the envelope (v1) a file was the bare Project object with `version`.
    // Its `version` was 1, or 2 on builds that briefly bumped it when caption tracks were added
    // (same shape; the new field loads with its default). Anything higher is from the future.
    if p.items.is_some() && p.root.is_some() {
        return Ok(match p.version.unwrap_or(1) {
            0..=2 => 1,
            v => v,
        });
    }
    Err(FormatError::NotAProject("no `schema_version` and not a legacy project".into()))
}

/// Read a project file (any supported schema).
pub fn decode(bytes: &[u8]) -> Result<Loaded, FormatError> {
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err(FormatError::Corrupt(format!("project file is {} bytes, over the {MAX_PROJECT_BYTES} byte limit", bytes.len())));
    }
    let probe: Probe = serde_json::from_slice(bytes)
        .map_err(|e| if e.is_syntax() || e.is_eof() { FormatError::Corrupt(e.to_string()) } else { FormatError::NotAProject(e.to_string()) })?;
    let found = probe_version(&probe)?;
    check_supported(found)?;
    if found == SCHEMA_VERSION {
        // Fast path: deserialize straight into the model.
        let env: EnvelopeIn = serde_json::from_slice(bytes).map_err(|e| FormatError::Corrupt(e.to_string()))?;
        return validate_loaded(env.loaded(found));
    }
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| FormatError::Corrupt(e.to_string()))?;
    let doc = migrate_with(MIGRATIONS, doc, found)?;
    let env: EnvelopeIn = serde_json::from_value(doc).map_err(|e| FormatError::Corrupt(format!("after upgrading from schema v{found}: {e}")))?;
    validate_loaded(env.loaded(found))
}

/// Refuse only values that would overflow or exhaust memory later (`Sequence::check_bounds`);
/// structural rules such as overlaps are left to the editor, so projects that open today still open.
fn validate_loaded(mut loaded: Loaded) -> Result<Loaded, FormatError> {
    let dropped = loaded.project.scene3d.sanitize();
    if dropped > 0 {
        log::warn!("scene3d: dropped {dropped} entries above the limits");
    }
    let dropped = loaded.project.expressions.sanitize();
    if dropped > 0 {
        log::warn!("expressions: dropped {dropped} entries above the limits");
    }
    // Embedded LUT text is rendered on the hot path. Drop oversize entries at load time so a
    // hostile project cannot retain an unrenderable multi-megabyte source or repeatedly offer it
    // to renderers. Clips that refer to one simply have no LUT, like a deleted library entry.
    let max_lut = cfa4_project::MAX_LUT_TEXT_BYTES;
    loaded.project.luts.retain(|lut| {
        let keep = lut.text.len() <= max_lut;
        if !keep {
            log::warn!("LUT `{}`: {} bytes, dropping entry above {max_lut} byte limit", lut.name, lut.text.len());
        }
        keep
    });
    // Out-of-range audio stream data is repaired, not refused: failing the load would lose the
    // whole project over one bad index. A media item keeps its first `MAX_AUDIO_STREAMS` streams; a
    // clip pointing past that plays stream 0.
    let max = cfa4_media::MAX_AUDIO_STREAMS;
    for item in loaded.project.items.values_mut() {
        let name = item.name.clone();
        match &mut item.kind {
            cfa4_project::ItemKind::Media(m) => {
                if let Some(video) = &m.info.video
                    && (video.width, video.height) != (0, 0)
                {
                    cfa4_project::validate_frame_size(video.width, video.height).map_err(|e| FormatError::Corrupt(format!("media `{name}`: {e}")))?;
                }
                if m.info.audio_streams.len() > max {
                    log::warn!("media `{name}`: {} audio streams, keeping the first {max}", m.info.audio_streams.len());
                    m.info.audio_streams.truncate(max);
                }
            }
            cfa4_project::ItemKind::Sequence(sequence) => {
                let sequence = std::sync::Arc::make_mut(sequence);
                for clip in sequence.audio_tracks.iter_mut().flat_map(|t| t.items.iter_mut()) {
                    if clip.audio_stream >= max {
                        log::warn!("sequence `{name}`: clip `{}` uses audio stream {}, reset to 0", clip.name, clip.audio_stream);
                        clip.audio_stream = 0;
                    }
                }
            }
            _ => {}
        }
    }
    for item in loaded.project.sequences() {
        if let cfa4_project::ItemKind::Sequence(sequence) = &item.kind {
            sequence.check_bounds().map_err(|e| FormatError::Corrupt(format!("sequence `{}`: {e}", item.name)))?;
        }
    }
    // The live studio's scenes are drawn by the studio host: numbers out of range and sources that
    // cannot be shown are repaired or dropped here, never refused (the rest of the project opens).
    let dropped = loaded.project.studio.repair();
    if dropped > 0 {
        log::warn!("live studio: {dropped} damaged scenes or sources dropped");
    }
    // External-source records come from the file: damaged ones are repaired or dropped here, never
    // refused (the rest of the project opens).
    let dropped = {
        let project = &mut loaded.project;
        cfa4_project::repair_external(&mut project.external, &project.items)
    };
    if dropped > 0 {
        log::warn!("external sources: {dropped} damaged records dropped");
    }
    for item in loaded.project.items.values() {
        if let cfa4_project::ItemKind::Script(doc) = &item.kind {
            doc.validate().map_err(|e| FormatError::Corrupt(format!("script `{}`: {e}", item.name)))?;
        }
    }
    // A missing linked clip must not make an otherwise sound project impossible to open.
    let valid_take_sources: std::collections::HashSet<_> = loaded
        .project
        .items
        .keys()
        .copied()
        .filter(|source| {
            loaded.project.item(*source).is_some_and(|linked| match &linked.kind {
                cfa4_project::ItemKind::Media(_) => true,
                cfa4_project::ItemKind::Subclip { .. } => loaded.project.resolve_media(*source).is_some(),
                cfa4_project::ItemKind::Sequence(sequence) => sequence.multicam.is_some(),
                _ => false,
            })
        })
        .collect();
    for item in loaded.project.items.values_mut() {
        let name = item.name.clone();
        if let Some(doc) = item.as_script_mut() {
            for take in doc.slates.iter_mut().flat_map(|slate| &mut slate.takes) {
                if take.source.is_some_and(|source| !valid_take_sources.contains(&source)) {
                    log::warn!("script `{name}`: take {} lost its source, unlinked", take.id.0);
                    take.source = None;
                }
            }
        }
    }
    // Every new id is `next_id`, read from the file as is. One that lags behind the ids in it (an
    // older build, a hand edit) would hand out an id in use, and the new item replace the old (#2809).
    let project = &mut loaded.project;
    let max = project.max_id();
    let past = max.checked_add(1).ok_or_else(|| FormatError::Corrupt(format!("project ID space exhausted (id {max} in use)")))?;
    if project.next_id < past {
        log::warn!("next id {} is not past the largest id in the project, raised to {past}", project.next_id);
        project.next_id = past;
    }
    if project.next_id > Project::MAX_NEXT_ID {
        return Err(FormatError::Corrupt(format!("project ID space exhausted (next id {})", project.next_id)));
    }
    Ok(loaded)
}

fn check_supported(found: u32) -> Result<(), FormatError> {
    if found > SCHEMA_VERSION {
        return Err(FormatError::TooNew { found, supported: SCHEMA_VERSION });
    }
    if found < OLDEST_SCHEMA {
        return Err(FormatError::TooOld { found, oldest: OLDEST_SCHEMA });
    }
    Ok(())
}

/// Run `table` from schema `from` up to `table.len() + 1`, stamping `schema_version` after each step.
pub fn migrate_with(table: &[Migration], mut doc: Value, from: u32) -> Result<Value, FormatError> {
    let target = table.len() as u32 + 1;
    if from > target {
        return Err(FormatError::TooNew { found: from, supported: target });
    }
    if from == 0 {
        return Err(FormatError::TooOld { found: 0, oldest: 1 });
    }
    for v in from..target {
        let step = table[(v - 1) as usize];
        doc = step(doc).map_err(|msg| FormatError::Migration { from: v, msg })?;
        match doc.as_object_mut() {
            Some(o) => {
                o.insert("schema_version".into(), Value::from(v + 1));
            }
            None => return Err(FormatError::Migration { from: v, msg: "migration produced a non-object document".into() }),
        }
    }
    Ok(doc)
}

/// v1 → v2: wrap the bare project in the envelope and drop the per-project `version` field.
fn v1_to_v2(doc: Value) -> Result<Value, String> {
    let Value::Object(mut project) = doc else { return Err("expected a JSON object".into()) };
    project.remove("version");
    Ok(serde_json::json!({
        "format": FORMAT_ID,
        "schema_version": 2,
        "generator": "CFA4 (schema v1)",
        "project": Value::Object(project),
    }))
}

/// v2 → v3: graphic clips added; existing data needs no change.
fn v2_to_v3(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v3 → v4: Essential Sound fields added; existing data needs no change.
fn v3_to_v4(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v4 → v5: colour-management fields added; existing data needs no change.
fn v4_to_v5(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v5 → v6: media identity and ingest settings added; existing data needs no change.
fn v5_to_v6(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v6 → v7: effect masks (Bézier mask paths as keyframable parameters); existing data needs no change.
fn v6_to_v7(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v7 → v8: multi-camera source sequences / clips and merged clips added; existing data needs no
/// change.
fn v7_to_v8(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v8 → v9: per-media-item transcripts (`project.transcripts`) added; existing data needs no change.
fn v8_to_v9(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v9 → v10: clip time interpolation, Hold Filters, Field Options and audio source channels; the
/// Modify ▸ Audio Channels map; subclips' Restrict Trims flag. Existing data needs no change.
fn v9_to_v10(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v10 → v11: search bins (`project.search_bins`), Flash Cue markers, Project Settings safe areas,
/// capture format and scratch disks. Existing data needs no change.
fn v10_to_v11(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v11 → v12: graphics templates, rolls / crawls, responsive design and per-character text styles
/// on graphic clips, and source graphics. Existing data needs no change.
fn v11_to_v12(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v12 → v13: container audio streams and per-clip stream selection. `MediaInfo` reads the old
/// `audio` field as stream zero; `TrackItem::audio_stream` defaults to zero.
fn v12_to_v13(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v13 → v14: narrations (Text to Speech). Existing data needs no change.
fn v13_to_v14(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v14 → v15: project notes. Existing data needs no change.
fn v14_to_v15(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v15 → v16: the live studio (`Project::studio`). Nothing to convert: older files have none.
fn v15_to_v16(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v16 → v17: tracked objects (`Project::objects`). Nothing to convert: older files have none.
fn v16_to_v17(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v17 → v18: external-source records (`Project::external`). Nothing to convert: older files have none.
fn v17_to_v18(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v18 → v19: 3D assets (`Project::scene3d`, CFA4-OPENUSD-3D-001 U1). Nothing to convert: older
/// files have none.
fn v18_to_v19(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v19 → v20: CFX expressions (`Project::expressions`, CFA4-AX-INTERPRETER-001 X3). Nothing to
/// convert: older files have none.
fn v19_to_v20(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// Deepest JSON nesting the v20 → v21 walk follows (a damaged file must not overflow the stack).
const CUE_WALK_DEPTH: usize = 64;

/// v20 → v21: Subtitle Studio caption model. Gives every cue without one a `cue_uuid` (UUIDv7).
/// Cues that already have a non-empty one keep it; nothing else changes.
fn v20_to_v21(mut doc: Value) -> Result<Value, String> {
    assign_cue_uuids(&mut doc, 0)?;
    Ok(doc)
}

/// v21 → v22: G2 scene core. Gives every 3D asset without a UUID a stable one derived from its
/// `u64` id so a v19/v21 project keeps the same identifiers after save and reopen.
fn v22_to_v23(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v23 → v24: Camera Core (`Project::camera`, CFA4-CAMERA-INTELLIGENCE-001 F1). Nothing to convert:
/// older files have none.
fn v23_to_v24(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v24 → v25: the Paint effect's strokes. Nothing to change in an older project.
fn v24_to_v25(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v25 → v26: stable project identity (`Project::project_uuid`, CFA4-AGENTIC-INTELLIGENCE-001).
/// Nothing to convert: an older file gets its id at its first save.
fn v25_to_v26(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v26 → v27: explainer builds. Existing data needs no change.
fn v26_to_v27(v: Value) -> Result<Value, String> {
    Ok(v)
}

/// v27 → v28: the project's control surface assignments (`Project::surface_profile`). Nothing to
/// convert: older files have none.
fn v27_to_v28(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v28 → v29: the musical scores (`Project::scores`); older files have none.
fn v28_to_v29(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v29 → v30: zones on a sequence (`Sequence::zones`, CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4).
/// Nothing to convert: older files have none.
fn v29_to_v30(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v30 → v31: `Project::reconstructions` (SMI-13); an older project has none.
fn v30_to_v31(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v31 → v32: pitch bend and aftertouch on score tracks. Nothing to convert: older files have
/// none.
fn v31_to_v32(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v32 → v33: smoothing, tapering, the pressure curve and symmetry of Paint strokes
/// (CFA4-IMAGE-INTELLIGENCE-001 K2.3). Nothing to convert: older files have none. The number goes
/// up so that an older build refuses the file instead of drawing the strokes differently.
fn v32_to_v33(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v33 → v34: multi-stop gradient fills of graphic layers (CFA4-BUI-ADAPTATION-001 C2). Nothing to
/// convert: an older layer has no stops and keeps its two-colour ramp. The number goes up so that
/// an older build refuses the file instead of drawing the gradient with two colours.
fn v33_to_v34(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v34 → v35: marker fields, custom label colours, saved colours. Nothing to convert.
fn v34_to_v35(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

/// v35 → v36: Script Project items. Nothing to convert.
fn v35_to_v36(doc: Value) -> Result<Value, String> {
    Ok(doc)
}

fn v21_to_v22(mut doc: Value) -> Result<Value, String> {
    let Some(project) = doc.get_mut("project").and_then(Value::as_object_mut) else {
        return Ok(doc);
    };
    let Some(scene) = project.get_mut("scene3d").and_then(Value::as_object_mut) else {
        return Ok(doc);
    };
    if let Some(Value::Array(assets)) = scene.get_mut("assets") {
        for asset in assets {
            let Some(map) = asset.as_object_mut() else { continue };
            let missing = !matches!(map.get("uuid"), Some(Value::String(s)) if !s.is_empty());
            if missing {
                let id = map.get("id").and_then(Value::as_u64).unwrap_or(0);
                map.insert("uuid".into(), Value::String(cfa4_project::scene3d::Scene3d::stable_uuid("asset", id)));
            }
        }
    }
    Ok(doc)
}

fn assign_cue_uuids(v: &mut Value, depth: usize) -> Result<(), String> {
    if depth > CUE_WALK_DEPTH {
        return Err("project JSON is nested too deeply".into());
    }
    match v {
        Value::Object(map) => {
            if let Some(Value::Array(tracks)) = map.get_mut("caption_tracks") {
                for track in tracks {
                    let Some(Value::Array(cues)) = track.get_mut("captions") else { continue };
                    for cue in cues {
                        if let Value::Object(c) = cue {
                            let missing = !matches!(c.get("cue_uuid"), Some(Value::String(s)) if !s.is_empty());
                            if missing {
                                c.insert("cue_uuid".into(), Value::String(uuid::Uuid::now_v7().to_string()));
                            }
                        }
                    }
                }
            }
            for child in map.values_mut() {
                assign_cue_uuids(child, depth + 1)?;
            }
        }
        Value::Array(items) => {
            for child in items {
                assign_cue_uuids(child, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_id_round_trips_and_a_bad_one_is_dropped() {
        let mut p = Project::new("id");
        p.project_uuid = "0190a0a0-0000-7000-8000-000000000001".into();
        assert_eq!(decode(&encode(&p, false)).unwrap().project.project_uuid, p.project_uuid);
        for bad in ["not-a-uuid", "../../etc/passwd"] {
            p.project_uuid = bad.into();
            assert_eq!(decode(&encode(&p, false)).unwrap().project.project_uuid, "");
        }
        // an older file has no id and gets none on load
        let v24 =
            serde_json::json!({"format": FORMAT_ID, "schema_version": 25, "generator": "t", "project": serde_json::to_value(Project::new("old")).unwrap()});
        assert_eq!(decode(&serde_json::to_vec(&v24).unwrap()).unwrap().project.project_uuid, "");
    }

    #[test]
    fn schema_version_matches_table() {
        assert_eq!(SCHEMA_VERSION, 36);
    }

    /// AC-24: a v20 file with caption tracks opens in v21 with every cue's content unchanged and
    /// a fresh `cue_uuid` on each; saving and loading again keeps those ids.
    #[test]
    fn v20_caption_tracks_open_unchanged_and_get_cue_uuids() {
        let cue = |id: u64, start: i64, text: &str| serde_json::json!({"id": id, "start": start, "duration": 100, "text": text, "speaker": "Ann", "cue_id": "c1", "settings": "line:90%"});
        let old = serde_json::json!({
            "format": FORMAT_ID, "schema_version": 20, "generator": "CFA4 0.10.0",
            "project": {"caption_tracks": [{"id": 1, "captions": [cue(1, 0, "Hello"), cue(2, 200, "<i>Bye</i>")]}]},
        });
        let migrated = migrate_with(MIGRATIONS, old.clone(), 20).unwrap();
        assert_eq!(migrated["schema_version"], SCHEMA_VERSION);
        let cues = migrated["project"]["caption_tracks"][0]["captions"].as_array().unwrap();
        let mut seen = std::collections::HashSet::new();
        for (c, orig) in cues.iter().zip(old["project"]["caption_tracks"][0]["captions"].as_array().unwrap()) {
            let mut stripped = c.clone();
            let id = stripped.as_object_mut().unwrap().remove("cue_uuid").unwrap();
            assert_eq!(&stripped, orig, "content unchanged");
            let id = id.as_str().unwrap().to_string();
            assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
            assert!(seen.insert(id), "ids are unique");
        }
        // Existing ids survive a second walk.
        let again = migrate_with(&[v20_to_v21], migrated.clone(), 1).unwrap();
        assert_eq!(again["project"], migrated["project"]);
    }

    /// T01: a v19/v21 project with a 3D asset and no UUID opens, keeps the asset, and gets a stable UUID.
    #[test]
    fn v19_scene3d_asset_gets_a_stable_uuid() {
        let mut p = Project::new("V19 3D");
        p.scene3d.assets.push(cfa4_project::scene3d::Scene3dAsset {
            id: 9,
            uuid: String::new(),
            name: "tri".into(),
            path: "/tmp/tri.obj".into(),
            sha256: "abc".into(),
            format: "obj".into(),
            importer_version: 1,
            route: Default::default(),
            dependencies: Vec::new(),
            unsupported: Vec::new(),
            summary: Default::default(),
            active_camera: None,
            active_animation: None,
            overrides: Vec::new(),
            humanoid: None,
            extra: Default::default(),
        });
        let mut old: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        old["schema_version"] = serde_json::json!(19);
        if let Some(a) = old["project"]["scene3d"]["assets"][0].as_object_mut() {
            a.remove("uuid");
        }
        let loaded = decode(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(loaded.schema_version, 19);
        assert_eq!(loaded.project.scene3d.assets.len(), 1);
        assert_eq!(loaded.project.scene3d.assets[0].id, 9);
        assert_eq!(loaded.project.scene3d.assets[0].uuid, cfa4_project::scene3d::Scene3d::stable_uuid("asset", 9));
        let saved = encode(&loaded.project, true);
        let again = decode(&saved).unwrap();
        assert_eq!(again.project.scene3d.assets[0].uuid, loaded.project.scene3d.assets[0].uuid);
        assert_eq!(again.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn cue_uuid_walk_refuses_absurd_nesting() {
        let mut v = Value::Null;
        for _ in 0..(CUE_WALK_DEPTH + 8) {
            v = serde_json::json!([v]);
        }
        assert!(v20_to_v21(v).is_err());
    }

    /// A v23 file without a `camera` key migrates to v24 and opens with an empty camera section.
    #[test]
    fn v23_project_without_camera_migrates_to_v24() {
        let p = Project::new("No cameras yet");
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        v["schema_version"] = Value::from(23);
        if let Some(obj) = v["project"].as_object_mut() {
            obj.remove("camera");
        }
        let bytes = serde_json::to_vec(&v).unwrap();
        let loaded = decode(&bytes).unwrap();
        assert_eq!(loaded.schema_version, 23);
        assert!(loaded.migrated());
        assert!(loaded.project.camera.is_empty());
        let saved: Value = serde_json::from_slice(&encode(&loaded.project, false)).unwrap();
        assert_eq!(saved["schema_version"], SCHEMA_VERSION);
        assert!(saved["project"].get("camera").is_none(), "empty camera section is omitted");
        let migrated = migrate_with(MIGRATIONS, v, 23).unwrap();
        assert_eq!(migrated["schema_version"], SCHEMA_VERSION);
        let again = v23_to_v24(migrated.clone()).unwrap();
        assert_eq!(again["project"], migrated["project"]);
    }

    /// F1b-D: a v27 file without `surface_profile` migrates to v28 and opens with no project layer;
    /// a project layer survives save and open unchanged, and an empty one is not written.
    #[test]
    fn v27_project_without_surface_profile_migrates_to_v28_and_the_layer_round_trips() {
        let p = Project::new("No surface layer");
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        v["schema_version"] = Value::from(27);
        assert!(v["project"].get("surface_profile").is_none());
        let loaded = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(loaded.schema_version, 27);
        assert!(loaded.migrated());
        assert!(loaded.project.surface_profile.is_none());
        let migrated = migrate_with(MIGRATIONS, v, 27).unwrap();
        assert_eq!(migrated["schema_version"], SCHEMA_VERSION);
        let again = v27_to_v28(migrated.clone()).unwrap();
        assert_eq!(again["project"], migrated["project"]);

        let mut with_layer = Project::new("Surface layer");
        let layer = serde_json::json!({"devices": [{"device": "midi:k:p", "bindings": [{"control": {"kind": "midi", "channel": 0, "midiKind": "cc", "number": 1}, "command": "playback.toggle"}]}]});
        with_layer.surface_profile = Some(layer.clone());
        let back = decode(&encode(&with_layer, false)).unwrap();
        assert_eq!(back.project.surface_profile, Some(layer));
        assert_eq!(back.schema_version, SCHEMA_VERSION);
    }

    /// A v29 file has no zones and opens; zones are saved, read back unchanged and bounded.
    #[test]
    fn v29_project_without_zones_migrates_to_v30_and_zones_round_trip() {
        use cfa4_project::zone::{Zone, ZoneId, ZoneShape};
        let mut p = Project::new("Zones");
        let id = p.new_sequence("Main", cfa4_project::SequenceSettings::default(), 1, 1, None);
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        assert!(!v.to_string().contains("\"zones\""), "an empty list is omitted");
        v["schema_version"] = Value::from(29);
        let old = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(old.migrated());
        assert!(old.project.sequence(id).unwrap().zones.is_empty());

        let zone = ZoneId(p.alloc_id());
        let line = ZoneShape::Line { from: cfa4_geom::Vec2::new(0.1, 2.0), to: cfa4_geom::Vec2::new(300.0, 2.5) };
        p.sequence_mut(id).unwrap().zones.push(Zone { id: zone, name: "Gate".into(), shape: line });
        let again = decode(&encode(&p, false)).unwrap();
        assert_eq!(again.project.sequence(id).unwrap().zones, p.sequence(id).unwrap().zones);
        assert!(again.project.max_id() >= zone.0);
        let twice = p.sequence(id).unwrap().zones[0].clone();
        p.sequence_mut(id).unwrap().zones.push(twice);
        assert!(decode(&encode(&p, false)).is_err(), "one id used twice is refused");
    }

    #[test]
    fn v30_project_without_reconstructions_migrates_to_v31_and_they_round_trip() {
        use cfa4_project::reconstruction::{Reconstruction, ReconstructionFile};
        let mut p = Project::new("Recon");
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        assert!(!v.to_string().contains("\"reconstructions\""), "an empty map is omitted");
        v["schema_version"] = Value::from(30);
        let old = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(old.migrated());
        assert!(old.project.reconstructions.is_empty());

        let file = ReconstructionFile { file: "splat.ply".into(), sha256: "0".repeat(64), bytes: 9, splats: 1 };
        let item = Reconstruction {
            dir: "/r".into(),
            job_id: "j".into(),
            engine: "Brush".into(),
            engine_version: "0.3.0".into(),
            profile: "balanced".into(),
            unit: "unscaled".into(),
            files: vec![file],
            limitations: Vec::new(),
        };
        p.reconstructions.insert("id".into(), item.clone());
        let again = decode(&encode(&p, false)).unwrap();
        assert_eq!(again.project.reconstructions.get("id"), Some(&item));
    }

    #[test]
    fn damaged_sequence_settings_are_rejected_before_rendering() {
        let mut p = Project::new("Invalid sequence");
        let id = p.new_sequence("Bad", cfa4_project::SequenceSettings::default(), 1, 1, None);
        for (width, height, sample_rate) in [(0, 90, 48000), (160, 0, 48000), (160, 90, 0), (65536, 90, 48000), (32768, 16384, 48000)] {
            let settings = &mut p.sequence_mut(id).unwrap().settings;
            (settings.width, settings.height, settings.sample_rate) = (width, height, sample_rate);
            assert!(matches!(decode(&encode(&p, false)), Err(FormatError::Corrupt(_))));
        }
    }

    /// #210 review: load-time validation refuses only overflowing values. A project that breaks a
    /// structural rule an older build may have written (overlapping or zero-length clips) still
    /// opens, as it did before; and 16K sequences are not "too large".
    #[test]
    fn structural_rule_breaks_still_open() {
        use cfa4_project::{ItemKind, SequenceSettings, TrackKind};
        use cfa4_time::{FrameRate, Tick, TimeRange};
        let mut p = Project::new("Legacy");
        let rate = FrameRate::FPS_24;
        let layer =
            p.add_item("Layer", cfa4_project::Label::Iris, ItemKind::AdjustmentLayer { width: 1920, height: 1080, rate, duration: rate.tick_of(48) }, None);
        let settings = SequenceSettings { width: 15360, height: 8640, ..Default::default() };
        let seq = p.new_sequence("Sequence 01", settings, 1, 1, None);
        let range = TimeRange::new(Tick::ZERO, rate.tick_of(48));
        let a = p.make_track_item(layer, TrackKind::Video, Tick::ZERO, range, rate).unwrap();
        let b = p.make_track_item(layer, TrackKind::Video, rate.tick_of(24), range, rate).unwrap();
        let mut c = p.make_track_item(layer, TrackKind::Video, rate.tick_of(200), range, rate).unwrap();
        c.duration = Tick::ZERO;
        p.sequence_mut(seq).unwrap().video_tracks[0].items = vec![a.into(), b.into(), c.into()];
        assert!(p.sequence(seq).unwrap().check().is_err(), "the sequence breaks the editor's invariants");
        let loaded = decode(&encode(&p, false)).unwrap_or_else(|e| panic!("a project that opened before is refused: {e}"));
        assert_eq!(loaded.project.sequence(seq).unwrap().video_tracks[0].items.len(), 3);
    }

    #[test]
    fn roundtrip_current() {
        let p = Project::new("Round Trip");
        for pretty in [true, false] {
            let b = encode(&p, pretty);
            let l = decode(&b).unwrap();
            assert_eq!(l.project, p);
            assert_eq!(l.schema_version, SCHEMA_VERSION);
            assert!(!l.migrated());
            assert_eq!(l.generator.as_deref(), Some(generator().as_str()));
        }
    }

    /// A LUT saved by a build without metadata opens, and saving it adds no fields.
    #[test]
    fn a_lut_without_metadata_opens_and_stays_as_it_was() {
        let old = r#"{"id":"lut1","name":"Look","source_path":null,"format":"cube","text":""}"#;
        let lut: cfa4_project::ProjectLut = serde_json::from_str(old).unwrap();
        assert_eq!((&lut.input_space, &lut.output_space, &lut.kind), (&None, &None, &None));
        assert_eq!(serde_json::to_string(&lut).unwrap(), old);
    }

    #[test]
    fn damaged_script_ids_are_rejected_and_missing_links_are_unbound_on_load() {
        use cfa4_project::{ItemId, ItemKind, Label, ScriptColor, ScriptDocument, ScriptSlate, ScriptSlateId, ScriptTake, ScriptTakeId};
        use std::sync::Arc;
        let mut p = Project::new("script validation");
        let doc = ScriptDocument::from_text("one\ntwo").unwrap();
        let first = doc.lines[0].id;
        let second = doc.lines[1].id;
        let script = p.add_item("dialogue", Label::Blue, ItemKind::Script(Arc::new(doc)), None);
        assert!(decode(&encode(&p, false)).is_ok());
        let doc = p.item_mut(script).unwrap().as_script_mut().unwrap();
        doc.lines[1].id = first;
        assert!(matches!(decode(&encode(&p, false)), Err(FormatError::Corrupt(_))));
        let doc = p.item_mut(script).unwrap().as_script_mut().unwrap();
        doc.lines[1].id = second;
        doc.next_id = second.0;
        assert!(matches!(decode(&encode(&p, false)), Err(FormatError::Corrupt(_))));
        let doc = p.item_mut(script).unwrap().as_script_mut().unwrap();
        doc.next_id = 5;
        doc.slates.push(ScriptSlate {
            id: ScriptSlateId(3),
            name: "setup".into(),
            thumbnail_line: None,
            thumbnail_x: None,
            takes: vec![ScriptTake {
                id: ScriptTakeId(4),
                source: Some(ItemId(999)),
                source_name: "gone".into(),
                start_line: first,
                end_line: second,
                thumbnail_time: None,
                color: ScriptColor::Blue,
                line_colors: vec![],
                offscreen_lines: vec![],
                marks: vec![],
                source_identity: None,
            }],
        });
        // Both load repairs must apply together: stale project IDs and missing Script sources.
        p.next_id = script.0;
        let repaired = decode(&encode(&p, false)).unwrap();
        assert!(repaired.project.next_id > script.0);
        let take = &repaired.project.item(script).unwrap().as_script().unwrap().slates[0].takes[0];
        assert_eq!(take.source, None);
        assert_eq!(take.source_name, "gone");
        p.item_mut(script).unwrap().as_script_mut().unwrap().slates[0].takes[0].source = None;
        assert!(decode(&encode(&p, false)).is_ok(), "unlinked take slots remain valid");
    }

    #[test]
    fn oversized_embedded_luts_are_dropped_on_load() {
        let mut p = Project::new("LUT limit");
        p.luts.push(cfa4_project::ProjectLut {
            id: "huge".into(),
            name: "huge".into(),
            source_path: None,
            format: "cube".into(),
            text: "#".repeat(cfa4_project::MAX_LUT_TEXT_BYTES + 1).into(),
            input_space: None,
            output_space: None,
            kind: None,
        });
        let loaded = decode(&encode(&p, false)).unwrap();
        assert!(loaded.project.luts.is_empty());
    }

    /// What is open is stored beside the project. A file without it, or with one that cannot be
    /// read, opens all the same.
    #[test]
    fn the_view_is_kept_beside_the_project_and_never_stops_a_file_from_opening() {
        use cfa4_project::{ItemId, SequenceSettings, SequenceView};
        let mut p = Project::new("Tabs");
        let seq = p.new_sequence("Sequence 01", SequenceSettings::default(), 1, 1, None);
        let view = ProjectView {
            open_sequences: vec![seq],
            active_sequence: Some(seq),
            sequences: [(seq, SequenceView { pps: 80.0, scroll: 1.5, v_scroll: 0.0, a_scroll: 4.0, video_track_h: 60.0, audio_track_h: 56.0 })].into(),
            playheads: [(seq, cfa4_time::Tick(3 * cfa4_time::TICKS_PER_SECOND))].into(),
        };
        for pretty in [true, false] {
            let l = decode(&encode_with_view(&p, Some(&view), pretty)).unwrap();
            assert_eq!((l.view.as_ref(), &l.project), (Some(&view), &p));
            assert_eq!(decode(&encode(&p, pretty)).unwrap().view, None);
        }
        // the project is the same bytes with or without a view beside it
        let mut doc: Value = serde_json::from_slice(&encode_with_view(&p, Some(&view), false)).unwrap();
        assert_eq!(doc["project"], serde_json::from_slice::<Value>(&encode(&p, false)).unwrap()["project"]);
        // a view that is not one: dropped, the project loads
        for junk in [serde_json::json!(7), serde_json::json!({"open_sequences": {"a": 1}}), serde_json::json!({"sequences": [1]}), Value::Null] {
            doc["view"] = junk;
            let l = decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
            assert_eq!((l.view, &l.project), (None, &p));
        }
        // unknown ids are not this crate's business (the editor checks them against the project)
        doc["view"] = serde_json::json!({"open_sequences": [424242]});
        assert_eq!(decode(&serde_json::to_vec(&doc).unwrap()).unwrap().view.unwrap().open_sequences, [ItemId(424242)]);
    }

    /// A clip with unresolved "auto" points (NaN) is written with `null` coordinates. Such a file
    /// used to be refused as damaged; it opens, and the points are still "auto".
    #[test]
    fn auto_points_written_as_null_open_again() {
        use cfa4_project::{ItemKind, SequenceSettings, TrackKind};
        use cfa4_time::{FrameRate, Tick, TimeRange};
        let mut p = Project::new("Imported");
        let layer = p.add_item(
            "Layer",
            cfa4_project::Label::Iris,
            ItemKind::AdjustmentLayer { width: 3840, height: 2160, rate: FrameRate::FPS_24, duration: FrameRate::FPS_24.tick_of(48) },
            None,
        );
        let seq = p.new_sequence("Sequence 01", SequenceSettings::default(), 1, 1, None);
        let ti = p.make_track_item(layer, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, FrameRate::FPS_24.tick_of(48)), FrameRate::FPS_24).unwrap();
        p.sequence_mut(seq).unwrap().video_tracks[0].items.push(ti.into());
        for pretty in [true, false] {
            let bytes = encode(&p, pretty);
            let text = String::from_utf8(bytes.clone()).unwrap();
            assert!(text.replace([' ', '\n'], "").contains(r#"{"Vec2":{"x":null,"y":null}}"#), "the file holds NaN points as null");
            let l = decode(&bytes).unwrap_or_else(|e| panic!("a file with `null` points is refused: {e}"));
            let motion = l.project.sequence(seq).unwrap().video_tracks[0].items[0].effect("motion").unwrap().clone();
            let anchor = motion.params["anchor"].value.as_vec2().unwrap();
            assert!(anchor.x.is_nan() && anchor.y.is_nan(), "still auto");
            assert_eq!(motion.params["scale"].value.as_f64(), Some(100.0));
            assert_eq!(encode(&l.project, pretty), bytes, "and the file is written back the same");
            // a `null` where no "auto" exists is still a damaged file
            let broken = text.replacen("3840", "null", 1);
            assert!(matches!(decode(broken.as_bytes()), Err(FormatError::Corrupt(_))));
        }
    }

    #[test]
    fn envelope_has_explicit_schema_version() {
        let v: Value = serde_json::from_slice(&encode(&Project::new("x"), true)).unwrap();
        assert_eq!(v["schema_version"], SCHEMA_VERSION);
        assert_eq!(v["format"], FORMAT_ID);
        assert!(v["project"]["items"].is_object());
        assert!(v["project"].get("version").is_none());
    }

    /// Roadmap A1 / owner decision 2026-10-24: projects saved by the upstream application open in
    /// CFA4, and the next save writes CFA4's own tag.
    #[test]
    fn opens_upstream_projects_and_saves_them_as_cfa4() {
        let mut p = Project::new("Old project");
        p.name = "Old project".into();
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        v["format"] = Value::from(cfa4_project::legacy::PROJECT_FORMAT);
        let loaded = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(loaded.project.name, "Old project");
        let saved: Value = serde_json::from_slice(&encode(&loaded.project, false)).unwrap();
        assert_eq!(saved["format"], FORMAT_ID);
    }

    /// OM-A1b: tracked objects are saved with the project, an empty map writes no key, a v16 file
    /// (no `objects`) loads and is upgraded, and a damaged track refuses to load.
    #[test]
    fn tracked_objects_round_trip_and_old_files_load() {
        use cfa4_project::object::{ObjectId, ObjectSource, ObjectTrack};
        let mut p = Project::new("Objects");
        let item = p.alloc_id();
        p.objects.insert(cfa4_project::ItemId(item), vec![ObjectTrack::new(ObjectId(1), "Dog", ObjectSource::Manual)]);
        let loaded = decode(&encode(&p, false)).unwrap();
        assert_eq!(loaded.project.objects, p.objects);
        let plain: Value = serde_json::from_slice(&encode(&Project::new("x"), false)).unwrap();
        assert!(plain["project"].get("objects").is_none());
        // a v16 file has no `objects` key
        let mut v: Value = serde_json::from_slice(&encode(&Project::new("Old"), false)).unwrap();
        v["schema_version"] = Value::from(16);
        let old = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(old.project.objects.is_empty());
        assert_eq!(old.schema_version, 16);
        assert!(old.migrated());
        // a track whose JSON breaks the rules (label too long) refuses to load
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        v["project"]["objects"][item.to_string()][0]["label"] = Value::from("x".repeat(10_000));
        assert!(decode(&serde_json::to_vec(&v).unwrap()).is_err());
    }

    /// CFA4-LIVE-STUDIO-001 S1: the live studio's scenes are saved with the project, and a damaged
    /// source is dropped on load instead of refusing the project.
    #[test]
    fn live_studio_scenes_round_trip_and_are_repaired() {
        use cfa4_project::{SourceKind, SourceTransform, StudioScene, StudioSource};
        let mut p = Project::new("Studio");
        let scene = p.alloc_id();
        let src = p.alloc_id();
        p.studio.scenes.push(StudioScene {
            id: scene,
            name: "Main".into(),
            sources: vec![StudioSource {
                id: src,
                name: "Title".into(),
                kind: SourceKind::text("Hello"),
                transform: SourceTransform::default(),
                visible: true,
                mix: Default::default(),
            }],
        });
        p.studio.current = Some(scene);
        let loaded = decode(&encode(&p, false)).unwrap();
        assert_eq!(loaded.project.studio, p.studio);
        // an empty studio writes no key
        let plain: Value = serde_json::from_slice(&encode(&Project::new("x"), false)).unwrap();
        assert!(plain["project"].get("studio").is_none());
        // a position far off the canvas, an id past `next_id` and a current scene that is gone
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        v["project"]["studio"]["scenes"][0]["sources"][0]["transform"]["x"] = Value::from(1e300);
        v["project"]["studio"]["scenes"][0]["sources"][0]["id"] = Value::from(5000);
        v["project"]["studio"]["current"] = Value::from(77);
        let loaded = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        let st = &loaded.project.studio;
        assert_eq!(st.current, Some(scene), "a missing current scene falls back to the first");
        assert_eq!(st.scenes[0].sources[0].transform.x, cfa4_project::studio::MAX_POSITION);
        assert!(loaded.project.next_id > 5000, "studio ids count for next_id");
    }

    /// READY-V2.6: a studio source of an unknown type does not stop the project from opening.
    #[test]
    fn a_studio_source_of_an_unknown_type_leaves_the_project_openable() {
        let mut p = Project::new("x");
        let scene = p.alloc_id();
        let src = p.alloc_id();
        p.studio.scenes.push(cfa4_project::StudioScene {
            id: scene,
            name: "Main".into(),
            sources: vec![cfa4_project::StudioSource {
                id: src,
                name: "Title".into(),
                kind: cfa4_project::SourceKind::text("Hello"),
                transform: cfa4_project::SourceTransform::default(),
                visible: true,
                mix: Default::default(),
            }],
        });
        let mut v: Value = serde_json::from_slice(&encode(&p, false)).unwrap();
        let sources = v["project"]["studio"]["scenes"][0]["sources"].as_array_mut().unwrap();
        sources.insert(0, serde_json::json!({"id": 900, "name": "Camera 1", "kind": {"type": "capture", "device": "card0"}}));
        let loaded = decode(&serde_json::to_vec(&v).unwrap()).expect("the project opens");
        assert_eq!(loaded.project.name, p.name);
        assert_eq!(loaded.project.studio, p.studio, "the unknown source is left out, the rest is as saved");
    }

    /// CFA4-VIDEO-EXTERNAL-SOURCES-001 F1: external-source records are saved with the project, and
    /// damaged ones are repaired or dropped on load, never refused.
    #[test]
    fn external_records_round_trip_and_are_repaired() {
        use cfa4_project::{ExternalRecord, Produced, Retrieval};
        let sha = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let mut p = Project::new("x");
        let item = p.new_sequence("Seq", cfa4_project::SequenceSettings::default(), 1, 1, None);
        let record = ExternalRecord {
            provider: "file:srt".into(),
            external_id: None,
            url: None,
            api_version: None,
            retrieval: Retrieval::UserFile { file_name: "a.srt".into() },
            content_sha256: sha.into(),
            licence: None,
            tos: None,
            fields: Default::default(),
            produced: vec![Produced::Captions],
            revision: 1,
        };
        p.external.insert(item, vec![record]);
        let bytes = encode(&p, false);
        assert_eq!(decode(&bytes).expect("opens").project.external, p.external);
        // an empty map writes no key
        let plain: Value = serde_json::from_slice(&encode(&Project::new("x"), false)).unwrap();
        assert!(plain["project"].get("external").is_none());
        // a record of a missing item and one with a damaged hash are dropped; the project still opens
        let mut v: Value = serde_json::from_slice(&bytes).unwrap();
        let key = item.0.to_string();
        let mut bad = v["project"]["external"][&key][0].clone();
        bad["content_sha256"] = Value::from("nope");
        v["project"]["external"][&key].as_array_mut().unwrap().push(bad.clone());
        v["project"]["external"]["9999"] = serde_json::json!([bad]);
        let loaded = decode(&serde_json::to_vec(&v).unwrap()).expect("the project opens");
        assert_eq!(loaded.project.external, p.external);
    }

    #[test]
    fn refuses_newer() {
        let mut v: Value = serde_json::from_slice(&encode(&Project::new("x"), false)).unwrap();
        v["schema_version"] = Value::from(SCHEMA_VERSION + 1);
        let e = decode(&serde_json::to_vec(&v).unwrap()).unwrap_err();
        assert!(matches!(e, FormatError::TooNew { .. }));
        assert!(e.to_string().contains("newer version of CFA4"), "{e}");
    }

    #[test]
    fn rejects_foreign_and_damaged() {
        assert!(matches!(decode(br#"{"hello": 1}"#), Err(FormatError::NotAProject(_))));
        assert!(matches!(decode(br#"{"format":"other","schema_version":1}"#), Err(FormatError::NotAProject(_))));
        let b = encode(&Project::new("x"), false);
        assert!(matches!(decode(&b[..b.len() / 2]), Err(FormatError::Corrupt(_))));
    }

    #[test]
    fn chain_runs_each_step_in_order() {
        fn a(mut d: Value) -> Result<Value, String> {
            d["trail"] = Value::from(format!("{}a", d["trail"].as_str().unwrap_or("")));
            Ok(d)
        }
        fn b(mut d: Value) -> Result<Value, String> {
            d["trail"] = Value::from(format!("{}b", d["trail"].as_str().unwrap_or("")));
            Ok(d)
        }
        fn fail(_: Value) -> Result<Value, String> {
            Err("boom".into())
        }
        let table: &[Migration] = &[a, b, a];
        let out = migrate_with(table, serde_json::json!({}), 1).unwrap();
        assert_eq!(out["trail"], "aba");
        assert_eq!(out["schema_version"], 4);
        let out = migrate_with(table, serde_json::json!({}), 3).unwrap();
        assert_eq!(out["trail"], "a");
        let out = migrate_with(table, serde_json::json!({"x": 1}), 4).unwrap();
        assert_eq!(out, serde_json::json!({"x": 1}));
        assert!(matches!(migrate_with(table, serde_json::json!({}), 5), Err(FormatError::TooNew { found: 5, supported: 4 })));
        let e = migrate_with(&[a, fail], serde_json::json!({}), 1).unwrap_err();
        assert!(matches!(e, FormatError::Migration { from: 2, .. }), "{e}");
    }
}
