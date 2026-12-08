//! `cfa4-cli binaural`: a file's sound through the headphone monitor's renderer, written as a
//! binaural stereo WAV (`docs/plans/CFA4-BINAURAL-MONITOR-001.md` §3.5, B-05). It runs the same
//! `audio.render {monitor}` path as the Source monitor, block by block, so a file made here is the
//! sound the monitor plays for the same settings.

use crate::serve_monitor;
use cfa4_engine::Session;
use cfa4_export::SampleFormat;
use serde_json::{Value, json};

/// Output sample rate (the monitor's HRTF sets are made for it).
const RATE: u32 = 48_000;
/// Frames per `audio.render` block (one second).
const BLOCK: usize = 48_000;
/// Longest sound this command renders, so the file is built in memory safely (about 1.5 hours).
const MAX_FRAMES: i64 = 1 << 28;

/// The `monitor` object of the render requests for the command line options.
pub fn monitor_params(hrtf: Option<&str>, room: Option<f64>, lfe_db: Option<f64>) -> Value {
    let mut m = json!({"mode": "binaural"});
    if let Some(h) = hrtf {
        m["hrtf"] = json!(h);
    }
    if let Some(r) = room {
        m["room"] = json!(r);
    }
    if let Some(l) = lfe_db {
        m["lfe_db"] = json!(l);
    }
    m
}

/// Renders `input` (any file with sound) to `output` (WAV, 32-bit float, two ears).
pub fn run(s: &mut Session, input: &str, output: &str, monitor: Value) -> Result<String, String> {
    let wanted = serve_monitor::parse(&json!({"monitor": monitor}))?.ok_or("binaural: the monitor mode must be binaural")?;
    let r = s.execute("file.import", json!({"paths": [input]})).map_err(|e| e.to_string())?;
    let item = r["items"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_u64)
        .ok_or_else(|| r["errors"].as_array().and_then(|e| e.first()).and_then(Value::as_str).unwrap_or("nothing was imported").to_string())?;
    let it = s.project.item(cfa4_project::ItemId(item)).ok_or("the imported item is missing")?;
    if !it.has_audio() {
        return Err(format!("{input} has no sound"));
    }
    let total = it.duration().to_units_floor(i64::from(RATE));
    if !(1..=MAX_FRAMES).contains(&total) {
        return Err(format!("{input}: the sound is empty or too long ({total} frames)"));
    }
    if !serve_monitor::wait_for(&wanted.set, RATE, 120) {
        return Err("binaural: the HRTF set did not load in time".into());
    }
    let mut interleaved: Vec<f32> = Vec::with_capacity(usize::try_from(total).unwrap_or(0).saturating_mul(2));
    let mut set_name = String::new();
    let mut start = 0_i64;
    while start < total {
        let frames = usize::try_from(total - start).unwrap_or(BLOCK).min(BLOCK);
        let p = json!({"target": "source", "item": item, "start": start, "frames": frames, "sampleRate": RATE, "monitor": monitor});
        let (meta, bytes) = crate::serve::render_audio(s, &p)?;
        let m = &meta["monitor"];
        if m["mode"] != json!("binaural") {
            return Err(format!("binaural: this sound cannot be rendered to headphones: {m}"));
        }
        if meta["channels"] != json!(2) {
            return Err("binaural: the renderer did not return two channels".into());
        }
        if let Some(n) = m["set"].as_str() {
            set_name = n.to_owned();
        }
        interleaved.extend(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
        start += i64::try_from(frames).unwrap_or(i64::MAX);
    }
    let wav = cfa4_export::write_wav(&interleaved, 2, RATE, SampleFormat::Float32)?;
    let note = format!("binaural, HRTF: {}", if set_name.is_empty() { "builtin" } else { &set_name });
    let wav = with_comment(wav, &note)?;
    std::fs::write(output, wav).map_err(|e| format!("{output}: {e}"))?;
    Ok(note)
}

/// `wav` with a `LIST`/`INFO` chunk holding `ICMT` = `text` appended after its data, and the RIFF
/// size corrected. RF64 files (over 4 GiB) are not produced here, so anything but RIFF is refused.
fn with_comment(mut wav: Vec<u8>, text: &str) -> Result<Vec<u8>, String> {
    if wav.get(..4) != Some(b"RIFF") {
        return Err("binaural: the WAV file is too long to describe".into());
    }
    let mut value = text.as_bytes().to_vec();
    value.push(0);
    if value.len() % 2 == 1 {
        value.push(0);
    }
    let icmt_len = u32::try_from(value.len()).map_err(|_| "comment too long")?;
    let mut info = b"INFO".to_vec();
    info.extend_from_slice(b"ICMT");
    info.extend_from_slice(&icmt_len.to_le_bytes());
    info.extend_from_slice(&value);
    let info_len = u32::try_from(info.len()).map_err(|_| "comment too long")?;
    if wav.len() % 2 == 1 {
        wav.push(0);
    }
    wav.extend_from_slice(b"LIST");
    wav.extend_from_slice(&info_len.to_le_bytes());
    wav.extend_from_slice(&info);
    let riff = u32::try_from(wav.len() - 8).map_err(|_| "binaural: the WAV file is too long")?;
    wav[4..8].copy_from_slice(&riff.to_le_bytes());
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monitor_object_carries_only_the_given_options() {
        assert_eq!(monitor_params(None, None, None), json!({"mode": "binaural"}));
        assert_eq!(monitor_params(Some("builtin"), Some(0.5), Some(-6.0)), json!({"mode": "binaural", "hrtf": "builtin", "room": 0.5, "lfe_db": -6.0}));
    }

    #[test]
    fn the_comment_chunk_keeps_the_wav_valid() {
        let wav = cfa4_export::write_wav(&[0.0, 0.1, 0.2, 0.3], 2, RATE, SampleFormat::Float32).expect("wav");
        let n = wav.len();
        let out = with_comment(wav, "binaural, HRTF: x").expect("comment");
        assert_eq!(u32::from_le_bytes([out[4], out[5], out[6], out[7]]) as usize, out.len() - 8);
        assert!(out.len() > n);
        assert!(out.windows(4).any(|w| w == b"ICMT"));
        assert_eq!(out.len() % 2, 0);
    }
}
