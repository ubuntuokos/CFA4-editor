# VFX-5 K-3: Matte Refine (saját kód)

**Dátum:** 2026-12-07 · **Terv:** kulcsoló-hiánylista K-3 (`docs/plans/CFA4-VFX-001-KULCSOLO-HIANYLISTA-2026-12-07.md`, jóváhagyva), a K-1 (Translucent Screen Key) a `main`-en · **Jelleg:** új effekt, szintetikus mérés. Saját megvalósítás szabványos eljárásokra (négyzetes erózió, vezetett szűrő, kontraszt-görbe); külső kód nem került át.

## Mi ez
`matte_refine` („Matte Refine”, Keying): a kulcsoló által az alfában hagyott matte-ot tisztítja, bármelyik kulcsoló után láncolva. `Choke` (0–5 px) erodálja a matte-ot; `Refine Radius` / `Refine Amount` / `Refine Detail` vezetett szűrővel (vezető: a kijelzőkódolt luma) a kép saját éleihez igazítja; `Edge Contrast` a lágy élt keményíti. Csak az alfát módosítja, és csak ott, ahol a réteg alfája már > 0 (amit a kulcsoló átlátszóvá tett, az az marad); a színt megtartja (a premultiplikált képpont az alfával arányosan skálázódik). `Output`: Composite / Alpha Channel. Határok: sugár ≤ 64 px, nem véges paraméter 0.

Helye: `crates/project/src/effect.rs` (definíció, `CFA4_OWN`), `crates/render/src/effects.rs` (`matte_refine`), tesztek: `crates/render/src/matte_refine_tests.rs`.

## Mérés (szintetikus, Z0 jelenetek; Color Key tol. 40, feather 10; él-sáv = ahol a valós alfa 0,02 és 0,98 között van)
Reprodukálás: `cargo test -p cfa4-render --lib matte_refine_ -- --nocapture`.

| Jelenet | él-MAE: Color Key | Color Key + Edge Thin 1 | Matte Refine (alapérték) | Refine + Contrast 60 |
|---|---|---|---|---|
| disc | 0,2250 | 0,3553 | 0,2037 | 0,2644 |
| uneven | 0,2241 | 0,3517 | 0,1877 | 0,2669 |
| noisy | 0,2255 | 0,3593 | 0,1928 | 0,2649 |
| hair | 0,2461 | 0,5213 | 0,2043 | 0,2705 |
| smoke | 0,1725 | 0,1676 | 0,1618 | 0,1929 |

Kapu (a tesztben, a smoke kivételével): az alapértékű Refine él-MAE-je kisebb a Color Key-énél és a Color Key + Edge Thin-énél is ✓. A teljes kép MAE-je alig változik (disc 0,0141 → 0,0153, uneven 0,0190 → 0,0192, hair 0,0430 → 0,0415).

## Korlátok, amit nem mértem
- A javulás **mérsékelt** (kb. 8–18% az él-sávban); az `Edge Contrast` ezen a szintetikus anyagon rontja az él-MAE-t (a valós él lágy), ezért alapértéke 0.
- A teljes-kép MAE a disc jeleneten 8%-kal nőtt: a vezetett szűrő a lágy él környékén nem tökéletes.
- Szintetikus anyag; valós felvételen, mozgásban (K-4 időbeli simítás) nem mértem. Csak CPU, nincs sebességmérés (referenciagép PENDING), nincs GPU-útvonal (K-7).
- A fordítások az új nevekhez (Matte Refine, Choke, Refine Radius/Amount/Detail, Edge Contrast) nincsenek meg; a hiányzó fordítás angolul jelenik meg. UI-t és golden-képet nem ellenőriztem.
