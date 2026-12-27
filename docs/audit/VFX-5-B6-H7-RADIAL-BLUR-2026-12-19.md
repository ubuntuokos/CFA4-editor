# B6 H-7 – Radial Blur (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-7) · **Kód:** `crates/render/src/effects.rs` (`radial_zoom_blur`), regiszter: `crates/project/src/effect.rs` (Blur & Sharpen), tesztek: `radial_blur_tests.rs`.

Minden pixel a középpont körül forgatott (`Spin`: az `Amount` fok, a pixelre középezve) vagy kicsinyített (`Zoom`: 1-től `1 − Amount/100`-ig) képből vett, egyenlő súlyú bilineáris minták átlaga (előszorzott, lineáris szín, szélek rögzítve). A minták száma a `Quality`-ből jön (8/16/32), így a költség korlátos az `Amount`-tól függetlenül. A középpont alapértéke a kép közepe; nem véges `Amount` nullának számít, a tartomány 0–100 (R2.4).

**Mérőkapu (teszt):** nulla mennyiség azonosság; nagyobb mennyiség simább kép a széleken; a középpont közelében élesebb, mint a szélen; Spin és Zoom eltér; NaN/∞/negatív/óriási mennyiség és ∞ középpont mellett a kimenet véges.
