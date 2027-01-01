use super::*;

fn paths() -> PathPolicy {
    PathPolicy { allowed_roots: vec!["/work".into()] }
}

fn req() -> JobRequest {
    JobRequest {
        version: JOB_VERSION,
        job: "job1".into(),
        backend: Backend::Blender,
        scene: "/work/scene.usd".into(),
        format: SceneFormat::Usd,
        camera: Some("/World/Cam".into()),
        first_frame: 10,
        frame_count: 3,
        rate: Rate { num: 24, den: 1 },
        width: 1920,
        height: 1080,
        aovs: vec!["depth".into(), "normal".into()],
        output_dir: "/work/out".into(),
        limits: ResourceLimits { timeout_ms: 60_000, max_memory_bytes: 1 << 30, max_threads: 4 },
    }
}

fn report() -> BackendReport {
    BackendReport { backend: Backend::Blender, version: "4.2.0".into(), sha256: "a".repeat(64) }
}

#[test]
fn a_good_request_passes_and_round_trips() {
    let r = req();
    assert_eq!(r.validate(&paths()), Ok(()));
    let s = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<JobRequest>(&s).unwrap(), r);
    assert!(serde_json::from_str::<JobRequest>(r#"{"version":1}"#).is_err());
}

#[test]
fn hostile_requests_are_errors_with_codes() {
    let p = paths();
    let mut cases: Vec<(JobRequest, &str)> = Vec::new();
    let mut r = req();
    r.version = 2;
    cases.push((r, "VFX-E801"));
    let mut r = req();
    r.job = "../x".into();
    cases.push((r, "VFX-E802"));
    let mut r = req();
    r.scene = "/work/../etc/passwd".into();
    cases.push((r, "VFX-E803"));
    let mut r = req();
    r.output_dir = "/tmp/out".into();
    cases.push((r, "VFX-E803"));
    let mut r = req();
    r.scene = "/work/a\nb".into();
    cases.push((r, "VFX-E803"));
    for (w, h) in [(0, 1080), (1920, 0), (MAX_DIMENSION + 1, 10), (16_384, 16_384)] {
        let mut r = req();
        r.width = w;
        r.height = h;
        cases.push((r, "VFX-E804"));
    }
    for (first, count) in [(0, 0), (0, MAX_FRAMES + 1), (u64::MAX, 2)] {
        let mut r = req();
        r.first_frame = first;
        r.frame_count = count;
        cases.push((r, "VFX-E805"));
    }
    let mut r = req();
    r.rate = Rate { num: 24, den: 0 };
    cases.push((r, "VFX-E806"));
    for aovs in [
        vec!["a b".to_string()],
        vec!["".to_string()],
        vec!["d".to_string(), "d".to_string()],
        vec![".hidden".to_string()],
        vec!["x".to_string(); MAX_AOVS + 1],
    ] {
        let mut r = req();
        r.aovs = aovs;
        cases.push((r, "VFX-E807"));
    }
    let mut r = req();
    r.limits.timeout_ms = 0;
    cases.push((r, "VFX-E808"));
    let mut r = req();
    r.camera = Some("c\u{0}".into());
    cases.push((r, "VFX-E809"));
    for (r, code) in cases {
        assert_eq!(r.validate(&p).map_err(|e| e.code()), Err(code));
    }
}

#[test]
fn frame_paths_are_fixed_by_the_request() {
    let r = req();
    assert_eq!(r.frame_path(0).as_deref(), Ok("/work/out/job1_00000010.exr"));
    assert_eq!(r.frame_path(2).as_deref(), Ok("/work/out/job1_00000012.exr"));
    assert_eq!(r.frame_path(3), Err(JobError::Frames));
    let mut o = req();
    o.first_frame = u64::MAX;
    o.frame_count = 1;
    assert_eq!(o.frame_path(1), Err(JobError::Frames));
}

#[test]
fn a_full_run_is_accepted_in_order() {
    let r = req();
    let mut t = JobTracker::new(&r);
    assert_eq!(t.feed(&JobEvent::Report(report())), Ok(Accepted::Report));
    for n in 0..3 {
        let path = r.frame_path(n).unwrap();
        assert_eq!(t.feed(&JobEvent::FrameDone { frame: n, path: path.clone() }), Ok(Accepted::Frame(n, path)));
    }
    assert_eq!(t.feed(&JobEvent::Finished { frames: 3 }), Ok(Accepted::Complete));
    assert_eq!(t.feed(&JobEvent::Finished { frames: 3 }), Err(JobError::Protocol));
}

#[test]
fn out_of_order_or_foreign_events_are_refused() {
    let r = req();
    let frame = |n: u64, p: &str| JobEvent::FrameDone { frame: n, path: p.into() };
    // frame before the report
    let mut t = JobTracker::new(&r);
    assert_eq!(t.feed(&frame(0, &r.frame_path(0).unwrap())), Err(JobError::Protocol));
    // skipped frame, foreign path, repeated report, wrong backend, bad sha
    let mut t = JobTracker::new(&r);
    assert!(t.feed(&JobEvent::Report(report())).is_ok());
    assert_eq!(t.feed(&JobEvent::Report(report())), Err(JobError::Protocol));
    assert_eq!(t.feed(&frame(1, &r.frame_path(1).unwrap())), Err(JobError::Protocol));
    assert_eq!(t.feed(&frame(0, "/etc/passwd")), Err(JobError::Protocol));
    assert_eq!(t.feed(&JobEvent::Finished { frames: 3 }), Err(JobError::Protocol));
    let mut t = JobTracker::new(&r);
    let gaffer = BackendReport { backend: Backend::Gaffer, ..report() };
    assert_eq!(t.feed(&JobEvent::Report(gaffer)), Err(JobError::Protocol));
    let bad = BackendReport { sha256: "xyz".into(), ..report() };
    assert_eq!(t.feed(&JobEvent::Report(bad)), Err(JobError::Protocol));
    // frame 0 was refused above, so the sequence still starts at 0
    assert!(t.feed(&JobEvent::Report(report())).is_ok());
    assert!(t.feed(&frame(0, &r.frame_path(0).unwrap())).is_ok());
}

#[test]
fn a_backend_failure_ends_the_job_with_a_clean_text() {
    let r = req();
    let mut t = JobTracker::new(&r);
    let e = t.feed(&JobEvent::Failed { message: "boom\u{1b}[31m\nx".into() });
    assert_eq!(e, Err(JobError::Backend("boom[31mx".into())));
    assert_eq!(t.feed(&JobEvent::Report(report())), Err(JobError::Protocol));
}

#[test]
fn every_error_has_its_own_code() {
    let all = [
        JobError::Version(0),
        JobError::BadJobId,
        JobError::Path(String::new()),
        JobError::Size { width: 0, height: 0 },
        JobError::Frames,
        JobError::Rate,
        JobError::Aov,
        JobError::Limits,
        JobError::Text,
        JobError::Protocol,
        JobError::Backend(String::new()),
        JobError::Unavailable,
        JobError::Timeout,
    ];
    for (i, e) in all.iter().enumerate() {
        assert!(e.to_string().starts_with(e.code()));
        assert!(all[..i].iter().all(|o| o.code() != e.code()));
    }
}

#[test]
fn events_round_trip_and_unknown_ones_are_refused() {
    for e in [
        JobEvent::Report(report()),
        JobEvent::FrameDone { frame: 1, path: "/work/x".into() },
        JobEvent::Failed { message: "m".into() },
        JobEvent::Finished { frames: 2 },
    ] {
        assert_eq!(serde_json::from_str::<JobEvent>(&serde_json::to_string(&e).unwrap()).unwrap(), e);
    }
    assert!(serde_json::from_str::<JobEvent>(r#"{"type":"nope"}"#).is_err());
    assert!(is_plain_absolute("/a/b") && !is_plain_absolute("a") && !is_plain_absolute("/a/../b"));
}
