# B6 H-14 – Time Displacement (saját kód)

**Dátum:** 2026-12-19 · **Terv:** CFA4-TELJES-HATRALEVO-TERV-2026-12-11, 13. fejezet (B6, H-14) · **Kód:** `crates/render/src/vfx/temporal.rs` (`time_displacement`), regiszter: `crates/project/src/effect/vfx.rs` (Time), tesztek: `time_displacement_tests.rs`.

A térkép-réteg (Video 1–4) fényessége (megjelenítési luma) dönti el, melyik időpillanatot mutatja egy pixel: fekete = `−Max Displacement`, közép-szürke = most, fehér = `+Max Displacement` másodperc. A klipet `Slices` (2–32) időpillanatban mintavételezi, egyenként lekérve és összegezve, a szomszédos pillanatok lineárisan keverednek. A médián kívüli pillanat a jelenlegi képre esik vissza. Térkép vagy időtartam nélkül a kép változatlan; az effekt időbeli (`is_temporal`), így más képkocka rendereléséhez nem hívódik rekurzívan.

**Memória-korlát (R2.4):** a képkockákat egyenként tölti le és halmozza, így a memória legfeljebb három kép (jelenlegi, lekért, kimenet) és egy pixelenkénti f32 pozíciótömb, a szeletszámtól függetlenül; a szeletek száma 2–32 közé szorított, a nem véges érték biztonságos alapra esik.

**Mérőkapu (teszt):** fekete/fehér/szürke térkép a −/+/0 időpillanatot veszi (ismert időkódolású próbaképkockákkal); térkép nélkül vagy nulla tartománnyal azonosság; a térkép-rámpa monoton időátmenetet ad; NaN/∞/±1e12 mellett a kimenet véges.
