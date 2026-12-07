# ADR 0017 – Human-only parancsok: a jóváhagyás nem hívható agentből

**Dátum:** 2026-12-04 · **Állapot:** JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-04; a döntések az A-1…A-5 kérdések mellett). Md-fájl, nem PR; az F1 első PR-jának része. Nem implementációs engedély. ·
**Terv:** [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](../plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) (jóváhagyva 2026-12-04, Q-PR-1) ·
**Érintett rész:** a motor parancsregisztere (`crates/engine`), a Qt6 GUI vezérlőcsatornája (`python/cfa4_qt/control.py`), az MCP-híd (`apps/cfa4-cli`), az `AGENTS.md` és a `CLAUDE.md` egy-egy sora; ez az ADR kódot nem változtat

## Háttér

A `CLAUDE.md` szerint „minden egy parancs”, és az UI, a CLI, a vezérlőcsatorna és az MCP azonosító szerint ugyanazt hívja; minden interaktív elemnek automation-azonosítója van, hogy agent is vezérelhesse. Ez a CFA4 egyik erőssége.

A Plan Review jóváhagyása viszont **csak emberi döntés** lehet (handoff 10., terv 4.6). Az agentek ma az MCP-hídon és a vezérlőcsatornán át a Qt ablakot is vezérelhetik (`engine.execute`, `ui.menu.invoke`, `ui.click`, `ui.key`, `ui.type`, `ui.drag`; `docs/control-protocol.md`). A két követelmény ütközik: ha a jóváhagyás is „csak egy parancs”, egy agent jóváhagyhatja a saját tervét.

**Az F0 tervhez képest pontosítás (a kód elolvasása alapján).** A terv 4.6 szerint „a motor a kérés csatornáját is ismeri”. A Qt GUI-ban a vezérlőcsatorna a **GUI-folyamatban** fut (`python/cfa4_qt/control.py`), és az `engine.execute` kéréseket ugyanazon a csővezetéken továbbítja a motornak, amelyen a GUI saját parancsai mennek. A motor tehát a csővezetéken nem tudja megkülönböztetni az agent kérését a felhasználó kattintásától. A megbízható határ **a GUI-folyamat**, és az ellenőrzésnek ott, a vezérlőcsatorna egyetlen belépési pontján kell megtörténnie, a motoron belüli challenge-dzsel kiegészítve. (Az F0 terv 4.6 és 4.2 a megfogalmazást erre pontosítja; lásd „Következmények”.)

## Döntés

1. **Új parancsosztály: `human_only`.** A parancsregiszter egy parancshoz jelzőt rendel (`human_only: true`). Az `engine.commands` kimenete mutatja, így minden belépési pont ugyanabból az egy forrásból tudja, mely parancsok védettek. Első tagjai (a Plan Review-ból): `plan.approval.begin`, `plan.approve`, `plan.request_changes`, `plan.reject`, `plan.approval.revoke`, `plan.execution.authorize`, `plan.execution.revoke`.
2. **Csak a GUI saját útvonala hívhatja.** A `human_only` parancsot a GUI-folyamat saját, felhasználói gesztushoz kötött kódútja futtathatja (a megerősítő párbeszéd). Minden más belépési pont elutasítja, hibakóddal (`HUMAN_ONLY_REFUSED`):
   - a vezérlőcsatorna `engine.execute` és `ui.menu.invoke` hívása (`control.py`),
   - az MCP-híd (`cfa4-cli mcp --bridge`, mert az a vezérlőcsatornán át megy),
   - a headless MCP (`cfa4-cli mcp --demo|--project`) és a CLI parancsok: ott nincs emberi felület, a parancs mindig elutasított,
   - az egui vezérlőcsatornája, amíg az egui létezik (R5.7: csak hiba- és biztonsági javítás; ez az).
3. **A védett felület nem automatizálható.** A `human_only` műveletek gombjai és párbeszédei nem kerülnek a `ui.elements` listába, és `ui.click`/`ui.drag`/`ui.scroll` rájuk nem hat. Nincs hozzájuk billentyűparancs és menüelem, amely `ui.key`-vel vagy `ui.menu.invoke`-kal elérhető lenne.
4. **Kapuzár (human gate lock).** Amíg egy `human_only` megerősítő párbeszéd nyitva van, a vezérlőcsatorna **minden** bemenetszimuláló hívását (`ui.click`, `ui.move`, `ui.drag`, `ui.scroll`, `ui.key`, `ui.type`, `ui.focus`, `ui.set`) elutasítja, mert a Qt szintetikus és natív eseményeit a párbeszéd nem tudja megkülönböztetni. A csak olvasó hívások (`ui.inspect`, `ui.screenshot`) maradnak, így az agent látja, hogy a döntés emberre vár.
5. **Challenge.** A `human_only` parancs csak érvényes, a motor által kiadott, rövid életű, egyszer használatos challenge-dzsel fut. A challenge a döntés tárgyához kötött (a Plan Review-nál: `plan_version_id`, `content_sha256`, `scope_sha256`, a nyitott blockerek kivonata), így a jóváhagyás konkrét tartalomhoz kötött, és egy közben létrejött új verzió érvényteleníti. A challenge érvényességi ideje és formátuma a Plan Review F3 részletterve; itt csak az elv kötelező.
6. **Audit.** Minden `human_only` hívás (elfogadott és elutasított) hash-láncolt auditeseményt ír (a csatorna megnevezésével), az elutasításé is. Az elutasított kísérlet Inbox-eseményt is kap (a felhasználó látja, hogy egy agent próbálkozott).
7. **A védelem hatóköre.** Ez az ADR a **protokoll- és felületszintű** védelmet adja. **Nem véd** egy olyan folyamat ellen, amely ugyanazon OS-felhasználóként közvetlenül az adatbázisba ír vagy a GUI-folyamatba nyúl (a `cfa4map` peer-hozzárendelés felhasználói szintű). Ezt az audit hash-lánc észlelhetővé teszi, megakadályozni OS-szintű elkülönítés tudja (CFA4-SECURITY-001 B1/B3). A terv Q-PR-7 döntése szerint ez a szint elfogadott a B3 elkészültéig, és a felületen és a jelentésekben kimondjuk.
8. **A szabály bővíthető, de szűk.** Új `human_only` parancsot csak ADR-módosítás vagy a tulajdonos kifejezett jóváhagyása vehet fel; a lista a parancsregiszterben él, nem a hívóknál. Nem `human_only`, ami visszafordítható és nem jelent jogosultságot (pl. az annotáció a felhasználó munkája, de az agent nem hívhatja: ez külön, `ui_only` jelleg a Plan Review parancstáblájában, nem új osztály).

## Nem része

- A jóváhagyás tartalma, az állapotgép és a végrehajtási engedély (Plan Review F3).
- OS-szintű elkülönítés (Landlock, seccomp, külön OS-felhasználó): CFA4-SECURITY-001.
- Azonosítás és jogosultságkezelés többfelhasználós módban (CFA4 Identity, M2-től).

## Következmények

- **A `CLAUDE.md` „Everything is a command” pontja kiegészül** (javasolt szöveg lent).
- **`engine.commands` bővül** a `humanOnly` mezővel; a meglévő kliensek (Qt menük, MCP `command_list`) a mezőt figyelmen kívül hagyhatják, de a vezérlőcsatorna és az MCP-híd kötelesen alkalmazza.
- **`control.py`** egy közös ellenőrző függvényt kap, amelyet az `engine.execute`, `ui.menu.invoke` és minden `ui.*` bemeneti hívás előtt meghív; a kapuzár is itt él.
- **Az egui vezérlőcsatornája** ugyanezt a jelzőt alkalmazza, amíg az egui fut.
- **Az F0 terv 4.2 és 4.6 pontjának** „a motor a csatornát is ismeri” megfogalmazása erre pontosodik: a határ a GUI-folyamat egyetlen belépési pontja, a motor a challenge-et ellenőrzi. Mivel az F0 terv jóváhagyott, a pontosítás **tervmódosítás** (`coordination.md` §2.10): a terv 0.3 verziója készül, amelyet a tulajdonos újra jóváhagy, mielőtt az F1 indul.
- **Hamis biztonságérzet kockázata:** a védelem a felületi útvonalakat zárja le; a 7. pont határa a felületen és a jelentésekben szerepel.

## Tesztek (az F1 és F3 kapuiba, **PLR-T21** része)

| Teszt | Elvárt |
|---|---|
| `engine.execute plan.approve` a vezérlőcsatornán | `HUMAN_ONLY_REFUSED`, audit-esemény |
| `ui.menu.invoke` a jóváhagyás menüelemére | elutasítva |
| `ui.click`/`ui.key`/`ui.type` a megerősítő párbeszéden | elutasítva a kapuzár alatt; a gombok nincsenek a `ui.elements` listában |
| MCP-híd és headless MCP: `plan.approve` | elutasítva |
| `plan.approve` érvényes challenge nélkül, lejárt, már felhasznált, másik verzióra szóló challenge-dzsel | elutasítva |
| Új parancs `human_only` jelző nélkül, de a Plan Review parancstáblájában védettként szerepel | paritásteszt buksik (a tábla és a regiszter eltér) |
| Kapuzár: a `ui.inspect`/`ui.screenshot` nyitott párbeszédnél | működik |
| Fuzz: hibás `humanOnly` mező, óriási challenge | kezelt hiba, nincs panic (R2.2) |

## Javasolt szövegek (jóváhagyás után kerülnek az `AGENTS.md`-be és a `CLAUDE.md`-be)

**`AGENTS.md`, §5 új sora és „Ez NEM jelenti” sora (R0.6 szerint):**

- **R5.12** Emberi döntést kikényszerítő parancs (jóváhagyás, végrehajtási engedély, ezek visszavonása) `human_only` jelölésű: csak a GUI saját, felhasználói gesztushoz kötött útvonala hívhatja; a vezérlőcsatorna, az MCP, a CLI és az automatizálás elutasítja, és a hozzá tartozó felületi elem nem automatizálható. [kézi; CI: a `human_only` paritásteszt]
  - Ez NEM jelenti, hogy ettől védett a közvetlen adatbázis-írás vagy ugyanazon OS-felhasználó folyamata: azt az audit hash-lánc csak észleli.

**`CLAUDE.md`, „Everything is a command” pont kiegészítése:**

> … UI, CLI, control channel and MCP all dispatch by id. **Exception:** a `human_only` command (approval and execution authorization of the Plan Review, [`ADR 0017`](docs/adr/ADR-0017-human-only-parancsok.md), R5.12) is run only by the GUI's own user-gesture path; the other entry points refuse it.

## Kérdések és döntések

| ID | Kérdés | Döntés (István, 2026-12-04) |
|---|---|---|
| A-1 | A kapuzár (4. pont) elfogadható-e, vagyis amíg egy jóváhagyó párbeszéd nyitva van, az agent nem tud bemenetet szimulálni? | Igen; a csak olvasó hívások maradnak |
| A-2 | A `human_only` jelző a motor parancsregiszterében éljen-e (ajánlott), vagy a GUI-ban? | A motor regiszterében, hogy minden belépési pont egy forrásból dolgozzon |
| A-3 | Az egui vezérlőcsatornájára is kerüljön-e védelem (R5.7 szerint csak hiba-/biztonsági javítás)? | Igen, mert ez biztonsági javítás |
| A-4 | Az elutasított kísérlet Inbox-eseményt kapjon-e (a felhasználó lássa, hogy agent próbálkozott)? | Igen |
| A-5 | Az ADR száma és helye: `docs/adr/ADR-0017-human-only-parancsok.md` (a legutóbbi számozott ADR a 0016, a többi dátumozott vagy F-jelű) | Ez a név |

## Nem ismert / nem megadott

- A motor parancsregiszterének pontos adatszerkezete és a `humanOnly` mező beillesztési helye **[Unknown]**: az F1 első munkacsomagja ellenőrzi a `crates/engine` kódot.
- Az egui vezérlőcsatorna belépési pontjai **[Unknown]** (nem vizsgáltam).
- A challenge érvényességi ideje és méretkorlátai **[Not Provided]**: a Plan Review F3 részterve adja.

## Kapcsolódó dokumentumok

- [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](../plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) (4.2, 4.6, 6., 9. fejezet)
- `docs/control-protocol.md`, `python/cfa4_qt/control.py`, `docs/agents.md`
- [ADR 0008](ADR-0008-cfa4-audit.md), `docs/plans/CFA4-SECURITY-001.md`

## Jóváhagyás (2026-12-04)

István az A-1…A-5 ajánlásokat elfogadta; a döntések a „Nyitott kérdések a jóváhagyáshoz” táblában, az egyes kérdések mellett szerepelnek.

**Következmény:** az `AGENTS.md` R5.12 sora és a `CLAUDE.md` kiegészítése az F1 első PR-jával kerül be. Az F0 terv 4.2 és 4.6 pontjának pontosítása tervmódosítás: az F0 terv 0.3 verziója rögzíti, újra jóváhagyás kell (`coordination.md` §2.10).
