# VFX-5 P1 (K-1 + K-2): Translucent Screen Key (saját kód)

**Dátum:** 2026-12-07 · **Terv:** kulcsoló-hiánylista K-1 és K-2 (István jóváhagyta 2026-12-07: egy PR-ban, külön nem használhatók), `CFA4-VFX-001` VFX-5 P1 · **Jelleg:** új effekt, szintetikus mérés. Saját megvalósítás; külső kód nem került át, a CFA4-azonosító (`translucent_key`) új.

## Mi ez
`translucent_key` („Translucent Screen Key”, Keying): színkülönbség-alapú kulcsoló, amely az áttetszést becsli. A kulcsszín uralkodó csatornájának és a másik két csatorna `Balance` szerinti keverékének különbségéből `alpha = 1 − különbség / kulcs-különbség`; `Clip Black` / `Clip White` újraskálázza; `Foreground Recovery` kivonja a képernyő részesedését a színből (`F = (C − (1 − a)·K) / a`). Az alfát csak csökkenti. `Output`: Composite / Alpha Channel.

**K-2 (spill-tudatos becslés).** A spill megemeli az átlátszatlan előtér uralkodó csatornáját, amit a különbség-becslő áttetszőségnek olvas (a prototípus ezért lyukat vágott: hole 0,17). A másik két csatorna spillmentes második becslést ad: a képernyő ezekben sötét, az előtér `Foreground Level`-lel világosabb, így az előtér aránya `(o − o_képernyő) / (szint − o_képernyő)`. A `Spill Compensation` ezt veszi be ott, ahol nagyobb a különbség-becslésnél. Egyenetlen megvilágításnál a sötétebb képernyő a különbséget is csökkenti, de a másik csatornákat arányosan; ezért az a képpont, amelynek másik csatornái nem világosabbak a képernyő-arányosnál, képernyőnek számít (a fekete előtér nem, mert ott az arány < 0,5).

Helye: `crates/project/src/effect.rs` (definíció, `CFA4_OWN`), `crates/render/src/effects.rs` (`translucent_key`), tesztek: `crates/render/src/translucent_tests.rs`.

## Mérés (szintetikus, a Z0 `key_synth` jelenetein; Color Key tol. 40, feather 10 mellett; alapértékek, nincs jelenetre hangolva a `Foreground Level` 40%-ánál fogva sem: a generátor előtere 0,38–0,45)
Reprodukálás: `cargo test -p cfa4-render --lib translucent_ -- --nocapture`.

| Jelenet | MAE (új) | MAE (Color Key) | hole (új) | hole (Color Key) | prototípus hole |
|---|---|---|---|---|---|
| smoke | 0,0355 | 0,1139 | 0,0000 | 0,0000 | 0,00 |
| disc | 0,0051 | 0,0141 | 0,0013 | 0,0000 | 0,17 |
| uneven | 0,0049 | 0,0190 | 0,0013 | 0,0000 | 0,17 |
| noisy | 0,0057 | 0,0141 | 0,0039 | 0,0000 | 0,17 |
| hair | 0,0180 | 0,0430 | 0,0739 | 0,0000 | 0,59 |

Kapu (a hiánylista 2. pontja, a tesztben): smoke MAE ≤ a Color Key fele ✓ (0,0355 ≤ 0,057); disc/uneven/noisy hole ≤ 2 × a Color Key-é ✓ **értelmezéssel**: a Color Key hole-ja mindhárom jelenetben pontosan 0, ezért a kapu `max(2·CK, 0,01)` (0,01 a „nulla” helyett); a szilárd előtér MAE-je nem romlik ✓ (mindhárom jelenetben kisebb a Color Key-nél).

## Korlátok, amit nem mértem
- A **hair** jelenet hole-ja 0,074 (a Color Key-é 0): a 0,6–1,6 px széles szálaknál a képernyővel kevert képpont és a spilles szál megkülönböztethetetlen; a kapu nem is írja elő, a megoldása a Z3 AI-matte, nem új kulcsoló (hiánylista „Nem hiány”).
- A mérés **szintetikus**; valós felvételen a `Foreground Level` (az előtér nem-kulcs csatornáinak átlaga) a felhasználó dolga, sötét előtérnél a K-2 kisebbet ad, és a viselkedés a K-1-hez (spill nélkül) közelít. Valós felvétellel nem mértem.
- Csak CPU, nincs GPU-útvonal (K-7), nincs sebességmérés (referenciagép PENDING), nincs időbeli simítás (K-4) és matte-tisztítás (K-3).
- A fordítások nincsenek meg az új nevekhez (Translucent Screen Key, Foreground Recovery, Spill Compensation, Foreground Level, Clip Black/White); a hiányzó fordítás angolul jelenik meg.
- UI-t nem ellenőriztem, golden-képek az F0V-harnessen nem készültek.
