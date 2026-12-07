# BacklotHub 23. lépcső – Shooting Schedule: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.14 · **Előfeltétel:** 17–22. lépcső ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.14)

- forgatási napok;
- jelenetek;
- helyszínek;
- szereplők;
- stáb;
- technikai erőforrások;
- forgatási sorrend;
- változások követése.

Ez a lépcső köti össze az előzőeket: a breakdown jeleneteit és elemeit (22.) forgatási napokra osztja, a
szereplők (19.), a helyszínek (20.), a stáb (18.) és az eszközök (21.) elérhetősége szerint, a naptárban (17.).

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Forgatási terv modul | **Nincs** |
| Calendar G1 (`ShootingDay`, átmeneti) | Ez a lépcső veszi át és bővíti, ugyanazzal az azonosítóval |
| Resource Planning G1 (foglalás, ütközés; automatikus kiegyenlítés OR-Tools CP-SAT jelölttel, később) | Az ütközésvizsgálat és az opcionális automatikus sorrendjavaslat alapja |
| Location G1 (forgatási korlátozások), Cast G1 (cast ID, szerződött napok) | A tervezés feltételei |
| Workflow Engine G1 | A terv változatainak jóváhagyása (tervezet → kiadott → módosított) |

## 3. CFA3/FA3

Forgatási terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **OR-Tools** (CP-SAT) | `google/or-tools` @ `100f66e6` | Apache-2.0 | Korlátozás-alapú ütemezés | **Jelölt függőség** az opcionális automatikus sorrendjavaslathoz (már a 15. lépcsőnél jelölt; G3) |
| **Story Architect** | `story-apps/starc` @ `574c0160` | GPL-3.0 | Forgatókönyv-breakdown Qt-felülettel | Referencia (a 22. lépcsőnél) |
| Movie Magic Scheduling, StudioBinder, Gorilla Scheduling | Nyilvános dokumentáció | – | **Stripboard** (jelenetcsíkok színkóddal: belső/külső, nappal/éjszaka), napzáró csík, „day out of days” (szereplőnként munkanapok), napi diszpozíció (call sheet), színes revíziók | **Funkcionális referencia**, ez az iparági gyakorlat |

Nyílt forrású, átvehető forgatásiterv-modult nem találtam.

## 5. Javasolt modell (G2-re előkészítve)

- **`ShootingSchedule`**: produkció, változat (verziószám és revíziószín: fehér, kék, rózsaszín, sárga …
  az iparági sorrend szerint), állapot (Workflow Engine: tervezet → kiadott → módosított).
- **`ShootingDay`** (a 17. lépcsőből): dátum, egység, munkaidő (hívási idő, vége), helyszín(ek).
- **`ScheduleStrip`**: jelenet (vagy jelenetrész) + nap + sorrend a napon belül + becsült időtartam. A
  jelenet adatai (belső/külső, napszak, oldalnyolcad, szereplők, elemek) a breakdownból jönnek, nem másolatként.
- **Stripboard-nézet:** áthúzható csíkok, színkód, napzáró csík napi összesítővel (oldalszám, idő). A sorrend
  bármikor kézzel módosítható.
- **Ütközésvizsgálat** minden módosításkor:
  - szereplő vagy stábtag nem elérhető, vagy túllépné a szerződött napjait;
  - helyszín nem foglalt, vagy sérül a forgatási korlátozása (időablak, zaj, létszám);
  - eszköz foglalt vagy karbantartáson;
  - gyerekszereplő munkaidő-korlátja;
  - napszak nem egyezik a forgatási idővel (éjszakai jelenet nappali napon).
  Az ütközés figyelmeztetés, nem tiltás: a felhasználó dönt, és a felülbírálás auditált.
- **Automatikus sorrendjavaslat** (opcionális, később): CP-SAT a fenti feltételekkel, célfüggvény a helyszín-
  és szereplőnapok minimalizálása. Mindig javaslat, külön ütemterv-változatként (a 15. lépcső
  `ScheduleScenario` mintájára).
- **Day out of days:** szereplőnként és stábtagonként a munkanapok mátrixa (kezdő, munka, tartás, záró nap).
- **Napi diszpozíció (call sheet):** a napi terv PDF-ben; a személyes elérhetőségek csak kifejezett választással
  kerülnek bele (SEC-06).
- **Változások követése:** minden kiadott változat megőrződik; két változat összevetése (áthelyezett, új,
  törölt jelenet); a változás auditált, és a 12. lépcsőtől értesítést küld az érintetteknek.
- **Parancsok:** `schedule.strip.move`, `schedule.check`, `schedule.publish`, `schedule.callsheet`,
  `schedule.dood`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Stripboard, napok, sorrend, változatok | Own Implementation Required (iparági minta) |
| Ütközésvizsgálat | Own Implementation Required, a 15., 18–21. lépcső adataira |
| Automatikus sorrendjavaslat | Donor Candidate (OR-Tools CP-SAT), később |
| Call sheet, day out of days | Own Implementation Required |
| Változatjóváhagyás | Existing Plan (Workflow Engine) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
