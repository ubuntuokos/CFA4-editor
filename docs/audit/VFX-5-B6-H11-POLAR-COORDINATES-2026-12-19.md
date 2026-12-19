# B6 H-11 – Polar Coordinates (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-11) · **Kód:** `crates/render/src/effects.rs` (`polar_coordinates`), regiszter: `crates/project/src/effect.rs` (Distort), tesztek: `polar_coordinates_tests.rs`.

Fordított leképezésű torzítás a `Center` körül. `Rectangular to Polar`: a kimenet szöge (0 = fel, óramutató járásával) a forrás oszlopait, a sugara (0-tól a fél átlóig) a forrás sorait olvassa; `Polar to Rectangular` a fordítottja. `Interpolation` az azonosság (0%) és a teljes átalakítás (100%) között keveri a mintavételi helyet. Bilineáris minta, rögzített szél, nem véges érték az azonosságra esik (R2.4).

**Mérőkapu (teszt):** 0% azonosság; a sorok körökké, az oszlopok sugarakká válnak (azonos sugáron azonos érték, sugár mentén állandó); a polár→derékszögű a köröket sorokká tekeri ki; NaN/∞/±1e12 mellett a kimenet véges.
