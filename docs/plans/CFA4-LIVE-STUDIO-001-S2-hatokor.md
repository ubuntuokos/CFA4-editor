# CFA4-LIVE-STUDIO-001 – S2 fázis: rögzítő bemenetek (kamera, képernyő/ablak, hang)

**Állapot:** v1.0, a tulajdonos 2026-12-07-én jóváhagyta (D-S2-1…6 a javaslat szerint). Az S2a megvalósult.
**Alap:** [`CFA4-LIVE-STUDIO-001.md`](CFA4-LIVE-STUDIO-001.md) v1.6, VI. fejezet (S2 sor), D1, D2, D4, D7a, VIII. kockázatok; `docs/coordination.md` §2.10 (tervváltozás jóváhagyás nélkül nem indul).
**Hatás a tervre:** az S2 tartalma a meglévő tervsorral egyezik. A javaslat új **döntéseket** kér (D-S2-1 … D-S2-6, 8. fejezet), a terv szövegét nem írja át. Jóváhagyás után a döntések a terv XI. fejezetébe kerülnek, külön, kis dokumentum-PR-ban a gazdának.

## 1. Cél és „kész, ha”

A terv szerint: **kamera + képernyő + mikrofon egy jelenetben, a referenciagépen mérve.** Ezt így bontom:

1. Kamera (V4L2) forrásként a jelenetben, 1080p30 MJPEG/YUYV, elejtett képkocka nélkül.
2. Képernyő és ablak forrásként, Waylanden az XDG-portálon át (PipeWire), 1080p60.
3. Hangbemenet (mikrofon) és hangkimenet-rögzítés („amit a gép játszik”) forrásként, 48 kHz.
4. Mind a három a `live.studio.*` parancsokon, a vezérlőcsatornán és a CLI-n át vezérelhető (D7a: nincs Qt6-fájl, a kiválasztó a portál saját ablaka és a parancssor).
5. Eszköz eltűnése, portál elutasítása, PipeWire-folyam megszakadása **sosem** viszi el a hostot vagy a szerkesztőt: a forrás „nem elérhető” állapotba megy, eseményt küld, és visszajöhet (never-crash, `AGENTS.md` §0).
6. Mentés–betöltés–visszavonás működik, és eszköz nélküli gépen a projekt betölthető (a forrás megmarad, állapota „nem elérhető”).

Nem része az S2-nek: hangkeverő és szűrők (S3), felvétel és stream (S5/S6), a Qt6 „Élő” munkaterület és forrásválasztó (S1c, D7), X11-es közvetlen képernyőrögzítés, JACK, ALSA, böngészőforrás, bármilyen kódoló.

## 2. Kiinduló helyzet (a kódból ellenőrizve, `main` `3f19d754`)

- `scripts/dev/build-libobs-33.0.1.sh` **`-DENABLE_CORE_MODULES=OFF`**-fal építi a libobs-ot: egyetlen plugin sincs benne (S0 szándék: „később fázisonként”).
- A hostban (`apps/cfa4-studio-host`, `crates/obs`) nincs hang (`obs_reset_audio` nem hívódik), és nincs modulbetöltés. A Rust-burok a `cfa4_picture` aszinkron forrást magából regisztrálja.
- A projektmodell (`crates/project/src/studio.rs`, séma v16) forrástípusai: szín, kép, szöveg, médiafájl, élő grafika. Kamera, képernyő, hang nincs.
- A referenciagép: Ubuntu Studio 26.04, KDE Plasma 6.6, **Wayland**, NVIDIA RTX A1000 (monitor) + A4000 (csak számítás). A tárolóban (felhős gép) nincs kamera, kijelző-portál és hangkártya; ezek a tesztek a tulajdonos gépén futnak (`docs/development/deferred-physical-tests.md`).

## 3. Építés: a libobs pluginjai a rögzített fordításba (S2a)

**Felfedezés (OBS 33.0.1 forrásából):** a core modulok egyben kapcsolódnak (`ENABLE_CORE_MODULES`), nincs plugin-onkénti `ENABLE_*` kapcsoló mindegyikre (`ENABLE_V4L2`, `ENABLE_PIPEWIRE`, `ENABLE_PULSEAUDIO`, `ENABLE_UDEV` van; az `obs-x264`, `obs-nvenc`, `obs-qsv11`, `obs-webrtc`, `decklink`, `aja` nincs).

**Javaslat (D-S2-1):** `ENABLE_CORE_MODULES=ON`, de **csak a szükséges célokat építjük és telepítjük**:

| Plugin | Mit ad | Függőség (Ubuntu) | Licenc |
|---|---|---|---|
| `linux-v4l2` | `v4l2_input` forrás (kamera, capture-kártya), udev-figyelés, MJPEG-dekódolás a CFA4 FFmpeg-jével | `libv4l-dev`, `libudev-dev`, FFmpeg ≥ 8 (megvan) | GPL-2.0+ (libv4l2: LGPL) |
| `linux-pipewire` | képernyő- és ablakrögzítés XDG-portálon, kamera-portál (PipeWire ≥ 0.3.60) | `libpipewire-0.3-dev`, GLib/Gio (megvan), `libdrm-dev` (megvan) | GPL-2.0+ |
| `linux-pulseaudio` | `pulse_input_capture`, `pulse_output_capture` (PipeWire alatt a `pipewire-pulse`-on át) | `libpulse-dev` (a szkript már listázza) | GPL-2.0+ |

- A telepítés **fehérlista**: a build után csak ezt a három modult (`.so` + adatfájl) másoljuk a prefixbe, és a szkript hibával áll le, ha más modul is települne. Így a libobs a D1 szerint rögzített marad, nem kerül be x264 (szabadalom, csak restricted-extras), NVENC, QSV vagy WebRTC az S7 előtt.
- Alternatíva (elvetve): a modulokat külön, a libobs-tól függetlenül fordítani; törékeny, mert a modul a libobs belső fejlécéire épül.
- A szkript ellenőrzőösszege és `BUILDINFO` megmarad; a három modul neve és licence a `BUILDINFO`-ba, a `NOTICE`-ba és `ATTRIBUTION.md`-be kerül.
- **A host** a prefix modulkönyvtárát `obs_add_module_path`-tal adja meg (nem a rendszer OBS-éből tölt), majd `obs_load_all_modules2`. Betöltési hiba **nem végzetes**: a host jelzi, mely forrástípusok nem érhetők el, és fut tovább (pl. `libpipewire` hiányában a képernyőforrás tiltott, a többi él).
- A forrás-azonosítók (`v4l2_input`, `pulse_input_capture`, `pulse_output_capture`, a PipeWire képernyő/ablak forrás) az S2a első lépésében, a betöltött modulból kiolvasva kerülnek a kódba, nem emlékezetből.

## 4. Projektmodell és parancsok (S2b–S2d közös váz)

Séma **v17** (a v16 projekt változtatás nélkül betölthető). Új `SourceKind` változatok:

| Típus | Mezők | Megjegyzés |
|---|---|---|
| `camera` | `device` (stabil azonosító), `resolution`, `fps`, `pixelFormat` (opcionális: automatikus) | az azonosító elsősorban `/dev/v4l/by-id/…`, ennek híján `by-path`; **nem** a `/dev/videoN` sorszám, mert újraindításkor cserélődik |
| `screen` | `target` (`monitor` \| `window` \| `either`), `cursor` (bool) | a konkrét képernyőt/ablakot a portál választja; a portál „restore token”-je **nem** a projektben van (D-S2-3) |
| `audioInput` | `device` (PulseAudio/PipeWire név; üres = alapértelmezett) | mikrofon, vonalbemenet |
| `audioOutput` | `device` (monitor-forrás; üres = alapértelmezett kimenet) | „amit a gép játszik” |

- Parancsok: a meglévő `live.studio.source.add/set` megkapja az új típusokat; **új** `live.studio.device.list {kind: camera|audioInput|audioOutput}` az eszközök felsorolására (a hostban, libobs-tulajdonságlistából; kamerához a támogatott felbontás/fps-lista), és `live.studio.source.status {id}`.
- **Állapot és események** (host → motor, a meglévő JSON-sorokon): `sourceStatus {id, state: ok | waiting | lost | error, message}`. A `waiting` a portál-engedélyre várást jelenti. Az állapot a `live.studio.status`-ban is látszik. Egy forrás elvesztése nem vonja vissza a jelenetet: a réteg átlátszó/fekete, a többi forrás fut.
- Hiányzó eszköz betöltéskor: a forrás a projektben marad (nem törlődik), állapota `lost`; újracsatlakozáskor magától visszajön (v4l2: udev; pulse: eszköz-esemény).
- Hang a hostban: `obs_reset_audio2` 48 kHz-en, alapértelmezés sztereó; a sávok, a kiosztás és a keverő az S3 dolga. Az S2-ben csak **szintmérő** kell (a jelenlét és a teszt bizonyítására): `obs_volmeter` csúcs/RMS érték a `sourceLevel {id, peakDb, rmsDb}` eseményben, legfeljebb 20 Hz-en.

## 5. Képernyő- és ablakrögzítés, portál (S2d)

- Waylanden a rögzítés **csak** az XDG ScreenCast-portálon át lehet, felhasználói engedéllyel (terv VIII.). A `linux-pipewire` modul a portál-párbeszédet maga intézi (GDBus a hostban); a kiválasztó ablakot a KDE portál rajzolja, **nem a CFA4**. Ezért „portál-választó” az S2-ben nem Qt6-munka: a host `waiting` eseményt küld, a rendszer ablaka megjelenik, az eredmény `ok` vagy `error` (felhasználói mégse) esemény.
- **Restore token** (`persist_mode`): ha van, az újraindulás utáni kérdés elmarad. A token engedély-azonosító, nem jelszó, de a terv V.5 szerint a hozzáférési adatok nem a projektben vannak. Javaslat (D-S2-3): a **motor** őrzi a felhasználói kulcstartóban (Secret Service), forrásonként; a host a modul frissített tokenjét eseményben adja vissza. Ha a kulcstartó nem érhető el, a token nem tárolódik, és a portál minden indításkor rákérdez (nem hiba).
- Kurzor: portál `cursor_mode` szerint (metaadat vagy beágyazott); a `cursor` mező ezt kapcsolja.
- A host a portál-kérés közben nem blokkolhat (nincs lefagyás a parancsfeldolgozásban, időtúllépés 120 s után `error`, a forrás újrapróbálható).
- Kockázat: a hostnak nincs ablaka, a portál-kérésnek ezért nincs szülő-ablaka (KDE-n ez a párbeszéd előtérbe kerül, mérendő a referenciagépen).
- Kockázat: NVIDIA-n (zárt meghajtó) a dmabuf-import és a modifierek hibázhatnak; a PipeWire-folyam ilyenkor memóriamásolatra (SHM) esik vissza. Ezt a referenciagépen mérni kell, és a lassulást rögzíteni.
- Kockázat: a libobs OpenGL-je a **kijelzőt hajtó GPU-n** fut (RTX A1000); a két kártya közötti szerepek (A1000 megjelenítés, A4000 számítás) nem kerülnek össze, de a dmabuf a kijelző-GPU-ra érkezik, ezt a mérésnek ki kell mutatnia.
- Csomagolás: az AppImage/Flatpak szándék miatt a Flatpak-manifestnek `--talk-name=org.freedesktop.portal.Desktop` és PipeWire-hozzáférés kell; ez nem S2-feladat, a `docs/` jegyzetbe kerül.

## 6. Kamera (S2c)

- Elsődleges: **V4L2** (`v4l2_input`), mert a referenciagépen a legegyszerűbb, kiszámítható, capture-kártyákkal is működik. A PipeWire kamera-portál (Flatpak/sandbox) a `linux-pipewire`-ban benne lesz, de az S2 **nem** teszi forrástípussá (D-S2-2: későbbi, ha kell).
- Formátum: a modul MJPEG-et a CFA4 FFmpeg-jével dekódolja; YUYV/NV12 közvetlen. Az automatikus választás a legnagyobb felbontást keresi a kért fps-hez; ha a kért felbontás/fps nincs, a legközelebbit használja és ezt `sourceStatus.message`-ben jelzi.
- `live.studio.device.list camera`: a `/sys/class/video4linux` és a libobs-tulajdonságok alapján, hozzáférési hibánál (`EACCES`, a felhasználó nincs a `video` csoportban) érthető üzenettel, nem összeomlással.

## 7. Hang (S2b)

- `pulse_input_capture` és `pulse_output_capture`. Ubuntu Studio 26.04 alatt a PipeWire a `pipewire-pulse` kompatibilitási rétegen át szolgálja ki (nincs külön PipeWire-natív hangmodul az S2-ben, D-S2-4: később, ha a pulse-réteg késleltetése vagy az alkalmazásonkénti rögzítés ezt kívánja).
- Az eszköz azonosítója a Pulse-név (stabil, eszközönként). Az alapértelmezett eszköz követése: üres `device` esetén a modul az aktuális alapértelmezettet használja.
- Szinkron: az OBS időbélyegeket használ; az S2-ben a **szinkroneltolás** kézzel nem állítható (S3), de a mérés (9. fejezet) kimutatja az eltérést, hogy az S3 tudja, mit javítson.

## 8. Döntések, amelyeket a tulajdonostól kérek

| # | Kérdés | Javaslat | Alternatíva |
|---|---|---|---|
| D-S2-1 | Plugin-építés | `ENABLE_CORE_MODULES=ON`, csak a három cél (`linux-v4l2`, `linux-pipewire`, `linux-pulseaudio`) építve és telepítve, fehérlistával | minden modul építése (x264/NVENC/QSV/WebRTC is; szabadalmi és méretproblémák) |
| D-S2-2 | Kamera | V4L2 az S2-ben; PipeWire kamera-portál nem forrástípus | mindkettő |
| D-S2-3 | Portál restore token | motor, Secret Service, forrásonként; hiányában minden indításkor rákérdez | felhasználói állapotkönyvtár fájl (0600), vagy a projektben (ellentétes a V.5-tel) |
| D-S2-4 | Hang | `pulse_*` modulok a `pipewire-pulse`-on át | ALSA (kikerül a PipeWire-ból), PipeWire-natív hangmodul (az OBS 33-ban nincs minden szükséges forrás, ellenőrizendő) |
| D-S2-5 | X11-es közvetlen képernyőrögzítés (`linux-capture`: xshm/xcomposite) | **nincs**: a referenciagép Wayland, X11 alatt is működik a portál | felvenni, ha X11-gépek is cél |
| D-S2-6 | Eszköz-azonosítók a projektben | stabil azonosító (`by-id`/`by-path`, Pulse-név), eltűnésnél a forrás marad `lost` állapotban | törlés vagy cserekérés |

## 9. Tesztterv

**A. Felhős CI-ben (nincs fizikai eszköz), minden PR-ban:**
- Egységtesztek: séma v16→v17 betöltés; az új forrástípusok parancsai és hibái (hiányzó mező, ismeretlen típus); az eszközazonosító-feloldás (`by-id` → útvonal) hamis `sysfs`-fával.
- Hostteszt Xvfb alatt (mint az S0-nál): a három modul betölt, a forrástípusok regisztrálva vannak; hiányzó modul esetén a host tovább fut és jelzi.
- Hang: `pulseaudio`/`pipewire-pulse` **null-sink** + `paplay` sinushang a tárolóban → a `sourceLevel` esemény jelet mutat; csend esetén −∞ dB közeli. Ha a tárolóban nincs hangszerver, a teszt kihagyva jelölve (nem csendben zöld).
- Hibainjektálás: nem létező `/dev/video99`, tiltott jogosultság, megszakított portál-kérés (nincs D-Bus munkamenet a tárolóban) → `lost`/`error` állapot, a host élve marad, a következő parancs kiszolgált.
- Never-crash: az eszköz „eltűnése” futás közben (a forrás eltávolítása közben érkező esemény), gyors hozzáadás–törlés ciklus 1000-szer (szivárgás- és leállásvizsgálat).

**B. A referenciagépen (a tulajdonos hétvégi tesztje, `deferred-physical-tests.md` sorként felvéve minden PR-ban):**
1. Kamera: 1080p30 egy óráig, az elejtett képkockák száma (`HostStatus`), a USB-eszköz kihúzása és visszadugása (automatikus visszatérés).
2. Képernyő: Wayland-portál, monitor és ablak; engedélyezés, mégse, újraindulás restore tokennel; 1080p60 elejtett képkocka nélkül öt percig; NVIDIA dmabuf/SHM viselkedés rögzítve.
3. Hang: mikrofon és „gép hangja”; szintmérő egyezik a rendszer mérőjével.
4. **Szinkronmérés:** a rendszer lejátszik egy villanás-és-sípolás tesztet; a képernyő-forrás és a hangkimenet-forrás jelét felvéve a villanás és a sípolás időeltérése (ms) mérve; ez az S3 szinkroneltolásának kiindulása.
5. **Együtt:** kamera + képernyő + mikrofon egy jelenetben 60 fps-sel öt percig; CPU/GPU terhelés, képidő-eloszlás, elejtett képkockák. A jegyzőkönyv rögzíti az `lscpu` kimenetét és a rögzített magokat (`reference-machine.md`).

## 10. Bontás PR-okra (sorban, egy téma egy PR)

| PR | Tartalom | Kockázatos? (CodeRabbit) | Előfeltétel |
|---|---|---|---|
| **S2a** | libobs build: három plugin, fehérlista, függőségek (`bootstrap-ubuntu.sh`, a CI-lépés ha van), host: modulbetöltés, `obs_reset_audio2`, forrástípus-lista a `live.studio.host.status`-ban; egységteszt a hostra Xvfb alatt | igen, ha `.github/` változik; egyébként nem | jóváhagyott terv |
| **S2b** | Hang: `audioInput`/`audioOutput` típus (séma v17), parancsok, `device.list audio*`, `sourceLevel` események, null-sink teszt | nem | S2a |
| **S2c** | Kamera: `camera` típus, `device.list camera`, állapotesemények, eszköz-eltűnés kezelése, hibainjektálás | nem | S2a (a séma v17 az S2b-vel közös: a második PR csak bővít) |
| **S2d** | Képernyő/ablak: `screen` típus, portál-állapotok (`waiting`), restore token a motorban (kulcstartó), időtúllépés, hibainjektálás | nem | S2a |
| **S2e** | Integráció és mérés: együttes jelenet, szinkronmérő eszköz/parancs, `docs/qt-gui`-független leírás (`docs/live-studio.md` bővítés), `deferred-physical-tests.md` sorok, terv VI.a állapot és XI. fejezet frissítése | nem | S2b, S2c, S2d |

- A sorrend: S2a → S2b → S2c → S2d → S2e (a hang az első, mert az S3 és a T2 erre épül, és a felhőben tesztelhető; a képernyő az utolsó, mert csak a valódi gépen ellenőrizhető).
- Minden PR a minőségi kapukkal (`cargo xtask ci`, tesztek) és a szokásos átadással: „Ready for review”, „Gazda:” issue, CodeRabbit a kockázatos PR-on. A fizikai tesztek hiánya miatt egy PR sem állítja, hogy a hardveres próba lefutott.
- A Qt6-fájlokat nem érinti (D7a). A forrásválasztó felület az S1c-vel jön.

## 11. Kockázatok összefoglalva

| Kockázat | Hatás | Enyhítés |
|---|---|---|
| Portál nem hívható a hostból (nincs szülő-ablak, D-Bus munkamenet) | képernyőforrás nem indul | `error` állapot és szöveges ok; a referenciagépen az S2d elején kipróbálni; tartalék: motoroldali portálkérés, a PipeWire-csomópont-azonosító átadása a hostnak (csak ha kell) |
| NVIDIA dmabuf | lassú vagy hibás képernyőkép | SHM-tartalék, mérés rögzítve |
| A modul nem a Rust-burok belső libobs-szerkezetével egyezik | futásidejű hiba | a modul a rögzített 33.0.1-ből épül (D1), a host betöltéskor ellenőriz |
| Eszköz eltűnése, hot-plug | összeomlás vagy lefagyás | a forrás állapotgép, hibainjektáló tesztek, nincs panik a forrás-visszahívásban |
| libobs-modulok licence/szabadalom | jogi | csak GPL-2.0+/LGPL modulok, nincs x264/NVENC; `NOTICE`/`ATTRIBUTION.md` |
| Nincs fizikai teszt a felhőben | hamis biztonság | `deferred-physical-tests.md` sor minden PR-ban, a tulajdonos hétvégi mérése |

## 12. Jóváhagyás

A javaslat jóváhagyásához a **D-S2-1 … D-S2-6** döntések kellenek (a javaslat szerint vagy eltéréssel), és az, hogy az S2a indulhat. Jóváhagyás után az első lépés az S2a: a három modul építése és a forrás-azonosítók kiolvasása a betöltött modulból.
