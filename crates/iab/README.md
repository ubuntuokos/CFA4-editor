# cfa4-iab

Clean-room Immersive Audio Bitstream (IAB) decoder, renderer and writer in pure Rust. IAB is the
object-based sound format of SMPTE Digital Cinema Packages (ST 429-18) and IMF (ST 2067-201).
Layer L0: depends only on `cfa4-bitstream` and `thiserror`. No `unsafe`, no panics on malformed
input.

## Specification

SMPTE ST 2098-2, *Immersive Audio — Bitstream Specification*. The decoder follows the syntax of the
public committee draft of its 2026 revision ([github.com/SMPTE/st2098-2](https://github.com/SMPTE/st2098-2)),
checked against the published editions. Edition used for checks and comments: **ST 2098-2:2022**
(published), with **ST 2098-1:2018** (the metadata vocabulary) and **ST 2098-5:2018** (channel and
soundfield group names). The 2019 edition added 24000/1001 and the BS.2051 UseCases and channels; the
2022 edition changes no bit. The standards' texts are copyrighted and stay outside the repository;
this crate cites them by number only. No other IAB implementation was consulted.

Where the draft goes beyond the published standard, the crate still reads and writes it, but
`conformance` reports it for DCP and IMF output: the 30000/1001 and 60000/1001 frame rates and the
FrameSequence element (0x800). Table numbers in older comments follow the draft (for example the
ElementID table is 15 in the draft and 14 in ST 2098-2:2022).

- Clauses 5, 7-10: Plex coding, the IABitstream frame (preamble and IAFrame segments), the
  element tree (IAFrame, BedDefinition, BedRemap, ObjectDefinition, ObjectZoneDefinition19,
  AudioDataPCM, AudioDataDLC, AuthoringToolInfo, UserData, FrameSequence), every frame rate
  (Tables 18, 19, 24, 31, 33, 34, including the five-frame cadence of 30000/1001 and 60000/1001).
- Annex B: DLC lossless coding: lattice to direct-form predictors (Q20), Rice / Golomb and PCM
  residuals, the 96 kHz extension layer over the half-band interpolated 48 kHz base layer, the
  final shift. The arithmetic is the normative 32 / 64-bit integer arithmetic; it wraps where
  hostile coefficients would overflow.

One reading of the draft: in the 96 kHz Rice residual pseudocode the unary quotient and sign are
only applied when RiceRemBits is non-zero, unlike the 48 kHz layer. That looks editorial, so both
layers decode as the 48 kHz one does (quotient and sign always apply).

## API

```rust
let frame = cfa4_iab::parse(&bytes)?;                    // one IABitstream frame (or IAFrame)
let feeds = cfa4_iab::render(&frame, &cfa4_iab::Layout::surround_7_1())?; // [speaker][sample]
let bytes = cfa4_iab::write(&frame)?;                    // PCM or DLC per asset
for f in cfa4_iab::split(&stream) { /* each IABitstream frame of a concatenation */ }
```

Decoded assets are 32-bit left-justified samples (`AudioData::samples`, full scale ±2^31);
`Frame` keeps every bitstream code (gains, positions, spread, zones), so `write(&parse(b)?)`
reproduces the frame.

## Renderer

ST 2098-2 leaves rendering to the cinema processor. `render` follows the bitstream's activation
rules (UseCase of conditional Beds and Objects, BedRemap, 10.4.2 / 10.6.1) and places sound
simply:

- Bed channels go to the loudspeaker with the same ChannelID, or are panned from their nominal
  position (`channel_position`); LFE goes to the LFE (dropped on stereo).
- Objects are panned by distance with constant power (weights 1 / (d² + ε)², far loudspeakers
  under 5 % dropped), spread widens the source, snap sends it to the nearest loudspeaker within
  the tolerance, and the nine zone gains of Table 25 scale their loudspeakers.
- Gains ramp linearly across each sub-block. Decorrelation is not applied. The 19 zones of
  ObjectZoneDefinition19 (Table 28) replace the nine zones when an Object carries them; which
  loudspeaker is in which zone follows its ChannelID (`zone19`), the renderer's own choice.

Layouts (`Layout::all()`), in WAV / SMPTE channel order, with the UseCase codes they activate:
2.0 (0x30), 5.1 (0x01), 7.1 (0x02), 7.1.4 (0x32), 9.1OH (0x06), 9.1HT, 11.1HT (0x04), 13.1HT (0x05),
15.1HT and BS.2051 system D 4+5+0 (0x31). 9.1HT and 15.1HT have no UseCase code in Table 1, so only
unconditional and Always Use elements play there. The loudspeaker names and groups are those of
ST 2098-5; the positions are this crate's choice.

## Conformance

`check(frame, Profile)` returns the broken rules of one decoded frame, each with a stable id;
`check_sequence` does the same between the frames of a track.

| Profile | Source | Rules |
|---|---|---|
| `Bitstream` | ST 2098-2 Annex C, 10.2.5 | `ANNEXC.*`: MaxRendered ≤ 128 (48 kHz) / 64 (96 kHz) and ≥ what the frame can render, description text ≤ 64 bytes with its terminator, no Bed in a Bed child or Object in an Object child, remaps and child Beds that cannot be Activated together; `BED.CHANNELID` |
| `Dcp` | ST 429-18 clause 7.2 | `PROFILE.*`: DLC only, 24 bit, published frame rates only, no UserData, no UseCase 0x30 to 0xFE, no ChannelID above 0x7F, frame size per Table 1 (`check_dcp_frame_size`) |
| `DcpProfile1` | ISDCF Doc 15 clause 5 on top of `Dcp` | `P1.*`: 48 kHz, 24 to 60 fps, one Bed of at most 10 channels from the Doc 15 list, at most 118 Objects with MetaID ≤ 118, no gains, decorrelation, remaps, children, snap tolerance, nineteen zones or authoring info, 1D spread, zone gains from the 11 sets of 5.5 |
| `Imf` | ST 2067-201 clause 5.6 | `PROFILE.*`: PCM only, 24 bit, no BedRemap, no child elements, conditional elements only with UseCase 0xFF |

The DCP and IMF profiles are opposites (DLC against PCM), so repackaging a track from one to the other
always re-encodes. Checking the container (MXF descriptors, CPL, `IAB Profile` metadata) is outside
this crate.

## Writer

`write` produces one IABitstream frame with an empty preamble. PCM assets are written at the
frame's bit depth. DLC assets are lossless: the encoder strips the low bits every sample shares
(ShiftBits), tries lattice predictors of order 2-16 (Levinson-Durbin, 10-bit reflection codes)
against none, and codes each sub-block as Rice or PCM, whichever is smaller. At 96 kHz the base
layer is a smoothed, eight-sample-aligned decimation; any base layer keeps the coding lossless.

## Tests

`src/tests.rs` and `src/dlc.rs`: the five Annex A organisations of ST 2098-2 (two simultaneous Beds,
conditional Beds, Bed remap, Bed with Object, replacement Object) as synthetic frames that must write,
parse, count MaxRendered and render as the annex says; every conformance rule; the layouts and the
nineteen zones. Besides these: Plex examples of 5.2, PCM and DLC frames at 48 and 96 kHz and
several rates round-trip exactly, the 1001 cadences sum to the right sample counts, conditional
Beds and BedRemap follow the UseCase, Objects pan by position with snap, zones and gain ramps,
hostile DLC codes and mutated or truncated frames are errors, never panics. `cfa4-mxf` and
`cfa4-codecs` test IAB tracks in MXF (frame- and clip-wrapped, with and without an index) and
their playback as 7.1. No third-party IAB stream has been tested yet.
