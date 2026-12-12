# CFA4-EXCLUSION-REGISTER-001 – A kizárt technológiák nyilvántartása

**Állapot:** FINAL 1.2 – a tulajdonos jóváhagyta 2026-11-29-én („a tervet jóváhagyom véglegesítsd”); a 7. pont döntései a javaslat szerint (2026-11-28); az 5. pont (PR-bontás) a tulajdonos 2026-11-29-i döntésével módosítva (TC-02)
**Dátum:** 2026-11-28 (FINAL: 2026-11-29)
**Alap:** `main` @ `4e6f9b0`; az előzménye a CFA4-RULE-PERF-GATE-001 (#1919)
**Kapcsolódó szabály:** `AGENTS.md` CFA4-szakasz, „Conditionally excluded technologies: the performance gate”

---

## 1. Cél és indoklás

A teljesítménykapu (CFA4-RULE-PERF-GATE-001) szerint a korábban **teljesítmény miatt**
kizárt technológia mérés után bevonható, a **licenc, biztonság, gyártófüggetlenség, szabadalom
vagy tulajdonosi döntés** miatt kizárt viszont kizárva marad. Az agentnek tehát minden
kizárásnál tudnia kell, melyik okból zártuk ki.

Ma a kizárások szétszórva élnek: a `main` `docs/plans`, `docs/adr`, `docs/security` és a
szabályfájlok szövegében 207 sor tartalmaz kizárást vagy tiltást („kizárva”, „tilos”,
„elutasítva”, „elvetve”, „nem használható” …), több mint 60 fájlban. Ugyanaz a technológia
több tervben, eltérő indoklással szerepel (pl. a Conda 9 tervben), és az okot sehol nem
osztályozzuk. Emiatt egy agent:

- teljesítménykapu alá vehet egy licenc miatt kizárt technológiát (pl. az FFmpeg DeckLink-útját,
  amely `--enable-nonfree`-t kívánna), vagy
- elutasíthat egy csak teljesítmény miatt kizártat, holott a szabály szerint köteles megvizsgálni
  (pl. a Meilisearch-öt vagy egy Python-videókönyvtárat).

A terv egyetlen nyilvántartást hoz létre, amely minden kizárásnál rögzíti az okot és azt,
hogy a teljesítménykapu alá eshet-e.

## 2. Hatókör

**Benne van:**

1. Új dokumentum: `docs/excluded-technologies.md` (a nyilvántartás).
2. A nyilvántartás feltöltése a `main` teljes átvizsgálásával (`docs/plans/**`, `docs/adr/**`,
   `docs/security/**`, `docs/audit/**`, `AGENTS.md`, `CLAUDE.md`, `VISION.md`, `docs/licensing.md`,
   `docs/coordination.md`, `docs/agents.md`, `deny.toml`, `xtask` tiltólisták).
3. Egy mondat az `AGENTS.md` teljesítménykapu-pontjába, amely a nyilvántartásra mutat (a szabály
   szövege nem változik, nem ismétlődik).
4. Egy gépi ellenőrzés (`cargo xtask exclusions` vagy Python-szkript a meglévő ellenőrzők mellett),
   amely a nyilvántartás formátumát és a forráshivatkozások létezését vizsgálja.

**Nincs benne:**

- Egyetlen kizárás feloldása sem. A nyilvántartás csak rögzít és osztályoz; a teljesítménykapu
  alá sorolt tételek bevonása mindig külön terv, mérés és tulajdonosi jóváhagyás.
- A meglévő tervek szövegének átírása. A tervek archív rögzítések maradnak; a nyilvántartás
  hivatkozik rájuk.
- A soron belüli adatvalidációs „elutasítva” sorok (hibakódok, `*_FORBIDDEN`, tranzakciós
  szabályok) – ezek nem technológiák, a feldolgozás kiszűri őket.

## 3. A nyilvántartás formátuma

Egy táblázat, technológiánként egy sor:

| Mező | Tartalom |
|---|---|
| `id` | `EX-NNN`, egyedi, sosem újrahasznosítva |
| Technológia | név, és ha kell, változat vagy komponens |
| Ok-kategória | egy vagy több az alábbi kódokból |
| Kapu alá eshet? | `igen` / `nem` / `tulajdonosi döntés kell` |
| Hatókör | hol tilos (termék, csomag, CI, fejlesztői eszköz, AI-worker) |
| Forrás | terv/ADR/szabály útvonala és szakasza, a tulajdonosi döntés dátuma |
| Állapot | `kizárva` / `feltételesen kizárva` / `feloldva (dátum, hivatkozás)` |

**Ok-kategóriák:**

| Kód | Ok | A teljesítménykapu alá eshet? |
|---|---|---|
| `TELJ` | teljesítmény, erőforrás, responsivitás, skálázás | **igen** |
| `INTEG` | integrációs költség: új folyamat, második adatbázis, második motor vagy ABI | **igen** (a kapu „Integráció” feltétele) |
| `STAB` | összeomlási kockázat az editorfolyamatban (C/C++ FFI, `unsafe`) | **igen**, ha külön folyamatba izolálható (a §0 és a „Non-Rust components” szerint) |
| `MIN` | minőségi korlát (pl. 8 bites csővezeték a 10/16 bites láncban) | **tulajdonosi döntés kell** (D2) |
| `LIC` | licenc (GPL-2.0-only, AGPL a folyamatban, NC/ND, licenc nélküli, zárt) | **nem** |
| `BIZT` | biztonság (pickle, automatikus letöltés, felhő alapértelmezésként) | **nem** |
| `GYF` | gyártófüggetlenség | **nem** |
| `SZAB` | szabadalom (`cfa4-restricted-extras` modell) | **nem** – az Ubuntu-modell kezeli |
| `PLAT` | platformdöntés (csak Qt6, csak Linux AMD64, csak Ubuntu 26.04 csomagforrás) | **nem** |
| `TULAJ` | kifejezett, végleges tulajdonosi kizárás (pl. Conda, zárt protokollok) | **nem** |
| `ELÉR` | nem elérhető (pl. nincs az Ubuntu 26.04-ben, archivált fork) | **igen**, ha elérhetővé válik |

## 4. Kezdeti tételek (a `main` @ `4e6f9b0` átnézéséből, nem teljes)

Ezek mintatételek, hogy a besorolás látható legyen. A teljes lista a K2 lépésben készül el.

| Technológia | Forrás | Javasolt kategória | Kapu? |
|---|---|---|---|
| Conda-család (Anaconda, Miniconda, Miniforge, Mamba, micromamba) | `AGENTS.md` (#1919), 9 terv | `TULAJ` | nem |
| HandBrake kódja (GPL-2.0-only) | `AGENTS.md`, `docs/licensing.md` §3 | `LIC` | nem |
| Ultralytics YOLO a CFA4-folyamatban (AGPL-3.0) | `OBJECT-MASK-PLAN-001`, `docs/licensing.md` §3 | `LIC` (választható workerként feloldva, 2026-11-22) | nem |
| FFmpeg DeckLink-eszköz (`--enable-nonfree`) | `CFA4-DECKLINK-001-FINAL-1.0` | `LIC` | nem |
| NDI és más zárt protokollok | `CFA4-LIVE-STUDIO-001` | `TULAJ` + `LIC` | nem |
| Pickle-alapú modellfájlok (`.pth`, `.ckpt`) betöltése | `CFA4-SECURITY-001` S9, `docs/security/threat-model.md` | `BIZT` | nem |
| Automatikusan letöltő build-szkriptek (pl. `build_usd.py`) | `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001` audit | `BIZT` | nem |
| Felhős AI alapértelmezésként | ADR 0006, `VISION.md` 2.3 | `BIZT` + `TULAJ` | nem |
| FLTK, Flutter-híd (`lumit-bridge`), Potree (JS/WebGL) | `CFA4-CINECERT-001-v2.3`, `CFA4-VFX-001-VFX-1-DONOR-INVENTORY`, `CFA4-POINTCLOUD-001-0.1` | `PLAT` | nem |
| WPE WebKit | `CFA4-LIVE-STUDIO-001` | `ELÉR` (nincs az Ubuntu 26.04-ben; a Qt WebEngine váltotta) | igen, ha elérhető |
| hidapi, libusb/rusb, saját `unsafe` ioctl | `CFA4-CONTROL-SURFACE-HID-EVALUATION`, ADR 0012 | `STAB` | igen, ha izolált (a `elgato` gyermekfolyamat már ilyen) |
| libdcp / DCP-o-matic linkelése az editorfolyamatba | ADR 0011 | `STAB` | igen, külön folyamatként (ADR 0011 így oldja meg) |
| Meilisearch (második keresőmotor) | `CFA4-BACKLOTHUB-G2-07-SEARCH` | `INTEG` | igen |
| PyAV (második libav ABI) | `CFA4-RENDER-INTEGRATION-PLAN-001` A7/A11 | `INTEG` | igen |
| MoviePy, Manim, VidGear (8 bites csővezeték) | `CFA4-RENDER-INTEGRATION-PLAN-001` A11 | `MIN` | tulajdonosi döntés kell |
| Movis | `CFA4-RENDER-INTEGRATION-PLAN-001` A11 | `MIN` | tulajdonosi döntés kell |
| Lumen / Lumiscia (kísérleti Vulkan-benchmark) | `CFA4-RENDER-INTEGRATION-PLAN-001` | `ELÉR` (csak ebből a ciklusból kizárva) | igen |
| OpenRV, xSTUDIO beágyazása | `CFA4-BACKLOTHUB-G3-FUGGOSEG-ES-LICENCNYILVANTARTAS` | `INTEG` | igen |
| asdcplib libphdr | `CFA4-CINECERT-001-v2.3` | `ELÉR` (kísérleti) | igen |
| DNEG OpenVDB / USD forkok | `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001` audit | `ELÉR` (az upstream ASWF-projekt használandó) | igen, ha a fork egyedi értéket ad |
| NC licencű tesztanyagok (pl. CC BY-NC tesztképek) | `CFA4-CINECERT-001-v2.3` | `LIC` | nem |

## 5. Lépések és PR-bontás

**Módosítás (tulajdonosi döntés, 2026-11-29):** a FINAL 1.1 eredetileg három PR-t írt elő, ez
azonban ütközött a `docs/agents.md` §5 TC-02 szabályával (egy munkamenet, legfeljebb egy nyitott
PR). A tulajdonos döntése: minden lépés **egyetlen PR-ba** kerül (#2010), egymást követő
commitokkal.

| Lépés | Tartalom | Commit a #2010-ben |
|---|---|---|
| **K0** | Ez a terv jóváhagyva a `docs/plans/` mappába | 1. |
| **K1** | `docs/excluded-technologies.md` váz: formátum, kategóriák, a 4. pont tételei | 2. |
| **K2** | Teljes átvizsgálás, minden tétel felvétele forrással; a bizonytalan besorolások listája a tulajdonosnak | 2. (ugyanaz) |
| **K3** | Ellenőrző szkript (formátum, egyedi `id`, létező forrásútvonal) a gyors, nem fordító ellenőrzésbe (`scripts/ci/check-linux-amd64.sh`), blokkolóként (D4); az `AGENTS.md`-be egy hivatkozó mondat; a `docs/agents.md` §5-be a D3 szerinti sor | 3. |

A PR szabályfájlt (`AGENTS.md`, `docs/agents.md`) és CI-szkriptet érint, ezért CodeRabbit-review
kell (`docs/coordination.md` §2.9).

## 6. Követelmények és ellenőrzés

| Id | Követelmény | Ellenőrzés |
|---|---|---|
| R1 | Minden technológiai kizárás, amely a `main` szövegében szerepel, szerepel a nyilvántartásban | K2 átvizsgálási jegyzőkönyv a nyilvántartás végén: a 207+ találat mindegyike vagy tétel, vagy indokoltan kiszűrt (nem technológia) |
| R2 | Minden tételnek van ok-kategóriája és „Kapu alá eshet?” értéke | ellenőrző szkript (K3) |
| R3 | Minden forráshivatkozás létező fájlra mutat | ellenőrző szkript (K3) |
| R4 | Az `id` egyedi és nem használjuk újra | ellenőrző szkript (K3) |
| R5 | Egy tétel sem kerül „feloldva” állapotba tulajdonosi döntés és hivatkozás nélkül | ellenőrző szkript: a `feloldva` sorban kötelező a dátum és a hivatkozás |
| R6 | A szabály szövege nem ismétlődik; az `AGENTS.md` csak hivatkozik | kézi ellenőrzés a PR-ban |
| R7 | A `docs/agents.md` §5 kimondja, hogy új terv a nyilvántartás `EX-NNN` azonosítójára hivatkozik és ugyanabban a PR-ban frissíti (D3) | kézi ellenőrzés a PR-ban |

## 7. Tulajdonosi döntések (elfogadva a javaslat szerint, 2026-11-28)

- **D1 – A nyilvántartás helye.** Elfogadva: `docs/excluded-technologies.md` (önálló dokumentum).
- **D2 – A minőségi okból kizártak (`MIN`).** A teljesítménykapu nem említi a minőséget (pl. 8
  bites csővezeték). Elfogadva: a `MIN` tétel nem esik automatikusan a kapu alá; bevonás csak
  akkor, ha a technológia a minőséget nem rontó útvonalon (pl. csak előnézetben, csak 8 bites
  forráson) használható, és ezt a tulajdonos tételenként jóváhagyja.
- **D3 – Kötelező hivatkozás új tervekben.** Elfogadva: igen – minden új terv, amely technológiát
  kizár vagy bevon, a nyilvántartás `EX-NNN` azonosítójára hivatkozik, és a nyilvántartást
  ugyanabban a PR-ban frissíti. Ehhez a `docs/agents.md` §5 tervezési szokásaiba egy sor kerülne.
- **D4 – A CI-kapu szintje.** Elfogadva: az ellenőrző szkript a gyors, nem fordító kapuban fut,
  és blokkoló.
- **D5 – Munkamenet.** Elfogadva: ez a munkamenet végzi (a CFA4-RULE-PERF-GATE-001 közvetlen
  folytatása), a PR-okat a gazda olvasztja be.

## 8. Kockázatok

- **Hiányos átvizsgálás:** a 207 találat kulcsszavas; kimaradhat olyan kizárás, amely más
  szóval szerepel. Kezelés: a K2 további kifejezéseket is keres („helyett”, „nem javasolt”,
  „never”, „must not”), és a tervek „Elvetett alternatívák” szakaszait külön átnézi.
- **Hibás besorolás:** egy licencokú kizárás `TELJ`-ként kerülne be. Kezelés: a bizonytalan
  tételek „tulajdonosi döntés kell” értéket kapnak, és a nyilvántartás külön szakaszában listázva a
  tulajdonos elé kerülnek.
- **Elavulás:** egy új terv új kizárást hoz, és a nyilvántartás lemarad. Kezelés: D3.

---

## Döntések a 7 nyitott besorolásról (2026-11-29, elfogadva)

**Állapot:** ELFOGADVA – a tulajdonos a javaslatokat elfogadta 2026-11-29-én („javaslataidat elfogadom”)
**Dátum:** 2026-11-29
**Alap:** #2010, `docs/excluded-technologies.md` „Tulajdonosi döntésre váró besorolások” szakasz
**Jóváhagyás után:** a döntések beírása a nyilvántartásba a #2010-ben (Ok, Kapu, Hatókör oszlop és
a döntés dátuma a Forrásban), a „Tulajdonosi döntésre váró” szakasz kiürül.

Egyik döntés sem old fel kizárást. A „Kapu: igen” csak annyit jelent, hogy egy későbbi terv mérés
után javasolhatja a bevonást, és arról is külön döntesz.

---

### 1. EX-042 – SpiffWorkflow (Python BPMN-munkafolyamat-motor)

- **Forrás:** `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md`:
  „SpiffWorkflow (BPMN) elvetve, ahogy a G1-ben.” Az okot sem a G2-04, sem a G1 nem írja le.
- **Amit tudunk:** a BacklotHub saját workflow-motort kapott (G2-04). A SpiffWorkflow licence
  LGPL-3.0, GPL-3-kompatibilis (a felvételkor ellenőrizendő). Licenc- vagy biztonsági akadályt a
  forrás nem említ.
- **Lehetőségek:**
  - **A:** `INTEG`, Kapu: igen. Második motor lenne a saját mellett; mérés után bevonható, ha előnyt hoz.
  - **B:** `TULAJ`, Kapu: nem. Végleges kizárás, mert a BacklotHub saját motort használ.
- **Javaslat: A.** Licencakadály nincs, a kizárás oka csak az, hogy nem kell második motor.

### 2. EX-049 – OxiMedia (mint egész)

- **Forrás:** `docs/plans/OXIMEDIA-FOLLOWUP-2026-11-15.md`: „maga nem használható”, de két ötlete
  átvehető; újraértékelés 2027 elején. A CIEDE2000/SSIM-metrikák átírása már bent van
  (`cfa4-metrics`, Apache-2.0, nyilvántartva).
- **Amit tudunk:** Apache-2.0, tiszta Rust „FFmpeg + OpenCV” jellegű könyvtár. Licencakadály
  nincs. A CFA4 saját Rust-motorja mellett második médiamotor lenne.
- **Lehetőségek:**
  - **A:** `INTEG`, Kapu: igen; a 2027-es újraértékelés ennek a sornak a felülvizsgálata.
  - **B:** `TULAJ`, Kapu: nem.
- **Javaslat: A.** Ez egyezik a terv saját újraértékelési szándékával.

### 3. EX-058 – az upstream segédkönyvtár-gyűjtemény opcionális DWG-hídja

- **Forrás:** `docs/plans/CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md`: „MPL-2.0 harmadik fél, külön
  függőség; kizárt, nem vesszük át.” Ok nincs megadva.
- **Amit tudunk:** maga a híd MPL-2.0, ami GPL-3-kompatibilis. A DWG olvasása azonban mindig egy
  mögöttes könyvtáron múlik, és ezeknek nagyon eltérő a licence: van GPL-3-as és van zárt is. Hogy
  ez a híd melyiket használja, azt a forrás nem rögzíti.
- **Lehetőségek:**
  - **A:** a mögöttes DWG-könyvtár licencének ellenőrzése, utána besorolás (`INTEG`, Kapu: igen, ha
    nyílt; `LIC`, Kapu: nem, ha zárt). Addig a sor marad „tulajdonosi döntés kell”.
  - **B:** `PLAT`, Kapu: nem. A CAD-formátumok nem részei a CFA4 céljának.
  - **C:** `LIC`, Kapu: nem, ellenőrzés nélkül, óvatosságból.
- **Javaslat: A.** Az ellenőrzés egy licencvizsgálat, kód nem kell hozzá. Amíg nincs eredmény, a
  sor nem kerülhet a kapu alá.
- **A licencvizsgálat eredménye (2026-11-29, az elfogadott A szerint):** az EC-donor
  (a felsőbb projekt effektcsomagja, `171e92b0`) `Cargo.lock`-ja a a felsőbb projekt segédkönyvtár-gyűjteményére mutat; ott a
  `crates/dwg` (`craft-dwg`) az `acadrust` 0.6.6 crate-et használja változatlanul. Az `acadrust`
  (crates.io, `hakanaktt/acadrust`) tiszta Rust, licence MPL-2.0, „Incompatible With Secondary
  Licenses” (Exhibit B) jelölés nélkül, tehát GPL-3-kompatibilis; a DWG-olvasó részei a MIT licencű
  ACadSharpból származnak (`THIRD_PARTY_NOTICES.md`). Zárt vagy GPL-2.0-only komponens nincs benne.
  **Besorolás: `INTEG`, Kapu: igen.** Bevonás csak külön terv, mérés és jóváhagyás után, külön
  folyamatban (a híd ehhez saját gyermekfolyamat-workert ad), MPL-2.0 sorral a `docs/licensing.md`
  §5 regiszterében.

### 4. EX-045 – MoviePy, Manim, VidGear (8 bites csővezeték)

- **Forrás:** `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` A11: „Kizárva **ebből a ciklusból**”;
  MoviePy: MQ-1 FAIL (8 bites RGB), Manim: 8 bites kimenet, VidGear: OpenCV, 8 bites BGR.
- **Amit tudunk:** a render-terv mozi-minőségi kapuja (MQ-1: legalább 16 bites belső pontosság)
  miatt estek ki. Licencakadály nincs. A kizárás a render-terv aktuális ciklusára szól.
- **Lehetőségek:**
  - **A:** `MIN`, Kapu: nem a mozis render-láncban; előnézetben vagy 8 bites forrás útvonalán csak
    külön tervvel és a te tételenkénti döntéseddel (D2).
  - **B:** `MIN`, Kapu: nem, minden útvonalon.
- **Javaslat: A.** Ez a D2 döntésed szó szerinti alkalmazása, és nyitva hagyja a render-terv
  következő ciklusát.

### 5. EX-046 – Movis

- **Forrás:** ugyanaz (A11): „Mozi láncba nem.”
- **Amit tudunk:** Python videókompozíciós könyvtár, a mozis láncra alkalmatlannak ítélve.
  Licencakadály nincs.
- **Lehetőségek és javaslat:** mint a 4. pontnál, **A**.

### 6. EX-050 – Natron (`openfx-misc` kódja, és a Natron mint kimenet-orákulum)

- **Forrás:** `docs/adr/ADR-0003-aswf-and-conversion-sources.md`: a kód átvétele helyett tiszta
  szobás saját megvalósítás; a Natron régebbi (Qt4) Qt-re épül, a referenciagépen nem indul el vagy
  összeomlik; „ha később valaki a Natron kódjának átvételét javasolná, az új tulajdonosi döntést kér.”
- **Amit tudunk:** a licenc (GPL-2.0-or-later) GPL-3-kompatibilis, tehát nem ez az akadály, hanem a
  platform: régi Qt, nem fut a célgépen.
- **Lehetőségek:**
  - **A:** `PLAT`, `ELÉR`, Kapu: nem. Átvétel csak új tulajdonosi döntéssel, ahogy az ADR írja.
  - **B:** `ELÉR`, Kapu: igen. Ha egyszer Qt6-ra kerül és fut, a kapu alá eshet.
- **Javaslat: A.** Ez követi az ADR 0003-at. Ha a Natron Qt6-ra kerül, a sort új döntéssel lehet
  átírni.

### 7. EX-057 – Sony RAW X-OCN AMA Plugin (nablet)

- **Forrás:** `docs/plans/CFA4-PROCODEC-002-2026-11-11.md`: az Avid Media Composer zárt bővítménye,
  csak macOS-re és Windowsra; Linuxon nem fut, fejlesztői SDK nincs benne. Az X-OCN státusza „csak
  metaadat/proxy”.
- **Amit tudunk:** zárt komponens. A zárt kód és bővítmény tilalma (EX-007) alól egyetlen kivétel
  van, a BRAW-adapter (GPL-3 7. pont szerinti kiegészítő engedély, külön folyamat).
- **Lehetőségek:**
  - **A:** `LIC`, `ELÉR`, Kapu: nem. Ha Linuxos Sony-SDK jelenik meg, az új tulajdonosi döntés a
    BRAW-kivétel mintájára.
  - **B:** `ELÉR`, Kapu: igen. Megjelenő Linuxos SDK esetén a kapu alá esik.
- **Javaslat: A.** A B ütközne a zárt komponensek tilalmával: azt a teljesítménykapu nem oldhatja
  fel, csak a te külön döntésed.

---

### Összefoglaló táblázat (javaslat szerint)

| Tétel | Ok | Kapu | Megjegyzés |
|---|---|---|---|
| EX-042 SpiffWorkflow | INTEG | igen | |
| EX-049 OxiMedia | INTEG | igen | újraértékelés 2027 elején |
| EX-058 DWG-híd | INTEG | igen | a licencvizsgálat után (2026-11-29): `acadrust`, MPL-2.0, nyílt |
| EX-045 MoviePy, Manim, VidGear | MIN | tulajdonosi döntés kell | mozis láncban nem; más útvonalon tételenként (D2) |
| EX-046 Movis | MIN | tulajdonosi döntés kell | mint fent |
| EX-050 Natron | PLAT, ELÉR | nem | új döntés kell az átvételhez (ADR 0003) |
| EX-057 Sony X-OCN | LIC, ELÉR | nem | Linuxos SDK esetén új döntés a BRAW mintájára |

---

## Döntések a 8 bites Python-videókönyvtárakról (2026-11-29, elfogadva)

**Állapot:** ELFOGADVA – a tulajdonos a javaslatokat elfogadta 2026-11-29-én („javaslataidat elfogadom”)
**Dátum:** 2026-11-29
**Alap:** #2010, `docs/excluded-technologies.md` EX-045 (MoviePy, Manim, VidGear) és EX-046 (Movis)
**Jelenlegi állapot:** mind a négy `MIN`, Kapu: „tulajdonosi döntés kell”. A mozis render-láncban
nem használhatók; más útvonalon (pl. előnézet, 8 bites forrás) csak külön tervvel, tételenként (D2).
**Jóváhagyás után:** a döntések a nyilvántartásba kerülnek a #2010-ben; ha a négy könyvtár eltérő
döntést kap, az EX-045 szétválik, és új azonosítót kap a kivált tétel (EX-059-től; a régi azonosító
nem használható újra).

### Közös háttér

- **Forrás:** `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` A11 és 646. sor: „Kizárva ebből a
  ciklusból: Lumen, MoviePy, Movis, Manim, PyAV, VidGear.” Az ok a mozi-minőségi kapu: az MQ-1
  legalább 16 bites belső pontosságot kér (f32), ezek a könyvtárak 8 biten dolgoznak.
- **Licenc:** mind a négy GPL-3-kompatibilis (MIT, illetve Apache-2.0), tehát licencakadály nincs.
- **A CFA4-ben már megvan:** saját Rust-motor, idővonal, effektek, címek és grafika, parancs- és
  MCP-vezérlés (a szkriptes szerkesztés ezen át megy), élő stúdió libobs-szal, FFmpeg és GStreamer
  mint kiegészítő backend.

---

### 1. MoviePy

- **Mi ez:** Python-könyvtár szkriptes videószerkesztéshez (vágás, összefűzés, címek, kompozitálás,
  effektek). Licenc: MIT.
- **Amit hozna:** semmi olyat, ami a CFA4-ben nincs meg. A szkriptes szerkesztés a CFA4-ben a
  parancsokon és az MCP-n át megy, pontos `Tick`-idővel.
- **Ami ellene szól:** 8 bites RGB (MQ-1 FAIL); a képkockákat numpy-tömbként viszi át, ezért lassú;
  saját FFmpeg-binárisra támaszkodik (`imageio-ffmpeg`), ami második FFmpeg lenne a CFA4 rögzített
  FFmpeg-je mellett.
- **Lehetőségek:**
  - **A:** végleges kizárás minden útvonalon: `MIN`, `TULAJ`, Kapu: nem.
  - **B:** marad a mostani állapot: más útvonalon tételenként döntesz.
- **Javaslat: A.** Nincs olyan képessége, amiért egy későbbi terv bevonná.

### 2. VidGear

- **Mi ez:** Python-keretrendszer valós idejű videófeldolgozáshoz (kamerabemenet, streamelés,
  képstabilizálás, írás). OpenCV-re épül. Licenc: Apache-2.0 (a logója külön, CC-BY-NC-SA, de az nem
  kerülne át).
- **Amit hozna:** a valós idejű bemenet és streamelés a CFA4-ben az élő stúdió (libobs, nyílt
  protokollok) dolga.
- **Ami ellene szól:** 8 bites BGR (OpenCV); második rögzítő- és streamelő-réteg lenne az élő
  stúdió mellett.
- **Lehetőségek:** mint az 1. pontnál.
- **Javaslat: A.**

### 3. Movis

- **Mi ez:** Python-könyvtár „szerkesztés kódként”: kompozíciók, rétegek, effektek, animáció.
  Licenc: MIT.
- **Amit hozna:** a kompozíciós modell a CFA4 saját motorjában megvan.
- **Ami ellene szól:** 8 bites; a render-terv szerint „mozi láncba nem”; második kompozíciós motor
  lenne.
- **Lehetőségek:** mint az 1. pontnál.
- **Javaslat: A.**

### 4. Manim

- **Mi ez:** animációs motor magyarázó, matematikai videókhoz: képletek (LaTeX), grafikonok,
  geometriai animáció. Licenc: MIT (a közösségi változat).
- **Amit hozna:** egyedi képességet: LaTeX-képletek és matematikai animáció. Ilyen a CFA4-ben
  nincs; a saját címek és grafika ezt nem fedik le.
- **Ami ellene szól:** 8 bites kimenet; nehéz függőségek (LaTeX-disztribúció, Cairo, Pango).
- **Lehetőségek:**
  - **A:** végleges kizárás, mint a többinél.
  - **B:** marad a mostani állapot: a mozis láncban nem, de egy későbbi terv javasolhatja
    választható, külön folyamatban futó grafikagenerátorként, amely kész klipet ad át (a 8 bit a
    grafikánál, például oktatóvideónál, elfogadható lehet); erről akkor döntesz tételenként.
- **Javaslat: B.** Ez az egyetlen a négy közül, amely valódi hiányt pótolna. A mostani állapot
  semmit nem enged be automatikusan, csak nyitva hagyja a lehetőséget egy későbbi tervnek.

---

### Összefoglaló (javaslat szerint)

| Tétel | Ok | Kapu | Azonosító |
|---|---|---|---|
| MoviePy, VidGear | MIN, TULAJ | nem | EX-045 (szűkítve erre a kettőre) |
| Movis | MIN, TULAJ | nem | EX-046 |
| Manim | MIN | tulajdonosi döntés kell | EX-059 (új, kiválik az EX-045-ből) |

Ha a javaslatokat elfogadod, a render-terv „ebből a ciklusból kizárva” mondata a MoviePy, VidGear
és Movis esetében végleges kizárássá válik. A terv szövegét nem írom át (archív rögzítés), a
nyilvántartás az irányadó.

---

## Ellenőrzés és helyreállítás a CFA4-editorban (2026-12-12, jóváhagyva)

**Állapot:** jelentés és tervmódosítási javaslat, tulajdonosi jóváhagyásra vár (R1.2, R1.14a)
**Dátum:** 2026-12-06
**Munkamenet:** https://claude.ai/code/session_01NntqCHvPmv7J3qrD4TWBmQ
**Ellenőrzött állapot:** `ubuntuokos/CFA4-editor` `main` @ `f57c034` (2026-12-06 13:37),
`ubuntuokos/CFA4-AI_modules` `main` @ `e2746cb` és nyitott PR-jai (2026-12-06 15:16)

---

### 1. Hol dolgozik ez a munkamenet

| Tároló | Ennek a munkamenetnek a munkája | Megjegyzés |
|---|---|---|
| `CinemaFundArchitecture4` (régi) | itt készült minden; a tároló megszűnt | |
| `CFA4-editor` | itt a helye: szabályok, nyilvántartás, CI-ellenőrzés, tervek | a folytatás itt történik |
| `CFA4-AI_modules` | **nincs itt teendője**: ez a munkamenet nem írt AI-alkalmazást | a kizárási szabályok az AI-workerekre is vonatkoznak (Conda, pickle, AGPL csak workerként), de ezek szabálytételek, nem AI-kód; a helyük a CFA4-editor szabályai között van |

**A CFA4-AI_modules-ról, csak tájékoztatásul (nem ennek a munkamenetnek a projektje, R1.3):** a
`main`-en nincs `docs/plans` mappa, és a CFA4-editor szabálymagja (R5.5 teljesítménykapu, R5.6
Conda) sincs még átvéve. Ezt két másik munkamenet nyitott PR-ja kezeli: a #70 („PLANS-1: jóváhagyott
AI-tervek a docs/plans alá”) és a #68 („SYNC-1: a CFA4-editor main bevezetése az AI-tárolóba”).
Ebbe nem nyúlok bele.

### 2. Megvan-e minden a CFA4-editorban a tervek szerint

#### CFA4-RULE-PERF-GATE-001 (teljesítménykapu, Conda kizárva) – **rendben**

- `docs/plans/CFA4-RULE-PERF-GATE-001.md`: **megvan**.
- A szabály: megvan, a mag `AGENTS.md` R5.5 (teljesítménykapu) és R5.6 (Conda) sorában, a részletes
  szöveg a `docs/rules/platform.md` „Conditionally excluded technologies: the performance gate”
  pontjában.

#### CFA4-EXCLUSION-REGISTER-001 (kizárt technológiák nyilvántartása) – **teljesen hiányzik**

A régi tárolóban a #2010 kész volt, a CodeRabbit alól kivételt kapott, de a beolvasztás előtt a
tároló megszűnt. A CFA4-editorban egyik része sincs meg:

| Fájl | Állapot |
|---|---|
| `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` (FINAL 1.2) | **hiányzik** |
| `docs/plans/CFA4-EXCLUSION-REGISTER-001-DONTESEK.md` (elfogadva 2026-11-29) | **hiányzik** |
| `docs/plans/CFA4-EXCLUSION-REGISTER-001-DONTESEK-2.md` (elfogadva 2026-11-29) | **hiányzik** |
| `docs/excluded-technologies.md` (59 tétel) | **hiányzik** |
| `scripts/ci/check_excluded_technologies.py` és 20 tesztje | **hiányzik** |
| a hívás a `scripts/ci/check-linux-amd64.sh`-ban | **hiányzik** |
| a D3 tervezési szabály a `docs/agents.md` §5-ben | **hiányzik** |
| hivatkozás a nyilvántartásra a szabályokban | **hiányzik** |

A régi ág teljes tartalma ennél a munkamenetnél helyben megvan, ezért nem kell emlékezetből
újraírni. Próbaképp átvittem a CFA4-editor friss `main`-jére: az ellenőrző hibátlannak találja a
nyilvántartást, a 20 teszt zöld, és a nyilvántartás mind a 99 forrás-hivatkozása létező
fájlra mutat (a két döntési dokumentumon kívül, amelyek ezzel a helyreállítással kerülnek be).

#### CFA4-PERF-GATE-MEASURE-001 (mérési eljárás) – **nincs jóváhagyva**

Ez a terv sosem kapott jóváhagyást, ezért nem kerülhet a `docs/plans/` mappába (R1.14a). A
szövege változatlan; jóváhagyás után kerül be.

### 3. Mit kell a helyreállításhoz módosítani (jóváhagyást kér, R1.2)

A CFA4-editor szabályszerkezete a régi tárolóhoz képest megváltozott (az `AGENTS.md` most
számozott szabálymag, a részletek a `docs/rules/` mappában vannak). Ezért a jóváhagyott terv
négy pontja nem hajtható végre szó szerint:

- **M1 – a hivatkozás helye.** A terv K3 lépése az `AGENTS.md` „See also” részébe tenné a
  nyilvántartás hivatkozását, de ilyen rész már nincs.
  **Javaslat:** a hivatkozás a `docs/rules/platform.md` teljesítménykapu-pontjának végére kerül egy
  mondattal („Melyik kizárt technológia eshet a kapu alá: `docs/excluded-technologies.md`”). Az
  `AGENTS.md` szabálymagja nem változik.
- **M2 – a nyilvántartás forrás-hivatkozásai.** Tizenegy tétel (EX-001, -002, -003, -007, -008, -013,
  -014, -026, -027, -033, -034) a régi `AGENTS.md` szakaszaira hivatkozik („Media backends”,
  „GStreamer”, „Qt 6 GUI”, „§1, §2”), amelyek most a `docs/rules/platform.md`, a
  `docs/rules/assets.md`, illetve az `AGENTS.md` R-sorai. Az EX-001 a régi tároló #1919-es PR-jára
  hivatkozik.
  **Javaslat:** a hivatkozásokat az új helyükre írom át (pl. `AGENTS.md` R5.6;
  `docs/rules/platform.md` „Media backends”), a régi PR-számot elhagyom.
- **M3 – előzmény-nyomok a nyilvántartásban.** Az EX-045, EX-058 és EX-059 sorában szerepel, hogy
  mi volt korábban („2026-11-29-ig az EX-045 része volt”, „a Manim 2026-11-29 óta az EX-059”). A
  szabályszövegekben nem maradhat nyoma annak, hogy korábban mi hogyan volt.
  **Javaslat:** ezek a félmondatok kikerülnek; a sorokban csak a mostani állapot és a döntés
  hivatkozása marad. Az azonosítók nem változnak (ez a nyilvántartás saját szabálya).
- **M4 – a terv szövege.** A FINAL 1.2 terv a régi tároló #2010-es PR-ját és az `AGENTS.md`
  „See also” részét említi. Az R1.14a szerint a jóváhagyott terv **változatlanul** kerül a
  `docs/plans/` mappába.
  **Javaslat:** a terv változatlan marad; az M1–M3 módosításokat ez a dokumentum rögzíti, és
  jóváhagyás után ez is a `docs/plans/` mappába kerül (`CFA4-EXCLUSION-REGISTER-001-HELYREALLITAS.md`),
  hogy a terv és a megvalósítás eltérése nyomon követhető legyen.

### 4. A helyreállító PR (jóváhagyás után)

- Egy PR, friss `main`-ből (`claude/exclusion-register-restore`), egy témával. Ennek a
  munkamenetnek most nincs nyitott PR-ja a CFA4-editorban (TC-02 rendben).
- A nyitott PR-ok száma 65, tehát 30 fölött van; új téma ilyenkor csak a tulajdonos kifejezett
  kérésére indulhat (R1.11). A 2026-12-06-i utasításod („a hiányokat pótolni kell”) ezt a kérést
  jelenti; ha nem így érted, a PR addig vár.
- Tartalom: a három jóváhagyott tervfájl és ez a jelentés a `docs/plans/` mappába; a nyilvántartás
  (M2, M3 szerint); az ellenőrző szkript és tesztjei; a hívás a `check-linux-amd64.sh`-ban; a D3
  sor a `docs/agents.md` §5-ben; a hivatkozás a `docs/rules/platform.md`-ben (M1).
- CodeRabbit: a PR szabályfájlt és CI-szkriptet érint, ezért kockázatos (R1.13). A korábbi kivétel
  a régi #2010-re szólt; erre a PR-ra új kivétel kell, vagy megvárom a review-t.

### 5. Döntések

| Pont | Javaslat |
|---|---|
| M1 – a hivatkozás a `docs/rules/platform.md`-be | elfogadni |
| M2 – a forrás-hivatkozások átírása az új helyekre | elfogadni |
| M3 – az előzmény-nyomok törlése a nyilvántartásból | elfogadni |
| M4 – a terv változatlanul, az eltérés ebben a dokumentumban | elfogadni |
| R1.11 – a 2026-12-06-i utasítás kifejezett kérésnek számít | igen |
| CodeRabbit ennél a PR-nál | kivétel (a tartalom ugyanaz, mint a már átnézett #2010-é) vagy várakozás |

---

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-11-28 | 1.0 tervezet; a 7. pont D1–D5 döntései a javaslat szerint elfogadva. |
| 2026-11-29 | FINAL 1.1: a tulajdonos jóváhagyta („a tervet jóváhagyom véglegesítsd”). |
| 2026-11-29 | FINAL 1.2: a PR-bontás egyetlen PR-ra módosítva (tulajdonosi döntés, TC-02). |
| 2026-11-29 | A 7 nyitott besorolásról szóló döntések elfogadva („javaslataidat elfogadom”). |
| 2026-11-29 | A 8 bites Python-videókönyvtárakról szóló döntések elfogadva („javaslataidat elfogadom”). |
| 2026-12-12 | Az ellenőrzési és helyreállítási jelentés M1–M4 módosításai jóváhagyva („jóváhagyom véglegesítsd”). |
| 2026-12-12 | Az R1.14b (egy projekt, egy tervfájl) szerint a két döntési dokumentum és a helyreállítási jelentés e fájl fejezete lett, tartalmuk változatlan; a fejezeteken belül említett külön fájlnevek ezekre a fejezetekre értendők. |
