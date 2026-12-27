# VFX-5 P0-2: Difference Matte (saját kód)

**Dátum:** 2026-12-06 · **Terv:** `CFA4-VFX-001` VFX-5, a jóváhagyott besorolás és sorrend szerint (`docs/plans/CFA4-VFX-001-VFX-1-BESOROLAS.md`, P0-2); indítás: István, 2026-12-06 · **Jelleg:** új effekt, szintetikus mérés.

## Mi ez
`difference_matte` („Difference Matte”, Keying): a réteget egy tiszta háttérhez (clean plate: egy másik videósáv, amely az üres hátteret mutatja) viszonyítja. A matte a réteg és a háttér kijelzőkódolt színkülönbségének legnagyobb csatornaeltérése, a „Tolerance” fölött a „Softness” szélességű, sima (smoothstep) átmenettel; a réteg alfája ezzel szorzódik, csak csökkenhet. „Output”: Composite vagy Alpha Channel (szürke matte). Ha nincs háttérsáv (None), nincs környezet, vagy a háttér átlátszó, a réteg érintetlen. A háttérsáv kiválasztása a Track Matte Key mintáját követi (Video 1…4, `FxEnv::track`, a Motion beleszámítva).
**Saját megvalósítás**, szabványos különbség-kulcs; külső kód nem került át, a CFA4-azonosító új.
Helye: `crates/project/src/effect.rs` (definíció, `CFA4_OWN`), `crates/render/src/effects.rs` (`difference_matte`), tesztek: `crates/render/src/difference_tests.rs`, fordítások: `i18n/*.tsv` („Difference Matte”, „Clean Plate”).

## Mérés (szintetikus, a Z0 `key_synth` jelenetein; tiszta háttér = a jelenet üres képernyője, Tolerance 10, Softness 10)
Reprodukálás: `cargo test -p cfa4-render --lib difference_ -- --nocapture`.

| Jelenet | MAE | leak | hole |
|---|---|---|---|
| disc | 0,0133 | 0,0000 | 0,0000 |
| uneven | 0,0133 | 0,0000 | 0,0000 |
| hair | 0,0373 | 0,0000 | 0,0000 |

Az egyenetlen háttéren (uneven) a hiba ugyanakkora, mint az egyenletesen: a plate-különbség nem függ a képernyő színének egyenletességétől (a Z2-0 szerint az egyszínű kulcsolók itt gyengébbek).

## Tesztek
háttérsáv nélkül és környezet nélkül bitazonos; az alfa csak csökkenhet; átlátszó háttér nem változtat; az Alpha Channel kimenet szürke és egyezik a Composite alfájával; a Z0-jeleneteken a leak < 1%.

## Korlátok, amit nem mértem
- A mérés **szintetikus**, és a tiszta háttér **pontos** (zajmentes, azonos kamera): valós felvételen a háttér zaja, mozgása, expozíciója a matte-ot rontja; ezt nem mértem (nincs licencelt felvétel, a szabály: saját generátor). Zajos háttérre nincs mérés.
- A matte csak a színkülönbségen alapul: az előtér azon részei, amelyek színe megegyezik a háttérével, lyukasak lehetnek (a „hole” a szintetikus előtérre 0, mert az előtér színe eltér).
- Nincs spill-kezelés (az a P0-1), nincs él-finomítás (P2).
- Csak CPU, nincs GPU-útvonal és sebességmérés (referenciagép PENDING).
- UI-t nem ellenőriztem: az effekt az effektregiszterbe került, az effektböngészőben/Effect Controlsban való megjelenését nem néztem meg, UI-teszt nem készült.
- Golden-képek az F0V-harnessen nem készültek ehhez az effekthez.
