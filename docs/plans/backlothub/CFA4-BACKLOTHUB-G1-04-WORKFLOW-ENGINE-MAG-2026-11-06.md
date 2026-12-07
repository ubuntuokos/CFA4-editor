# BacklotHub 4. lépcső – Workflow Engine (mag): G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.12 · **Döntés:** #19 (a mag a 4. lépcsőben, az
eseményvezérelt rész a 12.-ben, az Event Fabric EF-R1 után) · **Állapot:** G1-jelentés · implementáció nincs

## 1. A mag hatóköre (#19 szerint)

| A 4. lépcsőben (mag) | A 12. lépcsőben (Event Fabric után) |
|---|---|
| Állapotgépek (státuszok + engedélyezett átmenetek) objektumtípusonként | Eseményvezérelt folyamatok |
| Feltételes lépések (őrfeltétel az átmeneten) | Automatikus feladatkiosztás eseményre |
| Jóváhagyási ágak (pl. „Jóváhagyva” / „Módosítás kérve”) | Értesítések |
| Határidőszabályok kiértékelése lekérdezéskor | Határidő-figyelmeztetés eseményként |
| Hibakezelés: tiltott átmenet elutasítása hibakóddal | – |
| Folyamatverziózás: egy objektum mindig azt a folyamatverziót követi, amellyel elindult | – |

Minden átmenet auditált (CFA4-AUDIT-001), és ugyanabban a tranzakcióban íródik, mint a státuszváltás.

## 2. CFA4-tervek és -implementációk

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| `docs/plans/CFA4-EVENT-FABRIC-001-1.0.md` | Az Event Fabric **nem** hajt végre munkafolyamatot (13.4: „Az Event Fabric nem hajt végre munkafolyamatokat”). A 12. lépcsőben ez lesz az eseményforrás |
| `crates/engine` parancsrendszer (`CommandSpec`: id, `enabled()`, `run()`) | **Minta:** minden átmenet egy parancs. Az `enabled()` az őrfeltétel analógja. A BacklotHub átmenetei is parancsként jelenjenek meg, így a CLI, az MCP és az ügynökök is elérik („minden egy parancs”) |
| Workflow-/állapotgép-terv | **Nincs** |

## 3. CFA3/FA3

| Forrás | Commit | Értékelés |
|---|---|---|
| FA3 `FA3-AGENT-RUNTIME-SEMANTICS-001.md` (típusos workflow-gráf, Temporal mint „durable workflow authority”) | `a9c724da` | **Nem releváns:** ügynöki munkaterhelések futtatására szól, nem produkciós státuszfolyamatra. A Temporal szerverfüggősége az M1-ben aránytalan. Elvetve |
| CFA3 | `a021ef36` | Nincs workflow-terv |

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **python-statemachine** | `fgmacedo/python-statemachine` @ `ec5d8173` (2026-10-16) | MIT | Deklaratív állapotgép, őrfeltételek (`cond`), validálás, diagramexport | **Jelölt függőségnek** a mag futtatójához. Aktívan karbantartott |
| **transitions** | `pytransitions/transitions` @ `bd42b38f` (2025-09-09) | MIT | Állapotgép, feltételek, hierarchikus állapotok | Alternatív jelölt; régebbi API |
| **SpiffWorkflow** | `sartography/SpiffWorkflow` @ `9423eb94` (2026-10-29) | LGPL-3.0 | Teljes BPMN 2.0 motor Pythonban | **Elvetve a maghoz:** a BPMN a produkciós státuszfolyamatokhoz túl nehéz. Később, összetett jóváhagyási láncoknál újravizsgálható |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8` | LGPL-3.0 | `StatusList` objektumtípusonként; feladatfüggőségek | Minta a típusonkénti státuszkészlethez (a 2. lépcsővel közös) |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805` (`task_status.py`) | AGPL-3.0 | Státusz attribútumai (pl. „done”, „retake”, „feedback request”, kliens által látható) | Csak referencia |

**Fontos megkötés:** az állapotgép-könyvtár csak **futtató** lehet. A folyamatdefiníció (állapotok,
átmenetek, őrfeltételek, verzió) a BacklotHub saját adata PostgreSQL-ben, deklaratív formában (JSON-séma).
Így a folyamat felhasználói felületen szerkeszthető és verziózható, a könyvtár pedig kicserélhető.

## 5. Javasolt modell (G2-re előkészítve)

- **`WorkflowDefinition`** (UUIDv7, név, objektumtípus, verzió, állapot: tervezet / aktív / visszavont):
  - állapotok listája;
  - átmenetek: honnan, hová, parancs-id, őrfeltételek, szükséges szerep;
  - kezdő állapot, végállapotok.
- **`WorkflowInstance`**: objektum ↔ definícióverzió kötés, aktuális állapot. Egy új definícióverzió nem
  változtatja meg a már futó példányokat. Migrálni csak kifejezett, auditált művelettel lehet.
- **Őrfeltételek** zárt, deklaratív nyelven, nem tetszőleges kód. Példák: „minden alfeladat kész”,
  „van jóváhagyott verzió”, „a határidő nem múlt el”. Ez biztonsági és never-crash követelmény is.
- **Alapfolyamatok:** feladat, verzió-jóváhagyás, produkció. A produkció a 2. lépcső egyszerű státuszlistáját
  váltja ki.
- **Hiba:** tiltott átmenet esetén `WF_TRANSITION_NOT_ALLOWED`, nem teljesülő feltételnél
  `WF_GUARD_FAILED`, az ok megnevezésével. Mindkettő auditesemény `outcome = rejected` értékkel.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Állapotgép-futtató | Donor Candidate (python-statemachine, MIT) |
| Folyamatdefiníció, verziózás, példányok | Own Implementation Required |
| Őrfeltétel-nyelv | Own Implementation Required |
| Átmenet = CFA4-parancs | Existing CFA4 Implementation (parancsrendszer mint minta) |
| Eseményvezérelt rész | 12. lépcső (Event Fabric EF-R1 után) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A futtatókönyvtár kiválasztása (python-statemachine vagy transitions) a
G3-on (licenc) és a G2-n (architektúra) véglegesedik. Ellenőrizendő még, hogy elérhető-e Ubuntu 26.04
csomagként, vagy a CFA4 hash-ellenőrzött Python-függőségei közé kerül (`--require-hashes`, `docs/development/linux.md`).
