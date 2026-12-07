# CFA4-DEV-PLANNOTATOR-001 – F0 terv (VÉGLEGES 1.0)

**Állapot:** JÓVÁHAGYVA, VÉGLEGES 1.0 (István, 2026-12-04; tartalma a korábbi 0.3). A döntések a 13. fejezetben, a kérdések mellett. **Nem implementációs engedély:** az F1 indítása külön tulajdonosi döntés. · **Dátum:** 2026-11-29 · **Verzió:** FINAL 1.0 (a 0.3 jóváhagyott tartalma, változtatás nélkül)
**Tárgy:** Egységes Plan Review és Approval felület a CFA4 AI Workspace-ben (a Plannotator donor adaptációja)
**Forrás:** a „CFA4-DEV-PLANNOTATOR-001 FINAL 1.0 – Developer Handoff” (a továbbiakban: *handoff*), a CFA4 repó `main` @ `dfe36032` (2026-11-29), a donor nyilvános anyaga (3. fejezet).
**Hely:** md-fájl, **nem PR és nem commit a repóban** (a tulajdonos szabálya). A `docs/plans/`-ba az F1 első PR-jával kerül, változatlan tartalommal (13. fejezet, Q-PR-12 döntése).
**Jelölések:** **[Ellenőrzött]** a repóban vagy a donor anyagában láttam; **[Javaslat]** az én tervezői javaslatom; **[Unknown]** / **[Not Provided]** nincs adat, nem találtam ki semmit.

> Ez a dokumentum terv, nem engedély. Nem módosítottam a repót, nem nyitottam PR-t, nem telepítettem és nem futtattam semmit. Az F1–F7 megkezdése külön tulajdonosi jóváhagyáshoz kötött (`AGENTS.md` R1.1, R1.2).

---

## 1. Összefoglaló

1. **Megvalósítható a CFA4-natív Rust/Qt6/PostgreSQL architektúrában**, új infrastruktúra és új adatbázismotor nélkül. A donor ötletei (inline annotáció, verziózott terv, emberi döntés, visszacsatolás az agentnek, inbox, vezetett review) adaptálhatók; a donor kódja nem kell, és nem is illik (Bun/TypeScript/React, böngésző + helyi HTTP-szerver).
2. **Javasolt felépítés:** új `cfa4-plan-review` Rust crate (tiszta logika: modell, Markdown-blokkok, horgonyok, diff, állapotgép, Scope Guard, export), új `plan` PostgreSQL-séma a meglévő `cfa4-store` migrációs rendszerében, `plan.*` motorparancsok a `cfa4-cli serve`-ben, vékony Qt6 felület a `python/cfa4_qt/panels/` alatt, agent-oldali bemenet a meglévő MCP-rétegen át.
3. **A legnagyobb valódi kockázat az „approval spoofing”:** a CFA4-ben az agentek ma is vezérelhetik a Qt ablakot (`--control`, MCP-híd, `ui.click`), és az adatbázist ugyanazon OS-felhasználó minden folyamata eléri. A jóváhagyásnak ezért **emberi-eredetű, csak a GUI-csőről elfogadott** parancsnak kell lennie, amely a „minden parancs MCP-ből is hívható” szabálytól kivételt kér (Q-PR-1). Teljes védelmet csak OS-szintű elkülönítés ad (4.6, 12. fejezet).
4. **A „jóváhagyás ≠ végrehajtási engedély” a CFA4 oldalán adatszinten és a CFA4 által vezérelt műveleteknél kikényszeríthető.** Egy külső agentet (Claude Code, Codex stb.) a CFA4 nem tud megállítani, ha az maga dönt a futtatásról. Ezt a korlátot kimondom, és a kikényszerítés csak a `.claude/settings.json`-hook jellegű, külön jóváhagyott eszközökkel erősíthető (Q-PR-6).
5. **A repóban nincs „AI Workspace”** [Ellenőrzött: nincs találat]. A Plan Review ezért vagy egy új, minimális „AI Workspace” fülcsoport első tagja lesz, vagy egy meglévő fül alá kerül (Q-PR-2).
6. **A handoff és a repó szabályai között 9 pontos eltérés/névütközés van** (2.5 fejezet). A fontosak: az „AI Orchestration” a repóban fejlesztési infrastruktúra (nem futásidejű modul), az F0–F9 és `PR-xx` jelölések ütköznek meglévőkkel, és a terv elhelyezési szabálya (md, nem PR) eltér a `coordination.md` §2.11-től.
7. **Javasolt fázisolás F1–F7**, minden fázis külön validációs kapuval (10. fejezet). Időbecslést nem adok: **[Not Provided]**.
8. **Eldöntött kérdés: 18** (13. fejezet, a „Döntés” oszlop; István 2026-12-04). Az F1 indításához már csak a tulajdonos kifejezett indítási döntése kell.

---

## 2. F0 – A CFA4 repó áttekintése

Módszer: csak olvasás a friss klónon. Elolvastam: `AGENTS.md`, `CLAUDE.md`, `docs/rules/*`, `docs/architecture.md`, `docs/qt-gui.md`, `docs/agents.md`, `docs/adr/ADR-0006/0008/0014`, `docs/plans/CFA4-TASKSTORE-PG-001.md`, `CFA4-SECURITY-001.md`, `CFA4-EVENT-FABRIC-001-1.0-CFA4-ILLESZTES.md`, `CFA4-AGENT-RULES-001.md`, `CFA4-AI-ORCHESTRATION-F2-001.md`, a FINAL 1.0/1.2 AI-orchestration tervet és az F0 v3 auditot, a BacklotHub G2-12 és G2-13 tervet, valamint a `crates/store`, `crates/tasks`, `python/cfa4_qt`, `python/cfa4_audit` releváns részeit. A teljes kódbázist nem olvastam végig.

### 2.1 Mi van meg (felhasználható)

| Terület | Állapot [Ellenőrzött] | Forrás |
|---|---|---|
| PostgreSQL | Egyetlen CFA4-klaszter (`cfa4-db-setup`), Unix-socket, modulonként saját séma + `cfa4_owner_<séma>` / `cfa4_app_<séma>` szerep. Séma-lista: `backlot, cfa4_audit, cfa4_files, tasks, ai, cache, mi, registry, train, cfa4_store`. | `crates/store/src/setup.rs:25-28`, ADR-0006, TASKSTORE-PG-001 |
| Migráció | Komponensenként beágyazott `up`/`down` lépések, egy tranzakcióban, advisory lock alatt, jegyzék: `cfa4_store.migration`. Komponensek: `tasks, ai, cache, mi`. | `crates/store/src/migrate.rs` |
| Séma-konvenciók | UUIDv7 azonosító kliensoldalon, `timestamptz`, `CHECK (length(..))` minden szövegmezőn, **séma határán át nincs idegen kulcs** (a `tasks` hivatkozás `text` id), jelentős JSON `jsonb`. | `migrate.rs` (AI/TASKS lépések) |
| Kimenőtár és értesítés | `tasks.outbox` + `LISTEN/NOTIFY` (`crates/store/src/listen.rs`); az Event Fabric kliens **még nincs** (EF-R1 előtt „implementáció nincs”). | `crates/store/README.md`, G2-12 |
| Auditnapló | ADR 0008: csak hozzáfűzés, hash-lánc, trigger tiltja az UPDATE/DELETE/TRUNCATE-et, `audit.verify`. A Python-oldal (`python/cfa4_audit`, SQL-migrációkkal) megvan; a Rust `cfa4-audit` crate **csak kanonikus formát + hash-t** ad (AU-1), adatbázis-kapcsolat nélkül. | ADR-0008, G2-01, `crates/audit` |
| Motor és GUI | A Qt6 GUI (`python/cfa4_qt`, PySide6) a Rust motort gyermekfolyamatként indítja (`cfa4-cli serve`), JSON-soros protokollon vezérli; menük és parancsok a motor parancsregiszteréből jönnek; a csővezetéket csak a GUI tartja. | `docs/qt-gui.md` |
| Agent-integrációs réteg | `cfa4-cli mcp` (headless vagy `--bridge 127.0.0.1:9876` a futó ablakhoz), vezérlőcsatorna `CFA4_CONTROL_TOKEN`-nel, `.mcp.json`. Minden motorparancs MCP-ből is elérhető. | `docs/agents.md`, `.mcp.json`, `docs/control-protocol.md` |
| Biztonsági terv | CFA4-SECURITY-001 (jóváhagyva 2026-11-11): Landlock/seccomp-profilok, külön folyamatok, AppArmor `userns` a Qt WebEngine-hez. B0–B2 indulhat, B3+ a Qt6-befejezés után. | `CFA4-SECURITY-001.md` |
| Ismert minták | `rules.toml` + paritásteszt (AI-orchestration F2/WP2) mint gépi szabályjegyzék; BacklotHub G2-13 review/jóváhagyás **verziókötött döntéssel, körökkel, közös `comment` táblával** (média-verziókra). | `docs/development/ai-orchestration/rules.toml`, G2-13 |
| Qt WebEngine | A függőségi zár (`requirements/linux-amd64.txt`) tartalmazza `pyside6-webengine`-t; az élő stúdió böngészőforrása Chromium-sandboxot használ. | `requirements/linux-amd64.txt`, SECURITY-001 II/3 |
| Rendszerszabályok | Linux x86_64 only, Rust első, Qt6/PySide6 minden új felületre, egui csak hibajavítás, nincs `unwrap`/`panic` teszten kívül, nincs `unsafe` a `platform` crate-en kívül, minden fordítás `i18n/<nyelv>.tsv`-ben. | `AGENTS.md` R2, R5 |

### 2.2 Mi nincs meg (hiány)

| Hiány | Következmény |
|---|---|
| **„AI Workspace” a GUI-ban vagy a tervekben** [Ellenőrzött: a repóban nincs találat] | A Plan Review helyét ki kell jelölni (Q-PR-2). A handoff „AI Workspace → AI Orchestration → Task Queue / Approval Center / Agent Inbox” fa **[Unknown]**, hogy létező vagy tervezett elemekre hivatkozik-e; a repóban egyik sem található ezen a néven. |
| **Futásidejű „AI Orchestration” modul** | A repó „AI Orchestration” projektje (`CFA4-DEV-AI-ORCHESTRATION-001`) **fejlesztési infrastruktúra** a CFA4 építéséhez: TC-01…TC-10, F0–F9, jóváhagyva 2026-10-29, felhős értelmezéssel (FINAL 1.2). Ebből a **TC-05 Approval & Gate Controller** (PR-merge, release, CI-kapu védelme) és a **TC-03 Context/Spec Bridge** érintkezik a Plan Review-val. Az AI-feldolgozási réteg (`ai` séma, `cfa4-ai-jobs`, modellregiszter) a *médiafeldolgozás* AI-ja, külön repóban tervezve (`CFA4-AI_modules`, nem elérhető ebben a munkamenetben). |
| **Agent-adapterek Codex/Copilot CLI/Gemini CLI/OpenCode felé** | A repóban csak MCP-kiszolgáló és vezérlőcsatorna van; konkrét adapter ezekhez nincs. Az egyes agentek hook-/plugin-lehetőségei **[Unknown]** ebben a tervben (csak a donor dokumentációjából ismerem a leírásukat, 3.5). |
| **Markdown-elemző és szöveg-diff Rust crate** | A `Cargo.lock`-ban nincs `pulldown-cmark`, `comrak`, `similar` (ellenőrizve). Új függőség kell, `cargo deny` és tulajdonosi jóváhagyás mellett (Q-PR-3). |
| **Rust oldali auditírás** | A `cfa4-audit` Rust-oldalon még nincs adatbázis-meghajtó; a Python-oldal kész. A Plan Review auditja ezért saját, ugyanazt a mintát követő táblát kap (5. fejezet, Q-PR-8). |
| **Szintaxiskiemelés a Qt felületen** | Nincs Rust-oldali és nincs Qt-beépített megoldás. A zárban van `pygments==2.21.0` (más csomag függősége; a felhasználás **[Unknown]**), ezért a GUI-oldali kiemelés jelölt, de külön döntés (Q-PR-5). |
| **Diagramrenderelés** | Nincs elszigetelt JS-futtató megoldás a szerkesztőben a Live Studio böngészőforrásán kívül. Az F1–F5 körben a diagram forrásszövegként jelenik meg. |

### 2.3 Hová illeszkedik a Plan Review

```
AI Workspace (új, minimális fülcsoport; Q-PR-2)
  └─ Plan Review  (új panel: python/cfa4_qt/panels/plan_review*.py)
        ▲ motorparancsok: plan.*  (cfa4-cli serve, JSON-soros csővezeték)
        │
  cfa4-engine ── plan.* parancsok ── cfa4-plan-review (új L2 crate, tiszta logika)
        │                                   │
        │                              cfa4-store: PlanStore (L5), új `plan` komponens
        │                                   │
        ▼                              PostgreSQL „cfa4” klaszter, séma: plan
  Agent-oldal: cfa4-cli mcp  →  plan_submit / plan_revise / plan_feedback_get / plan_status
              (jóváhagyó eszköz NINCS az agent-oldalon)
```

Rétegezés (`cargo xtask layers`): a `cfa4-plan-review` **L2** (a `tasks`, `edit`, `captions` mellett), mert csak szerializálást és tiszta logikát tartalmaz, I/O nélkül; a `PlanStore` a `cfa4-store`-ban (**L5**, ott a socket-I/O); a parancsok az `engine`-ben (**L4**). Nincs egui/winit/cpal függőség (R5.9).

### 2.4 Újrahasznosítandó meglévő elemek

| Meglévő | Felhasználás a Plan Review-ban |
|---|---|
| `cfa4-store` migrációs keret + `role.rs` | a `plan` komponens ugyanígy, saját `cfa4_owner_plan` / `cfa4_app_plan` szereppel |
| `tasks.transition` mintája | `plan.version_state_event`: csak hozzáfűzés, `from_state/to_state/by_actor/reason` |
| `tasks.outbox` + `listen.rs` | Inbox-események kibocsátása és GUI-ébresztés (Event Fabric nélkül is) |
| ADR 0008 hash-lánc és `cfa4-audit` kanonikus alak | a `plan.audit_event` láncolása |
| G2-13 verziókötött döntés, körök, `request_changes` mint új kör | fogalmi minta (tábla nem közös: a `backlot` séma a BacklotHubé, séma-határon át nincs idegen kulcs) |
| `rules.toml` + paritásteszt | a Scope Guard szabályjegyzéke |
| `cfa4-cli mcp` | az agent-oldali bemenet, új eszközökkel |
| `cfa4_qt` panelek, `IdTabBar`, `engine.commands` | a GUI szerkezete |

### 2.5 Eltérések és névütközések a handoff és a repó között

| # | Pont | Eltérés | Döntés (István, 2026-12-04) |
|---|---|---|---|
| E1 | „AI Orchestration” | A repóban fejlesztési infrastruktúra, nem futásidejű modul (2.2). | A handoff „AI Orchestration” alatt a *szerkesztőn kívüli agentek tervkészítését* érti; a dokumentum így használja, és a TC-05-tel való viszonyt a Q-PR-10 döntése rögzíti. |
| E2 | Fázisjelek F0–F7 | Ütköznek az AI-orchestration F0–F9 és E0–E6 jelöléseivel. | Előtag: **PLR-F0…PLR-F7** (Q-PR-11). |
| E3 | Tesztjelek PR-01…PR-22 | A „PR” a repóban a pull requestet jelenti. | Előtag: **PLR-T01…PLR-T22**, a számozás a handoffé marad (Q-PR-11). |
| E4 | Terv elhelyezése | A handoff és a tulajdonos szabálya: md, nem PR. `coordination.md` §2.11 és `AGENTS.md` R1.14: terv a `docs/plans/`-ba, PR-ral. Az F2-tervnél (D-F2-4) a jóváhagyás után kerül a repóba. | Ugyanez itt: a jóváhagyás után a terv az F1 első PR-jával kerül a `docs/plans/`-ba (Q-PR-12). |
| E5 | „upstream módosítás tilos” | A repóban a régi upstream-márkanevek tiltottak (`python/tests/test_independence.py`; R3.5), kivéve a jogi közleményeket, ezért a handoff idézett szabálya itt névtelenül szerepel. A Scope Guard szabályszövege és a repóba kerülő dokumentum nem tartalmazhatja a nevet. | A szabály a repóban „upstream-eredetű, változatlanul tartandó útvonalak” (útvonallista, nem név); a pontos lista **[Unknown]**, F5-ben a tulajdonos adja (Q-PR-9). |
| E6 | „Python csak indokolt esetben” | R5.7: minden új felület a PySide6-ban készül; R5.4a: Python az üzleti logikához csak szerkesztőfolyamaton kívül. | A Python **kizárólag a Qt-felület**; az üzleti logika, tárolás, diff, horgonyok Rustban. |
| E7 | „localhost-only, session token, CSRF” | Natív Qt-felületnél nincs HTTP-szerver, ezért nincs mit védeni CSRF-fel. | A követelményt a megfelelő natív védelemre fordítom (9. fejezet): nincs hálózati figyelő, csővezetékes csatorna, challenge-token. |
| E8 | „Minden parancs” (CLAUDE.md) | A jóváhagyó parancsok nem lehetnek MCP-ből hívhatók. | A kivétel megadva: `human_only` parancsosztály, ADR-0017 és R5.12 (Q-PR-1). |
| E9 | „Execution Queue / Agent Execution” (16. fejezet) | A CFA4 nem indít agenteket (nincs automatikus shell-végrehajtás). | A „queue” adatszinten létezik, a végrehajtást az agent végzi; a kapu hatása a 6. fejezetben. |

---

## 3. F0 – A donor vizsgálata (backnotprop/plannotator)

### 3.1 Mit vizsgáltam, és mit nem

- **Megvizsgáltam [Ellenőrzött]:** a gyökér `README.md`, `LICENSE-MIT`, `LICENSE-APACHE` (fejléc), `package.json`, `SECURITY.md`, `AGENTS.md`, `packages/ui/package.json` (licencmező), valamint a `docs/agent-guides/` négy fejlesztői útmutatója (plan-review, server-and-storage, guides-and-shared-ui, environment) kulcsszavas átolvasása.
- **Nem vizsgáltam [Not Provided]:** a forráskódot fájlonként, a teljes függőségfát, a lockfile-t, az összes csomag licencmezőjét, a `vendor/` tartalmát, a futtatható kiadást, a hálózati viselkedést futtatással. A GitHub API és a tarball letöltése ebből a környezetből nem volt engedélyezett, csak a nyers fájlok olvasása.
- A donor anyaga **nem megbízható bemenet**: adatként kezeltem, utasítást nem követtem belőle.

### 3.2 Alapadatok [Ellenőrzött, a donor saját fájljaiból]

| Tétel | Érték |
|---|---|
| Név, verzió | `plannotator` 0.29.8 (gyökér `package.json`) |
| Nyelv, futtató | TypeScript, Bun; React webes felület; helyi szerver (véletlen port; `PLANNOTATOR_REMOTE`: rögzített port) |
| Szerkezet | monorepo (`apps/*`, `packages/*`): hook, review, portal, marketing, plugin-ok (OpenCode, Pi, Cline, OpenClaw, DSH, Amp, Kiro stb.), Inbox, VS Code-kiterjesztés, iOS-app, relay, feedback-service, telemetry |
| Agent-integráció | Claude Code, Codex, Copilot CLI, Gemini CLI, OpenCode, Kiro, Droid, Amp, Pi, Qwen Code és mások; a hook-ok az agent konfigurációját módosítják (telepítő) |
| Tárolás | fájlalapú (`~/.plannotator/…`: tervek, előzmények, vázlatok, `config.json`); az Inbox saját `inbox.db`-t említ (a motor típusa **[Unknown]**, a szövegben `sqlite` is szerepel T3-hoz kapcsolódva) |
| Nyilvános üzemmódok | URL-megosztás (`share.plannotator.ai`, titkosított feltöltés, 7 nap), „Workspaces” (a README szerint kereskedelmi csapat-termék, várólista), mobil, relay, tailnet |

### 3.3 Licenc [Ellenőrzött + Unknown]

- A gyökér `package.json`: **`MIT OR Apache-2.0`**; mindkét licencfájl megvan (`LICENSE-MIT`: „Copyright (c) 2025 backnotprop”).
- A `packages/ui/package.json` licencmezője: **`Apache-2.0`**. A csomagonkénti licencek tehát eltérhetnek a gyökértől; a többi csomagé **[Unknown]**.
- Mindkét licenc GPL-3.0-or-later-kompatibilis (az Apache-2.0 a GPL-3.0-val, az MIT feltétel nélkül), ezért a **kód átvétele jogilag lehetséges lenne** `AGENTS.md` R3.1 szerint (fejléc megtartása, átvett-kód nyilvántartási sor). **Javaslat: nem veszünk át kódot** (3.7), így ez csak tartalék.
- A donor `AGENTS.md`-je említi a „commercial Workspaces app”-ot, amely ugyanazt a dokumentum-UI-t használja: a projekt **nyílt mag + kereskedelmi termék** modell. Ez a nyílt részre nem jelent korlátot, de a jövőbeli drift és a licenc-változtatás kockázata miatt rögzíteni kell a vizsgált verziót.
- **Nem ellenőrzött [Unknown]:** a függőségek licencei (`@pierre/diffs` + a `vendor/pierre-diffs/*.tgz` csomag, `dockview-react`, `dompurify`, `marked`, `diff`, `sonner`, `@opencode-ai/sdk`), különösen a **`@anthropic-ai/claude-agent-sdk`**, amelynek feltételeit külön kell olvasni (általában nem GPL-kompatibilis). Ezek az F7 licencaudit tárgyai (DoD 20.), de mivel kódot nem veszünk át, függőségként sem kerülnek be.

### 3.4 Biztonsági és adatvédelmi megfigyelések [Ellenőrzött a donor dokumentációjából; nem futtattam]

| Megfigyelés | Következmény a CFA4-re |
|---|---|
| **Távoli módban a szerver `0.0.0.0`-n figyel, bejelentkezés nélkül** (README). | A CFA4-ben nincs hálózati figyelő; ez a minta kizárt. |
| **Napi anonim ping alapból bekapcsolva** (`NO_ANON_PING`-gal kapcsolható ki); a „launch switch” a `plannotator.ai/launch.json`-t kérdezi. | Kimenő hálózati forgalom: R3.4 és offline-first miatt tilos. Nincs átvétel. |
| **URL-megosztás külső szolgáltatáson**; Spaces/relay/tailnet/mobil. | Nyilvános megosztás kizárt (handoff 25.). |
| **Az agent konfigurációjának módosítása telepítéssel** (hook-ok, `curl … \| bash`). | Automatikus telepítés és konfigmódosítás tiltott; a CFA4 csak dokumentált, kézzel alkalmazható sablont ad (Q-PR-6). |
| Szabványos védelmek a leírás szerint: Host-allowlist minden szerveren, `Content-Security-Policy: sandbox` a melléklet-kiszolgálásnál, `nosniff`, útvonal-ellenőrzés (`/api/doc` 403), külön DOMPurify-példány a nyers HTML-hez, releváns SBOM + SLSA. | Jó minta a *követelményekre*; a megvalósítás a CFA4-ben természetesen más (9. fejezet). A donor megvalósítását nem auditáltam. |
| A donor tervei és jóváhagyásai **az agent saját folyamatának stdout-ján** térnek vissza (hook protokoll). | A CFA4-ben ez nem alkalmazható: az agent nem hitelesíthető csatorna a jóváhagyáshoz. |

### 3.5 Képességek adaptálhatósága (a handoff 3. és 24. fejezete szerint)

| Donor-képesség | Donor-koncepció (a leírás alapján) | CFA4-adaptáció | Mit nem veszünk át |
|---|---|---|---|
| Plan review UI | Terv jelenik meg böngészőben; jóváhagyás/elutasítás; elutasításkor strukturált visszajelzés megy az agentnek | Háromoszlopos natív Qt panel (4. fejezet) | böngésző + helyi szerver |
| Inline annotáció | kijelölt szöveg + megjegyzés/törlés/globális megjegyzés típusok | 10 típusú annotáció (handoff 7.), szöveg-idézet horgony (7. fejezet) | a donor `AnnotationType` (DELETION/COMMENT/GLOBAL_COMMENT) és adatalakja |
| Verzióelőzmények és terv-diff | minden felülvizsgálat új verzió; a diff a változást mutatja | immutable verziók + szakaszos és strukturált diff (F2) | fájlalapú tár |
| Emberi jóváhagyás | hook-döntés (`allow`/`deny`) | verziókötött, csak-GUI jóváhagyás + külön végrehajtási engedély (6. fejezet) | a hook-protokoll |
| Feedback agentnek | a döntés az agent következő fordulójaként érkezik | verziókötött feedback-csomag, pull-alapú MCP-eszköz (F4) | stdout-vissza, nem blokkoló üzemmód |
| Unified Inbox | egy helyi ablak, ahol az agentek üzennek, kérdeznek | Agent Inbox: adatbázis-alapú eseménylista + NOTIFY (F4) | telefon, relay, tailnet, hangdiktálás |
| Vezetett review | az agent fejezetekre bontja a diffet | 10 pontos checklist, fejezetenkénti navigáció (F6); **nem** AI-generált | agenthívásos „Guide” generálás (nincs kötelező külső AI) |
| HTML/artifact review | renderelt HTML annotálása, élő oldal proxyval | izolált megjelenítés (F6, Q-PR-5) | élő alkalmazás-proxy, helyi címek megnyitása |
| Agent integrációk | plugin/hook minden agenthez | MCP-alapú közös adapter + kézi sablonok (4.7) | automatikus telepítő |
| Session workflow | fut a session, a review nem tartja fel | session-hivatkozás (`agent_session_ref`), újracsatlakozás (PLR-T15) | az Inbox „ébresztő” mechanizmusa |

### 3.6 Következtetés

**A Plannotator adaptációja indokolt a koncepciók szintjén.** A donor technológiája (Bun/React/HTTP) és üzemi modellje (böngésző, külső szolgáltatások, agent-konfiguráció módosítása) a CFA4 szabályaival ütközik, ezért **clean-room, CFA4-natív megvalósítás** javasolt. A donor a követelmény-gyűjtemény és a viselkedési referencia; a felhasznált ötletek forrását az F7 licenc-auditfájl listázza.

### 3.7 Kódátvétel [Javaslat]

- **Alapszabály: nincs kódátvétel.** Minden elem saját megírás, így nincs R3.1 szerinti nyilvántartási teher és nincs drift-kockázat.
- Ha később mégis szükség lenne egy donor-részletre: külön licenc-, dependency-, biztonsági és kompatibilitásvizsgálat, a fejléc megtartása és `ATTRIBUTION`/átvett-kód sor ugyanabban a commitban (R3.1, R4.2), a vizsgált donor-verzió (commit) rögzítésével.
- Kép- és ikonfájlok (a donor `.github/assets`) **nem** kerülnek át (R4.2: attribution kell; R4.3: bizonytalan licenc nem kerül be).

---

## 4. Célarchitektúra (CFA4-natív, local-first)

### 4.1 Komponensek

| Komponens | Hely | Felelősség |
|---|---|---|
| Plan Intake | `cfa4-plan-review` + `engine` | a beküldött terv ellenőrzése (méret, kódolás, kötelező mezők), `Not Provided` kezelése, verzió létrehozása |
| Plan Renderer (modell) | `cfa4-plan-review` | Markdown → **blokkmodell**: szakaszfa (H1–H6), blokkok, beágyazott kódblokk, táblázat, jelölőnégyzet, link; minden blokkhoz kanonikus szöveg és forrás-tartomány |
| Plan Renderer (megjelenítés) | `python/cfa4_qt/panels/plan_review_view.py` | a blokkmodell kirajzolása Qt-ben (4.4) |
| Annotation Engine | `cfa4-plan-review` | horgony képzése, újrahorgonyozás (7. fejezet) |
| Version Engine | `cfa4-plan-review` + `PlanStore` | immutable verziók, diff-ek, előzmények |
| Scope Guard | `cfa4-plan-review` | szabályalapú, determinisztikus ellenőrzés (8. fejezet) |
| Approval Gate | `cfa4-plan-review` + `engine` | állapotgép, challenge, jóváhagyás, külön végrehajtási engedély (6. fejezet) |
| Feedback Bridge | `engine` + MCP | verziókötött csomag az agentnek, revízió fogadása |
| Agent Inbox | `PlanStore` + GUI | események, szűrők, lezárás |
| Export | `cfa4-plan-review` | 7 formátum (F6) |
| GUI | `python/cfa4_qt/panels/plan_review*.py` | három panel + agent-kontextus + eszköztár |

### 4.2 Parancsfelület (minden műveletnek azonosítója van)

Az `engine.commands` regiszterben, `plan.` előtaggal. Az **elérhetőség** oszlop az új, szükséges megkülönböztetés (Q-PR-1):

| Parancs (példák) | Elérhetőség |
|---|---|
| `plan.list`, `plan.get`, `plan.outline`, `plan.versions`, `plan.diff`, `plan.findings`, `plan.inbox.list` | GUI, CLI, MCP, vezérlőcsatorna (csak olvasás) |
| `plan.submit`, `plan.revise` (új verzió, `based_on_version` kötelező) | MCP/CLI agent-oldali; a szerző az agent |
| `plan.annotation.add/edit/delete/reanchor`, `plan.review.save`, `plan.feedback.send` | csak GUI-ről (a felhasználó munkája), az agent nem hívhatja |
| **`plan.approval.begin`, `plan.approve`, `plan.request_changes`, `plan.reject`, `plan.approval.revoke`, `plan.execution.authorize`, `plan.execution.revoke`** | **human-only**: csak a GUI-csőről, érvényes challenge-dzsel; MCP/vezérlőcsatorna/CLI elutasítja |
| `plan.export.*` | GUI, CLI; nem módosít jóváhagyást (handoff 19.) |

### 4.3 Felület (handoff 4. fejezet)

Elérési hely: **AI Workspace → Plan Review** (Q-PR-2). Hárompaneles elrendezés **plusz** agent-kontextus sáv: A) Plan Outline (fejezetek, task-struktúra, függőségek, kockázatok, acceptance criteria, blocker lista), B) Plan Document, C) Review & Decisions, D) Agent Context (Agent ID, Session ID, Task ID, Project ID, Plan ID, Plan Version, agent státusz). Eszköztár: Approve Plan, Request Changes, Reject Plan, Save Review, Compare Versions, Export Plan, Send Feedback to Agent, Execution Status.

- Minden interaktív elem automation-azonosítót kap (CLAUDE.md), **kivéve** a human-only műveletek gombjait (4.6).
- Minden szöveg `i18n/<nyelv>.tsv`-ben (R5.8); billentyűzet-navigáció és KDE/Wayland működés a F7 UX-kapu része.
- A panel semmilyen hálózati kapcsolatot nem nyit; a motor csatornája a meglévő csővezeték.

### 4.4 Renderelés [Javaslat, F1-spike kapuval]

**Elv:** a horgonyok pontossága miatt a megjelenítendő szövegnek ugyanabból a kanonikus blokkmodellből kell jönnie, amelyből az engine a horgonyt számolja.

- **A változat (ajánlott):** a Rust crate adja a blokkmodellt (szakaszok, blokkok, soron belüli szakaszok, kanonikus sima szöveg); a Qt `QTextDocument`-et ebből építi (`QTextCursor`, `QTextCharFormat`, táblázat és lista Qt-objektumként), nem `setMarkdown`-nal. A kijelölés így pontosan leképezhető a kanonikus szöveg ofszetjeire. Nyers HTML-t nem jelenítünk meg (nincs mit futtatni).
- **B változat:** `QTextDocument.setMarkdown` (`MarkdownDialectGitHub`, `MarkdownNoHTML`). Egyszerűbb, de a kijelölt rész és a forrás-ofszet leképezése bizonytalan (ismétlődő szövegek), ezért annotációnál megbízhatatlan.
- **F1-spike (kapu):** mindkettőt 3 mintatervvel (kicsi, táblázatos, nagy) kipróbálom; a döntés mérés alapján (PLR-T02 nagy dokumentum, PLR-T03 horgonypontosság). Eredmény a F1 jelentésben.
- **Szintaxiskiemelés:** a kódblokk szövege kanonikus; a színezés pusztán megjelenítési réteg (pl. `pygments` a GUI oldalon, ha a Q-PR-5 jóváhagyja). Nem befolyásolja a horgonyt.
- **Diagram:** F1–F5-ben forrásszövegként (kódblokk) jelenik meg.
- **Nagy dokumentum:** szakaszonkénti lusta felépítés, hogy a UI-szál ne akadjon (PLR-T02; a terhelési küszöb **[Not Provided]**, F1-ben mérés alapján javaslom).

### 4.5 Agent-oldali bemenet (Plan Intake adapterek) [Javaslat]

A handoff szerint a CFA4 agent-integrációs rétegéhez kell illeszkedni. Ez ma: MCP-szerver és vezérlőcsatorna.

- **Közös adapter: MCP-eszközök** a `cfa4-cli mcp` kiszolgálóban: `plan_submit`, `plan_revise`, `plan_status`, `plan_feedback_get`, `plan_execution_status`. **Jóváhagyó eszköz nincs.** Minden MCP-képes agent (Claude Code, Codex, Copilot CLI, Gemini CLI, OpenCode, helyi agentek) ugyanezt használja. Az agentenkénti MCP-támogatás részletei **[Unknown]**; F1-ben agentenként egy kézi ellenőrzés kell (PLR-adapter-szerződésteszt).
- **Szabványos CLI és fájlbeadás:** `cfa4-cli plan submit <fájl.md|json>` olyan agenteknek, amelyek csak shellt használnak (a felhasználó indítja/engedélyezi).
- **Beküldési formátum:** Markdown + opcionális szerkezeti mezők (YAML-fejléc vagy JSON): Plan ID, Project ID, Agent ID, Session ID, Task ID, Title, Created At, Goal, Scope, Exclusions, Dependencies, Risks, Acceptance Criteria, Expected Output. **A hiányzó mező `Not Provided`, soha nem következtetett érték.** Szerkezeti mezőnek csak a kifejezett mező vagy egy rögzített fejléc-aliastábla pontos egyezése számít.
- **Agent-konfiguráció módosítása** (hook, `settings.json`, plugin): **nem történik meg automatikusan.** Ha a tulajdonos kéri, egy dokumentált, kézzel alkalmazható sablon készül (Q-PR-6).
- **Nem megbízható bemenet:** a terv szövege, a metaadat és a melléklet mind adat; semmilyen eleme nem hajtható végre (9. fejezet).
- **Agent-azonosság:** `agent_id` és `session_id` az agent *állítása*, nem hitelesített tény (a CFA4-nek nincs Identity szolgáltatása M1-ben; vö. ADR 0008 `actor_kind`). Az UI ezt „bejelentett” jelöléssel mutatja.

### 4.6 Approval spoofing elleni védelem – és annak határai [Javaslat]

**Fenyegetések:** (a) az agent MCP-n vagy vezérlőcsatornán hívja a jóváhagyást, (b) az agent `ui.click`/`ui.key` automatizálással megnyomja az Approve gombot, (c) az agent közvetlenül az adatbázisba ír (az OS-felhasználó azonos), (d) hamis `agent_id`/`session_id`, (e) régi verzióra szóló jóváhagyás felhasználása.

**Védelmek:**

1. **Human-only parancsosztály** (4.2): a motor a kérés *csatornáját* is ismeri (GUI-cső / vezérlőcsatorna / headless MCP-CLI), és a human-only parancsot csak a GUI-csőről fogadja. A csővezetéket csak a GUI tartja (`docs/qt-gui.md`: „No network. The engine talks only over its stdin/stdout pipes”).
2. **Challenge:** `plan.approval.begin` egy 60 másodperces, egyszer használatos tokent ad vissza, amely a `plan_version_id`, a `content_sha256`, a `scope_sha256` és a nyitott BLOCK-találatok listájának kivonatához kötött. A döntés (`plan.approve`) csak ezzel együtt érvényes; így a jóváhagyás **konkrét tartalomhoz és hatókörhöz** kötött, és egy közben létrejött új verzió érvényteleníti.
3. **Automatizálás-tiltás:** a human-only gombok nem kerülnek be a `ui.elements` / `ui.click` regiszterbe; a vezérlőcsatorna ezekre hibát ad. A jóváhagyás **megerősítő párbeszédablakot** mutat (verziószám, tartalom-kivonat röviden, nyitott blockerek, Scope Guard-összegzés).
4. **Auditálás:** minden döntés hash-láncolt auditeseményt ír ugyanabban a tranzakcióban (6. és 5. fejezet); az `audit.verify` kimutatja az utólagos módosítást.
5. **Szétválasztott napló:** jóváhagyási napló és végrehajtási napló külön eseménytípusok és külön szerepkörök (handoff 17: „approval/execution log szeparáció”).

**Határ (kimondva):** az agent és a CFA4 ugyanazon az OS-felhasználón fut, az adatbázis-hozzáférés felhasználói `peer` alapú (`cfa4map`), ezért egy **rosszindulatú, ugyanazon felhasználóként futó agent** elvben közvetlenül írhat az adatbázisba. A 4. pont ezt **észlelhetővé** teszi (a lánc és a challenge-ellenőrzés a megjelenítéskor és az `audit.verify`-ban), de **nem akadályozza meg**. A megakadályozás OS-szintű elkülönítést kíván (agent korlátozott Landlock/seccomp-profillal, vagy külön OS-felhasználó), amelynek terve a CFA4-SECURITY-001 B1/B3 fázisaiban van (B3 a Qt6-befejezés után). Q-PR-7 döntése: az „észlelhető, de nem megakadályozott” szint az F3–F7 alatt elfogadott.

---

## 5. Adatmodell-javaslat (PostgreSQL, új `plan` komponens)

### 5.1 Illeszkedés

- Új komponens a `crates/store/src/migrate.rs`-ben (`components()`: `("plan", PLAN)`), a `setup.rs` `SCHEMAS` és `MIGRATE_SCHEMAS` listájának bővítésével (`cfa4_owner_plan`, `cfa4_app_plan`). **Ez a `cfa4-db-setup` (gyökérparancs) módosítása**, amelyet a meglévő klasztereken újra kell futtatni (a parancs idempotens). **Új adatbázis-motor nincs; a pgvectorra nincs szükség.**
- Saját séma, **séma határán át nincs idegen kulcs**: a `tasks`-ra `task_id text`, a projektre `project_ref text` hivatkozik (a BacklotHub produkció-azonosítója is csak szöveges hivatkozás).
- **Fontos eltérés a meglévő mintától:** a `migrate.rs` `ensure_app_privileges` jelenleg minden komponens app-szerepének `SELECT, INSERT, UPDATE, DELETE` jogot ad minden táblára. A `plan` komponensnél a csak-hozzáfűzés táblákra ez **nem elfogadható**: (1) triggerek tiltják az UPDATE/DELETE/TRUNCATE-et (ADR 0008 minta), és (2) a jogosítás a komponens szerint szűkíthető kell legyen. Ez a `cfa4-store` kismértékű módosítása (Q-PR-8).
- Plan Review **adatbázis nélkül nem működik** (a jóváhagyási előzmények biztonsági okból nem kerülhetnek memóriába): hiányzó klaszternél a panel kezelt hibaüzenetet ad a `cfa4-db-setup`-pal (R2.1, ADR 0006). A szerkesztés, lejátszás, mentés nem érintett.
- A méretek és határok (terv-tartalom maximális mérete, melléklet-limit) **[Not Provided]**; F1-ben javaslom, mérés után (szám nem szerepel itt kitalálva). A séma `CHECK`-ekkel kényszeríti.

### 5.2 Entitások és a handoff 15. fejezete

| Handoff-entitás | Tábla(k) | Változtathatóság |
|---|---|---|
| Plan | `plan.plan` | csak `title` és `archived_at` változhat (auditálva) |
| PlanVersion | `plan.plan_version` | **teljesen immutable** (trigger) |
| PlanSection | `plan.plan_section` | immutable |
| PlanAnnotation | `plan.annotation`, `plan.annotation_revision`, `plan.annotation_link` | a szöveg szerkesztése új revízió; törlés tombstone + audit; horgony-átvitel új link-sor |
| PlanReview | `plan.review` | státusz a `plan.version_state_event`-ből |
| PlanDecision | `plan.decision` | csak hozzáfűzés |
| PlanApproval | `plan.approval` | csak hozzáfűzés; visszavonás új döntés |
| AgentSessionRef | `plan.agent_session_ref` | `last_seen_at` kivételével immutable |
| ReviewFinding | `plan.finding`, `plan.finding_ack` | csak hozzáfűzés |
| PlanExecutionRef | `plan.execution_auth`, `plan.execution_event` | csak hozzáfűzés |
| ReviewAuditEvent | `plan.audit_event` | csak hozzáfűzés, hash-lánc |
| PlanAttachment | `plan.attachment` | immutable; a bájtok fájlként (tartalomcímzett), nem sorban |
| (Inbox) | `plan.inbox_event` | állapotváltás auditált |

### 5.3 DDL-vázlat (a legfontosabb táblák; véglegesítés F1–F3-ban)

```sql
CREATE SCHEMA plan;

CREATE TABLE plan.plan (
    id uuid PRIMARY KEY,                                   -- UUIDv7, kliensoldalon
    project_ref text NOT NULL CHECK (length(project_ref) BETWEEN 1 AND 256),
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz
);

CREATE TABLE plan.agent_session_ref (
    id uuid PRIMARY KEY,
    agent_kind text NOT NULL CHECK (length(agent_kind) BETWEEN 1 AND 64),   -- bejelentett, nem hitelesített
    agent_id text NOT NULL CHECK (length(agent_id) BETWEEN 1 AND 256),
    session_id text NOT NULL CHECK (length(session_id) BETWEEN 1 AND 256),
    task_id text CHECK (length(task_id) <= 256),                            -- nincs FK a tasks sémába
    project_ref text NOT NULL CHECK (length(project_ref) <= 256),
    first_seen_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (agent_id, session_id, task_id)
);

CREATE TABLE plan.plan_version (
    id uuid PRIMARY KEY,
    plan_id uuid NOT NULL REFERENCES plan.plan (id),
    version_no integer NOT NULL CHECK (version_no > 0),
    based_on_version_id uuid REFERENCES plan.plan_version (id),
    content text NOT NULL,                                  -- a méretkorlát CHECK-je F1-ben dől el [Not Provided]
    content_sha256 text NOT NULL CHECK (content_sha256 ~ '^[0-9a-f]{64}$'),
    scope_sha256 text NOT NULL CHECK (scope_sha256 ~ '^[0-9a-f]{64}$'),   -- a szerkezeti mezők kanonikus kivonata
    meta jsonb NOT NULL,                                    -- Goal, Scope, Exclusions, ...; hiány = "not_provided"
    author_kind text NOT NULL CHECK (author_kind IN ('agent', 'user', 'import')),
    agent_session_ref_id uuid REFERENCES plan.agent_session_ref (id),
    change_summary text CHECK (length(change_summary) <= 16384),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (plan_id, version_no)
);
-- trigger: BEFORE UPDATE OR DELETE OR TRUNCATE -> kivétel (immutable); ugyanez plan_section, attachment

-- A "státusz" nem oszlop: állapot = a verzió utolsó eseménye (mint tasks.transition)
CREATE TABLE plan.version_state_event (
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    seq integer NOT NULL,
    from_state text NOT NULL,
    to_state text NOT NULL CHECK (to_state IN ('draft','in_review','changes_requested','rejected',
                                              'approved','execution_ready','executing','completed')),
    actor_kind text NOT NULL CHECK (actor_kind IN ('user', 'agent', 'system')),
    actor_ref text NOT NULL,
    reason text NOT NULL CHECK (length(reason) <= 4096),
    audit_seq bigint NOT NULL,                              -- a plan.audit_event.seq-re mutat
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (version_id, seq)
);

CREATE TABLE plan.annotation (
    id uuid PRIMARY KEY,
    plan_id uuid NOT NULL REFERENCES plan.plan (id),
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),           -- konkrét verzióhoz kötött
    section_key text NOT NULL,
    type text NOT NULL CHECK (type IN ('comment','correction','missing_requirement','scope_violation',
        'risk','question','blocking_issue','acceptance_change','dependency','decision')),
    anchor_exact text NOT NULL,                                           -- kijelölt kanonikus szöveg
    anchor_prefix text NOT NULL DEFAULT '',
    anchor_suffix text NOT NULL DEFAULT '',
    text_hash text NOT NULL CHECK (text_hash ~ '^[0-9a-f]{64}$'),
    start_offset integer NOT NULL CHECK (start_offset >= 0),               -- a szakasz kanonikus szövegében
    end_offset integer NOT NULL CHECK (end_offset >= start_offset),
    author_ref text NOT NULL,
    status text NOT NULL CHECK (status IN ('draft','open','addressed','resolved','withdrawn')),
    resolution_state text NOT NULL DEFAULT 'none' CHECK (resolution_state IN ('none','accepted','rejected','deferred')),
    agent_response text CHECK (length(agent_response) <= 16384),
    created_at timestamptz NOT NULL DEFAULT now()
);
-- annotation_revision: szerkesztések (új sor); annotation_link: (annotation_id, to_version_id,
--   outcome IN ('carried','needs_reanchor','orphaned','reanchored_by_user'), új ofszetek) – append-only

CREATE TABLE plan.decision (
    id uuid PRIMARY KEY,
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    kind text NOT NULL CHECK (kind IN ('approve','request_changes','reject','revoke_approval')),
    comment text NOT NULL DEFAULT '' CHECK (length(comment) <= 16384),
    decided_by text NOT NULL,                                              -- OS-felhasználó (ADR 0008 #41)
    challenge_digest text NOT NULL CHECK (challenge_digest ~ '^[0-9a-f]{64}$'),
    content_sha256 text NOT NULL, scope_sha256 text NOT NULL,              -- a jóváhagyáskor látott kivonatok
    audit_seq bigint NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE plan.execution_auth (                                         -- külön a jóváhagyástól
    id uuid PRIMARY KEY,
    approval_decision_id uuid NOT NULL REFERENCES plan.decision (id),
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    allowed_scope jsonb NOT NULL,                                          -- engedélyezett repó/útvonal/ág/művelet-lista
    task_id text,                                                          -- nincs FK
    authorized_by text NOT NULL,
    expires_at timestamptz,
    audit_seq bigint NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);
-- execution_event: (auth_id, seq, kind IN ('revoked','started_reported','report','completed_reported')...)

CREATE TABLE plan.audit_event (
    seq bigserial PRIMARY KEY,
    prev_hash text NOT NULL, hash text NOT NULL,                           -- SHA-256 lánc, cfa4-audit kanonikus alak
    kind text NOT NULL, subject_id uuid, actor_kind text NOT NULL, actor_ref text NOT NULL,
    payload jsonb NOT NULL, at timestamptz NOT NULL DEFAULT now()
);
-- trigger: UPDATE/DELETE/TRUNCATE tiltva; a személyes szöveg (megjegyzés tartalma) nem kerül a láncba, csak a kivonata
```

Kapcsolati szabályok teljesülése: Plan→több Version (`plan_id`, `version_no`); Annotation konkrét Version-höz kötött; Approval egyetlen Version-ra érvényes (`decision.version_id` + kivonatok); az AgentSessionRef a Plan–Task kapcsolatot tárolja (`task_id` szöveges hivatkozás); az Execution külön `execution_auth` alapján; az audit utólag nem módosítható (trigger + hash-lánc).

### 5.4 Invariánsok (tesztelendő, PLR-T06, T10, T11)

1. Új verzió beszúrása **nem módosít** korábbi sort. Az előző verzió jóváhagyása történeti marad; az új verzió `draft → in_review` állapotról indul, jóváhagyás nélkül.
2. „Érvényes jóváhagyás” = a verzió **legutóbbi** döntése `approve`, a rögzített `content_sha256` és `scope_sha256` megegyezik a verzióéval, és nincs későbbi visszavonás. Ez származtatott lekérdezés, nem tárolt jelző.
3. Egy `execution_auth` csak olyan verzióra adható, amelynek érvényes jóváhagyása van, és **csak a felhasználótól** (human-only parancs).
4. Scope-változás (`scope_sha256` eltér az előző jóváhagyottétól) esetén az új verzió új jóváhagyást kér; erre nincs „örökölt jóváhagyás”.

---

## 6. Állapotgép és kapuk

```
draft ──submit──► in_review ──request_changes──► changes_requested ──új verzió──► (új verzió: in_review)
                      │ ──reject──► rejected  (végállapot a verzióra; folytatás: új verzió)
                      └─approve──► approved ──authorize_execution──► execution_ready
                                      │                                   │ jelentés az agenttől (adat)
                                      └─revoke──► in_review               ▼
                                                              executing ──► completed
```

- **Jóváhagyás csak felhasználói döntés** (4.6); az agent `plan.revise` hívása soha nem lép `approved`/`execution_ready` állapotba. A verzió létrehozója nem hagyhatja jóvá (az `actor_kind='agent'` döntést a séma `CHECK`-je és az engine egyaránt elutasítja).
- **Request Changes** nem ad végrehajtási engedélyt, és a verzió végállapota; a folytatás új verzió (a G2-13 mintája).
- **Approval ≠ Execution Authorization:** külön parancs, külön tábla, külön audit-esemény, külön megerősítés; az engedély hatóköre (`allowed_scope`) a jóváhagyott `Scope`-ból kiindulva a felhasználó által szűkíthető, **automatikusan nem bővül**.
- **Mit jelent a „végrehajtás” a CFA4-ben:** a CFA4 **nem indít agentet és nem futtat parancsot** (nincs automatikus shell-végrehajtás). Az `execution_ready` állapot az agent számára lekérdezhető (`plan_execution_status` MCP-eszköz), a `executing`/`completed` az agent *jelentése* alapján kerül rögzítésre (adatként, hitelesítetlenül jelölve). **A kapu tehát megakadályozza, hogy a CFA4 *által vezérelt* művelet engedély nélkül fusson, és auditálhatóvá teszi az engedélyt, de egy külső agentet technikailag nem állít meg.** A technikai kikényszerítés a TC-05 és a `.claude/settings.json`-hook területe (az F2/WP4-ben külön jóváhagyás kell; Q-PR-6, Q-PR-10).
- **Revokálás:** jóváhagyás és végrehajtási engedély visszavonható (új döntés/esemény), az előzmény megmarad.
- **Export** nem módosít állapotot és nem ad engedélyt (handoff 19.), erre PLR-T17 külön ellenőrzés.

---

## 7. Annotáció-horgony és újrahorgonyozás [Javaslat]

**Horgony (a W3C Web Annotation „TextQuoteSelector” mintájára, saját megvalósításban):**
`section_key` + `anchor_exact` + `anchor_prefix`/`anchor_suffix` (rögzített hosszú kontextus) + `text_hash` (SHA-256 a kanonikus szövegen) + `start/end offset` a szakasz kanonikus szövegében (Unicode skalárértékekben). A kanonikus szöveg a Rust blokkmodell sima szövege (soron belüli jelölők nélkül, normalizált sortörésekkel), így a horgony független a Qt megjelenítésétől.

**Szakaszazonosító:** a fejléc-hierarchia útvonalából és az azonos fejlécek sorszámából képzett stabil kulcs; fejléc-átnevezés esetén a kulcs változik, ezért a horgonyozás **nem csak** a szakaszkulcsra támaszkodik.

**Újrahorgonyozás új verziónál (a PLR-T07 alapja):** minden meglévő annotációra egyetlen eredmény, soha nem találgatás:

| Eset | Eredmény | Automatikus? |
|---|---|---|
| a szakaszban az `anchor_exact` **pontosan egyszer** szerepel, a kontextus (prefix/suffix) is egyezik | `carried` (új ofszetek, új `annotation_link` sor) | igen |
| ugyanaz a szakaszban az `anchor_exact` **egyszer** szerepel, de a kontextus eltér | `needs_reanchor` | **nem**: a felhasználó erősíti meg |
| a szöveg több helyen szerepel, vagy a szakasz megszűnt/átkerült | `needs_reanchor` jelölt-listával | **nem** |
| a szöveg sehol nincs | `orphaned` | – (a felhasználó újrahorgonyozhat vagy lezárhat) |

- **Bizonytalan horgony sosem kerül automatikusan más szövegre.** Nincs „hasonló szöveg” (fuzzy) automatikus áthelyezés; fuzzy találat legfeljebb *jelölt-javaslat* a felhasználónak.
- Az eredeti annotáció az eredeti verzióhoz kötött marad (immutable kontextus); az új verzióban a link-sor mutatja a státuszát.
- Határesetek, amelyeket tesztelni kell: azonos mondat kétszer; táblázatcella szerkesztése; kódblokk módosítása; szakasz átnevezése; szakasz áthelyezése; Unicode-normalizálás és emoji; üres kijelölés; nagyon hosszú kijelölés (korlát **[Not Provided]**, F2-ben).

---

## 8. CFA4 Scope Guard [Javaslat]

**Elv:** determinisztikus, szabályalapú, **offline, külső AI és költség nélkül**. A szabályok `rules.toml`-jellegű jegyzékben vannak (azonosító, forrás-szabály a repóból, ellenőrzés típusa, súlyosság, magyarázat), verziózva; a találat mindig a **konkrét szakaszra és idézetre** mutat. **A Scope Guard nem módosítja a tervet** (handoff 13.), és nem hagy jóvá semmit.

| Szabály | Mire figyel | Forrás a repóban | Ellenőrzés módja | Alapérték |
|---|---|---|---|
| SG-01 Linux-only | Windows/macOS/ARM/Android/WASM célplatform említése vagy építése | `AGENTS.md` R5.1 | tiltott célplatform-kifejezések + kontextus | BLOCK |
| SG-02 Ubuntu 26.04 | más disztribúció/verzió mint cél | R5.1, `reference-machine.md` | kifejezés-ellenőrzés | WARN |
| SG-03 amd64 | más architektúra | R5.1 | kifejezés-ellenőrzés | BLOCK |
| SG-04 Rust/Cargo első | nem-Rust komponens indoklás nélkül | R5.4 | nyelv/eszköz említése + indoklás-szakasz hiánya | WARN |
| SG-05 Qt6 GUI | új felület egui/GTK/web/Electron | R5.7 | kifejezés-ellenőrzés | BLOCK |
| SG-06 Python indokolt | Python üzleti logika, nem Qt-felület/dev eszköz | R5.4a, R5.7 | kifejezés + hatókör | WARN |
| SG-07 PostgreSQL | **más** adatbázis-motor (SQLite, redb, MySQL, Mongo, …) | ADR 0006, TASKSTORE-PG-001 | kifejezés-ellenőrzés | BLOCK |
| SG-08 pgvector hatóköre | vektoradatbázis/pgvector a Media Intelligence-en kívül | TASKSTORE-PG-001 | kifejezés + szakasz | WARN |
| SG-09 Offline-first | kötelező hálózati/felhő/külső API függés | R3.4, VISION | kifejezés-ellenőrzés | BLOCK |
| SG-10 Local-first AI | kötelező felhős AI | VISION, `ai` séma szabálya | kifejezés-ellenőrzés | BLOCK |
| SG-11 Modell-letöltés | automatikus modelletöltés/telepítés | `ai.license_acceptance` (CFA4 nem szállít modellt, felhasználói letöltés + elfogadás) | kifejezés-ellenőrzés | BLOCK |
| SG-12 Repó-módosítás hatóköre | a tervezett fájl-/útvonallista a jóváhagyott `Scope`-on kívül | R1.3, R1.4 | a terv útvonalainak vetése a `Scope` mezőre | WARN/BLOCK |
| SG-13 Upstream változatlanul | védett (upstream-eredetű) útvonalak módosítása | R3.5, NOTICE | útvonallista **[Unknown]**, tulajdonos adja | BLOCK |
| SG-14 Felhő-függés | felhős szolgáltatás, fiók, megosztás kötelező | R3.4 | kifejezés-ellenőrzés | BLOCK |
| SG-15 Scope bővítés | a `Scope`/`Exclusions` az előző jóváhagyotthoz képest bővült | handoff 13. | `scope_sha256` + strukturált diff | BLOCK (új jóváhagyás kell) |
| SG-16 Automatikus telepítés/shell | tervezett automatikus csomagtelepítés, `curl \| bash`, automatikus parancsfuttatás | handoff 2. | kifejezés-ellenőrzés | BLOCK |
| SG-17 Hiányzó mezők | Goal/Scope/Exclusions/Acceptance Criteria `Not Provided` | handoff 5. | metaadat-ellenőrzés | WARN |

**Korlátok (kimondva):** a szabályok kulcsszavas/szerkezeti ellenőrzések; **hamis pozitív** (pl. „nem használunk SQLite-ot”) és **hamis negatív** is lehetséges. Ezért (1) minden találat idézetet és magyarázatot ad, (2) a felhasználó **találatonként megjelölheti elfogadottként** indoklással (auditált), (3) az ellenőrzés pontossága egy címkézett mintakészleten mérendő F5-ben (a készlet mérete és a küszöb **[Not Provided]**; F5 jelentésben javaslom). A profil (szabálylista) projektenként szűkíthető, de a CFA4-alapprofil szabályai csak tulajdonosi döntéssel lazíthatók.

**BLOCK és jóváhagyás viszonya (Q-PR-4):** a handoff szerint a Scope Guard „ne kényszerítsen approval-t”, és azt sem mondja ki, hogy BLOCK esetén a jóváhagyás tiltott-e. **Javaslat:** BLOCK-találat mellett a jóváhagyás **nem tiltott, de találatonkénti kifejezett, indokolt elfogadást kér** (`finding_ack`, auditálva, a challenge részeként); az `execution_auth` nem adható ki nyitott, el nem fogadott BLOCK-találat mellett.

---

## 9. Biztonsági modell (a handoff 17. fejezetének leképezése)

| Követelmény | Natív megvalósítás | Fázis |
|---|---|---|
| localhost-only alapműködés | nincs hálózati figyelő; a GUI és a motor csővezetéken beszél; az MCP-híd a meglévő `127.0.0.1` vezérlőcsatorna | F1 |
| session token | a vezérlőcsatorna meglévő `CFA4_CONTROL_TOKEN`-je; a human-only parancsokhoz nem elég (4.6) | – |
| CSRF-védelem | nincs HTTP/böngésző, így nincs CSRF-felület; a megfelelő védelem a challenge | F3 |
| agent output untrusted | minden bemenet adat, méret- és szerkezeti korlát, `catch_unwind` (R2.5), nincs `unwrap`/`panic` (R2.2) | F1 |
| HTML sanitization, script injection védelem | a Markdown nyers HTML-je **nem renderelődik**; HTML-melléklet alapból forrásnézet | F1/F6 |
| artifact sandbox | ha HTML-megjelenítés kell: Qt WebEngine elszigetelve, JS és hálózat tiltva, kérés-elfogó mindent blokkol, csak a beágyazott adat (`data:`), a CFA4-SECURITY-001 B6 mintájára; **külön döntés** (Q-PR-5), amíg nincs, nincs renderelés | F6 |
| URL kontroll, external resource blocking | linkek csak megjelenítve, kattintásra a rendszer-böngészőt **a felhasználó megerősítésével** nyitják; képek/erőforrások nem töltődnek be automatikusan | F1 |
| path validation | mellékletek és export: kanonizált útvonal, szimbolikus link tiltva, `..` tiltva, csak a felhasználó által választott célra írás (a CFA4-SECURITY-001 B5 mintája) | F1/F6 |
| plan command execution tiltása | a terv szövegéből semmilyen parancs, makró vagy hivatkozás nem fut; nincs shell-hívás (Semgrep-szabály R-ként) | F1 |
| approval spoofing védelem | 4.6 | F3 |
| approval/execution log szeparáció | külön eseménytípus és tábla (`decision`/`execution_event`), külön audit-kind | F3 |
| sensitive export kontroll | az export előtt összegzés (mit tartalmaz: megjegyzések, útvonalak, session-azonosítók); a felhasználó választja a tartalmat; mentés fájlba, nincs feltöltés | F6 |
| session recovery | az adatbázis az igazság; a GUI újraindításkor újrarajzol; a nem elküldött annotáció `draft` státusszal azonnal mentődik | F2–F3 |

Plusz [Javaslat]: a `cargo xtask`/CI Semgrep-szabály tiltsa a hálózati és shell-hívást a `cfa4-plan-review` crate-ben; fuzz-cél a Markdown-bemenetre és a beküldési formátumra (`docs/rules/never-crash.md` §0.8 mutációs fuzz-teszt olvasókra); a `plan` komponens szerepjogosultságait és triggereit külön teszt ellenőrzi.

---

## 10. Fázisok és validációs kapuk (F1–F7)

Minden fázis **külön tulajdonosi jóváhagyással** indul (R1.1/R1.2), külön ágon és legfeljebb egy PR-ral (R1.6), kész állapotban „Ready for review” (R1.12). Egy fázis akkor teljesített, ha a **kapu minden tétele PASS**; a `SKIPPED`/`BLOCKED`/`NOT_RUN` nem siker. A gate-eket a szokásos `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, `ruff`, `mypy` (szigorú), `pytest` adja (R6.1); a szűretlen napló a bizonyíték (R6.3). A kockázatos PR-okra CodeRabbit kell (R1.13; adatbázis-szerepek, jóváhagyási kapu, biztonság).

Relatív méret (nem időbecslés): S/M/L. **Időbecslés [Not Provided].**

### F0 – Architecture & Donor Validation *(ez a dokumentum)*

**Kapu:** a tulajdonos jóváhagyja ezt a tervet, és dönt a Q-PR-1…5 kérdésekről; a donor-vizsgálat eredménye elfogadott. **Kimenet:** jóváhagyott terv (md), döntési napló.

### PLR-F1 – Plan Intake & Renderer *(M)*

| | |
|---|---|
| Tartalom | `cfa4-plan-review` crate váz: modell, beküldési séma, `Not Provided` kezelés, Markdown-blokkmodell (H1–H6, kód, táblázat, lista, jelölőnégyzet, link, figyelmeztetés), kanonikus szöveg; `plan` komponens v1 (plan, plan_version, plan_section, agent_session_ref, audit_event, version_state_event) + `cfa4-db-setup` bővítés; `plan.submit/list/get/outline`; MCP `plan_submit`; `cfa4-cli plan submit`; Qt: AI Workspace → Plan Review váz (Outline + Document + Agent Context, csak olvasás); render-spike (4.4) |
| Függés | Q-PR-2, Q-PR-3, Q-PR-5; a `plan` komponens szerepek |
| Kapu (PASS kell) | **PLR-T01** Markdown render; **PLR-T02** nagy dokumentum stabilitás; **PLR-T19/T20** (render rész: nyers HTML nem jelenik meg és nem fut); PLR-T14 offline (render, mentés); adapter-szerződésteszt a támogatott agentekre (kézi ellenőrzés agentenként, **[Unknown]** amíg el nem végezzük); fuzz-célok futnak; layering/assets/deny zöld; **AC-01**, **AC-02** |
| Kilépés | egy valódi Claude Code-terv beküldhető és megjeleníthető a CFA4 UI-ban; a render-spike döntése dokumentált |

### PLR-F2 – Annotation & Versioning *(L)*

| | |
|---|---|
| Tartalom | annotáció (10 típus, horgony, revízió, tombstone-törlés), újrahorgonyozás (7. fejezet), immutable verziók triggerekkel, `plan.revise`, teljes/szakaszos/scope/AC/függőség/kockázat-diff, megjegyzés- és agent-válasz-előzmény, Compare Versions UI |
| Függés | F1 |
| Kapu | **PLR-T03** horgony; **T04** megjegyzés szerkesztés; **T05** törlés auditja; **T06** verzióképzés; **T07** orphan; **T08** diff; **T09** scope diff; trigger-/szerepteszt (UPDATE/DELETE az immutable táblákon elbukik); horgony-határeset-készlet (7. fejezet); **AC-03**, **AC-05**, **AC-06** |

### PLR-F3 – Review & Approval *(L, kockázatos PR)*

| | |
|---|---|
| Tartalom | review, döntések, challenge, human-only parancsosztály és csatorna-felismerés a motorban, automation-tiltás a döntési gombokra, megerősítő párbeszéd, jóváhagyás/visszavonás, **külön** végrehajtási engedély, hash-láncolt audit, jóváhagyási és végrehajtási napló szétválasztása, `plan_execution_status` MCP-eszköz |
| Függés | F2; **Q-PR-1, Q-PR-6, Q-PR-7, Q-PR-8** eldöntve |
| Kapu | **PLR-T10** jóváhagyás; **T11** érvénytelenítés; **T12** Request Changes; **T13** Reject; **T21** approval spoof (MCP-hívás, vezérlőcsatorna-hívás, `ui.click`, régi challenge, régi verzió, hamis agent-azonosító — mind elutasítva); `audit.verify`-szerű lánc-ellenőrzés; „approval nem indít végrehajtást” teszt (nincs mellékhatás a jóváhagyásra); **AC-07**, **AC-08**, **AC-10** |
| Megjegyzés | a 4.6 határa (ugyanazon OS-felhasználó) a jelentésben szerepel, nem hallgatjuk el |

### PLR-F4 – Feedback Bridge & Inbox *(M)*

| | |
|---|---|
| Tartalom | feedback-csomag (eredeti terv, verzió, review-eredmény, annotációk, globális megjegyzések, blockerek, szükséges változtatások, scope-korlátok, kizárások, acceptance criteria, döntéshivatkozások), `plan_feedback_get` és `plan_revise` (`based_on_version` kötelező; elavult alapra szóló revízió elutasítva), Change Summary, Agent Inbox (11 eseménytípus, szűrők, lezárás, válaszkövetés), `LISTEN/NOTIFY` GUI-frissítés |
| Függés | F3; Event Fabric nélkül (EF-R1 nincs): kimenőtár-minta előkészítve a későbbi csatlakozáshoz |
| Kapu | **PLR-T12** (review-roundtrip rész), **T15** session reconnect, **T16** inbox események; integrációs: AI Orchestration, Agent Session, Plan Revision, Feedback Bridge, Inbox; kritikus kockázat tesztje: **a feedback mindig a megfelelő verzióra megy** (hamis alap-verzió, két párhuzamos revízió); **AC-04** |

### PLR-F5 – Scope Guard *(M)*

| | |
|---|---|
| Tartalom | szabályjegyzék (8. fejezet) + paritásteszt a repó szabályaival, találatok persistálása verziónként, UI, találat-elfogadás indoklással, SG-15 diff-alapú ellenőrzés |
| Függés | F2 (strukturált diff), Q-PR-4, Q-PR-9 (védett útvonalak) |
| Kapu | **PLR-T18** Scope Guard; minden szabályhoz pozitív és negatív teszt; címkézett mintakészlet-mérés (hamis pozitív/negatív arány jelentve; a küszöböt a tulajdonos hagyja jóvá, **[Not Provided]**); a Scope Guard nem módosítja a tervet (teszt); a szabályszöveg a repóban márkanév-mentes (`test_independence`); **AC-09** |

### PLR-F6 – Guided Review & Developer Handoff *(M)*

| | |
|---|---|
| Tartalom | 10 pontos review checklist, fejezetenkénti navigáció, nyitott kommentek és blockerek kiemelése, változások mutatása, **nincs kényszerített jóváhagyás**; export: Markdown, JSON metaadat, Plan Diff Report, Review Summary, Approval Record, Developer Handoff, Acceptance Checklist; érzékeny-export összegzés; HTML/artifact izolált megjelenítés **csak** a Q-PR-5 jóváhagyásával |
| Függés | F3, F5 |
| Kapu | **PLR-T17** export (az export nem módosít jóváhagyást, nem ad engedélyt); **T19/T20** (HTML-artifact: injekció, scriptfutás-megelőzés); UX: navigáció, annotáció, blocker, diff, approval, billentyűzet; **AC-12** (teljes Developer Handoff, a handoff 19. fejezetének minden pontjával) |

### PLR-F7 – Integration Validation & Release Gate *(M)*

| | |
|---|---|
| Tartalom | PLR-T01…T22 teljes futtatás; integrációs ellenőrzések; UX és hosszú munkamenet (nagy kijelző, hosszú session, nagy dokumentum) a **referenciagépen** (KDE Plasma 6, Wayland, R3 kör, a gép adatait `docs/development/reference-machine.md`-ből veszem); **PLR-T22** helyreállítás (a motor megölése művelet közben, PG-újraindítás, a GUI összeomlása); biztonsági átvilágítás; donor-licenc- és átvett-elem-audit (jelentés: nincs kódátvétel, vagy a lista); dependency-audit (`cargo deny`, Python-zár); a DoD 20 pontjának igazolása |
| Kapu | **AC-01…AC-12** mind PASS bizonyítékkal; DoD 1–20 pontonként igazolva; nincs külön Plannotator alkalmazás; deferred-physical-tests sor a kihagyott fizikai tesztekről (R1.15); tulajdonosi átvétel |

### 10.1 Kapuk összefoglaló mátrixa

| Teszt | Fázis | | AC | Fázis |
|---|---|---|---|
| T01, T02 | F1 | | AC-01 intake és render | F1 |
| T03–T09 | F2 | | AC-02 navigálható fejezetek | F1 |
| T10, T11, T12 (döntés), T13, T21 | F3 | | AC-03 inline annotáció | F2 |
| T12 (roundtrip), T15, T16 | F4 | | AC-04 feedback roundtrip | F4 |
| T18 | F5 | | AC-05 immutable verziók | F2 |
| T17, T19/T20 (HTML) | F6 | | AC-06 helyes diff | F2 |
| T14 | F1 (alap), F7 (teljes) | | AC-07 csak-felhasználói jóváhagyás | F3 |
| T19/T20 (render rész) | F1 | | AC-08 verziókötött jóváhagyás | F3 |
| T22 | F7 | | AC-09 Scope Guard | F5 |
| Integráció/UX | F4, F6, F7 | | AC-10 külön végrehajtási engedély | F3 |
| | | | AC-11 offline review + audit | F3 (audit), F7 (teljes) |
| | | | AC-12 teljes Developer Handoff | F6 |

---

## 11. Offline-first és költség

- Minden funkció helyi: nincs felhő-fiók, nyilvános megosztás, kimenő hálózati hívás, telemetria és kötelező külső AI. A donor napi pingje és megosztása **nem** kerül át.
- A Scope Guard determinisztikus, **tokenköltség nélkül**. A vezetett review nem hív AI-t (a donor „Guide” funkciójának AI-generálása kimarad); későbbi, opcionális helyi-AI segítség külön terv tárgya, a felhasználó engedélyével és modellletöltés nélkül.
- A PostgreSQL helyi (Unix-socket); a PostgreSQL-függés ugyanaz, mint a `tasks`/`ai` komponenseké (ADR 0006).

---

## 12. Kockázati mátrix

A handoff 23. fejezete (Critical/High/Medium) kiegészítve a fent talált kockázatokkal.

| Szint | Kockázat | Kezelés (a tervben) |
|---|---|---|
| **Critical** | Agent feedback wrong version | verziókötött csomag, `based_on_version` kötelező, tartalom-kivonat; PLR-T12/T15 + hamis-alap teszt (F4) |
| **Critical** | Wrong plan approved | challenge a tartalom/scope-kivonathoz, megerősítő párbeszéd a kivonattal és a blockerekkel (F3) |
| **Critical** | Approval triggers execution | külön tábla és parancs; a CFA4 nem indít végrehajtást; „nincs mellékhatás” teszt (F3) |
| **Critical (új)** | Approval spoofing agenttől (MCP, `ui.click`, DB) | human-only csatorna, automation-tiltás, hash-lánc; **a maradék kockázat (azonos OS-felhasználó) dokumentált**, megszüntetése OS-elkülönítést kíván (4.6, Q-PR-7) |
| **High** | Annotation loss | verziókötött horgony, link-sorok, tombstone, nincs automatikus áthelyezés (F2) |
| **High** | Scope creep | Scope Guard + SG-15 + új jóváhagyás (F5) |
| **High** | HTML injection | nincs nyers HTML-render; izolált artifact csak jóváhagyással (F1/F6) |
| **High** | Offline data loss | DB-alapú, azonnali mentés, helyreállítási teszt (F2, F7) |
| **High** | Sharing data leak | nincs megosztás; export összegzés és felhasználói választás (F6) |
| **High** | Adapter mismatch | MCP-alapú közös adapter + szerződésteszt agentenként (F1) |
| **High** | License issue | nincs kódátvétel; licenc-audit (F7); függőség-lista Q-PR-3 |
| **High (új)** | Hamis biztonságérzet a „végrehajtási kapuról” | a korlát kimondva (6.); technikai kikényszerítés külön döntés (Q-PR-6) |
| **High (új)** | Scope Guard hamis pozitív/negatív | idézetes magyarázat, elfogadás indoklással, mért pontosság (F5) |
| **High (új)** | `ensure_app_privileges` UPDATE/DELETE jogot ad az append-only táblákra | triggerek + szűkített jogosítás (F1/F3, Q-PR-8) |
| **Medium** | Large document UI | lusta szakasz-felépítés, terhelésteszt (F1, F7) |
| **Medium** | Donor upstream drift | nincs kódátvétel; a vizsgált verzió rögzítve (0.29.8) |
| **Medium (új)** | Új Rust-függőségek (Markdown, diff) | `cargo deny`, minimális szett, tulajdonosi jóváhagyás (Q-PR-3) |
| **Medium (új)** | A `cfa4-db-setup` módosítása meglévő klasztereken | idempotens újrafuttatás, `plan` szerepek, visszaállítható `down` migráció (F1) |
| **Medium (új)** | Névütközés (F-jelek, PR-jelek) | PLR- előtag (2.5) |

---

## 13. Kérdések és tulajdonosi döntések

A döntéseket István 2026-12-04-én hozta; mind a 18 kérdésnél a tervben javasolt megoldást fogadta el, ezért a „Döntés” oszlop ezt a megoldást mondja ki.

| ID | Kérdés | Döntés (István, 2026-12-04) | Mikorra kell |
|---|---|---|---|
| **Q-PR-1** | Bevezethető-e a **human-only parancsosztály** (a motor a csatornát is ellenőrzi, MCP/vezérlőcsatorna nem hívhatja), a CLAUDE.md „minden parancs MCP-ből is hívható” szabálytól kivételként? Szükség van-e rá ADR-re? | Igen; rövid ADR + a szabály kiegészítése új R-sorral | F3 előtt (jobb: F1 előtt) |
| **Q-PR-2** | Hova kerül a felület? Új „AI Workspace” fülcsoport (a handoff szerint), vagy meglévő fül (pl. Tasks/Tools) alatt? Mi a „Task Queue / Approval Center” viszonya a meglévő `tasks` panelhez? | Minimális új AI Workspace fülcsoport, amelyben a Plan Review az első panel; a Task Queue a meglévő `tasks.list` marad | F1 előtt |
| **Q-PR-3** | Engedélyezett új Rust-függőségek: Markdown-elemző (pl. `pulldown-cmark`, MIT), szöveg-diff (pl. `similar`, Apache-2.0)? **[a licencek ellenőrzése a `cargo deny` dolga F1-ben; itt nem ellenőriztem]** | Igen, a minimális szett; `cargo deny` zöld feltétellel | F1 előtt |
| **Q-PR-4** | BLOCK-találat és jóváhagyás viszonya (8. fejezet) | Nem tiltott, de találatonként indokolt elfogadást kér; végrehajtási engedély nem adható el nem fogadott BLOCK mellett | F5 előtt (az UI szerkezete miatt F3 előtt) |
| **Q-PR-5** | Renderelés: A (blokkmodell → QTextDocument) vagy B (`setMarkdown`)? Szintaxiskiemelés (pygments GUI-oldalon)? HTML-artifact: Qt WebEngine elszigetelve (B6 mintára), vagy csak forrásnézet? | A az F1-spike eredményétől függően; kiemelés engedélyezve; HTML csak forrásnézet, amíg a CFA4-SECURITY-001 B6 el nem készül | F1 (spike), F6 |
| **Q-PR-6** | Mehet-e **kikényszerítő** eszköz az agent-oldalon (pl. `.claude/settings.json` hook, amely a nem jóváhagyott terv utáni szerkesztést blokkolja)? Ez a CFA4-ben külön jóváhagyás tárgya (F2/WP4, D-F2-3). | Külön, utólagos döntés F3 után; addig a kapu csak a CFA4-vezérelt műveletekre és adatszintű jelzésre hat | F3 |
| **Q-PR-7** | Elfogadható-e az „észlelhető, de nem megakadályozott” szint az ugyanazon OS-felhasználón futó rosszindulatú agenttel szemben, a CFA4-SECURITY-001 B3 elkészültéig? | Igen, kimondva a jelentésekben és a felületen (a jóváhagyási párbeszéd mutatja az audit-lánc állapotát) | F3 előtt |
| **Q-PR-8** | A `cfa4-store` és a `cfa4-db-setup` módosítása (új `plan` komponens, szűkített jogosítás append-only táblákra, új szerepek) és a Rust-oldali audit: saját `plan.audit_event` láncolás a `cfa4-audit` kanonikus alakjával (ajánlott), vagy a Python `cfa4_audit` sémájának használata? | Saját tábla ugyanazzal a kanonikus alakkal, később a közös `cfa4_audit`-ba tükrözhető | F1 előtt |
| **Q-PR-9** | A SG-13 védett útvonalainak listája (upstream-eredetű, változatlanul tartandó) és a Scope Guard alapprofilja véglegesítése | A tulajdonos adja a listát; addig SG-13 `Unknown`/inaktív, a jegyzék jelzi | F5 előtt |
| **Q-PR-10** | A Plan Review viszonya az AI-orchestration **TC-05 Approval & Gate Controller**-hez és a TC-03-hoz: a Plan Review legyen a TC-05 emberi-jóváhagyási felülete, vagy független? | Legyen közös: a TC-05 védett műveleteinek (merge, release, CI-kapu) terve is ezen a felületen kapjon jóváhagyást, de a TC-05 kikényszerítése külön marad | F3 előtt |
| **Q-PR-11** | Jelölések: PLR-F1…F7 és PLR-T01…T22 előtag elfogadása | Elfogadva | most |
| **Q-PR-12** | A jóváhagyott terv elhelyezése a repóban (`docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`) és a döntési napló (R1.14; a D-F2-4 mintájára: az első végrehajtási PR része) | Az F1 első PR-jának része, változatlan tartalommal | jóváhagyás után |
| **Q-PR-13** | Egy projekthez / agenthez / task-hoz hány párhuzamos aktív terv engedett, és mi a „Project ID” forrása (BacklotHub produkció, CFA4-projektfájl, szabad szöveg)? | Szabad szöveges `project_ref`, később a BacklotHub-hivatkozásra szűkíthető | F1 előtt |
| **Q-PR-14** | A méretkorlátok (terv-tartalom, melléklet, annotációk száma, horgony-hossz) és a nagy dokumentum küszöbe | F1-ben mérés alapján javaslom; most **[Not Provided]** | F1 |
| **Q-PR-15** | A meglévő tervek **importálhatók-e** a Plan Review-ba olvasásra (a fejlécekből kinyert állapottal, kézi megerősítéssel)? | Igen, F2 után | lásd a kiegészítő dokumentumot |
| **Q-PR-16** | Legyen-e **küszöb**, mely terveknél kötelező a Plan Review (pl. minden `docs/plans/` terv)? | Igen, a `coordination.md` §2.9 kockázatos-lista mintájára | lásd a kiegészítő dokumentumot |
| **Q-PR-17** | A két csak kisbetű/nagybetűben eltérő fájl (`…-OSSZEVETES.md` / `…-osszevetes.md`) egyesítése: külön, kis feladat | Külön jóváhagyás, nem része a Plan Review-nak | lásd a kiegészítő dokumentumot |
| **Q-PR-18** | A `plan_kind` általános mag és a filmterv/szkript/vágási terv profilok (az előző üzenetekben felvetett irányok) felvétele a tervbe | Igen, „Felhasználási irányok” fejezetként, F7 utáni fázissal | lásd a kiegészítő dokumentumot |

---

## 14. Nem ismert / nem megadott információk (**Unknown / Not Provided**)

| Tétel | Állapot |
|---|---|
| Az „AI Workspace”, „Approval Center”, „Agent Inbox”, „Task Queue” mint létező vagy tervezett CFA4-elemek | Unknown (a repóban nincs ilyen) |
| Az `AI_modules` repó tartalma és az abba tervezett AI-jobtár részletei | Not Provided (nem elérhető) |
| Codex, Copilot CLI, Gemini CLI, OpenCode MCP-támogatásának és hook-lehetőségeinek tényleges képességei | Unknown |
| A donor függőségeinek és alcsomagjainak licencei, a `vendor/` tartalma, a teljes forráskód biztonsági átvilágítása, a futásidejű hálózati viselkedés | Not Provided (nem vizsgáltam) |
| A donor Inbox adatbázis-motorja | Unknown |
| Az SG-13 védett útvonalainak listája | Unknown (a tulajdonos adja) |
| Méretkorlátok, terhelési küszöbök, hamis-pozitív küszöb a Scope Guardnál | Not Provided |
| Időbecslés, erőforrás-terv | Not Provided |
| A jelenleg érvényes `cfa4-db-setup` futási állapota a tulajdonos klaszterén | Unknown |
| Az Event Fabric (EF-R1) ütemezése | Unknown (a repó szerint „implementáció nincs”) |
| A `python/tests/test_independence.py` pontos hatóköre a Scope Guard szabályszövegére | Unknown (F1/F5-ben ellenőrizni kell) |

---

## 15. Mi történik most

1. **Megtörtént:** a tulajdonos jóváhagyta a tervet (0.3) és a 13. fejezet mind a 18 döntését (2026-12-04).
2. A terv az F1 első PR-jának részeként kerül a `docs/plans/`-ba (Q-PR-12), változatlan tartalommal, az ADR-0017-tel együtt.
3. **Csak a tulajdonos kifejezett indítási döntése után** indul a PLR-F1 (új ág friss `main`-ből, R1.5), saját munkacsomag-listával; az F1 kapuja után F2 stb.
4. Minden fázis végén jelentés a kapu eredményéről (PASS/FAIL/BLOCKED/NOT_RUN), a futás naplójával.

## Függelék: felhasznált források

**CFA4 repó (`main` @ `dfe36032`):** `AGENTS.md`, `CLAUDE.md`, `docs/rules/*`, `docs/architecture.md`, `docs/qt-gui.md`, `docs/agents.md`, `docs/control-protocol.md`, `docs/adr/ADR-0006-backlothub-postgresql.md`, `ADR-0008-cfa4-audit.md`, `ADR-0014-cfa4-app-launcher.md`, `docs/plans/CFA4-TASKSTORE-PG-001.md`, `CFA4-SECURITY-001.md`, `CFA4-EVENT-FABRIC-001-1.0-CFA4-ILLESZTES.md`, `CFA4-AGENT-RULES-001.md`, `CFA4-AI-ORCHESTRATION-F2-001.md`, `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-01…G2-13…`, `docs/development/ai-orchestration/*`, `docs/audit/AI-ORCHESTRATION-F0-v3-2026-11-06.md`, `crates/store/src/{migrate,setup,role,ai}.rs`, `crates/store/README.md`, `python/cfa4_qt/**`, `python/cfa4_audit/**`, `requirements/linux-amd64.txt`, `.mcp.json`.

**Donor (`backnotprop/plannotator`, `main`, 0.29.8, olvasva 2026-11-29):** `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `package.json`, `SECURITY.md`, `AGENTS.md`, `packages/ui/package.json`, `docs/agent-guides/{plan-review,server-and-storage,guides-and-shared-ui,environment,inbox}.md` (kulcsszavas átolvasás).

---

## 16. Jóváhagyás (2026-12-04)

István 2026-12-04-én a tervben szereplő ajánlásokat elfogadta. **A döntések a 13. fejezet táblájában, az egyes kérdések mellett szerepelnek** (Q-PR-1…18, a Q-PR-15…18 a kiegészítő dokumentumból).

**Következmény:** az F0 kapu teljesült (jóváhagyott terv és eldöntött kérdések). A Q-PR-1 ADR-je jóváhagyott (ADR-0017), az `AGENTS.md` R5.12 sora és a `CLAUDE.md` kiegészítése az F1 első PR-jával kerül a repóba. A 0.3 jóváhagyva. Az F1 indításához még kell a tulajdonos kifejezett indítási döntése (`AGENTS.md` R1.1, R1.2). Amíg ez nincs meg, kód, ág és PR nem készül.

### 16.1 Pontosítás (0.3): a human-only határ helye [ADR-0017; a 0.3 jóváhagyva 2026-12-04]

A 4.2 és 4.6 pontok „a motor a kérés csatornáját is ismeri” megfogalmazása helyett érvényes:

- A vezérlőcsatorna a GUI-folyamatban fut (`python/cfa4_qt/control.py`), és a kéréseket ugyanazon a csövön továbbítja a motornak, ezért **a megbízható határ a GUI-folyamat egyetlen belépési pontja**. A `human_only` parancsot a vezérlőcsatorna, az MCP-híd, a headless MCP/CLI és az egui csatornája elutasítja (`HUMAN_ONLY_REFUSED`); a jelző a motor parancsregiszterében él.
- A motor a **challenge-et** ellenőrzi (a 4.6 2. pontja változatlan).
- **Kapuzár:** nyitott jóváhagyó párbeszéd alatt a vezérlőcsatorna minden bemenetszimuláló hívása elutasított; az elutasított kísérlet audit- és Inbox-eseményt kap.
- A 4.6 3. pontja („automatizálás-tiltás”) ezzel kiegészül: a védett műveletekhez nincs menüelem és billentyűparancs sem, amely `ui.menu.invoke`-kal vagy `ui.key`-vel elérhető lenne.
- A PLR-T21 (F3 kapu) teszttáblája az ADR „Tesztek” fejezetét tartalmazza.

A Q-PR-1 döntése így teljesül: a human-only parancsosztály, rövid ADR és új R-sor (R5.12) megvan, a szövegek az F1 első PR-jával kerülnek a repóba.

---

## 17. Felhasználási irányok (a `plan_kind` általános mag)

A mag általános: egy terv Markdown és strukturált mezők, rajta annotáció, verziók, verziókötött jóváhagyás és külön végrehajtási engedély. A **profil** (`plan_kind`) adja a kötelező mezőket, a Scope Guard szabálylistát és az áttekintő nézetet.

| `plan_kind` | Tartalom | Fázis |
|---|---|---|
| `dev` | fejlesztői terv (az F1–F7 hatóköre; a CFA4 saját tervei) | F1–F7 |
| `dev_import` | a meglévő `docs/plans/` tervek olvasásra, állapot- és döntésnaplóval (Q-PR-15) | F2 után |
| `film` | filmterv, storyboardból összeállított terv (mellékletként képekkel); a BacklotHub (G2-22 forgatókönyv-bontás, G2-23 ütemterv, G2-24 költség) fölé épül, nem mellé | F7 után, BacklotHub-egyeztetéssel |
| `script` | felirat- és animációs szkript: szöveges forgatókönyv; végrehajtható szkript csak szövegként jelenik meg, soha nem fut a Plan Review-ból | F7 után |
| `edit` | vágási terv (jelenetek összefésülése, effektek be-/kivezetése): strukturált műveletlista, előnézet az idővonalon, a jóváhagyott terv egy visszavonható lépésként fut a CFA4 motorparancsain át | F7 után |
| `production` | teljes produkció-vezénylés: a Plan Review ellenőrzési kapu a BacklotHub folyamatában, nem helyettesíti azt | F7 után, a BacklotHub megvalósítása után |

Szabályok minden profilra: a jóváhagyás nem végrehajtási engedély; a hiányzó adat `Not Provided`; a CFA4 nem fut automatikusan semmit; a nem fejlesztői profilok Scope Guard szabályai külön jóváhagyással készülnek; a kapcsolat a BacklotHubbal nem duplikálhat feladat-, ütemterv- vagy költségkezelést. A részletes elemzés a kiegészítő dokumentumban van.
