# CFA4-CONTROL-SURFACE-GESTURE-001 MG10 – kontextusfüggő húzás a Project panel elemére (Project Object), validáció (F3)

Állapot: **F0–F2 rakott PR-okban a gazdánál, F3 ez a dokumentum.** „Kész” csak az, ami a mainen van. Ez a dokumentum különválasztja a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md), jóváhagyva t163u-ban, 2026-12-07 06:42-kor (Europe/Budapest); ugyanez a jóváhagyás a 14 döntésé is. A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 12. fejezet.

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért szintetikus érték (így jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vagy valódi egérre vonatkozó számot nem írok be.

## 1. Lépések és PR-ok

| Lépés | PR (alap) | Tartalom |
|---|---|---|
| F0 | #273 (`cursor/gesture-mg9-f4`, #238) | a jóváhagyott terv a `docs/plans/` alatt; a szülőterv 12. fejezetének MG10-jelölései; `qt-parity.md` 6.23 |
| F1 | #278 (f0) | motor: `projectItem` célpont (`read_target`, `resolve_target` `known`, `target_params`); a paraméter nélküli `source.open` a mutató alatti elemet kapja; a `playhead.set` fölötte `NOTHING_TO_JUMP`; a `source.open` V-19 parancs lett (8 → 9); egy új HUD-hiba 34 katalógusban; AC-17: a Project ≡ menü „Open in Source Monitor” pontja; `control-protocol.md` |
| F2 | #280 (f1) | Qt: `target_at` a Project panel List, Icon és Freeform nézetén és a `projectBin.<k>` füleken/ablakokon; motor: Project kontextus (`module_of`, `"project"` alias, 6. beépített profilsor, `PROJECT_COMMANDS`); új `test_qt_gesture_mg10.py` |
| F3 | ez a PR (f2) | ez a dokumentum; `deferred-physical-tests.md` P-MG10-1…6; `qt-parity.md` 6.23 és új 6.33, `hardware-parity.md`; a terv naplósora |

## 2. Elfogadási feltételek (a terv 5–7. fejezete szerint)

| Feltétel | Állapot | Bizonyíték (dobozon futott teszt / kódhely) | Ami István gépén marad |
|---|---|---|---|
| `projectItem` célpont: a kötött, paraméter nélküli `source.open` a mutató alatti elemet kapja (média és szekvencia). Ha a kötésnek saját `item`/`clip` paramétere van, az nyer. | ✅ szintetikus | `gesture_ui::mg10_tests::project_item_target_fills_source_open_and_the_binding_wins` | P-MG10-1, P-MG10-3 |
| [DÖNTÉS 2]: a `playhead.set` projektelem fölött nem kap időt, eredménye `NOTHING_TO_JUMP`. | ✅ szintetikus | `playhead_set_over_a_project_item_has_nothing_to_jump_to` | – |
| [DÖNTÉS 8]: hiányzó, törölt, bin- vagy ismeretlen azonosítónál nincs parancs; HUD: „No project item under the pointer”. Kombinációval is így van. | ✅ szintetikus | `a_missing_project_item_dispatches_nothing`; Qt: `test_the_new_hud_error_is_shown_in_the_users_language` | P-MG10-4 |
| Ellenséges `target` (R2.4): hiányzó vagy rossz típusú `item`, ismeretlen mező, a Qt által küldött `known` → hiba | ✅ szintetikus | `hostile_project_item_targets_are_refused`; Qt: a használhatatlan azonosító semmit nem nevez meg (a három nézet tesztje) | – |
| [DÖNTÉS 3, 6]: a V-19-ben egyedül a `source.open` új. A projektet módosító parancsok (`project.delete`, `project.moveToBin`, `file.newSequence`, `clip.rename`, `project.renameBin`, `project.matteColor`, `project.setMarks`, `sequence.open`, `file.reveal`, `project.select`, `source.close`) továbbra is elutasítva. | ✅ szintetikus | `source_open_is_the_one_new_v19_command`, `control_surfaces::v19_option_c_allows_the_exact_ids_and_refuses_the_rest` | – |
| A gesztus nem módosítja a projektet, és a `source.open` nem undo-lépés | ✅ szintetikus | `project_item_targets_do_not_change_the_project` | P-MG10-1 (History panel) |
| A `target_params` táblája az új fajtára | ✅ szintetikus | `target_params_for_project_items` | – |
| Az evdev-út átveszi a Qt-másolat `projectItem` célpontját | ✅ szintetikus | `an_evdev_press_takes_the_project_item_of_its_qt_copy` | P-MG10-1 evdev-en is, ha van engedély |
| Qt: a List sor (bármely oszlop), az Icon cella és a Freeform kártya (halomban a felső) → `projectItem`. Nem célpont: bin-sor, üres terület, kártya nélküli hely, Preview Area, morzsa, keresőmező ([DÖNTÉS 1, 9]). | ✅ offscreen, valódi motorral is | `test_a_list_row_is_a_project_item_target`, `test_an_icon_cell_is_a_project_item_target`, `test_a_freeform_card_is_a_project_item_target`, `test_real_engine_project_item_opens_in_the_source_monitor` (a demó Footage binjének Icon cellája) | P-MG10-1, P-MG10-2, P-MG10-4 |
| A bin-fül és a lebegő bin-ablak (`projectBin.<k>`) nézetei ugyanúgy célpontok | ✅ offscreen | `test_a_bin_tab_and_a_bin_window_are_project_views` | P-MG10-5 |
| [DÖNTÉS 7]: a Project panel, a nézetei és a bin-fülek a Project kontextusban vannak. Ez a 6. beépített profilsor (`source.open`, `window.panel.Project`). A `panel.ProjectNotes` nem tartozik ide, az Effects fa Effects marad. | ✅ offscreen, valódi motorral is | `the_project_panel_is_the_project_context`, `test_the_project_views_are_the_project_context`, `test_real_engine_project_item_opens_in_the_source_monitor` (`activeContext` = `Project`, a kötött `source.open` `dispatched`) | P-MG10-5 |
| A panel bal gombja, dupla kattintása (`source.open` / `sequence.open`) és helyi menüi változatlanok (V-12, MG0 12.3) | ✅ offscreen | `test_the_project_panel_keeps_its_left_button`; az MG5–MG9 tesztek zöldek | P-MG10-3, P-MG10-6 |
| [DÖNTÉS 5], AC-17: a Project ≡ menüben „Open in Source Monitor” (`project.menu.openInSource`) a Project hatókörű `Shift+O` jelzéssel; kijelölés nélkül szürke | ✅ offscreen | `test_qt_gesture_ac17.py` (`test_the_project_panel_menu_opens_the_selected_item_in_the_source_monitor`; a `source.open` a V19 listában, a `Shift+O` a PREMIERE táblában) | P-MG10-1 (`Shift+O`) |
| GDR-24: a Qt csak azonosítót küld, a létezést a motor ellenőrzi | ✅ kódhely | `python/cfa4_qt/gesture_hud.py` `_project_item`, `target_at`; `crates/engine/src/gesture_ui.rs` `read_target`, `resolve_target` | – |
| A találati tűrés a paneleké: `QTreeWidget.itemAt`, `QListWidget.itemAt`, `FreeformCanvas.card_at`; új küszöb nincs | ✅ kódhely | `_project_item` | P-MG10-6 |
| i18n: a HUD-szöveg mind a 34 katalógusban; az en-gb és az en-au azonos írásmódú, ott megjegyzés jelzi | ✅ | `test_qt_translations.py`; `test_the_new_hud_error_is_shown_in_the_users_language` | a nem angol szövegek anyanyelvi átnézése |
| Valódi egérrel, KDE alatt és HiDPI-n a célpontok eltalálhatók | ⏸ | – | P-MG10-1…6 |

## 3. A dobozon futtatott ellenőrzések (debug)

A doboz felhős gép, 8 vCPU-val és 15 GB RAM-mal; nincs rajta valódi egér, KDE-ülés, Wayland és HiDPI-kijelző. A release workspace-build itt memóriahiánnyal leáll, ezért minden futás debug profilban történt. Az F3 futás 2026-12-07-én (Europe/Budapest) történt, a `cursor/gesture-mg10-f3` fején. A Rust- és a Python-kód az F2 óta nem változott.

| Ellenőrzés | Eredmény | Napló |
|---|---|---|
| `cargo test -p cfa4-engine --lib gesture` | 102 zöld (ebből 9 új `mg10_tests`: 8 az F1-ből, 1 az F2-ből) | `prepush/mg10-f3-final-engine-gesture.log` |
| `cargo test -p cfa4-engine --no-fail-fast` | 1238 zöld, 1 bukás, 3 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back`, nem gesztuskód | `prepush/mg10-f3-final-engine-all.log` |
| `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 13 zöld | `prepush/mg10-f3-final-cli-serve.log` |
| `cargo test -p cfa4-surface` | 76 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, MG7 P12) | `prepush/mg10-f3-final-surface.log` |
| clippy (`-p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings`), `cargo xtask fmt-check`, `cargo xtask layers`, `cargo xtask parity --check-checklist` (a dokumentumokkal együtt) | zöld | `prepush/mg10-f3-final-clippy.log`, `-fmt.log`, `-layers.log`, `-parity.log` |
| Qt offscreen, fájlonként: `test_qt_gesture_mg10.py` 8 (ebből 1 valódi motorral), `_mg9` 9, `_mg8` 7, `_mg7` 9, `_mg6` 20, `_mg5` 11, `_ui` 7, `_ac17` 7, `_display_servers` 3 | mind zöld (81) | `prepush/mg10-f3-final-test_qt_gesture_*.log` |
| `test_qt_control_surfaces.py` 16; `test_qt_translations.py` 99 | zöld | `prepush/mg10-f3-final-test_qt_control_surfaces.log`, `-test_qt_translations.log` |
| `test_qt_control_surface_gui.py` | 6 zöld. Másolattal futott, mert az eredeti fájl a `/opt/cursor/artifacts` mappába ment képernyőképet, ez a mappa ezen a gépen nincs. A másolatban csak a mappa más. | `prepush/mg10-f3-final-csgui.log` |
| `test_qt_gui.py -k project` 9; `-k "effect and (tree or panel)"` 2 | zöld | `prepush/mg10-f3-final-qtgui-k-project.log`, `-k-effects.log` |
| `test_qt_gui.py -k gesture` | 0 teszt (EXIT 5: a fájlban nincs ilyen nevű teszt, az MG8–MG9-ben is így volt) | `prepush/mg10-f3-final-qtgui-k-gesture.log` |
| `ruff check python/cfa4_qt` és a két teszt; `ruff format --check` a `test_qt_gesture_mg10.py` és `test_qt_gesture_ac17.py` fájlon; `mypy` (PySide6 típusokkal) a `gesture_hud.py`, `test_qt_gesture_mg10.py` és `test_qt_gesture_ac17.py` fájlon; az F1-ben `mypy` a `panels/project.py` fájlon is | zöld; nincs hiba | `prepush/mg10-f3-final-ruff.log`, `-ruff-format.log`, `-mypy.log` |

**Amit a dobozon nem lehet lefuttatni:**
- a teljes `cargo xtask ci` (release build, memória);
- a teljes `python/tests/test_qt_gui.py` sorozat (memória, hosszú futás); csak a fenti szűrt és fájlonkénti futások mentek le;
- a két ismert Qt-alapvonali bukás (`test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`); ezek ebben a körben nem futottak újra;
- a valódi egér, a KDE-ülés és a HiDPI.

A `ruff format --check python/cfa4_qt/gesture_hud.py` két sort jelez (a `_panel_widget` visszatérési sora és a `_wheel` modális-ablak feltétele). Mindkettő már az MG10 előtti alapban is így állt. Az MG10 nem növelte a számukat: a `_project_widget` előzetes `if`-ként került be. A `python/cfa4_qt/panels/project.py` fájl az alapban sem `ruff format`-tiszta; az MG10 csak a menüpontot tette hozzá.

A rakott PR-okon a `cargo-check` és a `branch-ownership` ellenőrzés csak akkor fut, amikor a gazda a PR alapját `main`-re állítja; addig a helyi ellenőrzés az egyetlen bizonyíték. A `main` (`7a8eb1e13`, 2026-12-07 06:33 Europe/Budapest) és az F3 fej helyi `git merge-tree` próbája csak a 32 teljes i18n-katalógusban jelez ütközést. Ez az MG7–MG9 lánc már meglévő ütközése a mainnel; kód- és dokumentumütközés nincs. Ezt a gazda oldja fel; a kitolt ágakat nem frissítem.

## 4. István gépén: eljárások és jegyzőkönyv (2026-12-24…27)

A fizikai teszteket István 2026-12-06-án (t152u) a 2026-12-24…27 közötti időszakra tette. A sorok a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md)-ben is szerepelnek, az MG7 P0–P16, az MG8 P-MG8-1…4 és az MG9 P-MG9-1…6 mellett. A „Mért” oszlopot István tölti ki.

Előfeltételek:
- a demóprojekt: média-, szekvencia- és Color Matte-tétel, egy bin;
- a tanult oldalgomb;
- a Project kontextusban paraméter nélküli `source.open` kötés egy vonásra ([DÖNTÉS 14]).

1. **P-MG10-1 (List nézet):** a média-tétel fölötti vonás után a Source Monitor a tételt nyitja, a History üres marad. A panel `Shift+O`-ja és a ≡ menü „Open in Source Monitor” pontja ugyanezt teszi a kijelölt tétellel.
2. **P-MG10-2 (Icon és Freeform nézet):** ugyanaz; az ikon és a kártya találata egyezik a rajzzal (halomban a felső kártya).
3. **P-MG10-3 (szekvencia-tétel):** a `source.open` a szekvenciát a Source Monitorban nyitja (nem a Timeline-on); a dupla kattintás továbbra is a Timeline-t nyitja.
4. **P-MG10-4 (nem célpont):** bin-sor, üres terület, Preview Area és keresőmező fölött a HUD „No project item under the pointer” hibát mutat, parancs nem fut; a keresőmező a sajátja marad.
5. **P-MG10-5 (bin-fül és bin-ablak):** a tétel ott is célpont, a kontextus Project; egy globális kötés itt nem fut.
6. **P-MG10-6 (HiDPI és a panel saját viselkedése):**
   - 125% és 150% skálázáson a sorok, cellák és kártyák kézzel eltalálhatók;
   - a helyi menü, a húzás az idővonalra és a Color Matte dupla kattintása (színválasztó) változatlan;
   - a matte gesztusa a Source Monitort nyitja.

   Ha valami nem így van, az eltérésből külön, jóváhagyandó javítás lesz.

| # | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|
| P-MG10-1 | | | |
| P-MG10-2 | | | |
| P-MG10-3 | | | |
| P-MG10-4 | | | |
| P-MG10-5 | | | |
| P-MG10-6 | | | |

Az MG10 kapuja (mint az MG6–MG9-é) addig **részben teljesül**.

## 5. Ismert határok (nem hiba, vállalt)

- A bin, az üres terület, a Preview Area, a morzsa és a fejlécek nem célpontok ([DÖNTÉS 1, 9]). Területkijelölés nincs a Project panelen. A VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva.
- A köthető parancs egyedül a `source.open`. A `sequence.open` nem V-19 ([DÖNTÉS 4]). A projektet módosító parancsok gesztussal nem köthetők ([DÖNTÉS 6]).
- A gesztus a szekvenciát is a Source Monitorban nyitja, a dupla kattintással ellentétben (az a Timeline-t nyitja). A Color Matte gesztusa szintén Source-t nyit, a dupla kattintása pedig a színválasztót.
- A [DÖNTÉS 7] következménye: egy `global` kontextusba kötött gesztus eddig a Project panel fölött is futott, mostantól ott a Project kontextus kötései futnak. A motor kontextusszabálya szerint nincs visszaesés a globálisra; ugyanez történt az MG9 F3 óta az Effects fán. Ezt a `the_project_panel_is_the_project_context` teszt rögzíti.
- A „Open in Source Monitor” melletti `Shift+O` csak jelzés, ahogy a Media Browser menüjében. A Project hatókörű `Shift+O → source.open` a meglévő alapértelmezés a `shortcut_presets.rs` PREMIERE táblájában, és a CFA4 Default ezt veszi át. A terv `CFA4_PANEL` hivatkozása pontatlan volt; új billentyű nem került be.
- A Volume, az AdjustmentLayer és a Color Matte Source Monitor-képét a dobozon vizuálisan nem ellenőriztem.
- A nem angol katalógusok MG10-szövege a bot első fordítása; anyanyelvi átnézés kell.

## 6. Változási napló

- 2026-12-07 — F3: első változat. Tartalma: a dobozon futott ellenőrzések, a feltételek táblája, István gépének sorrendje és jegyzőkönyve.
