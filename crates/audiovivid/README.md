# cfa4-audiovivid

Pure-Rust decoder for Audio Vivid, the audio coding of GY/T 363-2023 *3D Audio Coding and Rendering* (the same
text as T/UWA 009.1-2022). Library only: the media source does not open `.av3a` files yet. Codec backlog CB-30.2.

Written from the standard text (clean room). No UWA shared code and no third-party code is used (the UWA Code
Sharing Policy allows shared code to members only). The standard lists patents for most coding tools (see
`docs/patent-review.md`).

## Implemented

- AASF header (`aasf_header()`, table A.2) and AATF frame header (tables A.4, A.6, A.7) for the general bit rate
  coder (`audio_codec_id == 2`): neural-network type, coding profile, sampling frequency, resolution, channel
  layout (table A.8), object and sound-bed configuration, FOA / HOA order, bit-rate index and its tables
  (A.10 to A.20).

- Stage 2, the mono channel's spectrum decode of 7.3, **all of it unverified against a real stream** (see the
  assumptions below): `DecodeQcBits()` side information (table 14) with the scale and noise-filling rules
  (formulas (3), (4), 7.3.3.9), a range decoder over the cumulative tables B.1 and B.9, base table selection from
  table B.8, the context decoding network (tables 15, B.2 to B.7), the base decoding network (table 16, B.10 to
  B.23: transposed convolutions and IGDN) and `decode_channel()` which turns a channel's coded bytes into 1024
  MDCT coefficients (basic configuration, `numGroups == 1`). The code tables B.1 to B.23 are extracted from the
  standard by `scripts/audiovivid/extract_tables.py` (`src/nn_tables.rs` is generated, not edited).
- Stage 3a: `DecodeGroupBits()` and spectrum inverse grouping (7.4), and the inverse MDCT with the long, short,
  cut-in and cut-out windows and overlap-add (7.12); the window sequence long, cut-in, short, cut-out, long
  reconstructs a test signal (test-only forward transform). Assumptions: interleave layout of a group (coefficient
  major, transient group first); IMDCT normalisation `2 / M`, short blocks at sample 448 + 128 b of the 2048-sample
  frame, hop 1024. The window shapes and the overlap rule are from the standard.
- Stage 3b: inverse TNS (7.10): `DecodeTnsSideBits()`, Huffman tables B.25 to B.32, codebook B.33 and the lattice
  filter of the pseudocode. Assumptions: band edges map to bins by `round(f / (fs / 2) * 1024)`; long frames only
  (short frames are `Unsupported`). Erratum: table B.32 prints codeword 10490 for index 1, which collides with the
  6-bit code 40 of index 12; 10496 (the run 10496, 10497, 10498, 10499 of that table's 14-bit codes) is used, the
  generator script records this. The filter is tested for finiteness and band confinement only, not against a
  reference output.
- Stage 3c: frequency-domain noise shaping (7.11): `DecodeFdShapingSideBits()`, LSF dequantization from tables
  B.34 to B.46, LPC spectral envelope (weighting, pre-rotation, 512-point transform, 4-fold interpolation) and the
  sub-band inverse shaping with table B.47. The LSF-to-LPC conversion
  follows 3GPP TS 26.445 clause 5.1.9.7 (formulas (59) to (62), the text the standard points to; the file is in
  the project's source folder, not committed): LSF in Hz on the `[0, 24000]` scale (the encoder's rate is fixed to
  48 kHz, 7.11 encoder description; table B.46 spans 816 to 22046), `q = cos(pi f / 24000)`, `F1` from the even and
  `F2` from the odd (0-based) LSPs. The 3GPP text misprints `a_(16-i)` (51) and `i = 8..16` (62); the consistent
  G.729 style forms `a_(17-i)` of the degree 17 polynomials `A(z) +- z^-17 A(1/z)` are used. Tested by placing
  the LSP roots (`A(w) +- e^{-j17w} A(-w) = 0` at every LSF) and by a LSF to LPC to LSF round trip with the
  text's root search (100 grid points, 4 halvings; test only). No LSF stabilisation or ordering check is applied (the
  standard has none). Assumed: the LPC polynomial is `A(z) = sum lpc[i] z^-i` with `lpc[0] = 1` (the 3GPP
  convention; formula (24) is the same filter in predictor form), magnitude (not squared) for `rawLpcGain`, linear
  interpolation phase, band scaling by the band mean; see `fdns.rs`.
- Stage 4a: dual-channel stereo (7.5): `DecodeStereoSideBits()`, `availableBits`, channel byte split
  (formulas (5) to (7)), M/S upmixing (8), (9) and inverse ILD (10), read as `16 / IldQIdx - 1` (the printed
  precedence is ambiguous; `IldQIdx == 0` is rejected). MCR (`useMcr == 1`, up to 32 kbit/s) only parses its
  indices; its upmixing is `Unsupported` (it defers to `couple_channel_element()` and tables B.154, B.155 of
  GB/T 33475.3-2018). The caller supplies `useMcr` (bit rate rule of 7.5.2) and `bitsPerFrame` / `bitsUsed`.

- Stage 4b: multi-channel (7.6): `DecodeMcSideBits()` (table 21), `McBitsAllocation()` (silent channels 8 bytes, LFE
  10/15/20 bytes by `cpeRate`, 8 safe bytes per channel, formula (11) `availableBytes * chBitRatios / 64`, a second
  pass for the leftover and the rest to the largest channel) and the upmixing (M/S as in 7.5, then the inverse
  ILD with table B.24; the text calls it B.26; it has 30 entries, `mcIld` 30 and 31 are rejected). Assumptions:
  `channelPairIndex` -> `(ch1, ch2)` is not given in 7.6 (the row-major upper-triangle enumeration that formulas (14) and (15) of 7.7.3.3 give for HOA is assumed here too); the reading of steps
  c) and d); `channelBytes` includes the safe bytes. Step e) (the upper limit per channel and the
  redistribution) is not specified: the limit is a caller parameter and exceeding it is `Unsupported`. Formula
  (11) is in the 009.1 text only (the GY/T 363 copy prints it as an image).

- Stage 4c: bandwidth extension (7.9): `DecodeBweSideBits()` (table 27), the configuration tables 28 to 43 (mono,
  stereo, multi-channel, HOA; self-consistency tested: `tT_SFB` against the SFB and tile edges), spectrum
  replication, whitening off / medium, envelope adjustment (formulas (19) to (23), gain `sqrt(targetEner /
  currEner)`) and the enabling conditions (7.9.3.5). Assumptions: formula (23) read as
  `2^(sfbEnvQIdx / 4.24966 - 4.0)` (the text layer prints the `-4.0` after the fraction); formula (18) applied
  literally (an RMS over `[i - AvgSize, i + AvgSize]`) with `AvgSize` a caller parameter because the standard does
  not give it; the mono rows "44, 56 / 64, 72 / 80, 96" read as `(32, 56] / (56, 72] / (72, 96]`; the merged HOA
  cells read as four groups, unlisted HOA rates are `Unsupported`. **High whitening is `Unsupported`** (random
  noise "of a certain amplitude", neither the amplitude nor the generator is given). The frequency area of the
  band above the last SFB and the interaction with `FRAME_LEN` short blocks are not specified.

- Stage 5: HOA (7.7, 7.13): `DecodeHoaSideBits()` (table 22) for the group layouts of tables 23 to 25,
  `HoaSplitBytesGroup()` (formulas (12), (13): integer division, the remainder is reported, the text has no rule),
  `Avs3HoaInverseDMX()` for full-band M/S (`chIdx` = row-major index in the strict upper triangle, (14), (15);
  (16), (17) = the M/S upmix of 7.5) with the inverse ILD (B.24) on every channel of the group (assumed:
  `groupILD` has one entry per channel), the real spherical harmonics of table 47 (tested to be orthonormal over
  the sphere, polar angle `theta`, azimuth `phi`) and the synthesis of formula (32) plus the residual (assumed:
  one residual channel per coefficient row, rows in table order). **`Unsupported` / not done**: sub-band M/S
  with a mixed `sfbMask` (the 22 sub-band edges are not given; an all-ones mask is accepted as full band);
  turning `basisIdx` into virtual speaker coefficients: table B.48 lists two indices per speaker, the text calls
  them (horizontal, pitch) but table 47 uses `theta` (angle of `cos theta`, i.e. polar) and `phi` (azimuth) and the
  second B.48 values (768 to 128 of 1024) read as an elevation, so the angle mapping cannot be settled; tables
  B.48 and B.49 and formulas (26) to (31) are therefore not embedded and the caller supplies the matrix `A`;
  the sample layout and order of the HOA output channels, `HoaPostSynthesisFilter()` details beyond (32).

## Comparison with T/UWA 009.1-2022 Part 1 (the same standard)

Checked against `TUWA-009.1-2022-Part1.txt` (a text-layer extraction; neither text is committed):
- Formulas (3) and (4) (`nfParamQ = nfParamQIdx / 23.34`, `featureScale = 10^((scaleQIdxLc - 255) / 31.875)`),
  the `raw_stream_length` 32 / 16 bit mismatch (table A.2 vs semantics), the references to GB/T 33475.3-2018
  (MCR, lossless coding) and the `mcIldCodebook` reference to "Table B.26" (the annex lists the mcILD table as
  B.24) agree in both texts: they are in the standard, not a transcription error of one copy.
- Table A.15 is printed correctly in 009.1 (index 0x0 = 152 kbit/s): this settles the misprint in GY/T 363.
- Annex B float tables B.2 to B.23: identical except 3 low-digit differences (B.2, B.6) and 8 places where the 009.1
  text lacks values or carries a stray one (B.4, B.8, B.22). GY/T 363's table B.8 is an exact geometric progression
  (ratio 1.131) and complete (64 values); the 009.1 text breaks that progression, so GY/T 363 is used. The
  differences are from the text layer or typos and cannot be resolved without the printed originals.

## Not implemented (each returns `Error::Unsupported` or is simply absent)

- Objects and rendering, metadata decoding (chapter 9): not started.
- Metadata decoding (chapter 9), the per-frame side information before `DecodeQcBits()`, spectrum inverse
  grouping, two-group noise filling, the low-complexity configuration (`nn_type == 1`: only its side information
  parses), the weights of annex E.6 (encoder side, not needed), stereo / multi-channel / HOA upmixing, bandwidth extension, TNS, frequency-domain noise shaping, IMDCT,
  HOA spatial decoding, rendering.
- Lossless audio coding (`audio_codec_id == 1`): the standard defers it to GB/T 33475.3-2018, chapter 8.

## Known gaps in the standard text and what was assumed

- `raw_stream_length` is 32 bits in table A.2 and 16 bits in the semantics; the table is followed.
- The CRC polynomial of `crc_check` is not given (it refers to GB/T 33475.3-2018): the CRC bytes are returned
  and not verified.
- Table A.15 prints its first row as `H`: read as index 0x0 (152 kbit/s).
- For `coding_profile == 2`, `order` + 1 is read as the ambisonics order (0 is FOA, 1 second order, 2 third order),
  which matches the HOA bit-rate tables A.14, A.19 and A.20.
- There are no test vectors and no sample streams; the tests are round trips through a test-only writer and
  damaged input without a panic.
- The range coder itself (initialisation, renormalisation, termination) is not in the text. `range.rs` is an
  LZMA-style 32-bit carry-propagating decoder over the 16-bit tables, tested only against its own test encoder.
- Symbol-to-value mapping of the range coded indices is not stated. The tables peak at symbol `n / 2 - 1` (for the
  tables up to a few hundred symbols), which is used as the zero symbol with step 1; the tables of 600 symbols
  and more peak at the edge and are likely escape-coded: unresolved.
- The order of the coded symbols (channel-major, 16 context channels coded with tables 1 to 16 of B.1), the byte
  alignment between `contextNumBytes` and the streams, the kernel / gamma weight order, the transposed
  convolution padding and the IGDN form (see `nn.rs`) and the noise generator are assumed or left to the caller.
  A wrong assumption gives wrong audio, not an error, until a reference stream or the reference software can be
  compared.
