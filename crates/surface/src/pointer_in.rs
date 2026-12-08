//! The generic evdev mouse decoder (CFA4-CONTROL-SURFACE-GESTURE-001, MG7 E1).
//!
//! The plan is `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` (3.4, 9.5,
//! decisions 6/3 and 6/21); the frame is ADR 0012 (L5 only, `std::fs::File` and `rustix`, no
//! `unsafe`, no ioctl of our own).
//!
//! [`PointerDecoder`] turns the `struct input_event` records of a `/dev/input/eventN` mouse node
//! into button presses and releases:
//!
//! - **Only `EV_KEY`** is read, every code `0..=KEY_MAX` (0x2ff), so an 8+ button or gamer mouse
//!   and a mouse's keyboard interface give every code the kernel sends; there is no fixed button
//!   count (AC-08, C path). A code above `KEY_MAX` cannot come from the kernel and is dropped.
//!   Position, motion and wheel come from Qt (D6), so `EV_REL`, `EV_ABS` and `EV_MSC` are ignored.
//! - **`SYN_REPORT` frames the records**: the key changes of a frame are given out when its
//!   `SYN_REPORT` arrives. After a `SYN_DROPPED` (the kernel's client buffer overflowed) the frame
//!   is thrown away, every held button is released, and records are ignored up to and including
//!   the next `SYN_REPORT`: the key state cannot be read back without an ioctl, so a stuck button
//!   is avoided by releasing (as an unplug does, F0 spec §9.6). Owner decision, 2026-12-05 (t145u;
//!   plan 3.4, `[DÖNTÉS, t145u]`).
//! - **Autorepeat** (`value == 2`) is dropped, as the Contour [`crate::hid_in::EvdevDecoder`]
//!   does. A value other than 0, 1 or 2 is dropped too. A press of a button that is already down
//!   (or a release of one that is up) gives nothing.
//! - **A record cut at the end** of a read waits for the next call. At most one partial record is
//!   kept, and a frame holds at most [`MAX_FRAME`] changes (a longer one is treated like
//!   `SYN_DROPPED`), so hostile input cannot grow memory.
//! - **The time** of an input is absolute `CLOCK_MONOTONIC` in nanoseconds, the clock Qt's side
//!   uses (`time.monotonic_ns()`). The record's own time is `CLOCK_REALTIME` (the kernel default;
//!   switching it would take `EVIOCSCLOCKID`). [`event_time`] projects it onto the monotonic clock
//!   with the two clocks read right after the read ([`ReadClocks`]): `lag = R − T`, valid when
//!   `0 ≤ lag ≤ 1 s`, then `at = M − lag`; otherwise `at = M` and the lag is unknown (plan 9.5).
//!
//! `raw` stays empty (D9): the decoder keeps no bytes of a record beyond the partial one.
//! The reading thread, discovery and the engine path are later steps (E2–E4).

use crate::hid_in::INPUT_EVENT_SIZE;
use cfa4_surface_model::{ControlId, MonoNs, SurfaceInput};
use rustix::time::{ClockId, Timespec, clock_gettime};

/// `EV_SYN`, `EV_KEY`, `SYN_REPORT`, `SYN_DROPPED` (Linux `input-event-codes.h`).
const EV_SYN: u16 = 0;
/// The event type of a key or button record.
pub const EV_KEY: u16 = 1;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;

/// The highest key code the kernel sends (`KEY_MAX`, 0x2ff).
pub const KEY_MAX: u16 = cfa4_surface_model::gesture::KEY_MAX;

/// Number of key codes, `0..=KEY_MAX`.
const KEY_COUNT: usize = KEY_MAX as usize + 1;

/// Most key changes one frame may carry; one per key code.
pub const MAX_FRAME: usize = KEY_COUNT;

/// The longest kernel-to-read lag that still counts as valid (plan 9.5; a design value).
pub const MAX_READ_LAG_NS: u64 = 1_000_000_000;

const NS_PER_S: i128 = 1_000_000_000;

/// The two clocks read right after a `read()` returned: monotonic first, then realtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadClocks {
    /// `CLOCK_MONOTONIC` in nanoseconds.
    pub monotonic_ns: u64,
    /// `CLOCK_REALTIME` in nanoseconds since the epoch.
    pub realtime_ns: i128,
}

impl ReadClocks {
    /// Reads `CLOCK_MONOTONIC`, then `CLOCK_REALTIME` (`rustix::time`).
    pub fn now() -> Self {
        let m = clock_gettime(ClockId::Monotonic);
        let r = clock_gettime(ClockId::Realtime);
        Self { monotonic_ns: timespec_ns(&m).and_then(|n| u64::try_from(n).ok()).unwrap_or(0), realtime_ns: timespec_ns(&r).unwrap_or(0) }
    }
}

fn timespec_ns(t: &Timespec) -> Option<i128> {
    let nsec = i128::from(t.tv_nsec);
    if !(0..NS_PER_S).contains(&nsec) {
        return None;
    }
    i128::from(t.tv_sec).checked_mul(NS_PER_S)?.checked_add(nsec)
}

/// The monotonic time of an event whose record says `record_ns` (`CLOCK_REALTIME`, `None` when
/// the record's time is not valid), and the kernel-to-read lag when it is valid (plan 9.5).
pub fn event_time(record_ns: Option<i128>, clocks: ReadClocks) -> (MonoNs, Option<u64>) {
    let fallback = (MonoNs(clocks.monotonic_ns), None);
    let Some(t) = record_ns else { return fallback };
    let Some(lag) = clocks.realtime_ns.checked_sub(t) else { return fallback };
    let Ok(lag) = u64::try_from(lag) else { return fallback };
    if lag > MAX_READ_LAG_NS {
        return fallback;
    }
    match clocks.monotonic_ns.checked_sub(lag) {
        Some(at) => (MonoNs(at), Some(lag)),
        None => fallback,
    }
}

/// One decoded button change.
#[derive(Clone, Debug, PartialEq)]
pub struct PointerEvent {
    /// `SurfaceInput::Button` with `ControlId::Evdev { ev_type: EV_KEY, code }`.
    pub input: SurfaceInput,
    /// Absolute `CLOCK_MONOTONIC` time of the event.
    pub at: MonoNs,
    /// The kernel-to-read lag in nanoseconds, when the estimate is valid (plan 9.5, S2).
    pub read_lag_ns: Option<u64>,
}

/// What the decoder dropped, for the Button Test and the validation report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodeStats {
    /// Whole records read.
    pub records: u64,
    /// `EV_KEY` records with `value == 2`.
    pub autorepeat: u64,
    /// `EV_KEY` records with a code above `KEY_MAX`.
    pub out_of_range: u64,
    /// `EV_KEY` records with a value other than 0, 1 or 2.
    pub bad_value: u64,
    /// Frames thrown away (`SYN_DROPPED` or a frame longer than [`MAX_FRAME`]).
    pub dropped_frames: u64,
    /// Events whose kernel-to-read lag was not valid, so they carry the read time.
    pub invalid_lag: u64,
}

/// Decodes one evdev mouse node's records. See the module documentation.
#[derive(Clone, Debug)]
pub struct PointerDecoder {
    pending: Vec<u8>,
    held: Vec<bool>,
    frame: Vec<(u16, bool, Option<i128>)>,
    resync: bool,
    stats: DecodeStats,
}

impl Default for PointerDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerDecoder {
    /// A decoder with no button held.
    pub fn new() -> Self {
        Self { pending: Vec::with_capacity(INPUT_EVENT_SIZE), held: vec![false; KEY_COUNT], frame: Vec::new(), resync: false, stats: DecodeStats::default() }
    }

    /// The inputs the records in `bytes` complete; `clocks` were read right after the read that
    /// gave `bytes`. A record cut at the end waits for the next call.
    pub fn decode(&mut self, bytes: &[u8], clocks: ReadClocks) -> Vec<PointerEvent> {
        let mut out = Vec::new();
        let mut rest = bytes;
        if !self.pending.is_empty() {
            let need = INPUT_EVENT_SIZE.saturating_sub(self.pending.len());
            let take = need.min(rest.len());
            let (head, tail) = rest.split_at(take);
            self.pending.extend_from_slice(head);
            rest = tail;
            if self.pending.len() < INPUT_EVENT_SIZE {
                return out;
            }
            let record = std::mem::take(&mut self.pending);
            self.record(&record, clocks, &mut out);
        }
        let mut chunks = rest.chunks_exact(INPUT_EVENT_SIZE);
        for record in &mut chunks {
            self.record(record, clocks, &mut out);
        }
        self.pending.extend_from_slice(chunks.remainder());
        out
    }

    /// Releases every held button (unplug, stop, or a lost frame) at the read time of `clocks`.
    pub fn release_all(&mut self, clocks: ReadClocks) -> Vec<PointerEvent> {
        let mut out = Vec::new();
        self.release_held(clocks, &mut out);
        out
    }

    /// The buttons that are down.
    pub fn held(&self) -> Vec<ControlId> {
        self.held.iter().enumerate().filter(|(_, down)| **down).filter_map(|(code, _)| u16::try_from(code).ok()).map(control).collect()
    }

    /// The bytes of a record cut at the end of the last read (always fewer than one record).
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// What was dropped so far.
    pub fn stats(&self) -> DecodeStats {
        self.stats
    }

    fn record(&mut self, r: &[u8], clocks: ReadClocks, out: &mut Vec<PointerEvent>) {
        let Some(rec) = Record::parse(r) else { return };
        self.stats.records = self.stats.records.saturating_add(1);
        match rec.kind {
            EV_SYN if rec.code == SYN_REPORT => {
                if self.resync {
                    self.resync = false;
                } else {
                    self.flush(clocks, out);
                }
            }
            EV_SYN if rec.code == SYN_DROPPED => self.drop_frame(clocks, out),
            EV_KEY if self.resync => {}
            EV_KEY => {
                if rec.code > KEY_MAX {
                    self.stats.out_of_range = self.stats.out_of_range.saturating_add(1);
                    return;
                }
                let down = match rec.value {
                    0 => false,
                    1 => true,
                    2 => {
                        self.stats.autorepeat = self.stats.autorepeat.saturating_add(1);
                        return;
                    }
                    _ => {
                        self.stats.bad_value = self.stats.bad_value.saturating_add(1);
                        return;
                    }
                };
                if self.frame.len() >= MAX_FRAME {
                    self.drop_frame(clocks, out);
                    return;
                }
                self.frame.push((rec.code, down, rec.time_ns));
            }
            _ => {}
        }
    }

    fn flush(&mut self, clocks: ReadClocks, out: &mut Vec<PointerEvent>) {
        for (code, down, time_ns) in std::mem::take(&mut self.frame) {
            let Some(state) = self.held.get_mut(usize::from(code)) else { continue };
            if *state == down {
                continue;
            }
            *state = down;
            let (at, read_lag_ns) = event_time(time_ns, clocks);
            if read_lag_ns.is_none() {
                self.stats.invalid_lag = self.stats.invalid_lag.saturating_add(1);
            }
            out.push(PointerEvent { input: SurfaceInput::Button { control: control(code), pressed: down }, at, read_lag_ns });
        }
    }

    fn drop_frame(&mut self, clocks: ReadClocks, out: &mut Vec<PointerEvent>) {
        self.frame.clear();
        self.resync = true;
        self.stats.dropped_frames = self.stats.dropped_frames.saturating_add(1);
        self.release_held(clocks, out);
    }

    fn release_held(&mut self, clocks: ReadClocks, out: &mut Vec<PointerEvent>) {
        for (code, state) in self.held.iter_mut().enumerate() {
            if !*state {
                continue;
            }
            *state = false;
            let Ok(code) = u16::try_from(code) else { continue };
            out.push(PointerEvent {
                input: SurfaceInput::Button { control: control(code), pressed: false },
                at: MonoNs(clocks.monotonic_ns),
                read_lag_ns: None,
            });
        }
    }
}

fn control(code: u16) -> ControlId {
    ControlId::Evdev { ev_type: EV_KEY, code }
}

/// One `struct input_event`: a `timeval` of two `long`s, then `type`, `code` and `value`.
struct Record {
    time_ns: Option<i128>,
    kind: u16,
    code: u16,
    value: i32,
}

impl Record {
    fn parse(r: &[u8]) -> Option<Self> {
        const W: usize = std::mem::size_of::<usize>();
        let t = INPUT_EVENT_SIZE.checked_sub(8)?;
        let kind = u16::from_ne_bytes(r.get(t..t + 2)?.try_into().ok()?);
        let code = u16::from_ne_bytes(r.get(t + 2..t + 4)?.try_into().ok()?);
        let value = i32::from_ne_bytes(r.get(t + 4..t + 8)?.try_into().ok()?);
        let sec = long(r.get(..W)?);
        let usec = long(r.get(W..2 * W)?);
        let time_ns = match (sec, usec) {
            (Some(s), Some(u)) if (0..1_000_000).contains(&u) => s.checked_mul(NS_PER_S).and_then(|n| n.checked_add(u * 1_000)),
            _ => None,
        };
        Some(Self { time_ns, kind, code, value })
    }
}

/// A native-endian C `long` of 8 or 4 bytes.
fn long(b: &[u8]) -> Option<i128> {
    match b.len() {
        8 => Some(i128::from(i64::from_ne_bytes(b.try_into().ok()?))),
        4 => Some(i128::from(i32::from_ne_bytes(b.try_into().ok()?))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = std::mem::size_of::<usize>();
    const BTN_LEFT: u16 = 0x110;
    const BTN_SIDE: u16 = 0x113;
    const BTN_TASK: u16 = 0x117;
    const BTN_TRIGGER_HAPPY1: u16 = 0x2c0;
    const EV_REL: u16 = 2;
    const EV_MSC: u16 = 4;

    /// Realtime 2026-12-05 17:00 UTC, in seconds.
    const NOW_S: i64 = 1_796_490_000;

    fn rec_t(sec: i64, usec: i64, kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut v = Vec::with_capacity(INPUT_EVENT_SIZE);
        if W == 8 {
            v.extend_from_slice(&sec.to_ne_bytes());
            v.extend_from_slice(&usec.to_ne_bytes());
        } else {
            v.extend_from_slice(&(sec as i32).to_ne_bytes());
            v.extend_from_slice(&(usec as i32).to_ne_bytes());
        }
        v.extend_from_slice(&kind.to_ne_bytes());
        v.extend_from_slice(&code.to_ne_bytes());
        v.extend_from_slice(&value.to_ne_bytes());
        assert_eq!(v.len(), INPUT_EVENT_SIZE);
        v
    }

    fn rec(kind: u16, code: u16, value: i32) -> Vec<u8> {
        rec_t(NOW_S, 0, kind, code, value)
    }

    fn key(code: u16, value: i32) -> Vec<u8> {
        rec(EV_KEY, code, value)
    }

    fn syn() -> Vec<u8> {
        rec(EV_SYN, SYN_REPORT, 0)
    }

    /// The read happens 3 ms after the records' realtime stamp; monotonic is 5 s.
    fn clocks() -> ReadClocks {
        ReadClocks { monotonic_ns: 5_000_000_000, realtime_ns: i128::from(NOW_S) * NS_PER_S + 3_000_000 }
    }

    fn frames(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    fn buttons(events: &[PointerEvent]) -> Vec<(u16, bool)> {
        events
            .iter()
            .map(|e| match &e.input {
                SurfaceInput::Button { control: ControlId::Evdev { ev_type, code }, pressed } => {
                    assert_eq!(*ev_type, EV_KEY);
                    (*code, *pressed)
                }
                other => panic!("not an evdev button: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_record_is_24_bytes_on_this_target() {
        assert_eq!(INPUT_EVENT_SIZE, 24, "x86_64-unknown-linux-gnu is the only target (R5.1)");
    }

    #[test]
    fn a_press_and_release_come_out_on_syn_report() {
        let mut d = PointerDecoder::new();
        assert!(d.decode(&key(BTN_LEFT, 1), clocks()).is_empty(), "nothing before SYN_REPORT");
        let out = d.decode(&syn(), clocks());
        assert_eq!(buttons(&out), vec![(BTN_LEFT, true)]);
        assert_eq!(out[0].at, MonoNs(5_000_000_000 - 3_000_000));
        assert_eq!(out[0].read_lag_ns, Some(3_000_000));
        assert_eq!(d.held(), vec![control(BTN_LEFT)]);
        let out = d.decode(&frames(&[key(BTN_LEFT, 0), syn()]), clocks());
        assert_eq!(buttons(&out), vec![(BTN_LEFT, false)]);
        assert!(d.held().is_empty());
    }

    /// Side, extra, task and BTN_TRIGGER_HAPPY codes of an 8+ button mouse, in one frame.
    #[test]
    fn extra_buttons_of_a_gamer_mouse_keep_their_order() {
        let mut d = PointerDecoder::new();
        let out = d.decode(&frames(&[key(BTN_SIDE, 1), key(BTN_TASK, 1), key(BTN_TRIGGER_HAPPY1, 1), syn()]), clocks());
        assert_eq!(buttons(&out), vec![(BTN_SIDE, true), (BTN_TASK, true), (BTN_TRIGGER_HAPPY1, true)]);
    }

    /// AC-08, C path: every EV_KEY code the kernel can send is a button; there is no fixed count.
    #[test]
    fn ac08_every_key_code_up_to_key_max_is_a_button() {
        let mut d = PointerDecoder::new();
        let mut bytes = Vec::new();
        for code in 0..=KEY_MAX {
            bytes.extend(key(code, 1));
            bytes.extend(syn());
        }
        let out = d.decode(&bytes, clocks());
        assert_eq!(out.len(), KEY_COUNT);
        assert_eq!(d.held().len(), KEY_COUNT, "all 768 codes are held at once");
        for (i, (code, down)) in buttons(&out).into_iter().enumerate() {
            assert_eq!(usize::from(code), i);
            assert!(down);
        }
        let mut bytes = Vec::new();
        for code in (0..=KEY_MAX).rev() {
            bytes.extend(key(code, 0));
        }
        bytes.extend(syn());
        let out = d.decode(&bytes, clocks());
        assert_eq!(out.len(), KEY_COUNT, "a whole release frame of 768 changes fits");
        assert!(d.held().is_empty());
    }

    /// AC-12: a code no mouse names (keyboard-interface key, unassigned code) is given out like
    /// any other, without an error; whether it starts a command is the engine's binding, and an
    /// unbound code starts none (`gesture_runtime::ac12_unknown_button_is_stored_and_does_not_dispatch`).
    #[test]
    fn ac12_an_unknown_code_is_a_plain_button_and_not_an_error() {
        let mut d = PointerDecoder::new();
        for code in [0x1ffu16, 0x2c7, 0x2ff, 0x01e /* KEY_A of a keyboard interface */] {
            let out = d.decode(&frames(&[key(code, 1), syn(), key(code, 0), syn()]), clocks());
            assert_eq!(buttons(&out), vec![(code, true), (code, false)], "{code:#x}");
        }
        assert_eq!(d.stats().out_of_range, 0);
    }

    #[test]
    fn codes_above_key_max_and_bad_values_are_dropped() {
        let mut d = PointerDecoder::new();
        let out = d.decode(&frames(&[key(KEY_MAX + 1, 1), key(u16::MAX, 1), key(BTN_LEFT, 7), key(BTN_LEFT, -1), key(BTN_LEFT, i32::MIN), syn()]), clocks());
        assert!(out.is_empty(), "{out:?}");
        let s = d.stats();
        assert_eq!((s.out_of_range, s.bad_value), (2, 3));
    }

    #[test]
    fn autorepeat_is_dropped() {
        let mut d = PointerDecoder::new();
        let out = d.decode(&frames(&[key(BTN_SIDE, 1), syn(), key(BTN_SIDE, 2), syn(), key(BTN_SIDE, 2), syn(), key(BTN_SIDE, 0), syn()]), clocks());
        assert_eq!(buttons(&out), vec![(BTN_SIDE, true), (BTN_SIDE, false)]);
        assert_eq!(d.stats().autorepeat, 2);
    }

    #[test]
    fn a_repeated_state_gives_nothing() {
        let mut d = PointerDecoder::new();
        let out = d.decode(&frames(&[key(BTN_LEFT, 0), syn(), key(BTN_LEFT, 1), syn(), key(BTN_LEFT, 1), syn()]), clocks());
        assert_eq!(buttons(&out), vec![(BTN_LEFT, true)], "a release of an up button and a second press are dropped");
    }

    /// Position, motion and wheel come from Qt (D6): relative, scan-code and other records are ignored.
    #[test]
    fn motion_wheel_and_scan_codes_are_ignored() {
        let mut d = PointerDecoder::new();
        let out = d.decode(&frames(&[rec(EV_REL, 0, 5), rec(EV_REL, 1, -3), rec(EV_REL, 8, 1), rec(EV_MSC, 4, 0x90001), rec(3, 0, 100), syn()]), clocks());
        assert!(out.is_empty());
        assert!(d.held().is_empty());
    }

    /// A record cut at any byte waits for the rest; the result equals the whole read.
    #[test]
    fn a_cut_record_waits_for_the_next_read() {
        let bytes = frames(&[key(BTN_LEFT, 1), rec(EV_REL, 0, 1), key(BTN_SIDE, 1), syn(), key(BTN_LEFT, 0), syn()]);
        let whole = PointerDecoder::new().decode(&bytes, clocks());
        for split in [1usize, 5, 23, 24, 25, 47, 71, 100] {
            let mut d = PointerDecoder::new();
            let mut out = Vec::new();
            for part in bytes.chunks(split) {
                out.extend(d.decode(part, clocks()));
                assert!(d.pending_len() < INPUT_EVENT_SIZE);
            }
            assert_eq!(out, whole, "split {split}");
            assert_eq!(d.pending_len(), 0);
        }
        let mut d = PointerDecoder::new();
        assert!(d.decode(&bytes[..INPUT_EVENT_SIZE * 4 - 1], clocks()).is_empty());
        assert_eq!(d.pending_len(), INPUT_EVENT_SIZE - 1, "the cut SYN_REPORT waits");
        assert!(d.decode(&[], clocks()).is_empty(), "an empty read changes nothing");
        assert_eq!(buttons(&d.decode(&bytes[INPUT_EVENT_SIZE * 4 - 1..INPUT_EVENT_SIZE * 4], clocks())), vec![(BTN_LEFT, true), (BTN_SIDE, true)]);
    }

    /// An oversized read (far more than one `read()` gives) is decoded in one go, with bounded state.
    #[test]
    fn an_oversized_read_is_decoded_with_bounded_state() {
        let mut bytes = Vec::new();
        for i in 0..50_000u32 {
            bytes.extend(key(BTN_LEFT, i32::from(i % 2 == 0)));
            bytes.extend(syn());
        }
        bytes.extend_from_slice(&[0xAB; 7]);
        let mut d = PointerDecoder::new();
        let out = d.decode(&bytes, clocks());
        assert_eq!(out.len(), 50_000);
        assert_eq!(d.pending_len(), 7);
        assert_eq!(d.stats().records, 100_000);
        assert!(d.held().is_empty());
    }

    /// A frame that never ends cannot grow memory: past MAX_FRAME it is dropped like SYN_DROPPED.
    #[test]
    fn a_frame_without_syn_report_is_bounded() {
        let mut d = PointerDecoder::new();
        assert_eq!(buttons(&d.decode(&frames(&[key(BTN_LEFT, 1), syn()]), clocks())), vec![(BTN_LEFT, true)]);
        let mut bytes = Vec::new();
        for i in 0..(MAX_FRAME * 3) {
            bytes.extend(key(BTN_SIDE, i32::from(i % 2 == 0)));
        }
        let out = d.decode(&bytes, clocks());
        assert_eq!(buttons(&out), vec![(BTN_LEFT, false)], "the held button is released, nothing else");
        assert_eq!(out[0].at, MonoNs(clocks().monotonic_ns));
        assert!(d.stats().dropped_frames >= 1);
        assert!(d.decode(&syn(), clocks()).is_empty(), "the SYN_REPORT ends the resync");
        assert_eq!(buttons(&d.decode(&frames(&[key(BTN_TASK, 1), syn()]), clocks())), vec![(BTN_TASK, true)]);
    }

    /// SYN_DROPPED: the frame is thrown away, held buttons are released, records up to and
    /// including the next SYN_REPORT are ignored.
    #[test]
    fn syn_dropped_releases_and_resyncs() {
        let mut d = PointerDecoder::new();
        d.decode(&frames(&[key(BTN_LEFT, 1), key(BTN_SIDE, 1), syn()]), clocks());
        let out = d.decode(&frames(&[key(BTN_TASK, 1), rec(EV_SYN, SYN_DROPPED, 0), key(BTN_TRIGGER_HAPPY1, 1), syn()]), clocks());
        assert_eq!(buttons(&out), vec![(BTN_LEFT, false), (BTN_SIDE, false)]);
        assert!(out.iter().all(|e| e.read_lag_ns.is_none()));
        assert!(d.held().is_empty());
        assert_eq!(buttons(&d.decode(&frames(&[key(BTN_SIDE, 1), syn()]), clocks())), vec![(BTN_SIDE, true)]);
        assert_eq!(buttons(&d.release_all(clocks())), vec![(BTN_SIDE, false)]);
        assert!(d.release_all(clocks()).is_empty());
    }

    /// Hostile input: pseudo-random bytes never panic, never give a code above KEY_MAX, and keep
    /// the decoder's state bounded.
    #[test]
    fn hostile_bytes_never_panic_and_stay_bounded() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut d = PointerDecoder::new();
        for round in 0..200 {
            let len = usize::try_from(next() % 4096).unwrap_or(0);
            let mut bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            // every few rounds, real-looking records with hostile fields
            if round % 3 == 0 {
                bytes.extend(rec_t(next() as i64, next() as i64, EV_KEY, (next() % 0x400) as u16, (next() % 5) as i32 - 1));
                bytes.extend(rec_t(i64::MIN, -1, EV_SYN, SYN_REPORT, 0));
            }
            let clocks = ReadClocks { monotonic_ns: next(), realtime_ns: i128::from(next() as i64) };
            for e in d.decode(&bytes, clocks) {
                let SurfaceInput::Button { control: ControlId::Evdev { ev_type, code }, .. } = e.input else { panic!("{e:?}") };
                assert_eq!(ev_type, EV_KEY);
                assert!(code <= KEY_MAX);
                if let Some(lag) = e.read_lag_ns {
                    assert!(lag <= MAX_READ_LAG_NS);
                }
            }
            assert!(d.pending_len() < INPUT_EVENT_SIZE);
            assert!(d.frame.len() <= MAX_FRAME);
            assert!(d.held().len() <= KEY_COUNT);
        }
    }

    /// Plan 9.5: lag 3 ms is valid, a negative lag and a 2 s lag are not, and `at = M − lag`.
    #[test]
    fn the_read_lag_estimate_follows_plan_9_5() {
        let m = 10_000_000_000u64;
        let r = i128::from(NOW_S) * NS_PER_S;
        let c = ReadClocks { monotonic_ns: m, realtime_ns: r };
        assert_eq!(event_time(Some(r - 3_000_000), c), (MonoNs(m - 3_000_000), Some(3_000_000)));
        assert_eq!(event_time(Some(r), c), (MonoNs(m), Some(0)), "zero lag is valid");
        assert_eq!(event_time(Some(r - i128::from(MAX_READ_LAG_NS)), c), (MonoNs(m - MAX_READ_LAG_NS), Some(MAX_READ_LAG_NS)), "1 s is the edge");
        assert_eq!(event_time(Some(r + 1_000_000), c), (MonoNs(m), None), "negative lag: realtime jumped back");
        assert_eq!(event_time(Some(r - 2_000_000_000), c), (MonoNs(m), None), "2 s: realtime jumped forward");
        assert_eq!(event_time(None, c), (MonoNs(m), None));
        let early = ReadClocks { monotonic_ns: 1_000, realtime_ns: r };
        assert_eq!(event_time(Some(r - 3_000_000), early), (MonoNs(1_000), None), "M − lag below zero is not valid");
        assert_eq!(event_time(Some(i128::MIN), c), (MonoNs(m), None), "no overflow");
    }

    /// The record's own time goes through the estimate; a bad `tv_usec` makes it the read time.
    #[test]
    fn a_record_with_a_bad_time_gets_the_read_time() {
        let mut d = PointerDecoder::new();
        let out = d.decode(
            &frames(&[rec_t(NOW_S, 1_000_000, EV_KEY, BTN_LEFT, 1), rec_t(NOW_S, -1, EV_KEY, BTN_SIDE, 1), rec_t(NOW_S, 999_000, EV_KEY, BTN_TASK, 1), syn()]),
            clocks(),
        );
        assert_eq!(buttons(&out), vec![(BTN_LEFT, true), (BTN_SIDE, true), (BTN_TASK, true)]);
        assert_eq!((out[0].at, out[0].read_lag_ns), (MonoNs(clocks().monotonic_ns), None));
        assert_eq!((out[1].at, out[1].read_lag_ns), (MonoNs(clocks().monotonic_ns), None));
        // 999 ms after NOW_S is later than the 3 ms read: the realtime clock went back
        assert_eq!((out[2].at, out[2].read_lag_ns), (MonoNs(clocks().monotonic_ns), None));
        assert_eq!(d.stats().invalid_lag, 3);
    }

    /// The real clocks: monotonic moves forward, realtime is after 2020.
    #[test]
    fn the_read_clocks_are_the_system_clocks() {
        let a = ReadClocks::now();
        let b = ReadClocks::now();
        assert!(a.monotonic_ns > 0 && b.monotonic_ns >= a.monotonic_ns);
        assert!(a.realtime_ns > 1_577_836_800 * NS_PER_S, "after 2020-01-01");
        // a record stamped now (realtime) is valid and lands at or before the read's monotonic time
        let (at, lag) = event_time(Some(a.realtime_ns), b);
        assert!(lag.is_some());
        assert!(at.0 <= b.monotonic_ns);
    }
}
