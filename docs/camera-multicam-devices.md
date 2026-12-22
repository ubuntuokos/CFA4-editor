# Multi-camera device compatibility (CFA4-CAMERA-INTELLIGENCE-001 F6)

Structured list of capture, timestamp and hardware-trigger support. The machine-readable
table is `cfa4_camera_core::DEVICE_COMPAT`. Hardware trigger and physical multi-camera
capture need real devices and stay **BLOCKED** (plan BL-4, R1.15). Rows are also listed in
[`docs/development/deferred-physical-tests.md`](development/deferred-physical-tests.md).

Clock math reuses the existing CFA4 primitives:

| Primitive | Crate | F6 use |
|---|---|---|
| `FrameClocks.stream` (`Tick`), `tai_ns` | `cfa4-capture` | capture stream and TAI timestamps |
| PTP / 90 kHz RTP media clock | `cfa4-st2110` | ST 2110 clock lock |
| LTC / MTC frame labels | `cfa4-tcsync` | timecode clock lock |

| Id | Device | Capture | Timestamps | Hardware trigger | Notes |
|---|---|---|---|---|---|
| `capture-mock` | `cfa4-capture` Mock | software only | supported | BLOCKED | Synthetic F6 tests |
| `capture-replay` | `cfa4-capture` Replay (`CFA4CAP1`) | software only | supported | BLOCKED | Recorded files |
| `capture-decklink` | DeckLink SDI/HDMI | BLOCKED | BLOCKED | BLOCKED | Physical DeckLink (BL-4) |
| `st2110-ptp` | ST 2110 / PTP | BLOCKED | software only | BLOCKED | Clock math present; live flow physical |
| `tcsync-ltc` | LTC (`cfa4-tcsync`) | software only | supported | BLOCKED | Physical LTC generator deferred |
| `tcsync-mtc` | MTC (`cfa4-tcsync`) | software only | supported | BLOCKED | Physical MIDI interface deferred |
| `usb-ptp-mtp` | USB PTP/MTP stills | discovery only | discovery only | BLOCKED | No tethering image path |
| `hw-trigger-gpio` | GPIO / genlock pulse | BLOCKED | BLOCKED | BLOCKED | No supported trigger device here |
| `motmot-camtrig` | motmot-camtrig | NO-GO | NO-GO | NO-GO | Unlicensed; F0 NO-GO |

Acceptance without hardware: synthetic sync residual ≤ 0.5 frame (`SYNC_ERROR_FRAMES`) and
multi-view fusion on known geometry (`crates/camera-core/tests/f6_acceptance.rs`).
