# Resource Planning, előkészítés (BacklotHub 15. lépcső, RP-1, G2-15)

**Állapot: „előkészítve” (kapun kívül, a tervfájl 4. fejezete szerint), nem „kész”.** A lépcső előzményei (2., 5., 6.) a `main`-ben vannak, külső kapuja nincs; ez a PR csak a sémát, a kapacitásszabályt és az alapadat-parancsokat adja. A terhelés, ütközés, Gantt, kritikus út, előrejelzés, ütemterv-változat, csempék és az esemény a következő PR-ok.

## Mi van benne
- **Migráció 0009:** `work_calendar` (a rendszer-alapnaptár `default`: hétfő–péntek, 8 óra), `resource`, `team`, `team_member`, `resource_calendar_period`, `calendar_exception`, `production_work_calendar`.
- **SQL-szabályok egy helyen:** `backlot.resource_day_capacity(resource, nap)` (napi kapacitás percben), `backlot.production_calendar(produkció)` (saját → `<ország>-default` → `default`), `backlot.task_remaining_minutes` (a hátralévő munka nézete; a 16. lépcső újradefiniálja).
- **Parancsok (16):** `backlot.resource.create|update|retire|get|list`, `backlot.resource.calendar.set`, `backlot.calendar.create|get|list`, `backlot.calendar.exception.add|remove|list`, `backlot.team.create|list`, `backlot.team.member.add|remove`.
- **Hibakódok:** `RESOURCE_NOT_FOUND`, `RESOURCE_PERSON_IN_USE`, `RESOURCE_CALENDAR_INVALID`, `CALENDAR_EXCEPTION_INVALID`, `RESOURCE_RANGE_TOO_LARGE`, valamint új: `CALENDAR_NOT_FOUND`, `TEAM_NOT_FOUND`, `TEAM_MEMBER_NOT_FOUND`.

## A kapacitásszabály (nap, erőforrás)
1. Alap: az erőforrás aznapi időszakának naptára (nincs időszak: `default`) hétköznapi perce × `percent` / 100.
2. `extra_work` (naptáré vagy az erőforrásé) az alapot a `minutes_override`-ra cseréli (nem skálázódik a `percent`-tel).
3. Különben a naptár `holiday` / `other_off` kivétele korlátoz (`minutes_override`, vagy 0 = egész nap).
4. Végül az erőforrás saját `leave` / `other_off` kivétele korlátoz, ezért az `extra_work` napot is nullázhatja. Két kivételnél a kisebb kapacitás nyer.

## Nincs benne (és miért)
- **Nincs esemény és kampó:** a `backlot.capacity.overload_detected` a 12. lépcső (EF-R1 kapu) dolga; a hívó nélküli kampót nem írtam meg. A jelzőtábla (`capacity_signal`) sem, mert csak az eseményhez kell.
- **Nincs `holidays` csomag, nincs `backlot.calendar.holidays.generate`:** az új függőség a G3-on ellenőrzendő (G2-15 11.); az ünnepnap kézzel is felvehető.
- **Nincs ütemterv-változat (`schedule_scenario*`), nincs kritikus út, Gantt, előrejelzés, `backlot.resource.load|conflicts`:** külön PR-ok.
- **Nincs `calendar.update` és `team.update|retire`:** a kivétel törlés + új felvétel; a többi a következő PR-okban, ha kell.

## Eltérések és értelmezések a G2-15-től (a gazda és István döntsön)
- **`lag_days` nem változik.** A G2-15 5.2 szerint a késleltetés munkanap és nem lehet negatív (CHECK a migrációban). A már beolvasztott 5. lépcső viszont megengedi a negatív értéket (`-3650..3650`), és a tesztje is ezt várja (`test_backlothub_task_workflow.py`, „may start a day before”). A CHECK felvétele ezt a viselkedést törné; ezt nem döntöttem el, a CPM/eltolás PR-ban kell rendezni.
- **`task_remaining_minutes`: a `cancelled` kategória is 0.** A G2-15 4.1 csak a `closed`-ot és a visszavontat említi; a „kihagyott” feladat terhelése értelmetlen lenne, ezért a `cancelled` is 0-t ad.
- **A szabadság felirata (SEC-06):** a felirat csak annak az erőforrásnak a személyénél jelenik meg, akinek az `os_user_ref`-je a hívóé; mindenki más `null`-t kap (a nap látszik, a szó nem). A G2 a „tulajdonost” is említi; produkcióhoz nem kötött adatnál nincs tulajdonos-szerep, ezért a szigorúbb olvasat él (R0.1). Az audit a feliratot soha nem tartalmazza.
- **Új hibakódok** a G2 listáján felül: `CALENDAR_NOT_FOUND`, `TEAM_NOT_FOUND`, `TEAM_MEMBER_NOT_FOUND`.
- **`team.member.remove` lezárja a tagságot** (`valid_until`), nem törli a sort: a tagság időszakkal él (G2-15 3.1).
- **A produkció munkanaptára külön táblában van** (`production_work_calendar`, produkciónként egy sor), nem a `production` új oszlopa (G2-15 2.3): a beolvasztott `production` tábla és a régi revíziókon futó tesztek érintetlenek maradnak. Csak a tábla és a feloldó függvény van meg; beállító parancs a CPM/eltolás PR-ban lesz, ahol használjuk.
- A `calendar_exception` korlátai a G2-n felül: `holiday` csak naptárra, `leave` csak erőforrásra, `extra_work` csak `minutes_override`-dal.

## Tesztek
`python/tests/test_backlothub_planning.py` (19): táblák és SQLAlchemy-definíciók egyezése, kapacitás eset-táblázat (ünnep, szabadság, félnap, `extra_work`, részmunkaidő, két kivétel egy napon), időszak-lánc, kivételek ellenőrzése, SEC-06, csapatok, produkciónaptár-lánc, hátralévő munka nézet, hibás bemenet. A migráció fel-le útja a dashboard és a search tesztben (0009 a head).
