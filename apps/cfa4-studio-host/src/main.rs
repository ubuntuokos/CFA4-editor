//! `cfa4-studio-host`: the live studio's own process (CFA4-LIVE-STUDIO-001 D2, V.1).
//!
//! It runs the studio backend (libobs, or the pure-Rust software backend), shows the empty scene
//! until the engine sends one (S1: `{"cmd":"scene",…}`, layers of pictures) and writes
//! every program frame into the frame ring the engine created. The engine's
//! supervisor (`cfa4_obs::host::Supervisor`) starts it, watches it and restarts it after a
//! crash; libobs is C code, and its faults end this process, never the editor.
//!
//! ```text
//! cfa4-studio-host --frames RING [--width W] [--height H] [--fps N/D]
//!                  [--backend auto|libobs|software] [--libobs-dir DIR] [--generation N]
//! ```
//!
//! Protocol: JSON lines. Events go to stdout (`{"event":"ready",…}`, `{"event":"error",…}`,
//! `{"event":"sceneShown",…}`, `{"event":"stopped"}`); commands come on stdin (`{"cmd":"quit"}`,
//! `{"cmd":"scene","scene":{…}}`, `{"cmd":"devices","request":N,"kind":"audioInput"}`; EOF also quits).
//! Capture sources (S2): `{"event":"sourceStatus",…}`, `{"event":"sourceLevel",…}` and the answer
//! `{"event":"devices",…}`. Moving layers (S1b) are frame rings the engine
//! writes; the newest frame of each is taken before every program frame. Log lines
//! (ours and libobs's) go to stderr.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use cfa4_obs::host::{HostCommand, HostEvent};
use cfa4_obs::ring::RingWriter;
use cfa4_obs::scene::{Feeds, LoadedScene};
use cfa4_obs::sources::{DeviceKind, SourceEvent};
use cfa4_obs::{BackendChoice, StudioBackend, VideoSettings};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

struct Args {
    frames: PathBuf,
    video: VideoSettings,
    backend: BackendChoice,
    libobs_dir: PathBuf,
    generation: u32,
    /// Test hook: abort (as a C crash would) after this many frames.
    abort_after: Option<u64>,
    /// Install-test hook: create the frame ring at `--frames` first, when no file is there (the engine normally creates it).
    create_ring: bool,
}

const USAGE: &str =
    "usage: cfa4-studio-host --frames RING [--width W] [--height H] [--fps N/D] [--backend auto|libobs|software] [--libobs-dir DIR] [--generation N] [--test-create-ring]";

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut frames = None;
    let mut video = VideoSettings::default();
    let mut backend = BackendChoice::Auto;
    let mut libobs_dir = cfa4_obs::libobs::default_dir();
    let mut generation = 1;
    let mut abort_after = None;
    let mut create_ring = false;
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value\n{USAGE}"));
        let num = |v: String| v.parse::<u32>().map_err(|_| format!("{a}: `{v}` is not a number"));
        match a.as_str() {
            "--frames" => frames = Some(PathBuf::from(value()?)),
            "--width" => video.width = num(value()?)?,
            "--height" => video.height = num(value()?)?,
            "--fps" => {
                let v = value()?;
                let (n, d) = v.split_once('/').unwrap_or((v.as_str(), "1"));
                video.fps_num = n.parse().map_err(|_| format!("--fps: `{v}` is not N or N/D"))?;
                video.fps_den = d.parse().map_err(|_| format!("--fps: `{v}` is not N or N/D"))?;
            }
            "--backend" => backend = BackendChoice::parse(&value()?).map_err(|e| e.to_string())?,
            "--libobs-dir" => libobs_dir = PathBuf::from(value()?),
            "--generation" => generation = num(value()?)?,
            "--test-abort-after-frames" => abort_after = Some(u64::from(num(value()?)?)),
            "--test-create-ring" => create_ring = true,
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    let frames = frames.ok_or_else(|| format!("--frames is required\n{USAGE}"))?;
    video.validate().map_err(|e| e.to_string())?;
    Ok(Args { frames, video, backend, libobs_dir, generation, abort_after, create_ring })
}

/// The event channel: the process's original stdout.
struct Events(std::fs::File);

impl Events {
    fn send(&mut self, e: &HostEvent) {
        if let Ok(line) = serde_json::to_string(e) {
            let _ = writeln!(self.0, "{line}");
            let _ = self.0.flush();
        }
    }
}

/// Keeps the original stdout for events and points fd 1 at stderr, so anything a C library
/// prints to stdout (libobs logs there) ends up in the log, not in the event stream.
fn take_stdout() -> Result<Events, String> {
    let original = rustix::io::dup(std::io::stdout()).map_err(|e| format!("dup stdout: {e}"))?;
    rustix::stdio::dup2_stdout(std::io::stderr()).map_err(|e| format!("redirect stdout: {e}"))?;
    Ok(Events(std::fs::File::from(original)))
}

/// What the stdin thread hands to the frame loop.
enum Incoming {
    /// A scene, loaded and checked (or why it was not).
    Scene(Result<LoadedScene, String>),
    /// A request for the capture devices of a kind.
    Devices { request: u64, kind: DeviceKind },
}

fn send_source_events(events: &mut Events, list: Vec<SourceEvent>) {
    for e in list {
        events.send(&match e {
            SourceEvent::Status { id, state, message } => HostEvent::SourceStatus { id, state, message },
            SourceEvent::Level { id, peak_db, rms_db } => HostEvent::SourceLevel { id, peak_db, rms_db },
            SourceEvent::Token { id, token } => HostEvent::SourceToken { id, token },
        });
    }
}

/// With `--test-create-ring`, makes the ring file at `args.frames` when none exists (never replaces one).
fn prepare_ring(args: &Args) -> Result<(), String> {
    if !args.create_ring || args.frames.exists() {
        return Ok(());
    }
    let dir = match args.frames.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => std::path::Path::new("."),
    };
    let made = cfa4_obs::ring::create(dir, &args.video).map_err(|e| e.to_string())?;
    std::fs::rename(&made, &args.frames).map_err(|e| {
        let _ = std::fs::remove_file(&made);
        format!("placing the frame ring at {}: {e}", args.frames.display())
    })
}

fn run(args: Args, events: &mut Events) -> Result<(), String> {
    prepare_ring(&args)?;
    let mut ring = RingWriter::open(&args.frames, args.generation).map_err(|e| e.to_string())?;
    let opened = cfa4_obs::open_backend(args.backend, args.video, &args.libobs_dir).map_err(|e| e.to_string())?;
    let mut backend: Box<dyn StudioBackend> = opened.backend;
    backend.show_empty_scene().map_err(|e| e.to_string())?;
    let source_types = backend.source_types();
    // the libobs backend must offer the capture modules (S2); the software one has no sources
    let missing_sources = if backend.name() == "libobs" { cfa4_obs::missing_capture_sources(&source_types) } else { Vec::new() };
    if !missing_sources.is_empty() {
        eprintln!(
            "cfa4-studio-host: capture source types not registered (module not loaded, or no desktop portal for the PipeWire ones): {}",
            missing_sources.join(", ")
        );
    }
    events.send(&HostEvent::Ready {
        backend: backend.name().into(),
        version: backend.version(),
        fallback_reason: opened.fallback_reason,
        source_types,
        missing_sources,
    });

    // stdin: a quit command or EOF ends the loop; scenes are loaded (files read, everything
    // checked) on this thread and handed to the frame loop
    let quit = Arc::new(AtomicBool::new(false));
    let q2 = quit.clone();
    let (scenes, incoming) = std::sync::mpsc::channel::<Incoming>();
    let _stdin = std::thread::Builder::new().name("cfa4-studio-host-stdin".into()).spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<HostCommand>(&line) {
                    Ok(HostCommand::Quit) => break,
                    Ok(HostCommand::Scene { scene }) => {
                        let loaded = scene.load().map_err(|e| format!("scene {}: {e}", scene.revision));
                        if scenes.send(Incoming::Scene(loaded)).is_err() {
                            break;
                        }
                    }
                    Ok(HostCommand::Devices { request, kind }) => {
                        if scenes.send(Incoming::Devices { request, kind }).is_err() {
                            break;
                        }
                    }
                    Err(e) => eprintln!("cfa4-studio-host: ignoring a command that cannot be read: {e}"),
                }
            }
        }));
        q2.store(true, Ordering::SeqCst);
    });

    let mut written: u64 = 0;
    let mut silent = 0u32;
    // the moving pictures of the shown scene (S1b), polled before every frame
    let mut feeds = Feeds::default();
    let result = loop {
        if quit.load(Ordering::SeqCst) {
            break Ok(());
        }
        // only the newest scene matters when several arrived between two frames; a device list
        // request is answered at once
        let mut newest = None;
        for msg in incoming.try_iter() {
            match msg {
                Incoming::Scene(scene) => newest = Some(scene),
                Incoming::Devices { request, kind } => {
                    let (devices, error) = match backend.list_devices(kind) {
                        Ok(d) => (d, None),
                        Err(e) => (Vec::new(), Some(e.to_string())),
                    };
                    events.send(&HostEvent::Devices { request, kind, devices, error });
                }
            }
        }
        if let Some(next) = newest {
            let shown = next.and_then(|scene| match backend.set_scene(&scene) {
                Ok(()) => {
                    feeds = Feeds::of(&scene);
                    Ok(scene)
                }
                Err(e) => Err(format!("scene {}: {e}", scene.revision)),
            });
            match shown {
                Ok(scene) => {
                    events.send(&HostEvent::SceneShown { revision: scene.revision, layers: scene.layers.len() });
                    // the sound sources follow the scene (those it keeps run on without a gap)
                    send_source_events(events, backend.set_audio(&scene.audio));
                    send_source_events(events, backend.set_captures(&scene));
                }
                Err(message) => {
                    eprintln!("cfa4-studio-host: {message}");
                    events.send(&HostEvent::Error { message });
                }
            }
        }
        send_source_events(events, backend.poll_sources());
        for (index, picture) in feeds.poll() {
            if let Err(e) = backend.update_layer(index, &picture) {
                eprintln!("cfa4-studio-host: layer {index}: {e}");
            }
        }
        match backend.next_frame(Duration::from_millis(500)) {
            Ok(Some(frame)) => {
                silent = 0;
                if let Err(e) = ring.write(&frame) {
                    break Err(e.to_string());
                }
                written = written.saturating_add(1);
                if args.abort_after.is_some_and(|n| written >= n) {
                    eprintln!("cfa4-studio-host: test hook: aborting after {written} frames");
                    std::process::abort();
                }
            }
            Ok(None) => {
                silent += 1;
                // libobs stopped producing frames for 10 s: end, so the supervisor restarts us
                if silent >= 20 {
                    break Err("the studio backend produced no frames for 10 s".into());
                }
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    backend.shutdown();
    result
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut events = match take_stdout() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("cfa4-studio-host: {e}");
            return ExitCode::from(1);
        }
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(args, &mut events)));
    match outcome {
        Ok(Ok(())) => {
            events.send(&HostEvent::Stopped);
            ExitCode::SUCCESS
        }
        Ok(Err(message)) => {
            eprintln!("cfa4-studio-host: {message}");
            events.send(&HostEvent::Error { message });
            ExitCode::from(1)
        }
        Err(_) => {
            events.send(&HostEvent::Error { message: "the studio host failed unexpectedly".into() });
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    #[test]
    fn the_ring_is_created_only_on_request_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("cfa4-host-ring-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let ring = dir.join("ring");
        let line = format!("--frames {} --width 64 --height 36", ring.display());
        // without the flag, a missing ring stays missing and opening it fails (the pre-fix install-test failure)
        let plain = parse_args(&args(&line)).expect("ok");
        prepare_ring(&plain).expect("no-op");
        assert!(!ring.exists());
        assert!(RingWriter::open(&ring, 1).is_err());
        // with the flag, the ring appears and the host can open it
        let create = parse_args(&args(&format!("{line} --test-create-ring"))).expect("ok");
        prepare_ring(&create).expect("created");
        assert!(RingWriter::open(&ring, 1).is_ok());
        // an existing file is left alone
        let before = std::fs::read(&ring).expect("read");
        prepare_ring(&create).expect("kept");
        assert_eq!(before, std::fs::read(&ring).expect("read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arguments_are_parsed_and_checked() {
        let a = parse_args(&args("--frames /tmp/r --width 640 --height 360 --fps 30000/1001 --backend software --generation 3")).expect("ok");
        assert_eq!(a.video, VideoSettings { width: 640, height: 360, fps_num: 30000, fps_den: 1001 });
        assert_eq!((a.backend, a.generation), (BackendChoice::Software, 3));
        assert_eq!(parse_args(&args("--frames /r --fps 25")).expect("ok").video.fps_den, 1);
        for bad in [
            "",
            "--width 640",
            "--frames",
            "--frames /r --width x",
            "--frames /r --width 7",
            "--frames /r --fps 0",
            "--frames /r --backend ndi",
            "--frames /r --bogus",
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
