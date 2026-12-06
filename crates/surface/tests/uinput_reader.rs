//! CFA4-CONTROL-SURFACE-GESTURE-001 MG7 E8: the reading side of the local, optional
//! virtual-mouse test (plan 3.11, 9.7, chapter 5 P12; decisions 6/13, 6/24; owner decision D12).
//!
//! Ignored: it runs only from `python/tests/test_uinput_pointer.py` (`CFA4_UINPUT=1`), which
//! makes the virtual mouse and passes its node in `CFA4_UINPUT_NODE`. It reads that node with
//! the product's L5 reader, the same `PointerReader` the lane uses; the product itself never
//! makes events (GDR-23). Without the variable it returns at once.

use std::path::Path;
use std::time::{Duration, Instant};

use cfa4_surface::pointer_reader::{CodeFilter, PointerReader, StartError};
use cfa4_surface_model::{DeviceId, DeviceKey, KeyAnchor};

const BTN_LEFT: u16 = 0x110;
const BTN_SIDE: u16 = 0x113;
const BTN_TRIGGER_HAPPY1: u16 = 0x2c0;

#[test]
#[ignore = "local, optional: run by python/tests/test_uinput_pointer.py with CFA4_UINPUT=1 (MG7 P12)"]
fn uinput_reader() {
    let Ok(node) = std::env::var("CFA4_UINPUT_NODE") else {
        println!("CFA4_UINPUT_SKIP: CFA4_UINPUT_NODE is not set");
        return;
    };
    // the helper's test id (plan 9.7, BUS_VIRTUAL 0xcfa4:0x0001); the anchor is not looked up
    let key = DeviceKey { bus: 6, vendor: 0xcfa4, product: 0x0001, anchor: KeyAnchor::Phys("cfa4-uinput-test".into()), interface: 0, role: "mouse".into() };
    let device = DeviceId::evdev(&key);
    let reader = match PointerReader::start(device.clone(), Path::new(&node), CodeFilter::All) {
        Ok(r) => r,
        Err(e @ StartError::NoPermission(_)) => {
            println!("CFA4_UINPUT_SKIP: {e:?}");
            return;
        }
        Err(e) => panic!("cannot read {node}: {e:?}"),
    };
    println!("CFA4_UINPUT_READY {node}");
    let want = [(BTN_LEFT, true), (BTN_LEFT, false), (BTN_SIDE, true), (BTN_SIDE, false), (BTN_TRIGGER_HAPPY1, true), (BTN_TRIGGER_HAPPY1, false)];
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while got.len() < want.len() && Instant::now() < deadline {
        got.extend(reader.drain());
        std::thread::sleep(Duration::from_millis(5));
    }
    let seen: Vec<(u16, bool)> = got.iter().map(|b| (b.code, b.down)).collect();
    assert_eq!(seen, want, "the L5 reader's button changes");
    assert!(got.iter().all(|b| b.device == device), "every change names the device");
    assert!(got.windows(2).all(|w| w[0].at <= w[1].at), "CLOCK_MONOTONIC times do not go back");
    let stats = reader.stats();
    println!("CFA4_UINPUT_OK changes={} gated={} overflow={} last_read_lag_ns={:?}", got.len(), stats.gated, stats.overflow, stats.last_read_lag_ns);
}
