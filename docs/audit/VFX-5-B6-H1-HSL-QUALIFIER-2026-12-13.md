# B6 H-1 – HSL Qualifier (saját kód)

**Dátum:** 2026-12-13 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-1) · **Kód:** `crates/render/src/effects.rs` (`hsl_qualifier`), regiszter: `crates/project/src/effect.rs`, tesztek: `hsl_qualifier_tests.rs`.

Önálló kulcsoló-effekt (Keying): hue / telítettség / fényesség szerinti kijelölés (a Lumetri HSL Secondary `hsl_key` minősítése), a kijelölés az alfába kerül. Kimenet: Keep Selection, Remove Selection, Matte View (átlátszatlan szürke). Alfa a bemeneti alfával szorzódik; nem véges bemenet nullázódik (R2.4).

**Mérés (szintetikus Z0 `Disc`, `hue` 130°, `hue_range` 90°, Remove Selection):** MAE 0,0960; háttér-szivárgás < 0,05. A Z0-tábla Color Key MAE-je ugyanezen a jeleneten 0,0141, az Ultra Key Default-é 0,0785: az HSL Qualifier az Ultra szintjén van, a Color Key-t nem éri el; a jellemzője a matte-nézet és a hue-alapú kijelölés, nem a legjobb alfa-hiba. Ezt a küszöbök md-je (B3) nem írja elő erre az effektre. Szintetikus szám, nem kamerás minőség.
**Nem készült:** GPU-ág (B6 szerint csak mért igényre), finomító (Matte Refine mellé kapcsolható).
