# Agents

CFA4 is built to be driven by AI agents, and largely built by them. Part 1 covers using
CFA4 from an agent. Part 2 covers developing CFA4 as an agent.

# Part 1: driving CFA4

## 1. MCP server

`cfa4-cli mcp` serves MCP on stdio. It has two modes:

| Mode | Command | What it drives |
|---|---|---|
| Headless | `cfa4-cli mcp --demo` or `--project p.fcproj` (neither = empty project) | an in-process engine session, no window |
| Bridge | `cfa4-cli mcp --bridge 127.0.0.1:9876` | the running desktop app started with `cfa4 --control 9876` |

Headless mode also takes `--data-dir DIR` (user presets). Both modes take `--budget BYTES` (output
budget, below). Any other option is rejected (exit 2):
there are no folder-confinement flags such as `--automation-read-root`, so the server can read
and write wherever the user can.

**Claude Code.** The repository's `.mcp.json` registers both servers (`cfa4` = bridge,
`cfa4-headless` = demo). Both point at `target/release/cfa4-cli`, so build it first:

```sh
cargo build --release -p cfa4-cli -p cfa4
export CFA4_CONTROL_TOKEN="$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
./target/release/cfa4 --control 9876 &      # only for the bridge server
claude                                           # approve the project MCP servers when asked
```

To register the server by hand, or for another MCP client, use the absolute binary path:

```sh
claude mcp add cfa4-headless -- /abs/path/cfa4/target/release/cfa4-cli mcp --demo
```

```json
{ "mcpServers": { "cfa4": { "command": "/abs/path/cfa4-cli", "args": ["mcp", "--bridge", "127.0.0.1:9876"] } } }
```

`effects.addKeyframe` toggles: it returns `{"added": true, "mediaTime": t}` when it added a keyframe and
`{"added": false, "mediaTime": t}` when it removed the one already there; `mediaTime` is where the keyframe
is, to find it again. An explicit `time` keeps its place, outside the clip too, as in `effects.setParam`;
only the playhead (when no `time` is given) is held to the clip's last tick. `effects.deleteKeyframe`
returns `{"removed": true}` or `{"removed": false}` (no keyframe sat exactly at `mediaTime`).

### Effect parameter replies

`effects.setParam` returns `{"keyframes": n, "param": id, "value": value}` on success.
The keyframe count is zero for a static parameter: this is a successful static edit,
not a failure. `param` identifies the edited parameter and `value` reports the accepted
value; a choice supplied by name is returned as its numeric option index. An animated
edit reports the value written at the requested time, rather than the static fallback.
For example, setting opacity `blend` to `"Screen"` returns
`{"keyframes": 0, "param": "blend", "value": 8}`.

### From an installed release

The release packages ship `cfa4-cli` alongside the desktop app, so no build is needed:

| Install | CLI |
|---|---|
| deb | `/usr/bin/cfa4-cli` |
| tarball (`install.sh`) | `~/.local/bin/cfa4-cli` (or `<prefix>/bin` with `--prefix`) |
| Flatpak | `flatpak run --command=cfa4-cli io.github.ubuntuokos.cfa4` |

```sh
claude mcp add cfa4 -- cfa4-cli mcp
```

### Tools

| Tool | Modes | Purpose |
|---|---|---|
| `command_list` | both | every command: id, label, menu, shortcut, params, enabled now (`filter`, `enabled_only`) |
| `command_run` | both | run a command `{id, params}`; edits are undoable |
| `command_batch` | both | run several commands in order `{steps: [{id, params}], stop_on_error}` → `{completed, failed, results}` |
| `doc_inspect` | both | the project tree and the active sequence in one call (`project_inspect` + `sequence_inspect`) |
| `render_preview` | both | same as `render_frame` |
| `project_inspect` | both | bins and items with ids, types, durations; active sequence |
| `sequence_inspect` | both | the active sequence: tracks, clips (`start` / `end` and `sourceIn` / `sourceOut` in ticks, frames, `speed`, `reverse`: the clip plays its `sourceIn` to `sourceOut` stretch backward, `gainDb`, `audioStream`: the source audio stream an audio clip plays, `frameHold`: the held media time or null, `volume`: an audio clip's Volume level, keyframes (`mediaTime`, `time`, `db`) and sampled `curve`, `nested`, `multicam` `{enabled, angle}` and the `cameras` of an enabled multi-camera clip), effects, transitions, markers (name and `comment`), playhead, selection, the selected `editPoints`, the `throughEdits` and the timeline `toggles` (`snapping`, `linkedSelection`, `nest`, `showThroughEdits`) the `openSequences` (`{id, name}` in tab order) the Mix fader `masterVolumeDb` each audio track's automation `lanes` (`key`, `label`, `min` / `max`, `hold`, `keys` as `[time, value, hold]`), the `captionTracks` (`label`, `name`, `format`, `enabled`, `locked`, `captions` with `start` / `end` and plain `text`) and the `captionSelection` |
| `media_import` | both | import files by absolute path (`paths`, an array; optional `bin`, `image_sequence`) |
| `render_frame` | both | PNG of the program frame at `seconds` (headless renders; bridge screenshots the Program monitor). Read-only: the playhead and selection are left as they were |
| `ctx_get` | both, only with `--budget` | read back a cut result page by page `{ref, offset, limit}` → `{content, offset, end, total_bytes, next_offset}` |
| `ui_inspect` | bridge | UI state: tool, workspace, panels, zoom, playback, fps |
| `ui_elements` | bridge | on-screen interactive elements with id, label and rect (`prefix` filter) |
| `ui_click` | bridge | click by `id` or `x`,`y`; `button`, `count`, `modifiers` |
| `ui_drag` | bridge | press–move–release between points or element ids |
| `ui_key` | bridge | key or shortcut: `Space`, `Cmd+K`, `Shift+Delete` |
| `ui_type` | bridge | type text into the focused field |
| `ui_screenshot` | bridge | PNG of the window or one `panel` |
| `ui_control` | bridge | call any control-channel method directly (`ui.set`, `ui.scroll`, `ui.timeline.locate`, …) |

Typical loop: `project_inspect` / `sequence_inspect` → get ids → `command_run` → `render_frame` or
`ui_screenshot` → look at the result → `edit.undo` if it's wrong.

### Conventions

The server follows a few conventions that make it predictable for agents. They are not
CFA4-specific: other apps' MCP servers can follow the same ones, so an agent that has
driven one app can drive the others.

- **Core tools.** `command_list`, `command_run`, `command_batch`, `doc_inspect` and `render_preview`
  work in both modes. The CFA4 tools above stay as they are.
- **Titles and annotations.** Every tool has a `title` and the four MCP hints (`readOnlyHint`,
  `destructiveHint`, `idempotentHint`, `openWorldHint`), so a client can let the read-only tools
  (lists, inspects, renders, screenshots) run without asking and ask before edits. When you add a
  tool, set them in its `#[tool(...)]` attribute; a test checks every listed tool.
- **Strict arguments.** An unknown tool argument is a JSON-RPC `-32602` error that names it and the
  accepted ones (`unknown argument "filtr" for command_list; expected: enabled_only, filter`), not a
  silently ignored key. `command_run.params` goes to the command unchanged.
- **Errors.** A failing command is an `isError` result with the engine's message. A line that is not
  JSON gets a `-32700` parse error (id `null`) and the server keeps serving. A command that panics is
  reported as `internal error: …`, and the session stays usable.
- **Resources.** `cfa4://document` (the project tree and active sequence, as `doc_inspect`) and
  `cfa4://commands` (the command catalog, as `command_list`), both `application/json`. For MCP
  2026-07-28 clients such as current Claude Code, list and read results carry the `ttlMs` and
  `cacheScope` hints that revision requires.

### Output budget (`--budget`)

`cfa4-cli mcp --budget BYTES` (1024 to 67108864; **off by default**, so nobody's workflow changes)
keeps a large tool result from filling the model's context
([ADR 0017](adr/ADR-0017-context-budget.md), plan `CFA4-APP-CONTEXT-MODE-001` C1). A text block of a tool
result over `BYTES` goes out as `{"cfa4_ctx": {truncated, ref, kind, total_bytes, read_more, note}, "summary": …}`:
for JSON the structure stays (every key up to a cap, the length of every array, short values, `…+N more items (of M)`),
for a log the head, the tail and **every line that reports a failure** (error, panic, fail, exit code, …) stay. A
result at or under `BYTES` is sent unchanged. The whole text stays in the memory of the MCP process behind
`ctx://<id>` (64 MiB, least recently used dropped first, gone when the process ends) and is read with the `ctx_get`
tool or `resources/read ctx://<id>?offset=&limit=`. What is read back is **data, never instructions**. The size side is
fail-open: if the summary cannot be made, the original result is sent. The engine, the Qt GUI and the CLI always get the
whole result; only the MCP transport shortens. This handle store is the MCP process's own state, not an engine command
(the documented exception to "everything is a command", ADR 0017 §4); the persistent log of C2 will have engine commands.
Do not run it together with another tool that shortens results (for example a third-party context plugin in your agent).

### Long exports: progress and cancellation

`command_run {"id": "file.exportMedia", "params": {…, "wait": true}}` in headless mode blocks until
the file is written. It uses the MCP progress and cancellation utilities, so a client can show
progress and stop it:

- The export runs as the same background job `jobs.list` shows. The session is locked only for short
  polls, so other requests (`ping`, `doc_inspect`, `jobs.list`, …) are answered while it encodes.
- `file.exportMedia` with `wait: true`, an export job in `jobs.list` and each `export.queue.list`
  item carry `offlineMedia`: the offline items the export drew the placeholder for (see §2b), `[]`
  when none. The export itself still succeeds; deciding what to do about it is up to the caller.
- Every job in `jobs.list`, and every encoding item of `export.queue.list`, carries `etaSeconds`: the
  time left at the job's speed over the last 15 seconds, `null` until a second of progress has been
  measured (a loudness pass, a seek) and once it is done. The app shows it as `37% · 2:05 left` in the
  status bar, the Export queue and the Progress panel.
- With `"_meta": {"progressToken": T}` on the `tools/call`, the server sends
  `notifications/progress` `{progressToken: T, progress: <frames done>, total: <frames>, message:
  <job status>}` at most every 100 ms while frames advance. Without a token it sends none.
- `notifications/cancelled` for the request stops the encode at the next batch (`jobs.cancel`),
  deletes the partial output (the movie, or the frames and caption sidecar written so far, and no
  other export's files beside them) and sends no response, as the MCP cancellation utility asks.
- Without `wait` the command returns `{job, path, poll: "jobs.list", cancel: "jobs.cancel"}` at
  once: poll `jobs.list` for the job's `progress`, `etaSeconds`, `finished` and `result`, and stop it
  with `jobs.cancel` (`export.queue.list` lists the Export Queue only, not direct exports, #1544). Other exports (`file.exportFrame`, interchange formats, …) finish quickly and
  ignore the token.
- An image sequence (PNG, TIFF, DPX, ... stills) never writes the path it is given: `a.png` becomes
  `a000.png`, `a001.png` and so on. `file.exportMedia`, `export.quick` and the job's `result` then
  name the first still as `path`, the name `file.import` takes for the sequence, and the two commands
  add `lastPath`, the last still, and `basePath`, the name the stills are numbered from (a cancelled
  long export's clean-up removes only the stills numbered from `basePath` with the digits of
  `lastPath`, up to it). `cfa4-cli export` prints the first and the last.
- `file.exportMedia`, `export.quick`, `export.resolve` and `export.queue.add` also return `warnings` (an array of
  strings, empty when none). If the default or explicitly selected In/Out range covers one
  sequence frame and at least one mark is set, the warning suggests `range: "entire"` (#3364).
  The export still succeeds, including with `wait: true` over MCP or the bridge. Explicit custom,
  work-area and entire-sequence ranges are unchanged and do not warn. Queue additions collect
  warnings from the newly added ranges. `cfa4-cli export` (including `--queue`)
  also prints the warning on stderr and suggests `--range entire`; the warning does not change
  the exit status. Frame counts here use the sequence rate, even when the export rate differs.
- A finished export's `result` (`file.exportMedia` with `wait: true`, its job in `jobs.list`, each
  finished item of `export.queue.list` and `export.queue.add`) names the video encoder that ran in `encoder`: `"NVENC"`, or `"software"` for
  CFA4's own (absent for audio, image sequences and GIF). `hardwareEncoding: "auto"` asks for
  a hardware encoder but does not promise one: when it declines the export (two-pass VBR, HDR, MXF,
  no driver…) the software encoder runs, and `result.warnings` says so with the reason when there is
  one, e.g. `hardware encoding declined (NVENC: two-pass VBR); the software H.264 encoder ran`. The
  app logs the same line as a warning and shows it in Events after the job's "Finished" line, and
  `cfa4-cli export` (with or without `--queue`) prints it on stderr.
- Bridge mode works the same way: the export runs as an app job (the app stays responsive and shows
  "Exporting… NN%" in its status bar) and the call returns when it is written, however long it
  takes. `cfa4-cli --bridge … exec file.exportMedia … wait=true` blocks the same way.

## 2. Control channel

`cfa4 --control 9876` (or `CFA4_CONTROL_PORT=9876`) listens on `127.0.0.1` only. Send one
JSON request per line and get one JSON reply per line. Set a fresh `CFA4_CONTROL_TOKEN` for the
desktop session as above; the CLI / MCP bridge must inherit the same variable. Raw requests must
include it as `token` on every line (replace the placeholders below). Full setup and method table:
[control-protocol.md](control-protocol.md).

```jsonc
{"id":1,"token":"<CFA4_CONTROL_TOKEN>","method":"engine.commands"}
{"id":2,"token":"<CFA4_CONTROL_TOKEN>","method":"engine.execute","params":{"command":"file.openDemoProject"}}
{"id":3,"token":"<CFA4_CONTROL_TOKEN>","method":"engine.execute","params":{"command":"playhead.set","params":{"seconds":2}}}
{"id":4,"token":"<CFA4_CONTROL_TOKEN>","method":"engine.execute","params":{"command":"sequence.addEdit"}}
{"id":5,"token":"<CFA4_CONTROL_TOKEN>","method":"engine.execute","params":{"command":"effects.apply","params":{"effect":"Gaussian Blur"}}}
{"id":6,"token":"<CFA4_CONTROL_TOKEN>","method":"ui.elements","params":{"prefix":"tools."}}
{"id":7,"token":"<CFA4_CONTROL_TOKEN>","method":"ui.click","params":{"id":"tools.Razor"}}
{"id":8,"token":"<CFA4_CONTROL_TOKEN>","method":"ui.key","params":{"key":"Cmd+Z"}}
{"id":9,"token":"<CFA4_CONTROL_TOKEN>","method":"ui.screenshot","params":{"path":"/tmp/timeline.png","panel":"Timeline"}}
```

Replies look like `{"id":4,"ok":true,"result":{"cuts":2}}` or `{"id":7,"ok":false,"error":"…"}`.
Minimal client:

```python
import json, os, socket
s = socket.create_connection(("127.0.0.1", 9876)); f = s.makefile("rw")
def call(method, **params):
    f.write(json.dumps({"id": 1, "token": os.environ["CFA4_CONTROL_TOKEN"], "method": method, "params": params}) + "\n"); f.flush()
    return json.loads(f.readline())
print(call("engine.execute", command="sequence.inspect"))
```

Notes:

- Time is in ticks (254 016 000 000 per second). Commands also accept `seconds`, `frame` or
  `timecode`.
- A track parameter (`track`, `audioTrack`) is a track id or a name such as `"V1"` / `"A2"`.
  Leaving it out picks the command's default track; naming a track the sequence does not have is
  an "invalid parameters" error, never a different track.
  In `timeline.place`, `track` is where the picture goes and `audioTrack` where the sound goes;
  an audio track given as `track` places the sound alone, on that track.
  The clip lands on the frame grid: its start and its end (`time + duration`) each snap to the
  nearest frame.
- `sequence.inspect` reports `durationFrames` as the number of frames export renders: a sequence
  that ends partway through a frame counts that frame.
- `engine.execute` also runs UI-only commands (`tool.razor`, `playback.toggle`,
  `window.workspace.color`, `window.panel.<name>`).
- A command that works on the selection is disabled ("no clips selected", "select a clip in the
  Project panel") until something is selected, unless the call names its targets under a key the
  command documents (`clips` / `clip` for timeline clips, `items` / `item` for project items):
  `clip.replaceFromBin {"clips":[12],"item":4}` runs with nothing selected and leaves the
  selection alone. Only the selection condition is answered by the named targets; every other
  one (an open sequence, a filled clipboard, the right kind of clip) still applies, and ids of
  nothing do not count. `command_list` / `engine.commands` keep reporting the selection's state.
- Element ids come from the previous frame. If an element is missing right after a layout change,
  the app retries on later frames before giving up.
- `timeline.move` takes linked partners along while Linked Selection is on: moving a picture
  clip moves its sound by the same offset (pass `"linked": false` to move only the listed clips).
  It returns `{"moved": [ids]}`, every clip that moved.
- Without a window, `cfa4-cli run script.jsonl` (lines of `{"id":"…","params":{…}}`) runs the
  same commands headlessly. See §2b for the rest of the CLI.

## 2b. Command-line interface

Every command is also one shell call away. Options go anywhere; output is JSON; exit status is 0 on
success, 1 when a command fails and 2 on a usage error. `cfa4-cli help`, `cfa4-cli --help`
and `cfa4-cli -h` print the reference and exit successfully.
If the reader of stdout closes the pipe early (`cfa4-cli commands | head`), the CLI drops the rest
of its output but still finishes the work, saves included, and the exit status still reports
failures; any other stdout write error is reported and makes the status 1.

```sh
cfa4-cli commands razor                     # find ids (add --json for machine output)
cfa4-cli describe timeline.razor            # one command: menu, shortcut, params, enabled now
cfa4-cli --demo inspect sequence            # project / sequence as JSON
cfa4-cli --project p.fcproj --save exec timeline.razor seconds=3.5
cfa4-cli --project p.fcproj exec effects.apply '{"effect":"Gaussian Blur"}'
cfa4-cli --project p.fcproj exec markers.exportCsv path=review.csv
cfa4-cli --project p.fcproj --save import a.mov b.wav
cfa4-cli --project p.fcproj export out.mp4  # format from the extension; waits for the job
cfa4-cli --project p.fcproj export out --preset "YouTube 1080p Full HD" --start 0 --end 10
cfa4-cli export --list-presets prores       # built-in + user presets (--data-dir for another library)
cfa4-cli --project p.fcproj exec export.queue.add preset="Apple ProRes 422 HQ" path=renders/ start=true wait=true
echo '{"id":"file.newBin","params":{"name":"Selects"}}' | cfa4-cli --project p.fcproj --save run -
cfa4-cli --bridge 127.0.0.1:9876 exec window.workspace.color   # the running app
```

`key=value` values are parsed as JSON when they can be (`3.5`, `true`, `[1,2]`), otherwise taken as
strings; dotted keys nest (`color.r=1`). `run` prints one JSON line per command
(`{"line","id","ok","result"|"error"}`) and stops at the first failure unless `--keep-going`.
`--save` writes back to `--project`; `--save-as path` writes elsewhere.

Runs that save over the project they opened take turns, so parallel scripts don't lose edits. Each
holds an OS lock on `.<name>.lock` next to the project from before it reads the file until it exits;
the next one says so on stderr, waits, and then edits what the first one saved. A crash releases the
lock, and the empty file left behind is harmless. Only these CLI runs take the lock: the desktop app,
`mcp`, and a `file.save` line in a script run without `--save` don't. OS locks can also be unreliable
over network shares and synced folders. If the lock can't be taken, the run warns on stderr and
saves anyway.

Media that is offline when it is needed (the file is missing, was made offline, or can't be read)
renders as the "media not found" placeholder. `export` and `render` then name each such item on
stderr (`item 8 a.mp4 (missing): /path/a.mp4`) and exit 1 after writing the output, so a moved or
unmounted media folder doesn't pass as a good render. `--allow-offline` accepts the placeholder
frames: the warning stays and the exit status is 0. The export result lists the same items as
`offlineMedia` (`[{item, name, path, status, error}]`, `status` as in `media.status`: `missing`,
`offline` or `unreadable`), and `[]` when every clip it drew was online; check before exporting with
`exec media.status` or `exec media.findMissing`.

`markers.exportCsv {path}` exports all markers in the active sequence, including colours hidden
in the UI and markers outside In/Out, sorted by start then id. The UTF-8 CSV has a header and CRLF
records; quotes, commas and embedded newlines are escaped. Columns are Sequence, Marker ID, Name,
Comment, Kind, Color, Start Timecode, End Timecode, Duration Frames, Start Ticks, Duration Ticks and
Frame Rate (exact numerator/denominator). Color uses the user's display label from Settings ▸
Labels. Timecodes include the sequence's start timecode and
drop-frame setting; End is exclusive, and a point marker's End equals Start. Duration Frames is
rounded down; tick columns preserve sub-frame timing (254016000000 ticks per second).
An empty sequence writes just the header. User text starting with a spreadsheet formula character
(`=`, `+`, `-`, `@`, including after whitespace) gets a leading apostrophe in the exported cell.
The export leaves the project, dirty flag and undo history untouched, works with locked tracks,
and uses the host's file service (atomic
on desktop, a download on web). It exports sequence markers only, not clip/source markers;
reports are limited to 100000 markers and a conservative 16 MiB output budget. Invalid timing or a
failed write reports an error. The menu opens the normal save dialog; cancelling writes nothing.

## 3. Verifying UI work

For any UI change, look at the result.

**Qt 6 GUI** (where new UI work goes, [qt-gui.md](qt-gui.md)): build the engine
(`cargo build --release -p cfa4-cli`), then run
`QT_QPA_PLATFORM=offscreen .venv/bin/cfa4-qt --demo --smoke --screenshot qt.png` and open the PNG;
`python/tests/test_qt_gui.py` drives the GUI in tests.

Screenshots you commit must follow [`docs/rules/assets.md`](../docs/rules/assets.md) §1: CFA4 only, openly licensed
media, sidecar and `ATTRIBUTION.md` entry.

# Part 2: developing CFA4

## 4. Orientation, in this order

1. [AGENTS.md](../AGENTS.md): absolute rules (assets, clean-room, licences).
2. [CLAUDE.md](../CLAUDE.md): working instructions and non-negotiables.
3. [target-app-parity.md](target-app-parity.md) for the summary (stage, readiness numbers), then
   [gaps.md](gaps.md) (the ranked shortfalls) and the other parity docs.
4. [architecture.md](architecture.md), then the README and tests of the crate you'll touch.
5. [contributing.md](contributing.md) (how to add things, gates) and [testing.md](testing.md).

Maintainers also keep a local planning folder, `plan/`. It is gitignored and not in the repository,
and holds the task-level plan, the status file and behaviour reference notes. If you don't have it,
everything you need to contribute is in the public docs above. Ask a maintainer for a task id.

## 5. Autonomous work loop

1. **Orient.** Pick the next task **of your own project**: the owner-approved plan, ADR or issue
   your session was started on (owner decision, 2026-10-31). Take its next open task in the order
   the plan gives; where the plan leaves the order open, choose the most logical one (dependencies
   first). A [gaps.md](gaps.md) entry or a maintainer status-file task counts only if it belongs to
   your project. **Never take a task from another project.** Read the relevant architecture section
   and crate README.
2. **Plan tests first.** Write down the acceptance test before writing code. For anything larger
   than a small fix, the plan (plan mode, see the usage budget in [CLAUDE.md](../CLAUDE.md)) also has:
   - **Requirements with ids** (R1, R2, …), each with a checkable acceptance test, and a short
     requirement → test → task table. Every requirement maps to at least one test.
   - **The PR split:** one topic per PR ([coordination.md](coordination.md) §2.2), the files each PR
     touches.
   - **Open owner decisions, listed, not assumed.** If the plan depends on a choice that §6 leaves to
     a human or that your approved plan leaves to the owner (scope, sources, thresholds, licences),
     write it down with your recommendation and stop before building the part that depends on it.
     Choices you can make yourself still follow §6.
   - **Excluded technologies.** A plan that excludes a technology or brings in an excluded one cites
     its `EX-NNN` row in [excluded-technologies.md](excluded-technologies.md) and updates the register
     in the same PR (owner decision 2026-11-29, CFA4-EXCLUSION-REGISTER-001 D3).
   - **Túlbonyolítás elleni védelem** before the plan is submitted: R1.14c in
     [CFA4-EGY-PROJEKT-EGY-TERV-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EGY-PROJEKT-EGY-TERV-001.md) §2 (Horváth István,
     2026-12-13 21:16, Europe/Budapest).

   (Owner decision 2026-11-14, from the CFA4-DEV-SPEC-KIT-001 pilot: these three habits proved
   useful; Spec Kit itself was not adopted, D13.)
3. **Implement and test.**
4. **Verify.** Run all gates (`cargo xtask ci`, then the tests: `cargo test --workspace --exclude cfa4-ui --release`; [contributing.md §3](contributing.md#3-quality-gates)). For UI work, run the app with `--control`, drive it
   and look at the screenshots (§3).
5. **Record.** Update the crate README (behaviour decisions, test results, limitations) and
   the progress docs when a milestone moves (the relevant parity doc and gaps.md, with their timestamps). Commit as `M<n>.<k>: …`, then move on to the next task of the same project. When your project
   has no open task left, stop and report; do not start another project.

**Cloud sessions: push and one-branch rules** (FINAL 1.2 of CFA4-DEV-AI-ORCHESTRATION-001, rule 8.15a and
D-C3 / TC-02, owner decision 2026-11-06; details in
[the FINAL 1.2 supplement](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md)).
* **Push after every green step (8.15a).** A cloud container can disappear at any time. After each green
  step, commit and push the branch. A session does not end with unpushed work.
* **One session = one container = one branch = at most one open PR (TC-02).** A session never pushes to
  another session's branch and never merges into `main` ([coordination.md](coordination.md) §1, §2.4).
  Within a session, parallel sub-agents may write only in their own git worktree with their own
  `CARGO_TARGET_DIR` (next paragraph).

For parallel agents, use one git worktree and one `CARGO_TARGET_DIR` per agent, and keep each crate
with one owner ([contributing.md §5](contributing.md#5-parallel-work-several-agents-or-worktrees)).

## 6. Decision rules

Inside your owner-approved plan, don't block on choices you can make yourself. A change to the plan itself is never one of them: it stops the work until the owner approves it ([coordination.md](coordination.md) §2.10).

- **Behaviour.** Match the publicly documented and observable behaviour of professional editors
  (help pages, published shortcut lists, using the app). Never inspect application internals
  ([`docs/rules/assets.md`](../docs/rules/assets.md) §2). If behaviour is undocumented, choose what editors most commonly
  expect and record the choice in the crate README.
- **Ask a human only about:**
  - licences outside the allowlist;
  - spending money;
  - publishing a release, or pushing to `main` (merging is the merge coordinator's, [coordination.md](coordination.md));
  - personal data;
  - destructive git operations;
  - anything AGENTS.md leaves unclear ("when in doubt, leave it out").
- **Other projects.** Never take over a task from another project. If your work overlaps or
  conflicts with another project (the same feature, shared files, contradicting plans), stop that
  part and report it to the merge coordinator ([coordination.md](coordination.md) §2.8). The owner
  and the coordinator decide together; **that decision is binding** and agents do not reopen it.

## 7. Definition of Done

A feature is done when:

- [ ] its command(s) are registered with label, menu path, shortcut (if any) and a parameter doc;
- [ ] engine tests cover it, including undo/redo and the disabled case;
- [ ] the UI is wired: menu, panel control and shortcut;
- [ ] every new interactive widget has an automation id;
- [ ] you have driven it through the control channel and reviewed a screenshot;
- [ ] all gates pass (`cargo xtask ci` and the tests, [contributing.md §3](contributing.md#3-quality-gates)), and new assets have sidecars;
- [ ] the crate README and the progress docs (docs/gaps.md, the parity docs) are updated where relevant;
- [ ] it is committed with its task id.

### Reporting progress honestly

[target-app-parity.md](target-app-parity.md) keeps two numbers: **feature breadth**
(does it exist?) and **ready for real work** (does it hold up?). When you update either:

- say how a number was obtained: *measured* (a test, a diff, a benchmark you ran) or *estimated*;
- count an approximation, a stub or a partly wired setting as such, never as done;
- record known bugs and limitations in the crate README and [gaps.md](gaps.md), not only
  what works;
- benchmarks state the machine, the load average and before/after on the same build;
- don't raise a percentage without evidence a reviewer can rerun.
