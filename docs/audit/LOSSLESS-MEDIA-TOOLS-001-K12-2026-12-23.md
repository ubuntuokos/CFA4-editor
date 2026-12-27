# CFA4-LOSSLESS-MEDIA-TOOLS-001 – K12: AV1 határ-újrakódolás (2026-12-23)

Terv: `CFA4-LOSSLESS-MEDIA-TOOLS-001-kovetkezo-fazis-terv.md` v3 (jóváhagyva: István, 2026-12-22 23:56Z), 0. és 4.2 fejezet, D14.

## Mi készült

A képkockapontos Smart Cut MP4/MOV AV1 forráson: a teljes GOP-ok másolódnak, a vágás és a legközelebbi tiszta hozzáférési pont közötti képek a CFA4 saját AV1 dekóderével dekódolódnak és a saját AV1 kódolóval (`cfa4_av1::encode`) újrakódolódnak. Új modul: `crates/export/src/boundary_reencode_av1.rs`; a `cfa4_export::boundary_reencode` három belépési pontja (`check`, `execute`, `verify`) AV1-re is működik, a képességtábla `BoundaryReencode / AV1 / MP4, MOV` sora `Supported`. FFmpeg, x265, SVT-AV1 és VA-API nincs a K12-ben (D14).

## Működés

- A kimeneti `av1C` a forráséval azonos (a szint a kódoló szintjéig nő). Az újrakódolt kulcskocka a kódoló saját sorozatfejlécét hordozza sávon belül (új kódolt videosorozat).
- A határ utáni másolt futásnak saját sávon belüli sorozatfejléccel kell kezdődnie; különben a terv írás előtt elutasítva (egy dekóder a kódoló fejlécénél maradna).
- A forrás kulcskockájának metaadat-OBU-i (HDR) bájtra azonosan kerülnek az újrakódolt kulcskockába. Más újrakódolt képen lévő metaadat-OBU (képenkénti HDR10+, feliratok) elutasítja a tervet.
- Elutasítás írás előtt: nem Main profil, nem 4:2:0, nem 8/10 bit, film grain, skálázható adatfolyam, változó képkockasebesség, méret a kódoló tartományán kívül, méret nélküli OBU.
- Ellenőrzés (`verify`): a kimenet újranyitása, a másolt minták bájtazonossága, a teljes kimenet dekódolása a CFA4 dekóderrel (bitazonos a libdav1d-vel), minden újrakódolt kép luma-PSNR-je a forrásképhez (küszöb: `minPsnr`).

## Bizonyíték (a felhős konténerben futott)

- `cargo test -p cfa4-export --release --lib boundary_reencode_av1`: 7 teszt zöld (8 és 10 bit, HDR-metaadat az újrakódolt kulcskockában, a határ utáni fejléc hiánya, képenkénti metaadat, elavult index, gyenge újrakódolás a PSNR-kapun, hibás `crf`).
- `cargo test -p cfa4-smart-edit --release`: zöld.
- Motor: `av1_sources_are_re_encoded_at_the_boundaries` (export.plan → export.start, ellenőrzött kimenet).

## Nem mért, nem futott

- Teljesítmény a referenciagépen (R8.5): elhalasztott sor a `deferred-physical-tests.md`-ben. A kódoló sebessége 1080p-nél ≈2 s/kép egy magon (`crates/av1/README.md`), ezért a határképek száma a felületen látszik; a küszöböt a mérés után tervmódosítás rögzíti.
- Külső dekóder (ffmpeg/libdav1d) ellenőrzése: a konténerben a csomagolt FFmpeg-ben nincs AV1 dekóder; a CFA4 dekóder bitazonossága a libdav1d-vel a `crates/av1/tests` alatt van bizonyítva.

## Korlátok

- A Matroska/WebM kimenet és forrás (kézi MKV Smart Cut), az MP4-en kívüli konténerek: nem része.
- 4:2:2, 4:4:4, 12 bit, Professional profil: a kódoló nem írja, a terv elutasítva.
