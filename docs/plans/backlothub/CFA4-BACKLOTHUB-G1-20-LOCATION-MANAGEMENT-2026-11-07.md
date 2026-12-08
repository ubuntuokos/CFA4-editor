# BacklotHub 20. lépcső – Location Management: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.18 · **Előfeltétel:** 3. lépcső; a fotókhoz és
dokumentumokhoz a File Services (#43, #45) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.18)

- helyszínek;
- helyszínadatok;
- helyszínfotók és dokumentumok;
- forgatási korlátozások;
- elérhetőség;
- kapcsolódó jelenetek;
- helyszínfoglalások.

**Két külön fogalom** (mint a karakter és a szereplő): a **forgatókönyvi helyszín** (pl. „Anna lakása,
belső, éjszaka”) a történet része; a **valós helyszín** (egy konkrét lakás címmel) az, ahol forgatnak. Egy
forgatókönyvi helyszínt több valós helyszín is megjeleníthet, és egy valós helyszín több forgatókönyvi
helyszínt is.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Helyszínkezelési terv vagy kód | **Nincs** |
| Structure G1 (`EntityType`, `EntityLink`; „jelenet ↔ helyszín később”) | A forgatókönyvi helyszín `set` típusú `ProductionEntity`, jelenetekhez kötve |
| File Services tervvázlat; Document G1 | Fotók és engedélyek tárolása; az engedély dokumentumtípus lejárattal |
| Resource Planning G1, Calendar G1 | A valós helyszín foglalható erőforrás; foglalás a naptárban |
| Media Services (ADR 0007, `probe`, `thumbnail`) | Fotók bélyegképe és EXIF-adatai (helyszínfotó GPS-koordinátája) |

## 3. CFA3/FA3

Helyszínkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok és szolgáltatások

| Forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|
| StudioBinder, Celtx, Reel Scout | – (nyilvános dokumentáció) | Helyszínadatlap, fotógaléria, engedélyek, kapcsolattartó, közeli kórház és parkolás | Funkcionális referencia |
| OpenStreetMap-csempék és Nominatim-geokódolás | ODbL (adat) | Térkép és címkeresés | **Csak opcionálisan, kifejezett bekapcsolással:** hálózati kérés, ami a SEC-02 szerint engedélyhez kötött. Alapból a koordináta és a cím szövegként tárolódik |
| PostGIS | GPL-2.0-or-later (PostgreSQL-kiterjesztés) | Térbeli lekérdezés | **M1-ben nem kell:** szélesség és hosszúság számként elég (távolság egyszerű képlettel). Később, ha térbeli keresés kell |

Nyílt forrású, átvehető helyszínkezelő modult nem találtam.

## 5. Javasolt modell (G2-re előkészítve)

- **Forgatókönyvi helyszín:** `ProductionEntity` `set` típussal; mezők: név, belső vagy külső, napszak
  (a jelenetfejlécből, a Script Breakdown, 22., tölti).
- **`Location`** (valós helyszín): UUIDv7, név, cím, koordináta (opcionális), típus (lakás, utca, stúdió,
  természet …), kapcsolattartó (személyes adat, a Crew-minta szerint külön táblában), műszaki adatok
  (áramellátás, parkolás, mosdó, akadálymentesség, zaj), megközelítés.
- **`LocationSetLink`**: valós helyszín ↔ forgatókönyvi helyszín, állapottal (jelölt, kiválasztott, elvetve).
- **Fotók és dokumentumok:** `FileObject`-ek (File Services) a helyszínhez kötve; az engedély és a szerződés
  a Document Management (14.) dokumentuma, lejárattal.
- **Forgatási korlátozások:** időablak (pl. csak 8–18 óra között), napok, zajkorlát, létszámkorlát, egyéb
  szöveges feltétel. A Shooting Schedule (23.) ütközésként jelzi, ha a terv megsérti.
- **Elérhetőség és foglalás:** a helyszín `Resource` (15.); a foglalás naptári esemény (17.).
- **Térkép:** alapból nincs hálózati kérés. Bekapcsolva OSM-csempe és címkeresés; a felület jelzi, hogy ilyenkor
  adat megy ki.
- **Parancsok:** `location.*`, `location.link`, `location.book`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Forgatókönyvi helyszín, jelenetkapcsolat | Existing Plan (Structure G1) |
| Valós helyszín, adatlap, korlátozások | Own Implementation Required |
| Fotók, engedélyek | Existing Plan – Approval Required (File Services, Document) |
| Foglalás, elérhetőség | Existing Plan (15. és 17. lépcső) |
| Térkép, geokódolás | opcionális, kifejezett bekapcsolással (SEC-02) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A megvalósításhoz a File Services FS-1 fázisa kell (fotók).
