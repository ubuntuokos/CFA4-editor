# CFA4-CONTROL-SURFACE-GESTURE-001 MG11 – területkijelölés a Project panelen, a Text panel listái és az alkalmazott effekt, validáció (F5)

Állapot: **F0–F4 a mainen van, F5 ez a dokumentum.** „Kész” csak az, ami a mainen van; az F5 PR addig nincs kész, amíg a gazda be nem olvasztja. Ez a dokumentum különválasztja a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md), jóváhagyva 2026-12-10 20:46-kor (Europe/Budapest); a [DÖNTÉS 6] billentyűje (`Alt+Shift+B`) István 2026-12-11 04:37-es döntése. A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 12. és 13. fejezet.

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért szintetikus érték (így jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vagy valódi egérre vonatkozó számot nem írok be.

## 1. Lépések és PR-ok

| Lépés | PR (alap) | Commit | Tartalom | Állapot 2026-12-13 20:30 (Europe/Budapest) |
|---|---|---|---|---|
| F0 | #465 (`main`) | `4ecccf258` | a jóváhagyott terv a `docs/plans/` alatt; a szülőterv 12. és 13. fejezetének MG11-jelölései | a mainen (a #515 „Köteg 21” beolvasztásával, 2026-12-11 23:06 UTC = 2026-12-12 00:06 CET) |
| F1 | #468 (`cursor/gesture-mg11-f0`) | `3a653e7b2` | területkijelölés a Project List és Icon nézetén (`gesture_hud.py`), motorteszt, `test_qt_gesture_mg11.py` | a commit a mainen van (`Merge #468 into bundle 21`, #515); a PR GitHub-állapota nyitott (az alapja egy rakott ág) |
| F2 | #469 (f1) | `273660be8` | területkijelölés a Freeform nézeten (`FreeformCanvas.select_area`) | a commit a mainen van (#515); a PR nyitott |
| F3 | #470 (f2) | `a02803531` | Text panel: `caption` és `timelineClip` célpont, `Text` kontextus | a commit a mainen van (#515); a PR nyitott |
| F4 | #473 (f3) | `b4a9af04e`, `021466228` | alkalmazott effekt (`appliedEffect`), `effects.toggleEnabled` a V-19-ben, AC-17 (Clip ▸ Toggle Effect), HUD-szöveg 34 katalógusban; a billentyű `Alt+Shift+B` | mindkét commit a mainen van (#515); a PR nyitott |
| F5 | ez a PR (`main`) | – | ez a dokumentum; `deferred-physical-tests.md` P-MG11-1…9; `qt-parity.md` 6.22, 6.23 és új 6.34; `control-protocol.md`; `hardware-parity.md`; a terv repóbeli példányának szinkronja | a gazdánál |

Az F5 az `origin/main` 05dcbbbca fejére épül (a #839 „Köteg 28” beolvasztása után, 2026-12-13 17:43 CET), nem az F4 ágra, mert az F0–F4 tartalma már a mainen van. A #468–#470 és #473 PR-okhoz nem nyúltam (nem zártam le, nem frissítettem az águkat, nem pusholtam rájuk); a sorsuk a gazdáé.

## 2. Elfogadási feltételek (a terv 5–7. fejezete szerint)

| Feltétel | Állapot | Bizonyíték (dobozon futott teszt / kódhely) | Ami István gépén marad |
|---|---|---|---|
| [DÖNTÉS 7] A Project List és Icon nézetén (a panelen, a bin-fülön és a bin-ablakon) az area-kötés a téglalap alatti **tételeket** jelöli ki / adja hozzá / veszi ki; bin soha, a kibontott bin alatti tétel igen, a becsukott vagy rejtett bin alatti sor nem. A kijelölés a nézet saját modelljén megy, így a panel saját útja küld egy `project.select`-et. | ✅ offscreen | `test_project_list_area_selects_nested_items_and_no_bins`, `test_project_icon_area_selects_cells`, `test_project_bin_tab_views_are_area_views`, `test_area_add_and_deselect_use_the_selection_model`, `test_an_area_stroke_over_the_project_list_selects_through_the_panel` | P-MG11-1, P-MG11-2, P-MG11-9 |
| Új parancs nincs; a motor a Project kontextusban felvett area-kötést a panelnek adja, és a Media Browser area-kötése a Project nézeten nem fut. | ✅ szintetikus | `gesture_ui::mg11_tests::an_area_drag_over_the_project_list_is_handed_to_the_panel`, `a_media_browser_area_is_not_a_project_area` | – |
| A Media Browser area és a `_conflicts` védelem (keresőmező, görgetősáv) változatlan; a Media Browser Favorites nézete nem area-nézet. | ✅ offscreen | `test_media_browser_area_and_conflicts_are_unchanged` (`_conflicts` a keresőmezőre és a görgetősávra; `_area_view` a Favorites nézetre `None`); az MG5-ös teszt zöld | P-MG11-4 |
| [DÖNTÉS 8] Freeform nézet: a gumiszalag szabályával (a halom hátsó kártyája is, ha a téglalap eléri) jelöl ki; select / add / deselect; egyetlen `project.select`; a kártyák nem mozdulnak; a gumiszalag változatlan. | ✅ offscreen | `test_freeform_area_selects_cards_in_the_rectangle`, `test_freeform_area_takes_a_stack_by_the_marquee_rule`, `test_freeform_area_add_and_deselect`, `test_an_area_stroke_over_the_freeform_canvas_selects_once` | P-MG11-3 |
| [DÖNTÉS 9] Az Effects fán, a VFX-katalógusban, az Effect library-ben és az idővonalon nincs területkijelölés. | ✅ kódhely | `python/cfa4_qt/gesture_hud.py` `_area_view`: csak a Media Browser két nézete, a Project List / Icon és a Freeform vászon area-nézet | – |
| [DÖNTÉS 10, 11] A Text panel Captions listájának cellája `caption`, a Graphics lista sora a klipje (`timelineClip`, a réteg nem számít); a kötött `playhead.set` idő nélkül a felirat, illetve a klip kezdetére ugrik; hiányzó vagy törölt objektumnál nincs parancs (`NOTHING_TO_JUMP`). | ✅ szintetikus, offscreen | `caption_and_graphics_rows_in_the_text_context_jump_the_playhead`; `test_a_captions_row_is_a_caption_target`, `test_a_graphics_row_is_its_clip` | P-MG11-5, P-MG11-6 |
| A Transcript fül, a fejlécsor, az üres terület és a szerkesztett cella (`QLineEdit`, a `_conflicts` védi) nem célpont. | ✅ offscreen | `test_the_transcript_and_the_editor_are_no_target` | P-MG11-5, P-MG11-6 |
| [DÖNTÉS 12] A Text panel és fülei / listái a `Text` kontextusban vannak (a `panel.TextToSpeech` nem): a 7. beépített profilsor (`playhead.set`, `window.panel.Text`); a globális kötés a Text panel fölött nem fut. | ✅ szintetikus, offscreen | `the_text_panel_is_the_text_context`, `a_global_binding_does_not_run_over_the_text_panel`; `test_the_text_panel_is_the_text_context` | P-MG11-5 |
| [DÖNTÉS 4] Az Effect Controls fejlécsora (hangklipé is) `appliedEffect` célpont (`clip`, `index`, `effect`); elavult sorszám vagy eltérő effektazonosító, hiányzó mező, nem létező klip, rossz típus → nincs parancs, HUD-hiba „No applied effect under the pointer”. | ✅ szintetikus, offscreen | `hostile_applied_effect_targets_are_refused`, `a_stale_or_missing_applied_effect_dispatches_nothing`, `target_params_for_applied_effects`; `test_an_effect_header_is_an_applied_effect_target`, `test_a_linked_audio_header_and_bad_header_values` | P-MG11-7, P-MG11-8 |
| [DÖNTÉS 5] Egy `effects.toggleEnabled` gesztus egy undo-lépés; a beépített (intrinsic) effektet a motor ugyanúgy kapcsolja, mint az „fx” gomb; `effects.remove` nem kap indexet; a V-19 lista 10 + 5, a többi módosító parancs (`effects.reset`, `setParam`, `project.delete`) elutasítva. | ✅ szintetikus | `an_applied_effect_fills_toggle_enabled_and_is_one_undo_step`, `toggle_enabled_is_the_one_new_v19_command`; `control_surfaces::tests::v19_option_c_allows_the_exact_ids_and_refuses_the_rest` (a `cargo test -p cfa4-engine` teljes futásában zöld) | P-MG11-7 |
| [DÖNTÉS 6] AC-17: Clip ▸ Toggle Effect (`effects.toggleSelected`, Qt-futtatott), billentyű `Alt+Shift+B`, alkalmazásszintű; mind a 4 beépített presetben szabad. | ✅ szintetikus, offscreen | `shortcuts_tests::mg11_toggle_effect_key_is_free_in_every_preset`, `ac17_gesture_command_keys_are_free_and_scoped`; `test_qt_gesture_ac17.py` (9 zöld, köztük `test_the_toggle_effect_key_is_decided`) | P-MG11-7 (a billentyű élesben) |
| A panelek saját bal gombja, dupla kattintása, cellaszerkesztése, a jobb gombos menü és az „fx” gomb változatlan. | ✅ offscreen | `test_the_fx_switch_keeps_its_left_button`; az MG5–MG10 tesztek zöldek (3. fejezet) | P-MG11-4, P-MG11-5, P-MG11-7 |
| i18n: az új HUD-szöveg („No applied effect under the pointer”) és a „Toggle Effect” mind a 34 katalógusban; az en-gb és az en-au azonos írásmódú. | ✅ | `test_qt_translations.py` (99 zöld); `test_the_applied_effect_error_is_shown_in_the_users_language` | a nem angol szövegek anyanyelvi átnézése |
| GDR-24: a Qt csak azonosítót küld, a létezést a motor ellenőrzi. | ✅ kódhely | `crates/engine/src/gesture_ui.rs` `read_target`, `resolve_target`, `applied_effect_known` | – |
| Valódi egérrel, KDE alatt és HiDPI-n a találatok és a területkijelölés pontosak. | ⏸ fizikai tesztre vár | – | P-MG11-1…9 |

## 3. A dobozon futtatott ellenőrzések (debug)

A doboz felhős gép, 8 vCPU-val és 15 GB RAM-mal; nincs rajta valódi egér, KDE-ülés, Wayland, HiDPI-kijelző és `/dev/input`. A release workspace-build és a teljes `test_qt_gui.py` itt memóriahiány miatt nem fut, ezért minden futás debug profilban, a `cursor/gesture-mg11-f5` ágon történt, 2026-12-13-án 20:15–20:22 között (Europe/Budapest). Az ág az `origin/main` 05dcbbbca-ra épül, és csak dokumentumfájlokban tér el tőle (`git diff --stat origin/main..HEAD`: 7 fájl, mind `docs/` alatt), ezért a Rust- és a Python-kód azonos a main 05dcbbbca-val. A fordítási, teszt-, clippy- és Qt-futások a dokumentumok végleges szövege előtti, azonos kódú állapoton mentek; a dokumentumot érintő ellenőrzések (`xtask fmt-check`, `layers`, `parity --check-checklist` és a Python-sorozat, köztük a `test_plan_index.py`) a PR fején újra lefutottak, az eredményük a PR leírásában van.

**Környezeti megjegyzés.** A doboz cseréje óta nem volt rajta `pkg-config` és `libasound2-dev`, ezért az első futás `alsa-sys` hibával állt le (a `cargo check`, a clippy, a surface- és a CLI-teszt, a CLI-build). Én telepítettem őket (`sudo apt-get install pkg-config libasound2-dev`), és az egész futást újraindítottam; az első két próbálkozás naplói a `prepush/mg11-f5-first-attempt/` és `prepush/mg11-f5-second-attempt/` mappában maradtak, nem bizonyíték. A második próbálkozásban véletlenül két futás ment egyszerre ugyanabba a naplófájlba (a `smart_cut_mkv` teszt ott egyszer elbukott); azt leállítottam, és a lenti eredmények egyetlen, tiszta futásból valók.

| Ellenőrzés | Parancs | Eredmény | Napló |
|---|---|---|---|
| Fordítás | `cargo check --locked --workspace --lib --bins` | EXIT 0 | `prepush/mg11-f5-cargo-check.log` |
| Gesztus motorteszt | `cargo test -p cfa4-engine --lib gesture` | 112 zöld (ebből 10 `mg11_tests`) | `prepush/mg11-f5-engine-gesture.log` |
| A motor összes tesztje | `cargo test -p cfa4-engine --no-fail-fast` | 1468 zöld, 1 bukás, 6 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back` | `prepush/mg11-f5-engine-all.log` |
| Surface | `cargo test -p cfa4-surface` | 84 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, MG7 P12) | `prepush/mg11-f5-surface.log` |
| CLI `serve_surface` | `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 23 zöld | `prepush/mg11-f5-cli-serve.log` |
| clippy | `cargo clippy -p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings` | EXIT 0, nincs figyelmeztetés | `prepush/mg11-f5-clippy.log` |
| fmt, rétegezés, paritás | `cargo xtask fmt-check`, `cargo xtask layers`, `cargo xtask parity --check-checklist` | EXIT 0 mindhárom (`parity checklist: ok`) | `prepush/mg11-f5-fmt.log`, `-layers.log`, `-parity.log` |
| CLI-build a valódi motoros Qt-tesztekhez | `cargo build -p cfa4-cli` | EXIT 0 | `prepush/mg11-f5-cli-build.log` |
| Qt offscreen, fájlonként (`CFA4_ENGINE` a fenti binárisra): `test_qt_gesture_mg11.py` 18, `_mg10` 8, `_mg9` 9, `_mg8` 7, `_mg7` 9, `_mg6` 20, `_mg5` 11, `_ui` 7, `_ac17` 9, `_display_servers` 2 (+1 kihagyva) | mind zöld (100) | `prepush/mg11-f5-test_qt_gesture_*.log` |
| `test_qt_control_surfaces.py` 16; `test_qt_translations.py` 99 | zöld | `prepush/mg11-f5-test_qt_control_surfaces.log`, `-test_qt_translations.log` |
| `test_qt_gui.py -k project` 9; `-k "text or caption"` 20 | zöld | `prepush/mg11-f5-qtgui-k-project.log`, `-k-text.log` |
| `test_qt_gui.py -k "effect and (tree or panel)"` | 1 zöld, 1 bukás (`test_control_channel_names_effects_tree_rows_as_egui`, az alapon is bukik, 4. fejezet) | `prepush/mg11-f5-qtgui-k-effects.log` |
| `test_qt_gui.py -k gesture` | 0 teszt (EXIT 5: a fájlban nincs ilyen nevű teszt, az MG8–MG10-ben is így volt) | `prepush/mg11-f5-qtgui-k-gesture.log` |
| CI-egyenértékű Python-sorozat: minden `python/tests/test_*.py` fájlonként, a `test_qt_gui.py` nélkül | 111 fájl-eredménysor, 1093 zöld, 10 bukás; az összevetést a 4. fejezet adja | `prepush/mg11-f5-ci-pytest.log` |
| `ruff check python`; `mypy` (PySide6 típusokkal) a `gesture_hud.py`, `test_qt_gesture_mg11.py` és `test_qt_gesture_ac17.py` fájlon | zöld; nincs hiba | `prepush/mg11-f5-ruff.log`, `-mypy.log` |
| `ruff format --check` a `test_qt_gesture_mg11.py` és `test_qt_gesture_ac17.py` fájlon | a `test_qt_gesture_ac17.py` egy sort átformázna (282. sor, az `effects.toggleEnabled` bejegyzése); a `test_qt_gesture_mg11.py` tiszta. A sor a 021466228 commitból (Alt+Shift+B) van a mainen; a CI-ben a `ruff format --check` csak jelentő (`cfa4-gate.yml`), nem blokkol. Nem javítottam: az F5 csak dokumentum. | `prepush/mg11-f5-ruff-format.log` |

**Amit a dobozon nem lehet lefuttatni:**
- a teljes `cargo xtask ci` (release build, memória);
- a teljes `python/tests/test_qt_gui.py` sorozat (memória, hosszú futás); csak a fenti szűrt futások mentek le;
- a valódi egér, a KDE-ülés és a HiDPI.

A GitHub CI-ellenőrzések (`cargo-check`, `branch-ownership`, `full-validation-gate`) állapotát a PR leírása és a Gazda-issue a PR megnyitása utáni olvasás szerint adja meg; a `full-validation-gate` címke nélkül piros (coordination §3b.1), a címkét csak a gazda teszi fel.

## 4. Az alapon is meglévő hibák

Az alap a tiszta `origin/main` 05dcbbbca (külön, nem módosított munkafán), ugyanazzal a `CFA4_ENGINE` binárissal és ugyanazzal a fájlonkénti futtatással (`prepush/mg11-f5-base-main-ci-pytest.log`). A két futás eredménye egyetlen sorban tér el: a `test_plan_index.py::test_the_repository_register_is_valid` az F5 első, ennek a dokumentumnak a nélkül készült állapotában bukott (a `docs/plans/README.md` az új fájlt már felvette, a fájl még nem létezett); ezt az F5 ezen dokumentummal oldja meg, és a végső fejen újra lefutott (a PR leírása adja az eredményt).

| Hiba | Alap (main) | F5 | Megjegyzés |
|---|---|---|---|
| `export_tests::cineform_presets_export_and_read_back` (Rust) | bukik (a korábbi MG10 és MG11 F4 futásokban is) | bukik | nem gesztuskód |
| `test_qt_control_surface_gui.py`: `test_devices_show_state_enable_and_counters`, `test_learn_panel_shows_state_hint_and_timers`, `test_profile_editor_pickup_mute_load_and_warnings`, `test_midi_monitor_filters`, `test_menus_open_the_control_surface_page`, `test_built_engine_serves_the_panels` | 6 bukik | ugyanaz a 6 | a kérésben 5 szerepelt; a 6. (`test_built_engine_serves_the_panels`) csak akkor fut, ha a `CFA4_ENGINE` be van állítva, ezért a motor nélküli futásokban nem látszott |
| `test_qt_live_studio.py::test_the_window_shows_the_empty_scene_and_survives_a_host_crash` | bukik | bukik | a témától független (Live Studio); a kérésben nem szerepelt |
| `test_qt_playback.py::test_real_engine_draft_decoding_while_playing_at_reduced_resolution`, `::test_real_engine_perf_stats_counts_shown_and_dropped_frames` | 2 bukik | ugyanaz a 2 | a témától független (lejátszás, valódi motor); a kérésben nem szerepelt |
| `test_qt_gui.py::test_control_channel_names_effects_tree_rows_as_egui` | bukik | bukik | a kérésben nem szerepelt; az MG11 alapnaplóban (`mg11-base-qtgui-real-fails.log`) is hibás volt |
| `test_qt_gui.py` `test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`, `test_tools_menu_groups_video_audio_and_publication_tools` | nem bukik (átmegy) | nem bukik (átmegy) | a kérésben alapvonali hibaként szerepeltek; ezen a mainen és ebben a gépen mindhárom zöld (`prepush/mg11-f5-qtgui-known-compare.log`) |

Az F5 új hibát nem okozott: a Rust-oldali és a Python-oldali eredmény a tiszta mainnel azonos (a kód nem változott).

## 5. István gépén: eljárások és jegyzőkönyv (P-MG11-1…9)

Időzítés ([DÖNTÉS 17]): a sorok akkor kerülnek a 2026-12-24…27-i ablakba, ha az MG11 2026-12-23-ig a mainen van (az F0–F4 igen, az F5 a gazdától függ); különben külön körben, az ablak után. A sorok a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md)-ben is szerepelnek, az MG7 P0–P16, az MG8 P-MG8-1…4, az MG9 P-MG9-1…6 és az MG10 P-MG10-1…6 mellett. A „Mért” oszlopot István tölti ki.

Előfeltételek:
- a demóprojekt: média-, szekvencia- és Color Matte-tétel, két bin (az egyik beágyazott, kibontva és összecsukva is kipróbálható), Freeform nézethez halom; felirat a Text panel Captions listájában és egy grafikus klip a Graphics listában; egy videó- és egy kapcsolt hangklip két-három effekttel (köztük egy beépített);
- a tanult oldalgomb;
- kötések: a Project kontextusban az area-kötés (select, add, deselect); a Text kontextusban a `playhead.set` időparaméter nélkül; az Effects kontextusban az `effects.toggleEnabled` paraméter nélkül.

| # | Eljárás | Elvárt | Állapot | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|---|---|---|
| P-MG11-1 | Project **List** nézet: az area-kötés (select, add, deselect), bin-ek kibontva és összecsukva; a keresőmező és a görgetősáv fölött is | a téglalap alatti tételek kijelölődnek / kikerülnek, bin nem; a számláló („N of M items selected”) egyezik; a keresőmező és a görgetősáv fölött nincs area | fizikai tesztre vár | | | |
| P-MG11-2 | **Icon** nézet, bin-ablak és bin-fül (`projectBin.N`) | ugyanaz; a kijelölt tételek a Source Monitor / `project.select` szerint egyeznek | fizikai tesztre vár | | | |
| P-MG11-3 | **Freeform** nézet, halmokkal | a téglalapot metsző kártyák kijelölődnek (a halom a panel szabálya szerint); a kártya mozgatása és a gumiszalag változatlan | fizikai tesztre vár | | | |
| P-MG11-4 | Rövid kattintás (utazás nélkül), és az area-kötéssel azonos gombbal húzás a **Media Browseren** | a kattintás nem area; a Media Browser area az MG5 szerint működik | fizikai tesztre vár | | | |
| P-MG11-5 | Text panel **Captions** lista: `playhead.set` kötés a sor fölött; szerkesztés alatt, fejlécen, üres területen | a lejátszófej a felirat kezdetére áll; szerkesztés alatt, fejlécen, üres területen nincs parancs; a dupla kattintás és a cellaszerkesztés a panelé | fizikai tesztre vár | | | |
| P-MG11-6 | Text panel **Graphics** lista, és a **Transcript** fül | a lejátszófej a klip elejére áll; a Transcript fölött HUD-hiba / nincs parancs | fizikai tesztre vár | | | |
| P-MG11-7 | **Alkalmazott effekt**: `effects.toggleEnabled` kötés az Effect Controls fejléc fölött (videó- és hangklipen), az „fx” gomb bal kattintása, a Clip ▸ Toggle Effect menü és az `Alt+Shift+B` | az effekt ki-/bekapcsol, egy undo-lépés a History panelen; a bal kattintás az „fx” gombon továbbra is a panel viselkedése; a menü és a billentyű a kijelölt effektet kapcsolja | fizikai tesztre vár | | | |
| P-MG11-8 | Elavult cél: az effekt törlése / áthelyezése a vonás közben (ha kivitelezhető) | nincs parancs a rossz effektre; HUD-hiba | fizikai tesztre vár (kivitelezhetősége is ott dől el) | | | |
| P-MG11-9 | HiDPI (125%, 150%): a területkijelölés téglalapja és a fejléc / cella találata | a kijelölés a rajzzal egyezik; nincs elcsúszás | fizikai tesztre vár | | | |

Ha valami nem így van, az eltérésből külön, jóváhagyandó javítás lesz. Az MG11 kapuja (mint az MG6–MG10-é) addig **részben teljesül**: a dobozon mérhető rész teljesült, a fizikai rész nyitott.

## 6. Ismert határok (nem hiba, vállalt)

- Területkijelölés csak a Project panelen (List, Icon, Freeform) és a Media Browseren van; az Effects fán, a VFX-katalógusban, az Effect library-ben és az idővonalon nincs ([DÖNTÉS 9]). Az idővonali területkijelölés külön konfliktusvizsgálathoz kötött (szülőterv 13. fejezet).
- A területkijelölés a kijelölést a panel saját útján végzi: új parancs nincs. A „Preview, Import, Bulk action, Context action” lépésekhez az MG11 nem készít parancsot; a meglévő kötések a kijelölésen futnak.
- A Text panel gesztus-célpontja csak a Captions és a Graphics lista; a Transcript nem ([DÖNTÉS 11]).
- A köthető új parancs egyedül az `effects.toggleEnabled`. A többi effektmódosító parancs gesztussal nem köthető ([DÖNTÉS 5]); az `effects.remove` nem kap indexet az alkalmazott effektből.
- A VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva ([DÖNTÉS 3]); a Details műveletek külön, kis olvasó audit után ([DÖNTÉS 13]); a HID++ / libratbag, a GDR-06 és a GDR-08 nem része az MG11-nek ([DÖNTÉS 14–16]).
- A nem angol katalógusok MG11-szövege („No applied effect under the pointer”, „Toggle Effect”) a bot első fordítása; anyanyelvi átnézés kell.
- A P-MG11-4 rövid kattintás esetére nincs MG11-specifikus szintetikus teszt; az MG5–MG6 tesztjei változatlanul zöldek.
- A dobozon a valódi egér, a KDE-ülés és a HiDPI nem érhető el; semmilyen mérési szám nem szerepel ebben a dokumentumban.

## 7. Változási napló

- 2026-12-13 — F5: első változat. Tartalma: a lépések és PR-ok, az elfogadási feltételek táblája, a dobozon futott ellenőrzések, az alapon is meglévő hibák összevetése, István gépének sorrendje és jegyzőkönyve.
