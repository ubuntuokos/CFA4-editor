# Local AI inference runtime (aiRuntime.*)

Status: **In Progress, not Verified** (MAGNITUDE-RUNTIME-ADOPTION-001 F6). Experimental, for expert use.

The editor reaches the local inference runtime only through three engine commands, so the GUI, CLI, control channel and MCP all behave the same and the GUI never speaks HTTP itself:

| Command | What it does |
|---|---|
| `aiRuntime.status` | `notInstalled`, `stopped`, `running` (with the service's own status), `unreachable`. |
| `aiRuntime.start` | Starts the separate `cfa4-ai-service` process (loopback only, private random token). Needs `confirmExpert: true`, the user's yes to the expert-use warning. |
| `aiRuntime.stop` | Closes the service's stdin, which stops it; kills it after 5 s if it does not. |

The service and its installation are found only through `CFA4_AI_SERVICE` (the `cfa4-ai-service` binary) and `CFA4_MAGNITUDE_INSTALLATION` (its `installation.json`), both from the CFA4-AI_modules repository. Without both, the status is `notInstalled` and start refuses. Nothing is downloaded and nothing leaves this computer; the service environment is cleared except its token.

Not here yet: model registration, load and inference commands, and the Qt enable switch (it stays off and disabled until it is wired to these commands).

## Models and inference (synchronous)

`aiRuntime.models`, `aiRuntime.register`, `aiRuntime.load`, `aiRuntime.unload`, `aiRuntime.infer` and `aiRuntime.cancel` pass straight to the running service and return its answer or its own error message. They are **synchronous** (inference waits up to 10 minutes): queueing, priority and resource planning belong to the task queue (ACS-6), whose owner wires them in (owner decision 2026-12-18). The service admits a model only when the registry finds it ready (size and hash re-checked, licence accepted).

`aiRuntime.jobStart`, `aiRuntime.jobStatus` and `aiRuntime.jobCancel` run an ONNX model through the service: it checks compatibility, records the plan and the decision, runs the job in the ONNX worker and answers with the execution report (backend, device, compatibility, time, error). `jobStart` returns at once; `jobStatus` without a `jobId` reports the last job, which the Inference Runtime page shows. Nothing falls back to another device, and a path without validation evidence runs only with `allowExperimental`.

`aiRuntime.acceptLicense` is `human_only` (R5.12, ADR 0026): only the GUI's own user-gesture path may run it; the control channel, CLI and MCP refuse it. It was added to the `HUMAN_ONLY` list on the owner's decision of 2026-12-18 ("Felvegyem az aiRuntime.acceptLicense parancsot a human_only listába (ADR 0026)?" → "Igen, human_only"). The GUI dialog that calls it belongs to the Model Manager and is not built here.

## Error codes (AC-16)

A failed `aiRuntime.*` command carries `AI_RUNTIME_<KIND>: <English text>`. `<KIND>` is the service's error kind in capitals (`LICENSE_REQUIRED`, `MODEL_INTEGRITY`, `RESOURCE_REJECTED`, `TIMEOUT`, `ENGINE_CRASHED`… ; anything that is not a short `[a-z_]` word becomes `UNKNOWN`) or one of the engine's own: `NOT_INSTALLED`, `NOT_RUNNING`, `EXPERT_CONFIRM`, `START_FAILED`, `UNREACHABLE`, `UNREADABLE`. The Qt6 GUI shows a translated sentence chosen by the code (`python/cfa4_qt/ai_runtime_errors.py`; the sentences are in all 32 full catalogs, `i18n/required/CFA4-MAGNITUDE-RUNTIME-ADOPTION-001.keys`) and never the English text, which stays for the diagnostics export, the CLI, the control channel and the MCP. A missing or unknown code shows the generic sentence.
