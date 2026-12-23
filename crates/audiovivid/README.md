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

## Not implemented (each returns `Error::Unsupported` or is simply absent)

- Everything from the raw data block onward: metadata decoding (chapter 9), side information, range decoding,
  inverse quantization, the inverse neural-network transform with the weights of annex E.6, spectrum inverse
  grouping, stereo / multi-channel / HOA upmixing, bandwidth extension, TNS, frequency-domain noise shaping, IMDCT,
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
