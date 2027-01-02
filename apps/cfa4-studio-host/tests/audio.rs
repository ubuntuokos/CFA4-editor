//! The S2b tests of the live studio host (CFA4-LIVE-STUDIO-001 S2): sound sources in the scene
//! are captured and measured by libobs, report their state, and never take the host down. The
//! software backend cannot capture and says so. The libobs tests need the CFA4 libobs build, a
//! display and a PulseAudio / PipeWire-Pulse server (CI: Xvfb and a null sink); without them they
//! print why they are skipped.

use cfa4_obs::host::{HostOptions, HostStatus, Supervisor};
use cfa4_obs::scene::HostScene;
use cfa4_obs::sources::{AudioFilter, AudioKind, AudioRef, DeviceKind, FilterKind, SourceState};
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
    sup.set_scene(scene(1, vec![AudioRef { id: 5, kind: AudioKind::Input, device: String::new(), mix: Default::default(), filters: Vec::new() }]));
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
    sup.set_scene(scene(2, vec![AudioRef { id: 5, kind: AudioKind::Input, device: "a\0b".into(), mix: Default::default(), filters: Vec::new() }]));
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
    wav(path, 48_000, |i| (f64::from(i) * 440.0 * std::f64::consts::TAU / 48_000.0).sin() * 0.5);
}

/// `n` samples of `sample` (-1..1), 48 kHz mono 16 bit, as a WAV file.
fn wav(path: &std::path::Path, n: u32, mut sample: impl FnMut(u32) -> f64) {
    let mut data = Vec::with_capacity(n as usize * 2);
    for i in 0..n {
        let v = sample(i);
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
            AudioRef { id: 10, kind: AudioKind::Output, device: monitor.into(), mix: Default::default(), filters: Vec::new() },
            AudioRef { id: 11, kind: AudioKind::Output, device: "no_such_device.monitor".into(), mix: Default::default(), filters: Vec::new() },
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
    sup.set_scene(scene(2, vec![AudioRef { id: 10, kind: AudioKind::Output, device: monitor.into(), mix: Default::default(), filters: Vec::new() }]));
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

fn filter(kind: FilterKind, params: &[(&str, f64)]) -> AudioFilter {
    AudioFilter { kind, params: params.iter().map(|(n, v)| (n.to_string(), *v)).collect() }
}

/// With libobs, `obs-filters` and a sound server: every filter changes the measured sound as it
/// says (plan S3: "the sound of the filters is measured").
#[test]
fn libobs_filters_change_the_measured_sound() {
    let Some(opts) = libobs_options() else { return };
    if pactl(&["info"]).is_none() {
        eprintln!("skipped: no sound server answers pactl");
        return;
    }
    let Some(module) = pactl(&["load-module", "module-null-sink", "sink_name=cfa4_s3_filters"]) else {
        eprintln!("skipped: cannot create a null sink");
        return;
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_filters(opts)));
    let _ = pactl(&["unload-module", module.trim()]);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

fn run_filters(opts: HostOptions) {
    let dir = std::env::temp_dir().join(format!("cfa4-host-filters-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (tone, noise) = (dir.join("tone.wav"), dir.join("noise.wav"));
    wav(&tone, 48_000 * 120, |i| (f64::from(i) * 440.0 * std::f64::consts::TAU / 48_000.0).sin() * 0.5);
    let mut seed = 0x2545_f491u32;
    wav(&noise, 48_000 * 60, |_| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (f64::from(seed) / f64::from(u32::MAX) - 0.5) * 0.2
    });
    let mut sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(30)).expect("libobs ready");
    let mut revision = 0u64;
    // the loudest (peak, rms) of the source over a second, after the chain had time to settle
    let mut measure = |filters: Vec<AudioFilter>| {
        revision += 1;
        let device = "cfa4_s3_filters.monitor".into();
        sup.set_scene(scene(revision, vec![AudioRef { id: 20, kind: AudioKind::Output, device, mix: Default::default(), filters }]));
        wait_for("the scene", Duration::from_secs(10), || sup.status().scene_revision == Some(revision));
        std::thread::sleep(Duration::from_millis(2500));
        let (mut peak, mut rms) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for _ in 0..50 {
            if let Some(s) = source(&sup.status(), 20) {
                assert_eq!((s.state, s.message.as_str()), (SourceState::Ok, ""));
                peak = peak.max(s.peak_db.unwrap_or(f32::NEG_INFINITY));
                rms = rms.max(s.rms_db.unwrap_or(f32::NEG_INFINITY));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        (peak, rms)
    };
    let play = |file: &std::path::Path| Command::new("paplay").arg("--device=cfa4_s3_filters").arg(file).spawn().expect("paplay");

    let mut player = play(&tone);
    let clean = measure(vec![]);
    assert!(clean.0 > -9.0 && clean.0 < -3.0, "the tone is -6 dBFS: {clean:?}");
    let gain = measure(vec![filter(FilterKind::Gain, &[("gainDb", -20.0)])]);
    // the same kind again: updated in place
    let gain2 = measure(vec![filter(FilterKind::Gain, &[("gainDb", -10.0)])]);
    let gate = measure(vec![filter(FilterKind::NoiseGate, &[("openDb", -1.0), ("closeDb", -2.0)])]);
    let compressor = measure(vec![filter(FilterKind::Compressor, &[("ratio", 32.0), ("thresholdDb", -30.0)])]);
    let limiter = measure(vec![filter(FilterKind::Limiter, &[("thresholdDb", -20.0)])]);
    let expander = measure(vec![filter(FilterKind::Expander, &[("ratio", 20.0), ("thresholdDb", 0.0)])]);
    let chain = measure(vec![filter(FilterKind::Gain, &[("gainDb", -12.0)]), filter(FilterKind::Gain, &[("gainDb", -12.0)])]);
    let back = measure(vec![]);
    let _ = player.kill();
    let _ = player.wait();

    // the equalizer's low band needs a low tone
    let low = dir.join("low.wav");
    wav(&low, 48_000 * 60, |i| (f64::from(i) * 100.0 * std::f64::consts::TAU / 48_000.0).sin() * 0.5);
    let mut player = play(&low);
    let low_clean = measure(vec![]);
    let equalizer = measure(vec![filter(FilterKind::Equalizer, &[("lowDb", -20.0)])]);
    let _ = player.kill();
    let _ = player.wait();

    let mut player = play(&noise);
    let raw_noise = measure(vec![]);
    let suppressed = measure(vec![filter(FilterKind::NoiseSuppression, &[])]);
    let _ = player.kill();
    let _ = player.wait();

    eprintln!("measured (peak, rms) dB: clean {clean:?}, gain -20 {gain:?}, gain -10 {gain2:?}, gate {gate:?}, compressor {compressor:?}");
    eprintln!("limiter {limiter:?}, expander {expander:?}, equalizer 100 Hz {low_clean:?} -> {equalizer:?}, chain {chain:?}, back {back:?}");
    eprintln!("noise {raw_noise:?}, suppressed {suppressed:?}");
    assert!((clean.0 - gain.0 - 20.0).abs() < 2.0, "gain -20 dB: {gain:?}");
    assert!((clean.0 - gain2.0 - 10.0).abs() < 2.0, "gain -10 dB: {gain2:?}");
    assert!(gate.0 < -60.0, "a closed gate: {gate:?}");
    assert!(compressor.0 < clean.0 - 10.0, "compressor: {compressor:?}");
    assert!(limiter.0 < clean.0 - 10.0, "limiter: {limiter:?}");
    assert!(expander.0 < clean.0 - 10.0, "expander: {expander:?}");
    // OBS's bands overlap: the low band at 100 Hz comes down by about 8 dB at -20 dB
    assert!(equalizer.0 < low_clean.0 - 6.0, "equalizer: {equalizer:?}");
    assert!((clean.0 - chain.0 - 24.0).abs() < 2.0, "two gains: {chain:?}");
    assert!((clean.0 - back.0).abs() < 1.0, "the chain is gone: {back:?}");
    // white noise is the hardest case for RNNoise (it is trained on real rooms)
    assert!(suppressed.1 < raw_noise.1 - 3.0, "noise suppression: {raw_noise:?} -> {suppressed:?}");
    assert_eq!(sup.status().crashes, 0);
    sup.stop();
    let _ = std::fs::remove_dir_all(dir);
}
