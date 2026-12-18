// SPDX-License-Identifier: GPL-3.0-or-later
//! Bit-exact tests of the Main-profile tools against Samsung's xevd v0.8.0 Main build (`xevdm_app`),
//! the code this crate ports. The streams come from xeve v0.7.1's Main build (`xevem_app`) with the
//! tool flags switched through the environment variable `XEVE_TOOLS` that the test-only patch
//! `scripts/ci/xeve-tools-env.patch` adds; every tool group of the port has its cases here, each
//! with the tools of the earlier groups on and the rest off. Every output picture must equal
//! xevd's, in the same order. The tools are external test oracles built by
//! `scripts/ci/install-evc-oracle.sh` (or found in `CFA4_EVC_ORACLE_DIR`); the tests skip when they
//! (or ffmpeg) are missing.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cfa4_evc::{Chroma, Decoder, Frame, split_nal_units};

/// A tool on `PATH` (or in `CFA4_EVC_ORACLE_DIR`).
fn tool(name: &str) -> Option<PathBuf> {
    let dirs = std::env::var_os("CFA4_EVC_ORACLE_DIR").into_iter().chain(std::env::var_os("PATH")).flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>());
    dirs.map(|d| d.join(name)).find(|p| p.is_file())
}

fn dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/evc/xevd-main");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn decode(data: &[u8]) -> Result<Vec<Frame>, cfa4_evc::Error> {
    let mut d = Decoder::new();
    let mut out = Vec::new();
    for nal in split_nal_units(data) {
        if let Some(f) = d.decode_nal(nal)? {
            out.push(f);
        }
    }
    out.extend(d.flush());
    Ok(out)
}

/// A picture as xevd writes it with `--output-bit-depth 10`: planar, 16-bit little endian samples.
fn as_xevd_bytes(f: &Frame) -> Vec<u8> {
    let planes = if f.chroma == Chroma::Mono { 1 } else { 3 };
    let mut out = Vec::new();
    for p in f.planes.iter().take(planes) {
        for &s in p {
            out.extend_from_slice(&s.to_le_bytes());
        }
    }
    out
}

fn run_xevd(xevd: &Path, name: &str, evc: &Path) -> Vec<u8> {
    let yuv = evc.with_extension("xevd.yuv");
    let o = Command::new(xevd).args(["-v", "0", "-i"]).arg(evc).arg("-o").arg(&yuv).args(["--output-bit-depth", "10"]).output().unwrap();
    assert!(o.status.success(), "{name}: xevd failed: {}", String::from_utf8_lossy(&o.stderr));
    std::fs::read(&yuv).unwrap()
}

/// Checks this crate's pictures of `evc` against xevd's; panics on the first difference.
fn compare(xevd: &Path, name: &str, evc: &Path) {
    let want = run_xevd(xevd, name, evc);
    let got = decode(&std::fs::read(evc).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut pos = 0usize;
    for (i, f) in got.iter().enumerate() {
        let g = as_xevd_bytes(f);
        let w = want.get(pos..pos + g.len()).unwrap_or_else(|| panic!("{name}: xevd gave fewer pictures ({i})"));
        if g != w {
            let at = g.iter().zip(w).position(|(a, b)| a != b).unwrap_or(0);
            let _ = std::fs::write(evc.with_extension("ours.yuv"), got.iter().flat_map(as_xevd_bytes).collect::<Vec<u8>>());
            panic!("{name}: picture {i} (poc {}) differs at byte {at} of {}", f.poc, g.len());
        }
        pos += g.len();
    }
    assert_eq!(pos, want.len(), "{name}: xevd gave more pictures than {}", got.len());
}

struct Enc {
    name: &'static str,
    size: (u32, u32),
    frames: u32,
    /// `XEVE_TOOLS`: the tool flags to change from the Main profile's defaults (all on).
    tools: &'static str,
    args: &'static [&'static str],
}

/// Every tool but the ones listed in `ON` switched off.
const OFF: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";

/// Tools of the iqt group: iqt with the coefficient tools it builds on.
const IQT: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=0";

/// iqt with ATS (intra and inter).
const ATS: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";

/// ATS plus extended intra prediction.
const EIPD: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";

/// Extended intra prediction plus the Hadamard transform domain filter.
const ADDB: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=0,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const ALF: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const BTT: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0,cb_max=6";
const BTT_BARE: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=0,cb_max=6";
const SUCO: &str =
    "btt=1,suco=1,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0,cb_max=6";
const SUCO_BARE: &str =
    "btt=1,suco=1,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=0,cb_max=6";
const CTU128: &str =
    "btt=1,suco=1,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const CTU128_BARE: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Advanced motion vector prediction alone (no HMVP, AMVR, MMVD, DMVR, affine, btt) on top of the ALF group.
const ADMVP: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const ADMVP_BARE: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Adds history based motion vector prediction and adaptive motion vector resolution.
const HMVP_AMVR: &str =
    "btt=0,suco=0,amvr=1,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const HMVP_ONLY: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=1,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const AMVR_ONLY: &str =
    "btt=0,suco=0,amvr=1,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Adds merge with motion vector differences (mmvd).
const MMVD: &str = "btt=0,suco=0,amvr=1,mmvd=1,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const MMVD_BARE: &str =
    "btt=0,suco=0,amvr=0,mmvd=1,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const MMVD_NOHMVP: &str =
    "btt=0,suco=0,amvr=0,mmvd=1,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=1,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const MMVD_HMVP: &str =
    "btt=0,suco=0,amvr=0,mmvd=1,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=1,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const DMVR_HMVP: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=1,addb=0,alf=0,htdf=0,admvp=1,hmvp=1,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const DMVR_MMVD: &str =
    "btt=0,suco=0,amvr=0,mmvd=1,affine=0,dmvr=1,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const DMVR_AMVR: &str =
    "btt=0,suco=0,amvr=1,mmvd=0,affine=0,dmvr=1,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const DMVR_ADDB: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=1,addb=1,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
const DMVR_ALF: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=1,addb=0,alf=1,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Adds decoder side motion vector refinement (DMVR).
const DMVR: &str = "btt=0,suco=0,amvr=1,mmvd=1,affine=0,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const DMVR_BARE: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=1,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Adds affine motion compensation (with and without the other inter tools).
const AFFINE: &str =
    "btt=0,suco=0,amvr=1,mmvd=1,affine=1,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
const AFFINE_BARE: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=1,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0";
/// Binary and ternary splits with advanced motion vector prediction: the local dual tree (mode constraints, chroma-only units).
const MODECONS: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0,cb_max=6";
const MODECONS_BARE: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=1,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=0,cb_max=6";
const MODECONS_ALL: &str =
    "btt=1,suco=1,amvr=1,mmvd=1,affine=1,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";
/// Current-picture referencing (`ibc=1` needs eipd): without and with advanced motion vector prediction, and with every tool.
const IBC_BASE: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=1,dra=0";
const IBC_ADDB: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=1,dra=0";
const IBC_NOCM: &str =
    "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=1,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=1,dra=0";
const IBC_MODECONS: &str =
    "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=1,dra=0,cb_max=6";
const IBC_ALL: &str =
    "btt=1,suco=1,amvr=1,mmvd=1,affine=1,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=1,dra=0";
/// Tiles and slices (`tile_cols`/`tile_rows`/`slices`/`lf_across` are test-patch keys, see scripts/ci/xeve-tools-env.patch).
const TILE_BARE: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0,tile_cols=2,tile_rows=2,tile_uniform=1,slices=1,lf_across=1";
const TILE_ALL: &str = "btt=1,suco=1,amvr=1,mmvd=1,affine=1,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=1,dra=0,tile_cols=2,tile_rows=2,tile_uniform=1,slices=1,lf_across=1";
const TILE_ALL_NOACROSS: &str = "btt=1,suco=1,amvr=1,mmvd=1,affine=1,dmvr=1,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=1,dra=0,tile_cols=2,tile_rows=2,tile_uniform=1,slices=1,lf_across=0";
const TILE_NONUNI: &str = "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0,tile_cols=3,tile_rows=2,tile_uniform=0,col_w=1;2,row_h=1,slices=1,lf_across=1";
/// (xeve v0.7.1 aborts on `alf=1` with several slices, so the slice case has no adaptive loop filter.)
const TILE_SLICES: &str = "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=0,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=1,ats=1,ibc=0,dra=0,tile_cols=2,tile_rows=2,tile_uniform=1,slices=2,slice_tiles=0;1;2;3,lf_across=1";
/// Dynamic range adjustment (the APS parameters are test-patch keys `dra_*`).
const DRA_BARE: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=1,dra_n=4,dra_range=64;256;512;768,dra_scale=1.2;1.0;0.9;1.1,dra_cb=1.0,dra_cr=1.0,dra_qps=0.0,dra_qpo=0.0,dra_hist=1.0";
const DRA_CHROMA: &str = "btt=1,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=1,htdf=1,admvp=1,hmvp=1,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=1,dra_n=3,dra_range=64;300;700,dra_scale=0.8;1.3;1.0,dra_cb=1.4,dra_cr=0.7,dra_qps=0.0,dra_qpo=0.0,dra_hist=1.0";
const DRA_ONE: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=1,alf=0,htdf=0,admvp=1,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=0,ibc=0,dra=1,dra_n=1,dra_range=64,dra_scale=1.5,dra_cb=0.5,dra_cr=2.0,dra_qps=0.0,dra_qpo=0.0,dra_hist=1.0";
const HTDF: &str = "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=1,admvp=0,hmvp=0,eipd=1,iqt=1,cm_init=1,adcc=1,rpl=0,pocs=0,ats=1,ibc=0,dra=0";

/// The streams of the tool groups that are implemented, 10-bit (xeve v0.7.1 crashes on 8-bit
/// coding). `-I` must be a multiple of the GOP (`-b` + 1).
const ENCODED: &[Enc] = &[
    // CB-17.2a: the Main profile's high-level syntax with every tool off.
    Enc { name: "m_off_ra_b7", size: (192, 128), frames: 17, tools: OFF, args: &["-b", "7"] },
    Enc { name: "m_off_ld_p", size: (160, 96), frames: 10, tools: OFF, args: &["-b", "0", "-q", "34"] },
    Enc { name: "m_off_intra", size: (128, 96), frames: 3, tools: OFF, args: &["-I", "1", "-b", "0", "-q", "24"] },
    // reference picture lists in the parameter sets and slice headers, signalled POC LSBs
    Enc {
        name: "m_rpl_ra_b15",
        size: (192, 128),
        frames: 20,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,ats=0,ibc=0,dra=0",
        args: &["-b", "15"],
    },
    Enc {
        name: "m_rpl_ld",
        size: (160, 96),
        frames: 10,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,ats=0,ibc=0,dra=0",
        args: &["-b", "0", "-q", "34"],
    },
    Enc {
        name: "m_rpl_keyint",
        size: (198, 110),
        frames: 18,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,cm_init=0,adcc=0,ats=0,ibc=0,dra=0",
        args: &["-b", "3", "-I", "8", "-q", "30"],
    },
    // CB-17.2b: context model initialisation (cm_init) and advanced coefficient coding (adcc)
    Enc {
        name: "m_cm_ra_b7",
        size: (192, 128),
        frames: 17,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,adcc=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0",
        args: &["-b", "7"],
    },
    Enc {
        name: "m_cm_adcc_ra_b7",
        size: (192, 128),
        frames: 17,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0",
        args: &["-b", "7"],
    },
    Enc {
        name: "m_cm_adcc_ld_q22",
        size: (160, 96),
        frames: 10,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0",
        args: &["-b", "0", "-q", "22"],
    },
    Enc {
        name: "m_cm_adcc_intra_q18",
        size: (128, 96),
        frames: 3,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0",
        args: &["-I", "1", "-b", "0", "-q", "18"],
    },
    Enc {
        name: "m_cm_adcc_odd_q40",
        size: (198, 110),
        frames: 12,
        tools: "btt=0,suco=0,amvr=0,mmvd=0,affine=0,dmvr=0,addb=0,alf=0,htdf=0,admvp=0,hmvp=0,eipd=0,iqt=0,rpl=0,pocs=0,ats=0,ibc=0,dra=0",
        args: &["-b", "3", "-I", "8", "-q", "40"],
    },
    // CB-17.2c: improved quantisation and transforms (iqt, ATS off).
    Enc { name: "m_iqt_ra_b7", size: (192, 128), frames: 17, tools: IQT, args: &["-b", "7"] },
    Enc { name: "m_iqt_ld_q22", size: (160, 96), frames: 10, tools: IQT, args: &["-b", "0", "-q", "22"] },
    Enc { name: "m_iqt_intra_q16", size: (128, 96), frames: 3, tools: IQT, args: &["-I", "1", "-b", "0", "-q", "16"] },
    Enc { name: "m_iqt_odd_q38", size: (198, 110), frames: 12, tools: IQT, args: &["-b", "3", "-I", "8", "-q", "38"] },
    // CB-17.2d: adaptive transform selection (intra DST-VII / DCT-VIII, inter sub-block transforms).
    Enc { name: "m_ats_ra_b7", size: (192, 128), frames: 17, tools: ATS, args: &["-b", "7"] },
    Enc { name: "m_ats_ld_q24", size: (160, 96), frames: 10, tools: ATS, args: &["-b", "0", "-q", "24"] },
    Enc { name: "m_ats_intra_q18", size: (128, 96), frames: 3, tools: ATS, args: &["-I", "1", "-b", "0", "-q", "18"] },
    Enc { name: "m_ats_odd_q34", size: (198, 110), frames: 12, tools: ATS, args: &["-b", "3", "-I", "8", "-q", "34"] },
    // CB-17.2e: extended intra prediction (33 modes, MPM lists, chroma modes).
    Enc { name: "m_eipd_ra_b7", size: (192, 128), frames: 17, tools: EIPD, args: &["-b", "7"] },
    Enc { name: "m_eipd_ld_q24", size: (160, 96), frames: 10, tools: EIPD, args: &["-b", "0", "-q", "24"] },
    Enc { name: "m_eipd_intra_q18", size: (128, 96), frames: 3, tools: EIPD, args: &["-I", "1", "-b", "0", "-q", "18"] },
    Enc { name: "m_eipd_intra_q34", size: (198, 110), frames: 3, tools: EIPD, args: &["-I", "1", "-b", "0", "-q", "34"] },
    Enc { name: "m_eipd_odd_q30", size: (198, 110), frames: 12, tools: EIPD, args: &["-b", "3", "-I", "8", "-q", "30"] },
    // CB-17.2f: Hadamard transform domain filter.
    Enc { name: "m_htdf_ra_b7", size: (192, 128), frames: 17, tools: HTDF, args: &["-b", "7"] },
    Enc { name: "m_htdf_ld_q30", size: (160, 96), frames: 10, tools: HTDF, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_htdf_intra_q27", size: (128, 96), frames: 3, tools: HTDF, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_htdf_odd_q36", size: (198, 110), frames: 12, tools: HTDF, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_addb_ra_b7", size: (192, 128), frames: 17, tools: ADDB, args: &["-b", "7"] },
    Enc { name: "m_addb_ld_q30", size: (160, 96), frames: 10, tools: ADDB, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_addb_intra_q27", size: (128, 96), frames: 3, tools: ADDB, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_addb_odd_q36", size: (198, 110), frames: 12, tools: ADDB, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_alf_ra_b7", size: (192, 128), frames: 17, tools: ALF, args: &["-b", "7"] },
    Enc { name: "m_alf_ld_q30", size: (160, 96), frames: 10, tools: ALF, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_alf_intra_q27", size: (128, 96), frames: 3, tools: ALF, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_alf_odd_q36", size: (198, 110), frames: 12, tools: ALF, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_dq_ra_b7", size: (192, 128), frames: 17, tools: ADDB, args: &["-b", "7", "--aq-mode", "1"] },
    Enc { name: "m_dq_ld_q30", size: (160, 96), frames: 10, tools: ADDB, args: &["-b", "0", "-q", "30", "--aq-mode", "1"] },
    Enc { name: "m_dq_intra_q27", size: (128, 96), frames: 3, tools: ADDB, args: &["-I", "1", "-b", "0", "-q", "27", "--aq-mode", "1"] },
    Enc { name: "m_dq_off_odd_q36", size: (198, 110), frames: 12, tools: OFF, args: &["-b", "3", "-I", "8", "-q", "36", "--aq-mode", "1"] },
    Enc { name: "m_btt_ra_b7", size: (192, 128), frames: 17, tools: BTT, args: &["-b", "7"] },
    Enc { name: "m_btt_ld_q30", size: (160, 96), frames: 10, tools: BTT, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_btt_intra_q27", size: (128, 96), frames: 3, tools: BTT, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_btt_odd_q36", size: (198, 110), frames: 12, tools: BTT, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_bttbare_intra_q27", size: (128, 96), frames: 3, tools: BTT_BARE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_suco_bare_intra_q27", size: (128, 96), frames: 3, tools: SUCO_BARE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_suco_ra_b7", size: (192, 128), frames: 17, tools: SUCO, args: &["-b", "7"] },
    Enc { name: "m_suco_ld_q30", size: (160, 96), frames: 10, tools: SUCO, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_suco_intra_q27", size: (128, 96), frames: 3, tools: SUCO, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_suco_odd_q36", size: (198, 110), frames: 12, tools: SUCO, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_ctu128_bare_intra_q51", size: (256, 192), frames: 3, tools: CTU128_BARE, args: &["-I", "1", "-b", "0", "-q", "51"] },
    Enc { name: "m_ctu128_ld_q51", size: (256, 192), frames: 6, tools: CTU128_BARE, args: &["-b", "0", "-q", "51"] },
    Enc { name: "m_ctu128_ra_b7", size: (320, 192), frames: 17, tools: CTU128, args: &["-b", "7", "-q", "42"] },
    // CB-17.2n: advanced motion vector prediction (merge candidates, temporal candidates, AMVP, bi_idx, 16/32-phase filters)
    Enc { name: "m_admvp_bare_ld_q34", size: (160, 96), frames: 10, tools: ADMVP_BARE, args: &["-b", "0", "-q", "34"] },
    Enc { name: "m_admvp_bare_ra_b7", size: (192, 128), frames: 17, tools: ADMVP_BARE, args: &["-b", "7"] },
    Enc { name: "m_admvp_ld_q30", size: (160, 96), frames: 10, tools: ADMVP, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_admvp_ra_b7", size: (192, 128), frames: 17, tools: ADMVP, args: &["-b", "7"] },
    Enc { name: "m_admvp_intra_q27", size: (128, 96), frames: 3, tools: ADMVP, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_admvp_odd_q36", size: (198, 110), frames: 12, tools: ADMVP, args: &["-b", "3", "-I", "8", "-q", "36"] },
    // CB-17.2o: history based motion vector prediction (hmvp) and adaptive motion vector resolution (amvr)
    Enc { name: "m_hmvp_bare_ld_q34", size: (160, 96), frames: 10, tools: HMVP_ONLY, args: &["-b", "0", "-q", "34"] },
    Enc { name: "m_hmvp_bare_ra_b7", size: (192, 128), frames: 17, tools: HMVP_ONLY, args: &["-b", "7"] },
    Enc { name: "m_amvr_bare_ld_q30", size: (160, 96), frames: 10, tools: AMVR_ONLY, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_amvr_bare_ra_b7", size: (192, 128), frames: 17, tools: AMVR_ONLY, args: &["-b", "7"] },
    Enc { name: "m_hmvpamvr_ld_q30", size: (160, 96), frames: 10, tools: HMVP_AMVR, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_hmvpamvr_ra_b7", size: (192, 128), frames: 17, tools: HMVP_AMVR, args: &["-b", "7"] },
    Enc { name: "m_hmvpamvr_odd_q36", size: (198, 110), frames: 12, tools: HMVP_AMVR, args: &["-b", "3", "-I", "8", "-q", "36"] },
    // CB-17.2p: merge with motion vector differences (mmvd)
    Enc { name: "m_mmvd_bare_ld_q30", size: (160, 96), frames: 10, tools: MMVD_BARE, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_mmvd_bare_ra_b7", size: (192, 128), frames: 17, tools: MMVD_BARE, args: &["-b", "7"] },
    Enc { name: "m_mmvd_cm_ra_b7", size: (192, 128), frames: 17, tools: MMVD_NOHMVP, args: &["-b", "7"] },
    Enc { name: "m_mmvd_cm_ra_q20", size: (192, 128), frames: 9, tools: MMVD_NOHMVP, args: &["-b", "7", "-q", "20"] },
    Enc { name: "m_mmvd_cm_ra_q45", size: (192, 128), frames: 9, tools: MMVD_NOHMVP, args: &["-b", "7", "-q", "45"] },
    Enc { name: "m_mmvd_cm_ra_b3", size: (192, 128), frames: 9, tools: MMVD_NOHMVP, args: &["-b", "3"] },
    Enc { name: "m_mmvd_hmvp_ra_b7", size: (192, 128), frames: 17, tools: MMVD_HMVP, args: &["-b", "7"] },
    Enc { name: "m_mmvd_ld_q30", size: (160, 96), frames: 10, tools: MMVD, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_mmvd_ra_b7", size: (192, 128), frames: 17, tools: MMVD, args: &["-b", "7"] },
    Enc { name: "m_mmvd_odd_q36", size: (198, 110), frames: 12, tools: MMVD, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_dmvr_bare_ra_b7", size: (192, 128), frames: 17, tools: DMVR_BARE, args: &["-b", "7"] },
    Enc { name: "m_dmvr_bare_ra_b3", size: (160, 96), frames: 13, tools: DMVR_BARE, args: &["-b", "3", "-q", "24"] },
    Enc { name: "m_dmvr_hmvp_ra_b7", size: (192, 128), frames: 17, tools: DMVR_HMVP, args: &["-b", "7"] },
    Enc { name: "m_dmvr_mmvd_ra_b7", size: (192, 128), frames: 17, tools: DMVR_MMVD, args: &["-b", "7"] },
    Enc { name: "m_dmvr_amvr_ra_b7", size: (192, 128), frames: 17, tools: DMVR_AMVR, args: &["-b", "7"] },
    Enc { name: "m_dmvr_addb_ra_b7", size: (192, 128), frames: 17, tools: DMVR_ADDB, args: &["-b", "7"] },
    Enc { name: "m_dmvr_alf_ra_b7", size: (192, 128), frames: 17, tools: DMVR_ALF, args: &["-b", "7"] },
    Enc { name: "m_dmvr_ra_b7", size: (192, 128), frames: 17, tools: DMVR, args: &["-b", "7"] },
    Enc { name: "m_dmvr_ra_q20", size: (192, 128), frames: 17, tools: DMVR, args: &["-b", "7", "-q", "20"] },
    Enc { name: "m_dmvr_odd_q36", size: (198, 110), frames: 12, tools: DMVR, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_affine_bare_ra_b7", size: (192, 128), frames: 17, tools: AFFINE_BARE, args: &["-b", "7"] },
    Enc { name: "m_affine_bare_ld", size: (160, 96), frames: 9, tools: AFFINE_BARE, args: &["-b", "0", "-q", "24"] },
    Enc { name: "m_affine_ra_b7", size: (192, 128), frames: 17, tools: AFFINE, args: &["-b", "7"] },
    Enc { name: "m_affine_ra_q20", size: (192, 128), frames: 17, tools: AFFINE, args: &["-b", "7", "-q", "20"] },
    Enc { name: "m_affine_odd_q36", size: (198, 110), frames: 12, tools: AFFINE, args: &["-b", "3", "-I", "8", "-q", "36"] },
    // CB-17.2s: mode constraints and the chroma-only units of the local dual tree (btt with admvp)
    Enc { name: "m_modecons_bare_intra_q27", size: (128, 96), frames: 3, tools: MODECONS_BARE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_modecons_bare_ld_q30", size: (160, 96), frames: 10, tools: MODECONS_BARE, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_modecons_bare_ra_b7", size: (192, 128), frames: 17, tools: MODECONS_BARE, args: &["-b", "7"] },
    Enc { name: "m_modecons_ld_q30", size: (160, 96), frames: 10, tools: MODECONS, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_modecons_ra_b7", size: (192, 128), frames: 17, tools: MODECONS, args: &["-b", "7"] },
    Enc { name: "m_modecons_ra_q22", size: (192, 128), frames: 9, tools: MODECONS, args: &["-b", "7", "-q", "22"] },
    Enc { name: "m_modecons_odd_q36", size: (198, 110), frames: 12, tools: MODECONS, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_modecons_all_ra_b7", size: (192, 128), frames: 17, tools: MODECONS_ALL, args: &["-b", "7"] },
    // CB-17.2t: current-picture referencing (the `_sc` sources are screen-like: no noise, so blocks repeat)
    Enc { name: "m_ibc_sc_intra_q27", size: (192, 128), frames: 3, tools: IBC_BASE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_ibc_sc_ld_q30", size: (192, 128), frames: 8, tools: IBC_BASE, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_ibc_sc_addb_ld_q24", size: (192, 128), frames: 8, tools: IBC_ADDB, args: &["-b", "0", "-q", "24"] },
    Enc { name: "m_ibc_sc_nocm_ld_q30", size: (192, 128), frames: 8, tools: IBC_NOCM, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_ibc_sc_modecons_intra_q27", size: (192, 128), frames: 3, tools: IBC_MODECONS, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_ibc_sc_modecons_ld_q30", size: (192, 128), frames: 8, tools: IBC_MODECONS, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_ibc_sc_modecons_ra_b7", size: (192, 128), frames: 17, tools: IBC_MODECONS, args: &["-b", "7"] },
    Enc { name: "m_ibc_sc_all_ra_b7", size: (192, 128), frames: 17, tools: IBC_ALL, args: &["-b", "7"] },
    Enc { name: "m_ibc_sc_odd_q36", size: (198, 110), frames: 12, tools: IBC_ALL, args: &["-b", "3", "-I", "8", "-q", "36"] },
    Enc { name: "m_ibc_ra_b7", size: (192, 128), frames: 17, tools: IBC_ALL, args: &["-b", "7"] },
    // CB-17.2u: tiles and slices
    Enc { name: "m_tile_bare_intra_q27", size: (192, 128), frames: 3, tools: TILE_BARE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_tile_bare_ld_q30", size: (192, 128), frames: 8, tools: TILE_BARE, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_tile_all_ra_b7", size: (192, 128), frames: 17, tools: TILE_ALL, args: &["-b", "7"] },
    Enc { name: "m_tile_noacross_ra_b7", size: (192, 128), frames: 17, tools: TILE_ALL_NOACROSS, args: &["-b", "7"] },
    Enc { name: "m_tile_nonuni_ld_q30", size: (198, 110), frames: 8, tools: TILE_NONUNI, args: &["-b", "0", "-q", "30"] },
    Enc { name: "m_tile_slices_ld_q30", size: (192, 128), frames: 8, tools: TILE_SLICES, args: &["-b", "0", "-q", "30"] },
    // CB-17.2v: dynamic range adjustment
    Enc { name: "m_dra_bare_intra_q27", size: (192, 128), frames: 3, tools: DRA_BARE, args: &["-I", "1", "-b", "0", "-q", "27"] },
    Enc { name: "m_dra_chroma_ra_b7", size: (192, 128), frames: 17, tools: DRA_CHROMA, args: &["-b", "7"] },
    // (xevd drops the cropping of a DRA-mapped output picture, so the sizes here need none)
    Enc { name: "m_dra_chroma_ld_q38", size: (200, 112), frames: 8, tools: DRA_CHROMA, args: &["-b", "0", "-q", "38"] },
    Enc { name: "m_dra_one_ld_q22", size: (192, 128), frames: 8, tools: DRA_ONE, args: &["-b", "0", "-q", "22"] },
    Enc { name: "m_ctu128_odd_q36", size: (270, 150), frames: 12, tools: CTU128, args: &["-b", "3", "-I", "8", "-q", "36"] },
];

fn xeve_cases(cases: &[Enc]) {
    let (Some(xevd), Some(xeve)) = (tool("xevdm_app"), tool("xevem_app")) else {
        eprintln!("SKIPPED (EVC xevd Main oracle): xevdm_app / xevem_app not installed (scripts/ci/install-evc-oracle.sh)");
        return;
    };
    let have_ffmpeg = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !have_ffmpeg {
        eprintln!("SKIPPED (EVC xevd Main oracle): ffmpeg is not installed");
        return;
    }
    let d = dir();
    let only = std::env::var("CFA4_EVC_ONLY").ok();
    for c in cases {
        if only.as_deref().is_some_and(|o| !c.name.contains(o)) {
            continue;
        }
        let (w, h) = c.size;
        let src = d.join(format!("{}.yuv", c.name));
        let lavfi =
            if c.name.contains("_sc_") { format!("testsrc2=size={w}x{h}:rate=25") } else { format!("testsrc2=size={w}x{h}:rate=25,noise=alls=12:allf=t") };
        let o = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", &lavfi, "-frames:v", &c.frames.to_string(), "-pix_fmt", "yuv420p", "-f", "rawvideo"])
            .arg(&src)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}: ffmpeg: {}", c.name, String::from_utf8_lossy(&o.stderr));
        let evc = d.join(format!("{}.evc", c.name));
        let o = Command::new(&xeve)
            .env("XEVE_TOOLS", c.tools)
            .args(["-v", "0", "-i"])
            .arg(&src)
            .args(["-w", &w.to_string(), "-h", &h.to_string(), "-z", "25", "--frames", &c.frames.to_string(), "--profile", "main", "-o"])
            .arg(&evc)
            .args(c.args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}: xeve failed: {}", c.name, String::from_utf8_lossy(&o.stderr));
        compare(&xevd, c.name, &evc);
    }
}

#[test]
fn main_streams_match_xevd() {
    xeve_cases(ENCODED);
}
