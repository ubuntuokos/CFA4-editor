//! MIDI feedback toward a controller: the encoder, the rate gate and the echo filter
//! (CFA4-CONTROL-SURFACE-001 F1b-B, ADR 0012 decision 2, spec 9.7).
//!
//! Everything here is a plain function or a plain value with no I/O and no clock: the caller passes
//! the time. The L5 crate (`cfa4-surface`) owns the ALSA port and the thread.
//!
//! - [`encode`] turns one feedback value for one control into MIDI messages. A target or value a
//!   MIDI device cannot show gives no message, never an error.
//! - [`FeedbackGate`] keeps what was last shown, limits how often a target is sent
//!   (`minIntervalMs`, last value wins), holds a motor fader's value while it is touched and lists
//!   everything again after the device was plugged back in ([`FeedbackGate::resend_all`]).
//! - [`EchoFilter`] recognises the message a device sends back as a result of ours
//!   (`echoSuppressMs`), so a motor fader does not fight the engine.

use std::collections::HashMap;

use crate::{ControlId, FeedbackPriority, FeedbackTarget, FeedbackValue, MidiKind, MonoNs, SurfaceFeedback};

/// One MIDI message (status and data bytes, no framing).
pub type Msg = Vec<u8>;

const MAX_7: u16 = 127;
const MAX_14: u16 = 16383;

/// The 7-bit level of a value, when it has one.
fn level7(v: &FeedbackValue) -> Option<u8> {
    match v {
        FeedbackValue::Bool(b) => Some(if *b { 127 } else { 0 }),
        FeedbackValue::Percent(p) => Some(u8::try_from((u16::from((*p).min(100)) * MAX_7 + 50) / 100).unwrap_or(127)),
        FeedbackValue::U14(u) => Some(u8::try_from((*u).min(MAX_14) >> 7).unwrap_or(127)),
        _ => None,
    }
}

/// The 14-bit level of a value, when it has one.
fn level14(v: &FeedbackValue) -> Option<u16> {
    match v {
        FeedbackValue::Bool(b) => Some(if *b { MAX_14 } else { 0 }),
        FeedbackValue::Percent(p) => Some(u16::try_from((u32::from((*p).min(100)) * u32::from(MAX_14) + 50) / 100).unwrap_or(MAX_14)),
        FeedbackValue::U14(u) => Some((*u).min(MAX_14)),
        _ => None,
    }
}

fn midi_control(target: &FeedbackTarget) -> Option<&ControlId> {
    match target {
        FeedbackTarget::Led { control } | FeedbackTarget::Fader { control } | FeedbackTarget::Ring { control } => Some(control),
        _ => None,
    }
}

/// The MIDI messages that show `value` on `target`.
///
/// - `Note`: Note On with the level as velocity (velocity 0 is off).
/// - `Cc`: a controller with the level as value.
/// - `Cc14`: MSB on `number` (0–31), LSB on `number + 32`; a lower resolution value is scaled up.
/// - `PitchBend`: the 14-bit position on the channel (Mackie-style motor faders).
/// - `Rpn`/`Nrpn`, other controls (HID, OSC, gestures), displays, meters, tally and images: no message.
pub fn encode(target: &FeedbackTarget, value: &FeedbackValue) -> Vec<Msg> {
    let Some(ControlId::Midi { channel, kind, number }) = midi_control(target) else { return Vec::new() };
    let ch = channel & 0x0f;
    let number = *number;
    match kind {
        MidiKind::Note | MidiKind::Cc => {
            let (Ok(n), Some(v)) = (u8::try_from(number), level7(value)) else { return Vec::new() };
            if n > 127 {
                return Vec::new();
            }
            let status = if *kind == MidiKind::Note { 0x90 } else { 0xb0 };
            vec![vec![status | ch, n, v]]
        }
        MidiKind::Cc14 => {
            let (Ok(n), Some(v)) = (u8::try_from(number), level14(value)) else { return Vec::new() };
            if n > 31 {
                return Vec::new();
            }
            vec![vec![0xb0 | ch, n, u8::try_from(v >> 7).unwrap_or(127)], vec![0xb0 | ch, n + 32, u8::try_from(v & 0x7f).unwrap_or(0)]]
        }
        MidiKind::PitchBend => {
            let Some(v) = level14(value) else { return Vec::new() };
            vec![vec![0xe0 | ch, u8::try_from(v & 0x7f).unwrap_or(0), u8::try_from(v >> 7).unwrap_or(127)]]
        }
        MidiKind::Rpn | MidiKind::Nrpn => Vec::new(),
    }
}

/// The key a message is tracked under: the status byte and, for everything but pitch bend, the first data byte.
fn echo_key(msg: &[u8]) -> Option<(u8, u8)> {
    let status = *msg.first()?;
    if !(0x80..0xf0).contains(&status) {
        return None; // system messages are never echoed back
    }
    if status & 0xf0 == 0xe0 { Some((status, 0)) } else { Some((status, *msg.get(1)?)) }
}

/// Recognises a device's reply to what was just sent to it.
#[derive(Clone, Debug)]
pub struct EchoFilter {
    window_ns: u64,
    sent: HashMap<(u8, u8), (Msg, u64)>,
}

impl EchoFilter {
    /// `echo_suppress_ms` is the profile's `feedback.echoSuppressMs` (0 turns the filter off).
    pub fn new(echo_suppress_ms: u32) -> Self {
        Self { window_ns: u64::from(echo_suppress_ms) * 1_000_000, sent: HashMap::new() }
    }

    /// Remembers a message that was sent to the device.
    pub fn note_sent(&mut self, msg: &[u8], now: MonoNs) {
        if self.window_ns == 0 {
            return;
        }
        if let Some(key) = echo_key(msg) {
            self.sent.insert(key, (msg.to_vec(), now.0));
        }
        if self.sent.len() > 4096 {
            let cutoff = now.0.saturating_sub(self.window_ns);
            self.sent.retain(|_, (_, at)| *at >= cutoff);
        }
    }

    /// `true` when `msg` is the same message as one sent within the window: the device repeating
    /// our own value. A different value, or the same one later, is the user's hand.
    pub fn is_echo(&self, msg: &[u8], now: MonoNs) -> bool {
        let Some(key) = echo_key(msg) else { return false };
        match self.sent.get(&key) {
            Some((sent, at)) => sent.as_slice() == msg && now.0.saturating_sub(*at) <= self.window_ns,
            None => false,
        }
    }
}

/// What the gate decided for an offered feedback.
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub target: FeedbackTarget,
    pub value: FeedbackValue,
}

/// Rate limit, last-value memory and touch hold for one device's feedback.
#[derive(Clone, Debug)]
pub struct FeedbackGate {
    min_interval_ns: u64,
    enabled: bool,
    /// The last value offered for each target: what the device should be showing.
    known: HashMap<FeedbackTarget, FeedbackValue>,
    last_sent_ns: HashMap<FeedbackTarget, u64>,
    pending: HashMap<FeedbackTarget, FeedbackValue>,
    touched: Vec<ControlId>,
}

impl FeedbackGate {
    /// `min_interval_ms` and `enabled` are the profile's `feedback` settings.
    pub fn new(min_interval_ms: u32, enabled: bool) -> Self {
        Self {
            min_interval_ns: u64::from(min_interval_ms) * 1_000_000,
            enabled,
            known: HashMap::new(),
            last_sent_ns: HashMap::new(),
            pending: HashMap::new(),
            touched: Vec::new(),
        }
    }

    fn held(&self, target: &FeedbackTarget) -> bool {
        matches!(target, FeedbackTarget::Fader { control } if self.touched.contains(control))
    }

    /// Offers a feedback. `Some` means send it now; `None` means it is kept (rate limit, touched
    /// fader, feedback off) and [`due`](Self::due) or [`set_touched`](Self::set_touched) gives it later.
    pub fn offer(&mut self, fb: &SurfaceFeedback, now: MonoNs) -> Option<Out> {
        self.known.insert(fb.target.clone(), fb.value.clone());
        if !self.enabled || self.held(&fb.target) {
            return None;
        }
        let last = self.last_sent_ns.get(&fb.target).copied();
        let waited = last.is_none_or(|l| now.0.saturating_sub(l) >= self.min_interval_ns);
        if fb.priority == FeedbackPriority::Immediate || waited {
            self.pending.remove(&fb.target);
            self.last_sent_ns.insert(fb.target.clone(), now.0);
            return Some(Out { target: fb.target.clone(), value: fb.value.clone() });
        }
        self.pending.insert(fb.target.clone(), fb.value.clone());
        None
    }

    /// The held values whose interval has passed (the newest value of each target).
    pub fn due(&mut self, now: MonoNs) -> Vec<Out> {
        if !self.enabled {
            return Vec::new();
        }
        let min = self.min_interval_ns;
        let ready: Vec<FeedbackTarget> =
            self.pending.keys().filter(|t| !self.held(t) && self.last_sent_ns.get(*t).is_none_or(|l| now.0.saturating_sub(*l) >= min)).cloned().collect();
        let mut out = Vec::new();
        for t in ready {
            if let Some(value) = self.pending.remove(&t) {
                self.last_sent_ns.insert(t.clone(), now.0);
                out.push(Out { target: t, value });
            }
        }
        out
    }

    /// The nanoseconds until the next held value is due, so the sender thread can sleep exactly that long.
    pub fn next_due_in(&self, now: MonoNs) -> Option<u64> {
        if !self.enabled {
            return None;
        }
        self.pending
            .keys()
            .filter(|t| !self.held(t))
            .map(|t| self.last_sent_ns.get(t).map_or(0, |l| (l.saturating_add(self.min_interval_ns)).saturating_sub(now.0)))
            .min()
    }

    /// A fader is touched (`true`): nothing is sent to it. Released (`false`): its newest value is
    /// returned so the motor goes there.
    pub fn set_touched(&mut self, control: &ControlId, touched: bool, now: MonoNs) -> Option<Out> {
        if touched {
            if !self.touched.contains(control) {
                self.touched.push(control.clone());
            }
            return None;
        }
        self.touched.retain(|c| c != control);
        let target = FeedbackTarget::Fader { control: control.clone() };
        if !self.enabled {
            return None;
        }
        let value = self.known.get(&target)?.clone();
        self.pending.remove(&target);
        self.last_sent_ns.insert(target.clone(), now.0);
        Some(Out { target, value })
    }

    /// Everything the device should be showing, for after it was plugged back in. Touched faders are skipped.
    pub fn resend_all(&mut self, now: MonoNs) -> Vec<Out> {
        if !self.enabled {
            return Vec::new();
        }
        self.pending.clear();
        let mut out = Vec::new();
        for (t, v) in &self.known {
            if self.held(t) {
                continue;
            }
            self.last_sent_ns.insert(t.clone(), now.0);
            out.push(Out { target: t.clone(), value: v.clone() });
        }
        out
    }

    /// The device went away: held values are dropped, what it should show is kept for [`resend_all`](Self::resend_all).
    pub fn device_offline(&mut self) {
        self.pending.clear();
        self.touched.clear();
        self.last_sent_ns.clear();
    }

    /// How many targets the gate remembers.
    pub fn known_len(&self) -> usize {
        self.known.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DeviceId;

    fn mid(channel: u8, kind: MidiKind, number: u16) -> ControlId {
        ControlId::Midi { channel, kind, number }
    }
    fn led(c: ControlId) -> FeedbackTarget {
        FeedbackTarget::Led { control: c }
    }
    fn fader(c: ControlId) -> FeedbackTarget {
        FeedbackTarget::Fader { control: c }
    }
    fn fb(target: FeedbackTarget, value: FeedbackValue, priority: FeedbackPriority) -> SurfaceFeedback {
        SurfaceFeedback { device: DeviceId("midi:t:0".into()), target, value, priority, at: MonoNs(0) }
    }
    const MS: u64 = 1_000_000;

    #[test]
    fn a_led_on_a_note_is_note_on_with_velocity() {
        let t = led(mid(0, MidiKind::Note, 36));
        assert_eq!(encode(&t, &FeedbackValue::Bool(true)), vec![vec![0x90, 36, 127]]);
        assert_eq!(encode(&t, &FeedbackValue::Bool(false)), vec![vec![0x90, 36, 0]]);
        assert_eq!(encode(&led(mid(9, MidiKind::Note, 0)), &FeedbackValue::Percent(50)), vec![vec![0x99, 0, 64]]);
    }

    #[test]
    fn a_ring_on_a_cc_scales_every_value_type_to_7_bits() {
        let t = FeedbackTarget::Ring { control: mid(2, MidiKind::Cc, 16) };
        assert_eq!(encode(&t, &FeedbackValue::Percent(0)), vec![vec![0xb2, 16, 0]]);
        assert_eq!(encode(&t, &FeedbackValue::Percent(100)), vec![vec![0xb2, 16, 127]]);
        assert_eq!(encode(&t, &FeedbackValue::Percent(250)), vec![vec![0xb2, 16, 127]], "over 100 is 100");
        assert_eq!(encode(&t, &FeedbackValue::U14(16383)), vec![vec![0xb2, 16, 127]]);
        assert_eq!(encode(&t, &FeedbackValue::U14(u16::MAX)), vec![vec![0xb2, 16, 127]], "over 14 bits is clamped");
        assert_eq!(encode(&t, &FeedbackValue::U14(8192)), vec![vec![0xb2, 16, 64]]);
    }

    #[test]
    fn a_14_bit_controller_sends_msb_then_lsb() {
        let t = fader(mid(0, MidiKind::Cc14, 7));
        assert_eq!(encode(&t, &FeedbackValue::U14(0x1234)), vec![vec![0xb0, 7, 0x24], vec![0xb0, 39, 0x34]]);
        assert_eq!(encode(&t, &FeedbackValue::U14(16383)), vec![vec![0xb0, 7, 127], vec![0xb0, 39, 127]]);
        assert_eq!(encode(&t, &FeedbackValue::Percent(100)), vec![vec![0xb0, 7, 127], vec![0xb0, 39, 127]]);
        assert!(encode(&fader(mid(0, MidiKind::Cc14, 32)), &FeedbackValue::U14(1)).is_empty(), "the MSB controller is 0-31");
    }

    #[test]
    fn a_motor_fader_is_pitch_bend_on_its_channel() {
        let t = fader(mid(3, MidiKind::PitchBend, 0));
        assert_eq!(encode(&t, &FeedbackValue::U14(0)), vec![vec![0xe3, 0, 0]]);
        assert_eq!(encode(&t, &FeedbackValue::U14(8192)), vec![vec![0xe3, 0, 64]]);
        assert_eq!(encode(&t, &FeedbackValue::U14(16383)), vec![vec![0xe3, 127, 127]]);
        assert_eq!(encode(&t, &FeedbackValue::U14(0x1234)), vec![vec![0xe3, 0x34, 0x24]]);
    }

    #[test]
    fn what_a_midi_device_cannot_show_gives_no_message() {
        let c = mid(0, MidiKind::Cc, 1);
        assert!(encode(&FeedbackTarget::Timecode, &FeedbackValue::Tick(1)).is_empty());
        assert!(encode(&FeedbackTarget::Tally { index: 0 }, &FeedbackValue::Bool(true)).is_empty());
        assert!(encode(&led(c.clone()), &FeedbackValue::Text("x".into())).is_empty());
        assert!(encode(&led(c), &FeedbackValue::Level(-6.0)).is_empty());
        assert!(encode(&led(ControlId::hid_named("button1")), &FeedbackValue::Bool(true)).is_empty());
        assert!(encode(&led(mid(0, MidiKind::Nrpn, 5)), &FeedbackValue::Bool(true)).is_empty());
        assert!(encode(&led(mid(0, MidiKind::Cc, 128)), &FeedbackValue::Bool(true)).is_empty(), "number out of 7 bits");
        assert!(encode(&led(mid(0, MidiKind::Note, 300)), &FeedbackValue::Bool(true)).is_empty());
    }

    #[test]
    fn an_out_of_range_channel_is_masked_not_a_bad_status_byte() {
        assert_eq!(encode(&led(mid(0x1f, MidiKind::Cc, 1)), &FeedbackValue::Bool(true)), vec![vec![0xbf, 1, 127]]);
    }

    #[test]
    fn the_echo_of_our_own_value_is_absorbed_inside_the_window_only() {
        let mut e = EchoFilter::new(50);
        e.note_sent(&[0xe0, 0x10, 0x20], MonoNs(0));
        assert!(e.is_echo(&[0xe0, 0x10, 0x20], MonoNs(10 * MS)));
        assert!(!e.is_echo(&[0xe0, 0x11, 0x20], MonoNs(10 * MS)), "another position is the hand");
        assert!(!e.is_echo(&[0xe0, 0x10, 0x20], MonoNs(51 * MS)), "after the window it is the hand");
        e.note_sent(&[0xb0, 7, 100], MonoNs(0));
        assert!(e.is_echo(&[0xb0, 7, 100], MonoNs(MS)));
        assert!(!e.is_echo(&[0xb0, 7, 99], MonoNs(MS)));
        assert!(!e.is_echo(&[0xb0, 8, 100], MonoNs(MS)), "another controller");
        assert!(!e.is_echo(&[0xf8], MonoNs(MS)) && !e.is_echo(&[], MonoNs(MS)) && !e.is_echo(&[0xb0], MonoNs(MS)));
    }

    #[test]
    fn echo_filter_off_and_bounded() {
        let mut off = EchoFilter::new(0);
        off.note_sent(&[0xb0, 7, 1], MonoNs(0));
        assert!(!off.is_echo(&[0xb0, 7, 1], MonoNs(0)));
        let mut e = EchoFilter::new(10);
        for n in 0..9000u32 {
            e.note_sent(&[0x90 | u8::try_from(n % 16).unwrap_or(0), u8::try_from(n % 128).unwrap_or(0), 1], MonoNs(u64::from(n) * 100 * MS));
        }
        assert!(e.sent.len() <= 4097, "the table is bounded");
    }

    #[test]
    fn the_gate_limits_the_rate_and_keeps_the_newest_value() {
        let mut g = FeedbackGate::new(10, true);
        let t = led(mid(0, MidiKind::Cc, 1));
        let c = |v| fb(t.clone(), FeedbackValue::Percent(v), FeedbackPriority::Coalesce);
        assert!(g.offer(&c(1), MonoNs(0)).is_some(), "the first goes at once");
        assert!(g.offer(&c(2), MonoNs(3 * MS)).is_none());
        assert!(g.offer(&c(3), MonoNs(4 * MS)).is_none(), "last value wins");
        assert_eq!(g.next_due_in(MonoNs(4 * MS)), Some(6 * MS));
        assert!(g.due(MonoNs(9 * MS)).is_empty());
        let out = g.due(MonoNs(10 * MS));
        assert_eq!(out, vec![Out { target: t.clone(), value: FeedbackValue::Percent(3) }]);
        assert!(g.due(MonoNs(100 * MS)).is_empty(), "nothing is sent twice");
        assert_eq!(g.next_due_in(MonoNs(100 * MS)), None);
    }

    #[test]
    fn immediate_feedback_is_never_held() {
        let mut g = FeedbackGate::new(1000, true);
        let t = led(mid(0, MidiKind::Note, 1));
        for i in 0..3 {
            let f = fb(t.clone(), FeedbackValue::Bool(i % 2 == 0), FeedbackPriority::Immediate);
            assert!(g.offer(&f, MonoNs(i * MS)).is_some());
        }
    }

    #[test]
    fn a_touched_fader_gets_nothing_and_goes_to_the_newest_value_on_release() {
        let mut g = FeedbackGate::new(0, true);
        let c = mid(0, MidiKind::PitchBend, 0);
        let t = fader(c.clone());
        let f = |v| fb(t.clone(), FeedbackValue::U14(v), FeedbackPriority::Immediate);
        assert!(g.offer(&f(100), MonoNs(0)).is_some());
        assert_eq!(g.set_touched(&c, true, MonoNs(MS)), None);
        assert!(g.offer(&f(200), MonoNs(2 * MS)).is_none(), "no motor while the hand is on it");
        assert!(g.offer(&f(300), MonoNs(3 * MS)).is_none());
        assert!(g.resend_all(MonoNs(4 * MS)).is_empty(), "a resend skips it too");
        assert_eq!(g.set_touched(&c, false, MonoNs(5 * MS)), Some(Out { target: t.clone(), value: FeedbackValue::U14(300) }));
        assert_eq!(g.set_touched(&c, false, MonoNs(6 * MS)), Some(Out { target: t, value: FeedbackValue::U14(300) }), "idempotent");
    }

    #[test]
    fn plugging_the_device_back_in_shows_everything_again() {
        let mut g = FeedbackGate::new(10, true);
        let a = led(mid(0, MidiKind::Note, 1));
        let b = FeedbackTarget::Ring { control: mid(0, MidiKind::Cc, 2) };
        g.offer(&fb(a.clone(), FeedbackValue::Bool(true), FeedbackPriority::Immediate), MonoNs(0));
        g.offer(&fb(b.clone(), FeedbackValue::Percent(40), FeedbackPriority::Coalesce), MonoNs(0));
        g.offer(&fb(b.clone(), FeedbackValue::Percent(80), FeedbackPriority::Coalesce), MonoNs(MS));
        g.device_offline();
        assert_eq!(g.known_len(), 2, "what it should show is kept");
        let mut out = g.resend_all(MonoNs(MS));
        out.sort_by_key(|o| format!("{:?}", o.target));
        assert_eq!(out.len(), 2);
        assert!(out.contains(&Out { target: a, value: FeedbackValue::Bool(true) }));
        assert!(out.contains(&Out { target: b, value: FeedbackValue::Percent(80) }), "the newest value, not the held one");
        assert!(g.due(MonoNs(1000 * MS)).is_empty());
    }

    #[test]
    fn feedback_off_sends_nothing_but_still_remembers() {
        let mut g = FeedbackGate::new(0, false);
        let t = led(mid(0, MidiKind::Cc, 1));
        assert!(g.offer(&fb(t, FeedbackValue::Bool(true), FeedbackPriority::Immediate), MonoNs(0)).is_none());
        assert_eq!(g.known_len(), 1);
        assert!(g.resend_all(MonoNs(0)).is_empty() && g.due(MonoNs(0)).is_empty() && g.next_due_in(MonoNs(0)).is_none());
    }
}
