# CFA4-CONTROL-SURFACE-GESTURE-001 MG9 – kontextusfüggő húzás átmenetre, feliratra, effektre, címre és hangklipre, validáció (F4)

Állapot: **F0–F3 rakott PR-okban a gazdánál, F4 ez a dokumentum.** „Kész” csak az, ami a mainen van; ez a dokumentum a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket választja szét. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md) (jóváhagyva: t160u, 2026-12-07 04:36; a 17 döntés: t159u). A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 12. fejezet.

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért, szintetikus érték (és így van jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vagy valódi egérre vonatkozó számot nem írok be.

## 1. Lépések és PR-ok

| Lépés | PR (alap) | Tartalom |
|---|---|---|
| F0 | #227 (`cursor/gesture-mg8-f4`, #178) | a jóváhagyott terv a `docs/plans/` alatt; a szülőterv 12. fejezetének MG9-jelölései; `qt-parity.md` 6.23 |
| F1 | #231 (f0) | motor: `transition`, `caption`, `effect` célpont (`read_target`, `resolve_target`, `target_params`); a `playhead.set` az átmenet, a felirat és a klip kezdetét kapja; az `effects.apply` a mutató alatti katalógus-effektet; két új HUD-hiba 34 katalógusban; `control-protocol.md` |
| F2 | #232 (f1) | Qt: `target_at` az idővonalon (felirat-blokk, átmenet; sorrend sávkulcs → Volume-kulcs → átmenet → klip); új `test_qt_gesture_mg9.py` |
| F3 | #233 (f2) | Qt: `target_at` az Effects fában (effekt- és átmenetsor); hiánypótlás: az `effects.tree` fölötti vonás az Effects kontextusban |
| F4 | ez a PR (f3) | ez a dokumentum; `deferred-physical-tests.md` P-MG9-1…6; `qt-parity.md` 6.23/6.32, `hardware-parity.md`; a terv naplósora |

## 2. Elfogadási feltételek (a terv 5–7. fejezete szerint)

| Feltétel | Állapot | Bizonyíték (dobozon futott teszt / kódhely) | Ami István gépén marad |
|---|---|---|---|
| `transition` célpont → a kötött, idő nélküli `playhead.set` az átmenet kezdőképkockáját kapja a projektből (videó- és hangátmenet, több sáv) | ✅ szintetikus | `gesture_ui::mg9_tests::transition_target_fills_the_playhead_time_from_the_project` | P-MG9-1 |
| `caption` célpont → a felirat kezdete; zárolt sávon is | ✅ szintetikus | `caption_target_fills_the_playhead_time_from_the_project` | P-MG9-2 |
| Cím és hangklip `timelineClip` marad ([DÖNTÉS 2]); a `playhead.set` a klip elejére ugrik | ✅ szintetikus | `clip_target_playhead_set_jumps_to_the_clip_start` (grafikus `graphics.newText` klip, hangsávi klip) | P-MG9-4 |
| `effect` célpont → a paraméter nélküli `effects.apply` a katalógus-effektet kapja; a kötés saját `effect` paramétere nyer | ✅ szintetikus | `effect_target_fills_effects_apply_and_the_binding_wins`, `every_catalog_effect_id_is_a_usable_target` | P-MG9-3 |
| Az Effects fa átmenetsora is az `effects.apply` útján alkalmazódik | ✅ szintetikus | `catalog_transition_row_applies_through_effects_apply` | P-MG9-3 |
| Ellenséges `target` (R2.4): hossz, karakterkészlet, ismeretlen mező, vezérlőkarakter, `u64`-en kívüli érték a három új fajtán → hiba | ✅ szintetikus | `hostile_object_targets_are_refused`; Qt: a használhatatlan azonosító semmit nem nevez meg (`test_the_timeline_order_is_track_key_volume_key_transition_clip`, `test_a_caption_block_is_a_caption_target`, `test_an_effects_tree_row_is_an_effect_target`) | – |
| [DÖNTÉS 11] nincs (érvényes) objektum → nincs parancs, HUD: „Nothing to jump to under the pointer” / „No effect under the pointer” | ✅ szintetikus | `a_missing_object_dispatches_nothing`, a módosított `a_missing_keyframe_dispatches_nothing` (állításmódosítás, nem törlés); Qt: `test_the_new_hud_errors_are_shown_in_the_users_language` | P-MG9-3 (preset- és mappasor) |
| A gesztus nem módosítja a projektet (a `playhead.set` nem szerkesztés); V-19 listák változatlanok | ✅ szintetikus | `object_targets_do_not_change_the_project`, `control_surfaces::v19_option_c_allows_the_exact_ids_and_refuses_the_rest` | P-MG9-6 (History panel) |
| `target_params` táblája az új fajtákra | ✅ szintetikus | `target_params_for_object_targets` | – |
| Az evdev-út átveszi a Qt-másolat objektum-célpontját | ✅ szintetikus | `an_evdev_press_takes_the_object_target_of_its_qt_copy` | P-MG9-1 evdev-en is, ha van engedély |
| Qt: felirat-blokk → `caption`, átmenet alsó sávja → `transition`, klipnév-sáv → `timelineClip`; sorrend [DÖNTÉS 10] | ✅ offscreen, valódi motorral is | `test_the_timeline_order_is_track_key_volume_key_transition_clip`, `test_a_caption_block_is_a_caption_target`, `test_real_engine_transition_caption_and_audio_clip` (zárolt és kikapcsolt felirat-sáv) | P-MG9-1, P-MG9-2 |
| Qt: az Effects fa effekt- és átmenetsora → `effect`; preset-, Lumetri-, mappasor és üres hely nem ([DÖNTÉS 6]) | ✅ offscreen, valódi motorral is | `test_an_effects_tree_row_is_an_effect_target`, `test_real_engine_effects_tree_rows` | P-MG9-3 |
| Az Effects fa fölötti vonás az Effects kontextusban van (F3 hiánypótlás; `qt-parity.md` 6.24) | ✅ offscreen, valódi motorral is | `test_the_effects_tree_is_the_effects_context`; `test_real_engine_effects_tree_rows` (`activeContext` = `Effects`); a `_panel_widget` sor nélkül mindkettő elbukik (kipróbálva) | P-MG9-3 |
| A panelek bal gombos átmenet-, felirat- és fa-műveletei változatlanok (V-12, MG0 12.3) | ✅ offscreen | `test_the_left_button_stays_with_the_timeline`, `test_real_engine_transition_caption_and_audio_clip` (bal kattintás, Ctrl+kattintás), `test_the_effects_tree_keeps_its_left_button` (dupla kattintás → `effects.apply`, húzás-forrás); az MG6 ütközésteszt zöld | P-MG9-6 |
| GDR-24: a Qt csak azonosítót küld, az időt a motor számolja | ✅ kódhely | `python/cfa4_qt/gesture_hud.py` `_timeline_caption`, `_timeline_transition`, `_effects_row`, `target_at`; `crates/engine/src/gesture_ui.rs` `resolve_target` | – |
| [DÖNTÉS 13] a találati tűrés a paneleké, új küszöb nincs | ✅ kódhely | a Qt a panelek saját `caption_at`, `transition_hit` és `QTreeWidget.itemAt` találatát használja | P-MG9-5 |
| AC-17 nem romlik | ✅ | `test_qt_gesture_ac17.py` (új parancs nincs) | – |
| i18n: a két HUD-szöveg mind a 34 katalógusban (az en-gb/en-au azonos írásmóddal, megjegyzéssel) | ✅ | `test_qt_translations.py`; `test_the_new_hud_errors_are_shown_in_the_users_language` | a nem angol szövegek anyanyelvi átnézése |
| Valódi egérrel, KDE alatt és HiDPI-n a célpontok eltalálhatók | ⏸ | – | P-MG9-1…6 |

## 3. A dobozon futtatott ellenőrzések (debug)

A doboz: felhős gép, 8 vCPU, 15 GB RAM; nincs valódi egér, KDE-ülés, Wayland és HiDPI-kijelző. A release workspace-build itt memóriahiánnyal leáll, ezért minden futás debug profilban történt. Az F4 futás: 2026-12-07 (Europe/Budapest), a `cursor/gesture-mg9-f4` fején; a Rust kód az F1 óta, a Python kód az F3 óta nem változott.

| Ellenőrzés | Eredmény | Napló |
|---|---|---|
| `cargo test -p cfa4-engine --lib gesture` | 93 zöld (ebből 11 új `mg9_tests`) | `prepush/mg9-f4-engine-gesture.log` |
| `cargo test -p cfa4-engine --no-fail-fast` | 1229 zöld, 1 bukás, 3 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back`, nem gesztus-kód | `prepush/mg9-f4-engine-all.log` |
| `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 13 zöld | `prepush/mg9-f4-cli-serve.log` |
| `cargo test -p cfa4-surface` | 76 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, MG7 P12) | `prepush/mg9-f4-surface.log` |
| clippy (`-p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings`), `cargo xtask fmt-check`, `cargo xtask layers`, `cargo xtask parity --check-checklist` (a dokumentumok után újrafuttatva) | zöld | `prepush/mg9-f4-clippy.log`, `-fmt.log`, `-layers.log`, `-parity.log` |
| Qt offscreen, fájlonként: `test_qt_gesture_mg9.py` 9, `_mg8` 7, `_mg7` 9, `_mg6` 20, `_mg5` 11, `_ui` 7, `_ac17` 6, `_display_servers` 3 | mind zöld (72) | `prepush/mg9-f4-final-test_qt_gesture_*.log` |
| `test_qt_control_surfaces.py` 16; `test_qt_translations.py` 99 | zöld | `prepush/mg9-f4-final-test_qt_control_surfaces.log`, `-translations.log` |
| `test_qt_control_surface_gui.py` | 6 zöld, másolattal futtatva: az eredeti fájl `/opt/cursor/artifacts` mappába ment képernyőképet, ami ezen a gépen nincs; a másolatban csak a mappa más | `prepush/mg9-f4-final-csgui.log` |
| `test_qt_gui.py -k effect` 15; `-k "effect and (tree or panel)"` 2 | zöld | `prepush/mg9-f4-final-qtgui-k-effect.log`, `-k-effects.log` |
| `test_qt_gui.py -k gesture` | 0 teszt (EXIT 5: a fájlban nincs ilyen nevű teszt, az MG8-ban is így volt) | `prepush/mg9-f4-final-qtgui-k-gesture.log` |
| `ruff check python/cfa4_qt` és az új teszt; `ruff format --check` az új teszten; `mypy` (PySide6 típusokkal) a `gesture_hud.py` és `test_qt_gesture_mg9.py` fájlokon | zöld; nincs hiba | `prepush/mg9-f4-final-ruff.log`, `-ruff-format.log`, `-mypy.log` |

**Amit a dobozon nem lehet lefuttatni:** a teljes `cargo xtask ci` (release build, memória); a teljes `python/tests/test_qt_gui.py` sorozat (memória, hosszú futás; csak a fenti szűrt és fájlonkénti futások); a két ismert Qt-alapvonali bukás (`test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`) ebben a körben nem futott újra (az F1-ben a magyar katalógus tesztje csak az ismert, már meglévő csomagjavító szöveg miatt bukott); a valódi egér, a KDE-ülés és a HiDPI.

A `ruff format --check python/cfa4_qt/gesture_hud.py` két, már az MG9 előtti alapban is így álló sort jelez (a `_panel_widget` visszatérési sora és a `_wheel` modális-ablak feltétele); ezeket nem formáztam át, hogy a diff az MG9-re szorítkozzon.

A rakott PR-okon a `cargo-check` és a `branch-ownership` ellenőrzés csak akkor fut, amikor a gazda a PR alapját `main`-re állítja; addig a helyi ellenőrzés az egyetlen bizonyíték. A `main` (`8aaf8bb8a`, 2026-12-07) és az F4 fej helyi `git merge-tree` próbája csak a 32 teljes i18n-katalógusban jelez ütközést (az MG7/MG8 lánc már meglévő ütközése a mainnel; kódütközés nincs). Ezt a gazda oldja fel; a kitolt ágakat nem frissítem.

## 4. István gépén: eljárások és jegyzőkönyv (2026-12-24…27)

A fizikai teszteket István 2026-12-06-án (t152u) a 2026-12-24…27 közötti időszakra tette; a sorok a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md)-ben is megvannak, az MG7 P0–P16 és az MG8 P-MG8-1…4 mellett. A „Mért” oszlopot István tölti ki. Előfeltétel: demóprojekt egy videoátmenettel és egy hangátmenettel, egy feliratsávval több felirattal, egy címmel (grafikus klip), egy hangklippel, kijelölt klipekkel; a tanult oldalgomb; a Timeline kontextusban `playhead.set`, az Effects kontextusban `effects.apply` paraméter nélkül.

1. **P-MG9-1 (átmenet)** – KDE Plasma Waylanden, valódi egérrel, oldalgombos vonás egy átmenet alsó sávja fölött → a lejátszófej az átmenet kezdőképkockájára áll; a klipnév-sávon indított vonás a klipet célozza; rövid átmeneten is.
2. **P-MG9-2 (felirat)** – oldalgombos vonás egy felirat-blokk fölött → a lejátszófej a felirat kezdetére áll; zárolt sávon is; a felirat dupla kattintása a Text panelre vált (változatlan).
3. **P-MG9-3 (effekt)** – oldalgombos vonás az Effects fa egy effektsora (és egy átmenetsora) fölött → a kijelölt klipekre kerül; mappa- vagy presetsor fölött HUD-hiba („No effect under the pointer”), nem kerül semmi; kijelölés nélkül a motor mai hibaüzenete látszik.
4. **P-MG9-4 (cím és hangklip)** – a cím- és a hangklip fölött a `playhead.set` a klip elejére ugrik; a Volume-kulcson a kulcs (MG8) nyer.
5. **P-MG9-5 (HiDPI)** – 125% és 150% skálázáson az átmenet 7 px-es szélzónája, a felirat-blokk széle és az Effects fa sora kézzel eltalálható-e. Ha nem, az eltérésből külön, jóváhagyandó javítás lesz.
6. **P-MG9-6 (a panelek saját viselkedése)** – átmenet húzása/szélezése, felirat húzása/vágása, a fa húzás-ejtése és dupla kattintása változatlan; a gesztus után a History panel üres marad (a `playhead.set` nem szerkesztés; az `effects.apply` egy visszavonható lépés, ha futott).

| # | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|
| P-MG9-1 | | | |
| P-MG9-2 | | | |
| P-MG9-3 | | | |
| P-MG9-4 | | | |
| P-MG9-5 | | | |
| P-MG9-6 | | | |

Az MG9 kapuja (mint az MG6/MG7/MG8-é) addig **részben teljesül**.

## 5. Ismert határok (nem hiba, vállalt)

- A Project Object (a Project panel eleme) nem célpont ([DÖNTÉS 7]); a VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva (MG8 [DÖNTÉS 2]).
- A cím és a hangklip nem külön célpontfajta, hanem `timelineClip` ([DÖNTÉS 2]).
- Preset-, Lumetri-preset- és mappasor nem célpont: a parancsaik nem köthetők ([DÖNTÉS 6]).
- Az `effects.apply` a kijelölt klipekre kerül, nem a mutató alatti klipre (a terv 9. fejezetének kockázata; P-MG9-3 ellenőrzi).
- A találati tűrés a paneleké; új küszöb nincs, HiDPI alatt mérésre vár (P-MG9-5).
- A használhatatlan azonosítójú átmenet-, felirat- vagy fasor semmit nem nevez meg (nem a mögötte lévő klipet): ilyenkor nincs célpont, és a HUD hibát jelez.
- F3 hiánypótlás: az Effects fa fölötti vonás mostantól az Effects kontextusban van (korábban `global` volt, mert a fa nézetablaka adta a widgetnevet). Aki eddig globális kötést használt a fa fölött, ott most az Effects kontextus kötései futnak (a motor kontextus-szabálya szerint nincs visszaesés a globálisra).
- A nem angol katalógusok MG9-szövege a bot első fordítása; anyanyelvi átnézés kell.

## 6. Változási napló

- 2026-12-07 — F4: első változat (a dobozon futott ellenőrzések, a feltételek táblája, István gépének sorrendje és jegyzőkönyve).
