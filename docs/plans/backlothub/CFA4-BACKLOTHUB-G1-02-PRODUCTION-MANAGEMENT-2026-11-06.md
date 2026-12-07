# BacklotHub 2. lépcső – Production Management: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.1, 9. (adatmodell), 10. (jogosultság) ·
**Állapot:** G1-jelentés; a #41 és a #42 döntésétől függ · implementáció nincs

## 1. Mit kell tudnia

A terv 4.1 pontja szerint:

- produkció létrehozása és konfigurálása;
- produkciós típusok;
- státuszok és mérföldkövek;
- produkciós alapadatok;
- résztvevő szervezetek;
- produkciós jogosultságok;
- több produkció párhuzamos kezelése.

Ehhez jönnek az elfogadott döntések:

| Döntés | Hatása a produkcióra |
|---|---|
| PostgreSQL minden módban (ADR 0006) | Az adatmodell PostgreSQL-ben él |
| Stabil, kliensoldalon generált UUIDv7 (DATA-02) | Minden azonosító UUIDv7 |
| Évi 52 produkció, legfeljebb 52 aktív, beépített korlát nélkül (#9) | Több produkció párhuzamos kezelése |
| A pénznem a regisztrációs országé, referencia EUR/USD (#15) | A pénznem produkciós alapadat |
| Minden változás az auditba megy (1. lépcső, CFA4-AUDIT-001) | Az auditesemény ugyanabban a tranzakcióban íródik |
| Python vagy Rust komponensenként (#21) | Üzleti logika: Python |

## 2. CFA4-tervek és -implementációk (3.1, 3.2)

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| `docs/` (keresés: production management, produkció, organization, permission, identity) | Produkciókezelési terv nincs. Identity/Permissions terv sincs (a VISION.md és az architecture.md nem említi) |
| `crates/project` (`cfa4-project`) | A **vágóprogram projektje** (idővonal, médiaelemek, `.fcproj`). Nem produkció. Kapcsolódási pont: a BacklotHub produkciója később hivatkozhat vágóprojektekre (UUID), de a két modell külön marad (vö. #4) |
| Event Fabric terv | Jogosultságot ACL-ként a Fabric saját erőforrásaira említ, általános Identityt nem ad |

**Megállapítás:** a CFA4-ben nincs produkciókezelés, és nincs Identity/Permissions szolgáltatás.

## 3. CFA3/FA3-tervek (3.3)

| Forrás | Commit | Tartalom | Értékelés |
|---|---|---|---|
| FA3 `FA3-CREATIVE-PROJECT-WORKFLOW-FLOVA-PATTERNS-2026-09-26.md` | `a9c724da` | „CreativeProjectGraph”: projekthez kötött specifikáció, történet / snitt / storyboard / média kapcsolati gráf, függőségtudatos revízió | A **3. lépcsőhöz (Structure)** releváns. A produkciókezeléshez nem ad modellt. A hatásköri lista (HRB, AUTH-HUMAN, Evidence) CFA3-elem, nem vehető át |
| FA3 `production-import-migration-plan-2026-09-29.md` | `a9c724da` | Külső alkalmazásokból importált produkciók (`ProductionSourceManifest`) | Későbbi import funkcióhoz minta. Most nem releváns |
| CFA3 repó | `a021ef36` | Produkciókezelési terv nincs (csak AI-videós eszközök) | Nem releváns |

**Megállapítás:** a produkcióra mint objektumra nincs átvehető CFA3/FA3-terv.

## 4. Külső donorok (3.4)

| Donor | Pontos forrás | Licenc | Mit ad | Átvételi mód |
|---|---|---|---|---|
| **Stalker** | `github.com/eoyilmaz/stalker` @ `7de585b8` (v1.1.2.1, 2025-06-09) | LGPL-3.0 (GPL-3.0-or-later mellett felhasználható) | Python + SQLAlchemy 2 + Alembic, PostgreSQL-támogatással. 2167 teszt. Modellek: `Project`, `Client` / `ProjectClient` (résztvevő szervezetek), `ProjectUser` (tagság és szerep), `Status` / `StatusList` (entitástípusonként konfigurálható státuszkészlet), `Type` (konfigurálható típus célentitással), `Studio` (munkaidő, szabadság) | **Elsődleges szerkezeti referencia, kódadaptálás lehetséges** (LGPL, attribúcióval). Közvetlen függőségnek **nem javaslom**: egész számú azonosítók (UUIDv7 kell), nincs offline modell, a `six` és a `psycopg2-binary` függőség elavult, egyetlen karbantartó. A típus- és státuszlista-mintát érdemes átvenni |
| **Kitsu / Zou** | `github.com/cgwire/zou` @ `6204a805`, `zou/app/models/project.py` | AGPL-3.0 | Produkciós alapadatok: `production_type`, `production_style`, `fps`, `ratio`, `resolution`, `start_date`/`end_date`, `nb_episodes`, `max_retakes`, ügyfélizoláció | **Csak referencia** (AGPL). A technikai alapértékek mezőkészletéhez hasznos |
| ShotGrid `Project`, ftrack `Project` | Nyilvános API-dokumentáció | – | Funkcionális referencia | Csak referencia, szolgáltatásfüggőség nem lehet |

## 5. Hiánylista (15.4)

| Képesség | Állapot | Javaslat |
|---|---|---|
| Produkció objektum, alapadatok | Donor Candidate (Stalker, adaptálás) | Saját CFA4-modell UUIDv7-tel, a Stalker `Project` és a Kitsu technikai mezői alapján |
| Produkciós típusok | Donor Candidate (Stalker `Type`) | Konfigurálható típuslista (film, sorozat, reklám, animáció, VFX + saját) |
| Státuszok | Donor Candidate (Stalker `StatusList`) | Típusonként konfigurálható lista. A 4. lépcsőben a Workflow Engine állapotgépe veszi át; addig egyszerű, auditált státuszváltás |
| Mérföldkövek | Own Implementation Required | Egyszerű dátumos mérföldkő a produkción. A naptárhoz (17. lépcső) később kapcsolódik |
| Résztvevő szervezetek | Donor Candidate (Stalker `Client` / `ProjectClient`) | Szervezet + szerep a produkcióban (megrendelő, gyártó, koprodukciós partner, alvállalkozó) |
| Produkciós jogosultságok | **Blocked – Verification Required** | Identity nincs (#41, #42) |
| Több produkció párhuzamosan | Own Implementation Required | Minden adat produkcióhoz kötött, produkcióváltó a felületen |
| Pénznem | Döntés megvan (#15) | Produkciós alapadat; árfolyam a #29 szerint |

## 6. Döntést igénylő kérdés

**#42 – Produkciós jogosultságok egygépes módban.** M1-ben egy felhasználó van (SC-04). A jogosultsági
motorhoz Identity kell, ami nincs.

**Javaslat:**
- M1-ben az adatmodell már tárolja a tagságot és a szerepet (`ProductionMember`: szereplő + szerep), így
  M2-ben nem kell újratervezni.
- Az ellenőrzés M1-ben egyszerű: a helyi OS-felhasználó a produkció tulajdonosa, minden műveletre jogosult.
- A teljes szerep- és objektumszintű jogosultság (terv 10.) a CFA4 Identity/Permissions szolgáltatással
  jön, M2-ben. Ennek terve az M2 előfeltétele.

Ez nem stub. Az M1 valós működése egy felhasználóval ez, és az adatmodell már a végleges.

## 7. G1-eredmény

| Feltétel | Állapot |
|---|---|
| CFA4-tervek, -implementációk | PASS: nincs produkciókezelés; a `cfa4-project` a vágóprojekt, külön marad |
| CFA3/FA3 | PASS: nincs átvehető produkcióterv (a CreativeProjectGraph a 3. lépcsőhöz kerül) |
| Külső donorok, pontos commit | PASS: Stalker (adaptálható, LGPL), Kitsu (referencia), ShotGrid/ftrack (referencia) |
| **G1 kapu** | **Feltételes PASS:** a jogosultsági rész a #42 döntésétől függ |

**Előfeltétel a megvalósításhoz:** az 1. lépcső (CFA4-AUDIT-001 AU-1…AU-3) kész legyen, mert minden
produkciós változás auditeseményt ír.
