//! MIDI feedback to controllers (F1b-B; ADR 0012 decision 2, spec 9.6 and 9.7).
//!
//! [`MidiWriter`] is the sending half of the MIDI surface: its own sequencer client (named like the
//! reader, so discovery skips it, D7) on its own thread. [`MidiWriter::send`] never blocks: a full
//! queue counts a drop. The thread finds the writable port of a device by the same device id the
//! reader gives (`midi:<client>:<port>`), keeps that table up to date from the System Announce port
//! ([`cfa4_alsa_announce`]), and addresses each message to the port directly, so there is nothing to
//! subscribe or unsubscribe when a controller is plugged in or out. A message for a device that is
//! not there is counted (`offline`) and dropped; the feedback gate (`cfa4_surface_model::midi_out`) sends the whole
//! state again when the device returns.
//!
//! What to send, how often, and what counts as an echo is `cfa4_surface_model::midi_out`, with no I/O.

use crate::midi;
use alsa::Direction;
use alsa::seq::{Addr, Event, MidiEvent, PortCap, PortType, Seq};
use cfa4_alsa_announce::Announce;
use cfa4_surface_model::DeviceId;
use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Batches waiting for the thread. A full queue drops the new batch and counts it.
/// One MIDI message (status and data bytes, no framing).
pub type Msg = Vec<u8>;

const QUEUE: usize = 1024;
/// How often the thread looks at the announce port and at its stop flag when nothing is queued.
const IDLE_MS: u64 = 10;
/// A SysEx longer than this is not sent (a profile's own message is a few bytes).
const MAX_MSG: usize = 1024;

/// What the writer counted since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriterStats {
    /// Messages handed to the sequencer.
    pub sent: u64,
    /// Batches refused because the queue was full.
    pub dropped: u64,
    /// Messages for a device that has no writable port now.
    pub offline: u64,
    /// Messages the sequencer or the encoder refused.
    pub errors: u64,
}

#[derive(Default)]
struct Counters {
    sent: AtomicU64,
    dropped: AtomicU64,
    offline: AtomicU64,
    errors: AtomicU64,
}

struct Batch {
    device: DeviceId,
    msgs: Vec<Msg>,
}

/// The sending thread and its queue.
pub struct MidiWriter {
    tx: SyncSender<Batch>,
    online: Arc<Mutex<HashSet<DeviceId>>>,
    counters: Arc<Counters>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MidiWriter {
    /// Opens the sequencer and starts the thread; an error when there is no ALSA sequencer.
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = sync_channel::<Batch>(QUEUE);
        let (ready_tx, ready_rx) = sync_channel::<Result<(), String>>(1);
        let online = Arc::new(Mutex::new(HashSet::new()));
        let counters = Arc::new(Counters::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (o, c, s) = (online.clone(), counters.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("cfa4-surface-midi-out".into())
            .spawn(move || {
                // R2.5: a panic ends this thread, never the process; the owner sees `running() == false`
                let _ = std::panic::catch_unwind(AssertUnwindSafe(|| run(&rx, &o, &c, &s, &ready_tx)));
            })
            .map_err(|e| format!("MIDI out: cannot start the sending thread ({e})"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self { tx, online, counters, stop, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("MIDI out: the sending thread ended before it started".into())
            }
        }
    }

    /// Queues messages for a device. `false` when the queue was full (counted as dropped).
    pub fn send(&self, device: &DeviceId, msgs: Vec<Msg>) -> bool {
        if msgs.is_empty() {
            return true;
        }
        match self.tx.try_send(Batch { device: device.clone(), msgs }) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                self.counters.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// Devices that have a writable port now.
    pub fn online(&self) -> HashSet<DeviceId> {
        self.online.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    pub fn stats(&self) -> WriterStats {
        let c = &self.counters;
        WriterStats {
            sent: c.sent.load(Ordering::Relaxed),
            dropped: c.dropped.load(Ordering::Relaxed),
            offline: c.offline.load(Ordering::Relaxed),
            errors: c.errors.load(Ordering::Relaxed),
        }
    }

    /// Whether the thread still runs.
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for MidiWriter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The writable ports now, by the id the reader uses.
fn scan(seq: &Seq, own: i32) -> HashMap<DeviceId, Addr> {
    let mut out = HashMap::new();
    for p in midi::all_ports(seq) {
        if p.writable && p.client != 0 && p.client != own && p.client_name != "Midi Through" && !midi::is_own_client(&p.client_name) {
            out.insert(midi::info(&p).device, Addr { client: p.client, port: p.port });
        }
    }
    out
}

fn publish(online: &Mutex<HashSet<DeviceId>>, ports: &HashMap<DeviceId, Addr>) {
    *online.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = ports.keys().cloned().collect();
}

fn run(rx: &Receiver<Batch>, online: &Mutex<HashSet<DeviceId>>, counters: &Counters, stop: &AtomicBool, ready: &SyncSender<Result<(), String>>) {
    let opened = (|| {
        let seq = Seq::open(None, Some(Direction::Playback), true).map_err(|e| format!("MIDI out: no ALSA sequencer ({e})"))?;
        let _ = seq.set_client_name(c"CFA4 Surfaces");
        // one port that sends (feedback) and one that hears the announce port; the same port serves both
        let port = seq
            .create_simple_port(c"Feedback", PortCap::READ | PortCap::WRITE, PortType::MIDI_GENERIC | PortType::APPLICATION)
            .map_err(|e| format!("MIDI out: cannot create the output port ({e})"))?;
        let own = seq.client_id().map_err(|e| format!("MIDI out: no client id ({e})"))?;
        let enc = MidiEvent::new(MAX_MSG as u32).map_err(|e| format!("MIDI out: no event encoder ({e})"))?;
        Ok::<_, String>((seq, port, own, enc))
    })();
    let (seq, port, own, mut enc) = match opened {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    cfa4_alsa_announce::subscribe(&seq, cfa4_alsa_announce::PortAddr { client: own, port });
    let mut ports = scan(&seq, own);
    publish(online, &ports);
    let _ = ready.send(Ok(()));
    let mut input = seq.input();
    while !stop.load(Ordering::Relaxed) {
        // announce events: refresh the table; the table is small, a rescan is simplest and always right
        let mut changed = false;
        while input.event_input_pending(true).unwrap_or(0) > 0 {
            let Ok(mut ev) = input.event_input() else { break };
            if let Some(a) = cfa4_alsa_announce::from_event(&mut ev) {
                changed |= !matches!(a, Announce::ClientStart(_));
            }
        }
        if changed {
            ports = scan(&seq, own);
            publish(online, &ports);
        }
        match rx.recv_timeout(Duration::from_millis(IDLE_MS)) {
            Ok(batch) => deliver(&seq, port, &mut enc, &ports, &batch, counters),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn deliver(seq: &Seq, port: i32, enc: &mut MidiEvent, ports: &HashMap<DeviceId, Addr>, batch: &Batch, counters: &Counters) {
    let Some(dest) = ports.get(&batch.device).copied() else {
        counters.offline.fetch_add(u64::try_from(batch.msgs.len()).unwrap_or(u64::MAX), Ordering::Relaxed);
        return;
    };
    for msg in &batch.msgs {
        if msg.is_empty() || msg.len() > MAX_MSG {
            counters.errors.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let sent = match enc.encode(msg) {
            Ok((_, Some(mut ev))) => send_event(seq, port, dest, &mut ev),
            _ => false,
        };
        counters.sent.fetch_add(u64::from(sent), Ordering::Relaxed);
        counters.errors.fetch_add(u64::from(!sent), Ordering::Relaxed);
    }
    let _ = seq.drain_output();
}

fn send_event(seq: &Seq, port: i32, dest: Addr, ev: &mut Event<'_>) -> bool {
    ev.set_source(port);
    ev.set_dest(dest);
    ev.set_direct();
    seq.event_output_direct(ev).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a container without `/dev/snd/seq` starting is an error; on a desktop the writer runs,
    /// drops nothing it should send, and stops when dropped. Never a panic, never a hang.
    #[test]
    fn start_send_and_stop() {
        match MidiWriter::start() {
            Ok(w) => {
                assert!(w.running());
                let ghost = DeviceId("midi:no such controller:0".into());
                assert!(w.send(&ghost, vec![vec![0x90, 60, 127]]));
                assert!(w.send(&ghost, Vec::new()), "nothing to send is not a drop");
                for _ in 0..50 {
                    if w.stats().offline == 1 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                assert_eq!(w.stats().offline, 1, "a message for a device that is not there is counted, not sent");
                assert_eq!(w.stats().sent, 0);
                assert!(!w.online().contains(&ghost));
                drop(w);
            }
            Err(e) => assert!(e.contains("ALSA sequencer"), "{e}"),
        }
    }

    #[test]
    fn a_full_queue_counts_a_drop_and_never_blocks() {
        let (tx, _rx) = sync_channel::<Batch>(1);
        let w = MidiWriter { tx, online: Arc::default(), counters: Arc::default(), stop: Arc::default(), thread: None };
        let d = DeviceId("midi:x:0".into());
        assert!(w.send(&d, vec![vec![0xf8]]));
        assert!(!w.send(&d, vec![vec![0xf8]]));
        assert_eq!(w.stats().dropped, 1);
        assert!(!w.running());
    }

    #[test]
    fn the_writer_client_is_skipped_by_discovery() {
        assert!(midi::is_own_client("CFA4 Surfaces"));
    }
}
