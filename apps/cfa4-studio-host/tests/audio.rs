//! The S2b tests of the live studio host (CFA4-LIVE-STUDIO-001 S2): sound sources in the scene
//! are captured and measured by libobs, report their state, and never take the host down. The
//! software backend cannot capture and says so. The libobs tests need the CFA4 libobs build, a
//! display and a PulseAudio / PipeWire-Pulse server (CI: Xvfb and a null sink); without them they
//! print why they are skipped.

use cfa4_obs::host::{HostOptions, HostStatus, Supervisor};
use cfa4_obs::scene::HostScene;
use cfa4_obs::sources::{AudioKind, AudioRef, DeviceKind, SourceState};
use cfa4_obs::{BackendChoice, VideoSettings};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const VIDEO: VideoSettings = VideoSettings { width: 160, height: 90, fps_num: 30, fps_den: 1 };

fn options(backend: BackendChoice) -> HostOptions {
    let mut o = HostOptions::new(VIDEO);
    o.exe = PathBuf::from(env!("CARGO_BIN_EXE_cfa4-studio-host"));
    o.backend = backend;
    o
}

fn wait_for(what: &str, timeout: Duration, mut f: impl FnMut() -> bool) {
    let until = Instant::now() + timeout;
    while !f() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn scene(revision: u64, audio: Vec<AudioRef>) -> HostScene {
    HostScene { revision, layers: vec![], audio }
}

fn source(st: &HostStatus, id: u64) -> Option<cfa4_obs::host::SourceInfo> {
    st.sources.iter().find(|s| s.id == id).cloned()
}

#[test]
fn the_software_backend_says_it_cannot_capture_sound() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![AudioRef { id: 5, kind: AudioKind::Input, device: String::new(), mix: Default::default() }]));
    wait_for("the source's state", Duration::from_secs(10), || source(&sup.status(), 5).is_some());
    let s = source(&sup.status(), 5).expect("source");
    assert_eq!(s.state, SourceState::Error);
    assert!(s.message.contains("software"), "{}", s.message);
    assert!(sup.list_devices(DeviceKind::AudioInput, Duration::from_secs(5)).is_err());
    // a scene without it forgets it
    sup.set_scene(scene(2, vec![]));
    wait_for("the source to be forgotten", Duration::from_secs(10), || sup.status().scene_revision == Some(2) && sup.status().sources.is_empty());
}

#[test]
fn a_scene_with_a_bad_device_id_is_refused_and_the_old_one_stays() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![]));
    wait_for("scene 1", Duration::from_secs(10), || sup.status().scene_revision == Some(1));
    sup.set_scene(scene(2, vec![AudioRef { id: 5, kind: AudioKind::Input, device: "a\0b".into(), mix: Default::default() }]));
    wait_for("the error", Duration::from_secs(10), || sup.status().error.is_some());
    assert_eq!(sup.status().scene_revision, Some(1));
    assert!(sup.status().sources.is_empty());
}

/// libobs, a display and a sound server, or why not.
fn libobs_options() -> Option<HostOptions> {
    let dir = cfa4_obs::libobs::default_dir();
    if !cfa4_obs::libobs::library_path(&dir).is_file() || (std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none()) {
        eprintln!("skipped: needs the libobs build in {} and a display", dir.display());
        return None;
    }
    let mut o = options(BackendChoice::Libobs);
    o.libobs_dir = dir;
    Some(o)
}

fn pactl(args: &[&str]) -> Option<String> {
    let out = Command::new("pactl").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// One second of a 440 Hz tone, 48 kHz mono 16 bit, as a WAV file.
fn tone_wav(path: &std::path::Path) {
    let n = 48_000usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let v = (f64::from(i as u32) * 440.0 * std::f64::consts::TAU / 48_000.0).sin() * 0.5;
        data.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
    }
    let mut w = Vec::new();
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, 48_000, 96_000, 0x0010_0002] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend_from_slice(&data);
    std::fs::write(path, w).expect("write wav");
}

/// With libobs and a sound server: the null sink's monitor is listed, captured, and its level
/// follows what is played; a device that is not there is `lost`, and unplugging the sink is noticed.
#[test]
fn libobs_captures_measures_and_notices_a_device_that_goes() {
    let Some(opts) = libobs_options() else { return };
    if pactl(&["info"]).is_none() {
        eprintln!("skipped: no sound server answers pactl");
        return;
    }
    let Some(module) = pactl(&["load-module", "module-null-sink", "sink_name=cfa4_s2b_test"]) else {
        eprintln!("skipped: cannot create a null sink");
        return;
    };
    let module = module.trim().to_string();
    let current = std::sync::Mutex::new(module);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_capture(opts, &current)));
    let module = current.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let _ = pactl(&["unload-module", &module]);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

fn run_capture(opts: HostOptions, module: &std::sync::Mutex<String>) {
    let mut sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(30)).expect("libobs ready");
    let monitor = "cfa4_s2b_test.monitor";
    let outputs = sup.list_devices(DeviceKind::AudioOutput, Duration::from_secs(10)).expect("output devices");
    assert!(outputs.iter().any(|d| d.id == monitor), "{outputs:?}");
    let inputs = sup.list_devices(DeviceKind::AudioInput, Duration::from_secs(10)).expect("input devices");
    assert!(inputs.iter().all(|d| d.id != "default"), "the default entry is left out");

    sup.set_scene(scene(
        1,
        vec![
            AudioRef { id: 10, kind: AudioKind::Output, device: monitor.into(), mix: Default::default() },
            AudioRef { id: 11, kind: AudioKind::Output, device: "no_such_device.monitor".into(), mix: Default::default() },
        ],
    ));
    wait_for("both sources to report", Duration::from_secs(15), || {
        let st = sup.status();
        source(&st, 10).is_some() && source(&st, 11).is_some()
    });
    let st = sup.status();
    assert_eq!(source(&st, 10).map(|s| s.state), Some(SourceState::Ok), "{st:?}");
    let lost = source(&st, 11).expect("lost source");
    assert_eq!(lost.state, SourceState::Lost);
    assert!(lost.message.contains("no_such_device"), "{}", lost.message);

    // silence first: the level is far down
    wait_for("a level", Duration::from_secs(10), || source(&sup.status(), 10).is_some_and(|s| s.peak_db.is_some()));
    let quiet = source(&sup.status(), 10).and_then(|s| s.peak_db).unwrap_or(0.0);
    assert!(quiet < -60.0, "silence measured {quiet} dB");
    // a tone: the level comes up
    let dir = std::env::temp_dir().join(format!("cfa4-host-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let wav = dir.join("tone.wav");
    tone_wav(&wav);
    let mut player = Command::new("paplay").arg("--device=cfa4_s2b_test").arg(&wav).spawn().expect("paplay");
    wait_for("the tone's level", Duration::from_secs(15), || source(&sup.status(), 10).and_then(|s| s.peak_db).is_some_and(|p| p > -20.0));
    let _ = player.wait();
    // unplugging the device is noticed, and plugging it back in too (the host looks every few seconds)
    let id = module.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    assert!(pactl(&["unload-module", &id]).is_some());
    wait_for("the device to be lost", Duration::from_secs(20), || source(&sup.status(), 10).is_some_and(|s| s.state == SourceState::Lost));
    assert_eq!(sup.status().crashes, 0);
    let again = pactl(&["load-module", "module-null-sink", "sink_name=cfa4_s2b_test"]).expect("load the sink again");
    *module.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = again.trim().to_string();
    wait_for("the device to come back", Duration::from_secs(20), || source(&sup.status(), 10).is_some_and(|s| s.state == SourceState::Ok));
    // the same source in a new scene keeps running (no new `ok` after a restart of the capture is
    // visible, but it must still report levels), and the hidden one is forgotten
    sup.set_scene(scene(2, vec![AudioRef { id: 10, kind: AudioKind::Output, device: monitor.into(), mix: Default::default() }]));
    wait_for("scene 2", Duration::from_secs(10), || sup.status().scene_revision == Some(2) && source(&sup.status(), 11).is_none());
    assert_eq!(source(&sup.status(), 10).map(|s| s.state), Some(SourceState::Ok));
    // an empty scene stops everything, and the host lives on
    sup.set_scene(scene(3, vec![]));
    wait_for("scene 3", Duration::from_secs(10), || sup.status().scene_revision == Some(3) && sup.status().sources.is_empty());
    assert!(sup.list_devices(DeviceKind::AudioInput, Duration::from_secs(10)).is_ok());
    assert_eq!(sup.status().crashes, 0);
    sup.stop();
    let _ = std::fs::remove_dir_all(dir);
}

/// With libobs and a sound server: the sound a playing file writes into its ring is mixed and
/// measured, and its fader applies.
#[test]
fn libobs_plays_the_sound_of_a_feed() {
    use cfa4_obs::ring::{self, RingWriter};
    let Some(opts) = libobs_options() else { return };
    if pactl(&["info"]).is_none() {
        eprintln!("skipped: no sound server answers pactl");
        return;
    }
    let dir = std::env::temp_dir().join(format!("cfa4-host-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = ring::create_sound(&dir).expect("ring");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (stop2, mut writer) = (stop.clone(), RingWriter::open(&path, 1).expect("writer"));
    // a 440 Hz tone at -6 dBFS, 20 ms at a time, as it is due
    let player = std::thread::spawn(move || {
        let start = Instant::now();
        let mut k = 0u64;
        while !stop2.load(std::sync::atomic::Ordering::SeqCst) {
            let due = Duration::from_millis(k * 20);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            let mut data = Vec::with_capacity(ring::SOUND_CHUNK * 8);
            for i in 0..ring::SOUND_CHUNK {
                let t = (k as f64 * ring::SOUND_CHUNK as f64 + i as f64) / f64::from(ring::SOUND_RATE);
                let v = ((t * 440.0 * std::f64::consts::TAU).sin() * 0.5 * f64::from(i32::MAX)) as i32;
                data.extend_from_slice(&v.to_le_bytes());
                data.extend_from_slice(&v.to_le_bytes());
            }
            let frame =
                cfa4_obs::Frame { width: 16, height: 16, stride: 64, format: cfa4_obs::PixelFormat::Bgra8, pts_ns: k * 20_000_000, data: vec![0; 1024] };
            let audio = cfa4_obs::Audio { channels: 2, format: cfa4_obs::AudioFormat::S32, data };
            writer.write_with(&frame, &ring::Extras { audio: Some(audio), ..Default::default() }).expect("write");
            k += 1;
        }
    });
    let mut sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(30)).expect("libobs ready");
    let device = path.to_string_lossy().into_owned();
    let spec = |mix| AudioRef { id: 30, kind: AudioKind::Media, device: device.clone(), mix };
    sup.set_scene(scene(1, vec![spec(Default::default())]));
    let peak = |sup: &Supervisor| source(&sup.status(), 30).and_then(|s| s.peak_db).unwrap_or(f32::NEG_INFINITY);
    wait_for("the tone", Duration::from_secs(15), || (-9.0..-3.0).contains(&peak(&sup)));
    let quieter = cfa4_obs::sources::AudioMix { volume_db: -20.0, ..Default::default() };
    sup.set_scene(scene(2, vec![spec(quieter)]));
    wait_for("the fader", Duration::from_secs(10), || (-29.0..-23.0).contains(&peak(&sup)));
    assert_eq!(source(&sup.status(), 30).map(|s| s.state), Some(SourceState::Ok));
    // it stays up (no gaps that would drop the level to silence)
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(40));
        assert!(peak(&sup) > -29.0, "a gap: {}", peak(&sup));
    }
    assert_eq!(sup.status().crashes, 0);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    player.join().expect("player");
    sup.stop();
    let _ = std::fs::remove_dir_all(dir);
}
