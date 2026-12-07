# VFX-5 P0-3: Inner/Outer Matte (saját kód)

**Dátum:** 2026-12-07 · **Terv:** `CFA4-VFX-001` VFX-5, a jóváhagyott besorolás és sorrend szerint (`docs/plans/CFA4-VFX-001-VFX-1-BESOROLAS.md`, P0-3); indítás: István, 2026-12-07 · **Jelleg:** új effekt, szintetikus mérés.

## Mi ez
`inner_outer_matte` („Inner/Outer Matte”, Keying): garbage matte élbecsléssel. Az „Inner Matte” (egy másik videósáv alfája) a biztosan előteret, az „Outer Matte” a lehetséges előteret jelöli; a külső matte-on kívül a réteg el van vágva. A két matte közötti sávban az alfát a réteg saját színéből becsüli: a pixelt a biztos előtér és a biztos háttér **helyi** átlagszíne közötti egyenesre vetíti (kijelzőkódolt, egyenes szín), a „Sample Radius” sugarú négyzetben (integrálképekkel). Az alfa csak csökkenhet. Belső matte nélkül a külső matte sima garbage matte (az alfa szorzódik vele); külső matte nélkül, vagy környezet nélkül a réteg érintetlen. „Output”: Composite vagy Alpha Channel. A sávok kijelölése a Track Matte Key mintáját követi (Video 1…4, `FxEnv::track`, a Motion beleszámítva).
**Saját megvalósítás**, szabványos színvonal-vetítéses élbecslés; külső kód nem került át, a CFA4-azonosító új.
Helye: `crates/project/src/effect.rs` (definíció, `CFA4_OWN`), `crates/render/src/effects.rs` (`inner_outer_matte`), tesztek: `crates/render/src/inner_outer_tests.rs`, fordítások: `i18n/*.tsv` (az en-au és en-gb csak az eltérő szavakat listázza, ezért nem kaptak sort).

## Mérés (szintetikus, a Z0 `key_synth` jelenetein; belső matte = a pontos igazság ≥ 0,999, külső matte = az igazság 6 képponttal növesztve, Sample Radius 12)
Reprodukálás: `cargo test -p cfa4-render --lib inner_outer_ -- --nocapture`.

| Jelenet | MAE matte nélkül | MAE kulcsolva | leak | hole |
|---|---|---|---|---|
| disc | 0,7633 | 0,0031 | 0,0000 | 0,0000 |
| uneven | 0,7633 | 0,0032 | 0,0006 | 0,0000 |
| noisy | 0,7633 | 0,0044 | 0,0015 | 0,0000 |

## Tesztek
külső matte nélkül és környezet nélkül bitazonos; az alfa csak csökkenhet, és a külső matte-on kívül 0; belső matte nélkül az alfa × külső matte; az Alpha Channel kimenet szürke és egyezik a Composite alfájával; a Z0-jeleneteken a hiba a matte nélküli érték ≤ 25%-a, és a biztos előtér átlátszatlan marad.

## Korlátok, amit nem mértem
- A mérés **szintetikus**, és a két matte az igazságból **pontosan** készült (valós használatban kézzel vagy más effekttel rajzolt matte pontatlanabb): ez az élbecslés felső határa, nem valós teljesítmény.
- **Haj:** a Hair jelenetben a szálak 0,6–1,6 képpont szélesek, a belső matte (igazság ≥ 0,999) üres, ezért nincs mintaelőtér és az élbecslés nem fut; a jelenetet nem mértem, csak a „csak csökkenhet” tesztben szerepel. Hajhoz az AI-matte (Z3) az indok.
- A becslés a helyi átlag-egyenesre vetít: ha az előtér és a háttér helyi átlaga közel azonos (kis `|F−B|`), az alfa a belső matte értékére esik vissza; spill és áttetsző előtér ezen az úton nem kezelt (az P0-1, ill. P1).
- Csak CPU, nincs GPU-útvonal és sebességmérés (referenciagép PENDING); az integrálképek `f64`, memóriaigény ~ 2 × 32 bájt/képpont.
- UI-t nem ellenőriztem: az effekt az effektregiszterbe került, az effektböngészőben/Effect Controlsban való megjelenését nem néztem meg, UI-teszt nem készült.
- Golden-képek az F0V-harnessen nem készültek ehhez az effekthez.
- A P0-2 (Difference Matte, #198) ugyanazokat a közös sorokat (`CFA4_OWN`, effektlista, i18n) érinti: a második beolvasztásnál kézi egyesítés kellhet.
