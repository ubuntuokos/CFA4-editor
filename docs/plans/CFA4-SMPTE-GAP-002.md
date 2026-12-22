# CFA4 SMPTE hiánypótlási terv, 2. rész (a D-Cinema családon kívül) — FINAL 2.1 (GAP-003 beépítve fejezetként; SG-11 lezárva)

2026-12-11 · Állapot: **VÉGLEGES (FINAL 2.1), JÓVÁHAGYVA** (a 2.1 változást István 2026-12-19-én jóváhagyta: „jóváhagyom véglegesítsd”); eredeti jóváhagyás: (István, 2026-12-11 21:16 UTC; a fejlesztés a véglegesítés után indul, legkésőbb 2026-12-31-én) · Előzmény: [`CFA4-SMPTE-GAP-001`](CFA4-SMPTE-GAP-001.md) (ST 428 / ST 429, jóváhagyva 2026-11-29)

## Összefoglaló

A `/home/horvathi/CFA4/SMTP` mappában 180 tároló van: az SMPTE nyilvános GitHub-tárolóinak (Public Committee Draft, PCD) helyi másolata. Ebből 36 SMPTE-belső folyamatdokumentum vagy sablon (AG-xx, OM-05, html-pub stb.), a többi 144 szabvány, ajánlott gyakorlat (RP), irányelv (EG) vagy RDD. A tárolók többsége csak `README.md`-t tartalmaz (a szabvány címét és állapotát), szöveg vagy kód csak 17-ben van.

A D-Cinema ST 428 / ST 429 család a GAP-001-ben már le van fedve. A maradék 144 tételt összevetettem a hat CFA4-tárolóval (kódkeresés szabványszámra és kulcsszóra) és a `docs/plans/` meglévő terveivel:

- **Megvan vagy más jóváhagyott terv viszi:** kb. 70 (MXF, DCP, KDM, IAB, IMF App 2E, ST 2110, PTP, DeckLink HDR stb.).
- **Kívül esik** (mozi-üzemeltetés, teremakusztika, SDI-hardver, tulajdonosi kizárás, SMPTE-folyamat): kb. 60.
- **Hasznos és még sehol nincs:** 11 munkacsomag (SG-01 … SG-11), ebből 5 olyan, amelyhez nincs gazdaprojekt.

**Legfontosabb javaslatok:**

1. **SG-01 Common LUT Format (ST 2136-1)** olvasása és írása: a CFA4 ma `.cube` és `.3dl` LUT-ot ismer, CLF-et nem. Ez a színkezelés iparági csereformátuma (ACES, OCIO).
2. **SG-04 DPX V2.0 HDR (ST 268-2, RP 268-3)**: a mai DPX-olvasó a lebegőpontos komponenseket és a HDR-jelöléseket elutasítja.
3. **SG-03 Extensible Time Label (ST 2120-1/-2, RP 2120-3)**: az ST 12 időkód utódja, nagy képfrekvenciához és IP-alapú munkához.
4. **SG-05 Kalibrációs rózsaszín zaj (ST 2095-1) és referenciaszint (RP 200)**: kis munka, a hangmonitorozás kalibrálásához.
5. **SG-06 D-Cinema RP/EG kiegészítés**: japán DCP-felirat (EG 428-23: ruby, függőleges írás), minimális timed text (RP 428-22), hang-átadási megkötések (RP 428-4), LFE (EG 432-2).

## Módszer

- **Mappa:** minden tároló `README.md`-je és a tartalmas tárolók fájllistája (PDF, XSD, CLF-minták, kód). A szabványszövegeket nem másoltam ki.
- **CFA4:** a hat tároló `main`-je (2026-12-11), `grep` minden szabványszámra (`ST|RP|EG|RDD NNNN-N`) és kulcsszóra (CLF, TLX, DMCVT, JUMBF, ADM, VC-5, Catena…), külön a kódban (`.rs`, `.py`) és a dokumentumokban.
- **Tervek:** CFA4-CINECERT-001 v2.3 és a WP00 gap-mátrix, PROCODEC-002, LIVE-STUDIO-001-ST2110, DECKLINK-001, TIMECODE-SYNC, MEDIA-QC, SUBTITLE-STUDIO-PLAN-001, ADR-0015 (C2PA), SMPTE-GAP-001.
- A `CFA4-AI_modules` tárolóban az editor crate-jeinek másolata van; állapotot az editorból vettem.

## Szerzői jog és licenc (a mappa anyagai)

| Anyag | Licenc | Mire használható |
| --- | --- | --- |
| Szabványtervezetek (PDF, HTML-zip, XSD, CLF-minták, pl. st2136-1, st2094-50, st2120-1) | SMPTE, „All rights reserved” | Csak olvasásra. Repóba semmi nem kerül; hivatkozás szakaszszámmal (mint a GAP-001-ben). |
| `rp268-3-a` (DPX V2.0HDR referenciakód, C++) | BSD-3 jellegű (SMPTE) | Orákulum, tesztminta-generátor; portolás az átvett-kód nyilvántartásba vétellel (R3.1). |
| `st2095-1a` (rózsaszínzaj-generátor, Python) | BSD-3 | Orákulum; az algoritmus Rustra portolható nyilvántartással. |
| `rp428-22a` (Empty TT, Go) | BSD-3 | Orákulum az SG-06-hoz. |
| `ris-osvp-metadata-camdkit` (Python) | BSD-3 jellegű | Minta és orákulum az SG-10-hez. |
| `st2138-a`, `smpte-32nf-tlx` | BSD jellegű / ellenőrizendő | Csak referencia; a `smpte-32nf-tlx` licencét a SG-03 előtt pontosan ellenőrizni kell. |
| `rp2073-2-a` (VC-5 referenciadekóder) | **Nem szabad**: nem terjeszthető tovább, szabadalmi pool említve | Csak helyi orákulum, soha nem kerül repóba vagy csomagba (R3.2, R3.4). |

A PCD-tervezetek változhatnak. Ahol van kiadott változat (pl. ST 2136-1 előzménye az Academy szabadon elérhető CLF v3 specifikációja), azt használjuk alapnak; a tervezetből csak a különbséget.

## Lefedettség (a GAP-001-en kívüli tételek)

### Megvan a CFA4-ben (kód)

| Szabvány | Hol |
| --- | --- |
| ST 377-1, 377-4, 377-41, 379-2, 382, 390, ST 2019-4 (MXF, OP-Atom, VC-3) | `crates/mxf`, `crates/export`, `crates/engine/src/opatom.rs` |
| ST 2001-1 (Reg-XML, részben) | `crates/mxf/src/regxml.rs` |
| ST 430-1/-2/-3/-9 (KDM, tanúsítvány, ETM, KDB) | `crates/dcp/src/kdm*`, `xmldsig.rs`, `kdb.rs` |
| ST 2098-2 (IAB) a 2026-os tervezet 29,97/59,94 fps-ével | `crates/iab` (`conformance.rs`) |
| ST 2067-21, -201, VTFP (ST 2067-4 tárgya) | `crates/export/src/imf_out.rs`, `crates/cinema-pkg/src/vtfp.rs` |
| ST 2059-2, ST 2110-10/-30 | `crates/io-core/src/ptp.rs`, `crates/st2110` |
| ST 268 (DPX V1) | `crates/media/src/dpx.rs` |
| EG 432-1, RDD 52 | `crates/color/src/spaces.rs`, DCP-export |

### Más jóváhagyott terv viszi (itt nem dolgozunk rajta, R1.3)

| Szabvány | Terv |
| --- | --- |
| ST 2067-40 (App 4), OPL ST 2067-100 (és a -101/-104/-105/-106 makrók), ISXD ST 2067-202, MGA S-ADM ST 2067-203, App ProRes | CINECERT-001 v2.3, PROCODEC-002 5b |
| RDD 54, RDD 61 (ARRIRAW, ARRICORE MXF-ben) | PROCODEC-002 11 |
| Serial ADM (ST 2116) | PROCODEC-002 |
| ST 2108-2 (HDR-metaadat ANC-ban) | DECKLINK-001 F2.2 |
| RP 2110-23, ST 2022-7, ST 2059-2 revízió | LIVE-STUDIO-001-ST2110 |

### Kívül esik

| Szabvány | Ok |
| --- | --- |
| AG-01 … AG-33, OM-05, html-pub, sablonok, document-repo/url-spec, smpte-skn, tst123-4, tsp2121-1, OV 2059-0, OV 2110-0 | SMPTE-belső folyamat, nem termékfunkció |
| ST 2124 (JPEG XS MXF-ben), ST 2117-1/-10 (VC-6) | Tulajdonosi döntés: LIVE-STUDIO D10 (JPEG XS nincs a CFA4-ben), VC-6 nem kerül át |
| ST 430-4, -5, -6, -10, -11, -12, -14, -15, -16, -17 | Mozi-üzemeltetés (szerver, TMS, napló, FLM), nem szerkesztőfeladat |
| RP 141, ST 202, RP 2096-1/-2, RP 2097-1, ST 431-1, RP 431-2 | Teremakusztika és vetítőkalibráció; a referenciaszint az SG-05-be kerül |
| ST 299-1, ST 2146, ST 2139, ST 428-9, ST 428-19 | SDI vagy USB-C hardver, referenciagépen nem tesztelhető |
| ST 2022-1, RP 2059-15 (YANG) | Hálózati eszközkezelés; ha kell, a LIVE-STUDIO dönt |
| ST 2125 (IMF regisztrációs szolgáltatás API) | Online szolgáltatás; VISION 2.3 (helyi működés) |
| ST 2138 (Catena), ST 2021-4 (BXF), ST 2133 (Job Processing) | Eszközvezérlés, műsortervcsere, felhős feladatkezelés. Az Élő stúdió S1 után érdemes újranézni; most nincs rá terv |
| ST 2034-1 (AXF), ST 2123, ER 1010 | Archív szalag/objektum-formátum, regiszter, tájékoztató jelentés |
| RDD 59-2 | A proponensek kérésére leállt projekt |
| ST 2067-60, ST 2067-72, ST 2126, RP 2129, ST 12-4, ST 377-2, EG 2098-3 | A mappában csak üres README van, tárgy és tartalom nem ellenőrizhető. Ha kellenek, a szöveg beszerzése után újra felmérendők |

## Végrehajtási állapot (2026-12-19)

| Csomag | Állapot | PR |
| --- | --- | --- |
| SG-01 CLF olvasás/írás | kész, beolvasztva | #622 |
| SG-02 CLF broadcast-profil | kész, beolvasztva | #844 |
| SG-03 TLX | kész, beolvasztva | #773 |
| SG-05 ST 2095-1 zaj | kész, beolvasztva; az RP 200 referenciaszint (−20 dBFS) a szabványszöveggel még ellenőrizendő | #710 |
| SG-11 VC-5 megfelelőség | lezárva, lásd a csomagtáblát | #784 |
| SG-04, SG-06 … SG-10 | gazdaprojektek javaslata, ez a projekt nem viszi | – |

## Munkacsomagok

| Csomag | Szabvány | Feladat | Érintett terület | Gazdaprojekt | Prioritás |
| --- | --- | --- | --- | --- | --- |
| **SG-01** | ST 2136-1 (CLF) | CLF olvasás és írás: `LUT1D`, `LUT3D`, `Matrix`, `Range`, `Log`, `Exponent`, `ASC_CDL`, `halfDomain`, `IndexMap`; a ProcessList egy `Transform`-láncként fut a meglévő LUT-alkalmazóval. Import a Qt6 Lumetri/LUT-választóba, export `.cube`-ból CLF-be. | `crates/color` (új `clf.rs`), `crates/render/src/luts.rs`, `python/cfa4_qt` | nincs | P1 |
| **SG-02** | ST 2136-10 | CLF broadcast-profil ellenőrzése (megengedett csomópontok és sorrend, 10 bites valós idejű út), profilos exportkapcsoló | `crates/color` | nincs | P2 (SG-01 után; a PCD lezárásáig csak ellenőrzés) |
| **SG-03** | ST 2120-1/-2, RP 2120-3 | Extensible Time Label: adatmodell `cfa4_time::Tick`-re építve, ST 12 ↔ TLX átalakítás, profilok (RP 2120-3) ellenőrzése, olvasás/írás a projekt- és exportmetaadatban | `crates/time` vagy új `cfa4-tlx` (L0), `crates/tcsync` | nincs (egyeztetés: TIMECODE-SYNC, DECKLINK `cfa4-anc`) | P2 |
| **SG-04** | ST 268-2, RP 268-3 | DPX V2.0 HDR: lebegőpontos (16/32 bit) komponensek, új színmetria- és átviteli kódok (BT.2020, PQ, HLG), HDR-mezők olvasása és írása; RP 268-3 tesztképek a `rp268-3-a` generátorával, helyben | `crates/media/src/dpx.rs`, `crates/export/src/still.rs` | PROCODEC-002 WP3 (DPX); a V2.0 HDR nincs benne | P1 (tulajdonosi döntés kell, l. D2) |
| **SG-05** | ST 2095-1, RP 200 | Szabvány szerinti sávkorlátos kalibrációs rózsaszín zaj (`qc.pink_st2095`) a meglévő Voss–McCartney mellett; RP 200 referenciaszint-előbeállítás a hangmonitorozáshoz | `crates/qc/src/patterns.rs`, `crates/audio-dsp` | MEDIA-QC (egyeztetés) | P2 |
| **SG-06** | EG 428-23, RP 428-22, RP 428-4, EG 432-2, ST 433 | D-Cinema kiegészítés: japán felirat (ruby `Rt` megtartása, `Direction="ttb"` függőleges írás, boten) olvasás, írás és renderelés; minimális timed text írása (RP 428-22); validátorszabályok a hang-átadásra (RP 428-4) és az LFE-re (EG 432-2); ST 433 adattípusok a validátorban | `crates/captions/src/dcst.rs`, `crates/dcp-validate`, `crates/export` | GAP-001 projekt, DCP-VALIDATION, Feliratozó | P2 |
| **SG-07** | ST 2147, ST 2094-50/-60, RP 2094-61, ST 2067-71/-200 | HDR dinamikus metaadat: ITU-T T.35 kódregiszter, DMCVT App 5/6 felismerése, átvitele (passthrough) és megjelenítése; generálás nem | `crates/hevc`, `crates/av1`, `crates/mxf`, `crates/media` | CINECERT WP16, DECKLINK F2.2 (egyeztetés) | P3 (előbb szabadalmi vizsgálat, `docs/patent-review.md`) |
| **SG-08** | ST 2067-70, RDD 59-1, ST 2067-204, ST 2131 | IMF kiegészítések: App VC-3 (a meglévő `dnx` + ST 2019-4 alapján), DPP ProRes alkalmazás, ADM-hang plug-in, ADM RIFF-chunkok MXF-ben | `crates/export/src/imf_out.rs`, `crates/mxf` | CINECERT / PROCODEC-002 5b | P3 (csak a gazda döntése után) |
| **SG-09** | ST 2140-1/-2/-3 | DMS-II identitás és integritás MXF-ben (KLV és JUMBF), a C2PA-íróhoz kapcsolva | `crates/mxf`, leendő `cfa4-c2pa` | OXIMEDIA-FOLLOWUP / ADR-0015 | P3 (a C2PA C2-1 után) |
| **SG-10** | RDD 55, RIS OSVP camdkit | Kamera- és lencsemetaadat egységes modellje (fókusz, írisz, objektív, T-stop, követés), ARRI-metaadat MXF-ből | `crates/media`, `crates/ingest` | PROCODEC-002 11 (egyeztetés) | P3 |
| **SG-11** | ST 2073 (VC-5), RP 2073-2 | **LEZÁRVA (2026-12-13, 2.1):** a `crates/cineform` GoPro CineForm (CFHD), nem VC-5/ST 2073, a referenciadekóder (RP 2073-2) pedig csak VC-5-öt dekódol, ezért a megfelelőségi ellenőrzés a szándékolt módon nem végezhető el; a referenciakód nem kerül a repóba. Eredmény: a `crates/cineform/README.md` „Not VC-5” szakasza (PR #784, beolvasztva). Önálló VC-5-kodek csak külön tulajdonosi döntéssel (a referenciadekóder nem terjeszthető). | `crates/cineform` (README) | nincs | lezárva |

## Elfogadás (minden csomagnál)

Csak zöld kapukkal (`cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, Pythonnál ruff, mypy, pytest), regressziós és ellenséges bemenetes teszttel (R2.4, R2.6). Csomagonként:

- **SG-01:** saját készítésű CLF-minták minden csomóponttípusra; `.cube` → CLF → `.cube` odavissza bitazonos; ha az OpenColorIO `ociochecklut` elérhető, eltérés ≤ 1e-5 (orákulum, nem függőség). Hibás XML, túl nagy LUT, ismeretlen csomópont: hibaüzenet, nem összeomlás.
- **SG-02:** a profilon kívüli CLF-et a validátor megnevezi; a profilon belüli 10 bites eredmény egyezik az SG-01 lebegőpontos útjával.
- **SG-03:** ST 12 ↔ TLX odavissza minden ST 12 képfrekvenciára (drop-frame is) `Tick`-pontossággal; profil-ellenőrzés negatív tesztekkel.
- **SG-04:** a `rp268-3-a` által generált tesztképek (`target/fixtures/`) olvasása; a `dump_dpx` fejléckiírásával egyező mezők; írt V2.0 fájl visszaolvasva bitazonos.
- **SG-05:** a generátor kimenetének spektruma és RMS-szintje a `st2095-1a` szkript kimenetével egyezik a szabvány tűrésén belül.
- **SG-06:** japán felirat odavissza (ruby, függőleges) a `dcp-validate` és a Clairmeta szerint hibátlan; az Empty TT eredménye egyezik az `rp428-22a` kimenetével; az új validátorszabályokhoz elrontott minták.
- **SG-07 – SG-11:** a gazdaprojekt elfogadási feltételei szerint; az SG-11 csak mérési jelentés.

## Sorrend

1. **P1:** SG-01 (CLF), majd SG-04 (DPX V2.0 HDR, a D2 döntés után). Függetlenek.
2. **P2:** SG-03 (TLX), SG-05 (zaj és szint), SG-06 (D-Cinema kiegészítés), SG-02 (CLF-profil).
3. **P3:** SG-07 … SG-11, csak a gazdaprojekt vagy a tulajdonos döntése és a szabadalmi vizsgálat után.

## Végrehajtás

- **Fejlesztés csak jóváhagyás után** („jóváhagyva” vagy „mehet”, R1.2a). Addig ez a fájl frissül, kód nem készül.
- **Egy csomag = egy PR**, friss `main`-ből, `Munkamenet:` sorral, `Claude-Session:` commit-sorral. Kész PR: Ready for review, és „Gazda: …” issue a beolvasztandó PR-okkal. Nem olvasztok be (R1.7).
- **PR-limit (R1.11):** 2026-12-11-én 50 nyitott PR van a CFA4-editorban (a határ 30). A jóváhagyást úgy kérem, hogy az egyben a csomagok PR-jainak kérése is; egyszerre legfeljebb 2 saját PR-om lesz nyitva.
- **Kockázatos PR (R1.13):** a `crates/media`, `crates/mxf`, `crates/color` (kodek-, konténer-, színút) PR-jai CodeRabbit-ellenőrzést kapnak.
- **Szerzői jog:** SMPTE-szöveg, XSD vagy CLF-minta nem kerül a repóba; BSD-kódot csak nyilvántartásba vétellel portolunk (licensing §5). A VC-5 referenciaanyag soha nem kerül a repóba.
- **Átfedés:** az SG-04 … SG-10 meglévő projektek területét érinti; mindegyiknél „Gazda: SG-xx átfedés” issue tájékoztat, a döntés a tulajdonosé (a GAP-001 2026-11-29-i tervmódosítása szerint).
- **Jóváhagyás után** ez a fájl változatlanul `docs/plans/CFA4-SMPTE-GAP-002.md` néven a `main`-re kerül (gazda olvasztja be).

## Nyitott döntések (tulajdonos)

- **D1 Ki hajtsa végre? Eldöntve (István, 2026-12-11): A.** A) Ez a szál új „SMPTE-GAP-002” projektként viszi az SG-01, -02, -03, -05, -11 csomagot (nincs gazdájuk), a többit javaslatként átadja a gazdaprojekteknek (**javasolt**). B) Ez a szál viszi mind a 11-et, csomagonkénti tulajdonosi döntéssel (mint a GAP-001 B változata).
- **D2 DPX V2.0 HDR (SG-04):** a PROCODEC-002 WP3 bővítése legyen, vagy ez a projekt csinálja?
- **D3 PCD-tervezetek:** a még ki nem adott tervezetek (ST 2136-10, ST 2120, ST 2094-50/-60) alapján indulhat-e munka, vagy várjunk a kiadásig? Javaslat: SG-03 és SG-02 indulhat, de a kiadott változathoz igazítva lezárandó; SG-07 vár.
- **D4 Szabványszövegek helye:** a GAP-001 mintájára a felhasznált tervezetek a CFA4-private `standards/smpte/` mappájába kerüljenek-e (csak magánrepó)?

## Döntések

- **2026-12-11, István:** D1 = A. Ez a projekt az SG-01, SG-02, SG-03, SG-05 és SG-11 csomagot végzi; az SG-04, SG-06 … SG-10 javaslatként megy a gazdaprojektekhez („Gazda: SG-xx átfedés” issue).
- **2026-12-11, István:** a terv jóváhagyva; a fejlesztés a véglegesítés után indulhat, de legkésőbb 2026-12-31-én el kell indulnia. A jóváhagyás egyben a csomagok PR-jainak kérése (R1.11).
- **A D1 következménye:** a D2 tárgytalan, az SG-04 a PROCODEC-002 WP3-hoz kerül javaslatként.
- **D3:** a jóváhagyott javaslat szerint az SG-03 és az SG-02 a tervezet alapján indulhat, a kiadott változathoz igazítva lezárandó; az SG-07 nem ennek a projektnek a része.
- **D4:** nyitott; amíg nincs döntés, szabványszöveg sehová nem kerül, a munkához a `/home/horvathi/CFA4/SMTP` helyi példánya szolgál.

## B. fejezet: Az ST 12-3, ACES, SMPTE-TT, AFD és társai (korábban CFA4-SMPTE-GAP-003, itt új fejezet; R1.14b, tulajdonosi döntés 2026-12-12)

_Az alábbi szöveg a korábbi `CFA4-SMPTE-GAP-003.md` változatlan tartalma, a címsorok eggyel lejjebb léptetve. A munkacsomag-azonosítók (SZ-A…SZ-E) maradnak. A GAP-003 külön fájl megszűnt, a projektjegyzékben csak a GAP-002 szerepel._


2026-12-11 · Állapot: **VÉGLEGES (FINAL 1.0), JÓVÁHAGYVA** (István, 2026-12-11 21:38 UTC: „jóváhagyom és véglegesítsd, véglegesítés után mehet”). Az 5. rész javaslatai mind elfogadva. Előzmény: GAP-001, GAP-002.

**Mi változott az 1. változathoz képest:** átnéztem a **CFA4-SMPTE-GAP-002** tervet (jóváhagyva 2026-12-11, PR #528, „Gazda” issue #529; a `docs/plans/` fájl még nem a `main`-en van). Az 1. változat tételeit a három terv (GAP-001, GAP-002, ez) szerint szétválogattam: ami már le van fedve, kikerült; ami átfed, hivatkozássá vált; csak az maradt, ami sehol nincs. 

### 0. Röviden

1. A GAP-002 a `/home/horvathi/CFA4/SMTP` mappát (SMPTE nyilvános tervezetei, PCD) vizsgálta. A `Szabványok` mappa a **kiadott** SMPTE-gyűjtemény (905 mappa). A két forrás nagyon átfed, ezért az 1. változat 8 csomagjából 4 teljesen vagy részben már jóváhagyott (CLF, HDR dinamikus metaadat, IMF/ADM, ARRI-MXF).
2. **Ütközésmentes maradék: 5 új munkacsomag (SZ-A…SZ-E)** és egy ellenőrzési lista. Ezeket sem a GAP-001, sem a GAP-002 nem tartalmazza.
3. **Információ a GAP-002-nek:** a mappában kiadott PDF van az ST 2094-1/-2/-10/-20/-30/-40-ből, az ST 2067-60-ból és az ST 2067-30-ból (3. rész, „Kiegészítés”).
4. **Döntés kell** (5. rész): a GAP-002 D1 = A szerint ez a szál csak az SG-01, -02, -03, -05, -11 csomagot viszi, ki viszi tehát az újakat?

### 1. Módszer és korlátok

- Felsorolás: a mappa 905 szabványmappája (543 ST, 231 RP, 54 RDD, 60 EG, 17 OV; plusz 66 üres számozott mappa), szabványszám-keresés a hat repóban (zajos, főleg 1–2 jegyű számoknál), ~150 jelölt PDF-jének első oldala (**a cím ellenőrzött**), a kódállapot célzott kereséssel. Tesztet nem futtattam.
- GAP-001 és GAP-002 teljes szövege elolvasva (GAP-002 a PR #528 ágáról).
- Szabványt nem olvastam végig; a becslések [B] (S ≤ 10 óra, M 10–30, L 30–70, XL > 70), minden csomag WP0-val (olvasás, újraméretezés) kezdődik.
- A nyitott PR-ok állapotát nem néztem (GAP-002: 50 nyitott PR, a határ 30, R1.11); indítás előtt friss ellenőrzés kell.

### 2. Mi van már lefedve (nem ismétlem)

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

### 3. Új munkacsomagok (ami sehol nincs)

Hasznosság: ★★★ nagy, ★★ közepes.

| Csomag | Szabvány(ok) (ellenőrzött cím) | Hiány | Hasznosság | Prio | Méret |
|---|---|---|---|---|---|
| **SZ-A** | **ST 2065-1** ACES2065-1 (AP0), **ST 2065-4:2023** ACES Image Container File Layout; később ST 2065-5:2023 (ACES MXF-ben), ST 2065-2:2020 (APD) | *nincs.* A `spaces.rs`-ben nincs ACES színtér, az `exr.rs` csak említi. Az SG-01 (CLF) a LUT-láncot adja, a színtereket nem. | ★★★ Az ACES a filmes és VFX szállítás színkezelése; EXR-import/export már van (PROCODEC-002 WP3). Az SG-01-re épít, nem ütközik vele. Új színterek: ACES2065-1, ACEScg, ACEScc/ACEScct (AMPAS-dokumentum, nem SMPTE; licenc ellenőrzendő); ST 2065-4 szerinti EXR-profil írása és ellenőrzése. | **P1** (SG-01 után) | M–L |
| **SZ-B** | **ST 12-3:2016** Time Code for High Frame Rate Signals and Formatting in the Ancillary Data Space; **RDD 46:2019** SMPTE Timecode Extensions – Relationships to Higher Rates and Date-Time | *nincs.* A `cfa4_time` ismeri a drop-frame-et, a mezőket, de a 100/120 fps-es HFR időkódot (frame-pair bit, ANC-formázás) nem. Az SG-03 az ST 12 ↔ TLX átalakítást írja, az ST 12-3-at nem. | ★★★ Kis munka, minden idővonal időkódját érinti; az SG-03 és az `anc` F3.1 előfeltétele lehet. | **P1** (az SG-03 előtt vagy vele) | S |
| **SZ-C** | **ST 2052-1:2013** Timed Text Format (SMPTE-TT); **RP 2052-10:2013** Conversion from CEA-608 Data to SMPTE-TT | *részben.* A `captions/ttml.rs` IMSC1/DFXP; SMPTE-TT-bővítmények (`smpte:` névtér, képes felirat, 608-leképezés) nincsenek. Az SG-06 a `dcst.rs`-t érinti, nem a `ttml.rs`-t. | ★★ Észak-amerikai IP-feliratozás; kis bővítés. | **P2** | S–M |
| **SZ-D** | **ST 2016-1:2009** Format for Active Format Description and Bar Data | *részben.* Az `anc` csak a tervben említi az AFD-t. | ★★ Képarány-jelzés SDI/IP/MXF-ben; az `anc` F3.1-hez tartozik (DECKLINK-gazda egyeztetése). | **P2** | S |
| **SZ-E** | **ST 2127-1:2022** Mapping MGA signals into the MXF Constrained GC; **ST 2127-2:2024** Mapping MGA Audio Metadata to ST 2110-41; **ST 377-42:2021** MCA Label Controlled Vocabulary; BWF/ADM fájl (`chna`, `axml`; ITU-R BS.2076, nem SMPTE) | *nincs.* A `wav.rs` ismeri az RF64-et, a `chna`/`axml` darabokat nem; az ST 377-42 szótár hiányzik az MCA-címkékhez. A GAP-002 az ST 2067-203/-204-et és az ST 2131-et más projektekhez/SG-08-hoz rendeli, ezeket nem. | ★★ Objektumalapú hang cseréje (Atmos-master ADM BWF). **Átfed** az SG-08-cal és a CINECERT-tel, ezért csak velük egyeztetve. | **P3** | L |

#### Kiegészítés a GAP-002-höz (információ, nem új munka)

- **ST 2094 család:** a mappában kiadott PDF van az **ST 2094-1:2016** (Core Components), **-2:2023** (KLV és MXF-leképezés), **-10:2021** (App #1), **-20:2016**, **-30:2016** és **-40:2020** (App #4, HDR10+) szabványból. A GAP-002 SG-07 a -50/-60-at és a T.35-regisztert említi; indulásakor ezek az alap. A szabadalmi vizsgálat (`docs/patent-review.md`) marad előfeltétel (R3.4).
- **ST 2067-60:2023** (IMF App #6, UHDTV program, AVC) és **ST 2067-30:2013** (App #3): a GAP-002 szerint a SMTP mappában üres README; itt kiadott PDF van. Az SG-08 gazdájának.
- **ARRIRAW natív olvasás:** az **RDD 30:2014** (25 oldal) kifejezetten az ARRIRAW-fájlokat *olvasó* alkalmazások fejlesztését támogatja; az **RDD 31:2014** (deferred demosaicing, log) és az **RDD 51:2020** (HDE) a dekódolás további lépéseit írja le. A `docs/camera-raw.md` az ARRIRAW-ot „nincs publikus specifikáció” soron, `art-cmd` külső folyamattal kezeli, a PROCODEC-002 11 a gazda. **Javaslat a PROCODEC-002 11 gazdájának:** WP0-ként értékelni a natív olvasást (jogi: az RDD-k a szellemi tulajdon kérdéseit a proponensre utalják). Ez a 2026-11-28-i RAW-sorrend módosítása, ezért tulajdonosi döntés (D2).

#### Ellenőrzési tételek (P3, igény szerint; WP0 az állapotfelmérés)

| Szabvány | Cím (ellenőrzött) | Megjegyzés |
|---|---|---|
| RDD 32:2017, RDD 25:2014, RDD 26:2015, RDD 39:2016 | XAVC MXF Mapping; AVC MXF Proxies; MXF OP-1b AVC Chunk Audio; MXF OP-1a AVC-ULTRA | A `mxf` README említi az AVC-Intra/ULTRA-t, az XAVC csak MP4-ben van. Kamerás MXF-import. |
| ST 2064-1:2015 | Audio to Video Synchronization Measurement — Fingerprint Generation | QC; a MEDIA-QC-hez. |
| ST 2042-2:2017, RP 2047-1:2023 | VC-2 Level Definitions; VC-2 Mezzanine Level Compression of 1080P | A `dirac` crate szintellenőrzése. |
| ST 2134:2025 | MXF DMS for Compatible Time Labels (DMS-TLC) | Az SG-03 (TLX) MXF-oldala. |
| RDD 18:2021, RDD 56:2021 | Acquisition Metadata Sets for Video Camera Parameters; JPEG 2000 Track File with Time-Synchronous Metadata | Az SG-10 szomszédja. |
| ST 2046-1:2009 | Safe Action and Safe Title Areas | A meglévő biztonsági keret értékeinek egyezése. |

#### Szándékosan kimarad
SDI-hardver és jelformázás (ST 259, 292, 424, 425, 2081, 2082, 2048-x, 2091-1), visszavont szabványok (ST 2067-20, ST 2045), szabadalmilag terhelt formátumok (RDD 28/29/60 Dolby Atmos, RDD 33, ST 2101/2106/2109 Dolby E/AC-4 AES3-ban, RDD 34 LLVC, RDD 35 TICO), irodai/infrastruktúra tételek (ST 2102, ST 2071-1, RDD 38, RDD 40), mérés/világítás (RP 2093, ST 2122, RP 2054), EG/OV dokumentumok (információs). A GAP-002 kizárásaival nincs ellentmondás.

### 4. Sorrend, megvalósítás, kockázat

- **Sorrend:** SZ-B (S) → SZ-A (az SG-01 után) → SZ-C, SZ-D → SZ-E csak a gazdákkal egyeztetve.
- **Közös szabályok:** szabványszöveg nem kerül a nyilvános repóba, szakaszszámos hivatkozás, clean-room; `Result`, nincs `unwrap`; idő `Tick`; új felület Qt6; fordítás `i18n/*.tsv`; minden funkció parancs; egy csomag = egy PR, friss `main`-ből, `Munkamenet:` sorral, zöld kapukkal; kész PR Ready for review és „Gazda: …” issue; kockázatos PR-on CodeRabbit (`crates/color`, `crates/mxf`); egyszerre legfeljebb két saját PR.
- **Átvételi feltétel röviden:** SZ-A: ACES2065-1/ACEScg oda-vissza hiba ≤ 1e-4, az EXR-profil ellenőrzője elfogadja a szabályosat és elutasítja a hibásat. SZ-B: 24 órás körbejárás minden támogatott képfrekvencián, drop-frame regresszió nélkül. SZ-C: oda-vissza teszt, a meglévő IMSC1-fájlok változatlanok. SZ-D: minden AFD-kód oda-vissza, ellenséges teszt. SZ-E: ADM-fájl oda-vissza, külső orákulum elfogadja.
- **Kockázatok:** (1) átfedés az SG-01/-03/-08/-10, a CINECERT, a DECKLINK és a PROCODEC-002 területével: SZ-A, SZ-B, SZ-E-nél egyeztetés (R1.3, R1.4); (2) szabadalom/licenc (ACEScc/cct, ADM, ARRI RDD): WP0-ban; (3) PR-limit: 50 nyitott PR, új témát csak tulajdonosi kérésre indítok (R1.11); (4) a GAP-002 még nincs a `main`-en (PR #528), a hivatkozások a beolvasztásától függnek; (5) a kódkeresés zajos, a P3 tételek állapotát WP0 igazolja.

### 5. Döntések (tulajdonosi)

- **D1 – Végrehajtó.** A GAP-002 D1 = A szerint ez a szál az SG-01, -02, -03, -05, -11 csomagot viszi. Ki viszi az új SZ-A…SZ-D csomagot? *Javaslat:* ez a szál (a `crates/color`, `crates/time`, `crates/captions` területén az SG-01/-03 mellett halad); az SZ-E és a „Kiegészítés” tételei javaslatként mennek a gazdáknak („Gazda: SZ-x átfedés” issue).
- **D2 – ARRIRAW natív olvasás.** Átadjam a PROCODEC-002 11 gazdájának WP0-javaslatként (a RAW-sorrend módosítása)? *Javaslat:* igen, csak WP0-ig.
- **D3 – Szabványok tárolása.** Egyezik a GAP-002 D4-gyel (nyitott): a szükséges kiadott PDF-ek a CFA4-private `standards/smpte/` mappába kerüljenek-e? *Javaslat:* igen, ugyanazzal a döntéssel.
- **D4 – Indulás.** SZ-B az SG-03-mal együtt, SZ-A az SG-01 után.

### Döntések

- **2026-12-11, István:** a terv jóváhagyva, a javaslatok szerint: D1 = ez a szál viszi az SZ-A…SZ-D csomagot (az SZ-E és a Kiegészítés tételei javaslatként a gazdáknak), D2 = ARRIRAW csak WP0-javaslatként a PROCODEC-002 11 gazdájának, D3 = a PDF-ek a GAP-002 D4 döntésével együtt kezelendők, D4 = SZ-B az SG-03-mal, SZ-A az SG-01 után. A fejlesztés a véglegesítés után indulhat; a jóváhagyás egyben a PR-ok kérése (R1.11).

Munkamenet: https://claude.ai/code/session_01NntqCJ5A7qNG1m6PtmhGbt

## Változásnapló

- 2.0 (2026-12-12, jóváhagyva): a CFA4-SMPTE-GAP-003 beépítve a GAP-002 B. fejezeteként; tartalmi változás nincs. Ok: tulajdonosi döntés (R1.14b, egy projekt egy tervfájl).
- 2.1 (2026-12-19, jóváhagyva): SG-11 lezárva (a `crates/cineform` CFHD, nem VC-5; a referenciadekóder csak VC-5-öt dekódol és nem terjeszthető); új „Végrehajtási állapot” táblázat (SG-01, -02, -03, -05 kész). A többi fejezet változatlan.
