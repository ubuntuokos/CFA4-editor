use super::*;

fn at(s: &str) -> SecretRef {
    SecretRef(s.into())
}

fn trim(mut line: Vec<u8>) -> Vec<u8> {
    assert_eq!(line.pop(), Some(b'\n'));
    line
}

#[test]
fn every_request_survives_a_round_trip() {
    let all = [
        Request::Hello { v: 1, client: Client::Account },
        Request::Hello { v: 1, client: Client::Fetch },
        Request::Status { v: 1 },
        Request::Put { v: 1, r#ref: at("accounts/oembed:example"), mode: PutMode::New },
        Request::Put { v: 1, r#ref: at("accounts/oembed:example"), mode: PutMode::Refresh },
        Request::Get { v: 1, r#ref: at("accounts/oembed:example") },
        Request::Delete { v: 1, r#ref: at("accounts/oembed:example") },
        Request::List { v: 1 },
    ];
    for req in all {
        let bytes = trim(encode_request(&req).expect("encode"));
        assert_eq!(decode_request(&bytes), Ok(req));
    }
}

#[test]
fn the_wire_names_are_the_documented_ones() {
    // The order of the fields is not part of the protocol, the names and values are.
    let json = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).expect("json");
    let bytes = trim(encode_request(&Request::Hello { v: 1, client: Client::Fetch }).expect("encode"));
    assert_eq!(json(&bytes), serde_json::json!({"op": "hello", "v": 1, "client": "cfa4-fetch"}));
    let bytes = trim(encode_request(&Request::Put { v: 1, r#ref: at("accounts/x"), mode: PutMode::Refresh }).expect("encode"));
    assert_eq!(json(&bytes), serde_json::json!({"op": "put", "v": 1, "ref": "accounts/x", "mode": "refresh"}));
}

#[test]
fn hostile_requests_are_refused_with_a_code_and_no_text() {
    let long = format!(r#"{{"op":"status","v":1,"pad":"{}"}}"#, "a".repeat(MAX_LINE));
    let cases: [(&[u8], LineError); 14] = [
        (b"", LineError::NotJson),
        (b"not json", LineError::NotJson),
        (b"[]", LineError::NotJson),
        (br#"{"op":"status"}"#, LineError::NotJson),
        (br#"{"op":"nope","v":1}"#, LineError::NotJson),
        (br#"{"op":"status","v":1,"extra":1}"#, LineError::NotJson),
        (br#"{"op":"status","v":2}"#, LineError::Unsupported),
        (br#"{"op":"status","v":0}"#, LineError::Unsupported),
        (br#"{"op":"get","v":1,"ref":"other/x"}"#, LineError::Invalid),
        (br#"{"op":"get","v":1,"ref":"accounts/../x"}"#, LineError::Invalid),
        (br#"{"op":"get","v":1,"ref":"Accounts/x"}"#, LineError::Invalid),
        (br#"{"op":"put","v":1,"ref":"accounts/x","mode":"force"}"#, LineError::NotJson),
        (b"{\"op\":\"status\",\n\"v\":1}", LineError::Invalid),
        (long.as_bytes(), LineError::TooLong),
    ];
    for (line, want) in cases {
        assert_eq!(decode_request(line), Err(want), "{:?}", String::from_utf8_lossy(&line[..line.len().min(60)]));
    }
    assert_eq!(LineError::TooLong.code(), BrokerCode::TooLarge);
    assert_eq!(LineError::Unsupported.code(), BrokerCode::UnsupportedVersion);
}

#[test]
fn encode_refuses_what_decode_would() {
    assert!(encode_request(&Request::Status { v: 2 }).is_err());
    assert!(encode_request(&Request::Get { v: 1, r#ref: at("no-prefix") }).is_err());
    assert!(encode_request(&Request::Delete { v: 1, r#ref: at("accounts/a b") }).is_err());
}

#[test]
fn replies_round_trip_and_match_their_operation() {
    let items = vec![
        Item { r#ref: at("accounts/a"), state: ItemState::Connected, last_used: Some(1_700_000_000) },
        Item { r#ref: at("accounts/b"), state: ItemState::Expired, last_used: None },
    ];
    let cases: [(Op, Reply); 6] = [
        (Op::Put, Reply::Done),
        (Op::Get, Reply::Done),
        (Op::Delete, Reply::Done),
        (Op::Hello, Reply::Hello { max_version: 1 }),
        (Op::Status, Reply::Status(StoreState::Locked)),
        (Op::List, Reply::List(items)),
    ];
    for (op, reply) in cases {
        let bytes = trim(encode_reply(&Ok(reply.clone())).expect("encode"));
        assert_eq!(decode_reply(&bytes, op), Ok(reply));
    }
}

#[test]
fn a_reply_for_another_operation_is_invalid() {
    let status = trim(encode_reply(&Ok(Reply::Status(StoreState::Open))).expect("encode"));
    assert_eq!(decode_reply(&status, Op::List), Err(BrokerCode::Invalid));
    assert_eq!(decode_reply(&status, Op::Put), Err(BrokerCode::Invalid));
    let done = trim(encode_reply(&Ok(Reply::Done)).expect("encode"));
    assert_eq!(decode_reply(&done, Op::Status), Err(BrokerCode::Invalid));
}

#[test]
fn every_failure_code_round_trips_and_maps_to_the_client_error() {
    let all = [
        (BrokerCode::NoSecretStore, SecretError::NoSecretStore, ErrorCode::NoSecretStore),
        (BrokerCode::Locked, SecretError::NoSecretStore, ErrorCode::NoSecretStore),
        (BrokerCode::NotFound, SecretError::Refused, ErrorCode::RefusedByPolicy),
        (BrokerCode::Denied, SecretError::Refused, ErrorCode::RefusedByPolicy),
        (BrokerCode::Invalid, SecretError::Invalid, ErrorCode::InvalidRequest),
        (BrokerCode::TooLarge, SecretError::Invalid, ErrorCode::InvalidRequest),
        (BrokerCode::Busy, SecretError::Refused, ErrorCode::RefusedByPolicy),
        (BrokerCode::Timeout, SecretError::Refused, ErrorCode::RefusedByPolicy),
        (BrokerCode::UnsupportedVersion, SecretError::Invalid, ErrorCode::InvalidRequest),
    ];
    for (code, secret, event) in all {
        let bytes = trim(encode_reply(&Err(code)).expect("encode"));
        assert_eq!(decode_reply(&bytes, Op::Get), Err(code));
        assert_eq!(code.secret_error(), secret);
        assert_eq!(code.event_code(), event);
    }
}

#[test]
fn hostile_replies_are_invalid_never_a_panic() {
    let long = format!(r#"{{"v":1,"ok":true,"pad":"{}"}}"#, "a".repeat(MAX_LINE));
    let many = format!(r#"{{"v":1,"ok":true,"items":[{}]}}"#, vec![r#"{"ref":"accounts/a","state":"connected","last_used":null}"#; MAX_ITEMS + 1].join(","));
    let cases: [(&[u8], Op, BrokerCode); 11] = [
        (b"", Op::Put, BrokerCode::Invalid),
        (b"{}", Op::Put, BrokerCode::Invalid),
        (br#"{"v":2,"ok":true}"#, Op::Put, BrokerCode::UnsupportedVersion),
        (br#"{"v":1,"ok":false}"#, Op::Put, BrokerCode::Invalid),
        (br#"{"v":1,"ok":false,"code":"nope"}"#, Op::Put, BrokerCode::Invalid),
        (br#"{"v":1,"ok":false,"code":"denied","state":"open"}"#, Op::Put, BrokerCode::Invalid),
        (br#"{"v":1,"ok":true,"code":"denied"}"#, Op::Put, BrokerCode::Invalid),
        (br#"{"v":1,"ok":true,"items":[{"ref":"other/a","state":"connected","last_used":null}]}"#, Op::List, BrokerCode::Invalid),
        (br#"{"v":1,"ok":true,"items":[{"ref":"accounts/a","state":"x","last_used":null}]}"#, Op::List, BrokerCode::Invalid),
        (many.as_bytes(), Op::List, BrokerCode::TooLarge),
        (long.as_bytes(), Op::Put, BrokerCode::TooLarge),
    ];
    for (line, op, want) in cases {
        assert_eq!(decode_reply(line, op), Err(want), "{:?}", String::from_utf8_lossy(&line[..line.len().min(60)]));
    }
}

#[test]
fn a_reply_with_too_many_items_is_not_encoded() {
    let item = Item { r#ref: at("accounts/a"), state: ItemState::Connected, last_used: None };
    assert!(encode_reply(&Ok(Reply::List(vec![item; MAX_ITEMS + 1]))).is_err());
}

#[test]
fn no_message_ever_holds_a_secret_value() {
    // A value would have to be a field; the closed field lists refuse one.
    assert!(decode_request(br#"{"op":"put","v":1,"ref":"accounts/x","mode":"new","value":"s3cret"}"#).is_err());
    assert!(decode_reply(br#"{"v":1,"ok":true,"value":"s3cret"}"#, Op::Get).is_err());
}
