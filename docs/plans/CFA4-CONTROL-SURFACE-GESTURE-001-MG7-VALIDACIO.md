# CFA4-CONTROL-SURFACE-GESTURE-001 MG7 – evdev-út, validáció (E8)

Állapot: **E0–E7 rakott PR-okban a gazdánál (D17), E8 ez a dokumentum.** „Kész” csak az, ami a mainen van; ez a dokumentum a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket választja szét. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md) (jóváhagyva: t144u; döntések: t136u, t137u, t146u, t149u). A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 22. fejezet (AC-01…AC-18).

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért, szintetikus érték (és így van jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vonatkozó számot nem írok be.

## 1. Lépések és PR-ok

| Lépés | PR (alap) | Tartalom |
|---|---|---|
| E0 | #27 (`main`) | ADR 0012 kiegészítés, `reference-machine.md` 6.6.7, a terv a `docs/plans/` alatt |
| E1 | #28 (e0) | `xtask layers` L5-only lista; evdev-egér dekóder (`pointer_in.rs`); `uinput`-őr |
| E2 | #30 (e1) | felderítés a sysfs-ből (`pointer_scan.rs`), `DeviceId::evdev` |
| E3 | #31 (e2) | olvasó szál, kódkapu, `PermissionDenied`-ág; udev-szabály, két Flatpak-jegyzék |
| E4 | #32 (e3) | motorbekötés külön úton, ablak-aktív kapu, kettőzés-szabály, Button Test evdev-mezők |
| E5 | #33 (e4) | kezesség evdev-en, asztali értékek (`pointer_desktop.rs`), V-14 próba és konkrét figyelmeztetés |
| E6 | #57 (e5) | eszközönkénti profil, `evdevDevices` oldalfájl-mező, `surface.gesture.evdevDevice`; a régi mezők csak olvashatók (t149u) |
| E7 | #86 (e6) | Qt GUI: eszközlista, kapcsoló, útmutatás, R3-átvétel, csere, kalibráció, Button Test, ablakjel, eszközönkénti hozzárendelés, i18n, `qt-parity.md` 6.13/6.30 |
| E8 | ez a PR (e7) | ez a dokumentum; `deferred-physical-tests.md`, `hardware-parity.md`; a P12 `uinput`-segéd és tesztjei |

## 2. Elfogadási kritériumok az evdev-úton

| AC | Állapot | Bizonyíték (dobozon futott teszt) | Ami István gépén marad |
|---|---|---|---|
| AC-04 / V-10 bemeneti ütközés, ablak-aktív kapu | ✅ szintetikus / ⏸ | `ac04_v10_evdev_counts_only_while_the_window_is_active`; Qt: `activate`/`focus` a főablakból és a Beállításokból (`test_qt_gesture_mg7.py`) | P14 |
| AC-05 teljesítmény (S1 kapu, 9.5) | 🟡 szintetikus / ⏸ | `mg7_evdev_release_to_surface_action_p95_stays_within_the_bound`; a dobozon, debug profilban, 2026-12-06: medián 74 µs, p95 94 µs, max 285 µs (n = 400) – **szintetikus, a dobozé** | P11 (release, a gép száma); S2 `readLagMs`: P16; S3-at nem állítjuk (9.5) |
| AC-08 kiterjesztett gombok | ✅ | `ac08_every_key_code_up_to_key_max_is_a_button` (mind a 768 kód), `ac08_button_count_is_not_fixed` | P13 (8+ gombos egér) |
| AC-09 Learn parancs nélkül | ✅ | `ac09_an_unpaired_evdev_button_is_learned_and_nothing_runs`, `ac09_learn_dispatches_nothing` | – |
| AC-11 eszközönkénti profil | ✅ szintetikus / ⏸ | `ac11_two_mice_are_two_devices` (sysfs), `ac11_two_synthetic_devices_use_their_own_profiles` (motor), Qt: eszközönkénti hozzárendelés (`test_qt_gesture_mg7.py`) | két valódi egér (P1, P7) |
| AC-12 ismeretlen gomb | ✅ | `ac12_an_unknown_code_is_a_plain_button_and_not_an_error`, `ac12_unknown_button_is_stored_and_does_not_dispatch` | – |
| AC-13 képesség-felderítés | ✅ hamis sysfs-fán / ⏸ | `a_gamer_mouse_gives_three_ids_and_its_buttons`; a GUI-sor gombszáma (`mg7_pointer_rows_list_access_switch_and_the_r3_offer`) | P1, P2 |
| AC-14 nincs beragadt gomb | ✅ szintetikus / ⏸ | `ac14_unplug_releases_held_buttons_and_raw_stays_empty`, `ac14_stuck_buttons_are_released_without_a_command` | P10 |
| AC-15 nincs regresszió | ✅ a dobozon | `cfa4-engine --lib` (az ismert cineform-bukáson kívül zöld), `cfa4-surface`, `cfa4-cli`, `test_qt_control_surfaces.py`; a MIDI/HID kód nem változott (D13, csak additív) | a teljes `cargo xtask ci` a CI-n / István gépén |
| AC-16 / V-10 adatvédelem | ✅ | `ac16_only_pointer_nodes_are_listed_and_nothing_is_opened`, `a_keyboard_like_node_passes_only_learned_codes`, `mg7_pointer_buttons_take_their_own_path` (üres `raw`, nincs nyers napló); a GUI-lista csak sysfs-ből jön, csomópontot nem nyit | P4–P6 (a szabály hatása, billentyű-interfész) |
| AC-18 (1) kezesség, V-30/V-33/V-34/V-36 | ✅ szintetikus / ⏸ | `ac18_1_both_paths_give_the_same_role_in_all_four_cases`, `side_buttons_and_middle_are_never_swapped`, `v34_a_swap_change_waits_for_all_buttons_released`, `ac18_logical_roles_and_mirrored_ids_match` | P8, P15 |
| V-11 kettőzés | ✅ szintetikus / ⏸ | `v11_the_qt_copy_of_an_evdev_press_is_absorbed` | P7 (`deltaMs`, második egér) |
| V-14 középsőgomb-emuláció (a t149u szerint az akkordra is) | ✅ szintetikus / ⏸ | `middle_emulation_levels`, `middle_is_forced_only_without_btn_middle`, `e5_v14_probe_and_the_concrete_warning` | P8 |
| GDR-18 Qt-út a seat-profillal | ✅ | `gdr18_the_qt_path_keeps_the_seat_profile` | – |
| GDR-23 a termék nem használ `uinput`-ot | ✅ | `crates/surface/tests/product_source_has_no_uinput.rs` (az E8 tesztsegédje `python/tests/` és `crates/surface/tests/` alatt van, a termékforrásban nem) | – |
| 9.2 R3 port-átvétel, R6 lecsatlakozott eszköz | ✅ szintetikus | `r3_take_over_moves_the_settings_to_the_new_port`, Qt: átvétel gomb és a kihúzott, tárolt eszköz sora (`test_qt_gesture_mg7.py`) | P1 (a)–(c) |
| AC-03 Qt6 felület | ✅ offscreen | `qt-parity.md` 6.13 és 6.30; a magyar katalógus az új szövegeket tartalmazza | a GUI valódi KDE-ülésen (P6, P7) |

## 3. A dobozon futtatott ellenőrzések (debug)

A doboz: felhős gép, 8 vCPU, 15 GB RAM; nincs `/dev/input`, `/dev/uinput`, udev, asztal és egér. A release workspace-build itt memóriahiánnyal leáll, ezért minden futás debug profilban történt (a `dev` profil optimalizált + debuginfo). Az E8 dokumentum-commit előtti, 2026-12-06 18:06–18:09 (Europe/Budapest) futás; a kód az E8 `uinput`-commit (`4711d2341`) óta csak dokumentumot változott.

| Ellenőrzés | Eredmény | Napló |
|---|---|---|
| `cargo test -p cfa4-engine --lib` | 1206 zöld, 1 bukás, 3 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back` (GoPro CineForm RGB 12-bit, az e3 óta minden fejen, nem gesztus-kód). Az AC-05 S1 őr zöld; a szintetikus eloszlás a `--nocapture` futásból (2026-12-06 02:45): medián 74 µs, p95 94 µs, max 285 µs (n = 400) – **a dobozé, debug** | `prepush/mg7-e8-docs-engine-lib.log`, `prepush/mg7-e8-ac05-synthetic.log` |
| `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 13 zöld (0 bukás) | `prepush/mg7-e8-docs-cli-serve.log` |
| `cargo test -p cfa4-surface` | 73 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, P12) | `prepush/mg7-e8-docs-surface.log` |
| clippy (`-p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings`), `cargo xtask fmt-check`, `cargo xtask layers` | zöld | `prepush/mg7-e8-docs-clippy.log`, `-fmt.log`, `-layers.log` |
| `ruff check python` | zöld | `prepush/mg7-e8-docs-ruff.log` |
| Qt gesztus-tesztek (offscreen): `test_qt_gui.py` + `test_qt_gesture_*.py` `-k gesture` | 56 zöld, 285 kihagyva (`test_qt_gui.py` többi tesztje; a teljes `test_qt_gui.py` sorozatot nem futtattuk) | `prepush/mg7-e8-docs-qt-gesture.log` |
| `test_uinput_pointer.py` | 1 zöld (ioctl-kódolás, szerkezetméretek), 1 kihagyva (nincs `CFA4_UINPUT=1`, nincs `/dev/uinput`) | `prepush/mg7-e8-docs-uinput.log` |
| `test_qt_translations.py` + `test_qt_installed_catalogs.py` (E7 fej, ebben a körben nem ismételve) | 101 zöld | – |
| `test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut` | ismert, korábbi bukások (E7); a magyar katalógusból csak a régi „An exact copy of this package…” szöveg hiányzik, az MG7 szövegei nem | `prepush/mg7-e7-qt-hu-catalog.log` |

**Amit a dobozon nem lehet lefuttatni:** a teljes `cargo xtask ci` (release build, memória), a valódi eszközök, az udev-szabály hatása, a Flatpak-futás, a KDE-ülés. Ezek a 4. fejezetben, István gépén.

## 4. István gépén: eljárások és jegyzőkönyv

Az eljárások a terv 5. fejezetében vannak (P0–P16), parancsonként és az elvárt eredménnyel. A „Mért” oszlopot István tölti ki; az alábbi sorrend a legkevesebb újraindítással jár:

1. **P0, P0b** – a gép és a verziók (eltérés a terv 9.8 táblájától → a hivatkozott sorok újraellenőrzése).
2. **P1–P3** – eszközök, azonosítók, képességek, udev-osztályozás (jog nem kell; P3 `udevadm`).
3. **P4–P6** – az udev-szabály telepítése (`packaging/linux/70-cfa4-surfaces.rules`), jog nélkül és joggal, billentyű-interfész a GUI-ban (Beállítások ▸ Vezérlőfelületek ▸ Egérgesztusok ▸ Bemenet).
4. **P14, P7, P16** – ablak-aktív kapu; kettőzés és páros a Button Testben (`deltaMs`, `readLagMs`, legalább 20, ill. 100 lenyomás); második egér.
5. **P8, P15** – kezesség és V-14: Rendszerbeállítások ▸ Egér, balkezes és középső-emuláció be/ki, Learn-kalibráció (Kalibrálás gomb), a bal+jobb akkord figyelmeztetése (t149u).
6. **P13, P10** – 8+ gombos egér; kihúzás gesztus közben.
7. **P9** – Flatpak (`--device=input`, majd `--nodevice=input` override és a GUI útmutatása).
8. **P11** – `cargo test -p cfa4-engine --release --lib mg7_evdev_release_to_surface_action -- --nocapture`: a p95 a gépé.
9. **P12** – `ls -l /dev/uinput`; ha írható (különben a terv P12 sora szerint a saját döntésed): `CFA4_UINPUT=1 .venv/bin/python -m pytest python/tests/test_uinput_pointer.py -rs`. A teszt a virtuális egeret a `python/tests/uinput_mouse.py` segéddel hozza létre (terv 9.7, 6/24), majd a `cfa4-surface` `uinput_reader` (ignored) tesztje a termék L5 olvasójával olvassa; jog nélkül kihagy, nem bukik.
10. A teljes `cargo xtask ci` és a CI zöldje (az E8 kapuja).

| # | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|
| P0 | | | |
| P0b | | | |
| P1 | | | |
| P2 | | | |
| P3 | | | |
| P4 | | | |
| P5 | | | |
| P6 | | | |
| P7 | | | |
| P8 | | | |
| P9 | | | |
| P10 | | | |
| P11 | | | |
| P12 | | | |
| P13 | | | |
| P14 | | | |
| P15 | | | |
| P16 | | | |

## 5. Ismert határok (nem hiba, vállalt)

- A Qt Waylandon nem azonosít eszközt (terv 9.4): két egér ugyanazzal a Qt-kóddal ugyanabban az ablakban nem választható szét; a GUI figyelmeztet (M3).
- Az egér→kernel-időbélyeg szakasz nem mérhető (9.5, S3).
- A nem angol katalógusok MG7-sorai a bot első fordításai; anyanyelvi átnézés kell.
- A régi `evdevRequested`/`evdevDevice` csak olvasható (t149u); a GUI már nem küldi.

## 6. Változási napló

- 2026-12-06 — E8: első változat (a dobozon futott ellenőrzések, AC-tábla, István gépének sorrendje és jegyzőkönyve).
- 2026-12-06 18:09 — E8 dokumentum-commit: E7 PR-szám #86, a 3. fejezet az E8 debug-futás számaival, a terv E7–E8 naplósora.
