# cfa4-obs

Live studio core for CFA4 (layer L5), phases S0–S1 of
[CFA4-LIVE-STUDIO-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LIVE-STUDIO-001.md): the OBS Studio core (**libobs**)
does the real-time work now, behind a Rust trait, in its own supervised process; CFA4's own Rust
code replaces it part by part later (plan S12+).

## What it contains

| Module | What |
|---|---|
| `StudioBackend` (lib.rs) | the compositor trait: video settings, a scene, frames out. Every backend implements it; callers see only it |
| `scene` | S1: the scene the engine sends (`HostScene`: layers bottom first, each a picture and OBS's scene-item geometry: crop, scale, rotation about the top-left corner, position), checked and loaded (`HostScene::load`), and `compose`, the software compositor of it |
| `software` | the pure-Rust backend: always available; the fallback when libobs cannot start. Composites the scene once per change (opaque black under it) and paces the frames |
| `libobs` | the binding of the pinned CFA4 libobs 33.0.1 build, loaded at run time from `$CFA4_LIBOBS_DIR/lib/libobs.so.30` (default `/opt/cfa4/libobs-33.0.1`); any other version is refused. A scene is a private libobs scene of `cfa4_picture` sources (an asynchronous video source type registered from Rust, plan V.3; no libobs plugin needed for pictures), placed with OBS's own scene-item transform. `ffi` holds the transcribed declarations (with layout tests against the installed headers), `sys` is the only module with `unsafe` |
| `ring` | the frame ring (re-exported from `cfa4-io-core`, READY-V2): program frames in a private (0600) shared-memory file in `$XDG_RUNTIME_DIR`; torn frames are dropped, never shown. Layout version 2 (magic `CFA4RNG2`; time code, flags, optional audio block) in the table of `crates/io-core/README.md`. The studio still writes BGRA/RGBA frames without sound (`audio_len = 0`) |
| `host` | `Supervisor`: starts `cfa4-studio-host`, watches it, restarts it after a crash (100 ms back-off, doubling to 5 s; gives up after 5 crashes a minute), stops it (quit, then kill after 2 s) |
| `ptp` | ST 2110 addendum T1: the PTP state `ptp4l` reports, read with `pmc -u -b 0 -d $CFA4_PTP_DOMAIN` (default 127, ST 2059-2; 2 s timeout; linuxptp runs PTP, CFA4 only reads, plan D9), the TAI time (system UTC + the grandmaster's `currentUtcOffset`) and the `ts-refclk` / `mediaclk` an ST 2110 sender signals now (the grandmaster and `direct=0` when locked, else `localmac` of `$CFA4_PTP_INTERFACE` or the first interface, and `sender`). Shown as `ptp` in `live.studio.host.status` |

## How the pieces fit (plan V)

```text
cfa4-cli serve (engine)                         cfa4-studio-host (apps/cfa4-studio-host)
 live.studio.host.start ── Supervisor ──spawn──► libobs 33.0.1 (or software backend)
 live.studio.host.status   (restart on crash)    empty scene ──raw video──► RingWriter
 live.studio.frame ◄──── RingReader ◄──── frame ring (shared memory, survives restarts)
```

The engine's methods are in `apps/cfa4-cli/src/serve_live.rs`; `live.studio.frame` answers like
`frame.render` (RGBA bytes, or the `shm` ring), so the Qt6 monitors can show it unchanged once the
Qt6 side asks for it (after the Qt6 GUI is finished, plan D7).

## Scenes (S1)

The scenes live in the project (`cfa4_project::studio`, schema v16; the source types added later need no new schema, an older build leaves an unknown type out with a warning) and are edited by the engine's
undoable `live.studio.scene.*` / `live.studio.source.*` commands (`crates/engine/src/studio.rs`).
After every request that changed the current scene, `cfa4-cli serve` renders its visible sources
with CFA4's own code (colour; picture files through CFA4's decoders; text through the title
renderer), writes the pictures as raw RGBA files into a private (0700) directory next to the frame
ring, and sends the host `{"cmd":"scene","scene":{…}}`. The host loads and checks the scene on its
stdin thread and shows it from the next frame (`{"event":"sceneShown","revision":…}`); a scene that
cannot be loaded is an `error` event and the shown scene stays. The supervisor keeps the last scene
and gives it to every restarted host.

```text
project (studio scenes) ── live.studio.source.set … ──► engine (undo, save)
cfa4-cli serve upkeep ── render pictures (raw RGBA, 0700 dir) ── {"cmd":"scene"} ──► cfa4-studio-host
                                                                      software: compose · libobs: cfa4_picture items
```

### Sound sources (S2b)

`audioInput` (microphone, line input) and `audioOutput` ("what the computer plays", the monitor of an
output device) sources have a `device` (a PulseAudio / PipeWire-Pulse source name from
`live.studio.device.list`; empty: the default device). They have no picture, so they are not
layers: the scene carries them apart (`HostScene::audio`, `cfa4_obs::sources::AudioRef`), and a
hidden source is off. The libobs backend captures them with the `linux-pulseaudio` module
(`pulse_input_capture`, `pulse_output_capture`) on output channels 1.., measures each with an
`obs_volmeter`, and keeps a source that a new scene still has running (no gap in its sound). The
software backend cannot capture and reports that as the source's state.

The host reports `{"event":"sourceStatus","id","state":"ok|waiting|lost|error","message"}` and, at
most every 50 ms per source, `{"event":"sourceLevel","id","peakDb","rmsDb"}` (dB, never below
-120); `live.studio.host.status` carries both as `sources` and `live.studio.source.status {id}`
returns one (`idle` when the host does not show the source). It looks for each device again every
5 s: a device that is gone is `lost` (the source stays in the project), and it is `ok` again when
the device returns. `{"cmd":"devices","request":N,"kind":"audioInput|audioOutput"}` makes the
host list the devices from the module's `device_id` property (`live.studio.device.list`, never
longer than 3 s on the engine's side). The mix, tracks and filters are S3; S2 only measures.

### Cameras (S2c)

A `camera` source (`{"type":"camera","device":"/dev/v4l/by-id/…","width":1920,"height":1080,"fps":30}`,
the mode optional: 0 is the camera's own) is a layer like the others, with the transform and crop of
its scene item; the host captures it itself, so the layer carries no picture file
(`PictureRef::Camera`, `cfa4_obs::sources::CameraSpec`) and shows a transparent placeholder until
frames come. Only V4L2 cameras (the `linux-v4l2` module, `v4l2_input`); PipeWire camera portals
are not used (D-S2-2). `live.studio.device.list {"kind":"camera"}` lists the capture nodes of
`/sys/class/video4linux` (metadata nodes left out) with the most stable id each has: its
`/dev/v4l/by-id` link (the camera's own serial, so a replug into another port keeps it), else
`by-path`, else `/dev/videoN` (D-S2-6). A `device` must be a `/dev/` path.

The libobs backend keeps the `v4l2_input` source of each camera in a pool across scenes (a V4L2
device can be opened by one source only, so a layer that moves must not open it again); a changed
device or mode updates the running source, a camera the new scene no longer shows stops once that
scene is on air. One device on two layers is not supported (the second cannot open it). Every 5 s
the host looks at the device node: gone is `lost` (the source stays in the project), back is `ok`
and its device is opened again; no device chosen is `waiting`. `ok` means the node is there, not
that frames flow (libobs does not report that): the physical test checks real cameras. The software
backend cannot capture and reports that as the source's state.

### Screens and windows (S2d)

A `screen` source (`{"type":"screen","target":"monitor|window|either","cursor":true}`) is shared
through the XDG desktop portal's ScreenCast: the system's own dialog (KDE draws it, not CFA4) asks
the person what to share, so there is no picker in the Qt6 GUI. The host captures it with the
`linux-pipewire` module (`pipewire-desktop-capture-source`, `pipewire-window-capture-source`,
`pipewire-screen-capture-source` for `either`) and the layer is a placeholder until the stream
comes (`PictureRef::Screen`, `cfa4_obs::sources::ScreenSpec`). X11 capture is not offered (D-S2-5).

State: `waiting` while the dialog is open, `ok` with the first frame, `lost` when the shared screen
or window goes away, `error` when nobody answers in 120 s, the person says no, or the machine has no
portal (the capture type is not registered: the reason says so). The host never blocks on the
dialog. A capture is kept across scenes (the person is asked once); a changed pointer setting
updates it, a changed target starts a new one.

The portal's **restore token** (skips the dialog next time) is not in the project (plan V.5, D-S2-3):
the host reports it as a `sourceToken` event, the engine keeps it in the user's keyring through
`secret-tool` (Secret Service; `apps/cfa4-cli/src/serve_keyring.rs`) per project file and source, and
sends it back with the scene. No keyring, no `secret-tool` or a locked keyring: nothing is kept and
the portal asks at every start, which is not an error. The token never reaches `live.studio.host.status`
or the logs (`ScreenSpec`'s `Debug` leaves it out; `Supervisor::take_tokens` hands it to the engine).

### Together, and picture/sound sync (S2e)

A camera, a screen and a sound source live in one scene; `a_camera_a_screen_and_a_sound_source_live_in_one_scene`
(`apps/cfa4-studio-host/tests/screen.rs`) shows on a machine without devices that each reports its own
state and keeps it across a scene change. `cfa4_obs::sync::flash_to_beep_ms` turns a picture-brightness
series and a sound-level series (one clock) into the offset in ms; the timestamped collection of those
series is part of the physical test. User-level description: `docs/live-studio.md`.

### Moving sources (S1b)

A media source (`{"type":"media","path":…,"loop":true}`) and the live graphics source
(`{"type":"liveGraphics"}`, the C10 program that TAKE puts on air) change every frame. Each gets
a frame ring of its own in the layer directory (`ring::create_sized`, straight RGBA frames,
`PixelFormat::Rgba8`) and goes to the host as `PictureRef::Feed`. `cfa4-cli serve` writes the
rings: a player thread per media source decodes the file with CFA4's decoders on its own clock
(looping, dropping late frames), and the serve loop draws the live program at the host's width
once per program frame (transparent while nothing is on air). The host takes the newest frame of
every feed before each program frame (`scene::Feeds`, `StudioBackend::update_layer`): the
software backend composites again, libobs gets the frame on the layer's `cfa4_picture` source.

The software compositor works in 8-bit fixed point with rows in parallel (rayon), so a full-HD
scene keeps up with 60 fps. Measured by the ignored perf test
`apps/cfa4-studio-host/tests/scene.rs::perf_a_title_over_a_playing_video_runs_at_60_fps`
(`cargo test --release -p cfa4-studio-host --test scene -- --ignored --nocapture`; 1920×1080,
60 fps, a title over a 60 fps video feed): program 60.0 fps, video shown 58.5 fps (release build,
4 cores, idle). On busy shared CI runners it measured 48.9 fps, so CI runs only the
`a_title_over_a_playing_video_keeps_moving` variant (the title on top, the video moving).

## Never crash

- libobs is C code: it runs only in `cfa4-studio-host`. A crash there (segfault, abort) ends that
  process; the supervisor records it (`crashes`, `lastExit`) and restarts it, the engine and the
  editor carry on. Tested: `apps/cfa4-studio-host/tests/supervisor.rs` kills the host with
  SIGKILL and makes it abort repeatedly.
- `unsafe` only in `libobs::sys` (ADR 0001 addendum, 2026-11-07), `// SAFETY:` on every block, the
  raw-video callback under `catch_unwind`, no raw pointers in the public API.
- Every parameter (video size, frame rate, ring headers written by another process) is checked;
  errors are `StudioError`, never panics.

## Building libobs

```sh
scripts/dev/build-ffmpeg.sh      # libobs 33 needs FFmpeg >= 8.0: CFA4's own
scripts/dev/build-libobs-33.0.1.sh     # → /opt/cfa4/libobs-33.0.1 (licence, source SHA-256, checksums in share/doc/libobs)
```

Ubuntu's own package is not used: 26.04 ships OBS 32.1.0 (`libobs0t64`, `libobs-dev`) without the
browser source; 24.04 ships 30.0.2. S0 builds libobs and libobs-opengl only (no frontend, no
scripting, no core plugins); later phases add the plugins they need.

## Tests

```sh
cargo test -p cfa4-obs -p cfa4-studio-host
# with the libobs build and a display (CI: Xvfb), libobs itself runs in the host:
Xvfb :99 & DISPLAY=:99 cargo test -p cfa4-obs -p cfa4-studio-host
```

The libobs tests skip (with a note) when the build or a display is missing; the software-backend
and supervisor tests always run.
