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
