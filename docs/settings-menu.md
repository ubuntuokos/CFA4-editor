# Settings and Hardware menu (Qt 6)

> **Last updated:** 2026-11-27 · **Change:** minor (the groups and the Accelerators and Decoding & Encoding pages are in the Qt editor's Preferences dialog, `cfa4-qt`; the menu plan moved into the repo)

The Settings window of the Qt 6 editor, `cfa4-qt` (`python/cfa4_qt/panels/settings.py` and
`settings_hardware.py`, Edit ▸ Preferences ▸ <page>, Ctrl+,). Phases 1 and 2 were first built in
the experimental Qt shell (`cfa4-qt-shell`); its Settings window was removed in CFA4-SETTINGS-HW-003 D,
so the editor is the only one ([plans/CFA4-SETTINGS-HW-002.md](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-002.md)). It merges the CFA3 Control Center layout, the FA3 SystemSettingsPage draft and the
current CFA4 preferences. New settings UI is Qt 6 / PySide6 only
([ADR F8](adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md)); the egui window is not extended.

Full menu plan (all groups, Kdenlive / OpenShot mapping, codec settings, AI, publishing and
providers, open questions): [plans/CFA4-SETTINGS-MENU-001.md](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-MENU-001.md).
Next step (approved 2026-11-27): [plans/CFA4-SETTINGS-HW-002.md](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-002.md).

## How it works

- The pages are the engine's settings schema (`cfa4_engine::settings`). Each category now names
  the **group** it is listed under (`Category::group`, `settings::groups()`), and `prefs.schema`
  returns `{"groups": [...], "categories": [...]}`.
- The window talks to the engine only through short local `cfa4-cli` processes on a QThreadPool
  worker, never on the GUI thread:
  - `cfa4-cli settings schema|get|set|reset [arg]` reads and writes `<data dir>/preferences.json`
    through the same validated `prefs.*` commands as the desktop app (`--data-dir`, else
    `CFA4_DATA_DIR` / `XDG_DATA_HOME/cfa4`).
  - `cfa4-cli hardware` prints the accelerator inventory (`cfa4-route` sysfs probe), the backend
    chain per family from the routing table and the vendor coverage.
  - `cfa4-cli codecs` prints what this machine decodes and encodes: CFA4's own codecs
    ([codec-parity.md](codec-parity.md)), the hardware decoder `cfa4_platform::register` found
    (NVDEC or VA-API, for H.264 and HEVC), the export format that encodes each codec (own
    software encoder, or a registered hardware one where CFA4 has none) and the GStreamer backend's state.
  - `cfa4-cli media-backends` prints the media backends in the order they are tried (the CFA4
    engine, then FFmpeg and GStreamer, [ADR 0005](adr/ADR-0005-media-backends.md)), each with
    whether it is compiled in, available and switched on, its version, licence and problem, and
    the patent-restricted codecs of the Ubuntu model ([licensing.md](licensing.md) §7).
    Each entry also carries what the Adapter Registry says (`adapterId`, `adapterState`,
    `adapterReason`, `licenseStatus`, CFA4-ADAPTER-REGISTRY-001 §5.1); a fallback takes a file only
    while its adapter is `Enabled`.
- OK saves only the changed keys; Reset Page… resets one category after a confirmation and keeps
  unsaved edits of the other pages. Settings the engine stores but does not act on yet are shown
  greyed out with "no effect yet".

## In the editor (`cfa4-qt`, CFA4-SETTINGS-HW-002)

- The category list is grouped under the schema's groups (headings `settings.group.<id>`); an
  engine without groups keeps the flat list.
- Hardware & Devices ▸ **Accelerators (GPU / NPU)** and Media & Playback ▸ **Decoding & Encoding**
  are Qt-only pages. Their data comes over the editor's engine channel (`cfa4-cli serve`):
  `hardware.inventory` and `codecs.capabilities` give the same JSON as `cfa4-cli hardware` and
  `cfa4-cli codecs` ([qt-gui.md](qt-gui.md)), probed once per session and again on Detect Again.
- Decoding & Encoding shows `playback.hardwareDecoding` and `playback.draftDecode`; they stay on
  the Playback page too, and Reset… is off on both Qt-only pages.
- Edit ▸ Preferences ▸ Accelerators (GPU / NPU)… and Decoding & Encoding… open them.
- Tests: `python/tests/test_qt_settings_hardware.py` (stub engine; the built engine when there is
  one), `cargo test -p cfa4-cli --bin cfa4-cli serve::`.

## Groups (phase 1)

| Group | Pages |
|---|---|
| General | General (with **Interface**: Full or Simple), Auto Save, Plugins |
| Appearance | Appearance, Labels |
| Editing | Color, Graphics, **Project Defaults** (the preset, sample rate, master channels, track counts and preview codec a new sequence starts with), Timeline, Trim |
| Media & Playback | Audio, Media, **Proxy and Preview** (the proxy defaults of new projects: preset, minimum clip width, folder, camera proxies), **Transcoding** (preset, offer for backend-only files, replace in project), **Decoding & Encoding** (Qt only), **Media Backends** (switches + live status and restricted codecs), Media Cache, Playback |
| Hardware & Devices | **Accelerators (GPU / NPU)** (read-only, Qt only), Audio Hardware, Memory |
| Local AI | Media Analysis & Transcription, **Inference Runtime** (Qt only: a prominent expert-only warning that cannot be dismissed, the runtime shown as off; its enable switch stays disabled until the engine (`aiRuntime.status`) reports the runtime installed and the user ticks the expert-use confirmation, then it starts and stops the runtime through `aiRuntime.start`/`aiRuntime.stop`, never HTTP; the Experimental and unavailable capabilities, the isolation notice; models stay in the Model Manager; six views of the running service — Devices, Runtimes, Models, Cache, Statistics, Diagnostics — with a vendor filter, green only for an approved combination) |
| System | **Locations** (where Projects, Import, Export and Capture start; the temporary-files folder), **External Programs** (the image, audio, animation editors and Blender that Edit Original opens; empty = the system's default program), **Logs and Diagnostics** (the engine's log level: warnings, information or debugging; the engine writes `<data dir>/Logs/engine-<day>.log`, 14 days kept, 10 MiB a day at most; `RUST_LOG` with a level overrides the setting; Qt: Open Log Folder and Create Diagnostics Bundle, a local `.zip`, also the control method `diagnostics.bundle`), **Versions** (Qt only, read-only: editor, engine, Qt, PySide6, Python, FFmpeg, GStreamer, restricted codecs; Copy for a bug report) |

Removed from the schema in phase 1 (keys still load from old files): `media.hardwareDecoding`
(an unwired duplicate of `playback.hardwareDecoding`) and `media.proresHardwareEncoding`
(a removed macOS-only option).

## Interface: Full or Simple (CFA4-SETTINGS-PAGES-001 P6)

`general.interfaceMode` (Settings ▸ General ▸ Interface). **Simple** switches the Qt GUI to the built-in
"Simple" workspace: the Project panel, the Source and Program monitors and the Timeline (Export stays the
header's button). The other panels are hidden, not removed: they open from the Window menu. Menus, commands and
automation ids are the same in both modes. Going to Simple saves the layout you leave and remembers its workspace;
going back to Full restores that workspace.

## Menu access

| Menu item | Opens |
|---|---|
| Edit ▸ Settings… (Ctrl+,) | the Settings window at its first page |
| Edit ▸ Media Backends… | the Settings window at Media & Playback ▸ Media Backends |
| Help ▸ Restricted Codecs… | the same page: which patent-restricted codecs are installed and the command that adds them (copied, never run) |

## Decoding & Encoding (phase 2)

The page holds the decoding settings that work today, moved here from Playback in the Qt window
(same keys, `playback.hardwareDecoding`, `playback.nvdecCudaArray` (NVDEC output into CUDA arrays,
CFA4-NVDEC-CUARRAY-001; off by default), `playback.gpuInterop` (keep decoded pictures on the GPU:
NVDEC hands the GPU compositor its pictures in GPU memory where both run on the same NVIDIA card,
CFA4-GPU-INTEROP-001; off by default) and `playback.draftDecode`), and a read-only "On this
machine" table with the hardware decoder, the GStreamer backend and one row per codec. When no
hardware decoder is found the page says which vendor driver to install; CFA4 never installs
drivers itself. Reset Page is off on the Qt-only pages: their keys belong to engine categories
(Playback) and reset with them.

Planned for this page once the engine acts on them: decode / encode / proxy threads, a backend
per codec where several exist (own software, VA-API, NVDEC, GStreamer), decoder and encoder GPU,
maximum hardware resolution, and the default GPU rendering of exports.

## Overview and the device page (CFA4-SETTINGS-HW-003 R4)

*Hardware & Devices ▸ Overview* is the group's first page: one row per hardware page (Accelerators,
Decoding & Encoding, System Settings (root), Memory, Audio Hardware, Control Surfaces) with a summary,
warnings and **Open…**. It reads only what the dialog already asks for (`hardware.inventory`,
`codecs.capabilities`, `system.components`, `surface.devices`, Qt's audio devices, `memory.frameCacheMb`).
The common device page (`python/cfa4_qt/panels/device_page.py`) lists the devices on the left and
shows tabs on the right (Details, Capabilities, Drivers, Diagnostics); Accelerators is the first
page built on it and keeps its two tables on the Capabilities tab.

## Displays and Storage Devices (CFA4-SETTINGS-HW-004)

Two read-only device pages after Accelerators. **Displays** lists `QGuiApplication.screens()`
(Wayland and X11; it follows screens being plugged in and out): Details (name, manufacturer, model,
serial number, resolution in device pixels, refresh rate, physical size, pixel density, scaling,
position), Capabilities (full-screen playback from 1280 × 720, how many display pixels one monitor
pixel takes, whether Color management is on; HDR is "not known" because Qt does not report it),
Settings (a link to the Color page) and Diagnostics (a timestamped log). **Storage Devices** lists
`QStorageInfo.mountedVolumes()` without pseudo file systems (`proc`, `tmpfs`, `overlay`, `squashfs`,
portal and snap mounts…): Details, Capabilities (which CFA4 locations are on the disk: media cache,
its database, auto-save, the open project's folder, from `mediaCache.info`, `file.autoSaveStatus`,
`project.inspect` and `mediaCache.databaseLocation`; a warning below 10 GB or 5 % free, whichever
is more, and when a CFA4 location is read-only), Settings (a link to Media Cache) and Diagnostics.
The Overview gets a row for each. Their Settings tabs carry two preferences that act in the Qt
editor: `displays.fullscreenPlayback` (`auto` or a display's system name; the editor's Full screen
goes to that display, and one that is not connected counts as Auto) and `storage.lowSpaceGb` (the
warning threshold in GB, 0 = the automatic 10 GB / 5 %). Since CFA4-SETTINGS-HW-009 both pages are
`prefs.schema` categories in the Hardware group (`displays`, `storage`): the schema lists their
fields (agents and MCP see them), Reset… puts their defaults back, and the Storage Devices tab draws
the schema's field (0 reads as Auto). The display list of the Displays tab stays Qt's screens.

## Cameras & Card Readers (CFA4-SETTINGS-HW-005 R1)

A read-only device page after Storage Devices. Cameras and capture cards come from
`QMediaDevices.videoInputs()` (V4L2, PipeWire; Details, Capabilities with the formats per
resolution, a note that recording belongs to Live Studio). Camera cards are mounted volumes under
`/media/<user>` or `/run/media/<user>` with a known camera folder (`DCIM`, `PRIVATE/AVCHD`,
`PRIVATE/M4ROOT` = Sony XAVC, `XDROOT`, `CONTENTS` = P2, `CLIP`, `BRAW`): folder names only, a
file count three levels deep, and **Open in Media Browser** on the card's root. The removable
places are watched with `QFileSystemWatcher`; CFA4 opens no camera and imports nothing by itself.

**USB cameras and phones** (CFA4-SETTINGS-HW-006): the engine's `devices.usbCameras` lists the PTP
cameras and MTP phones in `/sys/bus/usb/devices` (`cfa4_route::usb`; asked on opening and on Detect
Again, never polled) as a third kind on the same page: Details (manufacturer, product, USB ids,
serial number, `/dev/bus/usb/BBB/DDD`), Capabilities (protocol, available as files, user access),
Settings (**Open in Media Browser** on the gvfs folder `/run/user/<uid>/gvfs/gphoto2:host=…` or
`mtp:host=…`, matched by bus and device number or by name and only when unique; without one a note
says that opening the file manager mounts it) and Diagnostics. Without
access to the device node the page names the udev rule's package (libgphoto2 for PTP, libmtp for
MTP), and the Overview's camera row, which counts these devices too, warns. CFA4 mounts nothing and
has no PTP/MTP code of its own.

**When a camera card is inserted** (R5, `cameras.onCardInserted`, the card's Settings tab): Nothing,
Notify (the default: the editor's status bar says so with an **Open** button, `status.cardOpen`) or
Open the Media Browser (on the card's root). The editor's `CardWatcher` watches the same removable
places (or their parent until the first mount creates them), reads them again 1.5 s after a change
and announces each new card once; the cards present at start are not announced. Like `displays` and
`storage`, `cameras` is a `prefs.schema` category since CFA4-SETTINGS-HW-009: the card's Settings tab
draws the schema's choice, an unknown value is refused by `prefs.set`, and Reset… sets Notify.

## Drawing Tablets, MIDI & Control Devices (CFA4-SETTINGS-HW-005 R2, R3)

**Drawing Tablets** lists Qt's `QInputDevice.devices()` that are pens, erasers, airbrushes or pucks
or report pressure: Details (name, type, buttons, system id, seat), Capabilities (pressure, tilt,
rotation, tangential pressure, hover) and a Settings note: the pressure curve and the buttons are
system settings, and no CFA4 feature uses a pen yet. **MIDI & Control Devices** detects nothing
new: it shows `surface.devices` (MIDI controllers, jog/shuttle HID) and the MIDI Timecode ports of
`timecodeSync.devices` on one page, each marked by type and whether CFA4 uses it (Capabilities:
profile and number of assignments, or whether the port receives or sends MTC); Diagnostics shows the
discovery problems and the profile warnings; the Settings tab links to Control Surfaces or Timecode
Sync, which stay as they are. The Overview gets a Drawing Tablets row, and its Control Surfaces row
becomes MIDI & Control Devices and opens that page.

## Audio Hardware (CFA4-SETTINGS-HW-008 M)

The Hardware & Devices page *Audio Hardware* is a device page. The list holds Qt's
`QMediaDevices` outputs and inputs (it follows a USB sound card being plugged in and out), each marked
"system default" and "used by CFA4"; a device named in the settings but not connected stays as an
"offline" row, and the system default plays or records until it is back. The header shows the last
detection, **Detect Again**, **Test** and a read-only **Sound server** line (PipeWire, the PulseAudio
fallback with its reason, or none, from `audio_backend.probe`). Tabs: Details (description, id,
direction, channels and sample rate min–max, sample formats, preferred format, channel configuration),
Capabilities (48 kHz stereo float playback, 96 kHz, more than two output channels, recording),
Settings (the CFA4 fields) and Diagnostics (a timestamped log with this session's "Audio output …"
messages of the monitors). **Test** (also the command `settings.audioHardware.test`) plays a 1 kHz
tone at −18 dBFS for 1 s on the left, then 1 s on the right output of the mapping on an output, and
measures 3 s of peak and RMS level on an input; it changes nothing on the system and is off while the
editor plays.

The Settings tab leaves out the fields that have no effect in the Qt editor (`deviceClass`,
`bufferSize`, `sampleRate`, `forceDocumentRate`; they stay in the schema for the egui window) and says
instead that playback runs at the sample rate of the media and the buffer follows the sound server.
`defaultInput` is what Voice-Over records from when its own source is the default (a device that is
not connected falls back to the system default and says so). `mapLeft` / `mapRight` take effect on an
output with more than two channels: the monitors open it with all its channels and put the left and
right on the mapped ones (the others are silent); a two-channel device keeps the stereo path, and a
channel past the device's count falls back to 1–2. The Overview's Audio Hardware row counts the
outputs and inputs and warns about a configured device that is not connected.

## Memory (CFA4-SETTINGS-HW-008 N)

*Hardware & Devices ▸ Memory* is a device page with one device, the system memory. The engine's
`hardware.memory` (`cfa4_route::memory`; asked when the page or the Overview opens and on Detect
Again, never polled) reads `/proc/meminfo` (total, available, swap), the zram devices
(`/sys/block/zram*`: size, stored data and compression ratio) and the smallest `memory.max` of
CFA4's own cgroup v2 and its parents; a missing or damaged value is "not known". Tabs: Details
(those values and the decoded frames CFA4 holds against the frame cache budget), Settings
(`memory.frameCacheMb`; `memory.ramReservedGb` acts nowhere and is left out, D7) and Diagnostics (the
engine's notes). When the frame cache budget is more than half of the available memory or larger
than the cgroup limit, the page and the Overview's Memory row (total and available memory, the
budget) say so; nothing is changed automatically. An engine without `hardware.memory` shows "Could
not be read" and the Overview keeps its old summary. VRAM is on the Accelerators page.

## System Settings (root) (CFA4-SETTINGS-HW-003)

The last page of *Hardware & Devices* in the editor. It lists the components of
`cfa4-system-helper` ([ADR-0018](adr/ADR-0018-system-components.md)): **GPU access** (membership of
the group that opens `/dev/dri/renderD*` / `/dev/accel/accel*`), **VA-API drivers** (Intel:
`intel-media-va-driver`, AMD: `mesa-va-drivers`; not needed on NVIDIA) and **NPU driver** (kernel
module and firmware; check only). Per component: state, findings, **Check**, **Plan…** (the exact
commands and their undo), **Apply…** (runs only the plan on screen, by its SHA-256, through
`pkexec`; the password is asked every time), **Undo…** (takes back only what the helper did). The
**Log** tab lists the helper's state file entries. Engine methods (`cfa4-cli serve`):
`system.components`, `system.plan`, `system.apply` / `system.disable` / `system.uninstall` (answer
`{started, job}` at once; the result arrives as the `systemHelperDone` event). A build without
pkexec, the installed helper or its polkit action checks but does not apply, and says so.
Accelerators and Decoding & Encoding link here when a group or a driver is missing.

**GPU Unlock (information)** (CFA4-SETTINGS-HW-007): a read-only section under the components,
from `hardware.inventory`'s `gpuUnlock` (`cfa4_route::gpu_unlock`, a pinned upstream snapshot):
each NVIDIA GPU's status by its exact PCI id (upstream measurement, reported, experimental with the
upstream's opt-in switch, untested, not supported), source project, commit and licence, the laptop
warning, the snapshot date, the Blackwell vGPU watch list and links to the upstream installation
guides. There is no button: CFA4 does not install it (a boot-changing, NVIDIA-only, GPL-2.0-only
kernel module). The Accelerators Details tab shows the same status on every NVIDIA GPU with a link
here. An older engine without `gpuUnlock` shows neither. The table is regenerated by hand with
`python/cfa4_devtools/gpu_unlock_snapshot.py` when an upstream releases a new version.

## Later phases

Devices
Local AI models, Publishing & providers, and the
System (root) section with confirmation-gated helpers (GPU Unlock as an optional, separately
installed component). Secret storage (tokens, passwords) is designed in a separate security
project; no token value is ever written to settings files, logs or projects.

## Automation ids

`settings.window`, `settings.categories`, `settings.page`, `settings.category.<page>`,
`settings.<key>` (and `settings.<unitKey>` for a duration's unit), `settings.ok`,
`settings.cancel`, `settings.reset`, `settings.accelerators.devices`,
`settings.accelerators.plans`, `settings.accelerators.refresh`, `settings.codecs.table`,
`settings.codecs.hardwareDecoder`, `settings.codecs.gstreamer`, `settings.codecs.refresh`,
`settings.system.components`, `settings.system.install`, `settings.system.refresh`,
`settings.system.tabs`, `settings.system.<id>`, `settings.system.<id>.state|details|check|plan|apply|undo|planText|message`,
`settings.system.log`, `settings.accelerators.systemLink`, `settings.codecs.systemLink`,
`settings.overview`, `settings.overview.<page>`, `settings.overview.<page>.summary|warning|open`,
`settings.accelerators.page`, `settings.accelerators.page.list|tabs`, `settings.accelerators.page.tab.<key>`,
`settings.accelerators.details|driver|notes|driversLink|gpuUnlockLink`, `settings.accelerators.gpuUnlock.<node>`,
`settings.system.gpuUnlock`, `settings.system.gpuUnlock.notice|none|snapshot|watchlist|links|card<n>`,
`settings.displays.page`, `settings.displays.page.list|tabs|empty`, `settings.displays.page.tab.<key>`,
`settings.displays.refresh|details|capabilities|log|colorLink`,
`settings.storage.page`, `settings.storage.page.list|tabs|empty`, `settings.storage.page.tab.<key>`,
`settings.storage.refresh|details|places|warning|threshold|log|cacheLink`,
`settings.displays.fullscreenPlayback`, `settings.storage.lowSpaceGb`,
`settings.cameras.page`, `settings.cameras.page.list|tabs|empty`, `settings.cameras.page.tab.<key>`,
`settings.cameras.status|refresh|details|formats|clips|openMediaBrowser|log|onCardInserted`,
`settings.cameras.usb.details|capabilities|access|gvfsNote`, `status.cardOpen`,
`settings.tablets.page`, `settings.tablets.page.list|tabs|empty`, `settings.tablets.page.tab.<key>`,
`settings.tablets.status|refresh|details|capabilities|log`,
`settings.midi.page`, `settings.midi.page.list|tabs|empty`, `settings.midi.page.tab.<key>`,
`settings.midi.status|refresh|details|capabilities|log`, `settings.midi.open.controlSurfaces|timecodeSync`,
`settings.audio.devices`, `settings.audio.devices.list|tabs|empty`, `settings.audio.devices.tab.<key>`,
`settings.audio.refresh|test|backend|detected|details|capabilities|result|log`,
`settings.memory.devices`, `settings.memory.devices.list|tabs`, `settings.memory.devices.tab.<key>`,
`settings.memory.refresh|detected|warning|details|log`.

## Tests

`python/tests/test_qt_settings_hardware.py`, `test_qt_settings_system.py` and
`test_qt_settings_overview.py` (stub engine, `QT_QPA_PLATFORM=offscreen`). Rust: `cargo test -p cfa4-engine settings`, `cargo test -p cfa4-cli`.
