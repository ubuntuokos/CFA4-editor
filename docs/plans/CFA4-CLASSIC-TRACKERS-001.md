# CFA4-CLASSIC-TRACKERS-001 — Klasszikus (nem AI-s) követők

Állapot: **JÓVÁHAGYVA (István, 2026-12-07)**. Fejlesztés a beolvasztás után indul (R1.1, R1.5).
István döntése (2026-12-07): a §3 hiányokat pótolni kell; **sík-követő: igen; sablonkövető: igen**.
Dátum: 2026-12-07 · Tulajdonos, jóváhagyó: ubuntuokos (István)
Helyettesíti a régi tárolóban elveszett tervet; külön terv `docs/plans`-ben korábban sem volt (a `masks.track` az M5 roadmap-sorban élt).
Alap: `CFA4-editor` `main` (8aaf8bb8), `docs/gaps.md`, [OBJECT-MASK-PLAN-001](OBJECT-MASK-PLAN-001-2026-11-03.md) §1 („a klasszikus követők külön terv tárgya”), `ELLENORZES-CFA4-EDITOR-2026-12-06.md`.
Kapcsolódó: [CFA4-STABILIZER-001](CFA4-STABILIZER-001.md) (ugyanaz az LK-alap).

## 1. Összefoglaló

A CFA4-nek két klasszikus, AI nélküli követője van, és mindkettő parancsból hívható. Ez a terv rögzíti őket, a rájuk épülő objektumkövetést, és a hiányokat. A modellalapú detektálás, szegmentálás és propagálás (OBJECT-MASK-PLAN B–F) **nem** része: az az ADR 0008 AI-rétegéhez és az F0 kapuhoz kötött.

## 2. Ami kész (commitokból és kódból; tesztfutást nem végeztem)

| Elem | Tartalom | Hely / bizonyíték |
|---|---|---|
| Pontkövető (`tracker: "points"`) | Shi–Tomasi jegypontok, 4 szintű piramisos Lucas–Kanade, előre-hátra ellenőrzés (0,5 px), RANSAC (Position / Position-Rotation / Position-Scale-Rotation), fix magú, determinisztikus; legfeljebb 160 jegypont | `crates/render/src/track.rs`, `masks.track` |
| Korrelációs szűrő (`tracker: "correlation"`) | KCF-alapú (Henriques és társai, TPAMI 2015), CSRT-féle térbeli megbízhatóság, DSST-féle skálabecslés, MOSSE-féle PSR megbízhatóság; HOG-szerű 10 csatornás jellemzők; cikkekből, kódátvétel nélkül | `crates/render/src/cftrack.rs`; `7c5bcb53` (2026-11-03), `19ac144c` (2026-11-11) |
| `masks.track` | előre / hátra, kockaszám, módszer, követő, `wait`; háttérjob | `crates/engine/src/masks.rs` |
| `objects.track` (OM-A5b) | egy objektum dobozát követi a médián át; kockánként `ObjectSample`; egy összevont visszavonási lépés; a követés az elvesztésnél megáll; legfeljebb 100 000 kocka | `crates/engine/src/objects_track.rs`, `370b4ff1` |
| SORT többobjektum-követő | IoU, Kalman-szűrő, magyar módszer (újraírva Rustban, BSD-3-Clause eredetből) | `crates/objtrack/` (`64c2110a`, OM-A4) |
| Kezelőfelület | az Effect Controls hívja a `masks.track`-et (`panels/effect_controls.py`, 751. sor) | a követőválasztó megjelenését nem ellenőriztem |

Megjegyzés: az `objtrack` crate az AI-tároló felé költözik (a jóváhagyott `CFA4-AI-MODULES-POTLASI-TERV-2026-12-06`, L4). Ez a terv nem nyúl hozzá; a költözés után a hivatkozásokat frissíteni kell.

## 3. Hiányok

1. A követőt választó UI és az eredmény minősége a Qt 6 felületen nem igazolt (lásd fent); az `objects.track` Qt 6 felülete nincs (az Ellenőrzés §3 szerint nincs objektum-panel).
2. **Nincs követési minőségmérce**: sem közös tesztkészlet (gyors mozgás, takarás, skálaváltás, elmosódás), sem hibahatárok a két követőre.
3. **Nincs újrakeresés elvesztés után**: a követés megáll, és kézzel kell újraindítani; nincs drift-ellenőrzés (pl. a kezdősablonhoz mért hasonlóság).
4. **Nincs sablonkövető** (blokk-illesztés, ZNCC) és nincs **sík-követő** (homográfia egy síkfelületre, pl. képernyő- vagy táblacsere). Ezek a klasszikus effektekhez (sarokcsap, pontkövetés kulcskockákká) kellenek; a repóban nem találtam rájuk tervet vagy parancsot.
5. Kulcskocka-kimenet: a követési eredmény effektparaméter-kulcskockává alakítása (nem csak maszkpálya) nincs meg; nem ellenőriztem, hogy a Transform effekthez van-e.

## 4. Lépések

| ID | Lépés | Átvételi feltétel |
|---|---|---|
| T1 | Követési tesztkészlet és mérőszám (szintetikus mozgású sorozatok `target/fixtures/`-be generálva, nem commitolva, R6.4; középponthiba, IoU, elvesztési kocka) mindkét követőre | Mért alapérték a referenciagépen; a jegyzőkönyv a tervben |
| T2 | Elvesztés-kezelés: megbízhatósági küszöb, sablon-hasonlóság alapú drift-jelzés, opcionális újrakeresés a legutóbbi ismert ablakban | Szintetikus takarásos fixture-ön a követés visszatér; a jelzés a parancs eredményében szerepel |
| T3 | Sablonkövető (ZNCC, piramisos, szubpixeles csúcs) mint harmadik `tracker` érték | Egységteszt ismert eltolásra; a meglévő két követő viselkedése változatlan |
| T4 | Sík-követő: a pontkövető jegypontjaiból homográfia (a `homography::fit_robust` újrahasznosítva), sarokpontpálya kimenet | Sarokcsap-effekthez használható pálya; a parancs ellenséges paraméterekkel tesztelt |
| T5 | Követési eredmény → effektparaméter-kulcskockák (pozíció, skála, forgatás) | `tracking.applyToEffect`-szerű parancs (név a jóváhagyáskor), visszavonható egy lépésben |
| T6 | Qt 6 felület: követőválasztó (points / correlation / sablon / sík), előrehaladás, megszakítás, objektum-panel az `objects.*` parancsokhoz (az OM-A5a után) | Automation-azonosítók, `--smoke --screenshot`, i18n-sorok |

Sorrend: T1 → T2 → T3/T4 → T5 → T6. Az OM-A5a (`objects.createFromBox/list/remove/rename`) az OBJECT-MASK-PLAN-001 tárgya, nem ezé.

## 5. Szabályok és licenc

- Csak cikkekből és nyilvános specifikációból implementálunk; OpenCV (CSRT/KCF) kódja nem kerül be (R3.2, R5.4). Átvett kód esetén fejléc és a `docs/licensing.md` §5 sor ugyanabban a commitban (R3.1).
- Az idő `cfa4_time::Tick`; nincs `f64` másodperc szerkesztési számolásban (R5.10).
- A követők háttérjobban, `catch_unwind` alatt, megszakíthatóan futnak (R2.5); a számok ellenségesek (R2.4); korlátos foglalás.
- Közös fájlok (`i18n/*.tsv`, `Cargo.toml`) csak saját sorokkal (R1.10).

## 6. Döntések

Eldöntve (István, 2026-12-07):
1. Sík-követő (T4): **igen**. A kulcskocka-kimenet (T5) a „hiányokat pótolni kell” alapján szintén a tervben marad; a sarokcsaphoz és a címkövetéshez kell.
2. Sablonkövető (T3): **igen**.
3. Minden §3 hiány pótlandó: T1–T6 mind a terv része.

A `docs/gaps.md` G12/G18 sorát a jóváhagyott javaslat szerint külön kis docs PR frissíti (nem ez a PR).

## 7. Változások

| Dátum | Változás |
|---|---|
| 2026-12-07 | Újraírva |
| 2026-12-07 | István döntése: a hiányok pótlandók, sík-követő és sablonkövető igen; §6 frissítve, jóváhagyva |
