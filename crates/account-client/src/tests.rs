use super::*;

fn login() -> Request {
    Request {
        op: Op::Login,
        provider: "oembed:pelda".into(),
        method: Some(Method::Oauth2Pkce),
        endpoints: Endpoints {
            authorize_url: Some("https://auth.pelda.hu/authorize".into()),
            device_authorization_url: None,
            token_url: Some("https://auth.pelda.hu/token".into()),
            revoke_url: Some("https://auth.pelda.hu/revoke".into()),
        },
        allowed_hosts: vec!["auth.pelda.hu".into()],
        client_id: Some("my-app-id".into()),
        client_secret_ref: None,
        scopes: vec!["read".into(), "profile.basic".into()],
        secret_ref: SecretRef("accounts/oembed:pelda".into()),
        timeout_s: None,
    }
}

fn device() -> Request {
    let mut r = login();
    r.method = Some(Method::DeviceCode);
    r.endpoints.authorize_url = None;
    r.endpoints.device_authorization_url = Some("https://auth.pelda.hu/device".into());
    r
}

fn refused(f: impl Fn(&mut Request), base: Request) -> String {
    let mut r = base;
    f(&mut r);
    r.validate().unwrap_err()
}

#[test]
fn good_requests_pass() {
    assert_eq!(login().validate(), Ok(()));
    assert_eq!(device().validate(), Ok(()));
    let mut refresh = login();
    refresh.op = Op::Refresh;
    refresh.method = None;
    refresh.endpoints.authorize_url = None;
    assert_eq!(refresh.validate(), Ok(()));
    let mut revoke = refresh.clone();
    revoke.op = Op::Revoke;
    revoke.client_id = None;
    revoke.endpoints = Endpoints { revoke_url: Some("https://auth.pelda.hu/revoke".into()), ..Endpoints::default() };
    assert_eq!(revoke.validate(), Ok(()));
    assert_eq!(login().timeout(), DEFAULT_TIMEOUT_S);
}

#[test]
fn every_endpoint_must_be_https_port_443_and_in_the_list() {
    for url in [
        "http://auth.pelda.hu/token",
        "https://auth.pelda.hu:8443/token",
        "https://user@auth.pelda.hu/token",
        "https://evil.example/token",
        "https://127.0.0.1/token",
        "https://[::1]/token",
        "https://auth.pelda.hu/a b",
    ] {
        for set in [
            |r: &mut Request, u: &str| r.endpoints.token_url = Some(u.into()),
            |r: &mut Request, u: &str| r.endpoints.authorize_url = Some(u.into()),
            |r: &mut Request, u: &str| r.endpoints.revoke_url = Some(u.into()),
        ] {
            let mut r = login();
            set(&mut r, url);
            assert!(r.validate().unwrap_err().starts_with("`endpoints."), "{url}");
        }
    }
    // the list itself: plain domain names only, never empty
    assert!(refused(|r| r.allowed_hosts = vec![], login()).starts_with("allowed_hosts:"));
    assert!(refused(|r| r.allowed_hosts = vec!["10.0.0.1".into()], login()).starts_with("allowed_hosts:"));
}

#[test]
fn a_login_needs_its_method_and_the_endpoints_of_it() {
    assert!(refused(|r| r.method = None, login()).contains("method"));
    assert!(refused(|r| r.endpoints.authorize_url = None, login()).contains("authorize_url"));
    assert!(refused(|r| r.endpoints.token_url = None, login()).contains("token_url"));
    assert!(refused(|r| r.client_id = None, login()).contains("client_id"));
    assert!(refused(|r| r.endpoints.device_authorization_url = Some("https://auth.pelda.hu/device".into()), login()).contains("does not belong"));
    assert!(refused(|r| r.endpoints.device_authorization_url = None, device()).contains("device_authorization_url"));
    assert!(refused(|r| r.endpoints.authorize_url = Some("https://auth.pelda.hu/authorize".into()), device()).contains("does not belong"));
    let mut refresh = login();
    refresh.op = Op::Refresh;
    assert!(refresh.validate().unwrap_err().contains("method"), "a refresh has no method");
}

#[test]
fn names_scopes_and_times_are_bounded() {
    assert!(refused(|r| r.provider = "pelda".into(), login()).contains("provider"));
    assert!(refused(|r| r.provider = "oembed:Pelda".into(), login()).contains("provider"));
    for bad in ["", "/etc/x", "a/../b", "a//b", "a/", "A", "a b", "a\n", "../x"] {
        assert!(refused(|r| r.secret_ref = SecretRef(bad.into()), login()).contains("secret_ref"), "{bad:?}");
    }
    assert!(refused(|r| r.secret_ref = SecretRef("a".repeat(MAX_SECRET_REF_LEN + 1)), login()).contains("secret_ref"));
    assert!(refused(|r| r.client_secret_ref = Some(SecretRef("x y".into())), login()).contains("client_secret_ref"));
    assert!(refused(|r| r.client_secret_ref = Some(r.secret_ref.clone()), login()).contains("same secret"));
    assert!(refused(|r| r.scopes = (0..=MAX_SCOPES).map(|i| format!("s{i}")).collect(), login()).contains("scopes"));
    for bad in ["", "a b", "a\"b", "a\\b", "é", "a\n"] {
        assert!(refused(|r| r.scopes = vec![bad.into()], login()).contains("scopes[0]"), "{bad:?}");
    }
    assert!(refused(|r| r.scopes = vec!["read".into(), "read".into()], login()).contains("twice"));
    assert!(refused(|r| r.client_id = Some(String::new()), login()).contains("client_id"));
    assert!(refused(|r| r.client_id = Some("a b".into()), login()).contains("client_id"));
    assert!(refused(|r| r.client_id = Some("a".repeat(MAX_CLIENT_ID_LEN + 1)), login()).contains("client_id"));
    assert!(refused(|r| r.timeout_s = Some(0), login()).contains("timeout_s"));
    assert!(refused(|r| r.timeout_s = Some(MAX_TIMEOUT_S + 1), login()).contains("timeout_s"));
    let mut ok = login();
    ok.timeout_s = Some(MAX_TIMEOUT_S);
    assert_eq!(ok.validate(), Ok(()));
}

#[test]
fn the_request_carries_no_secret_and_unknown_fields_are_refused() {
    let line = serde_json::to_string(&login()).unwrap();
    assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), login());
    for (n, field) in ["token", "access_token", "refresh_token", "client_secret", "password", "cookie", "code_verifier"].into_iter().enumerate() {
        let mut v: serde_json::Value = serde_json::from_str(&line).unwrap();
        v[field] = "x".into();
        assert!(serde_json::from_value::<Request>(v).is_err(), "extra top-level field no. {n}");
        let mut v: serde_json::Value = serde_json::from_str(&line).unwrap();
        v["endpoints"][field] = "x".into();
        assert!(serde_json::from_value::<Request>(v).is_err(), "extra endpoints field no. {n}");
    }
}

#[test]
fn events_are_one_json_line_each_and_hold_nothing_secret() {
    let e = Event::OpenUrl { url: "https://auth.pelda.hu/authorize?x=1".into() };
    assert_eq!(e.to_line(), r#"{"event":"open_url","url":"https://auth.pelda.hu/authorize?x=1"}"#);
    assert_eq!(Event::Waiting.to_line(), r#"{"event":"waiting"}"#);
    let done = Event::Done { account_label: None, scopes: vec!["read".into()], expires_utc: Some("2026-12-31T00:00:00Z".into()) };
    assert_eq!(done.to_line(), r#"{"event":"done","scopes":["read"],"expires_utc":"2026-12-31T00:00:00Z"}"#);
    let err = Event::Error { code: ErrorCode::StateMismatch, message: "the answer did not match the request".into() };
    assert_eq!(err.to_line(), r#"{"event":"error","code":"state_mismatch","message":"the answer did not match the request"}"#);
    for e in [
        e,
        done,
        err,
        Event::DeviceCode { user_code: "ABCD-EFGH".into(), verification_uri: "https://pelda.hu/device".into(), expires_in: 600 },
        Event::Progress { step: "token".into() },
    ] {
        assert_eq!(serde_json::from_str::<Event>(&e.to_line()).unwrap(), e);
    }
    // an unknown error code is no error code
    assert!(serde_json::from_str::<Event>(r#"{"event":"error","code":"whatever","message":"x"}"#).is_err());
}
