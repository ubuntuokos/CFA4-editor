//! Export mode for every client: export presets (built-in + the user's), building
//! [`ExportSettings`] from a preset plus overrides, the export queue and Quick Export.
//!
//! - **Presets.** Built-ins come from [`cfa4_export::presets`]; user presets and favourites
//!   persist in `<data dir>/export-presets.json`
//!   (`{"format": "cfa4.export-presets", "version": 1, "presets": […], "favorites": […]}`); the
//!   same format is used to import / export preset files. A user preset shadows a built-in of the
//!   same name. Names compare case- and punctuation-insensitively.
//! - **Settings.** Every export command takes `preset` (a name), `settings` (an
//!   [`ExportSettings`] JSON object in camelCase, merged over the preset) and a few flat
//!   overrides (`format`, `width`/`height`, `fps`, `bitrateKbps`, `audioBitrateKbps`, …), plus `path`, `sequence` and
//!   `range` (`entire` | `inOut` | `workArea` | `custom` with `start…` / `end…` times).
//! - **Queue** (session state, not saved with the project). `export.queue.add` snapshots the
//!   project and resolves the settings; `export.queue.start` encodes the ready items one after
//!   another as ordinary background jobs ([`crate::Job`], visible in `jobs.list`); the frontend's
//!   per-frame [`Session::poll_persistence`] (or `export.queue.list`) advances it.
//! - **Quick Export** (`export.quick`): the active sequence with a preset (the last one used,
//!   initially Match Source – Adaptive High Bitrate) to a default path next to the project.
//!
//! Commands: `export.presets.{list,get,save,delete,favorite,import,export}`, `export.formats`,
//! `export.resolve`, `export.queue.{add,list,start,stop,cancel,retry,remove,move,clear}`,
//! `export.quick`; `file.exportMedia` uses the same settings builder.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use cfa4_export::presets::{DEFAULT_PRESET, preset_key};
use cfa4_export::{BitrateMode, ExportPreset, ExportSettings, Format, GpuRendering, HardwareEncoding, SampleFormat};
use cfa4_project::{ItemId, Project};
use cfa4_tasks::State;
use cfa4_tasks::manager::{Class, Request};
use cfa4_time::{FrameRate, Tick, TimeRange};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, f64_p, has_seq, str_p, time_p, u64_p};
use crate::task_host::{Admission, Outcome, TaskHost};
use crate::{EngineError, Event, Result, Session};

pub const FILE_FORMAT: &str = "cfa4.export-presets";
const LIBRARY_FILE: &str = "export-presets.json";

// ---------------------------------------------------------------------------------------------
// preset library
// ---------------------------------------------------------------------------------------------

#[derive(Default, Serialize, Deserialize)]
struct PresetFile {
    format: String,
    version: u32,
    #[serde(default)]
    presets: Vec<ExportPreset>,
    #[serde(default)]
    favorites: Vec<String>,
}

/// User export presets and favourites (+ where they persist).
#[derive(Default)]
pub struct ExportPresetLibrary {
    pub user: Vec<ExportPreset>,
    /// Favourite preset names (built-in or user).
    pub favorites: Vec<String>,
    dir: Option<PathBuf>,
}

impl ExportPresetLibrary {
    /// Persist in `data_dir` (and load what is there).
    pub fn set_dir(&mut self, data_dir: &Path) {
        self.dir = Some(data_dir.to_path_buf());
        let path = data_dir.join(LIBRARY_FILE);
        if let Ok(bytes) = std::fs::read(&path) {
            match parse_file(&bytes) {
                Ok(f) => {
                    self.user = f.presets;
                    self.favorites = f.favorites;
                }
                Err(e) => log::warn!("{}: {e}", path.display()),
            }
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    fn persist(&self) -> std::result::Result<(), String> {
        let Some(d) = &self.dir else { return Ok(()) };
        let _ = std::fs::create_dir_all(d);
        cfa4_format::atomic_write(&d.join(LIBRARY_FILE), &file_bytes(&self.user, &self.favorites)).map_err(|e| e.to_string())
    }

    /// Built-in and user presets (user presets shadow built-ins of the same name).
    pub fn all(&self) -> Vec<ExportPreset> {
        let mut v: Vec<ExportPreset> =
            cfa4_export::builtin_presets().into_iter().filter(|b| !self.user.iter().any(|u| preset_key(&u.name) == preset_key(&b.name))).collect();
        v.extend(self.user.iter().cloned());
        v
    }

    pub fn find(&self, name: &str) -> Option<ExportPreset> {
        let k = preset_key(name);
        self.user.iter().find(|p| preset_key(&p.name) == k).cloned().or_else(|| cfa4_export::presets::find_builtin(name))
    }

    pub fn is_favorite(&self, name: &str) -> bool {
        let k = preset_key(name);
        self.favorites.iter().any(|f| preset_key(f) == k)
    }
}

fn file_bytes(presets: &[ExportPreset], favorites: &[String]) -> Vec<u8> {
    let f = PresetFile { format: FILE_FORMAT.into(), version: 1, presets: presets.to_vec(), favorites: favorites.to_vec() };
    serde_json::to_vec_pretty(&f).unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn parse_file_for_tests(bytes: &[u8]) -> std::result::Result<(), String> {
    parse_file(bytes).map(|_| ())
}

fn parse_file(bytes: &[u8]) -> std::result::Result<PresetFile, String> {
    let mut f: PresetFile = serde_json::from_slice(bytes).map_err(|e| format!("not an export preset file: {e}"))?;
    if !cfa4_project::legacy::format_matches(&f.format, FILE_FORMAT) {
        return Err(format!("not an export preset file (format `{}`)", f.format));
    }
    if f.version > 1 {
        return Err(format!("export preset file version {} is newer than this build reads (1)", f.version));
    }
    if let Some(p) = f.presets.iter().find(|p| p.name.trim().is_empty()) {
        return Err(format!("a preset has no name ({:?})", p.category));
    }
    // Store the canonical 3D layout id, so an alias (`sbs`, `2d`) reads back the same everywhere.
    for p in &mut f.presets {
        if let Some(st) = cfa4_export::DcpStereo::from_name(&p.settings.dcp_stereo) {
            p.settings.dcp_stereo = st.id().to_string();
        }
    }
    Ok(f)
}

// ---------------------------------------------------------------------------------------------
// settings
// ---------------------------------------------------------------------------------------------

/// `sampleRate` → `sample_rate`.
fn camel_to_snake(k: &str) -> String {
    let mut out = String::with_capacity(k.len() + 2);
    for c in k.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Deep-merge `patch` into `base` (objects merge, everything else replaces).
fn merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                // Some nested settings structs serialize snake_case (`audio.sample_rate`); accept the documented camelCase
                // spelling for them too instead of adding a second, ignored key next to the default.
                let snake = camel_to_snake(k);
                let key = if !b.contains_key(k) && b.contains_key(&snake) { snake } else { k.clone() };
                merge(b.entry(key).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p.clone(),
    }
}

/// The first key of `patch` (as a dotted path) that the resolved settings `known` don't have,
/// matched as [`merge`] matches them (the camelCase spelling of a snake_case field counts).
/// A null value is accepted anywhere: it sets nothing.
fn unknown_key(known: &Value, patch: &Value, prefix: &str) -> Option<String> {
    let (Value::Object(k), Value::Object(p)) = (known, patch) else { return None };
    for (key, v) in p {
        let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
        match k.get(key).or_else(|| k.get(&camel_to_snake(key))) {
            None if !v.is_null() => return Some(path),
            Some(kv) => {
                if let Some(found) = unknown_key(kv, v, &path) {
                    return Some(found);
                }
            }
            None => {}
        }
    }
    None
}

/// A frame rate from a number of frames per second (29.97 → 30000/1001) or "num/den".
pub fn parse_rate(v: &Value) -> Option<FrameRate> {
    if let Some(s) = v.as_str() {
        if let Some((n, d)) = s.split_once('/') {
            return Some(FrameRate::new(n.trim().parse().ok()?, d.trim().parse().ok()?));
        }
        return parse_rate(&json!(s.trim().parse::<f64>().ok()?));
    }
    let f = v.as_f64().filter(|f| *f > 0.0 && *f <= 1000.0)?;
    let ntsc = [(23.976, FrameRate::FPS_23_976), (29.97, FrameRate::FPS_29_97), (59.94, FrameRate::FPS_59_94), (119.88, FrameRate::FPS_119_88)];
    if let Some((_, r)) = ntsc.iter().find(|(x, _)| (f - x).abs() < 0.01) {
        return Some(*r);
    }
    if (f - f.round()).abs() < 1e-6 { Some(FrameRate::new(f.round() as i64, 1)) } else { Some(FrameRate::new((f * 1000.0).round() as i64, 1000)) }
}

/// The preset named in `p` (or None), and the settings: preset ⊕ `settings` ⊕ flat overrides.
/// The hardware options belong to a hardware encode: H.265 always, H.264 when hardware encoding is on;
/// the ultra high quality tuning is H.265 only.
fn check_hardware_tuning(settings: &ExportSettings, cmd: &str) -> Result<()> {
    let t = &settings.hardware_tuning;
    if t.is_default() {
        return Ok(());
    }
    if t.uni_directional_b && (t.hierarchical_b || t.temporal_filter) {
        return Err(bad(cmd, "hwUniDirectionalB excludes hwBFrameRefs and hwTemporalFilter (those need regular B-frames)"));
    }
    match settings.format {
        Format::Hevc => {}
        Format::H264 => {
            if settings.hardware_encoding != HardwareEncoding::Auto {
                return Err(bad(cmd, "the hardware encoder options need `hardwareEncoding: auto`"));
            }
            if t.quality == cfa4_export::HardwareQualityTuning::UltraHighQuality {
                return Err(bad(cmd, "hwTuning ultraHighQuality is for H.265 only"));
            }
        }
        _ => return Err(bad(cmd, "the hardware encoder options are for H.264 and H.265 only")),
    }
    Ok(())
}

pub fn settings_from_params(s: &Session, p: &Value, cmd: &str) -> Result<(Option<ExportPreset>, ExportSettings)> {
    let preset = match str_p(p, "preset") {
        Some(name) => Some(s.export_presets.find(name).ok_or_else(|| bad(cmd, format!("no export preset named `{name}` (see export.presets.list)")))?),
        None => None,
    };
    let mut settings = preset.as_ref().map(|x| x.settings.clone()).unwrap_or_default();
    if preset.is_none()
        && let Some(f) = str_p(p, "format")
    {
        settings.format = Format::from_name(f).ok_or_else(|| bad(cmd, format!("unknown format `{f}`")))?;
    }
    if let Some(patch) = p.get("settings").filter(|v| v.is_object()) {
        let mut v = serde_json::to_value(&settings).map_err(|e| EngineError::Other(e.to_string()))?;
        merge(&mut v, patch);
        settings = serde_json::from_value(v).map_err(|e| bad(cmd, format!("settings: {e}")))?;
        // serde ignores keys it doesn't know, so a misspelt or misplaced key (a flat parameter
        // such as `loudnessLufs` put inside `settings`) would silently do nothing.
        let known = serde_json::to_value(&settings).map_err(|e| EngineError::Other(e.to_string()))?;
        if let Some(path) = unknown_key(&known, patch, "") {
            return Err(bad(cmd, format!("settings: unknown key `{path}` (see export.presets.get for the settings' keys)")));
        }
        // the nested `settings` path takes the value as written: store the canonical 3D layout id
        // (`sbs` → `side-by-side`); an unknown name stays and is refused by the export's validation
        if let Some(st) = cfa4_export::DcpStereo::from_name(&settings.dcp_stereo) {
            settings.dcp_stereo = st.id().to_string();
        }
    }
    // flat overrides (the original file.exportMedia parameters and a few common ones)
    if let Some(f) = str_p(p, "format") {
        settings.format = Format::from_name(f).ok_or_else(|| bad(cmd, format!("unknown format `{f}`")))?;
    }
    if let Some(v) = f64_p(p, "scale") {
        settings.scale = v as f32;
    }
    if let Some(v) = bool_p(p, "audio") {
        settings.include_audio = v;
    }
    if let Some(v) = u64_p(p, "quality") {
        settings.quality = v.min(100) as u8;
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "bitrateKbps", cmd)? {
        settings.bitrate_kbps = v;
        settings.adaptive_bitrate = None;
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "maxThreads", cmd)? {
        settings.max_threads = v;
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "maxBitrateKbps", cmd)? {
        settings.max_bitrate_kbps = Some(v);
    }
    if let Some(v) = str_p(p, "bitrateMode") {
        settings.bitrate_mode = serde_json::from_value(json!(v)).map_err(|_| bad(cmd, "bitrateMode: cbr | vbr1Pass | vbr2Pass | crf"))?;
    }
    if let Some(v) = f64_p(p, "crf") {
        settings.crf = v as f32;
        if p.get("bitrateMode").is_none() {
            settings.bitrate_mode = BitrateMode::Crf;
        }
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "keyframeDistance", cmd)? {
        settings.keyframe_distance = Some(v);
    }
    if let Some(v) = p.get("hardwareEncoding") {
        settings.hardware_encoding = match v {
            Value::Bool(on) => {
                if *on {
                    HardwareEncoding::Auto
                } else {
                    HardwareEncoding::Off
                }
            }
            other => serde_json::from_value(other.clone()).map_err(|_| bad(cmd, "hardwareEncoding: off | auto"))?,
        };
    }
    // CFA4-NVENC-131-002: the hardware encoder's API 13.1 options
    if let Some(v) = p.get("hwTuning") {
        settings.hardware_tuning.quality = serde_json::from_value(v.clone()).map_err(|_| bad(cmd, "hwTuning: highQuality | ultraHighQuality"))?;
    }
    if let Some(v) = p.get("hwLookahead") {
        // "off", "1", "2", "3", "auto"; a number is understood too
        let v = match v {
            Value::Number(n) => Value::String(n.to_string()),
            other => other.clone(),
        };
        settings.hardware_tuning.lookahead = serde_json::from_value(v).map_err(|_| bad(cmd, "hwLookahead: off | 1 | 2 | 3 | auto"))?;
    }
    if let Some(v) = bool_p(p, "hwUniDirectionalB") {
        settings.hardware_tuning.uni_directional_b = v;
    }
    if let Some(v) = bool_p(p, "hwBFrameRefs") {
        settings.hardware_tuning.hierarchical_b = v;
    }
    if let Some(v) = bool_p(p, "hwTemporalFilter") {
        settings.hardware_tuning.temporal_filter = v;
    }
    check_hardware_tuning(&settings, cmd)?;
    if let Some(v) = p.get("gpuRendering") {
        settings.gpu_rendering = match v {
            Value::Bool(on) => {
                if *on {
                    GpuRendering::Auto
                } else {
                    GpuRendering::Off
                }
            }
            other => serde_json::from_value(other.clone()).map_err(|_| bad(cmd, "gpuRendering: off | auto"))?,
        };
    }
    if let Some(v) = bool_p(p, "burnCaptions") {
        settings.burn_captions = v;
    }
    if let Some(v) = bool_p(p, "dither") {
        settings.dither = v;
    }
    if let Some(v) = bool_p(p, "dashManifest") {
        settings.dash_manifest = v;
    }
    if let Some(v) = p.get("hlsSegmentSeconds") {
        settings.hls_segment_seconds = match v {
            Value::Null => None,
            other => Some(other.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(cmd, "hlsSegmentSeconds: whole seconds, 1 to 30"))?),
        };
    }
    if let Some(v) = p.get("hlsLadder") {
        settings.hls_ladder = hls_ladder_param(v).ok_or_else(|| bad(cmd, "hlsLadder: \"auto\", heights [1080, 720], or [{height, bitrateKbps}]"))?;
    }
    if let Some(v) = bool_p(p, "hlsSubtitles") {
        settings.hls_subtitles = v;
    }
    if let Some(v) = str_p(p, "hlsAudioLanguage") {
        settings.hls_audio_language = v.to_string();
    }
    if let Some(v) = p.get("hlsAudioRenditions") {
        settings.hls_audio_renditions = hls_audio_param(s, v).map_err(|e| bad(cmd, format!("hlsAudioRenditions: {e}")))?;
    }
    if let Some(v) = str_p(p, "proresProfile") {
        settings.prores_profile = v.to_string();
    }
    if let Some(v) = str_p(p, "dnxProfile") {
        settings.dnx_profile = v.to_string();
    }
    if let Some(v) = bool_p(p, "dnxFfmpegCompat") {
        settings.dnx_ffmpeg_compat = v;
    }
    if let Some(v) = str_p(p, "apvProfile") {
        settings.apv_profile = v.to_string();
    }
    if let Some(v) = str_p(p, "cineformProfile") {
        settings.cineform_profile = v.to_string();
    }
    if let Some(v) = str_p(p, "cineformQuality") {
        settings.cineform_quality = v.to_string();
    }
    if let Some(v) = str_p(p, "dvProfile") {
        settings.dv_profile = v.to_string();
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "dvAviType", cmd)? {
        settings.dv_avi_type = u8::try_from(v).map_err(|_| bad(cmd, "dvAviType: 1 or 2"))?;
    }
    if let Some(v) = str_p(p, "audioCodec") {
        settings.audio.codec = serde_json::from_value(json!(v)).map_err(|_| bad(cmd, "audioCodec: auto | aac | pcm | flac | opus | ac3 | mp2"))?;
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "audioBitrateKbps", cmd)? {
        settings.audio.bitrate_kbps = v;
    }
    if let Some(v) = u64_p(p, "flacLevel") {
        settings.audio.flac_level = v.min(8) as u8;
    }
    if let Some(v) = str_p(p, "mxfVideoCodec") {
        settings.mxf_video_codec =
            serde_json::from_value(json!(v)).map_err(|_| bad(cmd, "mxfVideoCodec: dnxhr | proRes | h264 | mpeg2 | d10 | xdcamHd422 | v210 | uyvy"))?;
    }
    if let Some(v) = bool_p(p, "mxfAs02") {
        settings.mxf_as02 = v;
    }
    if let Some(v) = p.get("mxfAs02Versions") {
        let ids: Option<Vec<u64>> = v.as_array().and_then(|a| a.iter().map(Value::as_u64).collect());
        let ids = ids.ok_or_else(|| bad(cmd, "mxfAs02Versions: an array of sequence ids"))?;
        if let Some(id) = ids.iter().find(|id| s.project.sequence(ItemId(**id)).is_none()) {
            return Err(bad(cmd, format!("mxfAs02Versions: no sequence {id}")));
        }
        settings.mxf_as02_versions = ids;
    }
    if let Some(v) = bool_p(p, "mxfAs02Share") {
        settings.mxf_as02_share = v;
    }
    if let Some(v) = bool_p(p, "mxfAncCaptions") {
        settings.mxf_anc_captions = v;
    }
    // AS-11 metadata in bmx's text forms (validated with the other settings)
    for (key, field) in [
        ("mxfAs11Core", &mut settings.mxf_as11_core),
        ("mxfAs11Segments", &mut settings.mxf_as11_segments),
        ("mxfAs11Ukdpp", &mut settings.mxf_as11_ukdpp),
        ("mxfAs10", &mut settings.mxf_as10),
        ("mxfAs03", &mut settings.mxf_as03),
        ("mxfAs12", &mut settings.mxf_as12),
    ] {
        if let Some(v) = str_p(p, key) {
            if v.len() > 1 << 20 {
                return Err(bad(cmd, format!("{key}: longer than 1 MiB")));
            }
            *field = v.to_string();
        }
    }
    if let Some(v) = str_p(p, "mpeg2Container") {
        let c = cfa4_export::Mpeg2Container::from_name(v).ok_or_else(|| bad(cmd, "mpeg2Container: ps | ts | m2ts | es | dvd | bdmv"))?;
        settings.mpeg2_container = c.id().to_string();
    }
    if let Some(v) = str_p(p, "dvdPulldown") {
        settings.dvd_pulldown = match v {
            "off" | "" => String::new(),
            "soft" => "soft".into(),
            _ => return Err(bad(cmd, "dvdPulldown: off | soft")),
        };
    }
    if let Some(v) = p.get("dvdRegionMask") {
        let m = v.as_u64().filter(|m| *m <= 254).ok_or_else(|| bad(cmd, "dvdRegionMask: an integer 0..254 (bit n-1 set prohibits region n)"))?;
        settings.dvd_region_mask = m as u8;
    }
    if let Some(v) = p.get("dvdMenu") {
        settings.dvd_menu = if v.is_null() { None } else { Some(serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("dvdMenu: {e}")))?) };
    }
    if let Some(v) = p.get("dvdTitles") {
        let ids: Option<Vec<u64>> = v.as_array().and_then(|a| a.iter().map(Value::as_u64).collect());
        let ids = ids.ok_or_else(|| bad(cmd, "dvdTitles: an array of sequence ids"))?;
        if let Some(id) = ids.iter().find(|id| s.project.sequence(ItemId(**id)).is_none()) {
            return Err(bad(cmd, format!("dvdTitles: no sequence {id}")));
        }
        settings.dvd_titles = ids;
    }
    if let Some(v) = bool_p(p, "dvdSubtitles") {
        settings.dvd_subtitles = v;
    }
    if let Some(v) = str_p(p, "dvdSubtitleLanguage") {
        let v = v.trim();
        if !v.is_empty() && !(v.len() == 2 && v.bytes().all(|b| b.is_ascii_lowercase())) {
            return Err(bad(cmd, "dvdSubtitleLanguage: two lowercase letters (ISO 639-1), for example en"));
        }
        settings.dvd_subtitle_language = v.to_string();
    }
    if let Some(v) = bool_p(p, "bdSubtitles") {
        settings.bd_subtitles = v;
    }
    if let Some(v) = str_p(p, "bdSubtitleLanguage") {
        let v = v.trim();
        if !v.is_empty() && !(v.len() == 3 && v.bytes().all(|b| b.is_ascii_lowercase())) {
            return Err(bad(cmd, "bdSubtitleLanguage: three lowercase letters (ISO 639-2), for example eng"));
        }
        settings.bd_subtitle_language = v.to_string();
    }
    // Password-encrypted export: the password comes from a file the user names (one line, the
    // trailing newline is dropped), never inline, so it is not in command logs or automation state.
    if let Some(v) = str_p(p, "encryptionPasswordFile") {
        let raw = zeroize::Zeroizing::new(std::fs::read(v).map_err(|e| bad(cmd, format!("encryptionPasswordFile: {e}")))?);
        settings.encryption = Some(
            cfa4_export::Encryption::new(cfa4_crypt::password_line(&raw))
                .ok_or_else(|| bad(cmd, "encryptionPasswordFile: the file holds an empty password"))?,
        );
    }
    // CENC (cenc, AES-128-CTR) encryption with the user's own key: the file holds `key=` and `kid=`
    // (32 hexadecimal digits each). A file that does not exist yet is created with a fresh random
    // key (mode 0600), so the user can keep and share it.
    if let Some(v) = str_p(p, "cencKeyFile") {
        let path = std::path::Path::new(v);
        let key =
            if path.exists() { cfa4_crypt::CencKey::read_file(path) } else { cfa4_crypt::CencKey::generate().and_then(|k| k.write_new_file(path).map(|()| k)) };
        settings.cenc = Some(key.map_err(|e| bad(cmd, format!("cencKeyFile: {e}")))?);
    }
    if let Some(v) = str_p(p, "mpeg2Chroma") {
        settings.mpeg2_422 = match v {
            "420" | "4:2:0" => false,
            "422" | "4:2:2" => true,
            _ => return Err(bad(cmd, "mpeg2Chroma: 420 | 422")),
        };
    }
    if let Some(v) = str_p(p, "dcpResolution") {
        let r = cfa4_export::DcpResolution::from_name(v).ok_or_else(|| bad(cmd, "dcpResolution: 2k | 4k"))?;
        settings.dcp_resolution = r.id().to_string();
    }
    if let Some(v) = str_p(p, "dcpAspect") {
        let a = cfa4_export::DcpAspect::from_name(v).ok_or_else(|| bad(cmd, "dcpAspect: flat | scope | full"))?;
        settings.dcp_aspect = a.id().to_string();
    }
    if let Some(v) = str_p(p, "dcpStereo") {
        let st = cfa4_export::DcpStereo::from_name(v).ok_or_else(|| bad(cmd, "dcpStereo: off | side-by-side | over-under"))?;
        settings.dcp_stereo = st.id().to_string();
    }
    if let Some(v) = str_p(p, "dcpContentKind") {
        let probe = ExportSettings { dcp_content_kind: v.to_string(), ..Default::default() };
        let kind = cfa4_export::dcp_content_kind(&probe).ok_or_else(|| bad(cmd, format!("dcpContentKind: {}", cfa4_export::DCP_CONTENT_KINDS.join(" | "))))?;
        settings.dcp_content_kind = kind.to_string();
    }
    if let Some(v) = str_p(p, "dcpImmersive") {
        let m = cfa4_export::DcpImmersive::from_name(v).ok_or_else(|| bad(cmd, "dcpImmersive: off | bed | file"))?;
        settings.dcp_immersive = m.id().to_string();
    }
    if let Some(v) = str_p(p, "dcpIabSource") {
        settings.dcp_iab_source = v.to_string();
    }
    if let Some(v) = str_p(p, "dcpIabFallback") {
        let f = cfa4_export::IabFallback::from_name(v).ok_or_else(|| bad(cmd, "dcpIabFallback: 5.1 | mix | none"))?;
        settings.dcp_iab_fallback = f.id().to_string();
    }
    if let Some(v) = str_p(p, "dcpLanguage") {
        let probe = ExportSettings { dcp_language: v.to_string(), ..Default::default() };
        let tag = cfa4_export::dcp_language(&probe).ok_or_else(|| bad(cmd, "dcpLanguage: an RFC 5646 tag such as en-US or hu-HU (empty = none)"))?;
        settings.dcp_language = tag.to_string();
    }
    if let Some(v) = bool_p(p, "dcpSubtitles") {
        settings.dcp_subtitles = v;
    }
    if let Some(v) = str_p(p, "dcpSubtitleLanguage") {
        let probe = ExportSettings { dcp_subtitle_language: v.to_string(), ..Default::default() };
        let tag = cfa4_export::dcp_subtitle_language(&probe)
            .ok_or_else(|| bad(cmd, "dcpSubtitleLanguage: an RFC 5646 tag such as en-US or hu-HU (empty = the package language)"))?;
        settings.dcp_subtitle_language = tag.to_string();
    }
    if let Some(v) = p.get("dcpExtraSubtitleLanguages") {
        let list: Option<Vec<String>> = v.as_array().and_then(|a| a.iter().map(|t| t.as_str().map(|t| t.trim().to_string())).collect());
        settings.dcp_extra_subtitle_languages =
            list.ok_or_else(|| bad(cmd, "dcpExtraSubtitleLanguages: a list of RFC 5646 tags such as [\"en-US\", \"de\"]"))?;
    }
    if let Some(v) = str_p(p, "dcpSubtitleFont") {
        settings.dcp_subtitle_font = v.trim().to_string();
    }
    if let Some(v) = str_p(p, "dcpClosedText") {
        let k = cfa4_export::DcpClosedText::from_name(v).ok_or_else(|| bad(cmd, "dcpClosedText: off | caption | subtitle"))?;
        settings.dcp_closed_text = k.id().to_string();
    }
    if let Some(v) = p.get("dcpVolindex") {
        settings.dcp_volindex = v.as_bool().ok_or_else(|| bad(cmd, "dcpVolindex: true | false"))?;
    }
    if let Some(v) = p.get("dcpSubtitleDepth") {
        // a number from -100 to 100 (percent of the picture width), or null for none
        settings.dcp_subtitle_depth = match v {
            serde_json::Value::Null => None,
            v => Some(v.as_f64().filter(|z| z.is_finite() && z.abs() <= 100.0).ok_or_else(|| bad(cmd, "dcpSubtitleDepth: a number from -100 to 100 or null"))?),
        };
    }
    if let Some(v) = str_p(p, "imfContentKind") {
        let probe = ExportSettings { imf_content_kind: v.to_string(), ..Default::default() };
        let kind = cfa4_export::imf_content_kind(&probe).ok_or_else(|| bad(cmd, format!("imfContentKind: {}", cfa4_export::IMF_CONTENT_KINDS.join(" | "))))?;
        settings.imf_content_kind = kind.to_string();
    }
    if let Some(v) = bool_p(p, "imfLossless") {
        settings.imf_lossless = v;
    }
    if let Some(v) = str_p(p, "imfTimedTextKind") {
        let kinds: Vec<&str> = cfa4_export::IMF_TIMED_TEXT_KINDS.iter().map(|k| k.0).collect();
        let k = kinds.iter().find(|k| k.eq_ignore_ascii_case(v.trim())).ok_or_else(|| bad(cmd, format!("imfTimedTextKind: {}", kinds.join(" | "))))?;
        settings.imf_timed_text_kind = (*k).to_string();
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "mpeg2Quantizer", cmd)? {
        settings.mpeg2_quantizer = match v {
            0 => None,
            1..=31 => Some(v as u8),
            _ => return Err(bad(cmd, "mpeg2Quantizer: 1 to 31 (0: the bitrate)")),
        };
    }
    if let Some(v) = str_p(p, "fieldOrder") {
        settings.field_order = serde_json::from_value(json!(v)).map_err(|_| bad(cmd, "fieldOrder: progressive | upperFirst | lowerFirst"))?;
    }
    if let Some(v) = crate::commands::checked_u32_p(p, "mpeg2BFrames", cmd)? {
        settings.mpeg2_b_frames = Some(u8::try_from(v).ok().filter(|b| *b <= 7).ok_or_else(|| bad(cmd, "mpeg2BFrames: 0 to 7"))?);
    }
    if let Some(v) = bool_p(p, "sdr") {
        settings.sdr = v;
    }
    if let Some(v) = bool_p(p, "alpha") {
        settings.alpha = v;
    }
    if let Some(v) = p.get("dpxBitDepth") {
        // a number, or the text of one (the Qt panel sends its choices as strings)
        let bits = v.as_u64().or_else(|| v.as_str().and_then(|t| t.parse().ok()));
        settings.dpx_bit_depth =
            bits.and_then(|b| u8::try_from(b).ok()).filter(|b| matches!(b, 10 | 12 | 16)).ok_or_else(|| bad(cmd, "dpxBitDepth: 10 | 12 | 16"))?;
    }
    if let Some(v) = str_p(p, "exrCompression") {
        settings.exr_compression = serde_json::from_value(json!(v)).map_err(|_| bad(cmd, "exrCompression: none | rle | zips | zip | piz"))?;
    }
    match (crate::commands::checked_u32_p(p, "width", cmd)?, crate::commands::checked_u32_p(p, "height", cmd)?) {
        (Some(w), Some(h)) => settings.frame_size = Some((w, h)),
        (None, None) => {}
        _ => return Err(bad(cmd, "provide both width and height")),
    }
    if let Some(v) = p.get("fps") {
        settings.frame_rate = Some(parse_rate(v).ok_or_else(|| bad(cmd, "fps: a number (29.97) or \"num/den\""))?);
    }
    if let Some(v) = str_p(p, "captionSidecar") {
        settings.caption_sidecar = (!v.is_empty() && v != "none").then(|| v.to_ascii_lowercase());
    }
    if let Some(v) = f64_p(p, "loudnessLufs") {
        settings.effects.loudness.enabled = true;
        settings.effects.loudness.target_lufs = v;
    }
    settings.validate().map_err(|e| bad(cmd, e.to_string()))?;
    Ok((preset, settings))
}

/// The sequence an export command targets (`sequence` param, else the active one).
pub fn sequence_param(s: &Session, p: &Value, cmd: &str) -> Result<ItemId> {
    match u64_p(p, "sequence") {
        Some(id) => {
            let id = ItemId(id);
            s.project.sequence(id).map(|_| id).ok_or_else(|| bad(cmd, "no such sequence"))
        }
        None => s.state.active_sequence.ok_or(EngineError::NoSequence),
    }
}

/// Export ▸ Range: `entire` | `inOut` | `workArea` | `custom` (`start…` / `end…` times).
/// None = the default (In/Out when set, else the whole sequence); bare `start…` / `end…` times
/// without a `range` mean `custom`. Returns the range and any advisories.
pub fn range_param(s: &Session, project: &Project, seq: ItemId, v: Option<&Value>, p: &Value, cmd: &str) -> Result<(Option<TimeRange>, Vec<&'static str>)> {
    range_with_warnings(s, project, seq, v, p, cmd)
}

/// A marked range of one sequence frame is valid, but easily left behind by accident.
/// Explicit custom/work-area/entire ranges must not inherit this warning.
pub fn single_frame_in_out(q: &cfa4_project::Sequence, range: TimeRange) -> bool {
    let rate = q.settings.frame_rate;
    (q.mark_in.is_some() || q.mark_out.is_some()) && range.duration > Tick::ZERO && rate.frame_at(range.start) == rate.frame_at(range.end() - Tick(1))
}

const SINGLE_FRAME_WARNING: &str = "In/Out range is 1 frame; pass range: entire for the whole sequence";

pub(crate) fn range_with_warnings(
    s: &Session,
    project: &Project,
    seq: ItemId,
    v: Option<&Value>,
    p: &Value,
    cmd: &str,
) -> Result<(Option<TimeRange>, Vec<&'static str>)> {
    let q = project.sequence(seq).ok_or(EngineError::NoSequence)?;
    q.check_bounds().map_err(|e| bad(cmd, e))?;
    let fd = q.settings.frame_rate.frame_duration();
    let whole = TimeRange::from_bounds(Tick::ZERO, q.duration().max(fd));
    let mode = match v {
        None | Some(Value::Null) if time_p(s, p, "start").is_some() || time_p(s, p, "end").is_some() => "custom".to_string(),
        None | Some(Value::Null) => {
            let range = cfa4_export::export_range(project, seq, &ExportSettings::default()).map_err(|e| bad(cmd, e.to_string()))?;
            let warnings = if single_frame_in_out(q, range) { vec![SINGLE_FRAME_WARNING] } else { Vec::new() };
            return Ok((None, warnings));
        }
        Some(Value::String(m)) => m.to_ascii_lowercase().replace(['-', '_', ' ', '/'], ""),
        Some(o @ Value::Object(_)) => return range_with_warnings(s, project, seq, o.get("mode").or(Some(&json!("custom"))), o, cmd),
        Some(other) => return Err(bad(cmd, format!("range: unexpected {other}"))),
    };
    let range = match mode.as_str() {
        "entire" | "entiresequence" | "sequence" | "all" => whole,
        "inout" | "sequenceinout" => cfa4_export::export_range(project, seq, &ExportSettings::default()).map_err(|e| bad(cmd, e.to_string()))?,
        "workarea" => q.work_area.ok_or_else(|| bad(cmd, "the sequence has no work area"))?,
        "custom" => {
            let a = time_p(s, p, "start").ok_or_else(|| bad(cmd, "custom range: need start (startTime / startSeconds / startFrame / startTimecode)"))?;
            let b = time_p(s, p, "end").ok_or_else(|| bad(cmd, "custom range: need end (endTime / endSeconds / endFrame / endTimecode)"))?;
            if b <= a {
                return Err(bad(cmd, "custom range: end must be after start"));
            }
            let duration = b.0.checked_sub(a.0).ok_or_else(|| bad(cmd, "custom range: duration overflows"))?;
            TimeRange::new(a, Tick(duration))
        }
        other => return Err(bad(cmd, format!("range `{other}`: entire | inOut | workArea | custom"))),
    };
    cfa4_export::validate_range(range).map_err(|e| bad(cmd, e.to_string()))?;
    let warnings = if matches!(mode.as_str(), "inout" | "sequenceinout") && single_frame_in_out(q, range) { vec![SINGLE_FRAME_WARNING] } else { Vec::new() };
    Ok((Some(range), warnings))
}

/// Where exports go when no path is given: next to the saved project, else ~/Movies, else the
/// home directory, else the temporary directory.
pub fn default_export_dir(s: &Session) -> PathBuf {
    // Settings ▸ Locations ▸ Export starts in ▸ Pinned folder (a missing folder falls through)
    let loc = &s.prefs.locations;
    if loc.export_mode == "pinned" && !loc.export.trim().is_empty() && Path::new(loc.export.trim()).is_dir() {
        return PathBuf::from(loc.export.trim());
    }
    if let Some(d) = s.path.as_deref().and_then(|p| Path::new(p).parent()).filter(|d| !d.as_os_str().is_empty()) {
        return d.to_path_buf();
    }
    if cfg!(target_arch = "wasm32") {
        // the web build's virtual file table: written files are offered as downloads
        return PathBuf::from("/exports");
    }
    if let Some(h) = crate::media_browser::std_home_dir() {
        let movies = Path::new(&h).join("Movies");
        return if movies.is_dir() { movies } else { PathBuf::from(h) };
    }
    crate::temp_dir()
}

/// Convert project-derived display text into exactly one safe output filename component.
pub fn file_safe(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_alphanumeric() || " -_().".contains(c) { c } else { '_' }).collect();
    let s = s.trim().to_string();
    if s.is_empty() || matches!(s.as_str(), "." | "..") { "Export".into() } else { s }
}

/// `path` with the settings' extension (added when missing; image sequences keep theirs).
fn with_extension(path: &str, settings: &ExportSettings) -> String {
    // a DCP or IMF package and an AS-02 bundle are folders
    // and so is a DVD-Video or Blu-ray disc
    let dvd = settings.format == Format::Mpeg2
        && matches!(cfa4_export::Mpeg2Container::of(settings), cfa4_export::Mpeg2Container::Dvd | cfa4_export::Mpeg2Container::Bdmv);
    if matches!(settings.format, Format::Dcp | Format::Imf) || settings.mxf_as02 || dvd {
        return path.to_string();
    }
    let ext = settings.extension();
    match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some(e)
            if e.eq_ignore_ascii_case(ext)
                || (settings.format == Format::TiffSequence && e.eq_ignore_ascii_case("tiff"))
                || (settings.format == Format::JpegSequence && e.eq_ignore_ascii_case("jpeg"))
                || (settings.format == Format::Aac && e.eq_ignore_ascii_case("aac"))
                || (settings.format == Format::Opus && e.eq_ignore_ascii_case("ogg")) =>
        {
            path.to_string()
        }
        Some(_) if settings.is_image_sequence() || matches!(settings.format, Format::Aiff) => format!("{}.{ext}", path.rsplit_once('.').map_or(path, |x| x.0)),
        // another MPEG-2 container's extension: the chosen container's replaces it
        Some(e) if settings.format == Format::Mpeg2 && cfa4_export::Mpeg2Container::from_name(e).is_some() => {
            format!("{}.{ext}", path.rsplit_once('.').map_or(path, |x| x.0))
        }
        _ => format!("{path}.{ext}"),
    }
}

/// `~/` expanded to the home directory.
pub fn expand_home(p: &str) -> String {
    match (p.strip_prefix("~/"), crate::media_browser::std_home_dir()) {
        (Some(rest), Some(h)) => format!("{h}/{rest}"),
        _ => p.to_string(),
    }
}

/// `x` names a folder: it ends in a separator or already exists as one.
fn is_folder(x: &str) -> bool {
    x.ends_with(['/', '\\']) || Path::new(x).is_dir()
}

/// Output path for `seq`: the `path` param (a file, or a directory ending in `/` or existing), else
/// `<default dir>/<sequence name>.<ext>`; `suffix` distinguishes several items.
pub(crate) fn output_path(s: &Session, p: &Value, seq: ItemId, settings: &ExportSettings, suffix: Option<usize>) -> String {
    let name = s.project.item(seq).map(|i| i.name.clone()).unwrap_or_else(|| "Sequence".into());
    let base = match str_p(p, "path").map(expand_home) {
        Some(x) if is_folder(&x) => Path::new(&x).join(file_safe(&name)).to_string_lossy().to_string(),
        Some(x) => x,
        None => default_export_dir(s).join(file_safe(&name)).to_string_lossy().to_string(),
    };
    let path = with_extension(&base, settings);
    match suffix {
        Some(n) if n > 0 && (matches!(settings.format, Format::Dcp | Format::Imf) || settings.mxf_as02) => format!("{path}_{}", n + 1),
        Some(n) if n > 0 => match path.rsplit_once('.') {
            Some((a, e)) => format!("{a}_{}.{e}", n + 1),
            None => format!("{path}_{}", n + 1),
        },
        _ => path,
    }
}

/// Write the caption sidecar (`settings.caption_sidecar`) next to `path` for `range` of `seq`.
fn write_sidecar(s: &Session, project: &Project, seq: ItemId, settings: &ExportSettings) -> Result<Option<String>> {
    let Some(kind) = settings.caption_sidecar.as_deref() else { return Ok(None) };
    let q = project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let Some(track) = q.caption_tracks.first() else { return Ok(None) };
    let format = cfa4_captions::Format::from_name(kind).ok_or_else(|| bad("export", format!("caption sidecar `{kind}`: srt | vtt")))?;
    let range = cfa4_export::export_range(project, seq, settings).map_err(|e| EngineError::Other(e.to_string()))?;
    let mut doc = cfa4_captions::document_from_track(track, range.start);
    doc.cues.retain_mut(|cue| {
        cue.end = cue.end.min(range.duration);
        cue.start < cue.end
    });
    let bytes = cfa4_captions::write(&doc, format, cfa4_captions::WriteOptions { drop_frame: q.settings.drop_frame, rate: Some(q.settings.frame_rate) });
    let ext = if format == cfa4_captions::Format::WebVtt { "vtt" } else { kind };
    let path = format!("{}.{ext}", settings.path.rsplit_once('.').map_or(settings.path.as_str(), |x| x.0));
    s.services.write_file(&path, &bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    Ok(Some(path))
}

/// Run an export of `seq` in `project` as a background job (or now, with `wait`); returns the job id.
pub fn spawn_export(s: &mut Session, project: Arc<Project>, seq: ItemId, mut settings: ExportSettings, label: String, wait: bool) -> Result<u64> {
    let format = settings.format;
    if !cfa4_export::available(format) {
        return Err(EngineError::Other(format!("{} export is not available (no encoder registered)", format.label())));
    }
    if s.services.export_in_memory() {
        let services = s.services.clone();
        settings.sink = Some(cfa4_export::OutputSink(Arc::new(move |path: &str, data: Vec<u8>| services.write_file(path, &data))));
    }
    if let Some(dir) = Path::new(&settings.path).parent().filter(|d| !d.as_os_str().is_empty() && !s.services.export_in_memory()) {
        let _ = std::fs::create_dir_all(dir);
    }
    write_sidecar(s, &project, seq, &settings)?;
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let job = crate::Job { id, label, progress: Default::default(), result: Default::default() };
    // Export always renders full-resolution media, whatever the proxy toggle says.
    let provider = s.media.full_res_provider(project.clone(), s.services.clone()).recording();
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let offline = s.export_offline.entry(id).or_default().clone();
    if cfa4_export::stepped(format) {
        s.export_pausable.insert(id);
    }
    if cfg!(target_arch = "wasm32") && !wait && cfa4_export::stepped(format) {
        // No threads: the host advances the export between UI frames (`Session::pump_jobs`).
        let mut exporter = cfa4_export::Exporter::new(project, seq, &settings, &prog).map_err(|e| EngineError::Other(e.to_string()))?;
        exporter.set_batch(1);
        s.jobs.push(job);
        s.stepped.push(crate::SteppedJob { job: id, exporter, provider, progress: prog, result: res });
        return Ok(id);
    }
    // KDN-15 (c), D-18: the user's command for the finished file (off unless the GUI turned it on)
    let post = crate::post_export::command_for(s).map(|c| (c, s.project.item(seq).map(|i| i.name.clone()).unwrap_or_default(), settings.path.clone()));
    let run = move || {
        let r = cfa4_export::export(&project, seq, &settings, &provider, &prog).map_err(|e| e.to_string());
        if r.is_ok()
            && let Some((c, name, out)) = &post
        {
            crate::post_export::run_logged(c, out, name);
        }
        *offline.lock().unwrap_or_else(|x| x.into_inner()) = provider.offline_used();
        if let Err(e) = &r {
            *prog.error.lock().unwrap_or_else(|x| x.into_inner()) = Some(e.clone());
            prog.finished.store(true, Ordering::Relaxed);
        }
        *res.lock().unwrap_or_else(|x| x.into_inner()) = Some(r);
    };
    let run = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), run);
    s.jobs.push(job);
    if wait || cfg!(target_arch = "wasm32") {
        run();
    } else {
        std::thread::Builder::new().name("cfa4-export".into()).spawn(run).map_err(|e| EngineError::Other(e.to_string()))?;
    }
    Ok(id)
}

/// Last-resort guard for a background job body (export, previews, proxies, …): a panic marks the
/// job failed with an error instead of killing its thread and leaving the job "running" forever.
/// The panic hook has already logged where it happened.
pub(crate) fn guard_job(
    progress: Arc<cfa4_export::Progress>,
    result: Arc<std::sync::Mutex<Option<std::result::Result<cfa4_export::Report, String>>>>,
    run: impl FnOnce() + Send + 'static,
) -> impl FnOnce() + Send + 'static {
    move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err() {
            let msg = "internal error (see the crash log); the job was stopped".to_string();
            *progress.error.lock().unwrap_or_else(|x| x.into_inner()) = Some(msg.clone());
            progress.finished.store(true, Ordering::Relaxed);
            *result.lock().unwrap_or_else(|x| x.into_inner()) = Some(Err(msg));
        }
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

/// For an image sequence, the first and last numbered stills it writes: it never writes
/// `settings.path` itself. They are counted the way `export.resolve` counts `frames` (#4009).
fn sequence_files(project: &Project, seq: ItemId, settings: &ExportSettings) -> Option<(String, String)> {
    if !settings.is_image_sequence() {
        return None;
    }
    let q = project.sequence(seq)?;
    let range = cfa4_export::export_range(project, seq, settings).ok()?;
    let r = settings.resolve(q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
    let (f0, f1) = cfa4_export::frame_span(r.rate, range);
    let count = u64::try_from(f1.saturating_sub(f0)).ok().filter(|n| *n > 0)?;
    Some((cfa4_export::image_sequence_path(&settings.path, 0, count), cfa4_export::image_sequence_path(&settings.path, count - 1, count)))
}

/// An export's `path` in a command result: the file written, for an image sequence its first
/// still, with `lastPath` beside it and `basePath`, the name the stills are numbered from (what
/// cleaning up after a cancelled export goes by).
fn output_json(out: &mut Value, path: &str, files: Option<(String, String)>) {
    match files {
        Some((first, last)) => {
            out["path"] = json!(first);
            out["lastPath"] = json!(last);
            out["basePath"] = json!(path);
        }
        None => out["path"] = json!(path),
    }
}

/// `file.exportMedia`: export the active (or `sequence`) sequence now.
pub fn export_media(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "file.exportMedia";
    let seq = sequence_param(s, p, cmd)?;
    let (preset, mut settings) = settings_from_params(s, p, cmd)?;
    if str_p(p, "path").is_none() {
        return Err(bad(cmd, "need `path`"));
    }
    let project = s.project.clone();
    let (range, warnings) = range_with_warnings(s, &project, seq, p.get("range"), p, cmd)?;
    settings.range = range;
    settings.path = output_path(s, p, seq, &settings, None);
    let wait = bool_p(p, "wait").unwrap_or(false);
    let path = settings.path.clone();
    let files = sequence_files(&project, seq, &settings);
    let id = spawn_export(s, project, seq, settings, format!("Export {}", file_name(&path)), wait)?;
    let mut out = json!({"job": id, "warnings": warnings});
    output_json(&mut out, &path, files);
    if let Some(pr) = preset {
        out["preset"] = json!(pr.name);
    }
    if !wait {
        // where the job can be followed (#1544: it is not in `export.queue.list`, which only lists
        // the Export Queue, so agents looked there and found nothing)
        out["poll"] = json!("jobs.list");
        out["cancel"] = json!("jobs.cancel");
    }
    if wait && let Some(j) = s.jobs.iter().find(|j| j.id == id) {
        let v = j.to_json();
        if let Some(e) = v["result"]["error"].as_str() {
            return Err(EngineError::Other(format!("export failed: {e}")));
        }
        out["result"] = v["result"].clone();
        out["offlineMedia"] = offline_media_json(s, id);
        crate::post_export::report(s);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// queue
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QueueStatus {
    Ready,
    Encoding,
    Done,
    Failed,
    Cancelled,
}

/// One queued export.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: u64,
    pub sequence: ItemId,
    pub sequence_name: String,
    /// Preset the settings came from ("" = custom).
    pub preset: String,
    pub settings: ExportSettings,
    pub status: QueueStatus,
    /// The background job while encoding / after it ran.
    pub job: Option<u64>,
    pub error: Option<String>,
    /// Media QC of the output, kept apart from `status` (the render state).
    #[serde(skip)]
    pub qc: crate::qc::ItemQc,
    /// DCP validation of the package (DCP-13), kept apart from `status` as well.
    #[serde(skip)]
    pub dcp: crate::dcp_export::ItemDcp,
    /// The project as it was when the item was queued.
    #[serde(skip)]
    pub project: Arc<Project>,
    /// Its task in the CFA4 task queue ([`crate::task_host`]) while it waits or encodes.
    #[serde(skip)]
    pub task: Option<String>,
    /// Why it has not started yet (the task queue's wait reasons), empty otherwise.
    #[serde(skip)]
    pub waiting_for: Vec<String>,
    /// `import: true` on `export.queue.add` (KDN-47): put the finished file into the Project panel.
    #[serde(skip)]
    pub import_when_done: bool,
    /// The project items the finished file became (empty until then, or when it was not imported).
    #[serde(skip)]
    pub imported: Vec<u64>,
    /// The production shot the output belongs to (`shotRef`, set by `export.batchShots` from the
    /// marker; PS-2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot_ref: Option<String>,
    /// `dcpEngine: "dcpomatic"` (plan CFA4-DCPOMATIC-001 phase 4): DCP-o-matic makes the DCP from
    /// an intermediate master of the sequence ([`crate::dcpomatic_export`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dcpomatic: Option<crate::dcpomatic_export::QueueDcpomatic>,
}

/// The export queue (session state).
#[derive(Default)]
pub struct ExportQueue {
    pub items: Vec<QueueItem>,
    /// Started: ready items are encoded one after another.
    pub running: bool,
    next_id: u64,
    /// Quick Export's preset (the last one used).
    pub quick_preset: Option<String>,
    /// A scheduled start (`export.queue.start` with `at`): its trigger task in the task queue,
    /// which reserves nothing; the queue starts when the task does (ACS-5).
    pub start_task: Option<String>,
}

/// What a scheduled queue start does when its time passed while CFA4 could not start it.
fn missed_p(p: &Value) -> Result<cfa4_tasks::MissedStart> {
    use cfa4_tasks::MissedStart;
    match str_p(p, "ifMissed").unwrap_or("askUser") {
        "askUser" => Ok(MissedStart::AskUser),
        "runLate" => Ok(MissedStart::RunLate),
        "nextSlot" => Ok(MissedStart::NextSlot),
        other => Err(bad("export.queue.start", format!("unknown `ifMissed` `{other}` (askUser, runLate, nextSlot)"))),
    }
}

/// Start the queue when its scheduled start task starts; forget one that was cancelled.
fn check_scheduled_start(s: &mut Session) {
    let Some(id) = s.export_queue.start_task.clone() else { return };
    s.tasks.tick();
    match s.tasks.state(&id) {
        Some(State::Running) => {
            s.tasks.end(&id, Outcome::Succeeded);
            s.export_queue.start_task = None;
            if s.export_queue.items.iter().any(|i| i.status == QueueStatus::Ready) {
                s.export_queue.running = true;
                s.events.push(Event::Toast { message: "Scheduled export queue started".into(), error: false });
            }
        }
        Some(State::Scheduled | State::Paused | State::Queued | State::Waiting) => {}
        _ => s.export_queue.start_task = None,
    }
}

fn scheduled_start_json(s: &Session) -> Value {
    let Some(id) = s.export_queue.start_task.as_deref() else { return Value::Null };
    let t = s.tasks.task(id);
    json!({
        "task": id,
        "at": t.as_ref().and_then(|t| t.start.at()),
        "state": t.as_ref().map(|t| t.state),
        "needsDecision": s.tasks.needs_decision(id),
    })
}

impl ExportQueue {
    /// An item read back from disk; later additions number after it.
    pub(crate) fn restore(&mut self, item: QueueItem) {
        self.next_id = self.next_id.max(item.id);
        self.items.push(item);
    }

    pub fn is_active(&self) -> bool {
        self.items.iter().any(|i| i.status == QueueStatus::Encoding) || (self.running && self.items.iter().any(|i| i.status == QueueStatus::Ready))
    }
}

/// A `jobs.list` entry: [`crate::Job::to_json`], plus `offlineMedia` for an export job, so callers
/// that poll an export (the bridge, MCP long exports) can report it like `file.exportMedia` does.
pub(crate) fn job_json(s: &Session, j: &crate::Job) -> Value {
    let mut v = j.to_json();
    if s.export_offline.contains_key(&j.id) {
        v["offlineMedia"] = offline_media_json(s, j.id);
    }
    // the Qt6 job rows: `pausable` is told for every job (`false` = written in one piece, the client
    // shows a disabled Pause with the reason, N-4), `paused` is its state (`render.pause`)
    v["pausable"] = json!(s.export_pausable.contains(&j.id));
    if s.export_pausable.contains(&j.id) {
        v["paused"] = json!(crate::render_job::state_of(j) == cfa4_tasks::RenderState::Paused);
    }
    v
}

/// The offline items export job `job` drew the slate for, as JSON (`[]` while it runs or when none).
fn offline_media_json(s: &Session, job: u64) -> Value {
    let list = s.export_offline.get(&job).map(|o| o.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default();
    serde_json::to_value(list).unwrap_or_else(|_| json!([]))
}

fn item_json(s: &Session, it: &QueueItem) -> Value {
    let job = it.job.and_then(|id| s.jobs.iter().find(|j| j.id == id));
    let (progress, status_text) = match job {
        Some(j) => (j.progress.fraction() as f64, j.progress.status.lock().unwrap_or_else(|e| e.into_inner()).clone()),
        None => (if it.status == QueueStatus::Done { 1.0 } else { 0.0 }, String::new()),
    };
    json!({
        "id": it.id,
        "sequence": it.sequence.0,
        "sequenceName": it.sequence_name,
        "preset": it.preset,
        "format": it.settings.format.id(),
        "path": it.settings.path,
        "range": it.settings.range,
        "status": it.status,
        "progress": progress,
        "etaSeconds": job.filter(|_| it.status == QueueStatus::Encoding).and_then(|j| j.progress.eta()).map(|d| d.as_secs_f64()),
        "statusText": status_text,
        "waitingFor": it.waiting_for,
        "job": it.job,
        "error": it.error,
        "offlineMedia": it.job.map_or_else(|| json!([]), |j| offline_media_json(s, j)),
        // the finished export's report, as `file.exportMedia` and `jobs.list` give it: the encoder
        // that ran and its warnings (`null` until it is done, and when it failed)
        "result": it.job.and_then(|id| s.jobs.iter().find(|j| j.id == id)).and_then(|j| j.result.lock().unwrap_or_else(|e| e.into_inner()).clone()).and_then(std::result::Result::ok),
        "qc": crate::qc::item_json(&it.qc),
        "dcpValidation": crate::dcp_export::item_json(&it.dcp),
        "paused": job.is_some_and(|j| j.progress.pause.load(Ordering::Relaxed)) && it.status == QueueStatus::Encoding,
        "import": it.import_when_done,
        "imported": it.imported,
        "dcpEngine": if it.dcpomatic.is_some() { "dcpomatic" } else if it.settings.format == Format::Dcp { "cfa4" } else { "" },
        "dcpomatic": it.dcpomatic,
        "shotRef": it.shot_ref,
    })
}

/// KDN-47: import the finished output of queue item `id` into the project (`file.import`). Only a
/// single file is imported: a folder (image sequence, DCP, IMF) or a file that is not there is
/// left alone and said so in a toast. A failed import never changes the item's render state.
fn import_output(s: &mut Session, id: u64) {
    let Some(it) = s.export_queue.items.iter().find(|i| i.id == id) else { return };
    let path = it.settings.path.clone();
    let name = file_name(&path);
    let is_file = std::fs::metadata(&path).is_ok_and(|m| m.is_file());
    if !is_file {
        s.events.push(Event::Toast { message: format!("{name} was not added to the project: it is not a single file"), error: false });
        return;
    }
    let imported = match s.execute("file.import", json!({"paths": [path]})) {
        Ok(v) => v.get("items").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>()).unwrap_or_default(),
        Err(e) => {
            s.events.push(Event::Toast { message: format!("{name} was not added to the project: {e}"), error: true });
            return;
        }
    };
    if let Some(it) = s.export_queue.items.iter_mut().find(|i| i.id == id) {
        it.imported = imported;
    }
}

/// Advance the queue: settle finished encodes, start the next ready item. `wait` encodes all of
/// them now (blocking).
pub fn pump_queue(s: &mut Session, wait: bool) {
    advance_queue(s, wait);
    crate::export_queue_store::save(s);
}

fn advance_queue(s: &mut Session, wait: bool) {
    check_scheduled_start(s);
    loop {
        // settle
        let mut finished_any = false;
        let mut checked = Vec::new();
        let mut dcp_checked = Vec::new();
        let mut to_import = Vec::new();
        for i in 0..s.export_queue.items.len() {
            let it = &s.export_queue.items[i];
            if it.status != QueueStatus::Encoding {
                continue;
            }
            let Some(j) = it.job.and_then(|id| s.jobs.iter().find(|j| j.id == id)) else { continue };
            let res = j.result.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let Some(r) = res else { continue };
            let it = &mut s.export_queue.items[i];
            let outcome = match r {
                Ok(_) => {
                    it.status = QueueStatus::Done;
                    if it.import_when_done {
                        to_import.push(it.id);
                    }
                    if it.qc.profile.is_some() {
                        checked.push(it.id);
                    }
                    if it.dcp.profile.is_some() {
                        dcp_checked.push(it.id);
                    }
                    Outcome::Succeeded
                }
                Err(e) if e == "cancelled" => {
                    it.status = QueueStatus::Cancelled;
                    Outcome::Cancelled
                }
                Err(e) => {
                    it.status = QueueStatus::Failed;
                    it.error = Some(e);
                    Outcome::Failed
                }
            };
            if let Some(task) = it.task.take() {
                match (outcome, &it.error) {
                    (Outcome::Failed, Some(e)) => s.tasks.fail(&task, e),
                    _ => s.tasks.end(&task, outcome),
                }
            }
            finished_any = true;
        }
        if !s.export_queue.running {
            release_waiting(s);
        }
        // KDN-47: finished files that were asked for go into the Project panel
        for id in to_import {
            import_output(s, id);
        }
        // automatic QC of finished outputs (`export.queue.add` with `qc`)
        for id in checked {
            crate::qc::after_export(s, id, wait);
        }
        // KDN-15 (c): the toasts of post-export commands that finished
        crate::post_export::report(s);
        // postflight of finished DCP packages (`dcpValidate`, DCP-13)
        for id in dcp_checked {
            crate::dcp_export::after_export(s, id, wait);
        }
        if s.export_queue.items.iter().any(|i| i.status == QueueStatus::Encoding) || !s.export_queue.running {
            return;
        }
        let Some(i) = s.export_queue.items.iter().position(|i| i.status == QueueStatus::Ready) else {
            s.export_queue.running = false;
            if finished_any || !wait {
                let failed = s.export_queue.items.iter().filter(|i| i.status == QueueStatus::Failed).count();
                let message = if failed > 0 { format!("Export queue finished ({failed} failed)") } else { "Export queue finished".into() };
                s.events.push(Event::Toast { message, error: failed > 0 });
            }
            return;
        };
        let it = s.export_queue.items[i].clone();
        // ACS-6: the item starts when the task queue gives it its resources. A blocking export
        // (`wait`: CLI, scripts) was asked for now and runs at once.
        let task = if wait {
            None
        } else {
            let id = it.task.clone().unwrap_or_else(|| s.tasks.new_id("export"));
            // only the head of the user's order asks; one that lost its place stops asking
            s.tasks.withdraw("export-", Some(&id));
            s.export_queue.items[i].task = Some(id.clone());
            s.tasks.set_label(&id, &format!("Export: {}", it.sequence_name));
            match s.tasks.admit(&id, |h| export_request(h, &it)) {
                Admission::Start => Some(id),
                Admission::Wait(reasons) => {
                    s.export_queue.items[i].waiting_for = reasons;
                    return;
                }
                Admission::Refused(reason) => {
                    let x = &mut s.export_queue.items[i];
                    x.task = None;
                    x.status = QueueStatus::Failed;
                    x.error = Some(format!("no resources for the export: {reason}"));
                    continue;
                }
            }
        };
        s.export_queue.items[i].waiting_for.clear();
        let label = format!("Queue: {} → {}", it.sequence_name, file_name(&it.settings.path));
        let spawned = match it.dcpomatic.clone() {
            Some(o) => crate::dcpomatic_export::spawn(s, it.project.clone(), it.sequence, it.settings.clone(), o, label, wait),
            None => spawn_export(s, it.project.clone(), it.sequence, it.settings.clone(), label, wait),
        };
        match spawned {
            Ok(job) => {
                let x = &mut s.export_queue.items[i];
                x.status = QueueStatus::Encoding;
                x.job = Some(job);
                x.error = None;
                crate::export_queue_store::save(s);
            }
            Err(e) => {
                let x = &mut s.export_queue.items[i];
                x.status = QueueStatus::Failed;
                x.error = Some(e.to_string());
                x.task = None;
                if let Some(task) = task {
                    s.tasks.fail(&task, &e.to_string());
                }
            }
        }
        if !wait {
            return;
        }
    }
}

/// What an export asks of the machine: a few frames of the output size at full precision plus the
/// encoder's working set, and up to four CPUs (clamped to the budget by [`crate::task_host`]).
fn export_request(h: &mut TaskHost, it: &QueueItem) -> Request {
    let (w, hgt) = it.settings.frame_size.or_else(|| it.project.sequence(it.sequence).map(|q| (q.settings.width, q.settings.height))).unwrap_or((1920, 1080));
    let frame = u64::from(w).saturating_mul(u64::from(hgt)).saturating_mul(16);
    h.fit(Class::FinalRender, frame.saturating_mul(8).saturating_add(256 << 20), 4000)
}

/// The queue stopped: items that have not started give their task up (they ask again on start).
fn release_waiting(s: &mut Session) {
    for it in s.export_queue.items.iter_mut().filter(|i| i.status != QueueStatus::Encoding) {
        it.waiting_for.clear();
        if let Some(task) = it.task.take() {
            s.tasks.end(&task, Outcome::Cancelled);
        }
    }
}

fn queue_item_p(s: &Session, p: &Value, cmd: &str) -> Result<usize> {
    let id = u64_p(p, "id").ok_or_else(|| bad(cmd, "need `id` (see export.queue.list)"))?;
    s.export_queue.items.iter().position(|i| i.id == id).ok_or_else(|| bad(cmd, format!("no queued export {id}")))
}

pub(crate) fn queue_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.queue.add";
    let (preset, settings) = settings_from_params(s, p, cmd)?;
    let seqs: Vec<ItemId> = match p.get("sequences").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_u64).map(ItemId).collect(),
        None => vec![sequence_param(s, p, cmd)?],
    };
    if seqs.is_empty() {
        return Err(bad(cmd, "no sequences"));
    }
    for q in &seqs {
        if s.project.sequence(*q).is_none() {
            return Err(bad(cmd, format!("{} is not a sequence", q.0)));
        }
    }
    let ranges: Vec<Option<&Value>> = match p.get("ranges").and_then(Value::as_array) {
        Some(a) if !a.is_empty() => a.iter().map(Some).collect(),
        _ => vec![p.get("range")],
    };
    // `qc`: check each output with this QC profile when it finishes (`true`: the default profile)
    let qc_profile = match p.get("qc") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => None,
        Some(Value::Bool(true)) => Some("delivery-web".to_string()),
        Some(Value::String(id)) => {
            cfa4_qc::QcProfile::builtin(id).map_err(|e| bad(cmd, format!("`qc`: {e}")))?;
            Some(id.clone())
        }
        Some(_) => return Err(bad(cmd, "`qc` must be a QC profile id or a boolean")),
    };
    let project = s.project.clone();
    let many = seqs.len() * ranges.len() > 1;
    let mut ids = Vec::new();
    let mut n = 0usize;
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for &seq in &seqs {
        for r in &ranges {
            let mut st = settings.clone();
            let times = match r {
                Some(v) if v.is_object() => *v,
                _ => p,
            };
            let (range, range_warnings) = range_param(s, &project, seq, *r, times, cmd)?;
            st.range = range;
            warnings.extend(range_warnings);
            // several ranges of one sequence get numbered names; several sequences their own names
            let suffix = if many && (ranges.len() > 1 || str_p(p, "path").is_some_and(|x| !is_folder(&expand_home(x)))) { Some(n) } else { None };
            st.path = output_path(s, p, seq, &st, suffix);
            n += 1;
            items.push((seq, st));
        }
    }
    // DCP-o-matic (plan CFA4-DCPOMATIC-001 phase 4): checked before anything is queued
    let dcpomatic = crate::dcpomatic_export::param(cmd, p, &settings)?;
    if dcpomatic.is_some() {
        cfa4_dcpomatic::Dcpomatic::locate().and_then(|d| d.version()).map_err(|e| bad(cmd, format!("DCP-o-matic: {e}")))?;
        if p.get("dcpValidate").is_some_and(|v| !v.is_null() && v != &Value::Bool(false)) {
            return Err(bad(cmd, "dcpValidate: the DCP-validation postflight is for CFA4's own DCP export"));
        }
        for (seq, st) in &items {
            if let Some(o) = &dcpomatic {
                crate::dcpomatic_export::check(cmd, s, &project, *seq, st, o)?;
            }
        }
    }
    // DCP preflight (DCP-13): a blocking finding refuses the whole add before anything is queued
    let dcp_profile = crate::dcp_export::profile_param(p, settings.format, cmd)?;
    let import_when_done = match p.get("import") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, "`import` must be a boolean"))?,
    };
    let shot_ref = crate::shots::shot_ref_param(p, cmd)?.flatten();
    let mut dcp_preflight = Vec::new();
    for (seq, st) in &items {
        if st.format == Format::Dcp && dcpomatic.is_none() {
            let findings = crate::dcp_export::preflight(s, *seq, st);
            if let Some(why) = crate::dcp_export::blocking(&findings) {
                return Err(bad(cmd, format!("DCP preflight: {why}")));
            }
            dcp_preflight.push(json!({"path": st.path, "verdict": crate::dcp_export::verdict_word(&findings), "findings": findings}));
        }
    }
    for (seq, st) in items {
        s.export_queue.next_id += 1;
        let id = s.export_queue.next_id;
        let name = s.project.item(seq).map(|i| i.name.clone()).unwrap_or_default();
        s.export_queue.items.push(QueueItem {
            id,
            sequence: seq,
            sequence_name: name,
            preset: preset.as_ref().map(|x| x.name.clone()).unwrap_or_default(),
            settings: st,
            status: QueueStatus::Ready,
            job: None,
            error: None,
            qc: crate::qc::ItemQc { profile: qc_profile.clone(), ..Default::default() },
            dcp: crate::dcp_export::ItemDcp { profile: dcp_profile.clone(), ..Default::default() },
            project: project.clone(),
            task: None,
            waiting_for: Vec::new(),
            shot_ref: shot_ref.clone(),
            import_when_done,
            imported: Vec::new(),
            dcpomatic: dcpomatic.clone(),
        });
        ids.push(id);
    }
    if bool_p(p, "start").unwrap_or(false) {
        s.export_queue.running = true;
        pump_queue(s, bool_p(p, "wait").unwrap_or(false));
    }
    Ok(json!({"added": ids, "items": queue_list_json(s), "warnings": warnings, "dcpPreflight": dcp_preflight}))
}

fn queue_list_json(s: &Session) -> Value {
    Value::Array(s.export_queue.items.iter().map(|i| item_json(s, i)).collect())
}

fn queue_list(s: &mut Session, _: &Value) -> Result<Value> {
    pump_queue(s, false);
    Ok(json!({"running": s.export_queue.running, "scheduledStart": scheduled_start_json(s), "items": queue_list_json(s)}))
}

fn drop_scheduled_start(s: &mut Session) {
    if let Some(id) = s.export_queue.start_task.take() {
        s.tasks.end(&id, Outcome::Cancelled);
    }
}

fn queue_start(s: &mut Session, p: &Value) -> Result<Value> {
    if !s.export_queue.items.iter().any(|i| matches!(i.status, QueueStatus::Ready | QueueStatus::Encoding)) {
        return Err(bad("export.queue.start", "nothing to export: the queue has no ready items"));
    }
    if let Some(at) = p.get("at").filter(|v| !v.is_null()) {
        // ACS-5: start at a time (UTC milliseconds), e.g. overnight
        let at = at.as_u64().ok_or_else(|| bad("export.queue.start", "`at` is a time in UTC milliseconds"))?;
        let zone = str_p(p, "timeZone").map(str::to_owned);
        let missed = missed_p(p)?;
        drop_scheduled_start(s);
        let id = s.tasks.new_id("queue-start");
        s.tasks.schedule(&id, at, zone, missed).map_err(|e| bad("export.queue.start", e))?;
        s.tasks.set_label(&id, "Start the export queue");
        s.export_queue.start_task = Some(id);
        pump_queue(s, false);
        return Ok(json!({"running": s.export_queue.running, "scheduledStart": scheduled_start_json(s), "items": queue_list_json(s)}));
    }
    drop_scheduled_start(s);
    s.export_queue.running = true;
    pump_queue(s, bool_p(p, "wait").unwrap_or(false));
    Ok(json!({"running": s.export_queue.running, "items": queue_list_json(s)}))
}

fn queue_stop(s: &mut Session, _: &Value) -> Result<Value> {
    // the encode in progress finishes; nothing new starts, and a scheduled start is dropped
    s.export_queue.running = false;
    drop_scheduled_start(s);
    Ok(json!({"running": false, "items": queue_list_json(s)}))
}

fn cancel_item(s: &mut Session, i: usize) {
    let it = &mut s.export_queue.items[i];
    match it.status {
        QueueStatus::Encoding => {
            if let Some(j) = it.job.and_then(|id| s.jobs.iter().find(|j| j.id == id)) {
                j.progress.cancel.store(true, Ordering::Relaxed);
            }
            // settled to Cancelled by `pump_queue` when the job stops
        }
        QueueStatus::Ready => {
            it.status = QueueStatus::Cancelled;
            it.waiting_for.clear();
            if let Some(task) = it.task.take() {
                s.tasks.end(&task, Outcome::Cancelled);
            }
        }
        _ => {}
    }
}

fn queue_cancel(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("id").is_some() {
        let i = queue_item_p(s, p, "export.queue.cancel")?;
        cancel_item(s, i);
    } else {
        s.export_queue.running = false;
        for i in 0..s.export_queue.items.len() {
            cancel_item(s, i);
        }
    }
    // wait for a cancelled encode to stop (there is no encode thread, clock or sleep on wasm32)
    if bool_p(p, "wait").unwrap_or(false) && !cfg!(target_arch = "wasm32") {
        let t0 = web_time::Instant::now();
        while s.export_queue.items.iter().any(|i| i.status == QueueStatus::Encoding) && t0.elapsed() < std::time::Duration::from_secs(60) {
            let running = s.export_queue.running;
            s.export_queue.running = false;
            pump_queue(s, false);
            s.export_queue.running = running;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    Ok(json!({"items": queue_list_json(s)}))
}

/// Pause or resume the encoding items (KDN-61): the one named by `id`, or every encoding one.
fn set_paused(s: &mut Session, p: &Value, paused: bool) -> Result<Value> {
    let cmd = if paused { "export.queue.pause" } else { "export.queue.resume" };
    let only = if p.get("id").is_some() { Some(queue_item_p(s, p, cmd)?) } else { None };
    let mut changed = Vec::new();
    for (i, it) in s.export_queue.items.iter().enumerate() {
        if only.is_some_and(|o| o != i) || it.status != QueueStatus::Encoding {
            continue;
        }
        if paused && !cfa4_export::stepped(it.settings.format) {
            if only.is_some() {
                return Err(bad(cmd, format!("{} export cannot be paused (it is not written batch by batch)", it.settings.format.label())));
            }
            continue;
        }
        if let Some(j) = it.job.and_then(|id| s.jobs.iter().find(|j| j.id == id)) {
            j.progress.pause.store(paused, Ordering::Relaxed);
            changed.push(it.id);
        }
    }
    if only.is_some() && changed.is_empty() && paused {
        return Err(bad(cmd, "only an export that is encoding can be paused"));
    }
    Ok(json!({"changed": changed, "items": queue_list_json(s)}))
}

fn queue_pause(s: &mut Session, p: &Value) -> Result<Value> {
    set_paused(s, p, true)
}

fn queue_resume(s: &mut Session, p: &Value) -> Result<Value> {
    set_paused(s, p, false)
}

fn queue_retry(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.queue.retry";
    let i = queue_item_p(s, p, cmd)?;
    let it = &mut s.export_queue.items[i];
    if matches!(it.status, QueueStatus::Encoding | QueueStatus::Ready) {
        return Err(bad(cmd, "only finished, failed or cancelled exports can be retried"));
    }
    it.status = QueueStatus::Ready;
    it.error = None;
    it.job = None;
    let id = it.id;
    crate::qc::reset_for_retry(s, id);
    crate::dcp_export::reset_for_retry(s, id);
    if bool_p(p, "start").unwrap_or(false) {
        s.export_queue.running = true;
        pump_queue(s, bool_p(p, "wait").unwrap_or(false));
    }
    Ok(json!({"items": queue_list_json(s)}))
}

fn queue_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.queue.remove";
    let i = queue_item_p(s, p, cmd)?;
    if s.export_queue.items[i].status == QueueStatus::Encoding {
        return Err(bad(cmd, "cancel the export before removing it"));
    }
    if let Some(task) = s.export_queue.items.remove(i).task {
        s.tasks.end(&task, Outcome::Cancelled);
    }
    Ok(json!({"items": queue_list_json(s)}))
}

fn queue_move(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.queue.move";
    let i = queue_item_p(s, p, cmd)?;
    let n = s.export_queue.items.len() as i64;
    let to = match (p.get("to").and_then(Value::as_i64), p.get("by").and_then(Value::as_i64)) {
        (Some(t), _) => t,
        (None, Some(b)) => (i as i64).saturating_add(b),
        _ => return Err(bad(cmd, "need `to` (index) or `by` (±n)")),
    }
    .clamp(0, n - 1) as usize;
    let it = s.export_queue.items.remove(i);
    s.export_queue.items.insert(to, it);
    Ok(json!({"items": queue_list_json(s)}))
}

fn queue_clear(s: &mut Session, p: &Value) -> Result<Value> {
    let all = bool_p(p, "all").unwrap_or(false);
    if all && s.export_queue.items.iter().any(|i| i.status == QueueStatus::Encoding) {
        return Err(bad("export.queue.clear", "an export is encoding; cancel it first"));
    }
    let (keep, drop): (Vec<QueueItem>, Vec<QueueItem>) =
        std::mem::take(&mut s.export_queue.items).into_iter().partition(|i| !all && matches!(i.status, QueueStatus::Ready | QueueStatus::Encoding));
    s.export_queue.items = keep;
    for task in drop.into_iter().filter_map(|i| i.task) {
        s.tasks.end(&task, Outcome::Cancelled);
    }
    Ok(json!({"items": queue_list_json(s)}))
}

// ---------------------------------------------------------------------------------------------
// quick export, resolve, presets commands
// ---------------------------------------------------------------------------------------------

fn quick(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.quick";
    let name = str_p(p, "preset").map(str::to_string).or_else(|| s.export_queue.quick_preset.clone()).unwrap_or_else(|| DEFAULT_PRESET.to_string());
    let mut q = p.clone();
    if !q.is_object() {
        q = json!({});
    }
    q["preset"] = json!(name);
    let seq = sequence_param(s, &q, cmd)?;
    let (preset, mut settings) = settings_from_params(s, &q, cmd)?;
    let project = s.project.clone();
    let (range, warnings) = range_with_warnings(s, &project, seq, q.get("range"), &q, cmd)?;
    settings.range = range;
    settings.path = output_path(s, &q, seq, &settings, None);
    let wait = bool_p(p, "wait").unwrap_or(false);
    let path = settings.path.clone();
    let files = sequence_files(&project, seq, &settings);
    let id = spawn_export(s, project, seq, settings, format!("Quick Export {}", file_name(&path)), wait)?;
    let used = preset.map(|x| x.name).unwrap_or(name);
    s.export_queue.quick_preset = Some(used.clone());
    let mut out = json!({"job": id, "preset": used, "warnings": warnings});
    output_json(&mut out, &path, files);
    Ok(out)
}

fn resolve(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.resolve";
    let seq = sequence_param(s, p, cmd)?;
    let (preset, mut settings) = settings_from_params(s, p, cmd)?;
    let project = s.project.clone();
    let (range, warnings) = range_with_warnings(s, &project, seq, p.get("range"), p, cmd)?;
    settings.range = range;
    settings.path = output_path(s, p, seq, &settings, None);
    let q = project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let range = cfa4_export::export_range(&project, seq, &settings).map_err(|e| EngineError::Other(e.to_string()))?;
    let (w, h, rate, sr) = (q.settings.width, q.settings.height, q.settings.frame_rate, q.settings.sample_rate);
    let r = settings.resolve(w, h, rate, sr);
    let (f0, f1) = cfa4_export::frame_span(r.rate, range);
    let summary = settings.summary(w, h, rate, sr, range.duration);
    // what Export mode's rows show beyond the settings: whether the video is HDR (an HDR sequence
    // unless SDR is asked for), the encoder that writes it, the audio codec actually used and the
    // sample sizes that codec and container can store
    let hdr = q.settings.color.working.is_hdr() && !settings.sdr;
    let sizes: Vec<Value> =
        SampleFormat::ALL.iter().map(|&f| json!({"bits": f.bits(), "float": f.is_float(), "supported": settings.supports_sample_format(f)})).collect();
    // DCP: an ISDCF (DCNC) name for the package folder, from the sequence name
    let dcp_name = (settings.format == Format::Dcp).then(|| {
        let title = project.item(seq).map(|i| i.name.clone()).unwrap_or_default();
        cfa4_export::dcp_isdcf_name(&settings, &title, &cfa4_export::dcp_isdcf_date())
    });
    // settings the encoders cannot honour (egui's red `export.problem` line): said before Export is
    // pressed, and the Export / Send to Queue buttons stay off while it is set
    let problem = settings.validate().err().map(|e| e.to_string());
    // DCP-o-matic (plan CFA4-DCPOMATIC-001 phase 4): whether it is there, and the disk space
    let dcpomatic = match crate::dcpomatic_export::param(cmd, p, &settings)? {
        Some(o) => crate::dcpomatic_export::resolve_json(s, &project, seq, &settings, &o)?,
        None => Value::Null,
    };
    Ok(json!({
        "dcpomatic": dcpomatic,
        "dcpName": dcp_name,
        "problem": problem,
        "preset": preset.map(|x| x.name),
        "hdr": hdr,
        "videoFormat": settings.video_format().id(),
        "audioCodec": settings.audio_codec(),
        "sampleSizes": sizes,
        "settings": settings,
        "range": {"start": range.start.0, "duration": range.duration.0, "seconds": range.duration.seconds()},
        "frames": f1 - f0,
        "warnings": warnings,
        "output": {"width": r.width, "height": r.height, "fps": r.rate.label(), "sampleRate": r.sample_rate, "channels": r.channels,
                   "targetKbps": r.target_kbps, "maxKbps": r.max_kbps, "keyframeDistance": r.keyint},
        "summary": summary,
        "source": format!("Sequence, {}x{}, {} fps, {} Hz", w, h, rate.label(), sr),
    }))
}

fn preset_json(s: &Session, pr: &ExportPreset, full: bool) -> Value {
    let mut v = json!({
        "name": pr.name,
        "category": pr.category,
        "description": pr.description,
        "builtin": pr.builtin,
        "favorite": s.export_presets.is_favorite(&pr.name),
        "format": pr.settings.format.id(),
        "formatLabel": pr.settings.format.label(),
        "extension": pr.settings.extension(),
        "frameSize": pr.settings.frame_size,
        "mpeg2Container": pr.settings.mpeg2_container,
        "dvdPulldown": pr.settings.dvd_pulldown,
        "dvdMenu": pr.settings.dvd_menu,
        "dvdTitles": pr.settings.dvd_titles,
        "dvdRegionMask": pr.settings.dvd_region_mask,
        "dvdSubtitles": pr.settings.dvd_subtitles,
        "dvdSubtitleLanguage": pr.settings.dvd_subtitle_language,
        "bdSubtitles": pr.settings.bd_subtitles,
        "bdSubtitleLanguage": pr.settings.bd_subtitle_language,
        "dcpResolution": pr.settings.dcp_resolution,
        "dcpAspect": pr.settings.dcp_aspect,
        "dcpStereo": pr.settings.dcp_stereo,
        "dcpImmersive": pr.settings.dcp_immersive,
        "dcpIabSource": pr.settings.dcp_iab_source,
        "dcpIabFallback": pr.settings.dcp_iab_fallback,
        "dcpLanguage": pr.settings.dcp_language,
        "dcpSubtitles": pr.settings.dcp_subtitles,
        "dcpSubtitleLanguage": pr.settings.dcp_subtitle_language,
        "dcpSubtitleDepth": pr.settings.dcp_subtitle_depth,
        "dcpClosedText": pr.settings.dcp_closed_text,
        "dcpVolindex": pr.settings.dcp_volindex,
        "imfTimedTextKind": pr.settings.imf_timed_text_kind,
    });
    if full {
        v["settings"] = serde_json::to_value(&pr.settings).unwrap_or_default();
    }
    v
}

/// Lower-cased alphanumerics only, so `h264`, `h.264` and `H.264` compare equal.
fn squash_alnum(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn presets_list(s: &mut Session, p: &Value) -> Result<Value> {
    let query = str_p(p, "query").unwrap_or("").to_ascii_lowercase();
    let squashed = squash_alnum(&query);
    let cat = str_p(p, "category").map(str::to_ascii_lowercase);
    let fav = bool_p(p, "favorites").unwrap_or(false);
    let fmt = str_p(p, "format").and_then(Format::from_name);
    let v: Vec<Value> = s
        .export_presets
        .all()
        .iter()
        .filter(|x| {
            query.is_empty()
                || x.name.to_ascii_lowercase().contains(&query)
                || x.description.to_ascii_lowercase().contains(&query)
                || x.category.to_ascii_lowercase().contains(&query)
                // The format id (`h264`) and label (`H.264`) are equivalent spellings.
                || (!squashed.is_empty()
                    && (squash_alnum(x.settings.format.id()).contains(&squashed)
                        || squash_alnum(x.settings.format.label()).contains(&squashed)))
        })
        .filter(|x| cat.as_ref().is_none_or(|c| x.category.to_ascii_lowercase() == *c))
        .filter(|x| !fav || s.export_presets.is_favorite(&x.name))
        .filter(|x| fmt.is_none_or(|f| x.settings.format == f))
        .map(|x| preset_json(s, x, false))
        .collect();
    Ok(json!({"presets": v, "default": DEFAULT_PRESET, "quickPreset": s.export_queue.quick_preset}))
}

/// `export.hardwareCaps`: which of the hardware encoder's API 13.1 options this machine offers.
fn hardware_caps(_s: &mut Session, _p: &Value) -> Result<Value> {
    let c = cfa4_export::hardware_caps();
    serde_json::to_value(c).map_err(|e| bad("export.hardwareCaps", e.to_string()))
}

fn presets_get(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_p(p, "name").ok_or_else(|| bad("export.presets.get", "need `name`"))?;
    let pr = s.export_presets.find(name).ok_or_else(|| bad("export.presets.get", format!("no export preset named `{name}`")))?;
    Ok(preset_json(s, &pr, true))
}

fn presets_save(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.presets.save";
    let name = str_p(p, "name").map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| bad(cmd, "need a `name`"))?.to_string();
    if cfa4_export::presets::find_builtin(&name).is_some() {
        return Err(bad(cmd, format!("`{name}` is a built-in preset; choose another name")));
    }
    // the settings: `settings` (over `from`, a preset to start from), plus flat overrides
    let mut q = p.clone();
    if let Some(from) = str_p(p, "from") {
        q["preset"] = json!(from);
    } else if let Some(o) = q.as_object_mut() {
        o.remove("preset");
    }
    let (_, mut settings) = settings_from_params(s, &q, cmd)?;
    settings.path.clear();
    settings.range = None;
    let k = preset_key(&name);
    let existing = s.export_presets.user.iter().position(|x| preset_key(&x.name) == k);
    if existing.is_some() && !bool_p(p, "overwrite").unwrap_or(true) {
        return Err(bad(cmd, format!("a preset named `{name}` exists")));
    }
    let pr = ExportPreset {
        name: name.clone(),
        category: str_p(p, "category").unwrap_or("User").to_string(),
        description: str_p(p, "description").map(str::to_string).unwrap_or_else(|| format!("{} (custom)", settings.format.label())),
        settings,
        builtin: false,
    };
    match existing {
        Some(i) => s.export_presets.user[i] = pr,
        None => s.export_presets.user.push(pr),
    }
    s.export_presets.persist().map_err(EngineError::Other)?;
    Ok(json!({"name": name}))
}

fn presets_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.presets.delete";
    let name = str_p(p, "name").ok_or_else(|| bad(cmd, "need `name`"))?;
    let k = preset_key(name);
    let n = s.export_presets.user.len();
    s.export_presets.user.retain(|x| preset_key(&x.name) != k);
    if s.export_presets.user.len() == n {
        return Err(bad(
            cmd,
            if cfa4_export::presets::find_builtin(name).is_some() {
                format!("`{name}` is built in and cannot be deleted")
            } else {
                format!("no user preset named `{name}`")
            },
        ));
    }
    s.export_presets.favorites.retain(|f| preset_key(f) != k);
    s.export_presets.persist().map_err(EngineError::Other)?;
    Ok(json!({"deleted": name}))
}

fn presets_favorite(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.presets.favorite";
    let name = str_p(p, "name").ok_or_else(|| bad(cmd, "need `name`"))?;
    let pr = s.export_presets.find(name).ok_or_else(|| bad(cmd, format!("no export preset named `{name}`")))?;
    let on = bool_p(p, "favorite").unwrap_or(!s.export_presets.is_favorite(&pr.name));
    let k = preset_key(&pr.name);
    s.export_presets.favorites.retain(|f| preset_key(f) != k);
    if on {
        s.export_presets.favorites.push(pr.name.clone());
    }
    s.export_presets.persist().map_err(EngineError::Other)?;
    Ok(json!({"name": pr.name, "favorite": on}))
}

fn presets_import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.presets.import";
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?;
    let bytes = s.services.read_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let f = parse_file(&bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let mut names = Vec::new();
    for mut pr in f.presets {
        if cfa4_export::presets::find_builtin(&pr.name).is_some() {
            pr.name = format!("{} (imported)", pr.name);
        }
        pr.builtin = false;
        let k = preset_key(&pr.name);
        s.export_presets.user.retain(|x| preset_key(&x.name) != k);
        names.push(pr.name.clone());
        s.export_presets.user.push(pr);
    }
    s.export_presets.persist().map_err(EngineError::Other)?;
    Ok(json!({"imported": names}))
}

fn presets_export(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.presets.export";
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?;
    let list: Vec<ExportPreset> = match p.get("names").and_then(Value::as_array) {
        Some(names) => names
            .iter()
            .filter_map(Value::as_str)
            .map(|n| s.export_presets.find(n).ok_or_else(|| bad(cmd, format!("no export preset named `{n}`"))))
            .collect::<Result<_>>()?,
        None => s.export_presets.user.clone(),
    };
    let favs: Vec<String> = s.export_presets.favorites.iter().filter(|f| list.iter().any(|x| preset_key(&x.name) == preset_key(f))).cloned().collect();
    s.services.write_file(path, &file_bytes(&list, &favs)).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    Ok(json!({"path": path, "presets": list.len()}))
}

fn formats(_: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(
        Format::ALL
            .iter()
            .map(|f| {
                let st = ExportSettings { format: *f, ..Default::default() };
                json!({"id": f.id(), "label": f.label(), "extension": f.extension(), "video": st.has_video(), "audio": st.has_audio() || !st.has_video(),
                       "imageSequence": st.is_image_sequence(), "available": cfa4_export::available(*f),
                       "reason": cfa4_export::unavailable_reason(*f)})
            })
            .collect(),
    ))
}

/// What an IAB source holds, for the DCP export's immersive audio (#343).
fn iab_info(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.iabInfo";
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?;
    let info = cfa4_export::probe_iab_source(path).map_err(|e| bad(cmd, e.to_string()))?;
    Ok(serde_json::to_value(info).unwrap_or_default())
}

type Run = fn(&mut Session, &Value) -> Result<Value>;

fn spec(
    id: &'static str,
    label: &'static str,
    params: &'static str,
    enabled: fn(&Session) -> std::result::Result<(), String>,
    run: Run,
    journal: bool,
) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled, run, journal, named: crate::commands::NamedKeys::NONE }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        spec(
            "export.presets.list",
            "List Export Presets",
            r#"{"query":str?,"category":str?,"format":str?,"favorites":bool?} → {presets, default, quickPreset (the last Quick Export's, or null)}"#,
            always,
            presets_list,
            false,
        ),
        spec(
            "export.hardwareCaps",
            "Hardware Encoder Options",
            r#"{} → {api131: bool, ultraHighQuality: bool, maxLookaheadLevel: 0..3, uniDirectionalB: bool, bFrameRefs: bool, temporalFilter: bool} (all false / 0 without an NVIDIA GPU or driver)"#,
            always,
            hardware_caps,
            false,
        ),
        spec("export.presets.get", "Get Export Preset", r#"{"name":str}"#, always, presets_get, false),
        spec(
            "export.presets.save",
            "Save Export Preset",
            r#"{"name":str,"from":str?,"settings":ExportSettings?,"category":str?,"description":str?,"overwrite":bool=true, …flat overrides}"#,
            always,
            presets_save,
            true,
        ),
        spec("export.presets.delete", "Delete Export Preset", r#"{"name":str}"#, always, presets_delete, true),
        spec("export.presets.favorite", "Favorite Export Preset", r#"{"name":str,"favorite":bool?}"#, always, presets_favorite, true),
        spec("export.presets.import", "Import Export Presets", r#"{"path":str}"#, always, presets_import, true),
        spec("export.presets.export", "Export Export Presets", r#"{"path":str,"names":[str]?}"#, always, presets_export, false),
        spec("export.formats", "List Export Formats", "{}", always, formats, false),
        spec("export.iabInfo", "Inspect IAB Source", r#"{"path":str}"#, always, iab_info, false),
        spec(
            "export.resolve",
            "Resolve Export Settings",
            "{…settings params, \"path\":str?, \"dcpEngine\":\"cfa4|dcpomatic\"?, \"dcpomatic\":{…}?}",
            has_seq,
            resolve,
            false,
        ),
        spec(
            "export.queue.add",
            "Send to Export Queue",
            r#"{…settings params,"path":str|dir?,"sequences":[id]?,"ranges":[range]?,"qc":str|bool?,"dcpValidate":str|bool?,"dcpEngine":"cfa4|dcpomatic"=cfa4,"dcpomatic":{"standard":"smpte|interop"=smpte,"encrypt":bool=false,"audioChannels":u32?,"videoBitRateMbps":u32?}?,"import":bool=false (put the finished file into the Project panel),"shotRef":uuid?,"start":bool?,"wait":bool?}"#,
            has_seq,
            queue_add,
            true,
        ),
        spec("export.queue.list", "List Export Queue", "{}", always, queue_list, false),
        spec(
            "export.queue.start",
            "Start Export Queue",
            r#"{"wait":bool=false,"at":u64?,"timeZone":str?,"ifMissed":"askUser|runLate|nextSlot"=askUser}"#,
            always,
            queue_start,
            true,
        ),
        spec("export.queue.stop", "Stop Export Queue", "{}", always, queue_stop, true),
        spec("export.queue.cancel", "Cancel Queued Export", r#"{"id":id?,"wait":bool?}"#, always, queue_cancel, true),
        spec("export.queue.pause", "Pause Queued Export", r#"{"id":id?}"#, always, queue_pause, true),
        spec("export.queue.resume", "Resume Queued Export", r#"{"id":id?}"#, always, queue_resume, true),
        spec("export.queue.retry", "Retry Queued Export", r#"{"id":id,"start":bool?,"wait":bool?}"#, always, queue_retry, true),
        spec("export.queue.remove", "Remove Queued Export", r#"{"id":id}"#, always, queue_remove, true),
        spec("export.queue.move", "Reorder Queued Export", r#"{"id":id,"to":index?,"by":int?}"#, always, queue_move, true),
        spec("export.queue.clear", "Clear Finished Exports", r#"{"all":bool=false}"#, always, queue_clear, true),
        spec("export.quick", "Quick Export", r#"{"preset":str?,"path":str?,"wait":bool?, …settings params}"#, has_seq, quick, true),
    ]
}

/// The `hlsAudioRenditions` parameter: null / `[]` for none, or a list of
/// `{name, language?, tracks: ["A2", 17], default?}`; a track is named as in the timeline (`A2`, or
/// its own name) or given by its id, and must be an audio track of the active sequence.
fn hls_audio_param(s: &Session, v: &Value) -> std::result::Result<Vec<cfa4_export::HlsAudioRendition>, String> {
    let items = match v {
        Value::Null => return Ok(Vec::new()),
        Value::Array(items) => items,
        _ => return Err("a list of {name, language, tracks, default}".into()),
    };
    let tracks = s.active_sequence().map(|q| q.audio_tracks.as_slice()).unwrap_or_default();
    let mut out = Vec::new();
    for item in items {
        let name = item.get("name").and_then(Value::as_str).ok_or("every rendition needs a `name`")?.to_string();
        let language = item.get("language").and_then(Value::as_str).unwrap_or_default().to_string();
        let default = item.get("default").and_then(Value::as_bool).unwrap_or(false);
        let wanted = item.get("tracks").and_then(Value::as_array).ok_or_else(|| format!("`{name}`: `tracks` is a list of audio tracks (A1, A2, … or ids)"))?;
        let mut ids = Vec::new();
        for t in wanted {
            let found = match t {
                Value::Number(n) => tracks.iter().find(|x| Some(x.id.0) == n.as_u64()),
                Value::String(label) => {
                    let by_name = tracks.iter().find(|x| x.name.eq_ignore_ascii_case(label));
                    let by_number = || {
                        let n: usize = label.strip_prefix(['A', 'a'])?.parse().ok()?;
                        tracks.get(n.checked_sub(1)?)
                    };
                    by_name.or_else(by_number)
                }
                _ => None,
            };
            ids.push(found.ok_or_else(|| format!("`{name}`: the sequence has no audio track {t}"))?.id);
        }
        out.push(cfa4_export::HlsAudioRendition { name, language, tracks: ids, default });
    }
    Ok(out)
}

/// The `hlsLadder` parameter: `"auto"` (the "HLS ABR ladder" preset's), a list of heights (their
/// bitrates from [`cfa4_export::hls_rung_kbps`]), a list of `{height, bitrateKbps}`, or null / `[]` for
/// no ladder.
fn hls_ladder_param(v: &Value) -> Option<Vec<cfa4_export::HlsRung>> {
    match v {
        Value::Null => Some(Vec::new()),
        Value::String(s) if s.eq_ignore_ascii_case("auto") => Some(cfa4_export::default_hls_ladder()),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Number(n) => {
                    let height = u32::try_from(n.as_u64()?).ok()?;
                    Some(cfa4_export::HlsRung { height, bitrate_kbps: cfa4_export::hls_rung_kbps(height) })
                }
                other => serde_json::from_value(other.clone()).ok(),
            })
            .collect(),
        _ => None,
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    /// A panicking job body must leave the job finished with an error, not "running" forever.
    #[test]
    fn panicking_job_is_reported_as_failed() {
        let progress: Arc<cfa4_export::Progress> = Arc::default();
        let result: Arc<std::sync::Mutex<Option<std::result::Result<cfa4_export::Report, String>>>> = Arc::default();
        let run = guard_job(progress.clone(), result.clone(), || panic!("job bug"));
        std::thread::spawn(run).join().expect("the guard catches the panic");
        assert!(progress.finished.load(Ordering::Relaxed));
        assert!(progress.error.lock().unwrap().is_some());
        assert!(matches!(&*result.lock().unwrap(), Some(Err(_))));
    }
}
