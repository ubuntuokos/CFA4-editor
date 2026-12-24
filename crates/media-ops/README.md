# cfa4-media-ops

The allow-listed [ffmpeg-skill](https://github.com/kajisho5/ffmpeg-skill) operations (pinned 2.22.1) as a Rust
API, run as a **separate process** with CFA4's own FFmpeg first on `PATH`. Plan:
[CFA4-FFMPEG-SKILL-PLAN-001](../../docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md). This is **not** a Claude/agent skill.

Phase F1: `catalog` (allow-list), `request` (JSON request), `paths` (path rules), `plan`
(request → exact process, builds nothing), `runtime` (locations and `doctor`). Phase F2: `outcome` (skill result →
CFA4 error kinds), `run` (process group, memory and CPU limit, SHA-256 of the sources before and after, staging and
commit by hard link or roll-back, provenance sidecar). The run is refused without a confining launcher
(`CFA4_MEDIA_OPS_LAUNCHER`, Landlock + seccomp; its `MediaOps` profile is a separate change in `cfa4-sandbox`).

```text
cfa4-cli media-ops list                 the operations and their parameters
cfa4-cli media-ops doctor               what is installed and usable (JSON; exit 1 when not ok)
cfa4-cli media-ops plan '<request>'     validate a request and print the plan (exit 2 = rejected)
cfa4-cli media-ops run [--unconfined] '<request>'   run it (exit 0 done, 1 failed and rolled back)
```

Request: `{"operation","inputs":[abs paths],"output":abs path,"params":{camelCase},"readRoots":[…],"workDir":abs dir,"timeoutSeconds"}`.
Exit codes: 0 done, 1 failed, 2 rejected (nothing ran).

`doctor` gives every check that is not `ok` a stable `code` (`runtime::CHECK_CODES`, for example `ffmpeg_too_old`, `pin_review_due`); the Qt6 panel maps the code, or the `error.kind`, to one translated text, and `detail` stays free English text shown only as "Details" (plan "Nyelvi támogatás", L3/L4). The crate itself translates nothing (L2).

Phase F4: the Qt6 window (Tools ▸ Video Tools ▸ Media Operations…) and its Job Monitor start `cfa4-cli media-ops list`,
`doctor` and `run --cancel-on-stdin` as their own processes (the engine process is confined and cannot run the
launcher or read arbitrary inputs). A job first asks the engine's task queue (`tasks.check`) whether there is room and
waits otherwise. Cancel writes a `cancel` line to the run's standard input (the end of the input cancels too); the
runner then stops the whole process group (AC-10).

Install for development: `scripts/dev/install-ffmpeg-skill.sh` (user directory, no sudo).
Overrides: `CFA4_FFMPEG_SKILL_DIR`, `CFA4_FFMPEG_BIN`, `CFA4_MEDIA_OPS_PYTHON`.

## `denoise` (GPUOPEN-TECHNOLOGY-ADAPTATION-001 §15, F4/1a)

Starts the user's own `oidnDenoise` (CFA4 ships neither the program nor weights, R4.7) on PFM images:
closed parameters, clean environment, process group, time and memory budget, input hashes before and
after, validated output committed by hard link. Tested against fake programs; the real program and the
GPU are on the physical-test list.
