# CFA4-LCEVC-001: LCEVC (MPEG-5 Part 2, ISO/IEC 23094-2) (újraírt terv)

Állapot: JÓVÁHAGYÁSRA (md fájl, nem PR; R1.14a). Az eredeti terv (2026-10-30, a DV-tervvel egy artifactban) a régi tárolóval elveszett. Dátum: 2026-12-11.

## 1. Háttér
V-Nova LCEVC: alap-videó (H.264, HEVC, …) fölé javító réteg, T.35 SEI-ben (B4 00 50 00; H.264 NAL 6, HEVC NAL 39). A MainConcept SDK zárt; a V-Nova LCEVCdec C++ BSD-3-Clause-Clear.

## 2. Döntések
- LCEVC-1: csak detektálás és figyelmeztetés; a dekódolás a V-Nova szabadalmi válaszig vár (2026-10-30).
- Később a CB-17.2 a LCEVCdec 4.3.1 (commit e295d843…) Rust-portja lett (`crates/lcevc`), BSD-3-Clause-Clear engedélyezve a `deny.toml`-ban, licensing.md §5 sor.
- Szabadalom: a V-Nova két FRAND programot működtet (2026-08); asztali/OSS feltétel nincs közölve. Nyitott: levél a licensing@v-nova.com címre; a F9 kiadási kapu szabadalmi sora (`docs/patent-review.md`).
- Kiegészítő útvonal: FFmpeg 7.1+ liblcevc_dec, GStreamer 1.26 elemek, csak az `cfa4-route` routeren át.

## 3. Állapot a main-ben
| Fázis | Állapot |
|---|---|
| LCEVC-1 detektálás (`lvc1` sáv, TS 0x36, T.35 SEI) | KÉSZ |
| CB-17.2 dekóder (4:0:0–4:4:4, 8–14 bit, DD/DDS, minden skálázás, időbeli puffer, deblocking) | KÉSZ, bitpontos az LCEVCdec 4.3.1-gyel |
| F2c: payload-merge BSF és MPEG-TS orákulum (CFA4-FFMPEG-9.1-001) | nyitott PR #92 |

## 4. Hiányzik / javaslat (külön jóváhagyás kell)
| Fázis | Tartalom |
|---|---|
| LCEVC-2 | `lvc1` / TS 0x36 hordozás dekódolása, csempék (tiles), 10–20 h |
| LCEVC-3 | interlace, dithering, S-filter |
| LCEVC-4 | kódoló: nincs nyílt kódoló; nem tervezett |
| Szabadalom | V-Nova válasz rögzítése, ADR |

## 5. Átvétel
Bitpontos az LCEVCdec 4.3.1-gyel véletlen szintetikus folyamokon; ffmpeg-kódolt H.264/HEVC beszúrt SEI-vel három konténerben; sérült bemenet fuzz.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | Újraírva a tényleges állapottal (az eredeti artifact a régi tárolóval elveszett); a tulajdonos jóváhagyta. |
