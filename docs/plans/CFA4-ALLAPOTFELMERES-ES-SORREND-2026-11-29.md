# Tervek állapotfelmérése, hiánylista és függőségi sorrend (jóváhagyásra)

> **Elsőbbség:** az állapotadatok tekintetében a 2026-12-06-i hiánylisták ([CFA4-EDITOR-HIANYLISTA-2026-12-06.md](CFA4-EDITOR-HIANYLISTA-2026-12-06.md)) a mérvadók; ez a 2026-11-29-i sorrend a régi tároló állapotára épült, a legutolsó kód-állapotot nem tükrözi. A sorrend és a függőségi elemzés tartalmilag érvényben marad. (CFA4-PLANS-DUPLIKACIO-001, 3. fejezet, István jóváhagyta 2026-12-19)

> **Állapot: VÉGLEGES, jóváhagyta István 2026-12-06** (kifejezett jóváhagyás: „jóváhagyom, véglegesítsd”). A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a jóváhagyás előtti állapotot írják le (R1.14a).

Ez nem kerül PR-ba. Állapot: **TERVEZET, István jóváhagyására vár** (2026-11-29). A jóváhagyás után a koordinátor az 7. rész alapján osztja ki a szálakat; a fejlesztés (kód, PR) addig nem indul (docs/coordination.md §2.10).
Alap: `main` @ `dfe36032` (2026-11-29 17:44 UTC), nyitott PR-ok és issue-k a GitHubról (2026-11-29 20:30 UTC), a projektfájlok `plan-proposals/` mappája és a `docs/plans/CFA4-PROCODEC-002-2026-11-11.md`.

Jelölés: **[E]** a kódban vagy a GitHubon most ellenőriztem; **[T]** a jóváhagyott terv szövegéből vettem át, nem ellenőriztem újra; **[B]** saját becslés, nem mérés. Méretek: S ≤ 10 óra, M 10–30 óra, L 30–70 óra [B].

---

## 0. Röviden

1. **A mozis/DCP-oldali jóváhagyott tervekből (ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001) a kódban még semmi nincs** [E]. Se RDD 52 profil, se `ClosedSubtitle` fajta, se `ContentAuthenticator`/`ForensicMarkFlagList`, se `DCP.PLAY.*`, se jelnyelvi/HDR jelölés. Ez a fő hátralék: 12 csomag (ISDCF-01…12).
2. **Kész vagy PR-ban kész:** a PROCODEC-002 nagy része (WP0, 1a/1b, WP3-ból EXR és DPX-export, WP4 HTJ2K és IMF HTJ2K-profilok, WP6 interlace-es ProRes, WP7 DNxHD, 11.1 RAW-protokoll), valamint az ST 2098 IAB munka (#2144, 10-IAB-A…D) [E]. Beolvasztásra vár: #2144, #2147, #2011, #2023.
3. **A legnagyobb új kockázat az ütközés a SMPTE-GAP-001 tervvel** (jóváhagyva ma, külön projekt, #2139/#2150): ugyanazokat a fájlokat érinti (`dcp-validate`, `dcp/cpl.rs`, `export/dcp_out.rs`, `mxf`), és három csomagja szó szerint átfed az ISDCF-csomagokkal (SD-05 ↔ ISDCF-02/03, SD-01 ↔ ISDCF-01/05, SD-08 ↔ ISDCF-11). Egy közös sor kell, különben két szál ugyanazon a fájlon dolgozik (3. és 6. rész).
4. **A jóváhagyott tervek nagy része nincs a `main`-en**, csak a projektfájlokban (`docs/plans/`-ban nincs ISDCF-, DCSS-, ST430-, PLAYOUT-, ETSI-, GDC- és mxf-st429-fájl) [E]. VISION 2.6 és §2.11 szerint a tervnek a repóban kell lennie; ez egy dokumentációs PR (4. rész, 1. pont).
5. **Blokkolt (külső ok):** BRAW (fejlesztői SDK fejlécek), valódi R3D és Bv2.1/KDM/IAB/DTS-UHD minták, Sony/Canon/ARRI SDK, JPEG XS szövegek, FFV1 átfedés-döntés (5. rész).
6. **Javasolt sorrend:** egy szál egy területen; három független sáv (mozi-validálás, RAW, kodekek) párhuzamosan mehet, mert nem osztoznak fájlon; a mozi-sávon belül szigorú sor (6. rész). A PR-ok sorba állnak, a gazda olvasztja be (István 2026-11-28 és -29), a 30-as PR-korlát (166 nyitott PR) ezt nem akasztja meg.

---

## 1. Mit olvastam, mit nem

- **Végigolvastam:** a PROCODEC-002 teljes szövegét; az `isdcf-dokumentumok`, `dcss-1-5-1-osszevetes`, `dci-fips-140-3`, `st430-kdm-szabvanyok`, `dcp-lejatszhatosag-bizonyitas`, `procodec-raw-sorrend`, `st2098-iab`, `etsi-ts103491`, `cinepedia-hivatkozasok`, `mxf-st429-szabvanyok` md-fájlokat; a `gdc-kezikonyvek` első felét; az SMPTE-GAP-001 tervet (a #2139 ágáról) és a #2141/#2142/#2145/#2146/#2148 issue-kat.
- **Kódban ellenőriztem** célzott kereséssel (nem futtattam teszteket, nem fordítottam): a `dcp-validate`, `dcp`, `mxf`, `iab`, `rawadapter`, `ffv1`, `h264enc`, `hevc`, `export`, `isobmff` crate-ek releváns részeit, a `docs/camera-raw.md`-t és a `docs/codec-parity.md` sorait.
- **Nem néztem meg:** a nyitott PR-ok CI-állapotát és ütközéseit (csak a GitHub `mergeable_state` mezőjét), a #931/#1011 (IMF csomag) állapotát, a CINECERT-terv sorait, a `docs/gaps.md`-t. Ezeknél „nem ellenőriztem” áll.

---

## 2. Állapot tervenként

### 2.1 CFA4-PROCODEC-002 (professzionális kodekterv v2)

| Csomag | Kész a `main`-en [T, a „Véglesítés” szakasz + [E] ahol jelölve] | PR-ban | Javítandó / kiegészítendő | Hátra |
|---|---|---|---|---|
| A, 0, 11.0 | kész | – | – | – |
| 1a, 1b | kész | – | – | – |
| 2 FFV1 | csak dekóder [E: `crates/ffv1/src` decoder, nincs encoder] | – | – | v3 kódoló, Matroska, MXF (RDD 48). **Blokkolt:** §2.8 átfedés-döntés (CODEC-BACKLOG K1); a `coordination-log.md`-ben nincs erről sor [E] |
| 3 DPX/EXR | EXR (PIZ, időkód), DPX (időkód, fps, 10/12/16 bit export) | – | – | Cineon: nincs automatikus konverzió, a klip színtér-címkéje „Cineon log” (S). DPX hiányzó képkocka: a `sequence.rs` a legközelebbi korábbi képet mutatja [E], a jóváhagyott „N hiányzó képkocka” figyelmeztetés a médiabrowserben/projektben nincs ellenőrizve (S) |
| 4 J2K | HTJ2K kódolás, IMF App 2E HTJ2K-profilok (#1690), SigProp/MagRef (#1741) | – | – | Sebességküszöbök mérése a referenciagépen (2K ≤ 0,4 s, 4K ≤ 1,5 s/kocka) [nem ellenőriztem, kész-e]; a Photon-os külső Rsiz/Ccap15-ellenőrzés (opcionális, jóváhagyva) |
| 5a DCP | export és IAB kész | – | – | Interop export, 7.1/SMPTE kiosztás, SMPTE-feliratok, preflight: a DCP-VALIDATION és a SMPTE-GAP csomagjaival **átfed** (3. rész) |
| 5b IMF | track file és csomag a #931/#1011 projekté | – | – | itt nincs teendő |
| 6 ProRes | interlace-es kódolás kész | – | – | profilhoz illő kvantálási mátrixok (saját mátrix és metrika kell, tiszta szoba), RDO-mód, export-UI (#342), „adattartomány” attribútum a kamerás S-Log3 ProRes-hez (S) |
| 7 DNx | DNxHD CID-ek, interlace-profilok (#1373, #1685) | – | – | OP-Atom/MOV külön validálás, szintetikus fixture-ök az oracle nélküli CID-ekhez (S–M) |
| 8 H.264 pro kódolás | **nincs** [E: a `h264enc` README szerint 8 bit 4:2:0, egy referencia, nincs B, nincs interlace, nincs 4:2:2] | – | – | High 10 → High 4:2:2 → interlace → AVC-Intra → HRD/SEI → hardveres út (L, 70–130 óra [T]). Nincs nyitott PR, szabad |
| 9 HEVC | Main/Main10 kódoló I/P, dekóder 4:4:4 12 bit | **#2049 B-képek** (másik projekt, terv: #2043) | – | SAO, 2-pass, 4:2:2 kódolás, RExt dekódolási eszközök: **csak a #2049 beolvadása után**, mert ugyanaz a `crates/hevc/src/encode` |
| 10 Hang/TC/felirat | MXF hang, IAB | #2144 (10-IAB A–D) | Az ST 337/436 felismerés és az AC-3 export állapota részben megvan a kódban [E: `export/mxf_out.rs`, `engine/captions.rs` említi]; pontos állapot a szál első lépése | AC-3/E-AC-3 export a broadcast presetekhez (#119), nem PCM AES3 felismerés, ST 436 ANC-olvasás, ST 2116 Serial ADM jelzés, hangszinkron-ellenőrzés |
| 10-IAB | kész PR-ban | **#2144** (A: szabványalap, B: `conformance`, C: 9.1OH/11.1HT/13.1HT/15.1HT kiosztások és 19 zóna, D: Annex A tesztek; 29/29 teszt a PR szerint [T]) | A `DCP.IAB.001` bekötése a conformance modulra a DCP-VALIDATION dolga | 96 kHz-es DLC Rice-olvasat: valódi minta kell; SMPTE-hibabejelentés István dolga |
| 11.1 | **kész**: `crates/rawadapter` a `main`-en (#2027 beolvadt 2026-11-29) [E] | #2007 üres duplikátum [E: 0 változás] | A #2007 lezárható (kiváltotta a #2027) | – |
| 11.2 REDline | – | **#2011** (`cfa4-redline`), **#2023** (engine-parancsok, #2011-re épül) | A `--printMeta` elrendezés valódi R3D klip nélkül ellenőrizetlen; a referenciagépi futtatás (CPU-determinizmus, EXR-elrendezés) hátra | `art-cmd` import (8–15 óra [T]); Sony X-OCN/VENICE/BURANO/FX5 metaadat-olvasó (10–20 óra [T]); a #2011/#2023 beolvasztása |
| 11.2 BRAW | – | – | – | **Blokkolt:** a fejlesztői SDK `Include/` fejlécei hiányoznak (a feltöltött „2.tar” bájtra azonos a régivel) [T, memória]. Fejléc nélkül csak váz írható; IID-ket találgatni nem szabad |
| 11.3 | – | – | – | debayer/WB/exposure/log beállítások, ST 2115/2113 UL-leképezés az MXF-ben (4–8 óra [T]) |
| 11.4 | ProRes RAW natív dekóder **kihagyva** (tiszta szoba) | – | A `docs/camera-raw.md` „Order” szakasza még a régi sorrendet és a ProRes RAW-t mutatja [E] | A RAW-sorrend md (2026-11-28) jóváhagyása nincs rögzítve; ha István jóváhagyja, a `camera-raw.md` és a terv szövege módosul (S, doksi) |
| 12 | – | – | – | presetek, UI, QC, doksi; utolsó, az összes többi után (M–L) |
| DTS-UHD (ETSI TS 103 491) | **nincs** [E: nincs `dtsx`/`udts`/szinkronszó a crate-ekben] | – | A jóváhagyott „A” szövegjavítások nincsenek a terveken: SMART-CUT R2 120. sor (DTS-UHD nem „nincs specifikálva”), `codec-parity.md`/`gaps.md` G10 új sor, `patent-review.md` sor | B szint: `isobmff` `dtsx`/`dtsy`+`udts`, `mpegts` descriptor (0x7F/0x21), `smart-edit` hangindex szinkron keretre, CRC-ellenőrzés (15–25 óra [T]). C szint (natív ACE dekóder) **nem most** |
| Cinepedia-tételek | doksi | **#2147** (csak md) | A CINECERT 2.3 Doc 1/2 tényhiba (249., 301., 520. sor) a CINECERT-szál dolga (#2146) | – |
| ST 377/429 átadások | – | részben a #2144 szövegében | ST 429-20 lelet: a `mxf/src/write/mod.rs` 1885. sora a DCinema mintánál is `0x0103`-at ír [E], az ST 429-20 szerint 258 (`0x0102`) kell | átadva a DCP-VALIDATION/SMPTE-GAP SD-03-nak (mérés után) |

### 2.2 CFA4-ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001

Jóváhagyva 2026-11-29 19:36–19:55. **Kód: 0 / 12 csomag** [E]. A DCSS, FIPS és ST 430 tételei az ISDCF-01/03/04/08/12 csomagokba olvadtak, új csomag nincs.

| Csomag | Tartalom röviden | Terület | Függ | Méret [B] | Mi van már a kódban [E] |
|---|---|---|---|---|---|
| ISDCF-01 | `rdd52-bv2.1` profil; DCSS J2K szigorítások (TLM `FAIL`, POC/RGN/PPM/PPT); MIC/TrackFileID/SequenceNumber jelenlét; Hash/KeyId; ≥ 1 s; 289/307 Mbit/s; profilfüggő guard bit | `dcp-validate` | – | L | nincs profil; a TLM hiánya `WARNING`; 96 kHz elfogadott (`audio.rs:98`) |
| ISDCF-02 | `ClosedSubtitle` önálló CPL-fajta, `MainCaption` tiltás, sávszabályok | `dcp`, `dcp-validate` | 01 | S | nincs `ClosedSubtitle` sehol a kódban |
| ISDCF-03 | felirat-szabályok (RDD 52 7.2/10.4, Doc 9/10, PNG-felbontás, OpenType, 3 sor) | `dcp-validate` | 02 | M | – |
| ISDCF-04 | regiszterek, RFC 5646/4647, DCNC↔BCP 47, `CCAP/OCAP/OPNCAP` egységesítés, CPL-metaadat elsőbbsége | `dcp`, `cinema-pkg`, `dcp-validate` | – | M | a `dcp::isdcf` csak `CCAP`-ot ismer [E] |
| ISDCF-05 | MCA és hang: `cfa4-mxf` közzéteszi az MCA-t; hangszabályok; `DCP.AUD.001` MCA-ra | `mxf` (olvasó), `dcp-validate` | 01 | M | MCA nincs beolvasva |
| ISDCF-06 | export Bv2.1-konform, Full konténer megtagadása | `export`, `engine` | 01, 05 | M | az export írja az `Application` metaadatot [E] |
| ISDCF-07 | meghajtó (Doc 3), Doc 14 figyelmeztetés, Doc 12 ingest | `cinema-pkg`, `engine` | – | M | `drive.rs` részleges |
| ISDCF-08 | KDM-osztályozás, ForensicMarkFlagList, ContentAuthenticator, IssueDate szerinti láncérvényesség, FLM-X olvasás, FIPS 3 pont, `DCP.KDM.*` | `dcp`, `dcp-validate`, `dcpomatic` | – | L | `signatures.rs:112` még `SystemTime::now`-t használ [E] |
| ISDCF-09 | Leq(m10), alapból kikapcsolva | `audio-dsp`, `dcp-validate` | 05 | M | – (az M-súlyozás ISO-szövege hiányzik) |
| ISDCF-10 | jelnyelvi videó: felismerés, majd írás (VP9, 15. csatorna) | `dcp-validate`, `export`, `route` | 05 | L | – |
| ISDCF-11 | HDR DCP (ST 2084 UL, `HDR-Metadata`), HFR, P-HFR csak felismerés | `dcp-validate`, `export`, `color` | 01 | M | – |
| ISDCF-12 | lejátszás-ellenőrzés `DCP.PLAY.*` L1–L8, parancs és GUI, bizonyíték-jelentés, ST 430-12 összevetés | `dcp-validate`, `cli`, GUI | 01, 05, 08 (L2) | L | – |

### 2.3 Az érintett nyitott PR-ok (2026-11-29, 20:30 UTC) [E]

| PR | Mi | Állapot | Teendő |
|---|---|---|---|
| #2144 | PROCODEC-002 10-IAB A–D | Ready, nem draft, mergeable `unknown` | beolvasztás (Gazda #2145) |
| #2147 | Cinepedia-tételek a PROCODEC-002 szövegében | Ready | beolvasztás (Gazda #2148) |
| #2011 | 11.2 REDline import | Ready, `unknown` | beolvasztás (Gazda #2008) |
| #2023 | 11.2 engine-parancsok | Ready, #2011-re épül | a #2011 után (Gazda #2008) |
| #2007 | 11.1 protokoll | **0 változás**, a #2027 már bevitte | lezárás kiváltottként; a #2008 issue szövege frissítendő |
| #2139 | SMPTE-GAP-001 terv (docs) | Ready (Gazda #2140) | beolvasztás; ettől függ a SMPTE-GAP csomagok indulása |
| #2150 | SD-04 sztereó 3D DCP | Ready, `blocked` | `crates/dcp-validate/tests`, `export/dcp_out.rs`, `mxf/write` érintett: a mozi-sorban az ISDCF előtt kell beolvadnia |
| #1173 | DCPOMATIC draft | draft | nem olvasztható, fázisonként újra (nem ez a projekt) |

---

## 3. Ütközések és tulajdonosi döntések (§2.8)

A következők nem döntésem, csak jelzés. Javaslatom mindegyiknél.

| # | Ütközés | Érintett fájlok | Javaslat |
|---|---|---|---|
| Ü1 | **SD-05 (zárt felirat írás/olvasás, SMPTE-GAP) ↔ ISDCF-02/03** | `dcp/src/cpl.rs`, `dcp-validate/src/subtitles.rs`, `export/dcp_out.rs` | Az ISDCF-02 (olvasó + `ClosedSubtitle` fajta + validálás) menjen előbb; az SD-05 írás/export erre épül. Egy szál, egymás után |
| Ü2 | **SD-01 (kiadás-hivatkozás minden `DCP.*` szabályon) ↔ ISDCF-01/05** | `dcp-validate/src/rules.rs`, `profile.rs`, `audio.rs` | Az SD-01 menjen az ISDCF-01 elé: az új szabályok már a kiadás-hivatkozással születnek, nincs utólagos átírás |
| Ü3 | **SD-03 (ST 429-20: Minor 2 / Version 258, `DCP.MXF.002`) ↔ ISDCF-05 (MCA az `mxf` olvasóban)** | `mxf/src/write/`, `mxf` olvasó | Különböző fájlok, de egy crate: az ISDCF-05 után az SD-03, **mérés előbb** (libdcp/asdcp mit fogad el) |
| Ü4 | **SD-08 (HFR export) ↔ ISDCF-11 (HDR/HFR jelölés, edit rate-ek) ↔ Cinepedia 3. tétel** | `export/dcp_out.rs`, `dcp-validate/media.rs` | ISDCF-11 először (jelölés, ellenőrzés), SD-08 export utána, egy szál |
| Ü5 | **SD-04 (#2150) ↔ ISDCF-01 (3D 48 fps), ISDCF-06** | `export/dcp_out.rs`, `mxf/write` | #2150 előbb olvadjon be, utána ISDCF-06 |
| Ü6 | **SD-07 (titkosított track file írása) ↔ ISDCF-08, ISDCF-12 L2 és a DCPOMATIC D4 sorrend** | `mxf/crypt.rs`, `dcpomatic`, `dcp/kdm.rs` | SD-07 marad a saját ütemén (G2, DCPOMATIC D4: előbb DCP-o-matic). Az ISDCF-08 csak olvasó/ellenőrző oldal, nem ír titkosítást: nincs fájlütközés az `mxf/crypt.rs`-sel |
| Ü7 | **ISDCF-08 `dcpomatic` védelem (Interop CPL + DCI-forma = hiba) ↔ DCPOMATIC-projekt** | `crates/dcpomatic/src/kdm.rs` | Ezt a kis módosítást a DCPOMATIC-projekt végezze (vagy az ő jóváhagyásukkal), a `dcpomatic` az ő crate-jük |
| Ü8 | **Ki végzi a `dcp-validate` munkát: DCP-VALIDATION projekt (SD-01…03 nála maradt, #2141 még nyitott), PROCODEC (ISDCF-01…12), SMPTE-GAP (SD-04…)** | `crates/dcp-validate` | Egy sor, két végrehajtó legfeljebb felváltva; **egyszerre egy nyitott PR érintse a `crates/dcp-validate`-ot**, projekttől függetlenül. Döntés kell: ki viszi az ISDCF-01…12-t. Javaslat: a PROCODEC-oldali szál (István jóváhagyott terve), az SD-01…03 a DCP-VALIDATION szálé, a sorrendet a 6. rész rögzíti |
| Ü9 | **FFV1 (CODEC-BACKLOG K1)** | `crates/ffv1`, `matroska`, `mxf` | Még nincs rögzített döntés [E]. Javaslat: a PROCODEC-002 viszi (a terv szerint „semmi nem kerül külön projektbe”), de csak az mxf-sor után a MXF/RDD 48 rész |
| Ü10 | **HEVC B-képek (#2049, saját terv #2043) ↔ PROCODEC-002 WP9** | `crates/hevc/src/encode` | A #2049 marad a HEVC-ENC-BFRAMES projekté; a WP9 többi része utána, azonos crate-ben, sorban |
| Ü11 | **DTS-UHD B szint (`isobmff`, `mpegts`, `smart-edit`)** — ezek más projektek (SMART-CUT, SCE-001) crate-jei, pl. #2063 `mpegts_profile` | `isobmff`, `mpegts`, `smart-edit` | Sorban állás: a konkrét ütközést a friss `main`-en kell nézni induláskor |

---

## 4. Javítandó (hibák és eltérések a meglévő kódban, dokumentumban)

**Kód** (mind [E], mind a jóváhagyott csomagokba beosztva):

1. `dcp-validate/src/signatures.rs:112`: a tanúsítványlánc érvényessége „most” (`SystemTime::now`), nem a CPL/PKL `IssueDate`-jén. Régi, lejárt tanúsítvánnyal aláírt DCP-nél téves `FAIL` lehet. → ISDCF-08, István döntése: IssueDate az alap, a „most” csak jelző.
2. `dcp-validate/src/codestream.rs`: a guard bit és a kvantálás stílusa minden profilban `FAIL`, pedig a DCSS nem írja elő (csak az RDD 52). → ISDCF-01, profilfüggő.
3. A TLM hiánya `WARNING`, a DCSS/RDD 52 „shall”. 4K POC csak figyelmeztetés, RGN/PPM/PPT nincs ellenőrizve. → ISDCF-01.
4. `dcp-validate/src/audio.rs:98`: 96 kHz minden profilban elfogadott, a Bv2.1 48 kHz. → ISDCF-01 (profilfüggő).
5. `mxf/src/write/mod.rs:1885`: a DCinema minta is `0x0103` Preface verziót ír; az ST 429-20 szerint 258 és Minor 2. → SD-03, mérés után.
6. Titkosított track fájlnál a MIC/TrackFileID/SequenceNumber jelenléte nincs ellenőrizve, pedig hiányában a szerver megtagadja a lejátszást. → ISDCF-01, legnagyobb gyakorlati kockázat.
7. A `dcp` és a `cinema-pkg` más-más felirat-jelölést fogad el (`CCAP` vs `CCAP/OCAP/OPNCAP`). → ISDCF-04.
8. A `dcpomatic` burkoló Interop CPL-hez is készíthet DCI-formájú (ContentAuthenticator-os) KDM-et. → Ü7.
9. `iab` kiadott szabványtól eltérő tervezet-többlet (29.97/59.94, FrameSequence): a #2144 kezeli; a DCP/IMF kimenetben tiltott. A `DCP.IAB.001` még a régi, szűk ellenőrzést végzi.

**Dokumentumok:**

10. `docs/camera-raw.md` „Order”: ProRes RAW az első, a REDline/`art-cmd` második, BRAW a 11.1 után. A 2026-11-28-i RAW-sorrend md szerint a ProRes RAW natív dekóder kimarad. A jóváhagyás nincs rögzítve; jóváhagyás után frissítendő.
11. PROCODEC-002 „Kapuk” és „Véglesítés” szakasz: a WP-állapot (3., 4., 6., 7.) friss, de a 8. és 9. nincs benne, és a DTS-UHD B szint, az ISDCF-hivatkozások és a 11.1/11.2 állapot hiányzik.
12. CINECERT 2.3: „ISDCF Doc 2 = névadás” tényhiba (249., 301., 520. sor); a WP04 gate szövege a lejátszás-ellenőrzés szerint módosul (külső gépes próba opcionális). Mindkettő a CINECERT-szál dolga (#2146), jóváhagyott.
13. SMART-CUT R2 (120. sor), `codec-parity.md`/`gaps.md` G10, `patent-review.md`: DTS-UHD (jóváhagyott „A” szint).
14. A jóváhagyott md-tervek nincsenek a `main`-en (lásd 0. rész, 4. pont): ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001, ETSI TS 103 491, mxf-st429, gdc-kezikonyvek, procodec-raw-sorrend.

**Folyamat:**

15. A PR-korlát: 166 nyitott PR a 30-as határ ellen. István 2026-11-28 és -29-i döntése szerint a PR-ok sorba állnak, ez nem akadály; a koordinátor ezt rögzítse a szálaknak.
16. Dev-környezet: a validáláshoz külső oracle kell (OpenJPEG `opj_decompress`, OpenJPH, `dcpverify`, `asdcp-info`); ebben a konténerben `opj_decompress` és `ojph_expand` **nincs** telepítve [E]. Az ISDCF-12 L3 és a kereszt-ellenőrzések szálának saját környezetet kell építenie.

---

## 5. Blokkolt tételek (és mi nem blokkolja a többit)

| Tétel | Mi hiányzik | Ki intézi | Mit lehet közben csinálni |
|---|---|---|---|
| BRAW adapter | Blackmagic RAW fejlesztői SDK `Include/` (BlackmagicRawAPI.h, Dispatch) | István | adapter-váz mock mellett; **nem** találgatni IID-ket |
| R3D valódi mintaklip | RED mintaklip (normál, NE, Broadcast, 179,82/239,76 fps) | István | #2011/#2023 beolvasztása, mock-alapú tesztek |
| Sony X-OCN/Sony RAW | SDK (psg-biz-alliance-agrmnt@sony.com), FX5 „H” család kérdése | István | csak metaadat-olvasó nyilvános MXF/XML mezőkből |
| Canon Cinema RAW Light | SDK-regisztráció nem működik | István | csak metaadat/proxy |
| ARRI Image SDK | licenc | István | `art-cmd` import SDK nélkül |
| JPEG XS | teljes 21122-1:2024 és 21122-2 A melléklete; licenc/szabadalom | István | semmi; „nem most” |
| Valódi Bv2.1 DCP (2K/4K, titkosított), KDM-ek valódi kulccsal, PNG+szöveges feliratos csomag | minták | István, „ha a fejlesztés odaér” | a csomagok kódja és a szintetikus tesztek elkészülnek, a mintás ellenőrzés később kapcsolódik be (DCSS151 7. rész) |
| Valódi IAB minta (96 kHz DLC) | minta | István | a Rice-olvasat kérdése nyitva marad; SMPTE-hibabejelentés az ő döntése |
| DTS-UHD | valódi minta, ETSI TS 103 584 (renderer), TS 102 114 (XLL), DTS/Xperi licenc | István | csak B szint (felismerés/átengedés) |
| ISDCF-04 | az ISDCF nyelvkód-regiszter gépi forrása | a szál első lépése | az oldal „JSON Feed” hivatkozásának felkutatása |
| ISDCF-09 | az M-súlyozást rögzítő ISO-szabvány szövege | István | a mérés a szabvány görbéjével, nem a cikk ábrájából: a csomag e nélkül nem fejezhető be |
| ST 430-2 2006→2017 különbséglista | nincs elvégezve | a szál (ISDCF-08/12 mellé) | – |
| FFV1 | §2.8 döntés (Ü9) | István + gazda | – |
| IMF Photon-ellenőrzés | Photon licenc | István | opcionális |
| ST 428-24 mintafájlok | licenc (SMPTE-GAP SD-10) | SMPTE-GAP szál | – |

**Nem blokkolják a többit:** a minták hiánya egyik csomagot sem állítja meg; a RAW, a kodek- és a mozi-sáv egymástól független.

---

## 6. Függőségi sorrend

Elv: egyszerre egy szál egy területen; egy nyitott PR érintsen egy fájlterületet; az egymásra épülő PR-ok sorba állnak (István 2026-11-14, -28, -29).

### 6.1 Először a nyitott PR-ok (nincs új kód, csak beolvasztás)

`#2139` (SMPTE-GAP terv) → `#2144`, `#2147` → `#2011` → `#2023` → `#2150` (SD-04). A #2007-et zárni. Ezekre épül minden, ami lent jön.

### 6.2 Három független sáv (külön crate-ek, párhuzamosan mehetnek)

**Sáv M – mozi és validálás** (`dcp-validate`, `dcp`, `cinema-pkg`, `mxf`, `export/dcp_*`, `dcpomatic`-védelem). Szigorú sor, egy PR egyszerre:

```
SD-01 → ISDCF-01 → ISDCF-02 → ISDCF-03 → SD-02 → ISDCF-05 → SD-03 → ISDCF-04
  → ISDCF-06 → ISDCF-07 → ISDCF-08 → ISDCF-09 → ISDCF-11 (+SD-08) → SD-05 (írás) → ISDCF-10 → ISDCF-12
```

Indoklás: az SD-01 előbb, hogy az új szabályok kiadás-hivatkozással szülessenek (Ü2). Az ISDCF-02 előbb az SD-05-nél (Ü1). Az ISDCF-05 az MCA-olvasót adja, amire az ISDCF-06, -10, -12 épül. Az SD-03 az ISDCF-05 után és méréssel (Ü3). Az ISDCF-06 a #2150 után (Ü5). Az ISDCF-12 a végén, mert minden korábbi szabályt hív. Az SD-06, SD-07, SD-09, SD-10, SD-11 a SMPTE-GAP saját ütemén, de a sorba illesztve: ugyanazon fájlokon nem párhuzamosan.
Az IAB-oldali átadás (`DCP.IAB.001` a conformance modulra) az ISDCF-05-tel együtt/után, mert mindkettő a hangszabályokat érinti.

**Sáv R – kamera-RAW** (`rawadapter`, `redline`, új `artcmd`, `engine/raw*`, Sony-metaadat):
`#2011 → #2023` (beolvasztás) → `art-cmd` import (új crate, hasonló a redline-hoz; az engine-regisztráció a #2023 után) → Sony/VENICE/BURANO/FX5 metaadat-olvasó (az `mxf` olvasót használja: az ISDCF-05 után vagy külön fájlban egyeztetve) → 11.3 beállítások és ST 2115/2113 leképezés → BRAW (csak ha megjön az SDK).

**Sáv K – kodekek** (különálló L0 crate-ek, nincs közös fájl a M sávval):
1. WP3 kis tételei (Cineon-címke, DPX hiányzó képkocka figyelmeztetés) — `crates/media`. S, bármikor.
2. WP6 kvantálási mátrixok → WP7 maradék (OP-Atom, fixture) — `prores`, `dnx`. Egymás után, egy szál.
3. **WP8 H.264 pro kódolás** — `h264enc`, `h264`: High 10 → High 4:2:2 → interlace (PAFF, majd MBAFF) → AVC-Intra → HRD/SEI → hardveres út. Önálló szál, mert a legnagyobb szabad tétel (L).
4. WP9 HEVC — a #2049 beolvadása után: SAO → 2-pass/VBV → 4:2:2 kódolás → RExt dekóder (sorban, azonos crate).
5. WP2 FFV1 — a §2.8 döntés (Ü9) után; a kódoló önálló crate, az MXF/RDD 48 rész az M sáv `mxf` után.

### 6.3 Utána (az M és K sáv megfelelő pontja után)

- WP10 (AC-3 export, nem PCM AES3 és ST 436 felismerés, timecode): `export`, `mxf`, `captions`: az M sáv ISDCF-06/-07 után.
- DTS-UHD B szint: az `isobmff`/`mpegts`/`smart-edit` jelenlegi PR-jai után; előtte az „A” szövegjavítások (13. pont a 4. részben), amelyek csak doksik.
- WP12 (presetek, UI, QC): az összes többi után; G9 kiadási audit.
- WP4 mérések (sebességküszöb), Photon-ellenőrzés: a referenciagépen, bármikor, ha nincs fájlütközés a `j2k` crate-ben.

### 6.4 Fájlterület-térkép (ki mit érint, hogy a koordinátor lássa az ütközést)

| Terület | Sáv | Ide nem nyúl más |
|---|---|---|
| `crates/dcp-validate`, `crates/dcp` (cpl, kdm, isdcf), `crates/cinema-pkg` | M | R, K |
| `crates/export/src/dcp_*`, `crates/mxf` (író) | M (SD-04 …) | R, K |
| `crates/mxf` (olvasó, MCA) | M; R csak egyeztetve | K |
| `crates/iab` | #2144 után szabad, kis follow-up | – |
| `crates/rawadapter`, `redline`, `engine/raw*`, `engine/redline.rs` | R | M, K |
| `crates/h264enc`, `h264` | K (WP8) | M, R |
| `crates/hevc` | HEVC-ENC-BFRAMES → K (WP9) | M, R |
| `crates/prores`, `dnx`, `media/dpx.rs`, `media/sequence.rs` | K | M, R |
| `crates/isobmff`, `mpegts`, `smart-edit` | SMART-CUT/SCE → DTS-UHD B | M, R, K |

---

## 7. Javasolt szálkiosztás (a koordinátornak)

| Szál | Feladat | Mikor indul |
|---|---|---|
| T0 | Beolvasztás (gazda): #2139, #2144, #2147, #2011, #2023, #2150; #2007 zárása | azonnal |
| T1 | **Mozi-validálás sor** (Sáv M): SD-01 → ISDCF-01 → … → ISDCF-12; egy PR egyszerre | a #2139 és #2150 után |
| T2 | SMPTE-GAP szál (SD-04 után SD-05/06/08/09/10/11): a T1 sorába illesztve, **nem párhuzamosan** a `dcp-validate`/`dcp`/`mxf` fájlokon | a T1 megfelelő lépése után |
| T3 | **RAW** (Sáv R): `art-cmd` import → Sony metaadat → 11.3 | a #2011/#2023 beolvadása után; a #2023 előtt is kezdhető tervezéssel |
| T4 | **H.264 pro** (WP8) | azonnal |
| T5 | **ProRes/DNx/DPX** (WP6 → WP7 → WP3 kis tételek) | azonnal |
| T6 | **HEVC** (WP9 maradék) | a #2049 beolvadása után |
| T7 | **Doksi-szál**: jóváhagyott md-tervek a `main`-re (docs-only PR), CINECERT/SMART-CUT/`camera-raw.md`/`codec-parity.md` javítások; DTS-UHD „A” | a jóváhagyás után azonnal, csak doksi |
| T8 | DTS-UHD B, FFV1, WP10, WP12 | a 6.3 szerint, később |

A T1 és T2 nem lehet egyszerre aktív ugyanazon a fájlterületen; a koordinátor a sort a Gazda issue-kban rögzítse.

---

## 8. Döntések Istvánnak

1. **Jóváhagyod-e ezt a sorrendet és a szálkiosztást** (6–7. rész)? Ez egyben a fejlesztés újraindítása: a 2026-11-29 19:30-as leállítás óta a tervek jóváhagyottak, a beolvasztásuk (T7) párhuzamosan mehet.
2. **Ü8: ki viszi az ISDCF-01…12-t?** Javaslat: a PROCODEC-oldali szál (a te jóváhagyott terved), az SD-01…03 a DCP-VALIDATION szálé, a közös sor szerint. Alternatíva: minden a DCP-VALIDATION szálnál.
3. **Ü9: FFV1** a PROCODEC-002-é legyen? (javaslat: igen, az mxf-sor után a MXF-rész)
4. **A RAW-sorrend md** (`procodec-raw-sorrend-2026-11-28.md`) jóváhagyása és a `camera-raw.md` frissítése: igen/nem. (Eddig csak „megállni csak döntésnél kell” alapján haladtunk.)
5. **Doksi-szál (T7)** hozhatja-e a jóváhagyott md-terveket a `main`-re egy dokumentációs PR-ban (R1.14, §2.11)? A nyitott PR-korlát ezt nem érinti (te kérted).
6. **GDC kézikönyv-javaslat** jóváhagyása nincs rögzítve; ha mehet, a HFR/96 kHz figyelmeztetések az ISDCF-01/11-be, a szinkronlejátszás-megjegyzés a DCP-export súgójába kerül.

A jóváhagyásig kódot és PR-t nem indítok.
