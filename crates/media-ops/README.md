# cfa4-media-ops

The allow-listed [ffmpeg-skill](https://github.com/kajisho5/ffmpeg-skill) operations (pinned 2.22.1) as a Rust
API, run as a **separate process** with CFA4's own FFmpeg first on `PATH`. Plan:
[CFA4-FFMPEG-SKILL-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md). This is **not** a Claude/agent skill.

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

Regression and language tests (plan F6, chapter "Nyelvi támogatás"): `tests_run` (AC-03, AC-10, AC-15 against a fake
skill), `tests_i18n` (I18N-3: the child's environment and results are the same under `hu`, `ja` and `C`; I18N-5: accented,
CJK, Cyrillic, spaced and NFC/NFD names, a name that is not UTF-8 is `path_rejected`; I18N-6: hostile skill text is
bounded and never crashes), `apps/cfa4-cli/tests/media_ops_cli.rs` (exit codes 0/1/2). The real-skill parts run only with
`CFA4_FFMPEG_SKILL_DIR` and `CFA4_FFMPEG_BIN` set (the bin dir must not be a system dir: the adapter refuses a system
FFmpeg, AC-12). `tests_f6` (FFMPEG-SKILL AC-11 CPU and memory budget, AC-12 clean child environment and untouched host,
AC-14 sidecar complete and true, written in the same commit step as the outputs) and `apps/cfa4-cli/tests/media_ops_f6.rs`
(AC-04 loudness on both reference profiles, AC-05 frame-exact cut and silence, AC-06 sync and streams, AC-14 on the real
skill; judged by `cfa4-cli qc`, never by the skill's own report).

Install for development: `scripts/dev/install-ffmpeg-skill.sh` (user directory, no sudo).
Overrides: `CFA4_FFMPEG_SKILL_DIR`, `CFA4_FFMPEG_BIN`, `CFA4_MEDIA_OPS_PYTHON`.

## `denoise` (GPUOPEN-TECHNOLOGY-ADAPTATION-001 §15, F4/1a)

Starts the user's own `oidnDenoise` (CFA4 ships neither the program nor weights, R4.7) on PFM images:
closed parameters, clean environment, process group, time and memory budget, input hashes before and
after, validated output committed by hard link. Tested against fake programs; the real program and the
GPU are on the physical-test list.
