# BacklotHub 15. lépcső – Resource Planning: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.9, F6 · **Előfeltétel:** 5. lépcső · **Állapot:**
G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.9)

- személyi kapacitások;
- csapatok;
- feladatok terhelése;
- rendelkezésre állás;
- ütemezés;
- kapacitásütközések;
- túlterhelés-jelzések;
- erőforrás-előrejelzés.

**Sorrendi megjegyzés:** a Crew Management (18.) később jön. Addig az erőforrás a G1-05 szerinti, név
szerint felvett stábtag (a `TaskAssignment` szereplője). A Crew ezt később összekapcsolja a teljes
stábadatokkal; az adatmodell ezért már most a végleges `Resource` azonosítót használja. Az eszközök
(Equipment, 21.) ugyanebbe a modellbe kerülnek később, más erőforrástípusként.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Erőforrás-tervezési terv vagy kód | **Nincs** |
| Task Management G1 (`Task`: becslés, határidő; `TaskDependency`: befejezés → kezdés, kezdés → kezdés, csúszás) | Az ütemezés bemenete |
| Production Dashboard G1 | A kapacitáscsempe ennél a lépcsőnél kapcsol be |

## 3. CFA3/FA3

Erőforrás-tervezési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`: `models/studio.py` (munkaidő, szabadnap), `models/schedulers.py` (`TaskJugglerScheduler`) | LGPL-3.0 | Stúdió-munkaidő, erőforrás-szabadság; ütemezés a TaskJuggler külső programmal (`tj3`) | **Szerkezeti minta** a munkaidőhöz és a rendelkezésre álláshoz |
| **TaskJuggler** | `taskjuggler/TaskJuggler` @ `3b36c799` | GPL-2.0 | Erőforrás-kiegyenlítés, függőség- és kapacitásalapú ütemezés | Csak referencia: Ruby-program, külső folyamatként futna, és a GPL-2.0 miatt kódátvétel nincs |
| **OR-Tools** (CP-SAT) | `google/or-tools` @ `100f66e6` | Apache-2.0 | Korlátozás-alapú ütemező (erőforrás-kiegyenlítés, határidők, függőségek) | **Jelölt függőség** az automatikus ütemezéshez, ha kell (G3: méret, Ubuntu-csomag nincs, PyPI-kerék) |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/day_off.py`, `department.py`, `schedule_item.py`, `production_schedule_version.py` | AGPL-3.0 | Szabadnap, részleg, ütemtervelem, ütemterv-változatok | Csak referencia. Az ütemterv-változatok („mi lenne, ha”) jó minta |

## 5. Javasolt modell (G2-re előkészítve)

- **`Resource`**: UUIDv7, típus (`person`, később `equipment`), név, részleg vagy csapat, napi kapacitás
  órában, szerepkörök (pl. animátor, kompozitor).
- **`Team`**: erőforrások csoportja.
- **`Availability`**: munkanaptár (alap heti munkaidő), szabadság, ünnepnapok (országonként, a
  produkció regisztrációs országa szerint, #15 mintájára), részmunkaidő.
- **Terhelés:** a hozzárendelt feladatok becslése a határidőig hátralévő munkanapokra elosztva. Számítás
  lekérdezéskor (nem tárolt adat, mint a Dashboardnál).
- **Ütközés és túlterhelés:** ha egy erőforrás napi terhelése meghaladja a kapacitását, vagy szabadság alatt
  van feladata. Figyelmeztetés a felületen; értesítés a 12. lépcsőtől.
- **Ütemezés két szinten:**
  1. **M1: kézi ütemezés segítséggel.** Gantt-nézet, függőségek, kritikus út, ütközésjelzés. Determinisztikus
     saját kód.
  2. **Később: automatikus kiegyenlítés** opcionálisan (OR-Tools CP-SAT), csak javaslatként: a felhasználó
     elfogadja vagy elveti, és a változás auditált.
- **Ütemterv-változat** (`ScheduleScenario`): a jelenlegi terv másolata „mi lenne, ha” vizsgálathoz; csak
  kifejezett elfogadással írja felül az élő tervet.
- **Előrejelzés:** a hátralévő becslés és a kapacitás alapján várható befejezés produkciónként és csapatonként.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Erőforrás, csapat, rendelkezésre állás | Own Implementation Required (Stalker, Kitsu mint minta) |
| Terhelés, ütközés, túlterhelés | Own Implementation Required |
| Kézi ütemezés, kritikus út | Own Implementation Required |
| Automatikus kiegyenlítés | Donor Candidate (OR-Tools CP-SAT, Apache-2.0), későbbi |
| Kapcsolat a stábbal és az eszközökkel | 18. és 21. lépcső |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. Az automatikus ütemező függősége (OR-Tools) csak akkor kerül a G3 elé, ha a kézi
ütemezés után igény lesz rá.
