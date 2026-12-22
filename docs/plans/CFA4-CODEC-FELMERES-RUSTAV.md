# Codec-hiányfelmérés és rust-av értékelés (újraírt jelentés)

Állapot: JÓVÁHAGYÁSRA (md fájl, nem PR; R1.14a). Az eredeti (2026-10-30) artifactként létezett. Dátum: 2026-12-11. A mostani főterv: `CODEC-BACKLOG-PLAN-2026-10-27.md`.

## 1. rust-av
Nem illik: nincs benne kodek (csak adattípusok, bitfolyam-olvasó, trait-ek), duplikálná a `cfa4-bitstream`, `cfa4-frame`, `VideoDecoder` rétegeket; rétegezés `cargo xtask layers` védi. Döntés: nem függőség.

## 2. Crate-felmérés (2026-10-30)
| Crate | Licenc | Megjegyzés |
|---|---|---|
| az upstream AVI-crate 0.9.0 | MIT/Apache | AVI már megvan a CFA4-ben (`crates/avi`); a #598 gaps-sor elavult |
| oxideav-mpeg4video, oxideav-msmpeg4 | MIT | MPEG-4 Part 2 / DIV3 jelölt |
| wmv-decoder, wmvkit | MPL-2.0 | éretlen |
| rawler | LGPL-2.1 | -only vs -or-later ellenőrizendő |
Nincs Rust crate H.264 4:2:2 10 bithez, BRAW/R3D/ProRes RAW-hoz (csak zárt SDK), DV-hez.

## 3. Hiányok kimenetele (2026-12)
DV: saját/libdv/FFmpeg-port, KÉSZ (CFA4-DV-001). LCEVC: KÉSZ (CFA4-LCEVC-001). MainConcept DVCPRO SDK zárt, nem használható. MPEG-4 Part 2 Simple Studio Profile: `cfa4-sstp` (CB-16.2). A többi (WMV, rawler-licenc) a `docs/gaps.md` és a codec-backlog szerint.

## 4. Nyitott
WMV értékelés, rawler licenc, MPEG-4 ASP/DIV3 portolás: a backlog-terv szerint, külön jóváhagyással.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | Újraírva a tényleges állapottal (az eredeti artifact a régi tárolóval elveszett); a tulajdonos jóváhagyta. |
