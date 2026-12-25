# cfa4-wavpack

Pure-Rust (no `unsafe`) decoder for **WavPack** (`.wv`, Matroska `A_WAVPACK4`), a lossless and
hybrid audio codec. It is an L0 crate: it depends only on `thiserror`. Codec backlog item CB-5.1
([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-PLAN-2026-10-27.md)).

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| FFmpeg `libavcodec/wavpack.c`, `wavpack.h`, `wavpackdata.c` | n7.1.1, LGPL-2.1-or-later, Copyright (c) 2006 Konstantin Shishkov | the block and sub-block parser, the entropy decoder, the decorrelation cascade, hybrid and float / 32-bit extra-bit handling, the exponent and logarithm tables |
| FFmpeg `libavformat/matroskadec.c` | n7.1.1, LGPL-2.1-or-later | `matroska_parse_wavpack`: rebuilding full blocks from a Matroska packet |

The crate keeps FFmpeg's licence (LGPL-2.1-or-later, `COPYING.LGPL-2.1`) for the ported code; CFA4's
changes are GPL-3.0-or-later ([register](../../docs/licensing.md) §5). ffmpeg is otherwise used only
as an external fixture generator and test oracle.

## Status

| Area | Status |
|---|---|
| 8, 16, 24 and 32-bit integer audio, 32-bit float | done |
| Mono, stereo and multichannel (up to 256 channels, channel mask) | done |
| Lossless and hybrid streams (the lossy part), 32-bit "extra bits" | done; the hybrid path has **no** encoder fixture (ffmpeg writes none), checked by review against ffmpeg only |
| Custom sample rates, false-stereo blocks, joint stereo | done |
| Block CRCs | checked; a mismatch is reported in `Frame::crc_ok`, the samples are still returned (as ffmpeg) |
| `.wv` files and Matroska `A_WAVPACK4` through `cfa4-codecs` | done |
| DSD streams | **no** (refused with `Error::Unsupported`) |
| Hybrid correction files (`.wvc`) | **no** |
| Damaged input: errors or garbage samples, never panics | done |

## Tests

- `tests/oracle.rs`: 11 files from ffmpeg's WavPack encoder (8 / 16 / 32-bit and float, mono to
  5.1, compression levels 0 to 3, joint stereo, rates from 8 kHz to 96 kHz, a file shorter than
  one block) bit-exact against ffmpeg's decoder; 400 damaged files without a panic.
- `crates/codecs/tests/wavpack_oracle.rs`: `.wv` and Matroska files through the media source,
  every sample against ffmpeg, also read from the middle.
