//! UDP receiving for ST 2110-20 streams (CFA4-LIVE-STUDIO-001 ST 2110 addendum, phase T3): one
//! socket per leg (ST 2022-7: one or two), one thread per leg, and a [`Receiver`] that merges them.
//!
//! The thread reads datagrams with a short timeout, so a quiet network still advances the Link Offset
//! Delay; every datagram is handed to the receiver as it is (all checks are the receiver's). Finished
//! images are kept as the *latest* image: a consumer that is slower than the stream sees the newest
//! one and the number of images it missed is counted, so the receive thread never waits for it.
//! A thread that panics (it must not, R2.5) is caught, reported in [`StreamStats::failed`] and ends.
//!
//! Multicast groups are joined on the interface address given; the socket is bound to the group
//! address, so only that stream reaches it. Sockets use a large receive buffer (the kernel may cap
//! it: [`StreamStats::recv_buffer`] says what was granted).

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use crate::format::VideoFormat;
use crate::pack::Image;
use crate::receiver::{Leg, Receiver, ReceiverStats};
use crate::rtcp::ClockEstimate;
use crate::sdp::Session;
use crate::{EXTENDED_UDP_LIMIT, Error};

/// The receive buffer asked for, per socket (about 30 ms of a 2.2 Gbit/s stream).
pub const RECV_BUFFER_BYTES: usize = 8 << 20;
/// How long a receive call waits before the receiver's clock is advanced.
pub const POLL_INTERVAL: Duration = Duration::from_millis(2);
/// A datagram buffer: the Extended UDP Size Limit with some room (`MAXUDP` is at most 8960).
const DATAGRAM_BUFFER: usize = EXTENDED_UDP_LIMIT + 256;

/// Where one leg of a stream arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegConfig {
    /// The multicast group, or the local address for unicast.
    pub address: Ipv4Addr,
    pub port: u16,
    /// The local interface address that joins the group (`0.0.0.0`: the system chooses).
    pub interface: Ipv4Addr,
    /// Where the sender's RTCP arrives (the RTP port + 1 unless the SDP says otherwise). Needed only
    /// for a `mediaclk:sender` stream, whose Sender Reports give the media-clock estimate (V-07);
    /// `None` opens no RTCP socket.
    pub rtcp_port: Option<u16>,
}

/// Errors from starting a stream.
#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("{0}")]
    Format(#[from] Error),
    #[error("a stream has one or two legs, not {0}")]
    Legs(usize),
    #[error("leg {leg}: {source}")]
    Socket { leg: usize, source: io::Error },
    #[error("the receive thread could not start: {0}")]
    Thread(io::Error),
}

/// What a running stream reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamStats {
    pub receiver: ReceiverStats,
    /// Finished images that a newer one replaced before the consumer took them.
    pub missed_by_consumer: u64,
    /// Socket errors other than a timeout (the thread carries on).
    pub socket_errors: u64,
    /// A receive thread panicked and ended.
    pub failed: bool,
    /// The receive buffer the kernel granted the primary leg, in bytes.
    pub recv_buffer: usize,
}

struct Shared {
    receiver: Mutex<Receiver>,
    latest: Mutex<Option<Image>>,
    stop: AtomicBool,
    missed: AtomicU64,
    socket_errors: AtomicU64,
    failed: AtomicBool,
    recv_buffer: AtomicU64,
    start: Instant,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running stream: its receive threads stop when it is stopped or dropped.
pub struct Stream {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    local: Vec<SocketAddr>,
    rtcp_local: Vec<SocketAddr>,
}

impl Stream {
    /// Opens the sockets of `legs` (one or two) and starts receiving `format` with the given Link
    /// Offset Delay. Nothing is started if any socket cannot be opened.
    pub fn start(format: VideoFormat, legs: &[LegConfig], link_offset_us: u64) -> Result<Stream, NetError> {
        if legs.is_empty() || legs.len() > 2 {
            return Err(NetError::Legs(legs.len()));
        }
        let receiver = Receiver::new(format, link_offset_us)?;
        let mut sockets = Vec::new();
        for (i, leg) in legs.iter().enumerate() {
            sockets.push(open(leg).map_err(|source| NetError::Socket { leg: i, source })?);
        }
        let mut rtcp_sockets = Vec::new();
        for (i, leg) in legs.iter().enumerate() {
            if let Some(port) = leg.rtcp_port {
                let rtcp = LegConfig { port, rtcp_port: None, ..*leg };
                rtcp_sockets.push(open(&rtcp).map_err(|source| NetError::Socket { leg: i, source })?.0);
            }
        }
        let shared = Arc::new(Shared {
            receiver: Mutex::new(receiver),
            latest: Mutex::new(None),
            stop: AtomicBool::new(false),
            missed: AtomicU64::new(0),
            socket_errors: AtomicU64::new(0),
            failed: AtomicBool::new(false),
            recv_buffer: AtomicU64::new(0),
            start: Instant::now(),
        });
        let mut local = Vec::new();
        let mut threads = Vec::new();
        for (i, (socket, granted)) in sockets.into_iter().enumerate() {
            let leg = if i == 0 { Leg::Primary } else { Leg::Secondary };
            if i == 0 {
                shared.recv_buffer.store(granted as u64, Ordering::Relaxed);
            }
            if let Ok(addr) = socket.local_addr() {
                local.push(addr);
            }
            let sh = Arc::clone(&shared);
            let spawned = std::thread::Builder::new().name(format!("st2110-rx-{i}")).spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| receive_loop(&sh, &socket, leg))).is_err() {
                    sh.failed.store(true, Ordering::Relaxed);
                }
            });
            match spawned {
                Ok(h) => threads.push(h),
                Err(e) => {
                    shared.stop.store(true, Ordering::Relaxed);
                    for h in threads {
                        let _ = h.join();
                    }
                    return Err(NetError::Thread(e));
                }
            }
        }
        let mut rtcp_local = Vec::new();
        for (i, socket) in rtcp_sockets.into_iter().enumerate() {
            if let Ok(addr) = socket.local_addr() {
                rtcp_local.push(addr);
            }
            let sh = Arc::clone(&shared);
            let spawned = std::thread::Builder::new().name(format!("st2110-rtcp-{i}")).spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| rtcp_loop(&sh, &socket))).is_err() {
                    sh.failed.store(true, Ordering::Relaxed);
                }
            });
            match spawned {
                Ok(h) => threads.push(h),
                Err(e) => {
                    shared.stop.store(true, Ordering::Relaxed);
                    for h in threads {
                        let _ = h.join();
                    }
                    return Err(NetError::Thread(e));
                }
            }
        }
        Ok(Stream { shared, threads, local, rtcp_local })
    }

    /// The addresses the legs are bound to (a port 0 in the configuration becomes the real port).
    pub fn local_addrs(&self) -> &[SocketAddr] {
        &self.local
    }

    /// The addresses the RTCP sockets are bound to (only for legs with an `rtcp_port`).
    pub fn rtcp_addrs(&self) -> &[SocketAddr] {
        &self.rtcp_local
    }

    /// The estimate of the sender's media clock from its RTCP Sender Reports (V-07).
    pub fn clock_estimate(&self) -> Option<ClockEstimate> {
        lock(&self.shared.receiver).clock_estimate()
    }

    /// The sender's wall-clock time (nanoseconds since 1900) of an RTP timestamp, by that estimate.
    pub fn sender_time_ns(&self, rtp_timestamp: u32) -> Option<u128> {
        lock(&self.shared.receiver).sender_time_ns(rtp_timestamp)
    }

    /// The newest finished image, if one arrived since the last call.
    pub fn take_image(&self) -> Option<Image> {
        lock(&self.shared.latest).take()
    }

    pub fn stats(&self) -> StreamStats {
        StreamStats {
            receiver: lock(&self.shared.receiver).stats(),
            missed_by_consumer: self.shared.missed.load(Ordering::Relaxed),
            socket_errors: self.shared.socket_errors.load(Ordering::Relaxed),
            failed: self.shared.failed.load(Ordering::Relaxed),
            recv_buffer: usize::try_from(self.shared.recv_buffer.load(Ordering::Relaxed)).unwrap_or(0),
        }
    }

    /// Changes the Link Offset Delay of the running stream.
    pub fn set_link_offset_us(&self, link_offset_us: u64) {
        lock(&self.shared.receiver).set_link_offset_us(link_offset_us);
    }

    /// Stops the threads and waits for them.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for h in self.threads.drain(..) {
            let _ = h.join();
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Opens one leg's socket; returns it with the receive buffer size the kernel granted.
fn open(leg: &LegConfig) -> io::Result<(UdpSocket, usize)> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    // The kernel may grant less than asked (net.core.rmem_max); a stream still runs, and the
    // size granted is reported.
    let _ = socket.set_recv_buffer_size(RECV_BUFFER_BYTES);
    let granted = socket.recv_buffer_size().unwrap_or(0);
    socket.set_read_timeout(Some(POLL_INTERVAL))?;
    socket.bind(&SocketAddr::V4(SocketAddrV4::new(leg.address, leg.port)).into())?;
    if leg.address.is_multicast() {
        socket.join_multicast_v4(&leg.address, &leg.interface)?;
    }
    Ok((socket.into(), granted))
}

fn receive_loop(shared: &Shared, socket: &UdpSocket, leg: Leg) {
    let mut buf = vec![0u8; DATAGRAM_BUFFER];
    while !shared.stop.load(Ordering::Relaxed) {
        let got = socket.recv(&mut buf);
        let now = u64::try_from(shared.start.elapsed().as_micros()).unwrap_or(u64::MAX);
        let mut rx = lock(&shared.receiver);
        match got {
            Ok(n) => match buf.get(..n) {
                Some(datagram) => rx.push(leg, now, datagram),
                None => rx.poll(now),
            },
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {
                rx.poll(now);
            }
            Err(_) => {
                shared.socket_errors.fetch_add(1, Ordering::Relaxed);
                rx.poll(now);
                drop(rx);
                std::thread::sleep(Duration::from_millis(10)); // a broken socket must not spin the CPU
                continue;
            }
        }
        while let Some(image) = rx.pop() {
            if lock(&shared.latest).replace(image).is_some() {
                shared.missed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Reads the RTCP of a stream: small datagrams, so the receive timeout can be longer than the RTP one.
fn rtcp_loop(shared: &Shared, socket: &UdpSocket) {
    let mut buf = vec![0u8; 2048];
    while !shared.stop.load(Ordering::Relaxed) {
        match socket.recv(&mut buf) {
            Ok(n) => {
                if let Some(datagram) = buf.get(..n) {
                    lock(&shared.receiver).push_rtcp(datagram);
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(_) => {
                shared.socket_errors.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// The stream a receiver SDP describes: its video format and where each leg arrives (one `video`
/// section, or the two sections of an ST 2022-7 `DUP` pair). The SDP must pass the ST 2110 checks
/// of [`crate::validate`]; the connection of a section is its own `c=` line, else the session's.
/// `interface` is where the group is joined (`0.0.0.0`: the system chooses).
pub fn from_sdp(text: &str, interface: Ipv4Addr) -> Result<(VideoFormat, Vec<LegConfig>), Error> {
    let session = Session::parse(text)?;
    crate::validate::validate(&session)?;
    let mut format: Option<VideoFormat> = None;
    let mut legs = Vec::new();
    for m in session.media.iter().filter(|m| m.media == "video") {
        let pt: u8 = m.formats.first().and_then(|p| p.parse().ok()).ok_or(Error::Invalid("m= payload type"))?;
        let fmtp = m.fmtp(pt).ok_or(Error::Missing("a=fmtp"))?;
        let f = VideoFormat::from_fmtp(&fmtp)?;
        if format.as_ref().is_some_and(|first| *first != f) {
            return Err(Error::Invalid("the legs of a pair describe different video"));
        }
        format = Some(f);
        let conn = m.connections.first().or_else(|| session.connections.first()).ok_or(Error::Missing("c="))?;
        // `IN IP4 239.10.10.1/32`
        let addr = conn.split_whitespace().nth(2).and_then(|a| a.split('/').next()).and_then(|a| a.parse::<Ipv4Addr>().ok());
        let address = addr.ok_or_else(|| Error::Unsupported(format!("c={conn} (an IPv4 address is needed)")))?;
        // A `mediaclk:sender` stream is followed by its RTCP Sender Reports (RFC 3550: RTP port + 1).
        let rtcp_port = if matches!(m.mediaclk(), Ok(crate::sdp::MediaClock::Sender)) { m.port.checked_add(1) } else { None };
        legs.push(LegConfig { address, port: m.port, interface, rtcp_port });
    }
    let format = format.ok_or(Error::Missing("a video media section"))?;
    if legs.is_empty() || legs.len() > 2 {
        return Err(Error::Unsupported(format!("{} video sections", legs.len())));
    }
    Ok((format, legs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Packetizer;
    use crate::video::{Colorimetry, Depth, FrameRate, Sampling};

    fn format() -> VideoFormat {
        VideoFormat::progressive(Sampling::YCbCr422, Depth::D10, 64, 16, FrameRate::new(50, 1).unwrap(), Colorimetry::Bt709)
    }

    fn loopback() -> LegConfig {
        LegConfig { address: Ipv4Addr::LOCALHOST, port: 0, interface: Ipv4Addr::UNSPECIFIED, rtcp_port: None }
    }

    /// `n` consecutive images of one stream (one packetizer: the sequence numbers run on).
    fn frames(n: u32) -> Vec<(Vec<Vec<u8>>, Vec<u8>)> {
        let mut p = Packetizer::new(format(), 96, 7, 1000).unwrap();
        (0..n)
            .map(|seed| {
                let image: Vec<u8> = (0..p.image_len(false)).map(|b| (b as u32).wrapping_mul(13).wrapping_add(seed) as u8).collect();
                let mut packets = Vec::new();
                p.packetize(&image, seed * 1800, false, |d| packets.push(d.to_vec())).unwrap();
                (packets, image)
            })
            .collect()
    }

    fn frame(seed: u32) -> (Vec<Vec<u8>>, Vec<u8>) {
        frames(seed + 1).remove(seed as usize)
    }

    fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
        for _ in 0..500 {
            if let Some(v) = f() {
                return Some(v);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn an_image_sent_over_udp_arrives_bit_exact() {
        let stream = Stream::start(format(), &[loopback()], 2_000).unwrap();
        let to = stream.local_addrs()[0];
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (packets, image) = frame(1);
        for d in &packets {
            tx.send_to(d, to).unwrap();
        }
        let got = wait_for(|| stream.take_image()).expect("an image");
        assert!(got.complete);
        assert_eq!(got.data, image);
        let s = stream.stats();
        assert_eq!((s.receiver.lost, s.receiver.images, s.failed, s.socket_errors), (0, 1, false, 0));
        assert!(s.recv_buffer > 0);
        stream.stop();
    }

    #[test]
    fn two_legs_fill_each_others_losses_and_a_slow_consumer_sees_the_newest_image() {
        let stream = Stream::start(format(), &[loopback(), loopback()], 20_000).unwrap();
        let (a, b) = (stream.local_addrs()[0], stream.local_addrs()[1]);
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut last = Vec::new();
        for (packets, image) in frames(3) {
            for (i, d) in packets.iter().enumerate() {
                if i % 2 == 0 {
                    tx.send_to(d, a).unwrap(); // the primary leg lacks every second packet
                }
                if i % 2 == 1 || i % 4 == 0 {
                    tx.send_to(d, b).unwrap(); // the secondary leg lacks every other one
                }
            }
            last = image;
        }
        let ok = wait_for(|| (stream.stats().receiver.images == 3).then_some(()));
        assert!(ok.is_some(), "{:?}", stream.stats());
        let got = stream.take_image().expect("the newest image");
        assert!(got.complete && got.data == last);
        assert!(stream.take_image().is_none());
        let s = stream.stats();
        assert_eq!((s.receiver.lost, s.missed_by_consumer), (0, 2), "{s:?}");
        assert!(s.receiver.delivered[0] > 0 && s.receiver.delivered[1] > 0);
    }

    #[test]
    fn a_quiet_network_still_gives_up_a_gap_and_garbage_does_no_harm() {
        let stream = Stream::start(format(), &[loopback()], 5_000).unwrap();
        let to = stream.local_addrs()[0];
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        tx.send_to(&[1, 2, 3], to).unwrap();
        let (packets, _) = frame(5);
        tx.send_to(&packets[0], to).unwrap();
        for d in packets.iter().skip(2) {
            tx.send_to(d, to).unwrap(); // packet 1 never comes; nothing else is sent afterwards
        }
        let got = wait_for(|| stream.take_image()).expect("the gap is given up after the delay, without more traffic");
        assert!(!got.complete);
        let s = stream.stats();
        assert_eq!((s.receiver.lost, s.receiver.malformed, s.failed), (1, 1, false));
    }

    const SDP: &str = "v=0\r\no=- 1 1 IN IP4 192.0.2.1\r\ns=cam\r\nt=0 0\r\n\
m=video 5004 RTP/AVP 96\r\nc=IN IP4 239.10.10.1/32\r\na=source-filter: incl IN IP4 239.10.10.1 192.0.2.1\r\n\
a=rtpmap:96 raw/90000\r\n\
a=fmtp:96 sampling=YCbCr-4:2:2; width=64; height=16; exactframerate=50; depth=10; TCS=SDR; colorimetry=BT709; PM=2110GPM; SSN=ST2110-20:2017; TP=2110TPN\r\n\
a=ts-refclk:ptp=IEEE1588-2008:00-00-00-FF-FE-00-00-01:127\r\na=mediaclk:direct=0\r\n";

    #[test]
    fn an_sdp_gives_the_format_and_the_leg() {
        let (f, legs) = from_sdp(SDP, Ipv4Addr::UNSPECIFIED).unwrap();
        assert_eq!((f.width, f.height), (64, 16));
        assert_eq!(legs, vec![LegConfig { address: Ipv4Addr::new(239, 10, 10, 1), port: 5004, interface: Ipv4Addr::UNSPECIFIED, rtcp_port: None }]);
        assert!(from_sdp("v=0\r\n", Ipv4Addr::UNSPECIFIED).is_err());
        assert!(from_sdp(&SDP.replace("239.10.10.1/32", "ff02::1/32"), Ipv4Addr::UNSPECIFIED).is_err());
    }

    #[test]
    fn sender_reports_over_udp_give_the_clock_estimate() {
        use crate::rtcp::{SenderReport, write_sender_report};
        let with_rtcp = LegConfig { rtcp_port: Some(0), ..loopback() };
        let stream = Stream::start(format(), &[with_rtcp], 2_000).unwrap();
        assert_eq!((stream.rtcp_addrs().len(), stream.clock_estimate()), (1, None));
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        // the RTP stream (SSRC 7) names the SSRC; a report of another SSRC is ignored
        tx.send_to(&frame(0).0[0], stream.local_addrs()[0]).unwrap();
        wait_for(|| (stream.stats().receiver.received[0] == 1).then_some(())).expect("the packet");
        let ntp = |s: u64| (3_900_000_000 + s) << 32;
        for s in 0..3u64 {
            let sr = SenderReport { ssrc: 7, ntp: ntp(s), rtp_timestamp: (s * 90_000) as u32, packet_count: 1, octet_count: 1 };
            tx.send_to(&write_sender_report(&sr), stream.rtcp_addrs()[0]).unwrap();
        }
        tx.send_to(&write_sender_report(&SenderReport { ssrc: 8, ntp: ntp(9), rtp_timestamp: 5, packet_count: 0, octet_count: 0 }), stream.rtcp_addrs()[0])
            .unwrap();
        tx.send_to(&[9, 9], stream.rtcp_addrs()[0]).unwrap();
        wait_for(|| (stream.stats().receiver.rtcp_reports == 3 && stream.stats().receiver.rtcp_ignored == 2).then_some(())).expect("the reports");
        let est = stream.clock_estimate().unwrap();
        assert!(est.settled && est.drift_ppb.abs() < 50, "{est:?}");
        let t = stream.sender_time_ns(90_000 * 3).unwrap();
        assert!(t.abs_diff(3_900_000_003u128 * 1_000_000_000) < 1_000, "{t}");
        assert!(!stream.stats().failed);
    }

    #[test]
    fn a_sender_clock_sdp_opens_the_rtcp_port() {
        let sender = SDP
            .replace("mediaclk:direct=0", "mediaclk:sender")
            .replace("ts-refclk:ptp=IEEE1588-2008:00-00-00-FF-FE-00-00-01:127", "ts-refclk:localmac=00-11-22-33-44-55");
        let (_, legs) = from_sdp(&sender, Ipv4Addr::UNSPECIFIED).unwrap();
        assert_eq!(legs[0].rtcp_port, Some(5005));
        assert_eq!(from_sdp(SDP, Ipv4Addr::UNSPECIFIED).unwrap().1[0].rtcp_port, None);
    }

    #[test]
    fn a_bad_configuration_is_an_error_not_a_thread() {
        assert!(matches!(Stream::start(format(), &[], 1_000), Err(NetError::Legs(0))));
        assert!(matches!(Stream::start(format(), &[loopback(); 3], 1_000), Err(NetError::Legs(3))));
        let taken = UdpSocket::bind("127.0.0.1:0").unwrap();
        // SO_REUSEADDR lets a second socket share the port for multicast; an address that is not
        // ours cannot be bound at all
        let not_ours =
            LegConfig { address: Ipv4Addr::new(203, 0, 113, 7), port: taken.local_addr().unwrap().port(), interface: Ipv4Addr::UNSPECIFIED, rtcp_port: None };
        assert!(matches!(Stream::start(format(), &[not_ours], 1_000), Err(NetError::Socket { leg: 0, .. })));
    }
}
