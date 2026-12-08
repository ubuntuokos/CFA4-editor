# CFA4-DEV-PLANNOTATOR-001 – Hol segíthet a Plan Review a meglévő CFA4-terveknél (VÉGLEGES 1.0)

**Állapot:** JÓVÁHAGYVA, VÉGLEGES 1.0 (István, 2026-12-04). **Nem implementációs engedély:** a tervben szereplő lépések külön tulajdonosi döntéssel indulnak. · **Dátum:** 2026-11-30 · **Kapcsolódik:** [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](CFA4-DEV-PLANNOTATOR-001-F0-TERV.md)
**Hely:** md-fájl, nem PR. A repót nem módosítottam.

## 1. Módszer és korlát

- Végigmentem a `docs/plans/` (110 fájl) és a `docs/plans/backlothub/` (32 fájl) mappán, valamint az ADR-ek (20), az audit (73) és a `docs/development` fájljainak listáján. A **fejléceket, állapotsorokat és szerkezetet** olvastam, nem minden terv teljes szövegét. A javaslatok ezért tervcsaládokra szólnak, nem soronkénti átvilágítások.
- A számok egyszerű szöveges keresésből jönnek, tájékoztató jellegűek: 142 tervfájlból 14 fejlécében nincs állapotsor; 66 említ D-/Q-jelű döntési listát; 88 említ kaput („gate/kapu”).
- A tervek tartalmi helyességét nem értékeltem.

## 2. Fő megfigyelés: a CFA4 tervei már most egy kézi „plan review” folyamatot követnek

Ugyanaz a minta ismétlődik a tervekben: **terv → nyitott döntések (D1…D13, Q1…Q18) → tulajdonosi jóváhagyás szöveges sorban (pl. „István, 2026-11-21 22:45”) → „nem ad kódolási engedélyt” → fázisok kapukkal**. A szabályok is ezt írják elő (`AGENTS.md` R1.1, R1.2, `coordination.md` §2.10: tervmódosítás után a munka megáll).

Ez a Plan Review fogalmaival egyezik: verziók, döntésjegyzék, verziókötött jóváhagyás, jóváhagyás ≠ végrehajtási engedély, érvénytelenítés módosításkor. A jelenlegi kézi megoldás gyenge pontjai:

| Megfigyelés a repóban | Következmény |
|---|---|
| A jóváhagyás szabad szövegű állapotsor a fájl fejlécében, formátuma terv szerint eltér („JÓVÁHAGYVA”, „jóváhagyta”, „Jóváhagyva a beszélgetésben”, „VÉGLEGES”) | nem gépi úton lekérdezhető, hogy mi van jóváhagyva és melyik verzióra |
| 14 terv fejlécében nincs állapotsor (pl. `CODEC-BACKLOG-*`, `MEDIA-QC-2026-10-27`, `SMART-RENDER-2026-10-27`, `CFA4-DNX-SPEC-001`) | nem derül ki, hogy érvényes-e |
| A verziók külön fájlként élnek, eltérő névvel: `SUBTITLE-STUDIO-PLAN-001-FINAL-1.1/1.2`, `TITLE-CREDITS-001-1.0/1.1/…-CFA4-ILLESZTES`, `FFMPEG-BACKEND-R1` és `…-R1-2026-10-27`, több `KDENLIVE-*` | a változás nem diffelhető egységesen, a „mi érvényes” kézzel követendő |
| Két fájl csak kisbetű/nagybetű különbséggel: `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md` és `…-osszevetes.md` | Linuxon két külön fájl, Windows/macOS-on ütközne; ez a verziókövetés hiányának tünete |
| A döntések a tervek szövegében vannak (D1–D13, Q1–Q18), a „ki mit mikor döntött” a fájl különböző részein | nincs egy helyen a döntési napló |
| A terv módosítása utáni újrajóváhagyás kézi (§2.10) | nincs gépi jelzés, ha egy jóváhagyott terv megváltozott |

## 3. Hol segítene tervcsaládonként

Értékelés: **Nagy** = a Plan Review erős pontjai (annotáció, döntések, kapuk, verziók) közvetlenül hasznosulnak; **Közepes**; **Kicsi**.

| # | Tervcsalád (példák) | Mit segítene | Érték |
|---|---|---|
| 1 | **BacklotHub G2 (32 fájl)**: G2-01…G2-26 lépcsők, összefoglaló, függőség- és licencnyilvántartás | Tömeges, de lépcsőnkénti áttekintés; a „jóváhagyásra vár” állapot egy helyen látszik; a lépcsők közötti függések (pl. G2-13 ← G2-04, G2-08, G2-12) a terv-metaadatból; verziókötött jóváhagyás | **Nagy** |
| 2 | **Hosszú döntési listájú tervek**: `DECKLINK-001` (D1–D13), `TITLE-CREDITS-001` (Q1–Q18), `DNEG-…-AUDIT-D1-D9`, `SHOTCUT-…`, `KDENLIVE-…` | A „Decision” és „Question” annotációtípus, nyitott döntések listája, döntés-hivatkozás a feedbackben | **Nagy** |
| 3 | **Biztonság- és szabályközpontú tervek**: `SECURITY-001`, `AGENT-RULES-001`, `AI-ORCHESTRATION-F2-001`, `BRANCH-OWNERSHIP-001`, `RULE-PERF-GATE-001`, `CODERABBIT-001` | Scope Guard a szabályok ellen (R-sorok), blokkoló észrevételek, szigorú jóváhagyási kapu; a TC-05 (védett műveletek) emberi felülete (Q-PR-10) | **Nagy** |
| 4 | **Infrastruktúra / adat**: `TASKSTORE-PG-001`, `DATA-PG-001`, `EVENT-FABRIC-001` (1597 sor!), `AUDIT-001`, `FILE-SERVICES-001`, `APP-LAUNCHER-001` | Nagy dokumentumok szakaszonkénti navigálása, szakasz-diff, scope-diff (pl. a séma változása); a Scope Guard SG-07 (csak PostgreSQL) | **Nagy** |
| 5 | **Kodek / konténer / DCP**: `AV2-CODEC-PLAN`, `VVC-PLAN-001`, `PROCODEC-002`, `CODEC-BACKLOG*`, `CINECERT-001`, `DCP-*`, `DCPVAL-LIBDCP`, `DCPOMATIC-001`, `HLS-ABR`, `MEDIA-QC` | Fázisok és kapuk áttekintése, licenc-/szabadalom-észrevételek annotációval; az AV2/VVC jellegű „donor” kockázatok jelölése | **Közepes** |
| 6 | **Szerkesztő-paritás és donorok**: `KDENLIVE-*`, `SHOTCUT-*`, `PARITY-G7`, `OTIO-INTEGRATION`, `UPSTREAM-SYNC-001`, `DNEG-*`, `VFX-001-*` (donor-leltárak) | Donor-/licenc-észrevételek szakaszhoz kötve; hasonló szerkezet a Plannotator donor-vizsgálatával | **Közepes** |
| 7 | **Render / export**: `SMART-CUT-RENDER-R1/R2`, `SCE-001-*`, `RENDER-INTEGRATION-PLAN-001`, `SMART-RENDER`, `GOP-SMART-CUT` | Több átfedő terv összevetése verziók/scope-diff mentén (jelenleg külön fájlok) | **Közepes** |
| 8 | **Hang / felirat / cím**: `SUBTITLE-STUDIO-PLAN-001-FINAL-1.1/1.2`, `TITLE-CREDITS-001`, `BINAURAL-MONITOR`, `TIMECODE-SYNC`, `V1-SILENCE-REMOVAL` | A felirat/cím terveknél a verziós diff (1.0 → 1.1 → 1.2) közvetlen haszon | **Közepes** |
| 9 | **VFX / AI**: `AI-MATTING-ENGINE-001`, `GREENSCREEN-MATTING-INTEGRATION`, `OBJECT-MASK`, `LINEART`, `AI-MODEL-TRAINING`, `MEDIA-INTELLIGENCE`, `DEV-OPENSET-LLM-002` | Scope Guard: SG-09/10/11 (offline, local-first, nincs automatikus modelletöltés); licenc- és modell-észrevételek | **Közepes** |
| 10 | **Hardver / élő**: `DECKLINK*`, `LIVE-STUDIO*`, `HW-CONTROL-SURFACES`, `CONTROL-SURFACE-*`, `SETTINGS-HW-*`, `NVDEC-CUARRAY` | A deferred-physical-tests-hez kötődő kapuk követése; kisebb haszon, mert a kapuk fizikai teszthez kötöttek | **Kicsi–Közepes** |
| 11 | **Qt6 / UI**: `QT6-FINISH-001`, `QT6-UI-ELEMZES`, `SETTINGS-MENU/ROOT`, `EFFECTCHAIN`, `ARF`, `OPENUSD-3D`, `POINTCLOUD`, `DVD-MENU` | UI-tervek áttekintése; kevés kapu, főleg paritáslista | **Kicsi** |
| 12 | **Jelentések, mérések, auditok** (`docs/audit/*`, `*-REPORT`, `*-MEASUREMENT`) | Nem tervek, hanem bizonyítékok: nem kell jóváhagyási kapu; legfeljebb hivatkozott mellékletként | **Kicsi** |

## 4. Konkrét, azonnal látható hasznok (nem függnek az AI-tervezéstől)

1. **Egységes állapotmező és jóváhagyási nyilvántartás** a meglévő tervekre: melyik terv melyik verzióját ki hagyta jóvá, mikor (a Plan Review „Approval Record” exportja). Importálható a már meglévő fejlécekből, de csak olvasás után, kézi megerősítéssel, nem találgatással (az `Unknown` jelölés marad, ahol a fejléc nem egyértelmű).
2. **Verziócsaládok egyesítése** egy tervazonosító alá (pl. SUBTITLE-STUDIO 1.1 → 1.2): a Version Engine diffje megmutatná, mi változott.
3. **Döntési napló** a D-/Q-listákból egy helyen, hivatkozható döntésazonosítókkal.
4. **Jóváhagyott terv módosításának jelzése** (§2.10): ha egy már jóváhagyott terv tartalma változik, a rendszer új jóváhagyást kér, és jelzi.
5. **Scope Guard szabálytesztek a meglévő szabályokra** (AGENTS R-sorok): a gépi ellenőrzés előnye, hogy új terv beküldésekor azonnal látszik az ütközés (pl. nem Linux-cél, más adatbázis, automatikus modelletöltés).

## 5. Amire nem használnám

- A **mérési és audit jelentések** jóváhagyása: ezek bizonyítékok, nem tervek.
- **Kisebb, egy-két soros változtatások** (pl. egy hibajavítás): a kapu aránytalan teher lenne; küszöb kell, mikor kötelező a Plan Review (ajánlás: a `docs/plans/`-ba kerülő tervek és a „kockázatos PR” lista, `coordination.md` §2.9).
- Az **AI-generálás**: a Plan Review fogad és ellenőriz, tervet nem ír. A tervet az agent hozza.

## 6. Javasolt bevezetési sorrend (a F0 terv F1–F7 fázisaihoz igazítva)

| Lépés | Tartalom | Mikor |
|---|---|---|
| 1 | **Fejlesztői tervek** (a handoff eredeti hatóköre): BacklotHub G2, biztonság-/szabálytervek, infrastruktúra | F1–F7 |
| 2 | **Meglévő tervek betöltése olvasásra**: állapot és verziócsalád-egyesítés, döntési napló (4. pont 1–3) | F2 után, külön jóváhagyással |
| 3 | **Felhasználási irányok a videoszerkesztőn belül** (filmterv, szkript, vágási terv): `plan_kind` profilok | F7 után, külön terv; a BacklotHub-egyeztetés után |

## 7. Kérdések és döntések (Q-PR-15…18, az F0 terv 13. fejezetében is)

| ID | Kérdés | Döntés (István, 2026-12-04) |
|---|---|---|
| Q-PR-15 | A meglévő tervek **importálhatók-e** a Plan Review-ba olvasásra (a fejlécekből kinyert állapottal, kézi megerősítéssel)? | Igen, F2 után |
| Q-PR-16 | Legyen-e **küszöb**, mely terveknél kötelező a Plan Review (pl. minden `docs/plans/` terv)? | Igen, a `coordination.md` §2.9 kockázatos-lista mintájára |
| Q-PR-17 | A két csak kisbetű/nagybetűben eltérő fájl (`…-OSSZEVETES.md` / `…-osszevetes.md`) egyesítése: külön, kis feladat | Külön jóváhagyás, nem része a Plan Review-nak |
| Q-PR-18 | A `plan_kind` általános mag és a filmterv/szkript/vágási terv profilok (az előző üzenetekben felvetett irányok) felvétele a tervbe | Igen, „Felhasználási irányok” fejezetként, F7 utáni fázissal |

## 8. Nem ismert / nem megadott

- A tervek teljes tartalma: nem olvastam végig mindet **[Not Provided]**.
- Mely tervek vannak ténylegesen jóváhagyásra várva most: a fejlécekből nem állapítható meg megbízhatóan, ezért nem listázom **[Unknown]**.
- A BacklotHub megvalósítási ütemezése **[Unknown]**.
