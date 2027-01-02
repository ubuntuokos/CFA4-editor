//! The S2d tests of the live studio host (CFA4-LIVE-STUDIO-001 S2): a screen is a layer the host
//! captures through the desktop portal. The software backend cannot and says so; libobs without a
//! portal (a build machine, a container) reports a readable `error` and the host lives on; the
//! status of a capture source survives a scene change that keeps it. The real portal dialog, the
//! restore token and the stream are a physical test (`docs/development/deferred-physical-tests.md`).
//! The libobs test needs the CFA4 libobs build and a display (CI: Xvfb).

use cfa4_obs::host::{HostOptions, HostStatus, Supervisor};
use cfa4_obs::scene::{HostScene, Layer, PictureRef, Transform};
use cfa4_obs::sources::{ScreenTarget, SourceState};
use cfa4_obs::{BackendChoice, VideoSettings};
use std::path::PathBuf;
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

fn screen(id: u64, target: ScreenTarget, token: &str) -> Layer {
    Layer { id, picture: PictureRef::Screen { target, cursor: true, token: token.into() }, transform: Transform::default() }
}

fn scene(revision: u64, layers: Vec<Layer>) -> HostScene {
    HostScene { revision, layers, audio: vec![] }
}

fn state_of(st: &HostStatus, id: u64) -> Option<(SourceState, String)> {
    st.sources.iter().find(|s| s.id == id).map(|s| (s.state, s.message.clone()))
}

#[test]
fn the_software_backend_says_it_cannot_capture_a_screen() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![screen(3, ScreenTarget::Either, "")]));
    wait_for("the screen's state", Duration::from_secs(10), || state_of(&sup.status(), 3).is_some());
    let (state, message) = state_of(&sup.status(), 3).expect("state");
    assert_eq!(state, SourceState::Error);
    assert!(message.contains("software"), "{message}");
    assert!(sup.take_tokens().is_empty());
}

#[test]
fn a_bad_token_refuses_the_scene_and_the_old_one_stays() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![]));
    wait_for("scene 1", Duration::from_secs(10), || sup.status().scene_revision == Some(1));
    for (i, token) in ["a\0b".to_string(), "x".repeat(100_000)].into_iter().enumerate() {
        sup.set_scene(scene(2 + i as u64, vec![screen(3, ScreenTarget::Window, &token)]));
        wait_for("the error", Duration::from_secs(10), || sup.status().error.is_some());
        assert_eq!(sup.status().scene_revision, Some(1), "the old scene stays");
    }
}

/// libobs hosts started side by side fight over the one X display: the libobs tests take turns.
static ONE_LIBOBS_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

/// With libobs: whatever the machine has (a portal: the source waits for a dialog nobody answers;
/// none: a readable error), the host lives on, the state is reported, and it is still reported
/// after a scene change that keeps the source (it is not reported again).
#[test]
fn libobs_reports_a_screen_and_keeps_it_across_scenes() {
    let _turn = ONE_LIBOBS_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(opts) = libobs_options() else { return };
    let sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(60)).expect("ready");
    sup.set_scene(scene(1, vec![screen(5, ScreenTarget::Monitor, ""), screen(6, ScreenTarget::Window, ""), screen(7, ScreenTarget::Either, "")]));
    wait_for("the states", Duration::from_secs(20), || (5..=7).all(|id| state_of(&sup.status(), id).is_some()));
    for id in 5..=7 {
        let (state, message) = state_of(&sup.status(), id).expect("state");
        assert!(matches!(state, SourceState::Waiting | SourceState::Error | SourceState::Ok), "{id}: {state:?}");
        assert!(!message.is_empty() || state == SourceState::Ok, "{id}: a reason for a person");
    }
    let before = state_of(&sup.status(), 5);
    let mut moved = scene(2, vec![screen(5, ScreenTarget::Monitor, ""), screen(7, ScreenTarget::Either, "")]);
    moved.layers[0].transform.x = 4.0;
    sup.set_scene(moved);
    wait_for("scene 2", Duration::from_secs(20), || sup.status().scene_revision == Some(2));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(state_of(&sup.status(), 5), before, "the kept source keeps its state");
    assert!(state_of(&sup.status(), 6).is_none(), "the dropped one is forgotten");
    assert_eq!((sup.status().starts, sup.status().crashes), (1, 0), "the host did not restart");
    sup.set_scene(scene(3, vec![]));
    wait_for("scene 3", Duration::from_secs(20), || sup.status().scene_revision == Some(3));
    assert!(sup.status().sources.is_empty());
}

/// S2e: a camera, a screen and a sound source in one scene (the plan's "together" scene, as far as a
/// machine without devices can show it): every source reports its own state, a change that keeps
/// them keeps their states, and a bad source does not take the others down.
#[test]
fn a_camera_a_screen_and_a_sound_source_live_in_one_scene() {
    use cfa4_obs::sources::{AudioKind, AudioRef};
    let _turn = ONE_LIBOBS_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(opts) = libobs_options() else { return };
    let sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(60)).expect("ready");
    let camera = Layer {
        id: 1,
        picture: PictureRef::Camera { device: "/dev/cfa4-no-such-camera".into(), width: 1280, height: 720, fps: 30 },
        transform: Transform::default(),
    };
    let audio = AudioRef { id: 3, kind: AudioKind::Input, device: "cfa4-no-such-source".into(), mix: Default::default(), filters: Vec::new() };
    let together = |revision: u64, x: f64| {
        let mut shared = screen(2, ScreenTarget::Monitor, "");
        shared.transform.x = x;
        HostScene { revision, layers: vec![camera.clone(), shared], audio: vec![audio.clone()] }
    };
    sup.set_scene(together(1, 0.0));
    wait_for("all three states", Duration::from_secs(20), || (1..=3).all(|id| state_of(&sup.status(), id).is_some()));
    assert_eq!(state_of(&sup.status(), 1).map(|s| s.0), Some(SourceState::Lost), "the camera that is not there");
    assert!(
        matches!(state_of(&sup.status(), 2).map(|s| s.0), Some(SourceState::Waiting | SourceState::Error)),
        "the screen waits for a portal or says there is none"
    );
    assert!(state_of(&sup.status(), 3).is_some(), "the sound source reports too (no sound server here: lost or error)");
    let states: Vec<_> = (1..=3).map(|id| state_of(&sup.status(), id)).collect();
    // a moved layer: the same three sources, nothing reported again, nothing forgotten
    sup.set_scene(together(2, 40.0));
    wait_for("scene 2", Duration::from_secs(20), || sup.status().scene_revision == Some(2));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!((1..=3).map(|id| state_of(&sup.status(), id)).collect::<Vec<_>>(), states);
    assert_eq!((sup.status().starts, sup.status().crashes), (1, 0), "the host did not restart");
}
