# cfa4-dvbsub

Pure-Rust (no `unsafe`) DVB subtitle decoder (ETSI EN 300 743). L0 crate, depends only on
`thiserror`. Codec backlog item CB-M.6 ([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-2026-10-27.md)).

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| ETSI EN 300 743 (public) | v1.6.1 | Segment syntax, pixel-code strings, CLUT definitions, display definition |
| FFmpeg `libavcodec/dvbsubdec.c` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2002 Mark Thomas, 2005 Ian Caulfield, The FFmpeg project | Reference for the default CLUTs, the 2-to-4 / 2-to-8 / 4-to-8 bit map tables, the limited-range BT.601 colour conversion; also the test oracle |

The crate keeps FFmpeg's licence (`COPYING.LGPL-2.1`) for the parts derived from it; CFA4's changes
are GPL-3.0-or-later.

## Status

`Decoder::decode(packet) -> Result<Option<Subtitle>>`: a PES payload (with or without the
`0x20 0x00` header) or a Matroska `S_DVBSUB` block. Page composition (normal case, acquisition
point, mode change), region composition, CLUT definition, object data (2/4/8-bit run-length
strings, map tables, interlaced fields), display definition, end of display set. A `Subtitle`
holds RGBA rectangles; an empty one erases the screen. `Decoder::new(codec_private)` reads the
composition and ancillary page ids of the Matroska `CodecPrivate`;
`parse_subtitling_descriptor` reads the MPEG-TS descriptor (tag 0x59).

Not decoded: character-coded (text) objects, alternative CLUTs (0x16), disparity signalling.
Allocations are bounded (region edge 4096, 16 Mpixel in total).

Tests: segments built by hand for every code form; bit-exact (RGBA, via ffmpeg's `sub2video`
canvas) against ffmpeg on the FATE sample `mpegts+mpeg2video+mp2+dvbsub+topfield.rec`, and the
same stream remuxed to Matroska decodes identically (samples are local only, in
`target/fixtures/fate/`; tests skip without them); damaged packets without a panic.
