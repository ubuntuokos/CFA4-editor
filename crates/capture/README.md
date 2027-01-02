# cfa4-capture

The device-independent capture and playout interface (HAL), layer L1, [CFA4-DECKLINK-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.5, plan 5.1.

**State: the contract is complete (F1a.1).** The types (`DeviceId`, `Capabilities`, `CapturedFrame`, `OutFrame`, `HdrMetadata`, `FrameTimecode`, `FrameClocks`...) and the three object-safe traits `DeviceProvider`, `CaptureStream` and `PlayoutStream`, plus the checks every provider and command uses on hostile input: `VideoMode::validate` and `frame_ticks` (exact `Tick` length of a frame), `PcmBlock::validate`, `Capabilities::usable_modes` and `supports` (only what hardware, vendor API and CFA4 path all support is offered), `Availability::is_ready`. Providers: mock, replay (below); the DeckLink provider is `cfa4-decklink` (F1b).

A provider only gives and takes pictures, sound, timecode, ancillary data, HDR metadata, clocks and events. Buffers, encoding, files and projects belong to the recorder (`cfa4-ingest`) and the engine. Every fallible call returns `Result`; no `unsafe`, no threads.

## Pixel packers (`pixel`, F1a.2)

`2vuy`, `v210`, `r210`, `R10L`, BGRA and ARGB to and from planar `u16` planes, with checked sizes. `R12L` is refused until its bit order is verified against the vendor documentation and a card (F1b). The `v210` and `2vuy` layouts are also written by `cfa4-mxf`; the packers here are separate because they are the capture hot path, and a test checks them bit for bit against the MXF writer (CFA4-DECKLINK-001 F0.6 overlap, recorded in `docs/coordination-log.md`).

## Control protocol (`protocol`, F1a.3)

The JSON-lines vocabulary between the supervisor and a provider process (`cfa4-io-host`, ADR 0019): `Command` and `Event`, `encode_line` / `decode_line` (lines bounded to 1 MiB; unknown messages are `ProtocolError::Unknown` so an older peer can ignore them), `check_version`, and `read_line` (a line read with memory bounded by the limit: an oversize line is thrown away, never stored). `DeviceEvent` also carries `FramesDropped` and `Busy` (F1b.8). Pictures go through the frame ring (`cfa4-io-core`), whose path `Event::InputOpened` reports. No socket and no process here: the transport is the supervisor's (`cfa4-io`, F1b).

## Mock provider (`mock`, F1a.4)

`MockProvider`: one deterministic device for the CI, no hardware and no clock. 10-bit 4:2:2 test pictures, running RP 188 time code (drop frame at 29.97 and 59.94 Hz), 1 to 16 channels of 24-bit PCM at 48 kHz in the exact cadence of the frame rate (1602/1601 samples at 29.97 Hz), one ancillary packet per frame; configurable dropped frames, signal loss and format change (`MockConfig`). `next` never sleeps, so a test pulls frames as fast as it wants. The same configuration always gives the same frames.

## Replay provider (`replay`, F1a.5)

`ReplayProvider` plays a recording (`CFA4CAP1`, one mode per file: header, then records with frame number, flags, time code, ancillary block, 24-bit PCM and the picture as packed `v210`) as a device; `ReplayWriter` records captured frames into it (the mock now, a real card in F1b), so a hardware capture becomes a regression source for the CI. Frames come back exactly as recorded, gaps in the frame number included. The file is not trusted: every length is bounded before anything is allocated and a cut or damaged file is an error.
