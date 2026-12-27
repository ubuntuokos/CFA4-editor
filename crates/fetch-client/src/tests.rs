use super::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn file(name: &str, url: &str) -> FileSpec {
    FileSpec { name: name.into(), url: url.into(), sha256: SHA.into(), size: 10 }
}

fn request(dir: &Path) -> Request {
    Request {
        dir: dir.to_path_buf(),
        files: vec![file("model.safetensors", "https://example.org/model.safetensors")],
        allowed_hosts: None,
        kind: Kind::Download,
        url: None,
        auth: None,
    }
}

#[test]
fn validation_keeps_downloads_inside_the_target_over_https() {
    let ok = request(Path::new("/data/models/whisper-base"));
    assert_eq!(ok.validate(), Ok(()));
    let bad = |f: &dyn Fn(&mut Request)| {
        let mut r = ok.clone();
        f(&mut r);
        r.validate().unwrap_err()
    };
    assert!(bad(&|r| r.dir = PathBuf::from("models")).contains("absolute"));
    assert!(bad(&|r| r.dir = PathBuf::from("/data/../etc")).contains(".."));
    for name in ["", "../x", "a/b", ".hidden", "x.part", "a\\b", "ü"] {
        assert!(bad(&|r| r.files[0].name = name.into()).contains("invalid file name"), "{name:?}");
    }
    for url in ["http://example.org/m", "file:///etc/passwd", "ftp://x", "https://a b", "https://x\n"] {
        assert!(bad(&|r| r.files[0].url = url.into()).contains("https://"), "{url:?}");
    }
    assert!(bad(&|r| r.files[0].sha256 = "abc".into()).contains("SHA-256"));
    assert!(bad(&|r| r.files.push(r.files[0].clone())).contains("twice"));
    // sizes that overflow together (each alone is fine)
    let huge = |r: &mut Request| {
        r.files[0].size = u64::MAX;
        r.files.push(FileSpec { name: "b.bin".into(), size: 1, ..r.files[0].clone() });
    };
    assert!(bad(&huge).contains("2^64"));
    assert_eq!(ok.total_size(), Some(10));
}

#[test]
fn events_are_one_json_line_each() {
    let e = Event::Progress { done: 5, total: 10, file: "a.bin".into() };
    assert_eq!(e.to_line(), r#"{"event":"progress","done":5,"total":10,"file":"a.bin"}"#);
    assert_eq!(serde_json::from_str::<Event>(&e.to_line()).unwrap(), e);
    assert_eq!(Event::Done.to_line(), r#"{"event":"done"}"#);
    assert_eq!(Event::Checking { file: "a.bin".into() }.to_line(), r#"{"event":"checking","file":"a.bin"}"#);
    assert_eq!(serde_json::from_str::<Event>(r#"{"event":"error","message":"x"}"#).unwrap(), Event::Error { message: "x".into(), code: None });
}

/// The stand-in downloaders run as `/bin/sh <script>`: executing a script just written can fail with
/// "Text file busy" while another test thread's child still holds it open for writing.
#[cfg(unix)]
const SH_PATH: &str = "/bin/sh";

/// A stand-in downloader: a shell script printing `lines`, then sleeping `sleep` seconds.
#[cfg(unix)]
fn fake(dir: &Path, lines: &[&str], sleep: u32, exit: i32) -> PathBuf {
    fake_with(dir, "", lines, sleep, exit)
}

/// [`fake`] running the shell commands `pre` first (`$2` is the tag the client passes).
#[cfg(unix)]
fn fake_with(dir: &Path, pre: &str, lines: &[&str], sleep: u32, exit: i32) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("fake-fetch");
    let mut s = format!("#!/bin/sh\ncat >/dev/null\n{pre}\n");
    for l in lines {
        s.push_str(&format!("printf '%s\\n' '{l}'\n"));
    }
    s.push_str(&format!("if [ {sleep} -gt 0 ]; then exec sleep {sleep}; fi\nexit {exit}\n"));
    std::fs::write(&p, s).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(unix)]
#[test]
fn run_reports_progress_and_success() {
    let t = tempfile::tempdir().unwrap();
    let prog = fake(t.path(), &[r#"{"event":"progress","done":4,"total":10,"file":"model.safetensors"}"#, r#"{"event":"done"}"#], 0, 0);
    let mut seen = Vec::new();
    run(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |d, total, f| {
        seen.push((d, total, f.to_string()));
        true
    })
    .unwrap();
    assert!(seen.iter().all(|(d, total, _)| *d <= *total));
}

#[cfg(unix)]
#[test]
fn run_reports_the_downloaders_error_and_leaves_partial_files_it_does_not_own() {
    let t = tempfile::tempdir().unwrap();
    // a partial file under this download's tag that the downloader refused to touch (another run's):
    // the downloader reports the failure, having removed its own files, and the client removes
    // nothing. The client passes `--tag TAG` after the script: $2 in the script.
    let pre = format!("printf theirs > '{}/model.safetensors.'\"$2\"'.part'", t.path().display());
    let prog = fake_with(t.path(), &pre, &[r#"{"event":"error","message":"model.safetensors: checksum mismatch"}"#], 0, 1);
    let e = run(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true).unwrap_err();
    assert!(e.to_string().contains("checksum mismatch"), "{e}");
    assert_eq!(parts(t.path()).len(), 1);
}

#[cfg(unix)]
#[test]
fn a_stopped_downloaders_partial_files_are_removed_and_no_others() {
    let t = tempfile::tempdir().unwrap();
    // another tag's file, and one under this download's tag that the downloader never announced
    // (another run's): both stay; the announced one goes
    let other = part_name("model.safetensors", "1");
    std::fs::write(t.path().join(&other), b"theirs").unwrap();
    let mut req = request(t.path());
    req.files.push(file("b.bin", "https://example.org/b.bin"));
    let dir = t.path().display();
    let pre = format!("printf half > '{dir}/model.safetensors.'\"$2\"'.part'; printf theirs > '{dir}/b.bin.'\"$2\"'.part'");
    let prog = fake_with(t.path(), &pre, &[r#"{"event":"progress","done":0,"total":20,"file":"model.safetensors"}"#], 60, 0);
    let e = run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req, &mut |_, _, _| true, Duration::from_secs(1)).unwrap_err();
    assert!(e.to_string().contains("received nothing"), "{e}");
    let mut left = parts(t.path());
    left.sort();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left[0].starts_with("b.bin.") && left[1] == other, "{left:?}");
}

#[cfg(unix)]
#[test]
fn cancelling_removes_only_announced_partial_files() {
    let t = tempfile::tempdir().unwrap();
    let mut req = request(t.path());
    req.files.push(file("b.bin", "https://example.org/b.bin"));
    let dir = t.path().display();
    let pre = format!("printf half > '{dir}/model.safetensors.'\"$2\"'.part'; printf theirs > '{dir}/b.bin.'\"$2\"'.part'");
    let prog = fake_with(t.path(), &pre, &[r#"{"event":"progress","done":0,"total":20,"file":"model.safetensors"}"#], 60, 0);
    let mut calls = 0;
    let e = run(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req, &mut |_, _, _| {
        calls += 1;
        calls < 3
    })
    .unwrap_err();
    assert!(matches!(e, FetchError::Cancelled), "{e}");
    let left = parts(t.path());
    assert!(left.len() == 1 && left[0].starts_with("b.bin."), "{left:?}");
}

/// The partial files in `dir`.
fn parts(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".part")).collect()
}

#[cfg(unix)]
#[test]
fn run_fails_when_the_downloader_stops_without_a_result() {
    let t = tempfile::tempdir().unwrap();
    for (lines, code) in [(&[][..], 0), (&["not json"][..], 0), (&[r#"{"event":"done"}"#][..], 3)] {
        let prog = fake(t.path(), lines, 0, code);
        assert!(
            matches!(run(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true), Err(FetchError::Failed(_))),
            "{lines:?} {code}"
        );
    }
}

#[cfg(unix)]
#[test]
fn cancelling_stops_a_stalled_download() {
    let t = tempfile::tempdir().unwrap();
    let prog = fake(t.path(), &[r#"{"event":"progress","done":1,"total":10,"file":"model.safetensors"}"#], 60, 0);
    let start = std::time::Instant::now();
    let mut calls = 0;
    let e = run(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| {
        calls += 1;
        calls < 3
    })
    .unwrap_err();
    assert!(matches!(e, FetchError::Cancelled), "{e}");
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[cfg(unix)]
#[test]
fn a_silent_downloader_is_stopped() {
    let t = tempfile::tempdir().unwrap();
    let prog = fake(t.path(), &[r#"{"event":"progress","done":1,"total":10,"file":"model.safetensors"}"#], 60, 0);
    let start = std::time::Instant::now();
    let e = run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true, Duration::from_secs(1)).unwrap_err();
    assert!(e.to_string().contains("received nothing"), "{e}");
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[cfg(unix)]
#[test]
fn a_downloader_that_stays_after_its_last_line_is_stopped() {
    let t = tempfile::tempdir().unwrap();
    // an error stops it at once; after "done" it gets a few seconds to exit
    for (line, want) in [(r#"{"event":"error","message":"boom"}"#, "boom"), (r#"{"event":"done"}"#, "without finishing")] {
        let prog = fake(t.path(), &[line], 60, 0);
        let start = std::time::Instant::now();
        let e = run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true, Duration::from_secs(60)).unwrap_err();
        assert!(e.to_string().contains(want), "{e}");
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    }
}

#[cfg(unix)]
#[test]
fn a_downloader_that_closes_its_output_but_does_not_exit_is_stopped() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("fake-fetch");
    std::fs::write(&prog, "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{\"event\":\"done\"}'\nexec >&-\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    let start = std::time::Instant::now();
    let e = run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true, Duration::from_secs(60)).unwrap_err();
    assert!(e.to_string().contains("without finishing"), "{e}");
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[cfg(unix)]
#[test]
fn a_process_left_behind_holding_the_output_does_not_hold_the_download() {
    let t = tempfile::tempdir().unwrap();
    // the downloader starts a process that inherits its output, reports done and exits
    let prog = fake_with(t.path(), "sleep 60 &", &[r#"{"event":"done"}"#], 0, 0);
    let start = std::time::Instant::now();
    run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true, Duration::from_secs(60)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[cfg(unix)]
#[test]
fn a_downloader_that_does_not_read_the_request_is_stopped() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("deaf-fetch");
    std::fs::write(&prog, "#!/bin/sh\nexec sleep 60\n").unwrap();
    // a request larger than a pipe's buffer (64 KiB), so writing it would block
    let mut req = request(t.path());
    let long = format!("https://example.org/{}", "x".repeat(2000));
    req.files = (0..100).map(|i| file(&format!("f{i}.bin"), &long)).collect();
    assert!(serde_json::to_vec(&req).unwrap().len() > 128 << 10);
    let start = std::time::Instant::now();
    let e = run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req, &mut |_, _, _| true, Duration::from_secs(1)).unwrap_err();
    assert!(e.to_string().contains("received nothing"), "{e}");
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[test]
fn a_missing_program_or_a_bad_request_fails_cleanly() {
    let t = tempfile::tempdir().unwrap();
    let e = run(&t.path().join("no-such-program"), &[], &request(t.path()), &mut |_, _, _| true).unwrap_err();
    assert!(matches!(e, FetchError::NotFound), "{e}");
    let mut r = request(t.path());
    r.files[0].url = "http://example.org/x".into();
    assert!(matches!(run(Path::new("/bin/true"), &[], &r, &mut |_, _, _| true), Err(FetchError::Invalid(_))));
}

#[test]
fn every_download_gets_its_own_tag() {
    let (a, b) = (unique_tag(), unique_tag());
    assert_ne!(a, b);
    assert!(valid_tag(&a) && valid_tag(&b), "{a} {b}");
    for bad in ["", "a/b", "a.b", "../x", &"x".repeat(65)] {
        assert!(!valid_tag(bad), "{bad:?}");
    }
}

#[test]
fn only_requested_files_can_be_announced() {
    let t = tempfile::tempdir().unwrap();
    let req = request(t.path());
    let mut owned = std::collections::HashSet::new();
    for i in 0..1000 {
        announce(&req, &mut owned, &format!("x{i}.bin"));
    }
    announce(&req, &mut owned, "model.safetensors");
    announce(&req, &mut owned, "model.safetensors");
    assert_eq!(owned.len(), 1);
}

#[cfg(unix)]
#[test]
fn checking_existing_files_keeps_the_downloader_alive() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("slow-check");
    // silent for longer than the stall limit as a whole, but heard every half second
    let line = r#"{"event":"checking","file":"model.safetensors"}"#;
    std::fs::write(
        &prog,
        format!("#!/bin/sh\ncat >/dev/null\nfor i in 1 2 3 4 5 6; do printf '%s\\n' '{line}'; sleep 0.5; done\nprintf '%s\\n' '{{\"event\":\"done\"}}'\n"),
    )
    .unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    run_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &request(t.path()), &mut |_, _, _| true, Duration::from_secs(1)).unwrap();
}

#[test]
fn a_host_list_pins_every_file_address() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = request(dir.path());
    r.allowed_hosts = Some(vec!["example.org".into()]);
    assert_eq!(r.validate(), Ok(()));
    r.allowed_hosts = Some(vec!["other.example".into()]);
    assert!(r.validate().unwrap_err().contains("not in the provider's allow-list"));
    r.allowed_hosts = Some(vec![]);
    assert!(r.validate().unwrap_err().starts_with("allowed_hosts:"));
    r.allowed_hosts = Some(vec!["10.0.0.1".into()]);
    assert!(r.validate().is_err(), "an IP address is no host");
    // the list travels as JSON and an old request without it still reads
    r.allowed_hosts = Some(vec!["example.org".into()]);
    let line = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r);
    r.allowed_hosts = None;
    assert!(!serde_json::to_string(&r).unwrap().contains("allowed_hosts"));
    let old = r#"{"dir":"/tmp/x","files":[]}"#;
    assert_eq!(serde_json::from_str::<Request>(old).unwrap().allowed_hosts, None);
}

fn ask(kind: Kind, dir: &Path) -> Request {
    Request {
        kind,
        url: Some("https://example.org/oembed?url=x".into()),
        dir: dir.to_path_buf(),
        files: vec![],
        allowed_hosts: Some(vec!["example.org".into()]),
        auth: None,
    }
}

#[test]
fn an_oembed_or_probe_request_needs_one_allowed_url_and_no_files() {
    let dir = tempfile::tempdir().unwrap();
    for kind in [Kind::OEmbed, Kind::Probe] {
        let ok = ask(kind, dir.path());
        assert_eq!(ok.validate(), Ok(()));
        let bad = |f: &dyn Fn(&mut Request)| {
            let mut r = ok.clone();
            f(&mut r);
            r.validate().unwrap_err()
        };
        assert!(bad(&|r| r.url = None).contains("needs a url"));
        assert!(bad(&|r| r.allowed_hosts = None).contains("needs a url"));
        assert!(bad(&|r| r.files.push(file("a.bin", "https://example.org/a"))).contains("no files"));
        assert!(bad(&|r| r.url = Some("https://other.example/x".into())).starts_with("url:"));
        assert!(bad(&|r| r.url = Some("http://example.org/x".into())).starts_with("url:"));
    }
    // a download names files, not an address
    let mut d = request(dir.path());
    d.url = Some("https://example.org/x".into());
    assert!(d.validate().unwrap_err().contains("not a url"));
    // the kind travels as text; a request without it downloads
    assert!(serde_json::to_string(&ask(Kind::OEmbed, dir.path())).unwrap().contains(r#""kind":"oEmbed""#));
    assert_eq!(serde_json::from_str::<Request>(r#"{"dir":"/tmp/x","files":[]}"#).unwrap().kind, Kind::Download);
}

#[test]
fn the_user_agent_is_fixed() {
    assert!(USER_AGENT.starts_with("CFA4/") && USER_AGENT.len() > 5 && !USER_AGENT.contains(' '));
}

#[cfg(unix)]
#[test]
fn query_returns_the_one_answer() {
    let t = tempfile::tempdir().unwrap();
    let prog = fake(t.path(), &[r#"{"event":"oEmbed","fields":{"type":"video","title":"T"}}"#, r#"{"event":"done"}"#], 0, 0);
    let r = query(Path::new(SH_PATH), &[prog.to_str().unwrap()], &ask(Kind::OEmbed, t.path())).unwrap();
    assert_eq!(r, Reply::OEmbed([("type".to_string(), "video".to_string()), ("title".to_string(), "T".to_string())].into()));
    let prog = fake(t.path(), &[r#"{"event":"probe","contentLength":42,"contentType":"video/mp4"}"#, r#"{"event":"done"}"#], 0, 0);
    let r = query(Path::new(SH_PATH), &[prog.to_str().unwrap()], &ask(Kind::Probe, t.path())).unwrap();
    assert_eq!(r, Reply::Probe { content_length: 42, content_type: "video/mp4".into() });
}

#[cfg(unix)]
#[test]
fn query_reports_errors_and_missing_answers_and_stops_a_silent_process() {
    let t = tempfile::tempdir().unwrap();
    let req = ask(Kind::OEmbed, t.path());
    let prog = fake(t.path(), &[r#"{"event":"error","message":"not application/json"}"#], 0, 1);
    assert!(query(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req).unwrap_err().to_string().contains("not application/json"));
    let prog = fake(t.path(), &[r#"{"event":"done"}"#], 0, 0);
    assert!(query(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req).unwrap_err().to_string().contains("no answer"));
    let prog = fake(t.path(), &[], 30, 0);
    let started = Instant::now();
    let e = query_with(Path::new(SH_PATH), &[prog.to_str().unwrap()], &req, Duration::from_millis(500)).unwrap_err();
    assert!(e.to_string().contains("no answer within"), "{e}");
    assert!(started.elapsed() < Duration::from_secs(10));
    // a download request is no query
    assert!(matches!(query(Path::new(SH_PATH), &[], &request(t.path())), Err(FetchError::Invalid(_))));
}

#[test]
fn auth_lease_validation_and_structured_error_codes() {
    let mut r = request(Path::new("/data/models/test"));
    r.auth = Some(AuthLease { secret_key: "provider/hf/token".into(), header: "Authorization".into(), prefix: Some("Bearer ".into()) });
    assert_eq!(r.validate(), Ok(()));

    let mut bad_key = r.clone();
    bad_key.auth = Some(AuthLease { secret_key: "../bad".into(), header: "Authorization".into(), prefix: None });
    assert!(bad_key.validate().unwrap_err().contains("auth.secret_key"));

    let mut bad_header = r.clone();
    bad_header.auth = Some(AuthLease { secret_key: "provider/hf/token".into(), header: "Bad Header\r\n".into(), prefix: None });
    assert!(bad_header.validate().unwrap_err().contains("auth.header"));

    let mut bad_prefix = r.clone();
    bad_prefix.auth = Some(AuthLease { secret_key: "provider/hf/token".into(), header: "Authorization".into(), prefix: Some("Bearer\n".into()) });
    assert!(bad_prefix.validate().unwrap_err().contains("auth.prefix"));

    let ev: Event = serde_json::from_str(r#"{"event":"error","code":"no_secret_store","message":"broker missing"}"#).unwrap();
    assert_eq!(ev, Event::Error { message: "broker missing".into(), code: Some("no_secret_store".into()) });
    assert!(matches!(fetch_error_from_event(Some("no_secret_store".into()), "x".into()), FetchError::NoSecretStore(_)));
    assert!(matches!(fetch_error_from_event(Some("vault_locked".into()), "x".into()), FetchError::VaultLocked(_)));
}

#[cfg(unix)]
#[test]
fn external_request_clears_env_and_uses_private_0700_workdir_that_is_removed() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let report = t.path().join("env-report.txt");
    let env_dump = t.path().join("env-dump.txt");
    let script = t.path().join("inspect-env");
    // Use absolute paths so the script works with PATH completely unset in the child environment.
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
cat >/dev/null\n\
/usr/bin/env > '{env_dump}'\n\
{{ \
  printf 'PWD=%s\n' \"$(/bin/pwd)\"; \
  printf 'HOME=%s\n' \"$HOME\"; \
  printf 'TMPDIR=%s\n' \"$TMPDIR\"; \
  printf 'MODE_PWD=%s\n' \"$(/usr/bin/stat -c %a \"$(/bin/pwd)\")\"; \
  printf 'MODE_HOME=%s\n' \"$(/usr/bin/stat -c %a \"$HOME\")\"; \
  printf 'MODE_TMPDIR=%s\n' \"$(/usr/bin/stat -c %a \"$TMPDIR\")\"; \
}} > '{report}'\n\
printf '%s\n' '{{\"event\":\"oEmbed\",\"fields\":{{\"type\":\"video\"}}}}'\n\
printf '%s\n' '{{\"event\":\"done\"}}'\n",
            env_dump = env_dump.display(),
            report = report.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    // Run directly (no /bin/sh wrapper) so PATH is genuinely absent as spawned by fetch-client,
    // and also verify ETXTBSY retry handles a freshly written executable.
    let reply = query(&script, &[], &ask(Kind::OEmbed, t.path())).unwrap();
    assert_eq!(reply, Reply::OEmbed([("type".to_string(), "video".to_string())].into()));

    let text = std::fs::read_to_string(&report).unwrap();
    let get =
        |k: &str| -> String { text.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).unwrap_or_else(|| panic!("missing {k} in:\n{text}")).to_string() };
    let pwd = PathBuf::from(get("PWD"));
    assert_eq!(PathBuf::from(get("HOME")), pwd.join("home"));
    assert_eq!(PathBuf::from(get("TMPDIR")), pwd.join("tmp"));
    assert_eq!(get("MODE_PWD"), "700");
    assert_eq!(get("MODE_HOME"), "700");
    assert_eq!(get("MODE_TMPDIR"), "700");

    // Only LANG/LC_ALL, HOME, TMPDIR (and shell-injected PWD/SHLVL/_) may be present; never PATH,
    // LD_LIBRARY_PATH, proxy vars, or caller secrets.
    let env_text = std::fs::read_to_string(&env_dump).unwrap();
    let keys: Vec<&str> = env_text.lines().filter_map(|l| l.split_once('=').map(|(k, _)| k)).collect();
    for forbidden in ["PATH", "LD_LIBRARY_PATH", "HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "USER", "CARGO_PKG_NAME"] {
        assert!(!keys.contains(&forbidden), "forbidden env var {forbidden} leaked into child:\n{env_text}");
    }
    assert!(keys.contains(&"HOME") && keys.contains(&"TMPDIR"), "HOME/TMPDIR missing:\n{env_text}");
    assert!(keys.contains(&"LANG") || keys.contains(&"LC_ALL"), "locale missing:\n{env_text}");
    assert!(!pwd.exists(), "private workdir {} was not removed after query()", pwd.display());
}

#[cfg(unix)]
#[test]
fn stopping_sends_sigint_first_and_kills_process_group_after_grace() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();

    // 1) Process that handles SIGINT cleanly + spawns a background child in the same process group.
    let marker1 = t.path().join("sigint-marker");
    let bg_pid_file1 = t.path().join("bg1.pid");
    let script1 = t.path().join("trap-int");
    std::fs::write(
        &script1,
        format!(
            "#!/bin/sh\n\
cat >/dev/null\n\
/bin/sleep 60 &\n\
printf '%s' \"$!\" > '{bg}'\n\
trap 'printf got-sigint > \"{marker}\"; exit 0' INT\n\
while true; do /bin/sleep 0.1; done\n",
            bg = bg_pid_file1.display(),
            marker = marker1.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script1, std::fs::Permissions::from_mode(0o755)).unwrap();

    let err = query_with_grace(&script1, &[], &ask(Kind::OEmbed, t.path()), Duration::from_millis(350), Duration::from_secs(2)).unwrap_err();
    assert!(err.to_string().contains("no answer within"), "{err}");
    assert_eq!(std::fs::read_to_string(&marker1).unwrap_or_default(), "got-sigint");
    if let Ok(pid_str) = std::fs::read_to_string(&bg_pid_file1)
        && let Ok(pid_raw) = pid_str.trim().parse::<i32>()
        && let Some(pid) = rustix::process::Pid::from_raw(pid_raw)
    {
        std::thread::sleep(Duration::from_millis(50));
        assert!(rustix::process::test_kill_process(pid).is_err(), "background child {pid_raw} survived group stop");
    }

    // 2) Process that ignores SIGINT -> must be killed by SIGKILL after stop_grace.
    let bg_pid_file2 = t.path().join("bg2.pid");
    let script2 = t.path().join("ignore-int");
    std::fs::write(
        &script2,
        format!(
            "#!/bin/sh\n\
cat >/dev/null\n\
trap '' INT\n\
/bin/sleep 60 &\n\
printf '%s' \"$!\" > '{bg}'\n\
exec /bin/sleep 60\n",
            bg = bg_pid_file2.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script2, std::fs::Permissions::from_mode(0o755)).unwrap();

    let start = Instant::now();
    let err = query_with_grace(&script2, &[], &ask(Kind::Probe, t.path()), Duration::from_millis(250), Duration::from_millis(400)).unwrap_err();
    let elapsed = start.elapsed();
    assert!(err.to_string().contains("no answer within"), "{err}");
    assert!(elapsed >= Duration::from_millis(600), "did not wait for SIGINT grace ({elapsed:?})");
    assert!(elapsed < Duration::from_secs(5), "took too long to SIGKILL ({elapsed:?})");
    if let Ok(pid_str) = std::fs::read_to_string(&bg_pid_file2)
        && let Ok(pid_raw) = pid_str.trim().parse::<i32>()
        && let Some(pid) = rustix::process::Pid::from_raw(pid_raw)
    {
        std::thread::sleep(Duration::from_millis(50));
        assert!(rustix::process::test_kill_process(pid).is_err(), "background child {pid_raw} survived SIGKILL");
    }
}

#[test]
fn default_stall_is_120s_for_external_downloads_and_300s_for_model_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let model = request(dir.path());
    assert!(!model.is_external());
    assert_eq!(STALL, Duration::from_secs(300));
    assert_eq!(EXTERNAL_STALL, Duration::from_secs(120));
    assert_eq!(default_stall(&model), STALL);

    let mut ext = request(dir.path());
    ext.allowed_hosts = Some(vec!["example.org".into()]);
    assert!(ext.is_external());
    assert_eq!(default_stall(&ext), EXTERNAL_STALL);
}

#[cfg(unix)]
#[test]
fn run_with_stall_enforces_parameterised_timeout_for_external_download() {
    let t = tempfile::tempdir().unwrap();
    let mut ext = request(t.path());
    ext.allowed_hosts = Some(vec!["example.org".into()]);
    let prog = fake(t.path(), &[r#"{"event":"progress","done":1,"total":10,"file":"model.safetensors"}"#], 60, 0);
    let e = run_with_stall(Path::new(SH_PATH), &[prog.to_str().unwrap()], &ext, &mut |_, _, _| true, Duration::from_secs(1)).unwrap_err();
    assert!(e.to_string().contains("received nothing for 1 s"), "{e}");
}

#[test]
fn unprotected_is_rejected_for_external_requests_without_starting_process() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("must-not-run");

    for kind in [Kind::OEmbed, Kind::Probe] {
        let e = query(&missing, &["--unprotected"], &ask(kind, dir.path())).unwrap_err();
        assert!(matches!(e, FetchError::Invalid(_)), "expected Invalid for {kind:?}, got {e:?}");
        assert!(e.to_string().contains("--unprotected"), "{e}");
    }

    let mut ext = request(dir.path());
    ext.allowed_hosts = Some(vec!["example.org".into()]);
    let e = run(&missing, &["--unprotected"], &ext, &mut |_, _, _| true).unwrap_err();
    assert!(matches!(e, FetchError::Invalid(_)), "expected Invalid for external download, got {e:?}");
    assert!(e.to_string().contains("--unprotected"), "{e}");

    let e = run_with_stall(&missing, &["--unprotected"], &ext, &mut |_, _, _| true, EXTERNAL_STALL).unwrap_err();
    assert!(matches!(e, FetchError::Invalid(_)), "expected Invalid for run_with_stall, got {e:?}");

    // Model downloads keep opt-in --unprotected support (fails with NotFound, not Invalid).
    let model = request(dir.path());
    let e = run(&missing, &["--unprotected"], &model, &mut |_, _, _| true).unwrap_err();
    assert!(matches!(e, FetchError::NotFound), "expected NotFound for model download, got {e:?}");
}
