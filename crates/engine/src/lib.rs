//! The CFA4 engine façade.
//!
//! Every user-visible action is a command with a stable id (`sequence.addEdit`,
//! `timeline.trim`, `markers.markIn`…) and JSON parameters, dispatched through
//! [`Session::execute`]. The egui UI, the CLI, the control channel and the MCP server all use this
//! one entry point; that is what makes the UI swappable and the whole app agent-drivable.
//!
//! The project is an `Arc<Project>` edited copy-on-write; undo keeps whole-project snapshots (cheap
//! thanks to structural sharing: the tracks of a sequence and the clips of a track are
//! `cfa4_project::Shared` values, so an edit copies only what it changes).

// `sequence.inspect` builds a clip's JSON with one `json!` call, past the default limit
#![recursion_limit = "256"]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod aaf_omf;
mod adm_swap;
pub mod agent_host;
pub mod ai_jobs_approval;
pub mod ai_jobs_commands;
pub mod ai_provider;
pub mod ai_runtime;
pub mod ai_tools;
pub mod as02_import;
mod atrac_convert;
pub mod auto_previews;
#[cfg(test)]
mod auto_previews_tests;
pub mod autosave;
pub mod background;
mod background_fx;
#[cfg(test)]
mod background_fx_tests;
pub mod beat_markers;
pub mod calibration_noise;
pub mod camera;
pub mod camera_hw;
pub mod camera_profiles;
pub mod camera_proxies;
pub mod caption_revision;
pub mod captions;
pub mod captions_titles;
pub mod clip_ops;
pub mod cloner;
pub mod color;
pub mod command_meta;
pub mod commands;
pub mod contact_sheet;
pub mod control_surfaces;
mod copy_commands;
pub mod creative_workflow;
pub mod credits;
pub mod dcp_drive;
pub mod dcp_export;
pub mod dcp_import;
pub mod dcp_package;
pub mod dcp_repair;
pub mod dcp_validation;
mod dcpomatic;
mod dcpomatic_export;
pub mod delivery_check;
pub mod demo;
pub mod dialog_defaults;
pub mod doc_path;
pub mod essential_sound;
pub mod export_queue_store;
pub mod export_tools;
pub mod expr;
pub mod external_approval;
pub mod external_fetch_plan;
pub mod external_import;
pub mod external_log;
pub mod external_prefs;
mod eyedropper;
mod fx_editor;
pub mod gate;
mod gesture;
pub mod gesture_evdev;
pub mod gesture_runtime;
pub mod gesture_ui;
mod graphic_describe;
mod graphic_lines;
mod graphic_merge;
pub mod hdr_vivid_analyze;
mod hfr_timecode;
mod mxf_labels;
pub mod particle_emitter;
pub mod texture_cmds;
mod tlx_inspect;
pub use graphic_merge::manual_of as graphic_manual_of;
pub mod explainer;
#[cfg(test)]
mod explainer_tests;
pub mod grade_exchange;
mod graphic_frames;
pub mod graphic_templates;
pub mod graphics;
pub mod hardware_prefs;
pub mod hte;
pub mod humanize;
pub mod ingest;
mod inspect_filter;
pub mod interchange;
mod kdm;
pub mod keyboard;
mod keyframe_clip;
mod keyframe_move;
mod layer_ids;
mod layered_import;
#[cfg(test)]
mod layered_import_tests;
pub mod legibility;
pub mod live;
mod live_data;
pub mod ltc_read;
mod marker_edit;
mod marker_export;
pub mod marker_exports;
pub mod masks;
pub mod media_browser;
pub mod media_index;
pub mod media_pool;
mod media_queue;
pub mod media_route;
pub mod media_watch;
pub mod mixer;
pub mod multicam;
pub mod multicam_auto;
pub mod narration;
pub mod objects;
pub mod objects_track;
mod opatom;
mod pack;
mod palette;
pub use palette::saved_colors;
pub mod paint;
pub mod panels;
pub mod parenting;
pub mod paste_media;
pub mod perf;
pub mod pkg;
pub mod plan;
pub mod plane_track;
pub mod post_export;
pub mod presets;
pub mod previews;
pub mod prfpset;
pub mod program_overlay;
pub mod project_archive;
pub mod project_check;
pub(crate) mod project_id;
pub mod project_manager;
pub mod project_panel;
pub mod project_tools;
pub mod proxies;
pub mod qc;
pub mod quick_clip;
pub mod quick_clip_captions;
pub mod quick_clip_dub;
pub mod quick_clip_fit;
pub mod quick_clip_reframe;
pub mod quick_clip_reveal;
pub mod quick_clip_suggest;
pub mod quick_clip_template;
pub mod quick_clip_variants;
mod raw_adapter;
pub mod recipes;
pub mod recon;
mod redline;
pub mod relink;
pub mod remix;
pub mod render_events;
pub mod render_job;
pub mod render_sliced;
mod route_cmd;
pub mod scene3d;
pub mod scene3d_core;
mod scene3d_validate;
pub mod scene_detect;
pub mod scopes;
pub mod score;
pub mod script_commands;
pub mod security;
pub mod segment_detect;
mod segment_io;
mod segments;
pub mod sequence_extras;
pub mod sequence_profiles;
pub mod sequence_tools;
pub mod settings;
pub mod sfx;
pub mod short_clips;
pub mod shortcut_presets;
pub mod shortcuts;
pub mod shots;
pub mod silence;
mod skills;
pub mod slip;
pub mod smart_cut;
mod smart_cut_mkv;
mod smart_cut_mpeg;
mod smart_cut_ranges;
mod smart_render;
pub mod social;
pub mod source_monitor;
pub mod spatial;
pub mod spatial_analysis;
pub mod spatial_apply;
pub mod spatial_zones;
pub mod spectrogram;
pub mod stabilizer_analyze;
pub mod studio;
pub mod styles;
pub mod surface_builtin;
pub mod surface_edit;
pub mod surface_feedback;
pub mod surface_osc_lan;
pub mod surface_out;
pub mod surface_profile;
pub mod surface_project;
pub mod surface_runtime;
pub mod sync;
pub mod tacks;
mod task_history;
pub mod task_host;
pub mod text_extrude;
pub mod timecode_sync;
pub mod timeline_adapter;
pub mod track_apply;
pub mod transcript;
pub mod trim;
mod user_luts;
pub mod variants;
pub mod vdb;
pub mod viewport3d;
pub mod viewport3d_geometry;
pub mod voiceover;
pub mod youtube_chapters;

use std::sync::Arc;

use cfa4_edit::EditCtx;
use cfa4_project::{ClipId, ItemId, Project, Sequence, TrackId, TrackKind};
use cfa4_time::{FrameRate, Tick, TimeRange};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use cfa4_color::Lut;
pub use cfa4_export as export;
pub use cfa4_project as project;
pub use cfa4_render as render;
pub use cfa4_time as time;
pub use commands::{CommandSpec, command_specs, find as find_command};
pub use media_pool::MediaPool;

/// Draws a Program frame as opaque sRGB RGBA8 bytes off the CPU (the desktop monitors' GPU
/// compositor), for [`Session::try_render_program_rgba8_using`]: `w`, `h`, pixels and whether the
/// GPU drew it (false when the frame's plan already was a CPU picture it hands back). `None`
/// leaves the frame to the CPU renderer.
pub trait DisplayRenderer {
    fn render_rgba8(
        &mut self,
        project: &Project,
        seq: ItemId,
        t: Tick,
        opts: cfa4_render::RenderOptions,
        sources: &dyn cfa4_render::SourceProvider,
    ) -> Option<(usize, usize, Vec<u8>, bool)>;

    /// Draw the assist views of an SDR monitor frame (`w` pixels wide) in place. `false` leaves
    /// `px` untouched for the CPU pass.
    fn assist_rgba8(&mut self, _assist: &cfa4_render::assist::Assist, _lut: Option<&cfa4_color::Lut>, _w: usize, _px: &mut [u8]) -> bool {
        false
    }
}

/// [`Session::try_render_program_assist`]'s frame.
pub struct AssistFrame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub offline: Vec<media_pool::OfflineMedia>,
    pub on_gpu: bool,
    /// The unit the thresholds were read in: "ire" or "nits".
    pub unit: &'static str,
    /// The false-colour scale, when false colour is on.
    pub legend: Vec<cfa4_render::assist::Zone>,
    /// A monitoring LUT was asked for and is not there (removed from the project).
    pub lut_missing: bool,
}

/// The OS temp folder; `/tmp` on wasm32, where `std::env::temp_dir()` panics ("no filesystem on
/// this platform"). Use this instead of `std::env::temp_dir()` in any code the web build runs.
pub fn temp_dir() -> std::path::PathBuf {
    if cfg!(target_arch = "wasm32") {
        return std::path::PathBuf::from("/tmp");
    }
    if let Some(dir) = TEMP_OVERRIDE.read().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        return dir.clone();
    }
    std::env::temp_dir()
}

/// `dir` once it exists (created if missing); `None` when it cannot be made.
pub(crate) fn usable_temp_dir(dir: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    dir.filter(|d| std::fs::create_dir_all(d).is_ok() && d.is_dir())
}

/// Settings ▸ Locations ▸ Temporary files folder, once it exists (see [`set_temp_dir`]).
static TEMP_OVERRIDE: std::sync::RwLock<Option<std::path::PathBuf>> = std::sync::RwLock::new(None);

/// Make [`temp_dir`] answer `dir` (created if missing), or the OS temp folder again for `None`.
/// A folder that cannot be created leaves the OS one in place. Returns the folder now in use.
pub fn set_temp_dir(dir: Option<std::path::PathBuf>) -> std::path::PathBuf {
    let dir = usable_temp_dir(dir);
    *TEMP_OVERRIDE.write().unwrap_or_else(std::sync::PoisonError::into_inner) = dir;
    temp_dir()
}

/// A folder under [`temp_dir`] that only this user can enter, created fresh the first time it is asked
/// for and the same for the rest of the process (a new one if the cached folder was removed). Use it, not a fixed name in the shared temp folder:
/// another local user can pre-create that name and plant links in it. An error when no folder could
/// be created (a missing `TMPDIR`): callers must not fall back to creating the path themselves, which
/// would make it with the default mode.
pub fn private_temp_dir() -> std::io::Result<std::path::PathBuf> {
    use std::hash::{BuildHasher, Hasher};
    // The folder and the (device, inode) it was created with.
    static DIR: std::sync::Mutex<Option<(std::path::PathBuf, Option<(u64, u64)>)>> = std::sync::Mutex::new(None);
    fn identity(p: &std::path::Path) -> Option<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), m.ino()))
    }
    let mut cached = DIR.lock().unwrap_or_else(|e| e.into_inner());
    // A folder removed or swapped since (a temp cleaner, then another user's folder or link at the
    // same name) is replaced by a new private one, not recreated by a caller with the default mode.
    // shortcut: this is a check at reuse; a swap between the check and the write needs directory-handle I/O.
    if let Some((d, _)) = cached.as_ref().filter(|(d, id)| std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()) && identity(d) == *id) {
        return Ok(d.clone());
    }
    let mut last = None;
    for _ in 0..16 {
        let nonce = std::collections::hash_map::RandomState::new().build_hasher().finish();
        let path = temp_dir().join(format!("CFA4-{nonce:016x}"));
        let mut dir = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
        // `create` fails when the name exists, so a folder someone else made is never accepted
        match dir.create(&path) {
            Ok(()) => {
                *cached = Some((path.clone(), identity(&path)));
                return Ok(path);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no private temp folder")))
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("unknown command `{0}`")]
    UnknownCommand(String),
    #[error("command `{0}` is not available right now: {1}")]
    Disabled(String, String),
    #[error("invalid parameters for `{cmd}`: {msg}")]
    BadParams { cmd: String, msg: String },
    /// A `human_only` command (ADR 0026, R5.12) reached the shared entry point.
    #[error("HUMAN_ONLY_REFUSED: command `{0}` can only be run from the GUI's own user-gesture path")]
    HumanOnlyRefused(String),
    /// A `human_only` preference (DP-14: the external-source switches) reached the shared entry point.
    #[error("HUMAN_ONLY_REFUSED: preference `{0}` can only be set from the GUI's own user-gesture path")]
    HumanOnlyPrefRefused(String),
    /// An `ai.job.approve` decision named a job step that is not in `PENDING_REVIEW` (WP5).
    #[error("CONFLICT_STALE_VERSION: job `{id}` step {version} is {current}, not PENDING_REVIEW; nothing was changed")]
    StaleVersion { id: String, version: u32, current: String },
    /// A caption command carried an `expectedRevision` that is not the track's revision (AC-16).
    #[error(
        "CONFLICT_STALE_REVISION: caption track {track} is at revision {current}, the command expected {expected}; nothing was changed. Changed since {expected}: {changes}"
    )]
    StaleRevision { track: u64, expected: u64, current: u64, changes: String },
    /// F3.4: an external entry (CLI, control channel, MCP) ran a caption-changing command without
    /// `expectedRevision` (AC-16).
    #[error(
        "EXPECTED_REVISION_REQUIRED: `{0}` changes a caption track, so it needs `expectedRevision` (the track's `revision` from `captions.list`), or `\"any\"` to overwrite knowingly; nothing was changed"
    )]
    ExpectedRevisionRequired(String),
    /// E1: a prepared plan's `baseRevision` is not the project's current revision.
    #[error("PLAN_REVISION_CONFLICT: plan expected revision {expected}, project is at {current}; nothing was changed")]
    PlanRevisionConflict { expected: u64, current: u64 },
    #[error("no active sequence")]
    NoSequence,
    #[error("edit failed: {0}")]
    Edit(#[from] cfa4_edit::EditError),
    #[error("media: {0}")]
    Media(#[from] cfa4_media::MediaError),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Host services (file access, clipboard…) injected by the frontend.
pub trait Services: Send + Sync {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>>;
    /// Read a whole file, refusing one over `max` bytes. Hosts that can read natively override
    /// this so an oversize file is refused before its bytes fill memory.
    fn read_file_bounded(&self, path: &str, max: u64) -> std::io::Result<Vec<u8>> {
        let bytes = self.read_file(path)?;
        if bytes.len() as u64 > max {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{path}: {} bytes is over the {max} byte limit", bytes.len())));
        }
        Ok(bytes)
    }
    fn write_file(&self, path: &str, data: &[u8]) -> std::io::Result<()>;
    /// Publish a complete new file only when the final path is unoccupied. Publication must
    /// reject a concurrent collision; a prior existence check alone is insufficient.
    /// Return `ErrorKind::AlreadyExists` for an occupied final path so the importer can retry
    /// with a numbered name; return other errors without publishing a partial file.
    /// Hosts without this operation fail closed.
    fn write_file_new(&self, _path: &str, _data: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "exclusive file creation is unavailable on this host"))
    }
    /// Size of a file in bytes (an error when it is missing). Hosts should override this: the
    /// default reads the whole file.
    fn file_size(&self, path: &str) -> std::io::Result<u64> {
        self.read_file(path).map(|b| b.len() as u64)
    }
    /// Up to `len` bytes of a file starting at `offset` (fewer at the end of the file).
    fn read_range(&self, path: &str, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        let b = self.read_file(path)?;
        let a = (offset as usize).min(b.len());
        Ok(b[a..(a + len).min(b.len())].to_vec())
    }
    /// A random-access reader for a media file, so containers are opened without reading the
    /// whole file (web: `Blob` range reads). `None`: the host has none; media are read whole.
    fn reader(&self, _path: &str) -> Option<std::io::Result<cfa4_media::SharedReader>> {
        None
    }
    /// File names in a directory (image sequence detection). `None`: the host cannot list
    /// directories; sequences are then found by probing consecutive frame numbers.
    fn list_dir(&self, _dir: &str) -> Option<std::io::Result<Vec<String>>> {
        None
    }
    /// A loader the media pool keeps for reading files later (image sequence frames on demand).
    /// `None`: the frames are read when the sequence is opened.
    fn file_loader(&self) -> Option<cfa4_media::sequence::FrameLoader> {
        None
    }
    /// Exports are encoded in memory and handed to [`Services::write_file`] (hosts without a
    /// filesystem, e.g. the web: the file is then offered as a download). Otherwise they stream
    /// to the output path.
    fn export_in_memory(&self) -> bool {
        false
    }
    /// Entries of a directory with their kind, size and date (the Media Browser). The default
    /// derives them from [`Services::list_dir`] (every name a file).
    fn list_entries(&self, dir: &str) -> Option<std::io::Result<Vec<media_browser::DirEntry>>> {
        self.list_dir(dir).map(|r| r.map(|names| names.into_iter().map(|name| media_browser::DirEntry { name, ..Default::default() }).collect()))
    }
    /// Drives and network locations (Media Browser ▸ Local Drives / Network).
    fn volumes(&self) -> Vec<media_browser::Volume> {
        Vec::new()
    }
    /// The user's home directory (where the Media Browser starts).
    fn home_dir(&self) -> Option<String> {
        None
    }
}

/// Native filesystem services.
pub struct FsServices;
impl Services for FsServices {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }
    fn read_file_bounded(&self, path: &str, max: u64) -> std::io::Result<Vec<u8>> {
        cfa4_media::reader::read_regular_file_bounded(std::path::Path::new(path), max)
    }
    fn write_file(&self, path: &str, data: &[u8]) -> std::io::Result<()> {
        // Atomic + durable: temp file in the same directory, fsync, rename, fsync the directory.
        cfa4_format::atomic_write(std::path::Path::new(path), data)
    }
    fn write_file_new(&self, path: &str, data: &[u8]) -> std::io::Result<()> {
        let path = std::path::Path::new(path);
        let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
        std::fs::create_dir_all(dir).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                std::io::Error::new(std::io::ErrorKind::NotADirectory, format!("{} is not a directory: {error}", dir.display()))
            } else {
                error
            }
        })?;
        match std::fs::symlink_metadata(path) {
            Ok(_) => return Err(std::io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        cfa4_format::atomic_write_new(path, data)
    }
    fn file_size(&self, path: &str) -> std::io::Result<u64> {
        let m = std::fs::metadata(path)?;
        if m.is_file() { Ok(m.len()) } else { Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("{path} is not a file"))) }
    }
    fn list_dir(&self, dir: &str) -> Option<std::io::Result<Vec<String>>> {
        let dir = if dir.is_empty() { "." } else { dir };
        Some(std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()))
    }
    fn file_loader(&self) -> Option<cfa4_media::sequence::FrameLoader> {
        Some(std::sync::Arc::new(|p: &str| std::fs::read(p)))
    }
    /// Media are read in place from the open file: a clip costs its index, not its size.
    #[cfg(unix)]
    fn reader(&self, path: &str) -> Option<std::io::Result<cfa4_media::SharedReader>> {
        Some(cfa4_media::reader::FileReader::open(std::path::Path::new(path)).map(|r| std::sync::Arc::new(r) as cfa4_media::SharedReader))
    }
    fn list_entries(&self, dir: &str) -> Option<std::io::Result<Vec<media_browser::DirEntry>>> {
        Some(media_browser::std_list_entries(dir))
    }
    fn volumes(&self) -> Vec<media_browser::Volume> {
        media_browser::std_volumes()
    }
    fn home_dir(&self) -> Option<String> {
        media_browser::std_home_dir()
    }
    fn read_range(&self, path: &str, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut out = Vec::with_capacity(len);
        f.take(len as u64).read_to_end(&mut out)?;
        Ok(out)
    }
}

/// A point in the undo history (its top step), from [`Session::undo_mark`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndoMark(Option<usize>);

/// Undo history of whole-project snapshots. Each step is its label, the project before (undo) or
/// after (redo) it, and the id of the command that made it (None for an edit made outside
/// [`Session::execute`]); the History panel draws that command's icon.
#[derive(Clone, Default)]
pub struct History {
    pub undo: Vec<(String, Arc<Project>, Option<String>)>,
    pub redo: Vec<(String, Arc<Project>, Option<String>)>,
    /// Labels of all applied states, oldest first (History panel).
    pub limit: usize,
    /// Key of the last [`Session::edit_merged`] step: a continuous gesture (a fader drag) with the
    /// same key folds into that one undo step.
    pub merge_key: Option<String>,
    /// While [`Session::edit_group`] runs: the undo length when the group began. The group ends as
    /// one step holding the state before its first edit, so every later edit of the group drops its
    /// "before" snapshot at once instead of keeping a whole-project copy per edit (N edits would
    /// otherwise hold O(N²) memory).
    group_base: Option<usize>,
    /// While a group runs with [`Session::edit_group`]: a later edit changes the working project in
    /// place instead of copying it first, so it cannot be taken back alone. One that fails here sets
    /// this, and the group then fails as a whole and rolls back. [`Session::edit_group_isolated`] keeps
    /// every edit atomic for a group that carries on after a failed edit.
    group_failed: bool,
    /// The running group is isolated: each edit in it is atomic (see [`Session::edit_group_isolated`]).
    group_isolated: bool,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// The History panel's Delete Redoable Actions: removes every step that Redo would bring
    /// back. The project and the undo steps stay as they are. Returns how many steps were removed.
    pub fn delete_redoable(&mut self) -> usize {
        let n = self.redo.len();
        self.redo.clear();
        n
    }
    /// The History panel's Clear History: removes every undo and redo step. The project stays as
    /// it is. Returns how many steps were removed.
    pub fn clear(&mut self) -> usize {
        let n = self.undo.len() + self.redo.len();
        self.undo.clear();
        self.redo.clear();
        self.merge_key = None;
        n
    }
}

/// Source patching / track targeting (the track header "V1/A1" source buttons + target toggles).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Targeting {
    /// Timeline tracks targeted for navigation / paste / match frame.
    pub targeted: Vec<TrackId>,
    /// Destination track for the source's video (source patch), None = unpatched.
    pub video_dest: Option<TrackId>,
    pub audio_dest: Option<TrackId>,
}

/// A gap on one track of the active sequence (see [`EditorState::gap_selection`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapSelection {
    pub track: TrackId,
    pub range: TimeRange,
}

/// An effect of a clip (`effects.select`): its id and which of the clip's effects with that id it
/// is (0 = the first). Not its index, which applying an effect shifts (standard effects go first).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectSel {
    pub clip: ClipId,
    pub effect: String,
    pub instance: usize,
}

impl EffectSel {
    /// The selection of `effects[index]` of `clip`.
    pub fn of(clip: ClipId, effects: &[cfa4_project::EffectInstance], index: usize) -> Option<Self> {
        let id = &effects.get(index)?.effect;
        let instance = effects.iter().take(index).filter(|e| &e.effect == id).count();
        Some(Self { clip, effect: id.clone(), instance })
    }

    /// Where the selected effect is in the clip's `effects`.
    pub fn index(&self, effects: &[cfa4_project::EffectInstance]) -> Option<usize> {
        effects.iter().enumerate().filter(|(_, e)| e.effect == self.effect).nth(self.instance).map(|(i, _)| i)
    }
}

/// Editing state that commands depend on (not project data, but headless-relevant).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EditorState {
    pub active_sequence: Option<ItemId>,
    /// Playhead per sequence.
    pub playheads: std::collections::BTreeMap<ItemId, Tick>,
    /// Item loaded in the Source monitor and its playhead (media time).
    pub source_item: Option<ItemId>,
    pub source_playhead: Tick,
    /// Clips opened in the Source monitor, most recent first: the Source panel's list of recent
    /// clips (#313). Kept up to date after every command; items gone from the project drop out.
    #[serde(default)]
    pub source_history: Vec<ItemId>,
    /// Selected timeline items.
    pub selection: Vec<ClipId>,
    /// Selected project panel items.
    pub project_selection: Vec<ItemId>,
    pub targeting: std::collections::BTreeMap<ItemId, Targeting>,
    pub snapping: bool,
    pub linked_selection: bool,
    /// The Timeline's "Insert and overwrite sequences as nests or individual clips" toggle, turned
    /// off: a sequence edits in as its clips instead of one nested clip.
    #[serde(default)]
    pub sequences_as_clips: bool,
    /// Open sequences (timeline tabs), in tab order.
    pub open_sequences: Vec<ItemId>,
    /// How each sequence is shown in the Timeline panel (zoom, scroll, track heights): every
    /// sequence keeps its own. The frontend writes the active sequence's view here as it changes
    /// and takes a sequence's view from here when it becomes the active one.
    #[serde(default)]
    pub timeline_views: std::collections::BTreeMap<ItemId, cfa4_project::SequenceView>,
    /// The window is in quick mode (Quick Clip, CREATIVE-001 0.4 F1): `quickClip.open` sets it,
    /// `quickClip.openInEditor` clears it. Which sequence is the quick clip is project data.
    #[serde(default)]
    pub quick_clip: bool,
    /// Timeline clipboard (serialized track items with their relative track index).
    #[serde(skip)]
    pub clipboard: Vec<(TrackKind, usize, cfa4_project::TrackItem)>,
    pub default_video_transition: String,
    pub default_audio_transition: String,
    /// Selected edit points (trim mode).
    #[serde(default)]
    pub edit_points: Vec<trim::EditPoint>,
    /// Trim Monitor Out/In shift counters for the selected edit point.
    #[serde(default)]
    pub trim_shift: trim::TrimShift,
    /// Selected captions (caption tracks / Captions panel).
    #[serde(default)]
    pub caption_selection: Vec<ClipId>,
    /// Selected transitions (clicked in the Timeline): Effect Controls shows one, Delete removes
    /// them. Selecting clips clears it and selecting transitions clears the clip selection.
    #[serde(default)]
    pub transition_selection: Vec<cfa4_project::TransitionId>,
    /// The selected gap (#648, #668): empty time on one track, clicked in the Timeline, from the
    /// end of a clip (or the sequence start) up to the next clip. Delete, Backspace and Ripple
    /// Delete close it. Selecting clips, transitions or edit points clears it, and so does an edit
    /// that changes the gap.
    #[serde(default)]
    pub gap_selection: Option<GapSelection>,
    /// Selected layers (indices among the graphic layers, 0 = back) of the selected graphic clip.
    #[serde(default)]
    pub graphic_layers: Vec<usize>,
    /// The mask being edited on the Program monitor (Effect Controls selection).
    #[serde(default)]
    pub selected_mask: Option<masks::MaskSel>,
    /// The mask of a transition being edited on the Program monitor (F10-C20a, Mask Reveal);
    /// selecting it clears `selected_mask` and the other way round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_transition_mask: Option<masks::TransitionMaskSel>,
    /// The effect selected in Effect Controls (its header or one of its properties): Motion and
    /// Transform show their handles on the Program monitor. Selecting a mask clears it, and
    /// selecting an effect clears the mask selection.
    #[serde(default)]
    pub selected_effect: Option<EffectSel>,
    /// Zones and object boxes over the Program monitor's picture (`spatial.overlay.set`).
    #[serde(default)]
    pub spatial_overlay: spatial_analysis::SpatialOverlay,
    /// Multi-Camera Audio Follows Video: switching a multi-camera clip's angle switches its linked
    /// audio clips too.
    #[serde(default)]
    pub multicam_audio_follows_video: bool,
    /// Multi-Camera view settings: grid layout and page, selection order, preview monitor,
    /// playback quality, transmit.
    #[serde(default)]
    pub multicam_view: multicam::MulticamView,
    /// Audio Clip Mixer automation mode per audio track (track id → mode; missing = Read):
    /// Latch / Touch / Write record the clip Volume and Panner moves as clip keyframes.
    #[serde(default)]
    pub clip_mixer_modes: std::collections::BTreeMap<u64, cfa4_project::AutomationMode>,
    /// Sequence ▸ Selection Follows Playhead: moving the playhead selects the clips under it on
    /// targeted tracks.
    #[serde(default)]
    pub selection_follows_playhead: bool,
    /// Sequence ▸ Show Through Edits: the timeline marks cuts between continuous pieces of a clip.
    #[serde(default)]
    pub show_through_edits: bool,
    /// Timeline Display Settings ▸ Show Duplicate Frame Markers: a stripe along the bottom of a
    /// clip under the media frames another clip also shows.
    #[serde(default)]
    pub show_duplicate_frame_markers: bool,
    /// Markers ▸ Ripple Sequence Markers: ripple edits move (and delete) sequence markers too.
    #[serde(default)]
    pub ripple_sequence_markers: bool,
    /// Markers ▸ Copy Paste Includes Sequence Markers.
    #[serde(default)]
    pub copy_paste_sequence_markers: bool,
    /// Marker colours hidden in the Markers panel (Show All Marker Colors clears this).
    #[serde(default)]
    pub hidden_marker_colors: Vec<cfa4_project::Label>,
    #[serde(default)]
    pub hidden_custom_marker_colors: Vec<cfa4_project::HexColor>,
    /// Sequence markers copied with the clipboard clips (start relative to the copied range).
    #[serde(skip)]
    pub clipboard_markers: Vec<cfa4_project::Marker>,
    /// Transitions copied with the clipboard clips (#3450): those whose every clip is copied, with
    /// their track kind and relative track index (start relative to the copied range, `from`/`to`
    /// still the copied clips' original ids).
    #[serde(skip)]
    pub clipboard_transitions: Vec<(TrackKind, usize, cfa4_project::Transition)>,
    /// Captions copied from the Timeline, with their caption track's index (starts relative to the
    /// copied range). Copying clips empties it and copying captions empties `clipboard`, so Paste
    /// places whichever was copied last.
    #[serde(skip)]
    pub caption_clipboard: Vec<(usize, cfa4_project::Caption)>,
    /// Keyframes copied in Effect Controls (`effects.copyKeyframes`), apart from the clip clipboard.
    #[serde(skip)]
    pub keyframe_clipboard: Vec<keyframe_clip::CopiedKeyframe>,
    /// The last Edit ▸ Find… (Find Next continues it).
    #[serde(default)]
    pub find: Option<project_tools::FindState>,
}

/// Events for frontends (drained each frame).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Event {
    ProjectChanged {
        revision: u64,
    },
    Toast {
        message: String,
        error: bool,
    },
    OpenSequence(ItemId),
    OpenSource(ItemId),
    /// Show the source monitor while retaining the panel that requested the cue.
    CueSource(ItemId),
    /// Show this item in the Project panel (Reveal in Project).
    RevealInProject(ItemId),
}

pub struct Session {
    /// Set only while [`Session::execute_human`] runs; the audit names the person only then.
    human_gesture: bool,
    pub project: Arc<Project>,
    /// Runtime identity of the opened project, stable across edits/undo and renewed on replacement.
    pub project_instance: Arc<()>,
    pub history: History,
    pub revision: u64,
    pub saved_revision: u64,
    pub path: Option<String>,
    pub state: EditorState,
    pub media: Arc<MediaPool>,
    pub services: Arc<dyn Services>,
    pub events: Vec<Event>,
    /// Commands executed (for macros/debugging): (id, params).
    pub journal: Vec<(String, Value)>,
    /// Background jobs (exports, render previews…).
    pub jobs: Vec<Job>,
    /// Export job → the offline items it drew the slate for, filled when the export finishes
    /// (#1054; `offlineMedia` in `file.exportMedia` and queue results).
    pub export_offline: std::collections::HashMap<u64, Arc<std::sync::Mutex<Vec<media_pool::OfflineMedia>>>>,
    /// The export jobs written batch by batch, which can hold between batches (`render.pause`).
    pub export_pausable: std::collections::HashSet<u64>,
    /// User preferences (`prefs.*` commands) and where they persist (None = not persisted).
    pub prefs: autosave::Preferences,
    pub prefs_path: Option<std::path::PathBuf>,
    /// The external request log file (`None`: the default state directory path).
    pub external_log_path: Option<std::path::PathBuf>,
    /// External requests waiting for a person's decision, and the single-use grants (memory only).
    pub external_approvals: external_approval::Approvals,
    /// Prepared E1 edit plans waiting for `plan.commit` or `plan.discard` (memory only).
    pub prepared_plans: plan::PlanStore,
    /// Review notes on time ranges (`tack.*`); memory only, gone with the project.
    pub tacks: tacks::TackBook,
    /// CFX sources this machine trusts, by SHA-256 (`expr.*`, X3); never in the project file.
    pub expr_trust: expr::Trust,
    /// Approval ledger of the AI job steps (`ai.job.approve`, CFA4-AI-JOBS-001 WP5, D-G): the
    /// `cfa4-approval` log, and the only place an `APPROVED` entry is written. Shared with the
    /// `ApprovalPort` adapter (`ai_jobs_approval::LedgerApprovalPort`) that the job loop reads.
    pub approvals: Arc<std::sync::Mutex<cfa4_approval::ApprovalLedger>>,
    /// Hash chain of the `ai.job.approve` decisions (`cfa4-audit` rules, WP5).
    pub ai_job_audit: ai_jobs_approval::AiJobAudit,
    /// The session's AI jobs (`ai.job.submit|list|cancel`, CFA4-AI-JOBS-001 WP8) and their journal slot.
    pub ai_jobs: ai_jobs_commands::AiJobs,
    /// Auto-save ring + crash-recovery journal (native frontends start it; None = off).
    pub persistence: Option<autosave::Persistence>,
    /// Schema version of the file at `path` as found on disk (older = upgraded on load; the first
    /// save over it keeps a backup of the original).
    pub loaded_schema: u32,
    /// Render preview files + render-bar segments (shared with the frontend's frame workers).
    pub previews: Arc<previews::PreviewStore>,
    /// Audio Track Mixer automation pass in progress.
    pub mixrec: mixer::Recorder,
    /// Multi-camera live switching pass in progress.
    pub mcrec: multicam::Recorder,
    /// Voice-over recording: the input device and the take in progress.
    pub voiceover: voiceover::VoiceOver,
    /// External timecode sync: what the devices report (Settings ▸ Timecode Sync).
    pub timecode_sync: timecode_sync::SyncRuntime,
    /// The last `tts.preview` result, for the host to play (Text to Speech ▸ Preview).
    pub tts_preview: Option<Arc<cfa4_tts::Audio>>,
    /// Synthesized narrations (`tts.render` fills it from a background job).
    pub tts_cache: narration::SynthCache,
    /// Set to stop a running `explainer.build` / `explainer.update` between two scenes. A host that
    /// reads requests on another thread sets it on `explainer.cancel`; that command clears it.
    pub explainer_cancel: Arc<std::sync::atomic::AtomicBool>,
    /// The recipe library the panel searches (`recipe.*` commands; F5).
    pub recipes: cfa4_recipe::Registry,
    /// The style library (`style.*` commands; F6c).
    pub styles: Vec<cfa4_style::Style>,
    /// The sound-effect catalogue (`sfx.*` commands; F7).
    pub sfx: Option<cfa4_sfx::Library>,
    /// Dynamic (J/K/L) trimming and trim-mode loop playback in progress.
    pub trim_play: trim::TrimPlayback,
    /// Automatic background preview rendering (CG4).
    pub auto_previews: auto_previews::AutoPreviews,
    /// Live graphics: cues, preview, program, the live page and the OBS link (`live.*`).
    pub live: live::LiveState,
    /// Keyboard shortcuts (active bindings, presets; `shortcuts.*` commands).
    pub shortcuts: shortcuts::Shortcuts,
    /// Missing / offline media found by the last scan (Link Media dialog).
    pub offline: relink::OfflineState,
    /// Proxy / ingest / project-manager jobs whose results still have to be applied to the project.
    pub media_jobs: Vec<proxies::PendingJob>,
    /// Recordings of the ingest core (`ingest.*`; plan CFA4-TV-INGEST-RUNDOWN-001), memory only.
    pub ingest: ingest::IngestHub,
    /// Files a recorder is still writing, and how much of each is durably on disk (`media_watch`).
    pub growing: media_watch::GrowingFiles,
    /// Mask tracking jobs whose keyframes are still being written.
    pub mask_jobs: Vec<masks::PendingTrack>,
    /// Object tracking jobs whose samples are still being written.
    pub object_jobs: Vec<objects_track::PendingObjectTrack>,
    /// The last zone analysis (`spatial.*`), memory only.
    pub spatial: spatial_analysis::SpatialSession,
    /// Scene Edit Detection jobs whose results are applied when they finish.
    pub scene_jobs: Vec<scene_detect::PendingScene>,
    /// Segment analyses of a source (`segments.detect*`) and their proposals (the last few).
    pub segment_scans: Vec<segment_detect::Scan>,
    /// Plane tracking jobs (`tracking.plane`) and their corner paths (the last few).
    pub plane_tracks: Vec<plane_track::PlaneJob>,
    /// Effect presets (built-in + the user's, persisted in the data directory).
    pub presets: presets::PresetLibrary,
    /// Export presets (built-in + the user's, persisted in the data directory) and favourites.
    pub export_presets: export_tools::ExportPresetLibrary,
    /// The export queue (session state, not saved with the project).
    pub export_queue: export_tools::ExportQueue,
    /// Where the export queue is saved (CG3); `None` without a data directory.
    pub queue_store: Option<export_queue_store::QueueStore>,
    /// The CFA4-wide task queue and resource manager this session's heavy work goes through
    /// (ACS-6; the export queue is its first client).
    pub tasks: task_host::TaskHost,
    /// The Hungarian Translation Engine's engines and finished translations (`translate.*`).
    pub hte: hte::HteState,
    /// Creative Workflow workspace (`creative.*`). Session-local; PostgreSQL is optional.
    pub creative: creative_workflow::CreativeSession,
    /// The Media Intelligence index (`mi.*` commands). `None` until the application injects one
    /// ([`Session::set_media_index`]); the commands then say it is not available, editing is
    /// unaffected.
    pub media_index: Option<std::sync::Arc<dyn cfa4_mi::MediaIndex>>,
    /// Background jobs waiting for, or holding, their resources ([`background`]).
    pub background: background::Background,
    /// Media QC jobs whose results are still to be applied (`qc.*` commands).
    pub qc: qc::QcSession,
    /// DCP validation jobs and the latest report of each package (`dcp.validate*` commands).
    pub dcp_validation: dcp_validation::DcpValidationSession,
    pub texture: texture_cmds::TextureSession,
    /// Snapshot and verification jobs of DCP repairs (`dcp.snapshot`, `dcp.manifest.verify`).
    pub dcp_repair: dcp_repair::DcpRepairSession,
    /// Exports run a batch at a time by [`Session::pump_jobs`] (hosts without threads: web).
    pub stepped: Vec<SteppedJob>,
    /// Speech recogniser for `transcript.generate` (None = the Whisper model named by the command,
    /// feature `whisper`). Hosts and tests install one here.
    pub transcriber: Option<Arc<dyn cfa4_speech::Transcriber>>,
    /// Camera hardware backend for `devices.camera.*` (None: the commands say it is not available).
    pub camera_host: Option<Arc<dyn camera_hw::CameraHost>>,
    /// The camera profile file (`devices.camera.profile.*`; None: profiles are not available).
    pub camera_profiles_path: Option<std::path::PathBuf>,
    /// Cameras `devices.camera.profile.restore` has already seen (memory only).
    pub camera_seen: std::collections::BTreeSet<String>,
    /// The Events panel log: failed commands, job results, auto-save errors, messages.
    pub log: panels::EventLog,
    /// Media Browser navigation (directory, back / forward history, selected files).
    pub browser: media_browser::BrowserState,
    /// Nesting depth of [`Session::execute`] (commands that run other commands).
    exec_depth: u32,
    /// Id of the outermost command [`Session::execute`] is running, stored with each undo step
    /// it makes.
    pub(crate) command_origin: Option<String>,
    /// The last continuous gesture (`history.cancelGesture`).
    gesture: Option<gesture::Gesture>,
    /// Layer `ref` names of the running `plan.prepare` (None outside a plan).
    pub(crate) layer_refs: Option<std::collections::BTreeMap<String, (cfa4_project::ClipId, u64)>>,
    /// Cue-level change log of the caption tracks (F2.5); session-local, bounded.
    pub caption_log: caption_revision::ChangeLog,
    /// Each media file's size and modification time when last seen (Settings ▸ Media ▸
    /// Automatically refresh growing files, [`media_watch`]).
    pub media_stamps: std::collections::HashMap<String, media_watch::Stamp>,
    /// Media files that changed on disk this session, with their new identity.
    pub(crate) media_changed: std::collections::HashMap<String, cfa4_project::MediaIdentity>,
    /// The stamps being taken on a worker thread ([`Session::start_media_scan`]).
    pub media_scan: Option<media_watch::MediaScan>,
}

/// An export advanced a batch at a time on the host's thread ([`Session::pump_jobs`]).
pub struct SteppedJob {
    pub job: u64,
    pub exporter: cfa4_export::Exporter,
    pub provider: media_pool::PoolProvider,
    pub progress: Arc<cfa4_export::Progress>,
    pub result: Arc<std::sync::Mutex<Option<std::result::Result<cfa4_export::Report, String>>>>,
}

/// A background job with shared progress.
#[derive(Clone)]
pub struct Job {
    pub id: u64,
    pub label: String,
    pub progress: Arc<cfa4_export::Progress>,
    pub result: Arc<std::sync::Mutex<Option<std::result::Result<cfa4_export::Report, String>>>>,
}

impl Job {
    pub fn to_json(&self) -> Value {
        use std::sync::atomic::Ordering;
        let res = self.result.lock().unwrap_or_else(|e| e.into_inner()).clone();
        serde_json::json!({
            "id": self.id,
            "label": self.label,
            "progress": self.progress.fraction(),
            // seconds left at the job's recent speed; null until it can tell
            "etaSeconds": self.progress.eta().map(|d| d.as_secs_f64()),
            "done": self.progress.done.load(Ordering::Relaxed),
            "total": self.progress.total.load(Ordering::Relaxed),
            "status": self.progress.status.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            "finished": res.is_some(),
            "result": match res { Some(Ok(r)) => serde_json::to_value(r).unwrap_or_default(), Some(Err(e)) => serde_json::json!({"error": e}), None => Value::Null },
        })
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new(Arc::new(FsServices))
    }
}

impl Session {
    pub fn new(services: Arc<dyn Services>) -> Self {
        Self {
            project: Arc::new(project_id::untitled()),
            project_instance: Arc::new(()),
            history: History { limit: 200, ..Default::default() },
            revision: 1,
            saved_revision: 1,
            path: None,
            state: EditorState {
                snapping: true,
                linked_selection: true,
                default_video_transition: "cross_dissolve".into(),
                default_audio_transition: "constant_power".into(),
                ..Default::default()
            },
            media: Arc::new(MediaPool::default()),
            services,
            events: Vec::new(),
            journal: Vec::new(),
            jobs: Vec::new(),
            export_offline: Default::default(),
            export_pausable: Default::default(),
            prefs: Default::default(),
            prefs_path: None,
            external_log_path: None,
            external_approvals: Default::default(),
            prepared_plans: Default::default(),
            tacks: Default::default(),
            expr_trust: Default::default(),
            approvals: Arc::new(std::sync::Mutex::new(cfa4_approval::ApprovalLedger::new())),
            ai_job_audit: ai_jobs_approval::AiJobAudit::new(),
            ai_jobs: Default::default(),
            persistence: None,
            loaded_schema: cfa4_format::SCHEMA_VERSION,
            previews: Arc::new(previews::PreviewStore::temp()),
            mixrec: Default::default(),
            mcrec: Default::default(),
            voiceover: Default::default(),
            timecode_sync: Default::default(),
            tts_preview: None,
            tts_cache: Default::default(),
            explainer_cancel: Default::default(),
            recipes: Default::default(),
            styles: Vec::new(),
            sfx: None,
            trim_play: Default::default(),
            auto_previews: Default::default(),
            live: Default::default(),
            shortcuts: shortcuts::Shortcuts::new(),
            offline: Default::default(),
            media_jobs: Vec::new(),
            ingest: Default::default(),
            growing: Default::default(),
            mask_jobs: Vec::new(),
            object_jobs: Vec::new(),
            spatial: Default::default(),
            scene_jobs: Vec::new(),
            segment_scans: Vec::new(),
            plane_tracks: Vec::new(),
            presets: Default::default(),
            export_presets: Default::default(),
            export_queue: Default::default(),
            queue_store: None,
            tasks: Default::default(),
            hte: Default::default(),
            creative: Default::default(),
            media_index: None,
            background: Default::default(),
            qc: Default::default(),
            dcp_validation: Default::default(),
            texture: Default::default(),
            dcp_repair: Default::default(),
            stepped: Vec::new(),
            transcriber: None,
            camera_host: None,
            camera_profiles_path: None,
            camera_seen: Default::default(),
            log: Default::default(),
            browser: Default::default(),
            exec_depth: 0,
            command_origin: None,
            human_gesture: false,
            gesture: None,
            layer_refs: None,
            caption_log: Default::default(),
            media_stamps: Default::default(),
            media_changed: Default::default(),
            media_scan: None,
        }
    }

    /// Advance stepped jobs ([`SteppedJob`]) for up to `budget` (at least one step). Returns
    /// whether jobs remain. A job whose media is still loading waits for the next call.
    pub fn pump_jobs(&mut self, budget: std::time::Duration) -> bool {
        export_tools::pump_queue(self, false);
        background::pump(self);
        let t0 = web_time::Instant::now();
        while let Some(j) = self.stepped.first_mut() {
            match j.exporter.step(&j.provider, &j.progress) {
                Ok(cfa4_export::Step::Progress) => {}
                Ok(cfa4_export::Step::Pending) => return true,
                Ok(cfa4_export::Step::Done(r)) => {
                    *j.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(r));
                    self.stepped.remove(0);
                }
                Err(e) => {
                    let e = e.to_string();
                    *j.progress.error.lock().unwrap_or_else(|x| x.into_inner()) = Some(e.clone());
                    j.progress.finished.store(true, std::sync::atomic::Ordering::Relaxed);
                    *j.result.lock().unwrap_or_else(|x| x.into_inner()) = Some(Err(e));
                    self.stepped.remove(0);
                }
            }
            if t0.elapsed() >= budget {
                break;
            }
        }
        !self.stepped.is_empty()
            || self.export_queue.is_active()
            || !self.qc.pending.is_empty()
            || !self.dcp_validation.pending.is_empty()
            || !self.texture.pending.is_empty()
    }

    /// Start auto-save and the crash-recovery journal (native frontends). Loads preferences from
    /// the data directory and finds unsaved changes left by sessions that died
    /// ([`Session::recovery_candidates`]).
    pub fn start_autosave(&mut self, cfg: autosave::AutosaveConfig) -> std::io::Result<()> {
        let prefs_path = cfg.data_dir.join("preferences.json");
        self.prefs = autosave::Preferences::load(&prefs_path);
        // a restart restores the persisted Selection Follows Playhead toggle (#3089)
        self.state.selection_follows_playhead = self.prefs.timeline.selection_follows_playhead;
        self.tasks.set_ai_gpus(&self.prefs.hardware.ai_gpus);
        for warning in crate::surface_profile::load_into(&mut self.prefs.control_surfaces, &crate::surface_profile::dir_for(&cfg.data_dir)) {
            self.log.push(crate::panels::Level::Warning, "surface", warning);
        }
        self.prefs.apply_hardware_decoding();
        self.media.set_use_proxies(self.prefs.media.enable_proxies);
        self.shortcuts.set_dir(&cfg.data_dir);
        self.presets.set_dir(&cfg.data_dir);
        self.export_presets.set_dir(&cfg.data_dir);
        self.prefs_path = Some(prefs_path);
        self.apply_media_cache();
        export_queue_store::attach(self, &cfg.data_dir);
        // Auto Reframe follows faces once the YuNet model is downloaded (Quick Clip F2)
        crate::quick_clip_reframe::install_finder();
        self.persistence = Some(autosave::Persistence::start(&cfg, self.prefs.auto_save.clone())?);
        self.sync_persistence();
        Ok(())
    }

    /// Clean shutdown: flush and stop the worker. Unsaved changes stay in the journal (offered on
    /// the next launch); otherwise the session's journal directory is removed.
    pub fn shutdown(&mut self) {
        self.sync_persistence();
        if let Some(p) = self.persistence.take() {
            p.close();
        }
    }

    pub fn recovery_candidates(&self) -> &[autosave::RecoveryCandidate] {
        self.persistence.as_ref().map(|p| p.candidates.as_slice()).unwrap_or(&[])
    }

    /// Tell the worker about the current project state if it changed (cheap: an `Arc` clone and a
    /// channel send; serialization happens on the worker). Called after every command.
    pub fn sync_persistence(&mut self) {
        let dirty = self.is_dirty();
        let Some(p) = self.persistence.as_mut() else { return };
        let cur = autosave::Sent { revision: self.revision, saved_revision: self.saved_revision, path: self.path.clone() };
        if p.last_sent.as_ref() == Some(&cur) {
            return;
        }
        if dirty {
            p.send_dirty(self.project.clone(), self.revision, self.path.clone());
        } else {
            p.send_clean();
        }
        p.last_sent = Some(cur);
    }

    /// A host shows a frame, plays or otherwise works with the project: automatic preview
    /// rendering gives way and waits for the next quiet time.
    pub fn note_activity(&mut self) {
        auto_previews::note_activity(self);
    }

    /// Apply worker notifications (call regularly, e.g. once per UI frame). Also applies the
    /// results of finished proxy / ingest jobs.
    pub fn poll_persistence(&mut self) {
        background::pump(self);
        proxies::poll(self);
        masks::poll(self);
        objects_track::poll(self);
        scene_detect::poll(self);
        export_tools::pump_queue(self, false);
        qc::poll(self);
        dcp_validation::poll(self);
        texture_cmds::poll(self);
        auto_previews::poll(self);
        panels::log_jobs(self);
        let Some(p) = self.persistence.as_mut() else { return };
        for ev in p.drain_events() {
            match ev {
                autosave::WorkerEvent::SavedProject { path, revision }
                    if self.path.as_deref() == Some(path.as_str()) && revision > self.saved_revision && revision <= self.revision =>
                {
                    self.saved_revision = revision;
                }
                autosave::WorkerEvent::Error(m) => {
                    self.log.push(panels::Level::Error, "autosave", m.clone());
                    self.events.push(Event::Toast { message: m, error: true });
                }
                _ => {}
            }
        }
        self.sync_persistence();
    }

    /// Replace preferences (persisting them and updating the worker).
    /// Install the media index the `mi.*` commands use (the application injects the PostgreSQL one).
    pub fn set_media_index(&mut self, index: std::sync::Arc<dyn cfa4_mi::MediaIndex>) {
        self.media_index = Some(index);
    }

    pub fn set_prefs(&mut self, p: autosave::Preferences) -> std::io::Result<()> {
        let cache_changed = self.prefs.media_cache != p.media_cache;
        let surfaces_changed = self.prefs.control_surfaces != p.control_surfaces;
        let saved = match &self.prefs_path {
            Some(path) => p.save(path),
            None => Ok(()),
        };
        let mut p = p;
        if saved.is_err() {
            // an AI switch the disk did not take must not steer the scheduler
            p.hardware = self.prefs.hardware.clone();
        }
        self.prefs = p;
        // the session mirrors the persisted Selection Follows Playhead toggle (#3089)
        self.state.selection_follows_playhead = self.prefs.timeline.selection_follows_playhead;
        self.tasks.set_ai_gpus(&self.prefs.hardware.ai_gpus);
        self.prefs.apply_hardware_decoding();
        if cache_changed {
            self.apply_media_cache();
        }
        if self.media.use_proxies() != self.prefs.media.enable_proxies {
            self.media.set_use_proxies(self.prefs.media.enable_proxies);
            self.bump_view();
        }
        if let Some(w) = &self.persistence {
            w.set_prefs(self.prefs.auto_save.clone());
        }
        if surfaces_changed
            && let Some(path) = &self.prefs_path
            && let Some(data) = path.parent()
        {
            for warning in crate::surface_profile::save_all(&self.prefs.control_surfaces, &crate::surface_profile::dir_for(data)) {
                self.log.push(crate::panels::Level::Warning, "surface", warning);
            }
        }
        saved
    }

    /// Keep render previews next to the saved project (moves an unsaved project's previews).
    pub fn previews_follow_path(&mut self) {
        if let Some(p) = &self.path
            && !cfg!(target_arch = "wasm32")
        {
            self.previews.move_to(project_tools::previews_dir(self).unwrap_or_else(|| previews::dir_for_project(p)));
        }
    }

    /// A change of what the project *looks like* that isn't an edit (proxies toggled): bumps the
    /// revision so frame caches refresh, without marking a clean project as modified.
    pub fn bump_view(&mut self) {
        let clean = !self.is_dirty();
        self.bump();
        if clean {
            self.saved_revision = self.revision;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Run a command by id.
    pub fn execute(&mut self, id: &str, params: Value) -> Result<Value> {
        // the shared entry point of the UI, the CLI, the control channel and MCP refuses a human-only command
        if commands::is_human_only(id) {
            let e = EngineError::HumanOnlyRefused(id.to_string());
            self.log.push(panels::Level::Warning, id, e.to_string());
            return Err(e);
        }
        // DP-14: the external-source switches are `human_only` preferences, whatever their value
        // the per-card AI switch is one too (CFA4-ADAPTIVE-CAPABILITY-001 §8)
        if id == "prefs.set"
            && let Some(key) = crate::external_prefs::switch_key_in(&params).or_else(|| crate::hardware_prefs::switch_key_in(&params))
        {
            let e = EngineError::HumanOnlyPrefRefused(key);
            self.log.push(panels::Level::Warning, id, e.to_string());
            return Err(e);
        }
        self.execute_unchecked(id, params)
    }

    /// The GUI's own user-gesture path for a `human_only` command (ADR 0026). Only the confirmation
    /// dialog of the GUI process may call this. `cfa4-cli serve` exposes it as `engine.executeHuman`
    /// for the Qt parent process; `engine.execute`, the control channel, MCP and the CLI refuse it.
    pub fn execute_human(&mut self, id: &str, params: Value) -> Result<Value> {
        let previous = self.human_gesture;
        self.human_gesture = true;
        let result = self.execute_unchecked(id, params);
        self.human_gesture = previous;
        result
    }

    fn execute_unchecked(&mut self, id: &str, params: Value) -> Result<Value> {
        let spec = commands::find(id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
        // a call that only reports is not journaled, like a query (#1540)
        let journal = spec.journal && !commands::reports_only(id, &params);
        if self.exec_depth == 0 && journal && id != "jobs.cancel" {
            auto_previews::note_activity(self);
        }
        if self.exec_depth == 0 && journal && self.trim_play.active() {
            self.settle_trim_playback(id);
        }
        if let Err(why) = self.enabled_for(spec, &params) {
            let e = EngineError::Disabled(id.to_string(), why);
            if self.exec_depth == 0 {
                self.log.push(panels::Level::Warning, id, e.to_string());
            }
            return Err(e);
        }
        if self.exec_depth == 0
            && let Err(e) = caption_revision::check_expected(self, id, &params)
        {
            self.log.push(panels::Level::Warning, id, e.to_string());
            return Err(e);
        }
        // the project before a top-level command: caption tracks it changes get a new revision
        let before = (self.exec_depth == 0 && !id.starts_with("file.") && caption_revision::any_caption_tracks(&self.project)).then(|| self.project.clone());
        let outermost = self.exec_depth == 0;
        if outermost {
            self.command_origin = Some(id.to_string());
        }
        let revised_track = (self.exec_depth == 0 && caption_revision::is_guarded(id)).then(|| caption_revision::target_track(self, &params)).flatten();
        let mark = self.undo_mark();
        self.exec_depth += 1;
        // Last-resort guard: a panic in a command (a bug that escaped the never-crash rules)
        // becomes an error for the caller (UI, CLI, control channel, MCP) instead of taking the
        // session and its unsaved project down. The panic hook has logged where it happened.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (spec.run)(self, &params)))
            .unwrap_or_else(|_| Err(EngineError::Other(format!("internal error in `{id}` (see the crash log); the command did not complete"))));
        self.exec_depth -= 1;
        if outermost {
            self.command_origin = None;
        }
        if self.exec_depth == 0 && r.is_ok() && spec.journal {
            self.track_gesture(id, &params, mark);
        }
        if r.is_ok() && (matches!(id, "edit.undo" | "edit.redo") || id.starts_with("history.")) {
            self.reapply_media_changes();
        }
        if let (Some(before), true) = (&before, r.is_ok()) {
            caption_revision::bump_changed(before, &mut self.project, &mut self.caption_log, id);
        }
        let mut r = r;
        if let Ok(reply) = &mut r {
            caption_revision::add_track_revision(self, revised_track, reply);
        }
        if self.exec_depth == 0 {
            source_monitor::track_history(self);
            if id.starts_with("export.") {
                export_queue_store::save(self);
            }
        }
        // every graphic layer keeps a stable id (opened projects, new and pasted layers)
        if r.is_ok() && (spec.journal || id.starts_with("file.")) {
            layer_ids::normalize(&mut self.project);
        }
        // source graphics: an edited instance updates the shared layers and the other instances
        if r.is_ok() && journal && id.starts_with("graphics.") && !self.project.source_graphics.is_empty() {
            graphic_templates::sync_source_graphics(self);
        }
        if self.exec_depth == 0
            && let Err(e) = &r
        {
            self.log.push(panels::Level::Error, id, e.to_string());
        }
        self.sync_persistence();
        // playback reads the newest snapshot (mixer moves, mutes… are heard while playing)
        self.previews.live.publish_project(self.project.clone());
        if r.is_ok() && journal {
            self.journal.push((id.to_string(), params));
            if self.journal.len() > 10_000 {
                self.journal.drain(..1000);
            }
        }
        r
    }

    /// Another command arrives while trim-mode playback runs: a dynamic trim is committed first
    /// (so e.g. Undo undoes it as one step); loop playback stops unless it is a trim command.
    fn settle_trim_playback(&mut self, id: &str) {
        const LIVE: [&str; 5] = ["trim.shuttle", "trim.tick", "trim.shuttleStop", "trim.cancelDynamic", "trim.playAround"];
        if LIVE.contains(&id) {
            return;
        }
        if self.trim_play.dynamic.is_some() {
            trim::commit(self);
        }
        if !id.starts_with("trim.") {
            self.trim_play.around = None;
        }
    }

    /// Enablement of `spec` for one call. `enabled()` reads the selection, which is right for the
    /// menus and for a call without targets. A caller that names its targets in `params`, under a
    /// key the command documents (`clips` / `clip`: timeline clips, `items` / `item`: project
    /// items), is asked the same question about those targets instead: the check runs again with
    /// them standing in for the selection, so every other condition (an open sequence, a filled
    /// clipboard, the kind of item…) still applies. The selections are put back before returning.
    fn enabled_for(&mut self, spec: &CommandSpec, params: &Value) -> std::result::Result<(), String> {
        let by_selection = (spec.enabled)(self);
        if by_selection.is_ok() {
            return by_selection;
        }
        let clips = commands::named_clips(self, spec, params);
        let items = commands::named_items(self, spec, params);
        // clips were named but none is one of the active sequence: say which and why, rather
        // than "no clips selected" to a caller that did not mean the selection (#591)
        let missing = if clips.is_none() { commands::named_clips_missing(self, spec, params) } else { None };
        if clips.is_none() && items.is_none() {
            return by_selection.map_err(|why| missing.unwrap_or(why));
        }
        let mut clips = clips.unwrap_or_else(|| self.state.selection.clone());
        let mut items = items.unwrap_or_else(|| self.state.project_selection.clone());
        std::mem::swap(&mut self.state.selection, &mut clips);
        std::mem::swap(&mut self.state.project_selection, &mut items);
        let by_params = (spec.enabled)(self);
        self.state.selection = clips;
        self.state.project_selection = items;
        by_params.map_err(|why| missing.unwrap_or(why))
    }

    /// Whether the command can run on the current selection (what the menus show).
    pub fn is_enabled(&self, id: &str) -> bool {
        commands::find(id).is_some_and(|c| (c.enabled)(self).is_ok())
    }

    /// What is open, to store beside the project when it is saved.
    pub fn project_view(&self) -> cfa4_project::ProjectView {
        let is_seq = |id: &ItemId| self.project.sequence(*id).is_some();
        cfa4_project::ProjectView {
            open_sequences: self.state.open_sequences.iter().copied().filter(is_seq).collect(),
            active_sequence: self.state.active_sequence.filter(is_seq),
            sequences: self.state.timeline_views.iter().filter(|(id, _)| is_seq(id)).map(|(id, v)| (*id, *v)).collect(),
            playheads: self.state.playheads.iter().filter(|(id, _)| is_seq(id)).map(|(id, t)| (*id, *t)).collect(),
        }
    }

    /// Open what was open when the project was saved. Nothing in `view` is trusted: ids that are
    /// not sequences of this project are dropped (also a second mention of the same sequence),
    /// and numbers are brought into range (a playhead also lands on a frame of its sequence). A
    /// view without any open sequence leaves the project on its first sequence: a project saved
    /// by a session that never showed one (a script, the CLI) should not open on an empty Timeline.
    pub fn restore_project_view(&mut self, view: cfa4_project::ProjectView) {
        let mut open: Vec<ItemId> = Vec::new();
        for id in view.open_sequences {
            if self.project.sequence(id).is_some() && !open.contains(&id) {
                open.push(id);
            }
        }
        if !open.is_empty() {
            self.state.active_sequence = view.active_sequence.filter(|id| open.contains(id)).or(open.first().copied());
            self.state.open_sequences = open;
        }
        self.state.timeline_views =
            view.sequences.into_iter().filter(|(id, _)| self.project.sequence(*id).is_some()).filter_map(|(id, v)| Some((id, v.checked()?))).collect();
        for (id, t) in view.playheads {
            if let Some(seq) = self.project.sequence(id) {
                let t = t.clamp(Tick::ZERO, cfa4_project::ProjectView::MAX_PLAYHEAD);
                self.state.playheads.insert(id, seq.settings.frame_rate.snap(t));
            }
        }
    }

    /// Every edit passes through here: one that would put a sequence inside itself (directly or
    /// through another nested sequence) is refused, whichever command asked for it. A project that
    /// was opened with such a sequence already in it can still be edited (and repaired).
    fn refuse_self_nesting(&self, edited: &Project) -> Result<()> {
        match edited.nest_cycle() {
            Some(id) if self.project.nest_cycle().is_none() => {
                let name = edited.item(id).map(|i| i.name.as_str()).unwrap_or_default();
                Err(EngineError::Other(format!("a sequence cannot be nested inside itself (\u{201c}{name}\u{201d})")))
            }
            _ => Ok(()),
        }
    }

    /// Every edit passes through here too: a transition whose clip the edit removed, or whose two
    /// clips it moved apart, goes away (`cfa4_edit::remove_orphan_transitions`), whichever
    /// command made the edit. Sequences the edit did not touch are left as they are (the edit
    /// cloned only what it changed, so this costs nothing for them).
    fn drop_orphan_transitions(&self, edited: &mut Project) {
        for (id, it) in &mut edited.items {
            let cfa4_project::ItemKind::Sequence(q) = &mut it.kind else { continue };
            if matches!(self.project.items.get(id).map(|o| &o.kind), Some(cfa4_project::ItemKind::Sequence(o)) if Arc::ptr_eq(o, q)) {
                continue;
            }
            if !q.all_tracks().any(cfa4_edit::has_orphan_transitions) {
                continue;
            }
            for t in Arc::make_mut(q).all_tracks_mut() {
                if cfa4_edit::has_orphan_transitions(t) {
                    cfa4_edit::remove_orphan_transitions(t);
                }
            }
        }
    }

    /// Apply an undoable project edit. The closure gets a mutable copy; on error nothing changes.
    pub fn edit<R>(&mut self, label: &str, f: impl FnOnce(&mut Project, &mut EditorState) -> Result<R>) -> Result<R> {
        // later edits of a group: its undo step is already the state before the first one, so the
        // working project is changed in place (no copy of it, and the sequence stays unshared)
        if !self.history.group_isolated && self.history.group_base.is_some_and(|base| self.history.undo.len() > base) {
            return self.edit_in_place(f);
        }
        let mut p = (*self.project).clone();
        let mut st = self.state.clone();
        let r = f(&mut p, &mut st)?;
        self.refuse_self_nesting(&p)?;
        self.drop_orphan_transitions(&mut p);
        p.drop_dangling_parents();
        let old = std::mem::replace(&mut self.project, Arc::new(p));
        // inside a group only the first edit keeps its "before" state: the group's one undo step
        // is that state, so the later ones are dropped here, not at the end of the group
        if !self.history.group_base.is_some_and(|base| self.history.undo.len() > base) {
            self.history.undo.push((label.to_string(), old, self.command_origin.clone()));
        }
        if self.history.undo.len() > self.history.limit {
            self.history.undo.remove(0);
        }
        self.history.redo.clear();
        self.history.merge_key = None;
        self.state = st;
        self.drop_stale_gap();
        self.bump();
        Ok(r)
    }

    /// [`Session::edit`] for a later edit of a group: no undo step, no copy. When `f` fails the project
    /// may be half changed, so the group is marked failed and rolls back as a whole.
    fn edit_in_place<R>(&mut self, f: impl FnOnce(&mut Project, &mut EditorState) -> Result<R>) -> Result<R> {
        let mut st = self.state.clone();
        let base = self.history.group_base.and_then(|b| self.history.undo.get(b)).map(|e| e.1.clone());
        let p = Arc::make_mut(&mut self.project);
        let r = match f(p, &mut st) {
            Ok(r) => match p.nest_cycle() {
                // a project that had such a sequence before the group can still be edited (and repaired)
                Some(id) if base.as_ref().is_none_or(|b| b.nest_cycle().is_none()) => {
                    let name = p.item(id).map(|i| i.name.as_str()).unwrap_or_default();
                    Err(EngineError::Other(format!("a sequence cannot be nested inside itself (\u{201c}{name}\u{201d})")))
                }
                _ => Ok(r),
            },
            Err(e) => Err(e),
        };
        match r {
            Ok(r) => {
                Arc::make_mut(&mut self.project).drop_dangling_parents();
                self.history.redo.clear();
                self.history.merge_key = None;
                self.state = st;
                self.drop_stale_gap();
                self.bump();
                Ok(r)
            }
            Err(e) => {
                self.history.group_failed = true;
                Err(e)
            }
        }
    }

    /// Like [`Session::edit`], but consecutive calls with the same `key` (and no other edit in
    /// between) share one undo step: dragging a control is one undoable change.
    pub fn edit_merged<R>(&mut self, label: &str, key: &str, f: impl FnOnce(&mut Project, &mut EditorState) -> Result<R>) -> Result<R> {
        let merge = self.history.merge_key.as_deref() == Some(key) && self.history.undo.last().is_some_and(|u| u.0 == label);
        if !merge {
            let r = self.edit(label, f)?;
            self.history.merge_key = Some(key.to_string());
            return Ok(r);
        }
        let mut p = (*self.project).clone();
        let mut st = self.state.clone();
        let r = f(&mut p, &mut st)?;
        self.refuse_self_nesting(&p)?;
        self.drop_orphan_transitions(&mut p);
        self.project = Arc::new(p);
        self.state = st;
        self.drop_stale_gap();
        self.bump();
        Ok(r)
    }

    /// Run several undoable edits as one undo step labelled `label`. If `f` fails, every edit it made
    /// is rolled back and the history is as before.
    ///
    /// After the first edit the group's edits change the working project in place: a later one that
    /// fails is not taken back alone, so the whole group fails and rolls back, even when `f` ignores the
    /// error. A group that carries on after a failed edit uses [`Session::edit_group_isolated`].
    pub fn edit_group<R>(&mut self, label: &str, f: impl FnOnce(&mut Session) -> Result<R>) -> Result<R> {
        self.edit_group_with(label, false, f)
    }

    /// [`Session::edit_group`] in which every edit stays atomic, as outside a group: a failed edit
    /// changes nothing and the group may go on (an import that skips what it cannot read). Costs a copy
    /// of the project per edit, so only for groups that need it.
    pub fn edit_group_isolated<R>(&mut self, label: &str, f: impl FnOnce(&mut Session) -> Result<R>) -> Result<R> {
        self.edit_group_with(label, true, f)
    }

    fn edit_group_with<R>(&mut self, label: &str, isolated: bool, f: impl FnOnce(&mut Session) -> Result<R>) -> Result<R> {
        let (project, state, undo, redo, limit) =
            (self.project.clone(), self.state.clone(), self.history.undo.len(), self.history.redo.clone(), self.history.limit);
        // keep every step the group makes, however many, so the first one can be found afterwards
        self.history.limit = usize::MAX;
        // a group inside a group keeps the outer group's base: the outer step is the one that counts
        let outer_base = self.history.group_base;
        self.history.group_base = Some(outer_base.unwrap_or(undo));
        let (outer_failed, outer_isolated) = (self.history.group_failed, self.history.group_isolated);
        self.history.group_failed = false;
        self.history.group_isolated = isolated;
        // a panic inside the group must not leave the history unlimited: restore, then let it go on
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self)));
        self.history.limit = limit;
        self.history.group_base = outer_base;
        let failed = std::mem::replace(&mut self.history.group_failed, outer_failed);
        self.history.group_isolated = outer_isolated;
        // an edit of the group failed half way: the group is not what its closure meant
        let r = match r {
            Ok(Ok(_)) if failed => Ok(Err(EngineError::Other(format!("{label}: an edit failed, so none of the group was applied")))),
            other => other,
        };
        let first = self.history.undo.get(undo).map(|e| (e.1.clone(), e.2.clone()));
        let rolled_back = |s: &mut Session| {
            s.history.undo.truncate(undo);
            s.history.redo = redo.clone();
            s.history.merge_key = None;
            s.project = project.clone();
            s.state = state.clone();
            s.bump();
        };
        match (r, first) {
            (Ok(Ok(v)), Some((first, origin))) => {
                self.history.undo.truncate(undo);
                self.history.undo.push((label.to_string(), first, origin));
                if self.history.undo.len() > limit {
                    self.history.undo.remove(0);
                }
                self.history.merge_key = None;
                Ok(v)
            }
            (Ok(Ok(v)), None) => Ok(v),
            (Ok(Err(e)), _) => {
                rolled_back(self);
                Err(e)
            }
            (Err(panic), _) => {
                rolled_back(self);
                std::panic::resume_unwind(panic)
            }
        }
    }

    /// Where the undo history stands now, for [`Session::revert_to`].
    pub fn undo_mark(&self) -> UndoMark {
        UndoMark(self.history.undo.last().map(|u| Arc::as_ptr(&u.1) as usize))
    }

    /// Take back every edit made since `mark` (a gesture cancelled with Escape, #580), merged or
    /// not: the project returns to how it was at `mark`, and neither undo nor redo keeps them.
    /// Nothing happens when `mark` has left the history. Returns how many steps were taken back.
    pub fn revert_to(&mut self, mark: UndoMark) -> usize {
        if let UndoMark(Some(p)) = mark
            && !self.history.undo.iter().any(|u| Arc::as_ptr(&u.1) as usize == p)
        {
            return 0;
        }
        let mut earliest = None;
        let mut n = 0;
        while self.undo_mark() != mark {
            let Some((_, prev, _)) = self.history.undo.pop() else { break };
            earliest = Some(prev);
            n += 1;
        }
        if let Some(prev) = earliest {
            let id = self.project.project_uuid.clone();
            self.project = prev;
            self.keep_project_identity(&id);
            self.history.merge_key = None;
            self.fix_state();
            self.bump();
        }
        n
    }

    /// Edit the active sequence with the edit-algebra context.
    pub fn edit_sequence<R>(&mut self, label: &str, f: impl FnOnce(&mut Sequence, &mut EditCtx<'_>, &mut EditorState) -> Result<R>) -> Result<R> {
        self.edit_sequence_as(label, None, f)
    }

    /// [`Session::edit_sequence`] that shares one undo step with the previous edit of the same
    /// `merge` key, like [`Session::edit_merged`] (a drag is one undoable change).
    pub fn edit_sequence_as<R>(
        &mut self,
        label: &str,
        merge: Option<&str>,
        f: impl FnOnce(&mut Sequence, &mut EditCtx<'_>, &mut EditorState) -> Result<R>,
    ) -> Result<R> {
        let seq_id = self.state.active_sequence.ok_or(EngineError::NoSequence)?;
        let media = self.media.clone();
        let body = move |p: &mut Project, st: &mut EditorState| {
            let r = with_edit_ctx(p, seq_id, &media, |seq, ctx| f(seq, ctx, st))?;
            if let Some(s) = p.sequence(seq_id) {
                s.check().map_err(EngineError::Other)?;
            }
            Ok(r)
        };
        match merge {
            Some(key) => self.edit_merged(label, key, body),
            None => self.edit(label, body),
        }
    }

    pub fn undo(&mut self) -> Option<String> {
        let (label, prev, origin) = self.history.undo.pop()?;
        self.history.merge_key = None;
        let cur = std::mem::replace(&mut self.project, prev);
        self.keep_project_identity(&cur.project_uuid);
        self.history.redo.push((label.clone(), cur, origin));
        self.fix_state();
        self.bump();
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let (label, next, origin) = self.history.redo.pop()?;
        self.history.merge_key = None;
        let cur = std::mem::replace(&mut self.project, next);
        self.keep_project_identity(&cur.project_uuid);
        self.history.undo.push((label.clone(), cur, origin));
        self.fix_state();
        self.bump();
        Some(label)
    }

    /// The project's identity is not an edit: after restoring an older snapshot (undo, redo,
    /// cancelled drag or group) the current id stays.
    pub(crate) fn keep_project_identity(&mut self, id: &str) {
        if self.project.project_uuid != id {
            Arc::make_mut(&mut self.project).project_uuid = id.to_owned();
        }
    }

    /// Drop dangling references after undo/redo/delete.
    pub fn fix_state(&mut self) {
        let p = self.project.clone();
        if let Some(m) = self.state.selected_mask {
            let ok =
                self.active_sequence().and_then(|q| q.find_item(m.clip)).and_then(|(_, it)| it.effects.get(m.effect)).is_some_and(|e| m.mask < e.masks.len());
            if !ok {
                self.state.selected_mask = None;
            }
        }
        if let Some(m) = self.state.selected_transition_mask {
            let ok = self
                .active_sequence()
                .and_then(|q| q.all_tracks().find_map(|t| t.transitions.iter().find(|x| x.id == m.transition)))
                .is_some_and(|x| m.mask < x.effect.masks.len());
            if !ok {
                self.state.selected_transition_mask = None;
            }
        }
        if let Some(e) = &self.state.selected_effect
            && self.active_sequence().and_then(|q| q.find_item(e.clip)).and_then(|(_, it)| e.index(&it.effects)).is_none()
        {
            self.state.selected_effect = None;
        }
        if let Some(s) = self.state.active_sequence
            && p.sequence(s).is_none()
        {
            self.state.active_sequence = p.sequences().next().map(|i| i.id);
        }
        self.state.open_sequences.retain(|s| p.sequence(*s).is_some());
        self.state.timeline_views.retain(|s, _| p.sequence(*s).is_some());
        if let Some(s) = self.state.source_item
            && p.item(s).is_none()
        {
            self.state.source_item = None;
        }
        source_monitor::track_history(self);
        if let Some(seq) = self.state.active_sequence.and_then(|s| p.sequence(s)) {
            self.state.selection.retain(|c| seq.find_item(*c).is_some());
            self.state.caption_selection.retain(|c| seq.find_caption(*c).is_some());
        } else {
            self.state.selection.clear();
            self.state.caption_selection.clear();
        }
        self.state.project_selection.retain(|i| p.item(*i).is_some());
        self.drop_stale_gap();
    }

    /// Forget the selected gap when it is no longer a gap of the active sequence (a clip moved
    /// into it or next to it, its track went, another sequence became the active one).
    fn drop_stale_gap(&mut self) {
        if let Some(g) = self.state.gap_selection
            && !self.active_sequence().and_then(|q| q.track(g.track)).is_some_and(|tr| cfa4_edit::through::track_gaps(tr).contains(&g.range))
        {
            self.state.gap_selection = None;
        }
    }

    fn bump(&mut self) {
        self.revision += 1;
        self.events.push(Event::ProjectChanged { revision: self.revision });
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        let message = msg.into();
        self.log.push(panels::Level::Info, "app", message.clone());
        self.events.push(Event::Toast { message, error: false });
    }

    /// A warning for the user (a toast, and a warning entry in the Events panel from `source`).
    pub fn warn_toast(&mut self, source: &str, msg: impl Into<String>) {
        let message = msg.into();
        self.log.push(panels::Level::Warning, source, message.clone());
        self.events.push(Event::Toast { message, error: false });
    }

    /// An error message for the user (a toast, and an Events panel entry from `source`).
    pub fn error_toast(&mut self, source: &str, msg: impl Into<String>) {
        let message = msg.into();
        self.log.push(panels::Level::Error, source, message.clone());
        self.events.push(Event::Toast { message, error: true });
    }

    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // ---- accessors ----

    pub fn active_sequence(&self) -> Option<&Sequence> {
        self.state.active_sequence.and_then(|s| self.project.sequence(s))
    }

    pub fn playhead(&self) -> Tick {
        self.state.active_sequence.and_then(|s| self.state.playheads.get(&s).copied()).unwrap_or_default()
    }

    pub fn set_playhead(&mut self, t: Tick) {
        if let Some(s) = self.state.active_sequence {
            let rate = self.active_sequence().map(|s| s.settings.frame_rate).unwrap_or_default();
            self.state.playheads.insert(s, rate.snap(t.max(Tick::ZERO)));
            if self.state.selection_follows_playhead {
                sequence_tools::select_under_playhead(self);
            }
        }
    }

    pub fn sequence_rate(&self) -> FrameRate {
        self.active_sequence().map(|s| s.settings.frame_rate).unwrap_or_default()
    }

    pub fn targeting(&self) -> Targeting {
        let Some(sid) = self.state.active_sequence else { return Targeting::default() };
        if let Some(t) = self.state.targeting.get(&sid) {
            return t.clone();
        }
        // Default: V1/A1 patched and all tracks targeted.
        let seq = self.active_sequence();
        Targeting {
            targeted: seq.map(|s| s.all_tracks().map(|t| t.id).collect()).unwrap_or_default(),
            video_dest: seq.and_then(|s| s.video_tracks.first().map(|t| t.id)),
            audio_dest: seq.and_then(|s| s.audio_tracks.first().map(|t| t.id)),
        }
    }

    /// The media source for an item (creating it on first use).
    pub fn source(&self, item: ItemId) -> Option<cfa4_media::SharedSource> {
        self.media.source_for(&self.project, item, &*self.services)
    }

    /// Render the active sequence at the playhead in its working colour space (HDR values kept;
    /// for scopes and analysis).
    pub fn render_program_working(&self, scale: f32) -> Option<cfa4_render::Image> {
        let seq = self.renderable_sequence(scale).ok()?;
        let provider = self.media.provider(self.project.clone(), self.services.clone());
        let opts = cfa4_render::RenderOptions { scale, working_output: true, ..Default::default() };
        Some(cfa4_render::render_sequence(&self.project, seq, self.playhead(), opts, &provider))
    }

    /// Render the active sequence at the playhead (CPU reference path).
    pub fn render_program(&self, scale: f32) -> Option<cfa4_render::Image> {
        self.render_program_at(scale, self.playhead())
    }

    /// Render the active sequence at `t` (snapped to its frame, as the playhead would be) without
    /// moving the playhead (CPU reference path). `None` when there is no sequence or the frame
    /// cannot be rendered at `scale`; [`Session::try_render_program_at`] says why.
    pub fn render_program_at(&self, scale: f32, t: Tick) -> Option<cfa4_render::Image> {
        self.try_render_program_at(scale, t).ok()
    }

    /// [`Session::render_program_at`], with the reason when nothing can be rendered.
    pub fn try_render_program_at(&self, scale: f32, t: Tick) -> Result<cfa4_render::Image> {
        self.render_program_with(scale, t, &self.media.provider(self.project.clone(), self.services.clone()))
    }

    /// [`Session::try_render_program_at`], also naming the offline items the frame drew the slate
    /// for (#1054).
    pub fn try_render_program_with_offline_at(&self, scale: f32, t: Tick) -> Result<(cfa4_render::Image, Vec<media_pool::OfflineMedia>)> {
        let provider = self.media.provider(self.project.clone(), self.services.clone()).recording();
        let img = self.render_program_with(scale, t, &provider)?;
        Ok((img, provider.offline_used()))
    }

    /// [`Self::try_render_program_with_offline_at`] as opaque sRGB RGBA8 bytes (`w`, `h`, pixels):
    /// a frame that is one opaque video picture goes straight to bytes
    /// ([`cfa4_render::render_sequence_rgba8`]), without the linear float picture in between.
    pub fn try_render_program_rgba8_with_offline_at(&self, scale: f32, t: Tick) -> Result<(usize, usize, Vec<u8>, Vec<media_pool::OfflineMedia>)> {
        self.try_render_program_rgba8_using(scale, t, None).map(|(w, h, px, offline, _)| (w, h, px, offline))
    }

    /// [`Self::try_render_program_rgba8_with_offline_at`], composited by `display` (the GPU
    /// compositor the desktop monitors use) when it takes the frame, else by the CPU renderer.
    /// The last value is whether the GPU drew it.
    #[expect(clippy::type_complexity, reason = "the frame, its offline media and who drew it")]
    pub fn try_render_program_rgba8_using(
        &self,
        scale: f32,
        t: Tick,
        display: Option<&mut dyn DisplayRenderer>,
    ) -> Result<(usize, usize, Vec<u8>, Vec<media_pool::OfflineMedia>, bool)> {
        let provider = self.media.provider(self.project.clone(), self.services.clone()).recording();
        let seq = self.renderable_sequence(scale)?;
        let t = self.sequence_rate().snap(t.max(Tick::ZERO));
        let opts = cfa4_render::RenderOptions { scale, captions: true, ..Default::default() };
        if let Some((w, h, mut px, on_gpu)) = display.and_then(|d| d.render_rgba8(&self.project, seq, t, opts, &provider)) {
            for a in px.iter_mut().skip(3).step_by(4) {
                *a = 255;
            }
            return Ok((w, h, px, provider.offline_used(), on_gpu));
        }
        let (w, h, mut px) = cfa4_render::render_sequence_rgba8(&self.project, seq, t, opts, &provider);
        // opaque, as `Image::over_black_rgba8`: the fallback keeps the picture's alpha in the fourth byte
        for a in px.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
        Ok((w, h, px, provider.offline_used(), false))
    }

    /// The monitor's frame with its assist views (monitoring LUT, false colour, zebra, gamut
    /// warning; [`cfa4_render::assist`]). These are view parameters of this frame only: nothing is
    /// stored, and export, previews and scopes never see them. `keep_alpha` leaves the picture's
    /// alpha in the fourth byte.
    pub fn try_render_program_assist(
        &self,
        scale: f32,
        t: Tick,
        assist: &cfa4_render::assist::Assist,
        keep_alpha: bool,
        mut display: Option<&mut dyn DisplayRenderer>,
    ) -> Result<AssistFrame> {
        assist.check().map_err(EngineError::Other)?;
        let seq = self.renderable_sequence(scale)?;
        let sequence = self.project.sequence(seq).ok_or(EngineError::NoSequence)?;
        let pipe = sequence.settings.color;
        let lut = cfa4_render::luts::resolve(Some(&self.project), &assist.lut);
        let lut_missing = !assist.lut.is_empty() && lut.is_none();
        let frame = if !keep_alpha && !assist.needs_linear(&pipe) {
            // the ordinary monitor frame (GPU or CPU), marked afterwards, on the GPU if it can
            let renderer = display.as_mut().map(|d| &mut **d as &mut dyn DisplayRenderer);
            let (w, h, mut px, offline, on_gpu) = self.try_render_program_rgba8_using(scale, t, renderer)?;
            if !display.is_some_and(|d| d.assist_rgba8(assist, lut.as_deref(), w, &mut px)) {
                cfa4_render::assist::apply_rgba8(assist, lut.as_deref(), w, &mut px);
            }
            (w, h, px, offline, on_gpu)
        } else {
            let provider = self.media.provider(self.project.clone(), self.services.clone()).recording();
            let t = self.sequence_rate().snap(t.max(Tick::ZERO));
            let opts = cfa4_render::RenderOptions { scale, captions: true, working_output: true, ..Default::default() };
            let img = cfa4_render::render_sequence(&self.project, seq, t, opts, &provider);
            let px = cfa4_render::assist::apply_linear(assist, lut.as_deref(), &pipe, &img, keep_alpha);
            (img.w, img.h, px, provider.offline_used(), false)
        };
        let (w, h, px, offline, on_gpu) = frame;
        let levels = assist.levels(&pipe);
        Ok(AssistFrame {
            w,
            h,
            px,
            offline,
            on_gpu,
            unit: if pipe.working.is_hdr() { "nits" } else { "ire" },
            legend: if assist.false_color { cfa4_render::assist::legend(&levels) } else { Vec::new() },
            lut_missing,
        })
    }

    fn render_program_with(&self, scale: f32, t: Tick, provider: &dyn cfa4_render::SourceProvider) -> Result<cfa4_render::Image> {
        let seq = self.renderable_sequence(scale)?;
        let t = self.sequence_rate().snap(t.max(Tick::ZERO));
        let opts = cfa4_render::RenderOptions { scale, captions: true, ..Default::default() };
        Ok(cfa4_render::render_sequence(&self.project, seq, t, opts, provider))
    }

    /// The active sequence, if a frame of it at `scale` is within the image size limits.
    fn renderable_sequence(&self, scale: f32) -> Result<ItemId> {
        let id = self.state.active_sequence.ok_or(EngineError::NoSequence)?;
        let seq = self.project.sequence(id).ok_or(EngineError::NoSequence)?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(EngineError::Other(format!("render scale {scale} must be finite and positive")));
        }
        let (w, h) = cfa4_render::output_size(seq, scale);
        let size = u32::try_from(w).ok().zip(u32::try_from(h).ok());
        let Some((w, h)) = size else { return Err(EngineError::Other("the requested render frame exceeds the image size limits".into())) };
        cfa4_project::validate_frame_size(w, h).map_err(|e| EngineError::Other(format!("cannot render a {w}x{h} frame: {e}")))?;
        Ok(id)
    }
}

/// The earliest media time clips of an item may show: a subclip that restricts trims starts at its
/// In point, everything else at 0.
pub fn media_start(p: &Project, id: ItemId) -> Tick {
    match p.item(id).map(|i| &i.kind) {
        Some(cfa4_project::ItemKind::Subclip { range, restrict_trims: true, .. }) => range.start,
        _ => Tick::ZERO,
    }
}

/// Run `f` on sequence `seq_id` of `p` with an edit context (new ids, media durations and starts,
/// the minimum item length). The context reads the project's other items directly: no copy of the
/// project is made, and nothing else holds the sequence, so editing it does not copy it (this cost
/// every edit a clone of the project and of the whole sequence). The edited sequence is taken out of
/// the project while `f` runs and put back whatever `f` returns; as media, it counts with the length
/// it had before the edit, as it did when the project was copied.
pub(crate) fn with_edit_ctx<R>(p: &mut Project, seq_id: ItemId, pool: &MediaPool, f: impl FnOnce(&mut Sequence, &mut EditCtx<'_>) -> Result<R>) -> Result<R> {
    let mut item = p.items.remove(&seq_id).ok_or(EngineError::NoSequence)?;
    let Some(seq) = item.as_sequence_mut() else {
        p.items.insert(seq_id, item);
        return Err(EngineError::NoSequence);
    };
    let (own, min) = (seq.duration(), seq.settings.frame_rate.frame_duration());
    let mut next = p.next_id;
    let r = {
        let project: &Project = p;
        let durations = |id: ItemId| -> Option<Tick> { media_duration_beside(project, pool, id, Some((seq_id, own))) };
        let starts = |id: ItemId| media_start(project, id);
        let mut ctx = EditCtx { next_id: &mut next, media_duration: &durations, media_start: &starts, min_duration: min };
        f(seq, &mut ctx)
    };
    p.next_id = next;
    p.items.insert(seq_id, item);
    r
}

/// Media duration of an item (None for stills/adjustment layers = unlimited handles).
pub fn media_duration(p: &Project, pool: &MediaPool, id: ItemId) -> Option<Tick> {
    media_duration_beside(p, pool, id, None)
}

/// [`media_duration`] when one sequence is out of `p` (being edited): `taken` is its id and length.
fn media_duration_beside(p: &Project, _pool: &MediaPool, id: ItemId, taken: Option<(ItemId, Tick)>) -> Option<Tick> {
    // a subclip's limit is its parent's: follow the chain, bounded (a damaged project file can make
    // it cyclic or arbitrarily deep)
    let mut id = id;
    for _ in 0..=MAX_SUBCLIP_CHAIN {
        if let Some((own, len)) = taken
            && id == own
        {
            return Some(len);
        }
        let it = p.item(id)?;
        return match &it.kind {
            cfa4_project::ItemKind::Media(m) => match m.info.kind {
                cfa4_media::MediaKind::Still | cfa4_media::MediaKind::Synthetic => None,
                _ => Some(m.info.duration),
            },
            cfa4_project::ItemKind::Sequence(s) => Some(s.duration()),
            // a subclip that restricts trims ends at its Out point; otherwise its parent's media is the limit
            cfa4_project::ItemKind::Subclip { range, restrict_trims: true, .. } => Some(range.end()),
            cfa4_project::ItemKind::Subclip { parent, .. } => {
                id = *parent;
                continue;
            }
            cfa4_project::ItemKind::AdjustmentLayer { .. }
            | cfa4_project::ItemKind::Graphic { .. }
            | cfa4_project::ItemKind::Volume(_)
            | cfa4_project::ItemKind::Script(_) => None,
        };
    }
    None
}

/// Subclips of subclips followed before giving up (real projects nest one or two deep).
const MAX_SUBCLIP_CHAIN: usize = 16;

#[cfg(test)]
mod aaf_omf_tests;
#[cfg(test)]
mod agent_host_tests;
#[cfg(test)]
mod ai_jobs_approval_tests;
#[cfg(test)]
mod ai_jobs_approve_tests;
#[cfg(test)]
mod ai_jobs_commands_tests;
#[cfg(test)]
mod animated_image_tests;
#[cfg(test)]
mod as02_import_tests;
#[cfg(test)]
mod audio_effects_tests;
#[cfg(test)]
mod audio_placement_tests;
#[cfg(test)]
mod auro_tests;
#[cfg(test)]
mod autosave_tests;
#[cfg(test)]
mod avi_import_tests;
#[cfg(test)]
mod beat_markers_tests;
#[cfg(test)]
mod calibration_noise_tests;
#[cfg(test)]
mod camera_proxies_tests;
#[cfg(test)]
mod camera_tests;
#[cfg(test)]
mod captions_titles_tests;
#[cfg(test)]
mod clip_mismatch_tests;
#[cfg(test)]
mod clip_ops_tests;
#[cfg(test)]
mod cloner_tests;
#[cfg(test)]
mod color_tests;
#[cfg(test)]
mod contact_sheet_tests;
#[cfg(test)]
mod copy_commands_tests;
#[cfg(test)]
mod creative_workflow_tests;
#[cfg(test)]
mod dcp_import_tests;
#[cfg(test)]
mod dnx_conventions_tests;
#[cfg(test)]
mod edit_latency_tests;
#[cfg(test)]
mod effect_toggle_tests;
#[cfg(test)]
mod effects_inspect_tests;
#[cfg(test)]
mod essential_sound_tests;
#[cfg(test)]
mod explicit_targets_tests;
#[cfg(test)]
mod export_tests;
#[cfg(test)]
mod expr_tests;
#[cfg(test)]
mod external_import_tests;
#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod gap_selection_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod gesture_tests;
#[cfg(test)]
mod group_in_place_tests;
#[cfg(test)]
mod hdr_vivid_analyze_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod human_only_tests;
#[cfg(test)]
mod image_sequence_tests;
#[cfg(test)]
mod individual_selection_tests;
#[cfg(test)]
mod ingest_tests;
#[cfg(test)]
mod interchange_auto_points_tests;
#[cfg(test)]
mod interchange_bin_tests;
#[cfg(test)]
mod keyboard_tests;
#[cfg(test)]
mod keyframe_nav_tests;
#[cfg(test)]
mod legibility_tests;
#[cfg(test)]
mod linked_speed_tests;
#[cfg(test)]
mod linked_trim_tests;
#[cfg(test)]
mod locked_clip_edits_tests;
#[cfg(test)]
mod marker_exports_tests;
#[cfg(test)]
pub(crate) mod masks_tests;
#[cfg(test)]
mod media_browser_tests;
#[cfg(test)]
mod media_index_tests;
#[cfg(test)]
mod media_test_util;
#[cfg(test)]
mod media_watch_tests;
#[cfg(test)]
mod mixer_tests;
#[cfg(test)]
mod mlt_import_tests;
#[cfg(test)]
mod multicam_tests;
#[cfg(test)]
mod narration_tests;
#[cfg(test)]
mod nest_editing_tests;
#[cfg(test)]
mod nest_fidelity_tests;
#[cfg(test)]
mod nesting_tests;
#[cfg(test)]
mod objects_tests;
#[cfg(test)]
mod objects_track_tests;
#[cfg(test)]
mod opatom_tests;
#[cfg(test)]
mod otio_size_tests;
#[cfg(test)]
mod panels_tests;
#[cfg(test)]
mod par_tests;
#[cfg(test)]
mod parenting_tests;
#[cfg(test)]
mod particle_emitter_tests;
#[cfg(test)]
mod paste_media_tests;
#[cfg(test)]
mod pkg_tests;
#[cfg(test)]
mod place_items_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod plane_track_tests;
#[cfg(test)]
mod presets_tests;
#[cfg(test)]
mod previews_tests;
#[cfg(test)]
mod project_archive_tests;
#[cfg(test)]
mod project_check_tests;
#[cfg(test)]
mod project_damage_tests;
#[cfg(test)]
mod project_id_tests;
#[cfg(test)]
mod project_manager_tests;
#[cfg(test)]
mod project_panel_tests;
#[cfg(test)]
mod proxies_tests;
#[cfg(test)]
mod qc_tests;
#[cfg(test)]
mod quick_clip_captions_tests;
#[cfg(test)]
mod quick_clip_dub_tests;
#[cfg(test)]
mod quick_clip_fit_tests;
#[cfg(test)]
mod quick_clip_reframe_tests;
#[cfg(test)]
mod quick_clip_reveal_tests;
#[cfg(test)]
mod quick_clip_suggest_tests;
#[cfg(test)]
mod quick_clip_template_tests;
#[cfg(test)]
mod quick_clip_tests;
#[cfg(test)]
mod quick_clip_variants_tests;
#[cfg(test)]
mod recipes_tests;
#[cfg(test)]
mod recon_tests;
#[cfg(test)]
mod relink_tests;
#[cfg(test)]
mod remix_tests;
#[cfg(test)]
mod ripple_delete_tests;
#[cfg(test)]
mod ripple_head_tests;
#[cfg(test)]
mod roll_linked_tests;
#[cfg(test)]
mod sc5_shotcut_tests;
#[cfg(test)]
mod scene3d_tests;
#[cfg(test)]
mod scopes_tests;
#[cfg(test)]
mod score_tests;
#[cfg(test)]
mod segment_detect_tests;
#[cfg(test)]
mod segment_io_tests;
#[cfg(test)]
mod segments_tests;
#[cfg(test)]
mod sequence_inspect_tests;
#[cfg(test)]
mod sequence_profiles_tests;
#[cfg(test)]
mod sequence_tabs_tests;
#[cfg(test)]
mod sequence_tools_tests;
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod sfx_tests;
#[cfg(test)]
mod short_clips_tests;
#[cfg(test)]
mod shortcuts_snapshot_tests;
#[cfg(test)]
mod shortcuts_tests;
#[cfg(test)]
mod silence_tests;
#[cfg(test)]
mod slip_tests;
#[cfg(test)]
mod smart_cut_bench_tests;
#[cfg(test)]
mod smart_cut_mkv_tests;
#[cfg(test)]
mod smart_cut_mpeg_tests;
#[cfg(test)]
mod smart_cut_ranges_tests;
#[cfg(test)]
mod smart_cut_tests;
#[cfg(test)]
mod smart_render_tests;
#[cfg(test)]
mod social_tests;
#[cfg(test)]
mod spatial_analysis_tests;
#[cfg(test)]
mod spatial_apply_tests;
#[cfg(test)]
mod spatial_tests;
#[cfg(test)]
mod spectrogram_tests;
#[cfg(test)]
mod split_edit_ripple_trim_tests;
#[cfg(test)]
mod stabilizer_analyze_tests;
#[cfg(test)]
mod stored_paths_tests;
#[cfg(test)]
mod styles_tests;
#[cfg(test)]
mod sync_drift_tests;
#[cfg(test)]
mod tacks_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timeline_move_tests;
#[cfg(test)]
mod track_apply_tests;
#[cfg(test)]
mod track_params_tests;
#[cfg(test)]
mod transcript_tests;
#[cfg(test)]
mod trim_tests;
#[cfg(test)]
mod vdb_tests;
#[cfg(test)]
mod vfx_tests;
#[cfg(test)]
mod voiceover_tests;
#[cfg(all(test, feature = "vvc-external"))]
mod vvc_editing_tests;
#[cfg(test)]
mod work_area_tests;
#[cfg(test)]
mod youtube_chapters_tests;

#[cfg(test)]
mod source_placement_tests;

#[cfg(test)]
mod frame_export_tests;
#[cfg(test)]
mod wasm_clock_tests;

#[cfg(test)]
mod private_temp_dir_tests {
    #[test]
    fn the_private_temp_dir_is_new_owner_only_and_stable() {
        use std::os::unix::fs::PermissionsExt;
        let d = super::private_temp_dir().unwrap();
        assert!(d.is_dir());
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(d, super::private_temp_dir().unwrap());
    }
}
