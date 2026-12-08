# BacklotHub 10. lépcső – Publisher: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.5 · **Előfeltétel:** 8., 9. lépcső; a
review-proxy profilja a V1 szerint · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.5)

- publikálható elemek azonosítása;
- publikálási profilok;
- fájlok és metaadatok ellenőrzése;
- verzióazonosítás;
- publikálási csomag létrehozása;
- tranzakciós publikálás;
- publikálási napló;
- hibás publikálás visszautasítása;
- korábbi verziók megőrzése.

A terv szerint a Publisher és a Loader külön modul marad (4.6).

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Publikálási terv vagy kód | **Nincs** |
| Event Fabric terv (`publish.committed` mint auditművelet a CFA4-AUDIT-001 vázlatban) | A „publikálás megtörtént” esemény a 12. lépcsőtől az Event Fabricen is megjelenik. Addig csak auditesemény |
| Media Services (ADR 0007) MS-1: `probe`, `thumbnail`, `proxy.create`, jobállapot | A publikált fájl ellenőrzése (probe), bélyegképe és review-proxyja |
| File Services tervvázlat: `staging` → atomikus véglegesítés → `seal` | A tranzakciós publikálás fájloldali alapja |
| CFA4 export (`crates/export`, exportpresetek) | A CFA4 szerkesztőből publikálás forrása: az export kimenete kerül publikálásra |

## 3. CFA3/FA3

Publikálási terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Pyblish** (`pyblish/pyblish-base`) | `f6c1db6` (2026-06-17), `pyblish/plugin.py` | LGPL-3.0 | Négy fázis: **Collect → Validate → Extract → Integrate** (`CollectorOrder` … `IntegratorOrder`); bővítmények fázisonként; hibás ellenőrzés megállítja a folyamatot | **Szerkezeti minta.** Iparági szabvány (AYON, OpenPype erre épül). A BacklotHub-oldali futtatóhoz saját, kisebb megvalósítást javaslok; a DCC-oldalon (11a.) a Pyblish függőségként is szóba jöhet, ezt a 11a. G1-je vizsgálja |
| **AYON core** | `ynput/ayon-core` @ `bf62ec28`, `plugins/publish/`: `integrate.py`, `integrate_hero_version.py`, `integrate_review.py`, `integrate_thumbnail.py`, `collect_scene_version.py` | Apache-2.0 | Integrálás: verziószám, reprezentációk, „hero” verzió (stabil út a legutóbb jóváhagyotthoz), review- és bélyegkép-csatolás | **Adaptálható minta** |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`, `models/output_file.py` | AGPL-3.0 | Kimeneti fájl reprezentációval és revízióval | Csak referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`PublishProfile`**: mely termék (`model`, `plate`, `comp`, …) mely forrásból, mely ellenőrzésekkel és
  milyen reprezentációkkal publikálható. Például `comp`: EXR-képsor `original`, review-proxy (a V1 által
  választott formátum), bélyegkép.
- **Ellenőrzések** zárt, deklaratív listából (nem tetszőleges kód): fájl létezik és olvasható; formátum,
  felbontás, fps és képkocka-tartomány egyezik a snitt adataival (`probe`); névkonvenció; nincs hiányzó kocka
  a képsorban; kötelező metaadat kitöltve. Bővítmény később, a DCC Hostban.
- **Folyamat:**
  1. **Collect:** a munkafájl vagy export kimenetének összegyűjtése.
  2. **Validate:** az ellenőrzések. Bármelyik hiba esetén elutasítás `PUBLISH_VALIDATION_FAILED` kóddal, az
     okok listájával; a lemezen és az adatbázisban semmi nem változik.
  3. **Extract:** fájlok a File Services `publish` gyökerének `staging` részébe, kivonattal.
  4. **Integrate:** egy adatbázis-tranzakcióban jön létre a `Version`, a `Representation`-ök, a File
     Services katalógusrekordjai és az auditesemény (`publish.committed`); ezután a fájlok lezárása
     (`seal`). Ha bármelyik lépés elbukik, a tranzakció visszagördül, és a `staging` takarítódik.
- **Review-proxy és bélyegkép:** a Media Services `proxy.create` és `thumbnail` jobja a véglegesítés után
  indul. A verzió addig is publikált; a proxy állapota a reprezentáción látszik (`pending`, `ready`,
  `failed`). A proxy hibája nem vonja vissza a publikálást.
- **Korábbi verziók megőrzése:** a verzió megváltoztathatatlan, a File Services a lezárt fájlt nem engedi
  törölni, amíg hivatkozás van rá.
- **„Hero” verzió** (AYON-minta): opcionális stabil út a legutóbb jóváhagyott verzióra, profilonként
  bekapcsolható.
- **Publikálási napló:** az auditnapló objektumszűrt nézete, plusz a validációs jelentés a verzió mellett.
  Nincs külön naplótábla.
- **Parancsok:** `publish.validate` (szárazfuttatás), `publish.run`, `publish.status`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Négyfázisú publikálás, profilok, ellenőrzések | Donor Candidate (Pyblish LGPL, AYON core Apache-2.0 mint minta), saját megvalósítás |
| Tranzakciós véglegesítés | Existing Plan – Approval Required (File Services, CFA4-AUDIT-001) |
| Probe, proxy, bélyegkép | Existing CFA4 Plan (ADR 0007, MS-1) |
| Proxyformátum | V1 mérés (8. lépcső) |
| Publikálás eseményként | 12. lépcső (Event Fabric) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A megvalósítás a File Services FS-1, a Media Services MS-1 és a V1
eredményére vár.
