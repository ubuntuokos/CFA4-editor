# CFA4-DEV-PLANNOTATOR-001 – PLR-F1 jelentés (Plan Intake és Renderer)

Állapot: **elkészült, átvételre vár** (2026-12-04). A terv: [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) (FINAL 1.0), [ADR 0017](../adr/ADR-0017-human-only-parancsok.md).
A terv és az ADR szövege változatlan, egyetlen eltéréssel: a repóban lévő másolatban a felső projekt nevét tartalmazó kifejezés helyett `„upstream módosítás tilos”` áll, mert a `python/tests/test_independence.py` az egész repót tiltott nevekre vizsgálja. Az E5 sor szövege ennek megfelelően módosult.

## Mi készült

| Munkacsomag | Tartalom |
|---|---|
| WP1 | terv, használati irányok, ADR 0017 a `docs/` alatt; R5.12 az `AGENTS.md`-ben; `human_only` kivétel a `CLAUDE.md` „Everything is a command” pontjában |
| WP2 | `cfa4-plan-review` (L2, I/O nélkül): beküldés ellenőrzése, `Not Provided`, Markdown-blokkmodell (`pulldown-cmark`, MIT), tartalom- és scope-kivonat |
| WP3 | `plan` séma v1 a `cfa4-store` migrációs rendszerében (`plan`, `agent_session_ref`, `plan_version`, `plan_section`, `audit_event`, `version_state_event`), hozzáfűzés-tiltó triggerek, szűkített app-jogok, `cfa4-db-setup` bővítés, `PlanStore`, hash-lánc ellenőrzés |
| WP4 | `human_only` jelölés a parancsregiszterben (`HUMAN_ONLY`, `Session::execute` elutasít, `execute_human` a GUI útja, `command.list` mutatja); `plan.submit/list/get/outline` a `cfa4-cli serve`-en; MCP `plan_submit` (jóváhagyó eszköz nincs) |
| WP5 | Qt: `Plan Review` panel (Window menü; Terv-lista, Outline, Dokumentum, Agent-kontextus; csak olvasás) |

## Render-spike (terv 4.4): döntés a **A változat**

500 szakasz, ~11 000 blokk: A (blokkmodell → `QTextDocument`) 0,09 s; B (`QTextDocument.setMarkdown`) 0,06 s. A sebesség nem dönt.
A B változat a nyers HTML-t jelölésként értelmezi (`<img src=…>`, `<b>` megmarad a dokumentumban), az A változatban a nyers HTML `html_source` blokk, szövegként jelenik meg, így egy terv nem tölthet be semmit a panelben. **Javaslat/eredmény: A.**

## Ismert korlátok (nem elhallgatva)

- A méretkorlátok ideiglenesek (`limits.rs`; 1 MiB tartalom, 300 karakter cím, 20 000 karakter mező, 50 000 blokk); Q-PR-14 szerint F1-ben mérés alapján a tulajdonos hagyja jóvá. Terhelési mérés nagy tervvel: **Not Provided** (csak a fenti 500 szakaszos próba).
- Unicode-normalizálás a kanonikus szövegben még nincs (F2 horgonyai előtt kell).
- A szűkített app-jogok (`REVOKE UPDATE, DELETE`) a triggerekkel együtt működnek; a jogosultság-ellenőrzés külön szerepkörös klaszteren még nincs tesztelve (az eldobható tesztklaszter superuser).
- A tesztek PostgreSQL 16-on futottak; a CFA4 PG 18-at kér (`CFA4_PG_REQUIRE=1` ezt kikényszeríti a CI-ban).
- Az agentenkénti MCP-támogatás kézi ellenőrzése (adapter-szerződés) **nem történt meg**: ebben a környezetben csak a szerver oldali teszt fut.
- `plan.*` metódusok kapcsolatot nyitnak kérésenként (F1-ben elég; gyorsítótárazás későbbi döntés).

## Kapu (F1) – eredmények

| Ellenőrzés | Eredmény |
|---|---|
| `cfa4-plan-review` egységtesztek (beküldés, `Not Provided`, blokkmodell, ellenséges bemenet, scope-hash) | 10 zöld |
| `cfa4-store` (73 teszt, köztük `plan::` 3: tárolás, hozzáfűzés-tiltás, törött lánc észlelése, rossz bemenet) | zöld |
| `plan_api` tesztek (UUIDv7, rossz paraméterek, nincs jóváhagyó metódus) | 3 zöld |
| `cfa4-engine` `human_only` tesztek | 3 zöld |
| `cfa4-automation` (köztük: `plan_submit` listázva, jóváhagyó eszköz nincs) | 24 zöld |
| `cargo xtask layers` | ok |
| `ruff`, `mypy` (strict), Python tesztek | lásd a PR-bizonyítékot |
