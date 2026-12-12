# cfa4-opus

A clean-room, pure-Rust Opus decoder ([RFC 6716](https://www.rfc-editor.org/rfc/rfc6716), updated
by [RFC 8251](https://www.rfc-editor.org/rfc/rfc8251)) and a CELT-only encoder. Layer L0: no
dependencies beyond `std`, no `unsafe`, no panics on any input, builds for
`wasm32-unknown-unknown`.

The decoder is written from the RFCs. No libopus code was copied. The encoder analysis (transient
detector, stereo decisions, PVQ search, energy quantisation, forward MDCT folding) re-implements
the algorithm structure and tuning constants of the libopus `celt/` reference in Rust; see the
register row in [`docs/licensing.md`](../../docs/licensing.md) §5. ffmpeg with libopus is used
only as an external **test oracle**.

## Decoder

| Feature | |
|---|---|
| Modes | SILK, CELT and hybrid, with mode and bandwidth switching, redundancy frames and transitions |
| Packets | every TOC frame-count code (single, two equal, two different, arbitrary counts), 2.5 – 60 ms frames |
| Output rates | 8, 12, 16, 24 and 48 kHz (`SAMPLE_RATES`), mono or stereo per stream |
| Container header | `OpusHead` (Ogg) and `dOps` (MP4 / Matroska), mapping families 0, 1 (surround up to 8 channels) and 255, multistream, pre-skip and output gain |
| Loss | packet-loss concealment (`conceal`) and in-band forward error correction (`decode_fec`) |

```rust
use cfa4_opus::Decoder;

let mut dec = Decoder::new(&opus_head_bytes)?;   // OpusHead packet, 48 kHz output
let planes: Vec<Vec<f32>> = dec.decode(Some(&packet))?; // one Vec per output channel; None = lost packet
```

`StreamDecoder` decodes one elementary stream into interleaved `f32` for callers that do their own
channel mapping.

## Encoder

CELT-only, fullband, 20 ms packets, constant bit rate (6 – 510 kbit/s), mono or stereo at 48 kHz
(intensity and dual stereo). `Encoder::head` gives the matching `OpusHead` (pre-skip is
`Encoder::LOOKAHEAD`). Not implemented: VBR, SILK / hybrid, other frame sizes or rates and
surround; they are tracked in `docs/codec-parity.md`.

## Tests

| File | What it checks |
|---|---|
| `tests/vectors.rs` | RFC 6716 / RFC 8251 conformance vectors: final range-coder state and the opus_compare-style quality metric (the vectors are downloaded to `target/fixtures/opus/vectors/`, never committed; the test is skipped when absent) |
| `tests/oracle.rs`, `tests/oracle_encoder.rs` | ffmpeg / libopus oracle: decode of libopus streams, and libopus decoding our encoder's streams (skipped when ffmpeg with libopus is unavailable) |
| `tests/encoder.rs` | encoder round trips against our own decoder |
| `tests/robustness.rs` | random garbage, multistream garbage, truncated and bit-flipped real packets, concealment before and after packets |

## Sources

| Part | Source | Licence |
|---|---|---|
| Decoder (`src/`, except the encoder parts) | RFC 6716 and RFC 8251 text, normative algorithms | clean-room, original work (GPL-3.0-or-later) |
| CELT encoder analysis | structure and tuning constants of the libopus `celt/` reference, reimplemented in Rust | BSD-3-Clause (IETF Trust and the RFC authors); register entry in `docs/licensing.md` §5 |
