# B6 H-13 – Motion Tile (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-13) · **Kód:** `crates/render/src/effects.rs` (`motion_tile`), regiszter: `crates/project/src/effect.rs` (Stylize), tesztek: `motion_tile_tests.rs`.

A `Tile Width` × `Tile Height` (a réteg százaléka, a `Tile Center` köré középezve) forrásnégyszöget a `Output Width` × `Output Height` (a réteg százaléka, a réteg közepére) kimeneti területen ismétli modulo-mintavétellel; a kimeneti területen kívül a réteg átlátszó. `Mirror Edges` minden második csempét tükröz, így a varratok folytonosak. Bilineáris minta, a réteghez rögzítve; nem véges méret alapértékre esik (R2.4).

**Mérőkapu (teszt):** alapbeállítás azonosság; fél méretű csempe a félméretnyi periódussal ismétel (vízszintesen és függőlegesen); tükrözéssel a varrat ugrása legfeljebb fele a tükrözetlennek; kisebb kimeneti terület szélei átlátszóak, közepe megmarad; NaN/∞/0/±1e12 mellett a kimenet véges.
