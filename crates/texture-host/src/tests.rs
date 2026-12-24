use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-host-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn script(dir: &Path, body: &str) -> Worker {
    let p = dir.join("w.sh");
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    Worker::at(p).with_timeout(Duration::from_millis(800))
}

fn input(dir: &Path) -> PathBuf {
    let p = dir.join("in.png");
    fs::write(&p, b"not really a png").unwrap();
    p
}

fn params() -> EncodeParams {
    EncodeParams { channels: 3, color_space: ColorSpace::Srgb, codec: Codec::Uastc { quality: 1, zstd: Some(5) }, mipmaps: true }
}

fn staging(dir: &Path) -> Staging {
    let s = dir.join("staging");
    fs::create_dir_all(&s).unwrap();
    Staging::new(s).unwrap()
}

#[test]
fn missing_worker_is_unavailable_and_blocked() {
    let d = tmp("missing");
    let st = staging(&d);
    let w = Worker::at("/nonexistent/ktx");
    let e = w.encode(&input(&d), &st, "a.ktx2", &params()).unwrap_err();
    assert!(matches!(e, Error::Unavailable));
    assert_eq!(e.backend_code(), BackendErrorCode::RuntimeBlocked);
}

#[test]
fn encode_hashes_the_output_and_passes_the_ktx_arguments() {
    let d = tmp("ok");
    let st = staging(&d);
    // the fake worker records its arguments next to the output and writes the output
    let w = script(&d, r#"for last; do :; done; printf 'KTXDATA' > "$last"; printf '%s\n' "$@" > "$last.args""#);
    let a = w.encode(&input(&d), &st, "a.ktx2", &params()).unwrap();
    assert_eq!(a.bytes, 7);
    // sha256("KTXDATA")
    assert_eq!(a.sha256.len(), 64);
    assert!(a.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    let args = fs::read_to_string(st.dir().join("a.ktx2.args")).unwrap();
    for want in ["create", "--assign-tf", "srgb", "R8G8B8_SRGB", "uastc", "--uastc-quality", "--zstd", "--generate-mipmap"] {
        assert!(args.lines().any(|l| l == want), "missing {want} in {args}");
    }
    // the input is passed as an absolute path, never as something that could be read as an option
    assert!(args.lines().any(|l| l.starts_with('/') && l.ends_with("in.png")));
}

#[test]
fn extract_png_runs_ktx_extract_with_an_absolute_input_and_a_new_output() {
    let d = tmp("extract");
    let st = staging(&d);
    let w = script(&d, r#"for last; do :; done; printf 'PNGDATA' > "$last"; printf '%s\n' "$@" > "$last.args""#);
    let ktx = d.join("in.ktx2");
    fs::write(&ktx, b"KTX2").unwrap();
    let a = w.extract_png(&ktx, &st, "decoded.png").unwrap();
    assert_eq!(a.bytes, 7);
    let args = fs::read_to_string(st.dir().join("decoded.png.args")).unwrap();
    let lines: Vec<&str> = args.lines().collect();
    assert_eq!(lines.first(), Some(&"extract"));
    assert!(lines.get(1).is_some_and(|l| l.starts_with('/') && l.ends_with("in.ktx2")), "{args}");
    assert!(lines.get(2).is_some_and(|l| l.ends_with("decoded.png")), "{args}");
    assert_eq!(lines.len(), 3, "no other option is passed: {args}");
    // an existing output is never overwritten
    assert!(w.extract_png(&ktx, &st, "decoded.png").is_err());
    // a worker failure leaves no output behind
    let bad = script(&d, "echo broken >&2; exit 3");
    assert!(bad.extract_png(&ktx, &st, "never.png").is_err());
    assert!(!st.dir().join("never.png").exists());
}

#[test]
fn every_codec_builds_valid_arguments() {
    let linear = |codec| EncodeParams { channels: 4, color_space: ColorSpace::Linear, codec, mipmaps: false };
    let a = encode_args(&linear(Codec::Astc { block: AstcBlock::B6x6, quality: AstcQuality::Medium })).unwrap();
    assert!(a.iter().any(|x| x == "ASTC_6x6_UNORM_BLOCK") && a.iter().any(|x| x == "medium"));
    let a = encode_args(&linear(Codec::Etc1s { clevel: 1, qlevel: 128 })).unwrap();
    assert!(a.iter().any(|x| x == "basis-lz") && a.iter().any(|x| x == "R8G8B8A8_UNORM"));
}

#[test]
fn parameters_out_of_range_are_refused_before_any_process_starts() {
    let bad = [
        EncodeParams { channels: 0, ..params() },
        EncodeParams { channels: 5, ..params() },
        EncodeParams { codec: Codec::Uastc { quality: 5, zstd: None }, ..params() },
        EncodeParams { codec: Codec::Uastc { quality: 1, zstd: Some(0) }, ..params() },
        EncodeParams { codec: Codec::Uastc { quality: 1, zstd: Some(23) }, ..params() },
        EncodeParams { codec: Codec::Etc1s { clevel: 7, qlevel: 1 }, ..params() },
        EncodeParams { codec: Codec::Etc1s { clevel: 1, qlevel: 0 }, ..params() },
    ];
    for p in bad {
        assert!(matches!(encode_args(&p), Err(Error::InvalidRequest(_))), "{p:?}");
    }
}

#[test]
fn staging_names_are_plain_and_new() {
    let d = tmp("names");
    let st = staging(&d);
    for bad in ["", ".hidden", "-x", "a/b", "../a", "a b", "a\0b", &"x".repeat(MAX_NAME + 1)] {
        assert!(matches!(st.new_file(bad), Err(Error::InvalidRequest(_))), "{bad:?}");
    }
    assert!(st.new_file("fine-1_a.ktx2").is_ok());
    fs::write(st.dir().join("taken.ktx2"), b"x").unwrap();
    assert!(matches!(st.new_file("taken.ktx2"), Err(Error::Staging(_))));
}

#[test]
fn staging_must_be_a_real_directory() {
    let d = tmp("stag");
    assert!(matches!(Staging::new(d.join("none")), Err(Error::Staging(_))));
    let f = d.join("file");
    fs::write(&f, b"x").unwrap();
    assert!(matches!(Staging::new(&f), Err(Error::Staging(_))));
    let link = d.join("link");
    std::os::unix::fs::symlink(&d, &link).unwrap();
    assert!(matches!(Staging::new(&link), Err(Error::Staging(_))));
}

#[test]
fn missing_or_special_input_is_invalid_input() {
    let d = tmp("inp");
    let st = staging(&d);
    let w = script(&d, "exit 0");
    let e = w.encode(&d.join("nope.png"), &st, "a.ktx2", &params()).unwrap_err();
    assert_eq!(e.backend_code(), BackendErrorCode::InvalidInput);
    let e = w.encode(&d, &st, "a.ktx2", &params()).unwrap_err();
    assert!(matches!(e, Error::InvalidInput(_)));
}

#[test]
fn tool_failure_keeps_the_message_and_removes_the_partial_output() {
    let d = tmp("fail");
    let st = staging(&d);
    let w = script(&d, r#"for last; do :; done; printf 'partial' > "$last"; echo 'ktx create fatal:   No image plugin recognized' >&2; exit 4"#);
    match w.encode(&input(&d), &st, "a.ktx2", &params()) {
        Err(Error::Failed { code: 4, message }) => assert_eq!(message, "ktx create fatal: No image plugin recognized"),
        other => panic!("{other:?}"),
    }
    assert!(!st.dir().join("a.ktx2").exists());
}

#[test]
fn launcher_refusal_is_a_failure_with_its_message() {
    let d = tmp("launch");
    let st = staging(&d);
    let w = script(&d, r#"echo '{"error":"cannot confine the texture worker: no landlock"}'; exit 2"#);
    match w.encode(&input(&d), &st, "a.ktx2", &params()) {
        Err(e @ Error::Failed { code: 2, .. }) => {
            assert!(e.to_string().contains("no landlock"));
            assert_eq!(e.backend_code(), BackendErrorCode::ToolFailed);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn crash_is_an_error_not_a_panic() {
    let d = tmp("crash");
    let st = staging(&d);
    let w = script(&d, "kill -SEGV $$");
    assert!(matches!(w.encode(&input(&d), &st, "a.ktx2", &params()), Err(Error::WorkerDied(_))));
}

#[test]
fn success_without_an_output_file_is_a_bad_answer() {
    let d = tmp("noout");
    let st = staging(&d);
    let w = script(&d, "exit 0");
    assert!(matches!(w.encode(&input(&d), &st, "a.ktx2", &params()), Err(Error::BadAnswer(_))));
}

#[test]
fn an_empty_output_file_is_a_bad_answer_and_is_removed() {
    let d = tmp("empty");
    let st = staging(&d);
    let w = script(&d, r#"for last; do :; done; : > "$last""#);
    assert!(matches!(w.encode(&input(&d), &st, "a.ktx2", &params()), Err(Error::BadAnswer(_))));
    assert!(!st.dir().join("a.ktx2").exists());
}

#[test]
fn hang_times_out_and_maps_to_timeout() {
    let d = tmp("hang");
    let st = staging(&d);
    let w = script(&d, "sleep 30");
    let e = w.encode(&input(&d), &st, "a.ktx2", &params()).unwrap_err();
    assert!(matches!(e, Error::Timeout));
    assert_eq!(e.backend_code(), BackendErrorCode::Timeout);
}

#[test]
fn endless_output_is_bounded_and_killed() {
    let d = tmp("endless");
    let st = staging(&d);
    let w = script(&d, "yes").with_timeout(Duration::from_secs(20));
    let started = Instant::now();
    let e = w.encode(&input(&d), &st, "a.ktx2", &params()).unwrap_err();
    assert!(matches!(e, Error::OutputTooLarge), "{e:?}");
    assert_eq!(e.backend_code(), BackendErrorCode::ResourceLimit);
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
fn validate_reads_the_report_even_when_the_file_is_invalid() {
    let d = tmp("val");
    let st = staging(&d);
    let f = d.join("x.ktx2");
    fs::write(&f, b"x").unwrap();
    let w = script(&d, r#"echo '{"valid":false,"messages":[{"id":1,"type":"error","text":"bad   magic","details":"not a KTX2 file"}]}'; exit 3"#);
    let v = w.validate(&f, &st).unwrap();
    assert!(!v.valid);
    assert_eq!(v.messages, ["bad magic: not a KTX2 file"]);
    let w = script(&d, r#"echo '{"valid":true,"messages":[]}'"#);
    assert_eq!(w.validate(&f, &st).unwrap(), Validation { valid: true, messages: vec![] });
}

#[test]
fn validate_without_a_report_is_a_failure_and_garbage_is_a_bad_answer() {
    let d = tmp("val2");
    let st = staging(&d);
    let f = d.join("x.ktx2");
    fs::write(&f, b"x").unwrap();
    let w = script(&d, "echo 'ktx validate fatal: out of memory' >&2; exit 5");
    assert!(matches!(w.validate(&f, &st), Err(Error::Failed { code: 5, .. })));
    let w = script(&d, r#"echo '{"valid":"yes"}'"#);
    assert!(matches!(w.validate(&f, &st), Err(Error::BadAnswer(_))));
}

#[test]
fn many_long_messages_are_capped() {
    let d = tmp("cap");
    let st = staging(&d);
    let f = d.join("x.ktx2");
    fs::write(&f, b"x").unwrap();
    let long = "é".repeat(400);
    let msgs = vec![format!("{{\"text\":\"{long}\"}}"); MAX_MESSAGES + 10].join(",");
    let w = script(&d, &format!("echo '{{\"valid\":false,\"messages\":[{msgs}]}}'"));
    let v = w.validate(&f, &st).unwrap();
    assert_eq!(v.messages.len(), MAX_MESSAGES);
    assert!(v.messages.iter().all(|m| m.len() <= MAX_MESSAGE_BYTES && m.is_char_boundary(m.len())));
}

#[test]
fn version_is_the_first_line() {
    let d = tmp("ver");
    let st = staging(&d);
    let w = script(&d, "echo 'ktx version: v4.4.2'");
    assert_eq!(w.version(&st).unwrap(), "ktx version: v4.4.2");
}

#[test]
fn discover_needs_the_worker_and_a_launcher() {
    // not set and nothing installed in the test environment: unavailable, never a panic
    if !Path::new(INSTALLED_WORKER).exists() && std::env::var_os(WORKER_ENV).is_none() {
        assert!(matches!(Worker::discover(), Err(Error::Unavailable)));
    }
    assert!(!Worker::at("/x").is_confined());
    assert!(Worker::at("/x").with_launcher("/y").is_confined());
}

#[test]
fn error_codes_cover_every_variant() {
    use BackendErrorCode::*;
    let cases: [(Error, BackendErrorCode); 11] = [
        (Error::Unavailable, RuntimeBlocked),
        (Error::InvalidRequest(String::new()), InvalidInput),
        (Error::InvalidInput(String::new()), InvalidInput),
        (Error::Staging(String::new()), ToolFailed),
        (Error::Spawn(String::new()), ToolFailed),
        (Error::WorkerDied(String::new()), ToolFailed),
        (Error::Failed { code: 1, message: String::new() }, ToolFailed),
        (Error::Timeout, Timeout),
        (Error::OutputTooLarge, ResourceLimit),
        (Error::ArtifactTooLarge, ResourceLimit),
        (Error::BadAnswer(String::new()), ToolFailed),
    ];
    for (e, c) in cases {
        assert_eq!(e.backend_code(), c, "{e}");
    }
}

#[test]
fn cut_keeps_character_boundaries() {
    let s = "ő".repeat(400);
    let c = cut(&s);
    assert!(c.len() <= MAX_MESSAGE_BYTES);
    assert!(c.chars().all(|ch| ch == 'ő'));
    assert_eq!(cut("a \n  b\t c"), "a b c");
}

#[test]
fn the_worker_runs_with_the_address_space_limit() {
    let d = tmp("mem");
    let st = staging(&d);
    let body = r#"for last; do :; done; ulimit -v > "$last""#;
    let a = script(&d, body).encode(&input(&d), &st, "default.ktx2", &params()).unwrap();
    assert_eq!(fs::read_to_string(&a.path).unwrap().trim(), (u64::from(DEFAULT_MEMORY_MB) * 1024).to_string());
    let a = script(&d, body).with_memory_limit_mb(512).encode(&input(&d), &st, "small.ktx2", &params()).unwrap();
    assert_eq!(fs::read_to_string(&a.path).unwrap().trim(), "524288");
    // a silly value is raised to the floor, never to zero
    let a = script(&d, body).with_memory_limit_mb(0).encode(&input(&d), &st, "floor.ktx2", &params()).unwrap();
    assert_eq!(fs::read_to_string(&a.path).unwrap().trim(), (u64::from(MIN_MEMORY_MB) * 1024).to_string());
}
