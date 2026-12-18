use super::*;

fn code(interval: Option<u64>, expires: u64) -> DeviceCode {
    let iv = interval.map_or(String::new(), |i| format!(r#","interval":{i}"#));
    let body = format!(r#"{{"device_code":"DEVSECRET","user_code":"ABCD-EFGH","verification_uri":"https://p.example/activate","expires_in":{expires}{iv}}}"#);
    parse_device_response(body.as_bytes()).unwrap()
}

#[test]
fn the_response_is_validated() {
    let c = code(None, 600);
    assert_eq!((c.interval, c.expires_in), (DEFAULT_INTERVAL, 600));
    assert_eq!(c.device_code(), "DEVSECRET");
    assert_eq!(code(Some(0), 600).interval, DEFAULT_INTERVAL);
    assert_eq!(code(Some(7), 600).interval, 7);
    assert_eq!(code(Some(100_000), 600).interval, MAX_INTERVAL);
    for bad in [
        r#"{"user_code":"A","verification_uri":"https://p.example/a","expires_in":9}"#,
        r#"{"device_code":"d","user_code":"A","verification_uri":"http://p.example/a","expires_in":9}"#,
        r#"{"device_code":"d","user_code":"A","verification_uri":"https://p.example/a","expires_in":0}"#,
        r#"{"device_code":"d","user_code":"A","verification_uri":"https://p.example/a","expires_in":86401}"#,
        r#"{"device_code":"d","user_code":"A\n","verification_uri":"https://p.example/a","expires_in":9}"#,
        r#"{"device_code":"","user_code":"A","verification_uri":"https://p.example/a","expires_in":9}"#,
        "not json",
    ] {
        assert_eq!(parse_device_response(bad.as_bytes()), Err(ErrorCode::InvalidResponse), "{bad}");
    }
    assert_eq!(parse_device_response(&vec![b' '; MAX_RESPONSE + 1]), Err(ErrorCode::InvalidResponse));
}

#[test]
fn debug_hides_the_device_code() {
    assert!(!format!("{:?}", code(None, 600)).contains("DEVSECRET"));
}

#[test]
fn error_codes_map() {
    assert_eq!(answer_from_error("authorization_pending"), Answer::Pending);
    assert_eq!(answer_from_error("slow_down"), Answer::SlowDown);
    assert_eq!(answer_from_error("access_denied"), Answer::Denied);
    assert_eq!(answer_from_error("expired_token"), Answer::Expired);
    assert_eq!(answer_from_error("invalid_grant"), Answer::Failed);
    assert_eq!(answer_from_error(""), Answer::Failed);
}

#[test]
fn pending_keeps_the_interval_and_slow_down_grows_it() {
    let mut f = DeviceFlow::new(100, &code(Some(5), 600), 600);
    assert_eq!(f.first(), Next::PollAt(105));
    assert_eq!(f.on_answer(105, Answer::Pending), Next::PollAt(110));
    assert_eq!(f.on_answer(110, Answer::SlowDown), Next::PollAt(120));
    assert_eq!(f.interval(), 10);
    assert_eq!(f.on_answer(120, Answer::SlowDown), Next::PollAt(135));
    assert_eq!(f.on_answer(135, Answer::Pending), Next::PollAt(150));
    assert_eq!(f.next_poll(), 150);
}

#[test]
fn slow_down_is_capped() {
    let mut f = DeviceFlow::new(0, &code(Some(298), 80_000), 80_000);
    f.on_answer(298, Answer::SlowDown);
    assert_eq!(f.interval(), MAX_INTERVAL);
}

#[test]
fn terminal_answers() {
    let mut f = DeviceFlow::new(0, &code(Some(5), 600), 600);
    assert_eq!(f.on_answer(5, Answer::Token), Next::Done);
    assert_eq!(f.on_answer(5, Answer::Denied), Next::Stop(ErrorCode::Denied));
    assert_eq!(f.on_answer(5, Answer::Expired), Next::Stop(ErrorCode::Timeout));
    assert_eq!(f.on_answer(5, Answer::Failed), Next::Stop(ErrorCode::ProviderError));
}

#[test]
fn the_earlier_of_code_lifetime_and_timeout_ends_the_flow() {
    // timeout_s shorter than the code: 12 s total, polls at 5, 10, then 15 is too late
    let mut f = DeviceFlow::new(0, &code(Some(5), 600), 12);
    assert_eq!(f.first(), Next::PollAt(5));
    assert_eq!(f.on_answer(5, Answer::Pending), Next::PollAt(10));
    assert_eq!(f.on_answer(10, Answer::Pending), Next::Stop(ErrorCode::Timeout));
    // the code's lifetime shorter than timeout_s
    let mut g = DeviceFlow::new(0, &code(Some(5), 8), 600);
    assert_eq!(g.first(), Next::PollAt(5));
    assert_eq!(g.on_answer(5, Answer::Pending), Next::Stop(ErrorCode::Timeout));
    // even the first poll can be too late
    assert_eq!(DeviceFlow::new(0, &code(Some(30), 600), 10).first(), Next::Stop(ErrorCode::Timeout));
}

#[test]
fn huge_times_do_not_overflow() {
    let mut f = DeviceFlow::new(u64::MAX - 1, &code(Some(5), 600), u64::MAX);
    assert_eq!(f.first(), Next::Stop(ErrorCode::Timeout));
    assert_eq!(f.on_answer(u64::MAX, Answer::SlowDown), Next::Stop(ErrorCode::Timeout));
}
