use super::*;
use crate::{Connector, Direction, VideoMode};

fn config() -> InputConfig {
    InputConfig {
        connector: Connector { kind: "sdi".into(), index: 0, direction: Direction::Input },
        mode: Some(VideoMode { width: 1920, height: 1080, rate_num: 30000, rate_den: 1001, interlaced: false }),
        format: PixelFormat::Yuv10V210,
    }
}

fn device() -> DeviceId {
    DeviceId { provider: ProviderKind::Mock, persistent: "mock-0".into() }
}

#[test]
fn commands_round_trip() {
    let all = [
        Command::Hello { protocol_version: PROTOCOL_VERSION },
        Command::Devices { request: 1 },
        Command::OpenInput { request: 2, device: device(), config: config() },
        Command::StartCapture { handle: 7 },
        Command::StopCapture { handle: 7 },
        Command::CloseInput { handle: 7 },
        Command::Ping { nonce: 9 },
        Command::Quit,
    ];
    for c in all {
        let line = encode_line(&c).unwrap();
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        assert_eq!(decode_line::<Command>(&line), Ok(c));
    }
}

#[test]
fn events_round_trip() {
    let all = [
        Event::Ready {
            protocol_version: 1,
            provider: ProviderKind::DeckLink,
            availability: Availability::NotInstalled { hint: "Install Desktop Video".into() },
        },
        Event::Devices { request: 1, devices: vec![] },
        Event::InputOpened { request: 2, handle: 7, ring_path: "/run/user/1000/cfa4-live-1".into(), width: 1920, height: 1080, format: PixelFormat::Yuv10V210 },
        Event::Stats { handle: 7, stats: CaptureStats { received: 10, dropped: 1, late: 0, buffer_depth: 2 } },
        Event::Device { change: DeviceEvent::SignalLost(device()) },
        Event::Error { request: Some(2), code: ErrorCode::DeviceBusy, message: "busy".into() },
        Event::Pong { nonce: 9 },
        Event::Stopped,
    ];
    for e in all {
        assert_eq!(decode_line::<Event>(&encode_line(&e).unwrap()), Ok(e));
    }
}

#[test]
fn the_wire_names_are_stable() {
    assert_eq!(encode_line(&Command::Quit).unwrap(), "{\"cmd\":\"quit\"}\n");
    assert_eq!(encode_line(&Command::Hello { protocol_version: 1 }).unwrap(), "{\"cmd\":\"hello\",\"protocolVersion\":1}\n");
    assert_eq!(encode_line(&Event::Stopped).unwrap(), "{\"event\":\"stopped\"}\n");
}

#[test]
fn an_unknown_message_is_ignorable_not_malformed() {
    assert!(matches!(decode_line::<Command>("{\"cmd\":\"warp\",\"x\":1}"), Err(ProtocolError::Unknown(_))));
    assert!(matches!(decode_line::<Event>("{\"event\":\"newThing\"}"), Err(ProtocolError::Unknown(_))));
}

#[test]
fn hostile_lines_are_errors() {
    assert!(matches!(decode_line::<Command>("not json"), Err(ProtocolError::Malformed(_))));
    assert!(matches!(decode_line::<Command>("[1,2]"), Err(ProtocolError::Malformed(_))));
    assert!(matches!(decode_line::<Command>(""), Err(ProtocolError::Malformed(_))));
    assert!(matches!(decode_line::<Event>(&"x".repeat(MAX_LINE + 1)), Err(ProtocolError::TooLong(_))));
    // a request number that does not fit, a wrong type, deep nesting
    assert!(decode_line::<Command>("{\"cmd\":\"devices\",\"request\":-1}").is_err());
    assert!(decode_line::<Command>("{\"cmd\":\"devices\",\"request\":\"1\"}").is_err());
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(decode_line::<Command>(&deep).is_err());
}

#[test]
fn an_oversized_message_is_not_encoded() {
    let big = Event::Error { request: None, code: ErrorCode::Internal, message: "x".repeat(MAX_LINE) };
    assert!(matches!(encode_line(&big), Err(ProtocolError::TooLong(_))));
}

#[test]
fn only_the_same_version_is_accepted() {
    assert_eq!(check_version(PROTOCOL_VERSION), Ok(()));
    assert_eq!(check_version(PROTOCOL_VERSION + 1), Err(ProtocolError::Version { theirs: PROTOCOL_VERSION + 1, ours: PROTOCOL_VERSION }));
}
