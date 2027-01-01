// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! SF2 (SoundFont 2.04, public specification) and SFZ sample playback, offline.
//!
//! Played: key and velocity ranges, root key, tuning, attenuation, pan, sample loops, volume
//! envelope attack and release, and the channel automation of `automation`. Not played: filters, LFOs, modulators, other envelope stages.
//! Every file is local; nothing is downloaded (R4.7).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path};
use std::sync::Arc;

use crate::automation::Automation;
use crate::error::MidiError;
use crate::limits::{MAX_BANK_BYTES, SUPPORTED_SAMPLE_RATES};
use crate::sampler::{PlanarAudio, SamplerEngine};
use crate::score::ScoreDocument;

/// Zone count cap of one loaded preset or SFZ file.
pub const MAX_ZONES: usize = 16_384;
/// Longest render: ten minutes at 48 kHz.
pub const MAX_RENDER_FRAMES: usize = 48_000 * 60 * 10;
/// Cap of the summed length of all sounding voices, so a dense score cannot run for hours.
pub(crate) const MAX_VOICE_FRAMES: u64 = MAX_RENDER_FRAMES as u64 * 64;

/// One sample mapped to a key and velocity range.
#[derive(Clone, Debug)]
pub struct Zone {
    pub keys: (u8, u8),
    pub velocities: (u8, u8),
    pub root_key: u8,
    /// Added to the played pitch, in cents.
    pub cents: f32,
    /// Linear.
    pub gain: f32,
    /// -1 (left) … 1 (right).
    pub pan: f32,
    pub attack_seconds: f32,
    pub release_seconds: f32,
    pub sample_rate: u32,
    pub data: Arc<[f32]>,
    /// Frames repeated while the note is held: `start..end`.
    pub loop_range: Option<(usize, usize)>,
}

/// The playable part of an instrument bank.
#[derive(Clone, Debug, Default)]
pub struct Instrument {
    pub zones: Vec<Zone>,
}

fn bad(detail: impl Into<String>) -> MidiError {
    MidiError::Bank(detail.into())
}

fn read_capped(path: &Path, budget: &mut u64) -> Result<Vec<u8>, MidiError> {
    let io = |e: std::io::Error| MidiError::Io(e.to_string());
    if !std::fs::metadata(path).map_err(io)?.is_file() {
        return Err(bad("not a regular file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(io)?.take(*budget + 1).read_to_end(&mut bytes).map_err(io)?;
    *budget = budget.checked_sub(bytes.len() as u64).ok_or_else(|| bad("the instrument is too large"))?;
    Ok(bytes)
}

/// Loads preset `bank`:`program` of an SF2 file, or a whole SFZ file (both numbers ignored).
pub fn open_instrument(path: &Path, bank: u16, program: u16) -> Result<Instrument, MidiError> {
    let mut budget = MAX_BANK_BYTES;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let instrument = match extension.as_str() {
        "sf2" => sf2(&read_capped(path, &mut budget)?, bank, program)?,
        "sfz" => {
            let bytes = read_capped(path, &mut budget)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| bad("SFZ must be UTF-8"))?;
            sfz(text, path.parent().unwrap_or(Path::new(".")), &mut budget)?
        }
        _ => return Err(bad("the file must be .sf2 or .sfz")),
    };
    if instrument.zones.is_empty() {
        return Err(bad("no playable zone"));
    }
    Ok(instrument)
}

// ----- SF2 -----

fn u16_at(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2).and_then(|s| s.try_into().ok()).map_or(0, u16::from_le_bytes)
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).and_then(|s| s.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// The chunks of the file by id; LIST contents are flattened.
fn chunks<'a>(data: &'a [u8], depth: usize, out: &mut HashMap<[u8; 4], &'a [u8]>) -> Result<(), MidiError> {
    let mut at = 0usize;
    while data.len().saturating_sub(at) >= 8 {
        let id: [u8; 4] = data.get(at..at + 4).and_then(|s| s.try_into().ok()).unwrap_or_default();
        let size = u32_at(data, at + 4) as usize;
        let body = (at + 8).checked_add(size).and_then(|end| data.get(at + 8..end)).ok_or_else(|| bad("SF2 chunk is cut off"))?;
        if &id == b"LIST" {
            if depth < 4 {
                chunks(body.get(4..).unwrap_or_default(), depth + 1, out)?;
            }
        } else {
            out.insert(id, body);
        }
        at = at + 8 + size + (size & 1);
    }
    Ok(())
}

type Generators = HashMap<u16, u16>;

/// The generator sets of the bags `from..to`. A first bag without the terminal generator is the
/// global zone: its values are the defaults of the others.
fn zones_of(bags: &[u8], gens: &[u8], from: usize, to: usize, terminal: u16) -> Result<Vec<Generators>, MidiError> {
    if to < from || to - from > MAX_ZONES || (to + 1) * 4 > bags.len() {
        return Err(bad("SF2 bag index"));
    }
    let mut global = Generators::new();
    let mut out = Vec::new();
    for bag in from..to {
        let first = usize::from(u16_at(bags, bag * 4));
        let last = usize::from(u16_at(bags, (bag + 1) * 4));
        if last < first || last * 4 > gens.len() {
            return Err(bad("SF2 generator index"));
        }
        let mut set = global.clone();
        for g in first..last {
            set.insert(u16_at(gens, g * 4), u16_at(gens, g * 4 + 2));
        }
        if set.contains_key(&terminal) {
            out.push(set);
        } else if bag == from {
            global = set;
        }
    }
    Ok(out)
}

fn signed(set: &Generators, id: u16) -> f32 {
    set.get(&id).map_or(0.0, |v| f32::from(*v as i16))
}

fn range(set: &Generators, id: u16) -> (u8, u8) {
    set.get(&id).map_or((0, 127), |v| ((*v & 0xff) as u8, (*v >> 8) as u8))
}

fn seconds(set: &Generators, id: u16) -> f32 {
    // timecents; the default -12000 is about one millisecond
    set.get(&id).map_or(0.001, |v| (f32::from(*v as i16) / 1200.0).exp2().clamp(0.001, 30.0))
}

const PAN: u16 = 17;
const ATTACK: u16 = 34;
const RELEASE: u16 = 38;
const INSTRUMENT: u16 = 41;
const KEY_RANGE: u16 = 43;
const VEL_RANGE: u16 = 44;
const ATTENUATION: u16 = 48;
const COARSE_TUNE: u16 = 51;
const FINE_TUNE: u16 = 52;
const SAMPLE_ID: u16 = 53;
const SAMPLE_MODES: u16 = 54;
const ROOT_KEY: u16 = 58;

fn sf2(bytes: &[u8], bank: u16, program: u16) -> Result<Instrument, MidiError> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"sfbk") {
        return Err(bad("not a SoundFont"));
    }
    let mut map = HashMap::new();
    chunks(bytes.get(12..).unwrap_or_default(), 0, &mut map)?;
    let get = |id: &[u8; 4]| map.get(id).copied().ok_or_else(|| bad(format!("SF2 lacks {}", String::from_utf8_lossy(id))));
    let (phdr, pbag, pgen) = (get(b"phdr")?, get(b"pbag")?, get(b"pgen")?);
    let (inst, ibag, igen) = (get(b"inst")?, get(b"ibag")?, get(b"igen")?);
    let (shdr, smpl) = (get(b"shdr")?, get(b"smpl")?);
    // the last preset record only ends the list
    let preset = (0..(phdr.len() / 38).saturating_sub(1))
        .find(|i| u16_at(phdr, i * 38 + 20) == program && u16_at(phdr, i * 38 + 22) == bank)
        .ok_or_else(|| bad(format!("no preset {bank}:{program}")))?;
    let preset_zones = zones_of(pbag, pgen, usize::from(u16_at(phdr, preset * 38 + 24)), usize::from(u16_at(phdr, preset * 38 + 62)), INSTRUMENT)?;
    let mut samples: HashMap<(usize, usize), Arc<[f32]>> = HashMap::new();
    let mut decoded = 0u64;
    let mut out = Instrument::default();
    for outer in preset_zones {
        let number = usize::from(outer.get(&INSTRUMENT).copied().unwrap_or(0));
        if (number + 2) * 22 > inst.len() {
            return Err(bad("SF2 instrument index"));
        }
        let zones = zones_of(ibag, igen, usize::from(u16_at(inst, number * 22 + 20)), usize::from(u16_at(inst, number * 22 + 42)), SAMPLE_ID)?;
        for zone in zones {
            let header = usize::from(zone.get(&SAMPLE_ID).copied().unwrap_or(0)) * 46;
            if header + 46 > shdr.len() {
                return Err(bad("SF2 sample index"));
            }
            let start = u32_at(shdr, header + 20) as usize;
            let end = u32_at(shdr, header + 24) as usize;
            let rate = u32_at(shdr, header + 36);
            if end <= start || end.checked_mul(2).is_none_or(|e| e > smpl.len()) || !(100..=384_000).contains(&rate) {
                return Err(bad("SF2 sample header"));
            }
            let keys = intersect(range(&zone, KEY_RANGE), range(&outer, KEY_RANGE));
            let velocities = intersect(range(&zone, VEL_RANGE), range(&outer, VEL_RANGE));
            let (Some(keys), Some(velocities)) = (keys, velocities) else { continue };
            if out.zones.len() >= MAX_ZONES {
                return Err(bad("too many zones"));
            }
            let data = match samples.get(&(start, end)) {
                Some(data) => data.clone(),
                None => {
                    decoded += (end - start) as u64 * 4;
                    if decoded > MAX_BANK_BYTES * 2 {
                        return Err(bad("the preset is too large"));
                    }
                    let data: Arc<[f32]> = smpl
                        .get(start * 2..end * 2)
                        .unwrap_or_default()
                        .chunks_exact(2)
                        .map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0)
                        .collect();
                    samples.insert((start, end), data.clone());
                    data
                }
            };
            let loop_start = (u32_at(shdr, header + 28) as usize).saturating_sub(start);
            let loop_end = (u32_at(shdr, header + 32) as usize).saturating_sub(start);
            let looped = matches!(zone.get(&SAMPLE_MODES).copied().unwrap_or(0) & 3, 1 | 3);
            let original = shdr.get(header + 40).copied().unwrap_or(60);
            let root_key = match zone.get(&ROOT_KEY).map(|v| *v as i16) {
                Some(k @ 0..=127) => k as u8,
                _ if original <= 127 => original,
                _ => 60,
            };
            let correction = f32::from(shdr.get(header + 41).map_or(0, |b| *b as i8));
            let attenuation = (signed(&zone, ATTENUATION) + signed(&outer, ATTENUATION)).clamp(0.0, 1440.0);
            out.zones.push(Zone {
                keys,
                velocities,
                root_key,
                cents: (signed(&zone, COARSE_TUNE) + signed(&outer, COARSE_TUNE)) * 100.0 + signed(&zone, FINE_TUNE) + signed(&outer, FINE_TUNE) + correction,
                gain: 10f32.powf(-attenuation / 200.0),
                pan: ((signed(&zone, PAN) + signed(&outer, PAN)) / 500.0).clamp(-1.0, 1.0),
                attack_seconds: seconds(&zone, ATTACK),
                release_seconds: seconds(&zone, RELEASE),
                sample_rate: rate,
                loop_range: (looped && loop_start < loop_end && loop_end <= data.len()).then_some((loop_start, loop_end)),
                data,
            });
        }
    }
    Ok(out)
}

fn intersect(a: (u8, u8), b: (u8, u8)) -> Option<(u8, u8)> {
    let out = (a.0.max(b.0), a.1.min(b.1));
    (out.0 <= out.1).then_some(out)
}

// ----- SFZ -----

/// `name=value` pairs of a line; a value (a file name) may contain spaces.
fn opcodes(line: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for word in line.split_whitespace() {
        match word.split_once('=') {
            Some((k, v)) => out.push((k.to_ascii_lowercase(), v.to_string())),
            None => {
                if let Some(last) = out.last_mut() {
                    last.1.push(' ');
                    last.1.push_str(word);
                }
            }
        }
    }
    out
}

/// A key number, or a name such as `c#4` (c4 = 60).
fn key(text: &str) -> Option<u8> {
    if let Ok(n) = text.parse::<u8>() {
        return (n <= 127).then_some(n);
    }
    let lower = text.to_ascii_lowercase();
    let mut chars = lower.chars();
    let base = match chars.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, octave) = match rest.chars().next()? {
        '#' => (1, rest.get(1..)?),
        'b' => (-1, rest.get(1..)?),
        _ => (0, rest),
    };
    let octave: i32 = octave.parse().ok().filter(|o| (-1..=9).contains(o))?;
    u8::try_from((octave + 1) * 12 + base + shift).ok().filter(|n| *n <= 127)
}

fn number(set: &HashMap<String, String>, name: &str, default: f32) -> f32 {
    set.get(name).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(default)
}

fn sfz(text: &str, folder: &Path, budget: &mut u64) -> Result<Instrument, MidiError> {
    #[derive(PartialEq)]
    enum Section {
        Control,
        Global,
        Master,
        Group,
        Region,
        Other,
    }
    type Set = HashMap<String, String>;
    let mut section = Section::Other;
    let (mut control, mut global, mut master, mut group) = (Set::new(), Set::new(), Set::new(), Set::new());
    let mut regions: Vec<Set> = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("").trim();
        // headers and opcodes may share a line
        for (i, part) in line.split('<').enumerate() {
            let body = match part.split_once('>') {
                Some((header, rest)) if i > 0 => {
                    section = match header {
                        "control" => Section::Control,
                        "global" => Section::Global,
                        "master" => Section::Master,
                        "group" => Section::Group,
                        "region" => Section::Region,
                        _ => Section::Other,
                    };
                    match section {
                        Section::Master => (master, group) = (Set::new(), Set::new()),
                        Section::Group => group = Set::new(),
                        Section::Region => {
                            if regions.len() >= MAX_ZONES {
                                return Err(bad("too many regions"));
                            }
                            let mut region = global.clone();
                            region.extend(master.clone());
                            region.extend(group.clone());
                            regions.push(region);
                        }
                        _ => {}
                    }
                    rest
                }
                _ => part,
            };
            let target = match section {
                Section::Control => &mut control,
                Section::Global => &mut global,
                Section::Master => &mut master,
                Section::Group => &mut group,
                Section::Region => match regions.last_mut() {
                    Some(region) => region,
                    None => continue,
                },
                Section::Other => continue,
            };
            target.extend(opcodes(body));
        }
    }
    let base = control.get("default_path").cloned().unwrap_or_default();
    let mut files: HashMap<String, (u32, Arc<[f32]>)> = HashMap::new();
    let mut out = Instrument::default();
    for region in regions {
        let Some(sample) = region.get("sample") else { continue };
        if sample.starts_with('*') {
            continue; // a built-in oscillator, not a file
        }
        let name = format!("{base}{sample}").replace('\\', "/");
        // only files below the SFZ file's folder
        if !Path::new(&name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err(bad(format!("sample outside the instrument folder: {name}")));
        }
        let (rate, data) = match files.get(&name) {
            Some(found) => found.clone(),
            None => {
                let loaded = read_wav(&read_capped(&folder.join(&name), budget)?)?;
                files.insert(name.clone(), loaded.clone());
                loaded
            }
        };
        let single = region.get("key").and_then(|v| key(v));
        let named = |name: &str, default: u8| region.get(name).and_then(|v| key(v)).unwrap_or(default);
        let velocity = |name: &str, default: f32| number(&region, name, default).clamp(0.0, 127.0) as u8;
        let looped = matches!(region.get("loop_mode").map(String::as_str), Some("loop_continuous" | "loop_sustain"));
        let loop_start = number(&region, "loop_start", 0.0).max(0.0) as usize;
        let loop_end = region.get("loop_end").and_then(|v| v.parse::<usize>().ok()).map_or(data.len(), |e| e.saturating_add(1));
        out.zones.push(Zone {
            keys: (named("lokey", single.unwrap_or(0)), named("hikey", single.unwrap_or(127))),
            velocities: (velocity("lovel", 0.0), velocity("hivel", 127.0)),
            root_key: named("pitch_keycenter", single.unwrap_or(60)),
            cents: number(&region, "transpose", 0.0) * 100.0 + number(&region, "tune", 0.0),
            gain: 10f32.powf(number(&region, "volume", 0.0).clamp(-144.0, 24.0) / 20.0),
            pan: (number(&region, "pan", 0.0) / 100.0).clamp(-1.0, 1.0),
            attack_seconds: number(&region, "ampeg_attack", 0.001).clamp(0.001, 30.0),
            release_seconds: number(&region, "ampeg_release", 0.001).clamp(0.001, 30.0),
            sample_rate: rate,
            loop_range: (looped && loop_start < loop_end && loop_end <= data.len()).then_some((loop_start, loop_end)),
            data,
        });
    }
    Ok(out)
}

// ----- WAV -----

/// PCM 16/24/32 or float 32 WAV, mixed to mono.
fn read_wav(bytes: &[u8]) -> Result<(u32, Arc<[f32]>), MidiError> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(bad("samples must be WAV files"));
    }
    let mut map = HashMap::new();
    chunks(bytes.get(12..).unwrap_or_default(), 0, &mut map)?;
    let format = map.get(b"fmt ").copied().ok_or_else(|| bad("WAV without fmt"))?;
    let data = map.get(b"data").copied().ok_or_else(|| bad("WAV without data"))?;
    let mut tag = u16_at(format, 0);
    if tag == 0xfffe {
        tag = u16_at(format, 24); // WAVE_FORMAT_EXTENSIBLE
    }
    let channels = usize::from(u16_at(format, 2));
    let rate = u32_at(format, 4);
    let bits = u16_at(format, 14);
    if !(1..=16).contains(&channels) || !(100..=384_000).contains(&rate) {
        return Err(bad("WAV channel count or rate"));
    }
    let width = match (tag, bits) {
        (1, 16) => 2,
        (1, 24) => 3,
        (1 | 3, 32) => 4,
        _ => return Err(bad("WAV must be 16, 24 or 32-bit PCM, or 32-bit float")),
    };
    let samples: Arc<[f32]> = data
        .chunks_exact(width * channels)
        .map(|frame| {
            let sum: f32 = frame
                .chunks_exact(width)
                .map(|c| {
                    let mut le = [0u8; 4];
                    // left-aligned into 32 bits keeps the sign of the narrower widths
                    if let Some(tail) = le.get_mut(4 - c.len()..) {
                        tail.copy_from_slice(c);
                    }
                    if tag == 3 { f32::from_le_bytes(le) } else { i32::from_le_bytes(le) as f32 / 2_147_483_648.0 }
                })
                .sum();
            let v = sum / channels as f32;
            if v.is_finite() { v } else { 0.0 }
        })
        .collect();
    if samples.is_empty() {
        return Err(bad("empty WAV"));
    }
    Ok((rate, samples))
}

/// A stereo 32-bit float WAV file of rendered audio.
pub fn write_wav(audio: &PlanarAudio) -> Result<Vec<u8>, MidiError> {
    let channels = audio.channels.len();
    let frames = audio.channels.first().map_or(0, Vec::len);
    if !(1..=2).contains(&channels) || audio.channels.iter().any(|c| c.len() != frames) || frames > MAX_RENDER_FRAMES * 4 {
        return Err(bad("audio shape"));
    }
    let size = u32::try_from(frames * channels * 4).map_err(|_| bad("too long for WAV"))?;
    let mut out = Vec::with_capacity(size as usize + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(size + 36).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes());
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&audio.sample_rate.to_le_bytes());
    out.extend_from_slice(&(audio.sample_rate * channels as u32 * 4).to_le_bytes());
    out.extend_from_slice(&(channels as u16 * 4).to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&size.to_le_bytes());
    for i in 0..frames {
        for c in &audio.channels {
            out.extend_from_slice(&c.get(i).copied().unwrap_or(0.0).to_le_bytes());
        }
    }
    Ok(out)
}

// ----- playback -----

/// Plays a score on one loaded instrument.
#[derive(Clone, Debug)]
pub struct BankSampler {
    instrument: Instrument,
    sample_rate: u32,
}

impl BankSampler {
    pub fn new(instrument: Instrument, sample_rate: u32) -> Result<Self, MidiError> {
        if !SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
            return Err(MidiError::range("sample rate", sample_rate.to_string()));
        }
        Ok(Self { instrument, sample_rate })
    }
}

impl SamplerEngine for BankSampler {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn render_offline(&mut self, score: &ScoreDocument, frames: usize) -> Result<PlanarAudio, MidiError> {
        score.validate()?;
        if frames > MAX_RENDER_FRAMES {
            return Err(MidiError::range("render frames", frames.to_string()));
        }
        let mut left = vec![0.0f32; frames];
        let mut right = vec![0.0f32; frames];
        let sr = i64::from(self.sample_rate);
        let mut work = 0u64;
        let automation = Automation::new(score, self.sample_rate);
        for note in score.tracks.iter().flat_map(|t| &t.notes) {
            let start = usize::try_from(note.start.to_units_floor(sr)).unwrap_or(0);
            let held = automation.release(note, self.sample_rate).saturating_sub(start);
            if start >= frames || held == 0 {
                continue;
            }
            let matching = self
                .instrument
                .zones
                .iter()
                .filter(|z| (z.keys.0..=z.keys.1).contains(&note.pitch) && (z.velocities.0..=z.velocities.1).contains(&note.velocity));
            for zone in matching {
                let attack = ((zone.attack_seconds * self.sample_rate as f32) as usize).max(1);
                let release = ((zone.release_seconds * self.sample_rate as f32) as usize).max(1);
                let length = held.saturating_add(release).min(frames - start);
                work += length as u64;
                if work > MAX_VOICE_FRAMES {
                    return Err(MidiError::range("score", "too many notes sounding to render"));
                }
                let cents = (f32::from(note.pitch) - f32::from(zone.root_key)) * 100.0 + zone.cents;
                let step = f64::from((cents / 1200.0).exp2()) * f64::from(zone.sample_rate) / f64::from(self.sample_rate);
                let gain = zone.gain * (f32::from(note.velocity) / 127.0).powi(2) * 0.5;
                let (gain_left, gain_right) = (gain * (1.0 - zone.pan).min(1.0), gain * (1.0 + zone.pan).min(1.0));
                let mut position = 0.0f64;
                let mut channel = automation.voice(note.channel, start);
                // the level the note reached, where the release starts
                let peak = (held as f32 / attack as f32).min(1.0);
                for i in 0..length {
                    if let Some((from, to)) = zone.loop_range
                        && position >= to as f64
                    {
                        position = from as f64 + (position - from as f64) % (to - from) as f64;
                    }
                    let at = position as usize;
                    let Some(&a) = zone.data.get(at) else { break };
                    let b = zone.data.get(at + 1).copied().unwrap_or(a);
                    let envelope = if i < held { (i as f32 / attack as f32).min(1.0) } else { peak * (1.0 - (i - held) as f32 / release as f32).max(0.0) };
                    let value = (a + (b - a) * (position - at as f64) as f32) * envelope;
                    if let (Some(l), Some(r)) = (left.get_mut(start + i), right.get_mut(start + i)) {
                        let (left_level, right_level, ratio) = channel.at(start + i);
                        *l += value * gain_left * left_level;
                        *r += value * gain_right * right_level;
                        position += step * ratio;
                    }
                }
            }
        }
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        }
        Ok(PlanarAudio { sample_rate: self.sample_rate, channels: vec![left, right] })
    }
}
