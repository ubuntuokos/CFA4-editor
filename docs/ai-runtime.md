# Local AI inference runtime (aiRuntime.*)

Status: **In Progress, not Verified** (MAGNITUDE-RUNTIME-ADOPTION-001 F6). Experimental, for expert use.

The editor reaches the local inference runtime only through three engine commands, so the GUI, CLI, control channel and MCP all behave the same and the GUI never speaks HTTP itself:

| Command | What it does |
|---|---|
| `aiRuntime.status` | `notInstalled`, `stopped`, `running` (with the service's own status), `unreachable`. |
| `aiRuntime.start` | Starts the separate `cfa4-ai-service` process (loopback only, private random token). Needs `confirmExpert: true`, the user's yes to the expert-use warning. |
| `aiRuntime.stop` | Closes the service's stdin, which stops it; kills it after 5 s if it does not. |

The service is found only through `CFA4_AI_SERVICE` (the `cfa4-ai-service` binary of the CFA4-AI_modules repository). Without it the status is `notInstalled` and start refuses. With `CFA4_MAGNITUDE_INSTALLATION` (Magnitude's `installation.json`) the service runs Magnitude; without it, the local language model of the `cfa4-llm` package. Nothing is downloaded and nothing leaves this computer; the service environment is cleared except its token and `XDG_RUNTIME_DIR`.

Not here yet: model registration, load and inference commands, and the Qt enable switch (it stays off and disabled until it is wired to these commands).

## Models and inference (synchronous)

`aiRuntime.models`, `aiRuntime.register`, `aiRuntime.load`, `aiRuntime.unload`, `aiRuntime.infer` and `aiRuntime.cancel` pass straight to the running service and return its answer or its own error message. They are **synchronous** (inference waits up to 10 minutes): queueing, priority and resource planning belong to the task queue (ACS-6), whose owner wires them in (owner decision 2026-12-18). The service admits a model only when the registry finds it ready (size and hash re-checked, licence accepted).

`aiRuntime.acceptLicense` is `human_only` (R5.12, ADR 0017): only the GUI's own user-gesture path may run it; the control channel, CLI and MCP refuse it. It was added to the `HUMAN_ONLY` list on the owner's decision of 2026-12-18 ("Felvegyem az aiRuntime.acceptLicense parancsot a human_only listába (ADR 0017)?" → "Igen, human_only"). The GUI dialog that calls it belongs to the Model Manager and is not built here.
