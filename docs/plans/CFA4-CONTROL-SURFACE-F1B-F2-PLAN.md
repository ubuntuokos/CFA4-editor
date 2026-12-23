# CFA4-CONTROL-SURFACE-001 – F1b–F2 összefüggő terv (1.1)

**Állapot:** JÓVÁHAGYVA István által: az 1.0 2026-12-12-én („jóváhagyom végelegesitsd é smehet a fejlesztés”), az 1.1 (M-1 módosítás, 10. fejezet) 2026-12-23-án („jóváhagyom véglegesítsd és mehet”). A fejlesztés fut (R1.1).
**Projekt:** CFA4-CONTROL-SURFACE-001 (ADR 0012) · **Tulajdonos:** István (`ubuntuokos`) · **Dátum:** 2026-12-12; M-1 módosítás: 2026-12-23 · **Alap:** `main` `a8b6a2a7` (bundle 23); M-1: `main` `624460b77`
**Nyelv/forma:** magyar; ez a projekt tervfájljának teljes új változata (R1.14a, R1.14b): nem új fájl. A jóváhagyás után változatlan tartalommal a `CFA4-Plans` tárolóba kerül, ugyanarra az útvonalra, ahol a fájl ma is van (`CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md`), és a forrás tároló `docs/plans/` másolata is erre cserélődik; a gazda olvasztja be (R1.7). A jóváhagyás után az állapotsor „jóváhagyva” lesz, a tartalom nem változik.
**Irányadó (nem írjuk újra):** [ADR 0012](../adr/ADR-0012-control-surface.md), [műszaki spec](CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC.md), [protokollszerződés](CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md), [profilséma](CFA4-CONTROL-SURFACE-PROFILE-SCHEMA.json), [F0 átvételi jegyzőkönyv](CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT.md), [AC-12 csomagolás (HW-CONTROL-SURFACES-001, 13. fejezet)](CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1.md), [gesztusterv 1.1](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md), [M1–M10 sablon](../audit/hw/CFA4-CONTROL-SURFACE-M1-M10.md). A megosztott mappa F0-példányai régebbiek; ahol eltérnek, a repó nyer.


## 1. Összefoglaló

Az F0 kész, az F1a (ShuttlePRO hidraw + evdev-tartalék), az F1 (Generic MIDI bemenet, Learn, profilfájlok, pickup, Qt-panelek) és a gesztusvezérlés a `main`-en van. Ami hátravan, és ennek a tervnek a tárgya:

1. **F1b – kimenő út:** MIDI-kimenet és visszajelzés (LED, gyűrű, motoros fader, időkód), közös ALSA hot-plug, projektszintű profilréteg, a Qt-oldali megjelenítés.
2. **F2 – eszközprofilok és szerkesztő:** Behringer X-Touch Mini és Korg nanoKONTROL2 beépített profil (N-10), a protokollszerződés F2-es parancsai (mentés, export/import, undo, bank, szerkesztési munkamenet).
3. **F-OSC – OSC-modul:** külön L5-forrás, localhost alapkötés (N-09).

**István fizikai közreműködése a teljes tervben egyetlen tétel: az M1–M10 ShuttlePRO-mérés** a referenciagépen (§7). X-Touch Mini, nanoKONTROL2 vagy motoros fader beszerzése és kipróbálása **nem** feltétele semmilyen lépcsőnek (D-3).

## 2. Kiindulás (a `main` ellenőrzött állapota)

| Terület | Ma | Hiány |
|---|---|---|
| L1 `cfa4-surface-model` | `SurfaceEvent/Input/Feedback`, MIDI-parser, gesztusmodell; `FeedbackTarget`/`FeedbackValue` típusok és `Tally` már vannak | kódoló nincs |
| L4 | `control_surfaces.rs`, `surface_runtime.rs`, `surface_profile.rs` (profilfájlok, Learn, pickup, audit), `surface_feedback.rs` (csak **tally-számítás**, `surface.feedback.test`) | feedback-előállítás a motor állapotából, bank, szerkesztési munkamenet, undo/redo |
| L5 `cfa4-surface` | `midi_in.rs`: **csak bemenet** (`Direction::Capture`), saját System Announce hot-plug; `hid*`, `pointer*` | MIDI-kimenet, eszköz-újracsatlakozáskor állapot-újraküldés |
| Parancsok | `surface.learn/learnConfirm/learnCancel/inject/clock/state/enable/audit/monitor/devices/feedback.test/gesture.*` | `surface.saveProfile/deleteProfile/export/import/undo/redo/begin/end/cancelEditing/bank` (szerződés: F2) |
| Profil | beépített + felhasználói réteg, `active-<device>.json`, `feedback{enabled,minIntervalMs,echoSuppressMs}` a sémában | projektprofil-réteg; X-Touch Mini és nanoKONTROL2 beépített adat |
| `cfa4-tcsync-io` | saját ALSA-kliens, **nincs hot-plug** | közös hot-plug (spec 152. sor) |
| M1–M10 | `docs/audit/hw/CFA4-CONTROL-SURFACE-M1-M10.md` **üres** | István mérése |
| Hardverparitás-sor | 40 % | a lépcsők végén frissül |

*Nem ellenőrzöttem a terv írásakor (a W0 lépés ellenőrzi, mielőtt rá építünk):* a projektfájl-formátum bővíthetősége (`crates/project`/`format`), a Qt Preferences-lap jelenlegi szerkezete a feedback-beállításokhoz, és hogy a Generic MIDI beépített profil teljes-e.

## 3. Döntések, amelyeket ez a jóváhagyás egyszerre rögzít

Ha István a tervet változtatás nélkül jóváhagyja, ezek is jóváhagyottak, és a lépcsők külön kérdés nélkül haladnak. Eltérés esetén az adott sor módosul.

| # | Kérdés | Javaslat | Indok |
|---|---|---|---|
| D-0 | Új tervfájl (R1.14b) | A fájl a CFA4-CONTROL-SURFACE-001 projekt tervcsaládjának új fejezete (`docs/plans/CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md`), a jegyzékben ennek a projektnek; nem új projekt | A projekt már jóváhagyott, a fázisok ugyanannak a tervnek folytatásai |
| D-1 | F2 belépési feltétel (spec 12. fejezet: „F1 elfogadása fizikai eszközön igazolva”) | Az F2 **fejlesztése** az M1–M10 előtt indulhat (a profiladat és a szerkesztő nem függ a ShuttlePRO-riportformátumtól); az F2 **elfogadása** és a hardverparitás-sor frissítése az M1–M10 kitöltéséig vár | Nem tartja fel a munkát István mérésére; az elfogadási kapu nem lazul |
| D-2 | Közös hot-plug | Új kicsi L5-crate `cfa4-alsa-announce` (System Announce feliratkozás, `PortStart/PortExit/ClientExit` → eseménycsatorna); a `cfa4-surface` használja. A `cfa4-tcsync-io` átállása **a TCSYNC-projekt dolga** (§2.8), mi csak az API-t és a README-ben az átállási útmutatót adjuk | Egy hely tartja az announce-logikát; nem nyúlunk másik projekt kódjához |
| D-3 | Fizikai eszköz hiánya X-Touch Mini / nanoKONTROL2 / motoros fader esetén | A profiladatot a gyártók nyilvános MIDI-dokumentációjából és az Ardour/Mixxx **viselkedési** mintából készítjük (saját adat, kódátvétel nélkül, N-10); az elfogadás szoftveres eszközzel (`surface.inject`, ALSA virtuális port körhinta, hangolt hibaeszköz) igazolt; az eszközös próba sort kap a `deferred-physical-tests.md`-ben (R1.15) | István szerint egyetlen fizikai feladat az M1–M10 |
| D-4 | Motoros fader | Általános képesség (14 bites pitch-bend/CC-pár, Touch-tiltás), **egyetlen F2 beépített profil sem használja** (az X-Touch Mini és a nanoKONTROL2 fadere nem motoros); Mackie/MCU-profil nincs ebben a tervben (hardverparitás: „nincs a kiadásban” marad) | Ne ígérjünk olyat, amit eszköz nélkül nem tudunk igazolni |
| D-5 | OSC-hálózat | Alapkötés `127.0.0.1`; LAN-kötés csak külön engedéllyel: GUI-gesztussal bekapcsolt (a `surface.*` automatizáció nem kapcsolhatja be, a R5.12 szellemében), forráscím-engedélylistával; OSC-csomagolás saját, kicsi értelmező (i, f, s, b, T/F, csomag), új függőség nélkül | N-09, HW-terv 335. sor (hálózati vezérlés alapból tiltva) |
| D-6 | Projektprofil tárolása | A projektfájl új, **opcionális** `controlSurfaceProfiles` mezője (additív, régi fájl változatlanul nyílik, a régi CFA4 az ismeretlen mezőt megőrzi vagy figyelmen kívül hagyja a `format` crate szabálya szerint); a W0 igazolja, hogy a formátumverzió nem nő | Spec 8. fejezet: vezérlőnkénti felülírás |

*M-1 (2026-12-23) kiegészítés a D-6-hoz:* István 2026-12-12-én a döntéskártyán jóváhagyta, hogy a projektprofil mezője a repó szokása szerint sémaemeléssel (additív, üres migráció) kerül a projektfájlba. A v21 azóta foglalt (`crates/format` `v20_to_v21`), ezért a szám a PR idején a `main` következő szabad száma (ma v22); a jóváhagyás a döntésre vonatkozik, a számot nem rögzíti.

## 4. Sorrend és függőségek

```
W0 alapellenőrzés
 ├─► F1b-A közös hot-plug (L5 crate)  ───────┐
 ├─► F1b-B MIDI-kimenet + kódolók (L5)  ◄─────┤ (A: újracsatlakozás)
 │        └─► F1b-C feedback-előállítás (L4) ─┤
 ├─► F1b-D projektprofil-réteg (L4 + projekt)  │
 └──────────────────────────────────────────► F1b-E serve + Qt + i18n ─► F1b ELFOGADÁS
                                                         │
F2-A szerkesztő-parancsok (L4, serve)  ─────────────────┤   (indulhat F1b-C után; D-1)
F2-B beépített profilok (X-Touch Mini, nanoKONTROL2) ───┤   (indulhat F1b-B/C után)
F2-C Qt profilszerkesztő + bank + i18n  ─────────────────┴─► F2 FEJLESZTÉS KÉSZ
                                                              │
M1–M10 (István) ────────────────────────────────────────────► F2 ELFOGADÁS + parity-sor
F-OSC (L1 értelmező, L5 forrás, Qt) — F1b-C után, F2-vel párhuzamosan; külön elfogadás
```

Egy lépcső egy PR-sorozat; egy PR = egy téma (R1.6), mindig friss `main`-ből (R1.5). A PR-ok nem épülnek egymás ágára; ha függenek, az előzőnek előbb a `main`-en kell lennie (a gazda olvasztja be), különben a következő várakozik, és a jelentésben szerepel.

**R1.11:** jelenleg 57 nyitott PR van (30 felett); új témát csak a tulajdonos kifejezett kérésére kezdhetünk. István ezt a tervet kérte; a jóváhagyás kifejezetten kimondja ezt a tervet mint új témát (kérem, a jóváhagyó mondatban szerepeljen).

## 5. Lépcsők

Minden lépcső közös átvételi alapja (R6.1): `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, Pythonnál `ruff`, `mypy`, `pytest`; szűretlen napló a PR-ban (R6.3); új/változó függőségnél `cargo deny check`; összeomlás-szabályok (R2.x: nincs `unwrap` stb., minden szál `catch_unwind` alatt, lock-mérgezés nem végzetes). A „fizikai” jelzésű sorok a `deferred-physical-tests.md`-be kerülnek (R1.15).

### W0 – Alapellenőrzés (kód nélkül, a lépcsők előtt)
- Ellenőrizni: §2 „nem ellenőrzött” tételei; `qt-parity.md` Control Surface sorai; a `70-cfa4-surfaces.rules` és a `.deb` tartalomellenőrzés; a nyitott PR-ok közül melyik érinti a `crates/surface*`, `control_surfaces.rs`, `surface_*.rs` fájlokat (R1.4: átfedésnél az érintett részen nem dolgozunk, jelzés a gazdának).
- Átvétel: egyoldalas feljegyzés a PR leírásában (nem külön tervfájl); eltérés a tervtől = megállás és jóváhagyáskérés (R1.2).

### F1b-A – Közös ALSA hot-plug (L5, D-2)
- Új crate `crates/alsa-announce` (`cfa4-alsa-announce`, L5, `alsa 0.9.1`, második verzió nincs, N-05); `LAYERS` és `UI_ONLY`-szerű tiltólista bővítése, `ATTRIBUTION`/`deny` szükség szerint. A `cfa4-surface` `midi_in.rs` saját announce-kódját erre cseréli.
- Átvétel: `PortStart/PortExit/ClientExit` események tesztelve (kamu eseményforrás-trait mögött, ALSA nélkül is fut); ALSA hiányában a többi rész él (spec 9.5); a surface viselkedése változatlan (meglévő tesztek zöldek); `cargo xtask layers` zöld; `cfa4-tcsync-io` változatlan, az átállási útmutató a README-ben.
- Kockázat: ALSA-kliens két példányban egy folyamatban (ADR „Következmények”): mindkettő saját kliens, port-tulajdonlás nem ütközik. Mérséklés: saját klienznevek, `is_own_client` szűrés marad.

### F1b-B – MIDI-kimenet és visszajelzés-kódolók (L5, L1)
- L1: tiszta, I/O-mentes **kódolók** `SurfaceFeedback → MidiOut` (Note On/Off sebesség LED-hez, CC gyűrűhöz/LED-hez, 14 bites pitch-bend vagy CC-pár fader-pozícióhoz, SysEx csak profil által megadva), korlátozás `minIntervalMs`, `Immediate/Coalesce`.
- L5: írható port a meglévő klienshez (`Direction::Capture` mellé playback), eszközönként kimeneti sor; **visszhang-elnyelés** (`echoSuppressMs`, spec 9.7), **Touch alatt nincs motorparancs** (D-4), újracsatlakozáskor a **teljes feedback-állapot újraküldése** (spec 141. sor), offline eszközre küldés eldobva számlálóval.
- Átvétel: kódolók egységtesztjei minden üzenettípusra és határértékre (0, max, 14 bites sorrend), hibás/ismeretlen cél nem pánik (R2.4); ALSA virtuális portos (vagy trait mögötti) integrációs teszt: küldés, visszhang elnyelése, újraküldés leválasztás/csatlakozás után; szintetikus felengedés szemantikája változatlan; a feedback sosem blokkolja a bemeneti olvasót (külön szál/sor, telítéskor eldobás számlálóval).
- Kockázat: motoros faderek feedback-harca – a Touch-tiltás és a visszhang-elnyelés tesztelt, de valódi eszközzel nem (D-3, fizikai sor a feljegyzésben). Kockázat: hardverfüggő SysEx – csak profil-adat, nincs beégetett gyártói kód.

### F1b-C – Feedback-előállítás az L4-ben
- Forrás: `surface.clock` (időkód, lejátszás), transzport- és mixerállapot a motor eseményeiből, a meglévő tally (`surface_feedback.rs`) egységes `SurfaceFeedback` útra kötve; eszközönkénti célok a profil `feedback` részéből; ritkítás 10/15/55/100/200 ms alapértékek (spec 10.).
- Átvétel: determinisztikus tesztek (állapot → feedback-lista); 500 ms-nál régebbi óra → időkód-feedback leáll; offline eszköz → nincs felgyülemlő sor; `surface.feedback.test` ugyanazt az utat használja, mint az éles; a `surface.state` mutatja a feedback számlálóit.
- Kockázat: állapotforrás hiánya egy mixerfunkcióhoz – ilyenkor a cél „nem támogatott” állapotba kerül és auditsorként látszik, nem hibaként.

### F1b-D – Projektprofil-réteg (D-6)
- L4: harmadik réteg (beépített < felhasználói < projekt), **vezérlőnkénti** felülírás, a projekt nyitva tartásáig; zárás/váltás után a felhasználói aktív visszatér; ütközés- és audit-jelzés, ha a projektprofil ismeretlen eszközre/parancsra mutat.
- Projektfájl: opcionális, additív mező; régi fájl változatlan, új fájl régi CFA4-ben nem törik (a `format` crate szabálya); `atomic_write` és sémaellenőrzés (spec 8.).
- Átvétel: projektmentés/-betöltés körút-teszt; projekt nélküli munka változatlan; régi projekt betölt; sérült projektprofil → figyelmeztetés, a felhasználói profil marad.
- Kockázat: projektformátum-verzió; ha a W0 szerint a mező nem megy verzióemelés nélkül, **megállás és jóváhagyáskérés** (R1.2).

### F1b-E – `serve`-bekötés, Qt, i18n, dokumentáció
- `serve`: feedbackcsatorna bekötése (L5 sorai ↔ L4), `surfaceDevices/surfaceError` kiegészítése (kimeneti állapot); `control-protocol.md`, `qt-gui.md`, `architecture.md` sorok.
- Qt: eszközlistán kimenet-állapot (kapcsolva/offline/hiba), feedback be/ki, ritkítás; „projektprofil aktív” jelzés; új sztringek **mind a 31** kész `i18n/*.tsv`-ben (R5.8; a hiányzási keret közös).
- **F1b ELFOGADÁS:** minden fenti lépcső zöld; `cargo xtask ci` + tesztek + Python ellenőrzések; Qt `--smoke --screenshot` az új elemekről; `hardware-parity.md` sor szövege frissül, de a százalék **nem emelkedik** fizikai igazolás nélkül; fizikai tételek a feljegyzésben.

### F2-A – Szerkesztő-parancsok (L4 + serve, protokollszerződés F2 sorai)
- `surface.saveProfile/deleteProfile/export/import/undo/redo/begin/end/cancelEditing/bank`, a `shortcuts.rs` mintájára külön undo-verem (nem projekt-undo), beépítettből szerkesztés = másolat, sérült/új verziójú fájl csak olvasható, `atomic_write`; `surface.bank` + `banks` a sémában (kötés „sáv + bank×méret”).
- Átvétel: minden parancs `engine.execute`-on át, MCP/CLI elérhető (nincs `human_only` parancs ebben a csoportban); sorozatos undo/redo tesztek; export/import körút; azonos azonosítójú import ütközéskezelése; hibás profil nem okoz leállást.

### F2-B – Beépített profilok: Behringer X-Touch Mini, Korg nanoKONTROL2
*M-1: a profilok fájlként készülnek és a csomagba is bekerülnek (10.3, 10.4); a szövegeik fordítása a 10.5 szerint. Az alábbi első két pont a fájlok tartalmára vonatkozik, a változatlan szöveg érvényes.*
- Saját adat a nyilvános MIDI-dokumentációból és viselkedési mintából (Ardour/Mixxx kódot nem veszünk át, R3.x, ADR 9. pont); minden profilsor a séma szerint; fájlonként `X.attribution` és `ATTRIBUTION.md`-sor, ha bármilyen forrásból átvett adat van (`cargo xtask assets`).
- X-Touch Mini: 8 enkóder (gyűrű-LED), 16 gomb, 1 fader (nem motoros), rétegváltás; csak a **Standard** (nem Mackie) mód, a kapcsoló és a gyári MIDI-csatorna dokumentálva. nanoKONTROL2: 8 sáv (fader, gomb, S/M/R), transzport, marker/ciklus gombok, külső LED-mód megkövetelése a profil leírásában (a gyári állapot nem küld LED-parancsot fogadóként).
- Átvétel: profil-séma- és audit-tesztek (ismeretlen parancs, ütközés, elérhetetlen bank nincs); `surface.inject` bevezető teszt minden vezérlőre; MIDI Learn nélkül működő alapleképezés (transzport, shuttle-szerű forgatás, mixer-sávok) a motor valós parancsaira; feedback-táblák (LED, gyűrű) kódoló-tesztekkel; Generic MIDI marad az alapértelmezés ismeretlen eszközre.
- Kockázat: a gyártói leírás és a valódi firmware eltérése – ezért a profil „szoftveresen igazolt”, a valódi eszközös próba a feljegyzésben (D-3), és a Qt-felület nem állítja, hogy mért.

### F2-C – Qt profilszerkesztő, bank, i18n
*M-1: a beépített profilok szövegeit a Qt a 10.5 szerint fordítva mutatja.*
- Szerkesztőfelület az F2-A parancsaira (kötéstábla, Learn, ütközések, bank, import/export, undo/redo); új sztringek mind a 32 teljes katalógusban (`test_i18n_complete.py`, 100%).
- **F2 FEJLESZTÉS KÉSZ**: átvétel mint a közös alap + Qt-képernyőkép + AC-ellenőrzés a szerződés szerint.

### F2 ELFOGADÁS (kapu: M1–M10 kitöltve, D-1)
- István kitölti az M1–M10 jegyzőkönyvet (§7); ha az M3–M6 eltér az N-03 5 bájtos riporttól, az ADR-módosítás **külön megállás** (R1.2), nem tévedés-javítás. Az elfogadási jegyzőkönyv rögzíti a mérések és a szoftveres igazolás határait; csak ezután emelhető a hardverparitás-sor.

### F-OSC – OSC-modul (D-5)
- L1: I/O-mentes OSC-értelmező/-író (típusok: i, f, s, b, T, F, csomag/időcímke), fuzz-szerű hibás bemenet-tesztek (R2.4: korlátos hossz, rekurzió, foglalás).
- L5: UDP-forrás `127.0.0.1`-en alapból kikapcsolva, port beállítható; LAN csak külön, GUI-gesztussal adott engedéllyel és forráscím-engedélylistával; ugyanaz a `SurfaceEvent`/`SurfaceFeedback` modell, saját leképezőmotor nélkül; kimenő visszajelzés a kliens címére.
- Qt: OSC-lap (be/ki, port, LAN-engedély figyelmeztetéssel), i18n mind a 32 teljes katalógusban (`test_i18n_complete.py`, 100%); dokumentáció (cím-tér táblázat).
- Átvétel: localhost-körút (küldés → `surfaceAction`), hibás csomag nem okoz leállást, LAN-mód engedély nélkül nem kapcsol be, a nem-localhost forrás eldobva számlálóval, `surface.inject` és OSC azonos validációt kap.
- Kockázat: hálózati támadási felület – alapból ki, localhost, engedélylista, csomagméret-korlát. A kockázatos PR-on (coordination §2.9) CodeRabbit-ellenőrzés kérése és hibátlan átadás (R1.13).

## 6. Kockázatok összefoglalva

| Kockázat | Hatás | Kezelés |
|---|---|---|
| M1–M10 késik | F2-elfogadás és parity-emelés vár | D-1: a fejlesztés nem áll; a státusz nem hamisít |
| M3–M6 eltér az N-03-tól | ADR-módosítás | megállás, jóváhagyáskérés |
| 57 nyitott PR, egymásra épülő PR-ok | lassú beolvasztás | PR-ok kicsik, nem épülnek nyitott PR ágára; a gazda sorrendet kap a „Gazda:” issue-ban |
| Átfedés TCSYNC-projekttel (ALSA) | ütköző klienskezelés | D-2: csak API + útmutató, a másik projekt kódját nem módosítjuk |
| Átfedés a HW-CONTROL-SURFACES-001-gyel (X-Touch/Mackie) | dupla profil | az F2 csak X-Touch Mini **Standard** módot és nanoKONTROL2-t érint; Mackie/MCU a HW-terv M3-ában marad; eltérés → PR-ban jelzés (R1.4) |
| Közös fájlok (`Cargo.toml`, `Cargo.lock`, `i18n/*.tsv`, `*-parity.md`) | merge-ütközés | csak saját sorok, nincs átrendezés (R1.10) |
| Eszköz nélküli igazolás hézagai | hamis magabiztosság | szoftveres igazolás explicit címkézve, fizikai tételek a feljegyzésben, a parity-% nem emelkedik |
| `i18n` hiányzási keret | CI-bukás | minden Qt-sztring azonnal mind a 32 teljes katalógusban (100%, `test_i18n_complete.py`) |
| Rétegsértés (ALSA/udev crate L5 alatt) | `xtask layers` bukik | az új crate a `LAYERS`-be és a tiltólistába kerül ugyanabban a PR-ban |

## 7. István fizikai közreműködése

**Csak ez:** az **M1–M10 mérés** a referenciagépen egy Contour ShuttlePRO-val (vagy ShuttleXpress-szel), a [sablon](../audit/hw/CFA4-CONTROL-SURFACE-M1-M10.md) szerint (fejléc: `uname -r`, `dpkg -l linux-image-…`, `lsusb -v -d 0b33:`, `lscpu`, KDE-verzió, PipeWire-verzió; majd M1 kötés, M2 jogosultság, M3 riportleíró, M4 shuttle, M5 jog, M6 gombok, M7 evdev, M8 hot-plug, M9 asztali mellékhatás, M10 terhelés). A kitöltést megkönnyíti egy segédszkript, amelyet a W0-ban elkészíthetünk (a parancsok kimenetét gyűjti; a mérést ember végzi). Az M10-ben „fader-vihar” csak akkor, ha van csatlakoztatott MIDI-vezérlő (nem kötelező).
- Amit **nem** kérünk: X-Touch Mini, nanoKONTROL2, motoros fader, Mackie-eszköz beszerzése vagy kipróbálása. Ezek a feljegyzésben „halasztott fizikai teszt”, nem akadály.
- Időzítés: a mérés bármikor jöhet; addig is minden F1b- és F2-fejlesztés halad, csak az F2-elfogadás vár (D-1).

## 8. Folyamat a jóváhagyás után

- Egy jóváhagyás elég; a lépcsők külön kérdés nélkül haladnak. **Megállás és jóváhagyáskérés csak** tervmódosításnál (R1.2/R1.2a), átfedésnél másik projekttel (R1.4), vagy ha egy kapuban (pl. M3–M6 eltérés, projektformátum-verzió) a terv feltétele nem teljesül.
- Munkamenet-azonosító a PR-ban és a commitokban (R1.9); PR-leírásban `Munkamenet:` sor; kész PR „Ready for review”; **magunk nem olvasztunk be** (R1.7, R1.12). A beolvasztandó PR-okról „Gazda: …” kezdetű issue készül (köteg-szabály: coordination §3a; gyűjtő-PR-t csak a gazda nyit).
- Kockázatos PR-ra (F1b-B/D, F-OSC) CodeRabbit-kérés a coordination szerint.
- Munka végén nem marad PR nélküli ág (R1.12).
- A terv változásnaplója alább; a lépcsők állapotát a PR-ok és a projektjegyzék követi, nem új tervfájl.

## 9. Elfogadási kapuk összefoglaló táblája

| Lépcső | Kapu | Fizikai tétel |
|---|---|---|
| W0 | feljegyzés a PR-ban; eltérés = megállás | nincs |
| F1b-A | hot-plug-tesztek, `layers`, a surface változatlan | nincs |
| F1b-B | kódoló-, visszhang-, újraküldés-tesztek (virtuális port) | motoros fader/LED valódi eszközön: halasztott |
| F1b-C | determinisztikus feedback-tesztek, `surface.state` számlálók | nincs |
| F1b-D | projekt-körút, régi projekt betölt | nincs |
| F1b-E | Qt-képernyőkép, 32 teljes katalógus, dokumentáció | nincs |
| F2-A | parancsok engine/MCP/CLI-n, undo/redo, import/export | nincs |
| F2-B1 (M-1) | profilfájlok, beágyazás, séma-, audit-, inject-tesztek profilonként | eszközös próba: halasztott |
| F2-B2 (M-1) | csomag- és `.deb`-tartalomellenőrzés (10.4) | nincs |
| F2-C | Qt-szerkesztő, 32 teljes katalógus, a profilszövegek fordítási kapuja (10.5) | nincs |
| F2 elfogadás | M1–M10 kitöltve, jegyzőkönyv | **M1–M10 (István)** |
| F-OSC | localhost-körút, hibás csomag, LAN-tiltás | nincs |

## 10. M-1 módosítás (2026-12-23) – jóváhagyva

**Miért.** A 2–9. fejezet jóváhagyott, a fejlesztés fut. Három dolog nincs benne, vagy azóta változott: a beépített profilok nem kerülnek a csomagba és nincs rájuk csomagellenőrzés; a profilok szövegeit nem fordítja senki; a tervezett sémaszám (v21) azóta foglalt. Ez a fejezet ezeket pótolja. A 2–9. fejezet többi része változatlan; ahol eltér, ez a fejezet az irányadó (R1.14b). Jóváhagyásig csak az érintett lépések állnak (a 10.6 felsorolja).

### 10.1 Állapot (2026-12-23, a `main` `624460b77` alapján)

| Lépcső | Állapot | PR |
|---|---|---|
| Terv (1.0) | beolvasztva | #681 |
| W0 alapellenőrzés | kész; egyetlen eltérés: a projektfájl-mező sémaemelést igényel (D-6 pontosítás fent) | – |
| F1b-A közös ALSA hot-plug (`cfa4-alsa-announce`) | beolvasztva | #744 |
| F1b-B1 MIDI-kódolók, rate gate, visszhangszűrő (L1) | beolvasztva | #840 |
| F1b-B2 MIDI-küldő szál (`MidiWriter`, L5) | beolvasztva; az ALSA-n átmenő küldés tárolóban nem volt kipróbálható (nincs `/dev/snd/seq`), CI-n vagy a referenciagépen igazolandó (R1.15) | #863 |
| F1b-C, F1b-D, F1b-E, F2-A…C, F-OSC | nem indult | – |

A „Gazda: CONTROL-SURFACE F1b–F2 terv” issue (#682) lezárt; a következő PR-okhoz új „Gazda: …” issue készül.

### 10.2 Döntések (jóváhagyásra)

| # | Kérdés | Javaslat | Indok |
|---|---|---|---|
| D-7 | Hol él a beépített profil adata? | Egy forrásfájl profilonként: `crates/engine/profiles/<id>.json` (a séma szerint, `"format": "cfa4-surface-profile"`). A motor `include_str!`-fel beágyazza (ez minden formátumban és a Flatpak-ban is működik, útvonalkeresés nélkül), és a csomagolás ugyanezeket a fájlokat másolja a csomagba. Nincs második példány kézzel. | Egy igazságforrás; a beágyazás a spec 8. fejezete („a binárisban”) szerint marad; a csomagban lévő másolat a felhasználó számára megtekinthető és „másolat készítése” alapja |
| D-8 | A három meglévő beépített profil (`cfa4.shuttlepro`, `cfa4.shuttlepro.kdenlive`, `cfa4.generic-midi`) | **Nem mozog** fájlba; marad a kódban. A `surface.profiles` lista a kódban lévőket és a fájlokból beágyazottakat együtt adja | Nincs szükségtelen regresszió-kockázat; az áttelepítés külön, később jóváhagyandó (nem része ennek a tervnek) |
| D-9 | Hova kerül a csomagban? | `/usr/share/cfa4/control-surfaces/<id>.json`, mód 0644, a `.deb`-ben, az AppImage-ben, a tarballban és a Flatpak-ban ugyanaz a könyvtár | A négy formátum azonos tartalommal; nincs külön szabály formátumonként |
| D-10 | A profilszövegek fordítása | A profilfájl angol szövege a forrásszöveg; a Qt a megjelenítéskor fordítja a meglévő katalógus-szerkezettel (`context <TAB> forrás <TAB> fordítás`), új környezet: `ControlSurfaceProfile`. Kulcslista: `i18n/required/CFA4-CONTROL-SURFACE-001.keys`. A kapu a meglévő `test_i18n_complete.py`: mind a 32 teljes katalógus, 100% | Egy mechanizmus (R5.8), nincs külön fordítási könyvtár; a felhasználó saját profiljának szövege nem fordítódik (nincs bejegyzés, az eredeti jelenik meg) |
| D-11 | Mi nem fordítódik | Termék- és technológianevek (Behringer, Korg, X-Touch Mini, nanoKONTROL2, MIDI, CC, LED) a teszt meglévő kivétel-listája szerint; a motor hibaüzenetei és a naplók (nem profilszöveg) | Kisebb hatókör; a hibaüzenetek fordítása külön téma |

### 10.3 F2-B1 – profilfájlok és beágyazás
- A 2. fejezet F2-B tartalma (X-Touch Mini Standard mód, nanoKONTROL2) a D-7 szerinti fájlokban; minden szöveg (profilnév, vezérlőfeliratok, leírás) **angol, rövid, fordítható** (nincs összefűzött mondat, nincs formázás a szövegben).
- A motor betöltője és a `surface.profiles` lista a fájlokból beágyazottakat is kezeli; a sérült beágyazott fájl **fordítási vagy teszt-hiba**, nem futásidejű (R2.1).
- Átvétel: minden fájl átmegy a termék saját betöltőjén (nem külön szkripten); azonosítók egyediek és nem ütköznek a három kódbeli profillal; ismeretlen parancsra mutató kötés nincs (`surface.audit`); a beágyazott bájtok megegyeznek a forrásfájllal; `X.attribution` és `ATTRIBUTION.md`-sor, ha bármely adat forrásból származik (R4.2, `cargo xtask assets`).

### 10.4 F2-B2 – csomag és tartalomellenőrzés (a HW-CONTROL-SURFACES-001 AC-12 mintájára)
- Telepítés: a `packaging/linux/package.sh` és az `nfpm.yaml` új sorai másolják a fájlokat a D-9 útvonalra, 0644 móddal; a többi formátum a közös staging-fát használja (a W0′ ellenőrzi, hogy az AppImage-, tarball- és Flatpak-összeállítás tényleg a közös fát veszi, és nem külön listát).
- Ellenőrzés a `scripts/release/deb-contents-check.sh` és a `scripts/release/verify_cfa4_packages.py` `.deb`-listájában: minden beágyazott profilfájl jelen van, mérete nem nulla, módja 0644, SHA-256-ja megegyezik a forrásfájléval, és a `surface.profiles` listában szereplő azonosítókkal pontosan egyezik (se több, se kevesebb fájl). A `scripts/release/test_four_formats.py` ugyanezt a másik három formátumra.
- Hiányzó vagy eltérő fájl = a csomagellenőrzés hibája (nem figyelmeztetés).
- **Átfedés (R1.4).** A `.deb`-lista és a negyedik-formátum teszt a HW-CONTROL-SURFACES-001 AC-12 (13. fejezet) fájljai is; mi csak új sorokat adunk hozzá, a udev-szabályok sorait nem érintjük, a meglévő sorokat nem rendezzük át (R1.10). A PR leírása jelzi az átfedést a gazdának; ha az AC-12 PR-ja közben nyitott, nem építünk rá (R1.5).

### 10.5 Profilszövegek fordítása (F2-B1 szövegek, F2-C Qt-megjelenítés)
- A Qt a profilnevet, a vezérlőfeliratot és a leírást a `ControlSurfaceProfile` környezettel fordítja (`python/cfa4_qt/` megjelenítési pontjain: eszközlista, profilválasztó, szerkesztő, Monitor).
- A kulcslista és a katalógusok ugyanabban a PR-ban frissülnek, mint a profilfájl (R1.10: csak a saját soraink az `i18n/*.tsv`-ben).
- Új teszt: a beágyazott profilok minden szövege szerepel a kulcslistában (új felirat fordítás nélkül nem megy át), és fordítva (nincs árva kulcs).
- Átvétel: `test_i18n_complete.py` zöld mind a 32 teljes katalógusban (100%); Qt-képernyőkép legalább két nyelven (magyar és még egy) az eszköz- és profillistáról.

### 10.6 Hatás a sorrendre
- **Jóváhagyásig nem indul:** F2-B (F2-B1, F2-B2) és F2-C. **Folytatódik:** F1b-C, F1b-D, F1b-E Qt-sztring nélküli része, F2-A, F-OSC (az F2-A/F-OSC Qt-sztringjei a közös i18n-szabály szerint, azonnal 32 katalógusban).
- Új függőségek: F2-B2 az F2-B1 beolvasztására vár (nyitott PR ágára nem építünk, R1.5); F2-C az F2-B1-re és az F2-A-ra.
- Nincs új fizikai teendő Istvánnak: az M1–M10 marad az egyetlen (7. fejezet).

### 10.7 Kockázatok (M-1)
| Kockázat | Hatás | Kezelés |
|---|---|---|
| Két példány drift (beágyazott és csomagbeli) | eltérő viselkedés | a csomagolás ugyanazokat a forrásfájlokat másolja; a bájt- és SHA-egyezés teszt a CI-ban |
| Egy formátum nem a közös fát használja | hiányzó profil az AppImage-ben/Flatpak-ban | W0′ a négy összeállítás átnézése; a `test_four_formats.py` bukik hiány esetén |
| Fordítás hiánya új felirat mellett | CI-bukás | kulcslista-teszt ugyanabban a PR-ban |
| Terméknév „nem lefordított”-ként bukik | téves CI-hiba | a meglévő kivétel-lista szerint |
| Átfedés az AC-12 PR-okkal | merge-ütközés a csomag-szkriptekben | csak új sorok, jelzés a gazdának (R1.4, R1.10) |
| Sémaszám ütközés a projektfájl-bővítéssel | a migráció ütközik más projekt bővítésével | a szám a PR idején a `main` következő szabad száma; ütközésnél a PR frissítése, nem a másik átírása |

### 10.8 Elfogadás (M-1)
Az F2-B1, F2-B2 és F2-C átvételi sorai a 9. fejezet frissített táblája szerint; az F2-elfogadás kapuja változatlan (M1–M10, D-1). Hiányzó csomag-, fordítási vagy bájt-egyezési bizonyíték nem `PASS` (R6.3).

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | Első változat: F1b–F2–F-OSC összefüggő terv, jóváhagyásra (a repó `main` `a8b6a2a7` állapota alapján). |
| 2026-12-12 | István jóváhagyta; a fájl a `docs/plans/` mappába került, a projektjegyzékbe felvéve (D-0). |
| 2026-12-23 | 1.1, M-1 módosítás (10. fejezet), jóváhagyásra: a beépített profilok csomagba kerülése (D-7…D-9), `.deb`- és négyformátum-ellenőrzés (10.4), profilszövegek fordítása (D-10, D-11, 10.5); az állapot (10.1); a D-6 sémaszám pontosítása (v21 foglalt, ma v22). Az F2-B és F2-C pointerekkel, a 9. fejezet táblája frissítve. A 2–9. fejezet többi része változatlan. |
| 2026-12-23 | István jóváhagyta az 1.1-et („jóváhagyom véglegesítsd és mehet”); a fájl változatlan tartalommal a CFA4-Plans tárolóba került (csak az állapotsor és a 10. fejezet címe jelzi a jóváhagyást). Az F2-B és F2-C indulhat. |
