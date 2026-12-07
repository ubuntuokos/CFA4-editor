# cfa4-capture

The device-independent capture and playout interface (HAL), layer L1, [CFA4-DECKLINK-001](../../docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.5, plan 5.1.

**State: skeleton.** The types (`DeviceId`, `Capabilities`, `CapturedFrame`, `OutFrame`, `HdrMetadata`, `FrameTimecode`, `FrameClocks`...) and the three object-safe traits `DeviceProvider`, `CaptureStream` and `PlayoutStream`. No provider yet: the mock and replay providers, the pixel packers and the frame ring v2 follow in F1a; the DeckLink provider is `cfa4-decklink` (F1b).

A provider only gives and takes pictures, sound, timecode, ancillary data, HDR metadata, clocks and events. Buffers, encoding, files and projects belong to the recorder (`cfa4-ingest`) and the engine. Every fallible call returns `Result`; no `unsafe`, no threads.
