use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::Session;
use crate::camera_hw::CameraHost;

/// Two controls behind an automatic switch, a read-only one and one that ignores writes.
#[derive(Default)]
struct State {
    auto: i64,
    exposure: i64,
    gain: i64,
    cameras: Vec<(&'static str, &'static str)>,
    writes: Vec<u32>,
}

#[derive(Default)]
struct Fake(Mutex<State>);

impl CameraHost for Fake {
    fn list(&self) -> Result<Value, String> {
        let s = self.0.lock().map_err(|e| e.to_string())?;
        let cameras = s.cameras.iter().map(
            |(id, serial)| json!({ "id": id, "usb": { "vendorId": "1", "productId": "2", "serial": serial }, "info": { "driver": "uvcvideo", "card": "Cam" } }),
        );
        Ok(cameras.collect())
    }
    fn modes(&self, _: &str) -> Result<Value, String> {
        Ok(json!([]))
    }
    fn controls(&self, _: &str) -> Result<Value, String> {
        let s = self.0.lock().map_err(|e| e.to_string())?;
        Ok(json!([
            { "id": 1, "name": "Exposure", "kind": "integer", "min": 0, "max": 100, "step": 10, "default": 50, "value": s.exposure, "inactive": s.auto == 1 },
            { "id": 2, "name": "Auto Exposure", "kind": "boolean", "min": 0, "max": 1, "step": 1, "default": 1, "value": s.auto },
            { "id": 3, "name": "Temperature", "kind": "integer", "min": 0, "max": 9, "step": 1, "default": 0, "value": 3, "readOnly": true },
            { "id": 4, "name": "Gain", "kind": "integer", "min": 0, "max": 9, "step": 1, "default": 0, "value": s.gain },
        ]))
    }
    fn set(&self, _: &str, control: u32, value: &Value) -> Result<(), String> {
        let mut s = self.0.lock().map_err(|e| e.to_string())?;
        let v = value.as_i64().ok_or("not a number")?;
        s.writes.push(control);
        match control {
            1 => s.exposure = v,
            2 => s.auto = v,
            // the camera accepts the write and keeps its value
            4 => {}
            _ => return Err("cannot write".into()),
        }
        Ok(())
    }
}

fn session(cameras: &[(&'static str, &'static str)]) -> (Session, Arc<Fake>, std::path::PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cfa4-camera-{}-{n}", std::process::id()));
    let fake = Arc::new(Fake::default());
    fake.0.lock().unwrap().cameras = cameras.to_vec();
    let s = Session { camera_host: Some(fake.clone()), camera_profiles_path: Some(dir.join("camera-profiles.json")), ..Session::default() };
    (s, fake, dir)
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, p).unwrap()
}

#[test]
fn writes_are_checked_and_read_back() {
    let (mut s, fake, _) = session(&[("a", "S1")]);
    let set =
        |s: &mut Session, control: Value, value: Value| s.execute("devices.camera.control.set", json!({ "device": "a", "control": control, "value": value }));
    assert_eq!(set(&mut s, json!("exposure"), json!(30)).unwrap()["value"], 30);
    for (control, value) in [(json!(1), json!(35)), (json!(1), json!(110)), (json!(1), json!("x")), (json!(3), json!(1)), (json!("none"), json!(1))] {
        assert!(set(&mut s, control, value).is_err());
    }
    assert_eq!(fake.0.lock().unwrap().writes, [1], "a refused value is not written");
    let e = set(&mut s, json!("Gain"), json!(5)).unwrap_err().to_string();
    assert!(e.contains("kept 0"), "{e}");
}

#[test]
fn a_profile_restores_the_switch_before_the_value_and_reports_the_rest() {
    let (mut s, fake, dir) = session(&[("a", "S1")]);
    fake.0.lock().unwrap().exposure = 70;
    let saved = run(&mut s, "devices.camera.profile.save", json!({ "name": "stage", "device": "a" }));
    let names: Vec<&str> = saved["profile"]["controls"].as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    assert_eq!(names, ["Exposure", "Auto Exposure", "Gain"], "the read-only control is not saved");
    {
        let mut f = fake.0.lock().unwrap();
        (f.auto, f.exposure, f.gain) = (1, 0, 2);
    }
    let r = run(&mut s, "devices.camera.profile.apply", json!({ "name": "stage" }));
    let status: Vec<(&str, &str)> = r["results"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap(), x["status"].as_str().unwrap())).collect();
    assert_eq!(status, [("Auto Exposure", "applied"), ("Exposure", "applied"), ("Gain", "failed")]);
    assert_eq!(r["complete"], false);
    assert_eq!(fake.0.lock().unwrap().exposure, 70);
    run(&mut s, "devices.camera.profile.remove", json!({ "name": "stage" }));
    assert_eq!(run(&mut s, "devices.camera.profile.list", json!({}))["profiles"], json!([]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_profile_finds_its_own_camera() {
    let (mut s, fake, dir) = session(&[("a", "S1"), ("b", "S2")]);
    run(&mut s, "devices.camera.profile.save", json!({ "name": "p", "device": "b" }));
    assert_eq!(run(&mut s, "devices.camera.profile.apply", json!({ "name": "p" }))["device"], "b");
    fake.0.lock().unwrap().cameras = vec![("a", "S1")];
    assert!(s.execute("devices.camera.profile.apply", json!({ "name": "p" })).is_err(), "another serial number is another camera");
    assert_eq!(run(&mut s, "devices.camera.profile.apply", json!({ "name": "p", "device": "a" }))["device"], "a", "the same model, named");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn restore_runs_once_for_a_camera_that_appears() {
    let (mut s, fake, dir) = session(&[("a", "S1")]);
    run(&mut s, "devices.camera.profile.save", json!({ "name": "p", "device": "a" }));
    let restored = |s: &mut Session| run(s, "devices.camera.profile.restore", json!({}))["restored"].as_array().unwrap().len();
    assert_eq!(restored(&mut s), 0, "off by default");
    run(&mut s, "devices.camera.profile.set", json!({ "name": "p", "restoreOnReconnect": true }));
    s.camera_seen.clear();
    assert_eq!((restored(&mut s), restored(&mut s)), (1, 0));
    fake.0.lock().unwrap().cameras.clear();
    assert_eq!(restored(&mut s), 0);
    fake.0.lock().unwrap().cameras = vec![("a", "S1")];
    assert_eq!(restored(&mut s), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_damaged_profile_file_is_reported_and_kept() {
    let (mut s, _, dir) = session(&[("a", "S1")]);
    let file = dir.join("camera-profiles.json");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, b"{ not json").unwrap();
    assert!(s.execute("devices.camera.profile.list", json!({})).is_err());
    assert!(s.execute("devices.camera.profile.save", json!({ "name": "p", "device": "a" })).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), b"{ not json");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_fader_and_an_encoder_move_a_control_over_its_range() {
    let (mut s, fake, _) = session(&[("a", "S1")]);
    let set = |s: &mut Session, p: Value| s.execute("devices.camera.control.set", p);
    // no camera named: the first that has the control
    assert_eq!(set(&mut s, json!({ "control": 1, "position": 0.52 })).unwrap()["value"], 50);
    assert_eq!(set(&mut s, json!({ "control": 1, "position": 7.0 })).unwrap()["value"], 100);
    // one detent is at least one step
    assert_eq!(set(&mut s, json!({ "control": 1, "delta": -0.008 })).unwrap()["value"], 90);
    assert_eq!(set(&mut s, json!({ "control": 2, "position": 1.0 })).unwrap()["value"], 1);
    assert!(set(&mut s, json!({ "control": 99, "position": 0.5 })).is_err());
    assert!(set(&mut s, json!({ "control": 1, "value": 10 })).is_err(), "a raw value still names its camera");
    assert_eq!(fake.0.lock().unwrap().exposure, 90);
}

#[test]
fn a_button_bound_to_a_profile_sends_its_name() {
    use crate::control_surfaces::{Binding, ControlSurfacePrefs, DeviceSetting};
    let control: cfa4_surface_model::ControlId = serde_json::from_value(json!({ "midi": { "channel": 0, "kind": "note", "number": 3 } })).unwrap();
    let binding =
        Binding { control: control.clone(), command: "devices.camera.profile.apply".into(), params: json!({ "name": "stage" }), context: String::new() };
    let prefs = ControlSurfacePrefs {
        enabled: true,
        devices: vec![DeviceSetting { device: "d".into(), enabled: true, bindings: vec![binding], ..Default::default() }],
        ..Default::default()
    };
    let action = prefs.action("d", &control).unwrap();
    assert_eq!((action.command.as_str(), action.params), ("devices.camera.profile.apply", json!({ "name": "stage" })));
}
