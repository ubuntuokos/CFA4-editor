# CFA4-CONTROL-SURFACE-GESTURE-001 MG8 – kontextusfüggő húzás kulcskockára, validáció (F4)

Állapot: **F0–F3 rakott PR-okban a gazdánál, F4 ez a dokumentum.** „Kész” csak az, ami a mainen van; ez a dokumentum a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket választja szét. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md) (jóváhagyva: t156u, 2026-12-06 19:32; a 13 döntés: t155u). A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 12. fejezet.

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért, szintetikus érték (és így van jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vagy valódi egérre vonatkozó számot nem írok be.

## 1. Lépések és PR-ok

| Lépés | PR (alap) | Tartalom |
|---|---|---|
| F0 | #161 (`cursor/gesture-mg7-evdev-hianyok`, #159) | a jóváhagyott terv a `docs/plans/` alatt; a szülőterv 12. fejezetének pontosító mondata; `qt-parity.md` 6.23/6.24; `control-protocol.md` |
| F1 | #165 (f0) | motor: a `keyframe` és `trackKeyframe` célpont (`read_target`, `target_params`), a `playhead.set` a kulcs idejét kapja, nincs kulcs → nincs parancs és HUD-hiba; az evdev-út is átveszi a célpontot; i18n |
| F2 | #171 (f1) | `playhead.nextKeyframe` / `playhead.prevKeyframe` (Sequence menü, alapbillentyű és undo nélkül), gesztus-célpont `clip` |
| F3 | #175 (f2) | Qt: `target_at` a három kulcsfelületre (Effect Controls kulcs, sávautomatizálás-kulcs, klip Volume-kulcsa), kulcs-elsőbbség a klip előtt |
| F4 | ez a PR (f3) | ez a dokumentum; `deferred-physical-tests.md` P-MG8-1…4; `qt-parity.md` 6.23/6.31, `hardware-parity.md`; a terv naplósora |

## 2. Elfogadási feltételek (a terv 3–6. fejezete szerint)

| Feltétel | Állapot | Bizonyíték (dobozon futott teszt / kódhely) | Ami István gépén marad |
|---|---|---|---|
| `keyframe` célpont → `playhead.set` időt kap a projektből, sebesség és fordítás mellett, kimerevítésen nincs | ✅ szintetikus | `gesture_ui::mg8_tests::keyframe_target_fills_the_playhead_time_from_the_project`, `keyframe_target_follows_speed_and_reverse_and_refuses_a_frame_hold` | P-MG8-1 |
| `trackKeyframe` célpont: a motor ellenőrzi, hogy a sávon azon az időn kulcs van | ✅ szintetikus | `track_keyframe_target_is_checked_against_the_lane` | P-MG8-2 |
| A kulcs a klipjét átadja a klipparancsoknak (`effects.apply`, `effects.remove`, `playhead.*Keyframe`) | ✅ szintetikus | `keyframe_target_gives_its_clip_to_clip_commands`, `keyframe_navigation_takes_the_clip_under_the_pointer` | – |
| Ellenséges `target` (R2.4): hossz, karakterkészlet, korlátok, ismeretlen mező, vezérlőkarakter, hiányos kulcs-célpont → hiba | ✅ szintetikus | `hostile_keyframe_targets_are_refused`; a módosított `the_object_under_the_pointer_fills_the_missing_parameter_only` | – |
| [DÖNTÉS 9] nincs (érvényes) kulcs → nincs `surfaceAction`, HUD: „No keyframe under the pointer”, a kötött `time` változatlanul fut | ✅ szintetikus | `a_missing_keyframe_dispatches_nothing`; Qt: `test_the_hud_error_is_shown_in_the_users_language` | – |
| [DÖNTÉS 8] projektet módosító kulcsparancs nem köthető; a V-19 listák változatlanok | ✅ | `project_changing_keyframe_commands_are_not_bindable` (`effects.addKeyframe`, `deleteKeyframe`, `setInterpolation`, `mixer.deleteKeyframe`), `control_surfaces::v19_option_c_allows_the_exact_ids_and_refuses_the_rest` | – |
| Az evdev-út ugyanúgy átveszi a Qt-másolat célpontját | ✅ szintetikus | `an_evdev_press_takes_the_target_of_its_qt_copy` | P-MG8-1 evdev-en is, ha van engedély |
| [DÖNTÉS 7] előző/következő kulcs: minden animált effekt- és maszkparaméter, Volume-mal; a lejátszófej marad, ha nincs kulcs; nincs undo | ✅ szintetikus | `keyframe_nav_tests::next_and_previous_keyframe_visit_every_animated_parameter_of_the_selected_clip`, `keyframe_navigation_follows_speed_and_frames_and_stays_without_keys` | – |
| GDR-25: a navigáció menüből elérhető, alapbillentyű nélkül; `gesture_command_allowed` igaz (névtér) | ✅ offscreen | `keyframe_nav_tests::the_keyframe_commands_are_in_the_sequence_menu_without_a_key`; Qt: `test_sequence_menu_has_the_keyframe_navigation_and_it_runs_the_command` | – |
| Qt: Effect Controls kulcs → `keyframe` célpont; maszkkulcs; használhatatlan hivatkozás nem nevezi meg a klipet | ✅ offscreen | `test_a_stroke_over_an_effect_controls_key_names_that_keyframe`, `test_mask_keys_and_hostile_references_on_the_effect_controls_lane` | P-MG8-1 |
| Qt: idővonalon sávkulcs → Volume-kulcs → klip sorrend ([DÖNTÉS 5]); az MG5 klip-célpont nem romlik | ✅ offscreen, valódi motorral is | `test_on_the_timeline_a_track_key_comes_before_a_volume_key_and_a_key_before_the_clip`, `test_real_engine_timeline_keys_are_named_by_their_ids` | P-MG8-2 |
| A panelek bal gombos kulcshúzása változatlan (V-12, MG0 12.3) | ✅ offscreen | `test_the_left_button_key_drag_stays_with_effect_controls`; az MG6 ütközésteszt zöld (`test_qt_gesture_mg6.py`) | P-MG8-4 |
| GDR-24: a Qt csak azonosítót küld, az idő a motoré | ✅ kódhely | `python/cfa4_qt/gesture_hud.py` `_lane_key`, `_timeline_key`, `target_at` | – |
| AC-17 (menü és billentyű a V-19 pontos parancsokhoz) nem romlik | ✅ | `test_qt_gesture_ac17.py` (az új parancsok a `playhead.*` névtérben vannak, nem pontos V-19 azonosítók) | – |
| i18n: HUD-szöveg minden katalógusban | ✅ | `test_qt_translations.py`; a szöveg az F1-gyel jött, a menüfeliratok már megvoltak | a nem angol szövegek anyanyelvi átnézése |
| Valódi egérrel és HiDPI alatt a kulcsok eltalálhatók | ⏸ | – | P-MG8-1…4 |

## 3. A dobozon futtatott ellenőrzések (debug)

A doboz: felhős gép, 8 vCPU, 15 GB RAM; nincs valódi egér, KDE-ülés, Wayland és HiDPI-kijelző. A release workspace-build itt memóriahiánnyal leáll, ezért minden futás debug profilban történt (a `dev` profil optimalizált + debuginfo). Az F4 előtti, 2026-12-06 20:25–20:34 (Europe/Budapest) közötti futás; a Rust kód az F2 óta, a Python kód az F3 óta nem változott.

| Ellenőrzés | Eredmény | Napló |
|---|---|---|
| `cargo test -p cfa4-engine --no-fail-fast` | 1218 zöld, 1 bukás, 3 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back`, nem gesztus-kód | `prepush/mg8-f4-engine-all.log` |
| `cargo test -p cfa4-engine gesture` (F2 futás) | 85 zöld | `prepush/mg8-f2-engine-focus.log` |
| `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 13 zöld | `prepush/mg8-f4-cli-serve.log` |
| `cargo test -p cfa4-surface` | 76 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, MG7 P12) | `prepush/mg8-f4-surface.log` |
| clippy (`-p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings`), `cargo xtask fmt-check`, `cargo xtask layers`, `cargo xtask parity --check-checklist` | zöld | `prepush/mg8-f4-clippy.log`, `-fmt.log`, `-layers.log`, `-parity.log` |
| Qt offscreen, fájlonként: `test_qt_gesture_mg8.py` 7, `_mg7` 9, `_mg6` 20, `_mg5` 11, `_ui` 7, `_ac17` 6, `_display_servers` 3 | mind zöld (63) | `prepush/mg8-f4-final-test_qt_gesture_*.log` |
| `test_qt_control_surfaces.py` 16; `test_qt_translations.py` 99 | zöld | `prepush/mg8-f4-final-test_qt_control_surfaces.log`, `-translations.log` |
| `test_qt_control_surface_gui.py` | 6 zöld, másolattal futtatva: az eredeti fájl `/opt/cursor/artifacts` mappába ment képernyőképet, ami ezen a gépen nem írható; a másolatban csak a mappa más | `prepush/mg8-f4-final-csgui.log` |
| `ruff check python/cfa4_qt` és az új teszt; `mypy` (strict, PySide6 típusokkal) a `gesture_hud.py` és `test_qt_gesture_mg8.py` fájlokon (F3) | zöld; nincs hiba | `prepush/mg8-f3-final-ruff.log`, `-mypy.log` |

**Amit a dobozon nem lehet lefuttatni:** a teljes `cargo xtask ci` (release build, memória); a teljes `python/tests/test_qt_gui.py` sorozat (memória, hosszú futás; csak a fenti fájlonkénti futások); a két ismert Qt-alapvonali bukás (`test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`) ebben a körben nem futott újra; a valódi egér, a KDE-ülés és a HiDPI.

A rakott PR-okon a `cargo-check` és a `branch-ownership` ellenőrzés csak akkor fut, amikor a gazda a PR alapját `main`-re állítja; addig a helyi ellenőrzés az egyetlen bizonyíték. A `main` az F0 óta 59 commitot haladt (2026-12-06, `cc0cf1b19`); a mostani F4 fejjel helyi próbaként (`git merge-tree`) ütközést nem találtam.

## 4. István gépén: eljárások és jegyzőkönyv (2026-12-24…27)

A fizikai teszteket István 2026-12-06-án (t152u) a 2026-12-24…27 közötti időszakra tette; a sorok a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md)-ben is megvannak, az MG7 P0–P16 mellett. A „Mért” oszlopot István tölti ki. Előfeltétel: demóprojekt egy animált effekttel (kulcsokkal), egy hangklip Volume-kulcsokkal és egy sávautomatizálási kulccsal; a gesztusgomb tanult, és a Timeline kontextusban a `playhead.set` időparaméter nélkül van hozzárendelve.

1. **P-MG8-1** – KDE Plasma Waylanden, valódi egérrel, oldalgombos vonás az Effect Controls kulcs-gyémántja fölött → a lejátszófej pontosan a kulcs képkockájára áll (Program monitor); sebességmódosított és fordított klipen is.
2. **P-MG8-2** – ugyanez az idővonal klip Volume-kulcsán és egy sávautomatizálási kulcson; a kulcs melletti klipterületen indított vonás továbbra is a klipet célozza.
3. **P-MG8-3** – HiDPI / tört skálázás (125%, 150%): a panelek saját tűrése (7 px, illetve 5,5 px) kézzel eltalálható-e. Ha nem, az eltérésből külön, jóváhagyandó javítás lesz.
4. **P-MG8-4** – a kulcsok bal gombos húzása, a jobb gombos helyi menü és a bal+extra gombos próba a kulcssáv fölött nem változik; a gesztus után a History panel üres marad.

| # | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|
| P-MG8-1 | | | |
| P-MG8-2 | | | |
| P-MG8-3 | | | |
| P-MG8-4 | | | |

Az MG8 kapuja (mint az MG6/MG7-é) addig **részben teljesül**.

## 5. Ismert határok (nem hiba, vállalt)

- Nincs kulcs-célpont a Properties panelen (ott nincs kulcs-gyémánt) és más felületen; a 12. fejezet másik hat objektuma (Effect, Transition, Title, Subtitle, Project Object, a Project panel Audio Asset eleme) külön, későbbi terv ([DÖNTÉS 1]).
- A VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva ([DÖNTÉS 2]); addig a VFX-effektek az „Effect” objektumhoz tartoznak.
- Kulcs törlése, hozzáadása, mozgatása, értékének vagy interpolációjának állítása gesztussal nem köthető ([DÖNTÉS 8]); „Details” művelet nincs ([DÖNTÉS 6]).
- A találati tűrés a paneleké; új küszöb nincs, HiDPI alatt mérésre vár (P-MG8-3).
- A használhatatlan hivatkozású kulcs (például hiányzó azonosító) nem nevezi meg a kulcs alatti klipet sem: ilyenkor nincs célpont, és a HUD hibát jelez.
- A nem angol katalógusok MG8-szövege a bot első fordítása; anyanyelvi átnézés kell.

## 6. Változási napló

- 2026-12-06 — F4: első változat (a dobozon futott ellenőrzések, a feltételek táblája, István gépének sorrendje és jegyzőkönyve).
