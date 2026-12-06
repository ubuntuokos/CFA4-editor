# CFA4-TV-RUNDOWN-STORY-RS-G1-001 – Rundown & Story modul (BacklotHub 27. lépcső): funkcionális követelmények (G1)

**Állapot:** JÓVÁHAGYVA, a nyitott kérdések ELDÖNTVE (István, 2026-12-06). Következő: a BacklotHub projekt G2-t készít; a dokumentum a BacklotHub `docs/plans/backlothub/` mappájába kerül (R1.14a szerint, a gazda olvasztja be).
**Dátum:** 2026-12-06 · **Kérte:** István · **Szülő:** `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV` 5. fejezet (RS-G1)
**Hatókör:** csak a TV-oldali funkcionális követelmény; az architektúrát (G2), a függőségeket (G3) és a megvalósítást (G4) a BacklotHub projekt végzi. A LIVE-STUDIO S4a „műsorterv” (adás közbeni cue-sor) más fogalom, ezzel nem azonos: ez a szerkesztőségi tervezés, amaz az adás végrehajtása; a kapcsolat hivatkozás (UUID).

## 1. Cél
A szerkesztőség a story-kat és az adás menetrendjét (rundown) egy helyen tervezi és követi, a médiaelemtől a csomagig nyomon követhetően, a meglévő BacklotHub-mechanizmusokra (audit, review, értesítés, outbox-események) építve. Nincs playout-automatika, nincs külön adatbázis vagy eseménymotor.

## 2. Entitások
| Entitás | Tartalom |
|---|---|
| Story | cím, összefoglaló, szerző/felelős, státusz, verzió, tervezett hossz |
| Rundown | adás azonosítója, tervezett kezdés, tervezett és tényleges összidő |
| Rundown-elem | story helye (sorrend, blokk), tervezett/tényleges hossz, megjegyzés |
| Script-hivatkozás | a szöveg helye (G2-22 Script Breakdown hivatkozás) |
| Hivatkozások | produkció/szerkezeti elem (G2-03), médiaelem (File Services azonosító), vágóprojekt/szekvencia (csak UUID), QC-jelentés (azonosító + SHA-256), csomag/átadás (G2-25) |

## 3. Követelmények
- **RS-R1** Story és rundown létrehozása, módosítása, archiválása; minden változás audit-bejegyzéssel, optimista zárolással (ADR-0016).
- **RS-R2** Rundown-elemek sorrendezése és blokkokba rendezése; az összidő számítása `Tick`-ben, nem f64-gyel.
- **RS-R3** Konfigurálható státuszlista (G2-02 minta); alapérték `PLANNED, INGESTING, EDITING, REVIEW, APPROVED, DELIVERED`. Jóváhagyás a G2-13 mechanizmusán át.
- **RS-R4** Story-verziók; a rundown változásáról értesítés (G2-12), eseménykiadás outbox-szal.
- **RS-R5** Nyomonkövethetőség: story → médiaelem → projekt → master → QC-jelentés → csomag → átadás, mindkét irányban lekérdezhető.
- **RS-R6** Tervezett és tényleges hossz eltérése (csúszás) lekérdezhető rundown és elem szinten.
- **RS-R7** Opcionális adapteres import/export külső hírszerkesztőségi rendszerrel; MOS-protokoll nem vizsgált, a G2-11A host-minta használhatósága a G2 feladata. Nincs kötelező felhő.
- **RS-R8** Minden képesség parancs (`backlot.story.*`, `backlot.rundown.*`), ügynökkel és CLI-vel is hívható; a Qt6-felület a motor/szolgáltatás után készül.
- **RS-R9** Minden hivatkozás ellenőrzött: hiányzó médiaelem vagy QC-jelentés vezérelt hibajelzés, nem összeomlás.

## 4. Nem cél
Playout, adásvezérlés, új rundown-/eseménymotor, külön adatbázis, a `cfa4-project` szekvencia fogalmának átvétele.

## 5. Elfogadási feltételek (G1)
Minden követelményhez teszteset a G2-ben; egy minta-rundown (3 story, 2 blokk) végigvihető PLANNED-től DELIVERED-ig auditnyommal; a nyomonkövetési lánc mindkét irányban lekérdezhető.

## 6. Eldöntött kérdések (István, 2026-12-06: a javaslatokat elfogadta)
| # | Kérdés | Döntés |
|---|---|---|
| Q1 | 27. lépcső vagy G2-03 kiterjesztés? | **27. lépcső**, a G2-03-mal hivatkozásban kapcsolva |
| Q2 | Hol él a rundown-idő számítása? | **A szolgáltatásban**, `Tick` egész-aritmetikával |
| Q3 | MOS/külső adapter az 1. kiadásban? | **Nem**; csak az adapter-felület helye marad (RS-R7) |
