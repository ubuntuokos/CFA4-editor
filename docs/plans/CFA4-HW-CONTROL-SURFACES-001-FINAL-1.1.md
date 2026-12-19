<!-- Véglegesítve: István jóváhagyta 2026-12-07-én az újraírt, változatlan tartalmú szöveget. Az eredeti claude.ai dokumentum (rev 28) szövege; a diagramok (pl. a §9 ütemterv, a folyamatmodell) helyén csak a feliratuk áll. -->

# CFA4-HW-CONTROL-SURFACES-001 – FINAL 1.1 (jóváhagyott, végleges)

2026-10-31 · Horváth H. István

## Dokumentumadatok

| Mező | Érték |
|---|---|
| Azonosító | CFA4-HW-CONTROL-SURFACES-001 |
| Cím | Univerzális többgyártós hardvervezérlő rendszer |
| Verzió | FINAL 1.1 – jóváhagyott, végleges (a FINAL DRAFT 1.0 pontosított változata; 2026-11-13: AJAZZ-kiegészítés, l. §12.2) |
| Projekt | CinemaFundArchitecture4 (CFA4), repó: `ubuntuokos/CinemaFundArchitecture4` |
| Kapcsolódó dokumentumok | CFA4-HW-STREAMDECK-001 (Elgato almodul), ADR F8 (Qt6 / Rust motor), `docs/qt-gui.md`, `docs/settings-menu.md`, `docs/licensing.md`, `docs/hardware-parity.md` |
| Célplatform | Ubuntu 26.04 LTS és változatai, amd64; KDE Plasma / Wayland |
| Felület | Kizárólag Qt6 (PySide6, Qt Widgets); egui nem készül |
| Prioritás | A Qt6 GUI után azonnal |
| Állapot | Jóváhagyva (István, 2026. október 31.); a fejlesztés a Qt6 GUI után az M0 audittal indul |

## Jóváhagyási összefoglaló

A CFA4 egy egységes vezérlőfelület-rendszert kap, amely a Stream Deck mellett a kreatív és videós vezérlőpultokat is kezeli, kizárólag a CFA4-ben elérhető funkciókhoz. Az eszközök egyenként, a beszerzés és a tesztelők ütemében kerülnek be, a katalógus viszont az első naptól mutatja a tervezett eszközöket.

A jóváhagyással elfogadott fő döntések:

- **Folyamatmodell:** adaptercsaládonként külön Rust gyermekfolyamat (`cfa4-cli surfaces --adapter <család>`) és egy registry-folyamat. A Qt6 GUI indítja és felügyeli őket, JSON-sorokkal kommunikál velük, ahogy a `cfa4-cli serve` motorral.
- **Műveletek:** egy gomb a motor parancsregiszterének egy parancsát hívja (`engine.execute`). Nincs párhuzamos műveletrendszer.
- **Támogatottság:** három dimenzió (cél, bizonyítottság, kapcsolat). A modell státusza a funkciónkénti bizonyítékokból számolódik, nem kézzel írt mező.
- **Kapuzás:** alapból csak VERIFIED és PARTIAL funkció állítható be; az UNTESTED a „Kísérleti funkciók” kapcsoló mögött.
- **Bizonyíték:** géppel olvasható hardverteszt-riport a `docs/audit/hw/` mappában, a Diagnosztika lap varázslójával készül.
- **Útemezés:** függőleges MVP-szelet (mag, virtuális deck, első Stream Deck modellek), majd eszközönkénti bővítés; minden fázis kapuval zárul.

A dokumentum önmagában nem ad felhatalmazást a fejlesztés indítására; ahhoz a 12. fejezet jóváhagyási bejegyzése kell.

## 1. Cél és hatókör

A CFA4 rendelkezzen egységes hardvervezérlő-kezelővel, amely a Stream Deck eszközökön kívül az alternatív, kreatív munkához és videógyártáshoz használható vezérlőpultokat is támogatja. A hardvert a CFA4-en belül állítjuk be, kizárólag a CFA4-ben elérhető funkciókhoz.

**Kötelező alapelv:** az eszköz felvétele a katalógusba nem jelenti a működőképesség igazolását. A CFA4 minden eszköznél és funkciónál megmutatja a tényleges támogatottságot, és nem kínál végrehajtható beállításként olyan funkciót, amelyhez nincs működő adapter vagy sikeres ellenőrzés (kivétel: a 3.4 szerinti kísérleti mód).

### 1.1. Műveletek köre

- Egy vezérlőelem a motor parancsregiszterének egy parancsát vagy egy makrót indíthat (a makró is csak CFA4-parancsokból áll).
- A CFA4 saját ablakainak műveletei (bezárás, váltás a CFA4 ablakai és munkaterületei között) normál CFA4-parancsok, az MVP részei.
- Más alkalmazások ablakainak kezelése az M6 után, opcionális „Asztali műveletek (KDE)” csomagként jöhet, a KDE globális gyorsbillentyű-szolgáltatásán (kglobalaccel) keresztül, alapból tiltva, külön engedéllyel.
- A „munkaterület” mindig a CFA4-n belüli munkaterületet jelenti.
- Shell-parancs, billentyű-befecskendezés és uinput nem része a rendszernek.

### 1.2. Hatókörön kívül (külön tervek)

Az alábbiak egyenként saját tervet kapnak, ez a specifikáció nem tárgyalja őket:

- rajztáblák;
- rajzmonitorok (a rajztábláktól is külön);
- fényképezőgépek;
- videókamerák;
- webkamerák;
- joystickok és játékvezérlők;
- Blackmagic-hardverek (pl. DaVinci Speed Editor): külön szekció, az ütemezés legvégén.

### 1.3. Fokozatos beépítés

Az eszközök nem egyszerre kerülnek be. Mindig az az eszköz következik, amelyik beszerezhető, vagy amelyikhez van tesztelő; egy modell beépítése önálló kör, amely a többit nem blokkolja. A katalógus a tervezett eszközöket kezdettől megjeleníti, „Tervezett” címkével.

## 2. Eszközkatalógus

A katalógus az 1.0 tervezet összes eszközét tartalmazza, kiegészítve a Mackie Control felületekkel, a jog/shuttle kerekekkel, az X-keys-szel, a SpaceMouse-szal és az átirat-lábkapcsolóval. A „Cél” fejlesztési szándék, nem kompatibilitási állítás. A fázis alapértelmezés: a tényleges sorrendet a beszerzés dönti el (1.3).

| Család | Modellek | Cél | Adapter | Átvehető forrás (licenc) | Fázis |
|---|---|---|---|---|---|
| Elgato Stream Deck | Original, V2, MK.2 (scissor is), Mini, Mini MK2, Discord, XL, XL V2, Pedal, +, + XL, Neo, Modules | Teljes (Neo, Modules: teljesre törekvő) | `elgato` | [rust-elgato-streamdeck](https://github.com/OpenActionAPI/rust-elgato-streamdeck) (MPL-2.0), közvetlen függőség | M2 (első modellek), M6 (maradék) |
| Elgato Stream Deck Studio | Studio | Teljesre törekvő | `elgato` | [StreamController](https://github.com/StreamController/StreamController) (GPL-3.0), Rustra írva | M6 |
| Loupedeck és Razer | Live, Live S, CT, Razer Stream Controller, Stream Controller X | Teljes (CT: részlegesből teljesre) | `loupedeck` | [LoupixDeck](https://github.com/RadiatorTwo/LoupixDeck/wiki), [foxxyz/loupedeck](https://github.com/foxxyz/loupedeck) (MIT), Rustra írva | M5 |
| MiraBox-család | AJAZZ AKP153, AKP153E, AKP03/03E/03R, AKP05/05E, AKP05E Pro, AKP815; MiraBox HSV293S, N3, N3E, N3EN, N4; SOOMFON; Redragon SS-550 | Modellfüggő | `mirabox-family` | [mirajazz](https://docs.rs/crate/mirajazz/latest/source/README.md) (MPL-2.0, ellenőrizve 2026-11-06), közvetlen függőség; ajazz-control-center (GPL-3.0) referencia és átvehető forrás | M5 |
| TourBox | Neo, Elite, Elite Plus, Lite | Teljesre törekvő | `tourbox` | [tuxbox](https://github.com/AndyCappDev/tuxbox) (MIT, Python), Rustra írva | M6 |
| Xencelabs Quick Keys | Quick Keys | Teljesre törekvő | `xencelabs` | [xencelabs-quick-keys](https://www.lib.rs/crates/xencelabs-quick-keys) (licenc nincs feltüntetve: átvétel csak tisztázás után) | M6 |
| Mountain DisplayPad | DisplayPad | Teljesre törekvő | `mountain` | [mountain-displaypad](https://npmjs.com/package/mountain-displaypad) (MIT) | M6 |
| Logitech MX Creative Console | Keypad, Dialpad | Teljesre törekvő | `logitech-creative` | Nyílt Linux-megoldás nem ismert; protokollvizsgálat | PLANNED |
| Mackie Control / HUI | pl. Behringer X-Touch, X-Touch Mini, iCON | Teljesre törekvő | `midi` + MCU-réteg | Szabványos MIDI-protokoll | M3 |
| Jog/shuttle | Contour ShuttlePRO v2, ShuttleXpress | Teljes | `generic-hid` | Szabványos HID | M3–M4 |
| X-keys | P.I. Engineering gombmezők, jog/shuttle változatok | Teljesre törekvő | `xkeys` | `@julusian/xkeys` (Node.js) referencia | M5–M6 |
| 3Dconnexion SpaceMouse | SpaceMouse család | Teljesre törekvő | `spacenav` | `spacenavd` (nyílt) | M6 |
| QMK, VIA, DIY HID | billentyűzetek, makrópadok, leíróalapú HID | Közvetett / modellfüggő | `generic-hid`, `qmk-via` | Kernel HID; VIA csak kiosztás kiolvasására | M3–M4 |
| USB pedálok, átirat-lábkapcsoló | pl. Infinity USB | Teljes | `generic-hid` | Szabványos HID | M3 |
| MIDI-vezérlők (külön ágon, saját tervben) | Note, CC, programváltás; konkrét típusok Istvántól | Teljes | `midi` | Szabványos MIDI (ALSA) | M3 |
| OSC | konfigurálható címek | Teljes | `osc` | Szabványos OSC | M3 (alapból tiltva) |
| Bitfocus Companion, Companion Satellite | hálózati együttműködés, távoli felületek | Teljesre törekvő | `companion` | Companion (MIT) | M6 (alapból tiltva) |
| Virtuális deck | szoftveres gombpanel, tetszőleges rács, több példány | Teljes | `virtual` | saját | M1 |
| Telefonos / táblagépes vezérlő | helyi hálózati felület | Opcionális | `remote` | saját | M7 (alapból tiltva) |

**Azonosítás:** VID/PID csak az adapter forrásából vagy valós eszközről kerül a katalógusba. Ahol ez nincs meg, a bejegyzés `identification = UNCONFIRMED` jelölést kap (pl. Stream Deck + XL és Modules pontos azonosítói, SOOMFON-változatok, SS-550 protokollja).

**Rendszerszintű út:** ahol az eszköznek kernel- vagy felhasználói térbeli drivere van (pl. QMK, pedálok, TourBox a tuxbox-szal), az eszköz adapter nélkül is működhet közvetetten, a CFA4 billentyűparancsain keresztül (8.3). A katalógus ezt a `system_path` mezőben rögzíti: `none`, `kernel_hid_input` vagy `userspace_uinput`.

**AJAZZ / MiraBox kiegészítés (2026-11-13):** az [Aiacos/ajazz-control-center](https://github.com/Aiacos/ajazz-control-center) repó (GPL-3.0, C++20 + Qt6/QML, alfa) eszközmátrixa a `mirabox-family` katalógussorainak kiinduló forrása: VID:PID párok, gombkép-méretek és -forgatások, firmware-változatok ([docs/protocols/streamdeck](https://github.com/Aiacos/ajazz-control-center/tree/main/docs/protocols/streamdeck)). Ott hardveren működő: AKP153/153E, AKP03/03E/03R. Részleges: AKP05E (a demó SKU bemenete nem érhető el) és MiraBox N3. A többi csak váz. Az AKP815 nem mirajazz-protokollú (800×480 sáv, saját v1-API), ezért a `mirabox-family` adapteren belül külön modellként kezelendő. Ezek az adatok a katalógusba legfeljebb UNTESTED szinttel kerülnek, a saját riport (§4) nélkül nem lépnek feljebb.

## 3. Támogatottsági modell

Három független dimenzió van. Kézzel csak a támogatási cél és az adapter funkciódeklarációja írható, a modellállapot mindig számolt érték.

### 3.1. Dimenziók

| Dimenzió | Szint | Értékek | Forrás |
|---|---|---|---|
| Támogatási cél | modell | FULL, BEST_EFFORT, MODEL_DEPENDENT, INDIRECT | katalógus |
| Bizonyítottság | vezérlőelem × funkció | VERIFIED, PARTIAL, UNTESTED, UNSUPPORTED, NOT_APPLICABLE, BLOCKED | adapterdeklaráció + bizonyíték |
| Bizonyítottság | modell | PLANNED, EXPERIMENTAL, PARTIAL, VERIFIED, BLOCKED, UNAVAILABLE | számolt (3.2) |
| Kapcsolat | csatlakoztatott példány | CONNECTED, DISCONNECTED, PERMISSION_DENIED, DEVICE_BUSY, FIRMWARE_UNKNOWN, ERROR | futásidő, registry |

Példa: a Stream Deck Pedal LCD-kijelzője NOT_APPLICABLE, nem UNSUPPORTED.

### 3.2. A modellállapot számítása

A szabályok sorrendben értékelődnek, az első teljesülő dönt. A NOT_APPLICABLE funkciók kimaradnak.

- Nincs adapter → **PLANNED**; ha a katalógus rögzíti, hogy nincs elérhető útvonal → **UNAVAILABLE**.
- A modell egészét érintő aktív blokkoló bejegyzés → **BLOCKED**.
- Minden alapfunkció VERIFIED, és nincs UNTESTED funkció → **VERIFIED**.
- Legalább egy funkció VERIFIED → **PARTIAL**.
- Egyébként → **EXPERIMENTAL**.

Az alapfunkciók (`baseline`) modellenként a katalógusban vannak felsorolva; a VERIFIED modellállapot mindig erre a listára vonatkozik.

### 3.3. Vezérlőelem-típusok

| Típus | Funkciók |
|---|---|
| `lcd_key` | press, release, image, brightness |
| `key` | press, release, led |
| `encoder` | turn (relatív), press, release, led |
| `jog_wheel` | turn (relatív, nagy felbontás), touch, display |
| `shuttle` | position (rugós, abszolút), direction |
| `fader` | value (abszolút), touch, motor |
| `touch_strip` | tap, drag, image |
| `touch_screen` | tap, drag, image, multitouch |
| `info_display` | image vagy szöveg (pl. Neo infósáv, MCU kijelzősor) |
| `trackball` | két tengely, gyűrű |
| `axis` | többtengelyes bemenet (SpaceMouse) |
| `pedal` | press, release |
| `device` | identify, firmware_query, sleep, haptic, hotplug |

A vezérlőelemek külön státuszt kapnak, így egy hiányos elem (pl. a Loupedeck CT központi kereke) nem blokkolja a többit.

### 3.4. Felületi kapuzás

| Funkció állapota | Beállítható a kiosztásszerkesztőben? | Jelölés |
|---|---|---|
| VERIFIED | igen | — |
| PARTIAL | igen | figyelmeztető ikon és a korlátozás szövege |
| UNTESTED | csak a „Kísérleti funkciók” bekapcsolása után | „kísérleti” címke |
| BLOCKED | nem; szürkén, az okkal | ok és hivatkozás |
| UNSUPPORTED | nem; szürkén | „nem támogatott” |
| NOT_APPLICABLE | nem jelenik meg | — |

Az állapot mindig ikonnal és szöveggel jelenik meg, soha nem csak színnel.

## 4. Bizonyíték és ellenőrzés

Egy funkció akkor VERIFIED, ha van rá érvényes CFA4-riport a `docs/audit/hw/` mappában. A riport verziókezelt YAML, így a támogatási állapot minden modellnél auditálható.

### 4.1. Kategóriák

| Kategória | Forrás | Adhat VERIFIED-et? |
|---|---|---|
| `cfa4-hil` | Valódi eszközön, a varázslóval vezetett teszt a célplatformon | igen |
| `cfa4-ci` | Automatikus teszt felvett USB-forgalommal vagy szimulált eszközzel | csak protokollszintű funkcióra; fizikai funkcióhoz HIL kell |
| `external` | Más projekt támogatási állítása | nem; legfeljebb EXPERIMENTAL |

### 4.2. Kötelező tartalom

Gyártó, modell, változat; USB VID/PID; firmware-verzió, ha lekérdezhető; adapter azonosítója és verziója; operációs rendszer, kernel, munkamenet (KDE Plasma, Wayland); CFA4-verzió (`git describe`); funkciónkénti eredmény (pass, fail, skipped, megjegyzéssel); tesztelő neve; dátum. A sorozatszám csak SHA-256 hash formában kerül a riportba, mert a repó nyilvános.

```yaml
report_id: 2026-11-14-elgato-mk2-001
category: cfa4-hil
device: { vendor: Elgato, model: elgato.streamdeck-mk2, usb: { vid: "0x0fd9", pid: "<mért>" }, serial_hash: "sha256:…", firmware: "<lekérdezett>" }
environment: { os: "Ubuntu 26.04 LTS amd64", kernel: "<uname -r>", session: "KDE Plasma, Wayland", cfa4_version: "<git describe>", adapter: { id: elgato, version: "0.3.0" } }
results:
  - { feature: lcd_key.press, result: pass }
  - { feature: lcd_key.image, result: pass }
  - { feature: lcd_key.brightness, result: skipped, note: "…" }
tested_by: "<név>"
date: 2026-11-14
```

### 4.3. Érvényesség

- Egy riport az adapter adott főverziójára érvényes. Főverzió-váltáskor a felület „újraellenőrzés szükséges” jelzést mutat.
- Eltérő firmware esetén a felület jelzi, hogy a VERIFIED állapot más firmware-re szól.
- CI-ellenőrzés: minden VERIFIED funkcióhoz léteznie kell sémaszerinti riportnak, különben a build hibás.

### 4.4. Hardverteszt-varázsló

A Diagnosztika lapon indul, a lépéseket a csatlakoztatott eszköz képességleírásából generálja:

- Azonosítás: VID/PID, firmware, sorozatszám.
- Bemenet: minden gomb, tárcsa (mindkét irány), pedál és fader egyenként; a varázsló méri, megérkezett-e a várt esemény.
- Kimenet: sorszámozott tesztkép, színes LED, fényerőlépcsők, motoros fader; a tesztelő igen/nem válasszal igazol.
- Hotplug: lehúzás és visszadugás futó CFA4 mellett.
- Mentés: YAML-riport, amely PR-ban kerül a repóba. Külső tesztelő is beküldhet riportot, ha a varázslóval készítette.

## 5. Architektúra

Az eszközök Rust gyermekfolyamatokban futnak, adaptercsaládonként egyben; a műveleteket a motor hajtja végre, a Qt6 GUI közvetít. Ez a repó meglévő mintáját követi (ADR F8, `docs/qt-gui.md`): gyermekfolyamat, JSON-sorok stdin/stdout-on, hálózat és rendszerszolgáltatás nélkül.

_[ábra: folyamatmodell · adaptercsaládonként egy gyermekfolyamat]_

Az események balról jobbra haladnak, a kimeneti parancsok (gombkép, LED, fényerő, fader) a GUI-tól vissza a gyermekfolyamathoz.

### 5.1. Komponensek és crate-ek

| Komponens (1.0 tervezet) | Hely | Feladat |
|---|---|---|
| `cfa4-device-capabilities`, `cfa4-device-support-status` | `crates/surface-model` (L1, workspace-függőség nélkül) | Katalógus (TOML), képességleírás, státuszszámítás, riportséma |
| `cfa4-device-registry`, adapterek | `crates/surfaces` (L5, mint a `platform`) | udev-figyelés, stabil azonosító, adapterek, HID és soros I/O |
| Gyermekfolyamat-belépési pont | `apps/cfa4-cli`: `surfaces --registry`, `surfaces --adapter <család>` | Protokoll, eszközönkénti szálak |
| `cfa4-control-surface-manager`, `cfa4-control-action-router` | `python/cfa4_qt/surfaces/` | Felügyelet, esemény → parancsazonosító, gombképek renderelése |
| `cfa4-control-profiles`, `cfa4-control-macros` | profilséma a `surface-model`-ben, kezelés a GUI-ban | Profilfájlok, import/export, verziózás, makrófuttatás |
| `cfa4-control-diagnostics` | `surfaces` + GUI | Nyers eseménynapló, varázsló, hibakódok |
| `cfa4-control-qt6` | `python/cfa4_devtools/qt_settings.py`, „Hardware & Devices” csoport | Vezérlők oldal |

Az új crate-eket a `cargo xtask layers` rétegszabályába is fel kell venni.

### 5.2. Adapterek

Adaptercsaládok: `elgato`, `loupedeck` (a Razer Stream Controllerrel együtt), `mirabox-family` (AJAZZ, MiraBox, SOOMFON, Redragon, modellenkénti eltérésekkel), `tourbox`, `xencelabs`, `mountain`, `logitech-creative`, `xkeys`, `spacenav`, `qmk-via`, `generic-hid`, `midi` (MCU-réteggel), `osc`, `companion`, `virtual`, `remote`. Mindegyik külön fejleszthető, tesztelhető és letiltható; az opcionális telepítés Cargo feature-ökkel történik.

A `mirabox-family` adapterfolyamat mintája az ajazz-control-center `streamdock-host` segédprogramja (kb. 550 sor Rust a mirajazz fölött, JSON sorok stdin/stdout-on): ez megerősíti a `cfa4-cli surfaces --adapter` modellt. Átvett szabály: eszközönként egyetlen, hosszan élő kapcsolat, és a mirajazz `initialize()` (`CRT DIS`) csak egyszer fut, mert a gyakori nyitás-zárás a panelt lefagyaszthatja. A kimeneti parancsok (fényerő, gombkép) modellenként a „Kísérleti funkciók” kapcsoló mögött maradnak, amíg hardveres riport nem igazolja őket.

```rust
trait SurfaceAdapter: Send {
    fn id(&self) -> &'static str;
    fn version(&self) -> Version;
    fn matches(&self, dev: &UsbIdentity) -> Option<ModelId>;
    fn open(&mut self, dev: &UsbIdentity) -> Result<DeviceHandle, AdapterError>;
    fn poll(&mut self, h: &DeviceHandle) -> Result<Vec<RawEvent>, AdapterError>;
    fn apply(&mut self, h: &DeviceHandle, cmd: OutputCommand) -> Result<(), AdapterError>;
    fn close(&mut self, h: DeviceHandle);
}
```

### 5.3. Eseménymodell

- **Nyers bemenet (adapter):** `KeyDown`, `KeyUp`, `EncoderTurn` (lépésszámmal), `EncoderPress`, `EncoderRelease`, `JogTurn`, `ShuttlePosition`, `FaderValue`, `FaderTouch`, `TouchStart`, `TouchMove`, `TouchEnd`, `PedalDown`, `PedalUp`, `Axis`, `MidiMessage`.
- **Számolt események (központi normalizáló):** `LongPress`, `DoublePress`, érintőgesztusok; a küszöb profilonként állítható, így minden gyártónál egyforma.
- **Eszközesemények:** `DeviceConnected`, `DeviceDisconnected`, `DeviceError` gépi hibakóddal (`PERMISSION_DENIED`, `DEVICE_BUSY`, `FIRMWARE_UNKNOWN`, `PROTOCOL_MISMATCH`, `IO_TIMEOUT`).
- **Kimeneti parancsok:** `SetKeyImage`, `SetLcdRegion`, `SetLed`, `SetBrightness`, `SetFader`, `SetScribble`, `Haptic`, `Clear`, `Sleep`. Amit a modell nem támogat, azt a GUI el sem küldi.
- **Visszajelzés:** a gombkép és a fader a motor állapotát követi (pl. kapcsoló állapota, mixerfader automatizáláskor); a GUI a motor eseményeire (`projectChanged` és új állapotesemények) frissít.

### 5.4. Hibaizoláció

- Egy adaptercsalád összeomlása csak a saját eszközeit érinti. A GUI exponenciális visszalépéssel újraindítja; 5 sikertelen próba után a család eszközei BLOCKED futásidejű állapotot kapnak.
- Családon belül eszközönként külön szál, `catch_unwind` határral.
- A repó „soha ne omoljon össze” szabálya teljes egészében érvényes (AGENTS.md §0): nincs `unwrap`, `expect`, `panic!`, `unsafe`; az eszközről érkező minden bájt ellenséges bemenet. A protokollelemzők fuzz-tesztet kapnak.
- Egy folyamat csak akkor indul, ha a registry olyan eszközt lát, amelyet kezel, és leáll, ha az utolsó ilyen eszköz is levált.

### 5.5. Jogosultság, Wayland, csomagolás

- **udev:** a .deb csomag `70-cfa4-control-surfaces.rules` fájlt szállít `TAG+="uaccess"` szabályokkal, csak a katalógus VID/PID párjaira. Más csomagformátumnál a felület mutatja a szabályt, és csak külön jóváhagyással, `pkexec`-kel telepíti.
- **Root nélkül:** minden folyamat a felhasználó jogával fut.
- **Wayland:** a műveletek belső parancsok, billentyű-befecskendezésre nincs szükség.
- **Csomagolás:** a .deb az elsődleges. Flatpak esetén a hidraw-hozzáférés `--device=all` jogot igényel, és az udev-szabályt a hosztra kell telepíteni; ezt az AC-12 elvárt eredményeként rögzítjük.

## 6. Qt6 kezelőfelület

Hely: **CFA4 → Beállítások → Hardver → Vezérlők**, a meglévő Beállítások ablak „Hardware & Devices” csoportjában. Kizárólag PySide6 / Qt Widgets; az egui felület nem bővül.

### 6.1. Lapok

| Lap | MVP-ben (M1–M2) | Tartalom |
|---|---|---|
| 1. Összes eszköz | igen | A teljes katalógus, csatlakoztatástól függetlenül. Szűrők: gyártó, eszköztípus, támogatottság, vezérlési képesség, csatlakozási mód. Külön oszlop a célnak, a számolt állapotnak és a kapcsolatnak. |
| 2. Csatlakoztatott eszközök | igen | Példányonkénti kapcsolati állapot hibakóddal és teendővel (pl. DEVICE_BUSY: „A Companion használja”; PERMISSION_DENIED: „udev-szabály telepítése” gomb, jóváhagyással). |
| 3. Eszköz beállítása | igen | Megjelenítési név, fényerő, alvás, stabil azonosító, „Azonosítás” gomb (felvillantja a fizikai eszközt). |
| 4. Gomb- és tárcsakiosztás | igen | Geometriaalapú szerkesztő a képességleírásból generálva (`QGraphicsScene`); parancsválasztó a motor parancsregiszteréből. A hardveren nem létező vezérlő nem jelenik meg. |
| 9. Kompatibilitás és ismert korlátozások | igen (csak olvasható) | Funkciónkénti állapot, a hiány oka, használt adapter, utolsó teszt dátuma, riport hivatkozása. |
| 10. Diagnosztika | igen | Nyers eseménynapló, hardverteszt-varázsló, adaptercsalád újraindítása, azonosító adatok mentése. |
| 5. Profilok | részben | MVP-ben példányonként egy profil, import/export; a tíz alapprofil az M4-ben. |
| 6. Munkaterületfüggő vezérlés | M4 | CFA4-munkaterület → profil hozzárendelés. |
| 7. Makrószerkesztő | M4 | Lépéslista: CFA4-parancs, várakozás, feltétel. |
| 8. Eszközök együttműködése | M4 | Több eszköz közös lapozása, ütközések listája. |

### 6.2. Tervezett eszközök jelzése

- A még be nem épített eszköz „Tervezett” címkét kap, mellé a tervezett fázist (pl. „M5”); beállítható elem nem tartozik hozzá.
- A lista kódváltoztatás nélkül bővíthető: új eszközhöz elég egy új TOML-katalógusfájl.
- Csatlakoztatott tervezett eszköznél a felület kiírja: „A támogatás tervezett, még nem használható”, és felajánlja az azonosító adatok (VID/PID, firmware, USB-leíró) mentését beküldésre.

### 6.3. Példa: hiányzó támogatás jelzése

Eszköz: Loupedeck CT · Kapcsolat: Csatlakoztatva · Támogatottság: Részleges. Érintőgombok: ellenőrzött; forgótárcsák: ellenőrzött; központi kerék: nem teljesen ellenőrzött; haptika: nem igazolt. A példa csak a felület működését szemlélteti, nem valós CFA4-teszteredény.

### 6.4. Repószabályok a felületre

- Minden interaktív elem automatizálási azonosítót kap (`settings.surfaces.*`), a virtuális deck gombjai a vezérlőcsatornáról is nyomhatók.
- Fordítások és hibakód-üzenetek a `python/cfa4_qt/i18n` TSV-katalógusaiban; magyar és angol kötelező.
- Az eseményhurok soha nem blokkol: minden gyermekfolyamat-kérés olvasószálon és Qt-jeleken keresztül érkezik.
- Az állapotok ikonnal és szöveggel jelennek meg; a szerkesztő billentyűzettel is bejárható.

## 7. Profilok, makrók, több eszköz

### 7.1. Profilok

- Minden csatlakoztatott példány saját profilt kap, amely CFA4-munkaterülethez köthető.
- Alapprofilok (M4): Video Editing, Color Grading, Audio Editing, Subtitles, Credits & Titles, VFX, Capture & Recording, Live Production, Export & Rendering, General Workspace.
- A profil a gombok, tárcsák, faderek, érintőfelületek, pedálok és makrók kiosztását tartalmazza parancsazonosítókkal.
- Export, import és verziózás kötelező (sémaverzió a fájlban, migráció régebbi változatról).
- Ismeretlen vagy hiányzó parancsazonosító esetén az import nem vész el: az elem „Nem elérhető” állapotban marad, és a parancs megjelenésekor újra működik.

### 7.2. Makrók

- Egy makró CFA4-parancsok, várakozások és feltételek sorozata; külső parancsot nem tartalmazhat.
- A makró a motor visszavonási történetében egy lépésként jelenik meg, ha a motor ezt támogatja; ezt az M4-ben kell ellenőrizni.
- Ütközéskezelés: ugyanarra az eseményre két hozzárendelés nem menthető; a szerkesztő jelzi az ütközést.

### 7.3. Több eszköz és azonos modellek

- Nincs szoftveres felső korlát a csatlakoztatott eszközök számára; a határt a gép hardvere adja (USB-portok, hubok áramellátása, sávszélesség).
- Azonos modellből több példány is lehet, mindegyik saját profillal és funkciókkal (pl. két Stream Deck MK.2: vágás és színkorrekció).
- A profil a példány stabil azonosítójához kötődik: elsősorban a sorozatszámhoz, ahol ez hiányzik vagy ismétlődik, az USB-port útvonalához („helyhez kötött” jelzéssel).
- Egy parancs több eszközről is indítható. A gombkép-frissítés eszközönként ütemezett, így egy lassú eszköz nem fogja vissza a többit.
- Leválasztáskor a profil megmarad, és visszadugáskor automatikusan újra érvényes.

## 8. Biztonság, együttélés, licencek

A Software Coexistence & Host Non-Interference követelmény teljes egészében érvényes.

### 8.1. Kötelező szabályok

- Más alkalmazások HID- és soros eszközkezelésének tiszteletben tartása: ha más folyamat tartja nyitva az eszközt (pl. Companion, StreamController, OpenDeck, tuxbox), a CFA4 DEVICE_BUSY állapotot mutat a foglaló folyamat nevével, és nem veszi el az eszközt.
- Más vezérlőszoftverek konfigurációját a CFA4 nem olvassa át és nem módosítja.
- USB-hozzáférés ellenőrzése indításkor; udev-szabály csak külön jóváhagyással kerül a rendszerre.
- Minden folyamat root nélkül fut.
- Hálózati vezérlés (OSC, Companion, Satellite, telefonos felület) alapból tiltva; bekapcsolás után csak helyi hálózatról, hitelesítéssel és címkorlátozással.
- Firmware-frissítés ki van zárva az első fejlesztési körből. Az eszközbe író konfigurációs parancs (pl. VIA-kiosztás, gyári alvási idő) csak külön megerősítéssel küldhető.
- Adapterhiba-izoláció folyamatszinten (5.4).

### 8.2. Licencek

A CFA4 GPL-3.0-or-later (`docs/licensing.md`).

| Forrás licence | Átvehető? | Teendő |
|---|---|---|
| MIT, BSD, Apache-2.0 (pl. LoupixDeck, foxxyz/loupedeck, tuxbox, Companion) | igen | eredeti fejlécek, bejegyzés a §5 regiszterbe |
| MPL-2.0 (rust-elgato-streamdeck, mirajazz) | igen | az MPL-fájlok MPL alatt maradnak, módosításuk közzéteendő |
| GPL-3.0 (StreamController, OpenDeck, ajazz-control-center) | igen | eredeti fejlécek, regiszterbejegyzés |
| GPL-2.0-only, AGPL | nem | újraimplementálás |
| Licenc nélkül (pl. a Xencelabs-könyvtár jelenlegi állapota) | nem | tisztázás a szerzővel, vagy újraimplementálás |

A Rust-függőségeknek át kell menniük a `cargo deny check licenses` ellenőrzésen. A mirajazz licencét az M0-ban kell igazolni.

### 8.3. Rendszerszintű driverek mint közvetett út

Ha egy eszköznek rendszerszintű drivere van, szabványos billentyű- vagy egéreseményt ad, amelyet a CFA4 billentyűparancsként fogad. Az eszköz ilyenkor INDIRECT célt kap, és a felület jelzi a korlátokat:

- csak lenyomás és felengedés; kép, LED, kijelző és haptika nem vezérelhető;
- az esemény csak aktív CFA4-ablaknál érkezik meg;
- a kiosztást a driver saját programjában kell billentyűkombinációhoz rendelni, a CFA4 csak megmutatja, melyik kombináció melyik parancs;
- ha a driver fut, a CFA4 saját adaptere nem nyitja meg ugyanazt az eszközt.

Az M0 audit eszközönként megnézi (`udevadm info`, `/proc/bus/input/devices`, `evtest`), hogy létezik-e ilyen út, és az eredmény a katalógus `system_path` mezőjébe kerül.

## 9. Fejlesztési fázisok

Az első használható kiadás (MVP) az M2 végén van. A validáció minden kapunál megtörténik, nem egy záró fázisban. Az 1.0 tervezet F0–F9 fázisainak tartalma megmarad, átrendezve.

_[ábra: ütemterv · 8 fázis, fázisonkénti kapu]_

Időtartamot a terv nem rögzít: ezt az M0 audit és a beszerzett hardver határozza meg.

### 9.1. Ütemezési szabályok

- **Indulás:** az M0 és az M1 Rust része (`surface-model`, registry, virtuális deck a vezérlőcsatornán) a Qt6 GUI összefésülése előtt is indulhat. Az M1 Qt-lapjai a `cfa4/qt6-gui` ág main-be kerülése után jönnek.
- **Eszközönkénti kör:** adapter, képességleírás, varázslós teszt, riport. Az M2–M6 gyártói sorrendje csak alapértelmezés; mindig a beszerezhető, tesztelhető eszköz következik.
- **Hardver nélkül:** adapter a nyílt források alapján készülhet, de EXPERIMENTAL marad és alapból ki van kapcsolva, amíg valódi eszközön nem készül róla riport.
- **PR-rend:** egy modell vagy egy téma egy PR, friss main-ről, a `docs/coordination.md` szerint; a teljes teszt a `cfa4-full-validation` címkével fut.
- **Blackmagic-szekció:** az M7 után, külön tervben.

## 10. Elfogadási kritériumok

Minden AC mérhető formában; a számértékek jóváhagyottak (AC-05: István, 2026. október 31.).

| AC | Követelmény | Ellenőrzés |
|---|---|---|
| AC-01 | Minden felsorolt eszköztípus szerepel a katalógusban. | CI: a 2. fejezet listája és a TOML-fájlok egyeznek. |
| AC-02 | Minden eszköz megjeleníti a támogatási célt és a számolt állapotot. | GUI-teszt az Összes eszköz lapon. |
| AC-03 | A hiányzó funkciók vezérlőelemenként azonosíthatók. | A Kompatibilitás lap minden nem VERIFIED funkciónál okot mutat. |
| AC-04 | Nem igazolt funkció nem jelenik meg ellenőrzöttként. | CI: nincs VERIFIED funkció érvényes `cfa4-hil` vagy `cfa4-ci` riport nélkül. |
| AC-05 | A vezérlők CFA4-parancsot indítanak. | Gombnyomástól a parancs indításáig ≤ 30 ms (95. percentilis); gombkép-frissítés ≤ 100 ms. |
| AC-06 | Egy eszköz vagy adaptercsalád kiesése nem állítja le a többit. | Egy család folyamatának kényszerített leállítása alatt egy másik eszköz 100 egymás utáni gombnyomásából mind megérkezik. |
| AC-07 | MIDI és más vezérlők párhuzamosan működnek. | MIDI-vezérlő és Stream Deck egyidejű tesztje; minden esemény megérkezik. |
| AC-08 | Más vezérlőszoftverek nem sérülnek, konfigurációjuk nem változik. | Futó Companion mellett DEVICE_BUSY; a Companion konfigurációs könyvtárának ellenőrzőösszege változatlan. |
| AC-09 | USB-jogosultság nem települ jóváhagyás nélkül. | Teszt: a jóváhagyó párbeszéd elutasítása után nincs új fájl a `/etc/udev/rules.d` alatt. |
| AC-10 | Importált profilok hiányzó parancsai „Nem elérhető” állapotot kapnak, adatvesztés nélkül. | Import–export kör ismeretlen parancsazonosítóval; a fájl bájtra azonos marad. |
| AC-11 | A Vezérlők oldal Ubuntu 26.04 / amd64, KDE Plasma, Wayland alatt működik. | GUI-teszt offscreen és valós Wayland-munkamenetben. |
| AC-12 | A csomagok eszközhozzáférése dokumentáltan viselkedik. | .deb: udev-szabály települ, eszköz root nélkül nyitható. Flatpak, AppImage: hiányzó hozzáférésnél PERMISSION_DENIED és leírt teendő. |
| AC-13 | Hibás firmware vagy protokoll esetén konkrét hiba jelenik meg. | CI: minden `AdapterError` kódhoz van fordított, teendőt tartalmazó üzenet. |
| AC-14 | A támogatási állapot auditálható és verziózott. | Riportok a `docs/audit/hw/` alatt, sémaellenőrzéssel. |
| AC-15 | Részleges támogatás mellett a működő funkciók használhatók. | Egy BLOCKED vezérlőelem mellett a többi elem parancsot indít. |
| AC-16 (új) | Azonos modellből több példány külön profillal működik. | Két virtuális deck (CI) és ha elérhető, két azonos fizikai eszköz, eltérő kiosztással. |

## 11. Kiadási szabályok és kockázatok

### 11.1. Kiadási szabályok

- A katalógus teljes lefedése (AC-01) és a teljes hardverkompatibilitás külön mérföldkő.
- Alapból csak olyan adapter van bekapcsolva, amely legalább egy modellen teljesítette a hozzá rendelt alapfunkció-teszteket (`cfa4-hil`).
- Nem ellenőrzött eszköz látható maradhat, de csak PLANNED vagy EXPERIMENTAL minősítéssel.
- Egy modell részleges megvalósítása nem blokkolja a többi kiadását.
- A hardvermunka nem késleltetheti a Qt6 GUI és a MIDI-munka befejezését.
- A teljes támogatás kívánatos cél, nem feltételezhető tény; a részleges támogatás elfogadható, ha a működő funkciók stabilak és a korlátozások láthatók.

### 11.2. Kockázatok

| Kockázat | Hatás | Kezelés |
|---|---|---|
| Nincs fizikai eszköz vagy tesztelő egy modellhez | VERIFIED nem adható | Fokozatos beépítés a beszerzés ütemében; külső tesztelő riportja elfogadható |
| A „meglévő MIDI-vezérlés” nem található a repóban | Kettős MIDI-rendszer veszélye | Tisztázva (István, 2026. október 31.): a MIDI-vezérlők külön ágon, saját tervben készülnek; ez a terv csak a közös modellt és a `midi` adapter csatlakozási pontját rögzíti |
| A Qt6 GUI összefésülése elhúzódik | Az M1 Qt-lapjai csúsznak | A Rust rész és a vezérlőcsatornás tesztek addig is haladnak |
| Klónok azonos VID/PID-del, eltérő firmware-rel | Hibás modellfelismerés | Firmware-sztring alapú azonosítás; bizonytalan esetben FIRMWARE_UNKNOWN és kézi modellválasztás |
| Gyártói firmware-frissítés módosítja a protokollt | Korábban működő funkció elromlik | Riport firmware-hez kötve, eltérésnél figyelmeztetés; ismert hibás firmware (pl. Loupedeck 0.2.26 Linuxon) a katalógusban jelölve |
| Licencprobléma egy átvett forrásnál | Kiadási akadály | M0 licencmegfeleltetés, `cargo deny`, regiszterbejegyzés |
| `rust-elgato-streamdeck` nem támogat egy modellt (pl. Studio) | Az Elgato-család hiányos | Upstream hozzájárulás vagy saját kiegészítés; addig PLANNED |
| Más vezérlőszoftver futás közben elveszi az eszközt | Események elvesznek | Hotplug-figyelés, DEVICE_BUSY, a CFA4 nem harcol az eszközért |
| Flatpak hidraw-korlátozása | A Flatpak csomag nem tud eszközt nyitni | .deb az elsődleges; Flatpak dokumentált korlátozással az M7-ben |
| A mirajazz initialize() (CRT DIS) ismételt nyitás-zárásnál lefagyaszthatja a MiraBox-panelt | Az eszköz újracsatlakoztatásig nem reagál | Eszközönként egy hosszan élő kapcsolat az adapterfolyamatban; kimenet a „Kísérleti funkciók” mögött a hardveres riportig (§5.2) |
| Azonos VID:PID-ő AJAZZ-változatok eltérő bemenettel (pl. AKP05E demó SKU: kimenet működik, bemenet nem) | Gombnyomás nem érkezik meg, a felhasználó hibás eszközt gyanít | Firmware-sztring alapú azonosítás; ismert változat PARTIAL jelöléssel és magyarázattal a katalógusban |

## 12. Nyitott tételek, döntési napló, jóváhagyás

### 12.1. Nyitott tételek

Ezek nem blokkolják a jóváhagyást, de az M0 kimenetéhez kellenek.

- MIDI-eszközök típusai (István küldi, 2026. november 1.; a külön MIDI-tervhez).
- Beszerzett vezérlők listája (István küldi a fejlesztés indulásakor); ebből dől el az M2 első modellje.
- Tisztázva: a MIDI-vezérlőket külön ágon, külön tervben tervezzük (István, 2026. október 31.).
- A mirajazz licencének igazolása.
- Katalógustételek azonosítóinak igazolása (Stream Deck + XL, Modules, SOOMFON-változatok, Redragon SS-550).
- A javasolt kiegészítő eszközök (Mackie Control, jog/shuttle, X-keys, SpaceMouse, lábkapcsoló) protokolladatainak ellenőrzése.

### 12.2. Döntési napló

| Dátum | Döntés | Döntött |
|---|---|---|
| 2026-10-31 | A riportok helye: `docs/audit/hw/` | István |
| 2026-10-31 | AC-05 célértékek: 30 ms parancs, 100 ms gombkép | István |
| 2026-10-31 | UNTESTED funkció csak a „Kísérleti funkciók” kapcsoló mögött | István |
| 2026-10-31 | Külön gyermekfolyamatok, adaptercsaládonként egy | István |
| 2026-10-31 | Nincs szoftveres eszközkorlát; azonos modellek külön profillal | István |
| 2026-10-31 | Hatókörön kívül: rajztáblák, rajzmonitorok, fényképezőgépek, kamerák, webkamerák, joystickok; Blackmagic a sor végén | István |
| 2026-10-31 | A katalógus mutatja a tervezett eszközöket; a lista folyamatosan bővül | István |
| 2026-10-31 | Eszközök fokozatosan, a beszerzés és a tesztelők ütemében | István |
| 2026-10-31 | Ablakműveletek: CFA4 saját ablakai az MVP-ben; más alkalmazások csak opcionális KDE-csomagban | Claude, István kérésére |
| 2026-10-31 | Csak CFA4-funkciók; a munkaterület CFA4-n belüli | István |
| 2026-10-31 | Kizárólag Qt6, egui nincs | István |
| 2026-10-31 | Menüpont: Beállítások → Hardver → Vezérlők | István |
| 2026-10-31 | Megvalósítás a Qt6 GUI után azonnal | István |
| 2026-11-13 | Az ajazz-control-center értékelése beépítve (§2, §5.2, §8.2, §11.2): mirajazz MPL-2.0, a repó referencia- és átvehető forrás; a jóváhagyott architektúrán és ütemezésen nem változtat | István |
| 2026-12-08 | AC-12: a meglévő `70-cfa4-surfaces.rules` változatlan, az adapterek szabálya új fájl (`71-cfa4-deck-adapters.rules`), a katalógusból generálva; a Flatpak-manifest nem kér `--device=all` jogot; a rendszerszintű telepítés külön PR és külön jóváhagyás (13. fejezet) | István |
| 2026-12-18 | AC-12 4. lépés: a `pkexec`-es segédprogram külön PR-ban (`deck-udev-rule` komponens) | István |
| 2026-12-19 | AC-12 1.1: csomagonkénti ellenőrzés, HU/EN teljességi teszt, a Flatpak-határ tesztje; a fejezet más tervvel nem ütközhet (13.9) | István |

### 12.3. Jóváhagyás

A jóváhagyás felhatalmazást ad az M0 audit és az M1 indítására; minden további fázis a saját kapujánál indul.

| Szerep | Név | Döntés | Dátum |
|---|---|---|---|
| Tulajdonos | István (ubuntuokos) | **Jóváhagyva** | 2026. október 31. |

## 13. AC-12: csomagolás és eszközhozzáférés (udev) – 1.1

**Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-12-19: „jóváhagyom és véglegesítsd, de a terv tartalma a CFA4 egyetlen tervével sem ütközhet, csak kiegészítheti azt”). Az 1.0 (2026-12-08) 1–4. lépése a `main`-en van (#696, #831, #861, #955); az 1.1 a 8. fejezet munkáját adja hozzá. A repóba a projekt tervfájljának (`CFA4-HW-CONTROL-SURFACES-001`) 13. fejezeteként kerül, változatlan tartalommal (R1.14a, R1.14b); a beolvasztást a gazda végzi (R1.7).
**Terv:** FINAL 1.1, §5.5 (Jogosultság, Wayland, csomagolás), AC-12, AC-09. Az 1.0 nem módosította a jóváhagyott terv lépéseit, sorrendjét vagy átvételi feltételeit, csak kibontotta az AC-12-t. Az 1.1 8. fejezete új átvételi feltételeket ad az AC-12-höz és az AC-13-hoz, ezért tervmódosítás: jóváhagyás kell hozzá (R1.2).

### 13.1 Kiindulás: mi van ma a repóban (ellenőrizve a `claude/hw-surface-m1-code` ágon)

- `packaging/linux/70-cfa4-surfaces.rules` már létezik, de csak a Contour (`idVendor 0b33`) hidraw és input csomópontjaira ad `TAG+="uaccess"`-t. Az AKP153E-re (VID `0300`, PID `1010` és `3010`) nincs szabály.
- A .deb (`nfpm.yaml`, `package.sh`) a `/usr/lib/udev/rules.d/70-cfa4-surfaces.rules` fájlt telepíti; a `postinst.sh` már újratölti az udev-szabályokat (`udevadm control --reload-rules`, `udevadm trigger --subsystem-match=hidraw`).
- A fájl nevét három ellenőrző figyeli: `scripts/release/verify_cfa4_packages.py`, `scripts/release/test_four_formats.py`, `scripts/release/deb-contents-check.sh`.
- AppImage és tarball ugyanazt a fát adja root-telepítés nélkül, ezért udev-szabály nem települ. A Flatpak manifest csak `--device=dri`-t kér.
- Van jóváhagyáshoz kötött `pkexec`-es segédprogram (`org.cfa4.system-helper`, ADR-0018), minden módosításnál jelszót kér.
- Az AC-13 `PERMISSION_DENIED` teendő-szövege forrásfa-útvonalat nevez meg (`packaging/linux/70-cfa4-surfaces.rules`), ami csak forrásfában igaz.

### 13.2 Döntések, amelyekre a terv épül

1. **A meglévő Contour-szabály nem változik.** A FINAL 1.1 `70-cfa4-control-surfaces.rules` néven nevezi a fájlt, de a repóban már van `70-cfa4-surfaces.rules`, amelyre a három ellenőrző és a licenc-dokumentáció épül. Az adapterek szabálya ezért új fájl: `packaging/linux/71-cfa4-deck-adapters.rules`.
2. **A szabályfájl a katalógusból generálódik**, és a CI összeveti a repóban lévő példánnyal; kézi másolás nincs.
3. **Flatpak: dokumentált korlátozás**, a `--device=all` nem kerül alapból a manifestbe (a terv M7-es korlátozása szerint). Felhasználói felülbírálás dokumentált.
4. **A jóváhagyott, rendszerszintű telepítés (AC-09) külön PR és külön jóváhagyás**, mert a segédprogram az egyetlen root-ban futó program.

### 13.3 A szabályfájl

- Fájl: `packaging/linux/71-cfa4-deck-adapters.rules`.
- Tartalom: csak VID/PID párok, soronként egy hidraw-szabály, `TAG+="uaccess"`. Nincs `MODE="0666"`, nincs `GROUP`, nincs általános gyártói szűrő, mert a `0300` nem egyetlen gyártó kizárólagos azonosítója. Példa:
  `SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0300", ATTRS{idProduct}=="1010", TAG+="uaccess"`
- Forrás: a katalógus (`crates/surface-catalog`) azon modelljei, amelyekhez van adapter és legalább UNTESTED állapotú gombbemenet. A PLANNED és UNAVAILABLE modellek nem kerülnek bele.
- Generálás: `cfa4-cli surfaces --udev-rules` kiírja a fájlt a katalógusból. A `package.sh` a repóban lévő példányt telepíti (nem hívja újra a generátort; az 1–4. lépés megvalósításakor így döntöttünk, mert a csomagolás nem épít Rust-binárist csak ehhez), a CI pedig összeveti a repóban lévő példányt a generált szöveggel (eltérés = hiba), így a katalógus és a szabály nem csúszhat szét. Új modell felvétele a katalógusba a szabályt is látható módon változtatja.
- A három ellenőrző a második fájlt is várja; a sorok számát nem (az a katalógusból jön).

### 13.4 Csomagformátumok

**.deb (elsődleges).** A szabály a `/usr/lib/udev/rules.d/` alá kerül (`nfpm.yaml` és `package.sh` bővül), a `postinst.sh` változatlan. Elvárt eredmény: telepítés és az eszköz újracsatlakoztatása után a bejelentkezett felhasználó root nélkül megnyithatja a hidraw csomópontot. A `postinst` nem ír `/etc` alá; a szabály a csomag része, a csomag telepítése a felhasználó jóváhagyása.

**AppImage, tarball.** A szabály nem települ. Hiányzó hozzáférésnél az adapter `PERMISSION_DENIED`-ot ad, a felület a szabály szövegét megmutatja, és csak külön gombnyomásra, `pkexec`-kel telepíti. A telepítés a `/etc/udev/rules.d/71-cfa4-deck-adapters.rules` fájlba megy, elutasítás után nem jön létre új fájl a `/etc/udev/rules.d` alatt (AC-09). A segédprogram két új, szűk művelete (`install-udev-rule`, `remove-udev-rule`) a maga által, a katalógusból generált tartalmat írja; a hívó nem adhat át tartalmat vagy útvonalat.

**Flatpak.** A hidraw eléréséhez `--device=all` kellene, mert a Flatpaknek nincs szűkebb hidraw-engedélye. A manifest ezt nem kéri. Dokumentáljuk: az udev-szabályt a hoszton kell telepíteni, és a felhasználó dönthet a felülbírálásról: `flatpak override --user --device=all io.github.ubuntuokos.cfa4`.

**A hibaüzenet.** A `PERMISSION_DENIED` teendő-szövege (AC-13) nem forrásfa-útvonalat nevez meg, hanem: csatlakoztassa újra az eszközt; ha nem .deb-ből fut, a Vezérlők oldal mutatja a telepítendő szabályt. A szöveg az i18n-táblában (HU/EN) marad.

### 13.5 Ellenőrzés (átvételi feltételek)

- **T1.** A generált szabály egyezik a bejelentett példánnyal; csak a katalógus VID/PID-jei szerepelnek; nincs `MODE`, nincs `GROUP`, nincs általános gyártói sor. (`cargo test` és kapu, CI.)
- **T2.** A szabályfájl szintaxisa érvényes (`udevadm verify`, ha elérhető). (Csomagellenőrző szkript, CI.)
- **T3.** A .deb mindkét szabályfájlt a helyes útvonalon, 0644 joggal tartalmazza. (A három ellenőrző szkript, CI.)
- **T4.** Hiányzó hozzáférésnél `PERMISSION_DENIED` és a leírt teendő jelenik meg AppImage és Flatpak esetén. (Adapter-teszt az AC-13-ból, plusz dokumentáció, CI.)
- **T5.** .deb telepítés után az eszköz root nélkül megnyitható. (Valódi AKP153E a referenciagépen, jelentés a `docs/audit/hw/` alatt; hardver kell hozzá.)
- **T6.** A jóváhagyó párbeszéd elutasítása után nincs új fájl a `/etc/udev/rules.d` alatt (AC-09). (A segédprogram PR-jában.)

T1–T4 hardver nélkül elkészíthető; T5 és T6 nem.

### 13.6 Megvalósítási sorrend (R1.6: egy PR = egy téma)

A munka az elejétől, a lánc első lépésétől indul, friss `main`-ből, a #351 beolvasztása után (nyitott PR ágára nem építünk, R1.5).

1. **Generátor és szabályfájl:** `cfa4-cli surfaces --udev-rules`, a generált `71-cfa4-deck-adapters.rules`, T1. Ez az alap, a többi erre épül.
2. **Csomagba illesztés:** `package.sh`, `nfpm.yaml`, a három ellenőrző bővítése, T2 és T3.
3. **Szöveg és dokumentáció:** a `PERMISSION_DENIED` teendő-szöveg, a csomagolási táblázat és a Flatpak-korlát leírása, T4.
4. **Segédprogram (külön PR, külön jóváhagyás):** `install-udev-rule` és `remove-udev-rule` (megvalósítva a meglévő rendszersegédprogram `deck-udev-rule` komponenseként, `disable` visszavonással; a tartalom fordításkor rögzített, a Beállítások gyökéroldalán nem szerepel; ADR-0018 8. pont), polkit-szöveg, T6.
5. **Qt oldal:** a Vezérlők oldal mutatja a szabályt és a telepítő gombot. A Qt szál jelenleg nincs kiosztva; István dönt.
6. **Hardveres ellenőrzés (T5):** az AKP153E megérkezésekor.

### 13.7 Kockázat

- A `0300` VID több gyártó eszközén is előfordulhat; a szabály csak a katalógus PID-jeire szól, így nem nyit meg más eszközt.
- A `uaccess` csak aktív ülésben ad hozzáférést (SSH-ról nem); ez szándékos, és a dokumentációba kerül.
- A Flatpak `--device=all` felülbírálás bő jogot ad, ezért nem alapértelmezett.
- Az Ubuntu 26.04 `systemd` `70-uaccess` szabálya csak joystickot ad; a CFA4 szabálya kiegészíti, nem helyettesíti.

### 13.8 Kiegészítés: csomagonkénti ellenőrzés, fordítási teljesség, a Flatpak határa (1.1, 2026-12-19)

Három dolgot kötünk ki az AC-12 és az AC-13 mellé. Mindhárom a Qt Vezérlők oldal (5. lépés) körüli hiányt zárja, ezért a teljes teljesítésük az oldal elkészültével lesz lezárható; ami az oldalra nem vár, az előbb elkészülhet.

**8.1 Csomagonkénti ellenőrzés.** Minden csomagformátumra (`.deb`, AppImage, tarball, Flatpak) külön ellenőrzés kell, hogy a Vezérlők oldal működéséhez szükséges két dolog benne van: az `i18n/*.tsv` fordítófájlok (a csomagban a `cfa4_qt/i18n` alatt, `package.sh`, illetve a Flatpak-manifest saját másolólépése) és a `cfa4-cli`, amelyből a `cfa4-cli surfaces --adapter mirabox-family` gyermekfolyamat indul. A három meglévő csomagellenőrző (`verify_cfa4_packages.py`, `test_four_formats.py`, `deb-contents-check.sh`) ezt a két elemet formátumonként ellenőrzi: a `hu.tsv` és az `en` forrásszövegek megléte, és a `cfa4-cli` futtatható megléte a formátum helyén. A CI hiányzó kulcsra vagy fájlra hibával áll meg; kihagyás nincs. A Flatpakra az ellenőrzés a manifestet és a `package.sh`-hoz hasonló másolólépést olvassa, mert a bundle itt nem épül.

**8.2 HU/EN teljességi teszt.** A Vezérlők oldal minden szövegére (menü, állapotnevek, eszköznevek, hibaüzenetek és teendők, a telepítő szövegei) és a polkit-szövegre (`org.cfa4.system-helper.policy`, angol és magyar `description` és `message`) teszt ellenőrzi, hogy a magyar és az angol megvan, és hogy nincs olyan forrásszöveg, amelynek hiányzik a fordítása a `hu.tsv`-ből. A telepítő szövegeit (a `PERMISSION_DENIED` teendő, a szabály megmutatása, a jóváhagyó párbeszéd mondatai) le kell fordítani; a fordítás az `i18n/<nyelv>.tsv`-be kerül (R5.8). A teszt hiányzó kulcsra elbukik, így egy új szöveg fordítás nélkül nem kerül be. A Qt-oldali szövegek listáját az oldal elkészülte adja; addig a teszt az engine-oldali szövegekre (`ErrorCode::hint`, segédprogram-komponens leírások) és a polkit-fájlra készülhet el.

**8.3 A Flatpak határa tesztelve.** A „nincs `--device=all`” szabály nem csak a dokumentációban áll: a statikus manifest-ellenőrzés (a két manifest `finish-args` egyezését már vizsgáló teszt) hibával elutasítja a Flatpak-manifestekben a `--device=all`, a `--filesystem=host`, a `--filesystem=host-os` és a `--filesystem=/dev` kérést, mert a szabályozott hidraw-elérés nem Flatpakkal megy. A teszt nem tiltja a már jóváhagyott szűk jogokat: a `--device=dri` (GPU) és a `--device=input` (a MG7 evdev-terv 9.1 pontja) marad. Ha egy másik, a tulajdonos által jóváhagyott terv (például a DeckLink Flatpak-jogai, `docs/decklink.md`) egyszer mégis `--device=all` jogot kérne, azt az a terv jóváhagyott módosítása nevezi meg, és ugyanabban a PR-ban a teszt kivétellistája is bővül a terv hivatkozásával; magától a teszt nem engedi át. A teszt a `docs/control-surfaces-access.md` Flatpak-állításait is összeveti a manifesttel (a doksi azt állítja, hogy a manifest nem kér széles eszközjogot; ha kérne, a teszt bukik). A dokumentált felülbírálás (`flatpak override --user --device=all …`) marad a felhasználó döntése, a manifest nem tartalmazza, ahogy a többi terv is (Launcher, BacklotHub) a szükséges `flatpak override` parancsot csak megmutatja.

**8.4 Megvalósítási sorrend (jóváhagyás után).** 8.1 és 8.3 hardver és Qt nélkül elkészíthető (egy-egy PR, R1.6); 8.2 engine-oldali és polkit-része ugyanígy, a Qt-oldali része az 5. lépéssel együtt. A munka friss `main`-ből indul, nyitott PR ágára nem épít, a `full-validation-gate` címkéjét nem teszem fel.

### 13.9 Viszony a többi tervvel (ellenőrizve 2026-12-19)

István kikötése: a terv tartalma a CFA4 egyetlen tervével sem ütközhet, csak kiegészítheti azt. Az ellenőrzés a `main` 2026-12-19-i állapotán futott (a 295 terv fájl, az ADR-ek, a két Flatpak-manifest és a `docs/` hivatkozásai); a találatok:

- **FINAL 1.1 §5.5.** A tervfájl a szabályfájlt `70-cfa4-control-surfaces.rules` néven nevezi, és Flatpakra `--device=all` jogot említ. Az első eltérést az 1.0 2. fejezetének 1. döntése már rendezte (István jóváhagyta 2026-12-08): a meglévő `70-cfa4-surfaces.rules` marad, az adapterek szabálya a `71-cfa4-deck-adapters.rules`. A második nem ellentmondás: a FINAL 1.1 azt írja, hogy a Flatpak hidraw-hozzáféréshez `--device=all` kellene, és hogy a szabályt a hosztra kell telepíteni; ez a terv ugyanezt rögzíti, és hozzáteszi, hogy a manifest nem kéri. A FINAL 1.1 §5.5 ezért ennek a fejezetnek az értelmezésében olvasandó; a szövege nem változik.
- **CFA4-CONTROL-SURFACE-001 (ADR-0012) és a MG7 evdev-terv.** A `70-cfa4-surfaces.rules` (Contour, evdev-egerek) változatlan. A manifestekben már lévő `--device=input` (MG7 terv 9.1) érvényes marad, a 8.3 teszt kifejezetten nem tiltja.
- **DeckLink (`docs/decklink.md`).** A DeckLink Flatpak-jogai külön, a sor végére tett terület; a `--device=all` kérdését az ő terve dönti el, a 8.3 szerinti kivétellistával (lásd ott). Ez a terv nem dönt helyette.
- **Launcher és BacklotHub tervek.** Ugyanazt az elvet követik, mint ez: a Flatpak szűk jogot kap, a szélesebb jogot a felhasználó adja meg `flatpak override`-dal, a felület csak megmutatja a parancsot.
- **CFA4-SETTINGS-HW-003 és ADR-0018.** A `deck-udev-rule` komponens a meglévő segédprogram-útvonalat használja, nem része a Beállítások gyökéroldalának (`COMPONENTS` változatlan), így az ottani tervet nem módosítja; az ADR-0018 8. pontja ezt rögzíti.
- **CFA4-EGY-PROJEKT-EGY-TERV-001 (R1.14b).** Ez a terv nem külön fájl: a projekt tervfájljának 13. fejezete, a változásnapló-bejegyzéssel együtt.
- **Fordítás (R5.8).** Minden új szöveg az `i18n/<nyelv>.tsv`-be kerül, más fordítási könyvtár nincs.
- **AGENTS.md 8. szakasz (alkalmazás- és technológiaintegráció).** Új alkalmazást vagy technológiát ez a fejezet nem hoz be: a mirajazz és társai integrációja a FINAL 1.1 és az ILLESZTES-melléklet saját fejezeteiben van; a 8.1–8.3 ellenőrzések meglévő csomagolási elemekre vonatkoznak.

Ütközést nem találtam. Ha a megvalósítás közben egy másik terv ellentmondana ennek, a munka megáll, és a tulajdonos dönt (R1.4).

### 13.10 A fejezet változásnaplója

- 1.0, 2026-12-08: a terv jóváhagyva; 1–4. lépés később megvalósítva (#696, #831, #861, #955).
- 1.1, 2026-12-19: 3. fejezet és 6. fejezet 4. pontja a megvalósításhoz igazítva (a `package.sh` a repóbeli példányt telepíti; a segédprogram `deck-udev-rule` komponens); új 8. fejezet (csomagonkénti ellenőrzés, HU/EN teljességi teszt, a Flatpak határának tesztje). István jóváhagyta 2026-12-19-én, az ütközésvizsgálattal (9. fejezet) együtt.

## 14. Változásnapló

- 2026-12-19: új 13. fejezet (AC-12 csomagolás és eszközhozzáférés, 1.1), a döntési napló három új sora (12.2). A 13. fejezeten belüli hivatkozások („8. fejezet”, „§3”) a fejezet saját számozására vonatkoznak. A FINAL 1.1 többi szövege nem változott; a §5.5 a 13.9 szerint értelmezendő. Jóváhagyta: István, 2026-12-19.
