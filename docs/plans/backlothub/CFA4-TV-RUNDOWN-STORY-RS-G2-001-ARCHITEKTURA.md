# CFA4-TV-RUNDOWN-STORY-RS-G2-001 – Rundown & Story modul (BacklotHub 27. lépcső): G2 architektúra (és G3 előre)

**Állapot:** JÓVÁHAGYVA (István, 2026-12-24: „jóváhagyom, véglegesítsd és mehet a fejlesztése”); az RS-G4 és RS-G5 indulhat
**Dátum:** 2026-12-24 · **Kérte:** István · **Szülő:** `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV` 5. fejezet (RS-G2, RS-G3 sor)
**Előzmény:** `CFA4-TV-RUNDOWN-STORY-RS-G1-001-KOVETELMENYEK` (jóváhagyva, Q1–Q3 eldöntve; a követelmények RS-R1…R9)
**Épül rá:** G2-02 (közös oszlopok, státuszlista, parancsregiszter), G2-03 (szerkezeti elem), G2-04 (munkafolyamat-motor), G2-07 (keresés), G2-12 (értesítés, outbox), G2-13 (jóváhagyás, `human_only`), G2-22 (script-hivatkozás), G2-25 (átadási csomag), ADR 0006, ADR 0009 (File Services), ADR 0016 (optimista zárolás).
**Hatókör:** csak az architektúra (adatmodell, parancsok, hibakódok, események, licenc). Kód, migráció nincs. A modul BacklotHub-modul; a megvalósítás (RS-G4) a BacklotHub gazdához tartozik, ez a dokumentum a TV-terv RS-G2 sora.

Új döntési kérdés nincs: minden nyitott pont lezárva (11. fejezet). **Új függőség nincs** (RS-G3, 10. fejezet).

## 1. Hatókör és határok

| Benne van | Nincs benne |
|---|---|
| Story, story-verzió, rundown, blokk, elem, hivatkozás; idő- és csúszásszámítás; nyomonkövetési lekérdezés; státusz és jóváhagyás; audit, esemény, keresés | Playout, adásvezérlés, cue-sor (LIVE-STUDIO S4a); új eseménymotor; külön adatbázis; a `cfa4-project` szekvenciafogalma; MOS-adapter (csak a felület helye, 8. fejezet) |
| Hivatkozás a médiaelemre (File Services azonosító), a vágóprojektre (csak UUID), QC-jelentésre (azonosító + SHA-256), csomagra | Az ingest (`cfa4-ingest`) vagy a felirat-QC módosítása; a hivatkozott dolgok tartalma |

Az ingest szál (IN-1/IN-2) és a felirat-QC felé **nincs függés**: a modul csak a File Services azonosítót és a QC-jelentés azonosítóját+kivonatát tárolja; amíg a kapcsolódó modul nincs a `main`-ben, a hivatkozás-fajta kikapcsolt (6.3).

## 2. Elhelyezés

```
python/cfa4_backlothub/rundown/
    __init__.py   model.py (SQLAlchemy Core táblák)   timing.py (Tick-aritmetika, tiszta függvények)
    service.py    links.py (hivatkozás-ellenőrzés, nyomkövetés)   handlers.py (parancs-kezelők)
```
A parancsok a `commands.py` regiszterébe kerülnek (`backlot.story.*`, `backlot.rundown.*`); a migráció a `migrations/versions/` láncának következő szabad revíziója (a G4 indulásakor ellenőrzendő, a `main` aktuális feje utáni). Minden parancs egy tranzakció: üzleti változás + audit + outbox-sor (G2-12, ADR 0016).

## 3. Adatmodell (DDL-vázlat, `backlot` séma)

Minden tábla a G2-02 közös oszlopaival (`id` UUIDv7, `production_id`, `created_at/by`, `updated_at/by`, `row_version integer`, `deleted_at`); a `row_version` eltérése `CONFLICT_STALE_VERSION` (ADR 0016). A törlés logikai (`deleted_at`), az archiválás külön állapot.

```sql
CREATE TABLE backlot.story (
    id uuid PRIMARY KEY, production_id uuid NOT NULL REFERENCES backlot.production(id),
    code text NOT NULL,                                   -- produkción belül egyedi
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 300),
    summary text CHECK (length(summary) <= 20000),
    owner_person_id uuid REFERENCES backlot.person(id),   -- szerző/felelős
    status_id uuid NOT NULL REFERENCES backlot.status(id),
    planned_duration_tick bigint CHECK (planned_duration_tick >= 0),
    script_ref jsonb,                                     -- G2-22 hivatkozás: {"breakdown_id": uuid, "range": [..]}; null = nincs
    archived_at timestamptz, current_version integer NOT NULL DEFAULT 1,
    ...közös oszlopok, UNIQUE (production_id, code)
);
CREATE TABLE backlot.story_version (                      -- RS-R4: változtathatatlan pillanatkép
    story_id uuid NOT NULL REFERENCES backlot.story(id), version integer NOT NULL,
    snapshot jsonb NOT NULL CHECK (octet_length(snapshot::text) <= 1048576),   -- cím, összefoglaló, hossz, hivatkozások
    note text, created_at timestamptz NOT NULL, created_by text NOT NULL,
    PRIMARY KEY (story_id, version)
);
CREATE TABLE backlot.rundown (
    id uuid PRIMARY KEY, production_id uuid NOT NULL REFERENCES backlot.production(id),
    code text NOT NULL, title text NOT NULL,
    air_ref text,                                         -- az adás azonosítója (szabad szöveg; LIVE-STUDIO felé UUID-hivatkozás lehet)
    planned_start timestamptz,
    status_id uuid NOT NULL REFERENCES backlot.status(id),
    archived_at timestamptz, ...közös oszlopok, UNIQUE (production_id, code)
);
CREATE TABLE backlot.rundown_block (
    id uuid PRIMARY KEY, rundown_id uuid NOT NULL REFERENCES backlot.rundown(id),
    position integer NOT NULL CHECK (position >= 0), title text NOT NULL,
    ...közös oszlopok, UNIQUE (rundown_id, position) DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE backlot.rundown_item (
    id uuid PRIMARY KEY, rundown_id uuid NOT NULL REFERENCES backlot.rundown(id),
    block_id uuid NOT NULL REFERENCES backlot.rundown_block(id),
    story_id uuid NOT NULL REFERENCES backlot.story(id),
    position integer NOT NULL CHECK (position >= 0),
    planned_duration_tick bigint NOT NULL CHECK (planned_duration_tick >= 0),   -- alap: a story tervezett hossza, felülírható
    actual_duration_tick bigint CHECK (actual_duration_tick >= 0),              -- NULL: még nincs tény
    note text, ...közös oszlopok,
    UNIQUE (block_id, position) DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE backlot.story_link (                         -- RS-R5, RS-R9
    id uuid PRIMARY KEY, story_id uuid NOT NULL REFERENCES backlot.story(id),
    kind text NOT NULL CHECK (kind IN ('structure_entity','media_item','edit_project','qc_report','delivery_package')),
    ref_id text NOT NULL,                                 -- szerkezeti elem/csomag: UUID; médiaelem: File Services azonosító; projekt: UUID; QC: jelentés-azonosító
    ref_sha256 bytea,                                     -- csak qc_report-nál kötelező, 32 bájt
    ...közös oszlopok, UNIQUE (story_id, kind, ref_id)
);
CREATE INDEX story_link_ref ON backlot.story_link (kind, ref_id);       -- fordított nyomkövetés
```

- **Idő:** minden időtartam `bigint` `Tick` (254 016 000 000/s, R5.10); `f64` sehol. A számítás Pythonban, egész-aritmetikával (`timing.py`, RS-Q2); az SQL-összegzés csak ellenőrzésre van. A legnagyobb ábrázolható idő ≈ 420 nap: az összeg túlcsordulása `RUNDOWN_DURATION_OVERFLOW`, nem csendes hiba. Naptári idő (`planned_start`) `timestamptz` UTC.
- **Státusz (RS-R3):** két új G2-02 típusú státuszlista, `story` és `rundown`; a story alapértéke `PLANNED, INGESTING, EDITING, REVIEW, APPROVED, DELIVERED`, a rundowné `PLANNED, ON_AIR_READY, DONE` (a rundown listája új javaslat, mert az RS-G1 csak a story-státuszt nevesíti; a lista konfigurálható, nem kód). A státusz a listából való: `STATUS_NOT_IN_LIST`, adatbázis-trigger is megköveteli (G2-02 elve).
- **Rendezés (RS-R2):** a `position` egész szám, a mozgatás egy tranzakcióban újraszámozza az érintett testvéreket (halmozott egyediség `DEFERRABLE`), a megváltozott sorok `row_version`-je nő; egy esemény (`rundown.item.moved`). Nincs tört- vagy lebegőpontos sorrend.
- **Story ↔ rundown-elem:** egy story több rundownban is szerepelhet (ismétlés, ismételt adás); egy rundownban kétszer is, ha a felhasználó így akarja (nincs egyediség a `(rundown_id, story_id)` párra).
- **Keresés (G2-07):** `story` (code A; title B; summary C) és `rundown` (code A; title B) generált keresővektor, a 0008 migráció mintája szerint, `SearchProvider` regisztrációval.

## 4. Státusz, jóváhagyás, verzió

- A story munkafolyamat-alanya a G2-04-nek (`subject_kind = 'story'`); az átmeneteket a motor generálja, a parancsok `backlot.story.<átmenet>` néven jönnek (pl. `.submit_review`, `.approve`, `.request_changes`, `.deliver`). Az alap-munkafolyamat: `PLANNED → INGESTING → EDITING → REVIEW → APPROVED → DELIVERED`, a `REVIEW`-ból visszalépés `EDITING`-be (`request_changes`).
- **A jóváhagyás-jellegű átmenet (`approve`, `request_changes`) `human_only`** (R5.12, a G2-13 K2 döntése szerint): csak a GUI felhasználói gesztusa hívhatja; minden más csatorna `HUMAN_ONLY_REFUSED`-et kap, auditálva. A G2-13 adatmodelljét (munkamenet, jegyzet) ez a modul **nem bővíti**: a story-jóváhagyás a motor átmenete, a G2-13 `review.decide` parancsát nem érinti.
- **Story-verzió (RS-R4):** minden tartalmi módosítás (cím, összefoglaló, hossz, script-hivatkozás, hivatkozások) a `current_version`-t növeli és `story_version` pillanatképet ír, **ugyanabban a tranzakcióban**; a státuszváltás nem hoz új verziót. A verzió lekérhető és összehasonlítható (`backlot.story.version.get/list`), visszaállítani **nem** lehet (új verzió készül a régi tartalmával: `backlot.story.version.restore`, auditált).

## 5. Rundown-számítás (RS-R2, RS-R6)

- Összidő: a rundown-elemek `planned_duration_tick` összege (nem törölt, nem archivált elemek); tényleges összidő: az `actual_duration_tick` összege azokra az elemekre, ahol van; hiányzó tény nem nulla, hanem a számítás jelzi (`actual_complete: false`).
- Csúszás: elem szinten `actual − planned`, rundown szinten a tényleges elemek összegére (a tény nélküli elemek nem számítanak bele, `slip_scope` jelzi). Előjeles `bigint`; a lekérdezés `backlot.rundown.timing`. Tervezett befejezés = `planned_start` + tervezett összidő (UTC-ben, `chrono`-szintű naptár-aritmetika a `timestamptz` típuson, kézi dátum-algoritmus nincs, R5.10).
- Az eredmény **nem tárolt**, mindig a tényleges sorokból számolt (nincs elévülő denormalizált összeg).

## 6. Hivatkozások és nyomonkövetés (RS-R5, RS-R9)

### 6.1 Lánc
`story → médiaelem → projekt → master → QC-jelentés → csomag → átadás`. A tárolt hivatkozás-fajták: `structure_entity`, `media_item`, `edit_project`, `qc_report`, `delivery_package` (a „master” a médiaelem egy szerepe, külön fajta nem kell; az „átadás” a csomag állapota, G2-25).

### 6.2 Lekérdezés
- Előre: `backlot.story.trace {story_id}` a hivatkozásokat a fenti lánc sorrendjében adja, mindegyikhez `link_state`-tel.
- Vissza: `backlot.trace.by_ref {kind, ref_id}` az összes story-t adja, amely az adott médiaelemre, projektre, jelentésre vagy csomagra hivatkozik (index: `story_link_ref`). Egy lekérdezés, nem rekurzió: mélység nincs.

### 6.3 Ellenőrzés
- Hivatkozás felvételekor a modul az illetékes szolgáltatással ellenőriz: `media_item` → `files.resolve` (File Services, ADR 0009); `qc_report` → a jelentés-azonosító létezik **és** a SHA-256 egyezik; `structure_entity` → G2-03; `delivery_package` → G2-25; `edit_project` → **csak UUID-formátum**, a modul a `cfa4-project`-et nem olvassa (RS-G1: a szekvenciafogalmat nem vesszük át).
- **Olvasáskor** minden hivatkozás `link_state`-je: `ok`, `missing` (a cél nincs), `changed` (QC-jelentés kivonata eltér), `unverified` (a szolgáltatás nem elérhető). Hiány **vezérelt jelzés**, a lekérdezés sikeres marad; összeomlás és kivétel nincs (RS-R9, R2).
- **Kikapcsolt fajta:** ha a célmodul még nincs a `main`-ben (pl. G2-25 átadási csomag, amíg nincs megvalósítva), a fajta felvétele `RUNDOWN_LINK_KIND_UNAVAILABLE`; a fajta a CHECK-ben benne van, így később migráció nélkül bekapcsolható. Helyettesítő (pl. szabad szövegű csomagnév) nincs.
- A szolgáltatások hívása korlátos időkorláttal és kötegelve történik; egy lassú vagy leálló szolgáltatás `unverified`-et ad, nem blokkolja a lekérdezést.

## 7. Parancsok és hibakódok (RS-R8)

Minden képesség parancs a `backlot.` névtérben; azonos leíró mezők, mint az engine-parancsoknál (`id`, `label` fordítási kulcs, `menu_path`, `params` JSON Schema, `enabled`, `run`); ügynökkel, CLI-vel, MCP-vel hívható. Az eredmény a meglévő `{"ok": …, "code": …, "detail": …}` alak.

| Parancs | Mit csinál |
|---|---|
| `backlot.story.create / update / get / list / archive / unarchive` | Story életciklus; `update` `row_version`-nel (RS-R1) |
| `backlot.story.<átmenet>` (`submit_review`, `approve`*, `request_changes`*, `deliver`, …) | A G2-04 generált átmenetei (*`human_only`) |
| `backlot.story.version.get / list / restore` | Verziók (4. fejezet) |
| `backlot.story.link.add / remove / list` | Hivatkozások (6. fejezet) |
| `backlot.story.trace`, `backlot.trace.by_ref` | Nyomkövetés előre és vissza |
| `backlot.rundown.create / update / get / list / archive / unarchive` | Rundown életciklus |
| `backlot.rundown.block.add / update / remove / move` | Blokkok |
| `backlot.rundown.item.add / update / remove / move` | Elemek, sorrend, tervezett/tényleges hossz |
| `backlot.rundown.timing` | Összidő és csúszás (5. fejezet) |
| `backlot.rundown.status.set`, `backlot.story.status.set` | Státuszváltás a listán belül, ahol a motor nem ír elő átmenetet (rundown) |

Hibakódok (angol, stabil; a felület fordít): `STORY_NOT_FOUND`, `STORY_CODE_TAKEN`, `RUNDOWN_NOT_FOUND`, `RUNDOWN_CODE_TAKEN`, `RUNDOWN_BLOCK_NOT_FOUND`, `RUNDOWN_ITEM_NOT_FOUND`, `RUNDOWN_POSITION_INVALID`, `RUNDOWN_DURATION_INVALID`, `RUNDOWN_DURATION_OVERFLOW`, `RUNDOWN_ARCHIVED` (archivált rundown nem módosítható), `STORY_LINK_INVALID`, `STORY_LINK_DUPLICATE`, `RUNDOWN_LINK_KIND_UNAVAILABLE`, `STORY_VERSION_NOT_FOUND`; változatlanul: `INPUT_INVALID`, `STATUS_NOT_IN_LIST`, `CONFLICT_STALE_VERSION`, `HUMAN_ONLY_REFUSED`, `WF_*`, `FILES_*`.

## 8. Események, értesítés, külső adapter

- **Outbox (G2-12):** `story.created`, `story.updated`, `story.version.created`, `story.status.changed`, `story.link.changed`, `rundown.created`, `rundown.updated`, `rundown.item.added`, `rundown.item.moved`, `rundown.item.removed`, `rundown.timing.changed`. A subject a story vagy a rundown UUID-ja; a tartalom a változott azonosítók és a mezőnkénti régi/új érték, szöveg nélkül (a hosszú szöveg nem kerül az eseménybe).
- **Értesítés (RS-R4):** a rundown változásáról (elem hozzáadva/mozgatva/eltávolítva, időzítés változott) a G2-12 feliratkozási modellje szerint értesül a rundown felelőse és a feliratkozott tagok; új értesítési motor nincs.
- **Audit:** minden írás auditált (G2-01), a `story_version` pillanatkép nem helyettesíti az auditot.
- **Külső adapter (RS-R7):** csak a felület helye: egy `RundownAdapter` protokoll (`import_rundown`, `export_rundown`) a modulban, **implementáció és MOS nincs** (RS-Q3); a G2-11A host-minta használhatósága a G4 előtt külön, rövid vizsgálat tárgya, nem kötelezően az 1. kiadásé.

## 9. Never crash (R2)

- Minden bemenet ellenséges: hossz- és tartományellenőrzés a szolgáltatásban és CHECK-ekkel; a `snapshot` mérete korlátos; a `position` és a hossz nem negatív; `checked` egész-aritmetika a `timing.py`-ban, túlcsordulás vezérelt hiba.
- Egy hivatkozott szolgáltatás kiesése nem dönt el egy lekérdezést (6.3). A mozgatás és az újraszámozás egy tranzakció: félig nem marad meg.
- Regressziós teszt minden javított hibához (R2.6).

## 10. G3 előre: függőség és licenc (RS-G3)

**Új függőség nincs.** Használt: SQLAlchemy 2 és Alembic (MIT, már a G2-02 óta), psycopg 3 (LGPL-3.0, a G2-01 szerint), a meglévő `cfa4_audit`. Új licencű kód, átvett kód, asset, modell nincs. A GPL-3.0-or-later fejléc a meglévő szabály szerint (R3.1). A G3-jegyzékhez a G4 nem ad sort, ha a szabály tartva marad.

## 11. Lezárt kérdések

| # | Kérdés | Lezárás |
|---|---|---|
| A1 | Rundown-státuszlista? | `PLANNED, ON_AIR_READY, DONE`, konfigurálható (3. fejezet) |
| A2 | Egy story több rundownban? | Igen, korlátozás nélkül (3. fejezet) |
| A3 | Story-jóváhagyás hol? | G2-04 átmenet, `human_only`; a G2-13 adatmodellje nem bővül (4. fejezet) |
| A4 | Tárolt vagy számolt összidő? | Számolt, nem tárolt (5. fejezet) |
| A5 | Hiányzó célmodul (G2-25) esetén? | A fajta kikapcsolt, vezérelt hibával; nincs helyettesítő (6.3) |
| A6 | `edit_project` mélysége? | Csak UUID, a `cfa4-project`-et nem olvassa (6.3) |
| A7 | Külső adapter az 1. kiadásban? | Nem (RS-Q3), csak a protokoll helye |

## 12. Sorrend, átvételi feltételek, tesztek (RS-G4/G5-re előre)

Az RS-G4 sorai (csak jóváhagyás után): **RS-1** séma és migráció, közös oszlopok, státuszlisták, trigger; **RS-2** `timing.py` + szolgáltatás (story, verzió, rundown, blokk, elem); **RS-3** hivatkozások, nyomkövetés, esemény, keresés; **RS-4** parancsok, `human_only`, CLI-paritás. RS-G5 (TV-bekötés) az RS-4 után, a TV-F1/F2 már `main`-en.

| Követelmény | Teszt (a G4 elfogadásához) |
|---|---|
| RS-R1 | Életciklus és `CONFLICT_STALE_VERSION` két egyidejű íráson; minden írás audit-sort ad |
| RS-R2 | Property-teszt: mozgatás után a sorrend összefüggő és egyedi; az összidő egyezik az elemek összegével; túlcsordulás-teszt |
| RS-R3 | Státusz a listán kívül elutasítva (szolgáltatás és trigger); `approve` más csatornán `HUMAN_ONLY_REFUSED`; `human_only` paritásteszt |
| RS-R4 | Verzió ugyanabban a tranzakcióban; hibainjektálás: nincs félkész verzió; esemény az outboxban, értesítés a feliratkozottnak |
| RS-R5 | Minta-lánc (story → médiaelem → projekt → QC → csomag) előre és vissza lekérdezhető |
| RS-R6 | Csúszás elem és rundown szinten; tény nélküli elem jelzése |
| RS-R7 | Az adapter-protokoll létezik, implementáció nélkül; nincs hálózati hívás |
| RS-R8 | Minden parancs CLI-ből és vezérlőcsatornán is hívható |
| RS-R9 | Hiányzó médiaelem, eltérő QC-kivonat, leállt szolgáltatás, kikapcsolt fajta: vezérelt jelzés, nincs kivétel |
| G1 elfogadás | Minta-rundown (3 story, 2 blokk) PLANNED-től DELIVERED-ig auditnyommal |

Teljesítmény (R8.5): 10 000 story és 500 rundown-elem rundownonként mellett a `rundown.get` és `rundown.timing` mérése a referenciagépen, az eredmény a PR-ban; célérték a G4-ben a mérés után kerül rögzítésre, nem előre. (Ha a mérés nem valósítható meg a felhőből, kihagyott fizikai tesztként sor a `deferred-physical-tests.md`-be, R1.15.)

## 13. G2-eredmény

**Javaslat: PASS.** Új döntési kérdés nincs, új függőség nincs. A tervfájlba (R1.14b) a jóváhagyás után az `CFA4-TV-INGEST-RUNDOWN-001` 5. fejezetének alfejezeteként, és a BacklotHub `docs/plans/backlothub/` mappájába (a G1 mintájára) kerül, a gazda olvasztja be.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-24 | Első javaslat (RS-G2 + RS-G3 előre), jóváhagyásra |
| 2026-12-24 | Jóváhagyva (István), véglegesítve; változatlan tartalommal kerül a BacklotHub `docs/plans/backlothub/` mappájába |
