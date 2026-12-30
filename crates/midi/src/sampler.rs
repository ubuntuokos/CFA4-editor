// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! SF2/SFZ instrument descriptors, SHA-256 checks, and an offline sampler contract.

use std::fs;
use std::path::{Path, PathBuf};

use cfa4_time::Tick;
use sha2::{Digest, Sha256};

use crate::automation::Automation;
use crate::error::MidiError;
use crate::limits::{DEFAULT_SAMPLE_RATE, MAX_BANK_BYTES, SUPPORTED_SAMPLE_RATES};
use crate::score::ScoreDocument;

/// Planar 32-bit float audio (D8).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanarAudio {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

/// Bank container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BankFormat {
    Sf2,
    Sfz,
}

/// One named preset inside a bank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetInfo {
    pub name: String,
    pub bank: u16,
    pub program: u16,
}

/// Local instrument bank after a successful digest check. Nothing is downloaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstrumentDescriptor {
    pub path: PathBuf,
    pub format: BankFormat,
    pub sha256: String,
    pub name: String,
    pub presets: Vec<PresetInfo>,
}

/// Offline renderer: score in, planar `f32` out.
pub trait SamplerEngine {
    fn sample_rate(&self) -> u32;
    fn render_offline(&mut self, score: &ScoreDocument, frames: usize) -> Result<PlanarAudio, MidiError>;
}

/// Load a local SF2 or SFZ file. `expected_sha256` is lowercase hex when present.
/// Remote URLs are refused (R4.7).
pub fn load_instrument(path: &Path, expected_sha256: Option<&str>) -> Result<InstrumentDescriptor, MidiError> {
    reject_remote(path)?;
    let meta = fs::symlink_metadata(path).map_err(|e| MidiError::Io(e.to_string()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(MidiError::Bank("path is not a regular file".into()));
    }
    if meta.len() > MAX_BANK_BYTES {
        return Err(MidiError::Bank(format!("bank larger than {MAX_BANK_BYTES} bytes")));
    }
    let bytes = fs::read(path).map_err(|e| MidiError::Io(e.to_string()))?;
    let digest = sha256_hex(&bytes);
    if let Some(expected) = expected_sha256
        && !digest.eq_ignore_ascii_case(expected.trim())
    {
        return Err(MidiError::Bank("SHA-256 mismatch".into()));
    }
    let format = detect_format(path, &bytes)?;
    let (name, presets) = match format {
        BankFormat::Sf2 => parse_sf2(&bytes)?,
        BankFormat::Sfz => parse_sfz(&bytes)?,
    };
    Ok(InstrumentDescriptor { path: path.to_path_buf(), format, sha256: digest, name, presets })
}

/// SHA-256 lowercase hex of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn reject_remote(path: &Path) -> Result<(), MidiError> {
    let s = path.to_string_lossy();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp://") {
        return Err(MidiError::RemoteFetch(s.into_owned()));
    }
    Ok(())
}

fn detect_format(path: &Path, bytes: &[u8]) -> Result<BankFormat, MidiError> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "sf2" || bytes.starts_with(b"RIFF") {
        return Ok(BankFormat::Sf2);
    }
    if ext == "sfz" {
        return Ok(BankFormat::Sfz);
    }
    Err(MidiError::Bank("file is neither SF2 nor SFZ".into()))
}

fn parse_sf2(bytes: &[u8]) -> Result<(String, Vec<PresetInfo>), MidiError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"sfbk" {
        return Err(MidiError::invalid("SF2", "not a RIFF sfbk"));
    }
    let mut name = String::from("SoundFont");
    let mut presets = Vec::new();
    walk_riff(bytes, 12, bytes.len(), &mut name, &mut presets)?;
    if presets.is_empty() {
        presets.push(PresetInfo { name: name.clone(), bank: 0, program: 0 });
    }
    Ok((name, presets))
}

fn walk_riff(bytes: &[u8], mut pos: usize, end: usize, name: &mut String, presets: &mut Vec<PresetInfo>) -> Result<(), MidiError> {
    while pos + 8 <= end {
        let id = bytes.get(pos..pos + 4).ok_or(MidiError::Truncated { offset: pos })?;
        let size = u32::from_le_bytes(copy4(bytes, pos + 4)?) as usize;
        let data_at = pos + 8;
        let data_end = data_at.checked_add(size).ok_or_else(|| MidiError::invalid("SF2", "chunk overflow"))?;
        if data_end > end {
            return Err(MidiError::Truncated { offset: data_at });
        }
        if id == b"LIST" {
            if size >= 4 {
                walk_riff(bytes, data_at + 4, data_end, name, presets)?;
            }
        } else if id == b"INAM" {
            *name = c_string(bytes.get(data_at..data_end).unwrap_or(&[]));
        } else if id == b"phdr" {
            parse_phdr(bytes.get(data_at..data_end).unwrap_or(&[]), presets)?;
        }
        pos = data_end + (size & 1); // word align
    }
    Ok(())
}

fn parse_phdr(data: &[u8], presets: &mut Vec<PresetInfo>) -> Result<(), MidiError> {
    // 38-byte records; last is the terminal EOP preset.
    if data.len() < 38 || !data.len().is_multiple_of(38) {
        return Err(MidiError::invalid("SF2 phdr", "record size"));
    }
    let count = data.len() / 38;
    for i in 0..count.saturating_sub(1) {
        let rec = data.get(i * 38..(i + 1) * 38).ok_or(MidiError::Truncated { offset: i * 38 })?;
        let pname = c_string(rec.get(0..20).unwrap_or(&[]));
        let program = u16::from_le_bytes([rec[20], rec[21]]);
        let bank = u16::from_le_bytes([rec[22], rec[23]]);
        presets.push(PresetInfo { name: pname, bank, program });
    }
    Ok(())
}

fn parse_sfz(bytes: &[u8]) -> Result<(String, Vec<PresetInfo>), MidiError> {
    let text = std::str::from_utf8(bytes).map_err(|_| MidiError::invalid("SFZ", "not UTF-8"))?;
    let mut name = String::from("SFZ");
    let mut presets = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#define") {
            let _ = rest;
        }
        if (line.eq_ignore_ascii_case("<group>") || line.to_ascii_lowercase().starts_with("<region>")) && presets.is_empty() {
            presets.push(PresetInfo { name: name.clone(), bank: 0, program: 0 });
        }
        if let Some(v) = opcode(line, "name") {
            name = v;
        }
    }
    if presets.is_empty() {
        presets.push(PresetInfo { name: name.clone(), bank: 0, program: 0 });
    }
    Ok((name, presets))
}

fn opcode(line: &str, key: &str) -> Option<String> {
    for part in line.split_whitespace() {
        if let Some((k, v)) = part.split_once('=')
            && k.eq_ignore_ascii_case(key)
        {
            return Some(v.trim_matches('"').to_string());
        }
    }
    None
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(bytes.get(..end).unwrap_or(&[])).trim().to_string()
}

fn copy4(bytes: &[u8], at: usize) -> Result<[u8; 4], MidiError> {
    let s = bytes.get(at..at + 4).ok_or(MidiError::Truncated { offset: at })?;
    Ok([s[0], s[1], s[2], s[3]])
}

/// Built-in deterministic oscillator synth for AI-free preview and tests.
#[derive(Clone, Debug)]
pub struct BuiltinSynth {
    sample_rate: u32,
}

impl BuiltinSynth {
    pub fn new(sample_rate: u32) -> Result<Self, MidiError> {
        if !SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
            return Err(MidiError::range("sample rate", sample_rate.to_string()));
        }
        Ok(Self { sample_rate })
    }

    pub fn default_48k() -> Self {
        Self { sample_rate: DEFAULT_SAMPLE_RATE }
    }
}

impl SamplerEngine for BuiltinSynth {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn render_offline(&mut self, score: &ScoreDocument, frames: usize) -> Result<PlanarAudio, MidiError> {
        score.validate()?;
        if frames > 48_000 * 60 * 10 {
            return Err(MidiError::range("render frames", frames.to_string()));
        }
        let mut left = vec![0.0f32; frames];
        let mut right = vec![0.0f32; frames];
        let sr = self.sample_rate as i64;
        let limit = crate::bank::MAX_VOICE_FRAMES;
        let mut work = 0u64;
        let automation = Automation::new(score, self.sample_rate);
        for track in &score.tracks {
            for note in &track.notes {
                let start = tick_to_frame(note.start, sr);
                let end = i64::try_from(automation.release(note, self.sample_rate)).unwrap_or(i64::MAX);
                if start >= frames as i64 {
                    continue;
                }
                let freq = midi_hz(note.pitch);
                let amp = f32::from(note.velocity) / 127.0 * 0.2;
                let from = start.max(0) as usize;
                let to = end.min(frames as i64).max(0) as usize;
                work += to.saturating_sub(from) as u64;
                if work > limit {
                    return Err(MidiError::range("score", "too many notes sounding to render"));
                }
                let mut channel = automation.voice(note.channel, from);
                let mut phase = 0.0f64;
                for i in from..to {
                    let (left_level, right_level, ratio) = channel.at(i);
                    let env = envelope(i - from, to.saturating_sub(from));
                    let sample = amp * env * (std::f64::consts::TAU * phase).sin() as f32;
                    phase = (phase + f64::from(freq) * ratio / f64::from(self.sample_rate)).fract();
                    if let Some(l) = left.get_mut(i) {
                        *l += sample * left_level;
                    }
                    if let Some(r) = right.get_mut(i) {
                        *r += sample * right_level;
                    }
                }
            }
        }
        for s in left.iter_mut().chain(right.iter_mut()) {
            if !s.is_finite() {
                *s = 0.0;
            } else {
                *s = s.clamp(-1.0, 1.0);
            }
        }
        Ok(PlanarAudio { sample_rate: self.sample_rate, channels: vec![left, right] })
    }
}

fn tick_to_frame(at: Tick, sample_rate: i64) -> i64 {
    at.to_units_floor(sample_rate)
}

fn midi_hz(pitch: u8) -> f32 {
    440.0 * (2.0f32).powf((f32::from(pitch) - 69.0) / 12.0)
}

fn envelope(i: usize, len: usize) -> f32 {
    if len == 0 {
        return 0.0;
    }
    let attack = (len / 20).max(1);
    let release = (len / 10).max(1);
    if i < attack {
        i as f32 / attack as f32
    } else if i + release > len {
        (len - i) as f32 / release as f32
    } else {
        1.0
    }
}

/// Energy of a planar buffer (sum of squares). Used by tests and QC.
pub fn planar_energy(audio: &PlanarAudio) -> f64 {
    let mut e = 0.0f64;
    for ch in &audio.channels {
        for s in ch {
            e += f64::from(*s) * f64::from(*s);
        }
    }
    e
}

/// True when every sample is finite.
pub fn planar_is_finite(audio: &PlanarAudio) -> bool {
    audio.channels.iter().all(|ch| ch.iter().all(|s| s.is_finite()))
}
