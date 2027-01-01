//! CPU resource limit (VVC-TEST-012, plan VVC-05): the decoder helper honours the thread budget it
//! is given (`ExternalVvcDecoder::new(helper, threads)`), so the editor can keep cores free for the
//! UI, and the pictures are identical whatever the budget. The helper is a separate process; its
//! thread count is read from `/proc/<pid>/status` while it decodes.
//!
//! Hardware independent: it needs no particular core count (a one-thread budget is valid on any
//! machine). Needs `scripts/dev/vvc-decoder.py build` and `fixtures`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use cfa4_codecs::video::VideoDecoder;
use cfa4_codecs::vvc_external::ExternalVvcDecoder;
use cfa4_frame::PixelData;

fn root() -> PathBuf {
    cfa4_testkit::workspace_root()
}

/// Threads of every `cfa4-vvc-decode` child of this process (largest one).
fn helper_threads() -> usize {
    let me = std::process::id().to_string();
    let mut best = 0;
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(status) = std::fs::read_to_string(e.path().join("status")) else { continue };
        let field = |k: &str| status.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string());
        if field("Name:").as_deref() == Some("cfa4-vvc-decode") && field("PPid:").as_deref() == Some(me.as_str()) {
            best = best.max(field("Threads:").and_then(|t| t.parse().ok()).unwrap_or(0));
        }
    }
    best
}

/// Decode the whole stream with a `threads` budget: (picture count, hash of all luma, peak helper threads).
fn run(helper: &Path, samples: &[Vec<u8>], threads: usize) -> (usize, u64, usize) {
    let peak = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (peak, stop) = (peak.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                peak.fetch_max(helper_threads(), Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        })
    };
    let mut dec = ExternalVvcDecoder::new(helper, threads).unwrap();
    let mut hasher = DefaultHasher::new();
    let mut n = 0;
    let mut eat = |frames: Vec<cfa4_codecs::video::DecodedFrame>, h: &mut DefaultHasher| {
        for f in frames {
            n += 1;
            f.pts.hash(h);
            match &f.frame.data {
                PixelData::Yuv16 { planes, .. } => planes[0].hash(h),
                PixelData::Yuv8 { planes, .. } => planes[0].hash(h),
                other => panic!("unexpected pixel format {other:?}"),
            }
        }
    };
    for (i, s) in samples.iter().enumerate() {
        eat(dec.decode(s, i as i64).unwrap(), &mut hasher);
    }
    eat(dec.flush(), &mut hasher);
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    (n, hasher.finish(), peak.load(Ordering::Relaxed))
}

#[test]
fn the_helper_keeps_to_its_thread_budget_and_the_pictures_do_not_change() {
    let ctx = "vvc_threads::the_helper_keeps_to_its_thread_budget_and_the_pictures_do_not_change";
    let helper = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    let stream = root().join("target/fixtures/vvc/testsrc-1920x1080-48f.266");
    if !(helper.is_file() && stream.is_file() && std::path::Path::new("/proc/self/status").is_file()) {
        if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| v == "1") {
            panic!("{ctx}: helper or fixture missing");
        }
        eprintln!("SKIPPED ({ctx}): helper or fixture (scripts/dev/vvc-decoder.py build, fixtures) missing");
        return;
    }
    let data = std::fs::read(&stream).unwrap();
    let aus = cfa4_vvc::annexb_access_units(&data);
    let samples: Vec<Vec<u8>> = aus.iter().map(|au| au.nals.iter().flat_map(|n| [&[0u8, 0, 0, 1][..], n]).flatten().copied().collect()).collect();

    let (n1, h1, peak1) = run(&helper, &samples, 1);
    let (n2, h2, peak2) = run(&helper, &samples, 2);
    let (n0, h0, peak0) = run(&helper, &samples, 0);
    eprintln!("peak helper threads: budget 1 -> {peak1}, budget 2 -> {peak2}, budget default -> {peak0}");
    assert_eq!((n1, n2), (samples.len(), samples.len()), "every picture comes out");
    assert_eq!(n0, samples.len());
    assert_eq!(h1, h0, "one thread and the default budget give the same pictures");
    assert_eq!(h2, h0, "two threads and the default budget give the same pictures");
    // A budget of N means N worker threads plus the helper's own thread: a small fixed
    // overhead, never a thread per core. The default budget may use more on a many-core machine.
    const OVERHEAD: usize = 2;
    assert!(peak1 <= 1 + OVERHEAD, "budget 1 used {peak1} threads");
    assert!(peak2 <= 2 + OVERHEAD, "budget 2 used {peak2} threads");
    assert!(peak1 <= peak2, "budget 1 never uses more threads than budget 2");
}
