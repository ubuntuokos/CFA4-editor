# cfa4-capture

The device-independent capture and playout interface (HAL), layer L1, [CFA4-DECKLINK-001](../../docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.5, plan 5.1.

**State: types, traits and pixel packers (F1a.2).** The types (`DeviceId`, `Capabilities`, `CapturedFrame`, `OutFrame`, `HdrMetadata`, `FrameTimecode`, `FrameClocks`...) and the three object-safe traits `DeviceProvider`, `CaptureStream` and `PlayoutStream`. No provider yet: the mock and replay providers, the frame ring v2 follows in F1a; the DeckLink provider is `cfa4-decklink` (F1b).

A provider only gives and takes pictures, sound, timecode, ancillary data, HDR metadata, clocks and events. Buffers, encoding, files and projects belong to the recorder (`cfa4-ingest`) and the engine. Every fallible call returns `Result`; no `unsafe`, no threads.

## Pixel packers (`pixel`, F1a.2)

`2vuy`, `v210`, `r210`, `R10L`, BGRA and ARGB to and from planar `u16` planes, with checked sizes. `R12L` is refused until its bit order is verified against the vendor documentation and a card (F1b). The `v210` and `2vuy` layouts are also written by `cfa4-mxf`; the packers here are separate because they are the capture hot path, and a test checks them bit for bit against the MXF writer (CFA4-DECKLINK-001 F0.6 overlap, recorded in `docs/coordination-log.md`).

## Control protocol (`protocol`, F1a.3)

The JSON-lines vocabulary between the supervisor and a provider process (`cfa4-io-host`, ADR 0019): `Command` and `Event`, `encode_line` / `decode_line` (lines bounded to 1 MiB; unknown messages are `ProtocolError::Unknown` so an older peer can ignore them), `check_version`. Pictures go through the frame ring (`cfa4-io-core`), whose path `Event::InputOpened` reports. No socket and no process here: the transport is the supervisor's (`cfa4-io`, F1b).
