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
}

/// The line after [`MAGIC`].
#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub error: Option<String>,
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

    /// `frames` of stereo audio of `score` played by the plugin in `path`.
    pub fn render(&self, path: &Path, plugin: Option<&str>, score: &ScoreDocument, rate: u32, frames: usize) -> Result<PlanarAudio, Error> {
        if frames == 0 || frames > MAX_RENDER_FRAMES {
            return Err(Error::Refused(format!("cannot render {frames} frames")));
        }
        let events = events(score, rate);
        if events.len() > MAX_EVENTS {
            return Err(Error::Refused("too many MIDI events".into()));
        }
        let path = std::fs::canonicalize(path).map_err(|e| Error::Refused(format!("{}: {e}", path.display())))?;
        let request = Request { path, plugin: plugin.map(str::to_string), rate, frames, events };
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

fn parse(output: &[u8], rate: u32, frames: usize) -> Result<PlanarAudio, Error> {
    let bad = || Error::Crashed("the answer is incomplete".into());
    let start = output.windows(MAGIC.len()).position(|w| w == MAGIC).ok_or_else(bad)? + MAGIC.len();
    let rest = output.get(start..).ok_or_else(bad)?;
    let end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
    let answer: Answer = serde_json::from_slice(rest.get(..end).ok_or_else(bad)?).map_err(|_| bad())?;
    if let Some(error) = answer.error {
        return Err(Error::Refused(error));
    }
    let audio = rest.get(end + 1..).and_then(|a| a.get(..frames.checked_mul(8)?)).ok_or_else(bad)?;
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
