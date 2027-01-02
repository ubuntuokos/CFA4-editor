//! The real `cfa4-io-host` binary, driven by the real supervisor (`cfa4-io`) and, for the
//! protocol corners, by raw lines on its standard streams.
use cfa4_capture::protocol::{self, Command, ErrorCode, Event};
use cfa4_capture::{Availability, DeviceEvent, ProviderKind};
use cfa4_io::{HostOptions, HostState, IoEvent, ProviderChoice, Supervisor};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command as Process, Stdio};
use std::time::{Duration, Instant};

const HOST: &str = env!("CARGO_BIN_EXE_cfa4-io-host");
const WAIT: Duration = Duration::from_secs(20);

fn options(provider: ProviderChoice) -> HostOptions {
    HostOptions { exe: HOST.into(), provider, max_restarts: 5, extra_args: Vec::new() }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_mock_host_lists_its_device_and_reports_it_as_added() {
    let mut sup = Supervisor::start(options(ProviderChoice::Mock)).unwrap();
    let st = sup.wait_ready(WAIT).unwrap();
    assert_eq!(st.provider, Some(ProviderKind::Mock));
    let devices = sup.devices(WAIT).unwrap();
    assert_eq!(devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Mock 1"]);
    let mut seen = Vec::new();
    until("the mock device's added event", || {
        seen.extend(sup.take_events());
        seen.iter().any(|e| matches!(e, IoEvent::Device(DeviceEvent::Added(_))))
    });
    sup.stop();
    assert_eq!(sup.status().state, HostState::Stopped);
}

/// The DeckLink host always starts and says what it can do. A build without the SDK (what
/// `cargo test -p cfa4-io-host` builds) says "not installed" and how to get support, and lists
/// nothing; the editor keeps working. (Under `cargo test --workspace` Cargo also enables the
/// scripted test backend of `cfa4-decklink`, which is then "ready" with no card: the assertions
/// hold for both.)
#[test]
fn the_decklink_host_starts_and_lists_nothing_without_a_card() {
    let mut sup = Supervisor::start(options(ProviderChoice::DeckLink)).unwrap();
    let st = sup.wait_ready(WAIT).unwrap();
    assert_eq!(st.provider, Some(ProviderKind::DeckLink));
    match st.availability {
        Some(Availability::NotInstalled { hint }) => assert!(hint.contains("CFA4_DECKLINK_SDK_DIR") || hint.contains("Desktop Video"), "{hint}"),
        Some(Availability::Ready { .. }) => {}
        other => panic!("{other:?}"),
    }
    assert!(sup.devices(WAIT).unwrap().is_empty());
    sup.stop();
}

#[test]
fn a_host_that_aborts_is_restarted_and_its_device_reported_lost() {
    let mut o = options(ProviderChoice::Mock);
    // every host aborts half a second after its start, as a fault in the vendor library would
    o.extra_args = vec!["--test-abort-after-ms".into(), "700".into()];
    let mut sup = Supervisor::start(o).unwrap();
    sup.wait_ready(WAIT).unwrap();
    assert_eq!(sup.devices(WAIT).unwrap().len(), 1);
    let mut seen = Vec::new();
    until("a crash and the second host", || {
        seen.extend(sup.take_events());
        seen.contains(&IoEvent::HostReady { starts: 2 })
    });
    assert!(seen.iter().any(|e| matches!(e, IoEvent::HostCrashed { exit, restarting: true } if exit.contains("SIGABRT"))), "{seen:?}");
    assert!(seen.iter().any(|e| matches!(e, IoEvent::Device(DeviceEvent::SignalLost(_)))), "{seen:?}");
    until("the device to be found again", || {
        seen.extend(sup.take_events());
        seen.iter().any(|e| matches!(e, IoEvent::Device(DeviceEvent::SignalRestored(_))))
    });
    assert!(sup.status().crashes >= 1);
    sup.stop();
}

fn host_with_pipes() -> std::process::Child {
    Process::new(HOST).args(["--provider", "mock"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap()
}

fn next_event(out: &mut BufReader<std::process::ChildStdout>) -> Event {
    let mut line = String::new();
    assert!(out.read_line(&mut line).unwrap() > 0, "the host closed its output");
    protocol::decode_line::<Event>(&line).unwrap()
}

#[test]
fn hostile_input_does_not_stop_the_host_and_end_of_input_quits_it() {
    let mut child = host_with_pipes();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    assert!(matches!(next_event(&mut out), Event::Ready { protocol_version: 1, provider: ProviderKind::Mock, .. }));
    stdin.write_all(b"not json\n{\"cmd\":\"fromTheFuture\"}\n\xff\xfe\n").unwrap();
    stdin.write_all(&vec![b'x'; 2 << 20]).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.write_all(protocol::encode_line(&Command::Ping { nonce: 77 }).unwrap().as_bytes()).unwrap();
    stdin
        .write_all(
            protocol::encode_line(&Command::OpenInput {
                request: 5,
                device: cfa4_capture::DeviceId { provider: ProviderKind::Mock, persistent: "nope".into() },
                config: cfa4_capture::InputConfig {
                    connector: cfa4_capture::Connector { kind: "sdi".into(), index: 0, direction: cfa4_capture::Direction::Input },
                    mode: None,
                    format: cfa4_capture::PixelFormat::Yuv10V210,
                },
            })
            .unwrap()
            .as_bytes(),
        )
        .unwrap();
    stdin.write_all(protocol::encode_line(&Command::StartCapture { handle: 9 }).unwrap().as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut got_pong = false;
    let mut open_refused = false;
    let mut unknown_handle = false;
    while !(got_pong && open_refused && unknown_handle) {
        match next_event(&mut out) {
            Event::Pong { nonce: 77 } => got_pong = true,
            Event::Error { request: Some(5), .. } => open_refused = true,
            Event::Error { request: None, code: ErrorCode::BadRequest, .. } => unknown_handle = true,
            Event::Device { .. } => {}
            other => panic!("unexpected {other:?}"),
        }
    }
    drop(stdin); // end of input: a quit request
    let mut rest = Vec::new();
    while let Ok(line) = {
        let mut l = String::new();
        out.read_line(&mut l).map(|n| (n, l))
    } {
        if line.0 == 0 {
            break;
        }
        rest.push(protocol::decode_line::<Event>(&line.1).unwrap());
    }
    assert!(rest.contains(&Event::Stopped), "{rest:?}");
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_supervisor_of_another_protocol_version_is_refused() {
    let mut child = host_with_pipes();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    assert!(matches!(next_event(&mut out), Event::Ready { .. }));
    stdin.write_all(protocol::encode_line(&Command::Hello { protocol_version: 99 }).unwrap().as_bytes()).unwrap();
    stdin.flush().unwrap();
    loop {
        match next_event(&mut out) {
            Event::Error { code: ErrorCode::BadRequest, message, .. } => {
                assert!(message.contains("99"), "{message}");
                break;
            }
            Event::Device { .. } => {}
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(child.wait().unwrap().code(), Some(3));
}

#[test]
fn an_unknown_provider_is_a_usage_error() {
    let out = Process::new(HOST).args(["--provider", "nope"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown provider"));
}
