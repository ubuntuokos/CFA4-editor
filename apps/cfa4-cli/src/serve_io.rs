//! `io.*` in `cfa4-cli serve` (CFA4-DECKLINK-001 F1a.9): the capture HAL of `cfa4-capture` on the
//! control channel and MCP. Until the vendor providers arrive (F1b) the only provider is the mock
//! device, so the CI can run the whole path without hardware.
//!
//! - `io.providers` → `[{kind, available}]`
//! - `io.devices.list` → `{devices: [DeviceInfo], events: [DeviceEvent]}`
//! - `io.device.status {device}` → `{device, open, started, stats?}`
//! - `io.input.open {device, format?}` / `io.input.close {device}`
//! - `io.capture.start {device, pull?}` / `io.capture.stop {device}`: `pull` takes that many frames
//!   at once (0 to [`MAX_PULL`]) and reports the first and last, so a test sees the stream move
//!   without a recorder; the mock never sleeps.
//!
//! `device` is the persistent name of a device. Every parameter is hostile: a wrong type, a name
//! that is too long or a count out of range is an error reply, never a panic.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Duration;

use cfa4_capture::mock::{MockConfig, MockProvider};
use cfa4_capture::{CaptureStream, DeviceId, DeviceProvider, InputConfig, PixelFormat, ProviderKind};
use serde_json::{Value, json};

/// Inputs open at the same time.
const MAX_OPEN: usize = 8;
/// Longest device name taken from a parameter.
const MAX_NAME: usize = 128;
/// Most frames one `io.capture.start` pulls.
pub const MAX_PULL: u64 = 10_000;

/// The method names of this module.
pub fn owns(method: &str) -> bool {
    matches!(method, "io.providers" | "io.devices.list" | "io.device.status" | "io.input.open" | "io.input.close" | "io.capture.start" | "io.capture.stop")
}

struct Input {
    stream: Box<dyn CaptureStream>,
    started: bool,
}

struct State {
    mock: MockProvider,
    open: BTreeMap<String, Input>,
}

fn new_state() -> State {
    State { mock: MockProvider::new(MockConfig::new("mock0")), open: BTreeMap::new() }
}

thread_local! {
    static IO: RefCell<State> = RefCell::new(new_state());
}

/// Runs one `io.*` method.
pub fn handle(method: &str, p: &Value) -> Result<Value, String> {
    IO.with_borrow_mut(|st| run(st, method, p))
}

fn run(st: &mut State, method: &str, p: &Value) -> Result<Value, String> {
    match method {
        "io.providers" => Ok(json!([{ "kind": ProviderKind::Mock, "available": st.mock.available() }])),
        "io.devices.list" => {
            let devices = st.mock.devices().map_err(|e| e.to_string())?;
            let events = st.mock.poll_events();
            Ok(json!({ "devices": devices, "events": events }))
        }
        "io.device.status" => {
            let name = device(p)?;
            let known = known(st, &name)?;
            Ok(match st.open.get(&name) {
                Some(i) => json!({ "device": known, "open": true, "started": i.started, "stats": i.stream.stats() }),
                None => json!({ "device": known, "open": false, "started": false }),
            })
        }
        "io.input.open" => {
            let name = device(p)?;
            let id = known(st, &name)?;
            let format = format(p)?;
            if st.open.contains_key(&name) {
                return Err(format!("the input of `{name}` is already open"));
            }
            if st.open.len() >= MAX_OPEN {
                return Err(format!("at most {MAX_OPEN} inputs can be open"));
            }
            let caps = st.mock.devices().map_err(|e| e.to_string())?;
            let connector = caps.iter().find(|d| d.id == id).and_then(|d| d.capabilities.inputs.first().cloned()).ok_or("the device has no input")?;
            let stream = st.mock.open_input(&id, &InputConfig { connector, mode: None, format }).map_err(|e| e.to_string())?;
            st.open.insert(name, Input { stream, started: false });
            Ok(json!({ "open": true }))
        }
        "io.input.close" => {
            let name = device(p)?;
            let mut input = st.open.remove(&name).ok_or_else(|| format!("the input of `{name}` is not open"))?;
            if input.started {
                input.stream.stop().map_err(|e| e.to_string())?;
            }
            Ok(json!({ "open": false }))
        }
        "io.capture.start" => {
            let name = device(p)?;
            let pull = pull(p)?;
            let input = st.open.get_mut(&name).ok_or_else(|| format!("the input of `{name}` is not open"))?;
            if input.started {
                return Err(format!("the capture of `{name}` is already running"));
            }
            input.stream.start().map_err(|e| e.to_string())?;
            input.started = true;
            let (mut first, mut last, mut taken) = (None, None, 0u64);
            for _ in 0..pull {
                match input.stream.next(Duration::ZERO).map_err(|e| e.to_string())? {
                    Some(f) => {
                        taken += 1;
                        first.get_or_insert(f.seq);
                        last = Some(f.seq);
                    }
                    None => break,
                }
            }
            Ok(json!({ "started": true, "pulled": taken, "firstSeq": first, "lastSeq": last, "stats": input.stream.stats() }))
        }
        "io.capture.stop" => {
            let name = device(p)?;
            let input = st.open.get_mut(&name).ok_or_else(|| format!("the input of `{name}` is not open"))?;
            if !input.started {
                return Err(format!("the capture of `{name}` is not running"));
            }
            input.stream.stop().map_err(|e| e.to_string())?;
            input.started = false;
            Ok(json!({ "started": false, "stats": input.stream.stats() }))
        }
        _ => Err(format!("unknown method `{method}`")),
    }
}

/// `device`: a non-empty persistent name.
fn device(p: &Value) -> Result<String, String> {
    let name = p.get("device").and_then(Value::as_str).ok_or("`device` must be a device name")?;
    if name.is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(format!("`device` must be 1 to {MAX_NAME} characters without control characters"));
    }
    Ok(name.to_string())
}

fn known(st: &mut State, name: &str) -> Result<DeviceId, String> {
    let devices = st.mock.devices().map_err(|e| e.to_string())?;
    devices.into_iter().map(|d| d.id).find(|id| id.persistent == name).ok_or_else(|| format!("device not found: {name}"))
}

fn format(p: &Value) -> Result<PixelFormat, String> {
    match p.get("format") {
        None | Some(Value::Null) => Ok(PixelFormat::Yuv10V210),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|_| "`format` must be one of yuv8Uyvy, yuv10V210, rgb10R210, rgb10R10l, rgb12R12l, bgra8, argb8".to_string()),
    }
}

fn pull(p: &Value) -> Result<u64, String> {
    match p.get("pull") {
        None | Some(Value::Null) => Ok(0),
        Some(v) => v.as_u64().filter(|n| *n <= MAX_PULL).ok_or_else(|| format!("`pull` must be a whole number from 0 to {MAX_PULL}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(m: &str, p: Value) -> Result<Value, String> {
        run(&mut new_state(), m, &p)
    }

    #[test]
    fn the_session_opens_pulls_and_closes() {
        let mut st = new_state();
        let r = |st: &mut State, m: &str, p: Value| run(st, m, &p);
        let list = r(&mut st, "io.devices.list", json!({})).unwrap();
        assert_eq!(list["devices"][0]["id"]["persistent"], "mock0");
        assert_eq!(r(&mut st, "io.device.status", json!({"device": "mock0"})).unwrap()["open"], false);
        r(&mut st, "io.input.open", json!({"device": "mock0"})).unwrap();
        let s = r(&mut st, "io.capture.start", json!({"device": "mock0", "pull": 5})).unwrap();
        assert_eq!((s["pulled"].as_u64(), s["firstSeq"].as_u64(), s["lastSeq"].as_u64()), (Some(5), Some(0), Some(4)));
        assert_eq!(s["stats"]["received"], 5);
        assert_eq!(r(&mut st, "io.device.status", json!({"device": "mock0"})).unwrap()["started"], true);
        r(&mut st, "io.capture.stop", json!({"device": "mock0"})).unwrap();
        r(&mut st, "io.input.close", json!({"device": "mock0"})).unwrap();
        assert_eq!(r(&mut st, "io.device.status", json!({"device": "mock0"})).unwrap()["open"], false);
    }

    #[test]
    fn providers_list_the_mock() {
        let v = call("io.providers", json!({})).unwrap();
        assert_eq!(v[0]["kind"], "mock");
        assert_eq!(v[0]["available"]["ready"]["api_version"], "mock-1");
    }

    #[test]
    fn hostile_parameters_are_errors() {
        for p in [
            json!({}),
            json!({"device": 5}),
            json!({"device": ""}),
            json!({"device": "a\u{0}b"}),
            json!({"device": "x".repeat(MAX_NAME + 1)}),
            json!([1]),
            json!(null),
        ] {
            for m in ["io.device.status", "io.input.open", "io.input.close", "io.capture.start", "io.capture.stop"] {
                assert!(call(m, p.clone()).is_err(), "{m} {p}");
            }
        }
        assert!(call("io.device.status", json!({"device": "nope"})).unwrap_err().contains("not found"));
        let mut st = new_state();
        run(&mut st, "io.input.open", &json!({"device": "mock0"})).unwrap();
        for p in [json!({"pull": -1}), json!({"pull": 1.5}), json!({"pull": "3"}), json!({"pull": MAX_PULL + 1}), json!({"pull": u64::MAX})] {
            let mut q = p.clone();
            q["device"] = json!("mock0");
            assert!(run(&mut st, "io.capture.start", &q).is_err(), "{p}");
        }
        assert!(run(&mut st, "io.input.open", &json!({"device": "mock0", "format": "nope"})).is_err());
    }

    #[test]
    fn wrong_order_is_an_error_not_a_panic() {
        let mut st = new_state();
        let d = json!({"device": "mock0"});
        assert!(run(&mut st, "io.capture.start", &d).is_err());
        assert!(run(&mut st, "io.capture.stop", &d).is_err());
        assert!(run(&mut st, "io.input.close", &d).is_err());
        run(&mut st, "io.input.open", &d).unwrap();
        assert!(run(&mut st, "io.input.open", &d).is_err());
        assert!(run(&mut st, "io.capture.stop", &d).is_err());
        run(&mut st, "io.capture.start", &d).unwrap();
        assert!(run(&mut st, "io.capture.start", &d).is_err());
        assert!(run(&mut st, "io.nothing", &d).is_err());
    }

    #[test]
    fn an_unsupported_format_reaches_the_provider_or_opens() {
        // the mock accepts any pixel format at open (it always delivers 10-bit 4:2:2)
        assert!(call("io.input.open", json!({"device": "mock0", "format": "bgra8"})).is_ok());
    }
}
