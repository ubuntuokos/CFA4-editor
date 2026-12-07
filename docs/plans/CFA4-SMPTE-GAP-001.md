# CFA4 SMPTE D-Cinema hiánypótlási terv — FINAL 1.0

2026-11-29 · Horváth H. István · Állapot: VÉGLEGES (FINAL 1.0), JÓVÁHAGYVA (István, 2026-11-29); végrehajtás: „Implement missing SMPTE D-Cinema standards” szál · Élő példány: https://claude.ai/artifact/T72MTG93uyugbS7zNr6bRA

## Összefoglaló

A feltöltött 28 SMPTE ST 428 és ST 429 szabványból 11 már megvan a CFA4-ben, 7 csak részben, 6-hoz nincs kód, 4 pedig kívül esik (visszavont vagy SDI-hardver). A javaslat 11 munkacsomag, P1, P2 és P3 prioritással; a SDI-t és a visszavont szabványokat kihagyjuk.

- **Legfontosabb hiányok:**
  - sztereó 3D DCP írása (ST 429-10);
  - zárt felirat és zárt subtitle (ST 428-10, ST 429-12);
  - titkosított trackfájl írása (ST 429-6);
  - az XML- és MXF-megkötések ellenőrzése (ST 429-17, ST 429-20);
  - a validátor igazítása az ST 429-2 újabb kiadásaihoz.
- **Mellékes megállapítás:** a DCP-export már ír ST 428-7 feliratot ST 429-5 timed text MXF-be (`crates/export/src/dcp_out.rs`). Ez volt az M2 utolsó ismert hiánya. Ha a PROCODEC-002 megerősíti, hogy az M2 kész, akkor jön a D1 újradöntése.
- **Végrehajtó (eldöntve, 2026-11-29):** egy új SMPTE-hiánypótló projekt (B). A munkacsomagok többsége a PROCODEC-002, a DCP-VALIDATION és a G2 meglévő területét érinti, ezért csomagonként egyeztetünk a gazdával (lásd: Végrehajtás).
- **Jóváhagyva:** István, 2026-11-29 (coordination §2.10).

Az állapotot a `main` 1b52b95 állapotán néztem meg (2026-11-29), kódkereséssel és a szabványok szövegével. A szabványok helye: CFA4-private, `standards/smpte/`.

## Lefedettség

A táblázat szabványonként mutatja, mi van már a `main`-en. Az állapot hiányossal kezdődik.

| Szabvány | Tárgy | Állapot | Ami megvan | Ami hiányzik |
| --- | --- | --- | --- | --- |
| ST 428-10:2008 | Zárt felirat, zárt subtitle | Nincs | – | Teljes |
| ST 429-12:2008 | Caption és zárt subtitle csomagolás | Nincs | – | `ClosedCaption`, `ClosedSubtitle` sáv a CPL-ben, írás és ellenőrzés |
| ST 429-14:2014 | Aux data trackfájl | Nincs | Az IAB-hoz az ST 429-18 útján | Általános aux data olvasása és ellenőrzése |
| ST 429-17:2017 | XML-megkötések | Nincs | – | Validátor-szabályok, export-önellenőrzés |
| ST 429-20:2023 | MXF-megkötések | Nincs | – | Az ST 377:2004 helyett erre igazított ellenőrzés és író |
| ST 428-24:2024 | Csomagolt kép (veszteségmentes DCDM) | Nincs | Csak a render-terv említi | Olvasás, írás, tesztvektorok |
| ST 429-10:2008 | Sztereó képtrackfájl | Részben | Olvasás és validálás (`crates/dcp`, `dcp-validate`) | 3D DCP saját exportálása |
| ST 429-6:2006 (+Am1 2018) | Trackfájl-titkosítás | Részben | Visszafejtés (`crates/mxf/src/crypt.rs`), tesztsegédek | Titkosított írás az exportban |
| ST 428-7 | DCDM felirat | Részben | Olvasás 2007/2010/2014, írás a 2010-es névtérben, ST 429-5 MXF-be | 2014-es elemek (`Zposition`, `LoadVariableZ`), Interop felirat írása |
| ST 429-2 | DCP üzemi megkötések | Részben | Validátor-szabályok, kiadás megjelölése nélkül | Eltéréselemzés a 2019, 2020, 2023 kiadáshoz, szabályonkénti hivatkozás |
| ST 428-11:2013 | Kiegészítő képfrekvenciák | Részben | Export 2K-ban 24–60, 4K-ban 24–30 fps; a validátor 96/100/120-at is ismer | 2K 96/100/120 és 4K HFR export |
| ST 428-21:2011 | Archív képfrekvenciák | Részben | A validátor kompatibilitási figyelmeztetést ad | Export, átalakítási tesztek |
| ST 429-9:2014 | AssetMap | Részben | Egyetlen kötet, VolumeCount = 1 | Az export még ír `VOLINDEX.xml`-t, amit a 2014-es kiadás elavultnak tekint |
| ST 428-1:2019 | DCDM képjellemzők | Megvan | Export, validálás | – |
| ST 428-2:2006 | DCDM hang | Megvan | `DCP.AUD.001` | – |
| ST 428-12:2013 | MCA hangcímkék | Megvan | `crates/export/src/dcp_iab.rs` | 7.1 és HI/VI-N címkék ellenőrzése |
| ST 429-3, 429-4 | Hang- és képtrackfájl, MXF J2K | Megvan | `crates/mxf`, export | – |
| ST 429-5 | Timed text trackfájl | Megvan | `write_timed_text`, olvasás | – |
| ST 429-7, 429-8 | CPL, PKL | Megvan | `crates/dcp`, export, validátor | – |
| ST 429-16:2014 | Kiegészítő CPL-metaadat | Megvan | `CompositionMetadataAsset` az exportban | A ContentTitleText DCNC-neve (PROCODEC-002-nél) |
| ST 429-18, 429-19 | Immersive audio | Megvan | IAB írás és validálás | – |
| ST 428-3, 429-13 | Visszavonva (2017, 2021) | Kimarad | – | – |
| ST 428-9, 428-19 | SDI-jelformázás | Kimarad | – | SDI-hardver nélkül nem tesztelhető |

## Kinek jut munka

A 11 csomagból 6 a PROCODEC-002 exportát érinti, 4 a DCP-VALIDATION validátorát, 1 a G2-t, 1 a render-tervet; az SD-05 és az SD-06 a Feliratozó projektet is.

- **DCP-VALIDATION:** SD-01, SD-02, SD-03, SD-11. Ezek csak ellenőrzést adnak, ezért a legkisebb a kockázatuk.
- **PROCODEC-002:** SD-03 (MXF-író), SD-04, SD-05, SD-06, SD-08, SD-09.
- **G2 és CineCert WP10:** SD-07. A sorrend már eldöntve (DCPOMATIC D4, 2026-11-13).
- **Render-terv:** SD-10.

## Munkacsomagok

Minden csomagot egy gazdaprojekthez javaslok, ahhoz, amelyiknek a területét érinti. Az elfogadás mindig a meglévő orákulumokkal történik (asdcplib, Clairmeta, libdcp `dcpverify`, a `cinema-acceptance` teszt).

| Csomag | Szabvány | Feladat | Javasolt gazda | Prioritás | Elfogadás |
| --- | --- | --- | --- | --- | --- |
| SD-01 | ST 429-2 (2019, 2020, 2023) | Eltéréselemzés a validátor szabályai és az újabb kiadások között, kiadás-hivatkozás minden szabályon | DCP-VALIDATION | P1 | Minden `DCP.*` szabály kiadást és szakaszt nevez meg; az új szabályokhoz negatív teszt |
| SD-02 | ST 429-17:2017 | XML-megkötések ellenőrzése (kódolás, deklaráció, tiltott szerkezetek), az export önellenőrzése | DCP-VALIDATION | P1 | Az export kimenete hiba nélkül átmegy; szabályonként egy elrontott minta |
| SD-03 | ST 429-20:2023 | MXF-megkötések ellenőrzése, a `crates/mxf` írójának igazítása | DCP-VALIDATION, `crates/mxf` | P1 | A saját export és az asdcplib-kimenet is megfelel; ellenséges bemenetes teszt |
| SD-04 | ST 429-10 | Sztereó 3D DCP export (`MainStereoscopicPicture`, bal és jobb kép váltakozva) | PROCODEC-002 | P2 | A `dcp-validate` és a `dcpverify` elfogadja; a képkockák bit-azonosak a forrással |
| SD-05 | ST 428-10, ST 429-12 | Zárt felirat és zárt subtitle sáv írása és olvasása a CPL-ben | PROCODEC-002, Feliratozó projekt | P2 | Külön sávtípusként exportálva; a validátor ellenőrzi |
| SD-06 | ST 428-7:2014, Interop | Feliratírás a 2014-es névtérben (`Zposition`, `LoadVariableZ` 3D-hez), Interop felirat | PROCODEC-002, Feliratozó projekt | P2 | Odavissza-teszt a három kiadásra; a Clairmeta elfogadja |
| SD-07 | ST 429-6 (+Am1 2018) | Titkosított trackfájl írása | G2 (KDM), CineCert WP10 | P2 | Az asdcplib visszafejti; a sorrend a DCPOMATIC D4 döntése szerint: előbb a DCP-o-matic, utána a saját írás |
| SD-08 | ST 428-11, ST 428-21 | Magas és archív képfrekvenciák exportja (2K 96/100/120, 4K HFR) | PROCODEC-002 | P3 | Frekvenciánként export és validálás; `cfa4_time::Tick` szerinti pontos időzítés |
| SD-09 | ST 429-9:2014 | A `VOLINDEX.xml` írása legyen kapcsolható, alapértelmezésben a 2014-es kiadás szerint | PROCODEC-002 | P3 | A validátor és az orákulumok VOLINDEX nélkül is elfogadják |
| SD-10 | ST 428-24:2024 | Csomagolt kép olvasása és írása köztes és archív DCDM-formátumként | Render-terv (F5), `crates/j2k` | P3 | A szabvány mintafájljai bit-azonosan dekódolva (licencellenőrzés után) |
| SD-11 | ST 429-14:2014 | Általános aux data trackfájl felismerése és ellenőrzése | DCP-VALIDATION | P3 | Ismeretlen aux data nem okoz hibát; a validátor jelenti |

## Sorrend és döntés

Először a validátor jön, mert minden későbbi export-munka azzal mérhető.

1. **P1, validálás:** SD-01, SD-02, SD-03. Ezek egymástól függetlenek, párhuzamosan mehetnek.
2. **P2, export:** SD-04 és SD-06 együtt, mert a 3D felirathoz mindkettő kell; utána SD-05. Az SD-07 a saját ütemezése szerint halad.
3. **P3:** SD-08, SD-09, SD-10, SD-11, igény szerint.

**Szabályok:**

- **Clean-room:** a szabványokból dolgozunk, a repo-ba nem másolunk szöveget vagy XSD-t (SMPTE szerzői jog, "All Rights Reserved"). Hivatkozás szakaszszámmal történik.
- **Orákulumok:** az asdcplib és társai csak orákulumok maradnak (D1 = A).
- **Átfedés:** minden csomag meglévő projekt területét érinti, ezért a végrehajtóról te és a gazda döntötök (coordination §2.8).
- **PR-limit:** 100-nál több nyitott PR van, így új PR csak a te kérésedre indul (§2.6).

**Eldöntve (István, 2026-11-29): B) új SMPTE-hiánypótló projekt.** A kérdés ez volt: ki hajtsa végre a csomagokat?

- **A) A meglévő gazdák (javasolt):** a csomagok a fenti projektekhez kerülnek, a saját terveik kiegészítéseként. Nem keletkezik új átfedés.
- **B) Új SMPTE-hiánypótló projekt:** egy szál viszi mindet, de minden csomagnál egyeztetni kell a gazdával.

**Nyitott kérdés:** az ST 428-24 mintafájljainak licencét ellenőrizni kell, mielőtt tesztvektorként használjuk őket.

## Végrehajtás (B változat)

Ez a szakasz írja le, hogyan viszi a csomagokat az SMPTE-hiánypótló projekt. A terv jóváhagyása előtt nem indul fejlesztés (§2.10).

1. **Terv a repóba:** jóváhagyás után a terv változatlan tartalommal `docs/plans/CFA4-SMPTE-GAP-001.md` néven kerül a repóba, egyetlen dokumentációs PR-ban (§2.11). Ettől kezdve a repóbeli fájl az irányadó.
2. **Egyeztetés csomagonként:** minden csomag előtt "Gazda: SD-xx átfedés" issue-t nyitok, amely megnevezi az érintett projektet (PROCODEC-002, DCP-VALIDATION, G2, render-terv, Feliratozó) és az érintett fájlokat. A csomag csak akkor indul, ha te és a gazda rábólintottatok (§2.8). Ha a gazdaprojekt magának tartja, a csomag ott marad, és itt kimarad.
3. **PR-limit:** 2026-11-29-én 166 nyitott PR van (a határ 30, §2.6). A terv jóváhagyását úgy kérem, hogy az egyben a csomagok PR-jainak kérése is. Egyszerre legfeljebb 2 saját PR-om lesz nyitva; a következő csak akkor indul, ha az előző beolvadt vagy a gazdánál van.
4. **Egy csomag = egy PR,** friss `main`-ből, `Munkamenet:` sorral, zöld kapukkal (`cargo xtask ci`, workspace-tesztek). Kész PR: Ready for review, és "Gazda: …" issue a beolvasztandó PR-okkal. A kodek- és konténer-crate-et érintő PR (pl. `crates/mxf`, `crates/j2k`) kockázatos, ezért CodeRabbit-ellenőrzést kap (§2.9).
5. **Sorrend:** SD-01 → SD-02 → SD-03 (P1), utána SD-04 + SD-06, SD-05, majd a P3-csomagok. Az SD-07 a DCPOMATIC D4 döntése szerint vár. Az SD-10 csak a mintafájlok licencének ellenőrzése után indul.
6. **Szerzői jog:** SMPTE-szöveg, táblázat vagy XSD nem kerül a nyilvános repóba; a kód és a tesztek szakaszszámmal hivatkoznak. A szabványok a CFA4-private `standards/smpte/` mappájában maradnak.
7. **M2-jelzés:** ha a munka során kiderül, hogy az M2 (titkosítatlan SMPTE DCP) kész, a D1 újradöntését azonnal jelzem neked.

## Döntések a végrehajtás közben

- **2026-11-29, István:** az SD-01, SD-02, SD-03 a DCP-VALIDATION projektnél marad (#2141).
- **2026-11-29, István:** ez a projekt végzi az SD-04, SD-05 csomagot és az SD-06 3D-részét (ST 428-7:2014 névtér); az SD-06 Interop-felirat része a PROCODEC-002-nél marad (#2142).
- **2026-11-29, István (tervmódosítás):** az átfedésről a tulajdonos döntése elég, a csomagok gazda-jóváhagyás nélkül indulhatnak; a Végrehajtás 2. pontjában a gazda rábólintása helyett a tulajdonos döntése szükséges. A „Gazda: …” issue továbbra is tájékoztat.
