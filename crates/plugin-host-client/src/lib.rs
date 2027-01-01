// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Renders a score through a CLAP or LV2 instrument in `cfa4-plugin-host`, one process per render
//! (CFA4-AUDIO-LAYER-MASTER-PLAN-001, chapter 16, H1). The plugin is foreign native code: a host
//! that is missing, crashes, hangs or prints garbage becomes an [`Error`]. No `unsafe`, and nothing
//! here loads a plugin.
//!
//! Protocol: one JSON [`Request`] line on stdin. The answer on stdout is [`MAGIC`], one JSON
//! [`Answer`] line and, on success, `frames` little-endian `f32` values of the left channel and then
//! of the right one. Whatever the plugin itself printed before [`MAGIC`] is ignored.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use cfa4_midi::{MAX_RENDER_FRAMES, PlanarAudio, ScoreDocument};
use serde::{Deserialize, Serialize};

/// Environment variable naming the host executable.
pub const HOST_ENV: &str = "CFA4_PLUGIN_HOST";
/// Where an installed CFA4 keeps the host.
pub const INSTALLED_HOST: &str = "/opt/cfa4/bin/cfa4-plugin-host";
/// Marks the start of the answer.
pub const MAGIC: &[u8] = b"\nCFA4PH1\n";
/// The most MIDI events one render may carry.
pub const MAX_EVENTS: usize = 400_000;
/// The most bytes a plugin may print on top of the audio before the host is killed.
const MAX_NOISE: u64 = 1024 * 1024;
/// Default time limit of one render.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// Address-space limit of the host process (`RLIMIT_AS`).
const ADDRESS_SPACE: u64 = 8 * 1024 * 1024 * 1024;
const PRLIMIT: &str = "/usr/bin/prlimit";

/// One render.
#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    /// The `.clap` file or the `.lv2` folder.
    pub path: PathBuf,
    /// The plugin's id (CLAP) or URI (LV2) inside it; the first instrument when absent.
    pub plugin: Option<String>,
    pub rate: u32,
    pub frames: usize,
    /// `(frame, status, data1, data2)`, sorted by frame.
    pub events: Vec<(u32, u8, u8, u8)>,
    /// The content of a preset file: a CLAP state, or an LV2 state/preset in Turtle.
    #[serde(default)]
    pub preset: Option<Vec<u8>>,
    /// List the instruments in `path` instead of rendering.
    #[serde(default)]
    pub list: bool,
}

/// The line after [`MAGIC`].
#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub error: Option<String>,
    /// The answer to [`Request::list`].
    #[serde(default)]
    pub plugins: Vec<PluginInfo>,
}

/// An instrument inside one file or bundle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    /// What `score.render` takes as `plugin`: the CLAP id or the LV2 URI.
    pub id: String,
    pub name: String,
}

/// An installed instrument found by [`Host::scan`].
#[derive(Clone, Debug, Serialize)]
pub struct Found {
    /// `clap` or `lv2`.
    pub format: &'static str,
    /// The `.clap` file or `.lv2` folder.
    pub path: PathBuf,
    pub id: String,
    pub name: String,
}

/// What [`Host::scan`] saw.
#[derive(Debug, Default, Serialize)]
pub struct Scan {
    pub plugins: Vec<Found>,
    /// Files and bundles that could not be read (crash, hang, not a plugin) or were not reached.
    pub failed: Vec<PathBuf>,
}

/// The largest preset file a render takes.
pub const MAX_PRESET: usize = 4 * 1024 * 1024;
/// The most files and bundles one scan opens, and the most instruments it reports.
const MAX_SCANNED: usize = 512;
const MAX_FOUND: usize = 2_000;
/// Time limits of a scan: one file or bundle, and all of them.
const SCAN_ITEM: Duration = Duration::from_secs(20);
const SCAN_TOTAL: Duration = Duration::from_secs(60);

/// Where CLAP and LV2 plugins live: `CLAP_PATH` / `LV2_PATH`, or the standard folders.
pub fn default_dirs() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dirs = |variable: &str, personal: &str, system: &[&str]| match std::env::var_os(variable) {
        Some(value) => std::env::split_paths(&value).filter(|p| p.is_absolute()).collect(),
        None => home.iter().map(|h| h.join(personal)).chain(system.iter().map(PathBuf::from)).collect(),
    };
    (
        dirs("CLAP_PATH", ".clap", &["/usr/lib/clap", "/usr/local/lib/clap"]),
        dirs("LV2_PATH", ".lv2", &["/usr/lib/lv2", "/usr/local/lib/lv2", "/usr/lib/x86_64-linux-gnu/lv2"]),
    )
}

/// The entries of `dir` with `extension`, looking `depth` folders further down, up to the scan cap.
fn entries(dir: &Path, extension: &str, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = read.take(4 * MAX_SCANNED).filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_SCANNED {
            return;
        }
        if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
            out.push(path);
        } else if depth > 0 && path.is_dir() {
            entries(&path, extension, depth - 1, out);
        }
    }
}

/// Why a render failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the plugin host is not available")]
    Unavailable,
    #[error("cannot start the plugin host: {0}")]
    Spawn(String),
    #[error("the plugin crashed or the host failed: {0}")]
    Crashed(String),
    #[error("the plugin ran past the time limit")]
    Timeout,
    #[error("the plugin printed too much")]
    TooMuchOutput,
    /// The host's own message (bad file, no such plugin, confinement not possible).
    #[error("{0}")]
    Refused(String),
}

/// The MIDI events of `score` at `rate`: at one frame note-offs come first, then controllers, then
/// note-ons.
pub fn events(score: &ScoreDocument, rate: u32) -> Vec<(u32, u8, u8, u8)> {
    let frame = |at: cfa4_time::Tick| u32::try_from(at.to_units_floor(i64::from(rate))).unwrap_or(u32::MAX);
    let mut out: Vec<(u32, u8, (u32, u8, u8, u8))> = Vec::new();
    for track in &score.tracks {
        for note in &track.notes {
            let channel = note.channel & 0x0f;
            out.push((frame(note.start), 2, (frame(note.start), 0x90 | channel, note.pitch, note.velocity)));
            out.push((frame(note.end()), 0, (frame(note.end()), 0x80 | channel, note.pitch, 0)));
        }
        for cc in &track.controls {
            out.push((frame(cc.at), 1, (frame(cc.at), 0xb0 | (cc.channel & 0x0f), cc.controller, cc.value)));
        }
        for bend in &track.bends {
            let raw = (i32::from(bend.value) + 8192).clamp(0, 16383);
            let (low, high) = ((raw & 0x7f) as u8, (raw >> 7) as u8);
            out.push((frame(bend.at), 1, (frame(bend.at), 0xe0 | (bend.channel & 0x0f), low, high)));
        }
        for p in &track.pressures {
            let event = match p.key {
                Some(key) => (frame(p.at), 0xa0 | (p.channel & 0x0f), key, p.value),
                None => (frame(p.at), 0xd0 | (p.channel & 0x0f), p.value, 0),
            };
            out.push((frame(p.at), 1, event));
        }
    }
    out.sort_by_key(|(at, order, _)| (*at, *order));
    out.into_iter().map(|(_, _, event)| event).collect()
}

/// The host executable and its limits.
#[derive(Clone, Debug)]
pub struct Host {
    exe: PathBuf,
    timeout: Duration,
    unconfined: bool,
}

impl Host {
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into(), timeout: DEFAULT_TIMEOUT, unconfined: false }
    }

    /// The one named by [`HOST_ENV`], the one next to the running program, or the installed one.
    pub fn locate() -> Option<Self> {
        let named = std::env::var_os(HOST_ENV).map(PathBuf::from);
        let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("cfa4-plugin-host")));
        let found = match named {
            Some(p) => Some(p),
            None => beside.filter(|p| p.is_file()).or_else(|| Some(PathBuf::from(INSTALLED_HOST))),
        };
        found.filter(|p| p.is_file()).map(Self::new)
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Run without Landlock and seccomp. For tests on machines without them; CFA4 never calls this.
    pub fn without_confinement_for_tests(mut self) -> Self {
        self.unconfined = true;
        self
    }

    /// The instruments in the file or bundle at `path`.
    pub fn list(&self, path: &Path) -> Result<Vec<PluginInfo>, Error> {
        let path = std::fs::canonicalize(path).map_err(|e| Error::Refused(format!("{}: {e}", path.display())))?;
        let request = Request { path, plugin: None, rate: 48_000, frames: 0, events: Vec::new(), preset: None, list: true };
        let line = serde_json::to_vec(&request).map_err(|e| Error::Refused(e.to_string()))?;
        let output = self.run(line, MAX_NOISE)?;
        Ok(answer(&output)?.0.plugins)
    }

    /// Every instrument under the given folders, one host process per file or bundle, so a broken
    /// plugin costs only its own entry.
    pub fn scan(&self, clap_dirs: &[PathBuf], lv2_dirs: &[PathBuf]) -> Result<Scan, Error> {
        if !self.exe.is_file() {
            return Err(Error::Unavailable);
        }
        let mut candidates = Vec::new();
        for (format, dirs, depth) in [("clap", clap_dirs, 3), ("lv2", lv2_dirs, 0)] {
            for dir in dirs {
                let mut found = Vec::new();
                entries(dir, format, depth, &mut found);
                candidates.extend(found.into_iter().map(|p| (format, p)));
            }
        }
        let host = self.clone().with_timeout(self.timeout.min(SCAN_ITEM));
        let started = std::time::Instant::now();
        let mut scan = Scan::default();
        for (number, (format, path)) in candidates.into_iter().enumerate() {
            if number >= MAX_SCANNED || started.elapsed() > SCAN_TOTAL || scan.plugins.len() >= MAX_FOUND {
                scan.failed.push(path);
                continue;
            }
            match host.list(&path) {
                Ok(list) => scan.plugins.extend(list.into_iter().take(MAX_FOUND - scan.plugins.len()).map(|p| Found {
                    format,
                    path: path.clone(),
                    id: p.id,
                    name: p.name,
                })),
                Err(_) => scan.failed.push(path),
            }
        }
        Ok(scan)
    }

    /// `frames` of stereo audio of `score` played by the plugin in `path`, after loading `preset`.
    pub fn render(
        &self,
        path: &Path,
        plugin: Option<&str>,
        preset: Option<&[u8]>,
        score: &ScoreDocument,
        rate: u32,
        frames: usize,
    ) -> Result<PlanarAudio, Error> {
        if frames == 0 || frames > MAX_RENDER_FRAMES {
            return Err(Error::Refused(format!("cannot render {frames} frames")));
        }
        if preset.is_some_and(|p| p.len() > MAX_PRESET) {
            return Err(Error::Refused("the preset file is too large".into()));
        }
        let events = events(score, rate);
        if events.len() > MAX_EVENTS {
            return Err(Error::Refused("too many MIDI events".into()));
        }
        let path = std::fs::canonicalize(path).map_err(|e| Error::Refused(format!("{}: {e}", path.display())))?;
        let request = Request { path, plugin: plugin.map(str::to_string), rate, frames, events, preset: preset.map(<[u8]>::to_vec), list: false };
        let line = serde_json::to_vec(&request).map_err(|e| Error::Refused(e.to_string()))?;
        let output = self.run(line, frames as u64 * 8 + MAX_NOISE)?;
        parse(&output, rate, frames)
    }

    fn run(&self, mut line: Vec<u8>, limit: u64) -> Result<Vec<u8>, Error> {
        if !self.exe.is_file() {
            return Err(Error::Unavailable);
        }
        let mut cmd = Command::new(PRLIMIT);
        cmd.arg(format!("--as={ADDRESS_SPACE}")).arg("--").arg(&self.exe);
        if self.unconfined {
            cmd.arg("--unconfined");
        }
        // an emptied environment: no inherited `LD_PRELOAD` or `LD_LIBRARY_PATH`
        cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(home) = std::env::var_os("HOME") {
            cmd.env("HOME", home);
        }
        let mut child = cmd.spawn().map_err(|e| Error::Spawn(e.to_string()))?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Spawn("no pipes".into()));
        };
        line.push(b'\n');
        // Both pipes on threads: a host that never reads or never writes cannot block the caller.
        std::thread::spawn(move || {
            let _ = stdin.write_all(&line);
        });
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let read = stdout.take(limit + 1).read_to_end(&mut out);
            let _ = tx.send(read.map(|_| out));
        });
        let received = rx.recv_timeout(self.timeout);
        let too_much = matches!(&received, Ok(Ok(out)) if out.len() as u64 > limit);
        if received.is_err() || too_much {
            let _ = child.kill();
        }
        // The pipe may close before the process ends; give it the same limit.
        let status = wait(&mut child, self.timeout);
        match received {
            Err(_) => Err(Error::Timeout),
            Ok(_) if too_much => Err(Error::TooMuchOutput),
            Ok(Err(e)) => Err(Error::Crashed(e.to_string())),
            Ok(Ok(out)) => match status {
                None => Err(Error::Timeout),
                Some(s) if s.success() => Ok(out),
                Some(s) => Err(Error::Crashed(s.to_string())),
            },
        }
    }
}

fn wait(child: &mut std::process::Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The answer line and the bytes after it.
fn answer(output: &[u8]) -> Result<(Answer, &[u8]), Error> {
    let bad = || Error::Crashed("the answer is incomplete".into());
    let start = output.windows(MAGIC.len()).position(|w| w == MAGIC).ok_or_else(bad)? + MAGIC.len();
    let rest = output.get(start..).ok_or_else(bad)?;
    let end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
    let mut answer: Answer = serde_json::from_slice(rest.get(..end).ok_or_else(bad)?).map_err(|_| bad())?;
    if let Some(error) = answer.error.take() {
        return Err(Error::Refused(error));
    }
    Ok((answer, rest.get(end + 1..).ok_or_else(bad)?))
}

fn parse(output: &[u8], rate: u32, frames: usize) -> Result<PlanarAudio, Error> {
    let bad = || Error::Crashed("the answer is incomplete".into());
    let (_, rest) = answer(output)?;
    let audio = rest.get(..frames.checked_mul(8).ok_or_else(bad)?).ok_or_else(bad)?;
    let channel = |bytes: &[u8]| {
        bytes
            .chunks_exact(4)
            .map(|b| {
                let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
            })
            .collect()
    };
    let (left, right) = audio.split_at(frames * 4);
    Ok(PlanarAudio { sample_rate: rate, channels: vec![channel(left), channel(right)] })
}
