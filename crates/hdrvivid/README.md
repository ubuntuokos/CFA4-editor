# cfa4-hdrvivid

Pure-Rust (no `unsafe`) parser and writer of the **HDR Vivid** metadata of the UHD World Association:
the static metadata (`T/UWA 005.1-2022` §7.1) and the dynamic metadata (§7.3), in the framings of
`T/UWA 005.2-1-2026` §7.1: the `itu_t_t35_payload()` of H.264 / HEVC / VVC SEI messages and the AVS2 / AVS3
`hdr_dynamic_metadata_extension()`. L0 crate: depends only on `cfa4-bitstream` and `thiserror`.
Plan: HDR Vivid chapter (step H1) of the codec backlog plan (CFA4-Plans).

## Sources and rules

- **Clean room**: written from the text of the two published standards only. UWA reference code is not used (its
  Code Sharing Policy is a member licence that conflicts with GPL-3.0-or-later). The standards' text is not in this
  repository; they are cited by number and clause.
- Where the standards differ, T/UWA 005.2-1-2026 (newer) decides the ES framing: its AVS syntax (Table 5) has
  marker bits that the AVS form in 005.1-2022 does not show. The T.35 form is the same in both. T/UWA 005.2-1-2026
  refers to T/UWA 005.1-**2024**, which is not available here; the 2022 edition is used (a difference check follows
  if the 2024 edition is supplied).

## What it does

| Item | Status |
|---|---|
| `StaticMetadata` (AVS `mastering_display_and_content_metadata_extension()`, 28 bytes) parse / write / `validate()` | done |
| `Dynamic` metadata: statistics, tone mapping parameter sets (base curve, cubic spline intervals), colour saturation gains, both framings | done |
| `T35Payload` (codes + dynamic metadata, Table 3) and `AvsDynamicExtension` (header `0x55`, country `0x26`, codes, Table 5) | done |
| Version mapping (oriented code `0x0005`..`0x0008` = 1.0..4.0), SDR marker (target `2080`), scaled value accessors | done |
| 21-zero-bit rule (§6.13) checked on every AVS write | done |
| SEI NAL wrapping (H.264 / HEVC / VVC), AVS start code splitting, MP4 `cuvv`, HLS / DASH strings | H2, not yet |
| Tone mapping (§9–11) | H3, own plan |

Parsing refuses only structural errors (end of data, wrong identifiers, a zero marker bit); reserved or out-of-range
values are parsed and reported by `validate()`. A `system_start_code` without a known layout (T.35: not 1..=7; AVS:
not 1) gives a `Dynamic` with no body. The reserved bits are ignored (§6.13).

## Open points of the text

- `color_saturation_gain[1]` (§7.4.30) has an extra rule `(v & 0xFC) / 128`; the index is unclear (one-based or a typo).
  Only the raw gains are stored; the rule belongs to H3.
- The syntax lists `3Spline_TH_enable_MB` only for `3Spline_TH_mode` 0 and 2, while §7.4.23 describes a non-zero mode
  scaling `v * 1.1 / 255` (modes 1, 2, 3). Mode 1 and 3 therefore carry no MB value; `th_mb_and_offset()` is `None` there.

## Evidence

`tests/syntax.rs`: bit strings derived by hand from the syntax tables (T.35 statistical and curve mode, AVS form,
static metadata), wrong identifiers, truncation, a zero marker bit, values that do not fit, `proptest` round trips of
random in-range metadata in both framings, and hostile random bytes into every parser (no panic). Oracle test against
the FFmpeg `ffprobe` side data (a T.35 HEVC stream): step H2, with the `CFA--ffmpeg` build.
