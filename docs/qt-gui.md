# CFA4 Qt 6 GUI

The Qt 6 GUI (`python/cfa4_qt/`, PySide6) is the CFA4 editor frontend that replaces the egui
editor. The Rust engine stays: the GUI starts it as a child process (`cfa4-cli serve`) and
drives it with engine commands. Decision record: `docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md`.
Point-by-point parity with egui (the condition for deleting egui): [`qt-parity.md`](qt-parity.md).

## Running it

The Qt GUI and the engine's `serve` command are on `main`.

Ubuntu 26.04 does not let `pip` install into the system Python (PEP 668,
"externally-managed-environment"), so PySide6 goes into a virtual environment in the checkout:

```sh
cargo build --release -p cfa4-cli          # the engine (must include `serve`)
sudo apt install python3-venv                   # once, if `python3 -m venv` is missing
python3 -m venv .venv
.venv/bin/python -m pip install -e '.[qt]'      # PySide6 + cfa4-qt, inside .venv only
.venv/bin/cfa4-qt --demo --lang hu              # demo project, Hungarian UI
.venv/bin/cfa4-qt project.fcproj                # open a project
.venv/bin/cfa4-qt a.mp4 b.wav                  # import media (with a .fcproj: into it)
```

`source .venv/bin/activate` lets you type `cfa4-qt` without the path in that terminal.

**Taskbar name and logo.** KDE takes a window's name and icon from the installed
`.desktop` file of its app id (`io.github.ubuntuokos.cfa4`). Packages install it; a checkout
run has none, so the panel shows "python3". Install a user-level entry once (it is never done
without asking, and an installed package's entry is never overridden):

```sh
.venv/bin/cfa4-qt --install-desktop-entry      # then start CFA4 again
```

The engine is `--engine PATH` or `$CFA4_ENGINE` when given; otherwise the build of this checkout
(`target/release` or `target/debug`, the newer first), then `cfa4-cli` on
`PATH`. A candidate without the `serve` subcommand (an engine built from a branch without the
Qt GUI, or an older installed CLI) is skipped, and if none is usable the GUI lists every path
it checked and why. `--smoke [--screenshot out.png]`
starts, waits for the engine, and quits (CI). `--no-autosave` turns off the auto-save and
crash-recovery journal, `--data-dir` moves it.

**Quick Clip (quick mode).** `cfa4-qt --quick-clip [FILE…]` starts in the quick mode instead of the
full editor (CFA4-CFA3-CREATIVE-001 0.4 §2, F1): one window for a short vertical video. Media FILEs become a
new quick clip (imported, back to back, reframed to 9:16 with Auto Reframe); a `.fcproj` opens with its quick
clip, or the active sequence becomes it. The packaged `io.github.ubuntuokos.cfa4.quickclip.desktop` ("CFA4
Quick Clip") is the same `cfa4-qt` with `--quick-clip`. In the full editor, Window ▸ Workspaces ▸ Quick Clip and
File ▸ Open in Quick Mode enter it; its Open in Full Editor goes back with the same sequence open. The window
borrows the Program monitor (social safe zone on), and every edit is an existing engine command; the quick clip
is an ordinary sequence marked in its metadata (`quickClip.*`, [control-protocol.md](control-protocol.md)), so
there is no own file format. F1 enables the Trim and Export steps; F4's Fit-to-Clip enables Audio (add a
narration, then fit it to the clip under it: speaking pace 0.85–1.15×, a shorter text applied only after the user
checks it, the video stretched, or the original timing; `quickClip.fitToClip`). F2 enables Captions: Make Captions
transcribes the quick clip's sound (after the speech model's licence and download, as Transcribe) and makes
captions in a phone-readable style (white or yellow with an outline, or white on a dark box), sized so a full line
fits and placed above every platform's covered bottom; the style can be changed later and a caption's text
edited (`quickClip.captions`, `quickClip.captionStyle`, `captions.setText`). F3 adds Clip Suggestions to the Trim step: Find Clips
transcribes the sound that has no transcript yet (after the speech model's licence and download) and lists stretches of
the chosen length (30, 15 or 60 s, optional keywords) with their score and why; Play plays one in the monitor without
changing anything, and Use This Clip keeps only that stretch in one undo step (`quickClip.suggestClips`,
`quickClip.applySuggestion`). Template from Reference… (also on the Trim step) turns a reference video into a
skeleton: its shots are cut at the scene changes, its beats marked, and Replace Shot… puts your own picture into the
chosen shot, keeping its place and length (`quickClip.templateFromReference`, `quickClip.replaceShot`). Quick Dub (on the Audio step) speaks the transcribed speech again with an installed narration voice, sentence by
sentence in its own place, lowers, mutes or keeps the original voice, and replaces the captions with the dubbed text;
another language is offered only when a translation model is installed (`quickClip.dub`). The status line's
activity indicator (`quickClip.activity`, its `activity` property) shows TRANSCRIPT while speech is transcribed,
GENERATING while a narration or dub voice is made, and ERROR (the message as its tooltip) until the next command. The Export step's Variants table makes one
sequence per row from the clip (hook, call to action, narrator, language, aspect), each queued for export in one undo
step (`quickClip.variants`); a language is offered only when a translation model is installed. On the Captions step,
Reveal Texts makes every text of the clip appear word by word, typed, popping or scrambled, starting on the next beat
(`quickClip.reveal`), and Add Sticker puts a short text on a yellow badge, a white bubble or outlined at the playhead
(`quickClip.sticker`); both stay ordinary text layers. F2's framing is on the Trim step:
Follow faces makes Auto Reframe keep a face in the picture instead of the busiest area (YuNet; the face model's
licence and download come first, as for the speech model; without the model Auto Reframe keeps the busiest area),
and Split Screen puts two speakers in the two halves, top and bottom or side by side (the chosen clip as a
two-shot: left face above, right face below; `quickClip.reframeSubject`, `quickClip.splitScreen`, `face.model`,
`face.downloadModel`).

**OpenGL monitors (trial).** `CFA4_QT_MONITOR_GL=1 cfa4-qt` draws the Program and Source monitors' picture
through OpenGL (a QOpenGLWidget: the frame goes up as a texture straight from the engine's shared memory
and is scaled on the GPU). Where no GL context can be made the monitors stay on Qt's raster drawing. Compare
both with `perf.stats` (`playback.present`: `path`, `meanMs`, `maxMs`) while playing 1080p and 4K on the
reference machine; it becomes the default only after that measurement (qt-parity 5.5).

**Look at the result.** For UI work, check what you changed: `cfa4-qt --smoke --screenshot out.png` (or
`ui_screenshot` over the control channel, [agents.md](agents.md) §3), and compare with `plan/premiere/screenshots/`
(maintainer-local).

**Agents.** `cfa4-qt --control 9876` serves the JSON-lines control channel ([control-protocol.md](control-protocol.md)),
and `cfa4-cli mcp --bridge 127.0.0.1:9876` (the `cfa4` server in `.mcp.json`) drives the Qt window over
MCP: commands, the document, the `ui_*` tools, `ui_screenshot`, `render_preview`
(the Program monitor) and long exports (`test_real_engine_mcp_bridge_drives_the_qt_window`).

## Monitor assist views

Program and Reference monitor (and so the full-screen Program monitor): the wrench menu's (the
Reference Monitor's button) **Monitor Assist** offers a monitoring LUT (built-in or the project's),
**False Color** with its legend, **Zebra Stripes** (upper and lower level), the **Gamut and Clipping
Warning** and **Assist Levels…**. SDR sequences are measured in IRE of the monitor's signal, HDR
sequences in cd/m². They are view parameters of `frame.render` (`assist`, `cfa4_render::assist`):
nothing is stored in the project, and export, render previews, proxies and scopes never see them.
The gamut warning needs the linear picture, so that frame is composited on the CPU.

## Painting on the Program monitor (Paint effect)

Apply the Paint effect to a clip, then turn on **Paint on monitor** in Effect Controls. **Ctrl+click**
on the picture sets the clone source; a drag paints one stroke (one undo step). A pen's pressure is
sent with the points and its eraser end erases. **Esc** drops the stroke being drawn, then ends
painting. A clone from another frame (source frame offset) has no source preview. The settings, the
stroke list (enable, delete, clear) are in Effect Controls; the strokes live in the project and are
edited with the `paint.*` commands.

**Smoothing** evens out the path, **Taper in/out** grows the size from nothing at the start and
shrinks it at the end, and **Pressure curve** is the exponent on the pen pressure (below 1 reacts to a
light touch). **Shift+drag** draws a straight line. **Symmetry** draws mirrored (left to right, top to
bottom) or radial copies of every stroke around the chosen centre; a clone copy shows what the drawn
stroke shows, mirrored or turned. Where copies overlap, a brush that is not fully opaque builds up. These are stored with
each stroke (project schema 33).


### Frame-by-frame drawing and onion skin

**Frame-by-frame drawing** in the Paint controls makes each stroke part of the *drawing* on screen,
or starts one held for **Frames per drawing**. The strip shows the clip's drawings (click one to go
there); the buttons go to the previous or next drawing, start a new one on the next free frame,
duplicate it, change how long it is held and delete it (`paint.*Drawing`). While painting, the keys
**,** **.** **N** and **O** are previous, next, new drawing and onion skin.

The **Onion Skin** shows up to five drawings before (reddish) and after (greenish) as tinted shapes,
fading with distance, over or under the drawing on screen. It is a view setting of the paused
Program monitor (`paint.onionSkin`, `frame.render {onion}`): playback, export, thumbnails and frame
export never show it. The frame with it is composited on the CPU.

## Keyframe graphs and curves

View settings below are not saved in the project.

| In Effect Controls (lane and graphs) | |
|---|---|
| Ctrl+wheel | zoom the time axis around the pointer |
| Shift+wheel, horizontal wheel, middle drag | pan along time |
| Alt+wheel over a graph | zoom its value axis |
| Home, or right-click on empty space | Zoom to Fit |
| PageUp / PageDown | select the previous / next keyframe |
| Left / Right (Ctrl: 10) | move the selected keyframes by a frame |
| Up / Down (Shift: a tenth, Ctrl: ten times) | change the selected values on open graphs by 1 % of the shown range |

Each open graph has **Lock** (no dragging or nudging), **Hide** (its curve is not drawn) and
**Overlay** (the other open curves are drawn dashed, each scaled to its own range). Dragging a
Bezier handle sideways sets the influence; dragging it up or down makes the segment a free curve
(`effects.setKeyframe` `outY` / `inY`, in units of the segment: 0 = start value, 1 = end value).

In the Lumetri curve editors: PageUp / PageDown choose a point, the arrows move it (Shift: finely),
Insert adds a point after it, Delete removes it.
## Command Search

Edit ▸ Command Search… (Ctrl+Shift+P, rebindable as `app.commandSearch`) finds every command,
effect, transition, preset and panel by typing, without regard to case or accents. Typing and
choosing run nothing: Enter or a click does. A destructive command asks for a second Enter; a
`human_only` command is only listed (run it from its menu); a disabled one is dimmed. Ctrl+D
keeps a row as a favourite; favourites and recently run entries are listed first.

## Panel sections, parameter search and favourites

The collapsible sections of Properties, Essential Graphics, Essential Sound and Lumetri Color share
one header (`interaction/section.py`; a click, Space or Enter), and each panel keeps which are open.
Effect Controls and Properties have a parameter search field (every word, without regard to case or
accents; it opens what it finds). Right-click a parameter to add it to the favourites: they are
listed at the top of both panels, kept as effect and parameter ids (`params/favourites`), so a
language change keeps them; a damaged saved value is ignored.

## Architecture

```text
Qt 6 GUI process (Python, PySide6)               Engine process (Rust, cfa4-cli serve)
  MainWindow, panels, menus  ──JSON lines──▶  stdin   Session: project, history, commands,
  EngineClient (reader thread) ◀──JSON+binary── stdout  media pool, render, audio mix, export,
                                                       auto-save journal
```

- **One source of truth.** Panels hold the last `project.inspect` / `sequence.inspect` replies
  and redraw when the engine reports `projectChanged`. Every edit is an engine command, so undo,
  the journal, auto-save, CLI and MCP see the same edits as the GUI.
- **Menus and shortcuts come from the engine** (`engine.commands`: id, label, menu path,
  shortcut, params, enabled). A command whose parameters the user must give gets a parameter
  form; commands taking paths get native file dialogs. Purpose-built dialogs replace the
  generic form one by one (see the parity list).
- **Never block the event loop.** Requests are written from the GUI thread and return at once;
  a reader thread delivers replies and events through Qt signals. The monitor keeps at most one
  frame and one audio request in flight and drops stale frames instead of queueing them.
- **A crash in one command does not end the session**: the engine runs each request under
  `catch_unwind` and answers with an error. If the engine process itself dies, the GUI says so;
  unsaved changes are in the recovery journal and are offered on the next start.
- **No network.** The engine talks only over its stdin/stdout pipes, which only the GUI holds.

## Protocol (`cfa4-cli serve`, version 1)

One request per line on stdin, a JSON object:

```json
{"id": 7, "method": "engine.execute", "params": {"command": "timeline.razor", "params": {"time": 508032000000}}}
```

Replies on stdout, one per request, in order: `{"id": 7, "ok": true, "result": …}` or
`{"id": 7, "ok": false, "error": "…"}`. A reply with `"binary": N` is followed by exactly `N` raw
bytes. Lines with an `event` key and no `id` are notifications:
`projectChanged {revision}`, `toast {message, error}`, `openSequence {item}`, `openSource {item}`,
`revealInProject {item}`, and while external timecode sync chases (Settings ▸ Timecode Sync)
`timecodeSync.locate {time, seconds, play}` (go to `time` and play or hold),
`timecodeSync.speed {speed}` (varispeed: play on at `speed`, within 2 % of the external clock's;
only a running player follows it) and `timecodeSync.stop`. `timecodeSync.status` also carries
`userBits` (the user bits of the LTC or MTC being read, eight hex digits, group 8 first; `null`
without a signal), which the status bar shows in pairs. From control surfaces `surfaceAction {command, params, device, control}` (a
button with an assignment was pressed: the GUI runs `command` as its key would; a ShuttlePRO's
jog wheel sends `playhead.stepForward` / `playhead.stepBack` once per click, its shuttle ring
`playback.stop` at rest and otherwise `playback.shuttleSpeed {speed}`, which the GUI plays on the
focused monitor at that speed by the profile's table; a fader or knob assigned to a mixer strip sends `mixer.stripVolume` / `mixer.stripPan {strip: "A1"…"Mix", value: 0..1}`, at most once per pass per control; an endless encoder (learned as relative, its `encoding` kept in the assignment's params) sends `{strip, delta}` instead, its steps summed per pass, one step = 1/127 of the range, added to the strip's current position, which the Audio Track Mixer applies as a touch, with the on-screen fader's taper, and releases after 0.5 s at rest), `surfaceLearn`,
`surfaceMonitor` and `surfaceError` (see `surface.learn` and `surface.monitor`). A line that is not a request gets an error reply with `id: null`; a
line longer than 4 MiB is skipped with an error reply.

| Method | Params | Result |
|---|---|---|
| `hello` | – | `{protocol, engine, pid, autosave, recovery: [candidate…], features}`: `features` lists additive capabilities (`surface`: `surface.devices` exists; `surfaceMonitor`: `surface.monitor` exists; `surfaceLearn`: `surface.learn` and `surfaceAction` exist; `hardware`: `hardware.inventory` and `codecs.capabilities` exist) |
| `engine.execute` | `{command, params}` | the command's result (any engine command id). A `human_only` command is refused (`HUMAN_ONLY_REFUSED`) |
| `engine.executeHuman` | `{command, params}` | the Qt GUI's own user-gesture path for a `human_only` command (ADR 0026); the control channel, MCP and CLI do not use this method |
| `engine.commands` | – | the registry (`command.list`: id, label, menu, shortcut(s), params, enabled) |
| `frame.render` | `{target?: "program" \| "source", item?, time \| seconds \| frame, scale?, maxWidth?, maxHeight?, alpha?, draft?, gpu?, shm?}` | `{w, h, fullW, fullH, pixelAspect, format: "rgba8", time, target, draft, offline, renderer \| item, shm? \| shmError?}` + `w·h·4` bytes (with `shm: "<ring>"` (1–16 letters, digits, `-`; one ring per monitor) the bytes are not sent: they are written into the next of the ring's 4 slots of a private (0600) file in `$XDG_RUNTIME_DIR` (else `/dev/shm`), named `cfa4-frames-…`, and `shm` is `{path, offset, len, slots, slotSize}`; the client maps the file read-only once, removes it from the directory, and reads each frame in place (the Qt monitors show it without a copy); a frame that cannot go there comes as bytes with `shmError`; the engine removes its ring files when it ends) (sRGB over black; with `alpha: true` the fourth byte is the frame's alpha, for the Alpha display mode); `fullW × fullH` is the frame's own size, `pixelAspect` its pixel aspect ratio (the monitors draw it at its display aspect); `draft: true` decodes for reduced-resolution playback (Settings ▸ Playback ▸ Draft decoding; the engine never hands a draft picture to a request without it); a Program frame (without `alpha`) is composited on the GPU with the GPU compositor (cfa4-gpu, transitions included) and read back, when the machine has a hardware adapter, otherwise by the CPU renderer: `renderer` says which (`"gpu"` / `"cpu"`); `gpu: false` asks for the CPU renderer, `gpu: true` also takes a software rasteriser (lavapipe, llvmpipe; slower than the CPU renderer, so not used by default) |
| `audio.render` | `{target?, item?, start (samples) \| time \| seconds, frames, sampleRate? (source only), meter?, speed?, monitor?}` | `{sampleRate, channels, frames, start, format: "f32le", target, meter?, mixRate?, monitor?}` + interleaved samples; with `speed` (0.5–4, J / L shuttling; other speeds are refused, they are silent) the timeline is mixed at `mixRate` = `sampleRate / speed`, `start` counts frames at `mixRate` and the samples play at `sampleRate`, so consecutive blocks run `speed` times as fast, pitch-corrected when Preferences ▸ Audio ▸ Maintain pitch while shuttling is on (no `meter`); with `meter: true`, `meter` is `{block, peaks, loudness, reset}`: per `block` samples (1/100 s) the sample peak of each channel (linear) and `[M, S, I LUFS, TP dBTP]` so far (`null` below −70); loudness keeps integrating over consecutive requests of the same target and starts over (`reset: true`) on a jump; for the Program `meter.strips` is `[{id, peaks}]`, each mixer strip's peak over the block (linear, post-fader, per channel; the Mix is id 2⁶⁴−1). The Program is mixed through the live mixer state, so a fader held in the Audio Track Mixer is heard. The Audio Meters and the Audio Track Mixer show these With `monitor: {mode: "binaural", hrtf?, room?, lfe_db?}` (headphones, `docs/plans/CFA4-BINAURAL-MONITOR-001.md` §3.3) the Mix (Program) or the clip's channels (Source) play as virtual loudspeakers in their own layout (1, 2, 6, 8, 10 or 12 channels; others are folded to stereo first) through an HRTF set: `hrtf` is `"builtin"` (SADIE II KU100, the default) or a `.maudhrtf` file, `room` 0–1 (0.35) is the headphone room (0 dry, up to 0.5 small, above large), `lfe_db` −30–0 (−10); the reply's `monitor` is `{mode: "binaural", hrtf, set, room, lfe_db, layout}`, or `{mode: "speakers", hrtf, pending: "binaural"}` while the set is being made (the first request starts it on its own thread; the stereo fold plays meanwhile) and `{mode: "speakers", hrtf, error}` when it cannot be. `meter` then measures the ears. A Source clip with Dolby TrueHD Atmos (Matroska) or IAB (MXF: DCP, IMF) plays its objects from their own places instead of its rendered channels (`monitor` adds `objects` and `format`: `"Dolby TrueHD Atmos"` or `"IAB"`; an IAB clip's Beds come as the 12 feeds of 7.1.4; when its objects do not decode, or the asked `sampleRate` is not the stream's, its channels play). Shuttling (`speed`) stays stereo |
| `scopes.image` | `{kind, time?, waveformType?, paradeType?, colorSpace?, brightness?, scale?, clamp?, rows?}` | `{kind, w, h, format: "rgba8premultiplied", lo, hi, nits, colorSpace, parades, nitsTicks?, extent?, skinToneDeg?, targets?, hls?}` + `w·h·4` bytes: one Lumetri scope's trace image of the active sequence's frame; the GUI draws the graticule |
| `mediaBrowser.inspect` | `{path?, probe?}` | `{dir, canBack, canForward, canUp, selection, favorite, fileTypes, view, columns, importAsImageSequence, hoverScrub, thumbnailSize, recent, createFolderForImportedProjects, allowDuplicateMedia, ingest, fileTypeChoices, extensions, allColumns, entries: [{name, path, isDir, kind, numbered, inProject, cells}], pending, error?}`: the Media Browser; `cells` are the list columns' texts, probing at most `probe` (8) new files per call (`pending` are left) |
| `mediaBrowser.thumbnail` | `{path, fraction?, width?}` | `{w, h, format: "rgba8", path, time}` + RGBA8: a file's thumbnail `fraction` (0.3) into it, in the project or not |
| `lumetri.inspect` | `{clip?, time?}` | `{clip, name, hdr, effect, enabled, mediaTime, start, end, params: {id: {type, value, label, animated, …}}, luts: {input, look, spaces, folder: [{path, name}], scanning}, warnings: [{slot, code, lutSpace, signalSpace}]}`: the Lumetri Color panel; `warnings` (`space_mismatch`, `double_log`) are notes on a LUT whose known input space does not fit the signal it receives, and never change the picture; `clip: null` without a selected video clip, `effect: null` without a Lumetri effect; floats carry `min`/`max`/`softMin`/`softMax`/`decimals`/`default`, curves their points and the drawn `line` (128 y values) |
| `text.inspect` | `{time?}` | `{sequence, graphics: [{clip, layer, start, timecode, track, name, text, at}], graphicSelection: {clips, layers}, captionFormats, speech}`: the Text panel's Graphics tab (every text layer of the sequence, by start, track, layer; `at` is the time its text is read and set at), the caption formats and whether speech-to-text is available |
| `graphics.inspect` | `{time?}` | `{clip, name, labelColor, layers: [{layer, effectIndex, kind, name, enabled}], layer, kind, effectIndex, params: {id: {value, animatable, animated}}, pin, time: {intro, outro}, roll, rollModes, shapes, fillKinds, strokes, template}`: Essential Graphics ▸ Edit for the selected graphic clip (`clip: null` without one); the selected layer's properties at the playhead as `graphics.set` takes them (colours `#rrggbb`, points `[x, y]`, choices as indices), durations in sequence frames |
| `tts.previewAudio` | `{sampleRate?, channels?}` | `{seconds, sampleRate, channels, frames}` + little-endian f32 frames: the last `tts.preview` (Text to Speech ▸ Preview, Hear this voice) resampled for the output device, every channel the same |
| `lumetri.presetThumbnail` | `{name, width?}` | `{width, height}` + RGBA8 pixels: a Lumetri preset's thumbnail (the preview picture graded by the preset, 16:9; the Effects panel rows and grid) |
| `multicam.frame` | `{time?, maxWidth?, maxHeight?, scale?, playing?}` | `multicam.grid`'s layout and cells, `sourceTime`, `recording`, `audioFollowsVideo`, `w`, `h` + RGBA8: the Multi-Camera view's grid page at `time`, each angle at its cell's size (no picture and `clip: null` without a multi-camera clip there) |
| `multicam.angleFrame` | `{sequence, angle, time?, maxWidth?}` | `{sequence, angle, video, w, h}` + RGBA8: one angle of a multi-camera source at its own `time` (Edit Cameras thumbnails; `video: false` and no picture for an audio angle) |
| `multicam.selection` | `{}` | `{items: [{id, name}], selected}`: the clips Merge Clips / Create Multi-Camera Source Sequence would use, and how many Timeline clips are selected |
| `clipMixer.inspect` | `{time?}` | `{time, recording, strips: [{track, ref, name, muted, solo, channels, mode, clip: {id, name, volumeDb, pan} \| null}]}`: the Audio Clip Mixer's strips |
| `time.readout` | `{rows: [{source: program\|source, mode: current\|media\|duration\|inOut\|remaining, display?}], time?, sourceTime?}` | `{rows: [{value, mode, source, name}]}`: the Timecode panel's rows (`time`/`sourceTime` stand in for the playheads while playing) |
| `project.panel` | `{bin?, mode?: list\|icon\|freeform, expanded?: [bin], filter?, width?}` | `{bin, root, parent, project, path, mode, columns, sort, iconSort, total, selection, rows, truncated, preview, open, cards, freeform}`: one Project panel view of a bin: List rows (sub-bins first, twirled open when in `expanded`, the Metadata Display columns' `cells`) or Icon cards (Sort Icons order), each item with its type icon, label colour, duration, In/Out, poster frame and offline / proxy badges; `preview` is the first selected item for the Preview Area, `open` how a double-click opens a bin; in Freeform, `cards` are the bin's clip cards laid out for `width` (`project.freeform.layout`, kept to the search's matches) and `freeform` the Freeform View Options |
| `time.parse` | `{text, target?, time?}` | `{time, frame}`: a timecode typed into a monitor, read as Premiere does (`01:02:03:04`, `1.2.3.4`, bare digits as right-aligned `HHMMSSFF`, `+15` / `-1.00` relative to the monitor's frame: `time`, the shown one, else the engine's playhead) at the sequence's or the Source clip's rate (drop-frame when the sequence counts it, as the GUI shows it) |
| `media.peaks` | `{item, start, end (media ticks), buckets ≤ 20000, stream?, perChannel?}` | `{item, buckets, start, end, hasAudio, channels, perChannel}` + `buckets` (min, max) pairs, f32le, the extremes over all channels of audio stream `stream` (default 0; a clip's `audioStream` in `sequence.inspect`) (≤ 600 s per call); with `perChannel: true` one such series per channel of the stream, channel after channel (`channels` × `buckets` × 2 values, at most 10 channels, the stream's own order, e.g. L R C LFE Ls Rs; Timeline Display Settings ▸ Per Channel, SC-3) |
| `timecodeSync.transport` | `{playing, time \| seconds \| frame, speed?}` | `{active}`: the player's transport, sent whenever it starts, stops, seeks or changes speed; LTC and MIDI Timecode output follow it and chase compares it with the external clock (`active`: a sync device is open) |
| `surface.devices` | `{}` | `{enabled, devices: [{device, name, protocol: midi\|hid, driver, state: online\|error, port, vid?, pid?, error?, enabled, profile}], problems}`: the MIDI controllers (ALSA sequencer ports) and jog/shuttle devices (hidraw) of this machine for Settings ▸ Control Surfaces, with the user's choices from `controlSurfaces.devices` (`profile`: the driver's default when none was chosen); `problems` names what could not be searched (no ALSA sequencer, no hidraw) |
| `surface.monitor` | `{enabled, device?, filter?: {clock?, sense?}}` | `{enabled}`: the MIDI Monitor of Settings ▸ Control Surfaces. While on, the engine reads every MIDI controller (its own sequencer client `CFA4`, hot-plugged ports included) and sends `{"event": "surfaceMonitor", "messages": [{device, at (ns since start), raw (hex), decoded}], "dropped": n}` at most 20 times a second, at most 200 messages each (the rest counted in `dropped`); MIDI Clock and Active Sensing only when `filter` asks. An error when there is no ALSA sequencer; `{"event": "surfaceError", code, error}` when the sequencer goes away (the monitor is then off). The GUI turns it off when the dialog closes |
| `surface.learn` | `{device?}` | `{state: "learning"}`: MIDI Learn. The next press on `device` (any controller when empty) is not run but reported as `{"event": "surfaceLearn", "state": "captured", device, control, label}`; the GUI adds `{control, command}` to the draft's `controlSurfaces.devices[].bindings`. A press is a button going down or a controller crossing half way upwards. An error when there is no ALSA sequencer |
| `surface.learnCancel` | `{}` | `{state: "cancelled"}` |
| `timecodeSync.devices` | – | `{ltcInputs, ltcOutputs, mtcInputs, mtcOutputs}`: the audio devices (of the Settings ▸ Audio Hardware host) and MIDI ports (`Client:Port`) the Timecode Sync settings can name |
| `hardware.inventory` | `{refresh?}` | the same JSON as `cfa4-cli hardware`: `{inventory: {devices, notes}, plans, coverage}`, the GPUs and NPUs of this machine and the backend chain per job, for Settings ▸ Hardware & Devices ▸ Accelerators. Probed once per session; `refresh: true` probes again (Detect Again) |
| `codecs.capabilities` | `{refresh?}` | the same JSON as `cfa4-cli codecs`: `{hardwareDecoder, gstreamer, codecs}`, what this machine decodes and encodes, for Settings ▸ Media & Playback ▸ Decoding & Encoding. Probed once per session; `refresh: true` probes again |
| `session.state` | – | `{dirty, revision, path, canUndo, canRedo, playhead}` |
| `app.quit` | – | `{quit: true}`, then the session ends (as stdin EOF does) |

`frame.render` renders the active sequence's Program picture without moving the playhead; the
frame fits `maxWidth × maxHeight` (16–8192) and is never upscaled. `audio.render` mixes at most
1 920 000 sample frames per call. Times are engine ticks (254 016 000 000 per second).

With `target: "source"` both render the Source monitor instead: the clip open there (or `item`),
at the source playhead unless a time is given, in media time. A source picture comes from the
decoder by whole-number decimation, so it is at least the asked size, not exactly it; the
source sound is the media's own stream as stereo at `sampleRate` (default 48 000).

## Review Notes

Window ▸ Review Notes lists the active sequence's review notes (Tacks, CFA4-FINAL-PLAN F4, W-1):
a note, question or error on a time range. Add takes the In/Out range, or the frame at the
playhead. A click goes to the range. A note follows its clip when the clip moves, and is marked
once the range plays differently. Notes are not markers: they are not saved with the project,
not exported and not undo steps. Agents use the same commands (`tack.add`, `tack.list`,
`tack.remove`).

*Note on Picture* (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-4) then a click or a drag on the
Program monitor gives the note its place: `tack.add` `point` `[x, y]` or `rect`
`[x, y, width, height]` in sequence frame pixels. The note belongs to the frame at the playhead and
records the clip and graphic layer (`uid`) under the point, or under the middle of the rectangle.
`tack.list` returns it as `spot`; the monitor draws it while the playhead is in the note's range.
The hit test uses a layer's content box and the clip's Motion, not its effects or transparency.

## Spatial Analysis

Window ▸ Spatial Analysis (CFA4-SPATIAL-MOTION-INTELLIGENCE-001) shows what tracked objects do on
the picture. *Objects* lists the project's object tracks by class; the check marks choose which
boxes the Program monitor draws. *Motion and Events* keeps the zones and lines of the active
sequence: *Draw Zone* takes a click for each corner on the Program monitor (Enter, or a click on the
first corner, closes it; Backspace takes the last corner back; Esc cancels), *Draw Line* takes two
clicks, a double click in the list renames. *Analyze* lists where objects enter, leave, stay or
cross, appear, stop or get closer to each other, or how they move, and a click on a row goes there;
*Trajectories* draws their way around the playhead. *Relations* lists how two objects lie and move to
each other, and which two may be one object that was hidden for a while. *Add Markers* and *Join
Objects* put the selected rows into the project; undo takes them back. The filters only hide rows. The boxes and zones are guides:
they are never in the rendered picture or an export. Agents use the same commands (`spatial.*`,
[`control-protocol.md`](control-protocol.md)).

## 3D Reconstruction

Window ▸ 3D Reconstruction (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-13) checks a COLMAP dataset and
adds a finished 3D (Gaussian splat) result to the project. *Start* is disabled: the editor has no
runner for AI jobs yet. There is no 3D preview. Agents use the same commands (`recon.*`,
[control protocol](control-protocol.md)).

## Known Qt issues

Checked 2026-10-24 with PySide6 6.10.2, 6.10.3, 6.11.2 and 6.12.0 (offscreen and minimal
platforms), each with a minimal reproduction that contains no CFA4 code:

- **Tabifying docks in two dock areas before `show()`** leaves an orphaned copy of a tab bar
  drawn over the panels (6.10.3, 6.11.2, 6.12.0).
- **`restoreState()` on a window that is on screen** makes new tab bars and leaves the old ones
  visible at the same place, one more set per call (6.10.3, 6.11.2, 6.12.0). A stale bar on top
  of the live one swallows the clicks on the tabs.
- **Tabifying docks after `show()`** can crash in `tabifyDockWidget` (6.10.2: segmentation fault
  in 8 of 12 runs).
- **Restoring a tabbed state into a window whose docks are not tabbed yet** is clean on every
  version above, before or after `show()`.

So the main window never tabifies its own docks. The default layout is arranged in a hidden
stand-in window with empty docks of the same names (`MainWindow._default_layout_state`), and the
real window only restores states: the saved layout, or that default. View ▸ Reset Panel Layout
restores the default on the live window and hides every tab bar that existed before the restore
when a new bar shows the same tabs. `test_layout_has_no_orphaned_tab_bars` checks first start,
start with a saved layout and reset; it passes on all four versions, so `PySide6>=6.10,<7` stays.

## Code map

Decision record: `docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md`; parity status: [`qt-parity.md`](qt-parity.md).

| File | Role |
|---|---|
| `apps/cfa4-cli/src/serve.rs` | engine server (protocol, frame/audio rendering, upkeep loop) |
| `python/cfa4_qt/render_notices.py` | warning and fallback events of `render.list` as one-line notices, once per event (C0 Qt6 sketch, step 1; no Qt import) |
| `python/cfa4_qt/engine.py` | process, framing, request/reply/event plumbing |
| `python/cfa4_qt/commands.py` | registry → menus, actions, shortcuts; parameter specs |
| `python/cfa4_qt/main_window.py` | docks, refresh cycle, command routing, close/recovery prompts |
| `python/cfa4_qt/window_menu.py`, `dock_commands.py`, `dock_gutters.py` | Window menu, `window.*` docking commands, dividers between panels |
| `python/cfa4_qt/control.py` | the JSON-lines control channel (`--control`), automation ids |
| `python/cfa4_qt/crash.py` | never-crash guard for the Python side (log + error window) |
| `python/cfa4_qt/audio_backend.py`, `media_backends.py` | audio output (QAudioSink), media backend listing |
| `python/cfa4_qt/theme.py`, `branding.py`, `desktop_entry.py` | the theme (Qt palette and style sheet from the tokens), CFA4 logo, user desktop entry |
| `python/cfa4_qt/design/` | the design system (CFA4-DESIGN-SYSTEM-001): `primitives.py` raw scales, `tokens.py` semantic colours per theme (Darkest, Dark, Light, CFA4, Charcoal, Classic), `qss.py` the style sheet from the tokens, `content.py` / `content_panels.py` colours of content, `contrast.py` the contrast helper, `scale.py` the interface size (`appearance.uiFontSize`, 7–24 pt) multiplier; guide: [`design-system.md`](design-system.md); no Qt import except for `QColor` in `Tokens.c()`; a colour literal outside it fails `scripts/ci/check_design_tokens.py` |
| `python/cfa4_qt/status_bar.py`, `hot_number.py`, `calc.py`, `timecode.py`, `dialogs.py` | shared widgets and helpers |
| `python/cfa4_qt/credits.py`, `export_summary.py` | About credits, export summary lines |
| `python/cfa4_qt/panels/` | one module per panel or dialog (Project, Media Browser, Timeline, monitors, Effect Controls, mixers, Lumetri, Essential Graphics / Sound, Text, Export, Credits ([credits.md](credits.md)), Preferences, …) |
| `python/cfa4_qt/panels/live_studio.py`, `live_studio_workspace.py` | Live Studio (CFA4-LIVE-STUDIO-001): the program preview of `cfa4-studio-host` (S0) and the Live Studio workspace (S1c): scene and source lists, properties and the preview in one window, opened by Graphics and Titles ▸ Live Studio… (`live.studio.window`); every edit is a `live.studio.scene.*` / `live.studio.source.*` command |
| `python/cfa4_qt/quick_clip/` | Quick Clip (CREATIVE-001 0.4 F1, F2 captions and framing, F4 Fit-to-Clip): `model.py` reads `quickClip.state` and works out the timeline, split-screen and Fit-to-Clip requests without Qt, `window.py` is the quick-mode window (`quickClip.*` automation ids; the Audio step adds a narration and fits it to the clip, a shorter text only on Apply), `face_model_dialog.py` asks for the face model's licence before its download (`faceModel.*` ids) |
| `python/cfa4_qt/i18n.py`, top-level `i18n/*.tsv` | translations: one catalog per language (full Hungarian; the Qt-only strings in a "Qt GUI" section of the other ten) |
| `python/tests/test_qt_gui.py` | framing, registry, i18n, window against a fake and the real engine |
| `python/tests/test_qt_translations.py` | every finished language covers the Qt strings, placeholders kept |

## Export window

File ▸ Export ▸ Media… (and `export.queue.add`, Ctrl+M) opens a non-modal Export window. It
lists the engine's presets (`export.presets.list`) and formats (`export.formats`; a format that
cannot be exported here is greyed out with the engine's `reason` as its tooltip), shows what
the current choice resolves to (`export.resolve`: size, rate, bitrate, sound, frames; whether the video is HDR, the encoder that writes it, the audio codec used and the sample sizes it can store) and sends
the export to the engine's queue (`export.queue.add`), which the engine server encodes between
requests; the queue table polls `export.queue.list` for status, progress and remaining time,
with start/stop, cancel, retry, remove and clear. **Only the settings the user changed override
the preset** — bitrate mode, audio codec, sound on/off, hardware encoding and caption burn-in
are not sent until touched, so a preset's own choices are never silently replaced. Frame size
is always sent when set (the fields show the preset's size; 0 × 0 is the preset's or the
sequence's). `test_real_engine_export_through_the_dialog_and_reimport` exports through the
window, checks the file with ffprobe (H.264 + AAC, the asked size) and imports it back.
The queue is headed "Queue (n)" with a hint while it is empty, Captions says when the
sequence has no caption track (the window follows a track added while it is open), and with no
sequence open a placeholder ("Open a sequence to export") stands in place of the settings while the
queue stays (`test_real_engine_export_empty_states_as_egui`).
The window's controls carry the automation ids (`export.video.*`, `export.audio.*`,
`export.range.start`, `export.button`, `export.sendToQueue`, …), checked by
`test_export_widgets_carry_eguis_automation_ids` in `python/tests/test_qt_gui.py`.
Target Bitrate and Maximum Bitrate are in Mbps and show the preset's values; an
adaptive (Match Source) preset shows "Adaptive (n bits per pixel)" with Set, which sends a fixed
`bitrateKbps`. Key Frame Distance (H.264 / H.265 / AV1) is off or a distance in frames
(`settings.keyframeDistance`); MPEG-2 keeps its own GOP length field (`export.mpeg2Gop`).

**Quality check** ([media-qc.md](media-qc.md)). "Check quality after export" sends
`"qc": "delivery-web"` with the export; the queue's Quality column shows each item's QC state
(from `export.queue.list`), apart from its render status. Quality Check… (or a double-click on a
finished item) opens the Quality Check window: it runs `qc.run` when the item was not checked
(followed in `jobs.list`), then shows the engine's verified report (`qc.report.get`): verdict,
reasons, every check with status, value and bounds, the time-coded events, and the contact
sheet. Human Review asks the engine's guided questions and takes findings (description,
severity, time code, note); an automatic event can be copied into a finding with its time code.
Save Review stores the review in the report (`qc.review.save`), and the engine recomputes the
verdict. The window measures nothing itself and never changes the project. It lists the
second-opinion rows (`crosscheck.*`, [media-qc.md](media-qc.md#second-opinion-crosscheck)) like any
other check, with their reason when they are `NOT_RUN` (no FFmpeg in the build, or switched off in
Settings ▸ Media Backends); there is no window code for them. Playing the export at
a flagged time code needs a preview that does not import the file into the project; it is not
there yet. `test_real_engine_quality_check_through_the_export_window` covers the round trip.

**Quality check profiles** (plan `MEDIA-QC-2026-10-27` chapter 9). The Quality Check window and the Export panel (under "Check quality after export")
have a profile picker: the built-in profiles first, your own below, with a one-line summary of the one chosen; the Export panel sends the chosen id as `"qc"`.
**Profile…** opens the editor (`python/cfa4_qt/panels/qc_profiles.py`), which reads the profile with `qc.profiles.get` and saves with `qc.profiles.save`: tabs
for General, Container and video, Audio, Loudness, Tolerance and Checks, every bound editable, the decimal comma accepted in the Hungarian UI, and all invalid
fields marked at once with nothing sent. A built-in profile opens as a copy named `my-<id>` ("Save as My Profile"); your own keeps its id, saving raises its version,
**Delete** removes it, **Discard Changes** reloads it. Your own profiles are the files in `$XDG_CONFIG_HOME/cfa4/qc-profiles/`. The picker and the editor
only send engine commands (`qc.profiles.list|get|validate|save|delete`), so everything is also available from the CLI (`cfa4-cli qc profiles ...`). Every
text is translated in all 32 full catalogs (`i18n/required/CFA4-MEDIA-QC.keys`). Tests: `python/tests/test_qt_qc_profiles.py`.

## Creative studios (ADR 0025)

An installed package adds a studio with an entry point in the `cfa4.studios` group that names a `register(host)`
function (`python/cfa4_qt/studio_host.py`): `host.add_panel` (closed until opened from the Window menu),
`host.add_menu_action` (Tools, or File ▸ New with `new_project=True`), `host.add_audio_track_action` (the
right-click menu of an audio track's header in the Timeline), `host.engine` and `host.log`. A studio that
fails to load is logged in the Events panel and removed; without studios nothing changes.

A studio stores its screenplays, entities and dependency edges with the `story.*` methods of `cfa4-cli serve`
(`host.engine.call("story.revision.save", …)`; the list is at the top of `crates/store/src/story_api.rs`). A save
names the revision it was made on: a concurrent change answers `STORY_CONFLICT` and nothing is overwritten.
