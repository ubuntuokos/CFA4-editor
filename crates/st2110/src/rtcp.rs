//! RTCP Sender Reports (IETF RFC 3550 §6.4.1) and the media-clock estimate a receiver draws from them
//! (CFA4-LIVE-STUDIO-001 ST 2110 addendum, phase T3, V-07).
//!
//! A sender with `a=mediaclk:sender` (ST 2110-10:2022 §7.5, `ts-refclk` not PTP) has a media clock that
//! is not locked to a reference. Its RTCP Sender Reports pair an RTP timestamp with the sender's
//! wall-clock time (NTP format), so a receiver can estimate how fast that media clock runs against
//! wall-clock time and place any RTP timestamp on the sender's time line. Nothing here reads a
//! clock or opens a socket; the caller passes datagrams in.

use std::collections::VecDeque;

use crate::Error;

/// RTCP packet type of a Sender Report.
pub const PT_SENDER_REPORT: u8 = 200;
/// Samples kept for the estimate (a Sender Report comes about every 5 s).
pub const WINDOW: usize = 32;
/// The media clock of a sender may run this far from wall-clock time (parts per billion) before
/// the sample is taken for a restart of the sender: 10 000 ppm.
pub const MAX_DRIFT_PPB: i64 = 10_000_000;
/// The drift is not reported as settled before the samples span this long (nanoseconds).
pub const MIN_SPAN_NS: u128 = 1_000_000_000;

const NANOS: i128 = 1_000_000_000;

/// The fields of a Sender Report that the estimate uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SenderReport {
    /// Synchronisation source of the sender (the SSRC of its RTP stream).
    pub ssrc: u32,
    /// Wall-clock time as 32.32 fixed point seconds since 1900-01-01 (RFC 5905 NTP format).
    pub ntp: u64,
    /// The RTP timestamp that corresponds to `ntp`.
    pub rtp_timestamp: u32,
    /// Packets and payload octets sent so far.
    pub packet_count: u32,
    pub octet_count: u32,
}

impl SenderReport {
    /// `ntp` in nanoseconds since 1900 (the fraction rounded down).
    pub fn ntp_nanos(&self) -> u128 {
        let secs = u128::from(self.ntp >> 32);
        let frac = u128::from(self.ntp & 0xFFFF_FFFF);
        secs * 1_000_000_000 + ((frac * 1_000_000_000) >> 32)
    }
}

/// Every Sender Report in a compound RTCP datagram. Other packet types (receiver reports, source
/// descriptions, goodbyes, application packets) are skipped; a length that runs past the datagram,
/// a version other than 2 or an empty datagram is an error.
pub fn parse_sender_reports(datagram: &[u8]) -> Result<Vec<SenderReport>, Error> {
    if datagram.len() < 4 {
        return Err(Error::Truncated("RTCP packet"));
    }
    let mut out = Vec::new();
    let mut rest = datagram;
    while !rest.is_empty() {
        let Some(&[b0, pt, l0, l1]) = rest.get(..4).and_then(|h| <&[u8; 4]>::try_from(h).ok()) else {
            return Err(Error::Truncated("RTCP header"));
        };
        if b0 >> 6 != 2 {
            return Err(Error::Invalid("RTCP version"));
        }
        let len = (usize::from(u16::from_be_bytes([l0, l1])) + 1) * 4;
        let (packet, tail) = rest.split_at_checked(len).ok_or(Error::Truncated("RTCP packet"))?;
        if pt == PT_SENDER_REPORT {
            // header, SSRC, then the 20-byte sender info; report blocks after it are not needed
            let body = packet.get(4..28).ok_or(Error::Truncated("RTCP sender report"))?;
            let word = |i: usize| body.get(i..i + 4).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(u32::from_be_bytes).unwrap_or(0);
            out.push(SenderReport {
                ssrc: word(0),
                ntp: (u64::from(word(4)) << 32) | u64::from(word(8)),
                rtp_timestamp: word(12),
                packet_count: word(16),
                octet_count: word(20),
            });
        }
        rest = tail;
    }
    Ok(out)
}

/// Builds a one-packet Sender Report without report blocks (for tests and for a CFA4 sender).
pub fn write_sender_report(sr: &SenderReport) -> Vec<u8> {
    let mut v = vec![0x80, PT_SENDER_REPORT, 0, 6];
    v.extend_from_slice(&sr.ssrc.to_be_bytes());
    v.extend_from_slice(&sr.ntp.to_be_bytes());
    v.extend_from_slice(&sr.rtp_timestamp.to_be_bytes());
    v.extend_from_slice(&sr.packet_count.to_be_bytes());
    v.extend_from_slice(&sr.octet_count.to_be_bytes());
    v
}

/// One Sender Report as the estimator keeps it: the RTP timestamp unwrapped to 64 bits.
#[derive(Debug, Clone, Copy)]
struct Sample {
    ntp_ns: u128,
    rtp: u64,
}

/// What the estimator knows about a sender's media clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockEstimate {
    /// How much faster the media clock runs than wall-clock time, in parts per billion (negative:
    /// slower). Zero until two samples that span at least [`MIN_SPAN_NS`] exist.
    pub drift_ppb: i64,
    /// The drift is measured over at least [`MIN_SPAN_NS`].
    pub settled: bool,
    /// The largest distance (nanoseconds) of a kept sample from the fitted line: the jitter of the
    /// wall-clock stamps, and the error to expect from [`ClockEstimator::ntp_nanos_at`].
    pub residual_ns: u64,
    /// Samples in the window.
    pub samples: usize,
}

/// Estimates a sender's media clock against its wall clock from Sender Reports.
#[derive(Debug, Clone)]
pub struct ClockEstimator {
    rate: u32,
    window: VecDeque<Sample>,
    resets: u64,
}

impl ClockEstimator {
    /// For a media clock of `rate` Hz (90 000 for video); a rate of 0 is treated as 1.
    pub fn new(rate: u32) -> Self {
        ClockEstimator { rate: rate.max(1), window: VecDeque::new(), resets: 0 }
    }

    /// How many times a sample that could not follow the previous one (time backwards, or a rate
    /// beyond [`MAX_DRIFT_PPB`]) made the estimator start over.
    pub fn resets(&self) -> u64 {
        self.resets
    }

    /// Adds a Sender Report. A repeat of the last sample (the same report arriving on the second
    /// ST 2022-7 leg) is ignored. Returns false when it was ignored.
    pub fn add(&mut self, sr: &SenderReport) -> bool {
        let ntp_ns = sr.ntp_nanos();
        let Some(last) = self.window.back().copied() else {
            self.window.push_back(Sample { ntp_ns, rtp: u64::from(sr.rtp_timestamp) });
            return true;
        };
        // the low 32 bits of the RTP timestamp, taken as the smallest step from the last one
        let step = i64::from(sr.rtp_timestamp.wrapping_sub(last.rtp as u32) as i32);
        if ntp_ns == last.ntp_ns && step == 0 {
            return false;
        }
        let rtp = last.rtp.wrapping_add_signed(step);
        let fits = ntp_ns > last.ntp_ns && step > 0 && drift_ppb(last, Sample { ntp_ns, rtp }, self.rate).is_some_and(|d| d.abs() <= i128::from(MAX_DRIFT_PPB));
        if !fits {
            self.window.clear();
            self.resets += 1;
            self.window.push_back(Sample { ntp_ns, rtp: u64::from(sr.rtp_timestamp) });
            return true;
        }
        if self.window.len() == WINDOW {
            self.window.pop_front();
        }
        self.window.push_back(Sample { ntp_ns, rtp });
        true
    }

    /// The estimate, or `None` before the first report.
    pub fn estimate(&self) -> Option<ClockEstimate> {
        let first = *self.window.front()?;
        let last = *self.window.back()?;
        let settled = last.ntp_ns - first.ntp_ns >= MIN_SPAN_NS;
        let drift = if settled { drift_ppb(first, last, self.rate).unwrap_or(0) } else { 0 };
        let drift = i64::try_from(drift).unwrap_or(0);
        let residual = self.window.iter().map(|s| self.fitted_ns(first, s.rtp, drift).abs_diff(s.ntp_ns)).max().unwrap_or(0);
        Some(ClockEstimate { drift_ppb: drift, settled, residual_ns: u64::try_from(residual).unwrap_or(u64::MAX), samples: self.window.len() })
    }

    /// The sender's wall-clock time (nanoseconds since 1900) at which it stamps `rtp_timestamp`: the
    /// newest report's pair, carried along the estimated drift. The timestamp is taken as the nearest
    /// one to the newest report (within about ±6.6 hours at 90 kHz). `None` before the first report.
    pub fn ntp_nanos_at(&self, rtp_timestamp: u32) -> Option<u128> {
        let est = self.estimate()?;
        let last = *self.window.back()?;
        let step = i64::from(rtp_timestamp.wrapping_sub(last.rtp as u32) as i32);
        let base = i128::try_from(last.ntp_ns).ok()?;
        let elapsed = elapsed_ns(i128::from(step), self.rate, est.drift_ppb);
        u128::try_from(base.checked_add(elapsed)?).ok()
    }

    /// Where the fitted line through `origin` puts the sample at `rtp`.
    fn fitted_ns(&self, origin: Sample, rtp: u64, drift_ppb: i64) -> u128 {
        let d = i128::from(rtp.wrapping_sub(origin.rtp) as i64);
        let v = i128::try_from(origin.ntp_ns).unwrap_or(0) + elapsed_ns(d, self.rate, drift_ppb);
        u128::try_from(v).unwrap_or(0)
    }
}

/// Wall-clock nanoseconds for `ticks` media-clock ticks at `rate` Hz when the clock runs
/// `drift_ppb` fast: ticks / rate / (1 + drift).
fn elapsed_ns(ticks: i128, rate: u32, drift_ppb: i64) -> i128 {
    let denom = i128::from(rate) * (NANOS + i128::from(drift_ppb));
    if denom <= 0 {
        return 0;
    }
    ticks.saturating_mul(NANOS * NANOS) / denom
}

/// The media clock's drift against wall-clock time between two samples, in ppb.
fn drift_ppb(a: Sample, b: Sample, rate: u32) -> Option<i128> {
    let dntp = i128::try_from(b.ntp_ns.checked_sub(a.ntp_ns)?).ok()?;
    let drtp = i128::from(b.rtp.checked_sub(a.rtp)?);
    if dntp == 0 {
        return None;
    }
    // media seconds / wall seconds = drtp / (rate × dntp)
    Some(drtp.checked_mul(NANOS * NANOS)? / (i128::from(rate) * dntp) - NANOS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NTP 32.32 for `secs` + `nanos` after 1900.
    fn ntp(secs: u64, nanos: u64) -> u64 {
        (secs << 32) | ((nanos << 32) / 1_000_000_000)
    }

    fn sr(ssrc: u32, ntp: u64, rtp: u32) -> SenderReport {
        SenderReport { ssrc, ntp, rtp_timestamp: rtp, packet_count: 7, octet_count: 9000 }
    }

    /// Sender whose clock runs `ppm` fast: reports every `every_s` seconds from `start_rtp`.
    fn feed(e: &mut ClockEstimator, n: u64, every_s: u64, ppm: i64, start_rtp: u32) {
        for i in 0..n {
            let secs = i * every_s;
            let ticks = (secs as i128 * 90_000 * (1_000_000 + i128::from(ppm))) / 1_000_000;
            e.add(&sr(1, ntp(3_900_000_000 + secs, 0), start_rtp.wrapping_add(ticks as u32)));
        }
    }

    #[test]
    fn a_sender_report_round_trips_and_sits_in_a_compound_packet() {
        let one = sr(0xDEADBEEF, ntp(3_900_000_000, 500_000_000), 123_456);
        let mut compound = write_sender_report(&one);
        // a source description after it, and a second report
        compound.extend_from_slice(&[0x81, 202, 0, 1, 0, 0, 0, 1]);
        let two = sr(0xDEADBEEF, ntp(3_900_000_005, 0), 573_456);
        compound.extend_from_slice(&write_sender_report(&two));
        assert_eq!(parse_sender_reports(&compound).unwrap(), vec![one, two]);
        assert_eq!(one.ntp_nanos(), 3_900_000_000_500_000_000);
    }

    #[test]
    fn broken_rtcp_is_an_error_never_a_panic() {
        let good = write_sender_report(&sr(1, 2, 3));
        assert!(parse_sender_reports(&[]).is_err());
        assert!(parse_sender_reports(&good[..3]).is_err());
        assert!(parse_sender_reports(&good[..27]).is_err());
        let mut v1 = good.clone();
        v1[0] = 0x40;
        assert_eq!(parse_sender_reports(&v1), Err(Error::Invalid("RTCP version")));
        let mut short = good.clone();
        short[3] = 0; // says one word, so the sender info is missing
        assert!(parse_sender_reports(&short).is_err());
        let mut long = good.clone();
        long[2] = 0xFF;
        assert!(parse_sender_reports(&long).is_err());
        // every prefix and every single-byte damage is handled
        for n in 0..good.len() {
            let _ = parse_sender_reports(&good[..n]);
        }
        for i in 0..good.len() {
            let mut d = good.clone();
            d[i] ^= 0xFF;
            let _ = parse_sender_reports(&d);
        }
    }

    #[test]
    fn a_clock_that_runs_fast_or_slow_is_measured() {
        for ppm in [0i64, 50, -120] {
            let mut e = ClockEstimator::new(90_000);
            feed(&mut e, 10, 5, ppm, 1000);
            let est = e.estimate().unwrap();
            assert!(est.settled);
            assert!(
                (est.drift_ppb - ppm * 1000).abs() < 1000, // one 90 kHz tick over 45 s is 250 ppb
                "{ppm}: {est:?}"
            );
            assert!(est.residual_ns < 20_000, "{est:?}"); // 90 kHz ticks are 11 µs
        }
    }

    #[test]
    fn a_timestamp_is_placed_on_the_senders_time_line() {
        let mut e = ClockEstimator::new(90_000);
        feed(&mut e, 6, 5, 0, 0xFFFF_0000); // the RTP timestamp wraps on the way
        let last_ntp = 3_900_000_025u128 * 1_000_000_000;
        let last_rtp = 0xFFFF_0000u32.wrapping_add(25 * 90_000);
        assert_eq!(e.ntp_nanos_at(last_rtp), Some(last_ntp));
        let ahead = e.ntp_nanos_at(last_rtp.wrapping_add(90_000)).unwrap();
        assert!(ahead.abs_diff(last_ntp + 1_000_000_000) < 1_000, "{ahead}");
        let behind = e.ntp_nanos_at(last_rtp.wrapping_sub(45_000)).unwrap();
        assert!(behind.abs_diff(last_ntp - 500_000_000) < 1_000, "{behind}");
    }

    #[test]
    fn one_report_gives_a_position_but_no_drift() {
        let mut e = ClockEstimator::new(90_000);
        assert!(e.estimate().is_none() && e.ntp_nanos_at(5).is_none());
        e.add(&sr(1, ntp(3_900_000_000, 0), 1000));
        let est = e.estimate().unwrap();
        assert_eq!((est.drift_ppb, est.settled, est.samples), (0, false, 1));
        assert!(e.ntp_nanos_at(1000 + 90_000).is_some());
        e.add(&sr(1, ntp(3_900_000_000, 500_000_000), 1000 + 45_000)); // too close to settle
        assert!(!e.estimate().unwrap().settled);
    }

    #[test]
    fn the_same_report_on_the_second_leg_is_ignored() {
        let mut e = ClockEstimator::new(90_000);
        let a = sr(1, ntp(3_900_000_000, 0), 1000);
        assert!(e.add(&a));
        assert!(!e.add(&a));
        assert_eq!((e.estimate().unwrap().samples, e.resets()), (1, 0));
    }

    #[test]
    fn time_going_backwards_or_a_wild_rate_restarts_the_estimate() {
        let mut e = ClockEstimator::new(90_000);
        feed(&mut e, 4, 5, 0, 0);
        assert_eq!(e.estimate().unwrap().samples, 4);
        e.add(&sr(1, ntp(3_800_000_000, 0), 5)); // the sender was restarted
        assert_eq!((e.estimate().unwrap().samples, e.resets()), (1, 1));
        // 5 s of wall time but 10 s of ticks: 100 % fast is no clock drift
        e.add(&sr(1, ntp(3_800_000_005, 0), 5 + 900_000));
        assert_eq!((e.estimate().unwrap().samples, e.resets()), (1, 2));
        // a timestamp that steps back while the time goes on
        e.add(&sr(1, ntp(3_800_000_010, 0), 5 + 900_000 - 10));
        assert_eq!(e.resets(), 3);
    }

    #[test]
    fn the_window_is_bounded_and_extreme_input_does_not_overflow() {
        let mut e = ClockEstimator::new(90_000);
        feed(&mut e, 100, 5, 10, 0);
        assert_eq!(e.estimate().unwrap().samples, WINDOW);
        let mut x = ClockEstimator::new(0);
        x.add(&sr(1, u64::MAX, u32::MAX));
        x.add(&sr(1, u64::MAX - 1, 0));
        x.add(&sr(1, 0, 0));
        let _ = x.estimate();
        let _ = x.ntp_nanos_at(u32::MAX);
    }
}
