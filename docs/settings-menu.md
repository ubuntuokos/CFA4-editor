# Settings and Hardware menu (Qt 6)

> **Last updated:** 2026-11-28 · **Change:** minor (General ▸ Locations, Editing ▸ Project Defaults and the new System group with External Programs, [plans/CFA4-SETTINGS-PAGES-001.md](plans/CFA4-SETTINGS-PAGES-001.md) P1, P2 and P5)

The Settings window of the Qt 6 editor, `cfa4-qt` (`python/cfa4_qt/panels/settings.py` and
`settings_hardware.py`, Edit ▸ Preferences ▸ <page>, Ctrl+,). Phases 1 and 2 were first built in
the experimental Qt shell (`python/cfa4_devtools/qt_settings.py`, `cfa4-qt-shell`), which keeps its
own copy for now; the editor is the one users see ([plans/CFA4-SETTINGS-HW-002.md](plans/CFA4-SETTINGS-HW-002.md)). It merges the CFA3 Control Center layout, the FA3 SystemSettingsPage draft and the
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
- Edit ▸ Preferences ▸ Accelerators (GPU / NPU)… and Decoding & Encoding… open them.
- Tests: `python/tests/test_qt_settings_hardware.py` (stub engine; the built engine when there is
  one), `cargo test -p cfa4-cli --bin cfa4-cli serve::`.

## Groups (phase 1)

| Group | Pages |
|---|---|
| General | General, Auto Save, **Locations**, Plugins |
| Appearance | Appearance, Labels |
| Editing | Color, Graphics, **Project Defaults**, Timeline, Trim |
| Media & Playback | Audio, Media, **Decoding & Encoding** (Qt only), **Media Backends** (switches + live status and restricted codecs), Media Cache, Playback |
| Hardware & Devices | **Accelerators (GPU / NPU)** (read-only, Qt only), Audio Hardware, Memory |
| Local AI | Media Analysis & Transcription |
| System | **External Programs** |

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

## Locations and External Programs (CFA4-SETTINGS-PAGES-001 P1, P5)

**Locations** (`locations.*`): where the Open / Save As (`projects`), Import (`import`) and Export
(`export`) dialogs start, each "Last folder used" or "Fixed folder" (Export also "Next to the
project", the default); the Recordings folder (voice-over and audio capture when the project names
no Captured scratch disk) and the Temporary files folder. "Last folder used" is window state, kept
in QSettings (`locations/last/<kind>`, `python/cfa4_qt/locations.py`); a fixed folder that does not
exist is ignored. The engine uses `locations.export` / `exportMode` for the default export folder,
`locations.capture` for recordings and `locations.temp` through `Session::temp_dir()`.

**External Programs** (`externalPrograms.*`, new System group): the image, audio and animation
editor. Edit Original (`edit.editOriginal`) returns the program per file
(`programs`, null = the system's default application); the Qt GUI starts it with the path as its
one argument, without a shell (`python/cfa4_qt/external_programs.py`), and falls back to the
default application when the program is not found. The field type is `program` (Browse…, Find in
PATH and the resolved path or "not found"). Blender is left out until `.blend` files are
importable: Edit Original opens importable media only, so it would have no effect.

## Project Defaults (CFA4-SETTINGS-PAGES-001 P2)

`projectDefaults.*`: frame size, frame rate (the timebase list; a `df` rate is drop-frame), sample
rate, audio master and the number of video and audio tracks. `file.newSequence` takes what it is
not given from them (a sequence made from a clip still matches the clip), and the Qt New Sequence
dialog opens with them (`draft_from_defaults`). Open sequences and saved projects do not change.
The sequence's preview codec is left out: CFA4 does not render previews in another codec yet.

## Proxies and Transcoding (CFA4-SETTINGS-PAGES-001 P3, P4)

Media & Playback ▸ **Proxies** (`proxy.*`): with *New projects create proxies on import* on,
`file.newProject` starts the project's Ingest Settings on, creating proxies with the chosen preset
and folder (a folder chosen here counts as chosen on this machine, so ingest trusts it). The preset is
also *Create Proxies*' default. Ingest proxies only clips wider than the minimum width (default 1920
px; 0 = every clip). With *Use the camera's own proxy files* on, import first looks for them
(`media.findCameraProxies`: GoPro, DJI, Sony, Insta360, …), attaches what it finds and reports it as
`cameraProxies`; ingest then skips those clips. A project's own Ingest Settings never change.
*Enable proxies* stays on the Media page (its key is `media.enableProxies`, and a page's keys start
with the page id); the Proxies page says where it is.

Media & Playback ▸ **Transcoding** (`transcode.*`): the preset of the new `media.transcode` command
(`{items?, preset?, destination?, replace?, wait?}`, whole clips in the background into
`<media folder>/Transcoded`) and of ingest's Transcode action when the project names none. With
*Offer to transcode* on, `file.import` lists the video items only FFmpeg or GStreamer opened (their
container ends in `(FFmpeg)` / `(GStreamer)`) as `transcodeSuggested`, and the Qt status bar shows
one button for them (`status.transcodeOffer.start`, `status.transcodeOffer.dismiss`): nothing is
transcoded without that click. With *Use the transcoded file* on, the project then points at the new
file; the original is never deleted.

## Simple and Full interface (CFA4-SETTINGS-PAGES-001 P6)

General ▸ **Interface** (`general.interfaceMode`: `full` | `simple`). Simple keeps the current
dock layout and shows the Simple workspace: Project panel and Source monitor beside the Program
monitor, with Tools, Timeline and Audio Meters below. Every menu, command and automation id stays
(D3), so Window ▸ opens any other panel. Full brings back the kept layout. Which mode the window
shows is window state (`interface/simple`, `interface/fullState` in the Qt settings), so a restart
does not switch layouts again.

## Later phases

Devices
(cameras, storage, monitors, drawing tablets), Local AI models, Publishing & providers, and the
System (root) section with confirmation-gated helpers (GPU Unlock as an optional, separately
installed component). Secret storage (tokens, passwords) is designed in a separate security
project; no token value is ever written to settings files, logs or projects.

## Automation ids

`settings.window`, `settings.categories`, `settings.page`, `settings.category.<page>`,
`settings.<key>` (and `settings.<unitKey>` for a duration's unit), `settings.ok`,
`settings.cancel`, `settings.reset`, `settings.accelerators.devices`,
`settings.accelerators.plans`, `settings.accelerators.refresh`, `settings.codecs.table`,
`settings.codecs.hardwareDecoder`, `settings.codecs.gstreamer`, `settings.codecs.refresh`,
`settings.mediaBackends.status`, `settings.mediaBackends.list`, `settings.mediaBackends.refresh`,
`settings.mediaBackends.restricted`, `settings.mediaBackends.restricted.list`,
`settings.mediaBackends.restricted.install`, `settings.mediaBackends.restricted.copy`,
`settings.<key>.browse` (folder and program fields), `settings.externalPrograms.<id>.find`,
`settings.externalPrograms.<id>.status`, `menu.edit.settings`, `menu.edit.mediaBackends`,
`menu.help.restrictedCodecs`.

## Tests

`python3 -m unittest python/tests/test_settings_backend.py` (with `PYTHONPATH=python`): the CLI
contract and the data model always; the window itself when PySide6 is installed
(`QT_QPA_PLATFORM=offscreen`); a round trip through the real engine when `target/debug/cfa4-cli`
(or `CFA4_CLI`) exists. Rust: `cargo test -p cfa4-engine settings`, `cargo test -p cfa4-cli`.
