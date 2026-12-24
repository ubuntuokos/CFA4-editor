# CFA4-DV-001: DV / DVCPRO család (újraírt terv a tényleges állapottal)

Állapot: 1.2. Az 1.1 (DV-5d állapot és a DV-5e terve) jóváhagyva 2026-12-24 (István); az 1.2 csak a DV-5e megvalósításának állapotát jegyzi be. Az eredeti terv (jóváhagyva 2026-10-30) csak claude.ai artifact volt, újraírva 2026-12-11 (jóváhagyva 2026-12-12, #600). Dátum: 2026-12-18.

## 1. Cél
DV / DVCAM / DVCPRO 25 / 50 / HD beolvasás és DV25 kiírás a CFA4 saját Rust-motorjában (R5.2), a médiaútban FFmpeg nélkül.

## 2. Döntések (tulajdonosi, nem nyitjuk újra, R0.2)
- Nincs `Chroma::C411`; a 4:1:1 a motorba 4:2:2-ként lép be (`Picture::chroma_422()`), 2026-11-01.
- DV-1/2/4: tisztán saját kód, táblák a libdv 1.0.0-ból (LGPL-2.1-or-later, `docs/licensing.md` §5). A specifikációk (IEC 61834-2, SMPTE 314M) nincsenek megvásárolva.
- DV-3 (DVCPRO 50/HD): FFmpeg n7.1.1 `dv.c`/`dvdec.c` portja `crates/dv/src/pro.rs`, licensing.md kivétel (mint a DTS-port), 2026-11-11.
- A DV-5a kódoló saját kód (nem FFmpeg-port).
- Közreműködői bejegyzést nem kérünk (a tulajdonos elutasította).
- Orákulum: helyi ffmpeg (a forrását nem olvassuk, kivéve a DV-3 jóváhagyott portot).

## 3. Fázisok és állapot a main-ben (ellenőrizve 2026-12-06/11)
| Fázis | Tartalom | Állapot |
|---|---|---|
| DV-1 | `cfa4-dv`: DV25 525 4:1:1, 625 4:2:0, DVCPRO25, 8-8 és 2-4-8 DCT | KÉSZ |
| DV-2 | bekötés: raw .dv/.dif, AVI type 2, MOV/MP4, MXF; `dv_stream_info` | KÉSZ |
| DV-3 | DVCPRO 50 / HD dekódolás (FFmpeg-port) | KÉSZ |
| DV-4 | DV hang (raw, type-1 AVI), type-1 AVI videó, subcode időkód | KÉSZ |
| DV-5a | DV25 kódoló (`encode.rs`), PSNR az ffmpeg `dvvideo` felett | KÉSZ |
| DV-5d | DVCPRO 50 kódolás (4:2:2, 50 Mbit/s, két csatorna; hang még üres blokkokkal) | KÉSZ (#628) |
| DV-5e | DVCPRO HD kódolás (1080i60/50, 720p60/50; hang még üres blokkokkal) | KÉSZ (claude/dv5e-dvcprohd) |
| DV-5b | export: `Format::Dv` MOV (`dvc `/`dvcp`/`dvpp`) + PCM, nyers .dv/.dif hanggal és kezdő időkóddal | KÉSZ (#371 a CFA4-editorban) |

## 4. Hátralévő
| Fázis | Tartalom | Állapot |
|---|---|---|
| DV-5e | DVCPRO HD kódolás (1080i 1280/1440 széles, 720p 960 széles) | KÉSZ, lásd 4.1 |
| DV-5f | DVCPRO 50 hangkódolás (4 csatorna) és DVCPRO 50 export (`dvpp`/`dv5p` MOV) | tervmódosítás, külön jóváhagyás |
| DV-5c | AVI DV export (AVI író kell) | másik szál viszi |
| DV-6 | de-emphasis, 20 bit | spec hiányzik (IEC 61834-2) |

### 4.1 DV-5e: DVCPRO HD kódolás
- **Cél:** a `cfa4-dv` kódoló (`encode.rs`) `Format::DvcproHd`-t is kódol: 1080i (1280 × 1080 59,94 Hz, 1440 × 1080 50 Hz, négy DIF-csatorna) és 720p (960 × 720, két csatorna), 4:2:2, 8 blokk / makroblokk, csak 8×8 DCT, mezős makroblokk jelzés (Y0 DCT-mód bitje), DV100 kvantáló és súlyok.
- **Mód:** a dekóder `pro.rs` szerkezetének fordítottja: `coords` (makroblokk-pozíciók, REMAP az 1080i60 jobb szélén, kihagyott szegmensek 1080i50 11. szekvenciájában és 720p 10–11. szekvenciájában), `dequantise_hd` inverze (QNO-választás a DV100 lépésekkel, osztályok), a szegmens-kitöltés a meglévő `fit_segment` AREAS_HD területekkel (8 blokk, 4+10×… bájt). Saját kód, FFmpeg-forrást nem olvasunk újra; a `pro.rs` DV-3 portja (licensing §5) adja a táblákat.
- **Feladatok:** (1) HD makroblokk-beolvasó és mező/képkocka döntés; (2) DV100 kvantálás és QNO-keresés; (3) 4/2 csatornás keretépítés, fejléc/VAUX/subcode (stype 0x14 / 0x18, apt 1), ID-k csatornával; (4) időkód; (5) tesztek és dokumentáció.
- **Átvétel:** ffmpeg a kimenetet DVCPRO HD-ként ismeri fel, ±3-on belül dekódolja, az időkódot beolvassa; PSNR az ffmpeg `dvvideo` kódolójáénál legfeljebb 1 dB-lel rosszabb; 1080i50, 1080i60 és 720p50/60 fixture; sérült-bemenet nem releváns (kódoló); `cargo xtask ci`, `cargo test -p cfa4-dv`.
- **Nem része:** hang (DV-5f), export, DV100 4:2:0 / 1080p30 változatok.
- **Becslés:** 6–10 óra. Kockázat: az 1080i60 REMAP-pozíciók és a 720p-s két félkép elrendezése; ezeket a meglévő dekóder-lefedettségi teszt és az ffmpeg-orákulum fogja.
- **Ág:** `claude/dv5e-dvcprohd` (jóváhagyva 2026-12-24).
- **Megvalósítás (2026-12-24):** `crates/dv/src/encode.rs` a `pro.rs` fordítottja: a makroblokk-pozíciók a dekóder `pro::coords` függvényéből (nem másolt tábla), nyolc 8×8 blokk (Y0–Y3, Cr0, Cr1, Cb0, Cb1) 10/8 bájtos területeken, szegmensenként 2560 AC bit, mezős makroblokk (a blokkok mód bitje, csak 1080i-n), DV100 kvantáló (QNO 1 a legfinomabb, 15 a legdurvább; osztály 0–3 duplázza a lépést), a keretekben DIF-azonosítók csatornával, használaton kívüli szegmensek nullával, a 720p nem eltolt. API: `EncoderConfig` új mezője `hd: HdLayout` (`Interlaced1080` / `Progressive720`; `Format::DvcproHd` mellett számít), ezért a `crates/export/src/dv_out.rs` három `EncoderConfig` literálja egy `hd: HdLayout::default()` taggal bővült (más változás az exportban nincs; a HD export DV-5f). Az ffmpeg 6.1 `dvvideo` kódolója DV100-at is kódol, ezért a PSNR-kapu valós: a miénk 0,4–1,1 dB-lel jobb az ffmpegénél mind a négy fixture-en. Az 1080i60 REMAP és a 720p elrendezés kockázata az ffmpeg-dekódolással lezárva (a dekóder-lefedettségi teszt a 720p eltolás nélküli ágát is lefedi, és a blokkvágás pontos fordítottja a dekóder `place`-ének).

## 5. Átvételi feltételek
`cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, 14 konténer-fixture ±3 az ffmpeghez, hang bitpontos, sérült keret fuzz, kódoló: ffmpeg dekódolja ±3.

## 6. Kockázatok
Szabadalmi sor a `docs/patent-review.md`-ben crate-enként; DV-3 licenc-kivétel nyilvántartva; a teljes workspace-teszt nem fér a 4 magos gépen 2 órába (a PR-ok a `cfa4-full-validation` címkével futtatják).

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | Újraírva a tényleges állapottal; a tulajdonos jóváhagyta (#600). |
| 2026-12-18 | DV-5d (DVCPRO 50 kódoló, #628) kész; új fejezet 4.1: DV-5e DVCPRO HD kódolás terve; DV-5f, DV-5c, DV-6 állapota. |
| 2026-12-24 | 1.1 jóváhagyva (István); DV-5e (DVCPRO HD kódolás) kész: 4.1 megvalósítási megjegyzés, 3. fejezet sora. |
