# AI servers and providers (ai.provider.*)

Status: **not Verified** against a real Ollama, LM Studio, FCC or cloud provider (CFA4-AG-UI-INTEGRATION-001 F5, F6; [ADR 0027](adr/ADR-0027-ugynoki-feluletmodell-es-kulso-ai-vegpontok.md)). No AI feature of the editor sends text to these servers yet.

In the Qt GUI: Settings, AI, **Local AI Servers**.

## Where data may go

- A server on this computer is `http://127.0.0.1:…`; a provider over the internet is `https://…`.
- "Runs on this computer" is the person's own statement about a local server. CFA4 cannot check it.
- Any other destination (a proxy such as FCC, a cloud model, a provider) gets text only with a consent for this project, this endpoint at this address, and this kind of data (typed text or project text). Images, video, sound and secrets are never sent.
- The provider host leaves the computer only after "Allow providers outside this computer" (off by default).
- Consents are kept in the CFA4 database (`ai.provider_consent`): withdrawn, never deleted. Without the database nothing can be allowed and nothing is sent.

## Keys

A key is never typed into these commands, the preferences or a project. The host leases it from the secret broker (socket `CFA4_SECRET_BROKER_SOCKET`, else `$XDG_RUNTIME_DIR/cfa4/secret-broker.sock`) under the name that `ai.provider.list` returns as `keyName`. The name depends on the address, so a key is not sent to an endpoint that was pointed elsewhere. The broker must allow `cfa4-provider-host` as a helper by its hash. The GUI has no way to store a key yet.

## Commands

| Command | What it does |
|---|---|
| `ai.provider.list` | The saved servers, the external switch and the fallback order. |
| `ai.provider.add` | Adds a server (`name`, `url`, optional `id`, `needsKey`); it starts unmarked. |
| `ai.provider.declareLocal` | Marks or unmarks a server as running on this computer. `human_only` (R5.12). |
| `ai.provider.remove` | Removes a server. |
| `ai.provider.discover` | Looks at the known local ports, only when asked. |
| `ai.provider.status` | Asks one server for its models. |
| `ai.provider.allowExternal` | Lets the provider host leave the computer. `human_only`. |
| `ai.provider.consent.list` | The consents of the open project. |
| `ai.provider.consent.grant`, `…revoke` | Gives or withdraws a consent (`id`, `data`). `human_only`. |
| `ai.provider.fallback` | Saves the user's fallback order (nothing uses it yet). |

The engine never talks HTTP to a server itself: it starts `cfa4-provider-host` (next to `cfa4-cli`, or `CFA4_PROVIDER_HOST`) in the `providerHost` sandbox profile. Error codes are `AI_PROVIDER_{ADDRESS,INVALID,UNKNOWN,NOT_INSTALLED,HOST,SERVER,NO_STORE,NO_PROJECT,LEDGER}`.

Known limits: usage and cost are not recorded yet, because nothing sends a request; with `cfa4-cli serve --confine` (off by default) the provider host inherits the engine's confinement and does not start.
