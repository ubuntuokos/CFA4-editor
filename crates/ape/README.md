# cfa4-ape

Pure-Rust (no `unsafe`) decoder for **Monkey's Audio** (`.ape`), a lossless audio codec. It is
an L0 crate: it depends only on `thiserror`. Codec backlog item CB-5.2
([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-PLAN-2026-10-27.md)).

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| FFmpeg `libavcodec/apedec.c` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2007 Benjamin Zores, Jason Jordan, Konstantin Shishkov | the range / Rice decoders, the sign-LMS ("NN") filters, the 32-bit and 64-bit predictors, the frame layout and CRC |
| FFmpeg `libavformat/ape.c` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2007 Benjamin Zores | the file header, the seek table and the frame table |

The crate keeps FFmpeg's licence (LGPL-2.1-or-later, `COPYING.LGPL-2.1`) for the ported code; CFA4's
changes are GPL-3.0-or-later ([register](../../docs/licensing.md) §5). ffmpeg is otherwise used only
as a test oracle.

## Status

| Area | Status |
|---|---|
| File versions 3.93 to 3.99, all compression levels (1000 to 5000, up to three filters) | done |
| Mono, pseudo stereo, stereo; 8, 16 and 24 bits | done; 24-bit has **no** sample (no public file), checked by review against ffmpeg only |
| Frame CRC (reported in `Frame::crc_ok` / `Decoded::crc_failures`) | done |
| `.ape` files through `cfa4-codecs` (an ID3v2 tag in front is skipped) | done |
| File versions 3.80 to 3.92 (older entropy coders and predictors) | **no**: refused with `Error::Unsupported`; `cfa4-codecs` leaves such files to the FFmpeg fallback |
| More than two channels | **no** (the format has none) |
| Damaged input: errors or garbage samples, never panics | done |

## Tests

- `tests/oracle.rs`: ffmpeg has no APE encoder, so four real files from FFmpeg's sample archive
  (`target/fixtures/fate/ape/`, never committed; `$APE_SAMPLES`): versions 3.97 and 3.99, levels
  2000 and 5000 (fetched by `scripts/dev/fetch-ape-samples.sh`, SHA-256 pinned; three filters), bit-exact against ffmpeg's decoder with every frame CRC matching;
  200 damaged files without a panic.
- `crates/codecs/tests/ape_oracle.rs`: the same files through the media source, every sample
  against ffmpeg, also read from the middle.
