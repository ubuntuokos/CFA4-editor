//! JVET conformance (ADR 0013, plan chapter 6, gate G2): every bitstream of the JVET FDIS_r1 set
//! goes through the CFA4 decoding path (`cfa4_vvc::annexb_access_units` → `ExternalVvcDecoder` →
//! `cfa4-vvc-decode`, VVdeC) and the MD5 of the whole output (content and output order) is compared
//! with the `.yuv.md5` of the set, made by the VTM reference decoder.
//!
//! Set `CFA4_VVC_CONFORMANCE_DIR` to the unpacked `FDIS_r1.zip`
//! (`https://www.itu.int/wftp3/av-arch/jvet-site/bitstream_exchange/VVC/FDIS_r1.zip`, 297 MB; one
//! folder per bitstream) and build the helper (`scripts/dev/vvc-decoder.py build`). Without the
//! directory the test reports SKIPPED (a failure under `CFA4_REQUIRE_VVC_ORACLE=1`). The results go
//! to `target/vvc-conformance/results.csv`.
//!
//! Outcomes: `PASS` (output bit-exact), `PASS(luma)` (4:0:0: the decoder writes no chroma planes, the
//! luma MD5 matches), `PASS(fields)` (field-coded streams: VVdeC outputs each field as a picture of
//! half height, the VTM output has the two fields of a frame interleaved; the interleaved output
//! matches), `PASS(first)` (the Main 10 Still Picture streams, whose reference is the first picture
//! only: A.3.1 requires a still-picture decoder to decode just that), `UNSUPPORTED` (the decoder reports an error for a tool or profile it does not
//! implement), `FAIL` (output differs without an error), `CRASH`. The test fails on `FAIL` and `CRASH`,
//! and when fewer streams pass than the reference run (VVdeC v3.2.1: 252 of 283).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use cfa4_codecs::video::{DecodedFrame, VideoDecoder};
use cfa4_codecs::vvc_external::ExternalVvcDecoder;
use cfa4_frame::PixelData;

/// Streams that pass with the pinned VVdeC (JVET FDIS_r1, 283 streams; the others use tools it does
/// not implement: 10 multi-layer streams and 21 4:2:2 / 4:4:4 screen-content streams).
const EXPECTED_PASS: usize = 252;

fn find_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            find_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn md5_of(path: &Path) -> String {
    let out = Command::new("md5sum").arg(path).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    out.split_whitespace().next().unwrap_or_default().to_string()
}

/// The packed bytes of a frame's planes (16 bit samples little-endian).
fn plane_bytes(f: &DecodedFrame) -> Vec<Vec<u8>> {
    match &f.frame.data {
        PixelData::Yuv8 { planes, .. } => planes.iter().map(|p| p.to_vec()).collect(),
        PixelData::Yuv16 { planes, .. } => planes.iter().map(|p| p.iter().flat_map(|v| v.to_le_bytes()).collect()).collect(),
        _ => Vec::new(),
    }
}

/// Two fields of half height as one frame: the first field's lines are the even lines.
fn interleave_fields(a: &DecodedFrame, b: &DecodedFrame) -> Vec<u8> {
    let (pa, pb) = (plane_bytes(a), plane_bytes(b));
    let sample = if matches!(a.frame.data, PixelData::Yuv16 { .. }) { 2 } else { 1 };
    let mut out = Vec::new();
    for (i, (x, y)) in pa.iter().zip(&pb).enumerate() {
        let rows = if i == 0 { a.frame.height as usize } else { (a.frame.height as usize).div_ceil(2) };
        let row = x.len().checked_div(rows).unwrap_or(0).max(sample);
        for r in x.chunks(row).zip(y.chunks(row)) {
            out.extend_from_slice(r.0);
            out.extend_from_slice(r.1);
        }
    }
    out
}

fn write_frames(frames: Vec<DecodedFrame>, all: &mut impl Write, luma: &mut impl Write, n: &mut usize) {
    for f in frames {
        *n += 1;
        let _ = match &f.frame.data {
            PixelData::Yuv8 { planes, .. } => planes.iter().try_for_each(|p| all.write_all(p)).and_then(|()| luma.write_all(&planes[0])),
            PixelData::Yuv16 { planes, .. } => {
                let bytes = |p: &[u16]| p.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
                planes.iter().try_for_each(|p| all.write_all(&bytes(p))).and_then(|()| luma.write_all(&bytes(&planes[0])))
            }
            _ => Ok(()),
        };
    }
}

/// One stream: `(status, note)`.
fn run_stream(helper: &Path, bit: &Path, want: &BTreeSet<String>, tmp: &Path) -> (String, String) {
    let Ok(data) = std::fs::read(bit) else { return ("FAIL".into(), "unreadable".into()) };
    let Ok(mut dec) = ExternalVvcDecoder::new(helper, 0) else { return ("CRASH".into(), "helper did not start".into()) };
    dec.set_request_timeout(std::time::Duration::from_secs(300));
    let (all_path, luma_path) = (tmp.join("out.yuv"), tmp.join("out.y"));
    let (Ok(f1), Ok(f2)) = (std::fs::File::create(&all_path), std::fs::File::create(&luma_path)) else { return ("FAIL".into(), "no temp file".into()) };
    let (mut all, mut luma) = (std::io::BufWriter::new(f1), std::io::BufWriter::new(f2));
    let aus = cfa4_vvc::annexb_access_units(&data);
    let (mut frames, mut errors, mut first_error) = (0usize, 0usize, String::new());
    let field_stream = bit.file_name().is_some_and(|n| n.to_string_lossy().starts_with("FIELD"));
    let (first_path, fields_path) = (tmp.join("out.first"), tmp.join("out.fields"));
    let mut fields = std::io::BufWriter::new(std::fs::File::create(&fields_path).unwrap_or_else(|_| std::fs::File::create("/dev/null").expect("a null file")));
    let mut pending_field: Option<DecodedFrame> = None;
    let mut first_written = false;
    let mut handle = |f: Vec<DecodedFrame>, all: &mut std::io::BufWriter<std::fs::File>, luma: &mut std::io::BufWriter<std::fs::File>, frames: &mut usize| {
        for d in f {
            if !first_written {
                first_written = true;
                let bytes: Vec<u8> = plane_bytes(&d).concat();
                let _ = std::fs::write(&first_path, bytes);
            }
            if field_stream {
                match pending_field.take() {
                    Some(a) => {
                        let _ = fields.write_all(&interleave_fields(&a, &d));
                    }
                    None => pending_field = Some(DecodedFrame { pts: d.pts, frame: d.frame.clone(), draft: false }),
                }
            }
            write_frames(vec![d], all, luma, frames);
        }
    };
    for (i, au) in aus.iter().enumerate() {
        let sample: Vec<u8> = au.nals.iter().flat_map(|n| [&[0u8, 0, 0, 1][..], n]).flatten().copied().collect();
        match dec.decode(&sample, i as i64) {
            Ok(f) => handle(f, &mut all, &mut luma, &mut frames),
            Err(e) => {
                errors += 1;
                if first_error.is_empty() {
                    first_error = e.to_string();
                }
            }
        }
    }
    handle(dec.flush(), &mut all, &mut luma, &mut frames);
    let _ = (all.flush(), luma.flush(), fields.flush());
    drop((all, luma));
    let note =
        format!("{} AUs, {frames} frames, {errors} errors{}", aus.len(), if first_error.is_empty() { String::new() } else { format!(": {first_error}") });
    let (got, got_luma) = (md5_of(&all_path), md5_of(&luma_path));
    let (got_first, got_fields) = (md5_of(&first_path), if field_stream { md5_of(&fields_path) } else { String::new() });
    for p in [&all_path, &luma_path, &first_path, &fields_path] {
        let _ = std::fs::remove_file(p);
    }
    let still = bit.file_name().is_some_and(|n| n.to_string_lossy().starts_with("STILL"));
    if want.contains(&got) {
        ("PASS".into(), note)
    } else if want.contains(&got_luma) {
        ("PASS(luma)".into(), note)
    } else if field_stream && want.contains(&got_fields) {
        ("PASS(fields)".into(), note)
    } else if still && want.contains(&got_first) {
        ("PASS(first)".into(), note)
    } else if errors > 0 || frames == 0 {
        if first_error.contains("helper failed") || first_error.contains("exited") { ("CRASH".into(), note) } else { ("UNSUPPORTED".into(), note) }
    } else {
        ("FAIL".into(), note)
    }
}

#[test]
fn jvet_fdis_r1() {
    let ctx = "vvc_conformance::jvet_fdis_r1";
    let skip = |why: &str| {
        if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
            panic!("{ctx}: {why}, and CFA4_REQUIRE_VVC_ORACLE=1 forbids skipping");
        }
        eprintln!("SKIPPED ({ctx}): {why}");
    };
    let root = cfa4_testkit::workspace_root();
    let Some(dir) = std::env::var_os("CFA4_VVC_CONFORMANCE_DIR").map(PathBuf::from) else { return skip("CFA4_VVC_CONFORMANCE_DIR is not set") };
    let helper = cfa4_codecs::vvc_external::configured_helper().unwrap_or_else(|| root.join("target/vvc-decoder/bin/cfa4-vvc-decode"));
    if !helper.is_file() {
        return skip("cfa4-vvc-decode not built (scripts/dev/vvc-decoder.py build)");
    }
    let mut files = Vec::new();
    find_files(&dir, &mut files);
    // one entry per bitstream: its `.bit` file and the MD5 list next to it
    let mut jobs: Vec<(String, PathBuf, BTreeSet<String>)> = Vec::new();
    for bit in files.iter().filter(|f| f.extension().is_some_and(|e| e == "bit")) {
        let folder = bit.parent().map(Path::to_path_buf).unwrap_or_default();
        let md5s: Vec<&PathBuf> = files
            .iter()
            .filter(|f| {
                f.parent() == Some(folder.as_path())
                    && f.to_string_lossy().to_lowercase().contains("yuv")
                    && f.to_string_lossy().to_lowercase().ends_with("md5")
            })
            .collect();
        let want: BTreeSet<String> = md5s
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .flat_map(|t| t.split(|c: char| !c.is_ascii_hexdigit()).filter(|w| w.len() == 32).map(str::to_lowercase).collect::<Vec<_>>())
            .collect();
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        jobs.push((name, bit.clone(), want));
    }
    jobs.sort();
    // CFA4_VVC_CONFORMANCE_FILTER=FIELD,STILL runs only the streams whose name contains one of the words
    let filter = std::env::var("CFA4_VVC_CONFORMANCE_FILTER").ok().filter(|f| !f.is_empty());
    if let Some(f) = &filter {
        jobs.retain(|j| f.split(',').any(|w| j.0.contains(w)));
    }
    if jobs.is_empty() {
        return skip("no bitstreams under CFA4_VVC_CONFORMANCE_DIR");
    }
    let results = Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::env::var("CFA4_VVC_CONFORMANCE_JOBS").ok().and_then(|v| v.parse().ok()).unwrap_or(2usize).clamp(1, 16);
    std::thread::scope(|s| {
        for w in 0..workers {
            let (jobs, results, next, helper) = (&jobs, &results, &next, &helper);
            let tmp = std::env::temp_dir().join(format!("cfa4-vvc-conf-{}-{w}", std::process::id()));
            s.spawn(move || {
                let _ = std::fs::create_dir_all(&tmp);
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some((name, bit, want)) = jobs.get(i) else { break };
                    let t = std::time::Instant::now();
                    let (status, note) = if want.is_empty() { ("NOREF".into(), "no reference MD5".into()) } else { run_stream(helper, bit, want, &tmp) };
                    results.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((
                        name.clone(),
                        status,
                        format!("{:.1}", t.elapsed().as_secs_f64()),
                        note,
                    ));
                }
                let _ = std::fs::remove_dir_all(&tmp);
            });
        }
    });
    let mut rows = results.into_inner().unwrap_or_default();
    rows.sort();
    let out_dir = root.join("target/vvc-conformance");
    let _ = std::fs::create_dir_all(&out_dir);
    let csv: String = std::iter::once("bitstream,status,seconds,note\n".to_string())
        .chain(rows.iter().map(|(n, s, t, note)| format!("{n},{s},{t},\"{}\"\n", note.replace('"', "'"))))
        .collect();
    let _ = std::fs::write(out_dir.join("results.csv"), csv);
    let count = |s: &str| rows.iter().filter(|r| r.1 == s).count();
    let passed = rows.iter().filter(|r| r.1.starts_with("PASS")).count();
    eprintln!(
        "JVET FDIS_r1: {} streams: {} PASS, {} PASS(luma), {} PASS(fields), {} PASS(first), {} UNSUPPORTED, {} FAIL, {} CRASH, {} NOREF",
        rows.len(),
        count("PASS"),
        count("PASS(luma)"),
        count("PASS(fields)"),
        count("PASS(first)"),
        count("UNSUPPORTED"),
        count("FAIL"),
        count("CRASH"),
        count("NOREF")
    );
    for r in rows.iter().filter(|r| matches!(r.1.as_str(), "FAIL" | "CRASH")) {
        eprintln!("  {} {} {}", r.0, r.1, r.3);
    }
    assert_eq!(count("CRASH"), 0, "the helper crashed or hung on a conformance stream");
    assert_eq!(count("FAIL"), 0, "the output of a conformance stream differs from the reference");
    assert!(filter.is_some() || passed >= EXPECTED_PASS, "{passed} streams pass, the reference run has {EXPECTED_PASS}");
}
