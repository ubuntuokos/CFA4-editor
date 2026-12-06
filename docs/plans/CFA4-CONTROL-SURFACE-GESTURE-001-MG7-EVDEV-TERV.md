# CFA4-CONTROL-SURFACE-GESTURE-001 — MG7 (evdev-út): döntési és tervezési dokumentum (E0)

**Állapot:** Jóváhagyva: István, 2026-12-05 18:11 (t144u, szó szerint: „a tervet jóváhagyom véglegesítsd”). Végleges terv; az AGENTS.md R1.14a szerint változatlan tartalommal a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` helyre kerül. Az E0 repóváltozásai: az ADR 0012 kiegészítése, a `reference-machine.md` 6.6.7 javítása, ez a terv és a szülőterv 6/13 szerinti pontosító mondata (ág: `cursor/gesture-mg7-evdev-e0`, nincs push).
**Alap:** `origin/main` 5502b5796 (MG4, MG5, MG6 beolvasztva). Előzmény: `/workspace/gesture-rebuild-bundles/EVDEV-F0-AUDIT.md` (F0 audit, 7. fejezet [HIÁNY]-lista, 3. fejezet T1–T11, 6. fejezet D1–D17).
**Dátum:** 2026-12-05 (Europe/Budapest).

**Jelölések.** **[FORRÁS]** = lekérdezett forrás vagy repófájl, hivatkozással. **[DÖNTÉS]** = István elfogadta (t137u, 2026-12-05 17:57, Europe/Budapest, szó szerint: „6. javaslataidat elfogadom”; a 6. fejezet 1–25. tétele, hivatkozás: **[DÖNTÉS 6/N]**). **[DÖNTÉS Dn]** = az F0 audit 6. fejezetének D1–D17 döntése, István elfogadta (t134u). **[MÉRÉSRE VÁR]** = csak István gépén dönthető el; nem találtam ki értéket. Amit a dobozon nem tudok ellenőrizni, azt nem állítom megoldottnak.

**Változásnapló.**
- 2026-12-05 17:32 — első változat (E0; mentve: `MG7-EVDEV-TERV.v1-2026-12-05-1732.md`).
- 2026-12-05 17:40 — hiánypótlás (István t136u): új 9. fejezet (9.1–9.8); módosított pontok: 3.3, 3.4, 3.5 (azonosító), 3.6 (3., 4. pont, Button Test mezők), 3.9, 3.11, 4 (c), 5. fejezet (P0b, P1, P7, P9, P12, új P15, P16), 6. fejezet (16–25. új [JAVASLAT]), 7. fejezet (átírva), 8. fejezet (források). A korábbi 15 [JAVASLAT] tétel és az újak ekkor István igenjére vártak; a t137u (17:57) mind a 25-öt elfogadta.
- 2026-12-05 17:57 — t137u, szó szerint: „6. javaslataidat elfogadom”. A 6. fejezet 1–25. javaslata elfogadva.
- 2026-12-05 18:01 — t141u, szó szerint: „nem hagytam jóvá csak afelsorolt javaslatokat fogadtam el. a kettő nem ugyan az”. A t137u a javaslatok elfogadása, nem a terv jóváhagyása. Az E1-et tévesen indítottam; 18:01-kor leállítva. Helyben egy commit készült (`87303323c`, `xtask layers` L5-only lista), push nélkül, mentve: `mg7-e1-leallitva.bundle`.
- 2026-12-05 18:04 — t142u/t143u: a javaslatok a helyükön döntésekké cserélve (nem a dokumentum végére fűzve). Mentve a csere előtt: `MG7-EVDEV-TERV.v2-2026-12-05-1802.md`. A 94. sor `raw` tétele a D9 döntésre hivatkozik (t134u), így nem maradt nyitott javaslat. A terv jóváhagyása továbbra is nyitott.
- 2026-12-05 18:11 — t144u, szó szerint: „a tervet jóváhagyom véglegesítsd. véglegesítés után folytasd a fejlesztéseket”. A terv jóváhagyva és véglegesítve (mentve előtte: `MG7-EVDEV-TERV.v3-2026-12-05-1811.md`); csak az állapotsor, ez a napló és a jóváhagyásra/repóba kerülésre utaló állapotszövegek (2. fejezet E0 sora, 3.11, 3.12 T11, 6. fejezet bevezetője) változtak, technikai tartalom nem. A terv a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md` helyre került; a szülőterv 932., 982. és 1027. sorához a 6/13 pontosító mondata hozzáfűzve. Az E1 a jóváhagyás után folytatódik.
- 2026-12-05 18:24 — E1 helyben kész, push nélkül, megállás István igenjére (ág: `cursor/gesture-mg7-evdev-e1`, mentve: `mg7-e1.bundle`; E0: `d69497243`, `mg7-e0-final.bundle`). Commitok: `f1168b7c0` (`xtask layers` L5-only lista, a `87303323c` tartalma változatlanul, átírt üzenettel; 3.10, 6/12), `0ee22fc03` (`pointer_in.rs` dekóder, `rustix` `time` feature; 3.4, 9.5, 6/3, 6/21), `41e93f2cf` (`uinput`-tiltó teszt; 3.11, 6/13). Futások (debug): `cfa4-surface` 44/44, `xtask` 61/61, `cfa4-engine` gesture/surface szűrt 69/69, clippy `-D warnings` és `cargo xtask fmt-check` zöld; `cargo xtask layers` zöld, negatív próbája (ideiglenes `evdev = "0"` a `cfa4-golden` L3 crate-ben) megbukik; az `uinput`-teszt negatív próbája megbukik. Naplók: `prepush/mg7-e1-*.log`. `SYN_DROPPED` vagy túl hosszú keret után a lenyomott gombok felengedése és újraszinkron a következő `SYN_REPORT`-ig: ekkor a terv még nem nevezte meg, döntés t145u (3.4). Az E2 ekkor nem indult.
- 2026-12-05 19:47 — t145u, szó szerint: „igen”, három kérdésre: (1) a `SYN_DROPPED`/túl hosszú keret viselkedése elfogadva, a 3.4-ben a helyén [DÖNTÉS, t145u]; (2) az e0 és e1 ág pusholható, PR-ok a gazdához (D17); (3) az E2 indulhat. A terv repóbeli másolata ezzel a módosítással újra azonos a dobozon lévővel (mentve előtte: `MG7-EVDEV-TERV.v4-2026-12-05-1947.md`).
- 2026-12-05 19:57 — Az e0/e1 pusholva, PR-ok a gazdához: #27 (E0, alap `main`), #28 (E1, rakott, alap az e0 ág), „Gazda: #27, #28” issue #29 (D17); a doboz-oldali E1-lezáró commit `eaa89d76f` (a fenti 3.4-es döntés). E2 helyben kész, push nélkül, megállás István igenjére (ág: `cursor/gesture-mg7-evdev-e2`, mentve: `mg7-e2.bundle`). Commitok: `6085b2446` (`DeviceKey`, `KeyAnchor`, `DeviceId::evdev` az L1 modellben, additív; 3.5, 9.2, 6/5, 6/18), `f9f348449` (`pointer_scan.rs` sysfs-felderítés; 3.5, 6/4, 9.2 R1–R5). Futások (debug): `cfa4-surface-model` 23/23, `cfa4-surface` 56/56 + 2/2 `uinput`-őr, `cfa4-engine` gesture/surface szűrt 69/69, clippy `-D warnings`, `cargo xtask fmt-check` és `cargo xtask layers` zöld; naplók: `prepush/mg7-e2-*.log`. A terv által ekkor nem rögzített, a legóvatosabb változattal megoldott pontok (döntés: t146u, a 3.5 és a 9.2 helyén): (a) billentyűzet-szerű node csak akkor listázódik, ha maga egér-jelölt, vagy egy listázott egérrel azonos USB-eszközön van (azonos bus/vid/pid és sorozatszám/port), így a gép saját billentyűzete soha; (b) az azonosító horgonya az `[A-Za-z0-9._:-]` halmazon kívül `%XX` kódolású, a szerep csak `[A-Za-z0-9-]`; (c) nem USB-s `phys` esetén sorozatszám mellett is az `x` ág (a 9.2 formátum szerint); (d) a felderítés még nincs bekötve a `discover()`-be, a hot-plug `/dev/input` figyelés és a `FlatpakNoInput` állapot az E3-ban. Az E3 ekkor nem indult.
- 2026-12-05 19:59 — t146u, szó szerint: „igen”: az E2 nyitott kérdései (1)–(3) a megvalósítás szerint elfogadva, a helyükön rögzítve [DÖNTÉS, t146u] (3.5: billentyűzet-szerű node listázása; 9.2: `%XX` kódolás és szerep-karakterkészlet, nem-USB `x` ág sorozatszám mellett is); (4) a `discover()`/motor/GUI-bekötés, a hot-plug figyelés és a `FlatpakNoInput` az E3-ba kerül, amennyiben a terv oda sorolja; az E2 pusholható PR-ként a gazdához; az E3 indulhat. Mentve előtte: `MG7-EVDEV-TERV.v5-2026-12-05-1959.md`.
- 2026-12-05 20:05 — t147u (20:00), szó szerint: „csak akkor állj meg ha döntés kell egyébként haladj folyamatosan”: a fázisok megállás nélkül folytatódnak, mindegyik rakott PR-ként a gazdához (D17). E3 kész, pusholva, PR #31 (alap: e2; „Gazda” issue #29 frissítve) (ág: `cursor/gesture-mg7-evdev-e3`, mentve: `mg7-e3.bundle`). Commitok: `dc99adecd` (csomagolás: a 3.2 pontos udev-szabálya a `70-cfa4-surfaces.rules` végén és fejléc-sor; `--device=input` és `--require-version=1.15.6` mindkét Flatpak-jegyzékben, azonos finish-args; 6/1, 6/16), `21beac784` (`pointer_reader.rs`: olvasó szál `catch_unwind` alatt, 100 ms-os stop-tick, kódkapu: egér-node minden kód, billentyűzet-szerű node csak tanult kód, Learn alatt minden; átengedett lenyomás felengedése mindig átmegy; EOF/HUP/leállás minden tartott gombot felenged (AC-14); `raw` üres (D9); `PermissionDenied` → `NoPermission` állapot útmutatással, nem hurok (AC-16); `global_access`: `FlatpakNoInput`/`NoSysfs`/`Ok` (9.1, 6/17); `/dev/input` figyelés `DevWatch`-csal, a 2 s-os újraszkennelés marad (3.5)). Futások (debug): `cfa4-surface` 63/63 (7 új) + 2/2 `uinput`-őr, clippy `-D warnings`, `cargo xtask fmt-check`, `cargo xtask layers`, csomag-ellenőrző Python-tesztek 51 zöld, 1 kihagyva; naplók: `prepush/mg7-e3-*.log`. A dobozon nincs `udevadm`: a szabály szintaxisa gépileg itt nem ellenőrzött. A t146u (4) szerint: a motor-bekötés a terv szerint E4, a `discover()`-bekötés a Preferences-listával együtt E7 (a lista a GUI része); a hot-plug figyelés és a `FlatpakNoInput` az E3-ban.
- 2026-12-05 20:30 — E4 kész, pusholva, PR #32 (alap: e3; #29 frissítve) (ág: `cursor/gesture-mg7-evdev-e4`, mentve: `mg7-e4.bundle`). Commitok: `4d401adaf` (`PointerButton {device, code, down, at, read_lag_ns}` az olvasó saját üzenetfajtája, korlátos sor: legfeljebb 256 lenyomás, átengedett felengedés mindig marad; 6/7, D9, R2.4), `a6e61519d` (`gesture_evdev.rs`: tanult `PAIR_WINDOW` (9.3), eszközönkénti kapcsoló/tanult kódok/párok, időkorrelált kettőzés-szabály (9.4 M1), Wayland-tartaléktábla; `gesture_ui.rs`: `activate` művelet és fail-closed `window_active` (6/6), `evdev_button` külön motorfüggvény (6/7), Learn-párosítás mindkét sorrendben vagy csak-evdev gomb, Learn alatt 0 parancs (AC-09), Button Test mezők (6/9), additív `evdevPath` nézet), `d6035f18d` (`serve_surface.rs`: olvasó csak bekapcsolt, jelen lévő eszközre; semmi nincs figyelve/olvasva, ha nincs bekapcsolt eszköz (V-10); `/dev/input` figyelés + 2 s-os újraszkennelés; `global_access` kapu; `PermissionDenied` állapotként; MIDI/HID út, `rt.handle`, MIDI Learn érintetlen (AC-15)). Futások (debug): `cfa4-engine` lib 1188 zöld, 1 bukás (`export_tests::cineform_presets_export_and_read_back`, ugyanígy bukik az e3-on az E4 nélkül: `prepush/mg7-e4-cineform-baseline.log`), 3 kihagyva; új: `gesture_evdev` 4, `mg7_tests` 9 (AC-04/V-10, V-11, AC-09, 9.3 (1)–(8), 9.4 esetek, AC-05 S1 p95-őr); `cfa4-surface` 64 + 2, `cfa4-surface-model` 23, `cfa4-cli` bin 91 (1 új), Qt gesztus- és control-surface tesztek 57 zöld (offscreen), clippy `-D warnings`, `cargo xtask fmt-check`, `cargo xtask layers` zöld; naplók: `prepush/mg7-e4-*.log`. A terv által nem rögzített, a legóvatosabb változattal megoldott pontok: (a) a pár nélküli, tartalék nélküli („csak evdev”) gomb felismerő-kódja `0x1000_0000 | kód` (a Qt-gombjelzők `0x0800_0000`-nál véget érnek); (b) evdev-lenyomás csak aktív ablakban és élesített (`armed`) állapotban vagy Button Testben számít; Learn az `armed`-tól független; (c) a Qt `Left/Right/Middle` (1, 2, 4) soha nem pár (D8); (d) a Wayland-tartalék a `WAYLAND_DISPLAY`/`XDG_SESSION_TYPE` alapján; (e) a Button Test mezői csak az evdev-hez kötött válaszokban jelennek meg, a Qt-only gomb válasza változatlan; (f) az eszköz bekapcsolása és a tanult adatok még csak memóriában, belső függvénnyel (tárolás: E6, GUI-parancs és a Qt `activate` küldése: E7), ezért éles futásban az evdev-út ekkor még zárva marad.
- 2026-12-05 20:57 — E5 helyben kész (ág: `cursor/gesture-mg7-evdev-e5`, alap: e4, mentve: `mg7-e5.bundle`; mentve előtte: `MG7-EVDEV-TERV.v7-2026-12-05-e5.md`). Commitok: `115c09118` (`pointer_desktop.rs`, L5, csak olvasás: a 6/23 útvonal-sorrendje (`$HOST_XDG_CONFIG_HOME` Flatpakban, `$XDG_CONFIG_HOME` kívül, különben `$HOME/.config`; csak abszolút érték); egyszerű KConfig-olvasó új crate nélkül: `[Libinput][<vendor dec>][<product dec>][<név>]`, majd `[Libinput][Defaults][Pointer]` (ha nincs, `[Libinput][Defaults]`), majd a libinput alapértéke, a KWin v6.6.7 `applyDeviceConfig`/`defaultValue` szerint; hiányzó, olvashatatlan, 256 KiB-nál nagyobb, nem UTF-8 vagy bináris fájl: „ismeretlen”; GNOME `gsettings` háttérszálon, 2 s-os korláttal, legfeljebb 10 s-onként, csak Flatpakon kívül (6/15, 6/23); a V-14 1. szintje: `BTN_LEFT`+`BTN_RIGHT` `BTN_MIDDLE` nélkül → az emuláció be, nem állítható; 4 (c), 6/14), `cfd8ea078` (motor: `Hand` (a) kézi → (b) kalibráció → (c) asztal sorrend, váltás csak felengedett gombokkal (V-34), eltérés jelzése (`handConflict`), `hand: follow` → bal/jobb; `evdev_role`/`qt_role`: a Qt-út már logikai, az evdev-kód a cserén át, középső és oldalsó gomb soha nem cserélődik (V-33); kalibráló Learn: `BTN_LEFT/RIGHT` + Qt `Left/Right` pár, a Learnen kívül továbbra sem számítanak (D8), soha nem parancs, tanult kód vagy pár; V-14 3. szint: bal+jobb együtt (40 ms-on belül) → egy Qt `Middle` = aktív, Qt `Left`+`Right` = nem aktív; a primary+secondary rocker és kétgombos chord konkrét V-14 szöveget kap `middleEmulation` listával, ha egy csatlakoztatott eszközön aktív; `evdev_desktop`, `evdev_set_swap` csak motorfüggvény; 4, 6/14, AC-18 (1), V-30, V-34, V-36), `96244806e` (`serve_surface.rs`: minden pointer-szkenneléskor az asztali értékek a motorba, csak bekapcsolt eszköz mellett (V-10), additív (D13)). Futások (debug): `cfa4-surface` 73 (9 új) + 2/2 `uinput`-őr, `cfa4-surface-model` 23, `cfa4-engine` lib 1198 zöld, 1 ismert bukás (`export_tests::cineform_presets_export_and_read_back`), 3 kihagyva (10 új: `gesture_evdev` 6, `mg7_tests` 4), `cfa4-cli` bin 92 (1 új), Qt gesztus- és control-surface tesztek 57 zöld (offscreen), clippy `-D warnings`, `cargo xtask fmt-check`, `cargo xtask layers` zöld; naplók: `prepush/mg7-e5-*.log`. A terv által nem rögzített, viselkedést nem változtató, legóvatosabb megoldások: (a) a `kcminputrc` csak KDE-n, a `gsettings` csak GNOME-on fut (`XDG_CURRENT_DESKTOP`); (b) olvasható fájlban hiányzó kulcs: a libinput alapértéke (nem balkezes; középső-emuláció ki, ha van `BTN_MIDDLE`); ismeretlen bool-szó: „nincs beállítva”; (c) a V-14 szintjei közül bármelyik „be” → aktív (figyelmeztetés, nem tiltás); (d) a kalibrációs pár tűrése a pár-ablak + 50 ms (libinput `MIDDLEBUTTON_TIMEOUT`), legfeljebb 250 ms; egy Qt-lenyomás csak egyszer párosítható; (e) a V-34 az ismeretlen→ismert váltásra is érvényes (a lenyomott gomb felengedése után lép életbe); (f) a Button Testben az evdev bal/jobb/középső gomb továbbra sem jelenik meg (D8), a szerep-jelzés a kalibráló Learn válaszában és az `evdevPath` eszközadataiban van; (g) a figyelmeztetés szövege angol, mint a meglévőké (a magyar katalógus E7); (h) a kézi beállítás, a kalibráció és a tárolás még csak memóriában (GUI-parancs és tárolás: E6/E7). [MÉRÉSRE VÁR]: P8, P9, P15 (István gépén, E8). Az E6 és E7 nem indult: István döntésére vár (a régi egyeszközös `evdevRequested`/`evdevDevice` mezők vs. eszközönkénti `evdevDevices` oldalfájl és új eszközönkénti parancs).
- 2026-12-06 01:30 — t149u (01:28), két döntés a helyén rögzítve (mentve előtte: `MG7-EVDEV-TERV.v8-e6.md`): (1) 3.8 és T7: a régi `evdevRequested`/`evdevDevice` mezők csak olvashatók, mellettük új `evdevDevices` oldalfájl-mező és eszközönkénti `surface.gesture.evdevDevice` parancs; (2) 4. fejezet V-14: a konkrét figyelmeztetés a rockeren kívül az elsődleges+másodlagos akkordra is vonatkozik (az E5 szerint). E5 pusholva: PR #33 (alap: e4; #29 frissítve). Az E6 indul (ág: `cursor/gesture-mg7-evdev-e6`, alap: e5 `96244806e`); a terv repóbeli másolata ebben a változatban, az E3–E5 naplósorokkal együtt, az E6 első commitjába kerül.
- 2026-12-06 01:45 — E6 pusholva: PR #57 (alap: e5; #29 frissítve), commitok `edcabdf23` (terv, t149u a helyén), `7f878ab83` (motor: `active_device`, eszközprofil, `evdevDevices`, `surface.gesture.evdevDevice`, a régi mezők csak olvashatók), `a98f001db` (`serve_surface` `evdev_load`). Debug: `cfa4-engine --lib` 1205 zöld + az ismert cineform-bukás, gesztusszűrt 72/72, `cfa4-cli serve_surface` 12/12, Qt 57/57, clippy/fmt/layers zöld; mentés: `mg7-e6.bundle`. A terv által nem rögzített, a legóvatosabb változattal megoldott pontok: (a) az eszköz saját gesztusprofilja (kötések, sablonok, tükrözés) a gesztus-oldalfájl `evdevDevices` bejegyzésében él (`driver: "evdev-pointer"`), nem a szülő `DeviceSetting`-listában, mert a v1 profilíró (`surface_profile::save_all`) a gesztuskötéseket eldobja és betöltéskor felülírná (D13); a kiküldéskor a motor a `pointer:seat` bejegyzésbe helyettesíti; (b) saját profil nélküli eszköz → `pointer:seat` profil; a saját profil a seat gesztuskötéseit egészében helyettesíti; (c) a parancs a kézi cserét is állítja (`swap: auto|swaps|keeps`, 8.4/4 (a)); (d) a profil-export továbbra is csak a seat profilját viszi. Az E7 indul (ág: `cursor/gesture-mg7-evdev-e7`, alap: e6 `a98f001db`).

**Szabályok, amelyeket a dokumentum tart:** csak Qt6 számít (egui nincs); nincs új crate, nincs `unsafe`, nincs saját ioctl (D5); MIDI/HID viselkedés és a `PROTOCOL = 1` nem változik; minden lépés után megállás István igenjére (D1); az MG7 PR-ok a gazdához mennek (D17).

---

## 1. Az elfogadott döntések és hol oldja meg őket ez a dokumentum

| # | Döntés (István, 2026-12-05) | Megoldás helye |
|---|---|---|
| D1 | A fázis neve **MG7 – evdev-út**, lépések E0–E8, minden lépés után megállás | 2. fejezet |
| D2 | Saját udev-szabály, `uaccess` **csak** egér-node-ra (`ID_INPUT_MOUSE`), billentyűzetként bejelentett node-ra soha | 3.2 |
| D3 | A Terv 900. sora szerint; 8+ gombos, billentyű-interfészes, gamer egér támogatott | 3.2, 3.5 |
| D4 | Flatpak: `--device=input` | 3.3 |
| D5 | `std::fs::File` + `rustix`, új crate és `unsafe` nélkül; a `cargo xtask layers` rése bezárul | 3.4, 3.10 |
| D6 | A pozíció a Qt-ból jön | 3.4 |
| D8 | Az evdev csak extra (tanult) gombokat ad | 3.4, 3.6 |
| D9 | `raw` üres | 3.2, 3.6 |
| D10 | A Qt-másolat elnyelése evdev-es eszköznél | 3.6 |
| D11 | A Terv 8.4 (a)–(c) sorrendje, a `kcminputrc`/gsettings olvasással | 4 |
| D12 | `uinput`-os teszt engedélyezett (helyi, opcionális) | 3.11 |
| D13 | Additív változás a `serve_surface.rs` / `surface_runtime.rs` oldalon | 3.5, 3.7 |
| D14 | `reference-machine.md` 6.6.6 → 6.6.7 az E0-ban | 3.10 (kész az ágon) |
| D15 | A fizikai tesztek István gépén, lépésenként leírva | 5 |
| D16 | Az MG1 V-21 felmentése az MG7-re is | 2 (belépési feltételek) |
| D17 | MG7 PR-ok a gazdához (Ready for review + „Gazda: …” issue), nincs önbeolvasztás | 2 |

---

## 2. Lépésterv (E0–E8) — minden lépés után megállás István igenjére

Minden lépés külön ág és külön PR (vagy PR-sor), a Terv 802. sora és AGENTS.md R1.2 szerint. „Kész” csak a mainen lévő, zöld CI-jú állapot. A V-21 belépési feltételek felmentése (D16) az MG1-ben adott felmentés kiterjesztése; a PR-ok a gazdához mennek (D17), a szokásos „Ready for review” + „Gazda: #N (…)” issue folyamattal.

| Lépés | Tartalom | Kapu (mit kell zöldnek lennie, mielőtt megállok) |
|---|---|---|
| **E0** (ez) | ADR 0012 kiegészítés, `reference-machine.md` 6.6.7, ez a terv | dokumentum-ellenőrzés; a 6. fejezet döntései megvannak (t137u); a terv jóváhagyva (t144u) |
| **E1** | `xtask layers` L5-only lista (3.10) **az első kódcommit**; általános evdev-egér dekóder az L5-ben (`pointer_in.rs`): minden `EV_KEY` 0…0x2ff, autorepeat (`value == 2`) szűrés, vágott rekord, abszolút `CLOCK_MONOTONIC` bélyeg | bájtszintű tesztek (vágott, túlméretes, ellenséges bemenet); AC-08 C út, AC-12; `cargo xtask layers` zöld és negatív próbája |
| **E2** | Felderítés a sysfs-ből (3.5): `pointer_scan.rs`, hamis sysfs-fa tesztek; `DeviceId::evdev` additív konstruktor (T1) | AC-13, AC-11 (szintetikus két eszköz), AC-16 |
| **E3** | Olvasó szál, kapuk, `PermissionDenied`-ág; csomagolás: szabály + két Flatpak-jegyzék (3.2, 3.3) | AC-14, AC-16; a csomag-ellenőrző szkriptek zöldek |
| **E4** | Motorbekötés külön úton, ablak-aktív kapu, kettőzés-szabály (3.6, 3.7) | AC-04 (V-10, V-11), AC-09, AC-15; MIDI/HID tesztek változatlanul zöldek |
| **E5** | Kezesség evdev-en és V-14 (4. fejezet) | AC-18 (1), V-30, V-33, V-34, V-36 |
| **E6** | Eszközönkénti profil (3.8) | AC-11, GDR-18 |
| **E7** | Qt GUI: eszközlista, kapcsoló, Button Test jelzés, kalibráció, i18n (34 fájl, csak saját sorok), `qt-parity.md` | offscreen Qt-tesztek; hu-katalógus (ismert baseline bukás megjelölve) |
| **E8** | Validációs dokumentum, `deferred-physical-tests.md` és `hardware-parity.md` frissítése, István gépén futó eljárások (5. fejezet) | teljes `cargo xtask ci`, CI zöld |

---

## 3. A [HIÁNY] lista feloldása (F0 audit 7. fejezet) és T1–T11

### 3.1 [HIÁNY 1] A fázis neve és száma
**Megoldás:** **MG7 – evdev-út** (D1, István elfogadta). Az MG0 12. döntése szerint az evdev külön fázis a jogosultsági döntés után; az ADR 0012 kiegészítése ezt rögzíti. **[FORRÁS]** MG0 12. döntés, F0 audit 1.1.

### 3.2 [HIÁNY 2] Jogosultsági modell, pontos udev-szabály, billentyű-node, `raw` üres (D2, D3, D9; T4)

**Az osztályozás forrása.** Az udev `input_id` beépítője a kernel sysfs-képességeiből dönt: `ID_INPUT_MOUSE=1`, ha nem tablet/touchpad/joystick, van egérgomb (`BTN_MOUSE`…`BTN_JOYSTICK-1`), és van relatív koordináta vagy nincs abszolút (systemd `udev-builtin-input_id.c` 255–272. sor, 315. sor); `ID_INPUT_KEYBOARD=1`, ha a `capabilities/key` első szava `0xFFFFFFFE` bitjeit mind tartalmazza (366–367. sor). Ugyanez a fájl olvassa a `capabilities/ev|abs|rel|key` és a `properties` fájlt (400–410. sor). A szabály sorrendje: `60-input-id.rules` (`IMPORT{builtin}="input_id"`) fut előbb, a `uaccess` címkét a `73-seat-late.rules` dolgozza fel; a CFA4 szabályfájlja `70-` számú, tehát a kettő között fut. **[FORRÁS]** systemd `rules.d/60-input-id.rules` 5–6. sor, `70-uaccess.rules.in`; a 73-as feldolgozás a MG0-ban és ebben a körben ellenőrzött.

**A systemd saját szabálya.** `SUBSYSTEM=="input", ENV{ID_INPUT_JOYSTICK}=="?*", TAG+="uaccess"` (`70-uaccess.rules.in`, joysticks-sor). Egy gamer-egér, amelyet az udev joysticknek sorol, ezért már a saját szabályunk nélkül is olvasható; egér-node-nak (`ID_INPUT_MOUSE`) alapból nincs `uaccess`, az alapértelmezett jogosultság `root:input` (`SUBSYSTEM=="input", GROUP="input"`, `50-udev-default.rules`).

**A csomagolt szabály pontos szövege.** A meglévő `packaging/linux/70-cfa4-surfaces.rules` fájl végére kerül (E3):

```
# MG7 (evdev-egérút, CFA4-CONTROL-SURFACE-GESTURE-001). A bejelentkezett ülés olvashatja azokat az
# event-node-okat, amelyeket az udev egérnek sorol. Billentyűzetként bejelentett node nem kap jogot
# (egy gamer-egér billentyűzet-interfésze sem). Nem MODE="0666" és nem az input csoport.
SUBSYSTEM=="input", KERNEL=="event[0-9]*", ENV{ID_INPUT_MOUSE}=="1", ENV{ID_INPUT_KEYBOARD}!="1", TAG+="uaccess"
```

**[DÖNTÉS 6/1] A meglévő fájl bővítése új fájl helyett.** Új szabályfájl öt csomaglista-fájl módosítását kérné (`packaging/linux/package.sh`, `nfpm.yaml`, `scripts/release/deb-contents-check.sh`, `test_four_formats.py`, `verify_cfa4_packages.py`) és a `docs/licensing.md` sorát; a meglévő fájl mind az ötben szerepel, így a bővítés kisebb. A fájl fejléc-megjegyzése (ShuttlePRO) kiegészül az MG7-sorral.

**Mit nem ad a szabály [FORRÁS: fenti]:** billentyűzet-node-ot (`ID_INPUT_KEYBOARD=1`), amelyet az udev nem egérnek sorol; touchpadot és tabletet (nem `ID_INPUT_MOUSE`); nem-egér joystickot (azt a systemd saját szabálya kezeli, nem mi).

**[DÖNTÉS 6/2] A billentyű-interfészes node (D3, Terv 900. sor).** A CFA4 ilyen node-ot **nem engedélyez magától**, nem emel jogot és nem ír `/etc` alá. A GUI (E7) a node-ot „jogosultság kell, billentyűzetként jelentkezik” állapotban listázza, és megmutat egy eszköz-specifikus szabályt másolásra, kifejezett figyelmeztetéssel („ez az eszköz billentyűleütéseket is küldhet; a CFA4 csak a megtanult gombkódokat dolgozza fel, de a rendszer-jog az egész eszközre szól”). A szabály formája a meglévő fájl mintáját követi (`ATTRS{idVendor}` az `input` alrendszeren, `70-cfa4-surfaces.rules` 5. sor):

```
# /etc/udev/rules.d/71-cfa4-<vid>-<pid>.rules  (a felhasználó telepíti, rendszergazdaként)
SUBSYSTEM=="input", KERNEL=="event[0-9]*", ATTRS{idVendor}=="<vid>", ATTRS{idProduct}=="<pid>", ENV{ID_INPUT_KEYBOARD}=="1", TAG+="uaccess"
```

Még ezután is csak akkor olvas a CFA4, ha a felhasználó az eszközt külön bekapcsolta, és a billentyű-node-ról a dekóder minden **nem megtanult** kódot eldob, mielőtt bármi a memórián túlra kerülne. Ez alól egyetlen kivétel van: **Learn alatt** a dekódernek látnia kell a lenyomott kódot (különben nem lehet megtanulni); a Learn lezárultával csak a kiválasztott kód marad meg.

**[FORRÁS+DÖNTÉS D9, t134u] `raw` üres.** A mai `Queued.raw` a nyers HID-bájtokat viszi (`MAX_RAW`, `hid_in.rs`); az evdev-egér elemei `raw: vec![]`-val mennek, így sem a napló, sem a Button Test, sem fájl nem kap nyers egéreseményt (V-10, AC-16). Az olvasó **nem hív** `EVIOCGRAB`-ot (nincs ioctl, GDR-23): az asztal változatlanul megkapja az eseményeket.

**Nincs `input` csoport, nincs `MODE`, nincs `OWNER`.** Az `input` csoportba tartozás az összes billentyűzet olvasását is adná; ezt az ADR elveti.

### 3.3 [HIÁNY 2/b] Flatpak (D4)
`--device=input` kerül mindkét jegyzékbe (`io.github.ubuntuokos.cfa4.yml` és `.bundle.yml`; a két `finish-args` ma azonos, így marad). A Flatpak a jogot `--dev-bind /dev/input /dev/input`-ként adja (`flatpak-run.c` 552–557. sor), és a `/sys/bus`, `/sys/class`, `/sys/dev`, `/sys/devices` könyvtárakat a homokozó megosztja (`flatpak-run.c` 2348–2351. sor), tehát a sysfs-felderítés (3.5) a homokozóban is olvas. A bind-mount **nem** ad jogot a node-okra: ugyanaz a `uaccess`-ACL dönt a homokozóban is, mint kívül.
**Frissítve (t136u):** a `--device=input` pontos jelentését, a minimális Flatpak-verziót, a jegyzékekbe kerülő sorokat és a futásidejű észlelést a 9.1 pont rendezi; a `flatpak-run.c` 554. soros megjegyzés („raw and virtual input currently require --device=all”) a `/dev/uinput` és a `/dev/hidraw*` elvételére vonatkozik (Flatpak PR #5481), nem az `event*` node-okra. Az `eventN` olvasása a tényleges Flatpak-futásban a P9-cel igazolandó [MÉRÉSRE VÁR].
**Tesztelhető a dobozon (E3):** a két jegyzék `finish-args` azonossága és az `--device=input` jelenléte; a jegyzékek ma nem tiltják az `input` eszközt. **A hatás nem tesztelhető** a dobozon (nincs `/dev/input`).

### 3.4 [HIÁNY 3] Mozgás, pozíció, görgő, időalap (D6, D8)
- **Pozíció és mozgás:** a Qt-ból jön (a `surface.gesture.sample` `x`, `y`, `move`, `wheel`), az evdev relatív mozgását (`REL_X/Y`) a CFA4 nem használja; a görgő is a Qt-ból. **[FORRÁS]** F0 audit 2.3, D6.
- **Mit olvas az evdev:** csak `EV_KEY` eseményt (és a `SYN_REPORT`-ot a keretezéshez). Autorepeat (`value == 2`) eldobva, ahogy a mai `EvdevDecoder` (`hid_in.rs` `value != 2`). A kimenet `ControlId::Evdev { ev_type: 1, code }` + `down`; az `ev_type` és `code` a modellben már megvan, **modellváltozás nem kell**.
  - **[DÖNTÉS, t145u] `SYN_DROPPED` és túl hosszú keret.** `SYN_DROPPED` (a kernel kliens-puffere túlcsordult) vagy egy `MAX_FRAME`-nél (768 változás) hosszabb keret után a dekóder eldobja a folyó keretet, **minden lenyomott gombot felenged**, és a következő `SYN_REPORT`-ig (azzal együtt) minden rekordot figyelmen kívül hagy. Indok: a gombállapot visszaolvasása (`EVIOCGKEY`) ioctlt kérne, amit a D5 tilt; a felengedés megakadályozza a beragadt gombot (ugyanúgy, mint kihúzáskor, F0 spec §9.6). István, 2026-12-05 19:47 (t145u, „igen”).
- **Időalap:** a kernel `input_event.time` alapértelmezetten `CLOCK_REALTIME`: az `evdev_open` nullázott kliensstruktúrát foglal (`evdev.c` 468. sor, `kvzalloc`), a nulla `clk_type` pedig `INPUT_CLK_REAL` (`include/linux/input.h` 38–43. sor); az óra átállítása `EVIOCSCLOCKID`-et, azaz ioctlt kérne, amit a D5 tilt. **Ezért az esemény idejét az olvasó figyelmen kívül hagyja**, és olvasáskor bélyegez: **[DÖNTÉS 6/3]** `rustix::time::clock_gettime(ClockId::Monotonic)` nanoszekundumban. Ez ugyanaz az óra, mint amit a Qt-oldal használ (`time.monotonic_ns()`; CPython `Python/pytime.c` 1202. sor: `CLOCK_MONOTONIC`), így az evdev- és a Qt-minta időben összevethető (kettőzés, kalibráció).
  - A mai `HidReader` **nem** ezt teszi: relatív időt bélyegez (`Instant`, `started.elapsed()`, `hid_in.rs` 281–285. sor). A HID viselkedése ezért **nem változik**; az új olvasó saját bélyegzőt kap.
  - Függőség: a `rustix` `time` feature-ét a `cfa4-surface` nem kapcsolja be ma (`crates/surface/Cargo.toml` 19. sor: `std, event, fs`); más crate-ek igen (`av1`, `render`: `std, time`). A feature-bekapcsolás nem hoz új crate-et vagy verziót (a lockfile `rustix 1.1.6` már megvan). **[DÖNTÉS 6/3]** A `time` feature bekapcsolása engedélyezett: a D5 „nincs új függőség” szövegét szó szerint véve ez egy feature-változás, de nem új crate és nem új verzió.
  - **Frissítve (t136u):** a kernel→olvasás késés `EVIOCSCLOCKID` nélkül is **becsülhető**, mert a rekordban lévő idő alapértelmezetten `CLOCK_REALTIME` (a 9.5 pont: forrás, számítás, érvényességi korlát). A rekord idejét ezért nem dobjuk el, hanem az olvasáskor vett `REALTIME` és `MONOTONIC` órával a `MONOTONIC` időre vetítjük; érvénytelen becslésnél az olvasási bélyeg marad. A becslés nem kapuérték, csak jelentett adat.

### 3.5 [HIÁNY 4] Eszköz-felderítés sysfs-ből, kernel-ABI hivatkozásokkal (E2; D3)
**A kernel ABI-forrás ténye.** A Linux `v6.12` fában **nincs** `Documentation/ABI/testing/sysfs-class-input` (a GitHub-könyvtárlista csak `sysfs-driver-input-*` fájlokat mutat, 404 a keresett fájlra). A `capabilities` attribútumcsoport ezért a kernel-forrásból és a felhasználói oldali olvasóból igazolt:
- `drivers/input/input.c` (`v6.12`): `INPUT_DEV_CAP_ATTR` makró (1574–1585. sor) `S_IRUGO` (világ által olvasható) attribútumot hoz létre az `ev`, `key`, `rel`, `abs`, `msc`, `led`, `snd`, `ff`, `sw` bitmaszkokhoz; az attribútumcsoport neve `capabilities` (1611. sor); a `properties` ugyanígy (1461. sor); az `id/` attribútumok `INPUT_DEV_ID_ATTR` (1518. sor).
- **Formátum** (`input_print_bitmap`, 1545–1572. sor; `input_bits_to_string`, 1037–1066. sor): a szavak **legmagasabb szó elöl**, szóközzel elválasztva, `%lx` formátumban, **nullára nem kitöltve**; a vezető nulla szavak elmaradnak; üres maszk egyetlen `0`. A szó szélessége az olvasó folyamat `unsigned long`-ja (64 bites folyamatnál 64 bit; 32 bites folyamat 64 bites kernelen 32 bites szavakat kap, `in_compat_syscall`).
- `Documentation/input/input.rst` (a sysfs és az evdev-node viszonya), a systemd `input_id` ugyanezeket a fájlokat olvassa (3.2).

**Az olvasási szabály [DÖNTÉS 6/4, a fenti formátumból]:** tokenekre bontás szóközök mentén; a **jobb szélső token a 0. szó**; az `i`-edik szó `j`-edik bitje a `i × usize::BITS + j` kód. Egy kód akkor megvan, ha a bit 1. Pl. `BTN_LEFT` = 0x110 = 272 → 64 bites szavaknál a 4. szó 16. bitje. A `key` fájl legfeljebb `BITS_TO_LONGS(KEY_MAX = 0x2ff)` = 12 tokent ad 64 bites szavakkal (`input-event-codes.h` 811. sor). Hibás token (nem hexa, túl sok token): az eszköz „nem értelmezhető”, nem hiba és nem pánik.

**Mi kerül a felderítésbe (E2, `pointer_scan.rs`).** A `/sys/class/input/eventN/device/` alatt (az `eventN/device` a node-ot tartalmazó `inputM` eszköz): `name`, `phys`, `uniq`, `id/bustype`, `id/vendor`, `id/product`, `id/version`, `capabilities/ev|key|rel`, `properties`. Egy node **jelölt**, ha `EV_KEY` (bit 1) és `EV_REL` (bit 2) van, `REL_X` és `REL_Y` (bit 0, 1) van, és van legalább egy bit a `0x110…0x11f` (`BTN_MOUSE`…`BTN_JOYSTICK-1`) sávban. Ez az udev egér-feltételének (3.2) szűkebb tükre (az udev `has_rel_coordinates` = `EV_REL` és `REL_X` és `REL_Y`, `input_id.c` 200. sor; az udev az abszolút tengely nélküli, csak gombos eszközt is egérnek veszi, a CFA4 jelölt-feltétele ezt nem: az ilyen node a P3 szerint az udev szabályával még kap jogot, de a CFA4 nem listázza). **[DÖNTÉS 6/4]** A CFA4 a saját számítását végzi, és **nem olvassa az udev-adatbázist** (`/run/udev/data`), mert annak formátuma nem stabil felület.
**Billentyű-interfész jelzése:** ha a `key` 0. szavának bitjei 1…31 mind 1-ek (az udev `0xFFFFFFFE` próbájának tükre), vagy a node nem egér-jelölt, de van `EV_KEY` — „billentyűzetként jelentkezik”, a 3.2 szerinti külön engedélyállapotba kerül. 8+ gombos egér: a `key` maszk kódlistája adja a gombokat, kódmegkötés nélkül (AC-13); a `0x120` fölötti (joydev-jellegű) kódok is. Ha az udev az egeret joysticknak sorolja, a node ettől még jelölt marad a CFA4 felderítésében (a systemd saját szabálya adja a jogot, 3.2).
**[DÖNTÉS, t146u] Melyik billentyűzet-szerű node listázódik.** Billentyűzet-szerű node (a fenti próba szerint) csak akkor kerül a felderítés listájára, ha maga egér-jelölt, vagy egy listázott egérrel azonos USB-eszközön van (azonos `bus`/`vid`/`pid` és azonos sorozatszám vagy port); a gép saját billentyűzete, bekapcsoló-gombja és más nem-egér eszköze így soha nem listázódik (V-10, AC-16). István, 2026-12-05 19:59 (t146u, „igen”).
**Azonosító [DÖNTÉS 6/5, T1; részletezve a 9.2 pontban]:** `DeviceId::evdev(&DeviceKey)` → `evdev:<bus>:<vid>:<pid>:<s|p>:<soros vagy port>:i<interfész>:<szerep>`, a `DeviceId::hid` mintájára (`surface-model/src/lib.rs` 33–35. sor). Ez az L1 modell **additív** bővítése (T1; a döntés megvan, t137u). Az E2 megálló a megvalósítást vizsgálja. A `phys` nem elég önmagában (egy USB-interfészen több input-eszköz osztozik rajta), ezért a kulcs a sysfs-ből származtatott azonosítókat és a `phys` interfész-részét együtt használja; a `phys` önmagában csak tipp. A forrásokból igazolt és a valódi gépen még igazolandó rész szétválasztása: 9.2.
**Hot-plug (E2/E3):** a mai `DevWatch` az `/dev`-et figyeli (nem rekurzív; `hid_watch.rs`), az `/dev/input` alkönyvtárat külön `DevWatch::open("/dev/input")` figyeli; a 2 másodperces újraszkennelés a háló (a mai minta, kései `uaccess`-ACL esetén is). Ha az `/dev/input` még nincs, a 2 másodperces szkennelés marad.
**Jogosultság-ág (AC-16):** `File::open` → `PermissionDenied`: „nincs jog” állapot, útmutatással (3.2), nem hiba és nem hurok.

### 3.6 [HIÁNY 5, 6] Ablak-aktív jel, kettőzés-szabály, Button Test (D10; V-10, V-11; T9)
**Ablak-aktív jel [DÖNTÉS 6/6, additív].** A mai `armed` nem ablak-aktivitás; a Qt csak a `WindowDeactivate`-nél küld `op:"focus"`-t (`gesture_hud.py` 296–297. sor). Az additív bővítés: a `surface.gesture.sample` új `op:"activate"` művelete (a Qt `WindowActivate`/alkalmazás-aktív váltásnál és induláskor küldi); a meglévő `focus` marad a „elvesztette” jel. A motor `window_active` állapota **alapból hamis** (fail-closed), `activate` állítja igazra, `focus` hamisra és közben a mai `focus`-viselkedést (összes tartott gomb felenged, parancs nélkül) futtatja. Az evdev-gomb csak `window_active == true` mellett juthat a felismerőhöz; hamis állapotban eldobódik (0 parancs), a Learn alatt 0 parancs marad (a mai szabály). A Qt-folyamat megszűnésekor a szolgáltatás állapota nullázódik (a mai viselkedés). A `sample` spec (`gesture_ui.rs` 281. sor) `op` felsorolása egy elemmel bővül; MG4–MG6 Qt-viselkedés nem változik, mert a Qt-út eleve csak az ablakban küld mintát.
**Útvonal a motorba [DÖNTÉS 6/7, T2/D13].** Az L5 olvasó a sávra külön üzenetfajtát tesz (`Pointer { device, code, down, at }`), amelyet a `serve_surface.rs` **nem** a szülő `rt.handle`-jére és Learn-jére küld (az átvinné az evdev-gombot a szülő kötéspályájára, megkerülve a V-10-et), hanem egy új, additív motorfüggvényre (`GestureUi::evdev_button`). A szülő `Router`/`State` további ága additív, a MIDI/ShuttlePRO tesztek változatlanul zöldek maradnak (AC-15).
**A kettőzés-szabály tartalma (V-11) [DÖNTÉS 6/8].**
1. Egy gomb egy forrásból számít: ha egy evdev-bekapcsolt, csatlakozott eszköz tanult gombjához tartozik Qt-páros `q`, akkor a Qt-ról érkező `press/release q` a gesztusmotor számára **csak pozíciót és környezetet (widget) frissít**, gombállapotot nem; a gombállapotot az evdev adja. A Qt-esemény a GUI-nak szabályosan megy tovább (a CFA4 a Qt eseményt nem fogyasztja el).
2. **Páros keletkezése:** a gomb tanulásakor az evdev-lenyomás `c` után `PAIR_WINDOW` időn belül érkező, azonos állapotú Qt-lenyomás `q` párt ad `(c → q)`. Ha nem érkezik Qt-lenyomás (a KWin elnyelte, vagy más ok), a gomb „csak evdev”, nincs kettőzés. Ha a Qt-lenyomás előbb érkezik, mint az evdev (a bélyegek a közös `CLOCK_MONOTONIC`-on összevethetők, 3.4), a páros szintén létrejön.
3. **Tartalék leképezés** Waylandon, ha a tanuláskor nem volt Qt-lenyomás: a Qt Wayland-gombtáblája: `0x110…0x11f` → `Left`, `Right`, `Middle`, `ExtraButton1…13` (MG0 133–134. és 243. sor; KWin `mousebuttons.cpp` 14–47. sor). X11-en és a táblán kívüli kódoknál tartalék nincs, csak a tanult páros. **A párosítási ablak (`PAIR_WINDOW`) nem fix 50 ms:** az alapérték 50 ms, de a Learn közben mért Qt–evdev időeltérésből eszközönként, korlátok között tanulódik (9.3 pont).
4. **Belső korlát, nyíltan (pontosítva t136u):** a Qt Waylandon forrás szerint nem tud eszközt azonosítani (9.4 pont: Qt 6.10.2/6.11.0/6.12.0 `qwaylandinputdevice.cpp`, `qwaylandwindow.cpp` 1246. sor). Ezért a kettőzés-elnyelés **időkorrelált**, nem táblázat-alapú: egy Qt-lenyomás `q` csak akkor másolat, ha egy evdev-bekapcsolt eszköz `(c → q)` párosú gombja a tanult ablakon belül lenyomódott (9.4 pont, M1). A megmaradó korlát: ha két egér **ugyanabban az ablakban** nyomja ugyanazt a Qt-kódot, a Qt-oldali nem különböztethető meg; a GUI (E7) figyelmeztet, ha két csatlakozott egér ugyanazt a páros-kódot használná.
**Button Test jelzés [DÖNTÉS 6/9, additív mezők].** A mai válasz `button: {name, role, code, pressed}` és `buttons: [...]` (`gesture_ui.rs`, a Button Test tesztjei). Új mezők: `path` (`"qt"`/`"evdev"`), `device` (a `DeviceId`), `evdevCode` és `evdevName` (a kernel `BTN_*` neve a `0x110…0x11f` tartományra, más kódra a hexa szám), `pairedQt` (a páros Qt-kód vagy `null`), `duplicate` (`"absorbed"` ha a Qt-másolatot elnyelte a szabály, `"none"` ha nincs másolat, `"unpaired"` ha az evdev-gombnak nincs Qt-párja), **`deltaMs`** (a Qt- és az evdev-lenyomás becsült eltérése, előjeles, 9.3 pont) és **`readLagMs`** (a 9.5 szerinti olvasási késés becslése, vagy `null` ha érvénytelen). Nyers bájt nincs benne (D9).

### 3.7 [HIÁNY 5/b] Szülőmodell és szülőfájlok (T1, T2, D13)
Additív, a szülő viselkedése nem változik: (a) `DeviceId::evdev` konstruktor az L1 modellben (T1); (b) új lane-üzenetfajta és egy additív ág a `serve_surface.rs`-ben (T2); (c) `ControlId::Evdev`, `SurfaceProtocol::Pointer` és a `PROTOCOL = 1` változatlan. Minden más a gesztusmotorban (`gesture_ui.rs`, `gesture_runtime.rs`), amely az MG-sorozat saját fájlja.

### 3.8 [HIÁNY 7] Eszközönkénti profil és `DeviceSetting` (E6; T7)
A gesztusmotor ma egyetlen `pointer:seat` eszközt használ, mert a Qt nem azonosítja az eszközt. **[DÖNTÉS 6/10]** Az evdev-úton a felismerő marad egy darab (a pozíció egy Qt-mutatóból jön), de a **kötéstábla, a tükrözés és a tanult gombok az eszköz szerint választódnak**: a motor a lenyomáskor rögzíti az `active_device`-ot (az evdev-gomb eszköze; Qt-only gombnál `pointer:seat`), és a gesztus végéig annak a `DeviceSetting`-jét használja (`bindings`, `gestures`, `mirror_ergonomic` — a mező már minden eszközön létezik). A `driver` mező értéke `"evdev-pointer"`. Az evdev-specifikus kiegészítők (eszközönkénti bekapcsolás, tanult kódok, Qt-párok) **[DÖNTÉS 6/10, T7]** a gesztus oldalfájlban (`gesture-ui.json`, additív `evdevDevices` szakasz, `DeviceId` kulccsal) élnek, nem a szülő `DeviceSetting` szerkezetében; a profilséma v1 `additionalProperties:false`, ezért ez a szakasz a gesztus saját v2 profilséma-bővítése (MG0 12.1/4). Két szintetikus eszköz külön profillal: AC-11 tesztje (E6). **[DÖNTÉS, t149u]** A régi, egyeszközös `evdevRequested`/`evdevDevice` beállítómezők **csak olvashatóként** maradnak meg a kompatibilitás miatt (a régi oldalfájlból betöltődnek, a nézetben és a mentésben változatlanul megjelennek, a `surface.gesture.configure` már nem írja őket); mellettük új, eszközönkénti `evdevDevices` oldalfájl-mező és új, eszközönkénti be-/kikapcsoló parancs (`surface.gesture.evdevDevice`) kerül a motorba. István, 2026-12-06 01:28 (t149u, szó szerint: „a régi mezők csak olvashatóként maradjanak meg, és az új evdevDevices mező meg az eszközönkénti parancs ezek mellé kerüljön”).

### 3.9 [HIÁNY 8] AC-05 evdev-mérési pont
**[FORRÁS]** F0 műszaki spec 214–215. sor: „motoroldali feldolgozás (L5 időbélyeg → `surfaceAction` kiírása) p95 ≤ 10 ms a referenciagépen”; a szülő M1–M10 szerint az L5 időbélyegtől a `surfaceAction`-ig a p95 ott sem mért.
**[DÖNTÉS 6/11] Az evdev-út mérése:**
- **Kezdőpont:** az L5 olvasó bélyege az olvasás visszatérése után (3.4). **Végpont:** a motor `surfaceAction` kiírása a felengedésre.
- **CI-védőkorlát (szintetikus, dobozon is fut):** az MG6 `mg6_release_to_surface_action_p95_stays_within_the_bound` mintájára (400 kör, `eprintln!` medián/p95/max, `assert p95 ≤ 10 ms`) egy `mg7_evdev_release_to_surface_action_p95_stays_within_the_bound` teszt: az evdev-felengedés rekordja a lane-ről a motorfüggvénybe, az időmérés a bemenet átadásától a visszaadott `surfaceAction`-ig. A szám **szintetikus**, a dobozé, nem referenciagépes.
- **Referenciagép:** ugyanez a release-teszt István gépén (5. fejezet P11).
- **Frissítve (t136u):** a kernel→olvasás szakasz **becsülhető**, de nem kapu; az AC-05 három külön állítása (S1 kapu, S2 becslés, S3 amit nem állítunk) a 9.5 pontban van. **Nem mérhető, és nem is állítom:** az egér→kernel-időbélyeg szakasz (eszköz, USB-lekérdezés, URB-lezárás), és a kernel által adott időbélyeg pontossága olyan meghajtónál, amely maga állít időbélyeget (`input_set_timestamp`).

### 3.10 [HIÁNY 9, 10] Referenciagép (D14) és a `xtask layers` rés (D5; T6, T10)
**Referenciagép.** Az ágon kész: `docs/development/reference-machine.md` 16. sor „KDE Plasma 6.6.7” (a Frameworks 6.24.0 változatlan, a forrás nem mondja mást), a fejlécben „Frissítve: 2026-12-05”. **[FORRÁS]** Terv 1.1, 13. sor (István közlése, 2026-11-23); MG0 12.1/11. A KWin v6.6.7 forrása elérhető és a `kcminputrc` csoport- és kulcsnevei (`LeftHanded`, `MiddleButtonEmulation`) a v6.6.6 és a v6.6.7 között azonosak (`device.cpp` 249. és 256. sor, `connection.cpp` 716. sor). A régebbi dokumentumok (HID-értékelés, F0 spec, RENDER-audit) 6.6.6-ot írnak: ezek az adott dátum állapotát rögzítik, nem írom át őket; az igazságforrás a `reference-machine.md`.
**Nem mért marad:** a Wayland-gombok és a 8+ gombos egér viselkedése a 6.6.7-en; ezek az 5. fejezet eljárásai.

**`cargo xtask layers`.** A mai kód csak a `UI_ONLY` listát védi (`xtask/src/main.rs` 224. sor; az ellenőrzés a 272. sorban `l < 5 && UI_ONLY.contains(..)`); az ADR 0012 „Következmények” szövege az `alsa`, `alsa-sys`, `evdev`, `udev`, `inotify` tiltását L5 alá ígéri, de ez nincs bekötve. **Ellenőrzés most (main 5502b5796, `cargo metadata --no-deps`):** az `alsa`-t kizárólag a `cfa4-surface` (L5) és a `cfa4-tcsync-io` (L5) deklarálja; `evdev`, `udev`, `inotify`, `libudev-sys`, `alsa-sys` közvetlen függőségként **egy crate-nél sem** szerepel, L5 alatt egyiknél sem. Tehát az új lista a mai fán **nem ad hamis riasztást**.
**A módosítás (E1, az első kódcommit; a döntés megvan, 6/12, t137u; E0 csak dokumentum, ezért itt nincs megírva):**
```rust
/// Eszköz-I/O crate-ek: csak az L5 (surface, tcsync-io) használhatja (ADR 0012, MG7 D5).
const L5_ONLY: &[&str] = &["alsa", "alsa-sys", "evdev", "udev", "inotify", "libudev-sys"];
// ... a UI_ONLY-ellenőrzés mellett, ugyanabban a ciklusban:
if l < 5 && L5_ONLY.contains(&dep.name.as_str()) { /* ugyanolyan hibaüzenet, mint a UI_ONLY-é */ }
```
Negatív próba az E1-ben: ideiglenes `evdev = "0"` függőség egy L3 crate-ben → a `cargo xtask layers` megbukik (a próba a dobozon fut, nem kerül commitba). **[DÖNTÉS 6/12]** A döntés megvan (t137u); az E1 megálló a megvalósítást (a lista és a negatív próba) vizsgálja.

### 3.11 [HIÁNY 11] `uinput`-os teszt szándéka (D12; T11)
**Összeolvasás.** A Terv 884. sora: „`uinput`-os teszt csak helyben, opcionálisan, nem kötelező CI-kapu”; a 932., 982. sor és a GDR-23 (1027. sor) a **terméktől** tiltja az `uinput`-os eseménykeltést és a grabot. István D12 döntése: a helyi teszt engedélyezett. **[DÖNTÉS 6/13]** A kettő így fér össze: a termékkód (`crates/*/src`, `apps/*/src`) sosem használ `uinput`-ot (GDR-23 érvényben marad), a teszt-segéd csak `tests/`/`scripts/` alatt él. Egy olcsó CI-védőkorlát (E1): teszt, amely megbukik, ha az `uinput` szó termékforrásban megjelenik. A Terv 932./982./1027. sorához a jóváhagyott terv `docs/plans/` alá kerülésekor egy pontosító mondat került („kivétel: helyi, opcionális tesztsegéd, D12”): a mondat tartalma döntés (t137u); a terv jóváhagyása t144u, a `docs/plans/` alá helyezés az E0-ban.
**Hogyan [DÖNTÉS 6/13].** A virtuális egér létrehozása ioctl-okat kér, a Rust-kód pedig nem hívhat ioctlt `unsafe` nélkül; ezért a segéd **Python** (`fcntl.ioctl`, `struct`; csak a szabványos könyvtár), `python/tests/uinput_mouse.py`, és csak akkor fut, ha `CFA4_UINPUT=1` és a `/dev/uinput` írható, különben kihagyja a tesztet. Az olvasó oldala egy `#[ignore]`-os Rust-integrációs teszt, amely a segéd által létrehozott node-ot az L5 olvasóval olvassa (`CFA4_UINPUT_NODE`). **A pontos ioctl-értékeket, a struktúra-elrendezést és az eljárás sorrendjét a 9.7 pont adja, a Linux `v6.12` fejlécekből levezetve és lefordítva.** **Hol futhat:** István gépén, ha a `/dev/uinput` létezik és írható (`ls -l /dev/uinput`; a systemd `70-uaccess.rules.in` **nem** tartalmaz `uinput`-sort, így ez gépfüggő; P12 eljárás). Flatpakban sem: a `--device=input` nem adja a `/dev/uinput`-ot (9.1). **A dobozon nem futhat:** nincs `/dev/uinput`, nincs `/dev/input` (a doboz 2026-12-05-i vizsgálata). **GitHub CI-ről nem állítok semmit:** a `ci-linux.yml` nem említi az `uinput`-ot, a Terv 884. sora szerint a futókon az írási jog „nem igazolt”; hogy ott van-e, csak egy külön próbafuttatással dönthető el, amit nem futtatok, hacsak István nem kéri. A virtuális eszköz ráadásul a `uaccess` szabályunkat sem biztosan kapja (a seat-címkézése nem igazolt): a teszt `PermissionDenied`-nál kihagy, nem bukik.

### 3.12 T1–T11 összefoglaló

| # | Tétel | Feloldás | Döntés / megálló |
|---|---|---|---|
| T1 | Szülőmodell | Csak `DeviceId::evdev` additív konstruktor; `ControlId::Evdev`, `PROTOCOL = 1`, `SurfaceProtocol` változatlan (3.5, 3.7) | döntés megvan (6/5, t137u); az E2 megálló a megvalósítást vizsgálja |
| T2 | Szülő HID/MIDI | Külön lane-fajta, additív ág a `serve_surface.rs`-ben; tesztek változatlanok (3.6) | D13 megadta; az E4 megálló a megvalósítást vizsgálja |
| T3 | Dekóder | Új `pointer_in.rs`; a Contour `EvdevDecoder` változatlan; `raw` üres (3.2) | nem |
| T4 | Csomagolás | Meglévő szabályfájl bővítése + `--device=input` (3.2, 3.3) | döntés megvan (6/1, t137u) |
| T5 | Új függőség | Nincs új crate; a `rustix` `time` feature bekapcsolása (3.4) | döntés megvan (6/3, t137u) |
| T6 | Rétegellenőrzés | `L5_ONLY` lista, ellenőrizve, nincs hamis riasztás (3.10) | döntés megvan (6/12, t137u); az E1 megálló a megvalósítást vizsgálja |
| T7 | Profilséma | Additív `evdevDevices` szakasz a gesztus-oldalfájlban (3.8) | döntés megvan (6/10, t137u; a régi mezők csak olvashatók, új eszközönkénti parancs: [DÖNTÉS, t149u]); az E6 megálló a megvalósítást vizsgálja |
| T8 | Qt GUI | E7: eszközlista, kapcsoló, figyelmeztetés, Button Test, i18n csak saját sorok | az E7 megálló a megvalósítást vizsgálja |
| T9 | Új termékviselkedés | Ablak-aktív kapu, Learn-kalibráció, billentyű-node engedély (3.2, 3.6, 4) | a 6. fejezet döntései megvannak (t137u); a vonatkozó megállók a megvalósítást vizsgálják |
| T10 | `reference-machine.md` | Kész az ágon (3.10) | D14 megadta |
| T11 | `uinput` | Helyi, opcionális, Python-segéddel; termék nem használja (3.11) | döntés megvan (6/13, t137u; D12); a pontosító mondat a terv jóváhagyása (t144u) után, a `docs/plans/` alá kerüléskor bekerült |

---

## 4. Kezesség evdev-en és V-14 (D11; Terv 8.4; GDR-21; V-30…V-38)

**Sorrend (D11, a Terv 8.4 (a)–(c)):** (a) kézi beállítás eszközönként (a felhasználó mondja meg, hogy a bal/jobb fel van-e cserélve); (b) Learn-kalibráció: a felhasználó megnyomja az elsődleges gombot, és a motor összeveti az evdev `BTN_LEFT`/`BTN_RIGHT` és a Qt `Left`/`Right` párját; (c) az asztal beállításának olvasása.
- **A (b) pontnál az evdev `BTN_LEFT/RIGHT/MIDDLE` csak a kalibráló Learn alatt olvasott (D8):** parancsot nem indít, a bal/jobb/középső szerep a futás közben a Qt-útról jön. A váltás csak felengedett gombokkal történik (V-34).
- **(c) KDE [FORRÁS]:** a `~/.config/kcminputrc` `[Libinput][<vendor decimal>][<product decimal>][<név>]` csoportjának `LeftHanded` és `MiddleButtonEmulation` kulcsa (`kwin v6.6.7 connection.cpp` 716. sor; `device.cpp` 249., 256. sor; ugyanazok a v6.6.6-ban). Alapértelmezésként a KWin a `[Libinput][Defaults]` csoportot (azon belül a `Pointer` alcsoportot egérnél) adja át a `Device`-nak (`connection.cpp` 701–713. sor); ezek hiányában végül a libinput alapértéke: `evdev_left_handed_get_default` (libinput `src/evdev.c` 732. sor); a középső-emuláció alapból csak akkor **be**, ha az eszköznek van `BTN_LEFT` és `BTN_RIGHT` de **nincs** `BTN_MIDDLE`, és ekkor nem is állítható; ha van `BTN_MIDDLE`, alapból **ki** és állítható (`evdev-fallback.c` 1884–1899. sor, `evdev-middle-button.c` 676–711. sor). A libinput megjegyzése szerint a `BTN_MIDDLE` bit „egereken akkor is be van állítva, ha a gomb nincs meg”: csak a **hiánya** jelent valamit. A vendor és a product **tízes számrendszerben** van a csoportnévben (`QString::number`), a név a libinput eszköznév, amelyről feltételezem, hogy megegyezik az evdev/sysfs `name` értékével (**[MÉRÉSRE VÁR]**, P8: a `kreadconfig6` a `libinput list-devices` nevével próbálja). Olvasás: a CFA4 a kcminputrc-t egy egyszerű INI-olvasóval (új crate nélkül) olvassa; a **hely** a 9.6 pont szerint: Flatpakon kívül `$XDG_CONFIG_HOME/kcminputrc`, ennek híján `$HOME/.config/kcminputrc`; Flatpakban a homokozó `XDG_CONFIG_HOME`-ja az alkalmazás saját könyvtára (`flatpak-context.c` 4167. sor), ezért a **gazdagép** fájlja `$HOST_XDG_CONFIG_HOME/kcminputrc` (ha be van állítva, 4173–4174. sor), különben `$HOME/.config/kcminputrc`; a jegyzékek `--filesystem=home` jogától új jog nem kell. Ha a fájl nem olvasható, az eredmény „ismeretlen”, és a (b) kalibráció dönt.
- **GNOME [DÖNTÉS 6/15, legjobb erőfeszítés]:** `/usr/bin/gsettings get org.gnome.desktop.peripherals.mouse left-handed` a Flatpakon kívül; a homokozóban „ismeretlen”. A referenciagép KDE, GNOME nem követelmény.
- **V-14 középsőgomb-emuláció [DÖNTÉS 6/14; István: „megoldható”].** A libinput középső-emulációja a bal+jobb nyomást középső gombbá vonja össze és a két eredeti eseményt elnyeli (a MG0 7.3 szerint); a döntés a kompozitoré, nem a CFA4-é. Az észlelés három szinten: (1) a sysfs `capabilities/key` `BTN_MIDDLE` bitje (0x112): ha **hiányzik** és van bal+jobb, az emuláció be van kapcsolva és nem állítható (libinput `evdev-fallback.c` 1884–1899. sor); ha **megvan**, ebből az emuláció állapota nem következik, mert a bit a libinput szerint a hiányzó gombnál is lehet 1; (2) a `kcminputrc` `MiddleButtonEmulation` kulcsa, ha olvasható; (3) **kalibráló próba** a Learnben: „nyomd meg egyszerre a bal és jobb gombot”: az evdev a nyers bal és jobb eseményt látja, a Qt egyetlen `Middle`-t (a kalibráló Learn alatt az evdev L/R olvasása a D8 szerint megengedett, parancs nélkül). Ha a két jel eltér, az eszközön az emuláció **aktív**: a `comboWarnings` V-14 figyelmeztetése (`gesture_ui.rs`, `combo_warning`) konkrétabb szöveget kap („ennél az egérnél a középső-emuláció aktív: a bal+jobb rocker és kétgombos kombináció a rendszer szerint középső kattintás; kapcsold ki a Rendszerbeállítások ▸ Egér alatt, vagy használj extra gombot”). **[DÖNTÉS, t149u]** A konkrét figyelmeztetés hatóköre a billegtetés (rocker) mellett az elsődleges+másodlagos **akkordra** (a bal és jobb gomb együttes lenyomása) is kiterjed, ahogy az E5 megvalósította (István, 2026-12-06 01:28, t149u: „a figyelmeztetést a bal és jobb gomb együttes lenyomására, vagyis az akkordra is kiterjesztettem, nem csak a billegtetésre”). A kombináció nem tiltódik (a mai szabály: a figyelmeztetés nem tiltás). Ez az észlelés és a jelzés **megoldott a tervben**; hogy mindez a valódi egéren így viselkedik-e, az 5. fejezet P8 eljárása dönti el [MÉRÉSRE VÁR].

---

## 5. Fizikai tesztek István gépén (D15) — lépésenkénti eljárások

A referenciagép: Ubuntu Studio 26.04, KDE Plasma 6.6.7, Wayland (`reference-machine.md`). **A „Mért” oszlopot István tölti ki; én nem írok oda számot, amit nem mértem.** A tesztek az E8-ban futnak, a megfelelő lépés (E2–E7) kész állapotú ágán; az alábbi eljárások a kódtól függetlenül is használhatók a gép felmérésére (P0–P3).

| # | Teszt | Lépések (parancsok) | Elvárt | Mért |
|---|---|---|---|---|
| P0 | Alap | `plasmashell --version`; `echo $XDG_SESSION_TYPE`; `uname -r` | „plasmashell 6.6.7”, `wayland`, `7.0.0-43-generic` (reference-machine.md) | |
| P0b | Verziók rögzítése (9.8) | `flatpak --version`; `udevadm --version`; `libinput --version`; `kwin_wayland --version`; `kreadconfig6 --version`; `.venv/bin/python -c "import PySide6; from PySide6.QtCore import qVersion; print(PySide6.__version__, qVersion())"`; `uname -r`; `bwrap --version` (ha van) | A kimenetek bekerülnek az E8 validációs dokumentumba; eltérés a 9.8 táblától → a hivatkozott sorok újraellenőrzése | |
| P1 | Eszközök és azonosítók (9.2) | `cat /proc/bus/input/devices` (nem kell jogosultság); minden node-ra jegyezd fel az `I:` (Bus, Vendor, Product, Version), `N: Name`, `P: Phys`, `U: Uniq`, `H: Handlers` (eventN) sorokat; `ls -l /dev/input/by-id/`; majd: (a) húzd ki és dugd vissza **ugyanabba a portba**, (b) dugd **másik portba**, (c) ha van, egy **második azonos típusú** egeret; ismételd a felvételt | `Phys` = `usb-<busz>-<útvonal>/input<N>` (hid-core.c 1404–1409. sor szerint); `Uniq` az USB-sorozatszám vagy üres; a gamer-egér több node-ja közös `Phys`-on osztozhat, a `Name` utótagja (Mouse, Keyboard, Consumer Control…) különbözteti meg; (a) után ugyanaz az azonosító; (b) után soros számmal ugyanaz, anélkül új | |
| P2 | Képességek sysfs-ből | `cat /sys/class/input/eventN/device/capabilities/key` és `…/rel`, `…/ev` az egér node-ján | `key`: szóközzel elválasztott hexa szavak, legmagasabb elöl; a 0x110-es bitek (a 4. szó alsó bitjei) az egérgombokat mutatják; `rel`: `3`-nál több bit, ha görgős | |
| P3 | udev-osztályozás | `udevadm info -q property -n /dev/input/eventN \| grep -E 'ID_INPUT|TAGS|ID_SEAT'` minden node-ra | Az egér-node: `ID_INPUT_MOUSE=1`; a billentyű-interfész: `ID_INPUT_KEYBOARD=1`, `ID_INPUT_MOUSE` nincs | |
| P4 | A szabály hatása (E3) | `sudo cp packaging/linux/70-cfa4-surfaces.rules /etc/udev/rules.d/`; `sudo udevadm control --reload`; `sudo udevadm trigger --subsystem-match=input --action=change`; `getfacl /dev/input/eventN` az egér- és a billentyű-node-ra; `udevadm info … \| grep TAGS` | Az egér-node: `user:<te>:rw-` ACL és `uaccess` címke; a billentyű-interfész node-on **nincs** ACL | |
| P5 | Jog nélkül/jóggal (E3) | A szabály eltávolítása után `udevadm trigger` és `cat /dev/input/eventN > /dev/null` majd a szabállyal újra | Szabály nélkül „Permission denied”; szabállyal olvasható; a CFA4 „nincs jog” állapotot mutat útmutatással | |
| P6 | Billentyű-interfész (E3, D3) | A GUI-ban a billentyű-interfészes node „jogosultság kell” állapotú; telepítsd a GUI által mutatott szabályt; kapcsold be az eszközt | Figyelmeztetés látszik; bekapcsolás után csak a megtanult gomb számít; a naplóban nincs nyers esemény | |
| P7 | Kettőzés és páros (E4; 9.3, 9.4) | Egér evdev-bekapcsolva; minden tanult extra gombot nyomj meg **legalább 20-szor** a Button Testben; jegyezd fel az egyes lenyomások `deltaMs` és `readLagMs` értékét (min, medián, p95, max); majd egy **második egér** (nincs evdev-bekapcsolva) ugyanazon Qt-kódú gombját is nyomd 20-szor | Az evdev-egér gombján `path: evdev`, `pairedQt` kitöltve, `duplicate: absorbed`; a `deltaMs` p95 ≪ a tanult ablak; a tanult ablak a 20–120 ms korlátok közt; a második egér gombja **nem** nyelődik el, ha nincs az ablakon belül evdev-lenyomás | |
| P8 | V-14 és kezesség (E5) | `libinput list-devices` (`sudo`); `kreadconfig6 --file kcminputrc --group Libinput --group <vendor dec> --group <product dec> --group "<név>" --key MiddleButtonEmulation` és `--key LeftHanded` (a `printf "%d" 0x<vid>` adja a tízes számot); Rendszerbeállítások ▸ Egér: balkezes és középső-emuláció be/ki; Learn-kalibráció | A CFA4 észlelése egyezik a `libinput list-devices` és a `kcminputrc` állapotával; az elsődleges/másodlagos szerep a kapcsoló szerint cserélődik | |
| P9 | Flatpak (E3; 9.1, 9.6) | `flatpak --version`; `flatpak info --show-permissions io.github.ubuntuokos.cfa4`; `flatpak run --command=sh io.github.ubuntuokos.cfa4` majd benne: `ls -ld /dev/input; ls /dev/input`; `cat /sys/class/input/event<N>/device/name`; `head -c 24 /dev/input/event<N> | xxd` (mozgasd az egeret); `echo $HOME $XDG_CONFIG_HOME $HOST_XDG_CONFIG_HOME`; `ls -l $HOME/.config/kcminputrc`; `cat /.flatpak-info`; majd `flatpak override --user --nodevice=input io.github.ubuntuokos.cfa4` és a GUI futtatása | `/dev/input` és a node-ok látszanak, az olvasás működik (a `flatpak-run.c` 554. sori megjegyzés ezzel `event*`-re nem érvényes); a sysfs látszik; `XDG_CONFIG_HOME` az alkalmazás könyvtára; a gazdagép `kcminputrc` a `$HOME/.config` alatt olvasható; az override után a GUI „FlatpakNoInput” állapotot és a `flatpak override --user --device=input …` útmutatást mutatja | |
| P10 | Lecsatlakozás (E3, AC-14) | Gesztus közben az egér kihúzása, visszadugása | Nincs beragadt gomb, nem fut parancs, a következő kattintás a megszokott | |
| P11 | AC-05 (E8) | `cargo test -p cfa4-engine --release --lib mg7_evdev_release_to_surface_action -- --nocapture` | p95 ≤ 10 ms (a `eprintln!` sorból); a szám a gépé | |
| P12 | `uinput` (E8, D12; 9.7) | `ls -l /dev/uinput`; `lsmod \| grep uinput` (ha nincs modul, saját döntésed: `sudo modprobe uinput`); ha nem írható, `sudo setfacl -m u:$USER:rw /dev/uinput` (ideiglenes); `CFA4_UINPUT=1 .venv/bin/pytest python/tests/test_uinput_pointer.py` | A teszt lefut; írási jog nélkül kihagy; a segéd a 9.7 szerinti értékekkel hozza létre az eszközt (`UI_GET_VERSION` ≥ 5) | |
| P13 | Több gomb (E8) | 8+ gombos egér minden gombját megtanítani | Minden gomb külön kódot kap (a kódlista a sysfs-ből jön), a `0x120` fölötti is | |
| P14 | Ablak-aktív kapu (E4) | Gomb nyomása CFA4 ablakon kívül, majd belül | Kívül 0 parancs; belül fut | |
| P15 | kcminputrc olvasás (E5; 9.6) | Flatpakon kívül és belül: `ls -l $HOME/.config/kcminputrc`; a Rendszerbeállítások ▸ Egér balkezes be/ki állítása után a CFA4 újraolvasása (az olvasás a változás után a következő felderítéskor) | Mindkét környezetben ugyanaz a `LeftHanded` érték; ha a KWin a fájlt cserével írja át, a CFA4 az új tartalmat látja | |
| P16 | Olvasási késés (E8; 9.5) | A Button Test `readLagMs` értékei 100 lenyomásra, majd a gép órájának ntp-lépése nélkül (ne állítsd az időt) | A `readLagMs` nem negatív és jellemzően ≪ 10 ms; érvénytelen minták száma 0 | |

---

## 6. Döntések

A 6. fejezet 1–25. tételét István a t137u-ban elfogadta (2026-12-05 17:57, Europe/Budapest, szó szerint: „6. javaslataidat elfogadom”). Ez a javaslatok elfogadása, nem a terv jóváhagyása (t141u); a tervet István a t144u-ban hagyta jóvá (2026-12-05 18:11).

1. **[DÖNTÉS 6/1, t137u]** A meglévő `70-cfa4-surfaces.rules` bővítése új szabályfájl helyett (3.2).
2. **[DÖNTÉS 6/2, t137u]** A billentyű-interfészes node kezelése: GUI-ban jelzés + másolható, eszköz-specifikus szabály, a CFA4 nem emel jogot (3.2).
3. **[DÖNTÉS 6/3, t137u]** Abszolút `CLOCK_MONOTONIC` bélyeg `rustix` `time` feature-rel (3.4; T5).
4. **[DÖNTÉS 6/4, t137u]** Sysfs-alapú felderítés, az udev-adatbázis nélkül; a jelölt-feltétel és a billentyű-interfész próbája (3.5).
5. **[DÖNTÉS 6/5, t137u]** `DeviceId::evdev` additív konstruktor az L1 modellben (3.5; T1).
6. **[DÖNTÉS 6/6, t137u]** A `surface.gesture.sample` `activate` művelete, fail-closed ablak-aktív állapot (3.6).
7. **[DÖNTÉS 6/7, t137u]** Külön lane-üzenetfajta és `GestureUi::evdev_button`, nem a szülő `rt.handle`-je (3.6; T2).
8. **[DÖNTÉS 6/8, t137u]** A kettőzés-szabály: Learn-páros, Wayland-tartalék tábla, `PAIR_WINDOW` alapértéke 50 ms, a belső korlát vállalása (3.6; **a 19. és 20. tétel módosítja**: tanult ablak, időkorrelált elnyelés).
9. **[DÖNTÉS 6/9, t137u]** A Button Test additív mezői (3.6).
10. **[DÖNTÉS 6/10, t137u]** `active_device` választás és az evdev-specifikus beállítások a gesztus-oldalfájlban (3.8; T7).
11. **[DÖNTÉS 6/11, t137u]** AC-05 mérési pont: az olvasási bélyeg → `surfaceAction`, szintetikus CI-korlát + referenciagépes ugyanaz a teszt (3.9).
12. **[DÖNTÉS 6/12, t137u]** `L5_ONLY` lista az E1 első commitjában (3.10).
13. **[DÖNTÉS 6/13, t137u]** `uinput`: Python-segéd, `CFA4_UINPUT=1`-hez kötve; a termékforrásban tiltó teszt; a terv 932./982./1027. soráról pontosító mondat (3.11).
14. **[DÖNTÉS 6/14, t137u]** V-14: háromszintű észlelés és konkrétabb figyelmeztetés (4).
15. **[DÖNTÉS 6/15, t137u]** GNOME `gsettings` legjobb erőfeszítésként (4).

*16–25. a t136u hiánypótlásból; a 8. tételt a 19. és a 20. pontosítja. Mind a 25 tétel döntés (t137u).*

16. **[DÖNTÉS 6/16, t137u]** `--device=input` és `--require-version=1.15.6` mindkét Flatpak-jegyzékben, azonos `finish-args`-szal (9.1).
17. **[DÖNTÉS 6/17, t137u]** A futásidejű hozzáférés-állapotok (`FlatpakNoInput`, `NoPermission`, `NoSysfs`, `Ok`) és útmutató-szövegeik (9.1).
18. **[DÖNTÉS 6/18, t137u]** A `DeviceKey` személyazonosság, az azonosító-formátum és az R1–R6 újraillesztési szabályok; automatikus átvétel csak azonos azonosítónál, minden más csak felhasználói megerősítéssel (9.2).
19. **[DÖNTÉS 6/19, t137u]** Tanult `PAIR_WINDOW`: `w = clamp(2·p95(|d|) + 5 ms, 20 ms, 120 ms)`, legalább 8 mintával, 250 ms fölötti kiugró eldobva, eszközönként tárolva (9.3).
20. **[DÖNTÉS 6/20, t137u]** Időkorrelált kettőzés-elnyelés a táblázat-alapú helyett: a Qt-lenyomás legfeljebb `w` ideig vár (9.4, M1).
21. **[DÖNTÉS 6/21, t137u]** Az esemény `MONOTONIC` idejének becslése az olvasáskor vett `REALTIME` és `MONOTONIC` órából, érvényességi korláttal; a `rustix` `time` feature `Realtime` órája (a 3. tétel keretében, nincs más függőség-változás) (9.5).
22. **[DÖNTÉS 6/22, t137u]** Az AC-05 három állítása: S1 kapu, S2 becslés, S3 nem állított (9.5).
23. **[DÖNTÉS 6/23, t137u]** kcminputrc-olvasás Flatpakban `$HOST_XDG_CONFIG_HOME`/`$HOME/.config` alól, új `--filesystem` nélkül; GNOME-beállítás Flatpakban nincs (nincs dconf-engedély) (9.6).
24. **[DÖNTÉS 6/24, t137u]** A `uinput` segéd pontos értékei és sorrendje (9.7).
25. **[DÖNTÉS 6/25, t137u]** A forrás-verzióhoz kötés és a P0b verzió-rögzítő lépés (9.8).

---

## 7. Ami még valóban fizikai futást kér (t136u után)

Minden korábbi „nem tölthető ki” tétel kapott forrásból igazolt vagy döntéses feloldást (9. fejezet, [DÖNTÉS 6/16]–[DÖNTÉS 6/25]). Ami ezután is csak István gépén dönthető el, az **nem hiány a tervben**, hanem mérés; ezeket nem állítom késznek:

- **P9:** az `event*` olvasása `--device=input` mellett valódi Flatpak-futásban; a gazdagép `kcminputrc` olvashatósága a homokozóban.
- **P1:** a `Phys`/`Uniq` viselkedése a referenciagép egerein (több interfész, ugyanaz a port, másik port, soros szám nélkül/vel); nem-USB (Bluetooth) eszköz `phys`/`uniq` értéke (forrást nem vizsgáltam).
- **P7:** a `deltaMs` eloszlása a valódi Qt-ben/KWin-ben; a tanult ablak korlátai (20/120 ms) megfelelőek-e; a második egér ugyanazzal a Qt-kóddal.
- **P8:** a libinput eszköznév és a `kcminputrc` csoportnév egyezése; a V-14 észlelés valódi egéren.
- **P16:** az `readLagMs` valódi eloszlása.
- **P12:** a `uinput` segéd futása (a dobozon és a CI-n nem).
- **P0b:** a verziók rögzítése, mert a hivatkozott sorszámok a 9.8 szerinti források állapotára vonatkoznak.
- **Határ, amit nem lehet feloldani:** a Qt Waylandon nem azonosít eszközt (forrás: 9.4); két egér, ugyanaz a Qt-kód, ugyanabban az ablakban. Vállalt, figyelmeztetéssel kezelt.
- **Határ:** az egér→kernel-időbélyeg szakasz nem mérhető ioctl nélkül sem (9.5, S3).
- **Fizikai mérések** (P0–P16): a dobozon nincs egér, `/dev/input`, `/dev/uinput` és KDE-ülés; ezek nem pótolhatók szintetikus eredménnyel, és nem „kész”-ek.

## 8. Források

- Linux `v6.12`: `drivers/input/input.c`, `drivers/input/evdev.c`, `include/linux/input.h`, `include/uapi/linux/input.h`, `include/uapi/linux/input-event-codes.h`, `Documentation/input/input.rst`, `Documentation/input/event-codes.rst` (<https://github.com/torvalds/linux/tree/v6.12>); a `Documentation/ABI/testing/sysfs-class-input` fájl ebben a tagben nincs.
- systemd: `src/udev/udev-builtin-input_id.c`, `rules.d/60-input-id.rules`, `rules.d/70-uaccess.rules.in`, `rules.d/50-udev-default.rules.in` (<https://github.com/systemd/systemd>).
- Flatpak: `common/flatpak-run.c`, `common/flatpak-context.c`, `doc/flatpak-run.xml` (<https://github.com/flatpak/flatpak>). A forrásokat a lekérdezés napján (2026-12-05) az említett repók főágáról kaptam, kivéve ahol tag szerepel (Linux `v6.12`, KWin `v6.6.7`/`v6.6.6`, CPython `3.13`); a referenciagépen futó Flatpak-, systemd- és libinput-verzió nem ismert, ezért a hivatkozott sorszámok főági állapotot jelentenek.
- KWin `v6.6.7` és `v6.6.6`: `src/backends/libinput/connection.cpp`, `device.cpp`; `src/mousebuttons.cpp` (<https://invent.kde.org/plasma/kwin>). KConfig `kreadconfig6` (`--group` ismételhető): <https://invent.kde.org/frameworks/kconfig>.
- libinput: `src/evdev.c`, `src/evdev-fallback.c`, `src/evdev-middle-button.c`, a `doc/user/tools.rst` dokumentum (<https://gitlab.freedesktop.org/libinput/libinput>).
- CPython `Python/pytime.c` (1202. sor: `CLOCK_MONOTONIC`).
- t136u kiegészítés: Flatpak `NEWS`, PR #5481, `doc/flatpak-build-finish.xml`, `doc/flatpak-metadata.xml`; Linux `v6.12` `include/linux/usb.h`, `drivers/hid/usbhid/hid-core.c`, `drivers/hid/hid-input.c`, `include/uapi/linux/uinput.h`, `include/uapi/asm-generic/ioctl.h`, `drivers/input/misc/uinput.c`; qtbase `v6.10.2`/`v6.11.0`/`v6.12.0` (9.4); `man7.org` `clock_gettime(2)`. A letöltött másolatok: `/workspace/evdev-audit/src2/`.
- Repó (`origin/main` 5502b5796): `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`, `docs/audit/CFA4-CONTROL-SURFACE-GESTURE-001-MG0.md`, `docs/plans/CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC.md`, `crates/surface/src/{hid_in.rs,hid_watch.rs}`, `crates/surface-model/src/lib.rs`, `crates/engine/src/gesture_ui.rs`, `python/cfa4_qt/gesture_hud.py`, `xtask/src/main.rs`, `packaging/linux/70-cfa4-surfaces.rules`, `packaging/linux/flatpak/*.yml`, `docs/development/{reference-machine.md,deferred-physical-tests.md}`.

---

## 9. Hiánypótlás, 2026-12-05 17:40 (István t136u: „pótold az összes hiányt”)

Ez a fejezet az E0 jelentés „Ami nem tölthető ki” nyolc tételét zárja. Minden tételnél: **[FORRÁS]** (hivatkozással), **[DÖNTÉS 6/N]** (a 6. fejezet 16–25. tétele, t137u), **[MÉRÉSRE VÁR]** (a P-lépés neve).

### 9.1 Flatpak `--device=input` és `--device=all`

**[FORRÁS]**
- A `--device=input` a Flatpak **1.15.6**-ban jelent meg (kiadva 2023-11-14): „Add --device=input, for access to evdev devices in /dev/input (#5481)” (`flatpak/flatpak` `NEWS`, „Changes in 1.15.6”, Features).
- A PR #5481 leírása: az új jog a gazdagép `/dev/input` könyvtárát teszi láthatóvá; eredetileg a `/dev/uinput`-ot és a `/dev/hidraw*`-ot is kezelte, de ezt **kivették** (<https://github.com/flatpak/flatpak/pull/5481>, API: `repos/flatpak/flatpak/issues/5481`).
- A megvalósítás: ha a `devices` tartalmazza az `input`-ot, és a `/dev/input` könyvtár létezik, a sandbox `--dev-bind /dev/input /dev/input` kapcsolót kap; a naplósor: „Allowing input device access. Note: raw and virtual input currently require --device=all” (`common/flatpak-run.c` 552–557. sor). Vagyis a **teljes könyvtár** látszik (`event*` és minden más, ami a gazdagépen a `/dev/input` alatt van), az `uinput` és a `hidraw` **nem**.
- Az ismert eszköznevek: `dri`, `all`, `kvm`, `shm`, `input`, `usb` (`common/flatpak-context.c` 73–80. sor); ismeretlen eszköznévre hiba: „Unknown device type %s, valid types are: %s” (1353–1361. sor).
- Feltételes jogok (`--device-if=…`, `has-input-device`) a **1.17.0**-ban (kiadva 2025-11-03) jelentek meg (`NEWS`, „Changes in 1.17.0”), tehát az 1.15.6 és az 1.17.0 közötti Flatpakon nem használhatók.
- A `--require-version=MAJOR.MINOR.MICRO` build-finish kapcsoló: „Require this version or later of flatpak to install/update to this build” (`doc/flatpak-build-finish.xml` 101–106. sor).

**Következtetések.**
- A `--device=input` az `event*` olvasásához **elvileg elég** (a könyvtár kötve van; a jogot továbbra is a gazdagép ACL-je adja). A `/dev/uinput` és a `/dev/hidraw*` nem lesz elérhető: ezért a `uinput`-os teszt (3.11) csak a gazdagépen futhat, és a Contour hidraw-útja a Flatpakban ettől nem változik.
- A `--device=all` **nem kell** és nem kerül a jegyzékbe (D4); ha a P9 valamiért mégis azt mutatná, hogy az `event*` nem olvasható, az a Flatpak-hiba külön döntés István részéről, és csak felhasználói felülbírálás (`flatpak override --user --device=all …`) lehetne, a jegyzékbe soha.
- Az `input` ismeretlen az 1.15.6-nál régebbi Flatpaknak; hogy a régi Flatpak ilyenkor telepítéskor vagy futtatáskor hibázik-e, nem vizsgáltam (a mai forrás futtatáskor hibát ad, 1353–1361. sor). **[DÖNTÉS 6/16]** Mindkét jegyzék `finish-args`-ába (azonos sorrenddel, a `--device=dri` mellé):
  ```
  - --device=input
  - --require-version=1.15.6
  ```
  A `--require-version` miatt az 1.15.6-nál régebbi Flatpak a telepítést/frissítést utasítja el, ahelyett hogy futáskor hibázna. **Ára:** ilyen Flatpakkal a build nem telepíthető. A döntés: **(A)** a fenti két sor. Elvetett változatok: (B) nincs sor a jegyzékben, a hozzáférés felhasználói felülbírálás (ez a D4-et nem teljesíti); (C) feltételes jog (`--device-if`): 1.17.0 vagy újabb Flatpak kell, tehát szigorúbb. A `packaging/linux/test_dcp_validation.py` 47–50. sora a `finish-args`-ot reguláris kifejezéssel olvassa, és nem tiltja a két sort; a „két jegyzék azonos” szabály (a `bundle.yml` 12. sora) megmarad.

**Futásidejű észlelés [DÖNTÉS 6/17].** A csatlakozó felderítés (3.5) a sysfs-ből dolgozik (a Flatpak a `/sys/bus`, `/sys/class`, `/sys/dev`, `/sys/devices` könyvtárakat megosztja, `flatpak-run.c` 2348–2351. sor), ezért a hozzáférés hiánya a node megnyitásánál derül ki. Állapotok:

| Állapot | Feltétel | Útmutató a GUI-ban |
|---|---|---|
| `FlatpakNoInput` | a `/.flatpak-info` fájl létezik (Flatpak-futás; `flatpak-run.c` 1705–1707. sor, `doc/flatpak-metadata.xml` 51. sor), és a `/dev/input` nem könyvtár | „A Flatpak nem adott hozzáférést a beviteli eszközökhöz: `flatpak override --user --device=input io.github.ubuntuokos.cfa4` (Flatpak 1.15.6 vagy újabb kell).” |
| `NoPermission` | `File::open` → `PermissionDenied` | a 3.2 szerinti útmutató (udev-szabály / ACL) |
| `NoSysfs` | a `/sys/class/input` nem olvasható vagy nincs | „Az eszközlista nem érhető el.” |
| `Ok` | megnyitható | – |

Az állapot eszközönként és globálisan is jelenik meg (a `FlatpakNoInput` globális). A `/.flatpak-info` tartalmát nem elemezzük (nem szükséges); a döntés a fájl létezésén és a `/dev/input` meglétén alapul.
**[MÉRÉSRE VÁR]** P9: `flatpak info --show-permissions`, `ls /dev/input` a sandboxban, tényleges olvasás, az override utáni állapot.

### 9.2 Eszköz-azonosság: `phys`, `uniq`, interfész-csomópontok

**[FORRÁS] (Linux v6.12)**
- `phys`: USB HID-eszköznél `usb_make_path()` + `"/input"` + az interfész száma (`drivers/hid/usbhid/hid-core.c` 1404–1409. sor); a `usb_make_path` „stabil eszközútvonalat” ad: a leírás szerint fizikai buszcímeket tükröz, és addig marad ugyanaz, amíg a rendszert fizikailag át nem kábelezik (`include/linux/usb.h` 929–941. sor); formátuma `usb-<busz neve>-<devpath>` (953–958. sor). Tehát `phys` = `usb-<busz>-<port-útvonal>/input<bInterfaceNumber>`.
- `uniq`: az USB-eszköz `iSerialNumber` szövege, vagy üres, ha nincs (`hid-core.c` 1411–1412. sor).
- A HID-réteg minden input-eszköznek ugyanazt a `hid->phys`-t és `hid->uniq`-t adja (`drivers/hid/hid-input.c` 2074–2075. sor), az `id` mezőket a HID-eszközből (2076–2079. sor), a **nevet** pedig az alkalmazás-gyűjtemény szerinti utótaggal képzi: Keyboard, Keypad, Mouse, Stylus, Pen, Touchscreen, Touchpad, System Control, Consumer Control, Wireless Radio Control, System Multi Axis (2000–2060. sor). Következmény: **egy USB-interfész több input-eszköze azonos `phys`-on és `uniq`-on osztozik, és csak a név utótagja különbözteti meg őket**.
- A sysfs és a /proc kimutatja: `phys`, `uniq` attribútum (`drivers/input/input.c` 1334. sor), `P: Phys=` a `/proc/bus/input/devices`-ban (1167. sor), `PHYS=` az uevent-ben (1726–1727. sor); az `id/bustype|vendor|product|version` attribútumok `INPUT_DEV_ID_ATTR` (1518. sor).

**[DÖNTÉS 6/18].** Az azonosítást a `phys` **nem** elegendő egyedül, ezért a sysfs-ből származtatott `DeviceKey`:

| Mező | Forrás | Szerep |
|---|---|---|
| `bus`, `vendor`, `product` | `id/bustype`, `id/vendor`, `id/product` (hex, 4 jegy) | kulcs |
| `serial` | `uniq`, ha nem üres | kulcs (ha van) |
| `port` | a `phys` a `usb-` utótagtól a `/input` előtti részig (pl. `0000:00:14.0-2.1`), csak ha a `phys` `usb-…/input<N>` alakú | kulcs, ha nincs `serial` |
| `ifn` | a `phys` végi `/input<N>` száma | kulcs |
| `role` | a név utótagja a fenti listából (kisbetűs, szóköz helyett `-`); ha nincs ilyen utótag, a teljes név ékezet- és írásjel-mentesített kisbetűs alakja | kulcs |
| `version`, `name`, `phys`, `uniq` | sysfs | megjelenítés és tipp, **nem** kulcs |

**Azonosító-formátum:** `evdev:<bus>:<vid>:<pid>:<s|p>:<serial vagy port>:i<ifn>:<role>`, ahol `s` = sorozatszám alapú, `p` = port alapú. Nem USB-s (nem `usb-…` alakú `phys`) eszköznél: `evdev:<bus>:<vid>:<pid>:x:<phys, szűrt>:i0:<role>`. Az `eventN` szám **soha nem** része a kulcsnak (hot-plugnál változik). **[MÉRÉSRE VÁR]** a nem-USB (Bluetooth, PS/2, virtuális) `phys`/`uniq` tartalma: a forrást nem vizsgáltam, a `x` ág ezért csak tartalék.
**[DÖNTÉS, t146u] Kódolás és nem-USB eszköz.** (a) Az azonosító horgonya (sorozatszám, port vagy `phys`) az `[A-Za-z0-9._:-]` halmazon kívüli minden bájtot `%XX` alakban ír, a szerep csak `[A-Za-z0-9-]` karaktert tart meg; így két különböző kulcs soha nem ad azonos azonosítót (a szerepben nincs `:`, az azonosító jobbról visszaolvasható). (b) Nem USB-s (nem `usb-…/input<N>` alakú) `phys` esetén a fenti `x` ág érvényes akkor is, ha van sorozatszám (`uniq`); a sorozatszám nem nyer, az azonos azonosítójú második node az R5 szerint `#2` utótagot kap. István, 2026-12-05 19:59 (t146u, „igen”).

**Újraillesztési szabályok hot-plugnál (felderítésnél és a 2 másodperces szkennelésnél).** Minden jelölt node kulcsát kiszámoljuk, és a mentett eszközökkel hasonlítjuk össze:
1. **R1** Azonos azonosító → ugyanaz az eszköz; a mentett beállítások (bekapcsolás, tanult gombok, párosok) visszaállnak. (A bekapcsolást a felhasználó korábban kifejezetten kérte erre az azonosítóra; V-10 nem sérül.)
2. **R2** Sorozatszámos eszköz másik portban: az azonosító `s` alakú, ezért azonos → R1 (a port nem része).
3. **R3** Sorozatszám nélküli eszköz másik portban: új azonosító → **új eszköz, kikapcsolva**. Ha pontosan egy lecsatlakozott mentett eszköz azonos `bus/vid/pid/ifn/role` négyest ad, a GUI felajánlja: „Ugyanez az eszköz másik porton? [Átvesz]”. **Automatikus átvétel nincs** (V-10: csak a felhasználó által kiválasztott node olvasható).
4. **R4** Két azonos, sorozatszám nélküli egér különböző portokon: a port különbözteti meg őket; a portok felcserélése az azonosítókat is felcseréli (vállalt korlát, a kernel `usb_make_path` szemantikájából).
5. **R5** Ugyanaz az azonosító egyszerre kétszer: a második `#2` utótagot kap, kikapcsolva.
6. **R6** Lecsatlakozás: az olvasó leáll, a tartott gombok szintetikusan felengedődnek (AC-14); az eszköz „lecsatlakozott” állapotban marad a listán, a beállításaival.
**Tesztek (E2, dobozon):** hamis sysfs-fa: gamer-egér három node-dal (Mouse, Keyboard, Consumer Control) azonos `phys`-on → három különböző azonosító; ugyanaz a port → ugyanaz az azonosító; másik port sorozatszámmal → ugyanaz; másik port sorozatszám nélkül → új azonosító és az R3-felajánlás; eseményszám-csere (`event5` → `event9`) → ugyanaz az azonosító; hibás/üres `phys` → a `x` ág, pánik nélkül. **[MÉRÉSRE VÁR]** P1 a valódi egereken.

### 9.3 `PAIR_WINDOW`: tanult, eszközönkénti, korlátos

**[DÖNTÉS 6/19].** Az 50 ms csak a kezdőérték.
- **Mért mennyiség:** minden párosított lenyomásnál `d = t_qt − t_ev`, ahol `t_qt` a Qt-szűrő `time.monotonic_ns()` bélyege (`gesture_hud.py`, a `tNs` mező), `t_ev` az evdev-lenyomás **becsült** `MONOTONIC` ideje (9.5; érvénytelen becslésnél az olvasási bélyeg). A két érték ugyanazon az órán van (3.4: CPython `pytime.c` 1202. sor, `CLOCK_MONOTONIC`). `d` előjeles: pozitív, ha a Qt később jön.
- **Minták:** csak `|d| ≤ 250 ms` számít párnak; ennél nagyobb eltérés nem pár (eldobva, nem számolva). Eszközönként a **legutóbbi 64** minta él.
- **Ablak:** ha legalább **8** minta van: `w = clamp(2·p95(|d|) + 5 ms, 20 ms, 120 ms)`, a p95 a legközelebbi rangú módszerrel (`rang = ceil(0,95·n)`). 8-nál kevesebb mintánál `w = 50 ms`.
- **Tárolás:** a gesztus oldalfájl eszközönkénti `evdevDevices` bejegyzésében: `pairWindowMs`, `pairSamples` (a 64 minta ms-ban), így újraindítás után is megvan; újratanítás (Learn) a mintákat nem törli, csak bővíti.
- **Használat:** a kettőzés-szabály (3.6) `|t_qt − t_ev| ≤ w` feltétele. A Button Test `deltaMs` mezője mutatja az utolsó `d`-t.
- **Korlátok indoka:** az alsó korlát (20 ms) a tanult ablakot kiszámíthatatlan nullára szűkülésétől védi; a felső (120 ms) azt korlátozza, hogy egy másik egér ugyanolyan Qt-kódú gombja mennyi ideig lehet gyanús (9.4 M1). A 20/120 ms **nem forrás**, tervezési érték; P7 igazolja.
- **Tesztek (E4, dobozon, szintetikus):** (1) 7 minta → 50 ms; (2) 8 minta, p95 = 12 ms → 29 ms; (3) p95 = 1 ms → 7 → **20 ms**; (4) p95 = 80 ms → 165 → **120 ms**; (5) 400 ms-es kiugró nem számít mintának (7 érvényes + 1 kiugró → 50 ms); (6) a 65. minta kiveszi a legrégebbit; (7) előjeles minták (Qt előbb): `|d|` szerint számol; (8) mentés/betöltés körút.
- **[MÉRÉSRE VÁR]** P7: minden extra gombra ≥ 20 lenyomás.

### 9.4 A Qt eszköz-azonosítása Waylandon és X11-en

**[FORRÁS]**
- A Qt Wayland-kliens a következőt írja: „NOTE: The name of the device and its system ID are not exposed on Wayland.” (`qtbase` `src/plugins/platforms/wayland/qwaylandinputdevice.cpp`: v6.10.2 399. sor, v6.11.0 417. sor, v6.12.0 420. sor).
- Az egéresemény eszköze a seat elsődleges mutatója: `QPointingDevice::primaryPointingDevice(inputDevice->seatname())` (`qwaylandwindow.cpp` v6.10.2 1248. sor), a kommenttel: „There's currently no way to get info about the actual hardware device in use.” (1246. sor); ugyanez a felengedésnél (`qwaylandinputdevice.cpp` v6.10.2 1181. sor, v6.12.0 1225. sor).
- Ha a platform nem regisztrált egeret, a Qt egy alapértelmezett „core pointer” nevű, `systemId = 1` eszközt hoz létre (`qtbase/src/gui/kernel/qpointingdevice.cpp` v6.10.2 312–318. sor).
- A `QInputDevice` mezői: `name()`, `systemId()`, `seatName()` (`qinputdevice.h` 24–25., 70–75. sor).
- X11 (xcb): a Qt a slave-pointer eszközöket külön `QPointingDevice`-ként regisztrálja az XInput2 útján (`qxcbconnection_xi2.cpp` 436–439. sor), de az egérgomb-események a core protokollon jönnek (`qxcbwindow.cpp` 2109–2121. sor `xcb_button_press_event_t`), és a forráskódban nem találtam, hogy az eseményhez eszközazonosítót kötnének: az X11-en sem tekintem azonosítottnak a gombot adó eszközt. (Ez a forrás **olvasata**, nem mérés.)
- A gombkód-leképezés (`0x110…0x11f` → `Left, Right, Middle, ExtraButton1…13`): MG0 133–134. sor, KWin `mousebuttons.cpp`.

**Következtetés:** Qt-oldalról **nincs** eszközazonosító sem Waylandon, sem (a fentiek szerint) X11-en. Ez nem megkerülhető; a legjobb enyhítés:
- **M1 [DÖNTÉS 6/20] időkorrelált elnyelés.** Egy Qt-lenyomás `q` akkor másolat, ha van olyan bekapcsolt, csatlakozott evdev-eszköz, amelynek `(c → q)` párosú gombja `|t_qt − t_ev| ≤ w` (9.3) belül lenyomódott. Ha a Qt-lenyomás előbb érkezik, mint az evdev-esemény, a motor legfeljebb `w` ideig **tartja**: ha jön az evdev-lenyomás, másolat; ha nem, a Qt-lenyomás a saját eredeti időbélyegével Qt-útként dolgozódik fel (késve, de nem elveszve). Ezért egy **másik** egér ugyanolyan Qt-kódú gombja csak akkor nyelődik el, ha ugyanabban az ablakban egy evdev-gomb is lenyomódott; egyébként a Qt-útra megy (legfeljebb `w` késéssel). Ez **módosítja** a 3.6 korábbi (táblázat-alapú, mindig elnyelő) változatát.
- **M2 [DÖNTÉS 6/20] diagnosztika:** a Button Test a Qt-oldali `event.device()` `name`/`systemId`/`seatName` értékeit is megmutatja (PySide6 `QPointingDevice`), hogy a felhasználó lássa: Waylandon minden gomb ugyanabból az eszközből („core pointer”, 1) jön. Csak megjelenítés, nem döntési bemenet.
- **M3:** a GUI (E7) figyelmeztet, ha két csatlakozott egér-node ugyanazt a Qt-kódot használná páros-kódként.
- **Elvetve:** az aktív eszköz kitalálása az evdev `REL_X/REL_Y` mozgásból (több adat olvasása; ellentétes a D6-tal).
- **Marad (feloldhatatlan):** két egér ugyanabban az ablakban ugyanazt a Qt-kódot nyomja. Vállalt, figyelmeztetéssel kezelt.
**Tesztek (E4):** szintetikus: evdev-előbb, Qt-előbb, nincs evdev (Qt-ra megy, `w` késéssel), `w` kívül, két eszköz; a késleltetés korlátja ≤ `w`. **[MÉRÉSRE VÁR]** P7 második egérrel.

### 9.5 Kernel→olvasás késés; az AC-05 állításai

**[FORRÁS] (Linux v6.12)**
- Az input mag az esemény idejét `ktime_get()` (monoton) időből veszi, hacsak a meghajtó előbb nem hívta az `input_set_timestamp()`-et; a REAL idő a `ktime_mono_to_real()` eredménye (`drivers/input/input.c` 2121–2144. sor).
- Az evdev kliens a `clk_type` szerint adja a rekord idejét (`evdev.c` 145–146. sor, 256. sor); a kliens struktúrája nullázott (`kvzalloc`, 468. sor), a 0 érték `INPUT_CLK_REAL` (`include/linux/input.h` 38–43. sor). **Tehát a rekord `time` mezője alapértelmezetten `CLOCK_REALTIME`.** Az átállítás `EVIOCSCLOCKID` (`include/uapi/linux/input.h` 243. sor), amit nem hívunk.
- A rekord szerkezete: `struct input_event { time; __u16 type; __u16 code; __s32 value; }`, 64 bites rendszeren 24 bájt, a mezők eltolása 16, 18, 20 (lefordítva, 9.7).
- `clock_gettime(2)`: a `CLOCK_MONOTONIC` nem érzékeny az időugrásokra, a `CLOCK_REALTIME` igen, és az NTP frekvencia-korrekciói mindkettőt érinthetik (<https://man7.org/linux/man-pages/man2/clock_gettime.2.html>).

**Becslés [DÖNTÉS 6/21].** A `read()` visszatérése után közvetlenül egymás után: `M = clock_gettime(MONOTONIC)`, `R = clock_gettime(REALTIME)` (`rustix::time`, a már kért `time` feature-rel). Egy rekord `T` idejére: `lag = R − T`. Mivel a kernel a REAL időt ugyanabból a monoton pillanatból vezeti le, `lag` a monoton eltelt idővel egyezik, **kivéve ha** az esemény és az olvasás között a REALTIME óra ugrott. **Érvényes**, ha `0 ≤ lag ≤ 1000 ms`; ekkor `t_ev(MONOTONIC) = M − lag`, `readLagMs = lag`. Érvénytelennél `t_ev = M`, `readLagMs = null`, és egy számláló jelzi a gyanús ugrást. A korlát (1 s) tervezési érték.
**Amit ez nem tartalmaz:** az esemény keletkezése és a kernel-időbélyeg közti szakasz (eszköz, USB-lekérdezési periódus, URB-lezárás); és olyan meghajtónál, amely maga hívja az `input_set_timestamp()`-et, az idő nem feltétlenül az érkezési idő.

**Az AC-05 állításai [DÖNTÉS 6/22].**
- **S1 (kapu):** motoroldali feldolgozás, az L5 **olvasási** bélyegtől a `surfaceAction` kiírásáig, p95 ≤ 10 ms (F0 spec 214–215. sor; szintetikus CI-teszt + ugyanaz a teszt a referenciagépen). Ez a **kapuérték**.
- **S2 (becslés, nem kapu):** a `readLagMs` eloszlása (min, medián, p95, max) a referenciagépen, „becslés, az `REALTIME` óra ugrásmentességének feltételével, a kernel-időbélyeg előtti szakasz nélkül”. Jelentjük (E8 validáció, Button Test), nem teszünk rá küszöböt.
- **S3 (amit nem állítunk):** nem állítjuk, hogy az „egér mozdulatától a `surfaceAction`-ig” eltelt idő ≤ 10 ms; csak S1-et és S2-t külön, és hogy azok összege **becslés**, nem mérés.
**Tesztek (E1/E4):** szintetikus rekordok ismert `T`-vel és órákkal (óra injektálható): lag 3 ms → érvényes; lag negatív → érvénytelen; lag 2 s → érvénytelen; a `t_ev = M − lag` egyezik. **[MÉRÉSRE VÁR]** P16.

### 9.6 `XDG_CONFIG_HOME` a Flatpak-homokozóban; a gazdagép `kcminputrc` olvasása

**[FORRÁS]** (`common/flatpak-context.c`)
- A sandbox `XDG_CONFIG_HOME` értéke az alkalmazás saját könyvtára (`app_dir_config`, 4167. sor; a `~/.var/app/<id>/config`).
- A gazdagép értékét a Flatpak a `HOST_XDG_CONFIG_HOME` változóban adja át, ha a gazdagépen be volt állítva (4173–4174. sor); ugyanígy a `HOST_XDG_DATA_HOME`, `HOST_XDG_CACHE_HOME`, `HOST_XDG_STATE_HOME`.
- A `HOME` átmegy a sandboxba (`common/flatpak-run.c` 764. sor, a másolt változók listája).
- A fájlrendszer-jog szintaxisa: `home`, `xdg-config`, `xdg-config/<útvonal>`, és bármelyik után `:ro` (`doc/flatpak-metadata.xml` 359–361., 543–596. sor); az `xdg-config/<fájl>:ro` forma régi (1.0 előtti, 0.9.x) Flatpak-funkció (`NEWS`: „Allow --filesystem=xdg-config/subdir:ro”, „Allow regular files for --filesystem=xdg-config/path”).
- Mindkét jegyzék ma `--filesystem=home` jogot ad (a `test_dcp_validation.py` 41–45. sora követeli is), ezért a gazdagép `~/.config` könyvtára a sandboxban a valódi helyén látszik.
- A dconf-olvasás dokumentált módja: `filesystems=xdg-run/dconf;~/.config/dconf:ro;` és `[Session Bus Policy] ca.desrt.dconf=talk` (`doc/flatpak-metadata.xml` 1342–1345. sor).

**[DÖNTÉS 6/23].**
- **Útvonal-sorrend** (egy függvény, E5): `$HOST_XDG_CONFIG_HOME/kcminputrc` (csak Flatpakban, ha be van állítva), különben `$XDG_CONFIG_HOME/kcminputrc` (Flatpakon kívül), különben `$HOME/.config/kcminputrc`. Flatpakban a **saját** `XDG_CONFIG_HOME`-ot nem használjuk a `kcminputrc`-hoz (az az app saját adata).
- **Új jegyzék-jog nincs.** A `--filesystem=home` már fedezi; a D4 (`--device=input`) így érintetlen. Ha a `home` jog valaha szűkülne, a szűkebb helyettesítő a `--filesystem=xdg-config/kcminputrc:ro` volna; ezt **nem** választjuk a mostani helyett, mert egy külön bind-mountolt **fájl** elavulhat, ha a KDE a fájlt cserével írja át (általános bind-mount-viselkedés, nem ebben a körben vizsgált forrás; **[MÉRÉSRE VÁR]** P15).
- **GNOME `gsettings` Flatpakban: nincs** (nem kérünk `ca.desrt.dconf` buszjogot és `~/.config/dconf` jogot; ez bővítené a D4 szerinti jogkört). Flatpakban a GNOME-állapot „ismeretlen”, a (b) kalibráció dönt; Flatpakon kívül marad a `/usr/bin/gsettings` (4. fejezet).
- Hiányzó, olvashatatlan vagy értelmezhetetlen fájl: „ismeretlen”, nem hiba.
**Tesztek (E5):** hamis konfigurációs könyvtárak a három útvonalra; hiányzó fájl; hibás INI. **[MÉRÉSRE VÁR]** P9, P15.

### 9.7 `uinput`: pontos ioctl-értékek és szerkezetek (a Python-segédhez)

**[FORRÁS + ellenőrzés]** A Linux `v6.12` `include/uapi/linux/uinput.h`, `include/uapi/linux/input.h`, `include/uapi/asm-generic/ioctl.h` fájlokból. Az ioctl kódolás (`asm-generic/ioctl.h` 23–76. sor): 8 bit sorszám, 8 bit típus, 14 bit méret, 2 bit irány; `_IOC_NONE = 0`, `_IOC_WRITE = 1`, `_IOC_READ = 2`; `kód = irány<<30 | méret<<16 | típus<<8 | sorszám`. **Érvényes x86_64-en** (a gépen: `uname -m` = x86_64); egyes architektúrák (alpha, mips, powerpc, sparc) eltérő bitkiosztást használnak, a referenciagép x86_64. A típusbetű `UINPUT_IOCTL_BASE` = `'U'` (0x55).
Az értékeket kétféleképpen vezettem le, és egyeznek: (1) Python-képlet; (2) C-fordítás gcc-vel a letöltött v6.12 fejlécekkel (`-D__user=`), majd a rendszer `linux-libc-dev 6.12.118-1` fejlécével is.

| Név | Definíció (v6.12) | Érték |
|---|---|---|
| `UI_DEV_CREATE` | `_IO('U', 1)` | `0x5501` |
| `UI_DEV_DESTROY` | `_IO('U', 2)` | `0x5502` |
| `UI_DEV_SETUP` | `_IOW('U', 3, struct uinput_setup)` | `0x405c5503` |
| `UI_SET_EVBIT` | `_IOW('U', 100, int)` | `0x40045564` |
| `UI_SET_KEYBIT` | `_IOW('U', 101, int)` | `0x40045565` |
| `UI_SET_RELBIT` | `_IOW('U', 102, int)` | `0x40045566` |
| `UI_GET_VERSION` | `_IOR('U', 45, unsigned int)` | `0x8004552d` |
| `UI_GET_SYSNAME(len)` | `_IOC(_IOC_READ, 'U', 44, len)` | `len = 64` esetén `0x8040552c` |

**Szerkezetek (x86_64, lefordítva és `sizeof`/`offsetof` ellenőrizve):**
- `struct input_id { __u16 bustype, vendor, product, version; }` = 8 bájt (`<HHHH`).
- `struct uinput_setup { struct input_id id; char name[80]; __u32 ff_effects_max; }` = **92 bájt**, a `name` eltolása 8, az `ff_effects_max` eltolása 88; Python `struct`: `'<HHHH80sI'`. A méret a `UI_DEV_SETUP` kódjában 0x5c = 92.
- `struct input_event` = **24 bájt**; `type` eltolása 16, `code` 18, `value` 20; Python `struct`: `'<qqHHi'` (`tv_sec`, `tv_usec`, `type`, `code`, `value`). Az írás egész rekordokban történik (`uinput.c` 615–661. sor: a `write` rekord-méretű adagokat vár).
- Állandók: `UINPUT_VERSION = 5`, `UINPUT_MAX_NAME_SIZE = 80` (`uinput.h` 46–47. sor); `EV_SYN = 0`, `EV_KEY = 1`, `EV_REL = 2`; `SYN_REPORT = 0`; `REL_X = 0`, `REL_Y = 1`, `REL_WHEEL = 8`; `BTN_LEFT = 0x110`, `BTN_RIGHT = 0x111`, `BTN_MIDDLE = 0x112`, `BTN_SIDE = 0x113`, `BTN_EXTRA = 0x114`, `BTN_FORWARD = 0x115`, `BTN_BACK = 0x116`, `BTN_TASK = 0x117`, `BTN_TRIGGER_HAPPY1 = 0x2c0` (`input-event-codes.h`); `BUS_USB = 3`, `BUS_VIRTUAL = 6`.
**A segéd sorrendje [DÖNTÉS 6/24]:** (1) `/dev/uinput` megnyitása `O_WRONLY|O_NONBLOCK`; hiba/`PermissionDenied` → a teszt kihagy. (2) `UI_GET_VERSION` → legalább 5. (3) `UI_SET_EVBIT(EV_KEY)`, `UI_SET_EVBIT(EV_REL)`. (4) `UI_SET_KEYBIT` a `0x110…0x117` kódokra és egy `>0x120` kódra (`0x2c0`), `UI_SET_RELBIT(REL_X, REL_Y, REL_WHEEL)`. (5) `UI_DEV_SETUP` az `id = (BUS_VIRTUAL, 0xcfa4, 0x0001, 1)` (kizárólag teszt-érték, nem lefoglalt azonosító), `name = "cfa4-uinput-test-mouse"`, `ff_effects_max = 0`. (6) `UI_DEV_CREATE`. (7) `UI_GET_SYSNAME` 64 bájtos pufferrel → `inputN` (`uinput.c` 1067–1073. sor); az `eventM` node a `/sys/devices/virtual/input/inputN/eventM` alatt; a `/dev/input/eventM` megjelenésére és olvashatóságára legfeljebb 2 s-ig vár (az udev dolgozik), különben kihagy. (8) Események: `EV_KEY code value=1/0`, majd `EV_SYN SYN_REPORT 0`; a `time` mezők nullák. (9) Végén `UI_DEV_DESTROY`, majd `close`.
**Ellenőrzés a dobozon:** a számok és a szerkezetek (fordítás); **nem** ellenőrizhető: az ioctl tényleges hívása (nincs `/dev/uinput`). P12 igazolja.

### 9.8 Források verziói és a P0b lépés

**[DÖNTÉS 6/25]** A hivatkozott sorszámok az alábbi verziójú forrásokra vonatkoznak; **eltérő verzió esetén a sor máshol lehet**, ezért a P0b a referenciagép tényleges verzióit rögzíti.

| Forrás | Amit hivatkoztam | Verzió/ág (a lekérdezés napján) | A referenciagép verziója |
|---|---|---|---|
| Linux kernel | `input.c`, `evdev.c`, `uinput.c`, `hid-core.c`, `hid-input.c`, uapi fejlécek | tag `v6.12` | `7.0.0-43-generic` (a `reference-machine.md` szerint); a v6.12-sorok 7.0-ra nem ellenőrzöttek, a viselkedést a P1–P3 és a P12 méri |
| Flatpak | `flatpak-run.c`, `flatpak-context.c`, `NEWS`, `doc/*.xml` | `main` (a `NEWS` teteje: 1.19.5 még kiadatlan; 1.19.4 kiadva 2026-11-24); funkció-küszöbök: 1.15.6 (`--device=input`), 1.17.0 (feltételes jogok) | ismeretlen → P0b |
| systemd (udev) | `udev-builtin-input_id.c`, `60-input-id.rules`, `70-uaccess.rules.in`, `50-udev-default.rules.in` | `main` | ismeretlen → P0b |
| libinput | `evdev.c`, `evdev-fallback.c`, `evdev-middle-button.c`, `tools.rst` | `main` | ismeretlen → P0b |
| KWin | `connection.cpp`, `device.cpp`, `mousebuttons.cpp` | tag `v6.6.7` és `v6.6.6` | Plasma 6.6.7 (István közlése) |
| Qt (qtbase) | `qwaylandinputdevice.cpp`, `qwaylandwindow.cpp`, `qpointingdevice.*`, `qinputdevice.h`, `qxcbconnection_xi2.cpp`, `qxcbwindow.cpp` | tagek `v6.10.2` (a hivatkozott sorok), a Wayland-megjegyzés a `v6.11.0` és `v6.12.0` fában is megvan (417., 420. sor) | rendszer-Qt 6.10.2; a dev-venv/Flatpak PySide6 6.12.0 (RENDER-F0a-BASELINE 45. sor) |
| CPython | `Python/pytime.c` | tag `3.13` | `.venv` Python → P0b |
| KConfig | `kreadconfig.cpp` | `master` | `kreadconfig6 --version` → P0b |

A P0b parancsait az 5. fejezet táblázata adja.
