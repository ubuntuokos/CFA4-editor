# BacklotHub 16. lépcső – TimeTracker: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.10, F6 · **Előfeltétel:** 4. és 5. lépcső ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.10)

- feladatonkénti időmérés;
- kézi időrögzítés;
- munkamenetek;
- időráfordítási kategóriák;
- összesítések;
- jóváhagyás;
- riportok.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Időkövetési terv vagy kód | **Nincs** |
| Task Management G1 (`Task`: becslés, tényleges kezdés és befejezés) | A ráfordítás a feladathoz kötődik; a becslés és a tény összevethető |
| Workflow Engine G1 | Az időlap jóváhagyása egy újabb alapfolyamat (beadva → jóváhagyva / visszaküldve) |
| Resource Planning G1 (`Resource`, `Availability`) | A ráfordítás az erőforráshoz kötődik; a kapacitás és a tény összevethető |

## 3. CFA3/FA3

Időkövetési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`, `models/task.py` (`TimeLog`) | LGPL-3.0 | Időbejegyzés kezdő és záró időponttal, feladathoz és erőforráshoz kötve; átfedés-ellenőrzés | **Szerkezeti minta** |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`, `models/time_spent.py` | AGPL-3.0 | Napi összesített ráfordítás feladatonként és személyenként | Csak referencia. Egyszerűbb, napi szintű modell |
| **Kimai** | `kimai/kimai` @ `4b6267d3` | AGPL-3.0 | Teljes időkövető: stopper, tevékenységkategóriák, jóváhagyás, exportok | Funkcionális referencia (PHP, AGPL) |

## 5. Javasolt modell (G2-re előkészítve)

- **`TimeEntry`**: UUIDv7, erőforrás, feladat (opcionális: nem feladathoz kötött idő is rögzíthető, pl.
  megbeszélés), kategória, kezdés és befejezés (vagy csak időtartam és nap), megjegyzés, forrás (`timer`,
  `manual`), állapot.
- **Munkamenet (stopper):** egyszerre egy futó stopper szereplőnként. Programösszeomlás vagy leállás után a
  futó stopper megmarad, és a következő induláskor a felhasználó lezárja vagy javítja (never crash, nincs
  adatvesztés).
- **`TimeCategory`** (konfigurálható): pl. alkotó munka, javítás (retake), megbeszélés, utazás, adminisztráció.
- **Ellenőrzés:** átfedő bejegyzés ugyanannál az erőforrásnál figyelmeztetést ad; napi 24 órát meghaladó
  összeg elutasítva (`TIME_ENTRY_INVALID`).
- **`Timesheet`**: erőforrás + időszak (hét), a Workflow Engine jóváhagyási folyamatával. Jóváhagyás után a
  bejegyzések csak auditált javítással módosíthatók.
- **Összesítések és riportok:** feladatonként, erőforrásonként, kategóriánként, produkciónként; becslés és
  tény eltérése. Export CSV-be és PDF-be. A Budget Tracking (24.) később ebből számol munkaköltséget.
- **Adatvédelem (SEC-06):** a személyenkénti időadat személyes adat. Hozzáférés szerep szerint; M1-ben a
  helyi felhasználó látja (#42).
- **Parancsok:** `time.start`, `time.stop`, `time.add`, `timesheet.submit`, `time.report`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Időbejegyzés, stopper, kategóriák | Own Implementation Required (Stalker `TimeLog` mint minta) |
| Időlap-jóváhagyás | Existing Plan (Workflow Engine) |
| Riportok, export | Own Implementation Required |
| Munkaköltség | 24. lépcső (Budget Tracking) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. **Jóváhagyva** (István, 2026-11-07).
