# cfa4-evc

Pure-Rust (no `unsafe`) decoder for the **Baseline profile of MPEG-5 EVC** (Essential Video
Coding, ISO/IEC 23094-1). It is an L0 crate: it depends only on `thiserror`. Codec backlog item
CB-17.1 ([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-PLAN-2026-10-27.md)).

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| xevd (Samsung, MPEG-5 EVC reference decoder) | v0.8.0 (commit `8fa744e865e9bdb94a5d5da6a4ab18268cdc4bb4`), BSD-3-Clause | the Baseline decoder of `src_base` (`xevd.c`, `xevd_eco.c`, `xevd_util.c`, `xevd_itdq.c`, `xevd_ipred.c`, `xevd_mc.c`, `xevd_df.c`, `xevd_picman.c`, `xevd_recon.c`), re-expressed in Rust; `xevd_tbl.c` (the tables in `tables.rs`, generated from it) |
| xeve (Samsung, MPEG-5 EVC reference encoder) | v0.7.1 (commit `fe229fec19e14907c60d65626ebd59f41517d9b3`), BSD-3-Clause | the arithmetic encoder of `xeve_eco.c`, mirrored in the test stream generator (`tests/synth`) |

The ported code keeps the BSD-3-Clause licence (`COPYING.BSD-3`); CFA4's changes are
GPL-3.0-or-later ([register](../../docs/licensing.md)).

## Status

| Area | Status |
|---|---|
| NAL units with 4-byte lengths (raw `.evc`, MP4 `evc1`), SPS (VUI read for the sample aspect ratio, timing and reordering), PPS, slice header | done |
| 64×64 coding tree units, quad-tree splits down to 4×4, any picture size up to level 6.2 | done |
| Intra: the five Baseline modes (DC, horizontal, vertical, up-left, up-right), most probable mode coding, constrained intra prediction | done |
| Inter: skip, motion vector prediction from the left, up, up-right and collocated units, motion vector differences, direct mode for B pictures, quarter-sample luma (8-tap) and eighth-sample chroma (4-tap) interpolation, bi-prediction | done |
| Run-length coefficient coding, dequantisation (with the chroma QP mapping tables of the SPS), inverse DCT up to 64×64, CU QP deltas | done |
| Deblocking filter | done |
| Reference structure from the temporal id (sub-GOPs, reference picture gap), IDR and CRA pictures, output in order count (bumping), cropping | done |
| 4:0:0 and 4:2:0, 8 to 12 bits (equal luma and chroma depth) | done |
| Main profile, done and bit-exact against xevd `src_main` (CB-17.2a–v): Main SPS / PPS / slice header, reference picture lists, POC LSB, context initialisation (`cm_init`), advanced coefficient coding (`adcc`), improved quantisation and transforms (`iqt`), extended intra prediction (`eipd`: 33 modes, MPM lists, chroma modes), Hadamard transform domain filter (`htdf`), advanced deblocking (`addb`), CU-level delta QP (`dquant` with `cu_qp_delta`), adaptive loop filter (`alf`: APS NAL, 7x7 luma with classification and fixed filters, 5x5 chroma, per-CTU flags), binary and ternary splits and split unit coding order (`btt`, `suco` with 64x64 and 128x128 CTUs and `iqt`, `eipd`, `adcc`: all six split modes, rectangular CUs; mode constraints (MODE_CONS) and the separate chroma units of 4xN blocks (local dual tree) with admvp together with btt; 128-wide coding units use 64x64 transform blocks, which xeve never codes with a residual, so only the skipped and direct 128 units are oracle-checked), adaptive transform selection (`ats`: intra DST-VII / DCT-VIII bit-exact; the inter sub-block form is implemented but xeve never emits it, so it is not oracle-checked) advanced motion vector prediction (`admvp`: merge candidate lists with spatial and temporal candidates and bi-prediction combinations, `merge_mode_flag` / `merge_idx`, AMVP from the neighbours with scaling, `bi_idx`, 16 / 32-phase interpolation filters, 4x4 units intra only; history based prediction `hmvp` and adaptive motion vector resolution `amvr`; merge with motion vector differences `mmvd`; decoder side motion vector refinement `dmvr`; affine motion compensation `affine` (4 and 6 parameters, inherited and constructed merge candidates, affine AMVP, sub-block and enhanced interpolation filter); the local dual tree is oracle-checked up to affine, suco and all inter tools together; current-picture referencing `ibc`: the `ibc_flag` with its neighbour context, a motion vector difference in whole samples without prediction, block copy from the picture being decoded, IBC units unavailable as inter neighbours, deblocking strength 2 / 3, no ATS, HTDF or history entry for them, and the IBC units of a luma-only local dual tree, which skip `all_cbf`; the reference block must lie in the picture, otherwise the stream is refused; several tiles and slices per picture: uniform and explicit tile columns and rows, one entropy decoder and entry point per tile, rectangular and arbitrary slices (the arbitrary form is not oracle-checked: xeve v0.7.1 cannot write it), tile-bounded neighbour availability and history reset, deblocking and the adaptive loop filter per tile with and without `loop_filter_across_tiles_enabled_flag`; xeve v0.7.1 aborts on `alf` with several slices, so slices are oracle-checked without `alf`; dynamic range adjustment `dra`: the DRA APS and the inverse luma / chroma mapping that xevd applies to every output picture, bit-exact; xevd drops the cropping of a mapped picture, so the oracle cases use sizes without cropping) | decoded |
| 4:2:2, 4:4:4, different luma and chroma depths | refused (`Error::Unsupported`) |
| Damaged streams: an error, never a panic | done |

xevd parses a whole slice before reconstructing it; the port decodes and reconstructs one coding
unit at a time, which reads the same neighbour data.

## Tests

- `src/`: the inverse transform against the matrix product, a flat DC block, Exp-Golomb codes.
- `tests/decode.rs`: synthetic streams (`tests/synth`: the arithmetic coder of xeve and random
  coding decisions for every syntax element) in low-delay P and random-access B structures, in
  4:2:0 and 4:0:0, 8, 10 and 12 bits, with cropping, CU QP deltas and constrained intra
  prediction. A picture of intra units without residual is flat mid-grey, skip units with the
  collocated motion vector copy their reference, pictures come out in order count; damaged
  streams (truncated, bits flipped, random slices) without a panic.
- `crates/codecs/tests/evc_media.rs`: raw streams opened by content with frames in a shuffled
  order, `evc1` samples with an `evcC` record through the MP4 decoder factory, and an MP4 that
  ffmpeg remuxed from a raw stream (ffmpeg has no EVC decoder of its own).

- `tests/xevd_main_oracle.rs`: the same for the Main tool groups above, against xevd's Main build
  (`xevdm_app`); the streams come from xeve's Main build with its tool flags set through a test-only
  `XEVE_TOOLS` environment patch (`scripts/ci/xeve-tools-env.patch`, applied by
  `scripts/ci/install-evc-oracle.sh`). Skipped when the oracle binaries are missing.
- `tests/xevd_oracle.rs`: bit-exact against xevd v0.8.0 (`xevdb_app`, Baseline build), every
  output picture in the same order. Streams encoded by xeve v0.7.1 (`xeveb_app`) from ffmpeg's
  `testsrc2` (hierarchical B GOPs of 4, 8 and 16, low delay P, intra periods, intra only, an odd
  size, the fast preset, QP 22 to 45; 10 bits, since xeve v0.7.1 crashes on 8-bit coding) and the
  synthetic streams (random access, low delay 10 bit with CU QP deltas, 4:0:0, cropping with
  constrained intra prediction). `CFA4_EVC_SYNTH_ROUNDS=n` repeats the synthetic cases with `n`
  seeds (150 rounds pass locally). The tools are external test oracles, never linked or shipped:
  `scripts/ci/install-evc-oracle.sh` builds them from the pinned upstream tags (CI does so in
  `install-ffmpeg-oracle-deps.sh`); the tests skip without them.

Two xevd quirks shape the oracle tests: its application writes the top-left corner of a cropped
picture instead of the window the cropping offsets select (the library sets the window), so a
cropped stream is checked against xevd's output of the same stream without cropping; and it runs
chroma motion compensation on 4:0:0 inter pictures and crashes, so the 4:0:0 stream is intra
only. At 10 bits and more a negative chroma QP offset can make the chroma deblocking QP negative;
xevd then reads the end of the previous row of its edge strength table, which the port
reproduces.
