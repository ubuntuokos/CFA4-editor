# ADR 0026 – Human-only parancsok: a jóváhagyás nem hívható agentből

**Számozás:** ez az ADR korábban a 0017-es számot viselte, amely a `context-budget` ADR-é is volt; 2026-12-30-tól 0026 (CFA4-ELFOGADOTT-TERVEK-IGAZITAS-001 E4, D5). A tartalom nem változott.

**Dátum:** 2026-12-04 · **Állapot:** JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-04; a döntések az A-1…A-5 kérdések mellett). Md-fájl, nem PR; az F1 első PR-jának része. Nem implementációs engedély. ·
**Terv:** [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) (jóváhagyva 2026-12-04, Q-PR-1) ·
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

> … UI, CLI, control channel and MCP all dispatch by id. **Exception:** a `human_only` command (approval and execution authorization of the Plan Review, [`ADR 0026`](docs/adr/ADR-0026-human-only-parancsok.md), R5.12) is run only by the GUI's own user-gesture path; the other entry points refuse it.

## Kérdések és döntések

| ID | Kérdés | Döntés (István, 2026-12-04) |
|---|---|---|
| A-1 | A kapuzár (4. pont) elfogadható-e, vagyis amíg egy jóváhagyó párbeszéd nyitva van, az agent nem tud bemenetet szimulálni? | Igen; a csak olvasó hívások maradnak |
| A-2 | A `human_only` jelző a motor parancsregiszterében éljen-e (ajánlott), vagy a GUI-ban? | A motor regiszterében, hogy minden belépési pont egy forrásból dolgozzon |
| A-3 | Az egui vezérlőcsatornájára is kerüljön-e védelem (R5.7 szerint csak hiba-/biztonsági javítás)? | Igen, mert ez biztonsági javítás |
| A-4 | Az elutasított kísérlet Inbox-eseményt kapjon-e (a felhasználó lássa, hogy agent próbálkozott)? | Igen |
| A-5 | Az ADR száma és helye: `docs/adr/ADR-0026-human-only-parancsok.md` (a jóváhagyáskor `ADR-0017`; a legutóbbi számozott ADR a 0016, a többi dátumozott vagy F-jelű) | Ez a név |

## Nem ismert / nem megadott

- A motor parancsregiszterének pontos adatszerkezete és a `humanOnly` mező beillesztési helye **[Unknown]**: az F1 első munkacsomagja ellenőrzi a `crates/engine` kódot.
- Az egui vezérlőcsatorna belépési pontjai **[Unknown]** (nem vizsgáltam).
- A challenge érvényességi ideje és méretkorlátai **[Not Provided]**: a Plan Review F3 részterve adja.

## Kapcsolódó dokumentumok

- [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) (4.2, 4.6, 6., 9. fejezet)
- `docs/control-protocol.md`, `python/cfa4_qt/control.py`, `docs/agents.md`
- [ADR 0008](ADR-0008-cfa4-audit.md), `docs/plans/CFA4-SECURITY-001.md`

## Jóváhagyás (2026-12-04)

István az A-1…A-5 ajánlásokat elfogadta; a döntések a „Nyitott kérdések a jóváhagyáshoz” táblában, az egyes kérdések mellett szerepelnek.

**Következmény:** az `AGENTS.md` R5.12 sora és a `CLAUDE.md` kiegészítése az F1 első PR-jával kerül be. Az F0 terv 4.2 és 4.6 pontjának pontosítása tervmódosítás: az F0 terv 0.3 verziója rögzíti, újra jóváhagyás kell (`coordination.md` §2.10).

## 1. módosítás: a `skill.*` kitettség-növelő parancsai (JÓVÁHAGYVA, István, 2026-12-12)

Projekt: CFA4-SKILLS-PLAN-001, S3-0 3. pont (D11). Az ADR 8. pontja szerinti bővítés; kódot nem változtat, nem implementációs engedély. Hiteles forrás: `CFA4-ADR-0017-MODOSITAS-1-SKILL-HUMAN-ONLY-FINAL-1.0.md` (a projekt fájljai). A 1. pont első tagjai mellé kerülnek a skill-kezelés tagjai: `skill.activate`, `skill.override`, `skill.release`, `skill.harness.install`.

### Döntés

1. **Új `human_only` tagok:** `skill.activate`, `skill.override`, `skill.release`, `skill.harness.install`. Mindegyik az ügynök által látható/használható skillkészletet **növeli**, vagy a kapu ítéletét írja felül.
2. **Nem `human_only`** (az ADR 8. pontja szerint: visszafordítható és nem jelent jogosultságot): `skill.list`, `skill.report`, `skill.import`, `skill.validate`, `skill.scan`, `skill.gate`, `skill.quarantine`, `skill.deactivate`. A `skill.import` nem aktivál; a Git URL-ről csak a `cfa4-fetch`-en át, külön engedéllyel tölt.
3. **Challenge a döntés tárgyához kötve** (ADR 5. pont alkalmazása): a motor által kiadott, rövid életű, egyszer használatos challenge kivonata tartalmazza: a skill `input_sha256`-ját, a `report_id`-t és a jelentés `sha256`-ját, a gate ítéletét és a `policy_version`-t, a scanner verzióját (2.13.7 lock kivonata), valamint
   - `skill.override`: az elfogadott megállapítások azonosítóit;
   - `skill.harness.install`: a cél-harness nevét, a cél útvonalat (a fájlválasztó/portál adja) és a másolandó fa kivonatát;
   - `skill.release`: a karantén-okot és a legutóbbi jelentést.
   Új jelentés, új policy-verzió vagy változott forrásfa érvényteleníti a challenge-et.
4. **Amit az ember lát, azt írja alá** (WYSIWYS): a megerősítő párbeszéd ugyanazt a tartalmat jeleníti meg, amelynek a kivonata a challenge-ben van (ítélet, megállapítások összefoglalója, hash-ek). A skill-eredetű szöveg **ellenséges adat**: a párbeszéd `PlainText` formában rajzolja, hossz- és vezérlőkarakter-szűrve, link és rich text nélkül.
5. **Az indok az emberé:** a `skill.override` indoklását (`--override-reason`) a párbeszédben **az ember írja be**; az MCP/CLI nem adhat át indokot, mert a parancs ott úgyis `HUMAN_ONLY_REFUSED`. Az indok az audit-eseménybe kerül.
6. **Audit, fail-closed:** minden hívás (elfogadott és elutasított) hash-láncolt auditeseményt ír a csatorna megnevezésével (ADR 6. pont); az elutasított kísérlet Inbox-eseményt is kap (A-4). Ha a napló nem írható, az **elfogadott** `human_only` művelet sem fut le (`AUDIT_UNAVAILABLE`); az elutasítás ilyenkor is elutasítás marad. A `skill.quarantine` és a `skill.deactivate` szintén fail-closed (S3 3. fejezet 5. pont).
7. **A registry írása két rétegben védett (D12):** a `human_only` ellenőrzés és a challenge a motor parancsrétegében él; a registry egyetlen írója a Python `skillqa`. Ezért a `skillqa` exponáló műveletei (`activate`, `override`, `release`, `harness install`) **nem hívhatók közvetlenül parancssorból challenge nélkül**: csak a motor által adott, egyszer használatos megbízás (grant) mellett futnak, és a megbízás kivonata az audit-eseménybe kerül. A csökkentő műveletek (`quarantine`, `deactivate`) megbízás nélkül is futnak.
8. **A védelem hatóköre (ADR 7. pont változatlan, kimondva):** ez protokoll- és felületszintű védelem. Aki ugyanazon OS-felhasználóként közvetlenül a `state.jsonl`-be vagy a registry-fába ír, azt ez nem akadályozza; az audit hash-lánc és a registry hash-ellenőrzése **észleli** (`INTEGRITY_MISMATCH` esetén a skill nem aktív). Megakadályozni OS-szintű elkülönítés tudja (CFA4-SECURITY-001 B1/B3). A felületen és a jelentésekben ezt ki kell mondani.
9. **A védett felület nem automatizálható** (ADR 3–4. pont alkalmazása): az aktiválás, felülbírálás, kioldás és telepítés gombjai és párbeszédei nem kerülnek a `ui.elements` listába; nincs hozzájuk menüelem vagy billentyűparancs, amely `ui.menu.invoke`-kal vagy `ui.key`-jel elérhető. A párbeszéd alatt a kapuzár él.
10. **A skill ettől sem fut:** az aktiválás jogosultság (kitettség), nem végrehajtás. A CFA4 a skill kódját soha nem futtatja (SK-X1/SK-X4).

### Tesztek (az S3-1c kapuiba; a PLR-T21 paritásteszt kiterjesztése)


| Teszt | Elvárt |
|---|---|
| `engine.execute skill.activate` a vezérlőcsatornán | `HUMAN_ONLY_REFUSED`, audit-esemény, Inbox-esemény |
| Ugyanez az MCP-hídon, a headless MCP-n, a CLI-n, az egui csatornán | elutasítva |
| `ui.menu.invoke`/`ui.click`/`ui.key`/`ui.type` az aktiváló párbeszéden | elutasítva a kapuzár alatt; a gombok nincsenek a `ui.elements` listában |
| `skill.activate` challenge nélkül; lejárt, felhasznált, másik skillre, másik `report_id`-re, másik `policy_version`-re szóló challenge-dzsel | elutasítva |
| Új jelentés a challenge kiadása után | a challenge érvénytelen |
| `skill.override` ügynöktől, `--override-reason`-nel | elutasítva; indok nem kerül sehová |
| `python -m cfa4_devtools.skillqa activate` megbízás nélkül | elutasítva (`GRANT_REQUIRED`) |
| Nem írható audit-napló | elfogadott `skill.activate` nem fut (`AUDIT_UNAVAILABLE`), a registry változatlan |
| Paritás: a parancstábla (`skills.md`/S3 terv) és a `HUMAN_ONLY` lista eltér | a teszt buksik |
| `skill.quarantine`, `skill.deactivate` MCP-n | fut, auditálva |
| Skill-eredetű szöveg (vezérlőkarakter, óriási mező, HTML) a párbeszédben | PlainText, szűrve, nincs panic (R2.2) |

### Függőség és ütemezés


A 2. fejezet szerint a `human_only` GUI-útvonal, a vezérlőcsatorna-védelem és az általános challenge még nincs a `main`-en. Az S3-1c ezek nélkül **használhatatlan** (nincs ember által hívható út), vagy ami rosszabb, kerülő utat nyitna. Javaslat: az S3-1c **nem indul**, amíg az ADR 0026 megvalósításának GUI-útvonala nincs beolvasztva; az S3-1a/1b (olvasó, nem kitettség-növelő) ettől függetlenül mehet. Ezt a sorrendet az S3 terv 1.3-ban rögzíteném (jóváhagyással).

### Döntések (István, 2026-12-12: mind elfogadva)

| # | Kérdés | Javaslat |
|---|---|---|
| **B-1** | A négy `human_only` tag (`skill.activate`, `skill.override`, `skill.release`, `skill.harness.install`) | igen |
| **B-2** | `skill.quarantine` és `skill.deactivate` maradjon nem `human_only` (csökkenti a kitettséget), de fail-closed auditú | igen |
| **B-3** | A `skill.override` csak `REVIEW` ítéletre és csak megállapításonként adható; `BLOCK`-ra, sérült forráshashre és `INCOMPLETE`-re nem (azokat új vizsgálat oldja) | igen (saját javaslatom: az S3 terv ezt nem mondja ki) |
| **B-4** | Az `AGENTS.md` R5.12 és a `CLAUDE.md` változatlan | igen |
| **B-5** | A `skillqa` exponáló műveletei csak motor-megbízással futnak (3. fejezet 7. pont) | igen |
| **B-6** | Az S3-1c várja meg az ADR 0026 GUI-útvonalát (6. fejezet) | igen |
| **B-7** | Hely és mód: az ADR 0026 végén „1. módosítás”, külön, csak dokumentumot érintő PR | igen |

### 1.1 kiegészítés: `skill.delete` (JÓVÁHAGYVA, István, 2026-12-24)

Projekt: CFA4-SKILLS-PLAN-001, 13.6 (SM-3, D46), a H2 lépés. Kódot nem változtat.

- **Új `human_only` tag:** `skill.delete`. A parancs az 1. módosítás után készült; a skill registry-bejegyzését, jelentéseit, állapotnaplóját és telepítési naplóját törli, ezért a `HUMAN_ONLY` lista tagja, akkor is, ha a kitettséget nem növeli.
- **A `skill.override` nem külön parancs** a megvalósításban: a `skill.activate` `override_reason` paramétere, így annak a `human_only` jelölése fedi.
- **Sorrend:** a listát a CFA4-AI_modules veszi fel (P-O2, SM-A). Az 1. módosítás 3–5., 7. és 9. pontja (challenge, motor-megbízás, párbeszéd) a skill-panellel együtt jár (S3-1c, S3-5); addig az ember a `skillqa` parancssorából aktivál (terv 13.3).

