# BacklotHub 8. lépcső – Asset Management: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.4, 11. · **Lépcsősor:** előfeltétel a File
Services; V0 és V1 ennél a lépcsőnél · **Állapot:** G1-jelentés; a File Services tervétől (#43, #45) és a V1
méréstől függ · implementáció nincs

## 1. Mit kell tudnia (4.4)

- assettípusok;
- assethierarchia;
- metaadatok;
- verziók;
- állapotok;
- kapcsolódó feladatok;
- kapcsolódó snittek és jelenetek;
- assetkapcsolatok;
- publikált és jóváhagyott állapotok.

„A tényleges fájltárolást és médiafeldolgozást a CFA4 megfelelő közös szolgáltatásain keresztül kell
kezelni.” A lépcsősor szerint **itt rögzül a verzió- és proxymodell**, ezért a V0 és a V1 ennek a lépcsőnek a
G1/G2 kapujához tartozik.

## 2. Előfeltételek állapota

| Előfeltétel | Állapot |
|---|---|
| **V0** – Media Services meghatározása | **Kész:** ADR 0007, CFA4 #514, beolvasztva 2026-11-04. Az Asset lépcsőhöz az MS-1 fázis kell (probe, bélyegkép) |
| **V1** – CPU-only megvalósíthatósági mérés (REV-01, -03, -04, -05; proxyformátum kiválasztása) | **Nincs még mérve.** A CFA4-MIN gépen kell futnia (István gépén, `scripts/dev/run-minspec.sh`). Lásd az 5. pontot |
| **File Services** | **Tervvázlat kész:** [CFA4-FILE-SERVICES-001](CFA4-FILE-SERVICES-001-TERVVAZLAT-2026-11-06.md). Jóváhagyásra vár (#43, #45). Az Asset lépcsőhöz az FS-1 fázis kell |
| 3. lépcső (Structure) | G1 PASS: az asset a produkcióhoz tartozik, a fán kívül, `EntityLink`-kel kapcsolódik |
| 4. lépcső (Workflow) | G1 PASS: a verzió-jóváhagyás alapfolyamat |

## 3. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Assetkezelési terv vagy kód | **Nincs** |
| `crates/engine/src/proxies.rs`, `media.proxyPresets` | Proxy-presetek: ProRes 422 Proxy/LT, H.264, ¼ vagy ½ méret. Ez lesz a V1 kiinduló jelöltlistája |
| Saját kodekek: `crates/prores`, `crates/dnx`, `crates/h264enc`, `crates/cineform` (kódoló és dekóder) | A proxy előállítása és lejátszása teljesen a CFA4 saját kódjával lehetséges |
| `MediaClip::identity`, ingest | Lásd a File Services tervét (2. pont) |

## 4. CFA3/FA3 és külső donorok

CFA3 (`a021ef36`) és FA3 (`a9c724da`): assetkezelési terv nincs.

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **AYON** | `ynput/ayon-backend` @ `552f56c9` (`ayon_server/entities/`: `folder`, `product`, `version`, `representation`) | **FSL-1.1** (Functional Source License, két év múlva Apache-2.0) | **Product → Version → Representation** modell: egy assetnek több terméke (modell, rig, textúra), ezeknek számozott verziói, a verzióknak több fájlformája (eredeti, review-proxy, bélyegkép) | **Csak ötlet szintjén.** Az FSL nem nyílt forrású licenc, kód és séma nem vehető át. A háromszintű minta viszont iparági gyakorlat (ShotGrid, ftrack is hasonló), saját megvalósításban használható |
| **AYON core** | `ynput/ayon-core` @ `bf62ec28` | Apache-2.0 | Publikálási folyamat, gyökérfüggetlen utak | A File Services és a Publisher (10.) referenciája |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/entity.py`, `asset_instance.py`, `output_file.py`, `preview_file.py` | AGPL-3.0 | Asset mint entitás, „casting” (asset ↔ snitt), kimeneti fájl, előnézeti fájl | Csak referencia |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`: `models/asset.py`, `version.py` | LGPL-3.0 | `Version`: feladathoz kötött, számozott, `is_published` | Minta a verzió–feladat kapcsolathoz |

## 5. V1 – mérési javaslat

**Cél:** eldönteni, melyik proxyformátummal teljesül CPU-only gépen a REV-01 (1080p valós idejű lejátszás,
0 eldobott kocka 10 perc alatt), a REV-04 (ugrás ≤ 250 ms) és a REV-05 (A/V-szinkron ≤ ±1 kocka). A REV-03
(képkockapontosság) property-teszt, gépfüggetlen.

**Jelöltek** (mind a CFA4 saját kodekjeivel):
- ProRes 422 Proxy, 1080p (csak intra képkockák: gyors ugrás, nagyobb fájl);
- DNxHR LB, 1080p (intra);
- H.264, 1080p, rövid GOP (12 kocka): kisebb fájl, lassabb ugrás.

**Mérés:**
- a CFA4-MIN profilon (`scripts/dev/run-minspec.sh`: 4 mag / 8 szál, 16 GB, GPU nélkül);
- forrásanyag ffmpeg-gel `target/fixtures/`-be, 23,976 / 25 / 29,97 fps, 10 perc, sztereó hang;
- mért értékek: eldobott kockák, ugrási idő eloszlása (p50, p95, max), A/V-eltérés, CPU-terhelés, proxy
  mérete GB/óra.

**Döntési szabály:**
- A formátum az, amelyik mindhárom célt teljesíti, ezen belül a kisebb tárigényű.
- Ha egyik sem teljesíti, a NFR 3.5 szerint István dönt: kisebb proxyfelbontás (pl. 720p) vagy a REV-01
  enyhítése, mielőtt az Asset és a Publisher lépcső elindul.

A mérés István gépén fut. Ehhez egy távoli munkamenetet tudok indítani a gépén, ha jóváhagyja. A
konténeremben futó mérés nem érvényes, mert nem a referenciagép.

## 6. Javasolt modell (G2-re előkészítve)

- **`Asset`**: a Structure `ProductionEntity` sora `asset` típussal (G1-03), saját altípussal (karakter,
  helyszín, kellék, jármű, FX, …). A fán kívül van, és `EntityLink`-kel kapcsolódik snittekhez és
  jelenetekhez (casting).
- **Assetkapcsolatok:** `EntityLink` típussal: „része”, „változata”, „függ tőle”. Az „assethierarchia” így
  gráf, nem fa.
- **`Product`**: az asset egy kimenete (pl. `model`, `rig`, `texture`, `plate`, `comp`). Snittnek is lehet
  terméke (pl. `comp`).
- **`Version`**: UUIDv7, termék, folytonos sorszám, forrásfeladat (5. lépcső), szerző, megjegyzés,
  folyamatpéldány (4. lépcső: verzió-jóváhagyás). **Publikálás után megváltoztathatatlan.** Javítás csak új
  verzió.
- **`Representation`**: verzió + szerep (`original`, `review_proxy`, `thumbnail`, …) + `FileObject`-azonosító
  (File Services). A proxy és a bélyegkép a Media Services terméke; a formátumot a V1 dönti el.
- **Állapotok:** a „publikált” a File Services lezárásával (`seal`) együtt áll be. A „jóváhagyott” a
  Workflow Engine verzió-jóváhagyási folyamatának végállapota.
- **Minden változás auditált** (CFA4-AUDIT-001), és produkcióhoz kötött.

## 7. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Asset, típusok, linkek | Existing Plan (G1-03 Structure-modell) |
| Product / Version / Representation | Own Implementation Required (iparági minta; AYON FSL miatt kódátvétel nincs) |
| Fájltárolás | Existing Plan – Approval Required (CFA4-FILE-SERVICES-001, FS-1) |
| Proxy, bélyegkép, probe | Existing CFA4 Plan (ADR 0007, MS-1) |
| Proxyformátum | V1 mérés szükséges |

## 8. G1-eredmény

**Feltételes PASS.** A modell forrásai rendben vannak. A G2 kapuhoz kell:
- a File Services tervének jóváhagyása (#43, #45);
- a V1 mérés eredménye és a proxyformátum kiválasztása.
