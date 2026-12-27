// SPDX-License-Identifier: GPL-3.0-or-later
//! Bit-exactness against the PKU-VCL AVS2 reference software xRD1.0, the third independent oracle
//! next to davs2 and xavs2 (`davs2_oracle.rs`). `scripts/ci/install-xrd-oracle.sh` builds `xrdenc` and
//! `xrddec` from the archive named by `CFA4_XRD_SRC` (it has no public repository; the archive and
//! every stream stay out of the repository). Test streams are encoded here by `xrdenc` from a
//! synthetic moving picture (into `target/fixtures/avs2/`, never committed) and decoded by this
//! crate, by `xrddec` and, when installed, by davs2; every output picture must be equal, in the same
//! order, and equal to the encoder's own reconstruction. `davs2_oracle.rs` holds the other direction:
//! the streams of xavs2 decoded by xrddec.
//!
//! `CFA4_XRD_ORACLE_DIR` names the directory holding `xrdenc` and `xrddec`; unset, the build
//! directory of the install script (`target/xrd-oracle/bin`) and then `PATH` are searched.
//! `CFA4_AVS2_ORACLE_DIR` is the one of `davs2_oracle.rs`. The tests skip when a tool is missing.
//!
//! What was measured with xRD1.0 (built by the script, gcc 13, x86-64, no assembly):
//! - xrddec decodes everything xrdenc writes here to exactly xrdenc's reconstruction, as do davs2 and
//!   this crate.
//! - Main 10 streams with 8-bit output: the reference software (xrddec, xrdenc's reconstruction and
//!   davs2's 10-bit build alike) rounds a 10-bit sample to 8 bits with `(v + 2) >> 2` and casts the
//!   result to a byte without saturating, so the 10-bit values 1022 and 1023 become 0. This crate
//!   saturates to 255. Nothing else differs; `same_output` allows exactly that one pair (reference 0,
//!   this crate 255) for Main 10 and counts it. The davs2 oracle tests do not meet it because their
//!   sources stay clear of the top of the range.
//! - xrddec does not decode every xavs2 stream like davs2 does: the B pictures 1 and 2 of the streams
//!   with a group of pictures that is not full, or a closed one, come out different (large
//!   differences from the first coding tree block on), all other pictures are equal.
//!   `XRD_DIFFERS` in `davs2_oracle.rs` lists the streams and what was measured, among it that
//!   xRD1.0 keeps other reference indices for B_Skip and B_Direct blocks than davs2 does (not the
//!   whole cause). The reconstruction of xavs2, davs2 and this crate agree with each other. Which
//!   follows the standard (GB/T 33475.2-2016) is not settled here: the text is not available.
//! - xrdenc with `slice_num` above 1: the encoder's reconstruction equals neither decoder, and xrddec
//!   and davs2 differ from each other, with and without the loop filters. `multi_slice_streams`
//!   shows it and is ignored by default.
//! - xrdenc ignores or rejects some options (`SAOEnable`, `ALFEnable`, `IntraPeriod` change nothing in
//!   the default random access; `cfg_type=4` without `gop_size=1` and `cfg_type=3` do not encode), so the cases
//!   below stay with the options that were seen to work and every case checks the picture count.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn tool(var: &str, name: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os(var) {
        return Path::new(&dir).join(name);
    }
    if var == "CFA4_XRD_ORACLE_DIR" {
        let built = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xrd-oracle/bin").join(name);
        if built.is_file() {
            return built;
        }
    }
    PathBuf::from(name)
}

fn xrd(name: &str) -> PathBuf {
    tool("CFA4_XRD_ORACLE_DIR", name)
}

fn have(path: &Path) -> bool {
    // The tools print their usage and exit without arguments; spawning is what is checked.
    Command::new(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn fixtures() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/avs2");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A moving test picture (as in `davs2_oracle.rs`): diagonal gradients, a sliding checkerboard, a
/// bouncing block and deterministic noise.
fn source(w: usize, h: usize, frames: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 3 / 2 * frames);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 17) as i32 - 8
    };
    for f in 0..frames {
        let (bx, by) = ((f * 7) % w.max(1), (f * 3) % h.max(1));
        for y in 0..h {
            for x in 0..w {
                let mut v = ((x + y + f * 2) * 255 / (w + h)) as i32;
                if ((x + f * 3) / 16 + y / 16) % 2 == 0 && y > h / 2 {
                    v = 255 - v;
                }
                if x.abs_diff(bx) < 24 && y.abs_diff(by) < 20 {
                    v = (v + 96) % 256;
                }
                out.push((v + noise()).clamp(0, 255) as u8);
            }
        }
        for c in 0..2 {
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    let v = 128 + ((x * (c + 1) + y * (2 - c) + f * 4) % 96) as i32 - 48;
                    out.push((v + noise() / 2).clamp(0, 255) as u8);
                }
            }
        }
    }
    out
}

/// This crate's pictures in output order: 8-bit samples as bytes, deeper ones as 16-bit little endian
/// (not met here: the encoder's input has 8 bits, so the output has too).
fn decode(data: &[u8]) -> Vec<u8> {
    let mut dec = cfa4_avs2::Decoder::new();
    let mut out = Vec::new();
    let mut put = |f: &cfa4_avs2::Frame| {
        for p in &f.planes {
            if f.bit_depth > 8 {
                p.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
            } else {
                out.extend(p.iter().map(|&v| v as u8));
            }
        }
    };
    for (i, pkt) in cfa4_avs2::split_packets(data).into_iter().enumerate() {
        for f in dec.decode(pkt, i as i64).unwrap_or_else(|e| panic!("packet {i}: {e}")) {
            put(&f);
        }
    }
    for f in dec.flush() {
        put(&f);
    }
    out
}

/// Whether the reference output `want` and ours are equal; for streams coded with more than 8 bits
/// the reference's wrap of the rounded top values to 0 is allowed (see the module documentation).
/// Returns how many samples that applied to.
fn same_output(depth: usize, want: &[u8], ours: &[u8]) -> Option<usize> {
    if want.len() != ours.len() {
        return None;
    }
    let mut wraps = 0;
    for (&w, &o) in want.iter().zip(ours) {
        if w != o {
            if depth > 8 && w == 0 && o == 255 {
                wraps += 1;
            } else {
                return None;
            }
        }
    }
    Some(wraps)
}

fn first_difference(a: &[u8], b: &[u8]) -> String {
    match a.iter().zip(b).position(|(x, y)| x != y) {
        Some(i) => format!("first difference at byte {i}"),
        None => format!("sizes {} and {}", a.len(), b.len()),
    }
}

/// The last lines an oracle tool printed, for a failure message.
fn tail(out: &std::process::Output) -> String {
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(6)..].join(" | ")
}

struct Case<'a> {
    name: &'a str,
    w: usize,
    h: usize,
    frames: usize,
    /// Coding bit depth: 8, or 10 (Main10; the input has 8 bits, so the stream signals 8-bit output
    /// and every decoder rounds the 10-bit pictures to 8 bits, the encoder's reconstruction too).
    depth: usize,
    /// `Name=Value` options of xrdenc.
    args: &'a [&'a str],
}

/// What each decoder made of one stream, for `run`.
struct Decoded {
    ours: Vec<u8>,
    xrddec: Vec<u8>,
    recon: Vec<u8>,
    davs2: Option<Vec<u8>>,
}

// Like xavs2, xrdenc copies its options into fixed-size buffers; it runs inside the fixtures
// directory and gets bare file names, so a long CI checkout path cannot overflow them.
fn encode_and_decode(case: &Case<'_>) -> Result<Decoded, String> {
    let dir = fixtures();
    let input = dir.join(format!("{}.xrd.src.yuv", case.name));
    std::fs::write(&input, source(case.w, case.h, case.frames)).unwrap();
    let stream = dir.join(format!("{}.xrd.avs2", case.name));
    let recon = dir.join(format!("{}.xrd.rec.yuv", case.name));
    let _ = std::fs::remove_file(&stream);
    let mut cmd = Command::new(xrd("xrdenc"));
    cmd.current_dir(&dir)
        .arg("-p")
        .arg(format!("InputFile={}.xrd.src.yuv", case.name))
        .args(["-p", &format!("SourceWidth={}", case.w), "-p", &format!("SourceHeight={}", case.h)])
        .args(["-p", &format!("FramesToBeEncoded={}", case.frames), "-p", "FrameRate=3"])
        .args(["-p", &format!("SampleBitDepth={}", case.depth), "-p", "InputSampleBitDepth=8"])
        .args(["-p", "thread_frames=1", "-p", "thread_rows=1"])
        .args(["-p", &format!("OutputFile={}.xrd.avs2", case.name), "-p", &format!("ReconFile={}.xrd.rec.yuv", case.name)]);
    for a in case.args {
        cmd.args(["-p", a]);
    }
    let out = cmd.stdin(Stdio::null()).output().unwrap();
    if !out.status.success() {
        return Err(format!("xrdenc failed ({}): {}", out.status, tail(&out)));
    }
    let data = std::fs::read(&stream).map_err(|e| format!("no stream: {e}"))?;
    let ours = decode(&data);
    let reference = dir.join(format!("{}.xrd.xrddec.yuv", case.name));
    let out = Command::new(xrd("xrddec")).current_dir(&dir).arg("-i").arg(&stream).arg("-o").arg(&reference).stdin(Stdio::null()).output().unwrap();
    if !out.status.success() {
        return Err(format!("xrddec failed ({}): {}", out.status, tail(&out)));
    }
    let davs2 = tool("CFA4_AVS2_ORACLE_DIR", if case.depth > 8 { "davs2-10bit" } else { "davs2" });
    let davs2_out = if have(&davs2) {
        let yuv = dir.join(format!("{}.xrd.davs2.yuv", case.name));
        let status = Command::new(&davs2).arg("-i").arg(&stream).arg("-o").arg(&yuv).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
        if !status.success() {
            return Err("davs2 failed".into());
        }
        Some(std::fs::read(&yuv).unwrap())
    } else {
        None
    };
    Ok(Decoded { ours, xrddec: std::fs::read(&reference).unwrap(), recon: std::fs::read(&recon).unwrap(), davs2: davs2_out })
}

fn run(cases: &[Case<'_>]) {
    if !have(&xrd("xrdenc")) || !have(&xrd("xrddec")) {
        eprintln!("SKIPPED (xRD oracle): xrdenc or xrddec is not installed (scripts/ci/install-xrd-oracle.sh, CFA4_XRD_SRC)");
        return;
    }
    for case in cases {
        let d = encode_and_decode(case).unwrap_or_else(|e| panic!("{}: {e}", case.name));
        let size = case.w * case.h * 3 / 2;
        assert_eq!(d.ours.len(), size * case.frames, "{}: decoded size", case.name);
        let mut wraps = 0;
        let mut check = |what: &str, want: &[u8]| match same_output(case.depth, want, &d.ours) {
            Some(n) if what == "xrddec" => wraps = n,
            Some(_) => {}
            None => panic!("{}: differs from {what}, {}", case.name, first_difference(want, &d.ours)),
        };
        check("xrddec", &d.xrddec);
        check("xrdenc's reconstruction", &d.recon);
        if let Some(davs2) = &d.davs2 {
            check("davs2", davs2);
        }
        let wrapped = if wraps > 0 { format!("; {wraps} top-of-range samples wrapped to 0 in the references") } else { String::new() };
        eprintln!(
            "{}: {} pictures bit-exact (xrddec, xrdenc reconstruction{}){wrapped}",
            case.name,
            case.frames,
            if d.davs2.is_some() { ", davs2" } else { "" }
        );
    }
}

#[test]
fn random_access_matches_xrddec() {
    run(&[
        Case { name: "ra", w: 176, h: 144, frames: 9, depth: 8, args: &[] },
        Case { name: "ra_cif", w: 352, h: 288, frames: 9, depth: 8, args: &[] },
        Case { name: "ra_lcu32", w: 176, h: 144, frames: 9, depth: 8, args: &["MaxSizeInBit=5"] },
        Case { name: "ra_rdoq_wq", w: 176, h: 144, frames: 9, depth: 8, args: &["WQEnable=1", "RdoqLevel=0"] },
    ]);
}

#[test]
fn low_delay_and_intra_match_xrddec() {
    run(&[
        Case { name: "ldp", w: 176, h: 144, frames: 9, depth: 8, args: &["cfg_type=1", "gop_size=-1", "NumberBFrames=0"] },
        Case { name: "ldp_f", w: 176, h: 144, frames: 9, depth: 8, args: &["cfg_type=1", "gop_size=-1", "NumberBFrames=0", "FFRAMEEnable=1"] },
        Case { name: "intra", w: 176, h: 144, frames: 5, depth: 8, args: &["cfg_type=4", "gop_size=1", "IntraPeriod=1", "NumberBFrames=0"] },
    ]);
}

#[test]
fn parameters_match_xrddec() {
    run(&[
        Case { name: "rate_control", w: 176, h: 144, frames: 9, depth: 8, args: &["RateControl=1", "TargetBitRate=200000"] },
        Case {
            name: "loop_filter_offsets",
            w: 176,
            h: 144,
            frames: 9,
            depth: 8,
            args: &["LoopFilterParameter=1", "LoopFilterAlphaOffset=3", "LoopFilterBetaOffset=-2"],
        },
        Case { name: "qp", w: 176, h: 144, frames: 9, depth: 8, args: &["initial_qp=22"] },
    ]);
}

/// Main 10 with 10-bit coding precision (davs2 is the 10-bit build of the install script).
#[test]
fn main10_matches_xrddec() {
    run(&[
        Case { name: "main10_ra", w: 176, h: 144, frames: 9, depth: 10, args: &["ProfileID=34"] },
        Case { name: "main10_ld", w: 176, h: 144, frames: 9, depth: 10, args: &["ProfileID=34", "cfg_type=1", "gop_size=-1", "NumberBFrames=0"] },
    ]);
}

/// Known disagreement, kept to reproduce it (`cargo test -p cfa4-avs2 --test xrd_oracle -- --ignored`):
/// streams of xrdenc with several slices decode differently in xrddec and davs2, and neither equals the
/// encoder's reconstruction. The first picture, an intra picture, already differs.
#[test]
#[ignore = "xrdenc multi-slice streams: xrddec, davs2 and the encoder disagree (see the module documentation)"]
fn multi_slice_streams() {
    run(&[Case { name: "slices", w: 176, h: 144, frames: 5, depth: 8, args: &["slice_num=2"] }]);
}
