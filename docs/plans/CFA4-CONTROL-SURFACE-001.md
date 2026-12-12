# CFA4-CONTROL-SURFACE-001: alapterv (újraírva a régi tároló megszűnése után)

| Adat | Érték |
|---|---|
| Dátum | 2026-12-12 |
| Állapot | **JÓVÁHAGYVA** (István, 2026-12-12, „pótolni kell ami hiányzik”); bevitel dokumentum-PR-ban (R1.14a). A tartalom a vázlat szövege; az 1. pont 4 tétele hivatkozásjavítást vagy meglévő PR-t jelent, a 3. pont kérdései helyett a jóváhagyás áll |
| Alap | `ubuntuokos/CFA4-editor` `main` @ `fc879c5` (2026-12-12), csak olvasás |
| Módszer | A hiányzó tervekre hivatkozó szövegek, az ADR 0012, az F0 spec és átvételi jegyzőkönyv, a `hardware-parity.md` és a GESTURE-terv elolvasása. **A régi alapterv eredeti szövegét nem láttam**; ahol a forrásokból nem következik valami, azt „nem rekonstruálható” jelöli, nem találtam ki |
| Újraelemzés (projektszabály 2.) | Elvégezve a `main` jelenlegi állapotán; a talált eltérések az 1. pontban |

## 1. Az újraelemzés eredménye: öt tervből csak egyet kell újraírni

| Terv | Mi a helyzet 2026-12-12-én | Teendő |
|---|---|---|
| `CFA4-MODEL-MANAGER-001` | Megvan a `ubuntuokos/CFA4-AI_modules` tárolóban (`docs/ai/CFA4-MODEL-MANAGER-001.md`, 1.0 véglegesítve), a repó-audit helyesbítette (2026-12-07) | Nem kell újraírni; a hivatkozás elég |
| `CFA4-FF-CLI-001` | A #592 nyitott PR hozza vissza (az `OXIMEDIA-FOLLOWUP` tervfájl 7. fejezeteként, jóváhagyott terv) | Nem írom újra; a #592 beolvasztására vár |
| `CFA4-FX-AUTHORING-001` | Átnevezés: a szöveg `CFA4-EFFECTCHAIN-001` néven megvan (`docs/plans/CFA4-EFFECTCHAIN-001-0.1.md`); a DNEG-egyeztetés K-14 sora rögzíti az ütközést | Nem újraírás, hanem hivatkozásjavítás (a DNEG-tervben marad „FX-AUTHORING”) a gazda/tulajdonos döntésével |
| `CFA4-C2PA-001` | A terv tartalma az `ADR-0015-c2pa.md` (a tulajdonos 2026-11-15-én jóváhagyta a tervet) és az `OXIMEDIA-FOLLOWUP` 1. pontja | Nem kell újraírni; a hivatkozás az ADR-re mutasson |
| **`CFA4-CONTROL-SURFACE-001`** | Az alapterv fájlja nincs; ~49 hivatkozás szól rá. Megvan: ADR 0012, F0 spec, átvételi jegyzőkönyv, HID-értékelés, protokollszerződés, profilséma, függőség- és licencvizsgálat, GESTURE-001 (1.1, MG4…MG11), HW-CONTROL-SURFACES-001 | **Újraírás: ez a dokumentum** |

## 2. CFA4-CONTROL-SURFACE-001: az újraírt alapterv (rekonstrukció)

**Cél.** Egységes vezérlőfelület-motor: külső eszközök (Contour ShuttlePRO/ShuttleXpress jog-shuttle, általános MIDI-vezérlők: CC, Note, 14 bit, enkóderek, később motoros felületek, OSC) vezérlik a CFA4-et. A Kdenlive `jogshuttle` képességét a tulajdonos 2026-11-02-i döntése szerint be kell építeni. Forrás: ADR 0012.

**Alapelvek (ADR 0012, elfogadva 2026-11-13, véglegesítve 2026-11-16).**
1. Egyetlen igazságforrás a motor (L4): minden bemenet `SurfaceEvent` → leképezés → feloldott parancs; a Qt-ban nincs MIDI/HID-leképezés.
2. Rétegek: L1 `cfa4-surface-model` (típusok, parser, profilséma), L4 leképezés/Learn/profil/`surface.*` parancsok, L5 `cfa4-surface` (felderítés, hot-plug, olvasás, feedback), L6 `cfa4-cli serve`, Qt6 GUI (beállítások, Learn, MIDI Monitor).
3. HID: elsődlegesen `hidraw` + sysfs, tartalék `evdev`; libusb és hidapi elvetve. MIDI: ALSA Sequencer az `alsa` crate `seq` moduljával, `midir` nem.
4. Minden idő `cfa4_time::Tick`; két sor eszközönként (triggerek: korlátos, nem eldobó; folyamatos értékek: utolsó érték).
5. A `serve` protokoll additívan bővül (`surface.*` parancsok, `surfaceAction`/`surfaceLearn`/`surfaceDevices`/`surfaceMonitor`/`surfaceError` események), a `PROTOCOL = 1` marad.
6. Profil: saját JSON (`cfa4-surface-profile`, v1), `Control Surfaces/` mappa, `atomic_write`.
7. Kódátvétel: Ardour és Mixxx csak viselkedési referencia; a Kdenlive `jogshuttle` a `licensing.md` szerint portolható (fejléc, `ATTRIBUTION.md`, §5 sor).
8. OSC később, külön modulként; az Event Fabric-re legfeljebb audit/állapot esemény kerül külön döntéssel.
9. Ütemezés: az F1a a Qt6 GUI befejezése után (2026-11-02-i döntés); a Qt-független Rust rész előbb indulhat (2026-11-13).

**Fázisok és állapot (az F0 átvételi jegyzőkönyv és a repó alapján).**

| Fázis | Tartalom | Állapot a `main`-en |
|---|---|---|
| F0 | ADR, műszaki spec, HID-értékelés, protokollszerződés, séma, átvételi jegyzőkönyv | **Lezárva, véglegesítve (2026-11-16)** |
| F1a | Settings ▸ Control Surfaces, MIDI Monitor, Learn-állapotgép, ShuttlePRO `hidraw`, fader/potméter pickup, profilfájlok, udev-szabály | Kód a `main`-en (jelentés szerint #1311, #1383, #1385); a crate-ek: `surface-model`, `surface`, `surface-catalog`, `surface-adapters` |
| F1 elfogadás | M1–M10 fizikai mérés a referenciagépen ShuttlePRO-val | **Nyitott**: a sablon (`docs/audit/hw/CFA4-CONTROL-SURFACE-M1-M10.md`) üres; a hiány sora a `deferred-physical-tests.md`-ben legyen |
| F2 | Beépített profilok, visszajelzés (LED, motoros fader), projektprofil | Az F1 igazolása után; részben a HW-CONTROL-SURFACES-001-gyel közös |
| Bővítések | Gesztusvezérlés (ADR 0012 kiegészítése 2026-11-23, MG0…MG11), evdev egérút (MG7) | A GESTURE-001 1.1 és az MG-tervek a `docs/plans/`-ben |

**Kapcsolatok.** `CFA4-HW-CONTROL-SURFACES-001` (F2 és közös makró-/láncmodell), `CFA4-CONTROL-SURFACE-GESTURE-001` (a GESTURE a motor kiterjesztése; a `DeviceSetting.bindings` modellbővítése közös döntés), `TIMECODE-SYNC-LTC-MTC` (második ALSA-kliens: az MTC-t a surface kiszűri), Kdenlive-terv (jog-shuttle sor).

**Nem rekonstruálható az alaptervből** (a forrásokban nincs meg, ezért nem írom le; a tulajdonos pótolja vagy kijelenti, hogy nem kell): az eredeti ütemezés és óra-becslés, az eredeti WP-bontás számozása (az F0 jegyzőkönyv a WP0, WP1, WP3, WP5 számokat említi), az eredeti nyitott-döntés lista.

## 3. Jóváhagyás
A tulajdonos 2026-12-12-én jóváhagyta a pótlást. A „nem rekonstruálható” elemek (eredeti ütemezés, WP-számozás, nyitott-döntés lista) hiányoznak az alaptervből; pótlásuk külön tulajdonosi kérésre történik. A MODEL-MANAGER, FF-CLI (#592), FX-AUTHORING (EFFECTCHAIN-001) és C2PA (ADR-0015) hivatkozásainak javítása külön lépés, ez a PR azt nem végzi el.
