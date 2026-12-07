# cfa4-qdmc

QDesign Music Codec 1 (QDMC) audio decoder in pure Rust, codec backlog CB-M.8. A port of FFmpeg
n7.1.1 `libavcodec/qdmc.c` (Copyright (c) 2017 Paul B Mahol), re-expressed without `unsafe`.
LGPL-2.1-or-later, see `COPYING.LGPL-2.1`; CFA4's changes are GPL-3.0-or-later (owner's general
permission for FFmpeg ports, 2026-11-14). QDMC has no public specification.

- `Decoder::new(extradata)` reads the QuickTime sound description (`frma` `QDMC`, then the
  `QDCA` atom): channels, sample rate, bit rate, FFT size and block size.
- `Decoder::decode(packet)` turns one block (`block_size()` bytes) into `frame_size()` samples
  per channel, interleaved 16-bit.

QDMC lives in QuickTime `.mov` / MP4 files (`QDMC` sample entry); `cfa4-codecs` reads it there.

## Checks

The FFmpeg sample archive has no QDMC file and FFmpeg has no QDMC encoder, so
`tests/oracle.rs` builds `.mov` files by hand from valid-checksum blocks with pseudo-random
payloads (every 8-bit-aligned bit pattern is a legal stream: the VLC tables are complete and
escapes read raw bits) and compares the output with the local ffmpeg. `tests/damaged.rs` feeds
random and bit-flipped blocks: errors, never a panic.
