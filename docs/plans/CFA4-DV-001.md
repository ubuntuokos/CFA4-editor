# CFA4-DV-001: DV / DVCPRO család (újraírt terv a tényleges állapottal)

Állapot: JÓVÁHAGYÁSRA (md fájl, nem PR; R1.14a). Az eredeti terv (jóváhagyva 2026-10-30) csak claude.ai artifact volt, a régi tároló megszűnt, ezért újraírva. Dátum: 2026-12-11.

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
| DV-5b | export: `Format::Dv` MOV (`dvc `/`dvcp`/`dvpp`) + PCM, nyers .dv/.dif hanggal és kezdő időkóddal | KÉSZ (#371 a CFA4-editorban) |

## 4. Hátralévő (javaslat, külön jóváhagyás kell, R1.2a)
| Fázis | Tartalom | Becslés |
|---|---|---|
| DV-5c | AVI DV export (előfeltétel: AVI író az exportban, nincs) | tervmódosítás, külön terv |
| DV-5d | DVCPRO 50 / HD kódolás | tervmódosítás, a DV-3 port kódolóra nem terjed ki |
| DV-6 | 12-bit / 32 kHz-es 525/60 hang, de-emphasis, 20 bit | kicsi |

## 5. Átvételi feltételek
`cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, 14 konténer-fixture ±3 az ffmpeghez, hang bitpontos, sérült keret fuzz, kódoló: ffmpeg dekódolja ±3.

## 6. Kockázatok
Szabadalmi sor a `docs/patent-review.md`-ben crate-enként; DV-3 licenc-kivétel nyilvántartva; a teljes workspace-teszt nem fér a 4 magos gépen 2 órába (a PR-ok a `cfa4-full-validation` címkével futtatják).

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | Újraírva a tényleges állapottal (az eredeti artifact a régi tárolóval elveszett); a tulajdonos jóváhagyta. |
