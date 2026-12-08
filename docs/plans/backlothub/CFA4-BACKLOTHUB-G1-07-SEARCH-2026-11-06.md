# BacklotHub 7. lépcső – Search: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.24 · **Állapot:** G1-jelentés; a #44-től függ ·
implementáció nincs

## 1. Mit kell tudnia (4.24)

- produkciós objektumok keresése;
- metaadatkeresés;
- összetett szűrés;
- mentett keresések;
- jogosultságfüggő találatok;
- kapcsolódó objektumok megjelenítése.

A terv kifejezetten előírja: „A CFA4 Universal Search és kapcsolódó közös keresési képességeit először meg
kell vizsgálni. A BacklotHub ne építsen indokolatlanul párhuzamos keresőszolgáltatást.” A lépcsősor ezért
a 7. lépcső előfeltételének a „Universal Search (CFA4), ha van terve” feltételt adja.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Universal Search terv vagy kód | **Nincs.** Keresés a `docs/`-ban (universal search, search service, full text, tsvector): nincs találat |
| `media.search` / `linkMedia.search` (`docs/project-files.md`, vezérlőprotokoll) | Offline média újrakapcsolása fájlnév és azonosság alapján egy mappában. Nem objektumkereső, nem index. Névütközés: a BacklotHubban a „search” a produkciós objektumok keresése |
| ADR 0006 (PostgreSQL minden módban) | A PostgreSQL beépített teljes szöveges keresése (`tsvector`, `hungarian` és `english` Snowball-szótár), a `pg_trgm` (hasonlósági, elgépelés-tűrő keresés) és az `unaccent` a `postgresql` csomag része. **Nem kell új szolgáltatás vagy függőség** |

**Megállapítás:** a CFA4-ben nincs Universal Search, és terve sincs. Párhuzamos szolgáltatásról tehát nem
lehet szó, de a „nem létező szolgáltatásra nem épülhet modul” szabály miatt dönteni kell (#44).

## 3. CFA3/FA3

Közös keresőszolgáltatás-terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `services/index_service.py`, `models/search_filter.py`, `search_filter_group.py` | AGPL-3.0 | Mentett szűrők felhasználónként és produkciónként, csoportosítva; külső index (Meilisearch) opcionálisan | **Csak referencia.** A mentett szűrő modellje jó minta. A külön indexszerver (Meilisearch) **elvetve**: egygépes módban külön szolgáltatás, kettős adattárolás, és a jogosultságszűrést duplikálni kellene |
| ShotGrid, ftrack | Nyilvános dokumentáció | – | Összetett szűrő (mező + operátor + érték, ÉS/VAGY csoportok), mentett lekérdezés | Funkcionális referencia |
| PostgreSQL FTS, `pg_trgm`, `unaccent` | PostgreSQL dokumentáció; a `postgresql` Ubuntu-csomag része | PostgreSQL License | Szöveges és hasonlósági keresés az adatbázison belül, tranzakcionálisan friss | **Javasolt alap** |

## 5. Javasolt modell (G2-re előkészítve)

- **Nincs külön index.** A kereshető mezők generált `tsvector` oszlopban (cím, kód, leírás, címkék), GIN
  indexszel, a forrásobjektum táblájában. Mindig friss, mert ugyanabban a tranzakcióban frissül.
- **Nyelv:** a `hungarian` és az `english` szótár együtt, `unaccent`-tel (ékezet nélküli bevitel is talál).
  Kód- és névrészletre `pg_trgm`.
- **Összetett szűrés:** zárt, deklaratív szűrőnyelv (mező, operátor, érték, ÉS/VAGY csoport), JSON-ban. Ez
  paraméterezett SQL-re fordul; nyers SQL a felhasználótól nem jut az adatbázisba. Ugyanez a szűrőnyelv
  szolgálja ki a Dashboard csempéit és a feladatlistákat.
- **`SavedSearch`** (UUIDv7, szereplő, produkció vagy globális, név, szűrő JSON-ban, megosztott-e).
- **Jogosultság:** minden találat a produkciós tagságon keresztül szűrődik (#42; M1-ben a helyi felhasználó
  mindent lát). A szűrés az adatbázis-lekérdezésben történik, nem utólag.
- **Kapcsolódó objektumok:** a Structure `EntityLink`-jein és a feladat–entitás kapcsolaton keresztül.
- **Parancsok:** `search.query`, `search.saved.list`, `search.saved.save` (CLI, MCP, felület).
- **Keresőszolgáltató-interfész:** a BacklotHub egy `SearchProvider` szerződésen keresztül adja a
  találatait. Ha később lesz CFA4 Universal Search, ez a szerződés kapcsolja be a közös keresőbe, a
  BacklotHub-kód átírása nélkül.

## 6. Döntést igénylő kérdés

**#44 – Keresés CFA4 Universal Search nélkül.** A terv a közös keresőt várja, de annak nincs terve.

**Javaslat:**
- A BacklotHub keresése a saját PostgreSQL-adatbázisán belül, a beépített FTS-re épül. Ez nem új
  szolgáltatás, hanem a modul saját lekérdezése, ezért nem ütközik a „párhuzamos keresőszolgáltatás”
  tilalmával.
- A `SearchProvider` szerződés már most rögzül, hogy egy későbbi Universal Search ráépülhessen.
- A CFA4 Universal Search tervét **nem** kell most elkezdeni: egyetlen fogyasztója lenne, és az igénye
  (szerkesztőprojekt, médiatár, BacklotHub közös keresése) az Asset Management (8.) és a File Services után
  látszik tisztán. Újravizsgálat a 8. lépcső G2-jén.

## 7. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Szöveges és hasonlósági keresés | Existing Dependency (PostgreSQL FTS, `pg_trgm`, `unaccent`; ADR 0006) |
| Szűrőnyelv, mentett keresés | Own Implementation Required (Kitsu/ShotGrid mint referencia) |
| Jogosultságfüggő találatok | Own Implementation Required (#42 adatmodelljére) |
| Közös CFA4-keresés | Nincs terve; `SearchProvider` szerződéssel előkészítve (#44) |

## 8. G1-eredmény

**Feltételes PASS** a #44 döntéséig. A források rendben vannak, új függőség nem kell.
