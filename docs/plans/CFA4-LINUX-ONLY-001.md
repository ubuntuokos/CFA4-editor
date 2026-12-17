# CFA4-LINUX-ONLY-001 — macOS- és Windows-kezelés eltávolításának terve

**Állapot: Jóváhagyva (István, 2026-12-13 19:50 CET).** (Szó szerint: „jóváhagyom és véglegesítsd”.) A 16 tétel [DÖNTÉS 1–16]-ként a helyén szerepel. A végrehajtás a [DÖNTÉS 2] szerint csak az MG11 F5 beolvadása és a nyitott köteg (#839) lezárása után indul, friss `origin/main`-ből; minden fázis (F0, F1a, F1b, F2) a következő előtt külön jóváhagyást kér, a push és a PR-nyitás ehhez a projekthez külön engedélyt kér, beolvasztás nincs.

- Készült: 2026-12-13 (CET), csak olvasásos felmérés alapján. Semmi nem lett commitolva, pusholva, PR-ba vagy issue-ba téve, és egyetlen repóágon vagy munkafában sem változott semmi.
- Felmért tároló: `ubuntuokos/CFA4-editor`, `main_sha` = `5d1e9936b5fb8f45af08aed0d2e0ce50ecfd52e0` (`Merge pull request #745 from ubuntuokos/koteg/20261212-27`), commit dátuma: 2026-12-13T11:25:18+01:00 (CET). A felmérés tiszta klónban (`/workspace/linux-only-audit`, push-URL `DISABLED-no-push`) készült, `git status` üres.
- Megbízó: István Horváth. Alap: István 2026-12-11-i döntése: a CFA4 **csak Linuxra** készül, macOS-re és Windowsra nem; a meglévő macOS/Windows-kezelés külön feladatként való eltávolítását jóváhagyta ("igen"), **kód azonban csak e terv jóváhagyása után készülhet** (AGENTS.md R1.1, R1.2a, R1.14a; phased-delivery-rules).
- Ez a fájl az R1.14a szerint csak Markdown-fájl, jóváhagyásra; PR-ban nem szerepel. A jóváhagyás után kerülne változatlan tartalommal a `docs/plans/` mappába (új projekt: tulajdonosi jóváhagyás kell, R1.14b).

## 1. Cél

A CFA4 egyetlen célja az Ubuntu 26.04, Linux x86_64 (AGENTS.md R5.1, `docs/rules/platform.md`). A felmérés kimutatja, hogy a macOS/Windows **build-, CI-, csomagolási és Rust `cfg(target_os)` szintű** kezelését a 2026-10-27-i tulajdonosi döntés már eltávolította; a `rules_guard` gépileg tiltja az új ilyen workflow-t. Ami még megvan, az három fajta maradvány:

1. a **billentyűparancs-motor platformdimenziója** (`Platform::{Mac, Windows, Linux}`, macOS-jelölésű táblák) — ez a gesztusprojekt (CFA4-CONTROL-SURFACE-GESTURE-001) hatókörébe esik (**A csoport**);
2. **nem Linux tartalék ágak** (`cfg(not(target_os = "linux"))`, `cfg(not(unix))`, `cfg(any(unix, windows))`, vendorolt ffmpeg-kötések), valamint leíró vagy történeti dokumentumszövegek (**B csoport**: más munkafolyamok, a bot csak felsorolja);
3. szándékos hordozhatósági képességek (Windows-útvonalformák kezelése dokumentumútvonalnál), amelyek nem platformtámogatások, és amelyekről a B csoportban István dönt.

A terv célja: az A csoport viselkedésmegőrző, kis PR-okban történő eltávolítása a jóváhagyás után, a B csoport egyértelmű feljegyzése döntésre.

## 2. Felmérés összefoglalása

### 2.1 Módszer és korlátok

- Csak `rg` és forráskód-olvasás; cargo-build nem futott (lemez). Futtatott keresések: `cfg(...)` attribútumok és `cfg!(...)` minden `.rs` és `Cargo.toml` fájlban (köztük `vendor/`); `sys.platform`, `platform.system`, `darwin`, `win32` a Pythonban; `.github/workflows` (24 fájl); `Cargo.toml` `[target.…]` szakaszok; `packaging/` (53 fájl), `scripts/`, `xtask/`; macOS/Windows/Darwin/⌘-említések minden `.md` fájlban; tesztek.
- Hamis találatok kizárva: MAC-cím és MAC (multiply-accumulate) a `crates/io-core/src/ptp.rs` (17), `crates/st2110/src/clock.rs` (12), `crates/amr/src/wb/dsp.rs` (22), `crates/g729/src/decoder.rs` (16) fájlokban; "Windows" mint ablak/analízisablak (Qt, DSP, kodek); "Apple ProRes"/"Apple MACE" kodeknevek; `QT_QPA_PLATFORM` (Qt platform-plugin, nem OS).
- Nem teljes: a `.github/workflows` és a `Cargo.lock` csak mintavétellel és számlálással, a tranzitív függőségek (`Cargo.lock`: 89 windows/mac/wasm csomag) nem lettek egyenként vizsgálva — ezeket a `docs/rules/platform.md` szerint kézzel nem törlöm.
- A nyitott PR-ok vizsgálatánál 91 nyitott PR első 100 módosított fájlja lett átnézve; a 100 fájlnál nagyobb PR-ok (például #839, #780) maradéka nem.

### 2.2 Főbb számok

| Mutató | Érték |
|---|---|
| `cfg(target_os = "macos")` / `cfg(target_os = "windows")` / `cfg(windows)` a saját (nem vendor) Rust-kódban | **0** |
| macOS/Windows futtató a `.github/workflows` fájlokban (24 fájl) | **0** (a mátrixok csak `ubuntu-26.04` és `ubuntu-24.04`) |
| macOS/Windows telepítő, csomagolás a `packaging/` alatt (53 fájl) | **0** |
| macOS/Windows állítás a `VISION.md`-ben | **0**; `README.md` 10. és 92. sor, `CLAUDE.md` 9. sor: Linux-only kijelentés |
| Saját Rust, nem Linux tartalék ágak: `not(target_os="linux")` 8 sor / 4 fájl; `not(unix)` 5 sor / 5 fájl; `any(unix, windows)` 3 sor / 2 fájl | **16 sor, 11 fájl** (B) |
| Saját Rust, pozitív `cfg(target_os="linux")` 85 sor / 33 fájl; `cfg(unix)` 67 sor / 32 fájl | **marad** (Linuxon helyes, nem eltávolítandó) |
| `wasm32` ág (nem macOS/Windows, de R5.1 hatókör) | 109 sor / 47 fájl (B, külön döntés) |
| Vendorolt `vendor/ffmpeg-bindings`: Windows `cfg` 10 sor / 4 fájl; `not(unix)` 5 sor / 1 fájl; `binding.rs` 23 955 sor generált, ebből ~342 macOS-szó | B (vendor, külső pillanatkép) |
| Billentyű-motor: `Platform::{Mac,Windows}`-t érintő sorok `shortcuts.rs` 49 sor, `shortcuts_tests.rs` 22 sor, további tesztek 3 sor, `ui-egui` 10 sor | A |
| Python (`python/cfa4_qt`): macOS/Windows-ág | **1 adat** (`commands.py` 56 `"Mac": "Meta"`) + 1 függvény (`panels/shortcuts.py` 899–908 `_display`) + megjegyzések; a `sys.platform.startswith("linux")` őrök (`__main__.py` 99, `cfa4_devtools/qt_app.py` 54) **maradnak** |
| Gesztus motor- és Qt-kód (`gesture_*.rs`, `gesture_*.py`, `control_surfaces.rs`, `crates/surface*`): ~10 146 sor | **0 macOS/Windows találat, 0 `cfg(target_os)`**; csak evdev/Linux |
| Dokumentum: leíró/történeti macOS/Windows-sor | `docs/` 32 sor, gyökérfájlok 6 sor, `docs/audit` 1 sor, `docs/plans` 44 sor (34 fájl); szabályállító mondat (nem cél, kizárva) további 52 sor |
| ⌘/⌥/⇧ billentyűglifa a nem-terv dokumentumokban | 66 előfordulás, 5 fájl |

### 2.3 A csoport — gesztusprojekt / vezérlőfelület / billentyűparancsok

Hatókör: CFA4-CONTROL-SURFACE-GESTURE-001 (a billentyűparancs-motor, mert a gesztusparancsok billentyűit — AC-17, MG11 [DÖNTÉS 6] — ebben tartjuk). **15 tétel.**

| # | Útvonal | Sorok | Leírás | Méret (sor) | Kockázat |
|---|---|---|---|---|---|
| A1 | `crates/engine/src/shortcuts.rs` | 1–22 | modul-doc: macOS / Windows / Linux jelölőtábla | 22 | alacsony |
| A2 | `shortcuts.rs` | 147–172 | `Platform` enum (Mac, Windows, Linux), `current()` = Linux, `from_name` ("mac", "darwin", "win"…), `is_mac` | 26 | közepes (nyilvános típus, sok hívó) |
| A3 | `shortcuts.rs` | 240–293 | `Chord::parse` (alapértelmezés: Mac), `parse_for` (Win/Meta → Ctrl, Ctrl → Cmd), ⌘⌃⌥⇧ glifa-beolvasás | 54 | magas (a táblák és a mentett fájlok jelölése) |
| A4 | `shortcuts.rs` | 294–345 | `effective` (Ctrl→Cmd nem macOS-en), `display` (macOS glifaág ⌥⇧⌘, Linux szöveg) | 52 | közepes |
| A5 | `shortcuts.rs` | 362–377 | `drop_control_collisions`: a macOS Control-os kötés kiesik, ha Linuxon ütközik a Command-osszal | 16 | magas (az alapértelmezett billentyűkészlet tartalma) |
| A6 | `shortcuts.rs` | 580–603 | `audit` / `audit_for`: a Premiere-tábla macOS-billentyűzet; Linuxon az ütköző sor kimarad | 24 | magas |
| A7 | `shortcuts.rs` | 466–474, 1061–1074 | `PresetFile.platform` (`Option<Platform>`, szerializált kisbetűs név) és `convert` (alap: Mac) | 24 | magas (felhasználói fájlformátum, visszafelé kompatibilitás) |
| A8 | `shortcuts.rs` | 1104–1106, 1152–1198 | `platform` paraméter: `shortcuts.list`, `get`, `conflicts`, `forKey`, `resolve` (`"mac|windows|linux"`) | ~50 | közepes–magas (MCP / vezérlőcsatorna API) |
| A9 | `crates/engine/src/shortcut_presets.rs` | 5–7, 22–24, 40–42; 23 `Ctrl+…` sor | fejléc- és megjegyzésszöveg (macOS jelölés, "Premiere macOS"); a 23 `Ctrl+` sor (köztük `multicam.cutToCamera1–9` `Ctrl+1…9`) a macOS Control billentyű | 487 sor fájl, ~29 érintett | alacsony (szöveg) / magas (a táblák átírása) |
| A10 | `crates/engine/src/shortcuts_tests.rs` | 31–40, 66, 77, 92, 166, 176, 188–189, 200, 258, 288, 298–308, 394–400 | `Platform::Mac/Windows` használó tesztek: `chords_parse_normalise_and_display_per_os`, `default_keymaps_have_no_conflicts_on_any_platform`, `ac17_gesture_command_keys_are_free_and_scoped` (394, gesztus), `compat_presets_map_other_editors`, `custom_presets_persist_export_and_import` ("From Windows"), `list_searches_labels_and_keys` | 22 / 462 | közepes (`mg11_toggle_effect_key_is_free_in_every_preset` már csak `Platform::Linux`-ot használ) |
| A11 | `crates/engine/src/keyboard_tests.rs` 60; `work_area_tests.rs` 110; `multicam_tests.rs` 661; `sequence_extras_tests.rs` 88, 118; `project_tools.rs` 7–16 | — | `Platform::Mac` a konfliktusellenőrzésben; `[Mac, Windows]` hurok; ⌘ megjegyzések, modul-doc | ~10 | alacsony |
| A12 | `crates/ui-egui/` (egui, **nem Qt6**): `panels/shortcuts_dialog.rs` 15, 97, 556, 671, 691, 714, 724, 731; `menus.rs` 893–894; `tests/keyboard_ui.rs` 100 | — | `Platform::current()` és `Platform::Mac` használat; a crate a munkaterület tagja, ezért a `Platform` törlése fordítási hibát okoz | ~10 | közepes (fordítási függés, R5.7: egui csak hiba/biztonság) |
| A13 | `python/cfa4_qt/commands.py` 49–57; `panels/shortcuts.py` 171, 281–282, 899–908; `python/tests/test_qt_gui.py` 2136–2145 | — | `"Mac": "Meta"` leképezés; `_display` ("as shown off macOS"); a "Windows key" megjegyzés/teszt = Linuxon a Super billentyű | ~25 | alacsony |
| A14 | `docs/keyboard.md` 4, 48–62; `docs/control-protocol.md` 221 | — | "Premiere default keyboard (macOS)", ⌘-táblák; "`Ctrl` = Premiere Mac presetjeinek külön Control billentyűje" | ~14 | alacsony |
| A15 | gesztus-tervek: `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md` 918–919; `…-MG6-VALIDACIO.md` 149–160 | — | az 1.1 terv "Nem cél: Windows, macOS" (**marad**); az MG6-VALIDACIO macOS/Windows-ütközéselemzése (történeti jelentés, **nem írom át**) | 2 + 3 | — |

A csoport összesen: **15 tétel**, **kb. 330 érintett sor** (kb. 250 kód/teszt, kb. 80 dokumentum/megjegyzés), 8 fájl a motorban, 3 az egui-ban, 3 Pythonban, 2 dokumentumban.

### 2.4 B csoport — minden más (István döntése és a gazdával / más ágensekkel való összehangolás szükséges; a bot nem nyúl hozzá)

**Ez a bot kizárólag a gesztusprojektre van korlátozva. A B csoportot csak felsorolom; bármilyen módosításhoz István döntése és a gazda / az érintett terület ágensének egyeztetése kell (R1.3, R1.4).**

| # | Útvonal | Sorok | Leírás | Méret | Kockázat |
|---|---|---|---|---|---|
| B1 | `crates/platform/src/lib.rs` | 32, 44 (`cfg_attr`), 128–131, 144–147, 163–166 | `cfg(not(target_os="linux"))`: "no hardware video decoder for this system yet" tartalék | 3 blokk + 2 attribútum | közepes (hardverdekódolás) |
| B2 | `crates/sandbox/src/lib.rs` 155–165; `probe.rs` 51–60 | — | nem Linux tartalék | ~16 | közepes (biztonsági homokozó) |
| B3 | `apps/cfa4/src/appearance.rs` | 142–149 | nem Linux tartalék a megjelenítésnél | ~8 | alacsony |
| B4 | `crates/engine/src/previews.rs` 560–564; `crates/export/src/atomic.rs` 61; `crates/format/src/atomic.rs` 92; `crates/isobmff/src/source.rs` 82; `crates/matroska/src/source.rs` 83 | — | `cfg(not(unix))`: fájlolvasási/atomi írási tartalék | 5 blokk | közepes (export, médiaolvasás) |
| B5 | `crates/qc/src/lib.rs` 48; `crates/qc/src/run.rs` 128, 134 | — | `cfg(any(unix, windows))` | 3 | alacsony |
| B6 | `vendor/ffmpeg-bindings/rusty_ffmpeg/build.rs` 216, 382, 456, 480, 562; `Cargo.toml` 27; `rsmedia/src/hwaccel.rs` 103–117, 585–607, 938–947; `rsmedia/src/location.rs` 149–151; `rsmedia/src/strutils.rs` 18, 44, 115, 128, 221 | — | Windows `cfg`, AMF/D3D11VA, VideoToolbox, "windows"/"macos"/"android" eszközlisták; vendorolt külső pillanatkép (`SOURCE_MANIFEST.json`) | ~60 + generált | magas (vendor, ffmpeg-kötés) |
| B7 | `vendor/cfa4-libs/docpath/src/lib.rs` 12, 62, 91, 95, 182, 285, 433 | — | Windows-útvonalformák (`C:\`, UNC, `\\?\`, fenntartott nevek) kezelése — **hordozhatósági képesség** | ~10 megjegyzés + kód | közepes |
| B8 | `crates/engine/src/relink.rs` 289; `docs/project-files.md` 323 | — | Windows-útvonal leképezése "/"-ra újrakapcsoláskor | ~3 | alacsony |
| B9 | `.github/workflows` (24 fájl); `scripts/ci/rules_guard.py` 85–91, 540; `python/tests/test_rules_guard.py` | — | 0 macOS/Windows job; a `rules_guard` `FOREIGN_TARGET` **tiltja** őket — ez védőszabály, nem eltávolítandó | — | — |
| B10 | `Cargo.toml` `[target.…]`: `apps/cfa4` 57 (linux), `sandbox` 18 (linux), `platform` 42 (linux), `ui-egui` 42 (unix), `format` 22 (not wasm32), `rusty_ffmpeg` 27 (not windows); `Cargo.lock` | — | 6 célfüggő szakasz, **1 sem macOS/Windows-specifikus**; a `Cargo.lock` 89 tranzitív csomagját a `platform.md` szerint kézzel nem törlöm | — | alacsony |
| B11 | `packaging/` (53 fájl), `scripts/`, `xtask/src/main.rs` 524 | — | 0 macOS/Windows csomagolás; az `xtask ci` Linux x86_64-őr marad | — | — |
| B12 | Python Linux-őrök: `cfa4_qt/__main__.py` 99, `cfa4_devtools/qt_app.py` 54, `native_media_e2e.py` 98, `release/f5_staged_runtime.py` 469 | — | `sys.platform` / `platform.system()` Linux-ellenőrzés; **marad** | — | — |
| B13 | Dokumentáció, leíró/történeti: `docs/performance.md` 31, 223, 277 (macOS 15, Windows 11 mérések); `docs/hardware-parity.md` 22, 29, 39, 74; `docs/codec-parity.md` 143, 153, 204; `docs/ui-parity.md` 22, 27; `docs/roadmap.md` 38, 113; `ROADMAP.md` 114, 117, 118, 175; `docs/project-files.md` 197, 369 ("development Mac"); `docs/venturi-parity.md` 166 ("X11, macOS" — az egyetlen, ami platformképességet állít) | — | 38 sor / ~20 fájl + `docs/plans` 44 sor / 34 fájl | — | alacsony (szöveg), de más területek tulajdona |
| B14 | ⌘-glifák parancsdokumentációkban: `docs/captions.md`, `graphics.md`, `project-files.md`, `architecture.md`; motor-doc `sequence_extras.rs` 141, `project_tools.rs` | — | jelölési kérdés (Premiere-jelölés), nem platformtámogatás | 66 glifa | alacsony |
| B15 | `wasm32` ágak: `crates/av1`, `vp9`, `h264`, `hevc`, `codecs`, `engine` (`cfg!(target_arch="wasm32")` szinkron/aszinkron ágak), `export`, `format`, `media`, `ui-egui` | — | 109 sor / 47 fájl; **nem macOS/Windows**, a `platform.md` szerint a "FreeBSD/WASM leftovers remain" | — | magas (kodekek, export) |

B csoport összesen: **15 tétel**; ebből a "valódi macOS/Windows" maradvány B1–B8 + B13 (kb. 150 sor kód/komment + kb. 80 dokumentumsor), B9–B12 nem eltávolítandó (védőszabály vagy Linux-őr), B14–B15 más kérdés.

## 3. Ütközések a nyitott MG11-lánccal és javasolt sorrend

**Ellenőrzött állapot (2026-12-13):**

- #465 (F0) **beolvadt** a `main`-be (2026-12-12 00:06 CET).
- Az F1–F4 és a #466 fej-commitjai (`3a653e7b2`, `273660be8`, `a02803531`, `021466228`, `5d77671df`) a felmérés idején **már a `main` őse** (`git merge-base --is-ancestor` mindegyikre igaz; `Merge #473 into bundle 21` = `9548b60e1`, `Merge #478 into bundle 22` = `b3e838fda`). Ennek ellenére a GitHub a #466, #468, #469, #470, #473 PR-okat még **nyitottnak** mutatja (`cursor/gesture-mg11-f1…f4` ágak és a `cursor/gesture-hu-motorhibak` még léteznek). Pontos állapot: *a kód a mainen van (a gazda köteggel olvasztotta), a PR-objektumok nyitottak* — a lezárásukról a gazda dönt, azt nem én végzem (R1.8).
- Az F5 ág (`cursor/gesture-mg11-f5`) még **nem létezik**; a terv szerint (MG11-TERV, 6. fejezet) `MG11-VALIDACIO.md`-t, `deferred-physical-tests.md`-t, `qt-parity.md`-t, `control-protocol.md`-t, `hardware-parity.md`-t érint, és új Gazda-issue-t nyit.

**Konkrét ütközések:**

| Fájl | Ütköző munka | Értékelés |
|---|---|---|
| `crates/engine/src/shortcut_presets.rs` | #473 (F4): +5 sor (`effects.toggleSelected` `Alt+Shift+B`, 30–32, 389–392) | **már a mainen van**; egy friss mainből indított Linux-only ág tartalmazza, nincs fésülés; kizárólag akkor lenne ütközés, ha az ág a #473-ra épülne — ezt tilos (R1.5) |
| `crates/engine/src/shortcuts_tests.rs` | #473 (F4): +32 sor (`mg11_toggle_effect_key_is_free_in_every_preset`, `Platform::Linux`) | ugyanez; a teszt már Linux-only, a Mac/Windows-hurkok (A10) érintetlenek |
| `docs/control-protocol.md` | F5 (még nincs) + **#743** (QC-F2, másik projekt, nyitott) | A14 szerkesztése csak az F5 beolvadása és a #743 sorsa után; másképp tartalmi ütközés |
| `docs/hardware-parity.md` | F5 (még nincs) + **#520** (NVENC, másik projekt, nyitott) | a B13 sorai; nem az én hatókörömben |
| `.github/workflows/cfa4-gate.yml` stb. | #839 (köteg 28), #769, #780, #486 | e terv **nem módosít workflow-t** → nincs ütközés |
| `scripts/ci/rules_guard.py` | #486 | e terv nem módosítja |
| `crates/ui-egui` shortcut-fájlok | nincs nyitott PR (a vizsgált első 100 fájlban) | nincs ütközés |

**Javasolt sorrend:**

1. Először zárul az MG11: az F5 elkészül, a Gazda-issue megnyílik, a gazda beolvasztja (és lezárja a már a mainen lévő #466/#468–#473 PR-objektumokat). Nyitott köteg-PR (jelenleg #839, köteg 28) mellett én **semmit nem olvasztok be** (korábbi tulajdonosi szabály).
2. Utána jön István jóváhagyása erre a tervre (R1.2a: a javaslatok elfogadása még nem a terv jóváhagyása; a döntések a helyükön íródnak át, és csak a kifejezett "jóváhagyva"/"mehet" indítja el).
3. A kódmunka friss `origin/main`-ből indul, a gazda által már beolvasztott MG11 után. Ha István az MG11 előtt szeretné indítani, akkor sem épül nyitott PR-ágra (R1.5); az A csoport F1a fázisa (csak Rust) az F5-tel nem ütközik (az F5 csak dokumentumot érint), a dokumentum-fázis (F1b) viszont az F5 beolvadása után indul.

## 4. Javasolt fázisok (kicsi, külön átnézhető PR-ok)

Minden fázis: külön ág friss `main`-ből, egy PR = egy téma (R1.6), "Ready for review", a leírásban a `Munkamenet` sor és a helyi munkamenet-magyarázat (MG7-megoldás), a végén "Gazda: …" issue. A fázisok **nem indulnak a következő jóváhagyása nélkül** (phased-delivery-rules 2.).

- **F0 — jóváhagyás és tervfájl.** István jóváhagyja a tervet és az új projektet; a Markdown változatlanul a `docs/plans/CFA4-LINUX-ONLY-001.md`-be és a `docs/plans/README.md` jegyzékbe kerül (R1.14a/b, `cfa4-plan-index`). Kód nincs.
- **F1a — a billentyűtábla platformdimenziója (csak Rust-motor és tesztjei, A1–A8, A10, A11, A12).** Viselkedésmegőrző: `Platform` Mac/Windows ágak, macOS glifaág a `display`-ben, `parse_for` Windows-ág, `platform` paraméter/mező elfogadás-és-figyelmen-kívül-hagyás. A kanonikus `Cmd`/`Ctrl` tárolás és a `shortcut_presets.rs` táblák **változatlanok**. A `ui-egui` minimális, mechanikus fordítási igazítása. Bizonyíték: a négy beépített preset feloldott billentyűkészlete Linuxon az átírás előtt és után **bájtra azonos** (pillanatkép-teszt), a `mg11_…` és `ac17_…` tesztek zöldek.
- **F1b — Python és dokumentáció az A csoportban (A13, A14).** `commands.py` `"Mac"` bejegyzés, `_display` szöveg, megjegyzések; `docs/keyboard.md`, `docs/control-protocol.md` szöveg. **Csak az F5 beolvadása és a #743 tisztázása után.** A gesztus-tervek történeti szövegei (A15) változatlanok; a változás az 1.1 terv "Változásnapló" fejezetébe kerül (R1.14b).
- **F2 — opcionális: a táblák átírása Linux-jelölésre (A9: 23 `Ctrl+` sor, A5, A6).** Külön későbbi döntéssel ([DÖNTÉS 4]). Bizonyíték: pre/post pillanatkép azonos, vagy a különbségek felsorolva és jóváhagyva.
- **F3+ — B csoport.** Nem a bot dolga. István dönt, a gazda és az érintett terület ágense végzi, külön tervvel; a bot csak ezt a listát adja át.

Becsült terjedelem (F1a+F1b): kb. 250 módosított sor kód/teszt, kb. 80 sor dokumentum/megjegyzés, 2 PR (F2 esetén 3).

## 5. Döntések

A 16 tétel István 2026-12-13-i jóváhagyásával („javaslataidat jóváhagyom véglegesítsd őket”) az ajánlott opciók szerint a helyén döntéssé vált.

**[DÖNTÉS 1] (István, 2026-12-13) Projekt és tervfájl.** Új projekt: `CFA4-LINUX-ONLY-001`, tervfájl: `docs/plans/CFA4-LINUX-ONLY-001.md` (R1.14b), mert nem része a gesztusprojekt tervfájljának.

**[DÖNTÉS 2] (István, 2026-12-13) Végrehajtás kezdete.** A végrehajtás csak az MG11 beolvadása (F5, Gazda-issue, gazda) és a nyitott köteg (#839) lezárása után indul, friss `origin/main`-ből.

**[DÖNTÉS 3] (István, 2026-12-13) `Platform` enum.** A `Platform` enum törlődik (A opció), az egyetlen Linux-viselkedés beépül a `display` és `effective` függvényekbe, mert a `current()` már most is csak `Linux`-ot ad, a Mac/Windows ág pedig csak tesztben és importban él.

**[DÖNTÉS 4] (István, 2026-12-13) Kanonikus jelölés és táblák.** A tárolt `Cmd`/`Ctrl` jelölés és a `shortcut_presets.rs` táblák az F1-ben változatlanok maradnak. Az F2 (a 23 `Ctrl+` sor és a `drop_control_collisions` / `audit_for` egyszerűsítése) nem része az F1-nek; legfeljebb F1 után, külön döntéssel kerülhet sorra.

**[DÖNTÉS 5] (István, 2026-12-13) `platform` paraméter és mező.** A `shortcuts.*` parancsok `platform` paraméterét és a preset-fájlok `platform` mezőjét a rendszer elfogadja és figyelmen kívül hagyja (a opció), teszttel fedve, hogy a régi felhasználói fájlok és MCP-hívók ne törjenek el.

**[DÖNTÉS 6] (István, 2026-12-13) Tesztek.** A `[Mac, Windows, Linux]` teszthurkok Linux-egyetlenre szűkülnek; a Linux-ellenőrzés a mérvadó (ez a szigorúbb, mert a Ctrl és a Cmd itt egy billentyű), a Mac-natív ütközésmentességi garancia megszűnése elfogadott.

**[DÖNTÉS 7] (István, 2026-12-13) `ui-egui` fordítási függés.** A `cfa4-ui-egui` az F1a-ban minimális, mechanikus fordítási igazítást kap (a opció), kizárólag a workspace-fordítás megtartásához; a Qt6 marad az egyetlen mérvadó GUI (R5.7).

**[DÖNTÉS 8] (István, 2026-12-13) Python.** Az F1b-ben a `"Mac": "Meta"` sor törlődik, a `_display` és a megjegyzések szövege Linuxra igazodik, a Qt „Windows key” tesztszövege „Super billentyű” lesz; a `sys.platform.startswith("linux")` őrök maradnak.

**[DÖNTÉS 9] (István, 2026-12-13) Dokumentáció az A csoportban.** A `docs/keyboard.md` és a `docs/control-protocol.md` Linux-jelölésre íródik át az F1b-ben; az MG6-VALIDACIO és a többi lezárt gesztusjelentés változatlan marad, ahogy az 1.1 terv „Nem cél: Windows, macOS” sora is.

**[DÖNTÉS 10] (István, 2026-12-13) CI macOS/Windows jobok.** Nincs macOS/Windows job vagy futtató a 24 workflow-fájlban, így nincs teendő; a `rules_guard` tiltása marad.

**[DÖNTÉS 11] (István, 2026-12-13) VISION/README platformállítás.** Nincs átírás, mert a `VISION.md`, `README.md` és `CLAUDE.md` már Linux-only; az egyetlen macOS-említés (`docs/venturi-parity.md:166`) a B csoportban (B13) marad.

**[DÖNTÉS 12] (István, 2026-12-13) B csoport kezelése és felelősei.** A B1–B15 tételekhez ez a bot nem nyúl; a gazda által kijelölt, adott területért felelős munkamenet vagy ágens végzi őket külön tervvel (R1.3, R1.4): hardver- és dekódolás (B1), biztonság / homokozó (B2), export és formátum (B4, B5), FFmpeg-kötések (B6), dokumentum-tulajdonosok (B13).

**[DÖNTÉS 13] (István, 2026-12-13) `wasm32` ágak.** A `wasm32` ágak (109 sor / 47 fájl) e tervből kimaradnak; külön projekt és külön döntés tárgyát képezik.

**[DÖNTÉS 14] (István, 2026-12-13) Vendorolt ffmpeg-kötések (B6) és `Cargo.lock`.** Nem módosulnak; a vendor-pillanatkép külső forrás, a `Cargo.lock` tranzitív bejegyzéseinek kézi törlését pedig a `platform.md` tiltja.

**[DÖNTÉS 15] (István, 2026-12-13) Windows-útvonalformák (B7, B8).** A `docpath` és a `relink` Windows-útvonal-kezelése marad, mert más gépről érkező projektfájlok adatátvitelét szolgálja, nem platformtámogatás.

**[DÖNTÉS 16] (István, 2026-12-13) Történeti dokumentumok.** A `ROADMAP.md` változásnaplója, a `docs/plans/` (34 fájl) és a `docs/performance.md` mérési sorai nem íródnak át.

## 6. Kockázatok

1. **Alapértelmezett billentyűkészlet megváltozása** (A3, A5, A6, A9): ha a `Ctrl`→`Cmd` összevonás vagy az ütközéskezelés eltér, egy parancs elveszíti vagy más parancs kapja a billentyűt. Kezelés: F1a-ban a jelölés nem változik; pillanatkép-teszt.
2. **Visszafelé kompatibilitás** (A7, A8): régi felhasználói preset-fájlok `"platform":"windows"`/`"mac"` mezővel, MCP-hívók `platform` paraméterrel. Kezelés: [DÖNTÉS 5].
3. **Fordítási törés az egui-ban** (A12): a `cargo-check` kapu (`cfa4-ui-egui` is fordul) elbukhat. Kezelés: [DÖNTÉS 7], lokális `cargo check` csak a lemezkorlát mellett, egyébként a CI.
4. **Sorrend és ütközés** (3. fejezet): F5, #743, #520, #839; egyik sem ütközik az F1a-val, az F1b-vel igen.
5. **Tesztvesztés**: a Mac-natív ütközésmentességi garancia megszűnik ([DÖNTÉS 6]).
6. **B csoport**: a vendor és a platform/sandbox ágak hardver-, biztonsági és export-viselkedést érintenek; tilos a gesztusprojekt keretében módosítani.
7. **Lemez**: a `CARGO_TARGET_DIR` nagy; a build előtt egyeztetem a Plannerrel (a `cfa4-editor-gesture/target` törlési ígéret az MG11 végéig él).

## 7. Validáció módja (a jóváhagyás utáni fázisokban)

- **Megőrzési bizonyíték (F1a):** a `builtin_for(preset)` és a `conflicts()` kimenete mind a négy beépített presetre (CFA4 Default, Premiere, Final Cut, Avid) az átírás előtt és után azonos; a pillanatkép a PR-ban szűretlen naplóként (R6.3).
- **Rust:** `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release` (R6.1); a lemezkorlát miatt a CI-ra támaszkodva; a `full-validation-gate` címkét **nem én teszem fel**.
- **Python:** `ruff`, `mypy`, `pytest` a `.venv`-ből (R6.6), különösen `test_qt_gui.py` (shortcuts), `test_qt_gesture_ac17.py`, `test_qt_gesture_mg11.py`. A főágon már meglévő hibák (`/opt/cursor/artifacts` PermissionError; `test_qt_gui.py` hungarian_catalog, window_menu, tools_menu; `cineform_presets_export_and_read_back`) külön jelölve, nem az én változtatásom.
- **Maradvány-ellenőrzés:** a fázis végén `rg` a megszüntetett jelölésekre (`Platform::Mac`, `Platform::Windows`, `is_mac`, `"Mac": "Meta"`) az A hatókörben 0 találatot ad; a `rules_guard` és `python/tests/test_rules_guard.py` érintetlen és zöld.
- **Fizikai teszt:** nem szükséges (nincs új viselkedés); az István által tervezett fizikai tesztek (2026-12-24–27) nem módosulnak.

## 8. Mi NEM tartozik bele

- A B csoport bármely módosítása (B1–B15), beleértve a `wasm32` ágakat, a vendorolt ffmpeg-kötéseket és a dokumentum-tulajdonosok szövegeit.
- Workflow-, `rules_guard`-, `Cargo.toml`- és `Cargo.lock`-módosítás; csomagolás.
- Bármilyen új macOS/Windows kötés, teszt vagy említés (István: "De macOS-re nem fejlesztünk", "Windowsra sem fejlesztünk csak linuxra").
- Új billentyű, új parancs, a gesztusprojekt viselkedésének módosítása; MG11-fázis módosítása (F5 a saját tervén halad).
- Lezárt gesztus-jelentések és a `docs/plans/` történeti szövegeinek átírása.
- Beolvasztás, kiadás, címkézés, a #466/#468–#473 PR-objektumok lezárása vagy átállítása (a gazda dolga).
- Az egui viselkedése mint döntési alap (R5.7; csak Qt6 számít).

## 9. Változásnapló

| Dátum (CET) | Változás |
|---|---|
| 2026-12-13 | Első javaslat a csak olvasásos felmérés alapján (main `5d1e9936b`). |
| 2026-12-13 | A 16 javaslat István jóváhagyásával a helyén `[DÖNTÉS 1–16]`-tá véglegesítve (az ajánlott opciók szerint); mentve előtte: `LINUX-ONLY-TERV.pre-dontes.md`. A terv maga külön jóváhagyásra vár. |
| 2026-12-13 19:50 | István jóváhagyta a tervet („jóváhagyom és véglegesítsd”); mentve előtte: `LINUX-ONLY-TERV.v2-dontesek.md`. Kód még nem indult ([DÖNTÉS 2]). |
| 2026-12-15 | F1b (A13, A14; István 2026-12-15 07:10: „indítsd, push és PR mehet, merge nem”): `commands.py` `"Mac": "Meta"` törölve, a `panels/shortcuts.py` és a `test_qt_gui.py` szövege Linuxra igazítva („Super billentyű”), a `docs/keyboard.md` ⌘/⇧/⌥ jelölései és a `docs/control-protocol.md` `Ctrl` leírása Linux-jelölésre írva. Az F1b nyitóállapota: #898 (F1a) a mainen (`72ff73c2d`). A gesztus-tervek történeti szövegei (A15) változatlanok. Javítás (István, 2026-12-15 19:56): a `docs/control-protocol.md` `shortcuts.conflicts {platform?}` jelzéséből a `platform` paraméter kikerült (a motor kezelője a paramétert nem használja; a `crates/engine/src/shortcuts.rs` séma-szövege az F2 hatóköre, változatlan), a `python/tests/test_qt_gesture_ac17.py` macOS/Windows kommentjei Linuxra igazítva (asszerció nem változott). |
| 2026-12-16 | F2 (A9, A5, A6; István 2026-12-16 03:51: „F2-t jóváhagyom”), nyitóállapot: main `1ded06060`. A `crates/engine/src/shortcut_presets.rs` 21 `Ctrl+…` sorából 15 `Cmd+…`-ra írva (a kanonikus jelölésben a `Cmd` a Ctrl billentyű): `multicam.cutToCamera1–8`, `mixer.meterInputOnly`, `window.toggleFullScreen`, `playback.toOut`, `window.nextPanel`, `window.prevPanel`, `markers.goNext`, `markers.goPrev` (Final Cut). 6 sor változatlan maradt, mert billentyűje Linuxon egy `Cmd`-os kötéssel azonos, és az átírás megváltoztatná a kiosztást: `multicam.cutToCamera9`, `trim.toggleType`, `markers.addRange`, `markers.addRangeInOut` (Premiere), `sequence.renderEffectsInToOut`, `sequence.renderInToOut` (Final Cut); ezekről István dönt. A fejléc- és megjegyzésszöveg Linuxra igazítva. A5 (`drop_control_collisions`) és A6 (`audit`) kódja változatlan: a 6 sor és a parancsregiszter `Ctrl+…` alapértelmezései (`multicam.rs`, `sequence_tools.rs`, `commands.rs`) miatt viselkedésváltozás nélkül nem egyszerűsíthető. Pillanatkép: a kötések, a megjelenített billentyűk, az ütközések és a panelfelülírások azonosak; a 15 sor tárolt `keys` szövege `Ctrl+…` helyett `Cmd+…` (26 pillanatképsor). Az A8 (`platform` paraméter és séma-szöveg) változatlan. |
