# cfa4-ac4

Pure-Rust (no `unsafe`) decoder for **Dolby AC-4** (ETSI TS 103 190), first stage. An L0 crate: it
depends only on `cfa4-bitstream` and `thiserror`. Codec backlog item CB-30.1
([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-PLAN-2026-10-27.md)). Library only: the media source does not
open AC-4 streams yet.

## Source

Written from the public specification ETSI TS 103 190-1 V1.4.1 (clause numbers are cited in the code)
and TS 103 190-2 V1.2.1. No third-party decoder code was read or copied. The Huffman codebooks, the
random-noise table and the scale-factor-band offsets in `src/tables.rs` are generated from the
normative table file published with the specification (`docs/licensing.md` §5).

## Covered

- Sync frame (`0xAC40` / `0xAC41`), frame size, CRC-16 (annex G), `ac4_toc`, presentation and
  substream info, substream index table, 44.1 / 48 kHz frame lengths.
- SIMPLE mono and SIMPLE stereo with the ASF tool: long and short blocks, window grouping,
  different framing, section data, spectral Huffman codebooks 1–11 with escapes, scale factors,
  spectral noise filling, ungrouping, stereo processing (SAP modes 0–3), KBD windows, IMDCT with
  block-switching overlap-add, the frame-alignment delay.

## Not covered (returns `Error::Unsupported`)

A-SPX, A-CPL, SSF, companding, 3.0 / 5.x / 7.x channel modes, multi-substream presentations,
96 / 192 kHz and HSF, frame-rate factors above 1, metadata / DRC / dialogue enhancement / EMDF.

## Verification and open points

No AC-4 reference decoder or sample is available (FFmpeg has no AC-4 decoder, the sample archive has
no AC-4 file). The tests round-trip signals through a test-only writer and check TDAC reconstruction,
so these points are **not verified against real streams**:

- the absolute gain (`OLA_GAIN = 2.0`: the pseudocode of clause 5.5.3 omits the factor of 2 that its
  worked example mentions);
- the noise-filling generator state update (`uiStateIdx = uiStateIdx++` read as an increment by 1,
  state reset once per frame);
- the polarity of `b_snf_data_exists` (the text of 5.1.4.2 contradicts the syntax table; the syntax
  table is followed);
- the SAP parameter extraction (pseudocode 59 is garbled in the PDF; implemented by its semantics).
