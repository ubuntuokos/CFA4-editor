# CFA4-CFA3-CREATIVE-001 – 0.3 (Quick Clip)

**Állapot:** 0.3 – JÓVÁHAGYVA (István, 2026-12-06: „jóváhagyom és véglegesítsd”). A szöveg a jóváhagyott md változatlan tartalma, csak ez az állapotsor és a cím változott (R1.14a). A fejlesztés az F1 részletes tervének külön jóváhagyásával indul (§5, Q-8).
**Alap:** 0.1 (#184) és 0.2 (#186), ezeket nem módosítja, csak kiegészíti. A hypit-ai-t nem olvastam.
**Forrás:** `origin/main` (2026-12-06): `docs/gaps.md`, `docs/qt-parity.md`, `docs/marketing-tools.md`, `docs/architecture.md`, `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md` §4.1, `pyproject.toml`.

## 1. Elfogadott javaslatok (István, 2026-12-06: „A tervben szereplő javaslataidat elfogadom”)
Az elfogadás a felmérés és ennek a vázlatnak minden javaslatára vonatkozik; ezek döntések. Ez nem a terv jóváhagyása (R1.2a): fejlesztés a kifejezett „jóváhagyva” / „mehet” után indul.
| # | Elfogadott javaslat | Honnan |
|---|---|---|
| Q-1 | A hangklónozás kimarad az első körből; a Quick Dub klónozás nélkül kezdhető. | 0.2 §6/8 javaslata |
| Q-2 | A klipjelölt-pontozás csak helyben fut; felhős szolgáltatás nem. (Hogy heurisztika vagy helyi LLM, az az F3 terve dönti el.) | 0.2 §6/9 |
| Q-3 | Az első fejlesztési terv az **F1: önálló gyors mód váza** (belépési pont, egyszerű Qt6-felület, közös projektformátum, körút-teszt). | felmérés §3.4 |
| Q-4 | A gyors mód nem külön motor: a meglévő parancsrétegen, `cfa4-route`-on és projektformátumon fut. | 0.1 §2.2, 0.2 §4.1 |
| Q-5 | A terv 0.1-ről indult számozással megy tovább (az elveszett 1.2 nem folytatódik). | 0.1 §5/5 |
| Q-6 | A §2 javítás és a §3 besorolás érvényes: a 9:16 eszközök meglévők, csak a gyors módba kötendők. | 0.3 §2–3 |
| Q-7 | Az F1 hatóköre a §4 szerint. | 0.3 §4 |
| Q-8 | A fázisrend a §5 szerint (F1 → F2 → F3 → F4, mindegyik külön terv-md és külön jóváhagyás). | 0.3 §5 |

Nyitva marad: 0.2 §6/6 (CFA3 váz = FA3 QuickClip), /7 (platformok), /10 (gaps.md-sorok), /11 (Videó-6 két programja); 0.1 §5/0, /3, /4.

## 2. Javítás a 0.2 §3-hoz: ami már megvan a CFA4-ben
A 0.2 a platformprofilokat „valószínűleg új”-nak, a duckolást hiányzónak vette. A `main` szerint ezek **megvannak** (motorparancsként, a Qt6 menüben a parancsregiszterből):
| Képesség | Parancs | Hol |
|---|---|---|
| Közösségi biztonsági sáv (TikTok, Reels, Shorts) a monitoron | `view.socialSafeZone.*` | `docs/marketing-tools.md`, `crates/engine/src/social.rs` |
| 9:16 / 1:1 / 4:5 / 16:9 újrakeretezett sorozatmásolat, Auto Reframe effekttel | `sequence.autoReframe` | uo. |
| Minden képarány egy lépésben az export-sorba, −14 LUFS | `export.socialDeliverables` | uo. |
| Export előtti ellenőrzés (villanókocka, fekete rés, túl gyors felirat, biztonsági sáv alatti szöveg) | `sequence.checkDelivery` | `crates/engine/src/delivery_check.rs` |
| Word by Word / Typewriter szöveganimáció | `graphics.textAnimator.*` | `crates/project/src/text_animator.rs` |
| Ütemjelölők zenére | `markers.addBeats` | `crates/engine/src/beat_markers.rs` |
| Automatikus duckolás | `essentialSound.generateDucking` | `docs/architecture.md` |
| Átirat, szövegalapú vágás, feliratok | Text panel (qt-parity 3.23) | a Whisper kiadásban ki van kapcsolva (G19) |

**Következmény:** a 0.2 F2 („9:16 kimenet”) nagy része kész; ami marad, az a gyors módba kötése.

## 3. F0 hiányelemzés (a 0.1 §3 négy feltétele szerint)
| Jelölt | CFA4-ben | Besorolás |
|---|---|---|
| **Önálló gyors mód** (belépés, egyszerű felület, átadás a teljes szerkesztőnek) | nincs; minta: Feliratozó D1 (SUBTITLE-STUDIO §4.1) | **új, F1** |
| Platformprofilok, biztonsági sáv, többképarányos export | megvan (§2) | **meglévő, bekötendő** |
| Karaoke (szavankénti kiemelésű) felirat | G12 jelölt, nincs kész; a Word by Word animátor rokon, de nem szóidőzítés-alapú | **G12, F2-ben** |
| Arcalapú Auto Reframe (YuNet, BSD-3) | G12 jelölt; ma kiemeltség-centroid | **G12, F2-ben** |
| Whisper a kiadásban | G19 (5–10 ó) | **előfeltétel** az F2–F4 átirat-alapú részeihez |
| Klipjelölt-pontozás átiratból + emberi átnézés | nincs | **új, F3** |
| Fit-to-Clip | nincs | **új, F4** |
| Quick Dub (klónozás nélkül) | Kokoro TTS és Whisper megvan; lánc nincs | **új, F4** |
| Duckolás | megvan | **meglévő** |

Licenc: az F0-ban csak a G12-ben már megnevezett modellek jönnek szóba (YuNet BSD-3, RVM GPL-3, MODNet Apache-2). A 0.1 §5a / 0.2 §2.3 donorjainak SPDX-igazolása akkor kell, ha egy fázis tényleg merít belőlük; kód átvételéről most nincs szó.

## 4. F1 hatókör (döntés, Q-7)
1. **Belépés:** két belépési pont, közös motor, mint a Feliratozónál (VISION 7. alapelv): „Gyors klip” munkaterület a CFA4-ben, és külön indítás saját menübejegyzéssel. Hogy saját programfájl (`cfa4-quickclip`) vagy a `cfa4-qt` indítási módja (pl. `--quick-clip`), azt az F1 F0-lépése méri ki (indítási idő, csomagolás), a Feliratozó F0 döntésével egyezően.
2. **Felület (Qt6, `python/cfa4_qt/`):** egy ablak: médiabetöltés, egy sávos idővonal, előnézet bekapcsolt biztonsági sávval, képarány-választó (9:16 alapból), felirat be/ki, export a meglévő Social Deliverables-szel. Minden elem parancs automatizálási id-vel.
3. **Projektformátum:** ugyanaz a projektfájl; a gyors mód csak egy nézet. „Megnyitás a teljes szerkesztőben” és vissza.
4. **Átvételi feltételek:** körút-teszt (gyors → teljes → gyors, az idővonal változatlan); `--smoke --screenshot` kép a gyors módról; minden új parancs a parancsregiszterben; ruff, mypy (új fájl szigorúan), pytest zöld; a Rust-oldalon csak akkor kell változás, ha egy parancs hiányzik.
5. **Nincs benne:** MI-funkció, klipjelölt, dub. Ezek az F2–F4.

## 5. Fázisok (döntés, Q-8)
- **F1** önálló gyors mód váza (§4).
- **F2** a meglévő 9:16 eszközök és a G12 két jelöltje (karaoke felirat, arcalapú reframe) a gyors módban; előfeltétel a G19.
- **F3** klipjelölt-pontozás helyben, emberi átnézéssel (Q-2).
- **F4** Fit-to-Clip, Quick Dub klónozás nélkül (Q-1).
Mindegyik fázis külön terv-md és külön jóváhagyás.

## 6. Kérdések Istvánnak
1. Jóváhagyod a 0.3-at („jóváhagyva” / „mehet”), hogy utána az F1 részletes terve elkészüljön (md-ben, jóváhagyásra)?
2. A 9:16 eszközök (§2) a te szemedben is „megvannak”, vagy a gyors módhoz más platformprofil kell (pl. hosszkorlát, platformonkénti kódolási előbeállítás)?
3. A 0.2 §6/6, /7, /10, /11 kérdései továbbra is nyitottak; az F1-hez egyik sem kell, az F2-höz a /7 igen.
