# Resource Planning (BacklotHub 15. lépcső, G2-15)

A lépcső előzményei (2. Production Structure, 5. Task, 6. Dashboard, 7. Search) a `main`-ben vannak; külső kapuja nincs. Minden, ami a lépcsőhöz tartozik és nem függ a 12. lépcső (EF-R1) kapujától, itt van. A terhelés, az ütközés és az előrejelzés **olvasáskor számolt**, nincs tárolt másolatuk.

## Felépítés
| Fájl | Mit tud |
|---|---|
| `resources.py`, `teams.py`, `calendars.py` | Erőforrás (személyből), csapat (időszakos tagsággal), munkanaptár, kivételek, munkaidő-időszak, ünnepnap-generálás |
| `calc.py` | Tiszta számítás: egyenlő osztás, napi elosztás, túlterhelési tartományok, előrejelzés (nincs adatbázis, nincs óra: `as_of` paraméter) |
| `load.py` | `backlot.resource.load`, `.conflicts`, `backlot.schedule.forecast` (a `scenario` paraméterrel a változatra is) |
| `schedcalc.py`, `schedule.py` | Munkanap-számtan, függőségsértés, kritikus út, eltolás következményekkel, Gantt-adat, produkciónaptár |
| `scenarios.py` | Ütemterv-változatok: eltérés-tárolás, összehasonlítás, mindent-vagy-semmit elfogadás |
| `tiles.py` | A két kapacitáscsempe (`capacity.overloaded_resources`, `capacity.utilization`) |
| `../ui/planning.py` | A „Tervezés” fül: QPainter-Gantt és erőforrásnézet (csak a látható sorokat rajzolja) |

Migráció: **0010** (a tábla- és függvénylista a fájlban; a fel-le út a dashboard és a search tesztben fut).

## Parancsok
`backlot.resource.create|update|retire|get|list|load|conflicts`, `backlot.resource.calendar.set`, `backlot.calendar.create|get|list`, `backlot.calendar.exception.add|remove|list`, `backlot.calendar.holidays.generate`, `backlot.calendar.production.set`, `backlot.team.create|list`, `backlot.team.member.add|remove`, `backlot.schedule.gantt|critical_path|dependencies.check|shift|forecast`, `backlot.schedule.scenario.create|set_task|set_assignment|compare|accept|discard|list`.

Hibakódok: a G2-15 6. szakaszának listája, valamint `CALENDAR_NOT_FOUND`, `TEAM_NOT_FOUND`, `TEAM_MEMBER_NOT_FOUND`, `CALENDAR_NO_WORK_DAY`, `SCHEDULE_SCENARIO_NOT_FOUND`.

## A kapacitásszabály (nap, erőforrás; egy helyen: `backlot.resource_day_capacity`)
1. Alap: az erőforrás aznapi időszakának naptára (nincs időszak: `default`) hétköznapi perce × `percent` / 100.
2. `extra_work` (naptáré vagy az erőforrásé) az alapot a `minutes_override`-ra cseréli (nem skálázódik).
3. Különben a naptár `holiday` / `other_off` kivétele korlátoz (`minutes_override`, vagy 0 = egész nap).
4. Végül az erőforrás saját `leave` / `other_off` kivétele korlátoz, ezért az `extra_work` napot is nullázhatja. Két kivételnél a kisebb kapacitás nyer.

## A terhelés szabályai
- A hátralévő munka (`backlot.task_remaining_minutes`) egyenlően oszlik a feladat `assignee` szerepű személyei közt (a maradékot az id szerint első személyek kapják); `contributor` és `reviewer` nem terhel.
- A munka a `max(start_date, as_of)`..`due_date` ablak munkanapjaira oszlik a napi kapacitás arányában, az utolsó nap viszi a kerekítési maradékot (a napi értékek összege a feladat hátralévő munkája). Lejárt hátralék az `as_of` napra kerül; határidő nélküli munka a „nem ütemezett” összegbe; munkanap nélküli ablak az „elosztatlan” összegbe.
- Erőforrás nélküli személy munkája külön összeg (`unresourced_minutes`). A nem tag produkciók feladatai csak az összegben és az `other_productions_minutes`-ben látszanak, a részletben nem (a túlterhelés így is valódi).
- Az előrejelzés erőforrásonként sorban dolgozik: határidő, prioritás (sürgős előre), azonosító szerint; a határidő nélküli feladat nincs előrejelezve.

## Eltérések és értelmezések a G2-15-től (a gazda és István döntsön)
1. **`lag_days` nem változik.** A G2-15 5.2 szerint a késleltetés munkanap és nem lehet negatív (CHECK). A már beolvasztott 5. lépcső megengedi a negatív értéket (`-3650..3650`), a tesztje és a 4. lépcső munkafolyamat-szabálya (`workflow/subjects.py`, naptári nappal) erre épül. Ezért az oszlop és a szabály érintetlen; a **számítások** a késleltetést munkanapnak olvassák, a negatívat 0-nak (jelezve). Ha a CHECK kell, az a 4–5. lépcső szabályát változtatja: külön döntés.
2. **`task_remaining_minutes`: a `cancelled` kategória is 0** (a G2 csak a `closed`-ot és a visszavontat említi). A 16. lépcső újradefiniálja a nézetet.
3. **A produkció munkanaptára külön táblában van** (`production_work_calendar`), nem a `production` új oszlopa: a beolvasztott tábla és a régi revíziókon futó tesztek érintetlenek. Beállító parancs: `backlot.calendar.production.set`.
4. **A szabadság felirata** (SEC-06) csak az erőforrás saját személyének látszik; az audit nem tartalmazza. A G2 a „tulajdonost” is említi; produkcióhoz nem kötött adatnál nincs tulajdonos-szerep, ezért a szigorúbb olvasat él (R0.1).
5. **Az eltolás saját írással dolgozik, nem hívja a `backlot.task.update`-et:** a task-parancs saját tranzakciót nyit, az eltolásnak egy tranzakció kell. Ugyanazokat az őrfeltételeket tartja (írási szerep, `start <= due`, verziószám-növelés, lezárt feladat nem módosul), feladatonként egy `task.updated` auditeseménnyel, `via = schedule.shift`. Az elfogadás ugyanígy (`via = scenario`).
6. **Az eltolás `dry_run` alapértéke igaz:** írni csak `dry_run: false`-szal lehet.
7. **A csapat a keresés típusa, az erőforrás a személyé** (a `person` típus nevet keres). A csapat M1-ben minden tagnak látszik (név és kód, nincs személyes adat); a produkcióhoz kötött csapat `production_id`-s kereséssel szűkül.
8. **Új függőség: `holidays` 0.111** (MIT; függése a már használt `python-dateutil`). A zárfájlban egy hash (a tiszta Python kerék). A csomag hiánya `CALENDAR_HOLIDAYS_UNAVAILABLE`, ismeretlen ország `CALENDAR_COUNTRY_UNKNOWN`; az ünnepnap kézzel is felvehető.
9. A `calendar_exception` korlátai a G2-n felül: `holiday` csak naptárra, `leave` csak erőforrásra, `extra_work` csak `minutes_override`-dal.

## Nincs benne (a terv szerint, a kapu miatt)
- **Az esemény és a jelzőtábla** (`backlot.capacity.overload_detected`, `capacity_signal`, az óránkénti időzítő) a 12. lépcsőé (EF-R1 kapu a `main`-ben nincs, a hívó nélküli kampót a terv 4.2 tiltja). Az `overloaded_in()` az a számítás, amelyet az időzítő majd hív.
- **Automatikus kiegyenlítés** (G2-15 8.): a terv szerint nem része a lépcsőnek.
- **Mérés a CFA4-MIN gépen** (10 000 feladat, 100 erőforrás): a gép és a mérőkészlet a REV-05/CFA4-MIN kapuhoz tartozik, nyitott (R1.15, a tervfájlba kerül).

## Tesztek
`python/tests/test_backlothub_planning*.py`: kapacitás eset-táblázat; terhelés (kézzel számolt napi értékek, egyenlő osztás, lejárt hátralék, több produkció, tulajdonságteszt a napi összegre); ütközések; előrejelzés (sorrend, szabadság, késés); függőségsértés és késleltetés munkanapban hétvégén és ünnepen át; kritikus út (lánc, párhuzamos ág, kör nem akaszt); eltolás (előnézet = éles, lezárt feladat megállít); ünnepnap-generálás; változatok (eltérés-alapú számítás, elfogadás, `SCHEDULE_SCENARIO_STALE` részleges írás nélkül); csempék (a szám = a lefúrt lista); felület (képernyőkép, virtualizálás: 5000 sorból csak a láthatók rajzolódnak).
