//! ALSA sequencer System Announce: which MIDI ports and clients come and go (L5).
//!
//! The sequencer sends a `PortStart`, `PortExit`, `ClientStart` or `ClientExit` event from its
//! announce port (0:1) to every client that subscribed to it. This crate is the one place that
//! knows how to subscribe and how to read those events, so the control surface reader
//! (`cfa4-surface`) and the timecode client (`cfa4-tcsync-io`, which still has no hot-plug and
//! moves over in its own project) do not each carry a copy (CFA4-CONTROL-SURFACE-001 plan, D-2;
//! ADR 0012, Consequences).
//!
//! The decision from an event is [`classify`], a plain function with no ALSA handle, so it is
//! tested without a sequencer. [`subscribe`] and [`from_event`] are the only ALSA calls.
//! An event of another kind, or one without an address, is `None`, never an error or a panic.

use std::collections::HashMap;

use alsa::seq::{Addr, Event, EventType, PortSubscribe, Seq};

/// A sequencer port address (`client:port`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PortAddr {
    pub client: i32,
    pub port: i32,
}

impl From<Addr> for PortAddr {
    fn from(a: Addr) -> Self {
        Self { client: a.client, port: a.port }
    }
}

impl From<PortAddr> for Addr {
    fn from(a: PortAddr) -> Self {
        Self { client: a.client, port: a.port }
    }
}

/// What the System Announce port told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announce {
    /// A port appeared: look at it, and subscribe if it is a controller.
    PortStart(PortAddr),
    /// A port went away: forget it.
    PortExit(PortAddr),
    /// A client appeared (its ports follow as `PortStart`).
    ClientStart(i32),
    /// A client went away: forget every port it had, even if the `PortExit` events were lost.
    ClientExit(i32),
}

/// The announcement an event type and its address mean, if any.
pub fn classify(kind: EventType, addr: Option<PortAddr>) -> Option<Announce> {
    let addr = addr?;
    match kind {
        EventType::PortStart => Some(Announce::PortStart(addr)),
        EventType::PortExit => Some(Announce::PortExit(addr)),
        EventType::ClientStart => Some(Announce::ClientStart(addr.client)),
        EventType::ClientExit => Some(Announce::ClientExit(addr.client)),
        _ => None,
    }
}

/// The announcement a sequencer event carries, if it is one.
pub fn from_event(ev: &mut Event<'_>) -> Option<Announce> {
    let addr = ev.get_data::<Addr>().map(PortAddr::from);
    classify(ev.get_type(), addr)
}

/// Subscribes `dest` (a port of this client) to the System Announce port. `false` when the
/// sequencer refuses; the caller then runs without hot-plug (a rescan still works).
pub fn subscribe(seq: &Seq, dest: PortAddr) -> bool {
    let Ok(sub) = PortSubscribe::empty() else { return false };
    sub.set_sender(Addr::system_announce());
    sub.set_dest(dest.into());
    seq.subscribe_port(&sub).is_ok()
}

/// Removes every port of `client` from a table keyed by port address and returns how many were
/// removed. A `ClientExit` is enough to drop a controller even when its `PortExit` was lost.
pub fn forget_client<V>(table: &mut HashMap<(i32, i32), V>, client: i32) -> usize {
    let before = table.len();
    table.retain(|(c, _), _| *c != client);
    before - table.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: PortAddr = PortAddr { client: 24, port: 0 };

    #[test]
    fn the_four_announcements_are_told_apart() {
        assert_eq!(classify(EventType::PortStart, Some(P)), Some(Announce::PortStart(P)));
        assert_eq!(classify(EventType::PortExit, Some(P)), Some(Announce::PortExit(P)));
        assert_eq!(classify(EventType::ClientStart, Some(P)), Some(Announce::ClientStart(24)));
        assert_eq!(classify(EventType::ClientExit, Some(P)), Some(Announce::ClientExit(24)));
    }

    #[test]
    fn anything_else_or_without_an_address_is_not_an_announcement() {
        assert_eq!(classify(EventType::Noteon, Some(P)), None);
        assert_eq!(classify(EventType::PortSubscribed, Some(P)), None);
        assert_eq!(classify(EventType::PortStart, None), None);
    }

    #[test]
    fn a_client_exit_drops_all_its_ports_and_only_those() {
        let mut t: HashMap<(i32, i32), &str> = HashMap::new();
        t.insert((24, 0), "a");
        t.insert((24, 1), "b");
        t.insert((25, 0), "c");
        assert_eq!(forget_client(&mut t, 24), 2);
        assert_eq!(t.len(), 1);
        assert!(t.contains_key(&(25, 0)));
        assert_eq!(forget_client(&mut t, 24), 0);
    }

    #[test]
    fn port_addresses_convert_both_ways() {
        let a: Addr = P.into();
        assert_eq!(PortAddr::from(a), P);
    }
}
