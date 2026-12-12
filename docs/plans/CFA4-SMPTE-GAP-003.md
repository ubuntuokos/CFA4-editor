# CFA4 SMPTE hiánypótlási terv, 3. rész (a GAP-001 és GAP-002 után maradt tételek) — FINAL 1.0

2026-12-11 · Állapot: **VÉGLEGES (FINAL 1.0), JÓVÁHAGYVA** (István, 2026-12-11 21:38 UTC: „jóváhagyom és véglegesítsd, véglegesítés után mehet”). Az 5. rész javaslatai mind elfogadva. Előzmény: GAP-001, GAP-002.

**Mi változott az 1. változathoz képest:** átnéztem a **CFA4-SMPTE-GAP-002** tervet (jóváhagyva 2026-12-11, PR #528, „Gazda” issue #529; a `docs/plans/` fájl még nem a `main`-en van). Az 1. változat tételeit a három terv (GAP-001, GAP-002, ez) szerint szétválogattam: ami már le van fedve, kikerült; ami átfed, hivatkozássá vált; csak az maradt, ami sehol nincs. 

## 0. Röviden

1. A GAP-002 a `/home/horvathi/CFA4/SMTP` mappát (SMPTE nyilvános tervezetei, PCD) vizsgálta. A `Szabványok` mappa a **kiadott** SMPTE-gyűjtemény (905 mappa). A két forrás nagyon átfed, ezért az 1. változat 8 csomagjából 4 teljesen vagy részben már jóváhagyott (CLF, HDR dinamikus metaadat, IMF/ADM, ARRI-MXF).
2. **Ütközésmentes maradék: 5 új munkacsomag (SZ-A…SZ-E)** és egy ellenőrzési lista. Ezeket sem a GAP-001, sem a GAP-002 nem tartalmazza.
3. **Információ a GAP-002-nek:** a mappában kiadott PDF van az ST 2094-1/-2/-10/-20/-30/-40-ből, az ST 2067-60-ból és az ST 2067-30-ból (3. rész, „Kiegészítés”).
4. **Döntés kell** (5. rész): a GAP-002 D1 = A szerint ez a szál csak az SG-01, -02, -03, -05, -11 csomagot viszi, ki viszi tehát az újakat?

## 1. Módszer és korlátok

- Felsorolás: a mappa 905 szabványmappája (543 ST, 231 RP, 54 RDD, 60 EG, 17 OV; plusz 66 üres számozott mappa), szabványszám-keresés a hat repóban (zajos, főleg 1–2 jegyű számoknál), ~150 jelölt PDF-jének első oldala (**a cím ellenőrzött**), a kódállapot célzott kereséssel. Tesztet nem futtattam.
- GAP-001 és GAP-002 teljes szövege elolvasva (GAP-002 a PR #528 ágáról).
- Szabványt nem olvastam végig; a becslések [B] (S ≤ 10 óra, M 10–30, L 30–70, XL > 70), minden csomag WP0-val (olvasás, újraméretezés) kezdődik.
- A nyitott PR-ok állapotát nem néztem (GAP-002: 50 nyitott PR, a határ 30, R1.11); indítás előtt friss ellenőrzés kell.

## 2. Mi van már lefedve (nem ismétlem)

| Terület | Hol |
|---|---|
| ST 428/429 D-Cinema család | GAP-001 (SD-01…SD-11) |
| Common LUT Format ST 2136-1; ST 2136-10 | **GAP-002 SG-01, SG-02** |
| Extensible Time Label ST 2120-1/-2, RP 2120-3 | **GAP-002 SG-03** |
| ST 2095-1 rózsaszín zaj, RP 200 | **GAP-002 SG-05** |
| VC-5 (ST 2073, RP 2073-2) megfelelőség | **GAP-002 SG-11** (csak helyben) |
| DPX V2.0 HDR (ST 268-2, RP 268-3) | GAP-002 SG-04 → PROCODEC-002 WP3 |
| Japán DCP-felirat, RP 428-22, RP 428-4, EG 432-2, ST 433 | GAP-002 SG-06 |
| HDR dinamikus metaadat (ST 2094-50/-60, ST 2147, ST 2067-71/-200) | GAP-002 SG-07 (P3, szabadalmi vizsgálat után) |
| IMF: ST 2067-70 (VC-3), RDD 59-1 (DPP ProRes), ST 2067-204 (ADM), ST 2131 | GAP-002 SG-08 (gazda dönt) |
| RDD 55, kameraadatmodell | GAP-002 SG-10; RDD 54/61 (ARRI MXF): PROCODEC-002 11 |
| ST 2140 (DMS-II, C2PA), ST 2067-202 (ISXD), -203 (MGA S-ADM), ST 2116 | GAP-002 SG-09; CINECERT; PROCODEC-002 |
| ST 2110, ST 2059, RP 2110-23, ST 2022-7 | LIVE-STUDIO-001-ST2110 |
| ST 2108-2 (HDR ANC) | DECKLINK-001 F2.2 |
| ST 2124 (JPEG XS MXF), ST 2117/2067-71 (VC-6) | **Tulajdonosi döntés: kimarad** (LIVE-STUDIO D10) |
| ST 2021-4 (BXF), ST 2034-1 (AXF), ST 2123, ST 2126, RP 2129, ST 2139, ST 2022-1 | GAP-002: kívül esik |

## 3. Új munkacsomagok (ami sehol nincs)

Hasznosság: ★★★ nagy, ★★ közepes.

| Csomag | Szabvány(ok) (ellenőrzött cím) | Hiány | Hasznosság | Prio | Méret |
|---|---|---|---|---|---|
| **SZ-A** | **ST 2065-1** ACES2065-1 (AP0), **ST 2065-4:2023** ACES Image Container File Layout; később ST 2065-5:2023 (ACES MXF-ben), ST 2065-2:2020 (APD) | *nincs.* A `spaces.rs`-ben nincs ACES színtér, az `exr.rs` csak említi. Az SG-01 (CLF) a LUT-láncot adja, a színtereket nem. | ★★★ Az ACES a filmes és VFX szállítás színkezelése; EXR-import/export már van (PROCODEC-002 WP3). Az SG-01-re épít, nem ütközik vele. Új színterek: ACES2065-1, ACEScg, ACEScc/ACEScct (AMPAS-dokumentum, nem SMPTE; licenc ellenőrzendő); ST 2065-4 szerinti EXR-profil írása és ellenőrzése. | **P1** (SG-01 után) | M–L |
| **SZ-B** | **ST 12-3:2016** Time Code for High Frame Rate Signals and Formatting in the Ancillary Data Space; **RDD 46:2019** SMPTE Timecode Extensions – Relationships to Higher Rates and Date-Time | *nincs.* A `cfa4_time` ismeri a drop-frame-et, a mezőket, de a 100/120 fps-es HFR időkódot (frame-pair bit, ANC-formázás) nem. Az SG-03 az ST 12 ↔ TLX átalakítást írja, az ST 12-3-at nem. | ★★★ Kis munka, minden idővonal időkódját érinti; az SG-03 és az `anc` F3.1 előfeltétele lehet. | **P1** (az SG-03 előtt vagy vele) | S |
| **SZ-C** | **ST 2052-1:2013** Timed Text Format (SMPTE-TT); **RP 2052-10:2013** Conversion from CEA-608 Data to SMPTE-TT | *részben.* A `captions/ttml.rs` IMSC1/DFXP; SMPTE-TT-bővítmények (`smpte:` névtér, képes felirat, 608-leképezés) nincsenek. Az SG-06 a `dcst.rs`-t érinti, nem a `ttml.rs`-t. | ★★ Észak-amerikai IP-feliratozás; kis bővítés. | **P2** | S–M |
| **SZ-D** | **ST 2016-1:2009** Format for Active Format Description and Bar Data | *részben.* Az `anc` csak a tervben említi az AFD-t. | ★★ Képarány-jelzés SDI/IP/MXF-ben; az `anc` F3.1-hez tartozik (DECKLINK-gazda egyeztetése). | **P2** | S |
| **SZ-E** | **ST 2127-1:2022** Mapping MGA signals into the MXF Constrained GC; **ST 2127-2:2024** Mapping MGA Audio Metadata to ST 2110-41; **ST 377-42:2021** MCA Label Controlled Vocabulary; BWF/ADM fájl (`chna`, `axml`; ITU-R BS.2076, nem SMPTE) | *nincs.* A `wav.rs` ismeri az RF64-et, a `chna`/`axml` darabokat nem; az ST 377-42 szótár hiányzik az MCA-címkékhez. A GAP-002 az ST 2067-203/-204-et és az ST 2131-et más projektekhez/SG-08-hoz rendeli, ezeket nem. | ★★ Objektumalapú hang cseréje (Atmos-master ADM BWF). **Átfed** az SG-08-cal és a CINECERT-tel, ezért csak velük egyeztetve. | **P3** | L |

### Kiegészítés a GAP-002-höz (információ, nem új munka)

- **ST 2094 család:** a mappában kiadott PDF van az **ST 2094-1:2016** (Core Components), **-2:2023** (KLV és MXF-leképezés), **-10:2021** (App #1), **-20:2016**, **-30:2016** és **-40:2020** (App #4, HDR10+) szabványból. A GAP-002 SG-07 a -50/-60-at és a T.35-regisztert említi; indulásakor ezek az alap. A szabadalmi vizsgálat (`docs/patent-review.md`) marad előfeltétel (R3.4).
- **ST 2067-60:2023** (IMF App #6, UHDTV program, AVC) és **ST 2067-30:2013** (App #3): a GAP-002 szerint a SMTP mappában üres README; itt kiadott PDF van. Az SG-08 gazdájának.
- **ARRIRAW natív olvasás:** az **RDD 30:2014** (25 oldal) kifejezetten az ARRIRAW-fájlokat *olvasó* alkalmazások fejlesztését támogatja; az **RDD 31:2014** (deferred demosaicing, log) és az **RDD 51:2020** (HDE) a dekódolás további lépéseit írja le. A `docs/camera-raw.md` az ARRIRAW-ot „nincs publikus specifikáció” soron, `art-cmd` külső folyamattal kezeli, a PROCODEC-002 11 a gazda. **Javaslat a PROCODEC-002 11 gazdájának:** WP0-ként értékelni a natív olvasást (jogi: az RDD-k a szellemi tulajdon kérdéseit a proponensre utalják). Ez a 2026-11-28-i RAW-sorrend módosítása, ezért tulajdonosi döntés (D2).

### Ellenőrzési tételek (P3, igény szerint; WP0 az állapotfelmérés)

| Szabvány | Cím (ellenőrzött) | Megjegyzés |
|---|---|---|
| RDD 32:2017, RDD 25:2014, RDD 26:2015, RDD 39:2016 | XAVC MXF Mapping; AVC MXF Proxies; MXF OP-1b AVC Chunk Audio; MXF OP-1a AVC-ULTRA | A `mxf` README említi az AVC-Intra/ULTRA-t, az XAVC csak MP4-ben van. Kamerás MXF-import. |
| ST 2064-1:2015 | Audio to Video Synchronization Measurement — Fingerprint Generation | QC; a MEDIA-QC-hez. |
| ST 2042-2:2017, RP 2047-1:2023 | VC-2 Level Definitions; VC-2 Mezzanine Level Compression of 1080P | A `dirac` crate szintellenőrzése. |
| ST 2134:2025 | MXF DMS for Compatible Time Labels (DMS-TLC) | Az SG-03 (TLX) MXF-oldala. |
| RDD 18:2021, RDD 56:2021 | Acquisition Metadata Sets for Video Camera Parameters; JPEG 2000 Track File with Time-Synchronous Metadata | Az SG-10 szomszédja. |
| ST 2046-1:2009 | Safe Action and Safe Title Areas | A meglévő biztonsági keret értékeinek egyezése. |

### Szándékosan kimarad
SDI-hardver és jelformázás (ST 259, 292, 424, 425, 2081, 2082, 2048-x, 2091-1), visszavont szabványok (ST 2067-20, ST 2045), szabadalmilag terhelt formátumok (RDD 28/29/60 Dolby Atmos, RDD 33, ST 2101/2106/2109 Dolby E/AC-4 AES3-ban, RDD 34 LLVC, RDD 35 TICO), irodai/infrastruktúra tételek (ST 2102, ST 2071-1, RDD 38, RDD 40), mérés/világítás (RP 2093, ST 2122, RP 2054), EG/OV dokumentumok (információs). A GAP-002 kizárásaival nincs ellentmondás.

## 4. Sorrend, megvalósítás, kockázat

- **Sorrend:** SZ-B (S) → SZ-A (az SG-01 után) → SZ-C, SZ-D → SZ-E csak a gazdákkal egyeztetve.
- **Közös szabályok:** szabványszöveg nem kerül a nyilvános repóba, szakaszszámos hivatkozás, clean-room; `Result`, nincs `unwrap`; idő `Tick`; új felület Qt6; fordítás `i18n/*.tsv`; minden funkció parancs; egy csomag = egy PR, friss `main`-ből, `Munkamenet:` sorral, zöld kapukkal; kész PR Ready for review és „Gazda: …” issue; kockázatos PR-on CodeRabbit (`crates/color`, `crates/mxf`); egyszerre legfeljebb két saját PR.
- **Átvételi feltétel röviden:** SZ-A: ACES2065-1/ACEScg oda-vissza hiba ≤ 1e-4, az EXR-profil ellenőrzője elfogadja a szabályosat és elutasítja a hibásat. SZ-B: 24 órás körbejárás minden támogatott képfrekvencián, drop-frame regresszió nélkül. SZ-C: oda-vissza teszt, a meglévő IMSC1-fájlok változatlanok. SZ-D: minden AFD-kód oda-vissza, ellenséges teszt. SZ-E: ADM-fájl oda-vissza, külső orákulum elfogadja.
- **Kockázatok:** (1) átfedés az SG-01/-03/-08/-10, a CINECERT, a DECKLINK és a PROCODEC-002 területével: SZ-A, SZ-B, SZ-E-nél egyeztetés (R1.3, R1.4); (2) szabadalom/licenc (ACEScc/cct, ADM, ARRI RDD): WP0-ban; (3) PR-limit: 50 nyitott PR, új témát csak tulajdonosi kérésre indítok (R1.11); (4) a GAP-002 még nincs a `main`-en (PR #528), a hivatkozások a beolvasztásától függnek; (5) a kódkeresés zajos, a P3 tételek állapotát WP0 igazolja.

## 5. Döntések (tulajdonosi)

- **D1 – Végrehajtó.** A GAP-002 D1 = A szerint ez a szál az SG-01, -02, -03, -05, -11 csomagot viszi. Ki viszi az új SZ-A…SZ-D csomagot? *Javaslat:* ez a szál (a `crates/color`, `crates/time`, `crates/captions` területén az SG-01/-03 mellett halad); az SZ-E és a „Kiegészítés” tételei javaslatként mennek a gazdáknak („Gazda: SZ-x átfedés” issue).
- **D2 – ARRIRAW natív olvasás.** Átadjam a PROCODEC-002 11 gazdájának WP0-javaslatként (a RAW-sorrend módosítása)? *Javaslat:* igen, csak WP0-ig.
- **D3 – Szabványok tárolása.** Egyezik a GAP-002 D4-gyel (nyitott): a szükséges kiadott PDF-ek a CFA4-private `standards/smpte/` mappába kerüljenek-e? *Javaslat:* igen, ugyanazzal a döntéssel.
- **D4 – Indulás.** SZ-B az SG-03-mal együtt, SZ-A az SG-01 után.

## Döntések

- **2026-12-11, István:** a terv jóváhagyva, a javaslatok szerint: D1 = ez a szál viszi az SZ-A…SZ-D csomagot (az SZ-E és a Kiegészítés tételei javaslatként a gazdáknak), D2 = ARRIRAW csak WP0-javaslatként a PROCODEC-002 11 gazdájának, D3 = a PDF-ek a GAP-002 D4 döntésével együtt kezelendők, D4 = SZ-B az SG-03-mal, SZ-A az SG-01 után. A fejlesztés a véglegesítés után indulhat; a jóváhagyás egyben a PR-ok kérése (R1.11).

Munkamenet: https://claude.ai/code/session_01NntqCJ5A7qNG1m6PtmhGbt
