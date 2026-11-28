# CFA4-APP-CONTEXT-MODE-001 – C1 mérési jegyzőkönyv (2026-11-28)

**Terv:** [`CFA4-APP-CONTEXT-MODE-001-1.0.md`](../plans/CFA4-APP-CONTEXT-MODE-001-1.0.md) §4.1, C1 · **ADR:** [ADR 0017](../adr/ADR-0017-context-budget.md) · **Előzmény:** [C0 mérés](CTX-C0-MEASUREMENTS-2026-11-28.md)

## Módszer és korlátok

- `cfa4-cli mcp --demo [--budget N]` valódi stdio-n (JSON-RPC `tools/call`), a szám a visszaadott **tool-szöveg bájtja** (az MCP formázott, `to_string_pretty` kimenete; ezért nagyobb, mint a C0 tömör `run` kimenete).
- Dev build, felhős tároló, nem a referenciagép. A 200 klipes projekt: `timeline.place`, a hat demo médiából ismételve, V1 sáv.
- Bájt, nem token. A tokenbecslés (bájt/4) itt sem mért tokenizálás.

## Eredmények (bájt)

| Tool | Projekt | `--budget` nélkül | 16 KiB | 4 KiB |
|---|---|---|---|---|
| `project_inspect` | demo / 200 klip | 2 805 / 2 808 | változatlan | változatlan |
| `sequence_inspect` | demo (6 klip) | 48 531 | 9 486 | 1 450 |
| `sequence_inspect` | 200 klip | 923 918 | 9 013 | 1 455 |
| `command_list` (874 parancs) | – | 270 946 | 2 480 | 2 479 |

A határ alatti kimenet bájtra azonos a kapcsoló nélkülivel. A teljes tartalom a `ctx_get` tool-lal, lapozva vagy JSON Pointerrel kérhető vissza; a teszt a lapokból összerakott szöveget a motor közvetlen válaszával veti össze.

## Mit nem mutat

- A digest **információtartalma** nem mért: nem tudjuk, hány esetben elég az agentnek a kivonat, és hányszor kell a `ctx_get` (az egy plusz tool-hívás). A valódi megtakarítást ez dönti el; a `sequence.inspect` szűrése/lapozása (külön szál) a háló alatti nagyobb hatású megoldás.
- Export- és QC-napló, `jobs.list`: nem mért (nincs fixture).
- A 2000 klipes OOM (C0 §2) külön szálban vizsgált; a C1 a memóriát korlátozza (256 eredmény, 64 MiB összesen, 32 MiB egyenként), de a motor oldali felfutást nem érinti.

## Reprodukció

A mérőszkript: a fenti módszer; `cargo build -p cfa4-cli`, majd egy `initialize` + `tools/call` sorozat a `cfa4-cli mcp --demo --budget 16384` stdin-jén.
