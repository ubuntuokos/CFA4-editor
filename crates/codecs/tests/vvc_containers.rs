//! H.266/VVC in Matroska (`V_MPEGI/ISO/VVC`) and MPEG-TS (`stream_type` 0x33) through the external
//! decoder (ADR 0013, VVC-02, VVC-TEST-004): the frames must be the ones FFmpeg's native decoder
//! shows, in order, through the seek cache, also when the file starts at a CRA picture (its RASL
//! pictures are not shown).
//!
//! The files are made from the fixture by FFmpeg (`-c copy` from an MP4 with the picture order
//! counts as composition offsets). Needs `scripts/dev/vvc-decoder.py build` and `fixtures` and an
//! FFmpeg with the `vvc` decoder; otherwise the tests report SKIPPED (a failure under
//! `CFA4_REQUIRE_VVC_ORACLE=1`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cfa4_codecs::vvc_external;
use cfa4_frame::{PixelData, VideoFrame};

const REQUIRE_ENV: &str = "CFA4_REQUIRE_VVC_ORACLE";

fn skip(ctx: &str, reason: &str) {
    if std::env::var(REQUIRE_ENV).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{ctx}: {reason}, and {REQUIRE_ENV}=1 forbids skipping VVC oracle tests");
    }
    eprintln!("SKIPPED ({ctx}): {reason}");
}

fn root() -> PathBuf {
    cfa4_testkit::workspace_root()
}

fn helper() -> Option<PathBuf> {
    if let Some(p) = vvc_external::configured_helper() {
        return Some(p);
    }
    let exe = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    exe.is_file().then_some(exe)
}

fn ffmpeg() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = std::env::var_os("CFA4_FFMPEG").map(PathBuf::from).into_iter().collect();
    if let Ok(dir) = std::fs::read_dir("/opt/cfa4") {
        let mut v: Vec<PathBuf> = dir.flatten().map(|e| e.path().join("bin/ffmpeg")).collect();
        v.sort();
        cands.extend(v.into_iter().rev());
    }
    cands.push(PathBuf::from("ffmpeg"));
    cands.into_iter().find(|p| {
        Command::new(p).args(["-hide_banner", "-decoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.contains(" vvc ")))
    })
}

fn packed(f: &VideoFrame) -> Vec<u8> {
    match &f.data {
        PixelData::Yuv16 { planes, .. } => planes.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect(),
        PixelData::Yuv8 { planes, .. } => planes.iter().flat_map(|p| p.iter().copied()).collect(),
        _ => panic!("unexpected pixel data"),
    }
}

/// A scratch directory that is removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("cfa4-vvc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ff(ff: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(ff).args(["-v", "error", "-y"]).args(args).output().unwrap();
    assert!(out.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// FFmpeg's frames of `input` (any container), 10 bit 4:2:0 of 330 x 202.
fn oracle(ffm: &Path, input: &Path) -> Vec<Vec<u8>> {
    let out = ff(ffm, &["-i", input.to_str().unwrap(), "-f", "rawvideo", "-pix_fmt", "yuv420p10le", "-"]);
    let size = (330 * 202 + 2 * 165 * 101) * 2;
    assert!(out.len().is_multiple_of(size), "{} bytes of oracle output", out.len());
    out.chunks(size).map(<[u8]>::to_vec).collect()
}

/// An MP4 from the access units `from..` of an Annex B stream: decoding order, composition
/// offsets from the picture order counts, `vvcC` with the parameter sets.
fn mux_mp4(annexb: &[u8], from: usize) -> Vec<u8> {
    use cfa4_isobmff::{Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
    let all = cfa4_vvc::annexb_access_units(annexb);
    let aus = all.get(from..).unwrap();
    // presentation time in frames: the picture order count, shifted to start at 0 (the pictures
    // a decoder drops, RASL pictures of a leading CRA, keep their place in time)
    let pocs: Vec<i64> = cfa4_vvc::poc::picture_orders(aus).into_iter().map(|o| o.expect("picture order").poc).collect();
    let min = *pocs.iter().min().unwrap();
    let pts: Vec<i64> = pocs.iter().map(|p| p - min).collect();
    // a composition time never precedes the decoding time
    let delay = pts.iter().enumerate().map(|(i, &p)| i as i64 - p).max().unwrap().max(0);
    let is_param = |n: &[u8]| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| matches!(h.nal_type, cfa4_vvc::NalType::Sps | cfa4_vvc::NalType::Pps));
    let params: Vec<Vec<u8>> = aus[0].nals.iter().filter(|n| is_param(n)).map(|n| n.to_vec()).collect();
    let sps = aus[0].nals.iter().find_map(|n| cfa4_vvc::Sps::parse(n).ok()).unwrap();
    let (w, h) = sps.cropped_size().unwrap();
    let mut vvcc = vec![0u8; 4];
    vvcc.extend(cfa4_vvc::VvcConfig::build(4, &params).unwrap());
    let mut mux = Mp4Writer::new(std::io::Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = mux.add_track(TrackConfig::new(SampleEntry::vvc(vvcc, w as u16, h as u16), 24_000)).unwrap();
    for (i, au) in aus.iter().enumerate() {
        let data: Vec<u8> = au.nals.iter().filter(|n| !is_param(n)).flat_map(|n| (n.len() as u32).to_be_bytes().into_iter().chain(n.iter().copied())).collect();
        let s = WriteSample { data: &data, duration: 1000, composition_offset: ((pts[i] + delay - i as i64) * 1000) as i32, is_sync: au.is_random_access() };
        mux.write_sample(t, s).unwrap();
    }
    mux.finish().unwrap().into_inner()
}

/// Opens `file` and compares every frame, then seeks around.
fn check(ctx: &str, file: &Path, want: &[Vec<u8>]) {
    let bytes: Arc<[u8]> = std::fs::read(file).unwrap().into();
    let src = cfa4_codecs::open_bytes(file.file_name().unwrap().to_str().unwrap(), bytes).unwrap_or_else(|e| panic!("{ctx}: {e}"));
    let info = src.info().clone();
    let v = info.video.clone().unwrap_or_else(|| panic!("{ctx}: no video stream"));
    assert_eq!((v.width, v.height), (330, 202), "{ctx}");
    assert!(v.codec.contains("VVC"), "{ctx}: codec label {}", v.codec);
    let rate = v.frame_rate;
    let shown = rate.frame_at(info.duration) as usize;
    assert!(shown.abs_diff(want.len()) <= 1, "{ctx}: {shown} frames announced ({:?} at {:?}), FFmpeg shows {}", info.duration, v.frame_rate, want.len());
    let n = want.len();
    let order: Vec<usize> = (0..n).chain([n - 1, 1, n / 2, 0, n - 2, 3]).collect();
    for i in order {
        let f = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(i as i64))).unwrap_or_else(|e| panic!("{ctx}: frame {i}: {e}"));
        assert!(packed(&f) == want[i], "{ctx}: frame {i} differs from FFmpeg");
    }
}

/// `exts`: the containers to make. A Matroska file whose first picture is an IDR with RADL pictures
/// shown before it stores them with negative timestamps, which a player starts after (as for any
/// codec); only the CRA stream is compared there.
fn run(ctx: &str, from_cra: bool, exts: &[&str]) {
    let (Some(helper), Some(ffm)) = (helper(), ffmpeg()) else { return skip(ctx, "helper or FFmpeg with vvc missing") };
    let Ok(raw) = std::fs::read(root().join("target/fixtures/vvc/testsrc-330x202-24f-ip8.266")) else {
        return skip(ctx, "fixtures missing (scripts/dev/vvc-decoder.py fixtures)");
    };
    vvc_external::set_helper(Some(helper));
    let dir = Dir::new(if from_cra { "cra" } else { "all" });
    let aus = cfa4_vvc::annexb_access_units(&raw);
    let from = if from_cra {
        aus.iter()
            .position(|au| au.nals.iter().any(|n| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| h.nal_type == cfa4_vvc::NalType::Cra)))
            .expect("a CRA picture")
    } else {
        0
    };
    let mp4 = dir.0.join("in.mp4");
    std::fs::write(&mp4, mux_mp4(&raw, from)).unwrap();
    // the oracle decodes the same access units as a raw stream
    let raw_tail = dir.0.join("in.266");
    let tail: Vec<u8> = aus[from..].iter().flat_map(|au| au.nals.iter().flat_map(|n| [0, 0, 0, 1].into_iter().chain(n.iter().copied()))).collect();
    std::fs::write(&raw_tail, tail).unwrap();
    let want = oracle(&ffm, &raw_tail);
    assert!(!want.is_empty());
    if from_cra {
        assert!(want.len() < aus.len() - from, "FFmpeg shows the RASL pictures of the leading CRA");
    }
    for ext in exts {
        let out = dir.0.join(format!("out.{ext}"));
        ff(&ffm, &["-i", mp4.to_str().unwrap(), "-c", "copy", out.to_str().unwrap()]);
        check(&format!("{ctx} .{ext}"), &out, &want);
    }
}

#[test]
fn mpegts_shows_the_radl_pictures_of_an_idr() {
    run("vvc_containers::mpegts_with_leading_radl_pictures", false, &["ts"]);
}

#[test]
fn a_file_that_starts_at_a_cra_does_not_show_its_rasl_pictures() {
    run("vvc_containers::a_file_that_starts_at_a_cra", true, &["mkv", "ts"]);
}
