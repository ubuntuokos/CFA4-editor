# BacklotHub 26. lépcső – Archive: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.26 · **Előfeltétel:** File Services (FS-3 is);
minden adatmodell véglegesítve · **Döntés:** #18 (a megőrzés idejét és módját a felhasználó dönti el) ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.26)

- lezárt produkciók;
- verziók;
- kapcsolódó metaadatok;
- archiválási állapot;
- visszaállítás;
- megőrzési szabályok;
- archiválási ellenőrzés.

Az archívum a **lezárt** produkció hosszú távú megőrzése, a napi munkából kivéve. Nem azonos a mentéssel
(#12, #14), amely a folyamatban lévő munka helyreállítására szolgál.

## 2. CFA4 és korábbi lépcsők

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Archiválási terv vagy kód | **Nincs** |
| File Services tervvázlat: `archive` gyökér, kivonat, `seal`, `verify`, FS-3 mentés | A fizikai megőrzés és az épségellenőrzés alapja |
| CFA4-AUDIT-001 vázlat 8. pont: lezárt partíció önleíró csomagban, határoló hash-ekkel és SHA-256 kivonattal; visszaállítás csak érvényes kivonattal | **Ugyanaz a minta** a produkcióarchívumra; az auditnapló adott produkcióra szűrt része a csomag része |
| ADR 0006 (PostgreSQL) | A produkció metaadatai géptől független formában (JSON) is kikerülnek, hogy az archívum adatbázis nélkül is olvasható legyen |
| Delivery G1 (kivonatlista az átadott fájlokról) | Az átadott csomagok az archívum részei |

## 3. CFA3/FA3

FA3 Unified Journal (`FA3-JOURNAL-ARCHIVE-001`, `a9c724da`): archívum SHA-256 kivonattal, ellenőrzött
visszaállítás, eredetjelölés. **Átvehető minta**, ahogy a CFA4-AUDIT-001-ben is.

## 4. Külső donorok és szabványok

| Forrás | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **BagIt** (RFC 8493) | IETF RFC 8493 | nyílt szabvány | Önleíró csomag: adatkönyvtár, kivonatlista (manifest), címkefájlok, ellenőrizhetőség | **Javasolt csomagformátum**: egyszerű, könyvtári és archívumi gyakorlat, bármely eszközzel ellenőrizhető |
| **bagit-python** | `LibraryOfCongress/bagit-python` @ `4bd2713c` | CC0 (közkincs) | BagIt-csomag létrehozása és ellenőrzése | **Jelölt függőség vagy adaptálható** (G3) |
| OAIS (ISO 14721) | szabvány | – | Hosszú távú megőrzés fogalmi modellje (SIP, AIP, DIP) | Fogalmi referencia |
| Kitsu / Zou | `cgwire/zou` @ `6204a805` | AGPL-3.0 | Produkció archivált állapota (`archived` mező) | Nem ad csomagmodellt |

## 5. Javasolt modell (G2-re előkészítve)

- **Archiválási folyamat** (Workflow Engine): lezárható → ellenőrzés → csomagolás → ellenőrzött → archivált;
  visszaállításkor: visszaállítás alatt → visszaállítva.
- **Lezárás előtti ellenőrzés:** nincs nyitott feladat vagy szándékosan lezárt; minden átadandó verzió
  lezárt; a kivonatok épek (`files.verify`); az auditlánc ép (`audit.verify`).
- **`ArchivePackage`** (BagIt-csomag):
  - `data/`: a kiválasztott fájlok (alapból a publikált, lezárt verziók és az átadott csomagok;
    munkafájlok és proxyk opcionálisan, a proxyk újra előállíthatók);
  - a produkció metaadatai JSON-ban (struktúra, feladatok, verziók, review-döntések, költségvetés), séma-
    verzióval, adatbázis nélkül is olvashatóan;
  - az auditnapló produkcióra szűrt része, a határoló hash-ekkel;
  - manifest a fájlok kivonatával; a csomag saját kivonata külön is tárolva.
- **Archiválási állapot és hely:** csomag helye (File Services `archive` gyökér vagy külső lemez), mérete,
  kivonata, utolsó sikeres ellenőrzés ideje.
- **Megőrzési szabályok** (#18): a felhasználó adja meg (időtartam, mi maradjon meg). Lejáratkor csak
  figyelmeztetés; törlés kizárólag kifejezett jóváhagyással, auditálva.
- **Időszakos ellenőrzés:** a csomag kivonatainak újraszámolása ütemezve vagy kézzel; hibánál értesítés (12.).
- **Visszaállítás:** csak érvényes kivonattal; az eredeti azonosítók (UUIDv7) megmaradnak; a visszaállítás
  maga is auditesemény. Részleges visszaállítás (pl. egy asset verziói) is lehetséges.
- **Az aktív adatbázis tehermentesítése:** archiválás után a produkció fájljai az aktív gyökerekből
  eltávolíthatók (a File Services kétlépcsős törlésével, jóváhagyással); a metaadat csak olvasható állapotban
  marad, a keresés továbbra is megtalálja.
- **Parancsok:** `archive.check`, `archive.build`, `archive.verify`, `archive.restore`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Fizikai tárolás, kivonat, ellenőrzés | Existing Plan – Approval Required (CFA4-FILE-SERVICES-001, FS-1…FS-3) |
| Csomagformátum | Donor Candidate (BagIt RFC 8493, bagit-python CC0) |
| Archiválási folyamat, megőrzés, visszaállítás | Own Implementation Required (FA3-minta) |
| Auditnapló-rész | Existing Plan (CFA4-AUDIT-001 8. pont) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. Megvalósítani csak akkor lehet, ha a File Services FS-3 kész, és minden
adatmodell véglegesítve van (a lépcsősor szerint).
