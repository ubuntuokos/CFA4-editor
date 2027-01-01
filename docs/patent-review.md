# Szabadalmi vizsgálat – nyilvántartás

> **Létrehozva:** 2026-10-27 · **Frissítve:** 2026-12-23 · **Szabály:** [ADR 0003](adr/ADR-0003-aswf-and-conversion-sources.md) 13. pont ·
> **Kapcsolódik:** Ubuntu-modell ([`licensing.md`](licensing.md) 7. pont, ADR 0003 12. pont)

Ebben a fájlban rögzül minden szabadalmi vizsgálat eredménye. Sorai a CFA4 által kezelt
formátumok, formátumonként és irányonként (dekódolás, kódolás, konténer írása/olvasása). A
**Komponens** oszlop minden CFA4-részt felsorol, amely az adott formátumot kezeli: saját crate,
hardveres út, FFmpeg-háttér ([ADR 0005](adr/ADR-0005-media-backends.md)), GStreamer, a
`cfa4-restricted-extras` csomag.

A szabadalmi kérdés független a szerzői jogi licenctől: egy szabad szoftver is megvalósíthat
szabadalommal védett formátumot.

## Hogyan kell kitölteni

- **Eredmény**: `függőben` (még nincs vizsgálva) · `szabad` (a terjesztést szabadalom nem
  korlátozza) · `korlátozott` (szabadalom vagy licencdíj érinti) · `tisztázatlan` (vizsgálva,
  nincs egyértelmű válasz).
- Ha az Eredmény nem `függőben`, a **Dátum** (ÉÉÉÉ-HH-NN) és a **Vizsgáló / forrás** kitöltése
  kötelező: ki vizsgálta (jogász, szervezet) és mire alapozta (jogi vélemény, szabadalmi pool
  listája, lejárati adatok, hivatalos nyilatkozat). A rövid indoklás a forrás után áll.
- **Csomag**: ahol a komponens ma van – `alap` vagy `kiegészítő` (`cfa4-restricted-extras`).
  `korlátozott` eredmény után a besorolásról a tulajdonos dönt (ADR 0003 13. pont), és a döntés
  ebbe az oszlopba kerül.
- Új kodek, konténer vagy kódolási út csak a saját sorával kerülhet be; a
  `python/tests/test_patent_register.py` ellenőrzi, hogy minden kodek- és konténer-crate szerepel.

*Ez a nyilvántartás nem jogi tanács, és nem helyettesíti a vizsgálatot.*

## Videó

| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |
|---|---|---|---|---|---|---|
| H.264 / AVC (High 10-ig) | dekódolás | `crates/h264`; `crates/platform` (VA-API, NVDEC); FFmpeg-háttér | alap | függőben | | |
| H.264 / AVC | kódolás | `crates/h264enc`; `crates/platform` (NVENC); x264 (FFmpeg-háttér) | alap; x264: kiegészítő | függőben | | |
| H.265 / HEVC (Main, Main 10, RExt 4:2:2 / 4:4:4, 12 bit) | dekódolás | `crates/hevc`; `crates/platform` (VA-API, NVDEC); FFmpeg-háttér | alap | függőben | | |
| H.265 / HEVC | kódolás | `crates/hevc` (szoftveres, Main / Main 10); `crates/platform` (NVENC); x265 (FFmpeg-háttér) | alap; x265: kiegészítő | függőben | | |
| H.266 / VVC | dekódolás | `crates/vvc` (NAL/SPS elemzés); `cfa4-vvc-decode` (VVdeC, külön folyamat, `/opt/cfa4/vvc`); FFmpeg-háttér (natív vvc, tartalék) | kiegészítő | tisztázatlan | 2026-12-29 | Claude (előkészítés, VVC-07c), nyilvános közlemények: Access Advance „VVC Advance” szabadalmi pool (2021 óta; 2022-ben 700 feletti, 61 országban érvényes, a szabványhoz lényegesnek ítélt szabadalom), és a Via LA HEVC/VVC programja (2024-től; a közlemény szerint Access Advance átvette); a használati jogot a pool szabadalomtulajdonosai szabják meg, a VVdeC BSD-3-Clause-Clear licence szabadalmi jogot nem ad. Nincs egyértelmű válasz: tulajdonosi felülvizsgálat és jogi vélemény szükséges; az alapcsomagban nincs, csak a `cfa4-restricted-extras`-ban |
| H.266 / VVC | kódolás | VVenC / FFmpeg `libvvenc` (VVC-03 után, `cfa4-restricted-extras`) | kiegészítő | tisztázatlan | 2026-12-29 | Ugyanaz a forrás és indoklás, mint a dekódolásnál; a kódolás csomagolása még nem készült el (VVC-07f), az export csak MP4. Tulajdonosi felülvizsgálat függőben |
| LCEVC (MPEG-5 Part 2, ISO/IEC 23094-2) | dekódolás (H.264 / HEVC T.35 SEI); felismerés (MP4 `lvc1`, TS 0x36) | `crates/lcevc` (az LCEVCdec 4.3.1 portja; a BSD-3-Clause-Clear licenc kifejezetten nem ad szabadalmi jogot) | alap | függőben | | |
| MPEG-5 EVC Baseline és Main (ISO/IEC 23094-1; a Main-ből csak a magas szintű szintaxis, RPL, cm_init, adcc, iqt – a Main további eszközei, pl. BTT, ATS, affin, ALF, DRA, még nincsenek) | dekódolás | `crates/evc` (a xevd portja; a Main eszközök a Baseline-tól eltérő szabadalmi helyzetűek lehetnek, a Main nyitott eszközei külön átvizsgálandók) | alap | függőben | | |
| DTS-UHD (ACE, XLL, objektumhang; ETSI TS 103 491) | felismerés és átengedés | `crates/isobmff`, `crates/mpegts`, `crates/smart-edit` | alap | függőben | | |
| AVS1-P2 Jizhun (GB/T 20090.2) | dekódolás | `crates/cavs` (az FFmpeg portja) | alap | függőben | | |
| AVS2-P2 Main / Main 10 (IEEE 1857.4, GB/T 33475.2) | dekódolás | `crates/avs2` (a davs2 1.7 portja; a GPL-2.0-or-later licenc kifejezett szabadalmi engedélyt nem ad) | alap | függőben | | |
| AVS3-P2 baseline (IEEE 1857.10, GB/T 33475.2) | dekódolás | `crates/avs3` (az uavs3d 1.2 portja; a BSD-3-Clause licenc kifejezett szabadalmi engedélyt nem ad) | alap | függőben | | |
| HDR Vivid (GY/T 358-2022, T/UWA 005.1-2022; dinamikus metaadat és tone mapping) | metaadat-elemzés és -írás, beágyazás (SEI, AVS, `cuvv`), tone mapping | `crates/hdrvivid` (HDR-VIVID-H1–H3, PR #1481, #1484; a szabvány szövegéből írt saját megvalósítás, UWA referenciakód nélkül). A szabványok bevezetője 10 szabadalmat nevez meg, mind Huawei Technologies Co., Ltd.: CN201810799589.4, CN201810797968.X, CN201810799603.0, CN201580085178.3, CN201680087579.7, CN201480076068.6, CN201580077269.2, CN201710266941.3, CN201810257073.7, CN201410101591.1 (a GY/T 358 szerint a 7., 8., 10. és 11. szakaszra). A tulajdonos a UWA IPR Policy szerint FRAND (nem jogdíjmentes) feltételű licencet vállalt, kétoldalú tárgyalással (27. cikk: az Egyesület nem licencel); más szabadalmak lehetségesek. István a kockázatot az Audio Vivid soraival azonos módon vállalta (UWA-szabványok terve, 2026-12-23) | alap | függőben | | |
| Microsoft Video 1 (CRAM) és Microsoft RLE | dekódolás | `crates/msvideo` (az FFmpeg portja) | alap | függőben | | |
| MPEG-1 / MPEG-2 videó (H.262) | dekódolás | `crates/mpeg2v`; FFmpeg-háttér | alap | függőben | | |
| MPEG-4 Part 2 (Visual) | dekódolás, kódolás | FFmpeg-háttér | alap | függőben | | |
| MPEG-4 Part 2 Simple Studio Profile (Sony SR) | dekódolás | `crates/sstp` (az FFmpeg portja) | alap | függőben | | |
| VC-1 / WMV | dekódolás | FFmpeg-háttér; GStreamer | alap | függőben | | |
| DV / DVCPRO 25 / 50, DVCPRO HD (IEC 61834-2, SMPTE 314M, SMPTE 370M) | dekódolás | `crates/dv`; FFmpeg-háttér | alap | függőben | | |
| DV / DVCPRO 25 (IEC 61834-2, SMPTE 314M) | kódolás (25 Mbit/s) | `crates/dv` | alap | függőben | | |
| AV1 | dekódolás | `crates/av1`; FFmpeg-háttér (dav1d) | alap | függőben | | |
| AV1 | kódolás | tervezett (rav1e) | – | függőben | | |
| AV2 | bitfolyam-elemzés (OBU, sequence header); dekódolás csak fejlesztői kapcsolóval (AV2-LAB) | `crates/av2`; `cfa4-av2-decode` segédprogram (dav2d, külön folyamat, ADR 0010) | alap | függőben | | |
| VP8 | dekódolás | `crates/vp8`; FFmpeg-háttér (libvpx) | alap | függőben | | |
| VP8 | kódolás | FFmpeg-háttér (libvpx) | alap | függőben | | |
| VP9 | dekódolás | `crates/vp9`; FFmpeg-háttér (libvpx) | alap | függőben | | |
| VP9 | kódolás | `crates/vp9` (0. profil); FFmpeg-háttér (libvpx) | alap | függőben | | |
| APV | dekódolás, kódolás | `crates/apv` | alap | függőben | | |
| Apple ProRes | dekódolás, kódolás | `crates/prores` | alap | függőben | | |
| DNxHD / DNxHR (VC-3) | dekódolás, kódolás | `crates/dnx` | alap | függőben | | |
| JPEG 2000 (Part 1) | dekódolás, kódolás (DCI 2K / 4K profilok) | `crates/j2k` | alap | függőben | | |
| HTJ2K (JPEG 2000 Part 15) | dekódolás, kódolás | `crates/j2k` (az OpenJPH blokkdekódolójának és blokk-kódolójának portja) | alap | függőben | | |
| GoPro CineForm (CFHD) | dekódolás, kódolás | `crates/cineform` (a CineForm SDK portja) | alap | függőben | | |
| JPEG XL | dekódolás | `crates/jxl` (a jxl-oxide portja) | alap | függőben | | |
| HEIF / HEIC állókép | olvasás (a képelemek HEVC-dekódolása a `crates/hevc` sorában) | `crates/heif` | alap | függőben | | |
| Animált WebP | dekódolás (VP8 / VP8L) | `crates/media` (a VP8-dekódolás a `crates/vp8` sorában) | alap | függőben | | |
| DNG / CinemaDNG (lossless JPEG) | dekódolás | `crates/dng` | alap | függőben | | |
| FFV1 (RFC 9043) | dekódolás | `crates/ffv1` | alap | függőben | | |
| SMPTE VC-2 (ST 2042-1) | dekódolás; QuickTime / MP4, AVI és Matroska olvasása | `crates/dirac` (a BBC VC-2 referencia-pszeudokódjának portja) | alap | függőben | | |
| Dirac (core szintaxis) | dekódolás; QuickTime / MP4, AVI és Matroska olvasása | `crates/dirac` (az FFmpeg Dirac-dekódolójának portja) | alap | függőben | | |
| Huffyuv (HFYU) | dekódolás | `crates/huffyuv` | alap | függőben | | |
| Ut Video | dekódolás | `crates/utvideo` | alap | függőben | | |
| Lagarith | dekódolás | `crates/lagarith` (az FFmpeg Lagarith-dekódolójának portja) | alap | függőben | | |
| DVB-felirat (EN 300 743) | dekódolás | `crates/dvbsub` | alap | függőben | | |
| VobSub (DVD sub-picture) | dekódolás | `crates/vobsub` | alap | függőben | | |
| Sorenson Video 1 (SVQ1) | dekódolás | `crates/svq1` (az FFmpeg SVQ1-dekódolójának portja) | alap | függőben | | |
| PGS (Blu-ray Presentation Graphic Stream) bitmap-felirat | dekódolás; `.sup` és Matroska (`S_HDMV/PGS`) olvasása | `crates/pgs` (saját, a nyilvános formátumleírásból) | alap | függőben | | |
| Microsoft MPEG-4 v1 / v2 / v3 (MS-MPEG4, MPG4 / MP42 / DIV3) | dekódolás | `crates/msmpeg4` (az FFmpeg MS-MPEG4-dekódolójának portja) | alap | függőben | | |
| Indeo 4 / 5 | dekódolás | `crates/indeo45` (az FFmpeg Indeo 4/5-dekódolóinak portja) | alap | függőben | | |
| Indeo 3 | dekódolás | `crates/indeo3` (az FFmpeg Indeo 3-dekódolójának portja) | alap | függőben | | |
| Autodesk FLIC (FLI / FLC) | dekódolás | `crates/flic` (az FFmpeg FLIC-dekódolójának portja) | alap | függőben | | |
| Indeo 2 | dekódolás | `crates/indeo` (az FFmpeg Indeo 2-dekódolójának portja) | alap | függőben | | |
| Sorenson Video 3 (SVQ3) | dekódolás | `crates/svq3` (az FFmpeg portja) | alap | függőben | | |
| Cinepak | dekódolás | `crates/cinepak` (az FFmpeg Cinepak-dekódolójának portja) | alap | függőben | | |
| Nintendo THP (JPEG-videó, THP ADPCM-hang) | dekódolás; `.thp` fájlok olvasása | `crates/thp` (az FFmpeg THP-demuxerének, MJPEG-dekóderének és ADPCM-dekóderének portja) | alap | függőben | | |
| Nintendo MobiClip (MOFLEX: MobiClip-videó, FastAudio, IMA ADPCM) | dekódolás; `.moflex` fájlok olvasása | `crates/mobiclip` (az FFmpeg moflex-demuxerének, MobiClip-dekóderének, FastAudio- és ADPCM-dekóderének portja) | alap | függőben | | |
| MagicYUV | dekódolás | `crates/magicyuv` (az FFmpeg MagicYUV-dekódolójának portja) | alap | függőben | | |
| RealVideo 1.0 / 2.0 (RV10, RV20) | dekódolás | `crates/realvideo` (az FFmpeg portja) | alap | függőben | | |
| RealVideo 3.0 / 4.0 (RV30, RV40) | dekódolás | `crates/realvideo` `rv34` (az FFmpeg portja) | alap | függőben | | |
| RealAudio Cook (RealAudio G2) | dekódolás | `crates/realaudio` (az FFmpeg portja) | alap | függőben | | |
| ATRAC1 (Sony) | dekódolás | `crates/realaudio` `atrac1` (az FFmpeg portja) | alap | függőben | | |
| RealAudio Lossless (RALF, RealNetworks) | dekódolás | `crates/realaudio` `ralf` (az FFmpeg portja) | alap | függőben | | |
| ATRAC3 (Sony) | dekódolás | `crates/realaudio` (az FFmpeg portja) | alap | függőben | | |
| ATRAC3plus (Sony) | dekódolás | `crates/realaudio` `atrac3p` (az FFmpeg portja) | alap | függőben | | |
| ATRAC9 (Sony) | dekódolás | `crates/realaudio` `atrac9` (az FFmpeg portja) | alap | függőben | | |
| ATRAC3 (Sony) | kódolás | `crates/atracenc` (az atracdenc 0.2.3 portja) | alap | függőben | | |
| RealAudio SIPR (ACELP.NET), RealAudio 1.0 (14.4, VSELP), RealAudio 2.0 (28.8, G.728-szerű LD-CELP) | dekódolás | `crates/realaudio` (az FFmpeg portja) | alap | függőben | | |
| Canopus HQ, HQA, HQX | dekódolás | `crates/canopus` (az FFmpeg portja) | alap | függőben | | |
| Theora (VP3) | dekódolás | `crates/theora` (az FFmpeg portja, a Xiph-specifikáció szerint) | alap | függőben | | |
| Hap (Hap, Hap Alpha, Hap Q, Hap Q Alpha, Hap Alpha-Only) | dekódolás | `crates/hap` | alap | függőben | | |
| Smacker Video (SMK2, SMK4) | dekódolás | `crates/smacker` (az FFmpeg portja) | alap | függőben | | |
| Bink Video (Bink 1, alfával) | dekódolás | `crates/bink` (az FFmpeg portja) | alap | függőben | | |

## Hang

| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |
|---|---|---|---|---|---|---|
| AAC | dekódolás, kódolás | `crates/aac`; FFmpeg-háttér | alap | függőben | | |
| AC-3 / E-AC-3 (Dolby Digital, Dolby Digital Plus) | dekódolás, kódolás | `crates/ac3`; FFmpeg-háttér | alap | függőben | | |
| Dolby TrueHD / MLP | dekódolás | `crates/truehd` (a truehd crate portja); Blu-ray MPEG-TS (AC-3 maggal) a `crates/mpegts` sorában | alap | függőben | | |
| Dolby Atmos (TrueHD-objektumok) | dekódolás, renderelés 7.1.4-re, DCP-exportban IAB-objektumként | `crates/truehd` | alap | függőben | | |
| DTS Coherent Acoustics, DTS-HD MA / HRA, DTS:X alap | dekódolás | `crates/dts` (az FFmpeg dca-dekódolójának portja) | alap | függőben | | |
| Auro-3D (Auro-Codec) | felismerés, magassági csatornák dekódolása 24 bites PCM-hordozóból | `crates/auro` | alap | függőben | | |
| IAB – Immersive Audio Bitstream (SMPTE ST 2098-2) | dekódolás, renderelés, írás; IAB MXF-ben | `crates/iab`; `crates/mxf` | alap | függőben | | |
| MPEG-1/2 Audio Layer I / II | dekódolás | `crates/mpa`; FFmpeg-háttér | alap | függőben | | |
| MP3 (MPEG Audio Layer III) | dekódolás | FFmpeg-háttér | alap | függőben | | |
| MP3 (MPEG Audio Layer III) | kódolás | FFmpeg-háttér (LAME) | alap | függőben | | |
| Opus | dekódolás | `crates/opus`; FFmpeg-háttér | alap | függőben | | |
| FLAC | kódolás | `crates/flac` | alap | függőben | | |
| Vorbis | dekódolás | FFmpeg-háttér; GStreamer | alap | függőben | | |
| WMA | dekódolás | FFmpeg-háttér; GStreamer | alap | függőben | | |
| Speex | dekódolás; Ogg Speex (`.spx`) olvasása | `crates/speex` (a libspeex portja) | alap | függőben | | |
| SMPTE LTC időkód (ST 12-1) és MIDI Timecode (MTC) | dekódolás, kódolás (hangjel, MIDI-üzenetek) | `crates/tcsync` | alap | függőben | | |
| G.711 (µ-law, A-law), G.722, IMA ADPCM, Microsoft ADPCM | dekódolás | `crates/adpcm` | alap | függőben | | |
| G.729, G.729 Annex B | dekódolás; nyers `.g729` fájlok olvasása | `crates/g729` (a bcg729 portja) | alap | függőben | | |
| Apple MACE 3:1 és 6:1 | dekódolás | `crates/mace` (az FFmpeg portja) | alap | függőben | | |
| DSP Group TrueSpeech | dekódolás | `crates/truespeech` (az FFmpeg portja) | alap | függőben | | |
| iLBC | dekódolás; `.lbc` fájlok olvasása | `crates/ilbc` (a WebRTC libilbc portja) | alap | függőben | | |
| QCELP (QCELP-13K) | dekódolás; `.qcp` fájlok olvasása | `crates/qcelp` (az FFmpeg portja) | alap | függőben | | |
| TTA (True Audio) | dekódolás; `.tta` és Matroska olvasása | `crates/tta` (a libtta portja) | alap | függőben | | |
| Dolby AC-4 (ETSI TS 103 190; első szakasz: SIMPLE mono/sztereó ASF) | dekódolás (csak könyvtár, a médiaforrás még nem nyitja meg) | `crates/ac4` (a nyilvános ETSI-specifikációból írt saját dekóder) | alap | függőben | | |
| Audio Vivid (GY/T 363-2023 / T/UWA 009.1; első szakasz: AASF/AATF fejlécek) | dekódolás (csak könyvtár, a médiaforrás még nem nyitja meg) | `crates/audiovivid` (a szabvány szövegéből írt saját dekóder). A szabvány bevezetője kb. 58 szabadalmat sorol fel a 7.3–7.7., 7.9., 7.10., 7.13., D.1–D.2. és E.2–E.4. szakaszokra; tulajdonosaik: Huawei Technologies Co., Ltd. (a legtöbb), Tsinghua University (többek közt a 6. fejezet és az A. melléklet, 7.5.), Beijing Bytedance, valamint további bejelentők (a teljes lista a szabvány bevezetőjében). István a kockázatot a „mindet el kell készíteni” döntéssel vállalta (2026-12-20) | alap | függőben | | |
| WavPack | dekódolás; `.wv` és Matroska (`A_WAVPACK4`) olvasása | `crates/wavpack` (az FFmpeg portja) | alap | függőben | | |
| Monkey's Audio (APE) | dekódolás; `.ape` fájlok olvasása | `crates/ape` (az FFmpeg portja) | alap | függőben | | |
| NTT TwinVQ (VQF) | dekódolás; `.vqf`, `.vql`, `.vqe` fájlok olvasása | `crates/twinvq` (az FFmpeg vqf-demuxerének és TwinVQ-dekóderének portja) | alap | függőben | | |
| Voxware MetaSound | dekódolás; WAV (0x0075) fájlok olvasása | `crates/twinvq` (az FFmpeg MetaSound-dekóderének portja) | alap | függőben | | |
| Yamaha ADPCM, Dialogic OKI ADPCM | dekódolás; WAV (0x0020, 0x0010) olvasása | `crates/yamaha-oki` (az FFmpeg adpcm.c portja) | alap | függőben | | |
| Nintendo BRSTM / BFSTM / BCSTM (PCM, DSP ADPCM) | dekódolás; `.brstm`, `.bfstm`, `.bcstm` fájlok olvasása | `crates/nstream` (az FFmpeg brstm/bfstm-demuxerének és ADPCM-dekóderének portja) | alap | függőben | | |
| DSD (DSF, DSDIFF) | dekódolás és kódolás; olvasás és DSF-írás; `.dsf`, `.dff` fájlok, DSD64 és DSD128 kivitel | `crates/dsd` (saját kód a Sony DSF 1.01 és a Philips DSDIFF 1.5 nyilvános specifikációja alapján) | alap | függőben | | |
| Shorten | dekódolás; `.shn` fájlok olvasása | `crates/shorten` (az FFmpeg Shorten-dekódolójának portja) | alap | függőben | | |
| CRI ADX | dekódolás; `.adx` fájlok olvasása | `crates/adx` (az FFmpeg ADX-dekódolójának portja) | alap | függőben | | |
| CRI HCA | dekódolás (kulcsos titkosítással is); `.hca` fájlok olvasása | `crates/hca` (az FFmpeg HCA-dekódolójának portja) | alap | függőben | | |
| TAK (Tom's lossless Audio Kompressor) | dekódolás; `.tak` fájlok olvasása | `crates/tak` (az FFmpeg TAK-dekódolójának portja) | alap | függőben | | |
| Smacker Audio | dekódolás | `crates/smacker` (az FFmpeg portja) | alap | függőben | | |
| Bink Audio (RDFT, DCT) | dekódolás | `crates/bink` (az FFmpeg portja) | alap | függőben | | |
| Interplay ACM | dekódolás; `.acm` fájlok olvasása | `crates/acm` (az FFmpeg Interplay ACM-dekódolójának portja) | alap | függőben | | |
| AMV (video, IMA ADPCM-hang) | dekódolás; `.amv` fájlok olvasása | `crates/amv` (az FFmpeg AMV-dekódolóinak portja) | alap | függőben | | |
| id RoQ (video, DPCM-hang) | dekódolás; `.roq` fájlok olvasása | `crates/roq` (az FFmpeg id RoQ-dekódolóinak portja) | alap | függőben | | |
| Interplay MVE (video, DPCM-hang) | dekódolás; `.mve` fájlok olvasása | `crates/mve` (az FFmpeg Interplay-dekódolóinak portja) | alap | függőben | | |
| QDesign Music 1 (QDMC) | dekódolás; QuickTime-fájlok olvasása | `crates/qdmc` (az FFmpeg QDMC-dekódolójának portja) | alap | függőben | | |
| QDesign Music 2 (QDM2) | dekódolás; QuickTime-fájlok olvasása | `crates/qdm2` (az FFmpeg QDM2-dekódolójának portja) | alap | függőben | | |
| AMR-NB, AMR-WB | dekódolás | `crates/amr` (az opencore-amr portja) | alap | függőben | | |
| Musepack SV7, SV8 | dekódolás; `.mpc` fájlok olvasása | `crates/musepack` (a libmpcdec portja) | alap | függőben | | |

## Konténerek

| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |
|---|---|---|---|---|---|---|
| MP4 / MOV (ISO BMFF, QuickTime) | olvasás, írás | `crates/isobmff` | alap | függőben | | |
| Matroska / WebM | olvasás, írás | `crates/matroska` | alap | függőben | | |
| MXF | olvasás, írás | `crates/mxf` | alap | függőben | | |
| MPEG-2 TS / PS (AVCHD, VOB) | olvasás | `crates/mpegts` | alap | függőben | | |
| MPEG-2 TS: AVS2 / AVS3 videó és Audio Vivid leképezése (T/UWA 012.2-2023: stream_type 0xD2 / 0xD4 / 0xD5, leírók, PES-időbélyeg; HDR Vivid leírók: T/UWA 005.2-1-2026) | felismerés és elemzés (olvasás; a TS-író csak külön kérésre) | `crates/mpegts` (UWA-U4; saját megvalósítás a szabvány szövegéből). A T/UWA 012.2, 012.3, 012.7 és 005.2-1 szövege nem nevez meg szabadalmat; a hozzájuk tartozó videó- és hangkodekek, valamint a HDR Vivid szabadalmai a saját soraikban vannak (AVS2-P2, AVS3-P2, Audio Vivid, HDR Vivid) | alap | függőben | | |
| SMPTE ST 2110-20 (tömörítetlen kép RTP-n, RFC 4175), RTP, SDP | csomagolás, bontás | `crates/st2110` | alap | függőben | | |
| AVI / OpenDML | olvasás | `crates/avi`; FFmpeg-háttér | alap | függőben | | |
| Ogg | olvasás | `crates/ogg` | alap | függőben | | |
| RealMedia (`.rm`, `.rmvb`) | olvasás | `crates/realmedia` (az FFmpeg portja) | alap | függőben | | |
| Smacker (`.smk`) | olvasás | `crates/smacker` (az FFmpeg portja) | alap | függőben | | |
| Bink (`.bik`) | olvasás | `crates/bink` (az FFmpeg portja) | alap | függőben | | |
| ASF | olvasás | FFmpeg-háttér; GStreamer | alap | függőben | | |
| AAF (Compound File Binary) | olvasás, írás | `crates/cfb` | alap | függőben | | |
| Konténer- és kodekközpont | olvasás | `crates/codecs` (a fenti sorok formátumai) | alap | függőben | | |

## Hátterek és exportutak

| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |
|---|---|---|---|---|---|---|
| FFmpeg-háttér: a fenti sorok „FFmpeg-háttér” bejegyzései és a csak FFmpeg-gel megnyitható formátumok | dekódolás (tartalékút a saját motor mögött, ADR 0005) | `crates/ffmpeg` (a CFA4 FFmpeg alap-buildje); x264 / x265: `--restricted` build | alap; `--restricted` build: kiegészítő | függőben | | |
| Smart Cut / Smart Render: H.264, HEVC, AV1, MPEG-2 videó | bitfolyam-elemzés (GOP-index), csomagmásolás, határ-újrakódolás (`crates/h264enc`) | `crates/smart-edit` | alap | függőben | | |
| KTX2 textúra-konténer és a benne lévő tömörítések: UASTC és ETC1S (Basis Universal), ASTC 4×4 / 6×6, BC1–BC7 átkódolás | kódolás, átkódolás, ellenőrzés (a `ktx` v4.4.2 worker; a terv: CFA4-TECH-INTEL-TSNC-001, P3) | `crates/texture-ktx`, `crates/texture-orch` (a `crates/texture-host` futtatja a workert; a `texture-orch` csak vezényli a `texture-ktx`-et, saját kódolót nem tartalmaz; a KTX-Software és a Basis Universal Apache-2.0, a szabadalmi vizsgálat még nem történt meg) | alap (a crate); a `ktx` worker: külön letöltés | függőben | | |
| NNTC (Non-Neural Texture Compression): PBR-anyagkészlet két latens textúrára (BC4/BC5 + 8 bit) és affin dekóderre kódolása | kódolás (a `nntc_encode` worker, csak CPU-ág; a terv: CFA4-TECH-INTEL-TSNC-001, P4) | `crates/texture-nntc` (a `crates/texture-host` futtatja a workert; a donor Apache-2.0, védekező nyilvános közzététellel (`PRIOR_ART_DISCLOSURE.md`), a szabadalmi vizsgálat még nem történt meg; a P4-6 kapuja előtt kell) | alap (a crate); a `nntc_encode` worker: külön letöltés | függőben | | |

## Képfeldolgozó eljárások

A CFA4-IMAGE-INTELLIGENCE-001 K3 gyógyító ecsetje. Az állapot a Google Patents jelzése szerint
(2026-12-25), nem jogi vélemény.

| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |
|---|---|---|---|---|---|---|
| Poisson-egyenletes beillesztés (Pérez, Gangnet, Blake 2003), rögzített forrásgradienssel, kontrasztigazítás nélkül | képfeldolgozás | `crates/render` (`paint/heal.rs`) | alap | tisztázatlan | 2026-12-25 | a terv készítője, Google Patents: US 6,587,592 lejártként (2021-11), US 6,856,705 díjfizetés hiányában megszűntként (2017) jelölve. US 7,605,821 (textúrakontraszt-igazító Poisson-szerkesztés) élőként jelölve 2028-03-17-ig: kontrasztigazítást nem valósítunk meg |
