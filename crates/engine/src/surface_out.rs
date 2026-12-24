//! Feedback production toward control surfaces (CFA4-CONTROL-SURFACE-001 F1b-C, ADR 0012).
//!
//! [`plan`] turns what the engine knows (the playback clock and the mixer strips the GUI reports
//! with `surface.clock`) and one device's assignments into the [`SurfaceFeedback`] list that the
//! I/O host sends. It is a pure function: no clock of its own, no I/O, no device. The same path
//! serves the live feed and `surface.feedback.test`.
//!
//! - A transport assignment (`playback.toggle`, `playback.play`) lights its LED while playing,
//!   `playback.stop` while stopped.
//! - A value assignment (`mixer.stripVolume`, `mixer.stripPan`) moves its fader or ring to the
//!   strip's position.
//! - The time code is shown only while the clock is fresh; a clock older than
//!   [`CLOCK_STALE_MS`] stops it (spec §10).
//! - A target without a state source (a strip the GUI never reported) is *unsupported*: it is
//!   counted and listed for the audit, never an error.
//!
//! Only changes are produced after the first call; `full` produces everything again (a device
//! that was just plugged in).

use std::collections::{BTreeMap, BTreeSet};

use cfa4_surface_model::{DeviceId, FeedbackPriority, FeedbackTarget, FeedbackValue, MonoNs, SurfaceFeedback};

use crate::control_surfaces::{DeviceSetting, VALUE_COMMANDS};

/// An older clock stops the time code (spec §10).
pub const CLOCK_STALE_MS: u64 = 500;

/// What the engine knows right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub playing: bool,
    /// Playhead, `Tick` units. `None` when the clock is missing or stale.
    pub time: Option<i64>,
    /// Strip name (`A1`, `Mix`…) to position 0..=1.
    pub strips: BTreeMap<String, f64>,
}

/// The device's feedback settings (from its profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub timecode: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { enabled: true, timecode: false }
    }
}

/// The result of one planning step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub feedback: Vec<SurfaceFeedback>,
    /// Targets that have no state source, `command[:strip]`; for the audit.
    pub unsupported: BTreeSet<String>,
}

fn percent(v: f64) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn fb(device: &str, target: FeedbackTarget, value: FeedbackValue, priority: FeedbackPriority, at: MonoNs) -> SurfaceFeedback {
    SurfaceFeedback { device: DeviceId(device.to_string()), target, value, priority, at }
}

/// The feedback `snap` calls for on `dev`. `prev` is what was planned last time (`None` or `full`
/// produces everything).
pub fn plan(dev: &DeviceSetting, cfg: Config, snap: &Snapshot, prev: Option<&Snapshot>, full: bool, at: MonoNs) -> Plan {
    let mut out = Plan::default();
    if !cfg.enabled {
        return out;
    }
    let prev = if full { None } else { prev };
    for b in &dev.bindings {
        match b.command.as_str() {
            "playback.toggle" | "playback.play" | "playback.stop" => {
                let on = if b.command == "playback.stop" { !snap.playing } else { snap.playing };
                if prev.is_none_or(|p| p.playing != snap.playing) {
                    out.feedback.push(fb(
                        &dev.device,
                        FeedbackTarget::Led { control: b.control.clone() },
                        FeedbackValue::Bool(on),
                        FeedbackPriority::Immediate,
                        at,
                    ));
                }
            }
            c if VALUE_COMMANDS.contains(&c) => {
                let strip = b.params.get("strip").and_then(|v| v.as_str()).unwrap_or("");
                let Some(pos) = snap.strips.get(strip) else {
                    out.unsupported.insert(format!("{c}:{strip}"));
                    continue;
                };
                if prev.is_none_or(|p| p.strips.get(strip) != Some(pos)) {
                    let target = if c == "mixer.stripPan" {
                        FeedbackTarget::Ring { control: b.control.clone() }
                    } else {
                        FeedbackTarget::Fader { control: b.control.clone() }
                    };
                    out.feedback.push(fb(&dev.device, target, FeedbackValue::Percent(percent(*pos)), FeedbackPriority::Coalesce, at));
                }
            }
            _ => {}
        }
    }
    if cfg.timecode
        && let Some(t) = snap.time
        && prev.is_none_or(|p| p.time != snap.time)
    {
        out.feedback.push(fb(&dev.device, FeedbackTarget::Timecode, FeedbackValue::Tick(t), FeedbackPriority::Coalesce, at));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_surfaces::Binding;
    use cfa4_surface_model::{ControlId, MidiKind};
    use serde_json::{Value, json};

    fn midi(kind: MidiKind, number: u16) -> ControlId {
        ControlId::Midi { channel: 0, kind, number }
    }

    fn bind(control: ControlId, command: &str, params: Value) -> Binding {
        Binding { control, command: command.into(), params, context: String::new() }
    }

    fn dev() -> DeviceSetting {
        DeviceSetting {
            device: "midi:20:0".into(),
            bindings: vec![
                bind(midi(MidiKind::Note, 94), "playback.toggle", Value::Null),
                bind(midi(MidiKind::Note, 93), "playback.stop", Value::Null),
                bind(midi(MidiKind::Cc, 7), "mixer.stripVolume", json!({"strip": "A1"})),
                bind(midi(MidiKind::Cc, 10), "mixer.stripPan", json!({"strip": "A1"})),
                bind(midi(MidiKind::Cc, 8), "mixer.stripVolume", json!({"strip": "A9"})),
            ],
            ..Default::default()
        }
    }

    fn snap(playing: bool, a1: f64) -> Snapshot {
        Snapshot { playing, time: Some(5), strips: BTreeMap::from([("A1".to_string(), a1)]) }
    }

    #[test]
    fn first_plan_gives_everything_and_marks_a_missing_strip_unsupported() {
        let p = plan(&dev(), Config::default(), &snap(true, 0.5), None, false, MonoNs(1));
        assert_eq!(p.feedback.len(), 4);
        assert!(
            p.feedback
                .iter()
                .any(|f| matches!(&f.target, FeedbackTarget::Led { control } if *control == midi(MidiKind::Note, 94)) && f.value == FeedbackValue::Bool(true))
        );
        assert!(
            p.feedback
                .iter()
                .any(|f| matches!(&f.target, FeedbackTarget::Led { control } if *control == midi(MidiKind::Note, 93)) && f.value == FeedbackValue::Bool(false))
        );
        assert!(p.feedback.iter().any(|f| matches!(f.target, FeedbackTarget::Fader { .. }) && f.value == FeedbackValue::Percent(50)));
        assert!(p.feedback.iter().any(|f| matches!(f.target, FeedbackTarget::Ring { .. })));
        assert_eq!(p.unsupported.iter().collect::<Vec<_>>(), ["mixer.stripVolume:A9"]);
    }

    #[test]
    fn only_changes_follow_and_full_repeats_all() {
        let a = snap(true, 0.5);
        let same = plan(&dev(), Config::default(), &a, Some(&a), false, MonoNs(2));
        assert!(same.feedback.is_empty());
        let moved = plan(&dev(), Config::default(), &snap(true, 0.75), Some(&a), false, MonoNs(3));
        assert_eq!(moved.feedback.len(), 2, "fader and ring of A1");
        assert!(moved.feedback.iter().all(|f| f.priority == FeedbackPriority::Coalesce));
        let stopped = plan(&dev(), Config::default(), &snap(false, 0.5), Some(&a), false, MonoNs(4));
        assert_eq!(stopped.feedback.len(), 2, "both transport LEDs");
        assert!(stopped.feedback.iter().all(|f| f.priority == FeedbackPriority::Immediate));
        assert_eq!(plan(&dev(), Config::default(), &a, Some(&a), true, MonoNs(5)).feedback.len(), 4);
    }

    #[test]
    fn timecode_needs_the_option_and_a_fresh_clock() {
        let cfg = Config { enabled: true, timecode: true };
        let on = plan(&DeviceSetting::default(), cfg, &snap(false, 0.0), None, false, MonoNs(1));
        assert_eq!(on.feedback.len(), 1);
        assert_eq!(on.feedback[0].target, FeedbackTarget::Timecode);
        let stale = Snapshot { time: None, ..snap(false, 0.0) };
        assert!(plan(&DeviceSetting::default(), cfg, &stale, None, false, MonoNs(2)).feedback.is_empty());
        assert!(plan(&DeviceSetting::default(), Config::default(), &snap(false, 0.0), None, false, MonoNs(3)).feedback.is_empty());
    }

    #[test]
    fn disabled_feedback_and_odd_values_are_quiet() {
        assert_eq!(plan(&dev(), Config { enabled: false, timecode: true }, &snap(true, 0.5), None, false, MonoNs(1)), Plan::default());
        assert_eq!(percent(f64::NAN), 0);
        assert_eq!(percent(7.0), 100);
        assert_eq!(percent(-1.0), 0);
    }
}
