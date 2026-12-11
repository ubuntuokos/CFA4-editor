# BacklotHub 25. lépcső – Delivery Management: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.22 · **Előfeltétel:** 10. és 13. lépcső; **új
előfeltétel: CFA4 Media QC (`cfa4-qc`) megvalósítva** (lásd 2. és 7. pont) · **Állapot:** G1-jelentés ·
implementáció nincs

## 1. Mit kell tudnia (4.22)

- teljesítési követelmények;
- átadási csomagok;
- fájl- és metaadat-ellenőrzés;
- verziók;
- átadási állapotok;
- határidők;
- teljesítési napló;
- hiányosságok kezelése.

Az átadás (delivery) a kész anyagok átadása a megrendelőnek, forgalmazónak vagy streamingszolgáltatónak, az
ő előírásai (delivery spec) szerint: képfájl, hangsávok, feliratok, metaadatok, dokumentumok.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Átadáskezelési terv vagy kód | **Nincs** |
| **`docs/plans/MEDIA-QC-2026-10-27.md`** (a tulajdonos jóváhagyta 2026-10-27) | **`cfa4-qc` crate** (L3) a CFA4 saját dekódereivel és a BS.1770/R128 hangosságmérővel, motorparancsként (CLI, vezérlőcsatorna, MCP, Qt6 Quality Check). **Még nincs megvalósítva** (`crates/qc` nincs a `main`-en). A fájlok műszaki ellenőrzése erre épül, ezért a szabály szerint a QC-nek előbb el kell készülnie. A QC-sorozat egy másik projekt munkája, ebből a szálból nem nyúlok hozzá |
| `docs/cinema-codecs.md`: JPEG 2000 kódoló és **SMPTE DCP-írás** (#115, egy tekercs, 2K/4K, 5.1, titkosítatlan OV; IAB) | Mozis átadási csomag előállítása a CFA4 exportjával. Az IMF-csomagolás külön vizsgálandó (a dokumentumokban említés van, kész csomagoló nincs) |
| `crates/audio-dsp`: BS.1770 / R128 hangosságmérés | A hangosság-előírások ellenőrzése (a QC-n keresztül) |
| Media Services (ADR 0007, `probe`) | Formátum, felbontás, fps, hangsávok, időtartam lekérdezése a megfeleléshez |
| Publisher G1 (lezárt verziók), Review G1 (jóváhagyás verzióhoz) | Átadni csak jóváhagyott, lezárt verziót lehet |
| Captions (M10): SRT, WebVTT, SCC, TTML/IMSC1, EBU STL, MCC | Feliratformátumok az átadási csomagba |

## 3. CFA3/FA3

Átadáskezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok és előírások

| Forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|
| Netflix Partner Help Center, DPP (AS-11), EBU R 128, SMPTE ST 2067 (IMF), ST 429 (DCP) | nyilvános előírások | Átadási követelmények szerkezete: fájlformátum, kódolás, hangosság, feliratok, metaadatok, dokumentumok | **Funkcionális referencia** a követelménysablonokhoz |
| Kitsu / Zou (`cgwire/zou` @ `6204a805`) | AGPL-3.0 | Nincs külön átadásmodul | Nem releváns |

Nyílt forrású, átvehető átadáskezelő modult nem találtam.

## 5. Javasolt modell (G2-re előkészítve)

- **`DeliverySpec`** (sablon, konfigurálható): címzett (megrendelő, forgalmazó, szolgáltató), tételek
  listája, tételenként ellenőrzési szabályok zárt, deklaratív nyelven (formátum, felbontás, fps, színtér,
  hangsávkiosztás, hangosság, feliratformátum, kötelező metaadat, kötelező dokumentum).
- **`DeliveryPackage`**: produkció, spec, határidő, állapot (Workflow Engine: összeállítás → ellenőrzés →
  kész → átadva → elfogadva / hiánylistával visszaküldve).
- **`DeliveryItem`**: tétel ↔ konkrét **lezárt, jóváhagyott verzió** (reprezentáció) vagy dokumentumverzió.
  Ha egy újabb verzió érkezik, a csomag jelzi, és csak kifejezett cserével változik.
- **Ellenőrzés:**
  - metaadat és jelenlét: a Media Services `probe`-ja és a katalógus;
  - műszaki minőség (hangosság, fekete keret, kimaradt képkocka, hangszinkron): a **`cfa4-qc`**;
  - eredmény tételenként: megfelel, nem felel meg (okkal), nem futott (okkal, pl. a forrásfájl gyökere nem elérhető).
- **Hiányosságok:** a nem megfelelő vagy hiányzó tétel hiánylistára kerül, feladatot lehet belőle nyitni
  (5. lépcső). A megrendelő visszaküldött hiánylistája is rögzíthető.
- **Csomag előállítása:** fájlok a File Services `archive` vagy külön `delivery` gyökerébe, kivonatlistával
  (manifest). Mozis csomag a CFA4 DCP-írásával. Feltöltés külső szolgáltatásba nem M1-cél (SEC-02).
- **Teljesítési napló:** az auditnapló nézete (összeállítás, ellenőrzés, átadás, elfogadás), plusz a
  kivonatlista az átadott fájlokról.
- **Parancsok:** `delivery.spec.*`, `delivery.package.*`, `delivery.check`, `delivery.build`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Spec-sablonok, csomag, tételek, állapotok | Own Implementation Required (iparági előírások mint referencia) |
| Metaadat-ellenőrzés | Existing CFA4 Plan (ADR 0007 `probe`) |
| Műszaki QC | **Existing CFA4 Plan – Implementation Required** (`MEDIA-QC-2026-10-27`, `cfa4-qc`, másik projekt) |
| DCP-csomag | Existing CFA4 Implementation (SMPTE DCP-írás) |
| IMF-csomag | vizsgálandó, nincs kész csomagoló |
| Feliratok | Existing CFA4 Implementation (M10 formátumok) |

## 7. G1-eredmény

**Feltételes PASS.** Új döntési kérdés nincs, de **a lépcsősorra kihat:** a 25. lépcső előfeltétele a CFA4
Media QC (`cfa4-qc`) megvalósítása. A terv jóváhagyott, a megvalósítás a QC-sorozat projektjében zajlik. A „nem létezőre nem épülhet modul”
szabály szerint a 25. lépcső megvalósítása a `cfa4-qc` elkészülte után indulhat.
