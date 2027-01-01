//! Sound Design commands (`CFA4-AUDIO-LAYER-MASTER-PLAN-001` M5, AC-22): `soundDesign.generators`,
//! `soundDesign.preview`, `soundDesign.create`. The synthesis is `cfa4-sfx` (procedural, AI-free,
//! deterministic for a seed).
//!
//! * A scene is up to 64 layers of at most 60 s. Times are whole milliseconds, turned into exact
//!   [`Tick`]s (AC-05); every number is range-checked here, nothing is silently clamped.
//! * `soundDesign.preview` renders to a file in the application's private temporary folder; the
//!   project is not touched.
//! * `soundDesign.create` writes a new float WAV (never over an existing one), imports it, records
//!   the scene and the file's SHA-256 on the project item (AC-17) and places it on an audio track,
//!   all as one undo step (AC-16).

use cfa4_sfx::{DesignError, FoleyLayer, GENERATORS, ParamSpec, PlanarAudio, ProceduralKind, SoundDesignScene};
use cfa4_time::Tick;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::commands::{CommandSpec, always, bad, has_seq, item_p, str_p};
use crate::{EngineError, Result, Session};

const KEY_SCENE: &str = "soundDesign.scene";
const KEY_SHA256: &str = "soundDesign.sha256";
const BASE_NAME: &str = "Sound Design";
const PREVIEW_PREFIX: &str = "sound-design-preview-";
/// Longest scene, layer, start or fade, in milliseconds.
const MAX_MS: u64 = 60_000;
/// Seeds stay exact in JSON clients that hold numbers as doubles.
const MAX_SEED: u64 = (1 << 53) - 1;

fn ms_tick(ms: u64) -> Tick {
    Tick::from_units(i64::try_from(ms.min(MAX_MS)).unwrap_or(0), 1_000)
}

/// A whole number of `key` between `lo` and `hi`, or `default` when absent.
fn whole(cmd: &str, o: &Map<String, Value>, key: &str, lo: u64, hi: u64, default: u64) -> Result<u64> {
    match o.get(key) {
        None => Ok(default),
        Some(v) => v.as_u64().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number from {lo} to {hi}"))),
    }
}

/// A number of `key` between `lo` and `hi`, or `default` when absent.
fn number(cmd: &str, o: &Map<String, Value>, key: &str, lo: f32, hi: f32, default: f32) -> Result<f32> {
    match o.get(key) {
        None => Ok(default),
        Some(v) => {
            v.as_f64().map(|n| n as f32).filter(|n| (lo..=hi).contains(n)).ok_or_else(|| bad(cmd, format!("`{key}` must be a number from {lo} to {hi}")))
        }
    }
}

fn generator(cmd: &str, o: &Map<String, Value>) -> Result<ProceduralKind> {
    let kind = o.get("kind").and_then(Value::as_str).ok_or_else(|| bad(cmd, "every layer needs a `kind` (see soundDesign.generators)"))?;
    let (_, params): &(&str, &[ParamSpec]) = GENERATORS.iter().find(|(k, _)| *k == kind).ok_or_else(|| bad(cmd, format!("no generator `{kind}`")))?;
    const COMMON: [&str; 9] = ["kind", "startMs", "durationMs", "gain", "pan", "fadeInMs", "fadeOutMs", "seed", "id"];
    if let Some(k) = o.keys().find(|k| !COMMON.contains(&k.as_str()) && !params.iter().any(|p| p.name == k.as_str())) {
        return Err(bad(cmd, format!("the generator `{kind}` has no parameter `{k}`")));
    }
    let mut v = Map::new();
    v.insert("kind".into(), json!(kind));
    for p in *params {
        let n = if p.integer {
            json!(whole(cmd, o, p.name, p.min as u64, p.max as u64, p.default as u64)?)
        } else {
            json!(number(cmd, o, p.name, p.min, p.max, p.default)?)
        };
        v.insert(p.name.into(), n);
    }
    serde_json::from_value(Value::Object(v)).map_err(|e| bad(cmd, e.to_string()))
}

/// The scene of `{"durationMs":int, "channels":1|2?, "layers":[{kind, …}]}`.
fn scene(s: &Session, cmd: &str, p: &Value) -> Result<SoundDesignScene> {
    let o = p.get("scene").and_then(Value::as_object).ok_or_else(|| bad(cmd, "need `scene` ({durationMs, channels?, layers})"))?;
    let duration = whole(cmd, o, "durationMs", 1, MAX_MS, 2_000)?;
    let channels = whole(cmd, o, "channels", 1, 2, 2)? as u16;
    // the sequence's own rate when the renderer has it, so placing does not resample
    let rate = s.active_sequence().map(|q| q.settings.sample_rate).filter(|r| cfa4_sfx::SUPPORTED_SAMPLE_RATES.contains(r));
    let design = |e: DesignError| bad(cmd, e.to_string());
    let mut out = SoundDesignScene::new(rate.unwrap_or(cfa4_sfx::DEFAULT_SAMPLE_RATE), channels, ms_tick(duration)).map_err(design)?;
    let layers = o.get("layers").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or_else(|| bad(cmd, "the scene needs at least one layer"))?;
    for (i, l) in layers.iter().enumerate() {
        let l = l.as_object().ok_or_else(|| bad(cmd, "every layer is an object"))?;
        let start = whole(cmd, l, "startMs", 0, duration - 1, 0)?;
        let length = whole(cmd, l, "durationMs", 1, MAX_MS, duration - start)?;
        let id = l.get("id").and_then(Value::as_str).map_or_else(|| format!("layer-{}", i + 1), str::to_string);
        let seed = whole(cmd, l, "seed", 0, MAX_SEED, i as u64 + 1)?;
        let mut layer = FoleyLayer::new(id, generator(cmd, l)?, ms_tick(start), ms_tick(length), seed);
        layer.gain = number(cmd, l, "gain", 0.0, 4.0, 1.0)?;
        layer.pan = number(cmd, l, "pan", -1.0, 1.0, 0.0)?;
        layer.fade_in = ms_tick(whole(cmd, l, "fadeInMs", 0, MAX_MS, 0)?);
        layer.fade_out = ms_tick(whole(cmd, l, "fadeOutMs", 0, MAX_MS, 0)?);
        out.push(layer).map_err(design)?;
    }
    Ok(out)
}

fn wav(audio: &PlanarAudio) -> Vec<u8> {
    match audio.planes.as_slice() {
        [left, right] => {
            let mut inter = Vec::with_capacity(left.len().saturating_mul(2));
            for (l, r) in left.iter().zip(right) {
                inter.push(*l);
                inter.push(*r);
            }
            crate::previews::write_wav_f32(&inter, audio.sample_rate)
        }
        planes => crate::voiceover::write_wav_f32(planes.first().map_or(&[][..], Vec::as_slice), audio.sample_rate),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn render(cmd: &str, scene: &SoundDesignScene) -> Result<(PlanarAudio, Vec<u8>)> {
    let audio = scene.render().map_err(|e| bad(cmd, e.to_string()))?;
    let bytes = wav(&audio);
    Ok((audio, bytes))
}

fn generators(_s: &mut Session, _p: &Value) -> Result<Value> {
    let list: Vec<Value> = GENERATORS.iter().map(|(kind, params)| json!({"kind": kind, "params": params})).collect();
    Ok(json!({"generators": list, "maxMs": MAX_MS, "maxLayers": cfa4_sfx::MAX_LAYERS}))
}

fn preview(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "soundDesign.preview";
    let scene = scene(s, CMD, p)?;
    let (audio, bytes) = render(CMD, &scene)?;
    let dir = crate::private_temp_dir().map_err(|e| EngineError::Other(format!("no private temporary folder: {e}")))?;
    // one preview file at a time; the name follows the content, so a player never holds a stale one
    if let Ok(old) = std::fs::read_dir(&dir) {
        for f in old.flatten().filter(|f| f.file_name().to_string_lossy().starts_with(PREVIEW_PREFIX)) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let name = format!("{PREVIEW_PREFIX}{}.wav", sha256_hex(&bytes).get(..16).unwrap_or("0"));
    let path = dir.join(name).to_string_lossy().into_owned();
    s.services.write_file(&path, &bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    Ok(json!({"path": path, "durationTicks": audio.duration().0, "sampleRate": audio.sample_rate, "channels": audio.channels(), "peak": audio.peak()}))
}

fn create(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "soundDesign.create";
    let scene = scene(s, CMD, p)?;
    let (audio, bytes) = render(CMD, &scene)?;
    let dir = match str_p(p, "dir") {
        Some(d) => d.to_string(),
        None => crate::voiceover::media_dir(s, p, BASE_NAME)?,
    };
    let path = crate::voiceover::unique_wav_path(s, &dir, BASE_NAME)?;
    std::fs::create_dir_all(&dir).map_err(|e| EngineError::Other(format!("{dir}: {e}")))?;
    let sha = sha256_hex(&bytes);
    let recipe = serde_json::to_string(&scene).map_err(|e| EngineError::Other(e.to_string()))?;
    s.services.write_file(&path, &bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let peak = audio.peak();
    s.edit_group(BASE_NAME, |s| {
        let item = crate::commands::import_bytes(s, &path, bytes.into(), None)?;
        s.edit("Set Sound Design Source", |pr, _| {
            let it = pr.item_mut(item).ok_or_else(|| bad(CMD, "the imported item is gone"))?;
            it.metadata.insert(KEY_SCENE.into(), recipe.clone());
            it.metadata.insert(KEY_SHA256.into(), sha.clone());
            Ok(())
        })?;
        let item = item_p(&json!({"item": item.0}), "item").ok_or_else(|| bad(CMD, "the sound could not be imported"))?;
        let mut place = json!({"item": item.0, "video": false});
        for k in ["time", "frame", "seconds", "audioTrack"] {
            if let Some(v) = p.get(k) {
                place[k] = v.clone();
            }
        }
        let placed = s.execute("timeline.place", place)?;
        Ok(json!({"item": item.0, "clips": placed["clips"], "path": path, "sha256": sha, "peak": peak}))
    })
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, enabled, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled, run, journal };
    vec![
        spec("soundDesign.generators", "List Sound Generators", "{}", always, generators, false),
        spec(
            "soundDesign.preview",
            "Preview Sound Design",
            r#"{"scene":{"durationMs":int (1..60000),"channels":1|2?,"layers":[{"kind":str,"startMs":int?,"durationMs":int?,"gain":f? (0..4),"pan":f? (-1..1),"fadeInMs":int?,"fadeOutMs":int?,"seed":int?,…generator parameters}]}}"#,
            always,
            preview,
            false,
        ),
        spec(
            "soundDesign.create",
            "Create Sound Design",
            r#"{"scene":{…as soundDesign.preview},"time"|"frame"|"seconds":..?,"audioTrack":trackId|"new"?,"dir":str?}"#,
            has_seq,
            create,
            true,
        ),
    ]
}
