# VFX-5 K-4: a matte időbeli villogásának mérése (döntés az időbeli simításról)

**Dátum:** 2026-12-24 · **Terv:** kulcsoló-hiánylista K-4 (István jóváhagyta 2026-12-07: „csak ha a Z0 `motion` jelenet mért villogása indokolja”) · **Jelleg:** mérés, kód nincs (csak mérőteszt).

## Mérés
`cargo test -p cfa4-render --release key_measure_translucent -- --nocapture` (`crates/render/src/key_measure_tests.rs`, `key_measure_translucent_motion_and_flicker`). Szintetikus mozgó jelenetek, 12 képkocka; villogás = a matte átlagos abszolút változása két egymást követő képkocka között; a valódi matte ugyanezen mértéke a viszonyítás. Color Key: tolerancia 40, feather 10. Translucent Screen Key: alapértékek.

| Jelenet | Kulcsoló | MAE | villogás | a valódi matte változása |
|---|---|---|---|---|
| motion | Color Key | 0,0428 | 0,1109 | 0,1223 |
| motion | Translucent Key | 0,0218 | 0,1123 | 0,1223 |
| blur | Color Key | 0,0466 | 0,1032 | 0,1145 |
| blur | Translucent Key | 0,0237 | 0,1023 | 0,1145 |

## Eredmény
A Translucent Key mattája képkockánként **nem mozog többet a valódi mattánál** (0,112 a 0,122 ellen; 0,102 a 0,115 ellen), és a Color Key-jével azonos mértékű. A hiba fele a Color Key-ének. **A mért villogás nem indokolja az időbeli simítást: a K-4 nem indul.** Az újramérés feltétele: valódi felvétel vagy a kulcsoló paraméterezésének változása.

## Mit nem ellenőriztem
Csak szintetikus anyag (nincs valódi, zajos zöldháttéres felvétel), csak CPU, a Z0 többi jelenete (`hair`, `smoke`) mozgásban nem szerepel. A „nem indokolt” küszöbe: a villogás a valódi változás alatt marad; más küszöböt a terv nem ad.
