//! Conversions between TLX items and exact CFA4 time (`cfa4_time::Tick`).

use crate::item::modulus_base;
use crate::{MediaCount, MediaUnitInterval, PtpTimestamp, St12, TlxError, err};
use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick, fields_to_frames, frames_to_fields};

/// Largest frame base the ST 12 conversions know (rates up to 100 frames per second; the two
/// 120-frame moduli need the caller to say which counting they mean and are not converted).
const BASES: [i64; 9] = [24, 25, 30, 48, 50, 60, 72, 96, 100];

fn modulus_text(base: i64) -> Option<&'static str> {
    Some(match base {
        24 => "24",
        25 => "25",
        30 => "30",
        48 => "48",
        50 => "50",
        60 => "60",
        72 => "72",
        96 => "96",
        100 => "100",
        _ => return None,
    })
}

impl St12 {
    /// The label of frame number `frame` (counted from 00:00:00:00, not negative, within 24 h) at
    /// `rate`. Drop-frame needs an NTSC rate (29.97, 59.94). The `modulus` is the rate's timecode
    /// base; `dropFrame` is set only when it is true.
    pub fn from_frame(frame: i64, rate: FrameRate, drop_frame: bool) -> Result<St12, TlxError> {
        let rate = rate.sane();
        let base = rate.timecode_base();
        let Some(modulus) = modulus_text(base) else { return err(format!("ST 12: no modulus for a base of {base} frames")) };
        if frame < 0 {
            return err("ST 12: negative frame");
        }
        if drop_frame && !rate.supports_drop_frame() {
            return err("ST 12: drop-frame needs 29.97 or 59.94 frames per second");
        }
        let (_, h, m, s, f) = frames_to_fields(frame, rate, drop_frame);
        if h >= 24 {
            return err("ST 12: beyond 24 hours");
        }
        Ok(St12 {
            time_address: [h as u32, m as u32, s as u32, f as u32],
            drop_frame: drop_frame.then_some(true),
            color_frame: None,
            field_mark: None,
            binary_groups: None,
            bg_flags: None,
            sub_frame: None,
            modulus: Some(modulus.to_string()),
            dbb1: None,
            dbb2: None,
            extra: Default::default(),
        })
    }

    /// The frame number of this label at `rate`; refuses a label that does not belong to the rate
    /// (another modulus, frames beyond the base, drop-frame on a non-NTSC rate, a dropped label).
    pub fn to_frame(&self, rate: FrameRate) -> Result<i64, TlxError> {
        let rate = rate.sane();
        let base = rate.timecode_base();
        if !BASES.contains(&base) {
            return err(format!("ST 12: no conversion for a base of {base} frames"));
        }
        if let Some(m) = &self.modulus
            && modulus_base(m).map(i64::from) != Some(base)
        {
            return err(format!("ST 12: modulus {m} does not match the rate's base of {base}"));
        }
        let [h, m, s, f] = self.time_address.map(i64::from);
        if h > 23 || m > 59 || s > 59 || f >= base {
            return err("ST 12: time address outside the rate");
        }
        let drop = self.drop_frame == Some(true);
        if drop {
            if !rate.supports_drop_frame() {
                return err("ST 12: drop-frame on a rate without drop-frame counting");
            }
            let dropped = base / 15;
            if s == 0 && m % 10 != 0 && f < dropped {
                return err("ST 12: this label does not exist in drop-frame counting");
            }
        }
        Ok(fields_to_frames(h, m, s, f, rate, drop))
    }

    /// The start tick of this label's frame at `rate`.
    pub fn to_tick(&self, rate: FrameRate) -> Result<Tick, TlxError> {
        Ok(rate.sane().tick_of(self.to_frame(rate)?))
    }

    /// The label of the frame containing `t` (`t` not negative).
    pub fn from_tick(t: Tick, rate: FrameRate, drop_frame: bool) -> Result<St12, TlxError> {
        St12::from_frame(rate.sane().frame_at(t), rate, drop_frame)
    }
}

impl PtpTimestamp {
    fn total_nanos(&self) -> i128 {
        i128::from(self.seconds) * 1_000_000_000 + i128::from(self.nanos)
    }

    /// The time from `origin` to this time stamp in ticks (negative when it is earlier), rounded
    /// to the nearest tick; `None` when the span does not fit a tick count (a tick count covers
    /// about 100 days, so an absolute PTP time, which counts from 1970, needs an origin).
    pub fn since(&self, origin: &PtpTimestamp) -> Option<Tick> {
        let ns = self.total_nanos() - origin.total_nanos();
        let tps = i128::from(TICKS_PER_SECOND);
        let t = (ns * tps + if ns >= 0 { 500_000_000 } else { -500_000_000 }) / 1_000_000_000;
        (t >= i128::from(Tick::MIN.0) && t <= i128::from(Tick::MAX.0)).then_some(Tick(t as i64))
    }

    /// The time stamp `offset` ticks after `origin`, to the nearest nanosecond; `None` before
    /// the PTP epoch or beyond 2^48 seconds. Local offset and leap second are not carried over.
    pub fn after(origin: &PtpTimestamp, offset: Tick) -> Option<PtpTimestamp> {
        let tps = i128::from(TICKS_PER_SECOND);
        let o = i128::from(offset.0) * 1_000_000_000;
        let ns = origin.total_nanos() + (o + if o >= 0 { tps / 2 } else { -(tps / 2) }) / tps;
        if ns < 0 {
            return None;
        }
        let seconds = u64::try_from(ns / 1_000_000_000).ok().filter(|s| *s < 1 << 48)?;
        Some(PtpTimestamp {
            seconds,
            nanos: u32::try_from(ns % 1_000_000_000).ok()?,
            local_offset: origin.local_offset,
            is_leap_second: None,
            extra: Default::default(),
        })
    }
}

impl MediaCount {
    /// The time of this media unit from the start of the sequence: `count` units of `interval`
    /// seconds when an interval is given, else `count / rate`. `None` when neither is usable
    /// (no rate, a non-positive interval).
    pub fn to_tick(&self, interval: Option<&MediaUnitInterval>) -> Option<Tick> {
        if let Some(i) = interval {
            let (n, d) = (i64::from(i.interval.num), i64::from(i.interval.den));
            let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
            return (n > 0).then(|| Tick::from_rational(self.count, n, d));
        }
        let r = self.rate?;
        (r.num >= 1 && r.den != 0).then(|| Tick::from_rational(self.count, i64::from(r.den), i64::from(r.num)))
    }

    /// The media count of the unit containing `t` at `rate` units per second (`t` not negative).
    pub fn from_tick(t: Tick, rate: FrameRate) -> Option<MediaCount> {
        let rate = rate.sane();
        let (num, den) = (i32::try_from(rate.num).ok()?, i32::try_from(rate.den).ok()?);
        if t.0 < 0 || num < 1 {
            return None;
        }
        let count = rate.frame_at(t);
        (count <= 999_999_999_999_999).then(|| MediaCount { count, rate: Some(crate::Rational { num, den }), extra: Default::default() })
    }
}
