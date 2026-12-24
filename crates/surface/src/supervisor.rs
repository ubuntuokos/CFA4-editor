//! The supervisor of adapter child processes (CFA4-HW-CONTROL-SURFACES-001, integration annex
//! E2, decision Q1): `cfa4-cli surfaces --adapter <family>` is started from here, in the `serve`
//! process, and speaks the `cfa4-surface-adapter` JSON lines of `cfa4-surface-adapters`.
//!
//! One [`AdapterSupervisor`] owns one child. A reader thread decodes the child's lines and sends
//! [`AdapterEvent`]s on a channel; [`AdapterSupervisor::send`] writes a [`Command`]. A child that
//! says something unknown, writes an oversized line, or exits only ends its own supervisor: the
//! rest of CFA4 keeps running (AGENTS R2.5). Nothing here panics on child output.

use crate::lane::Queued;
use cfa4_surface_adapters::wire::{self, Command, ControlGroup, Event, HelloInfo, InputAction};
use cfa4_surface_model::{ControlId, DeviceId, FeedbackTarget, FeedbackValue, MonoNs, SurfaceFeedback, SurfaceInput};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Longest line accepted from a child, in bytes. A key-image answer is small; this only stops a
/// broken child from filling memory.
pub const MAX_LINE: usize = 1 << 20;

/// What the supervisor tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum AdapterEvent {
    /// The child's first line was accepted.
    Ready(HelloInfo),
    /// Any later line: a device came or went, an input, an ack or an error of the child.
    Wire(Event),
    /// The child said something the supervisor cannot use (bad JSON, refused hello, long line).
    /// The child is stopped after a refused hello or an oversized line.
    Problem(String),
    /// The child's output ended (it exited or was stopped). Always the last event.
    Ended,
}

/// Why a child could not be started or written to.
#[derive(Debug, thiserror::Error)]
pub enum SupervisorError {
    #[error("cannot start the adapter: {0}")]
    Spawn(String),
    #[error("the adapter is not running")]
    NotRunning,
}

/// One running adapter child.
pub struct AdapterSupervisor {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: Option<JoinHandle<()>>,
    events: Receiver<AdapterEvent>,
}

impl AdapterSupervisor {
    /// Starts `program args…` with stdin and stdout piped (stderr is dropped).
    pub fn spawn(program: &str, args: &[&str]) -> Result<Self, SupervisorError> {
        let mut child = Process::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| SupervisorError::Spawn(e.to_string()))?;
        let stdout = child.stdout.take().ok_or_else(|| SupervisorError::Spawn("no stdout".into()))?;
        let stdin = child.stdin.take();
        let (tx, events) = mpsc::channel();
        let reader = thread::Builder::new()
            .name("surface-adapter-reader".into())
            .spawn(move || {
                let tx2 = tx.clone();
                if catch_unwind(AssertUnwindSafe(|| read_loop(BufReader::new(stdout), &tx))).is_err() {
                    let _ = tx2.send(AdapterEvent::Problem("the adapter reader failed unexpectedly".into()));
                }
                let _ = tx2.send(AdapterEvent::Ended);
            })
            .map_err(|e| SupervisorError::Spawn(e.to_string()))?;
        Ok(Self { child, stdin, reader: Some(reader), events })
    }

    /// The next event, waiting at most `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<AdapterEvent> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Writes one command line to the child.
    pub fn send(&mut self, command: &Command) -> Result<(), SupervisorError> {
        let stdin = self.stdin.as_mut().ok_or(SupervisorError::NotRunning)?;
        let mut line = serde_json::to_string(command).map_err(|_| SupervisorError::NotRunning)?;
        line.push('\n');
        stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).map_err(|_| SupervisorError::NotRunning)
    }

    /// Asks the child to quit, then stops it if it is still there.
    pub fn stop(&mut self) {
        let _ = self.send(&Command::Quit);
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The reader ends by itself when the pipe closes. A grandchild that keeps the pipe open
        // must not block the session, so the thread is detached, not joined.
        self.reader = None;
    }
}

impl Drop for AdapterSupervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A device an adapter reported as connected.
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterDevice {
    /// The id the profile binds to: `hid:<vid>:<pid>:sn:<hash>` when the serial is unique, else
    /// the adapter's own `hid:<vid>:<pid>:<path>` (plan §7.3).
    pub id: DeviceId,
    /// Catalogue model id (`ajazz.akp153e`).
    pub model: String,
    pub vid: u16,
    pub pid: u16,
    pub controls: Vec<ControlGroup>,
    /// The adapter's own name for the device, used in commands to it.
    pub wire_id: String,
}

/// What one adapter event changed.
#[derive(Debug, Default, PartialEq)]
pub struct BridgeOut {
    /// Inputs for the engine's surface mapping, in device order.
    pub inputs: Vec<Queued>,
    /// Messages for the user (`surfaceError`).
    pub problems: Vec<String>,
}

/// The state of one adapter as the session sees it: which devices are connected, and the inputs
/// as the `SurfaceInput` of the model. Pure: no I/O, so it is tested without a child.
#[derive(Debug, Default)]
pub struct Bridge {
    devices: BTreeMap<String, AdapterDevice>,
    seq: BTreeMap<String, u64>,
    ready: Option<HelloInfo>,
    ended: bool,
    gone: Vec<DeviceId>,
}

/// The binding name of key `index` (0-based) of control group `group`: `key1`…, `button1`….
pub fn control_name(group: &str, index: u32) -> String {
    let base = match group {
        "keys" => "key",
        "buttons" => "button",
        other => other,
    };
    format!("{base}{}", index.saturating_add(1))
}

/// Why a feedback cannot go to an adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedbackRefused {
    /// The device is not connected through this adapter.
    UnknownDevice,
    /// The adapter has no such output (a LED on a deck, a fader).
    Unsupported,
    /// A key image names a picture in the key image ring; the caller reads the pixels from the
    /// ring and uses [`Bridge::image_command`]. Nothing is sent from `command_for`.
    ImageRingMissing,
    /// The control is not a key with a display on this device.
    NoDisplay,
}

impl Bridge {
    /// The adapter command for one feedback (plan §5.3). `seq` is echoed in the adapter's `ack`.
    pub fn command_for(&self, fb: &SurfaceFeedback, seq: u64) -> Result<Command, FeedbackRefused> {
        let d = self.device_by_id(&fb.device.0).ok_or(FeedbackRefused::UnknownDevice)?;
        let device = d.wire_id.clone();
        let seq = Some(seq);
        match (&fb.target, &fb.value) {
            (FeedbackTarget::Brightness, FeedbackValue::Percent(p)) => Ok(Command::SetBrightness { seq, device, percent: (*p).min(100) }),
            (FeedbackTarget::KeyImage { .. }, FeedbackValue::Image(_)) => Err(FeedbackRefused::ImageRingMissing),
            (FeedbackTarget::DeviceState, FeedbackValue::Bool(false)) => Ok(Command::Sleep { seq, device }),
            _ => Err(FeedbackRefused::Unsupported),
        }
    }

    /// The `setImage` command for a key image whose pixels the caller read from the ring
    /// (`width × height × 4` bytes, RGBA, straight alpha). Pure.
    pub fn image_command(&self, fb: &SurfaceFeedback, seq: u64, width: u32, height: u32, rgba: &[u8]) -> Result<Command, FeedbackRefused> {
        use base64::Engine as _;
        let FeedbackTarget::KeyImage { control } = &fb.target else { return Err(FeedbackRefused::Unsupported) };
        let d = self.device_by_id(&fb.device.0).ok_or(FeedbackRefused::UnknownDevice)?;
        let (group, index) = d
            .controls
            .iter()
            .filter(|g| g.image.is_some())
            .find_map(|g| (0..g.count).find(|i| ControlId::hid_named(&control_name(&g.id, *i)) == *control).map(|i| (g.id.clone(), i)))
            .ok_or(FeedbackRefused::NoDisplay)?;
        Ok(Command::SetImage {
            seq: Some(seq),
            device: d.wire_id.clone(),
            control: group,
            index,
            width,
            height,
            rgba: base64::engine::general_purpose::STANDARD.encode(rgba),
        })
    }

    pub fn ready(&self) -> Option<&HelloInfo> {
        self.ready.as_ref()
    }
    pub fn ended(&self) -> bool {
        self.ended
    }
    /// The devices disconnected since the last call.
    pub fn take_gone(&mut self) -> Vec<DeviceId> {
        std::mem::take(&mut self.gone)
    }
    pub fn devices(&self) -> impl Iterator<Item = &AdapterDevice> {
        self.devices.values()
    }
    pub fn device_by_id(&self, id: &str) -> Option<&AdapterDevice> {
        self.devices.values().find(|d| d.id.0 == id)
    }

    /// Applies one event of the supervisor; `at` is the receive time.
    pub fn apply(&mut self, event: AdapterEvent, at: MonoNs) -> BridgeOut {
        let mut out = BridgeOut::default();
        match event {
            AdapterEvent::Ready(info) => self.ready = Some(info),
            AdapterEvent::Problem(m) => out.problems.push(m),
            AdapterEvent::Ended => {
                self.ended = true;
                self.gone.extend(std::mem::take(&mut self.devices).into_values().map(|d| d.id));
            }
            AdapterEvent::Wire(Event::Connected { device, model, vid, pid, serial_hash, serial_unique, controls, .. }) => {
                let id = serial_hash
                    .as_deref()
                    .filter(|_| serial_unique)
                    .and_then(|h| DeviceId::hid_serial(vid, pid, h))
                    .unwrap_or_else(|| DeviceId(device.clone()));
                self.seq.remove(&device);
                self.devices.insert(device.clone(), AdapterDevice { id, model, vid, pid, controls, wire_id: device });
            }
            AdapterEvent::Wire(Event::Disconnected { device }) => {
                if let Some(d) = self.devices.remove(&device) {
                    self.gone.push(d.id);
                }
                self.seq.remove(&device);
            }
            AdapterEvent::Wire(Event::Input { device, control, index, action, ts_ns }) => {
                let Some(d) = self.devices.get(&device) else {
                    out.problems.push(format!("input from an unknown device {device}"));
                    return out;
                };
                let n = self.seq.entry(device).or_insert(0);
                *n = n.saturating_add(1);
                out.inputs.push(Queued {
                    device: d.id.clone(),
                    seq: *n,
                    // The adapter's own reading when it sent one (AC-05), else our receive time.
                    at: ts_ns.map_or(at, MonoNs),
                    input: SurfaceInput::Button { control: ControlId::hid_named(&control_name(&control, index)), pressed: action == InputAction::Press },
                    raw: Vec::new(),
                });
            }
            AdapterEvent::Wire(Event::Error { code, message, .. }) => out.problems.push(format!("{}: {message} {}", code.as_str(), code.hint().1)),
            AdapterEvent::Wire(Event::Ack { .. } | Event::Hello { .. }) => {}
        }
        out
    }
}

fn read_loop<R: BufRead>(mut input: R, tx: &Sender<AdapterEvent>) {
    let mut first = true;
    let mut line = Vec::new();
    loop {
        line.clear();
        match read_bounded_line(&mut input, &mut line) {
            Ok(Some(true)) => {}
            Ok(Some(false)) => {
                let _ = tx.send(AdapterEvent::Problem(format!("a line of the adapter is longer than {MAX_LINE} bytes")));
                return;
            }
            Ok(None) | Err(_) => return,
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let event: Event = match serde_json::from_str(text) {
            Ok(e) => e,
            Err(e) => {
                let _ = tx.send(AdapterEvent::Problem(format!("the adapter wrote a line that is not an event: {e}")));
                if first {
                    return;
                }
                continue;
            }
        };
        if first {
            first = false;
            match wire::check_hello(&event) {
                Ok(info) => {
                    let _ = tx.send(AdapterEvent::Ready(info));
                }
                Err(refused) => {
                    let _ = tx.send(AdapterEvent::Problem(refused.message));
                    return;
                }
            }
        } else if tx.send(AdapterEvent::Wire(event)).is_err() {
            return;
        }
    }
}

/// Reads one line of at most [`MAX_LINE`] bytes. `Ok(Some(true))`: a line; `Ok(Some(false))`:
/// too long; `Ok(None)`: end of input.
fn read_bounded_line<R: BufRead>(input: &mut R, out: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(if out.is_empty() { None } else { Some(true) });
        }
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => {
                out.extend_from_slice(buf.get(..i).unwrap_or_default());
                input.consume(i + 1);
                return Ok(Some(out.len() <= MAX_LINE));
            }
            None => {
                let n = buf.len();
                out.extend_from_slice(buf);
                input.consume(n);
                if out.len() > MAX_LINE {
                    return Ok(Some(false));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(s: &AdapterSupervisor) -> Vec<AdapterEvent> {
        let mut v = Vec::new();
        while let Some(e) = s.recv_timeout(Duration::from_secs(5)) {
            let end = e == AdapterEvent::Ended;
            v.push(e);
            if end {
                break;
            }
        }
        v
    }

    const HELLO: &str = r#"{"type":"hello","protocol":"cfa4-surface-adapter","protocolVersion":3,"adapter":"x","adapterVersion":"1","models":[]}"#;

    #[test]
    fn accepts_hello_then_forwards_events_then_ends() {
        let script = format!("echo '{HELLO}'; echo '{{\"type\":\"disconnected\",\"device\":\"d\"}}'");
        let s = AdapterSupervisor::spawn("sh", &["-c", &script]).expect("spawn");
        let ev = drain(&s);
        assert!(matches!(ev.first(), Some(AdapterEvent::Ready(i)) if i.family == "x"));
        assert!(matches!(ev.get(1), Some(AdapterEvent::Wire(Event::Disconnected { .. }))));
        assert_eq!(ev.last(), Some(&AdapterEvent::Ended));
    }

    #[test]
    fn refuses_a_wrong_first_line_and_a_missing_program() {
        let s = AdapterSupervisor::spawn("sh", &["-c", "echo '{\"type\":\"ack\",\"seq\":1}'"]).expect("spawn");
        let ev = drain(&s);
        assert!(matches!(ev.first(), Some(AdapterEvent::Problem(_))));
        assert_eq!(ev.last(), Some(&AdapterEvent::Ended));
        assert!(AdapterSupervisor::spawn("/nonexistent/cfa4-adapter", &[]).is_err());
    }

    #[test]
    fn garbage_and_oversized_lines_do_not_panic() {
        let script = format!("echo '{HELLO}'; echo 'not json'; head -c 2000000 /dev/zero | tr '\\0' a; echo");
        let s = AdapterSupervisor::spawn("sh", &["-c", &script]).expect("spawn");
        let ev = drain(&s);
        assert!(ev.iter().filter(|e| matches!(e, AdapterEvent::Problem(_))).count() >= 2);
        assert_eq!(ev.last(), Some(&AdapterEvent::Ended));
    }

    #[test]
    fn commands_reach_the_child_and_stop_ends_it() {
        let script = format!("echo '{HELLO}'; read l; echo \"$l\" >&2; cat >/dev/null");
        let mut s = AdapterSupervisor::spawn("sh", &["-c", &script]).expect("spawn");
        assert!(matches!(s.recv_timeout(Duration::from_secs(5)), Some(AdapterEvent::Ready(_))));
        assert!(s.send(&Command::Sleep { seq: None, device: "d".into() }).is_ok());
        s.stop();
        assert!(s.send(&Command::Quit).is_err());
    }

    #[test]
    fn a_key_image_becomes_a_set_image_for_the_right_key() {
        use cfa4_surface_adapters::wire::ControlGroup;
        use cfa4_surface_model::{FeedbackPriority, FeedbackTarget};
        let mut b = Bridge::default();
        let id = "hid:0300:1010:/dev/hidraw3";
        let group = |id: &str, image| ControlGroup { id: id.into(), control_type: "x".into(), count: 3, rows: None, columns: None, image };
        b.apply(
            AdapterEvent::Wire(Event::Connected {
                device: id.into(),
                model: "m".into(),
                vid: 1,
                pid: 2,
                firmware: None,
                serial_hash: None,
                serial_unique: false,
                controls: vec![group("keys", Some((2, 1))), group("buttons", None)],
            }),
            MonoNs(0),
        );
        let fb = |control: &str| SurfaceFeedback {
            device: DeviceId(id.into()),
            target: FeedbackTarget::KeyImage { control: ControlId::hid_named(control) },
            value: FeedbackValue::Image("r:0:2x1".into()),
            priority: FeedbackPriority::Immediate,
            at: MonoNs(0),
        };
        let px = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let Ok(Command::SetImage { control, index, width, height, rgba, seq, device }) = b.image_command(&fb("key2"), 5, 2, 1, &px) else {
            panic!("no setImage")
        };
        assert_eq!((control.as_str(), index, width, height, seq, device.as_str()), ("keys", 1, 2, 1, Some(5), id));
        assert_eq!(wire::decode_rgba(2, 1, &rgba).map(|i| i.into_raw()), Ok(px.to_vec()));
        // a key without a display, a key that does not exist, a device that is gone
        assert_eq!(b.image_command(&fb("button1"), 1, 2, 1, &px), Err(FeedbackRefused::NoDisplay));
        assert_eq!(b.image_command(&fb("key9"), 1, 2, 1, &px), Err(FeedbackRefused::NoDisplay));
    }

    #[test]
    fn feedback_becomes_adapter_commands_or_a_clear_refusal() {
        use cfa4_surface_model::{FeedbackPriority, FeedbackTarget};
        let mut b = Bridge::default();
        b.apply(
            AdapterEvent::Wire(Event::Connected {
                device: "hid:0300:1010:/dev/hidraw3".into(),
                model: "m".into(),
                vid: 1,
                pid: 2,
                firmware: None,
                serial_hash: None,
                serial_unique: false,
                controls: vec![],
            }),
            MonoNs(0),
        );
        let fb = |device: &str, target, value| SurfaceFeedback {
            device: DeviceId(device.into()),
            target,
            value,
            priority: FeedbackPriority::Immediate,
            at: MonoNs(0),
        };
        let id = "hid:0300:1010:/dev/hidraw3";
        assert!(matches!(
            b.command_for(&fb(id, FeedbackTarget::Brightness, FeedbackValue::Percent(250)), 7),
            Ok(Command::SetBrightness { percent: 100, seq: Some(7), .. })
        ));
        assert!(matches!(b.command_for(&fb(id, FeedbackTarget::DeviceState, FeedbackValue::Bool(false)), 8), Ok(Command::Sleep { .. })));
        assert_eq!(b.command_for(&fb("nope", FeedbackTarget::Brightness, FeedbackValue::Percent(5)), 1), Err(FeedbackRefused::UnknownDevice));
        assert_eq!(b.command_for(&fb(id, FeedbackTarget::Timecode, FeedbackValue::Bool(true)), 1), Err(FeedbackRefused::Unsupported));
        let img = fb(id, FeedbackTarget::KeyImage { control: ControlId::hid_named("key1") }, FeedbackValue::Image("ring:1".into()));
        assert_eq!(b.command_for(&img, 1), Err(FeedbackRefused::ImageRingMissing));
    }

    #[test]
    fn bridge_tracks_devices_and_numbers_inputs() {
        let mut b = Bridge::default();
        let conn = |serial: Option<&str>, unique: bool| {
            AdapterEvent::Wire(Event::Connected {
                device: "hid:0300:1010:/dev/hidraw3".into(),
                model: "ajazz.akp153e".into(),
                vid: 0x0300,
                pid: 0x1010,
                firmware: None,
                serial_hash: serial.map(str::to_owned),
                serial_unique: unique,
                controls: vec![],
            })
        };
        b.apply(conn(Some("sha256:abcd1234"), false), MonoNs(1));
        assert_eq!(b.devices().next().map(|d| d.id.0.as_str()), Some("hid:0300:1010:/dev/hidraw3"));
        b.apply(conn(Some("sha256:abcd1234"), true), MonoNs(1));
        assert_eq!(b.devices().next().map(|d| d.id.0.as_str()), Some("hid:0300:1010:sn:abcd1234"));
        let input =
            |i, a| AdapterEvent::Wire(Event::Input { device: "hid:0300:1010:/dev/hidraw3".into(), control: "keys".into(), index: i, action: a, ts_ns: None });
        let o1 = b.apply(input(2, InputAction::Press), MonoNs(5));
        let o2 = b.apply(input(2, InputAction::Release), MonoNs(6));
        assert_eq!((o1.inputs[0].seq, o2.inputs[0].seq), (1, 2));
        assert!(matches!(&o1.inputs[0].input, SurfaceInput::Button { control, pressed: true } if *control == ControlId::hid_named("key3")));
        let unknown = b.apply(
            AdapterEvent::Wire(Event::Input { device: "nope".into(), control: "keys".into(), index: 0, action: InputAction::Press, ts_ns: None }),
            MonoNs(7),
        );
        assert!(unknown.inputs.is_empty() && unknown.problems.len() == 1);
        // an input that carries the adapter's own stamp keeps it; one without gets the receive time
        let stamped = AdapterEvent::Wire(Event::Input {
            device: "hid:0300:1010:/dev/hidraw3".into(),
            control: "keys".into(),
            index: 0,
            action: InputAction::Press,
            ts_ns: Some(1234),
        });
        assert_eq!(b.apply(stamped, MonoNs(9_999)).inputs[0].at, MonoNs(1234));
        assert_eq!(o1.inputs[0].at, MonoNs(5));
        b.apply(AdapterEvent::Wire(Event::Disconnected { device: "hid:0300:1010:/dev/hidraw3".into() }), MonoNs(8));
        assert_eq!(b.devices().count(), 0);
        assert_eq!(b.take_gone().len(), 1, "G4: the session hears which device went away");
        assert!(b.take_gone().is_empty());
        b.apply(AdapterEvent::Ended, MonoNs(9));
        assert!(b.ended());
    }

    /// AC-06: forcing one family's process to stop does not lose a key of another family.
    #[test]
    fn one_adapter_stopping_does_not_touch_another() {
        let conn = r#"{"type":"connected","device":"d","model":"m","vid":1,"pid":2,"serialUnique":false,"controls":[]}"#;
        let press = r#"{"type":"input","device":"d","control":"keys","index":0,"action":"press"}"#;
        let healthy = format!("echo '{HELLO}'; echo '{conn}'; i=0; while [ $i -lt 100 ]; do echo '{press}'; i=$((i+1)); sleep 0.005; done; sleep 5");
        let doomed = format!("echo '{HELLO}'; sleep 30");
        let a = AdapterSupervisor::spawn("sh", &["-c", &healthy]).expect("a");
        let mut b = AdapterSupervisor::spawn("sh", &["-c", &doomed]).expect("b");
        assert!(matches!(b.recv_timeout(Duration::from_secs(5)), Some(AdapterEvent::Ready(_))));
        b.stop();
        let mut bridge = Bridge::default();
        let mut inputs = 0;
        while inputs < 100 {
            match a.recv_timeout(Duration::from_secs(10)) {
                Some(ev) => inputs += bridge.apply(ev, MonoNs(0)).inputs.len(),
                None => break,
            }
        }
        assert_eq!(inputs, 100);
    }
}
