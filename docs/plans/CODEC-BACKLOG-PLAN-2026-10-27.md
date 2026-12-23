# Kodek-backlog végrehajtási terv

> **Elsőbbség és érvényesség:** az élő lista és az állapot a [CFA4-editor-kodek-allapot-es-terv.md](CFA4-editor-kodek-allapot-es-terv.md) (JÓVÁHAGYVA, 2026-12-06); ez a fájl a 2026-11-21-i alap; a heti 2 tétel és a 2027-08-15-i végdátum **elavult**. István 2026-11-30-i döntése szerint **nincs határidő**: a heti ütem, a „Kezdete” dátumok és a ⚖️/📄 határidők érvénytelenek, csak a sorrend érvényes. (CFA4-PLANS-DUPLIKACIO-001, 3. fejezet, István jóváhagyta 2026-12-19)

> **Utolsó frissítés:** 2026-12-23 (István jóváhagyta) · **Változás:** minor (állapotkorrekció a `crates/` alapján, István 2026-12-12-i ejtési döntései) · **Forrás:** [CODEC-BACKLOG-2026-10-27.md](CODEC-BACKLOG-2026-10-27.md)

A [CODEC-BACKLOG-2026-10-27.md](CODEC-BACKLOG-2026-10-27.md) 82 tétele heti ütemezésben. **Követelmény: minden héten
legalább 2 tétel elkészül** (a tulajdonos döntése, 2026-10-27). Így a backlog 41 hét alatt fogy el:
**2026-11-02-tól 2027-08-15-ig**. Ha egy héten több is elkészül, a következő tételek előrébb jönnek.

Az ütemterv a meglévő kodekmunkával (M9, B3) **párhuzamosan, alacsony prioritással** fut. Ha a
backlognak meg kell várnia az M9 és a B3 lezárását, minden dátum ugyanannyi héttel tolódik.

> **Állapotfelmérés és döntések, 2026-12-12 és 2026-12-23 (István jóváhagyta 2026-12-23):**
> - **Ellentmondás eldöntve:** az AVS Audio, AVS2 Audio és AVS3 Audio, valamint az AVS2 3D/Multiview, AVS3 panoráma/immerszív, AVS3 RTC Speech és AVS3 Immersive Media sorok ✅ jelölése **téves volt** (a `crates/` alatt csak `avs2`, `avs3`, `cavs` videó-crate van); a ✅ jelek lekerültek.
> - **István döntése, 2026-12-12 (ejtve):** AVS Audio, AVS2 Audio, AVS3 Audio, Sofdec.Prime, TPG, SMT, PSP PMF, APE < 3.93. Forrás: `kodekek/forraskeresés-2026-12-12.md`.
> - **István döntése, 2026-12-12 (mehet):** Nintendo HVQM4 (a `h4m` crate LGPL-2.0-or-later portja, átvett-kód sorral), `cfa4-hvqm4` (CB-29.3).
> - **István döntése, 2026-12-20 („mindet el kell készíteni, ne várj jelölésre”):** felváltja a „külön kivétel nélkül nem portolunk” tilalmat. Az MPEG-H 3D Audio, AC-4, DRA hang, EVS és Audio Vivid elkészítendő, **kizárólag nyilvános specifikációból, tiszta szobában** (R3.2: nem GPL-3-kompatibilis vagy nem ellenőrizhető licencű kód, pl. Fraunhofer FDK MPEG-H, 3GPP EVS referencia C-kód, Dolby kód nem vehető át). Ahol nincs megszerezhető nyílt spec vagy forrás, a tétel forráshiány miatt vár, és ezt jelezni kell.
> - **Állapot 2026-12-23:** ✅ EVC Main (PR #716, IBC, csempék/szeletek, DRA-eszköz), ✅ Matroska USF cue-dekódolás (#1203), AC-4 első szakasz (#1204: SIMPLE mono/sztereó; A-SPX, A-CPL, SSF, többcsatornás módok nyitottak), Audio Vivid: a teljes GY/T 363-2023 / T/UWA 009.1-2022 szöveg megvan, a `cfa4-audiovivid` megvalósítás szakaszosan folyik. HVQM4 (#791) a `main`-ből egy köteg-visszavonással kikerült; a Gazda dönt.
> - **Még forrásra várnak:** EVS (a bitpontos táblák csak a 3GPP referencia C-kódban vannak), DRA hang (nincs nyilvános spec), MPEG-H 3D Audio (fizetős ISO-szabvány, a Fraunhofer-licenc nem GPL-3-kompatibilis).
> - **Nyitva, nincs kód, nincs forrás:** Sofdec2 (konténer), AVS2 3D/Multiview, AVS3 panoráma/immerszív profilok, AVS3 RTC Speech, AVS3 Immersive Media.

> **Állapotfelmérés, 2026-12-06 (jóváhagyva: [CFA4-editor-kodek-allapot-es-terv.md](CFA4-editor-kodek-allapot-es-terv.md), CFA4-editor `main` 00922291 alapján):** István 2026-11-30-i döntése szerint
> **nincs határidő, minden azonnal**: a „Kezdete” oszlop dátumai, a heti 2 tétel és a 📄/⚖️ határidők érvénytelenek, csak a sorrend
> marad. A ✅ jelölések a `crates/` tényleges tartalmához igazítva (a WavPack és a Monkey's Audio ✅ jelölése korábban téves
> volt, nem volt kód; PR: CB-5.1, CB-5.2). Hátralévő tételek: EVS, AVS Audio / AVS2 Audio / AVS3 Audio, Audio Vivid, DRA,
> EVC Main profil, MPEG-H és AC-4 (⚖️ döntés), Sofdec, HVQM, PSP PMF, Voxware, AVS-speciális profilok, K4, és a Matroska-kiegészítés
> (CB-M.1 és társai).

## Mikor „kész” egy tétel

1. Saját pure-Rust dekóder `unsafe` nélkül, nyilvános leírásból, vagy engedélyezett licencű megvalósítás nyilvántartott portjaként ([licensing.md](../licensing.md) §3, §5) ([`docs/rules/assets.md`](../../docs/rules/assets.md) §2) ([`docs/rules/never-crash.md`](../../docs/rules/never-crash.md) §0, §3), új L0 crate-ben vagy a meglévőben. Az FFmpeg-tartalékon át működés nem elég (tulajdonosi döntés, 2026-11-08).
2. Be van kötve az importba (a megfelelő konténerben: AVI, MOV, MKV, MP4, Ogg, nyers fájl).
3. ffmpeg-orákulumteszt (bitpontos, vagy veszteséges hangnál SNR-határ), generált fixture-ökkel a `target/fixtures/` alatt.
4. Crate-README, valamint egy sor a [codec-parity.md](../codec-parity.md)-ben; a tétel kikerül a [CODEC-BACKLOG-2026-10-27.md](CODEC-BACKLOG-2026-10-27.md)-ből.
5. A minőségi kapuk zöldek ([CLAUDE.md](../../CLAUDE.md)); egy tétel = egy commit (`CB-<hét>.<1|2>: <kodek>`).

Az enkódolás nem része a tételnek, csak ha a sor külön jelzi.

## Döntési kapuk

| Jel | Jelentés | Határidő |
|---|---|---|
| ⚖️ | Licenc / szabadalom (MPEG-H, AC-4): tulajdonosi döntés kell | A 21. hétig (2027-03-22) |
| 📄 | Nincs teljes nyilvános specifikáció: tulajdonosi döntés kell (port engedélyezett licencű megvalósításból, vagy kimarad) | A K2-esekre a 9. hétig (2026-12-28), a K3-asokra a 22. hétig (2027-03-29) |

Ha egy tételre a döntés nemleges vagy késik, az a hét a következő szabad tétellel telik meg, így a
heti 2 tétel nem csúszik. A nemleges döntésű tételek kikerülnek a backlogból.

**Tulajdonosi döntés, 2026-11-14 (azok a 📄 tételek, amelyekhez az FFmpeg 9.0.2-ben sincs dekóder):**

- **Kimarad:** OptimFROG (csak zárt gyártói SDK), Sony SR Codec (nincs nyilvános leírás, sem nyílt
  megvalósítás), Bink 2 (nincs nyílt dekóder). A helyükre a fenti szabály szerint a következő
  szabad tétel lép.
- **🔎 Előbb forráskeresés, utána tulajdonosi döntés** (a K3-as határidőig, 2027-03-29): Nintendo
  HVQM / HVQM4, Sofdec.Prime, BCSTM, PSP PMF-konténer (a PMF tartalma, a H.264 és az ATRAC3plus
  külön tétel vagy már megvan). Ha van engedélyezett licencű forrás, port
  ([`docs/rules/assets.md`](../../docs/rules/assets.md) §2); ha nincs, kimarad.
- **A BFSTM mehet:** a BFSTM-demuxer és a DSP ADPCM az FFmpegből portolható; a tétel BCSTM-része 🔎.
- **MagicYUV és Shorten: port** (tulajdonosi döntés, 2026-11-14). Nincs nyilvános specifikációjuk;
  az FFmpeg 9.0.2 `libavcodec/magicyuv.c` és `libavcodec/shorten.c` LGPL-2.1-or-later, ezért a
  portjuk megengedett ([`docs/rules/assets.md`](../../docs/rules/assets.md) §2, [licensing.md](../licensing.md) §3, a port
  bekerül a §5 nyilvántartásba). A MagicYUV a következő tétel, a 2. hét helyén.
- A többi 📄 tétel (amelyekhez van FFmpeg-dekóder) és a ⚖️ tételek döntése továbbra is nyitott.

## Ütemterv

Sávok: K1 az 1–6. hét, K2 a 7–22. hét, K3 a 23–40. hét, K4 a 40–41. hét.

| Hét | Kezdete | Sáv | 1. tétel | 2. tétel |
|---|---|---|---|---|
| 1 | 2026-11-02 | K1 | ✅ FFV1 | ✅ Huffyuv |
| 2 | 2026-11-09 | K1 | ✅ Ut Video | ✅ MagicYUV (port, következő tétel) |
| 3 | 2026-11-16 | K1 | ✅ Lagarith 📄 | ✅ HAP |
| 4 | 2026-11-23 | K1 | ✅ G.711 / G.722 | ✅ ADPCM (IMA, Microsoft) |
| 5 | 2026-11-30 | K1 | ✅ WavPack (PR #90) | ✅ Monkey's Audio (APE, ≥3.93, PR #90) |
| 6 | 2026-12-07 | K1 | ✅ Speex | ✅ AMR-NB / AMR-WB |
| 7 | 2026-12-14 | K2 | ✅ Matrox MPEG-2 I-frame (ellenőrzés + teszt) | ✅ VC-2 |
| 8 | 2026-12-21 | K2 | ✅ Dirac | ✅ Canopus HQ / HQX |
| 9 | 2026-12-28 | K2 | ✅ TTA | ✅ Shorten (port) |
| 10 | 2027-01-04 | K2 | ✅ TAK 📄 | ✅ Musepack SV7 / SV8 |
| 11 | 2027-01-11 | K2 | ~~OptimFROG~~ kimarad (2026-11-14) | ✅ G.729 |
| 12 | 2027-01-18 | K2 | ✅ iLBC | EVS (elkészítendő nyilvános specből; bitpontos táblák forrásra várnak, 2026-12-20) |
| 13 | 2027-01-25 | K2 | ✅ RealVideo RV10 / RV20 📄 | ✅ RealVideo RV30 / RV40 📄 |
| 14 | 2027-02-01 | K2 | ✅ RealAudio Cook 📄 | ✅ RealAudio SIPR, 14.4 / 28.8 📄 |
| 15 | 2027-02-08 | K2 | ✅ ATRAC3 📄 | ✅ ATRAC3plus 📄 |
| 16 | 2027-02-15 | K2 | ✅ ATRAC9 📄 | ~~Sony SR Codec~~ kimarad (2026-11-14) |
| 17 | 2027-02-22 | K2 | ✅ MPEG-5 EVC (Baseline és Main, PR #716) | ✅ LCEVC |
| 18 | 2027-03-01 | K2 | ✅ AVS1 / AVS+ | ✅ AVS2 |
| 19 | 2027-03-08 | K2 | ✅ AVS3 | ~~AVS Audio~~ ejtve (2026-12-12) |
| 20 | 2027-03-15 | K2 | ~~AVS2 Audio~~ ejtve (2026-12-12; a ✅ téves volt) | ~~AVS3 Audio~~ ejtve (2026-12-12; a ✅ téves volt) |
| 21 | 2027-03-22 | K2 | Audio Vivid (`cfa4-audiovivid` szakaszosan folyik; GY/T 363-2023 megvan, 2026-12-23) | DRA hang (elkészítendő; nyilvános spec forrásra vár, 2026-12-20) |
| 22 | 2027-03-29 | K2 | MPEG-H 3D Audio ⚖️ (elkészítendő; ISO-spec forrásra vár, 2026-12-20) | AC-4 ⚖️ (első szakasz kész, PR #1204; 2026-12-20) |
| 23 | 2027-04-05 | K3 | ✅ Bink Video 📄 | ~~Bink 2~~ kimarad (2026-11-14) |
| 24 | 2027-04-12 | K3 | ✅ Bink Audio 📄 | ✅ Smacker + Smacker Audio 📄 |
| 25 | 2027-04-19 | K3 | ✅ id RoQ 📄 | ✅ Interplay MVE + ACM 📄 |
| 26 | 2027-04-26 | K3 | ✅ CRI ADX | ✅ CRI HCA |
| 27 | 2027-05-03 | K3 | ~~Sofdec.Prime~~ ejtve (2026-12-12) | Sofdec2 (konténer) 📄 (nincs kód, nyitott) |
| 28 | 2027-05-10 | K3 | ✅ Nintendo THP 📄 | ✅ Nintendo Mobiclip 📄 |
| 29 | 2027-05-17 | K3 | Nintendo HVQM / HVQM4 (CB-29.3, port jóváhagyva 2026-12-12, folyamatban) | ✅ Nintendo DSP ADPCM + BRSTM 📄 |
| 30 | 2027-05-24 | K3 | ✅ BFSTM (port) + BCSTM 📄🔎 | ~~PSP MPEG-4 AVC (PMF)~~ ejtve (2026-12-12) |
| 31 | 2027-05-31 | K3 | ✅ Yamaha + OKI ADPCM 📄 | ✅ NTT TwinVQ 📄 |
| 32 | 2027-06-07 | K3 | ✅ AMV Video 📄 | ✅ Cinepak |
| 33 | 2027-06-14 | K3 | ✅ Intel Indeo 2 / 3 📄 | ✅ Intel Indeo 4 / 5 📄 |
| 34 | 2027-06-21 | K3 | ✅ Sorenson Video 1 📄 | ✅ Sorenson Video 3 📄 |
| 35 | 2027-06-28 | K3 | ✅ Microsoft RLE + Video 1 📄 | ✅ Autodesk FLIC / FLC |
| 36 | 2027-07-05 | K3 | ✅ HuffYUV MT | ✅ QDesign Music 2 📄 |
| 37 | 2027-07-12 | K3 | ✅ Voxware MetaSound (CB-37.1, `cfa4-twinvq`) | ✅ TrueSpeech 📄 |
| 38 | 2027-07-19 | K3 | ✅ Apple MACE 3 / 6 📄 | ✅ QCELP |
| 39 | 2027-07-26 | K3 | AVS2 3D / Multiview (nincs kód, nyitott; a ✅ téves volt) | AVS3 panoráma / immerszív profilok (nincs kód, nyitott; a ✅ téves volt) |
| 40 | 2027-08-02 | K3 / K4 | AVS3 RTC Speech (nincs kód, nyitott; a ✅ téves volt) | ~~TPG~~ ejtve (2026-12-12) |
| 41 | 2027-08-09 | K4 | ~~SMT (Smart Media Transport)~~ ejtve (2026-12-12) | AVS3 Immersive Media (nincs kód, nyitott; a ✅ téves volt) |

## Kiegészítő tételek (Matroska-lefedettség, 2026-11-21)

A [backlog](CODEC-BACKLOG-2026-10-27.md) „Matroska-lefedettségi kiegészítés” szakasza a heti ütemet
**nem tolja el**, a 41 hét és a határidők nem változnak.

| Tétel | Mikor | Megjegyzés |
|---|---|---|
| **CB-M.1** MKV-leképezések kész dekóderekre (`V_CAVS`, `V_REAL/*`, `A_REAL/*`, `V_JPEG2000`, `A_ALAC`, VFW FourCC: Ut Video, HAP, DV) | a heti 2 tételen felül, bármelyik héten | kb. 1–2 nap, ellenőrző teszttel; egy commit, `CB-M.1: Matroska-leképezések` |
| `V_AVS2`, `V_AVS3` leképezése | ✅ PR #104 (beolvasztásra vár); `A_WAVPACK4` a PR #90-ben | csak leképezés |
| ✅ Theora és `V_UNCOMPRESSED` MKV-ben (a `main`-ben van); ✅ PGS (CB-M.5, `cfa4-pgs`), ✅ DVB-felirat és VobSub (CB-M.6, `cfa4-dvbsub`, `cfa4-vobsub`); `S_TEXT/ASCII` SubRip-ként leképezve; nyitott: USF (a `Codec::Usf` csak leképezés, szöveg-cue-dekódolás nincs) | szabad hetekre | nyílt specifikáció |
| ✅ ATRAC1; ✅ MS MPEG-4 v3 (CB-M.4, `cfa4-msmpeg4`); ✅ MS MPEG-4 v1/v2 (CB-M.9, PR #224); ✅ RealAudio RALF (CB-M.7); ✅ QDMC (CB-M.8, `cfa4-qdmc`) | kész | licensing.md §5 nyilvántartás |
| S_HDMV/TEXTST, S_ARIBSUB 📄 | döntésre vár (a 2026-12-28-i határidő érvénytelen, 2026-11-30) | nemleges döntésnél kimarad |

## Követés

Minden hét végén a hét két tételét pipálni kell ebben a fájlban (✅ a tétel neve elé), és ha
valamelyik nem készült el, a következő hétre kell vinni a pótlással együtt.

## HDR Vivid (T/UWA 005, felvéve 2026-12-23, István jóváhagyta)

Nincs dátum, nincs heti ütem: sorrendben, azonnal. Nem hangkodek, hanem HDR-kezelés.

| Tétel | Tartalom | Forrás | Állapot |
|---|---|---|---|
| HDR Vivid metaadat-elemző és író (T/UWA 005.1-2022 statikus és dinamikus metaadat szintaxisa; 005.2-1-2026 beágyazás ES-ben) | önálló crate, szintaxis-elemzés, kiírás, ellenséges bemenetű tesztek | T/UWA 005.1-2022, 005.2-1-2026 (nyilvános) | külön szálban készül |
| HDR Vivid tone mapping (005.1 számítási rész) | tone mapping a HDR-motorba | T/UWA 005.1-2022 | a metaadat-elemző után |

Szabály: csak a szabvány szövegéből, tiszta szobában; UWA referenciakód nem használható.

## Revíziótörténet

| Dátum | Változás | Összefoglaló |
|---|---|---|
| 2026-12-23 | minor | István jóváhagyta (2026-12-23): új tétel a HDR Vivid (T/UWA 005.1-2022 metaadat és tone mapping, 005.2-1-2026 beágyazás), a metaadat-elemző külön szálban készül; a 2026-12-20-i döntés szerint az MPEG-H, AC-4, DRA hang, EVS és Audio Vivid elkészítendő (nyilvános specifikációból, tiszta szobában); az Audio Vivid megkapta a teljes szabványszöveget. |
| 2026-12-12 | minor | Állapotkorrekció a `crates/` alapján: az AVS2/AVS3 Audio, AVS2 3D/Multiview, AVS3 panoráma/immerszív, RTC Speech és Immersive Media ✅ jelölése téves volt (nincs kód), lekerült. István döntése: ejtve az AVS/AVS2/AVS3 Audio, a Sofdec.Prime, a TPG, az SMT, a PSP PMF és az APE < 3.93; a HVQM4 portja jóváhagyva (CB-29.3); a Voxware és a CB-M.4–M.9 tételek ✅ |
| 2026-11-21 | minor | Matroska-lefedettségi kiegészítés (CB-M.1 és a hozzá tartozó tételek) a heti ütemen kívül; a hetek és a határidők nem változtak |
| 2026-11-21 | patch | Pipálva (✅) a Cinepak (CB-32.2, FFmpeg n7.1.1 port, a 2026-11-14-i általános engedély alapján) |
| 2026-11-21 | patch | Pipálva (✅) a CRI ADX és a CRI HCA (CB-26.1, CB-26.2): az FFmpeg n9.0.2 LGPL-2.1+ dekóderének portja a tulajdonos 2026-11-14-i általános engedélyével; a backlogból kikerültek |
| 2026-11-14 | minor | Tulajdonosi döntés: a MagicYUV és a Shorten az FFmpeg LGPL-2.1+ dekóderének portjaként készül; a MagicYUV a következő tétel |
| 2026-11-14 | minor | Tulajdonosi döntés: az OptimFROG, a Sony SR Codec és a Bink 2 kimarad; a HVQM / HVQM4, a Sofdec.Prime, a BCSTM és a PMF előbb forráskeresés (🔎); a BFSTM portként mehet. Dátumok nem változtak |
| 2026-11-13 | patch | Pipálva (✅) a beolvasztott vagy zöld CI-vel a beolvasztási gazdának (#781) átadott tételek: FFV1, Huffyuv, Ut Video, HAP, G.711 / G.722, ADPCM, WavPack, APE, Speex, AMR, Matrox MPEG-2, VC-2, Dirac, Canopus HQ / HQX, TTA, Musepack, G.729, iLBC. Nyitott: MagicYUV és Shorten (tulajdonosi döntésre vár), a 📄 tételek |
| 2026-11-13 | minor | A „kész” 1. feltétele és a 📄 kapu indoklása az docs/rules/assets.md §2-höz igazítva (port megengedett, ha a licenc engedélyezett és nyilvántartott). Az ütemterv és a határidők nem változtak |
| 2026-11-09 | minor | A Lagarith 📄 lett (nincs teljes nyilvános leírás, ffmpeg-kódoló sincs): a tulajdonos 2026-12-28-ig dönt róla, addig a 4. hét tételei (G.711 / G.722, ADPCM; #818) jöttek előre |
| 2026-11-09 | minor | A H.266 / VVC kivéve: saját, jóváhagyott terve van (CFA4-VVC-PLAN-001, #721). 82 tétel, 41 hét (2027-08-15-ig); a 22. héttől minden tétel egy hellyel előrébb jött. A 2. hét MagicYUV-ja tulajdonosi döntésre vár, ezért a HAP (CB-3.2) előrejött |
| 2026-11-08 | major | Áthelyezve a CFA4-AI_modules tárolóból a CinemaFundArchitecture4-be. Kivéve a CineForm, a JPEG XL, az AVIF, a DTS, a DTS-HD MA és a TrueHD (itt már megvan vagy tervben van); 83 tétel, 42 hét, a döntési határidők újraszámolva |
| 2026-10-27 | major | Létrehozva: 89 tétel, heti 2, 45 hét (2026-11-02 – 2027-09-12), döntési kapukkal |
