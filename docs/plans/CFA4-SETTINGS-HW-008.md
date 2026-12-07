# CFA4-SETTINGS-HW-008 – Hangeszközök és Memória oldal az eszközoldal-mintán

**Állapot:** FINAL 1.0 – a tulajdonos 2026-11-29-én a D1–D7 döntési pontokat a javaslat szerint elfogadta,
majd a tervet jóváhagyta és véglegesítette. A terv minden további módosítása után a munka a tulajdonos újabb
jóváhagyásáig áll ([`docs/coordination.md`](../coordination.md) §2.10).
**Dátum:** 2026-11-29 (véglegesítve 2026-11-29) · **Tulajdonos:** ubuntuokos
**Projekt:** „CFA4 hardver beállítása”.
**Előzmény:** menüterv [`CFA4-SETTINGS-MENU-001.md`](CFA4-SETTINGS-MENU-001.md), „Hardver és eszközök”
táblázat: *Memória* és *Hangeszközök* („áthelyezés”). A HW-002…HW-007 után ez a két oldal maradt a csoportból,
amely még nem az eszközoldal-mintát követi. A többi eszközoldal (Gyorsítók, Kijelzők, Tárolók, Kamerák,
Rajztáblák, MIDI, Rendszer, GPU Unlock adatlap) kész, Ready for review állapotban (gazda-issue #1940).
**Feltétel:** a HW-003…HW-007 PR-lánca (#1932 … #2127) előbb kerüljön be, vagy az M/N PR erre a láncra épül, ahogy
az eddigi HW-PR-ok, mert a közös `device_page.py` és `settings_devices.py` ott van.

## 1. Kiinduló állapot (a #2127 ágán mérve)

- **Hangeszközök** (`audioHardware`): sima űrlap, az egui-val közös `prefs.schema` sorokból. Az eszközlista a Qt
  `QMediaDevices`-ből jön (`main_window.audio_devices`), csak nevekkel.
- **A Qt-felületen a mezők nagy része hatás nélküli:**

| Mező | Hat a Qt-ban? | Mi történik ma |
|---|---|---|
| Device Class (`deviceClass`) | nem | a Qt nem ad hostlistát (`"hosts": []`), a mező üres; a leírás CoreAudio/WASAPI-t említ, ami Linuxon nincs |
| Default Output (`defaultOutput`) | **igen** | a monitorok és a felolvasás ezen szól (`monitor.output_device`) |
| Default Input (`defaultInput`) | nem | a Hangalámondás a rendszer alapértelmezett bemenetét veszi (`voiceover.default_input`) |
| I/O Buffer Size (`bufferSize`) | nem | a Qt-lejátszás puffere a szinkronhoz szükséges előtöltésből számolódik (`AUDIO_LEAD_SECONDS`) |
| Sample Rate, Force document rate | nem | a Qt mindig a lejátszott anyag mintavételezésével nyitja a kimenetet, vagyis a „force” mindig be van kapcsolva |
| Output Mapping (`mapLeft`, `mapRight`) | nem | a kimenet mindig kétcsatornás, a bal/jobb az eszköz 1–2. csatornájára megy; a leképezés csak az egui-ban hat |

- **Memória** (`memory`): a `memoryInfo` sor a dekódolt képek gyorsítótárát mutatja. A
  `memory.ramReservedGb` letiltott mező, sehol nem hat. A rendszer memóriájáról (teljes, szabad, swap, zram,
  cgroup-korlát) a CFA4 ma semmit nem mutat.
- **Átfedés:** a nyitott **#1959** (CFA4-BINAURAL-MONITOR-001, B-04b) egy *Headphones* csoportot tesz az
  Audio Hardware oldalra (`audio.headphones*` jellegű sorok). Ehhez a tervhez nem nyúlunk: a sorai az új
  oldal *Beállítások* fülén változatlanul megjelennek (R1.4, R1.10).

## 2. Hatókör

**Benne van:**

- **M:** Hangeszközök oldal az eszközoldal-mintán (lista, részletek, Tesztelés), a hatás nélküli Qt-mezők
  kezelése (D2), a Default Input és az Output Mapping bekötése a Qt-ba (D3, D4).
- **N:** Memória oldal az eszközoldal-mintán, a rendszer memóriaadatai a motorból (`hardware.memory`), a
  `ramReservedGb` kezelése (D7). Áttekintés-sorok frissítése mindkettőhöz.

**Nincs benne:** új hangháttér (JACK, közvetlen ALSA), a PipeWire beállításainak módosítása (kvantum,
mintavételezés: rendszerbeállítás, nem CFA4-é, menüterv 2. alapelv), egui-módosítás, a fejhallgatós monitor
(#1959), LTC-eszközök (Időkód-szinkron oldal, változatlan), vezérlőfelületek (CONTROL-SURFACE-001).

## 3. M – Hangeszközök

**Felderítés:** csak olvasva, a Qt `QMediaDevices`/`QAudioDevice` adataiból; új függőség nincs. A lista
`audioInputsChanged` / `audioOutputsChanged` jelre magától frissül (USB-hangkártya be- és kihúzása).

- **Fejléc:** Felismerés, Tesztelés, utolsó felismerés ideje; mellette csak olvasható sor: **Hangkiszolgáló:**
  PipeWire / PulseAudio-tartalék / nincs (az `audio_backend.probe` eredménye, okkal, ha tartalékra váltott).
- **Lista:** név, irány (kimenet / bemenet), „rendszer-alapértelmezett” és „CFA4 használja” jelölés, állapot
  (csatlakoztatva; a beállításban szereplő, de most nem látható eszköz „offline” sorként marad).
- **Adatok fül:** leírás, azonosító (`QAudioDevice.id`), csatornaszám (min–max), mintavételezés (min–max),
  mintaformátumok, előnyben részesített formátum, csatornakonfiguráció.
- **Képességek fül:** pipás lista: lejátszás 48 kHz sztereó float, 96 kHz, többcsatornás kimenet (>2), felvétel.
- **Beállítások fül:** a CFA4-mezők (D2 szerint), plusz a #1959 *Headphones* sorai, ha bekerültek.
- **Diagnosztika fül:** időbélyeges napló (megnyitási hibák, a monitorok „Audio output is not responding”
  üzenetei ebben a munkamenetben).
- **Tesztelés:** kimenetnél 1 kHz-es, −18 dBFS-es hang 1 s-ig a bal, majd 1 s-ig a jobb csatornán, a
  kimeneti leképezés szerint (D4); bemenetnél 3 s szintmérés csúcs- és RMS-értékkel. A rendszeren semmit
  nem változtat; lejátszás közben a gomb le van tiltva.
- **Bekötés:**
  - D3: a Hangalámondás az `audioHardware.defaultInput` eszközét veszi, ha a saját választója
    „Alapértelmezett”; ha az eszköz nincs csatlakoztatva, a rendszer alapértelmezettjét, és ezt kiírja.
  - D4: ha a kimeneti eszköznek kettőnél több csatornája van, a monitor N csatornán nyitja a kimenetet, és a
    bal/jobb a `mapLeft`/`mapRight` csatornára kerül (a többi csend). Kétcsatornás eszközön a mai út marad.
    Az eszköz csatornaszámán túli érték az 1–2. csatornára esik vissza, ahogy a mai felirat mondja.
- **Automatizálás:** `settings.audio.devices`, `settings.audio.refresh`, `settings.audio.test`,
  `settings.audio.backend`; parancsazonosító a Teszteléshez: `settings.audioHardware.test`.

## 4. N – Memória

- **Motor (Rust):** új `hardware.memory` serve-metódus a `cfa4-route` leltára mellett: `/proc/meminfo`
  (MemTotal, MemAvailable, SwapTotal, SwapFree), `/sys/block/zram*/` (méret, tömörítési arány), a saját
  cgroup `memory.max` korlátja. Csak olvas; hamis gyökérkönyvtáras tesztekkel (mint a HW-006 sysfs-része),
  ellenséges számokra `checked_*`/`saturating_*` (R2.4). Hiányzó fájl = „ismeretlen”, nem hiba.
- **Qt oldal:** egyetlen „eszköz” a rendszermemória; az Adatok fülön a fenti értékek, plusz a CFA4 saját
  fogyasztása (dekódolt képek MB-ban, mint ma). A Beállítások fülön a `memory.frameCacheMb`.
- **Figyelmeztetés:** ha a képkocka-gyorsítótár kerete nagyobb, mint a szabad memória fele, vagy nagyobb a
  cgroup-korlátnál, az oldal és az Áttekintés kiírja. Automatikusan nem állít át semmit (5. alapelv).
- **VRAM:** nem itt; a Gyorsítók oldal mutatja, ahol a meghajtó megadja.

## 5. Átfedés más projektekkel

- **#1959 (B-04b):** ugyanazt az oldalt bővíti. Ha előbb kerül be, az M a sorait veszi át a Beállítások fülre;
  ha később, a két PR egy-egy sort ütközhet a `settings.rs`-ben és a `hu.tsv`-ben: a saját soraimat adom
  hozzá, az övéiket nem írom át (R1.10). Ezt a PR-ban jelzem a gazdának.
- **LTC (Időkód-szinkron):** a motor saját hangrétegén megy, nem a Qt-n; nem változik.

## 6. Sorrend és PR-ok

| PR | Tartalom | Root |
|---|---|---|
| terv | ez a fájl | nem |
| M | Hangeszközök oldal + Tesztelés + D2–D4, Áttekintés-sor | nem |
| N | `hardware.memory` (Rust) + Memória oldal + figyelmeztetés, Áttekintés-sor | nem |

Mindkettő Ready for review-ként kerül a #1940 gazda-issue-ba; `docs/qt-parity.md` 4.5 sora és a
`docs/settings-menu.md` frissül.

## 7. Bizonyíték és mérés

- Python: `test_qt_settings_audio.py` (offscreen, hamis `QMediaDevices`-adatokkal és valós motorral):
  lista, offline sor, Tesztelés jelfolyama, D3 választás, D4 csatorna-elosztás (a kimeneti puffer mintái).
- Rust: `hardware.memory` hamis `/proc` és `/sys` gyökérrel, sérült és túlcsorduló értékekkel.
- Képernyőkép: `settings-audioHardware-qt.png`, `settings-memory-qt.png` a projektmappába.
- Fizikai teszt (referenciagép, USB-hangkártya, többcsatornás kimenet): ha itt nem futtatható, sor a
  `docs/development/deferred-physical-tests.md`-be (R1.15).
- Kapuk a `CLAUDE.md` szerint (`cargo xtask ci`, tesztek, `ruff`, `mypy`, `pytest`).

## 8. Döntések (eldöntve 2026-11-29, a javaslat szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | A Hangeszközök és a Memória egy tervben, két PR-ban (M, N), a Hangeszközök előbb? | Igen; a hang a vágásnál mindennapos, a Memória kisebb. |
| D2 | Mi legyen a Qt-ban hatás nélküli mezőkkel (Device Class, I/O Buffer Size, Sample Rate, Force document rate)? | A Qt-oldal nem mutatja őket (a sémában maradnak az egui miatt); helyettük csak olvasható sorok: Hangkiszolgáló, és „a lejátszás az anyag mintavételezésével szól”. Hatás nélküli mezőt nem mutatunk. |
| D3 | Kösse-e be a Qt a Default Input mezőt a Hangalámondásba? | Igen, a Hangalámondás „Alapértelmezett” választása ezt jelentse. |
| D4 | Kösse-e be a Qt az Output Mapping-et (többcsatornás hangkártyák)? | Igen, kettőnél több csatornás eszközön; kétcsatornáson marad a mai út. A másik lehetőség az elrejtés, de stúdiós hangkártyánál ez valódi igény. |
| D5 | Legyen-e Tesztelés gomb (tesztjel kimenetre, szintmérés bemenetre)? | Igen, a közös eszközoldal-minta része; a rendszeren nem változtat. |
| D6 | Honnan jöjjenek a rendszer memóriaadatai? | Rust, a motorból (`hardware.memory`), hamis gyökeres tesztekkel, a „Rust first” szabály szerint. |
| D7 | Mi legyen a sehol nem ható `memory.ramReservedGb` mezővel? | A Qt-oldal nem mutatja (D2 elve), helyette a figyelmeztetés jelzi, ha a gyorsítótár-keret túl nagy a géphez. |
