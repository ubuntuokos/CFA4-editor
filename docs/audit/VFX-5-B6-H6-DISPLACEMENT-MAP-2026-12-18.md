# B6 H-6 – Displacement Map (saját kód)

**Dátum:** 2026-12-18 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-6) · **Kód:** `crates/render/src/effects.rs` (`displacement_map`), regiszter: `crates/project/src/effect.rs` (Distort), tesztek: `displacement_map_tests.rs`.

Minden pixelt a réteg egy, a térkép-rétegből (Video 1–4) olvasott eltolással mintavételez (bilineáris). A térkép csatornája (Red/Green/Blue/Alpha/Luma, egyenes, megjelenítési jel) 0,5-nél nem mozdít; 0 és 1 értéknél −/+ `amount` képpont (a lejátszási felbontással skálázva). `Edges`: Clamp (szélső pixel), Wrap (körbefordul), Transparent. Térkép nélkül, `None`-nál vagy két Off csatornánál a réteg változatlan; nem véges térképérték semlegesnek számít, a mennyiség korlátos (±4000 px, R2.4).

**Mérőkapu (teszt):** semleges térkép és nulla mennyiség azonosság; 1,0-s térkép 4 px-szel jobbról húz (oszloponként egyezik a referenciával); az `Edges` három módja a szélen eltér; NaN/∞ térkép és szélsőséges mennyiség mellett a kimenet véges.
