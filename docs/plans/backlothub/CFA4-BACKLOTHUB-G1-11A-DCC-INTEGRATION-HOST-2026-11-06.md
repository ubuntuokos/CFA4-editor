# BacklotHub 11a. lépcső – DCC Integration Host: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 F5 · **Döntés:** #20 (külön lépcső a Loader után) ·
**Előfeltétel:** 11. lépcső; CFA4 Application Launcher (#46) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (terv F5)

- integrációs host;
- adapterkeretrendszer;
- DCC-adapterek;
- Publisher/Loader kapcsolatok;
- OpenAssetIO-alapú interoperabilitás vizsgálata.

Cél: a DCC-alkalmazásokból (Blender, Krita, Natron, később kereskedelmi programok) közvetlenül lehessen
munkafájlt menteni és regisztrálni, publikálni és betölteni, és az alkalmazás tudja, melyik produkció melyik
feladatán dolgozik.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| DCC-integrációs terv vagy kód | **Nincs** |
| **Application Launcher** | **Nincs terve** (#46). A DCC-integráció indítási környezetet ad át (produkció, feladat, munkafájl, gyökerek), ezért a Launcher ennek a lépcsőnek az előfeltétele |
| Vezérlőcsatorna (`docs/control-protocol.md`, JSON-sorok) és `cfa4-cli serve` | **Minta** a DCC ↔ BacklotHub kapcsolat protokolljához: ugyanaz a parancsazonosító-alapú hívás, mint a CLI-nél és az MCP-nél |
| Event Fabric terv | A DCC Hostnak nem kell az Event Fabric: kérés–válasz kapcsolat elég. Értesítés a DCC-be (pl. „új verzió jött”) a 12. lépcsőtől |

## 3. CFA3/FA3

DCC-integrációs terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **AYON applications** | `ynput/ayon-applications` @ `b9c88832` (`client/ayon_applications/`: `manager.py`, `hooks.py`, `process.py`, `defs.py`) | Apache-2.0 | Alkalmazásdefiníciók változatonként, indítás előtti és utáni hookok, környezeti változók összeállítása | **Elsődleges minta az Application Launcher tervéhez (#46)** |
| **AYON Blender** | `ynput/ayon-blender` @ `67c0aec6` | Apache-2.0 | Teljes Blender-integráció: munkafájl, publikálás, betöltés, menü a Blenderben | **Adaptálható minta** az első adapterhez |
| **AYON core** | `ynput/ayon-core` @ `bf62ec28` | Apache-2.0 | Host-interfész (`pipeline/`), Pyblish-alapú publikálás a DCC-ben | Adapterkeretrendszer mintája |
| **Pyblish** | `pyblish/pyblish-base` @ `f6c1db6` | LGPL-3.0 | Publikálási bővítményrendszer a DCC-n belül | **Jelölt függőség a DCC-oldalon** (G3); a BacklotHub-oldalon saját futtató (G1-10) |
| **OpenAssetIO** | `OpenAssetIO/OpenAssetIO` @ `3f846274` | Apache-2.0 | Szabványos API a DCC („host”) és az assetkezelő („manager”) között; a BacklotHub manager-bővítményként csatlakozhatna | **Vizsgálandó, nem M1-cél.** C++ mag Python-kötéssel; az Ubuntu-csomag elérhetősége a G3-on ellenőrzendő. A példalista (`examples/README.md`) szerint főleg kereskedelmi programokban (Nuke, Katana) és pipeline-eszközökben (AYON, ftrack) használják; Blenderhez csak demószkript van, Krita és Natron nem szerepel. Akkor éri meg, ha kereskedelmi DCC-támogatás kell |

## 5. Javasolt felépítés (G2-re előkészítve)

- **Integrációs host:** a BacklotHub egy helyi, csak a felhasználó által elérhető Unix-socketen (jogosultság
  `0600`) parancsokat fogad: `workfile.*`, `publish.*`, `load.*`, `context.get`. Hálózaton nem érhető el
  (SEC-02). A protokoll a CFA4 vezérlőcsatorna JSON-sor formátuma, verziószámmal.
- **Adapterkeretrendszer** (Python, a DCC saját Python-értelmezőjében fut):
  - közös kliens a sockethez;
  - közös felület: aktuális feladat, munkafájl mentése új verzióként, publikálás, betöltés, „container”
    frissítése;
  - DCC-specifikus rész: menü, mentés, importálás, jelenet-bejárás.
- **Első adapterek:** Blender (az AYON Blender mintájára), majd Krita és Natron. Kereskedelmi DCC az
  OpenAssetIO vizsgálata után.
- **Indítási környezet:** a Launcher (#46) adja át a produkciót, a feladatot és a munkafájlt környezeti
  változóban vagy indítási argumentumban. Kézzel indított DCC-ben az adapter kérdezi meg a felhasználót.
- **Never crash a DCC-ben:** az adapter hibája nem állíthatja le a DCC-t; ha a BacklotHub nem fut, az adapter
  jelzi, és a DCC tovább működik.
- **Licenc:** a Blender-bővítménynek GPL-kompatibilisnek kell lennie; a CFA4 GPL-3.0-or-later ennek megfelel.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Alkalmazásindítás, indítási környezet | **Blocked:** CFA4 Application Launcher terve kell (#46); minta: AYON applications |
| Integrációs host (socket, protokoll) | Existing CFA4 Implementation (vezérlőcsatorna mint minta), saját megvalósítás |
| Adapterkeretrendszer, Blender-adapter | Donor Candidate (AYON core és AYON Blender, Apache-2.0) |
| DCC-oldali publikálás | Donor Candidate (Pyblish, LGPL-3.0, G3) |
| OpenAssetIO | Későbbi vizsgálat (kereskedelmi DCC-khez) |

## 7. G1-eredmény

**Feltételes PASS.** A forrásoldal rendben van. Előfeltétel: a CFA4 Application Launcher terve (#46),
amelyhez az AYON applications jó minta. Új döntési kérdés nincs.
