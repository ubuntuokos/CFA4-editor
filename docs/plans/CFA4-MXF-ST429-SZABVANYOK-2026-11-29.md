# Jóváhagyásra: az ST 377 / 429 család feltöltött anyagainak hasznosítása

> **Állapot: a benne lévő javaslatok eldöntve (István, 2026-12-06: „javaslatok elfogadva”); a terv (md-fájl) jóváhagyása függőben.** A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a korábbi állapotot írják le.

Ez nem kerül PR-ba. A tételek a DCP, az IMF és a kodek-terveket érintik; ahol más projekt kódját érintik, ott csak jelzés, a döntés a tulajdonosé (docs/coordination.md §2.8). Forrás: a 2026-11-29-én feltöltött ST 377-1/-2/-4/-41/-42, 378, 380, 382 és ST 429-2…-20 (gyökér és `smpte/mxf/`).

## 1. Konkrét lelet: a D-Cinema track file írója nem az ST 429-20:2023 szerinti MXF-változatot jelöli

Az ST 429-20:2023 (DCP MXF-megszorítások, az ST 377-1:2019-re) szerint DCP track fájlban:
- a Partition Pack Minor Version = **2** (5.1),
- a Preface Set Version = **258** (0x0102) (5.2.1),
- Filler set nem szerepelhet (5.5), Application Schemes Batch és Is RIP Present nem szerepel (5.2.2), az Index Table Segment hossza 2 bájtos helyi hossz (5.4), az alapértelmezett track-nevek: „Picture”, „Sound”, „Auxiliary Data” (5.12).

A `crates/mxf` írója (`Pattern::DCinema`) minden mintánál Minor Version **3**-at és Preface Version **0x0103**-at (259) ír (`write/mod.rs` a partition pack és a Preface sorában). Ez az ST 377-1:2019 jelzése, nem az ST 429-20-é, vagyis az ST 377:2004-et értő régi kiszolgálók elvben nem kötelesek feldolgozni.
Javaslat (a DCP-export és a DCP-VALIDATION projekt dolga, nem nyúlok hozzá): a `DCinema` mintánál 2 / 258; a `dcp-validate` kapjon új szabályt (`DCP.MXF.002`) a Minor/Version értékekre és a tiltott elemekre. Előbb mérni kell: a DCP-o-matic/libdcp és az ISDCF-teszt Bv2.1 tesztcsomag mit fogad el, hogy ne rontsunk el egy működő kimenetet.

## 2. Mit érint még (táblázat, mi hová kerül)

| Szabvány | Mit hoz | Hely a tervben | Állapot |
|---|---|---|---|
| ST 429-2 (2009, 2011, 2013, 2019, 2020 + Am1) | DCP működési megszorítások (hang: 24 bit, 48/96 kHz, csatornakonfigurációk) | DCP-VALIDATION `DCP.AUD.001` | a kód a 429-2-t már hivatkozza; a kiadások közti változás (2019/2020) ellenőrizendő |
| ST 429-3, -4, -5 | track fájl, J2K, felirat | CINECERT / DCP-VALIDATION | a kód hivatkozza |
| ST 429-6 | titkosítás | CINECERT (titkosítás hatókörön kívül a 2.3 tervben) | – |
| ST 429-7, -8, -9, -16 | CPL, PKL, ASSETMAP, CPL-metaadat | DCP-VALIDATION | a kód hivatkozza |
| ST 429-12 | caption / closed subtitle | CINECERT, feliratok | 2 fájl hivatkozik rá |
| ST 429-13 | további frame rate-ek (ST 428-11) egy DCP-ben | az IAB 96/100/120 fps-éhez is kell (ST 429-18 Táblázat 1 ezeket is felsorolja) | a kód nem hivatkozza; a DCP-export frame rate-listáját ehhez kell mérni |
| ST 429-14 | AuxData track fájl: az IAB DCP-ben ez hordozza | `dcp_out.rs` (IAB AuxData) | 1 fájl hivatkozza |
| ST 429-17 | XML-megszorítások (CPL, PKL, ASSETMAP) | DCP-VALIDATION | a kód nem hivatkozza; az XML-szabályok (karakterkészlet, névterek) ellenőrizendők |
| ST 429-18, -19 (2019, 2023) | IAB track file és csomagolás | PROCODEC-002 10-IAB | **kész**, a `Dcp` és `DcpProfile1` profil ellenőrzi |
| ST 429-20 (2023) | MXF-megszorítások | lásd 1. szakasz | **eltérés** |
| ST 377-1 (2004–2019) | MXF alap | `crates/mxf` | a 2019-es kiadás a 429-20 és a 2067-5 alapja; az ST 377:2004 és a 2019 közti különbség (Version 258/259) a fenti lelet |
| ST 377-2:2019 | KXS (KLV-kiterjesztett szintaxis) | nincs tétel | nem hivatkozza; csak akkor kell, ha IMF/AS-02 kiterjesztett metaadatot olvasunk |
| ST 377-4 (2012, 2021), 377-41 (2021, 2023), 377-42:2021 | MCA címkék, szókincsek | IMF audio (#931/#1011), DCP MCA | a `McaLabel` az ST 377-4-re épül; a 377-41 Content/Use Class és a 377-42 szókincs ellenőrzése a #931/#1011-é |
| ST 378, 380, 382 | OP1a, DMS-1, AES3-leképezés | `crates/mxf` | 378 és 382 hivatkozott; a 380 (DMS-1) nem; a 382:2023 az AES3-mapping új kiadása, a PCM/AES3 export (WP10) ellenőrizze |
| ISO/IEC 14496-12 (ISOBMFF, 2012) | alap a JPEG XS 21122-3 konténerhez, HEIF-hez | JPEG XS tétel (nem most) | nem hivatkozza; ha a JPEG XS döntés megváltozik, innen indul |
| ISO/IEC 21122-5 ed. 3 | JPEG XS referenciaszoftver | orákulum, tilos termékbe | változatlan |
| ISDCF DCP-teszt utasítás, Doc 15 | Bv2.1 teszt, IAB Profile 1 | DCP-VALIDATION, IAB | Doc 15 **kész** (Profile 1) |

## 3. Javasolt következő lépések (egy szál, függőségi sorrendben)

1. **A saját területemen (PROCODEC-002):** 10-IAB-C és -D (kiosztások, zónák, tesztek), a Profile 1 már kész. Nincs jóváhagyásra váró döntés.
2. **Átadás a DCP-export / DCP-VALIDATION projektnek** (jelzés a Gazda issue-ban és a projekt szálában): az 1. szakasz lelete, az ST 429-13 és 429-17 hiánya, a CPL-oldali IAB-jelölés (Doc 15 4. szakasza: `IAB Profile` = `SMPTE-ST-2098-2:2019-P1`, az „IAB” a ContentTitleText-ben; a `dcp_out.rs` ezt már írja).
3. **Átadás a #931/#1011-nek:** az ST 377-41:2023 / -42 szerinti MCA-érték-ellenőrzés és a 382:2023.

## 4. Döntés kell

Jóváhagyod-e, hogy az 1. szakasz leletét (Minor Version 2 / Preface Version 258 a `DCinema` mintánál, új `DCP.MXF.002` szabály) a DCP-export és DCP-VALIDATION projektre bízom, mérés után, és nem a saját szálamban javítom? (A `crates/mxf` DCinema ága az ő területük.)

**Elfogadva 2026-11-29 (István):** az ST 377/429 javaslatok bekerültek a PROCODEC-002 10. munkacsomagjába (átadási tételekként). 10-IAB-C kész (layoutok, 19 zóna).
