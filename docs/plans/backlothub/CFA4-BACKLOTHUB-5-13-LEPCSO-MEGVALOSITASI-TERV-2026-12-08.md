# BacklotHub 5–13. lépcső (a 11a-val): közös megvalósítási terv (JÓVÁHAGYVA)

> **JÓVÁHAGYVA (István, 2026-12-11):** „jóváhagyom véglegesítsd”. A 7. pont K1–K7 javaslatai a terv részei. A szöveg egyebekben változatlan (R1.14a).

**Dátum:** 2026-12-08 · **Terv:** CFA4-BACKLOTHUB-001 1.1 · **Alap:** a G2-05…G2-13 (mind jóváhagyva), G3, a 4. lépcső terve és megvalósítása (CFA4-editor #426, beolvasztva) ·
**Állapot:** **jóváhagyva (2026-12-11)**; ez a „T0” csomag: a terv a `docs/plans/backlothub/` mappába kerül (R1.14a).

## 1. Jóváhagyási modell

István ezt a tervet **egyszer** hagyja jóvá. Jóváhagyás után a lépcsők sorban, lépcsőnkénti újabb jóváhagyás nélkül készülnek. Hozzá csak kerül:

1. **Mérési kapu:** a CFA4-MIN és a REV-05 (A/V-szinkron) mérés a 8. és a 13. lépcső előtt (K1, 2026-12-08). Ezt István végzi vagy hagyja jóvá.
2. **Érdemi terveltérés** (R1.2): a G2-ben rögzített adatmodell, hatókör, függőség vagy átvételi feltétel változása; új, a G3-ban nem szereplő függőség; új döntési kérdés; előfeltétel-szolgáltatás átvétele más projektből (R1.3).

Nem kell jóváhagyás: munkacsomag-sorrend a lépcsőn belül, tesztek, részletek a G2 kereteiben, a lépcső két PR-ra osztása.

## 2. Fontos megállapítás: a külső szolgáltatások még nincsenek meg

A `main` (a2385623) vizsgálata szerint **nincs** megvalósítva: File Services (ADR 0009 van, kód nincs), Media Services MS-1…MS-3 (ADR 0007 van), Event Fabric EF-R1, Application Launcher AL-1/AL-2 (AL-0/ADR 0014 van). Ezek más projektek, nem veszem át őket (R1.3), és nem létezőre nem építek stubbal (jóváhagyott szabály, 2026-11-02). Következmény: az 5., 6., 7. lépcső külső előfeltétel nélkül indulhat; a 8–13. lépcső mindegyike vár egy másik projekt szállítására.

| Szolgáltatás | Kell ehhez | Állapot (2026-12-08) |
|---|---|---|
| File Services FS-1 (FS-3 a 26.-hoz) | 5. (csatolmány, utólag), 8., 9., 10., 11. | csak ADR |
| Media Services MS-1 (probe, bélyegkép, proxy-job) | 8., 10. | csak ADR |
| Media Services MS-2, MS-3, `interchange.markers_export` | 13. | csak ADR |
| Application Launcher AL-1, AL-2 | 9. (megnyitás), 11a. | AL-0 a `main`-ben |
| Event Fabric EF-R1 | 12. | terv + melléklet |
| Mérés: CFA4-MIN, REV-05 | 8. G4 kapu, 13. | nyitva |

**Szabály a sorrendhez:** a lépcsők a számozás szerint haladnak, de ha a soron következő előfeltétele hiányzik, **nem indul**, jelzem a koordinátornak, és az első olyan későbbi lépcsőt viszem, amelynek minden előfeltétele megvan és amely nem függ a kihagyottól (lásd függőségi gráf). Az átugrás nem tervváltozás, ha a gráf megengedi.

## 3. Sorrend és függőségek

```
5 Task ──► 6 Dashboard ──► 7 Search
 │                              │
 └──► 8 Asset ──► 9 Workfiles ──► 10 Publisher ──► 11 Loader ──► 11a DCC Host
      (FS-1, MS-1, mérési kapu)        (FS-1, MS-1)    (FS-1)     (AL-1, AL-2)
 
12 Notification (EF-R1; 1., 4., 5. + 9., 10. eseményei) ──► 13 Review (MS-2/3, 8., 12. események, mérési kapu)
```

| Lépcső | Közvetlen függés (megvalósítva) | Külső előfeltétel | Mérési kapu |
|---|---|---|---|
| 5 Task Management | 1–4 | – (csatolmány FS-1 után kapcsol be) | – |
| 6 Dashboard | 2–5 | – | – |
| 7 Search | 2–5 | – | – |
| 8 Asset Management | 3–5 | FS-1, MS-1 | **igen** |
| 9 Workfiles | 8 | FS-1; megnyitás: AL-1 | – |
| 10 Publisher | 8, 9 | FS-1, MS-1 | – |
| 11 Loader | 8, 10 | FS-1 | – |
| 11a DCC Host | 9, 10, 11 | AL-1, AL-2 | – |
| 12 Notification Center + WF eseményvezérelt rész | 1, 4, 5 (+9, 10 eseményei) | EF-R1 | – |
| 13 Review és Approval | 5, 8, 12 | MS-2, MS-3, `markers_export` (13-2) | **igen** |

Az 5–7. lépcső és a külső szállítások párhuzamosak; várhatóan az 5–7. készül el, mire az első külső előfeltétel (FS-1, MS-1) megérkezik. A 12. a 8–11. előtt is mehet, ha az EF-R1 korábban kész, a gráf ezt megengedi (a 9., 10. eseményei utólag kapcsolódnak).

## 4. Közös szabályok minden lépcsőre

- **Alap:** a G2-dokumentum az adatmodell, a parancsok, a hibakódok és a tesztek forrása; a terv csak munkacsomagokra bontja. Új Python-függőség csak a G3-ban szereplő (itt: `python-dateutil` az 5.-hez).
- **Migráció:** Alembic, lépcsőnként egy (`0005_…`), up/down teszttel. Egy commit = egy azonosító (R6.1), `Claude-Session:` sor (R1.9).
- **Parancs minden:** `backlot.*` névtér, parancsregiszter, CLI/vezérlőcsatorna paritás; a jóváhagyás-jellegű átmenetek `human_only` (K2) csak a 13.-nál jönnek szóba.
- **Never crash (R2.x):** nincs elnyelt kivétel, korlátos listák és mélység, `BACKLOT_*` hibakódok, fordítás csak `i18n/*.tsv` (R5.8). Minden hibajavításhoz regressziós teszt.
- **Kapuk (EP-átadás, minden lépcsőn):** `.venv/bin/python -m ruff check python`, `-m mypy` (új fájl strict), `-m pytest -q python/tests --ignore=python/tests/test_qt_gui.py`, `cargo xtask ci`; a naplót a `cfa4-ci-runner` futtatja, a szűretlen napló a PR-ban (R6.3).
- **PR és átadás:** egy PR = egy lépcső (R1.6); ha nagy, két PR, de csak ha az első önmagában zöld és használható. Kész PR „Ready for review”, nem olvasztom be (R1.7, R1.12); lépcsőnként „Gazda: …” kezdetű issue a beolvasztandó PR-okkal. A szál csak a saját ágára pusholhat, ezért a következő lépcső ága a beolvasztás után indul friss `main`-ből (R1.5). A lépcső végén a `docs/plans/backlothub/README.md` és a modul README frissül.
- **Felület:** a BacklotHub külön PySide6-alkalmazás (`cfa4-backlothub`, #54), a `cfa4_qt` témájával, i18n-jével és vezérlőivel. Az alkalmazáshéj az 5. lépcsőben készül (TM-7, K3), minden későbbi lépcső felülete ebbe kerül. Automation-azonosító minden vezérlőn.
- **Mérés:** S/L profil a `scripts/dev/gen-backlot-data.py`-val a helyettesítő gépen; a CFA4-MIN végső mérés lépcsőnként nyitva marad, kivéve a kapus lépcsőket.
- **Dokumentum a mainre (R1.14a):** a jóváhagyott terv változatlanul `docs/plans/backlothub/`-ba kerül; ez a „T0” PR (csak MD), és az 5. lépcső PR-jától független.

## 5. Lépcsők munkacsomagjai

Jelölés: azonosító · tartalom · teszt. A részletes séma, parancs- és hibakódlista mindig a G2-ben van.

### 5. Task Management (G2-05, #53)

| ID | Tartalom | Teszt |
|---|---|---|
| TM-1 | `0005_task_management`: `person`, `task_type`, `task`, `task_assignment`, `task_dependency`, `task_recurrence`, `comment`; indexek, CHECK-ek | séma, up/down; „ugyanaz a produkció” szabályok DB-szinten |
| TM-2 | `person` szolgáltatás (OS-felhasználó-kötés), `comment` szolgáltatás (szerkesztés/törlés az auditban marad), SEC-06: az auditba csak azonosító | személy-teszt; megjegyzés-előzmény |
| TM-3 | Feladat szolgáltatás és parancsok (`backlot.task.*`), alfeladat (mélység ≤ 3), függőség körmentesség `pg_advisory_xact_lock`-kal | párhuzamos beszúrás nem zárhat kört; tulajdonságalapú teszt |
| TM-4 | WF-integráció: `TaskAdapter`, alapfolyamat `task_default`, predikátumok `all_subtasks_in_state`, `predecessors_done`; „megjegyzés + átmenet” egy tranzakcióban | őrfeltétel-tesztek, elutasítás-audit |
| TM-5 | Ismétlődő feladat (`rrule`, 30 napos idempotens példányosítás indításkor és listázáskor) | `(recurrence_id, occurrence_date)` idempotencia; hibás RRULE nem omlik össze |
| TM-6 | `backlot.task.history` (az auditnapló szűrt nézete + megjegyzések), csatolmány-kampó (kikapcsolva, FS-1 után) | előzmény-teszt |
| TM-7 | Qt: `cfa4-backlothub` alkalmazáshéj, feladatlista/-űrlap, megjegyzések, a 4. lépcső `available` gombjai és folyamatdiagram (K3), `backlot.open` | `--smoke --screenshot`, automation-azonosító paritás |
| TM-8 | Mérés S/L profilon, README, parancs- és hibakódlista | jegyzőkönyv a `docs/plans/backlothub/`-ban |

Kapuk: EP-1 (TM-3 után: körmentesség, párhuzamosság), EP-átadás.

### 6. Production Dashboard (G2-06, PERF-05 ≤ 2 s)

| ID | Tartalom | Teszt |
|---|---|---|
| DB-1 | Migráció: csempe-/nézetdefiníciók, összesítő nézetek (állapot-mátrix, határidő, feladatterhelés) | séma; nézet helyessége kis adaton |
| DB-2 | Összesítő szolgáltatás és parancsok (`backlot.dashboard.*`) | pontosság; üres produkció |
| DB-3 | Qt: csempék, diagramok (a diagrammodul a G2-06 szerint a 15. lépcsőig minimális), frissítés | screenshot; automation |
| DB-4 | PERF-05 mérés S/L profilon; csak ha nem teljesül, tranzakcióban frissített összesítő | jegyzőkönyv |

### 7. Search (G2-07, #44)

| ID | Tartalom | Teszt |
|---|---|---|
| SE-1 | Migráció: `unaccent`, `pg_trgm`, FTS-oszlopok és GIN-indexek az 5–7. lépcső objektumaira, mentett szűrő | séma, indexhasználat (`EXPLAIN`) |
| SE-2 | Zárt szűrőnyelv (deklaratív, korlátos), keresőszolgáltatás, jogosultsági szűrés | hibás/mély szűrő fuzz; nincs SQL-injekció |
| SE-3 | Parancsok és Qt keresősáv; a keresett típusok regisztrációs felülete a későbbi lépcsőknek | screenshot; S/L idők |

A 8. és 11. lépcső a G2-08/11 kérésére itt újravizsgálja, hogy az asset/betöltés kereshető-e (SE-4, a 8./11. lépcsőben).

### 8. Asset Management (G2-08) · mérési kapu

| ID | Tartalom | Teszt |
|---|---|---|
| AM-0 | **Kapu:** REV-05 és CFA4-MIN mérés lezárva; FS-1 és MS-1 a `main`-ben | – |
| AM-1 | Migráció: asset → termék → verzió → reprezentáció, `proxy_profile` (H.264 High 1080p, ~1 s GOP, 8 Mbps, AAC, MP4; 720p összehasonlító) | séma |
| AM-2 | Verzió-folyamat (`version_default`), WF-adapter | átmenet-tesztek |
| AM-3 | `files.*` integráció (importálás, ellenőrzőösszeg), `media.service.*` (probe, bélyegkép, proxy-job) | összeomlás importálás közben: nincs félkész fájl a katalógusban |
| AM-4 | Parancsok, Search-integráció (SE-4), Qt: eszközböngésző | screenshot; S/L |
| AM-5 | Mérés CFA4-MIN-en, README | jegyzőkönyv |

### 9. Workfiles (G2-09)

| ID | Tartalom | Teszt |
|---|---|---|
| WK-1 | Migráció: profilok, munkafájlok, közös úttemplate (a 8., 10. lépcsővel együtt) | séma; template-feloldás |
| WK-2 | Regisztráció, következő verziószám, `files.*` másolás | párhuzamos regisztráció; összeomlás-biztos másolás |
| WK-3 | „Megnyitás az alkalmazásban” (AL-1-re kapcsol; addig tiltott) | AL nélkül tiszta hibakód |
| WK-4 | Parancsok, Qt, README | screenshot |

### 10. Publisher (G2-10)

| ID | Tartalom | Teszt |
|---|---|---|
| PB-1 | Migráció: publikálási profil, futások, ellenőrzések; képsor = egy reprezentáció, sok fájl (G2-08 pontosítás) | séma |
| PB-2 | Négy fázis futtatója (Collect, Validate, Extract, Integrate), saját zárt bővítményfelület | fázis-hiba nem hagy félkész publikációt |
| PB-3 | Extract: `files.*`, `media.service.*`; Integrate: verzió létrehozása a 8. lépcsőben | tranzakciós visszagörgetés |
| PB-4 | Parancsok, Qt, mérés (2000 kockás 4K EXR-sor, CFA4-MIN) | jegyzőkönyv |

### 11. Loader (G2-11)

| ID | Tartalom | Teszt |
|---|---|---|
| LD-1 | Migráció: betöltési profil, inventory | séma |
| LD-2 | Függőségfeloldás (lánc és gyémánt, ismétlés nélkül), `files.resolve`/`files.verify` | függőségi gráf tesztek |
| LD-3 | `backlot.load.check` (szárazfuttatás) és `.run` (a szerkesztő importálójába), frissítés/hibakezelés | hibás profil nem tölt be |
| LD-4 | Search-integráció (SE-4), Qt, README | screenshot |

### 11a. DCC Integration Host (G2-11a, #57)

Hatókör: host, adapterkeret és **Blender-adapter** (11a-1). Krita (11a-2) és Natron (11a-3) a Blender-adapter G5-je után, külön, a terv szerint később.

| ID | Tartalom | Teszt |
|---|---|---|
| DH-1 | Migráció: host-munkamenetek; Unix-socket, `SO_PEERCRED` ellenőrzés, protokoll | peer-azonosítás teszt; idegen UID elutasítva |
| DH-2 | Kontextus és adapterkeret `cfa4_dcc` (csak standard könyvtár, saját zárt bővítményfelület, nincs Pyblish) | keret-egységtesztek |
| DH-3 | Blender-adapter: AL-2 telepítésellenőrzés, publikálás és betöltés a DCC-ből | Blender-mentes CI: protokoll-tesztek; fizikai teszt a halasztott-lista szerint (R1.15) |
| DH-4 | Parancsok, hibakódok, README | – |

### 12. Notification Center + a WF eseményvezérelt része (G2-12, #58)

| ID | Tartalom | Teszt |
|---|---|---|
| NC-0 | **Kapu:** EF-R1 (F1–F5, Rust és Python SDK) a `main`-ben; a `backlot` domain a subject-katalógusban (#58) | – |
| NC-1 | Migráció: outbox, értesítés, feliratkozás, rendszerüzenet | séma |
| NC-2 | Outbox és továbbító (1., 4., 5., majd 9., 10. események) | at-least-once, duplikáció-tűrés; összeomlás után folytatás |
| NC-3 | Értesítésfeldolgozás, asztali értesítés (D-Bus, a PySide6-on át) | busz nélkül nincs hiba |
| NC-4 | WF: határidő-figyelmeztetés, eseményre induló szabályok (G2-12 §6) | szabály-hurok védelem, korlátos láncmélység |
| NC-5 | Parancsok, Qt értesítési központ, README | screenshot |

### 13. Review és Approval (G2-13) · mérési kapu

| ID | Tartalom | Teszt |
|---|---|---|
| RV-0 | **Kapu:** REV-05 és CFA4-MIN mérés; MS-2 a `main`-ben (MS-3 az elfogadáshoz) | – |
| RV-1 | Migráció: munkamenet, jegyzet, annotáció, döntés, körök | séma |
| RV-2 | Verzió-folyamat pontosítása (G2-13 §2), döntés egy tranzakcióban, jóváhagyás átmenetei `human_only` (K2, R5.12) | `HUMAN_ONLY_REFUSED` minden nem GUI-csatornán, auditálva; `human_only` paritásteszt |
| RV-3 | Annotáció és megjegyzés | – |
| RV-4 | Lejátszás és összehasonlítás (MS-2 képkockaszerver; két verzió szinkron léptetése) | – |
| RV-5 | Export: PDF (`QPdfWriter`, G3-on ellenőrizni), OTIO-marker (13-2) csak a `markers_export` után | – |
| RV-6 | **V2:** a teljes REV-01…08 CPU-only és GPU-s gépen (G5) | mérési jegyzőkönyv, István elfogadása |

## 6. Ellenőrzési pontok összefoglalva

- **Lépcső-kapu:** a lépcső saját EP-i (fent) és az EP-átadás zöld, mielőtt a PR „Ready for review”.
- **Előfeltétel-kapu:** a külső szolgáltatás a `main`-ben van (nem stub); a hiányzót a koordinátornak jelzem.
- **Mérési kapu:** csak 8. és 13.
- **Terv-kapu:** minden lépcső végén ellenőrzöm, hogy a megvalósítás a G2-től nem tért-e el érdemben; ha igen, megállok és jóváhagyást kérek.

## 7. Nyitott kérdések (javaslattal)

| # | Kérdés | Javaslat |
|---|---|---|
| **K1** | Ki és mikor szállítja a File Services, Media Services, Event Fabric és Application Launcher megvalósítását (más projektek)? A 8–13. lépcső ettől függ. | A koordinátor és István rendeli hozzá; én nem veszem át (R1.3). Addig az 5–7. lépcső készül, utána az előfeltétel szerinti első lépcső. |
| **K2** | Mikor végezzük a REV-05 és a CFA4-MIN mérést? | A 7. lépcső végéig, hogy a 8. ne várjon; István jelzi az időpontot, én előkészítem a mérőszkriptet (`v1-bench.sh` bővítése). |
| **K3** | A 12. előbbre mehet-e a 8–11. elé, ha az EF-R1 korábban kész? | Igen, a gráf megengedi; nem tervváltozás. |
| **K4** | A 11a hatóköre ebben a tervben csak a host és a Blender-adapter-e? | Igen; Krita és Natron külön, a Blender-adapter G5-je után, saját jóváhagyással. |
| **K5** | A 13-2 (OTIO-marker) és a PDF-export a lépcső része-e a `markers_export` hiányában? | A PDF igen; az OTIO-marker a Rust-parancs megérkezése után, külön csomagként. Más projektet nem érintek. |
| **K6** | Az 5. lépcső tartalmazza az alkalmazáshéjat (`cfa4-backlothub`, #54)? | Igen (TM-7); így a 6. és a további lépcsők felülete egy helyre kerül. |
| **K7** | Egy PR lépcsőnként, szükség esetén kettő? | Igen; a PR-ok a beolvasztás után indulnak (a szál csak a saját ágára pusholhat), ezért egy lépcső = legfeljebb két egymás utáni PR. |

Más tervváltozást nem tartalmaz. T0 (ez a PR) után: TM-1.
