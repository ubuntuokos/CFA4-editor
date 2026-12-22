# CFA4-SETTINGS-PAGES-001 – Helyek, Projekt-alapértelmezések, Proxy és előnézet, Átkódolás, Külső programok, Egyszerű mód

**Állapot:** az 1–7. fejezet FINAL 1.0 – a tulajdonos 2026-11-28-án jóváhagyta; a D1–D5 a javaslat szerint.
A **8. fejezet (Napló és diagnosztika, Verziók) FINAL 1.1** – a tulajdonos 2026-12-19-én jóváhagyta („mehet”);
a D6–D9 a javaslat szerint. A terv minden további módosítása után a munka a tulajdonos újabb jóváhagyásáig áll
([`docs/coordination.md`](../coordination.md) §2.10).
**Dátum:** 2026-11-28 (véglegesítve 2026-11-28) · **Tulajdonos:** ubuntuokos
**Projekt:** „CFA4 hardver beállítása” (a Beállítások ablak menüterve).
**Előzmény:** a közös menüterv [`CFA4-SETTINGS-MENU-001.md`](CFA4-SETTINGS-MENU-001.md) (FINAL 1.0, a tulajdonos
2026-11-28-án jóváhagyta), „Menüfa”, „Átvétel a Kdenlive-ból és az OpenShotból” és „Ütemezés” 5. szakasz.
**Felosztás (2026-11-28):** az 5. szakasz eszközoldalait (kamerák, rajztáblák, MIDI, felvétel) a HW-005 és az
utána következő tervek viszik. Ez a terv az 5. szakasz **nem eszközös** oldalait tartalmazza. A Modellek, a Napló és
diagnosztika és a Frissítések oldal külön tervet kap.

## 1. Kiinduló állapot (`main`, 2026-11-28)

- A Beállítások oldalai a motor sémájából épülnek (`crates/engine/src/settings.rs`, `CATEGORIES`, `GROUPS`).
  A `cfa4-qt` ablaka minden sémabeli oldalt magától megjelenít, így egy új kategória a motorban
  elég ahhoz, hogy az oldal megjelenjen. A mezőtípusok között van mappa (`Kind::Path`), választó, szám és kapcsoló.
- **Proxy és átkódolás már működik, de projektenként:** `crates/engine/src/proxies.rs`. A `PRESETS` lista
  öt proxy- és három átkódoló-előbeállítást tartalmaz (ProRes Proxy / LT / HQ, H.264, ¼, ½ vagy teljes méret),
  a CFA4 saját kódolóival. A projekt *Ingest Settings* része (`IngestSettings`: be/ki, művelet, célmappa,
  előbeállítás) importáláskor másol, átkódol vagy proxyt készít. A Beállításokban ma csak a `media.enableProxies`
  kapcsoló van, a Média oldalon. **Új projekt alapértéke nincs:** az ingest mindig kikapcsolva indul.
- **Projekt-alapértelmezés nincs:** az új szekvencia (`file.newSequence`) a hiányzó paraméterekre a beégetett
  `SequenceSettings::default()` értéket (1920×1080, 23,976 fps, 48 kHz, sztereó) és 3 videó- + 3 hangsávot kap.
- **Helyek:** a Qt fájlablakai (45 hívás) a legutóbbi vagy a saját mappából indulnak, közös alapérték nélkül.
  Ideiglenes mappa beállítás nincs. Munkamappák listája van (`autoSave.scratchFolders`).
- **Külső programok:** az *Edit Original* (`edit.editOriginal`) a rendszer alapértelmezett programjával nyit
  meg. Saját programválasztás (kép-, hang-, animációszerkesztő, Blender) nincs.
- **Egyszerű mód:** nincs. A `cfa4-qt` munkaterületei (Editing, Assembly, Color, Effects, Audio, …) a
  `window_menu.py`-ban vannak, QSettingsben tárolt elrendezéssel.

## 2. Hatókör

| # | Oldal | Csoport | Mit tud |
|---|---|---|---|
| P1 | **Helyek** (`locations`) | Általános | Projekt-, import-, export- és felvételi mappa, mindegyiknél „legutóbbi” vagy „rögzített”; ideiglenes mappa |
| P2 | **Projekt-alapértelmezések** (`projectDefaults`) | Szerkesztés | Az új projekt szekvencia-előbeállítása (felbontás, fps), mintavétel, hangcsatornák, videó- és hangsávok száma, előnézeti kodek |
| P3 | **Proxy és előnézet** (`proxy`) | Média és lejátszás | A `media.enableProxies` ide költözik; új projekt ingest-alapértéke proxyra; proxy-előbeállítás; automatikus proxy egy szélesség felett; kamerák saját proxyjainak keresése importkor |
| P4 | **Átkódolás** (`transcode`) | Média és lejátszás | Átkódoló-előbeállítás; átkódolás felajánlása, ha a fájlt csak a kiegészítő háttér (FFmpeg / GStreamer) nyitja meg; az eredeti cseréje a projektben |
| P5 | **Külső programok** (`externalPrograms`) | Rendszer (új csoport) | Kép-, hang- és animációszerkesztő, Blender elérési útja; az *Edit Original* ezeket használja médiatípus szerint |
| P6 | **Egyszerű / Teljes felület** (`general.interfaceMode`) | Általános oldal | Egyszerű módban egy egyszerűsített munkaterület és kevesebb panel (D3) |

**Nincs benne:** a Modellek, a Napló és diagnosztika és a Frissítések oldal (külön terv); az eszközoldalak (HW-005-től);
a Kdenlive képproxyja (a CFA4-nek nincs állókép-proxyja); a lemezes képkocka-gyorsítótár és a monitorrács (a menüterv
szerint a Média-gyorsítótár és a Monitorok és mérőeszközök oldalé, később); egui (nem bővítjük); root.

**Alapelv minden oldalon** (menüterv „Alapelvek”): minden mező valódi hatással jár. Amit a motor még nem használ,
az „még nincs hatása” jelzéssel szürke, ahogy ma. Ebben a tervben minden új kulcs be van kötve, ezért szürke mező nem
marad.

## 3. Az oldalak részletesen

### P1 – Helyek

| Kulcs | Típus | Alap | Hatás |
|---|---|---|---|
| `locations.projectsMode` + `locations.projects` | legutóbbi / rögzített + mappa | legutóbbi (rögzítettnél üres = az XDG Videók mappa) | Új projekt, Megnyitás, Mentés másként ablak kezdőmappája |
| `locations.importMode` + `locations.import` | legutóbbi / rögzített + mappa | legutóbbi | Importálás ablak kezdőmappája |
| `locations.exportMode` + `locations.export` | legutóbbi / rögzített / a projekt mellett + mappa | a projekt mellett | Az Export ablak alapértelmezett célmappája |
| `locations.capture` | mappa | üres = a projekt mellett `Capture/` | Hang- és képernyőfelvétel, Voice-over célja |
| `locations.temp` | mappa | üres = `$XDG_CACHE_HOME/cfa4/tmp` | A motor ideiglenes fájljai (exportrészek, átkódolás közbenső fájljai) |

Megvalósítás: a Qt-ban egy közös `start_dir(kind)` segéd (`python/cfa4_qt/locations.py`), minden fájlablak ezt hívja; a
„legutóbbi” érték a QSettingsben marad (ablakállapot, nem beállítás). A motor a `locations.temp`-et és a
`locations.capture`-t olvassa. A mappa létezését a mező ellenőrzi; nem létező rögzített mappánál a fájlablak a saját
mappából indul, és ezt a mező alatt kiírja (`AGENTS.md` §0: nincs összeomlás).

### P2 – Projekt-alapértelmezések

| Kulcs | Típus | Alap |
|---|---|---|
| `projectDefaults.preset` | választó a meglévő szekvencia-előbeállításokból | HD 1080p 23.976 (a mai alapérték) |
| `projectDefaults.sampleRate` | 44,1 / 48 / 96 kHz | 48 kHz |
| `projectDefaults.audioMaster` | mono / sztereó / 5.1 | sztereó |
| `projectDefaults.videoTracks`, `projectDefaults.audioTracks` | 0–256 | 3, 3 (a `file.newSequence` mai alapértéke) |
| `projectDefaults.previewCodec` | a meglévő előnézeti kodekek | ProRes 422 |

Hatás: a `file.newSequence` (és a New Sequence ablak) a hiányzó paramétereket ezekből veszi, a `SequenceSettings::default()` és a beégetett 3 + 3 sáv helyett.
A *Sequence Settings* ablak és a megnyitott projektek nem változnak. A betöltött régi projektfájlokra nincs hatás.

### P3 – Proxy és előnézet

| Kulcs | Típus | Alap | Hatás |
|---|---|---|---|
| `media.enableProxies` | kapcsoló | be | változatlan, csak ide költözik (a kulcs marad) |
| `proxy.newProjectIngest` | kapcsoló | ki | az új projekt Ingest Settings része bekapcsolva, „proxy készítése” művelettel indul |
| `proxy.preset` | választó a `PRESETS` proxy-előbeállításaiból | ProRes 422 Proxy, ¼ | az új projekt ingest-előbeállítása és a *Create Proxies* ablak alapértéke |
| `proxy.minWidth` | 0–8192 px | 1920 | ingestnél csak az ennél szélesebb klipek kapnak proxyt (Kdenlive „min. méret”); 0 = mind |
| `proxy.destination` | mappa | üres = `<médiamappa>/Proxies` | az új projekt ingest-célmappája |
| `proxy.findCameraProxies` | kapcsoló | be | importkor lefut a `media.findCameraProxies` (a kamerák saját proxyjai, Kdenlive K12) |

A meglévő projektek Ingest Settings része nem változik; ez csak az új projektek alapértéke és a parancsok
alapértéke. A `proxy.minWidth` új feltétel az ingestben (`proxies.rs`), egységteszttel.

### P4 – Átkódolás

| Kulcs | Típus | Alap | Hatás |
|---|---|---|---|
| `transcode.preset` | választó a `PRESETS` átkódoló-előbeállításaiból | ProRes 422 LT | a *Transcode* parancs és az ingest „átkódolás” műveletének alapértéke |
| `transcode.offerForBackendMedia` | kapcsoló | be | importkor, ha egy fájlt nem a CFA4 saját dekódere, hanem a kiegészítő háttér nyit meg (ADR 0005), a CFA4 felajánlja az átkódolást |
| `transcode.replaceInProject` | kapcsoló | be | átkódolás után a projekt az átkódolt fájlra mutat; az eredeti fájl a lemezen marad, sosem törlődik |

A felajánlás egy nem blokkoló sor a Project panel állapotsávjában („3 fájl átkódolása ajánlott”), egy kattintással
indítható háttérfeladat. Magától nem kódol át semmit (menüterv 5. alapelv).

### P5 – Külső programok (új „Rendszer” csoport)

| Kulcs | Típus | Alap |
|---|---|---|
| `externalPrograms.imageEditor` | program | üres = a rendszer alapértelmezett programja |
| `externalPrograms.audioEditor` | program | üres = a rendszer alapértelmezett programja |
| `externalPrograms.animationEditor` | program | üres = a rendszer alapértelmezett programja |
| `externalPrograms.blender` | program | üres = `blender` a `PATH`-ból, ha van |

Megvalósítás: új mezőtípus `Kind::Program` (futtatható fájl, a Qt-ban fájlválasztó és „Keresés a PATH-ban” gomb,
mellette a talált verzió vagy „nem található”). Az *Edit Original* a médiatípus szerint választ (állókép → képszerkesztő,
hang → hangszerkesztő, `.blend` → Blender, minden más → a rendszer alapértelmezése). A program a fájl útvonalát egyetlen
argumentumként kapja, shell nélkül (`QProcess.startDetached(program, [path])`), így az útvonalból parancs nem lesz.
A csoport később a Napló és diagnosztika és a Frissítések oldalt is megkapja.

### P6 – Egyszerű / Teljes felület

- `general.interfaceMode`: Teljes (alap) / Egyszerű, az Általános oldalon (menüterv: OpenShot General, VISION
  kezdőbarát mód).
- Egyszerű módban (D3 javaslata): egy új „Simple” munkaterület (Project, Source/Program monitor, Timeline, Export),
  a többi panel elrejtve, de a Window menüből megnyitható. A menük teljesek maradnak, így minden parancs és
  automatizálási azonosító elérhető (menüterv 7. alapelv).
- Váltáskor a mostani elrendezés elmentődik, visszaváltáskor visszaáll.

## 4. Minden oldalra

- Fordítás: minden új felirat a 32 nyelvre (`i18n/*.tsv`), ahogy a HW-004-ben.
- Automatizálási azonosítók: a séma szerinti `settings.<kulcs>`, plusz `settings.externalPrograms.<id>.find`,
  `settings.locations.<id>.browse`.
- Dokumentáció: [`docs/settings-menu.md`](../settings-menu.md) csoporttáblája és új szakaszai, [`docs/qt-gui.md`](../qt-gui.md).
- Képernyőképek: `cfa4-qt --smoke --screenshot` minden új oldalról.

## 5. Sorrend és PR-ok

| PR | Tartalom | Kockázat |
|---|---|---|
| G | P1 Helyek + P5 Külső programok (új Rendszer csoport, `Kind::Program`) | külső program indítása: shell nélkül, egy argumentummal |
| H | P2 Projekt-alapértelmezések | nincs |
| I | P3 Proxy és előnézet + P4 Átkódolás (közös ingest-alapértékek, `proxy.minWidth`) | nincs |
| J | P6 Egyszerű / Teljes felület | nincs |

Mindegyik `main`-ből ágazik, ha addig a HW-002 (#1882) bekerül; ha nem, a #1882 ágára épül, ahogy a HW-003 PR-jai.
Kapuk minden PR előtt: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, ruff, mypy, pytest.

## 6. Bizonyíték

- Motor: egységtesztek minden új kulcsra (séma, alapérték, érvényesítés) és a hatásokra: új projekt a
  Projekt-alapértelmezésekkel; ingest a `proxy.minWidth` alatt és felett; Edit Original programválasztása
  médiatípus szerint (a futtatás tesztben cserélhető).
- Qt: offscreen tesztek az oldalakra, a `start_dir` segédre, a nem létező mappa és a nem található program esetére.
- Valódi gép: a referenciagépen ([`docs/development/reference-machine.md`](../development/reference-machine.md))
  egy valódi proxy-ingest és egy Edit Original futás GIMP-pel vagy Audacityvel, ha telepítve van. Ha nem fut le, sort kap a
  [`docs/development/deferred-physical-tests.md`](../development/deferred-physical-tests.md) listában.

## 7. Döntések (eldöntve 2026-11-28, a javaslat szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | Jó-e a hat oldal, és a Modellek, Napló, Frissítések külön tervben jöjjön? | Igen. |
| D2 | A Külső programok új „Rendszer” csoportba kerüljön (a menüfa szerint), vagy az Általános csoportba? | Új Rendszer csoport, a menüfa szerint. |
| D3 | Egyszerű módban csak a panelek tűnjenek el (menük teljesek), vagy a haladó menüpontok is? | Csak a panelek: így minden parancs elérhető marad, és az ügynökök sem veszítenek automatizálási azonosítót. |
| D4 | Átkódolást a CFA4 csak felajánljon a kiegészítő háttérrel nyitott fájlokra, vagy legyen „mindig magától” lehetőség is? | Csak felajánlja (menüterv 5. alapelv: nincs rejtett csere). |
| D5 | A proxy minimális szélessége 1920 px legyen (4K és nagyobb kap proxyt), vagy 0 (minden klip)? | 1920 px. |

## 8. Napló és diagnosztika, Verziók (FINAL 1.1, jóváhagyva 2026-12-19)

### 8.1. Miért ez a következő lépés

A projekt minden jóváhagyott terve elkészült és a `main`-ben van: HW-002…HW-008, a PAGES-001 P1–P6 és a HW-009
(a HW-004 10. fejezete; Gazda-issue #860, lezárva 2026-12-17). A menüterv ([`CFA4-SETTINGS-MENU-001.md`](CFA4-SETTINGS-MENU-001.md))
még hiányzó elemei a 2026-12-19-i `main` (`f6c951f4`) szerint:

| Menütervi elem | Kié | Itt |
|---|---|---|
| Gyorsítók: családonkénti eszközválasztás, gyártóhoz kötött hátterek | `CFA4-ACCEL-G5-REMAINING-001` R1/a–R1/b (fut) | nem nyúlunk hozzá |
| Kijelzők: külső videókimenet (Blackmagic) | `CFA4-DECKLINK-READY-001` | nem |
| Felvétel: kamera, képernyő, hang; alapértelmezett webkamera | `CFA4-LIVE-STUDIO-001` (HW-005 D3) | nem |
| Vezérlőeszközök: jog/shuttle, vezérlőfelületek | `CFA4-HW-CONTROL-SURFACES-001` | nem |
| Helyi MI csoport, Modellek, kijelző-GPU védelme | MI-projektek (AI_modules) | nem |
| Fiókok és tokenek | külön security-projekt (Secret Broker) | nem |
| GPU Unlock telepítő | feltétele nem teljesül (HW-003 D6, HW-007) | nem |
| PTP/MTP saját eléréssel (libgphoto2) | HW-006 D3: csak ha a gvfs nem elég | nem |
| **Napló és diagnosztika, Frissítések** | ez a terv (D1 szerint „külön terv”; az R1.14b miatt ez a fejezet) | **igen** |

Más projekt nem foglalkozik naplószinttel, diagnosztikai csomaggal vagy verziólistával (keresés a `docs/plans/`
és a nyitott PR-ok között, 2026-12-19). Ez az utolsó, gazdátlan oldalpár a menütervben, root nélkül és a felhős
gépen is teljesen tesztelhető.

### 8.2. Kiinduló állapot (`main`, `f6c951f4`)

- **A Qt-szerkesztő motorja nem naplóz.** Az egui-alkalmazásnak van naplózója (`apps/cfa4/src/logging.rs`:
  `RUST_LOG`-szűrő, `<adatmappa>/Logs/cfa4.log`), de a Qt GUI motorja, a `cfa4-cli serve`, nem telepít naplózót,
  így a motor `log::info!`/`log::warn!` sorai (például hogy az FFmpeg vagy a GStreamer lett-e a kiegészítő háttér,
  miért CPU-n fut az export) elvesznek. A GUI a motor standard hibakimenetét csak hibaként mutatja (`engine.py`,
  `__stderr__`).
- **A Python-oldal összeomlásnaplója megvan:** `python/cfa4_qt/crash.py`, `<adatmappa>/Logs/crash-<nap>.log`.
- **Verziók:** a GUI verziója `cfa4_qt.__version__`, a motoré `cfa4-cli --version`; az FFmpeg és a GStreamer
  állapota a `media.backends` / `cfa4-cli media-backends` adatában van (Médiaháttérek ablak, más projekt).
  Egy helyen, másolható formában ma sehol nincs meg.
- **Frissítési mechanizmus nincs:** a CFA4 nem ellenőriz és nem tölt le frissítést, és nincs kiadási csatornája,
  amelyre egy „Frissítési csatorna” mező hatna.
- **FPS-kijelzés:** a monitor `PlaybackMeter`-e méri a megjelenített és eldobott képkockákat (`perf.stats`), de a
  képernyőn nem mutatja.

### 8.3. Hatókör

| # | Oldal | Csoport | Mit tud |
|---|---|---|---|
| P7 | **Napló és diagnosztika** (`diagnostics`) | Rendszer | Naplószint, naplómappa megnyitása, diagnosztikai csomag készítése |
| P8 | **Verziók** (`versions`, a menüterv „Frissítések” helyett, D7) | Rendszer | Csak olvasó lista: CFA4, motor, Qt/PySide6, Python, FFmpeg, GStreamer; „Másolás” gomb |

**Nincs benne:** frissítés keresése vagy letöltése, frissítési csatorna (D7); FPS-kijelzés a monitoron (D8);
hálózati küldés (a csomag soha nem megy el magától); egui (nem bővítjük); root; új függőség.

**R8 (technológiaintegráció):** új alkalmazás, könyvtár vagy függőség nem kerül be (Rust: a meglévő `log` crate;
Python: a szabványos `zipfile`), ezért a 7 lépéses integrációs folyamat nem indul.

### 8.4. P7 – Napló és diagnosztika

**Új kulcs** (motor-séma, új `diagnostics` kategória a `system` csoportban):

| Kulcs | Típus | Alap | Hatás |
|---|---|---|---|
| `diagnostics.logLevel` | választó: Figyelmeztetés / Információ / Hibakeresés | Figyelmeztetés | a motor naplószintje; a `RUST_LOG`, ha meg van adva, felülírja |

**Motor (`apps/cfa4-cli`):**

- A `serve` indulásakor saját naplózó: `<adatmappa>/Logs/engine-<nap>.log`, időbélyeggel és célponttal
  (target). A szintet a `diagnostics.logLevel` adja; `prefs.set` után azonnal érvényes (`log::set_max_level`),
  újraindítás nélkül.
- Korlátok (R2.4): fájlonként legfeljebb 10 MiB (utána a nap hátralévő részére nem ír, egy záró sorral jelzi);
  a 14 napnál régebbi `engine-*.log` törlődik indításkor. Írási hiba nem végzetes: a naplózó csendben kikapcsol (R2.1).
- A naplózó kódja a `cfa4-cli`-ben készül (D6); az egui `apps/cfa4/src/logging.rs` változatlan marad.

**Qt-oldal (`python/cfa4_qt/panels/settings_diagnostics.py`):**

- A szint választója a sémából jön (a Custom sor nélkül, mint a többi sémamező).
- *Naplómappa megnyitása* gomb (`QDesktopServices.openUrl`), mellette a mappa útvonala és a mai naplófájlok mérete.
- *Diagnosztikai csomag készítése…*: a felhasználó által választott helyre egy `.zip`:
  - az utolsó 7 nap `engine-*.log` és `crash-*.log` fájljai;
  - a `hardware.inventory` és a `media.backends` válasza JSON-ként;
  - a P8 verziólistája;
  - a beállítások (`prefs.get`), a saját mappára mutató útvonalakban a felhasználó saját mappája `~`-ra cserélve.
  - **Nem kerül bele:** médiafájl, projektfájl, token vagy jelszó, környezeti változó.
  - Méretkorlát 50 MiB; ha a naplók nagyobbak, a legrégebbiek maradnak ki, és ezt a csomag `README.txt`-je kiírja.
  - A csomag elkészülte után a mappát megnyitja; a CFA4 sehová nem küldi el.
- Object nevek: `settings.diagnostics.openLogs`, `settings.diagnostics.bundle`, `settings.diagnostics.logPath`.
  Mindhárom automatizálható (nem `human_only`: nem jóváhagyás és nem végrehajtási engedély, R5.12). A csomag
  készítése a vezérlőcsatornán `diagnostics.bundle` parancsként is elérhető, a célútvonallal paraméterként.

### 8.5. P8 – Verziók

- Csak olvasó táblázat: CFA4 (GUI), motor (`cfa4-cli`), Qt, PySide6, Python, FFmpeg (verzió és a
  `packaging/ffmpeg-version.env` szerinti címke, ha a CFA--ffmpeg kiadásából jön), GStreamer, és hogy a korlátozott
  kodekek (x264, x265) telepítve vannak-e. Az adat a meglévő `media.backends`-ből és egy új, kis
  `app.versions` serve-metódusból jön (a motor verziója és a fordításkori Rust-verzió).
- *Másolás* gomb: a teljes lista szövegként a vágólapra (hibajelentéshez).
- A Médiaháttérek ablakra hivatkozás (a háttér kapcsolása ott marad, más projekt).
- Object nevek: `settings.versions.table`, `settings.versions.copy`.

### 8.6. Sorrend és PR-ok

| PR | Tartalom | Root |
|---|---|---|
| O | P7 motor: naplózó a `cfa4-cli serve`-ben, `diagnostics.logLevel` a sémában, motor-tesztek | nem |
| P | P7 Qt-oldal + diagnosztikai csomag + P8 Verziók oldal, `app.versions`, Python-tesztek, 32 nyelvű fordítás | nem |

Egyik sem kockázatos a §2.9 szerint (nincs root, nincs hálózat, nincs új függőség), ezért CodeRabbit-ellenőrzést nem
kér. Mindkettő friss `main`-ből indul, egymás után (a P az O-ra épül, a lánc a HW-003…008 mintáját követi).
**R1.11:** a nyitott PR-ok száma 2026-12-19-én 54 (≥ 30), ezért a fejlesztés a jóváhagyás után is csak akkor
indul, ha a szám 30 alá csökken, vagy ha a tulajdonos kifejezetten kéri (D9).

### 8.7. Bizonyíték

- Rust: a naplózó tesztjei ideiglenes mappában (szintváltás futás közben, a 10 MiB-os korlát, a 14 napos törlés,
  írhatatlan mappa → nincs pánik); a séma-teszt (`settings_tests.rs`) az új kulcsra.
- Python: offscreen tesztek a két oldalra; a csomag tartalma (benne vannak a naplók és a JSON-ok; nincs benne a
  saját mappa teljes útvonala; a méretkorlát); hamis motorválaszokkal.
- Kapuk: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, ruff, mypy (az új fájlok
  szigorúan), pytest; képernyőkép a két oldalról `--smoke --screenshot`-tal a projekt `settings-menu/` mappájába.
- Valódi gép: a referenciagépen ([`docs/development/reference-machine.md`](../development/reference-machine.md)) egy
  valódi csomag a valódi FFmpeg- és GPU-adatokkal; ha a felhős gépen nem fut le, sort kap a
  [`docs/development/deferred-physical-tests.md`](../development/deferred-physical-tests.md) listában.

### 8.8. Döntések (eldöntve 2026-12-19, a javaslat szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D6 | A motor naplózója a `cfa4-cli`-ben készüljön, vagy az egui-alkalmazás `logging.rs`-e kerüljön át egy közös crate-be? | A `cfa4-cli`-ben: az egui-kódhoz nem nyúlunk (R5.7, István korábbi döntése). |
| D7 | A „Frissítések” oldal helyett most csak „Verziók” legyen (csatorna és frissítéskeresés nélkül)? | Igen: frissítési mechanizmus nincs, hatás nélküli mezőt nem veszünk fel; a csatorna akkor jön, ha lesz kiadási csatorna. |
| D8 | Az FPS/eldobott képkocka kijelzés ebbe a tervbe kerüljön? | Nem: az a monitor menüjébe való (a Premiere-elrendezés szerint), nem a Beállításokba; külön feladat. |
| D9 | Induljon-e a fejlesztés a jóváhagyás után akkor is, ha 30-nál több PR van nyitva (R1.11)? | Igen (a tulajdonos 2026-12-19-i „mehet”-je): a két PR kicsi, és nem ütközik más projekttel. |

### 8.9. Jóváhagyás

- [x] A 8. fejezet jóváhagyva (FINAL 1.1, István, 2026-12-19: „jóváhagyom véglegesítsd mehet”)

## Változásnapló

- 2026-11-28: FINAL 1.0 (D1–D5 a javaslat szerint).
- 2026-12-19: 8. fejezet (TERVEZET 0.1): Napló és diagnosztika és Verziók oldal a Rendszer csoportban, a D1
  szerinti „külön terv” az R1.14b miatt e fájl fejezeteként.
- 2026-12-19: a 8. fejezet FINAL 1.1; a tulajdonos jóváhagyta, D6–D9 a javaslat szerint.
