# CFA4-SETTINGS-HW-005 – Kamerák és kártyaolvasók, Rajztáblák, MIDI és vezérlőeszközök oldal

**Állapot:** FINAL 1.0 – a tulajdonos 2026-11-28-án jóváhagyta; a D1–D6 a javaslat szerint. A terv minden
további módosítása után a munka a tulajdonos újabb jóváhagyásáig áll
([`docs/coordination.md`](../coordination.md) §2.10).
**Dátum:** 2026-11-28 (véglegesítve 2026-11-28) · **Tulajdonos:** ubuntuokos
**Projekt:** „CFA4 hardver beállítása”.
**Előzmény:** [`CFA4-SETTINGS-HW-004.md`](CFA4-SETTINGS-HW-004.md) D1 („a Kamerák és kártyaolvasók,
Rajztáblák, MIDI külön tervben, ebben a sorrendben”); menüterv:
[`CFA4-SETTINGS-MENU-001.md`](CFA4-SETTINGS-MENU-001.md), a „Hardver és eszközök” táblázat utolsó három sora.
**Feltétel:** a HW-004 PR-jai (#1987, #1990, #1991) előbb kerüljenek be, mert ez a terv ugyanarra az
eszközoldal-mintára (`device_page.py`) és a `settings_devices.py` segédeire épül.

## 1. Kiinduló állapot

- A *Hardver és eszközök* csoportban ma ezek vannak:
  - Áttekintés, Gyorsítók, Kijelzők, Tárolóeszközök;
  - Hangeszközök, Vezérlőfelületek, Memória, Időkód-szinkron;
  - Rendszerbeállítások (root).
- **MIDI.** A MIDI-eszközök kezelése már megvan, csak nem eszközoldal formában:
  - A *Vezérlőfelületek* oldal (`controlSurfaces.*`, ADR-0012) kezeli a MIDI-vezérlőket és a jog/shuttle HID-eszközöket. Listájuk a `cfa4-cli serve` ▸ `surface.devices` hívásból jön (ALSA sequencer és hidraw, `crates/surface`).
  - Az *Időkód-szinkron* oldal MIDI-portokat használ az MTC-hez (`crates/tcsync-io`).
  - Az Áttekintés már mutat egy Vezérlőfelületek-sort.
- **Kamerák.** A CFA4 ma semmilyen kamerát nem listáz.
  - A kamerás rögzítés (V4L2) a *CFA4-LIVE-STUDIO-001* projekt S2 szakaszának része; a DeckLink a *CFA4-DECKLINK-READY-001* projekté.
  - Ez a terv egyiket sem érinti, mert nem rögzít, csak listáz (lásd §7, átfedés).
- **Kártyák.** A kamerakártyák (SD, CFexpress) csatolt fájlrendszerként már ma is látszanak a Tárolóeszközök oldalon, de a CFA4 nem ismeri fel őket kamerakártyaként.
- **Rajztáblák.** A CFA4-ben ma nincs tollat használó funkció, mert nincs festés vagy rajzolás. A Qt 6 a rajztáblákat `QInputDevice` / `QPointingDevice` eszközként listázza; a nyomás, a dőlés és az elforgatás képességként látszik.

## 2. Hatókör

- **R1 – Kamerák és kártyaolvasók oldal.** Csak olvas.
  - Kamerák és rögzítőkártyák a Qt `QMediaDevices.videoInputs()` listájából (V4L2, PipeWire).
  - Kamerakártyák a csatolt, cserélhető kötetek közül, a mappaszerkezet alapján.
- **R2 – Rajztáblák oldal.** Csak olvas, saját beállítás nélkül (D4).
- **R3 – MIDI és vezérlőeszközök oldal.** Csak olvas. A meglévő `surface.devices` listát és az időkód MIDI-portjait mutatja eszközoldalon. A beállítások a mai helyükön maradnak, hivatkozással (D5).
- **R4 – Áttekintés.** Két új sor: Kamerák és kártyák, Rajztáblák. A MIDI-hez a mai Vezérlőfelületek-sor átnevezve és az új oldalra mutatva.
- **R5 (D2-től függ) – új beállítás:** mit tegyen a CFA4, ha kamerakártyát csatlakoztatnak.

Nem része:
- rögzítés és élőkép;
- alapértelmezett webkamera választása (D3);
- PTP/MTP-kamerák (gphoto2, D6);
- a rajztábla nyomásgörbéje és gombjai, mert ezek rendszerbeállítások (libinput, libwacom);
- root-művelet, új csomag vagy új függőség.

## 3. R1 – Kamerák és kártyaolvasók

- **Felderítés, kamerák:** `QMediaDevices.videoInputs()`. Változáskor (`videoInputsChanged`) a lista frissül.
- **Felderítés, kártyák:**
  - A `QStorageInfo.mountedVolumes()` kötetei közül azok, amelyek a felhasználó cserélhető helyén vannak (`/media/<felhasználó>`, `/run/media/<felhasználó>`).
  - Közülük kamerakártya az, amelyiken ismert kameramappa van:
    - `DCIM/`;
    - `PRIVATE/AVCHD/`, `PRIVATE/M4ROOT/` (Sony XAVC);
    - `XDROOT/`, `CONTENTS/` (P2);
    - `CLIP/`, `BRAW/`.
  - A felismerés csak mappanevet néz, fájlt nem olvas.
  - A cserélhető helyek figyelése `QFileSystemWatcher`-rel történik, időzítős lekérdezés nélkül.
- **Lista:**
  - kameránál a név és az „alapértelmezett” jelölés;
  - kártyánál a kötet neve, a felismert formátum (pl. „Sony XAVC”) és a szabad hely.
- **Fülek:**
  - *Adatok:*
    - kameránál: név, azonosító (a V4L2-eszköz), helyzet (elöl/hátul/külső, ha a Qt megadja);
    - kártyánál: csatolási pont, eszköz, fájlrendszer, méret, a felismert mappák.
  - *Képességek:*
    - kameránál: a támogatott formátumok (`QCameraDevice.videoFormats()`), vagyis felbontás, képkockasebesség-tartomány és képpontformátum;
    - kártyánál: hány klip van az ismert mappákban (csak a fájlnevek számolása, rekurzió legfeljebb 3 szintig) és mekkora az összméretük.
  - *Beállítások:*
    - kártyánál egy gomb: „Megnyitás a Médiaböngészőben”. Ez a meglévő Médiaböngésző panelt nyitja meg a kártya gyökerén.
    - D2 = igen esetén itt az R5 választó is.
    - Kameránál csak egy megjegyzés: a rögzítés a Live Studio része lesz.
  - *Diagnosztika:* időbélyeges napló a felismerésekről.
- **Objektumnevek:**
  - `settings.cameras.page` (`.list`, `.tabs`, `.tab.<kulcs>`);
  - `settings.cameras.openMediaBrowser`;
  - `settings.cameras.status`.

## 4. R2 – Rajztáblák

- **Felderítés:** `QInputDevice.devices()` azon elemei, amelyek típusa `Stylus`, `Airbrush` vagy `Puck`, vagy amelyek `Pressure` képességűek. Változáskor (`QInputDevice` hozzáadás) frissül.
- **Lista:** név, típus (toll, airbrush, egér-puck), a sorozatszám vagy a rendszer-azonosító.
- **Fülek:**
  - *Adatok:* név, típus, a gombok száma, a rendszer-azonosító, a hozzárendelt kijelző (ha a Qt megadja).
  - *Képességek:* nyomás, dőlés (X/Y), elforgatás, érintőnyomás, lebegés. Mindegyiknél igen vagy nem.
  - *Beállítások:* megjegyzés, hogy a nyomásgörbe és a gombok a rendszer beállításai. A CFA4-ben ma nincs tollat használó funkció, ezért saját beállítás nincs (D4).
  - *Diagnosztika:* időbélyeges napló.
- **Objektumnevek:** `settings.tablets.page` (`.list`, `.tabs`, `.tab.<kulcs>`), `settings.tablets.status`.

## 5. R3 – MIDI és vezérlőeszközök

- **Felderítés:** nincs új. A meglévő `surface.devices` adja a MIDI- és HID-vezérlőket, a `timecodeSync.devices` az időkód MIDI-portjait. A két lista egy oldalon jelenik meg, típus szerint jelölve.
- **Lista:** név, típus (MIDI-vezérlő, jog/shuttle, MIDI-időkód port), és hogy a CFA4 használja-e.
- **Fülek:**
  - *Adatok:* az eszköz azonosítója (`midi:<kliens>:<port>` vagy `hid:<vid>:<pid>`), gyártó és típus, ha ismert.
  - *Képességek:* a hozzárendelt profil és a hozzárendelések száma; időkódportnál, hogy MTC-t fogad-e.
  - *Beállítások:* hivatkozás a Vezérlőfelületek, illetve az Időkód-szinkron oldalra.
  - *Diagnosztika:* a `surface.devices` problémái és a profilfigyelmeztetések, amelyek ma a Vezérlőfelületek oldal alján vannak.
- A *Vezérlőfelületek* oldal változatlan marad (D5).
- **Objektumnevek:** `settings.midi.page` (`.list`, `.tabs`, `.tab.<kulcs>`), `settings.midi.open.controlSurfaces`, `settings.midi.open.timecodeSync`.

## 6. R5 – új beállítás (csak ha D2 = igen)

- `cameras.onCardInserted`: `nothing` | `notify` | `openMediaBrowser`, alapérték `notify`.
  - `notify`: a szerkesztő állapotsorában rövid üzenet jelenik meg egy „Megnyitás” gombbal.
  - `openMediaBrowser`: a Médiaböngésző a kártya gyökerén nyílik meg.
  - Import nincs automatikusan: a felhasználó választ.
- **Bekötés:**
  - A motor sémájába új `cameras` kategóriaként kerül (`crates/engine/src/settings.rs`, `settings_tests.rs`), ahogy a HW-004 F-ben a `displays` és a `storage`.
  - A Qt-szerkesztő a §3 figyelőjével veszi észre az új kártyát.

## 7. Átfedés más projektekkel

- **CFA4-LIVE-STUDIO-001 S2 (V4L2-rögzítés):**
  - Ez a terv csak listáz, nem nyit meg kamerát, és nem ad hozzá rögzítést.
  - Az „alapértelmezett webkamera” beállítás a Live Studio-é lesz, ha ott valami használja (D3).
- **CFA4-DECKLINK-READY-001:** a DeckLink-kártyák nem V4L2-eszközök, ezért itt nem jelennek meg. Ha a DeckLink-projekt később eszközlistát ad, az Áttekintés egy sorral bővülhet. Ez nem része ennek a tervnek.
- Ha a beolvasztási gazda mégis ütközést lát, a §2.8 szerint jelzem.

## 8. Sorrend és PR-ok

| PR | Tartalom | Root-művelet |
|---|---|---|
| G | R1 (Kamerák és kártyaolvasók) + az Áttekintés kamerasora | nem |
| H | R2 (Rajztáblák) + R3 (MIDI és vezérlőeszközök) + az Áttekintés többi sora | nem |
| I | R5 (`cameras.onCardInserted`), ha D2 = igen | nem |

- Egyik PR sem kockázatos a §2.9 szerint.
- Az új szövegek mind a 32 nyelvre lefordítva kerülnek be.
- A PR-ok egymásra épülnek: G a HW-004 F-ágára, H a G-re, I a H-ra.

## 9. Bizonyíték és mérés

- **Python-tesztek** (`python/tests/test_qt_settings_hardware.py`), hamis kamera-, kötet-, tábla- és `surface.devices`-listával:
  - lista és fülek;
  - kártyafelismerés mappaszerkezetből (DCIM, XAVC, P2, BRAW, és egy nem kamerás pendrive);
  - Médiaböngésző-gomb;
  - Áttekintés-sorok.
- **Motorteszt** az R5-höz.
- **Képernyőkép** a három oldalról, offscreen, a projekt `settings-menu/` mappájába.
- **Valódi eszközökön** a kamera, a kártyaolvasó, a rajztábla és a MIDI-vezérlő ellenőrzése a deferred listába kerül ([`docs/development/deferred-physical-tests.md`](../development/deferred-physical-tests.md)), mert a felhős gépen nincs ilyen eszköz. A gépadatokat a [`reference-machine.md`](../development/reference-machine.md) szerint a gépről olvasom, nem kérdezem.

## 10. Döntések (eldöntve 2026-11-28, a javaslat szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | Mindhárom oldal ebben a tervben, három PR-ban (G, H, I)? | Igen; a Kamerák és kártyaolvasók megy először, mert a vágóprogramnak ez a leghasznosabb. |
| D2 | Kerüljön-e be a „kártya csatlakoztatásakor” beállítás (R5)? | Igen, külön PR-ban (I), alapérték „értesítés”, automatikus import nélkül. |
| D3 | Legyen-e „alapértelmezett webkamera” beállítás? | Nem most; ma semmi sem használná (hatás nélküli mezőt nem veszünk fel). A Live Studio veszi fel, amikor rögzít. |
| D4 | A Rajztáblák oldal maradjon-e saját beállítás nélkül? | Igen; a nyomásgörbe és a gombok rendszerbeállítások, CFA4-funkció pedig még nem használ tollat. |
| D5 | A MIDI és vezérlőeszközök oldal csak olvasó áttekintés legyen-e, a Vezérlőfelületek oldal pedig maradjon? | Igen; így nincs kettős beállítás, és a megszokott Vezérlőfelületek oldal nem változik. |
| D6 | PTP/MTP-kamerák (USB-n csatolt fényképezőgép, telefon) felismerése? | Nem most; ehhez új függőség kellene (libgphoto2). Később külön terv dönthet róla. |

## Változásnapló

- 2026-11-28: FINAL 1.0 (D1–D6 a javaslat szerint).
- 2026-12-12: a `cameras.onCardInserted` (R5) saját séma-kategóriát kap a Hardver csoportban; a módosítás a
  [`CFA4-SETTINGS-HW-004.md`](CFA4-SETTINGS-HW-004.md) 10. fejezete (HW-009), a tulajdonos jóváhagyta.
