# Control protocol & MCP

> **2026-12-24: the egui frontend (`crates/ui-egui`, `apps/cfa4`, `vendor/cfa4-libs/ui`) was removed.** Mentions of egui, `cfa4-ui-egui`, `cargo xtask bench` / `bench-playback` and the egui UI tests below are historical; the Qt 6 GUI (`python/cfa4_qt/`, [qt-gui.md](qt-gui.md)) is the frontend. See [qt-parity.md](qt-parity.md).

## Desktop control channel
`cfa4 --control 9876` (or `CFA4_CONTROL_PORT`) listens on `127.0.0.1:<port>` (loopback only).
The listener requires `CFA4_CONTROL_TOKEN`: 64 random hex characters shared with authorized
clients through their inherited environment. Generate a fresh token for each desktop session, then
start the desktop and bridge from that environment:

```sh
export CFA4_CONTROL_TOKEN="$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
cfa4 --control 9876 &
cfa4-cli mcp --bridge 127.0.0.1:9876
```

The CLI / MCP bridge reads this variable automatically. Keep it private: don't put the value in
command-line arguments, logs, checked-in MCP configuration, or shared files. Without a valid value,
the desktop leaves the listener closed. Every raw JSON request must include the same top-level
`token` string; missing or incorrect credentials get an error and close the connection before any
request is dispatched. Loopback alone does not restrict clients to the desktop owner's OS account.

Socket reads and writes time out after two minutes without progress, releasing the connection slot.
Expiration closes the connection without an unsolicited reply; reconnect before the next request
(the CLI / MCP bridge does this automatically). Waiting for a UI reply has its separate 60-second
limit. A partial request that times out is not dispatched.

One JSON request per line → one JSON reply per line.

**Only requests are read.** Every line must be a JSON object with a string `method` (`id` and `params`
are optional; blank lines are skipped). Anything else gets one error reply
(`{"ok": false, "error": "… closing the connection"}`) and the server **closes the connection**, so
nothing sent after it on that connection runs. That covers text that isn't JSON, a JSON array or number,
an object without `method`, invalid UTF-8, and a line longer than 4 MiB. An HTTP request (for example a
web page's cross-origin `fetch` to `127.0.0.1:<port>`) therefore can't smuggle a command in its body:
its request line is rejected first. At most 16 connections are served at once; further ones get an error
line and are closed. Clients that get an error reply should reconnect. Transport:
`apps/cfa4/src/control_server.rs`.

```json
{"id": 1, "token": "<CFA4_CONTROL_TOKEN>", "method": "engine.execute", "params": {"command": "sequence.addEdit", "params": {"seconds": 3}}}
{"id": 1, "ok": true, "result": {"cuts": 2}}
```

Methods (the Qt 6 GUI serves the channel with
`cfa4-qt --control <port>`, `python/cfa4_qt/control.py`, element ids being the widgets' object names —
see `docs/qt-parity.md` 1.11 for the methods it has so far):

| Method | Params | |
|---|---|---|
| `engine.execute` / `ui.menu.invoke` | `{command, params}` | any engine or UI command id |
| `engine.commands` / `ui.menu.list` | – | command registry / menu tree |
| `ui.inspect` | – | UI state (tool, workspace, dock, timeline view, playback, fps…) |
| `ui.elements` | `{prefix?}` | every on-screen interactive element: id, label, rect. A dialog's standard buttons are `<dialog>.ok`, `.cancel`, `.close`, … (in the Qt GUI too, where an unnamed OK / Cancel of a named dialog takes that id) |
| `ui.set` | `{tool, workspace, mode, theme, focused, playbackRes, timeline:{pps,scroll,fit}, program:{…}, source:{…}, clipDialog:{param: value}, menuDialog:{param: value}, panels:{scopes, timecode, reference, events, progress}, export:{…}, keyframeSelection:[…]}` | `keyframeSelection` replaces the Effect Controls keyframe selection (`[{clip, effect, param, mask?, time}]`, `time` in media ticks; read back as `ui.inspect` → `ui.keyframe_selection`; a click on a lane keyframe selects just that one); `program` / `source` merge fields into the monitor view state (`res`, `paused_res`, `high_quality`, `display`, `zoom`, `pan`, `show_rulers`, `show_guides`, `lock_guides`, `snap`, `guides`, `compare_ref`, …; see [monitors.md](monitors.md)); `clipDialog` sets fields of the open Edit / Clip / File dialog (Paste Attributes, Make Subclip, Frame Hold Options, …); `menuDialog` those of the M3.11 dialogs (Find, Create Search Bin, Project Settings, Scene Edit Detection, Simplify Sequence, Automate to Sequence…; see `panels::menu_dialogs`); `panels` merges into the panel settings (`ui.inspect` → `ui.panels`; see `panels::panel_state`): Lumetri Scopes `{shown: ["vectorscopeYuv"|"vectorscopeHls"|"histogram"|"parade"|"waveform"], waveformType, paradeType, colorSpace, brightness, scale, clamp, targets}`, Timecode `{rows: [{source, mode, display}], showName}`, Reference Monitor `{ganged, time, display: "composite"|"scopes", scopes}`, Events `{level, selected}`, Progress `{showFinished}` `export` deep-merges into Export mode state (`preset` — applied first —, `settings` (ExportSettings JSON), `fileName`, `location`, `range`, `customStart`, `customEnd`, `openSections`, `manager` (Preset Manager: `query`, `favoritesOnly`, `selected`, `saveName`), `quickOpen`, `quickPath`, `quickPreset`); `program` / `source` merge fields into the monitor view state (`res`, `paused_res`, `high_quality`, `display`, `zoom`, `pan`, `show_rulers`, `show_guides`, `lock_guides`, `snap`, `guides`, `compare_ref`, …; see [monitors.md](monitors.md)); `clipDialog` sets fields of the open Edit / Clip / File dialog (Paste Attributes, Make Subclip, Frame Hold Options, …); `menuDialog` those of the M3.11 dialogs (Find, Create Search Bin, Project Settings, Scene Edit Detection, Simplify Sequence, Automate to Sequence…; see `panels::menu_dialogs`); `projectPanel` merges into the Project panel's view state (`bin` shown in place, `tabs` (bins in a tab or window: `{bin, floating, view, iconSize, nav}`), `activeTab`, `selectedBin`, `rename: {item|bin, text}`, `dialog` (`{"metadataDisplay": {columns, filter}}`, `{"savePresetAs": {name}}`, `{"managePresets": {selected, name}}`, `{"freeformOptions": {options}}`, `{"saveArrangement": {name, bin}}`)); `mediaBrowser` into the Media Browser's (`expanded`, `pathEdit`, `editColumns`, `treeWidth`). View settings, columns and presets are engine commands (`project.view.set`, `project.columns.set`, `project.viewPreset.*`, `mediaBrowser.settings`) |
| `ui.panel.show` / `ui.panel.close` | `{panel}` | |
| `ui.click` / `ui.move` | `{id}` or `{x,y}`, `button`, `count`, `modifiers` | synthetic pointer input; a `count` that is absent or `null` (as the MCP bridge sends an omitted one) is one click |
| `ui.drag` | `{from, to, steps, modifiers}` | press–move–release; `steps` absent or `null` uses the default; out-of-range counts are refused before any input |
| `ui.scroll` | `{id|x,y, dx, dy, modifiers}` | wheel / trackpad |
| `ui.key` / `ui.type` | `{key}` (`Cmd+K`, `Space`…; `Ctrl+K` is the same key) / `{text}` | keyboard |
| `ui.timeline.hit` / `ui.timeline.locate` | `{x,y,modifiers?}` / `{clip, edge?}` | timeline hit-testing. `hit` reports a clip's `edge` (`In`/`Out`) within 7 px of it (a third of a narrow clip); just left of a cut that is the left clip's Out, from the cut rightwards the right clip's In. `kind` is the trim a press of the current tool with `modifiers` starts there (`trim`, `ripple`, `roll`, `rateStretch`, `remix`), `volume` on an audio clip's Volume line (Selection and Pen tools), or null |
| `ui.playback` | `{action: play|stop|toggle, speed?}` | |
| `ui.screenshot` | `{path?, panel?}` | PNG of the window or one panel; fails after 10 s when no frame is presented (window hidden, display asleep) |
| `ui.resize`, `app.quit` | `{width,height}` / `{}` | resize or close the native window; `app.quit` quits without the save prompt (unsaved changes stay in the recovery journal), while the command `app.quit` asks first |
| `diagnostics.bundle` | `{path}` (a file name ending in `.zip`) | Qt only: writes the diagnostics bundle of Settings ▸ System ▸ Logs and Diagnostics (the last 7 days of `engine-*.log` and `crash-*.log`, `hardware.inventory`, `media.backends`, the versions and the preferences, your home folder written `~`; at most 50 MiB) to `path` and answers `{path, files, leftOut}`. Local only: CFA4 sends it nowhere ([CFA4-SETTINGS-PAGES-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-PAGES-001.md) §8) |
| `ui.focus` | `{}` / `{id}` | empty parameters activate the native window; a widget ID requests widget focus without OS activation |
| `perf.stats` | – | performance counters (also the command `perf.stats`, so `engine.execute` and MCP `command_run` reach it; headless sessions return the engine part). `decode`: GOP-cache requests / hits / `cacheHitRate`, decoder seeks, samples decoded and skipped while catching up, `draftFrames` (decoded in draft mode), `h264Threads` (frame-threading workers per H.264 decoder), `liveDecoders` (sources holding a decoder now), `cacheMB` / `cacheBudgetMB` (decoded frames all sources hold, and the shared budget), `planePoolMB` / `planesReused` (idle buffers of the frame pool, the planes of evicted frames and the compositor's float images, which a standalone export frees when it ends; and buffers taken from it instead of allocated), decoder ms (total and per sample), `framesDecoded`, `hardware` (Settings ▸ Playback ▸ Hardware decoding: `enabled`, pictures from hardware decoders `frames` vs `softwareFrames`, `sessions`, `declined` streams, mid-stream `fallbacks`); `playback`: playing, shown / dropped frames and `dropRate` of the current or last play, resolution, `draftDecode` (Settings ▸ Playback ▸ Draft decoding), `present` (Qt GUI: how the picture is drawn, `path` `gl` or `raster`, and `frames`, `meanMs`, `maxMs` drawing it since playback started), `audio` (desktop: sound is mixed 200 ms ahead of the device; device `callbacks`, `underruns` and `missingFrames` played as silence because the mixer fell behind, `minLeadMs` the least sound left buffered); `frames`: frame-worker jobs, cancelled, `requestHitRate`, `decodeMs` / `renderMs` (mean, p50, p95 of the last 256 jobs), queue, render-cost estimate, cache use; `monitor`: the `frame` and `revision` of the picture the Program monitor shows against `playheadFrame` and `projectRevision` (how far a drag or a scrub is ahead of the picture); `ui`: fps and frame ms; `process`: CPU seconds; `route` (compute router, ADR 0004): `chains` (per routed task, e.g. `video.decode`, `video.encode.h264` and `video.encode.hevc`: the routes in the order they run, the chosen one first and the CPU path last, and every route passed over with its reason), `inventory` (the GPUs and NPUs found, `null` before the platform registered its backends), `coverage` (per family: implemented vendor-neutral and vendor-locked accelerators, planned ones, `vendor_neutral`); `media`, `jobs`. Counters are cumulative: diff two readings to measure an interval ([performance.md](performance.md)) |
| `external.status` | – | engine command, read-only, without a project too: the kill switches of the external video sources ([CFA4-VIDEO-EXTERNAL-SOURCES-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md) §5.4). `network`, `download` (bool; `download` can be on only while `network` is on), `providers` (provider id → bool; a provider that is not listed is off) and `fetch`: `available`, with `path`, or with `reason` when the `cfa4-fetch` program is not installed (then no external request starts and everything else works). The switches are the preferences `external.network.enabled`, `external.download.enabled` and `external.providers.<id>.enabled` (`prefs.set`; all off by default, never part of a project) |
| `external.log` | `limit?` (default 100, at most 1000) | engine command, read-only: the newest entries of the external request log (`${XDG_STATE_HOME:-~/.local/state}/cfa4/external-requests.log`, JSON lines, 0600, rotated at 10 MiB, 3 files; [plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md) §5.7), oldest first: `ts_utc`, `request_id`, `provider`, `purpose` (`oembed`, `probe`, `download`), `host`, `url`, `decision` (`approved`, `cancelled`, `refused_by_policy`), and when known `status`, `bytes`, `sha256`, `error`. Never a body, header, cookie or token. There is no command to clear it: that is in the settings page |
| `external.approval.list` | – | engine command, read-only: the external requests waiting for a person's decision (at most 16), each with what the approval window shows: `request_id`, `provider`, `provider_name`, `purpose`, `url`, `host`, `leaves_machine` (codes `url`, `ip`, `user_agent`; the window translates them), `max_bytes`, `content_length?`, `licence_note?`, `tos_source`, `tos_date`, `target` ([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md) §5.3) |
| `external.approval.decide` | `requestId`, `decision` (`approve` or `cancel`) | **`human_only`** (R5.12, [ADR 0017](adr/ADR-0017-human-only-parancsok.md); a new member, approved by the owner on 2026-12-18): the shared entry point, the control channel, MCP and the CLI refuse it with `HUMAN_ONLY_REFUSED`. It writes `approved` or `cancelled` to the request log first (an approval that cannot be logged is refused and the request stays waiting) and leaves a single-use grant for that request id; there is no "always" option |
| `security.status` | – | engine command (through `engine.execute` and MCP `command_run`), read-only, without a project too: the run-time security layer's report ([CFA4-SECURITY-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SECURITY-001.md) B1, `crates/sandbox`). `support`: `kernel`, `landlockAbi` (0: none; 6 means 6 or newer, the real one is in `self.enforcement`), `seccomp`, `apparmor`, `usernsRestricted`, and the calling thread's `selfSeccompMode` / `selfNoNewPrivs`; `processes`: for each process kind (`qtGui`, `engine`, `mediaHost`, `studioHost`, `ioHost`, `browserSource`, `fetch`, `pluginHost`, `modelConverter`, `account`, `mediaOps`) its `read` / `write` paths, `outputs` (single files, only the file is granted), `exec` paths, `network`, `devices` (character devices opened read-write with device ioctls), `gpu`, and under plan D4 `canStart` with the `missing` protections; `self`: this process's own confinement (`kind`, `mode`, `enforcement`; null until a process confines itself, phase B3); `unsupported`: running without a needed protection by the user's choice |

**Timeline thumbnails.** `ui.set {timeline: {thumbnails}}` sets the Timeline wrench menu's Show Video
Thumbnails: `off`, `head`, `headAndTail` or `continuous`.

**Selection or explicit targets.** A command that acts on the selection is "not available right now" when
nothing is selected. When `params` name the targets under a key the command documents (`clips` /
`clip`: timeline clips of the active sequence, `items` / `item`: project items), enablement is
checked against those instead and the selection is left as it is; the command's other conditions
still apply. `engine.commands` and the menus always show the selection's enablement.

**Focus.** Driving the app never steals the user's keyboard. Started with `--control`, the app opens
without activating itself. UI requests and screenshots that need a rendered frame bring the window
forward without giving it keyboard focus, so the user's typing keeps going to
the app they are in. Only an explicit `ui.focus {}` activates CFA4. Injected keys work on
focused widgets even when the native window is in the background.

`ui.focus {id}` targets an enabled, visible widget registered by the GUI. It rejects
unknown IDs, non-widget regions and hidden tool aliases. The reply acknowledges the request;
`ui.inspect.keyboardFocus` reports the actual widget ID, matching element IDs, label and active
focus. This is separate from `ui.focused`, which identifies the active panel. Tools, dock tabs,
tab menus and divider handles expose widget IDs through `ui.elements`. Tab/Shift-Tab move widget
focus; Space/Enter activate focused buttons and tabs, with visible focus outlines.
Painted regions carry ids of their own (the Audio Meters' `audioMeters.loudness`,
`audioMeters.channel.<name>` and `audioMeters.scale`, with what they show as the label); in the Qt GUI
a widget lists them through `automation_parts()`, and `ui.click` / `ui.move` / `ui.drag` find them by id.

For unattended validation, start with `--control <port> --control-input-only`. This opt-in mode
accepts widget input through control requests and excludes native keyboard, pointer, file-drop
and menu commands. Window close/quit and screenshots remain available. Ordinary launches and
`--control` alone keep native input enabled. `ui.inspect.input` distinguishes `mode`, the observed
`nativeWindowFocused`, and `effectiveWindowFocused`; effective focus does not activate the
OS window or prove physical-keyboard delivery.

Element ids are stable, e.g. `timeline.clip.<id>`, `timeline.track.V1.lock`, `tools.Razor`,
`project.item.<id>`, `effects.item.gaussian_blur`, `panel.tab.Timeline`, `program.transport.playback.toggle`.

Audio mixing: `mixer.*` commands (strips `"A1"`, `"S1"`, `"Mix"` or ids; lanes `volume`, `pan`,
`mute`, `send.<i>.level`, `fx.<slot>.<param>`): `mixer.inspect`, `mixer.setStrip` (volume, pan, mute,
solo, record arm, solo safe, mode Off/Read/Latch/Touch/Write, output, input map, channels),
`mixer.setValue`, `mixer.touch` / `mixer.release` (a fader gesture; recorded during an automation pass),
`mixer.recordStart` / `mixer.recordStop` (playback runs them), `mixer.addSubmix`, `mixer.deleteSubmix`,
`mixer.addInsert` / `removeInsert` / `setInsert`, `mixer.addSend` / `setSend` / `removeSend`,
`mixer.setKeyframe` / `deleteKeyframe` / `moveKeyframe` / `clearLane`, `mixer.writeAutomation`;
`clipMixer.set`; `clip.audioGain {clips?, mode: set|adjust|normalizeMax|normalizeAll, db}`, `clip.audioPeak`;
`effects.setDefaultTransition`. UI ids: `mixer.<A1|S1|Mix>.<fader|value|pan|panValue|mode|mute|solo|
record|soloSafe|output|input|fx.<n>|send.<n>|meter|name>` (popup entries below them, e.g.
`mixer.A1.mode.Touch`, `mixer.A1.fx.0.studio_reverb`), `mixer.showEffects`, `mixer.transport.<cmd>`,
`clipMixer.A1.<fader|pan|mute|solo|keyframe|value>`, `timeline.track.A1.keyframes[.<lane>|.clip]`,
`timeline.track.A1.lane[.kf.<n>]`, `audioGain.<set|adjust|normalizeMax|normalizeAll|ok|cancel|peak>`.

OpenVDB: `vdb.inspect {path}` returns `{path, inspection: {grids: [{name, type, gridClass, voxelSize, activeVoxels, bbox, isPoints, meta}], fileMetaCount}}`, read by the separate `cfa4-vdb-worker` process; without the worker it is a plain error (`workers/vdb/README.md`). `vdb.import {paths, sequence?: false, bin?}` adds a `.vdb` file or a numbered sequence (`name.0001.vdb`, gaps reported as `missing` indices) to the Project panel as a volume item (no timeline), `vdb.check {item?}` lists the files missing on disk, `vdb.relink {item?, path}` points the item at another first file (one undo step).

Essential Sound: `essentialSound.inspect`, `essentialSound.setType {type: dialogue|music|sfx|ambience}`,
`essentialSound.clearType`, `essentialSound.set {key, value}` or `{values: {key: value}}` (keys such as
`repair.noise.on`, `repair.noise.amount` (0–10), `repair.humHz`, `clarity.eqPreset`, `clarity.enhanceTone`,
`creative.reverbPreset`, `ducking.against`, `ducking.reduceDb`, `ducking.fadeS`, `pan.value`,
`volume.levelDb`, `mute`, section switches `<section>.enabled`), `essentialSound.applyPreset {preset, type?}`,
`essentialSound.savePreset {name}`, `essentialSound.deletePreset {name}`, `essentialSound.autoMatch {target?}`,
`essentialSound.generateDucking`; all take `clips` (default: the selected audio clips). UI ids:
`essentialSound.tab.<Browse|Edit>`, `essentialSound.type.<Dialogue|Music|SFX|Ambience>`,
`essentialSound.clearType`, `essentialSound.preset[.save|.delete|.name|.ok]`,
`essentialSound.section.<Name>[.toggle]`, a row per setting key (`essentialSound.repair.noise.on`,
`essentialSound.repair.noise.amount`, `essentialSound.repair.humHz.<i>`), `essentialSound.autoMatch`,
`essentialSound.ducking.against.<Type>`, `essentialSound.generateDucking`, `essentialSound.volume.on`,
`essentialSound.volume.levelDb`, `essentialSound.mute`, `essentialSound.browse.<Type>.<preset>`.

Project files, auto-save, crash recovery and preferences commands (`file.recover`, `prefs.set`, …) and their
automation ids are listed in [project-files.md](project-files.md). That file also lists the media
management commands and dialog ids: offline media and relinking (`media.findMissing`,
`media.relink`, `media.autoRelink`, `media.search`, `media.makeOffline`, `media.status`, `linkMedia.*`),
proxies (`media.createProxies`, `media.attachProxies`, `media.findCameraProxies`, `media.toggleProxies`, `proxies.*`), ingest
(`project.ingestSettings`) and the Project Manager (`file.projectManager`, `pm.*`).

**Short clips**: `edit.deleteShortClips {minFrames, tracks?, ripple?=true, dryRun?=true}` → `{found: [{clip, track, start, frames}], deleted, skippedLocked, ...}`. It finds the clips shorter than `minFrames` frames (locked tracks are skipped and counted). It only reports until `dryRun` is `false`; then it deletes them in one undo step, with `edit.rippleDelete` (a sync-lock conflict refuses the whole call) or, with `ripple: false`, `edit.clear`.

**Quick Clip** (CREATIVE-001 0.4 F1): `quickClip.open {sequence?, aspect?: "9:16|1:1|4:5|16:9", create?=true}` makes a sequence the quick clip (the given one, else the marked one, else the active one, else a new empty 1080 × 1920 one) and enters quick mode; with `aspect` it switches to a reframed copy of the original (made once with `sequence.autoReframe`, then reused). `quickClip.newFromMedia {paths, aspect?="9:16", name?}` imports the files, puts them back to back in a new sequence and makes its reframed copy the quick clip, all in one undo step (`importErrors` lists the files that failed; none usable is an error and nothing changes). `quickClip.openInEditor {}` leaves quick mode with the same sequence open. `quickClip.state {}` → `{mode: "quickClip"|"editor", sequence, name, width, height, aspect, fps, duration, clips: [{clip, item, name, start, duration}], active, steps: [{id, enabled}], aspects}` (`sequence` null when there is none). The mark is the item metadata key `CFA4 Quick Clip` on one sequence of the `.fcproj`. **Fit-to-Clip** (0.4 F4): `quickClip.fitToClip {clip?, target?, duration?, mode?: "pace|text|video|original"="pace", text?, minPace?=0.85, maxPace?=1.15}` fits a narration clip (`clip`, else the selected one) to `duration` ticks, else to the clip `target`, else to the first video track's clip under the narration's start. `pace` speaks it again at a pace within the range so the speech ends inside the target, and the clip becomes exactly the target length (refused, with nothing changed, when even `maxPace` is too slow); `text` without `text` only *suggests* a shorter script (`{applied: false, fits, changed, suggestion, pace, speechDuration}`; pause markers, filler words, brackets, then whole sentences from the end are left out), and with `text` speaks that confirmed script and fits it as `pace` does; `video` changes the target clip's speed (with its linked sound, rippling) so it is exactly as long as the speech; `original` restores pace 1× and the speech's own length. Each change is one undo step "Fit to Clip". `quickClip.state` also lists `narrations: [{clip, track, start, duration, speechDuration, text, pace, target, targetDuration}]`. **Captions step** (0.4 F2): `quickClip.captions {style?: "bold|boxed|yellow"="bold", retranscribe?=false, model?, language?}` transcribes the quick clip's enabled sound clips that have no transcript yet (`transcript.generate`; fails, with nothing changed, when there is no speech model or no speech), makes captions of them (`transcript.createCaptions`, at most 16 characters a line for `bold`/`yellow`, 18 for `boxed`, two lines), styles the new caption track "Quick Clip Captions" and replaces the one an earlier run made (never a track the user made); one undo step "Quick Clip Captions" → `{track, captions, style, transcribed}`. The style uses the caption track's existing fields only: bottom-anchored, in a vertical frame above the bottom every platform covers (`strictest_safe_rect`) plus 2 %, and a size at which a full line fits the safe width (at most 72, 60 for `boxed`). `quickClip.captionStyle {style}` restyles that track (one undo step). The track and style are remembered in the sequence's item metadata (`CFA4 Quick Clip Captions`, `CFA4 Quick Clip Caption Style`); `quickClip.state` lists `captions: {track, style, count, items: [{caption, start, duration, text}]}` (null when there is none) and `captionStyles`. **Framing** (0.4 F2, §3 and §5a): Auto Reframe has a `subject` (`Saliency`, `Face`), a `face` pick (`Largest`, `Leftmost`, `Rightmost`) and a `Custom` target aspect (`custom_aspect`, width ÷ height). With `Face` it centres the face the pick chooses (YuNet, averaged over the Motion Preset's window); frames without a face, or no face model, keep the saliency centroid. `face.model {}` → `{id, name, description, author, license, licenseUrl, source, size, dir, installed, detectorAvailable, downloadAvailable, following}`; `face.downloadModel {licenseAccepted: true}` downloads it into the model store (`<data dir>/models/yunet/`, confined `cfa4-fetch`, pinned commit and SHA-256), writes the licence note `yunet.attribution` next to it and starts following faces (refused without `licenseAccepted: true`; nothing else downloads it). `quickClip.reframeSubject {subject: "face"|"saliency"}` sets the subject of every Auto Reframe of the quick clip (one undo step) → `{sequence, subject, clips, faceModelInstalled, following}`; `quickClip.state` gives `reframeSubject` (`face`, `saliency`, or null without Auto Reframe). `quickClip.splitScreen {clips?: [id], layout?: "stacked"|"sideBySide"="stacked"}` puts two speakers in the two halves of the frame: one clip (default: the V1 clip under the playhead) is a two-shot, copied (picture only) to a free video track above (a new one when none is free), the top/left copy following the leftmost face and the other the rightmost; two clips each follow their largest face. Each clip gets Auto Reframe (Face, `Custom` aspect of its half), a Crop that leaves exactly the half and Motion moved and scaled to cover it (Scale to Frame Size off); an earlier layout is replaced. One undo step → `{sequence, layout, top, bottom, twoShot, faceModelInstalled, following}`; a bad layout, more than two clips, the same clip twice, an unknown, audio or locked clip is refused with nothing changed. **Clip suggestions** (0.4 F3): `quickClip.suggestClips {length?=30, keywords?: [str], count?=5}` lists candidate stretches of the quick clip for a short video of `length` whole seconds (5–180; the window offers 30, 15 and 60) from its transcript, and **changes nothing**. A deterministic heuristic, no model: the words are grouped into phrases (split at a sentence end, a pause of 0.3 s or a change of speaker); a candidate runs from a phrase start to a phrase end and is 60–125 % of the target. Its `score` (0–100) is the weighted mean of `parts`: `length` (closeness to the target, 0.30), `boundaries` (a sentence end with a 0.5 s pause on both sides, 0.20), `flow` (little silence between words, 0.20), `energy` (the words' 10 ms RMS level against the clip's median word, 0.15; null and left out when the sound cannot be read) and `keywords` (keywords found, prefix match, case and punctuation ignored, 0.15; null without keywords). The best candidate of each start phrase is kept, then the best that do not overlap. → `{sequence, length, keywords, energy, words, suggestions: [{rank, from, to, start, end, duration, score, parts, keywordHits, reasons, why, text}]}` (times frame-snapped outwards; `reasons` are the codes of the parts of at least 0.7; the same transcript, sound and options give the same reply byte for byte). Refused with nothing changed without a quick clip, without a transcript (transcribe first: `transcript.generate`; `quickClip.state` lists the media still to transcribe in `untranscribed`, and the target lengths in `suggestLengths`), with more than 200 000 words, a `length` outside 5–180, a `count` outside 1–20 or more than 32 keywords. `quickClip.applySuggestion {start, end}` keeps only that stretch of the quick clip: everything before and after it is ripple-deleted on every unlocked track, In/Out are cleared and the quick clip is no longer linked to the sequence it was reframed from (another aspect is reframed from the kept stretch); one undo step "Use Clip Suggestion" → the `quickClip.state` reply plus `kept: {start, end}`. **Template from a reference** (0.4 F3, §5a): `quickClip.templateFromReference {path, aspect?="9:16", sensitivity?=50}` imports a reference video, makes it the quick clip as `quickClip.newFromMedia` does, cuts its picture at every scene change (`clip.sceneEditDetection`, `applyCuts`), puts beat markers on its sound clips (`markers.addBeats`; a sound that cannot be analysed only leaves `beatsNote`) and marks the sequence as a template (item metadata `CFA4 Quick Clip Template`), all in one undo step "Quick Clip Template" → the `quickClip.state` reply plus `template: {sequence, shots, beats, beatsNote}`. Nothing of the reference is analysed beyond its own cuts and beats, and its pictures stay in place until replaced. `quickClip.replaceShot {clip, path}` imports `path` and puts its picture into that shot of the template (a V1 clip of the quick clip: `clip.replaceFromBin`, the shot keeps its place and length; a linked shot is unlinked first so the reference's sound stays); one undo step "Quick Clip Template" → the state reply plus `replaced: {clip, short}` (`short` lists the shot when the new picture is shorter than it, as `clip.replaceFromBin` does). A clip outside V1 of the quick clip, a file without a picture or an unknown clip is refused with nothing changed. `quickClip.state` lists `template: {shots: [clip], count}` (null when the quick clip is not a template). **Quick Dub** (0.4 F4): `quickClip.dub {voice?, language?, original?: "lower|mute|keep"="lower", minPace?=1, maxPace?=1.15, captions?=true, dir?}` speaks the quick clip's speech again with a narration voice (`tts.voices`; no voice cloning), sentence by sentence. The transcript's words (transcribe first: `quickClip.captions` or `transcript.generate`) are grouped into sentences (a full stop, question or exclamation mark, a pause of 0.7 s or a change of speaker); a sentence's slot runs to the next sentence's start (the last one to the end of the quick clip). With `language` other than the transcript's, each sentence is translated with `translate.text` first; without a translation engine for the pair the command fails and nothing changes. The voice must speak the dub's language, else it is refused before anything changes. Each sentence becomes a narration clip (`tts.create`) on the quick mode's own audio track "Quick Dub" at the sentence's start, at the slowest pace in `minPace..maxPace` at which it fits its slot; one that does not fit even at `maxPace` ends with its slot (the file keeps the rest) and is listed in `overflow`. The original speech clips get a clip gain of -18 dB (`lower`), -96 dB (`mute`) or keep theirs (`keep`); the dub clips get the Dialogue audio type and Music/Ambience clips are ducked under them (`essentialSound.generateDucking`); with `captions` the quick mode's caption track is replaced by captions of the dubbed text in its current style. A second run replaces the dub track's clips. One undo step "Quick Dub" → the `quickClip.state` reply plus `dubbed: {track, voice, language, translated, original, segments: [{clip, start, slot, speechDuration, pace, text, source, translated, overflow}], overflow, skipped, captions}`. `quickClip.state` lists `dub: {track, voice, language, clips}` (null without a dub), `dubLanguages` (the target languages of the installed translation engines; empty: only the transcript's language) and `dubOriginal`. The dub track, voice and language are kept in the sequence's item metadata (`CFA4 Quick Clip Dub`, `CFA4 Quick Clip Dub Voice`, `CFA4 Quick Clip Dub Language`). **Variants** (1.0 F5): `quickClip.variants {variants: [{name?, hook?, cta?, voice?, language?, aspect?: "9:16|1:1|4:5|16:9"}], hookSeconds?=3, ctaSeconds?=3, original?: "lower|mute|keep"="lower", export?=true, exportPath?, preset?, start?=false, wait?}` makes one sequence per row (1–20 rows) from the quick clip: a copy (`sequence.autoReframe`'s reframed copy for another `aspect`) whose clips point at the same media, so only the differences are new. `hook` is a text layer at the start for `hookSeconds`, `cta` one at the end for `ctaSeconds` (at most 300 characters each); `voice` or `language` dubs that variant only, as `quickClip.dub` does. Every row is checked before anything is made: a voice of another language, or a language no installed translation model translates into, refuses the whole table with nothing changed. The variants are named "<quick clip> – <name or Variant N>", keep the quick clip's caption and dub tracks, are marked with the item metadata `CFA4 Quick Clip Variant Of` (the quick clip's id) and `CFA4 Quick Clip Variant` (the row), and are neither the quick clip nor a reframed copy that Social Deliverables or the aspect switch would reuse. One undo step "Quick Clip Variants"; with `export` each variant gets its own export-queue entry (`export.queue.add`). → the `quickClip.state` reply plus `made: [{sequence, name, row, texts: {hook?, cta?}, dubbed}]` and `queued`; `quickClip.state` lists `variants: [{sequence, name, row}]`. **Reveals and stickers** (1.0 F2): `quickClip.reveal {preset?: "wordByWord|typewriter|pop|scramble|none"="wordByWord", clips?: [id], onBeat?=true, duration?}` gives the quick clip's text clips (all, or `clips`) the Text Animator of the preset (`graphics.textAnimator.*`; `pop` is Glitch Pop, `none` takes it off), its `delay` the time from the clip's start to the first beat marker inside it (0 without one, or with `onBeat: false`). Without beat markers the quick clip's first Music clip gets them first (`markers.addBeats`); no music, or a sound that cannot be analysed, only leaves `beatsNote`. One undo step "Quick Clip Reveal" → the state reply plus `revealed: {preset, onBeat, beats, beatsNote, clips: [{clip, delay, beat}]}`; no text, an unknown preset or clip, or a `duration` outside 0–60 s is refused with nothing changed. `quickClip.sticker {text, style?: "badge|bubble|outline"="badge", position?: "center|top|bottom"="center", time?, seconds?=3, reveal?="pop"}` adds a text clip at `time` (else the playhead) with one line of at most 40 characters: `badge` dark text on a yellow rounded background, `bubble` on a white round one, `outline` white with a black stroke (the text layer's own background and stroke: no image, icon or font is added), revealed with `reveal`; one undo step "Quick Clip Sticker" → the state reply plus `sticker: {clip, text, style, position, reveal}`. `quickClip.state` lists `reveals` and `stickerStyles`.

**Marker ranges**: `export.queue.addFromMarkers {markers?, sequence?, …export.queue.add params}` queues one export per range the sequence markers describe: a range marker (with a duration) is one range, point markers are zone starts that end at the next point marker (the last at the end of the sequence). `markers` keeps only markers whose colour name or name matches (case-insensitive). `ranges` and `range` are refused; no match is an error. Returns the `export.queue.add` result.

**Captions as titles**: `captions.importAsTitles {path, offsetTime|offsetSeconds|offsetFrame|offsetTimecode?, track?, size?, font?, fontStyle?, position?, box?}` reads a caption file (any format `captions.import` reads) and places each cue as a `graphics.newText` clip at the cue time, as long as the cue, in one undo step. Inline markup is stripped; cues without text or duration are skipped and counted. `track` is the video track index of `graphics.newText`. No caption track is touched. Returns `{clips, cues, skipped, warnings}`.

**Content packs** (`crates/pack`, `crates/engine/src/pack.rs`): `pack.extract {archive, dest, sha256?}` unpacks a zip of recipes, styles or sound effects into the new folder `dest` (refused if it exists; the archive must be a regular file, no symbolic link) → `{dest, files, bytes, sha256}`. Entry names must be plain relative paths; links, duplicate names, encrypted entries and archives over the limits (64 MiB, 2 000 entries, 32 MiB a file, 256 MiB in all) are refused with a `PACK_*` code and nothing is left behind; `sha256` makes the archive's hash a condition. Nothing is run. Load the folder afterwards with `recipe.loadDir`, `style.loadDir` or `sfx.loadDir`, which check each file's licence and hash.

**Recipes** (F5, `crates/engine/src/recipes.rs`; recipes are `cfa4-recipe` data, schema 2 since J-4: preset easings, custom handles, anchor, shutter angle and curved paths, see `crates/recipe/README.md`; the library is a folder of `*.json`): `recipe.loadDir {path}` replaces the library with the folder's recipes (no symbolic link; a bad file is reported, the rest loads; a failed load keeps the old library) → `{accepted, rejected: [{file, code, message}], recipes}`. `recipe.search {query?, category?, tag?, origin? (own, imported, user_made), property? (a family such as `position`, or one property such as `position_x`), target? (a slot name), ids? (only these recipes; an empty list is none), limit?}` lists the recipes that may be offered (an empty query lists all by name) → `{recipes: [{id, name, category, summary, tags, duration, version, status, parameters, slots, incompatible, origin, properties}], categories, tags, origins, motions, total}`; `incompatible` is null, or why this CFA4 cannot apply the recipe (its `compat` record, J-6; such a recipe is listed and previewed but `recipe.apply` refuses it); free text also finds the property names and the slot names. `recipe.get {recipe}` → `{recipe, version, status, contentHash, slots}`. `recipe.curves {recipe | source, params?, samples?=60 (2–480)}` → sampled native curves per slot and property (`{slot, property, unit, min, max, keys, points}`, times in ticks, opacity and scale in %), computed with the render's own keyframe evaluation; `source` is recipe text checked like an import and stored nowhere. `recipe.apply {recipe, params?, clips? (default: the selection), bind? {slot: clip}, time?}` writes the recipe as the clips' own keyframes (position, scale, rotation on Motion, opacity on Opacity, blur on Gaussian Blur; easing mapped as in `crates/motion/README.md`), in one undo step; the recipe starts at `time` (default: the first bound clip's start); keyframes the clip already has outside the recipe's time range always stay, and keyframes inside it are protected (J-1): without `replace: true` the call is refused with the count and nothing changes; an unknown or out-of-range parameter, too few clips for the recipe's slots or a value the native parameter cannot take refuses the whole call and changes nothing. Returns `{recipe, applied: [{slot, clip, keyframes}], origin}`. `recipe.applyTransition {recipe, from, to, align?="center", params?, style?, replace?}` (F6a) lays a recipe of the `transition` category over an edit: its slots are `from` (the clip that ends) and `to` (the clip that starts); the clips must touch or overlap, and `to` must start after `from` starts and end after it ends. `align` puts the recipe's window centred on the middle of the shared edit, starting at it (`start`) or ending at it (`end`). A key outside a clip's own range is cut off, with a linear boundary key at the clip edge, so each clip gets only the part of the animation it shows (a clip left with no part of the curve is not written to). `style` and `replace` work as in `recipe.apply` (a style's tokens fill the parameters you did not give; keyframes already inside the window need `replace: true`). One undo step; a refused call changes nothing. Returns as `recipe.apply`. A shipped library of six own-work transitions is in `recipes/transitions/` (load it with `recipe.loadDir`).

**Styles** (F6c, `crates/engine/src/styles.rs`; the format is `cfa4-style`, see `crates/style/README.md`): a style is a folder with a `STYLE.md` (header: `name`, `summary`, `license`, `roles`, `motifs`, `tokens`; then prose) whose SHA-256 identity covers every file. `style.loadDir {path}` replaces the library with the folder's styles (no symbolic link; a style with no name or a licence that is not on the open list is rejected, the rest loads; a failed load keeps the old library) → `{accepted: [{id, name, summary, hash, license, roles, motifs, tokens, diagnostics}], rejected: [{folder, message}], styles}`. `style.list` → `{styles, total}`. `style.get {style}` (`id` or `id@hash`; a hash that is not the loaded style's is refused) → the summary plus `tokens`, `prose` and `diagnostics` (`{line, message}`: a bad header field is left out and listed, reading never fails). `style.resolveTaste {source | path}` reads a project's `TASTE.md` (`extends: id@hash`, own `tokens`) → `{extends, status: none|found|missing|changed, style, tokens (the project's win), params: {recipe-id: {parameter: value}}, notes, prose, diagnostics}`; a changed style gives no tokens. `recipe.apply` takes `style` (`id` or `id@hash`): its tokens `recipe-id.parameter` fill the parameters the call did not give; a token for a parameter the recipe lacks or a value out of its range is dropped and listed in `styleNotes`; explicit `params` win. A shipped set of three own-work styles is in `styles/`.

**Production gate** (F8, `crates/engine/src/gate.rs`; the state machine is `cfa4-gate`, see `crates/gate/README.md`): the production state is stored as JSON in the active sequence item's `gate.production` metadata (saved with the project, undoable). `gate.get` → `{stages: [{stage, state, needsTack, signals}], rules, artifacts, beatGrid, approval: {ready, warnings|reason}}` (seven stages REF…FINAL; states NOT_STARTED, READY, RUNNING, WAITING_FOR_MEDIA, PASS, PASS_WITH_WARNINGS, BLOCKED, REVIEW_PENDING, REVIEW_PASS, REVIEW_FAIL, NOT_APPLICABLE). `gate.setArtifact {stage, id, sha256}` → `{id, revision, stage}` (a changed hash bumps the revision and voids every older result of that and later stages). `gate.run {rule, verdict: PASS|WARN|BLOCK|REVIEW, note?}` (a measured rule never answers REVIEW, a subjective one only REVIEW; a rule in OBSERVE mode stores BLOCK as a WARN) → `{run, production}`. `gate.measure {rule?}` (G-7, OBSERVE mode: runs the measured checks `clips.tempo_distribution`, `clips.slideshow_risk`, `keyframes.repeated_variant` over the enabled video clips of the active sequence and records each as a run; a rule whose stage is not reached yet is reported as `skipped` with the reason) → `{shots, results: [{rule, verdict, note, run}|{rule, skipped}]}`. `gate.mediaMissing {stage, missing?}` (WAITING_FOR_MEDIA, never a pass). `gate.beatGrid {beats: [ticks]}`. The person's decisions are `human_only` (R5.12, ADR 0017; the owner approved them on 2026-12-14): `gate.review {stage, reviewer, pass, note?, at?}` (needs every machine rule of the stage answered and none blocking; voided when an artefact changes), `gate.promote {rule}` (OBSERVE → ENFORCE), `gate.notApplicable {stage, justification}`. The shared entry point (control channel, CLI, MCP) refuses them with `HUMAN_ONLY_REFUSED`; the GUI's confirmation dialog (Production Board) is the only caller. FINAL can never be not applicable for the approval hand-off.

**Sound effects** (F7, `crates/engine/src/sfx.rs`; the format is `cfa4-sfx`, see `crates/sfx/README.md`): no sound ships with CFA4. A catalogue is a folder with an `sfx.json` (`schema_version` 1, `name`, `entries: [{id, name, tags, file, sha256, license: {spdx, source, attribution?}}]`) and the sound files it lists. `sfx.loadDir {path}` replaces the catalogue (no symbolic link; an entry whose file is missing, outside the folder, a symbolic link or does not match its `sha256`, whose licence is not on the open list, or whose licence asks for a credit (MIT, Apache-2.0, BSD-3-Clause, CC-BY-4.0) and has no `attribution`, is rejected with the reason and the rest loads; a failed load keeps the old catalogue) → `{name, sounds, rejected: [{id, reason}]}`. `sfx.search {query?, tag?, limit?}` → `{sounds: [{id, name, tags, license}], total}`. `sfx.get {sfx}` → the row plus `sha256` and `file`. `sfx.place {sfx, time|frame|seconds?, audioTrack?}` checks the hash again, imports the file, records `sfx.id`, `sfx.license`, `sfx.source` and `sfx.attribution` on the project item and places it on an audio track, one undo step → `{sfx, item, clips, license}`. `sfx.attribution` → `{sounds: [{sfx, license, source, attribution}], credits: [str]}` for the sounds in the project.

**Calibration noise**: `qc.generateCalibrationNoise {path.wav, rate?=48000|96000, channels?=2 (1–64), seconds?=20 (>0, ≤600), overwrite?=false}` writes the SMPTE ST 2095-1 band-limited pink noise (about -21.5 dBFS RMS, the same on every channel) as a 24-bit PCM WAV file (WAVE_FORMAT_EXTENSIBLE above two channels); the length is rounded up to whole generator periods. The file may not exceed 256 MiB; an existing file needs `overwrite`. The project is not changed and nothing is imported.

**Contact sheet**: `qc.contactSheet {sequence?|item?, frames?=12 (1–64), columns?=4 (1–16), thumb?=160 (16–640 px), path?}` writes a PNG contact sheet of `frames` evenly spaced frames (the middle of each equal part) of the sequence (default: the active one) or a clip item, drawn by the same code as the QC report sheet. `path` must end in `.png`; the default is `<name>.ContactSheet.png` next to the saved project. Changes nothing in the project. Returns `{path, width, height, columns, frames: [{frame, time}]}`.

**YouTube chapter list** (Kdenlive plan KDN-15): `markers.youtubeChapters {sequence?}` builds the chapter list YouTube reads from a video description out of the sequence's Chapter markers: one `M:SS Title` line each (`H:MM:SS` from one hour on; an empty title becomes `Chapter <n>`), in time order, seconds rounded down. Other marker kinds are ignored; no Chapter markers is an error. YouTube's rules (first chapter at 0:00, at least 3 chapters, each at least 10 s) come back as `warnings`, not errors. Changes nothing in the project. Returns `{text, chapters, warnings: [str]}`.

**Import the render**: `export.queue.add … "import": true` (default `false`) adds the finished output file to the Project panel (`file.import`) when its queue item is done. Only a single file is imported; a folder output (image sequence, DCP, IMF) or a missing file is left alone and a toast says so. A failed import never changes the item's render state. The queue list shows `import` and the project item ids in `imported`.

**Pause and resume a render** (KDN-61): `export.queue.pause {"id"?}` holds an encoding export between batches and `export.queue.resume {"id"?}` lets it continue; with no `id` every encoding export is affected (`changed` lists the ids). Only formats written batch by batch can pause (a named item of another format, or one that is not encoding, is an error; without an `id` those are skipped). Cancelling a paused export stops it. The queue list shows `paused`.
**Project archive** (KDN-45): `file.projectManager … "archive": "zip"|"tar"` also packs the finished folder into one archive, `<destination>.zip|.tar` next to it or at `archivePath` (which may not lie inside the destination; an existing archive needs `overwrite`). Zip entries are stored, not deflated (project media is already compressed), UTF-8 named, and use ZIP64 wherever a size, offset or the entry count needs it; tar is POSIX ustar (GNU base-256 sizes past 8 GiB). Symbolic links are skipped, never followed. The archive is written as `<name>.part` and renamed when complete, so a cancel or error leaves no half archive. A dry run reports the archive path and writes nothing.

**Moving clips**: `timeline.move {moves: [{clip, track, time}], insert?, linked?}` → `{moved: [clip ids]}`.
With Linked Selection on (the default; `linked` overrides the toggle for one call) the linked
partners of a listed clip that are not listed themselves move by the same time offset and stay on
their own tracks, so picture and sound stay in sync. Like a listed clip, a partner overwrites
what is at its destination (or inserts, with `insert`). A partner on a locked track stays where it
is, and so does one whose position would not change (the listed clip only changed track). `moved`
lists every clip that moved, partners included. No clip is moved before the sequence
start: if one would be, all clips of the call land later by the same amount (their spacing is
kept). A `time` beyond the representable range is an "invalid parameters" error. The timeline
panel's drag passes `linked: false`, because it already lists exactly the clips it moves. With
`copy: true` (Option-drag in the timeline) the clips stay where they are and copies land at the
destinations instead (linked partners are copied too, unless `linked: false`); the result lists
the new clips as `copied`, they are selected, and copies of linked clips are linked to each other.

**Trim mode** (`crates/engine/src/trim.rs`): `trim.selectEditPoint` / `trim.selectNearest` enter trim
mode (the Program monitor becomes the Trim Monitor, ids `trimMonitor.*`); `trim.monitor` returns what
it shows. With Linked Selection on, selecting an edge includes its unlocked linked partners, even
on untargeted tracks; `add: true` (Shift-click) toggles the group. Regular/ripple trims select the
corresponding In/Out edges. Rolls include only matching linked cuts at the same time, leaving split
audio cuts separate. Each linked group moves once and shares its tightest trim limit; turning
Linked Selection off allows individual edges to be selected and edited.
Dynamic trimming takes an explicit clock (seconds) so it is deterministic: `trim.shuttle
{direction, slow?, speed?, clock}` (J/L; `speed` is a jog/shuttle ring position's speed, set
outright up to 8× instead of doubling), `trim.tick {clock}`, `trim.shuttleStop {clock?}` (K, one undo step),
`trim.cancelDynamic` (Esc), `trim.playAround {clock, loop?}` (Space / Shift+K).

**Replace With Clip**: `clip.replaceFromSource`, `clip.replaceFromSourceMatchFrame` and
`clip.replaceFromBin {clips?, item?, keepSourceIn?}` swap the media of the clips and return
`{clips: [ids], item, short: [{clip, shortByFrames}]}`. `short` lists the replaced clips that now
run past the end of their media (the renderer holds the last frame there) with the number of
sequence frames that have no media, at most the clip's length; it is empty when the new media
covers every clip. The edit is the same either way. From Bin starts each clip at the new item's In point; with
`keepSourceIn: true` each clip keeps its own source In instead. A subclip that restricts trims has
no media outside its range, so there a kept In is moved to the subclip's first or last frame, and
the result's `sourceInClamped: [ids]` (present with `keepSourceIn`) names the clips it was moved for.

**LUT library, HaldCLUT, ASC CDL and baking** (`crates/engine/src/grade_exchange.rs`):
`lut.folder {refresh?, wait?}` (the LUTs of the user folder, setting `color.lutFolder`: `{folder, scanning, luts: [{path, name, format}]}`; it is read on a background thread, at most 500 files, three folders deep),
`lut.exportHald {path, level?: 2–16 = 8, bitDepth?: 8|16 = 16}` (identity HaldCLUT PNG; a graded one is imported with `lut.import`, which takes `.png` too),
`lut.bakeGrade {clip?, path, size?: 33|65 = 33, time?}` (the clip's per-pixel colour effects — Lumetri's non-spatial parts, ASC CDL, Tint — as a `.cube` or `.clf`; the answer's `skipped: [{effect, reason}]` names what is not in it: `not_color`, `mask`, `keyframes` (the value at `time` is used), `vignette`, `sharpen`, `hsl_denoise`, `hsl_blur`, `hsl_show_mask`. Sequence and adjustment-layer effects are not baked; an HDR sequence is baked at the default HDR White),
`cdl.read {path}`, `cdl.import {clip?, path, index? | id?}` (`.cc`, `.ccc`, `.cdl`, into the clip's `asc_cdl` effect; one undo step; values outside the effect's ranges are an error), `cdl.export {clip?, path, time?}`.

**Colour** (`crates/engine/src/color.rs`): `sequence.colorSettings {workingSpace: rec709|rec2100-pq|
rec2100-hlg, wideGamut, autoToneMap}`, `clip.interpretFootage {items?, colorSpace?: auto|<id>, pixelAspect?: [num, den]|file, auroDecoding?: bool}`
(`auroDecoding: false` plays an Auro-3D carrier as its own channels, #323),
`color.spaces`, `media.colorInfo {item}` (its `suggestion` is `null` or `{colorSpace, label, source, gamma, primaries}` from the camera's recording metadata, today Sony `NonRealTimeMeta`; accept it with `clip.interpretFootage {colorSpace}`), `media.auroInfo {item}` (`{carrier, decoding, audio}`); LUTs: `lut.import {path (cube, 3dl, clf or HaldCLUT png), name?, inputSpace?, outputSpace?, kind?}` (colour space ids and `technical`/`creative`; importing the same file again updates what is given), `lut.list` (each entry with `inputSpace`, `outputSpace`, `kind`, `null` when unknown),
`lut.remove {id}`, `lut.export {lut, path, format?}` (cube, 3dl or clf), `lut.checkProfile {path, profile?}` (checks a `.clf` file against the SMPTE ST 2136-10 broadcast profiles, `Live_Broadcast_LUT33` / `Live_Broadcast_LUT65` / `Live_Broadcast_Advanced`, or the one it declares; answers `{path, profile, conforms, findings[{severity, message}]}` and changes nothing), `lumetri.setInputLut` / `lumetri.setLook
{clip?, lut: lib:<id>|builtin:<id>|"", path?, inputSpace?, outputSpace?, kind?}`, `lumetri.setSection {clip?, section, on?}`,
`lumetri.applyMatch {clip?, referenceTime|referenceFrame|referenceTimecode, faceDetection?}`. Without
params the menu entries open dialogs (ids `colorDialog.space.<id>`, `colorDialog.working.<id>`,
`colorDialog.wideGamut`, `colorDialog.autoToneMap`, `colorDialog.ok|cancel`). Lumetri panel ids:
`lumetri.input_lut`, `lumetri.look_lut`, `lumetri.switch.<section>`, `lumetri.section.<section>`,
`lumetri.match.*`; HDR scopes: `scopes.hdrWaveform`. `file.exportMedia {sdr: true}` exports an HDR
sequence as tone-mapped SDR.

**Keyboard shortcuts** (`crates/engine/src/shortcuts.rs`): `shortcuts.list {query?, panel?}`,
`shortcuts.get`, `shortcuts.set {command, keys, panel?, add?, keepConflicts?}`, `shortcuts.clear`,
`shortcuts.undo` / `shortcuts.redo`, `shortcuts.conflicts`, `shortcuts.forKey {key}`,
`shortcuts.resolve {keys, panel?}`, `shortcuts.presets`, `shortcuts.loadPreset` / `savePreset` /
`deletePreset {name}`, `shortcuts.export` / `import {path}`, `shortcuts.audit`,
`shortcuts.keyboard {mods?, panel?}` (the editor's keyboard: per key the application and panel
command with exactly those modifiers), `shortcuts.beginEditing` / `endEditing` / `cancelEditing`
(an editor dialog in another process: Cancel restores the set it opened with) and
`shortcuts.registerExternal {commands: [{id, label, menu?, shortcut?}]}` (a frontend's own
commands, such as the Qt GUI's tools and transport, so they can be listed and bound). Keys use `Cmd` (Ctrl on
Linux), `Ctrl` (the same Control key on Linux; a `Ctrl` chord folds into `Cmd` and conflicts are reported), `Alt`, `Shift`. The dialog
(Edit ▸ Keyboard Shortcuts…, Ctrl+Alt+K) uses ids
`shortcuts.*` (`shortcuts.key.K`, `shortcuts.cell.<command>`, `shortcuts.ok`, …).

## MCP
`cfa4-cli mcp` serves MCP on stdio: headless (in-process session; `--demo` / `--project p.fcproj`)
or `--bridge 127.0.0.1:9876` to drive the running app. Tools: `command_list`, `command_run`,
`command_batch`, `doc_inspect`, `render_preview`, `project_inspect`, `sequence_inspect`, `media_import`,
`render_frame`, `ui_inspect`, `ui_elements`, `ui_click`, `ui_drag`, `ui_key`, `ui_type`, `ui_screenshot`,
`ui_control`; resources `cfa4://document` and `cfa4://commands`. `.mcp.json` registers both.
The bridge drives the Qt 6 GUI (`cfa4-qt --control <port>`) the same way.
Annotations, argument checking, errors and export progress / cancellation:
[agents.md § Conventions](agents.md#conventions).

Time is in ticks (254 016 000 000 per second); commands also accept `seconds`, `frame` or `timecode`.

## Panel docking commands

`ui.menu.invoke` and `engine.execute` route these frontend commands:

| Command | Parameters | Result |
| --- | --- | --- |
| `window.floatPanel` | `{panel?, rect?: [x,y,width,height]}` | Move an existing panel into a floating group. Omitted panel uses the focused panel; omitted rect uses a centered 420×320 group. |
| `window.dockPanel` | `{panel?, anchor?, zone?: "center"\|"left"\|"right"\|"top"\|"bottom", before?}` | Move into the anchor's tab group or a side split; `before` names an existing destination tab for precise ordering. Floating destinations accept tabs only. Without `anchor`, a side `zone` docks the panel along that edge of the whole workspace, at a quarter of its width or height. |
| `window.closePanel` | `{panel?}` | Close a docked or floating panel without closing its project documents. |

Invalid source/target identities and non-finite or out-of-range geometry return an error with
the layout unchanged. `ui.inspect.ui.floating` reports floating groups and their logical-point
rectangles. `panel.drag.<Panel>` locates each panel's header grip; `panel.float.<index>.move`
and `.resize` locate floating geometry handles. Named workspace saves include these groups.

`window.dockAction` accepts `{action}` using the shared docking action's JSON form. It
covers tab moves and ordering, split and floating geometry, activation, and closing.
For example, `{"action":{"ResizeSplit":{"path":[],"size":{"FixedFirst":360}}}}`
resizes the root split; path entries use `false` for the first child and `true` for
the second. `{"action":{"MoveFloating":{"panel":"Info","rect":[45,65,420,320]}}}`
repositions and resizes the floating group containing Info. Invalid actions leave the
layout unchanged. Pointer gestures dispatch through this same catalog command.

## Control surfaces (`surface.*`)

`PROTOCOL` stays 1. A server that can list devices adds `"surface"` to `hello.features`; the
monitor adds `surfaceMonitor` and Learn adds `surfaceLearn`. The Qt GUI calls these as methods
on `cfa4-cli serve` (the same names are engine commands, so `engine.execute` reaches them too).
The field-by-field contract is
[`docs/plans/CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md).
An error reply may add `"code"` next to `"error"` (`invalid_params`, `alsa_unavailable`,
`learn_busy`, `learn_idle`, `permission_denied`, `overload`, `internal`).

| Method | Params | Result |
|---|---|---|
| `surface.devices` | `{}` | `{enabled, devices: [{device, name, protocol, state, enabled, profile, error?}], problems}` |
| `surface.monitor` | `{enabled, device?, filter?: {clock?, sense?, mtc?}}` | `{enabled}`. Events `surfaceMonitor` at most 20 Hz. Clock, Active Sensing and MTC are left out unless the filter asks |
| `surface.learn` | `{target?: {command, params?}, device?, firstMs?, silenceMs?}` | `{state: "learning"}`. One Learn at a time (`learn_busy`). First-message wait defaults to 7 s, silence to 1.5 s; both are preferences (`controlSurfaces.learnFirstMs`, `learnSilenceMs`) |
| `surface.learnCancel` | `{}` | `{state: "cancelled"}`, also when Learn is idle |
| `surface.learnConfirm` | `{accept: bool}` | `{state: "confirmed", device, control, mode, encoding?, command, params}` or `{state: "rejected"}` |
| `surface.inject` | `{device, input, raw?}` | `{seq}`. Same mapping as a device. Events follow on the session loop |
| `surface.clock` | `{time: ticks, playing, speed, monitor: "program"\|"source"\|"trim", strips?: {name: 0..1}}` | `{}`. A clock older than 500 ms is not valid (`surface.state` `clockValid`). `strips` are the mixer strip positions (`A1`, `Mix`…) the feedback shows on faders and rings; `surface.state` `midiOut` (`sent`, `dropped`, `offline`, `errors`) counts what `serve` handed to the ALSA sequencer (absent while no MIDI controller has an assignment); `surface.state` `feedback` counts `produced` feedback and lists `unsupported` targets (also in `surface.audit` as `feedback_unsupported`) |
| `surface.enable` | `{device, enabled}` | `{device, enabled}`. `enabled: true` clears a reader that stopped after five faults |
| `surface.state` | `{device?}` | `{learn, devices: [{device, state, received, dispatched, coalesced, stalls, gaps, errors}], kernelDropped, clockValid}` |
| `surface.audit` | `{device?}` | `[{device, control, problem, detail}]` |
| `surface.saveProfile` | `{device, name}` | `{name}`. Saves the device's assignments as a named user profile (`Control Surfaces/profiles/<name>.json`, name 1-64 letters, digits, space, `-_.`). A profile of a newer CFA4 is read-only: `profile_readonly` |
| `surface.deleteProfile` | `{name}` | `{deleted}` |
| `surface.export` / `surface.import` | `{name, path}` / `{path, name?}` | `{path}` / `{name}`. Import checks the file like an active profile; a taken name becomes `name 2`, `name 3` and the old profile is not touched; a damaged or newer file is refused (`profile_invalid`, `profile_readonly`) |
| `surface.begin` / `surface.end` / `surface.cancelEditing` | `{device}` | `{editing}`; `end` also `{changed, canUndo, canRedo}`; `not_editing` without a session. `end` records one undo step, `cancelEditing` puts the assignments back |
| `surface.undo` / `surface.redo` | `{device}` | `{changed, bindings, canUndo, canRedo}`. Own stack (100 steps per device), not the project's undo |
| `surface.bank` | `{device, bank}` or `{device, step}` | `{bank, banks}`; `banks` comes from the device's active profile (1 when it names none) |
| `surface.profile.warnings` | `{}` | `{devices: [{device, warnings}]}` for assignments this version cannot read |
| `surface.feedback.test` | `{target: {type: "tally", index}, value: {type: "tally", value: {program?, preview?, aux?}}, device?, led?}` | `{feedback, dominant, led, output}`: the tally feedback the engine would send and what the device's LED shows, without hardware (READY-V4.2). `led` (`"color"` or `"onOff"`) overrides the LED the device's active profile names in `feedback.tally.led` (default on/off). Colour LED: program red, preview green, aux yellow, none off; on/off LED: on for program only; program beats preview beats aux. Only tally can be tested yet; sending to devices is not implemented |
| `surface.gesture.sample` (`target`) | `target?: {kind: "mediaAsset", path} \| {kind: "timelineClip", clip} \| {kind: "keyframe", clip, effect, param, mask?, mediaTime} \| {kind: "trackKeyframe", strip, lane, time} \| {kind: "transition", transition} \| {kind: "caption", caption} \| {kind: "effect", effect} \| {kind: "projectItem", item} \| {kind: "appliedEffect", clip, index, effect}` | The object under the pointer at the first press of a gesture (plan §12). It only fills a parameter the binding does not set (`path` / `paths` for the Media Browser commands, `clips` / `clip` for `effects.apply` / `effects.remove`; a `keyframe` gives its `clip` there too). MG8 (`CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`, decisions 4, 5, 9): `effect` is an index (at most 4096) or an effect id; `param`, `strip`, `lane` are at most 64 bytes of `[A-Za-z0-9_.-]`; `mask` is at most 4096; times are below 2^62; a keyframe target with an unknown or missing field is an error. Qt sends no timeline time for a `keyframe`: the engine finds the key in the project (speed, reverse; none for a frame hold) and checks that a `trackKeyframe` lane has a key at `time`. `playhead.set` without `time` / `frame` / `seconds` / `timecode` takes that time; without a valid key nothing is sent, the reply's feedback is `{status: "noTarget", reason: "No keyframe under the pointer"}` and `hudFrame.error` names it. MG9 (`CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`, decisions 3–6, 11): `transition` and `caption` are ids (unsigned integers), `effect` is a catalog effect id of at most 64 bytes of `[A-Za-z0-9_.-]` (an Effects tree effect or transition row); an unknown or missing field is an error. The engine finds the timeline start of a transition, a caption and a `timelineClip` (a title is a graphic clip, an audio asset an audio-track clip), and `playhead.set` without a position takes it; with no target that gives a time (nothing, a media asset, an effect, or the object is gone) nothing is sent and the reason is `"Nothing to jump to under the pointer"` (a missing key keeps `"No keyframe under the pointer"`). An `effect` fills `effects.apply`'s `effect` when the binding has none; the clips come from the selection. `effects.apply` without an `effect` and without a known catalog effect under the pointer sends nothing, reason `"No effect under the pointer"`, except over a clip or a key on a clip (MG5 / MG8: the clip is filled and the command reports what it lacks). MG10 (`CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`, decisions 2, 3, 8): `projectItem` is a Project panel item id (an unsigned integer; a row of the List or Icon view or a Freeform card, on the main panel or a bin tab); an unknown or missing field is an error, and Qt sends no type, path or time. The engine checks that the project has the item (a bin id or a deleted item is not one). It fills `source.open`'s `item` when the binding names neither an `item` nor a `clip`; without a project item that is there nothing is sent, reason `"No project item under the pointer"`. `playhead.set` over a project item has no time (`"Nothing to jump to under the pointer"`). `source.open` is a targeted V-19 command since MG10 (`commandRules.targeted`). MG11 (`CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`, decisions 4, 5, 10, 11): the Text panel's Captions list sends `caption` (an id) and its Graphics list `timelineClip` (the clip's id), both with the existing meaning (`playhead.set` without a position jumps to the caption's or the clip's start); the Transcript tab, the header row, empty space and a cell being edited send no target. `appliedEffect` is an effect applied to a clip, from an Effect Controls header: `clip` is the clip's id (an unsigned integer), `index` the effect's index on it (at most 4096), `effect` its effect id (at most 64 bytes of `[A-Za-z0-9_.-]`) as a guard; an unknown or missing field is an error. The engine marks it known only when the clip is in the active sequence, the index exists and the effect there has the same id. `effects.toggleEnabled` without `clip` / `clips` takes `clip` and, when the binding names no `index`, `indices`, `effect` or `all`, `index` from it; without a known applied effect nothing is sent, reason `"No applied effect under the pointer"`. No other command takes anything from an applied effect (`effects.remove` gets no index). `effects.toggleEnabled` is a targeted V-19 command since MG11 (`commandRules.targeted`: 10 targeted, 5 free). Any other `kind` is an error |

Events: `surfaceAction` `{command, params, device, control, seq}`, `surfaceLearn` `{state, device?, count?, captured?, conflict?}`, `surfaceMonitor`, `surfaceDisconnected` `{device}` (a device went away or was switched off; its held buttons are released), `surfaceError` `{device?, code, error}` (the same text at most once a second).

Learn states: `learning`, `capturing`, `pending`, `conflict`, `timeout`, `confirmed`, `rejected`, `cancelled`. A binding is stored by the GUI only after confirm; OK writes preferences and the schema-checked file `active-<device>.json` under `$XDG_DATA_HOME/cfa4/Control Surfaces/`.

Trigger inputs are not dropped when the lane is full (the reader waits and `stalls` grows). Continuous values keep the last one (`coalesced`). The lane starts at 256. The final size is not measured yet (N-08).

### Shipped lumas and creative-look LUTs

CC0 data from the Kdenlive set (plan KDN-21), embedded in the binary, with attribution in `ATTRIBUTION.md`.
`lut.list` now also returns four creative looks as `builtin:cc0-blue-tint`, `builtin:cc0-cinematic`,
`builtin:cc0-green-tint` and `builtin:cc0-teal-orange` (usable with `lumetri.setLook`, never offered as
camera input conversions). The Gradient Wipe transition has a `luma` choice parameter: 0 is the built-in
diagonal gradient, 1–18 are the shipped greyscale masks of `assets/lumas/PAL/` (Bi Linear X/Y, Burst,
Checkerboard Small, Clock, Cloud, Curtain, Horizontal Blinds, Linear X/Y, Radial, Radial Bars, Spiral,
Spiral2, Square, Square2, Square2 Bars, Symmetric Clock), set with `effects.setParam` like any choice.
The luma set adds 7.2 MB and the four LUTs 2.1 MB to the source tree and the release package.

### Project check

`project.check` (File ▸ Check Project…, params `{"maxEffects":n=8}`) is a read-only health report on the open
project, built from the project model and changing nothing. Findings carry `section`, `kind`, `item`, `clip`,
`sequence` and `message`: `missing` (`missing`, `offline`, `proxyMissing`), `integrity` (`danglingClip`,
`unknownEffect`, `pastMediaEnd`, `unusedMedia`) and `performance` (`noProxy` for 4K media without a proxy,
`heavyClip`). The result also has `counts` per kind, per-sequence `sequences` statistics and `ok`, which is false
when media is missing or the integrity section finds damage (unused media is advice only).

### Accounts and Secret Broker (metadata-only)

Linux-only control-protocol namespace backed by `cfa4-secret-broker` (CFA4-ACCOUNT-001 §6, D-SB1, D-SB4, D-5).
The engine (`cfa4-cli`) connects strictly as `ClientRole::Metadata` over the broker's `0600` Unix-domain socket
(`$CFA4_SECRET_BROKER_SOCKET` or `$XDG_RUNTIME_DIR/cfa4/secret-broker.sock`) and **never** receives, requests,
or forwards any raw secret value (token or passphrase). When the broker is unavailable, every command returns
deterministic `"code": "no_secret_store"` metadata with no fallback secret store (D-5).

- `account.status` `{}` — broker and vault state:
  `{"available": bool, "code": "ok"|"no_secret_store"|..., "unlocked": bool, "locked": bool, "vaultExists": bool, "entryCount": n|null, "idleLockSecs": n|null, "backend": "cfa4-secret-broker", "role": "metadata"|"helper"|null, "hardeningAvailable": bool, "error"?: string}`.
- `account.list` `{}` — stored account/secret metadata list (0 secret values):
  `{"available": bool, "code": "ok"|"vault_locked"|"no_secret_store"|..., "items": [{"id", "provider", "label", "version", "scopes", "createdAt", "updatedAt", "expiresAt"}], "error"?: string}`.
- `account.audit` `{"limit"?: n=100}` (clamped `1..=1024`) — recent value-less audit log records:
  `{"available": bool, "code": "ok"|"no_secret_store"|..., "entries": [{"timestamp", "op", "key", "callerPid", "callerUid", "callerExeSha256", "outcome", "detail"}], "error"?: string}`.
- `account.lock` `{}` — immediately lock the broker vault and zeroize decrypted memory:
  `{"available": bool, "code": "ok"|"no_secret_store"|..., "locked": true, "error"?: string}`.

## Capture devices (`io.*`)

`PROTOCOL` stays 1. These methods on `cfa4-cli serve` (`apps/cfa4-cli/src/serve_io.rs`, CFA4-DECKLINK-001
F1a.9) drive the capture HAL of `cfa4-capture`. Until the vendor providers arrive (F1b) the only
provider is the mock device `mock0`. `device` is the persistent device name; every parameter is
checked, and a wrong one is an error reply.

| Method | Params | Result |
|---|---|---|
| `io.providers` | `{}` | `[{kind, available}]` |
| `io.devices.list` | `{}` | `{devices: [DeviceInfo], events: [DeviceEvent]}` |
| `io.device.status` | `{device}` | `{device, open, started, stats?}` |
| `io.input.open` | `{device, format?}` | `{open: true}`; `format` defaults to `yuv10V210` |
| `io.input.close` | `{device}` | `{open: false}` |
| `io.capture.start` | `{device, pull?}` | `{started, pulled, firstSeq, lastSeq, stats}`; `pull` (0 to 10 000) takes that many frames at once |
| `io.capture.stop` | `{device}` | `{started: false, stats}` |
