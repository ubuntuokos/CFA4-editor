# Hiánylista: a CFA4-editor tároló és a jóváhagyott tervek összevetése (jóváhagyásra)

> **Állapot: VÉGLEGES, jóváhagyta István 2026-12-06** (kifejezett jóváhagyás: „jóváhagyom, véglegesítsd”). A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a jóváhagyás előtti állapotot írják le (R1.14a).

Ez nem kerül PR-ba (R1.14a). Állapot: **TERVEZET, István jóváhagyására vár**, 2026-12-06. Csak olvasás történt: kód, PR és issue nem készült.
Alap: `ubuntuokos/CFA4-editor` `main` @ `5502b579` (2026-12-05), a projektfájlok `plan-proposals/` mappája és a projektmemória.
Jelölés: **[E]** most ellenőriztem a tárolóban; **[T]** a terv vagy az `allapotfelmeres-es-sorrend-2026-11-29.md` szövegéből vettem, nem ellenőriztem újra.

## 0. Röviden

1. **A régi tároló (`CinemaFundArchitecture4`) kódja átjött, de csak a 2026-11-30 06:29 UTC-i állapotig** [E]. Az utolsó átvett régi commit 11-30-i; utána csak az új tároló saját munkája van (2026-12-04/05: gesztusvezérlés, LOSSLESS-MEDIA-TOOLS, GPU/NVDEC, külső források). A 12-01…12-03-i régi munka, ha volt, nincs itt.
2. **A régi tároló PR-számozása nem folytatódik**: itt a PR-ok #1…#59, a régi #2144, #2147, #2011, #2150, #2139 számok más tartalmat jelölnek vagy nincsenek [E]. Pl. a „#2023” a `main`-ben egy másik, AAF/OMF-es commit (`a128c38c`), nem a REDline-engine PR.
3. **Hiányzik a tervhez képest** (részletek a 2. részben): a nyitott régi PR-ok tartalma (ST 2098 IAB 10-IAB A–D, Cinepedia, REDline import + engine-parancsok), a DTS-UHD felismerés és szövegjavítások, és a jóváhagyott md-tervek **egy kivételével mind** (az ISDCF, DCSS151, FIPS, ST430, PLAYOUT, ETSI, GDC, mxf-st429, RAW-sorrend nincs a `docs/plans/`-ban) [E].
4. **Nincs rossz helyen kód a `main`-en**, de **rossz/régi tárolóban maradhatott** minden, ami 11-30 óta a régi tárolóba ment (3. rész: István/gazda ellenőrizze ott).
5. A kódban továbbra is 0 az ISDCF-01…12, DCSS151, FIPS, ST430, PLAYOUT-VERIFY csomagokból [E].

## 1. Megvan (ellenőrizve a `main`-en)

| Tétel | Bizonyíték [E] |
|---|---|
| WP0, 1a/1b (Rgb16, layout), WP3 EXR, DPX 12/16 bit export (`dpxBitDepth`), DPX hiányzó képkocka figyelmeztetés | `5811ac8b`, `64d4a6d6`, `3afbaffb` |
| WP4: HTJ2K kódolás, IMF App 2E HTJ2K-profilok (#1690), SigProp/MagRef (#1741) | `fc1ae6cd`, `7afd2011`, `f72dbaa3`, `dc2ae8b1` |
| #1685 interlace DNxHD, #1693 DPX export, #1692 tervjegyzet | `384fcc17`, `7272f3a5`, `7cb7acd2` |
| WP6 interlace-es ProRes, WP7 DNxHD | a PROCODEC-002 szöveg és a crate-ek |
| 11.1 RAW adapterprotokoll és engine-parancsok (#2007/#2027) | `crates/rawadapter`, `ad588682`, `eb9fff74` |
| IAB alap (`crates/iab`: dlc, frame, render, write) | a 10-IAB A–D előtti állapot |
| HEVC B-képek (#2049) | `b3f77580` |
| docs/plans: PROCODEC-002 és a 126 más terv | `docs/plans/` |
| SMPTE-GAP-001 terv | **#58** (nyitott, draft; a régi #2139 utódja) |
| SD-04 sztereó 3D DCP | **#59** (nyitott, draft, `blocked`; a régi #2150 utódja) |

## 2. Hiányzik [E]

| # | Tétel | Mi hiányzik | Régi azonosító |
|---|---|---|---|
| H1 | **10-IAB A–D** (szabványalap, `conformance` modul, 9.1OH/11.1HT/13.1HT/15.1HT kiosztások és 19 zóna, Annex A tesztek) | `crates/iab/src` nem tartalmaz `conformance`-t; a PROCODEC-002 szövegben nincs „10-IAB” | #2144, gazda #2145 |
| H2 | **Cinepedia-tételek** a PROCODEC-002 szövegében (csak doksi) | a terv szövegében nincs „Cinepedia” | #2147, gazda #2148 |
| H3 | **REDline import** (`cfa4-redline` crate) | nincs `crates/redline` | #2011, gazda #2008 |
| H4 | **REDline engine-parancsok** | nincsenek (a „#2023” szám itt mást jelent) | #2023 (régi) |
| H5 | **DTS-UHD** felismerés/átengedés (B szint) és az „A” szövegjavítások (SMART-CUT R2 120. sor, `codec-parity.md`/`gaps.md` G10, `patent-review.md`) | a `docs/` és `crates/` nem említi a DTS-UHD-t | – (jóváhagyva 11-29, helyi commitok nem voltak pusholva) |
| H6 | **Jóváhagyott md-tervek a `docs/plans/`-ban**: ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001, ETSI TS 103 491, GDC-kézikönyvek, mxf-st429, procodec-raw-sorrend, állapotfelmérés | egyik sincs a `docs/plans/`-ban (a SMPTE-GAP terv a #58-ban van, de nem merged) | T7 doksi-szál |
| H7 | **Kód: ISDCF-01…12** (RDD 52 profil, `ClosedSubtitle`, ContentAuthenticator/ForensicMarkFlagList, `DCP.PLAY.*`, MCA, jelnyelv, HDR/HFR jelölés) | 0 [E: nincs `rdd52-bv2.1`, `ClosedSubtitle`] | ISDCF-01…12 |
| H8 | **Doksi-javítások**: `camera-raw.md` „Order” még a régi (ProRes RAW az első, 46. sor), a RAW-sorrend md jóváhagyása nincs rögzítve; PROCODEC-002 „Kapuk/Véglesítés” 8., 9., 11.1/11.2 állapota | `docs/camera-raw.md:46` | 4. rész 10–11. |
| H9 | **Gazda-issue-k** (#2145, #2148, #2008, #2140 stb.) | az új tárolóban nincsenek; az új gazda-issue-k #13, #25, #29, #36, #38, #40, #42, #56 mások | – |
| H10 | **Kis kodektételek**, régi tervből: Cineon log-címke, WP6 kvantálási mátrixok, WP8 H.264 pro (nincs), WP9 maradék (SAO, 2-pass, 4:2:2), `art-cmd` import, Sony metaadat, 11.3 | a 2026-11-29-i felmérés szerint hátra volt; nem ellenőriztem újra, ez is **[T]** | WP3/6/8/9, 11.x |

## 3. Rossz tárolóban lehet (István/gazda ellenőrizze a régi tárolóban)

A saját szerepemben a régi tárolót nem olvashatom (a hozzáférés ide korlátozott), ezért ez **nem ellenőrzött**:
- Nyitott PR-ok a régi tárolóban: #2144, #2147, #2011, #2023 (REDline engine), esetleg a 2026-12-01…04 között nyitottak.
- A régi tárolóban 11-30 után beolvasztott PR-ok: ha a gazda dolgozott ott, azok az új tárolóban nincsenek.
- A december 4-i szálak munkája (az István által említett rossz tároló): ha PR/ág született, az ott van.
- Javaslat: a régi tárolóból egy `gh api ... --jq` listát (nyitott és 11-30 utáni merged PR-ok: szám, ág, cím) adni nekem vagy a gazdának, és ez alapján áttelepíteni (R1.8: más PR-ját csak a gazda gyűjtheti be).

## 4. Összefoglaló döntési javaslatok Istvánnak

1. Szabad-e a H1–H5 tartalmat **újra elkészíteni** az új tárolóban, ha a régi ágak nem menthetők át? Ehhez a fejlesztés újraindítása kell (2026-11-29-i leállítás).
2. Az áttelepítés módja: a régi ágak `git push`-sal az új tárolóba (a gazda), vagy újraírás. Javaslat: ágak áttelepítése, mert a H1–H4 kész volt.
3. A H6 doksi-szál (T7): a jóváhagyott md-terveket egy docs-only PR hozza a `docs/plans/`-ba (jóváhagyás után, R1.14a).
4. A régi `allapotfelmeres` 8. részének döntései (sorrend, ISDCF-viteli szál, FFV1, RAW-sorrend, GDC) továbbra is jóváhagyásra várnak.
5. A szálak hivatkozásaiban a régi PR-számok ne szerepeljenek; új tároló = új számozás.

---

## 5. Újraírási sorrend (kiegészítés, 2026-12-06, jóváhagyásra)

Alap: István szerint a régi tároló nincs meg, ezért a hiányzó részeket újra kell írni (a 3. rész áttelepítési javaslata elesik). Kódot és PR-t csak külön jóváhagyás után indítok. Elv: egyszerre egy szál egy területen, függőségi sorrendben; az egymásra épülő PR-ok sorba állnak, a gazda olvasztja be.

Az újraírás alapja a projektfájlokban lévő md-tervek és szabványok (plan-proposals/, smpte/, isdcf/, dci/, etsi/), nem a régi kód. A régi PR-ok szövegét nem látom, ezért a H1–H4 tételeknél a terv md-je és a szabvány a kiindulás, a régi PR-leírás nem.

### Lépések

| Sor | Terület | Tartalom | Függ | Méret [B] |
|---|---|---|---|---|
| 1 | Doksi (csak md) | **Jóváhagyott md-tervek a `docs/plans/`-ba** változatlan tartalommal, egy docs-only PR-ban (R1.14a, jóváhagyás után): ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001, ETSI TS 103 491, GDC, mxf-st429, procodec-raw-sorrend, állapotfelmérés. Ez a legelső, mert minden további munka tervként ezekre hivatkozik (R1.1) | jóváhagyás | S |
| 2 | Doksi | A #58 (SMPTE-GAP terv) és #59 (SD-04) beolvasztása a gazda dolga; csak jelzés | gazda | – |
| 3 | Doksi | Szövegjavítások: PROCODEC-002 (Cinepedia-tételek, 10-IAB, 11.1/11.2 állapot, WP8/9), `camera-raw.md` „Order” a RAW-sorrend szerint (ha jóváhagyod), DTS-UHD „A” szint (SMART-CUT R2 120. sor, `codec-parity.md`, `gaps.md` G10, `patent-review.md`). Minden terv-módosítás előbb md-ben jóváhagyásra (R1.2a) | 1 | S |
| 4 | `crates/iab` | **10-IAB A–D újraírás**: szabványalap, `conformance` modul, kiosztások (9.1OH/11.1HT/13.1HT/15.1HT, 19 zóna), Annex A tesztek, forrás: `smpte/st2098/`, `plan-proposals/st2098-iab-2026-11-29.md` | 1 | M |
| 5 | Kamera-RAW sáv | **REDline import** (`cfa4-redline`, REDline Build 65.0.22 a projektfájlokban), majd engine-parancsok a `rawadapter` protokollra; mock-alapú tesztek, valódi R3D minta nélkül | 1, 3 | M |
| 6 | Kamera-RAW sáv | `art-cmd` import → Sony metaadat-olvasó → 11.3 beállítások. BRAW blokkolt (SDK fejlécek hiányoznak) | 5 | M–L |
| 7 | Mozi-validálás sor | ISDCF-01…12 az `allapotfelmeres` 6.2 sorrendje szerint (SD-01 → ISDCF-01 → 02 → 03 → SD-02 → 05 → SD-03 → 04 → 06 → 07 → 08 → 09 → 11 → SD-05 → 10 → 12), **egy nyitott PR egyszerre a `dcp-validate`-ot érintve**. A #58/#59 beolvadása után indul | 1, 2 | L (összesen) |
| 8 | Kodek sáv | DTS-UHD B szint (felismerés/átengedés: `isobmff`, `mpegts`) a 3. lépés után; a konkrét fájlütközést induláskor nézem a friss `main`-en | 3 | S–M |
| 9 | Kodek sáv | WP3 Cineon-címke; WP6 kvantálási mátrixok (clean-room); WP7 maradék; WP8 H.264 pro (High 10 → 4:2:2 → interlace → AVC-Intra); WP9 maradék (SAO, 2-pass, 4:2:2) a #2049-es B-képek után, ami megvan | – | S–L |
| 10 | Később | FFV1 kódoló (§2.8 döntés kell), WP10, WP12, JPEG XS | döntések | – |

### Párhuzamosság
- A 4., 5–6., 7., 8–9. sor négy független terület (`iab`, RAW-crate-ek, `dcp-validate`/`dcp`/`mxf`, kodek-crate-ek): különböző szálak egyszerre mehetnek, de **egy területen egyszerre egy szál**.
- Az 1. és 3. sor mindenek előtt; a 7. sor csak a #58/#59 beolvadása után.

### Kockázatok
- Az újraírt IAB- és REDline-rész eltérhet a régi PR-októl; a régi tesztek (pl. „29/29 a #2144-ben”) nincsenek meg, az új tesztek a szabványból készülnek.
- A REDline `--printMeta` elrendezése valódi R3D klip nélkül ellenőrizetlen marad (mint régen).
- A régi gazda-issue-k (#2145, #2148, #2008, #2140) nincsenek; az új tárolóban új „Gazda: …” issue kell minden PR-csomaghoz.

### Jóváhagyandó
1. Az 1.–3. sor (doksi-PR és szövegjavítások) indulhat-e?
2. A 4.–9. sor sorrendje és a szálfelosztás rendben van-e?
3. A RAW-sorrend md és a GDC javaslat jóváhagyása (H8).
Jóváhagyásig kódot, PR-t nem indítok.
