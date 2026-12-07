# BacklotHub 17. lépcső – Production Calendar: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.13 · **Előfeltétel:** 5. lépcső ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.13)

- produkciós naptár;
- feladatok és határidők;
- mérföldkövek;
- forgatási napok;
- csapatesemények;
- erőforrás-foglalások.

**A naptár nézet, nem új igazságforrás.** A határidő a feladatban (5.), a mérföldkő a produkcióban (2.), a
foglalás az erőforrásnál (15.) él. A naptár ezeket egy időtengelyen mutatja. Saját adata csak a naptári
esemény (megbeszélés, csapatesemény) és a forgatási nap, amíg a Shooting Schedule (23.) el nem készül.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Naptárterv vagy -kód | **Nincs** |
| Task Management G1 (`RecurrenceRule`, RFC 5545 RRULE, python-dateutil jelölt) | Az ismétlődő naptári esemény ugyanezzel a szabályformátummal |
| Resource Planning G1 (`Availability`: munkaidő, szabadság, ünnepnap) | A naptár mutatja a rendelkezésre állást és az ütközéseket |
| `cfa4_time::Tick` | Nem ide tartozik: a naptár falióra-időt (UTC + időzóna) használ, nem médiaidőt |

## 3. CFA3/FA3

Naptárterv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **icalendar** | `collective/icalendar` @ `e5d13f2b` | BSD-2-Clause | iCalendar (RFC 5545) olvasás és írás | **Jelölt függőség** az `.ics` exporthoz és importhoz (G3; Ubuntu-csomag: `python3-icalendar`, a 26.04-es elérhetőség ellenőrizendő) |
| **holidays** | `vacanza/holidays` @ `4a0b06a2` | MIT | Ünnepnapok országonként (Magyarország is) | **Jelölt függőség** a munkanaptárhoz (15. és 17. lépcső), mert a pénznemhez hasonlóan a regisztrációs ország szerinti alapérték kell (#15 mintájára) |
| **python-dateutil** | `dateutil/dateutil` @ `a78cbd81` | Apache-2.0 / BSD | RRULE kiértékelés | Már jelölt (G1-05) |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/day_off.py`, `milestone.py`, `schedule_item.py` | AGPL-3.0 | Mérföldkő, ütemtervelem, szabadnap | Csak referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **Rétegek:** a naptár rétegekből áll, mind ki- és bekapcsolható:
  - határidők (feladat);
  - mérföldkövek (produkció);
  - erőforrás-foglalások és szabadságok (15.);
  - naptári események (saját adat);
  - forgatási napok (saját adat, a 23. lépcsőtől a Shooting Schedule adja).
- **`CalendarEvent`**: UUIDv7, produkció, cím, kezdés és vége (UTC, megjelenítéskor helyi időzóna),
  egész napos-e, ismétlődés (RRULE), résztvevők (erőforrások), kapcsolt objektum (jelenet, helyszín,
  feladat).
- **`ShootingDay`** (átmeneti): dátum, egység (pl. 1. egység, 2. egység), megjegyzés. A Shooting Schedule
  (23.) ezt átveszi és kibővíti, ugyanazzal az azonosítóval.
- **Nézetek:** nap, hét, hónap, idővonal erőforrásonként. Áthúzással módosítható határidő vagy esemény;
  minden módosítás az eredeti objektumon történik, auditált.
- **Ütközések:** egy erőforrás két eseményen, foglalás szabadság alatt, forgatási nap ünnepnapon. Jelzés a
  felületen; értesítés a 12. lépcsőtől.
- **Export és import:** `.ics` fájl (icalendar). Élő szinkron külső naptárral (CalDAV, Google) **nem M1-cél**,
  mert kifelé küldene adatot (SEC-02); később csak kifejezett beállítással.
- **Parancsok:** `calendar.range`, `calendar.event.*`, `calendar.export`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Naptárnézet, rétegek, ütközések | Own Implementation Required |
| Ismétlődés | Donor Candidate (python-dateutil, már jelölt) |
| Ünnepnapok | Donor Candidate (holidays, MIT) |
| `.ics` export és import | Donor Candidate (icalendar, BSD-2-Clause) |
| Forgatási nap | átmenetileg itt, véglegesen a 23. lépcsőben |
| Külső naptárszinkron | nem M1-cél |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
