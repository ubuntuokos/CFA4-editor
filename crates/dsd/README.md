# cfa4-dsd

Pure-Rust (no `unsafe`) **DSD** (Direct Stream Digital), the 1-bit format of SACD and hi-fi
downloads: DSF and DSDIFF reading, DSF writing, a decimator (DSD → PCM) and a sigma-delta
modulator (PCM → DSD). It is an L0 crate: it depends only on `thiserror`. FFmpeg upgrade plan, part F2h-2
(plan `f2h-dvda-dsd-terv.md`, approved 2026-11-29).

## Sources and licences

All code is CFA4's own (GPL-3.0-or-later), written from public specifications and textbook
signal processing. No FFmpeg source was read (docs/rules/assets.md §2); FFmpeg is only the test oracle.

| Source | Edition | Used for |
|---|---|---|
| Sony, "DSF File Format Specification" | version 1.01 | the `DSD `, `fmt ` and `data` chunks, channel types, block interleaving, bit order |
| Philips, "Direct Stream Digital Interchange File Format (DSDIFF)" | version 1.5 | `FRM8`, `FVER`, `PROP`/`SND ` with `FS  `, `CHNL`, `CMPR`, the `DSD ` sound chunk; `DST ` is recognised and refused |
| Kaiser-windowed sinc FIR, Butterworth prototype, bilinear transform | textbook | the decimator, the interpolator and the noise transfer function |
| Lee's rule (out-of-band NTF gain 1.5 for 1-bit modulators) | textbook | the modulator's stability rule |

## Design

- **Levels:** the SACD convention. PCM ±1.0 is 50 % modulation: the decimator scales the ±1 bit
  stream by 2 and the modulator scales PCM by ½ (and clips it at ±1.0). FFmpeg's DSD decoder
  does not apply this, so its output is half of ours (the oracle test checks the ratio of 2).
- **Decimator** (`decimate`): Kaiser sinc, β = 10, 1024 taps per DSD64 (scaled with the rate),
  cut-off 30 kHz, output 88.2 kHz. Each input byte selects one of 256 precomputed partial sums.
- **Modulator** (`modulate`): polyphase ×8 interpolation (512-tap Kaiser prototype, β = 9) and
  linear interpolation to the DSD rate, then a 5th-order error-feedback modulator. The NTF has
  its five zeros at DC and Butterworth high-pass poles, its cut-off found by bisection so that
  the gain at Nyquist is 1.5. If the state runs away the filter is reset and counted
  (`Stats::resets`). `Encoder` streams; `encode` is the one-shot form.
- **Writers:** `dsf::header` + `dsf::BlockWriter` write a DSF file while it is modulated (LSB
  first, 4096-byte blocks); `dsf::write` is the one-shot form. `dff::write` is a minimal DSDIFF
  writer used by the tests.

## Status

| Area | Status |
|---|---|
| DSF read: DSD64–DSD512, 1–6 channels, LSB- and MSB-first, short last block, truncated files | done |
| DSDIFF read: uncompressed DSD, channel ids to the WAV order | done |
| DST-compressed DSDIFF | refused with a clear error (`Error::Dst`) |
| `.dsf` / `.dff` import through `cfa4-codecs` (88.2 kHz float PCM) | done |
| DSD (DSF) export, DSD64 and DSD128, File ▸ Export ▸ Media (Qt6 and egui) | done |
| Damaged input: errors, never panics | done |

## Measurements

In-band (0–20 kHz) SNR of a 0.5 full-scale sine against the fitted sine:

| Path | DSD64 | DSD128 |
|---|---|---|
| 88.2 kHz PCM → our modulator → our decimator | 97 dB | 128 dB |
| 44.1 kHz PCM → our modulator → our decimator | 97 dB | – |
| our DSF / DSDIFF → FFmpeg's DSD decoder (352.8 / 705.6 kHz) | 97 dB | 118–124 dB |

NTF gain at 20 kHz at DSD64: 2.6 × 10⁻⁴ (−72 dB).

## Tests

- `src/tests.rs`: DSF round trip with a partial last block, MSB-first DSF, DSDIFF round trip and
  channel order, DST refused, damaged and truncated files never panic, the NTF design rules,
  silence, a sine through modulation and decimation (SNR > 90 dB, level within 1 %), full-scale
  input stays stable, bad rates refused, the streaming encoder and block writer match the
  one-shot forms byte for byte.
- `tests/ffmpeg_oracle.rs`: our DSF and DSDIFF files at DSD64 and DSD128 open in FFmpeg with the
  right codec, rate and channel count; FFmpeg's decode and ours both reach 90 dB in-band SNR and
  their level ratio is 2. Skipped without ffmpeg unless `CFA4_REQUIRE_ORACLES=1`.
- `crates/codecs/tests/dsd_file.rs`: `.dsf` and `.dff` through the media source.
- `crates/export` and `crates/engine`: the DSD (DSF) export format and the DSD64 preset (ffprobe
  confirms the file).
