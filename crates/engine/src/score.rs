//! The musical score of a sequence (CFA4-AUDIO-LAYER-MASTER-PLAN-001, M4).
//!
//! | Command | Effect |
//! |---|---|
//! | `score.get` | the score of the active sequence, or `null` |
//! | `score.new` / `score.delete` | create or remove it (undoable, like every edit here) |
//! | `score.track.add` / `.remove` | tracks |
//! | `score.note.add` / `.edit` / `.delete` | Piano Roll editing |
//! | `score.quantize` / `score.transpose` | whole-score edits |
//! | `score.setTempo` | the tempo at a position |
//! | `score.event.add` / `edit` / `delete` | controller, pitch-bend and aftertouch events |
//! | `score.humanize` | loosen a track's timing and velocities |
//! | `score.recordTake` | the notes of a recorded MIDI take |
//! | `score.hitPoint.add` | lock a picture position to a bar and beat |
//! | `score.hitPoint.move` / `remove` | move a hit-point's picture position or drop it |
//! | `score.hitPoint.align` | retime the tempo map so the hit-points land on their beats |
//! | `score.import` / `score.export` | Standard MIDI File and MusicXML |
//! | `score.plugins` | installed CLAP and LV2 instruments |
//! | `score.render` | the score as a WAV file, on a CLAP/LV2 or SF2/SFZ instrument or the built-in synth |
//!
//! All times are ticks from the start of the sequence.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use cfa4_midi::{BankSampler, BuiltinSynth, HitPoint, MidiError, MidiNote, MidiTrack, SamplerEngine, ScoreDocument, TakeEvent};
use cfa4_project::ItemId;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq, str_p};
use crate::{EngineError, Result, Session};

fn midi(cmd: &str) -> impl Fn(MidiError) -> EngineError + '_ {
    move |e| bad(cmd, e.to_string())
}

fn sequence_id(s: &Session) -> Result<ItemId> {
    s.state.active_sequence.ok_or(EngineError::NoSequence)
}

fn current(s: &Session, cmd: &str) -> Result<Arc<ScoreDocument>> {
    let id = sequence_id(s)?;
    s.project.scores.get(&id).cloned().ok_or_else(|| bad(cmd, "the sequence has no score (run score.new)"))
}

/// An integer parameter; a fraction or a non-number is an error, not a silent 0.
fn int(p: &Value, key: &str, cmd: &str) -> Result<Option<i64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number"))),
    }
}

fn need(p: &Value, key: &str, cmd: &str) -> Result<i64> {
    int(p, key, cmd)?.ok_or_else(|| bad(cmd, format!("need `{key}`")))
}

fn narrow<T: TryFrom<i64>>(n: i64, key: &str, cmd: &str) -> Result<T> {
    T::try_from(n).map_err(|_| bad(cmd, format!("`{key}` is out of range")))
}

fn index(p: &Value, key: &str, cmd: &str) -> Result<usize> {
    narrow(need(p, key, cmd)?, key, cmd)
}

fn summary(score: &ScoreDocument) -> Value {
    json!({"tracks": score.tracks.len(), "notes": score.tracks.iter().map(|t| t.notes.len()).sum::<usize>(), "duration": score.duration().0})
}

/// Stores a validated score as one undo step.
fn store(s: &mut Session, cmd: &str, label: &str, score: ScoreDocument) -> Result<Value> {
    score.validate().map_err(midi(cmd))?;
    let id = sequence_id(s)?;
    let out = summary(&score);
    let score = Arc::new(score);
    s.edit(label, |pr, _| {
        pr.scores.insert(id, score);
        Ok(())
    })?;
    Ok(out)
}

fn get(s: &mut Session, _: &Value) -> Result<Value> {
    let id = sequence_id(s)?;
    Ok(json!({"sequence": id.0, "score": s.project.scores.get(&id).map(|d| &**d)}))
}

fn new_score(s: &mut Session, p: &Value) -> Result<Value> {
    if s.project.scores.contains_key(&sequence_id(s)?) {
        return Err(bad("score.new", "the sequence already has a score"));
    }
    store(s, "score.new", "New Score", ScoreDocument::new(str_p(p, "title").unwrap_or("Score")))
}

fn delete(s: &mut Session, _: &Value) -> Result<Value> {
    current(s, "score.delete")?;
    let id = sequence_id(s)?;
    s.edit("Delete Score", |pr, _| {
        pr.scores.remove(&id);
        Ok(())
    })?;
    Ok(json!({"deleted": true}))
}

fn track_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.track.add";
    let score = current(s, cmd)?;
    let channel: u8 = narrow(int(p, "channel", cmd)?.unwrap_or(0), "channel", cmd)?;
    let name = str_p(p, "name").unwrap_or("Track");
    let out = cfa4_midi::add_track(&score, MidiTrack::new(name, channel)).map_err(midi(cmd))?;
    store(s, cmd, "Add Score Track", out)
}

fn track_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.track.remove";
    let mut score = (*current(s, cmd)?).clone();
    let track = index(p, "track", cmd)?;
    if track >= score.tracks.len() {
        return Err(bad(cmd, "no such track"));
    }
    score.tracks.remove(track);
    store(s, cmd, "Remove Score Track", score)
}

fn note_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.note.add";
    let score = current(s, cmd)?;
    let track = index(p, "track", cmd)?;
    let default_channel = score.tracks.get(track).map_or(0, |t| t.channel);
    let note = MidiNote::checked(
        narrow(need(p, "pitch", cmd)?, "pitch", cmd)?,
        narrow(int(p, "velocity", cmd)?.unwrap_or(96), "velocity", cmd)?,
        Tick(need(p, "start", cmd)?),
        Tick(need(p, "duration", cmd)?),
        narrow(int(p, "channel", cmd)?.unwrap_or(i64::from(default_channel)), "channel", cmd)?,
    )
    .map_err(midi(cmd))?;
    let out = cfa4_midi::insert_note(&score, track, note).map_err(midi(cmd))?;
    store(s, cmd, "Add Note", out)
}

fn note_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.note.edit";
    let score = current(s, cmd)?;
    let track = index(p, "track", cmd)?;
    let at = index(p, "index", cmd)?;
    let old = score.tracks.get(track).and_then(|t| t.notes.get(at)).copied().ok_or_else(|| bad(cmd, "no such note"))?;
    let note = MidiNote::checked(
        narrow(int(p, "pitch", cmd)?.unwrap_or(i64::from(old.pitch)), "pitch", cmd)?,
        narrow(int(p, "velocity", cmd)?.unwrap_or(i64::from(old.velocity)), "velocity", cmd)?,
        Tick(int(p, "start", cmd)?.unwrap_or(old.start.0)),
        Tick(int(p, "duration", cmd)?.unwrap_or(old.duration.0)),
        old.channel,
    )
    .map_err(midi(cmd))?;
    let out = cfa4_midi::replace_note(&score, track, at, note).map_err(midi(cmd))?;
    store(s, cmd, "Edit Note", out)
}

fn note_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.note.delete";
    let score = current(s, cmd)?;
    let out = cfa4_midi::delete_note(&score, index(p, "track", cmd)?, index(p, "index", cmd)?).map_err(midi(cmd))?;
    store(s, cmd, "Delete Note", out)
}

/// Adds a recorded take (`events`: `[ns, status, data1, data2]`) to a track as one undo step.
fn record_take(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.recordTake";
    if let Some(sequence) = int(p, "sequence", cmd)?
        && u64::try_from(sequence).ok() != Some(sequence_id(s)?.0)
    {
        return Err(bad(cmd, "the take was recorded in another sequence"));
    }
    let mut score = (*current(s, cmd)?).clone();
    let track = index(p, "track", cmd)?;
    let raw = p.get("events").and_then(Value::as_array).ok_or_else(|| bad(cmd, "need `events`"))?;
    if raw.len() > cfa4_midi::MAX_TAKE_EVENTS {
        return Err(bad(cmd, "the take is too long"));
    }
    let events = raw
        .iter()
        .map(|e| {
            let n = |i: usize| e.get(i).and_then(Value::as_u64).ok_or_else(|| bad(cmd, "an event is [ns, status, data1, data2]"));
            let byte = |i: usize| n(i).and_then(|v| u8::try_from(v).map_err(|_| bad(cmd, "a MIDI byte is 0…255")));
            Ok(TakeEvent { ns: n(0)?, status: byte(1)?, data1: byte(2)?, data2: byte(3)? })
        })
        .collect::<Result<Vec<_>>>()?;
    let end = u64::try_from(need(p, "end", cmd)?).map_err(|_| bad(cmd, "`end` must be ≥ 0"))?;
    let slot = score.tracks.get_mut(track).ok_or_else(|| bad(cmd, "no such track"))?;
    let notes = cfa4_midi::notes_from_take(&events, end, Tick(need(p, "at", cmd)?), slot.channel).map_err(midi(cmd))?;
    let others = cfa4_midi::add_take_events(&events, Tick(need(p, "at", cmd)?), slot).map_err(midi(cmd))?;
    if notes.is_empty() && others == 0 {
        return Err(bad(cmd, "nothing was played"));
    }
    let added = notes.len();
    slot.notes.extend(notes);
    slot.notes.sort_by_key(|n| (n.start, n.pitch));
    score.validate().map_err(midi(cmd))?;
    store(s, cmd, "Record MIDI", score)?;
    Ok(json!({"added": added, "events": others}))
}

fn event_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.event.add";
    let score = current(s, cmd)?;
    let kind = match str_p(p, "kind") {
        Some("cc") => cfa4_midi::EventKind::Control(narrow(need(p, "controller", cmd)?, "controller", cmd)?),
        Some("bend") => cfa4_midi::EventKind::Bend,
        Some("pressure") => cfa4_midi::EventKind::Pressure(match int(p, "key", cmd)? {
            Some(key) => Some(narrow(key, "key", cmd)?),
            None => None,
        }),
        _ => return Err(bad(cmd, "`kind` must be cc, bend or pressure")),
    };
    let out = cfa4_midi::set_event(&score, index(p, "track", cmd)?, kind, Tick(need(p, "at", cmd)?), need(p, "value", cmd)?).map_err(midi(cmd))?;
    store(s, cmd, "Add MIDI Event", out)
}

fn event_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.event.edit";
    let score = current(s, cmd)?;
    let change = (int(p, "at", cmd)?.map(Tick), int(p, "value", cmd)?);
    let list = str_p(p, "kind").ok_or_else(|| bad(cmd, "need `kind`"))?;
    let out = cfa4_midi::change_event(&score, index(p, "track", cmd)?, list, index(p, "index", cmd)?, Some(change)).map_err(midi(cmd))?;
    store(s, cmd, "Edit MIDI Event", out)
}

fn event_delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.event.delete";
    let score = current(s, cmd)?;
    let list = str_p(p, "kind").ok_or_else(|| bad(cmd, "need `kind`"))?;
    let out = cfa4_midi::change_event(&score, index(p, "track", cmd)?, list, index(p, "index", cmd)?, None).map_err(midi(cmd))?;
    store(s, cmd, "Delete MIDI Event", out)
}

fn humanize(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.humanize";
    let score = current(s, cmd)?;
    let velocity: u8 = narrow(int(p, "velocity", cmd)?.unwrap_or(8), "velocity", cmd)?;
    let seed = u64::try_from(int(p, "seed", cmd)?.unwrap_or(1)).unwrap_or(1);
    let timing = Tick(int(p, "timing", cmd)?.unwrap_or(cfa4_time::TICKS_PER_SECOND / 100));
    let out = cfa4_midi::humanize(&score, index(p, "track", cmd)?, timing, velocity, seed).map_err(midi(cmd))?;
    store(s, cmd, "Humanize Score", out)
}

fn quantize(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.quantize";
    let score = current(s, cmd)?;
    let strength: u32 = narrow(int(p, "strength", cmd)?.unwrap_or(100), "strength", cmd)?;
    let out = cfa4_midi::quantize(&score, Tick(need(p, "grid", cmd)?), strength.min(100), 100).map_err(midi(cmd))?;
    store(s, cmd, "Quantize Score", out)
}

fn transpose(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.transpose";
    let score = current(s, cmd)?;
    let semitones = narrow(need(p, "semitones", cmd)?, "semitones", cmd)?;
    let out = cfa4_midi::transpose(&score, semitones).map_err(midi(cmd))?;
    store(s, cmd, "Transpose Score", out)
}

fn set_tempo(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.setTempo";
    let mut score = (*current(s, cmd)?).clone();
    let bpm = p.get("bpm").and_then(Value::as_f64).filter(|b| (10.0..=1000.0).contains(b)).ok_or_else(|| bad(cmd, "`bpm` must be 10…1000"))?;
    let at = Tick(int(p, "at", cmd)?.unwrap_or(0));
    let event = cfa4_midi::TempoEvent { at, microseconds_per_quarter: (60_000_000.0 / bpm).round() as u32 };
    let tempos = &mut score.tempo_map.tempos;
    tempos.retain(|t| t.at != at);
    if tempos.len() >= cfa4_midi::limits::MAX_EVENTS {
        return Err(bad(cmd, "too many tempo changes"));
    }
    tempos.push(event);
    tempos.sort_by_key(|t| t.at);
    store(s, cmd, "Set Tempo", score)
}

fn hit_point_add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.hitPoint.add";
    let score = current(s, cmd)?;
    let id = str_p(p, "id").filter(|i| !i.is_empty()).ok_or_else(|| bad(cmd, "need `id`"))?;
    if score.tempo_map.hit_points.iter().any(|h| h.id == id) {
        return Err(bad(cmd, "a hit-point with this id exists"));
    }
    let hit = HitPoint {
        id: id.to_string(),
        video: Tick(need(p, "video", cmd)?),
        bar: narrow(need(p, "bar", cmd)?, "bar", cmd)?,
        beat: narrow(int(p, "beat", cmd)?.unwrap_or(1), "beat", cmd)?,
    };
    let out = cfa4_midi::add_hit_point(&score, hit).map_err(midi(cmd))?;
    store(s, cmd, "Add Hit Point", out)
}

/// The id of an existing hit-point of `score`.
fn hit_id<'a>(score: &ScoreDocument, p: &'a Value, cmd: &str) -> Result<&'a str> {
    let id = str_p(p, "id").ok_or_else(|| bad(cmd, "need `id`"))?;
    if !score.tempo_map.hit_points.iter().any(|h| h.id == id) {
        return Err(bad(cmd, "no such hit-point"));
    }
    Ok(id)
}

fn hit_point_move(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.hitPoint.move";
    let score = current(s, cmd)?;
    let id = hit_id(&score, p, cmd)?;
    let out = cfa4_midi::set_hit_point_video(&score, id, Tick(need(p, "video", cmd)?)).map_err(midi(cmd))?;
    store(s, cmd, "Move Hit Point", out)
}

fn hit_point_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.hitPoint.remove";
    let mut score = (*current(s, cmd)?).clone();
    let id = hit_id(&score, p, cmd)?;
    score.tempo_map.hit_points.retain(|h| h.id != id);
    store(s, cmd, "Remove Hit Point", score)
}

fn hit_point_align(s: &mut Session, _p: &Value) -> Result<Value> {
    let cmd = "score.hitPoint.align";
    let score = current(s, cmd)?;
    if score.tempo_map.hit_points.len() < 2 {
        return Err(bad(cmd, "need at least two hit-points"));
    }
    let out = cfa4_midi::align_hit_points(&score).map_err(midi(cmd))?;
    store(s, cmd, "Align Tempo to Hit Points", out)
}

fn is_midi_path(path: &Path, cmd: &str) -> Result<bool> {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mid" | "midi" | "smf") => Ok(true),
        Some("musicxml" | "xml") => Ok(false),
        _ => Err(bad(cmd, "the file must be .mid, .midi, .smf, .musicxml or .xml (compressed .mxl is not supported yet)")),
    }
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.import";
    sequence_id(s)?;
    let path = Path::new(str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?);
    let is_midi = is_midi_path(path, cmd)?;
    // A FIFO or a device would block or never end.
    let io = |e: std::io::Error| bad(cmd, e.to_string());
    if !std::fs::metadata(path).map_err(io)?.is_file() {
        return Err(bad(cmd, "not a regular file"));
    }
    let max = cfa4_midi::limits::MAX_DOCUMENT_BYTES;
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(io)?.take(max as u64 + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() > max {
        return Err(bad(cmd, "the file is too large"));
    }
    let score = if is_midi {
        cfa4_midi::read_smf(&bytes)
    } else {
        cfa4_midi::read_musicxml(std::str::from_utf8(&bytes).map_err(|_| bad(cmd, "MusicXML must be UTF-8"))?)
    }
    .map_err(midi(cmd))?;
    store(s, cmd, "Import Score", score)
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.export";
    let score = current(s, cmd)?;
    let path = Path::new(str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?);
    let bytes = if is_midi_path(path, cmd)? {
        cfa4_midi::write_smf(&score).map_err(midi(cmd))?
    } else {
        cfa4_midi::write_musicxml(&score).map_err(midi(cmd))?.into_bytes()
    };
    cfa4_format::atomic_write(path, &bytes).map_err(|e| bad(cmd, e.to_string()))?;
    Ok(json!({"path": path.display().to_string(), "bytes": bytes.len()}))
}

/// Sample rate of rendered score audio (D8).
const RENDER_RATE: u32 = cfa4_midi::DEFAULT_SAMPLE_RATE;
/// Silence after the last note, for the instrument's release.
const RENDER_TAIL_SECONDS: usize = 2;

/// A `.clap` file or an `.lv2` folder, played by `cfa4-plugin-host`.
fn is_plugin(instrument: &str) -> bool {
    Path::new(instrument).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("clap") || e.eq_ignore_ascii_case("lv2"))
}

/// A preset file, refused when larger than the host takes.
fn read_preset(path: &Path) -> std::result::Result<Vec<u8>, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(cfa4_plugin_host_client::MAX_PRESET as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > cfa4_plugin_host_client::MAX_PRESET {
        return Err("the preset file is too large".into());
    }
    Ok(bytes)
}

/// `score.plugins`: the installed CLAP and LV2 instruments.
fn plugins(_s: &mut Session, _p: &Value) -> Result<Value> {
    let cmd = "score.plugins";
    let host = cfa4_plugin_host_client::Host::locate().ok_or_else(|| bad(cmd, "the plugin host is not installed"))?;
    let (clap, lv2) = cfa4_plugin_host_client::default_dirs();
    let scan = host.scan(&clap, &lv2).map_err(|e| bad(cmd, e.to_string()))?;
    serde_json::to_value(scan).map_err(|e| bad(cmd, e.to_string()))
}

fn render(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "score.render";
    let score = current(s, cmd)?;
    let path = Path::new(str_p(p, "path").ok_or_else(|| bad(cmd, "need `path`"))?);
    if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        return Err(bad(cmd, "the file must be .wav"));
    }
    if score.tracks.iter().all(|t| t.notes.is_empty()) {
        return Err(bad(cmd, "the score has no notes"));
    }
    let end = usize::try_from(score.duration().to_units_floor(i64::from(RENDER_RATE))).unwrap_or(usize::MAX);
    let frames = end.saturating_add(RENDER_TAIL_SECONDS * RENDER_RATE as usize);
    if frames > cfa4_midi::MAX_RENDER_FRAMES {
        return Err(bad(cmd, "the score is longer than ten minutes"));
    }
    let instrument = str_p(p, "instrument").filter(|i| !i.is_empty());
    let audio = match instrument {
        Some(library) if is_plugin(library) => {
            let host = cfa4_plugin_host_client::Host::locate().ok_or_else(|| bad(cmd, "the plugin host is not installed"))?;
            let plugin = str_p(p, "plugin").filter(|i| !i.is_empty());
            let preset = match str_p(p, "preset").filter(|i| !i.is_empty()) {
                Some(file) => Some(read_preset(Path::new(file)).map_err(|e| bad(cmd, e))?),
                None => None,
            };
            host.render(Path::new(library), plugin, preset.as_deref(), &score, RENDER_RATE, frames).map_err(|e| bad(cmd, e.to_string()))?
        }
        Some(instrument) => {
            let bank: u16 = narrow(int(p, "bank", cmd)?.unwrap_or(0), "bank", cmd)?;
            let program: u16 = narrow(int(p, "program", cmd)?.unwrap_or(0), "program", cmd)?;
            let instrument = cfa4_midi::open_instrument(Path::new(instrument), bank, program).map_err(midi(cmd))?;
            BankSampler::new(instrument, RENDER_RATE).map_err(midi(cmd))?.render_offline(&score, frames).map_err(midi(cmd))?
        }
        None => BuiltinSynth::default_48k().render_offline(&score, frames).map_err(midi(cmd))?,
    };
    let bytes = cfa4_midi::write_wav(&audio).map_err(midi(cmd))?;
    cfa4_format::atomic_write(path, &bytes).map_err(|e| bad(cmd, e.to_string()))?;
    Ok(json!({"path": path.display().to_string(), "frames": frames, "sampleRate": RENDER_RATE}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: has_seq,
        run,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    };
    let q = |id, label, params, run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: has_seq,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        q("score.get", "Get Score", "{}", get),
        q("score.plugins", "List Instrument Plugins", "{}", plugins),
        c("score.new", "New Score", r#"{"title":str?}"#, new_score),
        c("score.delete", "Delete Score", "{}", delete),
        c("score.track.add", "Add Score Track", r#"{"name":str?,"channel":0..15?}"#, track_add),
        c("score.track.remove", "Remove Score Track", r#"{"track":n}"#, track_remove),
        c("score.note.add", "Add Note", r#"{"track":n,"pitch":0..127,"start":ticks,"duration":ticks,"velocity":1..127?,"channel":0..15?}"#, note_add),
        c("score.note.edit", "Edit Note", r#"{"track":n,"index":n,"pitch":n?,"velocity":n?,"start":ticks?,"duration":ticks?}"#, note_edit),
        c("score.note.delete", "Delete Note", r#"{"track":n,"index":n}"#, note_delete),
        c("score.recordTake", "Record MIDI", r#"{"track":n,"at":ticks,"end":ns,"events":[[ns,status,data1,data2]],"sequence":id?}"#, record_take),
        c(
            "score.event.add",
            "Add MIDI Event",
            r#"{"track":n,"kind":"cc"|"bend"|"pressure","at":ticks,"value":n,"controller":0..127?,"key":0..127?}"#,
            event_add,
        ),
        c("score.event.edit", "Edit MIDI Event", r#"{"track":n,"kind":str,"index":n,"at":ticks?,"value":n?}"#, event_edit),
        c("score.event.delete", "Delete MIDI Event", r#"{"track":n,"kind":str,"index":n}"#, event_delete),
        c("score.humanize", "Humanize Score", r#"{"track":n,"timing":ticks?,"velocity":0..127?,"seed":n?}"#, humanize),
        c("score.quantize", "Quantize Score", r#"{"grid":ticks,"strength":0..100?}"#, quantize),
        c("score.transpose", "Transpose Score", r#"{"semitones":n}"#, transpose),
        c("score.setTempo", "Set Tempo", r#"{"bpm":10..1000,"at":ticks?}"#, set_tempo),
        c("score.hitPoint.add", "Add Hit Point", r#"{"id":str,"video":ticks,"bar":n,"beat":n?}"#, hit_point_add),
        c("score.hitPoint.move", "Move Hit Point", r#"{"id":str,"video":ticks}"#, hit_point_move),
        c("score.hitPoint.remove", "Remove Hit Point", r#"{"id":str}"#, hit_point_remove),
        c("score.hitPoint.align", "Align Tempo to Hit Points", "{}", hit_point_align),
        c("score.import", "Import Score", r#"{"path":str}"#, import),
        q("score.export", "Export Score", r#"{"path":str}"#, export),
        q("score.render", "Render Score Audio", r#"{"path":str,"instrument":str?,"plugin":str?,"preset":str?,"bank":n?,"program":n?}"#, render),
    ]
}
