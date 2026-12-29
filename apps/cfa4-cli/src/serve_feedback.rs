//! Sending control surface feedback from `serve` (CFA4-CONTROL-SURFACE-001 F1b-E).
//!
//! The engine plans what a controller should show (`cfa4_engine::surface_out`); the model crate
//! decides how often and in which MIDI bytes (`cfa4_surface_model::midi_out`); the L5 writer
//! (`cfa4_surface::midi_out`) puts the bytes on the sequencer. This file joins the three once per
//! `serve` tick. [`Host::step`] has no I/O, so the whole path is tested without a sequencer.
//!
//! A device that is plugged in gets everything again; one that goes away drops what was held and
//! is not queued for. The messages sent are remembered so the controller repeating them back (a
//! motor fader) is not read as a hand (`echoSuppressMs`).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use cfa4_engine::control_surfaces::{ControlSurfacePrefs, DeviceSetting};
use cfa4_engine::surface_runtime;
use cfa4_surface::midi_out::{MidiWriter, Msg, WriterStats};
use cfa4_surface_model::midi_out::{EchoFilter, FeedbackGate, encode};
use cfa4_surface_model::{DeviceId, MonoNs};

/// Default rate limit and echo window of a device without its own profile values (spec 10).
const MIN_INTERVAL_MS: u32 = 15;
const ECHO_MS: u32 = 100;
/// After the sequencer could not be opened, wait this long before trying again.
const RETRY: Duration = Duration::from_secs(5);

struct Lane {
    gate: FeedbackGate,
    echo: EchoFilter,
    /// The settings the lane was built with (the profile's `feedback`): a change rebuilds it.
    key: (bool, u32, u32),
}

/// The lane settings of a device: `(enabled, minIntervalMs, echoSuppressMs)`, in the schema's
/// ranges (a stored value past them is cut, never trusted).
fn lane_key(d: &DeviceSetting) -> (bool, u32, u32) {
    (d.feedback_enabled, d.feedback_min_interval_ms.unwrap_or(MIN_INTERVAL_MS).min(1000), d.feedback_echo_suppress_ms.unwrap_or(ECHO_MS).min(500))
}

impl Lane {
    fn new(key: (bool, u32, u32)) -> Self {
        Self { gate: FeedbackGate::new(key.1, key.0), echo: EchoFilter::new(key.2), key }
    }
}

#[derive(Default)]
pub struct Host {
    lanes: HashMap<String, Lane>,
    online_before: HashSet<String>,
    writer: Option<MidiWriter>,
    retry_at: Option<Instant>,
}

impl Host {
    /// What to send to which device now. `online` are the devices that have a writable port.
    pub fn step(&mut self, prefs: &ControlSurfacePrefs, online: &HashSet<DeviceId>, now: Instant, at: MonoNs) -> Vec<(DeviceId, Vec<Msg>)> {
        let mut out = Vec::new();
        let mut present = HashSet::new();
        for d in prefs.devices.iter().filter(|d| d.device.starts_with("midi:") && d.enabled && prefs.enabled) {
            let id = DeviceId(d.device.clone());
            let key = lane_key(d);
            let lane = self.lanes.entry(d.device.clone()).or_insert_with(|| Lane::new(key));
            if lane.key != key {
                *lane = Lane::new(key);
                // a rebuilt gate knows nothing: the device is shown everything again
                self.online_before.remove(&d.device);
            }
            if !online.contains(&id) {
                if self.online_before.remove(&d.device) {
                    lane.gate.device_offline();
                }
                continue;
            }
            present.insert(d.device.clone());
            let full = !self.online_before.contains(&d.device);
            let mut sent = Vec::new();
            for fb in surface_runtime::with(|rt| surface_runtime::feedback_poll(rt, prefs, &d.device, full, now, at)) {
                if let Some(o) = lane.gate.offer(&fb, at) {
                    sent.extend(encode(&o.target, &o.value));
                }
            }
            for o in lane.gate.due(at) {
                sent.extend(encode(&o.target, &o.value));
            }
            for m in &sent {
                lane.echo.note_sent(m, at);
            }
            if !sent.is_empty() {
                out.push((id, sent));
            }
        }
        self.online_before = present;
        self.lanes.retain(|k, _| prefs.devices.iter().any(|d| &d.device == k));
        out
    }

    /// `true` when `raw` from `device` is the controller repeating what was just sent to it.
    pub fn is_echo(&self, device: &str, raw: &[u8], at: MonoNs) -> bool {
        self.lanes.get(device).is_some_and(|l| l.echo.is_echo(raw, at))
    }

    /// One tick: plan and send. Returns an error text when the sequencer cannot be opened (the
    /// caller reports it once; it is tried again after a pause).
    pub fn pump(&mut self, prefs: &ControlSurfacePrefs, now: Instant, at: MonoNs) -> Option<String> {
        let wanted = prefs.enabled && prefs.devices.iter().any(|d| d.enabled && d.device.starts_with("midi:") && !d.bindings.is_empty());
        if !wanted {
            self.writer = None;
            return None;
        }
        if self.writer.as_ref().is_some_and(|w| !w.running()) {
            self.writer = None;
        }
        let mut error = None;
        if self.writer.is_none() && self.retry_at.is_none_or(|t| now >= t) {
            match MidiWriter::start() {
                Ok(w) => {
                    self.writer = Some(w);
                    self.retry_at = None;
                }
                Err(e) => {
                    self.retry_at = Some(now + RETRY);
                    error = Some(e);
                }
            }
        }
        let Some(writer) = self.writer.as_ref() else { return error };
        let online = writer.online();
        for (device, msgs) in self.step(prefs, &online, now, at) {
            if let Some(w) = self.writer.as_ref() {
                w.send(&device, msgs);
            }
        }
        error
    }

    pub fn stats(&self) -> Option<WriterStats> {
        self.writer.as_ref().map(MidiWriter::stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_engine::control_surfaces::{Binding, DeviceSetting};
    use cfa4_surface_model::{ControlId, MidiKind};
    use serde_json::{Value, json};

    fn prefs() -> ControlSurfacePrefs {
        let b = Binding {
            control: ControlId::Midi { channel: 0, kind: MidiKind::Note, number: 94 },
            command: "playback.toggle".into(),
            params: Value::Null,
            context: String::new(),
        };
        ControlSurfacePrefs {
            enabled: true,
            devices: vec![DeviceSetting { device: "midi:20:0".into(), bindings: vec![b], ..Default::default() }],
            ..Default::default()
        }
    }

    fn clock(playing: bool, now: Instant) {
        surface_runtime::with(|rt| surface_runtime::clock(rt, &json!({"time": 0, "playing": playing, "speed": 1.0}), now)).unwrap();
    }

    #[test]
    fn a_device_that_comes_online_gets_its_state_and_then_only_changes() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let mut host = Host::default();
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        clock(true, now);
        // not online yet: nothing is queued for it
        assert!(host.step(&prefs(), &HashSet::new(), now, MonoNs(1)).is_empty());
        let first = host.step(&prefs(), &online, now, MonoNs(2));
        assert_eq!(first, vec![(DeviceId("midi:20:0".into()), vec![vec![0x90, 94, 127]])]);
        assert!(host.step(&prefs(), &online, now, MonoNs(3)).is_empty(), "no change, nothing sent");
        clock(false, now);
        let off = host.step(&prefs(), &online, now, MonoNs(4_000_000_000));
        assert_eq!(off[0].1, vec![vec![0x90, 94, 0]]);
        // unplugged and plugged in again: everything is sent again
        assert!(host.step(&prefs(), &HashSet::new(), now, MonoNs(5_000_000_000)).is_empty());
        let again = host.step(&prefs(), &online, now, MonoNs(6_000_000_000));
        assert_eq!(again[0].1, vec![vec![0x90, 94, 0]]);
    }

    #[test]
    fn what_was_sent_is_recognised_when_the_device_repeats_it() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let mut host = Host::default();
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        clock(true, now);
        host.step(&prefs(), &online, now, MonoNs(10));
        assert!(host.is_echo("midi:20:0", &[0x90, 94, 127], MonoNs(20)));
        assert!(!host.is_echo("midi:20:0", &[0x90, 94, 0], MonoNs(20)), "a different value is a hand");
        assert!(!host.is_echo("midi:20:0", &[0x90, 94, 127], MonoNs(10 + 200_000_000)), "after the window it is a hand");
        assert!(!host.is_echo("midi:9:9", &[0x90, 94, 127], MonoNs(20)));
    }

    #[test]
    fn the_profile_feedback_settings_reach_the_lane() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let mut host = Host::default();
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        clock(true, now);
        // feedback.enabled = false: silent
        let mut off = prefs();
        off.devices[0].feedback_enabled = false;
        assert!(host.step(&off, &online, now, MonoNs(1)).is_empty());
        // a 500 ms echo window (not the 100 ms default) still recognises the repeat
        let mut wide = prefs();
        wide.devices[0].feedback_echo_suppress_ms = Some(500);
        host.step(&wide, &online, now, MonoNs(10));
        assert!(host.is_echo("midi:20:0", &[0x90, 94, 127], MonoNs(10 + 400_000_000)));
        // out-of-range stored value is cut to the schema maximum
        let mut huge = prefs();
        huge.devices[0].feedback_echo_suppress_ms = Some(u32::MAX);
        assert_eq!(lane_key(&huge.devices[0]).2, 500);
    }

    #[test]
    fn a_disabled_device_or_surface_gets_nothing() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let mut host = Host::default();
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        clock(true, now);
        let mut p = prefs();
        p.devices[0].enabled = false;
        assert!(host.step(&p, &online, now, MonoNs(1)).is_empty());
        let mut p = prefs();
        p.enabled = false;
        assert!(host.step(&p, &online, now, MonoNs(1)).is_empty());
    }
}
