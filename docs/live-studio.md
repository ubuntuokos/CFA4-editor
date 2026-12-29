# Live studio: capture sources (S2)

How a person or an agent puts a camera, a screen or window, and sound into a live studio scene
(CFA4-LIVE-STUDIO-001, phase S2). The engine commands are the interface (`cfa4-cli serve`, the
control channel, MCP); the Qt6 Live Studio workspace (Graphics and Titles > Live Studio…) adds the same four
source types, picks the device from the host's list and shows each source's state (and a sound source's level) as
`live.studio.source.status` reports it, polled once a second while the window is open. Developer detail of the host is in
[`crates/obs/README.md`](../crates/obs/README.md). Plan: [`plans/CFA4-LIVE-STUDIO-001.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LIVE-STUDIO-001.md).

## Sources

| Type | Add with | What you set | Where it comes from |
|---|---|---|---|
| `camera` | `live.studio.source.add {"type":"camera"}` | `device` (an id from `live.studio.device.list {"kind":"camera"}`), `width`, `height`, `fps` (0: the camera's own) | V4L2 |
| `screen` | `{"type":"screen"}` | `target` (`monitor`, `window`, `either`), `cursor` | the desktop portal's own dialog |
| `audioInput` | `{"type":"audioInput"}` | `device` (`audioInput` list; empty: the default) | PulseAudio / PipeWire-Pulse |
| `audioOutput` | `{"type":"audioOutput"}` | `device` (`audioOutput` list; empty: the default output) | the monitor of an output device |

`live.studio.source.set` changes a source, `live.studio.source.status {"id"}` says how it is doing.
Cameras and screens are layers (position, scale, crop like any layer); sound sources have no
picture. The host has to be running (`live.studio.host.start`, backend `auto` or `libobs`): the
software backend cannot capture and says so as each source's state.

## States

| State | Meaning |
|---|---|
| `ok` | running (a camera: the device node is there; a screen: its first frame arrived) |
| `waiting` | no camera chosen, or the portal's dialog is open and nobody answered yet |
| `lost` | the device is gone (unplugged, no sound server), or the shared screen/window ended. The source stays in the project, and comes back by itself when the device does (looked at every 5 s) |
| `error` | it cannot run: the capture module is missing, no desktop portal, the person said no, or nobody answered the dialog in 120 s. The message says why; change the source to ask again |

A lost source never takes the scene down: its layer is transparent, the others run.

## Screens and windows

The system's own dialog (KDE draws it) asks what to share, so CFA4 has no picker. The permission
the portal gives (a restore token) is kept in the user's keyring (Secret Service, through
`secret-tool`; package `libsecret-tools`), not in the project, so the next start does not ask again.
Without a keyring the portal asks at every start. This is not an error. X11 capture is not offered:
the portal works under X11 too.

## Cameras

Device ids are stable names (`/dev/v4l/by-id/…`, else `by-path`, else `/dev/videoN`), so a camera
keeps its identity across reboots and ports. A camera can be opened by one layer only. If the list
is empty or a camera cannot be opened for lack of permission, the user may not be in the `video`
group.

## Measuring picture and sound sync

`cfa4_obs::sync::flash_to_beep_ms` gives the offset between the first flash of a picture series and
the first beep of a level series from one clock (positive: the sound lags). The physical test
plays a flash-and-beep clip and feeds it the screen source's brightness and the output-monitor
source's level; S3's sync offset starts from that number
([`development/deferred-physical-tests.md`](development/deferred-physical-tests.md)).
