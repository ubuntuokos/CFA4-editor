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
