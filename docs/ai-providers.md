# Local AI servers (ai.provider.*)

Status: **not Verified** against a real Ollama or LM Studio server (CFA4-AG-UI-INTEGRATION-001 F5). No AI feature of the editor sends text to these servers yet.

In the Qt GUI: Settings, AI, **Local AI Servers**. CFA4 keeps a list of servers that run on this computer and asks them which models they have.

- Only loopback addresses are accepted (for example `http://127.0.0.1:11434`).
- A server gets text only after a person marks it "Runs on this computer". CFA4 cannot check this claim. A model whose name ends in `:cloud` is shown as running in a cloud.
- The search for servers runs only when you press the button, and adds nothing by itself.
- Server keys are not supported yet.
- Only the server list is saved (`aiProviders` in the preferences). Model capabilities are asked again each time.

| Command | What it does |
|---|---|
| `ai.provider.list` | The saved servers. |
| `ai.provider.add` | Adds or replaces a server (`name`, `url`, optional `id`); it starts unmarked. |
| `ai.provider.declareLocal` | Marks or unmarks a server as running on this computer. `human_only` (R5.12). |
| `ai.provider.remove` | Removes a server. |
| `ai.provider.discover` | Looks at the known local ports. |
| `ai.provider.status` | Asks one server for its models. |

The engine never talks HTTP to a server itself: it starts `cfa4-provider-host` (next to `cfa4-cli`, or `CFA4_PROVIDER_HOST`) in the `providerHost` sandbox profile. Error codes are `AI_PROVIDER_{ADDRESS,INVALID,UNKNOWN,NOT_INSTALLED,HOST,SERVER}`.

Known limit: with `cfa4-cli serve --confine` (off by default) the provider host inherits the engine's confinement and does not start, so no server can be reached.
