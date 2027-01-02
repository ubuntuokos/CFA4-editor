//! The receiving side of an ST 2110-20 stream without sockets (CFA4-LIVE-STUDIO-001 ST 2110
//! addendum, phase T3): one or two legs (ST 2022-7), in-order delivery, a hold time for late
//! packets (the *Link Offset Delay*, V-06) and the counters a receiver reports.
//!
//! Packets from both legs go into one reorder buffer keyed by the extended sequence number
//! ([`crate::rtp::extended_sequence`]). A packet is delivered once; the copy from the other leg is
//! counted as a duplicate. A gap holds the later packets back for at most `link_offset_us`, so a
//! packet that is late on one leg can still arrive from the other; after that time the gap is given
//! up (the [`Depacketizer`] counts the packets as lost and the image is marked incomplete).
//!
//! Time is given by the caller (`now_us`, any monotonic microsecond clock), so the module is
//! deterministic and the same code runs on a socket thread and in tests. Everything that comes from
//! the network is untrusted: a malformed datagram is counted and dropped, the buffer is bounded,
//! and a sequence jump makes the receiver start over instead of waiting.

use std::collections::BTreeMap;

use crate::Error;
use crate::format::VideoFormat;
use crate::pack::{Depacketizer, Image};
use crate::rtcp::{ClockEstimate, ClockEstimator, SenderReport, parse_sender_reports};
use crate::rtp::{RtpPacket, extended_sequence};

/// Most packets held for a gap; beyond it the gap is given up at once.
pub const MAX_HELD_PACKETS: usize = 8192;
/// A packet this far ahead of the expected sequence is not a gap but a restarted stream.
pub const MAX_AHEAD: u32 = 1 << 16;
/// Default Link Offset Delay: how long a gap holds later packets back.
pub const DEFAULT_LINK_OFFSET_US: u64 = 2_000;
/// The longest hold time accepted (one second).
pub const MAX_LINK_OFFSET_US: u64 = 1_000_000;

/// Which network a datagram came from (ST 2022-7: the red and the blue network).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    Primary,
    Secondary,
}

impl Leg {
    fn index(self) -> usize {
        match self {
            Leg::Primary => 0,
            Leg::Secondary => 1,
        }
    }
}

/// What the receiver counted since it was made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReceiverStats {
    /// Datagrams that were parsed as RTP, per leg.
    pub received: [u64; 2],
    /// Packets that were delivered first by this leg (the other leg's copy is a duplicate).
    pub delivered: [u64; 2],
    /// Second copies and packets that arrived after their place was given up.
    pub duplicates: u64,
    /// Datagrams that were not RTP, or whose payload the depacketizer refused.
    pub malformed: u64,
    /// Packets missing from the sequence (given up after the Link Offset Delay).
    pub lost: u64,
    /// Packets that arrived out of order and were put in place.
    pub reordered: u64,
    /// Sequence jumps that restarted the stream.
    pub restarts: u64,
    /// Images handed out, and how many of them were complete.
    pub images: u64,
    pub complete_images: u64,
    /// RTCP Sender Reports used for the clock estimate (V-07).
    pub rtcp_reports: u64,
    /// RTCP datagrams that were malformed, and Sender Reports of another SSRC than the stream's.
    pub rtcp_ignored: u64,
}

struct Held {
    leg: Leg,
    arrived_us: u64,
    datagram: Vec<u8>,
}

/// One ST 2110-20 stream: legs in, images out.
pub struct Receiver {
    depacketizer: Depacketizer,
    link_offset_us: u64,
    next: Option<u32>,
    held: BTreeMap<u32, Held>,
    stats: ReceiverStats,
    ssrc: Option<u32>,
    clock: ClockEstimator,
}

impl Receiver {
    /// A receiver for `format` that waits at most `link_offset_us` (clamped to
    /// `0..=`[`MAX_LINK_OFFSET_US`]) for a missing packet.
    pub fn new(format: VideoFormat, link_offset_us: u64) -> Result<Self, Error> {
        Ok(Receiver {
            depacketizer: Depacketizer::new(format)?,
            link_offset_us: link_offset_us.min(MAX_LINK_OFFSET_US),
            next: None,
            held: BTreeMap::new(),
            stats: ReceiverStats::default(),
            ssrc: None,
            clock: ClockEstimator::new(crate::clock::VIDEO_CLOCK),
        })
    }

    /// Changes the Link Offset Delay (takes effect at the next [`Receiver::poll`] or packet).
    pub fn set_link_offset_us(&mut self, link_offset_us: u64) {
        self.link_offset_us = link_offset_us.min(MAX_LINK_OFFSET_US);
    }

    pub fn link_offset_us(&self) -> u64 {
        self.link_offset_us
    }

    /// The counters, with `lost` brought up to date.
    pub fn stats(&self) -> ReceiverStats {
        ReceiverStats { lost: self.depacketizer.lost_packets(), ..self.stats }
    }

    /// Packets waiting behind a gap.
    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// The next finished image, oldest first.
    pub fn pop(&mut self) -> Option<Image> {
        let img = self.depacketizer.pop()?;
        self.stats.images += 1;
        if img.complete {
            self.stats.complete_images += 1;
        }
        Some(img)
    }

    /// Hands over the image in progress and the packets still held (end of stream).
    pub fn finish(&mut self) {
        while let Some(&first) = self.held.keys().next() {
            self.give_up_to(first);
        }
        self.depacketizer.flush();
    }

    /// One RTCP datagram (from either leg): its Sender Reports of the stream's SSRC feed the media-clock
    /// estimate of a `mediaclk:sender` stream (V-07). Never fails: what is wrong with it is counted.
    /// Until the first RTP packet has named the SSRC, every report is taken.
    pub fn push_rtcp(&mut self, datagram: &[u8]) {
        let Ok(reports) = parse_sender_reports(datagram) else {
            self.stats.rtcp_ignored += 1;
            return;
        };
        for sr in reports {
            self.add_report(&sr);
        }
    }

    fn add_report(&mut self, sr: &SenderReport) {
        if self.ssrc.is_some_and(|s| s != sr.ssrc) {
            self.stats.rtcp_ignored += 1;
        } else if self.clock.add(sr) {
            self.stats.rtcp_reports += 1;
        }
    }

    /// The estimate of the sender's media clock against its wall clock, once a report has come.
    pub fn clock_estimate(&self) -> Option<ClockEstimate> {
        self.clock.estimate()
    }

    /// The sender's wall-clock time (nanoseconds since 1900) of an RTP timestamp, by the estimate.
    pub fn sender_time_ns(&self, rtp_timestamp: u32) -> Option<u128> {
        self.clock.ntp_nanos_at(rtp_timestamp)
    }

    /// One datagram that arrived on `leg` at `now_us`. Never fails: what is wrong with it is counted.
    pub fn push(&mut self, leg: Leg, now_us: u64, datagram: &[u8]) {
        let seq = match RtpPacket::parse(datagram) {
            Ok(p) if p.payload.len() >= 2 => extended_sequence(u16::from_be_bytes([p.payload[0], p.payload[1]]), p.header.sequence),
            _ => {
                self.stats.malformed += 1;
                return;
            }
        };
        self.stats.received[leg.index()] += 1;
        if self.ssrc.is_none() {
            self.ssrc = RtpPacket::parse(datagram).ok().map(|p| p.header.ssrc);
        }
        let Some(next) = self.next else {
            self.next = Some(seq);
            self.deliver(leg, seq, datagram);
            self.drain();
            return;
        };
        let ahead = seq.wrapping_sub(next);
        if ahead > u32::MAX / 2 {
            self.stats.duplicates += 1; // behind: a second copy, or a packet whose place was given up
        } else if ahead == 0 {
            self.deliver(leg, seq, datagram);
            self.drain();
        } else if ahead > MAX_AHEAD {
            // Not a gap: the sender restarted. Finish what is there and start over from this packet.
            self.stats.restarts += 1;
            self.finish();
            self.next = Some(seq);
            self.deliver(leg, seq, datagram);
            self.drain();
        } else if self.held.contains_key(&seq) {
            self.stats.duplicates += 1;
        } else {
            self.stats.reordered += 1;
            self.held.insert(seq, Held { leg, arrived_us: now_us, datagram: datagram.to_vec() });
            if self.held.len() > MAX_HELD_PACKETS
                && let Some(&first) = self.held.keys().next()
            {
                self.give_up_to(first);
            }
        }
        self.poll(now_us);
    }

    /// Gives up the gap in front of the held packets when the oldest of them has waited the Link
    /// Offset Delay. Call it from the receive loop's timeout as well as after each datagram.
    pub fn poll(&mut self, now_us: u64) {
        loop {
            let Some(oldest) = self.held.values().map(|h| h.arrived_us).min() else { return };
            if now_us.saturating_sub(oldest) < self.link_offset_us {
                return;
            }
            let Some(&first) = self.held.keys().next() else { return };
            self.give_up_to(first);
        }
    }

    /// The packets before `seq` are not coming: go on from `seq`.
    fn give_up_to(&mut self, seq: u32) {
        self.next = Some(seq);
        self.drain();
    }

    /// Delivers the held packets that are in order now.
    fn drain(&mut self) {
        while let Some(next) = self.next {
            let Some(h) = self.held.remove(&next) else { return };
            self.deliver(h.leg, next, &h.datagram);
        }
    }

    fn deliver(&mut self, leg: Leg, seq: u32, datagram: &[u8]) {
        self.stats.delivered[leg.index()] += 1;
        self.next = Some(seq.wrapping_add(1));
        if self.depacketizer.push(datagram).is_err() {
            self.stats.malformed += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Packetizer;
    use crate::video::{Colorimetry, Depth, FrameRate, Sampling};

    fn format() -> VideoFormat {
        VideoFormat::progressive(Sampling::YCbCr422, Depth::D10, 64, 16, FrameRate::new(50, 1).unwrap(), Colorimetry::Bt709)
    }

    fn frames(n: u32, first_seq: u32) -> (Vec<Vec<Vec<u8>>>, Vec<Vec<u8>>) {
        let f = format();
        let mut p = Packetizer::new(f, 96, 0x1234, first_seq).unwrap();
        let len = p.image_len(false);
        let mut images = Vec::new();
        let mut per_frame = Vec::new();
        for i in 0..n {
            let image: Vec<u8> = (0..len).map(|b| (b as u32).wrapping_mul(31).wrapping_add(i * 7) as u8).collect();
            let mut packets = Vec::new();
            p.packetize(&image, i * 1800, false, |d| packets.push(d.to_vec())).unwrap();
            per_frame.push(packets);
            images.push(image);
        }
        (per_frame, images)
    }

    fn flat(per_frame: &[Vec<Vec<u8>>]) -> Vec<Vec<u8>> {
        per_frame.iter().flatten().cloned().collect()
    }

    #[test]
    fn a_clean_stream_gives_every_image_complete_and_bit_exact() {
        let (per_frame, images) = frames(3, 10);
        assert!(flat(&per_frame).len() > 6, "several packets per image");
        let mut r = Receiver::new(format(), 1_000).unwrap();
        for (t, d) in flat(&per_frame).iter().enumerate() {
            r.push(Leg::Primary, t as u64 * 10, d);
        }
        for img in &images {
            let got = r.pop().expect("an image");
            assert!(got.complete);
            assert_eq!(&got.data, img);
        }
        assert!(r.pop().is_none());
        let s = r.stats();
        assert_eq!((s.lost, s.duplicates, s.malformed, s.reordered), (0, 0, 0, 0));
        assert_eq!((s.images, s.complete_images), (3, 3));
        assert_eq!(s.delivered[1], 0);
    }

    #[test]
    fn the_other_leg_fills_the_holes_of_each_leg_st_2022_7() {
        let (per_frame, images) = frames(2, 0);
        let all = flat(&per_frame);
        let mut r = Receiver::new(format(), 5_000).unwrap();
        for (i, d) in all.iter().enumerate() {
            let t = i as u64 * 10;
            // the primary leg loses every third packet, the secondary every third from another offset
            if i % 3 != 0 {
                r.push(Leg::Primary, t, d);
            }
            if i % 3 != 1 {
                r.push(Leg::Secondary, t + 1, d);
            }
        }
        for img in &images {
            let got = r.pop().expect("an image");
            assert!(got.complete, "no packet is missing on both legs");
            assert_eq!(&got.data, img);
        }
        let s = r.stats();
        assert_eq!(s.lost, 0);
        assert!(s.duplicates > 0 && s.delivered[0] > 0 && s.delivered[1] > 0, "{s:?}");
    }

    #[test]
    fn a_late_packet_inside_the_link_offset_delay_is_put_in_place() {
        let (per_frame, images) = frames(1, 0);
        let all = flat(&per_frame);
        let mut r = Receiver::new(format(), 1_000).unwrap();
        r.push(Leg::Primary, 0, &all[0]);
        for (i, d) in all.iter().enumerate().skip(2) {
            r.push(Leg::Primary, 100 + i as u64, d); // packet 1 is missing
        }
        assert!(r.held() > 0 && r.pop().is_none(), "held behind the gap");
        r.push(Leg::Primary, 900, &all[1]);
        let got = r.pop().expect("complete after the late packet");
        assert!(got.complete && got.data == images[0]);
        assert_eq!((r.stats().lost, r.stats().reordered), (0, all.len() as u64 - 2));
    }

    #[test]
    fn a_gap_is_given_up_after_the_link_offset_delay_and_the_image_is_incomplete() {
        let (per_frame, _) = frames(2, 0);
        let all = flat(&per_frame);
        let mut r = Receiver::new(format(), 1_000).unwrap();
        r.push(Leg::Primary, 0, &all[0]);
        for d in all.iter().skip(2) {
            r.push(Leg::Primary, 100, d);
        }
        assert!(r.pop().is_none());
        r.poll(1_099);
        assert!(r.pop().is_none(), "not yet");
        r.poll(1_100);
        let first = r.pop().expect("given up");
        assert!(!first.complete);
        assert_eq!(r.stats().lost, 1);
        assert!(r.pop().is_some_and(|i| i.complete), "the next image is whole");
        // the missing packet arrives after all: counted as a duplicate, nothing breaks
        r.push(Leg::Primary, 2_000, &all[1]);
        assert_eq!(r.stats().duplicates, 1);
        assert_eq!(r.held(), 0);
    }

    #[test]
    fn sequence_numbers_wrap_and_the_stream_can_restart() {
        let (per_frame, images) = frames(2, u32::MAX - 2);
        let mut r = Receiver::new(format(), 1_000).unwrap();
        for (t, d) in flat(&per_frame).iter().enumerate() {
            r.push(Leg::Primary, t as u64, d);
        }
        assert!(r.pop().is_some_and(|i| i.complete && i.data == images[0]));
        assert!(r.pop().is_some_and(|i| i.complete && i.data == images[1]));
        // a sender restart far away in the sequence space does not wait for anything
        let (restart, images2) = frames(1, 1 << 30);
        for (t, d) in flat(&restart).iter().enumerate() {
            r.push(Leg::Primary, 10_000 + t as u64, d);
        }
        assert_eq!(r.stats().restarts, 1);
        assert!(r.pop().is_some_and(|i| i.complete && i.data == images2[0]));
    }

    #[test]
    fn garbage_and_floods_never_break_the_receiver() {
        let (per_frame, _) = frames(1, 0);
        let all = flat(&per_frame);
        let mut r = Receiver::new(format(), 1_000).unwrap();
        let mut x = 0x2545_f491_u32;
        for i in 0..4_000_u64 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let len = (x as usize) % 200;
            let junk: Vec<u8> = (0..len).map(|b| (x >> (b % 24)) as u8 ^ b as u8).collect();
            r.push(if x & 1 == 0 { Leg::Primary } else { Leg::Secondary }, i, &junk);
            // RTP-looking datagrams with corrupted payloads
            let mut d = all[(x as usize) % all.len()].clone();
            let at = (x as usize >> 4) % d.len();
            d[at] ^= (x >> 8) as u8;
            r.push(Leg::Primary, i, &d);
            assert!(r.held() <= MAX_HELD_PACKETS);
        }
        r.finish();
        while r.pop().is_some() {}
        assert!(r.stats().malformed > 0);
    }

    #[test]
    fn the_hold_buffer_is_bounded() {
        let (per_frame, _) = frames(1, 0);
        let all = flat(&per_frame);
        let mut r = Receiver::new(format(), MAX_LINK_OFFSET_US * 10).unwrap();
        assert_eq!(r.link_offset_us(), MAX_LINK_OFFSET_US, "clamped");
        r.push(Leg::Primary, 0, &all[0]);
        // the same packet shifted ahead by one sequence number each time
        for k in 2..(MAX_HELD_PACKETS as u32 + 40) {
            let mut d = all[1].clone();
            let seq = k;
            d[2..4].copy_from_slice(&(seq as u16).to_be_bytes());
            d[12..14].copy_from_slice(&((seq >> 16) as u16).to_be_bytes());
            r.push(Leg::Primary, 0, &d);
            assert!(r.held() <= MAX_HELD_PACKETS);
        }
    }

    #[test]
    fn sender_reports_of_the_streams_ssrc_feed_the_clock_estimate() {
        use crate::rtcp::{SenderReport, write_sender_report};
        let sr = |ssrc, secs: u64| {
            write_sender_report(&SenderReport {
                ssrc,
                ntp: (3_900_000_000 + secs) << 32,
                rtp_timestamp: (secs * 90_000) as u32,
                packet_count: 0,
                octet_count: 0,
            })
        };
        let (frames, _) = frames(1, 0);
        let mut rx = Receiver::new(format(), 2_000).unwrap();
        assert!(rx.clock_estimate().is_none());
        rx.push_rtcp(&sr(0x1234, 0)); // before the first RTP packet every SSRC is taken
        rx.push(Leg::Primary, 0, &frames[0][0]);
        rx.push_rtcp(&sr(0x1234, 2));
        rx.push_rtcp(&sr(0x1234, 2)); // the copy from the other leg
        rx.push_rtcp(&sr(0x9999, 3)); // another stream
        rx.push_rtcp(&[1, 2, 3]);
        let s = rx.stats();
        assert_eq!((s.rtcp_reports, s.rtcp_ignored), (2, 2));
        let est = rx.clock_estimate().unwrap();
        assert!(est.settled && est.drift_ppb == 0, "{est:?}");
        assert_eq!(rx.sender_time_ns(90_000 * 2), Some(3_900_000_002u128 * 1_000_000_000));
    }
}
