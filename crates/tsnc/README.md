# cfa4-tsnc

Independent, safe-Rust (no `unsafe`) **reader** for the Intel TSNC `.tsnc` bundle, versions 2 and 1.
An L0 crate: depends only on `thiserror`. Plan
[CFA4-TECH-INTEL-TSNC-001](../../docs/plans/CFA4-TECH-INTEL-TSNC-001.md), phase P5.

## Source

Only the donor's public file-format document (`docs/programming_guide/file_format.md` of
`intel/tsnc`, pinned commit `36d994ae983f498a7c32dc63e65a80ea7866103b`, MIT). No donor code is read
or copied. The encoder (Windows-only, `BLOCKED_RUNTIME`) and the shader decoder (phase P6) are not
part of this crate.

## What it does

`Bundle::parse(&[u8])` returns the header (`version`, `hash`), the network (`f32` or `f16` weights
and biases decoded to `f32`, column-major with optional row padding, `relu` / `silu` / `gelu`) and
the BC1 latent surfaces with their mip layout. Hostile input is refused with a stable `Error`: bad
magic or version, every offset and count checked against the buffer with checked arithmetic, no
allocation from a number the buffer cannot back, bounded input and counts, unknown enum values,
non-finite weights, inconsistent layer counts, mip counts above what the resolution allows,
truncated data. Never panics (random-byte, mutation and truncation tests; the `tsnc` fuzz target
in `fuzz/`).

## CPU reference decoder (P6-1)

`Bundle::decoder()` checks the bundle against the network the donor's FMA shader evaluates
(3 layers, 12 inputs, hidden widths 16/32/64 that chain, 9 or 12 outputs, 4 latents) and
`Decoder::decode` evaluates one texel in `f32`: bias, then `weight * input` in input order, the
activation on the hidden layers only, no clamp. Strict readings are refused as
`DecodeError::Unsupported` (non-zero UV shift, padded weights or biases, 6 outputs) or
`InvalidFormat` (layers that do not chain). The facts are in the R8 report
(`TSNC-R8-donor-tenyek.md`); no donor code is copied.

## WGSL FMA decoder (P6-2)

`shaders/tsnc_fma.wgsl` is the GPU port of the same network (`f32`, one invocation per texel, the file's own
column-major weight order, no donor shader text). The test `gpu_tests` checks it against `Decoder::decode`
(activations x shapes, 257 texels, tolerance 2e-3) on the first wgpu adapter; it skips itself without one. The weights come
from a test writer with pseudo-random values, so nothing is claimed about compression quality.

## Gaps in the document (not guessed)

The hash algorithm, the meaning of `shiftX` / `shiftY`, the donor's `MAX_LATENTS` / `MAX_LAYERS`
constants, the definition of the maximum mip count and the padding rules are not documented; the
stricter reading is implemented and every case is listed as a question in `TSNC_PIPELINE_REPORT.md`
(plan chapter 16).
