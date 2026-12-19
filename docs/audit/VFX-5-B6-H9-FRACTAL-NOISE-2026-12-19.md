# B6 H-9 – Fractal Noise (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-9) · **Kód:** `crates/render/src/effects.rs` (`fractal_noise`, `value_noise`), regiszter: `crates/project/src/effect.rs` (Generate), tesztek: `fractal_noise_tests.rs`.

`Complexity` (1–8) oktávnyi sima értékzaj összege (`Fractal`), vagy annak hajtogatott abszolút értéke (`Turbulent`), szürkében, a réteg alfájára rajzolva, `Blend With Original` szerint keverve az eredetivel. `Scale` a jellemző méret képpontban (a munkafelbontással skálázva); `Evolution` folyamatosan mozgatja a mintát (két szomszédos rácsmag között keverve). A rácspontok a meglévő `hash3`-ból jönnek: determinisztikus, állapot nélküli, képkockánként független. Nem véges paraméter alapértékre esik, minden tartomány korlátos (R2.4).

**Mérőkapu (teszt):** ugyanaz a bemenet ugyanazt adja és a kép nem lapos; kisebb méret érdesebb; kis `Evolution`-lépés kis változás, nagy lépés nagyobb; Fractal és Turbulent eltér; 100% keverés azonosság, átlátszó pixel átlátszó marad; NaN/∞/±1e12 mellett a kimenet véges.
