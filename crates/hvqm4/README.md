# cfa4-hvqm4

Pure-Rust (no `unsafe`) decoder for Nintendo HVQM4 1.3 / 1.5 (`.h4m`, GameCube / Wii game movies):
I, P and B pictures in 4:2:0, 4:2:2 and 4:4:4, plus the stereo IMA-ADPCM audio tracks. L0 crate, no
dependencies. Codec backlog item CB-29.3 (owner-approved port, 2026-12-12).

## Sources

A port of the `h4m` crate 0.4.0 (<https://crates.io/crates/h4m>, repository `rowanG077/h4m-rs`),
which in turn follows the reverse-engineered C decoder `Tilka/hvqm4`. Licence of the original:
LGPL-2.0-or-later (`COPYING.LGPL-2.0`; the audio part follows vgmstream, ISC, `COPYING.vgmstream`).
CFA4 changes are GPL-3.0-or-later. Register entry: `docs/licensing.md` §5.

## Status

- Decoders: `VideoPacketDecoder` / `AudioPacketDecoder` (demuxed packets, no `std`/`alloc`),
  `SliceVideoDecoder` / `SliceAudioDecoder` (byte slice), `VideoDecoder` / `AudioDecoder`
  (`std::io::Read`). Dimensions must be non-zero multiples of eight; unsupported formats return
  errors, damaged data never panics.
- Verification: the upstream author reports a bit-exact match with the C reference on 26,930 frames of
  original movies and on 916 synthetic frames. Here: the synthetic fixture corpus (all sampling
  layouts, I/P/B, fractional motion, literal and transformed blocks), buffer-size, truncation and
  malformed-input tests, and the fuzz target. No HVQM4 file is in the ffmpeg sample archive and
  ffmpeg has no HVQM4 decoder, so there is no local oracle.
