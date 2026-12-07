# BacklotHub 9. lépcső – Workfiles: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.7, 11. · **Előfeltétel:** 8. lépcső, File
Services · **Állapot:** G1-jelentés; a #46-tól függ · implementáció nincs

## 1. Mit kell tudnia (4.7)

- munkafájl-struktúrák;
- fájlnevezési szabályok;
- munkafájl-verziók;
- felhasználói munkaterületek;
- produkciós kapcsolatok;
- alkalmazásspecifikus munkafájl-profilok;
- automatikus munkafájl-regisztráció.

A munkafájl a feladat közbeni, még nem publikált fájl (pl. egy `.blend`, `.nk` vagy CFA4 `.fcproj`). A
publikálás (10. lépcső) ebből készít lezárt verziót.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Workfile-terv vagy -kód | **Nincs** |
| **Application Launcher** (a terv 11. pontja szerint az alkalmazások indítása ennek a feladata) | **Nincs terve és nincs implementációja** (keresés: application launcher, alkalmazásindító; nincs találat). Lásd #46 |
| CFA4 vágóprogram projektfájlja (`.fcproj`, `docs/project-files.md`) | Az első „saját DCC”: a CFA4 szerkesztő parancsrendszerén keresztül közvetlenül tud munkafájlt regisztrálni, adapter nélkül |
| `.fcproj` sémamentés („schema v1 backup” minta) | A munkafájl-verzió mentési mintája |
| File Services tervvázlat (`mutable` fájl, gyökérfüggetlen út, `work` gyökér) | A munkafájl fizikai kezelése (#45) |

## 3. CFA3/FA3

Munkafájl-terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **AYON core** | `ynput/ayon-core` @ `bf62ec28`: `pipeline/workfile/path_resolving.py`, `lock_workfile.py`, `workfile_template_builder.py`; `hooks/pre_copy_template_workfile.py` | Apache-2.0 | Úttemplate-ből munkafájl-út, következő verziószám kiszámítása, munkafájl-zár, kezdő munkafájl sablonból | **Elsődleges minta, adaptálható.** A zárolás M2-ben kell (több felhasználó) |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`: `models/template.py` (`FilenameTemplate`), `structure.py`, `version.py` | LGPL-3.0 | Út- és fájlnévsablon entitástípusonként, Jinja2-vel | A szerkezet jó minta. **A Jinja2-t nem javaslom** sablonnyelvnek, mert tetszőleges kifejezést futtat (biztonsági és never-crash kockázat) |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/working_file.py` | AGPL-3.0 | Munkafájl: feladat, revízió, méret, út, szoftver | Csak referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`PathTemplate`**: zárt helyőrzős szintaxis, pl.
  `{production.code}/{sequence.code}/{shot.code}/{task.type}/{shot.code}_{task.type}_v{version:03}.{ext}`.
  Csak ismert mezők és formázók, kód nem fut. Ellenőrzés: minden helyőrző feloldható, az eredmény a `work`
  gyökéren belül marad, és nem ütközik.
- **`WorkfileProfile`** alkalmazásonként: kiterjesztés, kezdő sablonfájl, mappaszerkezet. Alapkészlet: CFA4
  szerkesztő, Blender, Krita, Natron. Saját profil felvehető.
- **`Workfile`**: UUIDv7, feladat (5. lépcső), profil, verziószám, `FileObject` (File Services, `mutable`),
  szerző, megjegyzés. A verziószám feladatonként folytonos.
- **Felhasználói munkaterület:** M1-ben a `work` gyökér a felhasználó saját munkaterülete. M2-ben
  szereplőnként alkönyvtár és zárolás (AYON-minta).
- **Regisztráció:**
  - kézzel a BacklotHubban („új munkafájl”, „új verzió mentése”);
  - a CFA4 szerkesztőből parancson keresztül;
  - igény szerint mappa-átvizsgálással (a sablonnak megfelelő, még nem regisztrált fájlok listája);
  - más DCC-ből automatikusan a 11a. lépcsőtől (DCC Integration Host).
- **Minden művelet auditált**, és CFA4-parancsként érhető el (`workfile.create`, `workfile.saveVersion`,
  `workfile.scan`).

## 6. Döntést igénylő kérdés

**#46 – Munkafájl megnyitása Application Launcher nélkül.** A terv szerint az alkalmazások indítása a CFA4
Application Launcher feladata. Ilyennek nincs terve. A „nem létezőre nem épülhet modul” szabály szerint a
BacklotHub nem indíthat saját maga alkalmazást.

**Javaslat:**
- A 9. lépcső indítás nélkül készül el: létrehozás, verziózás, regisztráció, mappa megnyitása a
  fájlkezelőben (ez a rendszer szabványos `xdg-open` hívása, nem alkalmazásindítás).
- A **CFA4 Application Launcher tervét** a 11a. lépcső (DCC Integration Host) előfeltételeként kell
  elkészíteni, mert a DCC-integráció indítási környezetet (produkció, feladat, munkafájl) ad át az
  alkalmazásnak.
- „Megnyitás az alkalmazásban” a Launcher elkészültével kapcsol be.

## 7. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Úttemplate, profilok, verziózás | Donor Candidate (AYON core, Apache-2.0, adaptálható) |
| Fizikai fájlkezelés | Existing Plan – Approval Required (CFA4-FILE-SERVICES-001) |
| Regisztráció a CFA4 szerkesztőből | Existing CFA4 Implementation (parancsrendszer) + kis bővítés |
| Alkalmazásindítás | **Blocked:** CFA4 Application Launcher nincs (#46) |
| Zárolás, felhasználónkénti munkaterület | M2 |
| Automatikus regisztráció más DCC-ből | 11a. lépcső |

## 8. G1-eredmény

**Feltételes PASS** a #46 döntéséig. A lépcsősorra kihat: a 11a. lépcső előfeltétele lesz a CFA4
Application Launcher terve és megvalósítása.
