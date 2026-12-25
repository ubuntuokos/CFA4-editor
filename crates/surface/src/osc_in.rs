//! The OSC source: one UDP socket that reads OSC messages from control apps and turns them into
//! the same [`SurfaceInput`]s every other source gives (CFA4-CONTROL-SURFACE-001 F-OSC, plan 1.1 D-5).
//!
//! **Off unless started, and loopback unless a list says otherwise.** [`OscConfig::localhost`] binds
//! `127.0.0.1` and takes packets from this machine only. [`OscConfig::lan`] binds every interface
//! but takes packets only from the addresses in its list (loopback is not implied); an empty list is
//! refused. Whether the user may switch the LAN mode on is decided outside this file (a
//! `human_only` GUI gesture, F-OSC-4); this file only enforces what it was given. A packet from any
//! other address is dropped and counted ([`OscStats::rejected`]) before it is parsed.
//!
//! There is no mapping engine here. The address of a message is the control
//! ([`ControlId::Osc`]), the device is the sender's IP address (`net:osc:<ip>`, so assignments
//! survive the app's changing source port) and the first argument says what it is:
//!
//! | argument | input |
//! |---|---|
//! | none | a click: press, then release |
//! | `T`, `F`, `i` | a button, pressed when `T` or a non-zero integer |
//! | `f` | an absolute value, `0.0..=1.0` as 14 bits (clamped) |
//!
//! Anything else (a string, a blob, a nil, a NaN) is counted in [`OscStats::ignored`]. The reading
//! thread never ends because of a packet: a malformed one is counted in [`OscStats::malformed`] and
//! the next one is read (R2.4, R2.5).

use crate::lane::{self, LaneOut, Queued};
use cfa4_surface_model::osc::{self, MAX_PACKET, OscArg, OscMessage};
use cfa4_surface_model::{ControlId, DeviceId, MonoNs, SurfaceInput, SurfaceProtocol};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How the socket is bound and who may send to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OscConfig {
    pub port: u16,
    /// `None`: `127.0.0.1` and this machine only. `Some(list)`: every interface, only these senders.
    pub lan: Option<Vec<IpAddr>>,
}

impl OscConfig {
    /// This machine only (the default of the OSC page).
    #[must_use]
    pub fn localhost(port: u16) -> Self {
        Self { port, lan: None }
    }

    /// The local network, from the listed addresses only.
    #[must_use]
    pub fn lan(port: u16, allow: Vec<IpAddr>) -> Self {
        Self { port, lan: Some(allow) }
    }

    fn bind_addr(&self) -> SocketAddr {
        let ip = if self.lan.is_some() { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        SocketAddr::new(IpAddr::V4(ip), self.port)
    }

    fn allows(&self, from: IpAddr) -> bool {
        match &self.lan {
            None => from.is_loopback(),
            Some(list) => list.contains(&from),
        }
    }
}

/// What the source counted, for `surface.state` (nothing here is silent).
#[derive(Debug, Default)]
pub struct OscStats {
    /// Datagrams read.
    pub packets: AtomicU64,
    /// Messages turned into inputs.
    pub messages: AtomicU64,
    /// Datagrams from an address the config does not allow (dropped before parsing).
    pub rejected: AtomicU64,
    /// Datagrams that were not a well-formed OSC packet.
    pub malformed: AtomicU64,
    /// Well-formed messages whose first argument is of no use as a control (a string, a nil...).
    pub ignored: AtomicU64,
}

/// A message as the inputs it stands for; `None` for one that stands for nothing.
#[must_use]
pub fn inputs(message: &OscMessage) -> Option<Vec<SurfaceInput>> {
    let path = &message.address;
    if !path.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let control = ControlId::Osc { path: path.clone() };
    let button = |pressed| SurfaceInput::Button { control: control.clone(), pressed };
    match message.args.first() {
        None => Some(vec![button(true), button(false)]),
        Some(OscArg::Bool(b)) => Some(vec![button(*b)]),
        Some(OscArg::Int(i)) => Some(vec![button(*i != 0)]),
        Some(OscArg::Float(f)) if f.is_finite() => {
            let value = (f64::from(f.clamp(0.0, 1.0)) * 16383.0).round();
            // `value` is within 0..=16383 after the clamp
            Some(vec![SurfaceInput::Absolute { control, value: value as u16, bits: 14 }])
        }
        Some(_) => None,
    }
}

/// The device of a sender: its IP address.
fn device_of(ip: IpAddr) -> DeviceId {
    DeviceId::net(SurfaceProtocol::Osc, &ip.to_string())
}

/// The reading thread, its lane and the counters.
pub struct OscReader {
    lane: LaneOut,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    stats: Arc<OscStats>,
    local: SocketAddr,
    socket: UdpSocket,
    peers: Arc<Mutex<HashMap<String, SocketAddr>>>,
}

impl OscReader {
    /// Binds the socket and starts reading.
    ///
    /// # Errors
    /// Text that says why: a LAN config with an empty list, a port in use or not allowed, a socket
    /// that cannot be cloned or a thread that cannot start.
    pub fn start(config: OscConfig) -> Result<Self, String> {
        if config.lan.as_ref().is_some_and(Vec::is_empty) {
            return Err("OSC: the LAN mode needs at least one allowed address".into());
        }
        let socket = UdpSocket::bind(config.bind_addr()).map_err(|e| format!("OSC: cannot bind {}: {e}", config.bind_addr()))?;
        socket.set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| format!("OSC: {e}"))?;
        let local = socket.local_addr().map_err(|e| format!("OSC: {e}"))?;
        let reader_socket = socket.try_clone().map_err(|e| format!("OSC: {e}"))?;
        let (tx, lane) = lane::lane();
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(OscStats::default());
        let peers: Arc<Mutex<HashMap<String, SocketAddr>>> = Arc::default();
        let thread = std::thread::Builder::new()
            .name("cfa4-surface-osc".into())
            .spawn({
                let (stop, stats, peers) = (stop.clone(), stats.clone(), peers.clone());
                move || run(&reader_socket, &config, &tx, &stop, &stats, &peers)
            })
            .map_err(|e| format!("OSC: cannot start the reading thread ({e})"))?;
        Ok(Self { lane, stop, thread: Some(thread), stats, local, socket, peers })
    }

    /// The address the socket is bound to (the real port when 0 was asked for).
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// Waiting inputs, oldest first.
    #[must_use]
    pub fn drain(&self) -> Vec<Queued> {
        self.lane.drain()
    }

    #[must_use]
    pub fn stats(&self) -> &OscStats {
        &self.stats
    }

    /// Whether the thread still runs.
    #[must_use]
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Sends a message back to the last address `device` sent from (the feedback to a client).
    ///
    /// # Errors
    /// Text when the device never sent, or the message cannot be written or sent.
    pub fn send(&self, device: &DeviceId, message: &OscMessage) -> Result<(), String> {
        let to =
            self.peers.lock().unwrap_or_else(|e| e.into_inner()).get(&device.0).copied().ok_or_else(|| format!("OSC: {device} has not sent anything yet"))?;
        let bytes = osc::encode(message).map_err(|e| e.to_string())?;
        self.socket.send_to(&bytes, to).map(|_| ()).map_err(|e| format!("OSC: {e}"))
    }
}

impl Drop for OscReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(socket: &UdpSocket, config: &OscConfig, tx: &lane::LaneIn, stop: &AtomicBool, stats: &OscStats, peers: &Mutex<HashMap<String, SocketAddr>>) {
    let started = Instant::now();
    let mut buf = vec![0u8; MAX_PACKET + 1];
    while !stop.load(Ordering::Relaxed) {
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(got) => got,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => continue,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(10)); // a socket error is not a reason to stop or to spin
                continue;
            }
        };
        stats.packets.fetch_add(1, Ordering::Relaxed);
        if !config.allows(from.ip()) {
            stats.rejected.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let at = MonoNs(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
        let bytes = buf.get(..n).unwrap_or_default();
        // a bug in the parser or the mapping must cost one packet, never the thread (R2.5)
        let handled = catch_unwind(AssertUnwindSafe(|| handle(bytes, from, at, tx, stats, peers)));
        if handled.is_err() {
            stats.malformed.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn handle(bytes: &[u8], from: SocketAddr, at: MonoNs, tx: &lane::LaneIn, stats: &OscStats, peers: &Mutex<HashMap<String, SocketAddr>>) {
    let Ok(packet) = osc::decode(bytes) else {
        stats.malformed.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let device = device_of(from.ip());
    peers.lock().unwrap_or_else(|e| e.into_inner()).insert(device.0.clone(), from);
    for message in packet.messages() {
        match inputs(message) {
            Some(list) => {
                stats.messages.fetch_add(1, Ordering::Relaxed);
                for input in list {
                    tx.push(device.clone(), at, input, Vec::new());
                }
            }
            None => {
                stats.ignored.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_surface_model::osc::OscMessage;

    fn message(address: &str, args: Vec<OscArg>) -> OscMessage {
        OscMessage { address: address.into(), args }
    }

    fn send(to: SocketAddr, bytes: &[u8]) {
        UdpSocket::bind("127.0.0.1:0").unwrap().send_to(bytes, to).unwrap();
    }

    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
        for _ in 0..100 {
            if let Some(v) = f() {
                return Some(v);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    #[test]
    fn the_first_argument_decides_what_a_message_is() {
        let control = ControlId::Osc { path: "/cfa4/x".into() };
        let press = |p| SurfaceInput::Button { control: control.clone(), pressed: p };
        assert_eq!(inputs(&message("/cfa4/x", vec![])), Some(vec![press(true), press(false)]));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Bool(false)])), Some(vec![press(false)]));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Int(7)])), Some(vec![press(true)]));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Int(0)])), Some(vec![press(false)]));
        let abs = |v| Some(vec![SurfaceInput::Absolute { control: control.clone(), value: v, bits: 14 }]);
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Float(0.0)])), abs(0));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Float(1.0)])), abs(16383));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Float(7.5)])), abs(16383));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Float(-3.0)])), abs(0));
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Float(f32::NAN)])), None);
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Str("a".into())])), None);
        assert_eq!(inputs(&message("/cfa4/x", vec![OscArg::Nil])), None);
        assert_eq!(inputs(&message("/cfa4/ü", vec![])), None, "only plain ASCII addresses are controls");
        assert_eq!(inputs(&message("/cfa4/a b", vec![])), None);
    }

    #[test]
    fn a_message_to_localhost_arrives_as_a_surface_input_of_the_sender() {
        let reader = OscReader::start(OscConfig::localhost(0)).unwrap();
        assert!(reader.local_addr().ip().is_loopback());
        let m = message("/cfa4/playback/toggle", vec![OscArg::Int(1)]);
        send(reader.local_addr(), &osc::encode(&m).unwrap());
        let got = wait(|| Some(reader.drain()).filter(|v| !v.is_empty())).expect("an input");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].device.0, "net:osc:127.0.0.1");
        assert_eq!(got[0].input, SurfaceInput::Button { control: ControlId::Osc { path: "/cfa4/playback/toggle".into() }, pressed: true });
        assert_eq!(reader.stats().messages.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn garbage_is_counted_and_the_next_packet_still_works() {
        let reader = OscReader::start(OscConfig::localhost(0)).unwrap();
        for junk in [&b""[..], b"hello", b"/a\0\0,i\0\0\0\0", &[0xff; 64][..], &vec![b'/'; MAX_PACKET + 10][..]] {
            send(reader.local_addr(), junk);
        }
        send(reader.local_addr(), &osc::encode(&message("/ok", vec![])).unwrap());
        let got = wait(|| Some(reader.drain()).filter(|v| !v.is_empty())).expect("the good packet");
        assert_eq!(got.len(), 2, "press and release");
        assert!(reader.running());
        assert!(reader.stats().malformed.load(Ordering::Relaxed) >= 4, "{:?}", reader.stats());
    }

    #[test]
    fn the_lan_mode_takes_only_listed_senders_and_is_refused_with_an_empty_list() {
        assert!(OscReader::start(OscConfig::lan(0, vec![])).is_err());
        let stranger = OscReader::start(OscConfig::lan(0, vec!["192.0.2.1".parse().unwrap()])).unwrap();
        let port = stranger.local_addr().port();
        send(SocketAddr::from(([127, 0, 0, 1], port)), &osc::encode(&message("/x", vec![])).unwrap());
        assert!(wait(|| (stranger.stats().rejected.load(Ordering::Relaxed) == 1).then_some(())).is_some());
        assert!(stranger.drain().is_empty());
        let friend = OscReader::start(OscConfig::lan(0, vec!["127.0.0.1".parse().unwrap()])).unwrap();
        send(SocketAddr::from(([127, 0, 0, 1], friend.local_addr().port())), &osc::encode(&message("/x", vec![])).unwrap());
        assert!(wait(|| Some(friend.drain()).filter(|v| !v.is_empty())).is_some());
    }

    #[test]
    fn a_reply_goes_to_the_address_the_device_sent_from() {
        let reader = OscReader::start(OscConfig::localhost(0)).unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let device = DeviceId::net(SurfaceProtocol::Osc, "127.0.0.1");
        assert!(reader.send(&device, &message("/fb", vec![])).is_err(), "nothing sent yet");
        client.send_to(&osc::encode(&message("/hi", vec![OscArg::Int(1)])).unwrap(), reader.local_addr()).unwrap();
        wait(|| Some(reader.drain()).filter(|v| !v.is_empty())).unwrap();
        reader.send(&device, &message("/cfa4/feedback/play", vec![OscArg::Float(0.5)])).unwrap();
        let mut buf = [0u8; 256];
        let n = client.recv(&mut buf).unwrap();
        let back = osc::decode(&buf[..n]).unwrap();
        assert_eq!(back.messages()[0].address, "/cfa4/feedback/play");
    }

    #[test]
    fn dropping_the_reader_stops_the_thread() {
        let reader = OscReader::start(OscConfig::localhost(0)).unwrap();
        drop(reader); // joins; a hang here would be the failure
    }
}
