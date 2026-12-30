//! `qc.generateCalibrationNoise` (CFA4-SMPTE-GAP-002 2.4, SG-U3): the SMPTE ST 2095-1 band-limited
//! pink calibration noise ([`cfa4_qc::pink2095`]) written to a 24-bit PCM WAV file. Nothing in the
//! project changes and nothing is imported into the media pool.

use std::path::Path;

use cfa4_qc::pink2095::{MAX_CHANNELS, MAX_SECONDS, ST2095_RMS_DBFS, pink_st2095_24bit};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, f64_p, str_p};
use crate::{EngineError, Result, Session};

const CMD: &str = "qc.generateCalibrationNoise";
/// Largest file this command writes (bounds the allocation, R2.4).
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// The generator rounds the length up to whole periods, at most this many seconds more than asked.
const PERIOD_SLACK_SECONDS: f64 = 11.0;

/// A 24-bit PCM WAV image of `mono` copied to `channels` identical channels.
fn wav_24bit(mono: &[i32], rate: u32, channels: u16) -> Vec<u8> {
    let block = u32::from(channels) * 3;
    let data_len = (mono.len() as u64 * u64::from(block)) as u32;
    let extensible = channels > 2;
    let fmt_len: u32 = if extensible { 40 } else { 16 };
    let mut w = Vec::with_capacity(data_len as usize + 68);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(4 + 8 + fmt_len + 8 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&fmt_len.to_le_bytes());
    w.extend_from_slice(&(if extensible { 0xFFFEu16 } else { 1u16 }).to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * block).to_le_bytes());
    w.extend_from_slice(&(block as u16).to_le_bytes());
    w.extend_from_slice(&24u16.to_le_bytes());
    if extensible {
        w.extend_from_slice(&22u16.to_le_bytes());
        w.extend_from_slice(&24u16.to_le_bytes());
        w.extend_from_slice(&0u32.to_le_bytes()); // no speaker positions assigned
        // KSDATAFORMAT_SUBTYPE_PCM
        w.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71]);
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for &v in mono {
        let b = v.to_le_bytes();
        for _ in 0..channels {
            w.extend_from_slice(&b[..3]);
        }
    }
    w
}

fn generate(s: &mut Session, p: &Value) -> Result<Value> {
    let rate = match p.get("rate") {
        None | Some(Value::Null) => 48_000,
        Some(v) => v.as_u64().filter(|r| matches!(r, 48_000 | 96_000)).ok_or_else(|| bad(CMD, "`rate` must be 48000 or 96000"))? as u32,
    };
    let channels = match p.get("channels") {
        None | Some(Value::Null) => 2,
        Some(v) => {
            v.as_u64().filter(|n| (1..=MAX_CHANNELS as u64).contains(n)).ok_or_else(|| bad(CMD, format!("`channels` must be 1 to {MAX_CHANNELS}")))? as usize
        }
    };
    let seconds = match p.get("seconds") {
        None | Some(Value::Null) => 20.0,
        Some(_) => f64_p(p, "seconds")
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= f64::from(MAX_SECONDS))
            .ok_or_else(|| bad(CMD, format!("`seconds` must be above 0 and at most {MAX_SECONDS}")))?,
    };
    let path = str_p(p, "path").filter(|x| !x.trim().is_empty()).ok_or_else(|| bad(CMD, "need `path`"))?;
    if Path::new(path).extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("wav")) {
        return Err(bad(CMD, "`path` must end in .wav"));
    }
    let overwrite = bool_p(p, "overwrite").unwrap_or(false);
    if Path::new(path).exists() && !overwrite {
        return Err(bad(CMD, format!("{path} exists; pass `overwrite: true` to replace it")));
    }
    let bytes = (f64::from(rate) * (seconds + PERIOD_SLACK_SECONDS)).ceil() as u64 * channels as u64 * 3;
    if bytes > MAX_FILE_BYTES {
        return Err(bad(CMD, format!("the file would be about {} MiB; the limit is {} MiB", bytes >> 20, MAX_FILE_BYTES >> 20)));
    }
    let mono = pink_st2095_24bit(rate, seconds as f32).ok_or_else(|| bad(CMD, "the generator refused these parameters"))?;
    let wav = wav_24bit(&mono, rate, channels as u16);
    s.services.write_file(path, &wav).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    Ok(json!({
        "path": path,
        "rate": rate,
        "channels": channels,
        "frames": mono.len(),
        "seconds": mono.len() as f64 / f64::from(rate),
        "bytes": wav.len(),
        "rmsDbfs": ST2095_RMS_DBFS,
    }))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Create Calibration Noise",
        menu: &[],
        shortcut: None,
        params: r#"{"path":str.wav,"rate":48000|96000=48000,"channels":n=2 (1-64),"seconds":s=20 (>0, at most 600),"overwrite":bool=false}"#,
        enabled: always,
        run: generate,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}
