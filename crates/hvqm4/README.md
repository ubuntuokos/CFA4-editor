# cfa4-hvqm4

Pure-Rust (no `unsafe`) decoder for **Nintendo HVQM4** movies (`.h4m`, versions 1.3 and 1.5): I, P
and B pictures in 4:2:0, 4:2:2 and 4:4:4, and the stereo IMA ADPCM sound. An L0 crate with no
dependencies; both decoding cores work without `std` or `alloc` (features `alloc`, `std`). Codec
backlog item CB-29.3 ([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CODEC-BACKLOG-PLAN-2026-10-27.md)),
port approved by the owner on 2026-12-12.

## Sources and licences

| Source | Version, licence | Used for |
|---|---|---|
| `h4m` crate (<https://github.com/rowanG077/h4m-rs>, <https://crates.io/crates/h4m>) | 0.4.0, LGPL-2.0-or-later (`COPYING.LGPL-2.0`) | the whole decoder: container, entropy streams, block syntax, transforms, motion compensation, IMA audio |
| vgmstream r2117 (notice in `COPYING.vgmstream`, ISC-style) | format and IMA arithmetic the `h4m` audio decoder was checked against; its notice travels with the port | stereo IMA audio |

HVQM4 has no public specification. The `h4m` author validated the video decoder against the original
decoder (`mbcgh/h4m-video-decoder`) on 11 movies of a retail game (26,930 frames, zero differences);
that corpus and the reference are not part of this repository and were not re-run here.
The register row is in [`docs/licensing.md`](../../docs/licensing.md) §5. CFA4's changes are
GPL-3.0-or-later.

## What CFA4 changed

- Renamed to `cfa4-hvqm4` (library `cfa4_hvqm4`); the `h4m` extraction binary, the benchmarks and
  the opt-in tests against the C reference and the movie corpus were left out.
- `video_packets(input)` (new, `index.rs`): the position, type and presentation index of every video
  packet of an in-memory file, from the header, block headers and packet headers only. The media
  source uses it to start decoding at the GOP that holds a requested picture.
- `cfa4-codecs` wiring (`crates/codecs/src/hvqm4.rs`): `.h4m` through the media source, pictures put
  back in presentation order, the first audio track decoded at open.

## Status

| Area | Status |
|---|---|
| Header, container blocks (GOPs), video and audio packets | done |
| I / P / B pictures, 4:2:0 / 4:2:2 / 4:4:4, dimensions that are multiples of eight | done |
| Stereo IMA ADPCM (format 2, 16-bit, flags 0), initialisation and continuation packets, track selection | done (the media source plays track 1) |
| Random access by GOP, B pictures in presentation order | done |
| Other audio formats | unsupported (an error in the library, no sound in the media source) |
| Damaged input: errors, never panics; sizes bounded by `VideoLimits` / `AudioLimits` | done |

## Tests

- `tests/*.rs` (from the `h4m` crate): a writer of synthetic streams picks every syntax element;
  exact pixels for literal blocks and prediction, truncation at every byte, limits, caller-owned
  storage, audio packets.
- `tests/index.rs`: the packet index agrees with the sequential decoder on every fixture; every
  truncation and bit flip is an error or a valid index.
- `crates/codecs/tests/hvqm4_file.rs`: a file through the media source, frames asked for in a
  jumping order (B pictures included) equal the sequential decoder's; the sound of the first track;
  damaged files without a panic.

**Not verified here:** bit-exactness against the original game decoder on real movies (no movie or
oracle is available in CI). The `h4m` author's validation is the evidence (R6.3, R1.15).
