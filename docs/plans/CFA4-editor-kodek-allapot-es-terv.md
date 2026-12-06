# CFA4-editor: kodek-backlog állapotfelmérés és a hátralévő munka terve

> Állapot: **JÓVÁHAGYÁSRA** (R1.14a: csak md fájl, PR nincs; jóváhagyás után kerül változatlanul a `docs/plans/` alá).
> Dátum: 2026-12-06 · Alap: `ubuntuokos/CFA4-editor` `main` (710abf46) · Fejlesztést nem indítottam.

## 1. Fő megállapítás

A kodek-backlog **már benne van** a CFA4-editorban: `docs/plans/CODEC-BACKLOG-2026-10-27.md` és
`CODEC-BACKLOG-PLAN-2026-10-27.md` (2026-11-21-i állapot, Matroska-kiegészítéssel). A projektfájlokban
lévő `kodekek/codec-backlog*.md` **régebbi (2026-10-27)**, ezért a repó példánya a mérvadó.
A munka tehát nem új backlog írása, hanem a repó backlogjának és ütemtervének **tényleges állapothoz igazítása**
és a hátralévő tételek sorrendbe állítása. Új dokumentumot nem javaslok, a meglévőket frissítjük (jóváhagyás után).

## 2. Eltérések a backlog és a tényleges kód között

| Tétel | A backlog szerint | A repóban | Teendő |
|---|---|---|---|
| WavPack, Monkey's Audio (APE) | ✅ (5. hét, #858 stb.) | **Nincs crate és nincs kód** (csak a docs említi) | Ellenőrizni: az atköltözéskor nem jött át, vagy nem olvadt be. Ha hiányzik, újra kell csinálni a régi PR-ból/portból |
| MagicYUV, Shorten, TAK, Lagarith, HAP, Speex, AMR | nincs ✅ jelölés vagy 📄 | crate megvan (`magicyuv`, `shorten`, `tak`, `lagarith`, `hap`, `speex`, `amr`) | Pipálni, 📄 kapukat lezárni |
| Bink (+ audio), Smacker, RoQ, MVE, ACM, THP, Mobiclip, BRSTM/BFSTM/BCSTM, Yamaha/OKI, TwinVQ, AMV, Indeo 2–5, SVQ1/3, MS Video 1/RLE, FLIC, QDM2, TrueSpeech, MACE, QCELP, RealVideo RV10–40, RealAudio, ATRAC1/3/3plus/9 | nincs pipálva | crate megvan | Pipálni, a ütemtervből kivenni |
| Heti ütemterv és dátumok (2027-08-15-ig) | érvényes | István 2026-11-30: **nincs határidő, minden azonnal** | Dátumok és „heti 2 tétel” törlése, sorrend marad |
| 📄 és ⚖️ határidők (2026-12-28, 2027-03-22/29) | érvényes | ugyanaz a döntés felülírja | Határidők törlése; a döntések (⚖️) továbbra is tulajdonosi döntést igényelnek |
| EVC | „MPEG-5 EVC” kész | csak **Baseline** profil (a Main eszközei hiányoznak) | Külön tétel: EVC Main |

(Az egyes crate-ek mélységét — pl. hogy minden konténerből megy-e — a `docs/codec-parity.md` rögzíti; ezt a
pipálásnál tételenként ellenőrizzük.)

## 3. Ténylegesen hátralévő tételek

**A. Már ígért, de nincs a kódban**
1. WavPack (+ `A_WAVPACK4` MKV-leképezés)
2. Monkey's Audio (APE)

**B. K2, nyitott**
3. EVS (beszédkodek; előbb forrás/specifikáció kell, 📄)
4. AVS Audio, AVS2 Audio, AVS3 Audio
5. Audio Vivid
6. DRA (Digital Rise Audio)
7. EVC Main profil
8. MPEG-H 3D Audio ⚖️ és AC-4 ⚖️ (licenc/szabadalom: **István döntése kell**, előtte nem nyúlunk hozzá)

**C. K3, nyitott (mind 📄/🔎: előbb forráskeresés, utána döntés)**
9. Sofdec.Prime, Sofdec2
10. Nintendo HVQM / HVQM4
11. PSP PMF-konténer (a H.264/ATRAC3plus tartalom már megvan)
12. Voxware MetaSound (ellenőrizni, mennyi van a `twinvq`-ban)
13. AVS2 3D/Multiview, AVS3 panoráma/immerszív, AVS3 RTC Speech

**D. K4**
14. TPG, SMT, AVS3 Immersive Media

**E. Matroska-kiegészítés (CB-M.1 és társai)**
15. CB-M.1: MKV-leképezések kész dekóderekre (`V_CAVS`, `V_REAL/*`, `A_REAL/*`, `V_JPEG2000`, `A_ALAC`, VFW FourCC)
16. `V_AVS2`, `V_AVS3` leképezés (a dekóder megvan)
17. Theora MKV-ben (a `theora` crate megvan), `V_UNCOMPRESSED`
18. Feliratok: VobSub, PGS, DVB-felirat, USF, `S_TEXT/ASCII`
19. MS MPEG-4 v3 (FFmpeg-port), döntésre: RealAudio Lossless, QDMC, S_HDMV/TEXTST, S_ARIBSUB

**Kimarad (István döntése, 2026-11-14):** OptimFROG, Sony SR Codec, Bink 2.

## 4. Javasolt sorrend (határidők nélkül, logikusan, versengés nélkül)

1. **Állapot-igazítás** (dokumentum): a 2. szakasz eltéréseinek átvezetése a backlogba és az ütemtervbe.
2. **WavPack, APE** (A): ha a régi PR-ok kódja elérhető, port; különben újraírás/FFmpeg-port (általános engedély 2026-11-14).
3. **CB-M.1 + AVS2/AVS3 leképezés** (E/15–16): kicsi, gyors, kész dekóderekre.
4. **Nyílt specifikációjú tételek**: Theora/Uncompressed MKV, feliratok (17–18), EVC Main, DRA, AVS-audiók, Audio Vivid (forrás-ellenőrzéssel).
5. **Forráskeresés** a 📄/🔎 tételekhez (FFmpeg minta-archívum: `kodekek/ffmpeg-minta-tablazat.md`), eredmény md-ben.
6. **Tulajdonosi döntések** (MPEG-H, AC-4, EVS, HVQM, Sofdec stb.): kérdés Istvánnak, nem kezdjük el döntés nélkül.
7. K4 a végén.

Minden tétel: egy PR = egy téma, egy tétel = egy commit (`CB-x.y`), gate-ek zölden, minta nem kerül repóba.
A „Gazda: …” issue és a beolvasztás a gazda dolga (R1.7).

## 5. Jóváhagyásra váró döntések

1. Jóváhagyod-e, hogy a repó backlogját **frissítjük** (nem új dokumentum), és a heti ütem/dátumok törlődnek?
2. WavPack/APE: kezdhetem-e a hiány ellenőrzésével (régi tároló PR-jai), majd portolással?
3. Mehet-e a sorrend a 4. szakasz szerint? A ⚖️ tételek (MPEG-H, AC-4) maradnak-e döntésre várva?
