# Hardware parity

> **Nem cél / Non-goal (2026-10-30):** a Windows-, macOS- és Android-paritás nem cél. A CFA4 kizárólag Ubuntu/Kubuntu 26.04 AMD64-re készül; a célalkalmazás más platformokon elérhető funkciói csak a Linuxra átültethető részükben számítanak. Az Apple-formátumok (ProRes, Apple Log, QuickTime/MOV) támogatása formátum, nem platform, ezért marad. / Windows, macOS and Android parity is not a goal; CFA4 targets Ubuntu 26.04 AMD64 only. Apple formats stay supported.

> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-27 · **Change:** minor (Ubuntu 26.04 only: the macOS and Windows columns and backends removed) · **Target:** Adobe Premiere Pro 2026 (26.5.2)

Each hardware feature Premiere uses against ours on Ubuntu 26.04. Implementation detail lives in
[`crates/platform/README.md`](../crates/platform/README.md) (decode / encode backends, the one
crate allowed `unsafe`, [ADR 0001](adr/0001-platform-ffi.md)), the GPU compositor in
[architecture.md](architecture.md), and timings in [performance.md](performance.md).
Hardware paths are always optional: our software codecs are the tested fallback, and a hardware
decoder that fails mid-stream hands over to software (`HybridDecoder`).

Premiere's side is from Adobe's published GPU and hardware-acceleration documentation and
release notes (Premiere does not run on Linux).

## Hardware decode

CFA4 runs on Ubuntu 26.04 only; Premiere runs on macOS and Windows, so its column lists what it
does there.

| Codec / profile | Premiere (macOS / Windows) | **Ours** (Ubuntu 26.04: NVDEC, VA-API) |
|---|---|---|
| H.264 8-bit 4:2:0 | yes (Intel, NVIDIA, AMD, Apple silicon) | **yes** (NVDEC; VA-API Intel / AMD / Mesa) |
| H.264 10-bit / 4:2:2 | Apple silicon; Intel; NVIDIA Blackwell (MXF too) | no (declined; no software fallback, [G3](gaps.md#g3-10-bit-and-422-camera-media-needs-hardware)) |
| HEVC Main / Main 10 4:2:0 | yes | **yes** (NVDEC 8/10; VA-API Main / Main 10) |
| HEVC 4:2:2 10-bit | Apple silicon; Intel; NVIDIA Blackwell | no |
| VP9 profile 0 / 2 | — | software (VA-API VP9 not yet) |
| AV1 main 8 / 10 | Windows | software |
| ProRes | Apple silicon | software |
| Field-coded H.264 | yes | no |

Measured (`cargo xtask bench --hw off|auto`): Intel Iris Xe VA-API H.264 2160p 417 → 11.4 ms,
HEVC Main 10 2160p 212 → 18.4 ms CPU per frame. Every decoded picture is read back to the CPU
and re-uploaded to wgpu (**no zero-copy** yet), which Premiere avoids.

## Hardware encode

| Codec | Premiere (macOS / Windows) | **Ours** (Ubuntu 26.04) |
|---|---|---|
| H.264 8-bit | yes (Apple silicon, Intel QSV, NVENC, AMD) | **NVENC** (opt-in); **VA-API on AMD / Intel (experimental, not yet tried on real hardware)**, opt-in the same way |
| H.264 10-bit / 4:2:2 | Apple silicon, Intel | no |
| HEVC Main 8-bit | yes (Apple silicon, QSV, NVENC, AMD) | **NVENC**; **VA-API on AMD / Intel (experimental, not yet tried on real hardware)**. A hardware-only format, offered where the router sends `video.encode.hevc` to a backend whose probe answers |
| HEVC Main 10 / HDR (PQ, HLG) | yes | **NVENC** where the GPU has 10-bit HEVC (HDR10 SEI, `mdcv` / `clli`); VA-API Main 10 not written yet (an HDR export is declined there) |
| ProRes | Apple silicon | software |
| AV1 | via plug-ins / newer GPUs | no |

Measured: NVENC HEVC round trip 48.9 dB luma PSNR (8-bit), 71.1 dB (10-bit) on an RTX 5060.

**NVENC API 13.1 options (CFA4-NVENC-131-002, step (a)):** with an API 13.1 driver the Export panel (Video) offers, only where `export.hardwareCaps` says the GPU takes them: the ultra high quality tuning (H.265, CUDA compute capability 7.5 or newer), the lookahead level (off, 1, 2, 3, auto; at most the level the GPU reports) and unidirectional B-frames. Engine parameters `hwTuning`, `hwLookahead`, `hwUniDirectionalB` (settings key `hardwareTuning`); all off writes the stream the hardware path wrote before. The header offsets and capability numbers are checked against NVIDIA's `nvEncodeAPI.h` 13.1 (`abi_tests.rs`). **Not run on a GPU yet:** the cloud container has none, so the session path (UHQ preset, `frameIdx`, the longer picture ring with lookahead) is layout-tested only; step (b), below, is layout- and capability-tested only.

**NVENC API 13.1 options, step (b) (CFA4-NVENC-131-002):** hierarchical B-frames as references (`useBFramesAsRef`) and the temporal filter (`tfLevel` 4). Both need four B-frames between references (`frameIntervalP` 5), so they are offered only where `export.hardwareCaps` reports `bFrameRefs` / `temporalFilter` (the encoder's `NV_ENC_CAPS_SUPPORT_BFRAME_REF_MODE` / `SUPPORT_TEMPORAL_FILTER` and at least four B-frames, for both H.264 and H.265). Engine parameters `hwBFrameRefs`, `hwTemporalFilter` (`hardwareTuning.hierarchicalB` / `temporalFilter`); they exclude `hwUniDirectionalB`. An export that cannot have the four B-frames (Baseline profile, key frame distance 4 or less, no B-frame capability) is declined with the reason, never written without. The output delay is the B-frame count (4), a bound on how far any picture sits from its display position, so DTS/PTS and the MP4 `ctts` stay valid whatever pattern the encoder picks. **Not run on a GPU:** the capability numbers (43, 55) follow the header's enum order; the session path is untested on hardware (`docs/development/deferred-physical-tests.md`).


## GPU rendering

| Feature | Premiere (Mercury Playback Engine: Metal, CUDA, OpenCL) | Ours (wgpu: Vulkan, OpenGL ES) | % |
|---|---|---|---|
| Compositing, blend modes, transforms | GPU | **GPU** (#32), CPU compositor is the oracle | 90% |
| Accelerated video effects | ~82 of ~92 effects marked Accelerated (reference list `plan/premiere/10-effects-list.md`) | **34 effect ids** (`render::gpufx::GPU_EFFECTS`): colour, levels, blurs, sharpen, crop, transform, flips, vignette, video limiter, ASC CDL, channel mix, Lumetri basic / creative / vignette | ~40% |
| Lumetri curves, wheels, HSL secondary | GPU | CPU | 0% |
| Keys (Ultra Key), masks, distortions, transitions | GPU | CPU (masks have WGSL parity tests, not in the live path) | 10% |
| Export rendering on the GPU | yes | **yes** (#421; Export ▸ GPU Rendering, Auto): 2.4× (1080p) to 3.2× (4K) faster on effects-heavy timelines | 80% |
| Thumbnails on the GPU (26.0) | yes | CPU | 0% |
| Software adapter fallback | warns | the monitors and exports render on the CPU renderer on a software adapter (llvmpipe, lavapipe), and the router logs why (#632); `CFA4_GPU_SOFTWARE=1` forces the GPU path for tests | — |
| Intel integrated graphics | supported | start-up crash on Intel UHD (#512) | — |

## Devices and I/O

| Hardware | Premiere | Ours | % |
|---|---|---|---|
| Audio interfaces | CoreAudio, ASIO, WASAPI; multichannel mapping | cpal (ALSA, PipeWire / PulseAudio through ALSA); device reports #605, #602 | 60% |
| Voice-over microphone | yes | yes (punch-in) | 80% |
| External video monitoring (Mercury Transmit, Blackmagic DeckLink, AJA) | yes | no | 0% |
| Second computer monitor full-screen playback | yes | full screen inside the app window; no separate-display output or floating windows on other screens (#466) | 40% |
| HDR display | macOS EDR, Windows HDR | no (SDR display of HDR sequences; Wayland HDR not used yet) | 0% |
| Control surfaces (EUCON, Mackie HUI / MCU) | yes | no (not in the first control-surface release) | 0% |
| Jog/shuttle (Contour ShuttlePRO / ShuttleXpress) and generic MIDI controllers (CC, notes, 14-bit, encoders, MIDI Learn) | through the vendor's key-emulation driver; no MIDI mapping | built on Linux, not yet measured on a device: discovery, MIDI Monitor, the F0 Learn machine (7 s / 1.5 s, type hint, confirm), ShuttlePRO hidraw reading with an inotify watch and a 2 s scan (the device's evdev node when hidraw cannot be opened; the shuttle's return to the middle is inferred there), trim mode for the ring and the jog, fader/knob pickup (threshold 10 / 1280), endless encoders on mixer strips (step by step), and profile files. The packaged udev rule is `70-cfa4-surfaces.rules` (`TAG+="uaccess"`, vendor `0b33`). M1–M10 on the reference machine is still empty ([template](audit/hw/CFA4-CONTROL-SURFACE-M1-M10.md)). Mackie/HUI and motor faders are not in this release ([ADR 0012](adr/ADR-0012-control-surface.md)) | 40% |
| Extra mouse buttons and per-mouse gesture profiles (evdev, CFA4-CONTROL-SURFACE-GESTURE-001 MG7) | through the mouse vendor's driver / OS button mapping; no per-mouse gesture profile | built on Linux, not yet measured on a device: an opt-in, per-device evdev path read-only from `/dev/input/event*` (std `File`, no grab, no `uinput`, GDR-23), sysfs discovery with stable ids across ports (plan 9.2), every `EV_KEY` code (no fixed button count), a code gate for keyboard-interface nodes, a window-active gate, Qt/evdev duplicate absorption with a learned per-device window, handedness and middle-button-emulation detection (KDE `kcminputrc`, sysfs, calibrating Learn), a profile per mouse, and the Qt list in Settings ▸ Control Surfaces ▸ Mouse Gestures. The packaged udev rule `70-cfa4-surfaces.rules` gives `uaccess` to mouse nodes only. Since MG8 a stroke over a keyframe (Effect Controls, a clip's Volume key, a track automation key) jumps the playhead to that key; the reach of the key hit areas with a real mouse is open (P-MG8-1…4, [MG8 validation](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-VALIDACIO.md)). Since MG9 a stroke over a transition or a caption block jumps the playhead to its start and one over an Effects tree effect applies that effect to the selected clips; the reach with a real mouse is open (P-MG9-1…6, [MG9 validation](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-VALIDACIO.md)). Since MG10 a stroke over a Project panel item (List, Icon or Freeform view, bin tabs and windows) opens it in the Source Monitor; the reach with a real mouse is open (P-MG10-1…6, [MG10 validation](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG10-VALIDACIO.md)). Since MG11 an area binding selects the items under the rectangle on the Project panel's List, Icon and Freeform views, a stroke over a Text panel Captions or Graphics row jumps the playhead to its start, and one over an Effect Controls header toggles that effect; the reach with a real mouse is open (P-MG11-1…9, [MG11 validation](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md#14-validáció-f5)). Reference-machine procedures P0–P16 are open ([MG7 validation](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-VALIDACIO.md), [`deferred-physical-tests.md`](development/deferred-physical-tests.md)) | 0% measured |
| LTC timecode input | yes | no | 0% |
| Tape / deck control | legacy | no | n/a |

## Summary

**Hardware dimension: ~45%, 100–170 h.** Ahead of Premiere: it runs on Linux at all, with
hardware decode through VA-API and NVDEC. Behind, by user impact: zero-copy upload; GPU effects
beyond 34 (Lumetri curves / wheels / HSL, keys, masks, transitions); Intel and AMD encoders
(VA-API H.264 / HEVC Main encode written, experimental until a real Intel or AMD machine has tried it); VP9 / AV1 hardware decode; 10-bit / 4:2:2 decode; HDR display; external video
I/O and control surfaces (need hardware we don't own). Calibration: one decode backend ~3–5 h,
one encoder ~4–8 h ([target-app-parity.md](target-app-parity.md#calibration)).

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-10-10 | major | Created from ROADMAP.md's performance-and-hardware row and `crates/platform/README.md`; added Linux NVDEC (#549), GPU export and Lumetri on the GPU (#421), Premiere's per-platform hardware list, devices and I/O |
| 2026-10-27 | minor | Ubuntu 26.04 is the only platform: macOS and Windows columns, VideoToolbox / Media Foundation backends and their measurements removed; HEVC NVENC listed for Linux; 120–200 → 100–170 h |
| 2026-11-13 | minor | Jog/shuttle and generic MIDI controller row added (CFA4-CONTROL-SURFACE-001 F0, specified only) |
| 2026-11-15 | minor | Jog/shuttle and generic MIDI row updated to the code that exists (Learn, Monitor, ShuttlePRO, pickup). M1–M10 is not filled in |
| 2026-11-16 | minor | Jog/shuttle row: trim mode (ring → dynamic trim at its speed, jog → one-frame nudge) |
| 2026-11-16 | minor | Generic MIDI row: endless encoders move mixer strips step by step |
| 2026-11-20 | minor | Jog/shuttle row: evdev fallback for the ShuttlePRO when the hidraw node cannot be opened (CS-8) |
| 2026-12-06 | minor | Extra mouse buttons / per-mouse gesture profile row added (GESTURE MG7 evdev path, E0–E8; not measured on a device) |
| 2026-12-06 | minor | Extra mouse buttons row: a stroke over a keyframe takes the playhead to it (GESTURE MG8; not measured on a device, P-MG8-1…4) |
| 2026-12-07 | minor | Extra mouse buttons row: a stroke over a transition, a caption or an Effects tree effect names it (GESTURE MG9; not measured on a device, P-MG9-1…6) |
| 2026-12-07 | minor | Extra mouse buttons row: a stroke over a Project panel item opens it in the Source Monitor (GESTURE MG10; not measured on a device, P-MG10-1…6) |
| 2026-12-13 | minor | Extra mouse buttons row: area selection on the Project panel, the Text panel's lists and the applied effect (GESTURE MG11; not measured on a device, P-MG11-1…9) |
| 2026-12-29 | minor | VA-API H.264 and HEVC Main encode on AMD / Intel listed as experimental (CFA4-ACCEL-G5-REMAINING-001 R2.3–R2.6); Main 10 not yet |
