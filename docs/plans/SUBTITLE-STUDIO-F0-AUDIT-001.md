# SUBTITLE-STUDIO-F0-AUDIT-001 — F0 audit jelentés (jóváhagyásra)

Dátum: 2026-12-11 · Alap: SUBTITLE-STUDIO-PLAN-001 FINAL 1.2 §10 (F0) · Repó: ubuntuokos/CFA4-editor, main `8a8d5a2`
Állapot: jóváhagyva (István, 2026-12-12). Tartalom a jóváhagyott fájllal azonos.
Csak olvasás és tesztfuttatás történt; a repóban nem változott semmi.

## 1. A 3. fejezet igazolása futtatással

Parancs: `cargo test -p cfa4-captions -p cfa4-project --release` (Rust 1.97.1, külön target-könyvtár).

| Csomag | Teszt | Eredmény |
|---|---|---|
| cfa4-captions (egység) | 73 | zöld |
| cfa4-captions `roundtrip` | 13 | zöld |
| cfa4-captions `ttml_body_timing` | 10 | zöld |
| cfa4-captions `ttml_clock_overflow` | 1 | zöld |
| cfa4-captions `ttml_speakers` | 12 | zöld |
| cfa4-project (egység) | 115 | zöld |

Nem futtattam: a Qt `test_text_panel` (és a többi felirat-Qt-teszt). Ehhez a Python-környezet és a Qt kell; az F1 első lépése. Ez nyitott F0-elem, a jelentés ezt nem állítja igazoltnak.

### Eltérések a FINAL 1.2 3. fejezetéhez képest (a main mai állapota)
- Új crate-ek október óta: `dcst` (D-Cinema felirat, SMPTE ST 428-7; csak olvasás, a `captions` részeként), `vobsub` (VobSub olvasó), `dvbsub` (DVB felirat-dekóder, ETSI EN 300 743). Ezek **képalapú** források; OCR crate nincs.
- Új motorparancsok a `captions.*` alatt: `duplicate`, `importAsTitles`, `showActiveOnly`, `showAll`, `hideAll`, `merge`, `split`, `trim`.
- `transcript.*` (generate, extract, createCaptions, removeFillers, removePauses, renameSpeaker, search...) és `tts.*` (create, voices, preview, render, downloadVoices...) már léteznek: a beszédfelismerés és a TTS nem kezdőpont, hanem meglévő alap.
- **ASS/SSA elemző és író nincs** (sem `crates/`, sem `python/` alatt). A `crates/matroska` csak a `S_TEXT/ASS` és `S_TEXT/SSA` kodekazonosítót és a script-fejlécet hordozza. Ez marad a legnagyobb hiány (F3).
- A modell: `CaptionFormat {Subtitle, Cea608, Cea708, Teletext}`, `Caption {id, start, duration, text, speaker, cue_id, settings}`, `CaptionTrack {…, style, vtt_blocks}`. Idő: `cfa4_time::Tick`. Soronkénti ASS-stílus, réteg (layer), margó, `\\pos`, effektek, ASS-szkriptfejléc: **nincs** a modellben.
- Qt: `python/cfa4_qt/panels/text.py`, `caption_properties.py`. Az egui kód fagyasztott (R5.7).

## 2. Formátum-támogatási mátrix (AC-01 alap)

| Formátum | Olvasás | Írás | Szerkesztés a GUI-ban | Renderelés | Ismert veszteség |
|---|---|---|---|---|---|
| SRT | igen | igen | igen | égetés (`burn.rs`) | stílus csak egyszerű jelölés |
| WebVTT | igen | igen | igen | égetés | pozíció/régió részben (`settings`, `vtt_blocks`) |
| SCC | igen | igen | igen | CEA-608 | 608 karakterkészlet, 32 oszlop |
| MCC | igen | igen | igen | CEA-608/708 | 708 ablakok korlátozottan |
| EBU STL | igen | igen | igen | égetés | GSI/TTI mezők teljes megőrzése ellenőrzendő |
| TTML / IMSC1 / DFXP | igen | igen | igen | égetés | régiók, stílusláncok: a teszt a beszélőket és az időzítést fedi |
| D-Cinema (ST 428-7) | igen | **nem** | csak import | — | írás hiányzik (DCP-felirat: ISDCF/CINECERT terv) |
| **ASS / SSA** | **nem** | **nem** | **nem** | **nem** | teljes hiány (F3) |
| VobSub, DVB-sub | olvasás (kép) | nem | nem | — | OCR nélkül nem szerkeszthető szöveg |
| PGS/SUP, iTT, Teletext-írás | nem ellenőrzött | nem ellenőrzött | — | — | F1-ben felmérendő |

A „GUI-ban szerkesztés” oszlop a Qt-tesztek futtatásáig a kód olvasásán alapul (nem futtatott igazolás).

## 3. Jelöltek licencaudit-ja

Korlát: a munkamenethez a külső repók (Subtitle Edit, libass, Aegisub stb.) nincs csatolva, a GitHub 403-at ad, ezért **licencet nem olvastam ki**. Csak a repó saját dokumentuma használható:
- `docs/licensing.md` §3: GPL-3.0 kód (pl. Subtitle Edit) átvehető fejléc és átvett-kód nyilvántartás mellett.
- Minden más jelölt (libass: ISC; Aegisub: BSD/GPL vegyes; Whisper/CTranslate2-modellek; fordítószolgáltatások) **ellenőrizetlen**, nem kerülhet be addig (R4.3 elve, R3.2).
Kérés: engedély a jelölt-repók olvasási csatolására (`add_repo`, csak olvasás), vagy a tulajdonos adja meg a jelöltlistát. Addig az audit **nyitott**.

## 4. CFA3-követelmények eredetmátrixa

A CFA3 forrásszövegek a repóban nincsenek (a `CFA4-CFA3-CREATIVE-001` is MISSING_SOURCE-ként jelöli). Ezért minden CFA3-ból származtatott követelmény sora **MISSING_SOURCE**; a mátrixot a FINAL 1.2 saját követelménylistájára építem: forrás = „FINAL 1.1 (jóváhagyott)” vagy „1.2 javaslat”, a CFA3-hivatkozás pedig MISSING_SOURCE, amíg a forrás nem kerül elő. Teljes sorokra bontás az F1 elején, ha a tulajdonos pótolja a CFA3-forrást; különben a mátrix a 1.2 követelményeit CFA3-forrás nélkül rögzíti.

## 5. Teljesítménycélok és mérési terv (javaslat)

Referenciagép: Dell Precision 7910 (2×Xeon E5-2696 v4, 512 GiB RAM, Ubuntu Studio 26.04, Qt 6.10.2). Mérés korlátozva (`taskset`, cgroup), `lscpu` rögzítve (reference-machine.md).

| Terhelés | Javasolt cél (jóváhagyandó) |
|---|---|
| 2 000 esemény betöltése és megjelenítése (Qt lista) | < 200 ms, görgetés 60 fps |
| 20 000 esemény (hosszú film) | < 1,5 s betöltés, szerkesztési művelet < 50 ms |
| Több sáv (8×) egyszerre | nincs 100 ms feletti UI-szünet |
| Nagy ASS (50 000 sor, F3) | parse < 2 s, memória < 200 MiB |
| Hullámforma + videó egyidejű lejátszás | képkocka-pontos, nincs eldobott kocka |
Alapmérés: az F1 első lépése (ma nincs mért alap, a számok javaslatok).

## 6. Átfedések más tervekkel (R1.4) és illeszkedés

| Terv / ADR | Átfedés | Javaslat |
|---|---|---|
| CFA4-KDENLIVE-PLAN-001 (KDN-6, KDN-9, KDN-26–33) | Felirat-tételek a Feliratozóhoz rendelve; KDN-29 (17 CPS / 42 karakter) csak QC-előbeállítás | A Feliratozó viszi; KDN-tételeket nem veszem át saját döntéssel, a gazda egyeztessen |
| CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1 | A TM és a szószedet adatmodellje a HTE-é; a Feliratozó fogyasztó | A Feliratozó csak felületet ad; HTE-fázisok 5–6 a Qt6 és a Feliratozó után |
| HLS-ABR-WEBVTT-2026-11-15 | A `cfa4-captions` `vtt::write` közös | VTT-író változtatása csak kompatibilisen |
| ISDCF-DOCS, CINECERT v2.3, DCP-VALIDATION | DCP-időzített szöveg szabályai, D-Cinema írás hiánya | D-Cinema írás külön döntés; az ISDCF-szabályok QC-szabályként |
| CFA4-CFA3-CREATIVE-001 | 9:16 gyors klipszerkesztő libass-stílusú felirat | ASS-stílusmodell (F3) közös alap; egyeztetés szükséges |
| ADR-0014 (App Launcher) | D1: külön indítható Feliratozó | `apps.toml` app-definíció, `launcher.*` parancsok |
| ADR-0016 (BacklotHub ütközéskezelés) | FINAL 1.2 §5.1 egyidejű szerkesztés | az ADR szerinti modell |
| ADR-0006 hivatkozás a tervben | Az „AI-réteg” hivatkozás a `CFA4-AI_modules`-ra vonatkozott; az ADR-0006 ma BacklotHub/PostgreSQL | FINAL 1.2 keresztreferenciáinak javítása (kisebb tervjavítás, jóváhagyással) |
| Nyitott PR-ok #548, #560, #699 (régi számozás) | régi felirat-UI, D5 szerint beolvasztható | a CFA4-editor számozásában újra azonosítandó |

## 7. Eltérések és kockázatok a tervhez képest
1. **D2 vs. mai utasítás.** A D2 szerint a fejlesztés a Qt6 GUI elkészülte után indul. A Qt6 GUI még nem kész (CLAUDE.md). A tulajdonos mai kifejezett utasítása („kezd meg a fejlesztést”) a későbbi döntés (R0.2), de R1.2 miatt kérem a megerősítést: **az F0 után az F1 azonnal indulhat, vagy a Qt6 GUI végére vár?**
2. A #708/#709 azonosítók a CFA4-editor számozásában nem léteznek (átnevezés). A D5/AC-26 a main-en benne van.
3. A licenc- és CFA3-forrás-audit külső hozzáférés nélkül nem zárható (3., 4. pont).
4. A Qt-oldali tesztek futtatása F1-re marad.

## 8. Javasolt döntések
- Az F0 jelentés jóváhagyása így, a nyitott elemekkel együtt (licencaudit, CFA3-mátrix, Qt-teszt).
- Engedély a jelölt-repók olvasási csatolására a licencaudithoz.
- D2: indulhat az F1, vagy várjon.
