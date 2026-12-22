# B6 H-8 – Box Blur (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-8) · **Kód:** `crates/render/src/effects.rs` (`box_blur_effect`, a meglévő `box_blur` csúszóablakos átmenetekkel), regiszter: `crates/project/src/effect.rs` (Blur & Sharpen), tesztek: `box_blur_tests.rs`.

`Iterations` (1–5) egyforma négyzetes átmenet `Blur Radius` képpontos sugárral (a munkafelbontással skálázva, legfeljebb a kép mérete), a `Blur Dimensions` szerinti tengely(ek)en; `Repeat Edge Pixels` a szélet ismétli. Költség: pixelenként állandó a sugártól függetlenül. Nem véges sugár vagy ismétlésszám biztonságos értékre esik (R2.4).

**Mérőkapu (teszt):** nulla sugár azonosság; lapos kép és átlagfényesség megmarad; nagyobb sugár és több ismétlés simább; a tengelyválasztás csak a kiválasztott irányt mossa; NaN/∞/negatív/óriási érték mellett a kimenet véges.
