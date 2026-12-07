# BacklotHub 11. lépcső – Loader: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.6 · **Előfeltétel:** 10. lépcső ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.6)

- publikált assetek keresése;
- verzió kiválasztása;
- kompatibilitás ellenőrzése;
- függőségek feloldása;
- betöltési profilok;
- alkalmazásadapterek;
- betöltési előzmények;
- hibakezelés.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Betöltési terv vagy kód | **Nincs** |
| CFA4 szerkesztő `file.import` parancsa (`docs/project-files.md`, `docs/architecture.md`) és a vezérlőcsatorna (`docs/control-protocol.md`) | **Az első alkalmazásadapter adott:** a futó CFA4 szerkesztőbe parancson keresztül tölthető be publikált verzió (pl. `plate`, `comp`, hang). Ehhez nem kell alkalmazásindítás és nem kell DCC Host |
| Médiaazonosság, Link Media | A betöltött fájl később is azonosítható és újrakapcsolható |
| Search (7. lépcső, G1) | A publikált assetek keresése és a mentett keresések |
| File Services `files.resolve` (tervvázlat) | Gyökérfüggetlen útból a helyi út |

## 3. CFA3/FA3

Betöltési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **AYON core** | `ynput/ayon-core` @ `bf62ec28`: `pipeline/load/plugins.py`, `pipeline/load/utils.py`, `tools/loader`, `tools/sceneinventory`; `plugins/publish/integrate_inputlinks.py` | Apache-2.0 | Betöltő bővítmény reprezentációs formátum szerint; **„container”**: a jelenetbe betöltött elem megjegyzi, melyik verzióból jött, így később frissíthető (scene inventory); bemeneti kapcsolatok publikáláskor | **Elsődleges minta, adaptálható** |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805` | AGPL-3.0 | Kimeneti fájlok listázása feladat és entitás szerint | Csak referencia |
| ShotGrid Loader (Toolkit), ftrack Connect | Nyilvános dokumentáció | – | Betöltési műveletek fájltípusonként és alkalmazásonként | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`LoadProfile`**: alkalmazás + elfogadott reprezentációk (formátum, színtér, fps) + betöltési mód
  (importálás, hivatkozás). A kompatibilitás-ellenőrzés ebből jön: nem megfelelő formátumnál a betöltés
  elutasítva `LOAD_INCOMPATIBLE` kóddal, az ok megnevezésével.
- **Függőségek:** a Publisher a verzió bemeneteit is rögzíti (`VersionInput`: mely verziókból készült, AYON
  input links mintája). A Loader ebből oldja fel, mit kell még betölteni (pl. rig → modell), körfüggőség
  nélkül.
- **`LoadRecord`** (a „container”): melyik verzió, melyik reprezentáció, melyik munkafájlba vagy
  CFA4-projektbe, mikor, ki. Ebből jön:
  - a „van újabb jóváhagyott verzió” jelzés;
  - a frissítés egy lépésben;
  - a betöltési előzmény (az auditnézettel együtt).
- **Alkalmazásadapterek:**
  - a **CFA4 szerkesztő** adaptere már ebben a lépcsőben (parancsok a vezérlőcsatornán);
  - más DCC-alkalmazásokhoz (Blender, Krita, Natron stb.) az adapter a 11a. lépcsőben (DCC Integration
    Host) készül, és az Application Launcherre is épül (#46);
  - addig minden alkalmazáshoz elérhető a „helyi út másolása” és a „mappa megnyitása”.
- **Hibakezelés:** hiányzó vagy nem elérhető fájl (`FILES_ROOT_UNAVAILABLE`), sérült kivonat
  (`FILES_HASH_MISMATCH`), nem futó célalkalmazás (`LOAD_TARGET_UNAVAILABLE`). Mind kezelt hiba,
  összeomlás nincs, és a félig betöltött állapot nem marad meg.
- **Parancsok:** `load.candidates`, `load.run`, `load.update`, `load.history`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Profilok, kompatibilitás, „container”, frissítés | Donor Candidate (AYON core, Apache-2.0), saját megvalósítás |
| Függőségfeloldás | Own Implementation Required (Publisher `VersionInput` alapján) |
| CFA4 szerkesztő adapter | Existing CFA4 Implementation (`file.import`, vezérlőcsatorna) |
| Más DCC-adapterek | 11a. lépcső (DCC Host), Application Launcher (#46) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A Publisherhez egy kiegészítés kell: a `VersionInput` rögzítése
publikáláskor (a 10. lépcső G2-jén felveendő).
