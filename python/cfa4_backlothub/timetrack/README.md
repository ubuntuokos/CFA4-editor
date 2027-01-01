# TimeTracker (BacklotHub 16. lépcső, G2-16)

A lépcső a 15. lépcsőre épül (`task_remaining_minutes`, tervezési terhelés); külső kapuja nincs. Minden, ami nem függ a 12. lépcső (EF-R1) kapujától, itt van. Az időbejegyzés **személyé** (nem erőforrásé): a terhelés a feladat hátralévő munkáján át látja.

## Felépítés
| Fájl | Mit tud |
|---|---|
| `core.py` | Tiszta szabályok: perc-kerekítés (félperc fölfelé, ≥ 1), helyi éjfélnél vágás (zoneinfo, óraállításnál is), ISO-hét, napi 1440 perces korlát (`pg_advisory_xact_lock`), hozzáférési szabály |
| `categories.py` | Alapkategóriák (migráció) és produkció-saját kategóriák; átnevezés, kivezetés |
| `entries.py` | Bejegyzés felvétele (idővel vagy perccel), módosítás, törlés (kivezetés), javítás, lista; átfedés = figyelmeztetés (`confirm_overlap`) |
| `timer.py` | Stopper az adatbázisban (személyenként egy): indítás, váltás, leállítás, elvetés; régi (16 óra) stopper csak kifejezett `ended_at`-tal áll le |
| `timesheets.py` | Időlap (produkció, személy, ISO-hét); az átmenetek (beküldés, visszaadás, jóváhagyás) a munkafolyamat-motor parancsai |
| `report.py`, `export.py` | Riport közvetlenül a bejegyzésekből (nincs tárolt összeg), CSV (RFC 4180, képlet-védelem) és PDF (`QPdfWriter`, fejetlen alkalmazással) |
| `../ui/timetrack.py` | Az „Idő” fül: stopper, heti időlap, riport |

Migráció: **0011** (`time_category`, `time_timer`, `timesheet`, `time_entry`, a `timesheet_default` folyamat, az újradefiniált `task_remaining_minutes` nézet). Keresési típus: `time_entry` (G2-07 szűrőnyelv; a szabad szöveg sosem olvassa a megjegyzést).

## Parancsok
`backlot.time.start|stop|timer.get|timer.discard`, `backlot.time.entry.add|update|delete|correct|get|list`, `backlot.time_category.create|update|retire|list`, `backlot.timesheet.get|list|submit|return|approve`, `backlot.time.report`, `backlot.time.export`.

Hibakódok: `TIME_ENTRY_INVALID`, `TIME_ENTRY_TOO_SHORT`, `TIME_ENTRY_OVERLAP`, `TIME_ENTRY_NOT_FOUND`, `TIME_TASK_RETIRED`, `TIME_TIMER_RUNNING`, `TIME_TIMER_STALE`, `TIME_TIMER_NOT_FOUND`, `TIME_TIMESHEET_LOCKED`, `TIME_TIMESHEET_NOT_FOUND`, `TIME_CORRECTION_INVALID`, `TIME_CATEGORY_NOT_FOUND`, `TIME_REPORT_RANGE_TOO_LARGE`, `TIME_EXPORT_FAILED`.

## Szabályok röviden
- **Hozzáférés (SEC-06):** a részlet csak a személyé és a produkció tulajdonosáé/producerééé; mások összesítést látnak, személy szerinti bontást nem. A keresési típus ugyanezt a feltételt a lekérdezésben viseli (`access_sql`).
- **Jóváhagyott időlap** csak előjeles, indokolt javítást fogad; a javítás nem viheti a nettót nulla alá, és a napi korlátot sem lépheti át.
- **Audit:** a bejegyzés eseménye az azonosítót és a számokat tartalmazza, a szabad szöveget (megjegyzés, javítás indoka) redaktálja; a stopper indítása nem naplózott tény, az elvetése igen.

## Eltérések és értelmezések a G2-16-tól (a gazda és István döntsön)
1. **A visszaadás és a jóváhagyás `human_only`** (R5.12, szigorúbb olvasat): csak a GUI saját útvonala hívhatja, a vezérlőcsatorna, az MCP és a CLI elutasítja.
2. **A beküldést csak a saját személy vagy a tulajdonos/producer végezheti** (új, nem kötelező `actor_ok` kampó a munkafolyamat-futtatóban; a többi folyamat nem változik).
3. **`time_category.name`** (nem kötelező oszlop) az átnevezéshez; az alapkategóriáknak címkekulcsuk van.
4. **A `task_remaining_minutes` új oszlopai:** `logged_minutes`, `over_estimate`; a lezárt/lemondott feladat hátralévő munkája 0 (a 15. lépcső eltérése lezárva).
5. **Az a szelet, amely egy éjféli vágásnál 0 percre kerekedne, elmarad** (az összeg a vágás előtti szeletekben marad).
6. **A `time_category.code` egyedi `NULLS NOT DISTINCT`** (alap és produkció-saját együtt).
7. **A megosztott parancs-kényszerítés** (`_coerce`) a szám-szöveget és a tört számot egésszé alakítja; ez a már beolvasztott lépcsők közös viselkedése, nem nyúltam hozzá.

## Nincs benne (a terv szerint, a kapu miatt)
- **Esemény, értesítés, jelzés** (`backlot.timesheet.submitted|approved|returned`, `production_approver` címzett): a 12. lépcsőé (EF-R1 a `main`-ben nincs; hívó nélküli kampó tilos, terv 4.2).
- **Anonimizálás parancsa:** a személy anonimizálása későbbi lépcső; a teszt azt igazolja, hogy a bejegyzések a személy-sorhoz kötöttek, így az összegek az átírás után is megmaradnak.
- **Mérés a CFA4-MIN gépen** (100 000 bejegyzés, riport, heti időlap): a gép és a mérőkészlet a REV-05/CFA4-MIN kapuhoz tartozik, nyitott (R1.15, a tervfájlba kerül).

## Tesztek
`python/tests/test_backlothub_time_entries.py` (szabályok, kerekítés a CHECK-kel egyezően, éjfél/DST, kategóriák, korlátok, átfedés, egyidejű írók, jogosultság, audit), `…_time_timer.py` (stopper, verseny, újraindítás, régi stopper, óra visszaállítás), `…_time_sheets.py` (folyamat, őrfeltételek, zárolás, javítás, hozzáférés, hátralévő munka, terhelés), `…_time_report.py` (összegek minden csoportosításra, részletezés = összeg, becslés/eltérés, részfa, adatvédelem, CSV/PDF, keresés, anonimizálás, rossz bemenetek), `…_time_ui.py` (indítás, leállítás, hozzáadás, beküldés, képernyőkép).
