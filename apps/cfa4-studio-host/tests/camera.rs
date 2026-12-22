//! The S2c tests of the live studio host (CFA4-LIVE-STUDIO-001 S2): a camera is a layer the host
//! captures itself. The software backend cannot and says so; libobs reports `waiting` (no camera
//! chosen), `lost` (the device is not there) or `ok`, keeps a camera running across scenes and
//! never takes the host down, whatever the device is. Real cameras are a physical test
//! (`docs/development/deferred-physical-tests.md`). The libobs tests need the CFA4 libobs build
//! and a display (CI: Xvfb); without them they print why they are skipped.

use cfa4_obs::host::{HostOptions, HostStatus, Supervisor};
use cfa4_obs::scene::{HostScene, Layer, PictureRef, Transform};
use cfa4_obs::sources::{DeviceKind, SourceState};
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

fn camera(id: u64, device: &str, width: u32, height: u32, fps: u32) -> Layer {
    Layer { id, picture: PictureRef::Camera { device: device.into(), width, height, fps }, transform: Transform::default() }
}

fn scene(revision: u64, layers: Vec<Layer>) -> HostScene {
    HostScene { revision, layers, audio: vec![] }
}

fn state_of(st: &HostStatus, id: u64) -> Option<(SourceState, String)> {
    st.sources.iter().find(|s| s.id == id).map(|s| (s.state, s.message.clone()))
}

#[test]
fn the_software_backend_says_it_cannot_capture_a_camera() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![camera(3, "/dev/video0", 0, 0, 0)]));
    wait_for("the camera's state", Duration::from_secs(10), || state_of(&sup.status(), 3).is_some());
    let (state, message) = state_of(&sup.status(), 3).expect("state");
    assert_eq!(state, SourceState::Error);
    assert!(message.contains("software"), "{message}");
    assert!(sup.list_devices(DeviceKind::Camera, Duration::from_secs(5)).is_err());
}

#[test]
fn a_scene_with_a_bad_camera_is_refused_and_the_old_one_stays() {
    let sup = Supervisor::start(options(BackendChoice::Software)).expect("start");
    sup.wait_ready(Duration::from_secs(20)).expect("ready");
    sup.set_scene(scene(1, vec![]));
    wait_for("scene 1", Duration::from_secs(10), || sup.status().scene_revision == Some(1));
    for (i, bad) in [camera(3, "video0", 0, 0, 0), camera(3, "/dev/a\0b", 0, 0, 0), camera(3, "/dev/video0", 640, 0, 0), camera(3, "/dev/video0", 0, 0, 9999)]
        .into_iter()
        .enumerate()
    {
        sup.set_scene(scene(2 + i as u64, vec![bad]));
        wait_for("the error", Duration::from_secs(10), || sup.status().error.is_some());
        assert_eq!(sup.status().scene_revision, Some(1), "the old scene stays");
    }
}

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

/// With libobs: a camera with no device waits, one whose device is not there is lost, one whose
/// device node exists runs (here `/dev/null`: libobs cannot read frames from it, and says nothing
/// the host dies of), a scene change keeps the camera and its removal stops it.
#[test]
fn libobs_runs_cameras_across_scenes_and_reports_their_state() {
    let Some(opts) = libobs_options() else { return };
    let sup = Supervisor::start(opts).expect("start");
    sup.wait_ready(Duration::from_secs(60)).expect("ready");
    assert!(sup.list_devices(DeviceKind::Camera, Duration::from_secs(10)).is_ok(), "the list works with or without cameras");
    sup.set_scene(scene(1, vec![camera(1, "", 0, 0, 0), camera(2, "/dev/cfa4-no-such-camera", 1280, 720, 30), camera(3, "/dev/null", 640, 480, 15)]));
    wait_for("the states", Duration::from_secs(20), || (1..=3).all(|id| state_of(&sup.status(), id).is_some()));
    let st = sup.status();
    assert_eq!(state_of(&st, 1).map(|s| s.0), Some(SourceState::Waiting));
    let lost = state_of(&st, 2).expect("camera 2");
    assert_eq!(lost.0, SourceState::Lost);
    assert!(lost.1.contains("cfa4-no-such-camera"), "{}", lost.1);
    assert_eq!(state_of(&st, 3).map(|s| s.0), Some(SourceState::Ok));
    // another scene with the same cameras (a moved layer): no new open, no crash
    let mut moved = scene(2, vec![camera(2, "/dev/cfa4-no-such-camera", 1280, 720, 30), camera(3, "/dev/null", 640, 480, 15)]);
    moved.layers[1].transform.x = 10.0;
    sup.set_scene(moved);
    wait_for("scene 2", Duration::from_secs(20), || sup.status().scene_revision == Some(2));
    // a scene that keeps a camera keeps its state (the host does not report it again)
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(state_of(&sup.status(), 2).map(|s| s.0), Some(SourceState::Lost));
    assert_eq!(state_of(&sup.status(), 3).map(|s| s.0), Some(SourceState::Ok));
    assert!(state_of(&sup.status(), 1).is_none(), "the dropped camera is forgotten");
    // a camera that changes its mode, one that is dropped
    sup.set_scene(scene(3, vec![camera(3, "/dev/null", 1920, 1080, 30)]));
    wait_for("scene 3", Duration::from_secs(20), || sup.status().scene_revision == Some(3));
    std::thread::sleep(Duration::from_millis(500));
    assert!(sup.status().error.is_none(), "{:?}", sup.status().error);
    assert_eq!((sup.status().starts, sup.status().crashes), (1, 0), "the host did not restart");
    sup.set_scene(scene(4, vec![]));
    wait_for("scene 4", Duration::from_secs(20), || sup.status().scene_revision == Some(4));
}
