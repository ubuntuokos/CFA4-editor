# Matroska codec-lista lefedettségi hiánylista

Forrás: draft-ietf-cellar-codec-21 (Matroska Media Container Codec Specifications). Újraírva 2026-12-06-án. Összevetve: `ubuntuokos/CFA4-editor` main (2026-12-06 13:37), docs/codec-parity.md, a kodek-backlog (`docs/plans/CODEC-BACKLOG-2026-10-27.md`), a nyitott PR-ok (#90, #104) és a Matroska-leképezés kódja (`crates/matroska/src/codec.rs`, `crates/codecs/src/mkv.rs`).
Az FFmpeg-fallback nem számít késznek. Két réteget külön jelölök: **Dekóder** (van-e saját Rust dekóder) és **MKV** (megnyitja-e a CFA4 a Matroska-ban a codec ID alapján).

Fontos általános megállapítás: több kodeknek van dekódere, de a Matroska-leképezése hiányzik (a `map_codec` ismeretlen ID-t `Codec::Other`-ként ad át, és csak néhány ID-t kezel külön a `mkv.rs`). Ezek olcsó tételek: nem új dekóder, csak ID-leképezés + CodecPrivate-feldolgozás + teszt.

## Videó

| Codec ID | Dekóder | MKV | Állapot |
|---|---|---|---|
| V_AV1, V_VP8, V_VP9, V_MPEG4/ISO/AVC, V_MPEGH/ISO/HEVC, V_MPEG1, V_MPEG2, V_MJPEG, V_PRORES, V_FFV1, V_DIRAC | igen | igen | kész |
| V_MS/VFW/FOURCC | FourCC szerint | FFV1, HFYU, CFHD, Canopus, Lagarith, MagicYUV igen | kész részben: Ut Video, HAP, DV, RV stb. FourCC-ellenőrzés kell |
| V_AVS2 | kész (`avs2`) | PR #104 | kész, beolvasztásra vár |
| V_AVS3 | kész (`avs3`) | PR #104 | kész, beolvasztásra vár |
| V_CAVS | kész (`cavs`) | igen | kész |
| V_REAL/RV10, RV20, RV30, RV40 | kész (`realvideo`) | igen | kész |
| V_JPEG2000 | kész (`j2k`) | igen | kész |
| V_MPEGI/ISO/VVC | VVdeC külső helper (nem saját) | PR-ban (#1277, #1296, #1305, MP4) | PR-ban; saját terv: #721, nem backlog |
| V_MPEG4/ISO/SP, ASP, AP | nincs (csak Sony SR studio profil, `sstp`) | nincs | hiányzik; G10-ben tervezve (DivX/Xvid), nincs a backlogon |
| V_MPEG4/MS/V3 | nincs | nincs | hiányzik; nincs a backlogon; spec kell (nem nyilvános, FFmpeg-port lehetséges) |
| V_THEORA | kész (`theora`) | igen | kész |
| V_UNCOMPRESSED | igen | igen (YUY2/UYVY/I420/NV12/Y800) | kész |
| V_VC1 | nincs | nincs | hiányzik; codec-parity „WMV/VC-1: none"; SMPTE 421M, fizetős, FFmpeg-port lehetséges |
| V_QUICKTIME | nincs | nincs | hiányzik; a mögöttes QT-kodekektől függ (Sorenson 1/3: K3-ban) |

## Audió

| Codec ID | Dekóder | MKV | Állapot |
|---|---|---|---|
| A_AAC (LC, LC/SBR) | igen | igen | kész |
| A_AAC/MPEG2 és MPEG4 MAIN, SSR, LTP | ellenőrizendő (a codec-parity: LC, HE core, LATM, USAC) | ASC-t szintetizál | ellenőrizendő: Main/LTP/SSR dekódolás |
| A_AC3 (+BSID9/10), A_EAC3, A_MLP, A_TRUEHD, A_FLAC, A_OPUS, A_VORBIS, A_MPEG/L1-L3, A_PCM/*, A_TTA1 | igen | igen | kész (E-AC-3 AHT/coupling: #647) |
| A_DTS, A_DTS/LOSSLESS | igen | igen | kész |
| A_DTS/EXPRESS | ellenőrizendő (DTS-HD HRA) | A_DTS-ként | ellenőrizendő |
| A_MS/ACM | G.711, G.722, IMA, MS ADPCM igen; PCM igen | részben | kész részben; WMA (0x160-0x163) hiányzik: „none", spec kell |
| A_ALAC | igen | igen | kész |
| A_WAVPACK4 | kész (`wavpack`) | igen | kész, PR #90, beolvasztásra vár |
| A_REAL/COOK, SIPR, 14_4, 28_8, ATRC | kész (`realaudio`) | igen | kész |
| A_ATRAC/AT1 (ATRAC1) | kész | igen | kész |
| A_REAL/RALF (RealAudio Lossless) | nincs | nincs | hiányzik; „spec kell" (nincs nyílt spec/implementáció) |
| A_QUICKTIME/QDM2 (QDesign Music 2), QDMC | nincs | nincs | backlog K3 (QDM2); QDMC nincs a backlogon; spec kell |
| A_AMR/NB, A_AMR/WB | igen | igen | kész (nem szerepel a draftban, de a CFA4 kezeli) |

## Feliratok

| Codec ID | Állapot |
|---|---|
| S_TEXT/UTF8, S_TEXT/WEBVTT, S_TEXT/ASS, S_TEXT/SSA (S_ASS, S_SSA) | kész |
| S_TEXT/ASCII | hiányzik (elavult, gyakorlatilag UTF8-ként olvasható; triviális) |
| S_TEXT/USF | hiányzik; nyílt spec (XML) |
| S_VOBSUB | hiányzik; nyílt, jól dokumentált |
| S_HDMV/PGS | hiányzik; nyilvános leírás (Blu-ray, nem hivatalos) |
| S_HDMV/TEXTST | hiányzik; spec kell (Blu-ray, nincs nyílt leírás) |
| S_DVBSUB | hiányzik; ETSI EN 300 743, nyílt |
| S_ARIBSUB | hiányzik; ARIB STD-B24, spec kell, kevés nyilvános |
| S_KATE | hiányzik; nyílt (Xiph, elavult) |
| S_IMAGE/BMP | hiányzik (elavult) |

## Ami ténylegesen hátravan (2026-12-06)

1. **Feliratok**: S_VOBSUB, S_HDMV/PGS, S_DVBSUB, S_TEXT/USF, S_TEXT/ASCII (nyílt vagy nyilvános leírás; a bitmap-feliratok felirat-réteget igényelnek).
2. **Új dekóder, FFmpeg-port**: V_MPEG4/MS/V3 (MS MPEG-4 v3; a DIV3/MP43 FourCC ma az MPEG-4 ASP-útra irányít, ellenőrizendő), V_MPEG4/ISO/SP, ASP, AP (a G10 tartja), V_VC1 és WMA (nagy tételek, szabadalmi/licenc-kérdés lehet: külön döntés).
3. **Tulajdonosi döntés / spec kell**: A_REAL/RALF, S_HDMV/TEXTST, S_ARIBSUB, QDMC, S_KATE (elavult, valószínűleg kimarad).
4. **Ellenőrizendő**: AAC Main/LTP/SSR, DTS Express, V_MPEGI/ISO/VVC (külső helper), V_QUICKTIME, B-képes AVS2/AVS3 MKV-ben (minta kell).

Az arXiv 2602.00483 cikk (AVS-EEM: neurális, end-to-end videókodek-kísérleti modell az AVS-hez) **nem codec ID és nem szabvány**: kutatási összefoglaló, bitfolyam-leírás nélkül, a Matroska-draftban nem szerepel. Legfeljebb a K4 „AVS-kapcsolódó technológiák" sávhoz tartozó háttér; hiánylista-tétel nem lesz belőle.
