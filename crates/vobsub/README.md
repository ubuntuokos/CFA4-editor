# cfa4-vobsub

Pure-Rust (no `unsafe`) VobSub reader: DVD sub-pictures from Matroska `S_VOBSUB` and from `.idx` /
`.sub` pairs. L0 crate (`thiserror` and `miniz_oxide` for zlib). Codec backlog item CB-M.6
([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-2026-10-27.md)). `cfa4-dvd` only *writes* sub-picture units
(menu buttons); this crate decodes them.

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| Public DVD sub-picture notes | | Unit layout, command sequence, run-length coding |
| FFmpeg `libavcodec/dvdsubdec.c`, `libavformat/mpeg.c` / `vobsub` demuxer | n7.1.1, LGPL-2.1-or-later | Reference for command parsing, time units, the `.idx` keys; also the test oracle |

The crate keeps FFmpeg's licence (`COPYING.LGPL-2.1`) for the parts derived from it; CFA4's changes
are GPL-3.0-or-later.

## Status

- `decode_spu(unit) -> SubPicture`: position, 2-bit bitmap, colour indexes, contrasts, start /
  end time (ms), forced flag; `SubPicture::to_rgba(&palette)`.
- `Idx::parse(text)`: size, origin, 16-colour RGB palette, delay, languages with time stamp and
  file position lists (also the `CodecPrivate` of `S_VOBSUB`).
- `split_sub(sub, stream)`: units of one sub-stream of a `.sub` program stream, with PTS and
  file position.
- `inflate_block(data)`: Matroska zlib `ContentCompression` (mkvmerge's default for `S_VOBSUB`);
  the Matroska demuxer returns such blocks as stored.

Tests: units for every run length, `.idx` text, a synthetic program stream, damaged units without
a panic; bit-exact (RGBA, via ffmpeg's `sub2video` canvas) against ffmpeg on the FATE sample
`matroska+h264+mp3+dvdsub+reddwarf-vobsub.mkv` (local only, in `target/fixtures/fate/`; the test
skips without it). The `.sub` reader has synthetic tests only: no real `.idx` / `.sub` pair was
available.
