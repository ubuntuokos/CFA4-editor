use super::*;
use std::os::unix::fs::PermissionsExt;

fn entry(id: &str) -> LogEntry {
    LogEntry {
        ts_utc: String::new(),
        request_id: id.into(),
        provider: "video:example".into(),
        purpose: Purpose::Oembed,
        host: "example.org".into(),
        url: "https://example.org/watch?v=1".into(),
        decision: Decision::Approved,
        status: Some(200),
        bytes: Some(12),
        sha256: None,
        error: None,
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-extlog-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.join("state").join("external-requests.log")
}

#[test]
fn sanitized_strips_control_userinfo_and_bad_hash() {
    let mut e = entry("a\nb");
    e.url = "https://user:pw@example.org/p?q=1#f\u{7}".into();
    e.error = Some("x\r\ny".repeat(500));
    e.sha256 = Some("zz".into());
    let s = e.sanitized();
    assert_eq!(s.request_id, "ab");
    assert_eq!(s.url, "https://example.org/p?q=1#f");
    assert!(s.sha256.is_none());
    assert!(s.error.is_some_and(|x| x.chars().count() <= 500 && !x.contains('\n')));
    e.sha256 = Some("AB".repeat(32));
    assert_eq!(e.sanitized().sha256, Some("ab".repeat(32)));
}

#[test]
fn append_and_read_last_in_order() {
    let log = ExternalLog::new(tmp("order"));
    for i in 0..5 {
        log.append(&entry(&format!("r{i}"))).unwrap();
    }
    let ids: Vec<String> = log.read_last(3).into_iter().map(|e| e.request_id).collect();
    assert_eq!(ids, ["r2", "r3", "r4"]);
    assert!(log.read_last(10)[0].ts_utc.ends_with('Z'));
}

#[test]
fn modes_are_private_and_no_secret_fields() {
    let path = tmp("mode");
    let log = ExternalLog::new(path.clone());
    log.append(&entry("m")).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    let text = std::fs::read_to_string(&path).unwrap();
    let v: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    for k in keys {
        assert!(["ts_utc", "request_id", "provider", "purpose", "host", "url", "decision", "status", "bytes"].contains(&k), "unexpected field {k}");
    }
}

#[test]
fn rotation_keeps_three_files() {
    let path = tmp("rot");
    let log = ExternalLog::new(path.clone());
    log.append(&entry("first")).unwrap();
    // make the log look full, then keep appending: every append past the limit rotates
    for round in 0..4 {
        let f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.set_len(MAX_LOG_BYTES).unwrap();
        log.append(&entry(&format!("round{round}"))).unwrap();
    }
    assert!(path.exists());
    assert!(log.generation(1).exists());
    assert!(log.generation(2).exists());
    assert!(!log.generation(3).exists());
}

#[test]
fn garbage_lines_are_skipped() {
    let path = tmp("garbage");
    let log = ExternalLog::new(path.clone());
    log.append(&entry("ok1")).unwrap();
    std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"not json\n{\"x\":1}\n").unwrap();
    log.append(&entry("ok2")).unwrap();
    let ids: Vec<String> = log.read_last(10).into_iter().map(|e| e.request_id).collect();
    assert_eq!(ids, ["ok1", "ok2"]);
}

#[test]
fn reading_the_log_is_the_guis_alone() {
    let mut s = crate::Session::default();
    let err = s.execute("external.log", serde_json::json!({"limit": 5})).unwrap_err();
    assert!(matches!(err, crate::EngineError::HumanOnlyRefused(ref id) if id == "external.log"), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    assert!(crate::commands::is_human_only("external.log"));
    // the GUI's own path still reads it
    let p = serde_json::json!({"limit": 5});
    let ch = s.issue_human_challenge("external.log", &p).unwrap();
    assert!(s.execute_human("external.log", p, &ch.challenge).is_ok());
}

#[test]
fn clearing_the_log_is_the_guis_alone_and_removes_rotated_files() {
    let path = tmp("clear");
    let log = ExternalLog::new(path.clone());
    log.append(&entry("first")).unwrap();
    for round in 0..3 {
        let f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.set_len(MAX_LOG_BYTES).unwrap();
        log.append(&entry(&format!("round{round}"))).unwrap();
    }
    assert!(path.exists());
    assert!(log.generation(1).exists());
    assert!(log.generation(2).exists());

    let mut s = crate::Session { external_log_path: Some(path.clone()), ..Default::default() };

    // shared entry point MUST refuse with HUMAN_ONLY_REFUSED and leave files intact
    let err = s.execute("external.log.clear", serde_json::json!({})).unwrap_err();
    assert!(matches!(err, crate::EngineError::HumanOnlyRefused(ref id) if id == "external.log.clear"), "{err}");
    assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
    assert!(crate::commands::is_human_only("external.log.clear"));
    assert!(path.exists());

    // GUI human_only path clears active and rotated files
    let p = serde_json::json!({});
    let ch = s.issue_human_challenge("external.log.clear", &p).unwrap();
    let res = s.execute_human("external.log.clear", p, &ch.challenge).unwrap();
    assert_eq!(res["cleared"], true);
    assert_eq!(res["removedFiles"], 3);
    assert!(!path.exists());
    assert!(!log.generation(1).exists());
    assert!(!log.generation(2).exists());
    assert!(log.read_last(10).is_empty());

    // clearing an already empty log succeeds cleanly with 0 removed files
    let p2 = serde_json::json!({});
    let ch2 = s.issue_human_challenge("external.log.clear", &p2).unwrap();
    let res2 = s.execute_human("external.log.clear", p2, &ch2.challenge).unwrap();
    assert_eq!(res2["cleared"], true);
    assert_eq!(res2["removedFiles"], 0);
}
