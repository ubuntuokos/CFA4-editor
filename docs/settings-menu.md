# Settings and Hardware menu (Qt 6)

> **Last updated:** 2026-11-29 · **Change:** minor (PTP/MTP cameras and phones on the Cameras page, CFA4-SETTINGS-HW-006)

The Settings window of the Qt 6 editor, `cfa4-qt` (`python/cfa4_qt/panels/settings.py` and
`settings_hardware.py`, Edit ▸ Preferences ▸ <page>, Ctrl+,). Phases 1 and 2 were first built in
the experimental Qt shell (`cfa4-qt-shell`); that copy was removed (CFA4-SETTINGS-HW-003 R5), so the
editor is the only Settings window ([plans/CFA4-SETTINGS-HW-002.md](plans/CFA4-SETTINGS-HW-002.md)). It merges the CFA3 Control Center layout, the FA3 SystemSettingsPage draft and the
current CFA4 preferences. New settings UI is Qt 6 / PySide6 only
([ADR F8](adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md)); the egui window is not extended.

Full menu plan (all groups, Kdenlive / OpenShot mapping, codec settings, AI, publishing and
providers, open questions): [plans/CFA4-SETTINGS-MENU-001.md](plans/CFA4-SETTINGS-MENU-001.md).
Next step (approved 2026-11-27): [plans/CFA4-SETTINGS-HW-002.md](plans/CFA4-SETTINGS-HW-002.md).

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
- Edit ▸ Preferences ▸ Hardware Overview…, Accelerators (GPU / NPU)…, Decoding & Encoding… and System Settings (root)… open them.
- Tests: `python/tests/test_qt_settings_hardware.py` (stub engine; the built engine when there is
  one), `cargo test -p cfa4-cli --bin cfa4-cli serve::`.

## Overview and the device page (`cfa4-qt`, CFA4-SETTINGS-HW-003 R4)

- Hardware & Devices ▸ **Overview** is the group's first page (`settings_overview.py`): one
  read-only row each for the accelerators, decoding, the system components, the control surfaces,
  the audio devices and the memory, with warnings (for example "a group membership is missing")
  and an Open… button to the row's own page. It asks nothing new of the engine: it reads
  `hardware.inventory`, `codecs.capabilities`, `system.components`, `surface.devices`, Qt's audio
  devices and the window's picture memory. Rows of pages the schema lacks are left out.
- **The device page** (`device_page.py`): a device list with each device's status on the left, tabs
  on the right (Details, Capabilities, Settings, Drivers, Diagnostics; a page shows the ones it fills). Accelerators is built on it: the
  status and the Diagnostics tab come from the system helper's GPU-access check, the Capabilities
  tab keeps the device and per-job tables. Later device pages (displays, storage, cameras, tablets)
  reuse it under their own plans.
- Object names: `settings.overview.<page>`, `.summary`, `.open`; `settings.accelerators.page.list`,
  `.tabs`, `.tab.<details|capabilities|drivers|diagnostics>`.

## Displays and Storage Devices (`cfa4-qt`, CFA4-SETTINGS-HW-004)

- Hardware & Devices ▸ **Displays** and **Storage Devices** (`settings_devices.py`), both on the
  device page and read-only. The lists come from Qt (`QGuiApplication.screens()`,
  `QStorageInfo.mountedVolumes()` without kernel and memory file systems); a display plugged in or
  out redraws the page. Displays: name, vendor, model, resolution, refresh rate, size, density,
  scaling; Capabilities says how many device pixels one Program Monitor pixel covers and whether
  Display Color Management is on. Storage: mount point, file system, size, free space, and which
  CFA4 locations are on the disk (media cache from `mediaCache.info`, auto-saves and the recovery
  copy from `file.autoSaveStatus`); a disk holding one warns below 10 GB or 5 % free, whichever is
  larger, or when it is read-only. Their Settings tabs link to Color and Media Cache, where those
  settings stay (plan decision D4). The Overview gets a row for each.
- Their own settings (HW-004 R4) are the engine categories `displays` and `storage` (group
  `hardware`, `crates/engine/src/settings.rs`), drawn on the Settings tab above the links:
  `displays.fullscreenPlayback` (Full-screen playback display: `auto` or a connector name such as
  `DP-1`; the editor's Full screen goes to that display, a display that is not connected counts as
  Auto; the choice lists the connected displays and keeps a saved one that is unplugged) and
  `storage.lowSpaceGb` (the low-space warning threshold in GB, 0 = automatic). Reset and OK work
  as on every engine page; `prefs.get` / `prefs.set` reach both keys.
- Object names: `settings.displays.page` and `settings.storage.page` (with `.list`, `.tabs`,
  `.tab.<details|capabilities|settings|diagnostics>`), `settings.displays.open.color`,
  `settings.storage.open.mediaCache`, `settings.displays.fullscreenPlayback`,
  `settings.storage.lowSpaceGb`.

## Cameras & Card Readers (`cfa4-qt`, CFA4-SETTINGS-HW-005 R1)

- Hardware & Devices ▸ **Cameras & Card Readers** (`settings_cameras.py`), on the device page and
  read-only. Cameras and capture cards come from Qt (`QMediaDevices.videoInputs()`, redrawn on
  `videoInputsChanged`); Capabilities lists each resolution with its frame rates and pixel formats.
  Camera cards are the mounted volumes under `/media/<user>` or `/run/media/<user>` that hold a known
  camera folder (`PRIVATE/M4ROOT` Sony XAVC, `PRIVATE/AVCHD`, `XDROOT`, `CONTENTS` P2, `BRAW`, `CLIP`,
  `DCIM`); only folder names are checked, the Capabilities tab counts the clip and photo files (three
  levels deep, at most 20 000). A card's Settings tab opens it in the Media Browser; CFA4 never
  imports on its own and opens no camera here (recording belongs to the Live Studio plan). The
  removable places are watched with `QFileSystemWatcher`, without polling. The Overview gets a row.
- **PTP/MTP cameras and phones on USB** (CFA4-SETTINGS-HW-006) are the page's third kind: the
  engine's `devices.usbCameras` (sysfs, `cfa4_route::usb_camera`), asked when the page or the
  Overview opens and on Detect Again (`settings.cameras.refresh`), never on a timer. Details:
  maker, product, ids, serial, port, bus and device, device node; Capabilities: protocol, whether
  gvfs mounted it as files (`settings.cameras.gvfs`; the `gphoto2:host=` / `mtp:host=` folder under
  `/run/user/<uid>/gvfs` whose host names its `usb:BBB,DDD` or `<maker>_<product>_<serial>`, only
  when exactly one fits), and access for this user (`settings.cameras.access`). Without access the
  page names the missing udev rule and its packages, libgphoto2 and libmtp
  (`settings.cameras.accessHelp`); the Overview's camera row counts these devices and warns. The
  Settings tab opens the gvfs folder in the Media Browser, or says the system did not mount it
  (KDE, no gvfs). CFA4 mounts nothing and has no libgphoto2 or libmtp. Engine notes are on the
  Diagnostics tab (`settings.cameras.note`).
- **When a camera card is inserted** (`cameras.onCardInserted`, the engine's `cameras` category,
  R5): Do nothing, Show a message (default) or Open it in the Media Browser; on the page's Settings
  tab, whatever is selected. The editor watches the removable places for the whole session
  (`CardInserted`: `QFileSystemWatcher` on `/media/<user>` and `/run/media/<user>`, or on their
  parent until the first card makes them, and a second look 1.5 s later because the mount point
  appears before the volume is mounted). Each new card is acted on once; the cards present at start
  are not new. Show a message puts the text in the status bar for 15 s with an Open button
  (`status.cardOpen`); CFA4 never imports on its own. An unknown value in the preferences file
  falls back to Show a message.
- Object names: `settings.cameras.page` (with `.list`, `.tabs`, `.tab.<key>`),
  `settings.cameras.status`, `settings.cameras.clips`, `settings.cameras.openMediaBrowser`,
  `settings.cameras.onCardInserted`, `status.cardOpen`.

## Drawing Tablets, MIDI & Control Devices (`cfa4-qt`, CFA4-SETTINGS-HW-005 R2–R4)

- Hardware & Devices ▸ **Drawing Tablets** (`settings_tablets.py`), on the device page and
  read-only: the pens, airbrushes and pucks of `QInputDevice.devices()`, plus any pointing device
  that reports pressure. Details: type, buttons, system ID, seat and the display it maps to;
  Capabilities: pressure, tilt, rotation, tangential pressure, hover (yes or no). Qt has no signal
  for a new input device, so the list is read whenever the page or the Overview is drawn; on Wayland
  a tablet may appear only after the pen first touched it. No setting of its own (D4): the pressure
  curve and the pen buttons are system settings, and no CFA4 feature uses a pen yet. The Overview
  gets a row.
- Hardware & Devices ▸ **MIDI & Control Devices** (`settings_midi.py`), on the device page and
  read-only: the controllers and jog/shuttle devices of `surface.devices` and the MIDI timecode ports
  of `timecodeSync.devices`, each marked with its type and whether CFA4 uses it with the draft
  settings. Capabilities shows a controller's profile and number of assignments, or whether a port
  receives or sends MIDI timecode; Diagnostics carries the search problems and the profile warnings
  (`surface.profile.warnings`). The Settings tab links to Control Surfaces or Timecode Sync, which
  keep their settings and stay as they are (D5). The Overview's control surfaces row is renamed to
  MIDI & Control Devices and opens this page (R4).
- Object names: `settings.tablets.page` (with `.list`, `.tabs`, `.tab.<key>`),
  `settings.tablets.status`, `settings.tablets.cap.<key>`; `settings.midi.page` (with `.list`,
  `.tabs`, `.tab.<key>`), `settings.midi.status`, `settings.midi.profile`, `settings.midi.assignments`,
  `settings.midi.mtc`, `settings.midi.warnings`, `settings.midi.open.controlSurfaces`,
  `settings.midi.open.timecodeSync`.

## System Settings (root) (`cfa4-qt`, CFA4-SETTINGS-HW-003)

- Hardware & Devices ▸ **System Settings (root)** is the group's last, Qt-only page
  (`python/cfa4_qt/panels/settings_system.py`). It shows the components of `cfa4-system-helper`
  ([ADR 0017](adr/ADR-0017-rendszerszintu-komponensek.md), [README](../apps/cfa4-system-helper/README.md)):
  GPU access (`render` / `video` group), VA-API drivers and the NPU check, each with its status
  (*Not needed*, *OK*, *Missing*, *Waiting for log out*, *Not checked*) and the facts behind it.
- One way for every change: **Check** (no root) → **Plan…** (no root; the exact changes and how they
  are undone) → **Apply…** (only the plan the user looked at; a confirmation, then the system's
  password dialog through `pkexec`) → the page checks again. **Undo…** undoes only what the helper
  did. The Log tab lists what happened in this window.
- Engine side: `system.components`, `system.plan`, `system.apply`, `system.disable`,
  `system.uninstall` ([qt-gui.md](qt-gui.md)); the changes answer later, from a worker, so the
  editor keeps working under the password dialog.
- Without the helper (tarball, AppImage, Flatpak, or no `pkexec`) the page says so and only shows
  what is missing. Accelerators and Decoding & Encoding link here when GPU access or a driver is
  missing (`settings.system.open`).
- Tests: `python/tests/test_qt_settings_hardware.py`, `cargo test -p cfa4-system-helper`,
  `cargo test -p cfa4-cli --bin cfa4-cli serve_system::`.

## GPU Unlock information (`cfa4-qt`, CFA4-SETTINGS-HW-007)

- [GPU Unlock](plans/CFA4-SETTINGS-HW-007.md) is an optional, NVIDIA-only, GPL-2.0-only kernel module
  that lifts the half-rate cap on the FP16/BF16/TF32 tensor math of GeForce cards. **CFA4 does not
  install it** and ships no upstream code ([ADR 0017](adr/ADR-0017-rendszerszintu-komponensek.md) items
  6–7); the pages only say what a pinned upstream snapshot states about each NVIDIA GPU.
- Data: `cfa4_route::gpu_unlock` (88 PCI ids of Zagitta/gpu-unlock and JustAResearcher/gpu-unlock-ada at
  fixed commits, the Blackwell vGPU watch list). Statuses: *Upstream measurement*, *Reported*,
  *Experimental* (the upstream switch, and whether the exact PCI address is needed), *Untested*,
  *Not supported* (everything else, the reference machine's RTX A1000 and RTX A4000 included); laptop
  GPUs carry a warning. `hardware.inventory` / `cfa4-cli hardware` add `gpuUnlock` to every NVIDIA GPU
  and the snapshot (date, sources, watch list) at the top. Nothing is downloaded at run time.
- Accelerators ▸ Details: one line per NVIDIA GPU (`settings.accelerators.gpuUnlock.<node>`) and a
  link to System Settings (root) (`….open`). System Settings (root): a read-only section with the
  cards, the source, commit and licence, the snapshot date and the watch list
  (`settings.system.gpuUnlock`, `settings.system.gpuUnlock.watchlist`); no buttons.
- Updating the snapshot: change the pinned commits in `python/cfa4_devtools/gpu_unlock_snapshot.py`,
  run `python -m cfa4_devtools.gpu_unlock_snapshot fetch` and `render`, and send the result as its own
  PR. `render --check` (in `python/tests/test_gpu_unlock_snapshot.py`) keeps the Rust table in step
  with the facts in `crates/route/data/gpu_unlock_snapshot.json`.
- Tests: `cargo test -p cfa4-route gpu_unlock`, `cargo test -p cfa4-cli --bin cfa4-cli hardware`,
  `python/tests/test_gpu_unlock_snapshot.py`, `python/tests/test_qt_settings_gpu_unlock.py`.

## Groups (phase 1)

| Group | Pages |
|---|---|
| General | General, Auto Save, Plugins |
| Appearance | Appearance, Labels |
| Editing | Color, Graphics, Timeline, Trim |
| Media & Playback | Audio, Media, **Decoding & Encoding** (Qt only), **Media Backends** (switches + live status and restricted codecs), Media Cache, Playback |
| Hardware & Devices | **Accelerators (GPU / NPU)** (read-only, Qt only), Audio Hardware, Memory |
| Local AI | Media Analysis & Transcription |

Removed from the schema in phase 1 (keys still load from old files): `media.hardwareDecoding`
(an unwired duplicate of `playback.hardwareDecoding`) and `media.proresHardwareEncoding`
(a removed macOS-only option).

## Menu access

| Menu item | Opens |
|---|---|
| Edit ▸ Settings… (Ctrl+,) | the Settings window at its first page |
| Edit ▸ Media Backends… | the Settings window at Media & Playback ▸ Media Backends |
| Help ▸ Restricted Codecs… | the same page: which patent-restricted codecs are installed and the command that adds them (copied, never run) |

## Decoding & Encoding (phase 2)

The page holds the decoding settings that work today, moved here from Playback in the Qt window
(same keys, `playback.hardwareDecoding` and `playback.draftDecode`), and a read-only "On this
machine" table with the hardware decoder, the GStreamer backend and one row per codec. When no
hardware decoder is found the page says which vendor driver to install; CFA4 never installs
drivers itself. Reset Page is off on the Qt-only pages: their keys belong to engine categories
(Playback) and reset with them.

Planned for this page once the engine acts on them: decode / encode / proxy threads, a backend
per codec where several exist (own software, VA-API, NVDEC, GStreamer), decoder and encoder GPU,
maximum hardware resolution, and the default GPU rendering of exports.

## Later phases

Devices
(displays, storage, cameras and card readers with PTP/MTP devices, drawing tablets and MIDI are done), Local AI models, Publishing & providers, and the
System (root) section with confirmation-gated helpers (GPU Unlock as an optional, separately
installed component). Secret storage (tokens, passwords) is designed in a separate security
project; no token value is ever written to settings files, logs or projects.

## Automation ids

`settings` (the window), `settings.categories`, `settings.page`, `settings.category.<page>`,
`settings.<key>` (and `settings.<unitKey>` for a duration's unit), `settings.ok`,
`settings.cancel`, `settings.reset`, `settings.accelerators.devices`,
`settings.accelerators.plans`, `settings.accelerators.refresh`, `settings.codecs.table`,
`settings.codecs.hardwareDecoder`, `settings.codecs.gstreamer`, `settings.codecs.refresh`. The
Media Backends dialog (`python/cfa4_qt/media_backends.py`) uses `dialog.mediaBackends` and
`mediaBackends.*`.

## Tests

`python/tests/test_qt_settings_hardware.py` (stub engine; the built engine when there is one). Rust: `cargo test -p cfa4-engine settings`, `cargo test -p cfa4-cli`.
