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
| SEI NAL units (H.264 / HEVC / VVC prefix SEI, `embed::dynamic_sei_nal` / `dynamic_from_sei_nal`), static metadata as `mastering_display_colour_volume` / `content_light_level_info`, AVS extension writing and scanning, MP4 `cuvv` box, HLS / DASH `cuvv.<map>` strings (`embed` module) | done (H2); binding into the codec crates and the MP4 muxer / demuxer is separate |
| Tone mapping building blocks: PQ EOTF, base curve (process 0, adjustment 1 and 2, `max_lum`), linear segment (process 0 and 1, adjustment 0), cubic intervals (process 0, 1, 2, closed-form solution) (`tonemap` module, §9.2 and §9.3) | done (H3a, H3b) |
| Tone mapping: orchestration of the intervals, pixel application, colour correction, post-processing, SDR (§9.4–11) | H3c, H3d, own plan |

Parsing refuses only structural errors (end of data, wrong identifiers, a zero marker bit); reserved or out-of-range
values are parsed and reported by `validate()`. A `system_start_code` without a known layout (T.35: not 1..=7; AVS:
not 1) gives a `Dynamic` with no body. The reserved bits are ignored (§6.13).

## Open points of the text

- `color_saturation_gain[1]` (§7.4.30) has an extra rule `(v & 0xFC) / 128`; the index is unclear (one-based or a typo).
  Only the raw gains are stored; the rule belongs to H3.
- The syntax lists `3Spline_TH_enable_MB` only for `3Spline_TH_mode` 0 and 2, while §7.4.23 describes a non-zero mode
  scaling `v * 1.1 / 255` (modes 1, 2, 3). Mode 1 and 3 therefore carry no MB value; `th_mb_and_offset()` is `None` there.

- (H3b) Process 2 (§9.3.3.3) in step 5 says the end slope `GD3` is 1.0 when mode is 1 or 2, `VA3 = TH3[2]` and the delta mode
  is not 2, 3 or 6, and then describes the mode 1 formula (73) without saying when it applies. Implemented: 1.0 in the first
  case, otherwise (73) for mode 1, `GD2 - 3Spline_TH_MB` for mode 2 and `GD2` for mode 3. Likewise `down_T` and `up_T` ("x < GD1 ? GD1 : x")
  are implemented as `max(x, GD1)`.
- (H3b) The fifth equation of (48), (62) and (74) is printed as `3 MD[1] DTH3^2 + 2 MC[1] DTH3 + MB[1] = GD2[1]`; the closed
  form (49) only follows if the two cubics join with equal first and second derivatives at the middle point, so that is what
  `solve_cubic` solves (the test checks the closed form against an independent 5 x 5 solution).
- (H3b) `Tm_AP(m_p)` (§9.3.2.3) is given at four points; between them linear interpolation, outside them the end values.
- (H3b) Not decided by the text: which transmitted spline `j` (`3Spline_TH_mode[j]`) feeds interval 1 or interval 2 and the
  `3Spline_num == 1` duplication rule (§9.3.1). The processes are separate functions; the choice is part of H3c.

## Evidence

`tests/syntax.rs`: bit strings derived by hand from the syntax tables (T.35 statistical and curve mode, AVS form,
static metadata), wrong identifiers, truncation, a zero marker bit, values that do not fit, `proptest` round trips of
random in-range metadata in both framings, and hostile random bytes into every parser (no panic). `tests/embed.rs`: SEI NAL round trips in all three codecs, other T.35 providers left alone, AVS scanning, `cuvv`, descriptor strings. `tests/oracle.rs`: an HEVC stream (ffmpeg + libx265) with our SEI NAL; `ffprobe -show_frames` must read the same statistics, flags and counts (skips when ffmpeg / libx265 are missing; CI uses the `CFA--ffmpeg` build). Locally FFmpeg 6.1.1 passed.

`tests/tonemap.rs` (H3b): PQ anchor values, the base curve and its derivative against a numeric derivative, process 0 mapping `max_lum` to the display maximum, the three `max_lum` cases, adjustments 1 (clamp) and 2 (blend), the branch choice, the linear bands, adjustment 0 (skip and apply), the cubic closed form against an independent linear system (points, end slopes, smooth join), degenerate intervals, process 0, 1 and 2 cases, and `proptest` runs with hostile parameters (no panic, no NaN).

## H3c: assembling the curve (`build_tone_curve`)

`build_tone_curve` assembles the base curve, the linear segment and up to two cubic intervals into a
`ToneCurve` (formulas 76-79). The text of 9.3.1 does not say outright which transmitted spline feeds
which interval, so the choice is recorded here (open point, to confirm against the standard's
test vectors when available):

* interval 1: the first transmitted spline when its `3Spline_TH_mode` is 0 (process 1), else the
  default processes (process 0);
* interval 2: the spline of mode 1, 2 or 3 (process 2), the second transmitted one or the single one
  (the standard copies its mode to interval 2);
* a second spline of mode 0, or more than two splines, give no curve (`None`);
* a spline that lies below the end of interval 1 is skipped.

## H3c: pixel application (`apply`)

`tone_map_pixel` applies a `ToneCurve` to a PQ-coded RGB pixel (9.4 formulas 79-81, 9.5 formulas
82-90, 9.6 identity) and returns linear light. Reading choices, to confirm against the standard's
test vectors:

* formula 86 prints the matrix on `f[i]`, but the text above it converts `f_TM_PQ`; the tone mapped
  pixel is used (otherwise the correction could not act on the mapped signal);
* `C1` is the upper six bits of `color_saturation_gain[1]` over 128 and `M = 2^(gain[1] & 3)`;
* `B` is clamped to 0.8..1.0 as the text states for its range, `S_ca` to 0.0..1.0;
* the SDR branch (section 10) and the HLG branch (section 11) are not implemented yet.

## H4: statistics (`stats`, statistical mode)

`StatsAccumulator` collects the per-pixel maxRGB of a frame and gives `minimum_maxrgb_pq`,
`average_maxrgb_pq` (the mean in linear light, A.6), `variance_maxrgb_pq` (the 90 % minus the 10 %
point, A.7) and `maximum_maxrgb_pq`; `TemporalFilter` is the FIFO averaging of A.4. Choices and open
points:

* everything runs on the 12-bit codes (the field resolution), a 4096-bin histogram, so the memory
  is bounded;
* the variance percentiles are taken on the PQ values (A.7 step 5 converts only when they are
  linear), and "the smallest code with at least p of the pixels at or below it" is the percentile;
* the FIFO length of A.4 is not given by the standard: it is a parameter of `TemporalFilter::new`;
* scene change detection is **not** in T/UWA 005.1 (it is in GY/T 358 B and T/UWA 005.2-2, which are
  not available to this work): the caller passes the `scene_change` flag;
* curve parameter generation (A.2, A.3, GY/T 358 B.5-B.6) is not part of the statistical mode and
  stays out (R1.14c).

## Analysis command (H4)

`clip.hdrVividAnalyze` (engine) runs the statistics over a video clip and writes a sidecar JSON file
(`cfa4-hdrvivid-analysis`, version 1): per frame the raw and the temporally filtered statistics and the
`itu_t_t35_payload()` hex of the statistical-mode metadata. Open points, all documented here on purpose:

- The pixels are taken as BT.2020 primaries, no gamut conversion; other gamuts give approximate figures.
- Linear 1.0 is mapped to 203 cd/m2 (the working-space reference white), then PQ-coded.
- The scene changes come from the Scene Edit Detection shot detector (005.1 does not specify one).
- The run is synchronous (no background job yet); the export does not read the file (separate plan).
