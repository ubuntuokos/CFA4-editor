# cfa4-media-ops

The allow-listed [ffmpeg-skill](https://github.com/kajisho5/ffmpeg-skill) operations (pinned 2.22.1) as a Rust
API, run as a **separate process** with CFA4's own FFmpeg first on `PATH`. Plan:
[CFA4-FFMPEG-SKILL-PLAN-001](../../docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md). This is **not** a Claude/agent skill.

Phase F1 (this crate): `catalog` (allow-list), `request` (JSON request), `paths` (path rules), `plan`
(request → exact process, builds nothing), `runtime` (locations and `doctor`). Phase F2 adds the runner
(process group, sandbox, commit or roll-back, provenance).

```text
cfa4-cli media-ops list                 the operations and their parameters
cfa4-cli media-ops doctor               what is installed and usable (JSON; exit 1 when not ok)
cfa4-cli media-ops plan '<request>'     validate a request and print the plan (exit 2 = rejected)
cfa4-cli media-ops run  '<request>'     not available before F2
```

Request: `{"operation","inputs":[abs paths],"output":abs path,"params":{camelCase},"readRoots":[…],"workDir":abs dir,"timeoutSeconds"}`.
Exit codes: 0 done, 1 failed, 2 rejected (nothing ran).

Install for development: `scripts/dev/install-ffmpeg-skill.sh` (user directory, no sudo).
Overrides: `CFA4_FFMPEG_SKILL_DIR`, `CFA4_FFMPEG_BIN`, `CFA4_MEDIA_OPS_PYTHON`.
