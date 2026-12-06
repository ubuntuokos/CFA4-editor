# CFA4-editor: kodek-backlog állapotfelmérés és a hátralévő munka terve

> Állapot: **JÓVÁHAGYÁSRA** (R1.14a: csak md fájl, PR nincs; jóváhagyás után kerül változatlanul a `docs/plans/` alá).
> Dátum: 2026-12-06 (újraírva a `main` 13:37-i állapota és a nyitott PR-ok szerint)

## 1. Fő megállapítás

A kodek-backlog **már benne van** a CFA4-editorban: `docs/plans/CODEC-BACKLOG-2026-10-27.md` és
`CODEC-BACKLOG-PLAN-2026-10-27.md` (2026-11-21-i állapot, Matroska-kiegészítéssel). A projektfájlokban
lévő `kodekek/codec-backlog*.md` **régebbi (2026-10-27)**, ezért a repó példánya a mérvadó.
A munka tehát nem új backlog írása, hanem a repó backlogjának és ütemtervének **tényleges állapothoz igazítása**
és a hátralévő tételek sorrendbe állítása. Új dokumentumot nem javaslok, a meglévőket frissítjük (jóváhagyás után).

## 2. Ami a korábbi felmérés óta kész (a repóban vagy nyitott PR-ban)

| Tétel | Állapot |
|---|---|
| WavPack (+ `A_WAVPACK4` MKV) | ✅ PR #90 (bitpontos az ffmpeg ellen, CI zöld), beolvasztásra vár |
| Monkey's Audio (APE) | ✅ PR #90, csak ≥3.93 verzió; a régebbi fájlok (< 3.93) nincs minta, FFmpeg-tartalékra esnek: **nyitott rés** |
| `V_AVS2`, `V_AVS3` MKV-leképezés | ✅ PR #104, CI zöld; az MKV-teszt xavs2 nélkül kihagyja magát (CI-ben fut); B-képes AVS2/3 MKV nincs tesztelve (minta kell) |
| CB-M.1 többi tétele (`V_CAVS`, `V_REAL/*`, `A_REAL/*`, `V_JPEG2000`, `A_ALAC`, Ut Video/HAP/DV VFW) és Theora, `V_UNCOMPRESSED` MKV-ben | ✅ már a `main`-ben volt, nincs teendő |
| MagicYUV, Shorten, TAK, Lagarith, HAP, Speex, AMR, Bink, Smacker, RoQ, MVE, ACM, THP, Mobiclip, Yamaha/OKI, TwinVQ, AMV, Indeo, SVQ1/3, MS Video 1, FLIC, QDM2, TrueSpeech, MACE, QCELP, RealVideo/Audio, ATRAC | ✅ crate megvan; a backlogban pipálva |
| Heti ütem és dátumok, 📄/⚖️ határidők | törölve (István 2026-11-30) |

## 3. Ténylegesen hátralévő tételek

**Kód, nyílt specifikációval vagy FFmpeg-porttal (folytatható azonnal)**
1. EVC Main profil (a `cfa4-evc` csak Baseline; a Main eszközei: bináris/ternáris felosztás, ALF, DRA, affin, többcsempés kép stb.)
2. Feliratok MKV-ben: VobSub (`S_VOBSUB`), PGS (`S_HDMV/PGS`), DVB-felirat, USF, `S_TEXT/ASCII` (a matroska crate a kódeket ismeri, dekódoló/leképezés nincs)
3. MS MPEG-4 v3 (DIV3/MP43): az AVI-leképezés az MPEG-4 ASP-útra irányít, külön v3 dekóder **nincs** → ellenőrizni, majd FFmpeg-port
4. APE < 3.93 (ha lesz minta)

**Specifikáció vagy minta kell (blokkolt rajtam kívül; István vagy a forrás dönt)**
5. AVS Audio, AVS2 Audio, AVS3 Audio, DRA, Audio Vivid: szabványszöveg + minta (levélsablon: `kodekek/avs-audio-folytatas.md`)
6. EVS: specifikáció/forrás kell
7. Sofdec.Prime / Sofdec2, Nintendo HVQM, PSP PMF-konténer: nincs a kódban, forráskeresés kell
8. Voxware MetaSound: a `twinvq` crate részben fedi, mélysége ellenőrizendő
9. AVS2 3D/Multiview, AVS3 panoráma/immerszív/RTC Speech, TPG, SMT (K3/K4)

**Tulajdonosi licencdöntésre vár (nem nyúlok hozzá döntés nélkül):** MPEG-H 3D Audio ⚖️, AC-4 ⚖️.

**Kimarad (István, 2026-11-14):** OptimFROG, Sony SR Codec, Bink 2.

## 4. Javasolt sorrend (határidő nélkül)

1. EVC Main (nyílt specifikáció, a xevd-orákulum megvan)
2. MS MPEG-4 v3 ellenőrzés + port
3. MKV-feliratok (VobSub, PGS, DVB, USF, ASCII)
4. Forráskeresés a blokkolt tételekhez (FFmpeg minta-archívum: `kodekek/ffmpeg-minta-tablazat.md`), eredmény md-ben, egy csokorban kérdés Istvánnak
5. K3/K4 a végén

Minden tétel: egy PR = egy téma (új ág friss `main`-ből), egy tétel = egy commit, kapuk zölden, minta nem kerül a repóba. A beolvasztás a gazda dolga (R1.7). A terv jóváhagyás után kerül változatlanul a `docs/plans/` alá, **nem PR-ban előtte** (R1.14a).

## 5. Jóváhagyásra váró

1. Jó-e a fenti hátralévő lista és sorrend?
2. Nyitva marad-e az APE < 3.93 (nincs minta) és az EVS/AVS-audió/Sofdec/HVQM a forrás- vagy döntési csokorra?
