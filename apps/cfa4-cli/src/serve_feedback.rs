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
use cfa4_surface_model::timecode_out::TcParts;
use cfa4_surface_model::{DeviceId, MonoNs};
use cfa4_surface_model::{FeedbackTarget, FeedbackValue};
use cfa4_time::{FrameRate, Tick};

/// Default rate limit and echo window of a device without its own profile values (spec 10).
const MIN_INTERVAL_MS: u32 = 15;
const ECHO_MS: u32 = 100;
/// After the sequencer could not be opened, wait this long before trying again.
const RETRY: Duration = Duration::from_secs(5);

/// The time base the timecode is shown in: the active sequence's frame rate and drop-frame setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimecodeBase {
    pub rate: FrameRate,
    pub drop_frame: bool,
}

/// The fields of `hh:mm:ss:ff` for `tick`, or `None` for a negative time or a field the message cannot hold
/// (a rate with three-digit frames, hours past 99).
fn parts_of(tick: i64, base: TimecodeBase) -> Option<TcParts> {
    let frame = base.rate.frame_at(Tick(tick));
    if frame < 0 {
        return None;
    }
    let (_neg, h, m, s, f) = cfa4_time::frames_to_fields(frame, base.rate, base.drop_frame);
    Some(TcParts {
        hours: u8::try_from(h).ok()?,
        minutes: u8::try_from(m).ok()?,
        seconds: u8::try_from(s).ok()?,
        frames: u8::try_from(f).ok()?,
        drop_frame: base.drop_frame && base.rate.supports_drop_frame(),
    })
}

struct Lane {
    gate: FeedbackGate,
    echo: EchoFilter,
    /// F-TC-B: the timecode is not rate-limited by the gate (its own interval from the profile): the latest
    /// tick offered, and when and what was last sent.
    tc_pending: Option<i64>,
    tc_last: Option<(u64, TcParts)>,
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
        Self { gate: FeedbackGate::new(key.1, key.0), echo: EchoFilter::new(key.2), tc_pending: None, tc_last: None, key }
    }
}

#[derive(Default)]
pub struct Host {
    lanes: HashMap<String, Lane>,
    online_before: HashSet<String>,
    writer: Option<MidiWriter>,
    retry_at: Option<Instant>,
    /// F-TC-B: set by `serve` each tick from the open project; `None` while there is no sequence.
    tc_base: Option<TimecodeBase>,
    /// Timecode messages handed to the writer, for `surface.state`.
    tc_sent: u64,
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
                    lane.tc_pending = None;
                    lane.tc_last = None; // a returning device is shown the timecode again
                }
                continue;
            }
            present.insert(d.device.clone());
            let full = !self.online_before.contains(&d.device);
            let mut sent = Vec::new();
            if full {
                lane.tc_last = None;
            }
            for fb in surface_runtime::with(|rt| surface_runtime::feedback_poll(rt, prefs, &d.device, full, now, at)) {
                if fb.target == FeedbackTarget::Timecode {
                    if let FeedbackValue::Tick(t) = fb.value {
                        lane.tc_pending = Some(t);
                    }
                    continue;
                }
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
            // the timecode, at the profile's own pace; the switch off (or no carrier) sends nothing and forgets it
            match (d.timecode_feedback.then_some(d.feedback_timecode.as_ref()).flatten(), self.tc_base) {
                (Some(carrier), Some(base)) => {
                    let due = lane.tc_last.is_none_or(|(last, _)| at.0.saturating_sub(last) >= u64::from(carrier.min_interval_ms) * 1_000_000);
                    if due && let Some(parts) = lane.tc_pending.and_then(|t| parts_of(t, base)) {
                        if lane.tc_last.is_none_or(|(_, p)| p != parts)
                            && let Some(msg) = carrier.encode(&parts)
                        {
                            sent.push(msg);
                            lane.tc_last = Some((at.0, parts));
                            self.tc_sent = self.tc_sent.saturating_add(1);
                        }
                        lane.tc_pending = None;
                    }
                }
                _ => {
                    lane.tc_pending = None;
                    lane.tc_last = None;
                }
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
        let wanted =
            prefs.enabled && prefs.devices.iter().any(|d| d.enabled && d.device.starts_with("midi:") && (!d.bindings.is_empty() || d.timecode_feedback));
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

    /// The time base for the timecode (`None` without a sequence); set once a tick before [`Host::pump`].
    pub fn set_timecode_base(&mut self, base: Option<TimecodeBase>) {
        self.tc_base = base;
    }

    /// Timecode messages sent so far.
    pub fn timecode_sent(&self) -> u64 {
        self.tc_sent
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

    fn clock_at(time: i64, now: Instant) {
        surface_runtime::with(|rt| surface_runtime::clock(rt, &json!({"time": time, "playing": true, "speed": 1.0}), now)).unwrap();
    }

    fn tc_prefs(on: bool) -> ControlSurfacePrefs {
        let mut p = prefs();
        p.devices[0].timecode_feedback = on;
        p.devices[0].feedback_timecode =
            Some(cfa4_surface_model::timecode_out::TimecodeCarrier::new("F0 7E {tc} F7", cfa4_surface_model::timecode_out::TcEncoding::Digits, 100).unwrap());
        p
    }

    fn base() -> Option<TimecodeBase> {
        Some(TimecodeBase { rate: FrameRate::FPS_25, drop_frame: false })
    }

    fn is_tc(msgs: &[Vec<u8>]) -> Option<&Vec<u8>> {
        msgs.iter().find(|m| m.first() == Some(&0xf0))
    }

    #[test]
    fn the_timecode_goes_out_only_with_the_switch_a_carrier_and_a_sequence_and_at_its_own_pace() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        let t = |frames: i64| FrameRate::FPS_25.tick_of(frames).0;
        // 01:01:01:03 at 25 fps
        let frame = 25 * (3600 + 60 + 1) + 3;
        // switch off: nothing, though there is a carrier
        let mut host = Host::default();
        host.set_timecode_base(base());
        clock_at(t(frame), now);
        assert!(is_tc(&host.step(&tc_prefs(false), &online, now, MonoNs(1)).iter().flat_map(|(_, m)| m.clone()).collect::<Vec<_>>()).is_none());
        // no sequence: nothing
        let mut host = Host::default();
        assert!(host.step(&tc_prefs(true), &online, now, MonoNs(1)).iter().all(|(_, m)| is_tc(m).is_none()));
        // switch on, carrier, sequence: the message with the digits
        let mut host = Host::default();
        host.set_timecode_base(base());
        let first = host.step(&tc_prefs(true), &online, now, MonoNs(1_000_000_000));
        let msgs: Vec<Vec<u8>> = first.iter().flat_map(|(_, m)| m.clone()).collect();
        assert_eq!(is_tc(&msgs), Some(&vec![0xf0, 0x7e, 0, 1, 0, 1, 0, 1, 0, 3, 0xf7]));
        assert_eq!(host.timecode_sent(), 1);
        // 40 ms later the time has moved on, but the profile's 100 ms have not passed
        clock_at(t(frame + 1), now);
        let early = host.step(&tc_prefs(true), &online, now, MonoNs(1_040_000_000));
        assert!(early.iter().all(|(_, m)| is_tc(m).is_none()));
        // after 100 ms the latest time goes out
        let later = host.step(&tc_prefs(true), &online, now, MonoNs(1_110_000_000));
        let msgs: Vec<Vec<u8>> = later.iter().flat_map(|(_, m)| m.clone()).collect();
        assert_eq!(is_tc(&msgs), Some(&vec![0xf0, 0x7e, 0, 1, 0, 1, 0, 1, 0, 4, 0xf7]));
        assert_eq!(host.timecode_sent(), 2);
        // a time that did not change sends nothing again
        let same = host.step(&tc_prefs(true), &online, now, MonoNs(1_300_000_000));
        assert!(same.iter().all(|(_, m)| is_tc(m).is_none()));
    }

    #[test]
    fn a_device_that_comes_back_is_shown_the_timecode_again_and_the_switch_off_stops_it() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        let mut host = Host::default();
        host.set_timecode_base(base());
        clock_at(FrameRate::FPS_25.tick_of(25).0, now);
        assert!(host.step(&tc_prefs(true), &online, now, MonoNs(1)).iter().any(|(_, m)| is_tc(m).is_some()));
        host.step(&tc_prefs(true), &HashSet::new(), now, MonoNs(2)); // unplugged
        assert!(host.step(&tc_prefs(true), &online, now, MonoNs(3)).iter().any(|(_, m)| is_tc(m).is_some()), "shown again");
        // switched off: nothing more, however the time moves
        clock_at(FrameRate::FPS_25.tick_of(50).0, now);
        assert!(host.step(&tc_prefs(false), &online, now, MonoNs(2_000_000_000)).iter().all(|(_, m)| is_tc(m).is_none()));
    }

    #[test]
    fn a_negative_time_or_hours_past_99_send_nothing() {
        assert_eq!(parts_of(-1, TimecodeBase { rate: FrameRate::FPS_25, drop_frame: false }), None);
        let t = FrameRate::FPS_25.tick_of(25 * 3600 * 100).0;
        let hundred = parts_of(t, TimecodeBase { rate: FrameRate::FPS_25, drop_frame: false }).unwrap();
        assert_eq!(hundred.hours, 100);
        let carrier = cfa4_surface_model::timecode_out::TimecodeCarrier::new("F0 {tc} F7", cfa4_surface_model::timecode_out::TcEncoding::Ascii, 100).unwrap();
        assert_eq!(carrier.encode(&hundred), None, "hours past 99 are not sent");
        let p = parts_of(FrameRate::FPS_25.tick_of(1).0, TimecodeBase { rate: FrameRate::FPS_25, drop_frame: false }).unwrap();
        assert_eq!((p.hours, p.minutes, p.seconds, p.frames, p.drop_frame), (0, 0, 0, 1, false));
    }

    #[test]
    fn the_switch_without_a_carrier_is_reported_as_not_supported_not_as_an_error() {
        surface_runtime::with(|rt| *rt = surface_runtime::Runtime::default());
        let now = Instant::now();
        let online = HashSet::from([DeviceId("midi:20:0".into())]);
        let mut host = Host::default();
        host.set_timecode_base(base());
        clock_at(FrameRate::FPS_25.tick_of(25).0, now);
        let mut p = prefs();
        p.devices[0].timecode_feedback = true; // no carrier in the profile
        assert!(host.step(&p, &online, now, MonoNs(1)).iter().all(|(_, m)| is_tc(m).is_none()));
        let state = surface_runtime::with(|rt| surface_runtime::state(rt, &p));
        assert!(state["feedback"]["unsupported"].as_array().is_some_and(|a| a.iter().any(|v| v == "timecode")), "{state}");
        let d = state["devices"].as_array().and_then(|a| a.iter().find(|d| d["device"] == "midi:20:0")).cloned().unwrap_or_default();
        assert_eq!((d["timecodeFeedback"].as_bool(), d["timecodeCarrier"].as_bool()), (Some(true), Some(false)));
    }
}
