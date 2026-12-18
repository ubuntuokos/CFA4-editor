use super::*;

struct Fixed(u8);
impl RandomSource for Fixed {
    fn fill(&self, buf: &mut [u8]) -> Result<(), RandomError> {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = self.0.wrapping_add(i as u8);
        }
        Ok(())
    }
}
struct Broken;
impl RandomSource for Broken {
    fn fill(&self, _: &mut [u8]) -> Result<(), RandomError> {
        Err(RandomError)
    }
}
struct Zeros;
impl RandomSource for Zeros {
    fn fill(&self, buf: &mut [u8]) -> Result<(), RandomError> {
        buf.fill(0);
        Ok(())
    }
}

fn state() -> Secret {
    Secret("st4te-ABC_123".into())
}

fn req(target: &str, host: &str) -> Vec<u8> {
    format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: x\r\n\r\n").into_bytes()
}

#[test]
fn rfc7636_appendix_b_vector() {
    // RFC 7636 Appendix B
    assert_eq!(s256_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
}

#[test]
fn generated_values_have_the_right_shape() {
    let p = Pkce::generate(&Fixed(1)).unwrap();
    let v = p.verifier.expose();
    assert_eq!(v.len(), 86);
    assert!((43..=128).contains(&v.len()));
    assert!(v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    assert_eq!(p.challenge, s256_challenge(v));
    assert_eq!(new_state(&Fixed(9)).unwrap().expose().len(), 43);
    assert_ne!(Pkce::generate(&Fixed(1)).unwrap().challenge, Pkce::generate(&Fixed(2)).unwrap().challenge);
}

#[test]
fn a_failing_or_dead_random_source_is_an_error() {
    assert!(Pkce::generate(&Broken).is_err());
    assert!(new_state(&Broken).is_err());
    assert!(Pkce::generate(&Zeros).is_err());
}

#[test]
fn debug_never_shows_a_secret() {
    let p = Pkce::generate(&Fixed(3)).unwrap();
    assert!(!format!("{p:?}").contains(p.verifier.expose()));
    let c = parse_callback(&req("/cb?code=SECRETCODE&state=st4te-ABC_123", "127.0.0.1:5000"), 5000, &state());
    assert!(!format!("{c:?}").contains("SECRETCODE"));
}

#[test]
fn ct_eq_compares() {
    assert!(ct_eq("abc", "abc"));
    assert!(!ct_eq("abc", "abd"));
    assert!(!ct_eq("abc", "abcd"));
    assert!(ct_eq("", ""));
}

#[test]
fn authorization_url_is_complete_and_encoded() {
    let u = authorization_url("https://auth.example.org/authorize", "cid 1", "http://127.0.0.1:5000/cb", "a b", &state(), "CH").unwrap();
    assert!(u.starts_with("https://auth.example.org/authorize?response_type=code&client_id=cid%201&redirect_uri=http%3A%2F%2F127.0.0.1%3A5000%2Fcb&scope=a%20b&state=st4te-ABC_123&code_challenge=CH&code_challenge_method=S256"));
    assert!(authorization_url("http://a.example/x", "c", "r", "", &state(), "CH").is_none());
    assert!(authorization_url("https://a.example/x?y=1", "c", "r", "", &state(), "CH").is_none());
    assert!(authorization_url("https://a.example/ x", "c", "r", "", &state(), "CH").is_none());
    assert!(!authorization_url("https://a.example/x", "c", "r", "", &state(), "CH").unwrap().contains("scope="));
}

#[test]
fn a_good_callback_gives_the_code() {
    match parse_callback(&req("/cb?code=a%2Fb%3D&state=st4te-ABC_123&extra=1", "127.0.0.1:5000"), 5000, &state()) {
        Callback::Code(c) => assert_eq!(c.expose(), "a/b="),
        other => panic!("{other:?}"),
    }
}

#[test]
fn denied_and_state_mismatch() {
    assert!(matches!(parse_callback(&req("/cb?error=access_denied&state=st4te-ABC_123", "127.0.0.1:5000"), 5000, &state()), Callback::Denied));
    assert!(matches!(parse_callback(&req("/cb?code=c&state=other", "127.0.0.1:5000"), 5000, &state()), Callback::StateMismatch));
    // a wrong state wins over an error parameter: the request is not from our flow
    assert!(matches!(parse_callback(&req("/cb?error=x&state=other", "127.0.0.1:5000"), 5000, &state()), Callback::StateMismatch));
}

fn rejected(head: &[u8]) -> Reject {
    match parse_callback(head, 5000, &state()) {
        Callback::Rejected(r) => r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn hostile_requests_are_rejected() {
    let ok = "/cb?code=c&state=st4te-ABC_123";
    assert_eq!(rejected(&req(ok, "localhost:5000")), Reject::BadHost);
    assert_eq!(rejected(&req(ok, "127.0.0.1:5001")), Reject::BadHost);
    assert_eq!(rejected(&req(ok, "127.0.0.1")), Reject::BadHost);
    assert_eq!(rejected(b"GET /cb?code=c&state=st4te-ABC_123 HTTP/1.1\r\n\r\n"), Reject::MissingHost);
    assert_eq!(rejected(b"GET /cb?code=c&state=st4te-ABC_123 HTTP/1.1\r\nHost: 127.0.0.1:5000\r\nHost: 127.0.0.1:5000\r\n\r\n"), Reject::BadHost);
    assert_eq!(rejected(&req("/other?code=c&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::BadPath);
    assert_eq!(rejected(&req("/cb", "127.0.0.1:5000")), Reject::BadPath);
    assert_eq!(rejected(b"POST /cb?code=c HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n"), Reject::BadRequestLine);
    assert_eq!(rejected(b"GET /cb?code=c HTTP/2\r\nHost: 127.0.0.1:5000\r\n\r\n"), Reject::BadRequestLine);
    assert_eq!(rejected(b"GET /cb?code=c&state=x\n HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n"), Reject::BadRequestLine);
    assert_eq!(rejected(b"GET /cb?code=c HTTP/1.1\r\nHost: 127.0.0.1:5000\r\nX: a\rb\r\n\r\n"), Reject::BadRequestLine);
    assert_eq!(rejected(b"GET /cb?code=c HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n"), Reject::BadRequestLine);
    assert_eq!(rejected(b"GET /cb?code=\xff HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n"), Reject::NotUtf8);
    assert_eq!(rejected(&req("/cb?code=%zz&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::BadQuery);
    assert_eq!(rejected(&req("/cb?code=%ff&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::BadQuery);
}

#[test]
fn size_limits_and_duplicates() {
    let mut long = req("/cb?code=c&state=st4te-ABC_123", "127.0.0.1:5000");
    long.extend(std::iter::repeat_n(b'a', MAX_HEAD));
    assert_eq!(rejected(&long), Reject::TooLong);
    let mut many = String::from("GET /cb?code=c&state=st4te-ABC_123 HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n");
    for i in 0..MAX_HEADERS {
        many.push_str(&format!("X{i}: v\r\n"));
    }
    many.push_str("\r\n");
    assert_eq!(rejected(many.as_bytes()), Reject::TooManyHeaders);
    assert_eq!(rejected(&req("/cb?code=c&state=st4te-ABC_123&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::DuplicateParam);
    assert_eq!(rejected(&req("/cb?code=a&code=b&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::DuplicateParam);
    assert_eq!(rejected(&req("/cb?code=c", "127.0.0.1:5000")), Reject::MissingParam);
    assert_eq!(rejected(&req("/cb?state=st4te-ABC_123", "127.0.0.1:5000")), Reject::MissingParam);
    assert_eq!(rejected(&req("/cb?code=&state=st4te-ABC_123", "127.0.0.1:5000")), Reject::MissingParam);
    let big = format!("/cb?code={}&state=st4te-ABC_123", "a".repeat(MAX_CODE + 1));
    assert_eq!(rejected(&req(&big, "127.0.0.1:5000")), Reject::CodeTooLong);
}
