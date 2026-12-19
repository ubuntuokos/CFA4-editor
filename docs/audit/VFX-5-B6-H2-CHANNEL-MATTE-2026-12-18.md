# B6 H-2 – Channel Matte (saját kód)

**Dátum:** 2026-12-18 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-2) · **Kód:** `crates/render/src/effects.rs` (`channel_matte`), regiszter: `crates/project/src/effect.rs`, tesztek: `channel_matte_tests.rs`.

A réteg alfáját egy másik réteg (Video 1–4) egy csatornája adja (Alpha, Red, Green, Blue, Luma), a meglévő `FxEnv::track` és `layer_to_output` útvonalon; nincs compositor-változás. A csatorna egyenes (nem premultiplikált), megjelenítési jelben; Reverse a komplementer; az `Alpha Channel` kimenet átlátszatlan szürke kép. Hiányzó környezet vagy matte, illetve `None`: a réteg változatlan. Nem véges pixel nullázódik (R2.4).

**Mérőkapu (teszt):** az Alpha csatorna a Track Matte Key (Matte Alpha) eredményével egyezik (≤ 1e-5); Reverse + eredeti alfa = 1; minden csatorna és kimenet véges NaN/∞ matte-on is.
