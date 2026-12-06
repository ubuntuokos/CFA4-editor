# cfa4-msmpeg4

Pure-Rust (no `unsafe`) decoder for Microsoft MPEG-4 version 3 (`MP43`, `DIV3`, `DIV4`, `COL1`…
in AVI, `V_MPEG4/MS/V3` in Matroska). L0 crate, depends only on `thiserror`. Codec backlog item
CB-M.4.

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| FFmpeg `libavcodec/msmpeg4dec.c`, `msmpeg4.c`, `msmpeg4data.c`, `msmpeg4_vc1_data.c`, `mpeg4videodata.c`, `h263data.c`, `mathtables.c`, `mpegvideodata.c`, parts of `h263.c`, `mpeg4video.c`, `mpeg4videodec.c`, `mpegvideo*.c`, `simple_idct.c`, `hpeldsp` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2001 Fabrice Bellard, The FFmpeg project | Picture header, VLC and RL tables, DC/AC prediction, motion vector prediction and decoding, half-pel compensation (with the no-rounding flip-flop), H.263-style dequantisation, IDCT |

MS-MPEG4 has no public specification. Porting FFmpeg's decoder is covered by the owner's general
permission of 2026-11-14. The crate keeps FFmpeg's licence (`COPYING.LGPL-2.1`) for the ported
code; CFA4's changes are GPL-3.0-or-later. ffmpeg itself is only a test oracle.

`src/data.rs` is generated from FFmpeg n7.1.1's tables (RL, DC, MV and MB-type VLCs, DC scale
tables, scans) by a small script that parses the C sources; regenerate it the same way from the
tag when FFmpeg's tables change.

## Status

`Decoder::new(width, height)`, `decode(frame) -> Result<Picture>` (planar YUV 4:2:0), `is_key_frame`.
I and P pictures, all six RL tables, three escape modes, DC/AC and coded-block prediction, median
motion vectors, half-pel MC, the `no_rounding` flip-flop, and the old-FFmpeg DC scale tables
FFmpeg selects for these streams. Damaged input returns an error or a damaged picture, never a
panic.

Tests: bit-exact against ffmpeg (run with `-flags +bitexact`, because ffmpeg's x86 SIMD
`put_no_rnd_pixels_x2` is off by one when the left pixel is 0) on five streams generated with
ffmpeg's msmpeg4v3 encoder, and on 490 pictures of the real sample
`avi+msmpeg4+ac3++testComplete.ac3.5.1.error.avi` from samples.ffmpeg.org (local only, in
`target/fixtures/fate/msmpeg4/ac3err.avi`, never committed; the test skips without it), plus a
damaged-frames fuzz test.
