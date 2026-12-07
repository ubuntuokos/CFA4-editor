# cfa4-msmpeg4

Pure-Rust (no `unsafe`) decoder for Microsoft MPEG-4 versions 1, 2 and 3 (v1: `MPG4`, `MP41`,
`DIV1`; v2: `MP42`, `DIV2`; v3: `MP43`, `DIV3`, `DIV4`, `COL1`… in AVI, `V_MPEG4/MS/V3` in
Matroska). L0 crate, depends only on `thiserror`. Codec backlog items CB-M.4 (v3) and CB-M.9 (v1
and v2).

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| FFmpeg `libavcodec/msmpeg4dec.c`, `msmpeg4.c`, `msmpeg4data.c`, `msmpeg4_vc1_data.c`, `mpeg4videodata.c`, `h263data.c`, `mathtables.c`, `mpegvideodata.c`, parts of `h263.c`, `mpeg4video.c`, `mpeg4videodec.c`, `mpegvideo*.c`, `simple_idct.c`, `hpeldsp` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2001 Fabrice Bellard, The FFmpeg project | Picture header, VLC and RL tables, DC/AC prediction, motion vector prediction and decoding, half-pel compensation (with the no-rounding flip-flop), H.263-style dequantisation, IDCT |

MS-MPEG4 has no public specification. Porting FFmpeg's decoder is covered by the owner's general
permission of 2026-11-14. The crate keeps FFmpeg's licence (`COPYING.LGPL-2.1`) for the ported
code; CFA4's changes are GPL-3.0-or-later. ffmpeg itself is only a test oracle.

`src/data.rs` is generated from FFmpeg n7.1.1's tables (RL, DC, MV and MB-type VLCs, DC scale
tables, scans) by a small script that parses the C sources; regenerate it the same way from the
tag when FFmpeg's tables change. The H.263 and version 2 tables added for v1 / v2 (`h263data.c`:
intra / inter MCBPC, CBPY, `ff_mvtab`; `msmpeg4data.c`: `ff_v2_mb_type`, `ff_v2_intra_cbpc`;
`mpeg4videodata.c`: the DC size codes the v2 DC VLCs are generated from at start-up as in
`msmpeg4.c`) are written by hand at the end of `data.rs`.

Versions 1 and 2 differ from 3 in: the picture header (v1: start code and frame number, fixed
RL table 2, slice height in rows), the macroblock layer (H.263 MCBPC / CBPY, `msmpeg4v2` motion
vector coding, v2 has an AC-prediction bit), the DC coding (v2 DC VLCs; v1 predicts from the
previous block of the row, reset to 128 per row), DC scale 8, v1's single (third) escape, no
run difference in v2's inter blocks and the 16-bit extension header without the rounding flag.

## Status

`Decoder::new(width, height)` (v3) or `Decoder::with_version(Version, width, height)`, `decode(frame) -> Result<Picture>` (planar YUV 4:2:0), `is_key_frame` / `is_key_frame_version`.
I and P pictures, all six RL tables, three escape modes, DC/AC and coded-block prediction, median
motion vectors, half-pel MC, the `no_rounding` flip-flop, and the old-FFmpeg DC scale tables
FFmpeg selects for these streams. Damaged input returns an error or a damaged picture, never a
panic.

Tests: bit-exact against ffmpeg (run with `-flags +bitexact`, because ffmpeg's x86 SIMD
`put_no_rnd_pixels_x2` is off by one when the left pixel is 0) on five streams generated with
ffmpeg's msmpeg4v3 encoder, and on 490 pictures of the real sample
`avi+msmpeg4+ac3++testComplete.ac3.5.1.error.avi` from samples.ffmpeg.org (local only, in
`target/fixtures/fate/msmpeg4/ac3err.avi`, never committed; the test skips without it), plus a
damaged-frames fuzz test. Version 2: five streams from ffmpeg's `msmpeg4v2` encoder and 600
pictures of the real sample `avi+msmpeg4v2+mp3++DA_11758d18afe.avi` (`target/fixtures/fate/msmpeg4/
DA_11758d18afe.avi`, local only), all bit-exact. Version 1 has no ffmpeg encoder and the public
sample archive has no `MPG4` / `MP41` file, so it is tested on random streams (a valid picture
header plus random bits, in a hand-written AVI): ~99 % of the pictures both decoders accept are
identical; the few that differ have random coefficients outside the 16-bit IDCT range, which the
x86 SIMD IDCT of ffmpeg saturates differently from the C one this crate follows.
