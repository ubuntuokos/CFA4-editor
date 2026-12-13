# CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 – Hungarian Translation Engine (HTE), 1.1

> **Állapot:** JÓVÁHAGYVA, VÉGLEGES 1.1 (István, 2026-12-06). Minden döntés (D1–D5, N1–N5) eldöntött; a fejlesztés a P0 fázissal indulhat, a fázisok kapui szerint (`docs/coordination.md` §2.10). Tervmódosítás a fejlesztést megállítja a jóváhagyásig.
> **Változás az 1.0-hoz képest:** az illeszkedési vizsgálat 14 javaslata beépítve (a vizsgálat jelentése a projekt megosztott mappájában van, nem része a repónak). Ami tulajdonosi döntés, a 0. pont döntései jelölik; mind eldöntve.
> **Platform:** Ubuntu 26.04 LTS, amd64 · **Felület:** Qt6/PySide6 (`python/cfa4_qt/panels/`) · **Motor:** Rust, a `cfa4-cli serve`-en át · **Adatbázis:** a közös `cfa4` PostgreSQL-klaszter (`cfa4-store`)
> **Terv-azonosító:** `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001` · **Implementáció nem engedélyezett.**

## 0. Tulajdonosi döntések (eldöntve, István, 2026-12-06)

| # | Kérdés | Döntés | Indok |
|---|---|---|---|
| D1 | CPU-s fordítás a VISION §5 „nincs GPU nélküli AI-út” mellett | A CPU-s fordítás **validált végrehajtási útvonal** (ACS-elv), nem önálló AI-út. A VISION §5 szövegének pontosítása külön, a tulajdonos által kérendő módosítás | ACS-összevetés, Media Intelligence 2.0 („CPU-only kötelező”), VISION 2.4 |
| D2 | Külső fordítószolgáltatás | Alapból **nincs**; kapcsolható, külön folyamat, alapból kikapcsolva, kifejezett bekapcsolással (Subtitle Studio D3). Külső szolgáltatás csak ezen az úton lehet | VISION §8 4. nyitott pont |
| D3 | Ki birtokolja a TM/glossary adatmodellt | **HTE**; a Subtitle Studio fogyasztó, a lektorálási *állapot* a feliratsávban marad | Egyetlen tulajdonos, nincs két memória |
| D4 | A HTE helye a VISION §6 sorrendjében | Phase 0–4 (UI nélkül) a Qt6-befejezéssel párhuzamosan indulhat; Phase 5–6 a Qt6 és a Subtitle Studio indulása után | VISION §6, Subtitle Studio D2 |
| D5 | Runtime | A Phase 0 mérése dönti el a motort (CTranslate2 / ONNX / candle); a keret eldöntve: felügyelt külső worker (ADR 0008 worker-protokoll), Rust interfész mögött | AGENTS: port vs keep |

## 1. Cél

Magyar nyelv prioritású, helyi fordítási szolgáltatás a CFA4 közös infrastruktúráján. Nem önálló alkalmazás, nem saját modell tanítása. Meglévő, megfelelő licencű modellek, saját fordítási memória (TM), terminológia és vezérlőréteg.

## 2. Kötelező keretek és tiltások

**Kötelező:** Rust backend; Qt6 UI; közös modellnyilvántartás (`ai` séma, `cfa4-ai-models`, ADR 0008); közös feladatsor (`cfa4-tasks`) és ACS; közös útválasztó (`cfa4-route`); egyetlen PostgreSQL (`cfa4-store`); offline működés; Linux-only; GPL-3.0-kompatibilis függőségek (`cargo deny`).

**Tiltott:** más platform; önálló fordítóalkalmazás; második adatbázis; conda/Miniforge; automatikus modellletöltés vagy -telepítés; kötelező internet; jóvá nem hagyott felhő (D2); modelltanítás/finomhangolás (a CFA4-AI-MODEL-TRAINING-001 hatásköre); a modellnyilvántartás megkerülése; licencellenőrzés nélküli modell; saját modellkezelő vagy saját sor/ütemező; kereskedelmi szoftverből átvett terminológia vagy asset.

## 3. Függőségek (új)

| Függőség | Állapot (2026-11-27) | Hatás |
|---|---|---|
| AI-réteg: `CFA4-AI_modules` tároló (ADR 0008; modellnyilvántartás: `cfa4-ai-models`, MM-F1…F3 első része) | **megvan**; önálló `cfa4-ai-jobs` crate **nincs és nem függőség** (helyesbítve 2026-12-07, István) | A HTE a feladatait a közös `cfa4-tasks` sorba adja fel, a modellkezelést az AI_modules `cfa4-ai-models`-éből veszi; a Model Manager-integráció (P1.4) és AC-06 a `cfa4-ai-models` állapotától (MM-F2/F3) függ; előtte csak interfész, job-típus, TM-séma |
| `cfa4-store` `ai` séma (`ai.model`, `ai.license_acceptance`) | megvan | A licencadatok forrása |
| `cfa4-tasks` + ACS | megvan / terv | Sor, prioritás, erőforrás, megszakítás, becslés |
| `cfa4-route` / ADR 0004 | megvan | Gyártófüggetlen CPU/GPU-választás |
| Subtitle Studio 1.2 | terv, a Qt6 után indul | A 6. fázis felirat-integrációja |
| Media Intelligence 2.0 (`cfa4-mi-query`) | terv | A HTE csak fordít, a lekérdezés-szerkezet az MI-é |

## 4. Rendszerfelépítés

1. **Translation Interface** – modellfüggetlen API; parancsok azonosítón át (§10). Hibánál a forrásszöveg megmarad.
2. **Translation Orchestrator** – *csak* fordítás-specifikus döntés: motor- és profilválasztás, nyelvpár-ellenőrzés, a TM → glossary → modell sorrend. **Nem** végzi a sorba állítást, ütemezést, erőforrás- és hardverkezelést, megszakítást, becslést: ezek a `cfa4-tasks`/ACS/`cfa4-route` feladatai; a HTE-munka `tasks`-feladat, a HTE ACS-kliens.
3. **Translation Model Runtime** – modellenként adapter; modellbetöltés/-leállítás, tokenizálás, batch. Futás: a Phase 0 döntése szerint; nem-Rust komponens csak külön folyamatban, felügyelt workerként (összeomlás = hiba, nem CFA4-összeomlás); port-vs-keep indoklás a Phase 0 jelentésében.
4. **Hungarian Language Layer** – utóellenőrzés (nevek, rövidítések, számok, mértékegységek, terminológia-következetesség). Nem ír át kontrollálatlanul. A számok/mértékegységek magyar normalizálása a meglévő `cfa4-tts-text` szabályait használja újra, nem készül párhuzamos normalizáló.
5. **Translation Memory & Terminology** – külön adatmodell (§7, §8), közös `hte` séma a `cfa4-store`-ban.

## 5. Modellek

Minden modell a modellnyilvántartásban: SHA-256, rögzített revízió, négy licencmező (kód, függőségek, súly, adatkészlet), egyszeri licencelfogadás. A letöltést a felhasználó indítja, a méret, licenc és tárhely megtekintése után, közvetlenül a forrásból. **A licenc, a formátum és a nyelvpárok Phase 0-ban ellenőrzendők a repóban lévő licencfájlból, nem a névből.** A modellfájl formátuma: safetensors vagy ellenőrzött konverzió; pickle csak `weights_only` módon.

| Szint | Modell | Irány | Megjegyzés |
|---|---|---|---|
| P1 | NYTK translation-marianmt-en-hu | EN→HU | alap, gyors |
| P1 | NYTK translation-m2m100-1.2B-multi12-hungarian | több nyelv→HU | többnyelvű fő jelölt; nyelvpárok metaadat és próba alapján |
| **P1 (új)** | **HU→EN modell** (jelölt: `Helsinki-NLP/opus-mt-hu-en`, létezés és licenc ellenőrzendő) | HU→EN | magyar prompt, kulcsszó, visszafordítás (§11) |
| **P1 (új)** | **Nyelvfelismerő modell** (jelölt: fastText `lid` vagy más, licenc ellenőrzendő) | – | automatikus nyelvfelismerés; kis, CPU-s |
| P2 | NYTK translation-bart-en-hu | EN→HU | minőségi alternatíva, Comparison profilhoz |
| P2 | Helsinki opus-mt-en-hu | EN→HU | kis erőforrású tartalék |
| P2 | SZTAKI opennmt-en-hu | EN→HU | benchmark; licenc, CTranslate2-támogatás külön ellenőrzendő |
| P3 | NYTK translation-nllb-200-3.3B-multi12-hungarian | több→HU | CC-BY-NC-4.0: a *súly* nem kereskedelmi korlátja a felhasználó felelőssége, rögzítve és megjelenítve (VISION §5, ADR 0008); nem része a csomagnak; nem kereskedelmi *kód* csak külön workerként, tételes tulajdonosi döntéssel |

**Az első kapu (Phase 2) három modell:** Marian EN→HU, M2M100 multi12→HU, HU→EN modell. A többi későbbi kapuban.

**Licencstátuszok** (a hét tervezett státusz *származtatott megjelenítés* az `ai.model` mezőkből, nem új tárolt adat): Approved for CFA4 integration · Runtime validation pending · License review required · Non-commercial restriction · Redistribution restricted · Optional user-managed model · Not eligible for bundled distribution. Modellállapot: Known / Downloading / Ready / Broken / Removed.

## 6. Modellkezelés: nincs saját, csak hivatkozás

A HTE **semmilyen modellkezelő funkciót nem ír meg**. Felismerés, verzió, méret, tárhelybecslés, licenc, letöltés, betöltés, eltávolítás, SHA-256-dedup, cache: a közös `cfa4-ai-models` (ADR 0008) és az `ai` séma dolga. A HTE egyetlen hozzájárulása: a jegyzékbe felvett fordító-modellek *képességmetaadata* (nyelvpárok, adapter-azonosító). A Model Selector csak a nyilvántartás nézete.

## 7. Translation Memory

**Adatmodell** (`hte.tm_entry`): azonosító (UUIDv7), forrás- és célnyelv (BCP 47), eredeti, lefordított, normalizált szöveg, projektazonosító (NULL = globális), modul eredete, motor, modellverzió, profil, létrehozás/módosítás, jóváhagyási állapot, minőségi státusz, terminológiai hivatkozások, kontextus-ujjlenyomat. Időpontok `timestamptz`.

**Egyezés:** exact, normalized, fuzzy, phrase, context-aware. A fuzzy találat nem cseréli az eredeti fordítást, ha a kontextus változott.

**Fuzzy megoldás:** első lépésben Rust-oldali (n-gram/edit-distance) jelöltszűrés a normalizált oszlopon; PostgreSQL-bővítmény (pl. `pg_trgm`) csak a DATA-PG-001 bővítményszabálya szerint, a beállító lépésben (superuser), kötelező függés nélkül. **pgvector nem kell.**

**Prioritás:** 1. felhasználó által jóváhagyott exact; 2. projektterminológia és projektfordítás; 3. globális jóváhagyott exact; 4. nagy egyezésű fuzzy; 5. terminológia-alapú új fordítás; 6. modellfordítás; 7. kérésre másik motor.

**Hordozhatóság és csere:** a projekt-specifikus TM és glossary exportálható/importálható és a projekttel együtt mentési/biztonsági csomagba kerül; **TMX** (memória), **TBX és CSV** (glossary), **XLIFF** (feliratcsere) ki- és beolvasás; a parserek mutation-fuzz tesztet kapnak.

**Fürt nélküli üzem:** ha a PostgreSQL nem érhető el (`DB_SERVER_MISSING`), a fordítás TM nélkül fut, érthető hibaüzenettel, memóriabeli tartalékkal az adott munkamenetre; szerkesztés, mentés sosem igényli a DB-t. A DB-hiba nem szakítja meg a fordítást.

## 8. Terminológia

**Glossary** (`hte.term`): angol kifejezés, magyar megfelelő, alternatívák, tiltott fordítás, kontextus, szakterület, felhasználói preferencia, globális/projekt státusz, jóváhagyás, **eredet** (kötelező mező).

**Szakterületek:** Video Editing, Broadcast, Camera, Cinematography, Audio, Color Science, VFX, Motion Graphics, AI Video, AI Audio, AI Imaging, Subtitle, Media Intelligence, Codec, Rendering, Project Management.

**Alap-szószedet eredete (AGENTS §1–2):** az induló javaslatok (pl. Timeline → Idővonal) csak olyan forrásból jöhetnek, amelynek licence tiszta: a CFA4 saját `i18n/hu.tsv` katalógusa (az eredete a seed előtt tisztázandó), nyílt licencű szószedetek, vagy a tulajdonos saját munkája. **Adobe, DaVinci vagy más kereskedelmi szoftver magyar felületéből terminológia nem vehető át.** A beépített szószedet `.attribution` sidecar-t és `ATTRIBUTION.md` sort kap. Az alapértelmezés javaslat, a felhasználó módosítja; az elfogadott angol alakot nem erőltetjük.

## 9. Profilok

Fast (kis modell, CPU, rövid szöveg) · Balanced (alapértelmezett) · High Quality (nagyobb modell) · Batch (sor, megszakítható, háttér) · Comparison (több motor egymás mellett, kiválasztott fordítás a TM-be). A modellváltásról a felhasználó dönt; a CFA4 csak javasol (ACS „nincs néma visszalépés”).

## 10. Parancsfelület és Qt6 UI

**Parancsok** (azonosítón át: UI, CLI, MCP, vezérlőcsatorna; `id`, címke, menüút, gyorsbillentyű, paraméterek, `enabled()`, `run()`): `translate.text`, `translate.cancel`, `translate.compare`, `tm.search|approve|import|export`, `glossary.add|edit|import|export|approve`, `hte.models.list`. Minden bemenet ellenséges (hossz, kódolás, nyelvkód határolt); minden új parancs hostile-parameter tesztet kap.

**Panelek** (`python/cfa4_qt/panels/`, PySide6; minden widget automation id-t kap, az állapot serde-képes; `docs/qt-parity.md` sor): Translation Panel, Model Selector (név, nyelvpár, méret, licenc, futtathatóság, CPU/GPU, memóriaigény, letöltési állapot), History, Comparison, Glossary Manager, TM-kezelő. UI-szövegek csak `i18n/<kód>.tsv`-be.

## 11. Modulintegráció (csak létező cél-felülettel kötelező)

| Modul | Állapot | Integráció |
|---|---|---|
| Subtitle Studio / `cfa4-captions` | terv + kód | Soronkénti/blokk/teljes fordítás; **időzítés, pozíció, formázás, szerkezet megmarad**; TM+glossary; eredeti–magyar összevetés. Átfedés a Subtitle Studio 1.2 §7-tel D3 szerint rendezett |
| ASR / `cfa4-speech`, `transcript.*` | kód | A HTE a kész átiratot fordítja (az ASR-t nem végzi); átirat → fordítás → szerkeszthető felirat |
| Media Intelligence | terv | Szolgáltatás: kulcsszó/lekérdezés-fordítás HU↔EN; a lekérdezés-szerkezet és a magyar morfológia az MI-é (`cfa4-mi-query`) |
| Voice Studio, AI Video Tools, AI Audio Tools | **jelenleg nincs a repóban** | Az interfész készen áll (prompt: eredeti és fordított külön tárolva, az eredetit sosem írja felül, visszafordítás); az integráció akkor, amikor a modul létezik; AC nem köthető hozzá |
| UI-lokalizáció | `i18n/` | Csak `i18n/<kód>.tsv` + sidecar; automatikusan nem élesíthető; a magyar katalógus már teljes, ezért alacsony prioritás |

## 12. Erőforrás, offline, adatvédelem: nincs saját, csak hivatkozás

Sor, prioritás, ütemezés, erőforrás-becslés, megszakítás, lassúság-figyelmeztetés: `cfa4-tasks` + ACS. CPU/GPU-választás: `cfa4-route`. A HTE csak `tasks`-feladatot ad fel és ACS-kliens. Offline-first; nincs telemetria fordítási tartalomra; semmi nem hagyja el a gépet (D2 kivételével).

## 13. Hibakezelés és „never crash” (AGENTS §0)

Nincs `unwrap/expect/panic` a kódban; minden worker és job `catch_unwind`/felügyelet alatt, hibája hiba, nem összeomlás; bemenetek korlátozva (szöveghossz, token, kódolás, allokáció); az import-parserek mutation-fuzz tesztet kapnak; a fuzz-lelet teszt lesz. Kezelendő: hiányzó/hibás/inkompatibilis modell, nem támogatott nyelvpár, memória/VRAM-hiány, GPU-hiba, időtúllépés, megszakítás, tokenizációs hiba, túl hosszú vagy üres szöveg, hibás kódolás, TM/DB-hiba. A forrásszöveg minden esetben megmarad.

## 14. Tesztelés

T0 architektúra (rétegek `cargo xtask layers`, clippy, deny, Qt-integráció) · T1 modell (felismerés, licenc, betöltés, CPU/GPU, memória, leállítás, hiba) · T2 magyar benchmark (nyílt licencű korpusz, rögzített commit + SHA-256, nincs bináris a repóban; automatikus mérőszám + **emberi magyar értékelés**, felelőssel és határidővel) · T3 TM · T4 terminológia + TMX/TBX körút · T5 modulintegráció (csak a létező modulok) · T6 offline (hálózat nélkül, nincs letöltési próbálkozás, nincs PostgreSQL → fordítás TM nélkül) · T7 teljesítmény a referenciagépen (`docs/development/reference-machine.md`): HTE-futás közben a lejátszás és render képkocka-ideje változatlan. A kihagyott fizikai/emberi tesztek a `docs/development/deferred-physical-tests.md`-be kerülnek (§2.14).

## 15. Acceptance Criteria

AC-01 a HTE a CFA4 része, nem külön alkalmazás · AC-02 Rust backend + Qt6 UI · AC-03 modellfüggetlen interfész · AC-04 legalább egy EN→HU modell validált (korpusz, mérőszám, küszöb és gép rögzítve) · AC-05 legalább egy többnyelvű→HU modell validált · **AC-05b HU→EN és nyelvfelismerés működik** · AC-06 a modellek a közös modellnyilvántartáson át kezelhetők · AC-07/08 nincs automatikus letöltés/telepítés · AC-09 internet nélkül működik · AC-10 TM · AC-11 glossary · AC-12 jóváhagyott fordítás elsőbbsége · AC-13 profilok · AC-14 CPU-s fordítás egy validált modellel (D1 szerint) · AC-15 GPU-adaptív, gyártófüggetlen (CUDA csak AMD/Intel-út vagy CPU-tartalékkal) · AC-16 felirat időzítése és szerkezete megmarad · AC-17 az eredeti prompt megmarad, a fordított külön tárolt · AC-18 fordítási hiba nem okoz összeomlást · AC-19 összehasonlítás · AC-20 licenc- és terjesztési státusz látható · AC-21 nincs kötelező felhő · AC-22 megszakítható · AC-23 projekt-specifikus TM és glossary · AC-24 nincs tanítás/finomhangolás.
**Új:** AC-25 hostile bemenet, fuzz, worker-összeomlás = hiba, nem szerkesztő-összeomlás · AC-26 HTE-futás közben a lejátszás/render képkocka-ideje nem romlik a referenciagépen · AC-27 PostgreSQL nélkül a fordítás TM nélkül, érthető hibával fut · AC-28 minden funkció parancson át elérhető, a widgetek automation id-t kapnak, vezérlőcsatorna-teszt · AC-29 TMX/TBX/XLIFF körút-teszt · AC-30 a beépített szószedet eredete rögzített, kereskedelmi forrásból nincs átvétel · AC-31 a HTE a közös `tasks` sort és ACS-t használja, saját sor nincs.

## 16. Fázisok

| Fázis | Tartalom | Kapu |
|---|---|---|
| **P0 – Előkészítés** | Licenc- és formátumellenőrzés a repók licencfájljaiból; runtime-mérés (CTranslate2/ONNX/candle/worker) a referenciagépen; port-vs-keep indoklás; HU→EN és nyelvfelismerő jelölt; korpusz-licenc; glossary-seed eredete; a projekthatár rögzítése (D3) | Jelentés jóváhagyva; D1–D5 eldőlt |
| P1 – Mag | Interfész, parancsok, Orchestrator, adapter-architektúra, `tasks`-integráció, TM-séma váz; Model Manager-integráció **az AI_modules `cfa4-ai-models` (MM-F2/F3) után** | Modellfüggetlen mag validált |
| P2 – Modellek (első kapu) | Marian EN→HU, M2M100, HU→EN, nyelvfelismerő; licencstátusz; benchmark | Működő, validált motorok (AC-04/05/05b/14) |
| P3 – TM | `hte` séma + migrációk (up/down), match-típusok, projekt/globális hatókör, jóváhagyás, history, TMX | Jóváhagyott fordítások újrahasznosítása |
| P4 – Terminológia | Glossary, szabályok, projekt/globális, import/export (TBX/CSV), alap-szószedet eredettel | Integrált terminológia |
| P5 – Qt6 UI | Panelek, Model Selector, History, Comparison, Glossary- és TM-kezelő | A teljes workflow GUI-ból (Qt6-befejezés után) |
| P6 – Modulintegráció | Subtitle Studio/captions, ASR, MI-szolgáltatás; a többi „később” | Létező modulok a HTE-t használják |
| P7 – Második kör | BART, OPUS-MT EN→HU, SZTAKI, NLLB (opcionális worker); ACS-finomhangolás | Kiegészítő motorok |
| P8 – Végső QA | Offline, licenc, stabilitás, regresszió, T7 | Minden AC dokumentált teszteredménnyel |

## 17. Kockázatok

| Kockázat | Kezelés |
|---|---|
| AI_modules `cfa4-ai-models` késik | P1 interfész/TM-vel indul; Model Manager-integráció később |
| Modelllicenc/formátum nem megfelelő | P0 vizsgálat; nincs csendes helyettesítés, dokumentálni |
| Runtime lassítja a CFA4-et | külön folyamat, mérés a referenciagépen (AC-26) |
| Nagy modell lassú / VRAM-hiány | ACS-becslés, CPU-út vagy kisebb modell, felhasználói döntés |
| Kereskedelmi terminológia beszivárog | eredetmező, sidecar, AC-30 |
| Átfedés Subtitle Studio/MI/ADR 0008 | D3, §2.8 szerinti döntés, hivatkozás duplikálás helyett |
| Emberi minőségértékelés elmarad | felelős+határidő, vagy deferred-physical-tests sor |
| Fürt nélküli gép | TM nélküli fordítás, AC-27 |

## 18. Fejlesztési határok

Ez a dokumentum nem ad engedélyt kódra, ágra, commitra, PR-re, modell letöltésére vagy telepítésére, új függőségre, rendszerkonfigurációra, más modulok átalakítására vagy felhőre. A terv a `docs/plans/` mappában él (coordination §2.11); a tervmódosítás a fejlesztést megállítja a jóváhagyásig (§2.10).

## P0 záró jelentés (4. rész: licencvizsgálatok, korpusz, runtime)

> JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-12; a runtime-döntés: A, CTranslate2 saját build MKL nélkül, felügyelt worker). Változatlan tartalommal, a projekt tervfájljának fejezeteként (R1.14b). Hatókör: csak a HTE-001 projekt.

### 1. Nyelvfelismerés: Lingua-rs (jelölt)
- crates.io `lingua` 1.8.0, **Apache-2.0**, tiszta Rust; a nyelvmodellek külön, opcionális crate-ek (`lingua-<nyelv>-language-model`), így csak a szükséges nyelvek kerülnek be.
- A HTE összes nyelvére van modell: magyar, angol, német, cseh, szlovák, lengyel, román, szerb, horvát, szlovén, ukrán, orosz, bolgár.
- Nem ellenőriztem: a közvetlen függőségei (`regex`, `rayon`, `fst`, `dashmap`, `serde`…) licencét a `cargo deny` szabályokkal, a pontosságot rövid (feliratsor-hosszú) szövegen, a modellcrate-ek licencét. Ezek a P1 első lépései (a CFA4 `deny.toml` szerint, csak akkor, ha jóváhagyott függőségként bekerül).
- **Javaslat:** a Lingua-rs az alapértelmezett nyelvfelismerő jelölt (a fastText CC-BY-NC-4.0 miatt elvetve).

### 2. CTranslate2: licencprobléma a PyPI-kerékkel
- A CTranslate2 maga **MIT** (PyPI és a fejlesztő jelzése szerint), a Python-függőségei `numpy` és `pyyaml`.
- **Lelet:** a letöltött Linux-kerék (`ctranslate2` 4.9.2) natív könyvtára a bináris karakterláncai alapján **Intel MKL**-t és oneDNN-t (`dnnl`) tartalmaz. Az MKL az Intel saját (ISSL) licence alatt áll, nem szabad szoftver; a CFA4 szabálya szerint nincs proprietary kód a csomagban, és a függőség csak GPL-3-kompatibilis lehet (AGENTS R3.3, R3.4). A kerék SBOM-ja üres, ezért a licenc forrásból nem igazolt; ez **nem végleges jogi megállapítás**, hanem kockázatjelzés.
- **Következmény:** a PyPI-kerék nem terjeszthető a CFA4-csomagban. Megoldás: CTranslate2 saját fordítása MKL nélkül (OpenBLAS/ruy/oneDNN), a Phase 0 mérésnél lassabb is lehet; vagy másik futtató.
- A mérés a konténerben a PyPI-kerékkel futott, a CFA4-be semmi nem került.

### 3. Benchmark-korpusz (T2)
| Forrás | Licenc | Megjegyzés |
|---|---|---|
| FLORES+ (`openlanguagedata/flores_plus`; `facebook/flores`) | CC-BY-SA-4.0 | többnyelvű, mondat-szintű; felhasználható, ha a letöltés rögzített revízión és sha256-on történik, a repóba nem kerül |
| Tatoeba (`Helsinki-NLP/tatoeba_mt`) | CC-BY-2.0 | rövid mondatok, hasznos felirat-jellegű teszthez |
| **CFA4 videó-szakmai mondatkészlet** | saját munka, GPL-3.0-or-later | a hiányzó terület (timeline, keyframe, color grading, proxy, VFX, kamera, hang) mondatai, kézzel írt angol forrás + emberi magyar referencia, a tulajdonos vagy általa kijelölt magyar anyanyelvű értékelő jóváhagyásával (N5) |
**Javaslat:** az első kapu mérőkészlete = FLORES+ (en→hu, hu→en, multi12 nyelvpárok) + a saját videó-szakmai mondatkészlet; Tatoeba kiegészítő. A korpusz nagy része nem kerül a repóba (AGENTS R6.4), csak a rögzítés (revízió, sha256) és a letöltő parancs.

### 4. DÖNTÉS: runtime a P1-hez (D5 kerete: felügyelt külső worker, Rust interfész mögött)
A mérések szerint a CPU-s CTranslate2 int8 gyors és kis memóriájú (OPUS hu→en 0,12 s/mondat, 150 MiB; M2M100 0,55 s/mondat, 2,3 GiB csúcs). A kérdés a konkrét futtató.

| Opció | Előny | Hátrány |
|---|---|---|
| **A. CTranslate2, saját fordítással MKL nélkül, felügyelt worker** (ajánlott) | mért, gyors; a három modell formátuma (CT2 int8) már kipróbált; GPU-n is fut | C++ komponens: R5.4 szerint port-vs-keep indoklás és referenciagépes lassulásmérés kell; saját build/csomagolás; az MKL nélküli sebesség mérendő |
| B. Rust-natív (candle vagy ONNX Runtime) | pure Rust út, a hosszú távú cél | a három architektúra (Marian, BART, M2M100) beszállítása és validálása sok munka, nincs mérésünk |
| C. PyTorch (transformers) worker | egyszerű, mind a három fut | nagy memória és függőség (torch), lassabb CPU-n, nehéz terjeszteni |

**DÖNTÉS (István, 2026-12-12, döntéskártya): A. opció – CTranslate2 saját build (MKL nélkül), felügyelt worker Rust interfész mögött.** A B. opció későbbi Rust-port jelölt.

**Ajánlás volt:** A. opció az első kapuhoz (CPU-s validált út, AC-04/05/14), a B. opció mint későbbi Rust-port jelölt (R5.4 „port step by step”). A döntés a tulajdonosé.

### 5. P1 kapu feltételei (a döntés után)
1. A választott futtató licencvizsgálata és (A esetén) MKL-mentes build mérése a referenciagépen vagy a deferred-sorral.
2. A Lingua-rs `cargo deny` ellenőrzése bevételkor.
3. FLORES+ revízió és sha256 rögzítése, a videó-szakmai mondatkészlet első változata (jóváhagyásra).
4. A `cfa4-ai-models` állapota (MM-F2/F3) a Model Manager-integrációhoz.

## Duplikáció-mentesség: ki mit birtokol

| Képesség | Egyetlen tulajdonos | A HTE szerepe |
|---|---|---|
| Modellnyilvántartás, letöltés, licenc, cache | `cfa4-ai-models` / `ai` séma (ADR 0008) | csak képességmetaadat |
| Sor, ütemezés, erőforrás, megszakítás | `cfa4-tasks` + ACS | feladatot ad fel |
| CPU/GPU-útválasztás | `cfa4-route` | kliens |
| Adatbázis, migráció | `cfa4-store` | új `hte` séma, nem új DB |
| ASR | `cfa4-speech` | csak a kész szöveget fordítja |
| Szám/mértékegység-normalizálás | `cfa4-tts-text` | újrahasznosítja |
| Lekérdezés-szerkezet, magyar morfológia | Media Intelligence (`cfa4-mi-query`) | csak fordít |
| Fordítási memória, glossary, gépi fordítás | **HTE (D3)** | tulajdonos |
| Feliratsáv, lektorálási állapot | Subtitle Studio | fogyasztó |
| TTS | `cfa4-tts` | csak szöveget készít elő |

**Kötelező kísérő lépés (jóváhagyáskor):** a Subtitle Studio 1.2 §7/§9 fordítás-, terminológia- és memóriasorai a HTE-re hivatkozzanak (egy sor a tervükben, a tulajdonos és a gazda döntése szerint, §2.8), hogy a két terv ne tartalmazza ugyanazt kétszer. A P0 kapuja: a duplikációs tábla minden sora ellenőrizve a repó aktuális állapotán.

## Függelék: a vizsgálat 14 javaslatának lefedettsége

1 állapot → fejléc, §18 · 2 projekthatár → D3, §11 · 3 függőségek → §3, §6 · 4 Orchestrator/P7 → §4.2, §12 · 5 CPU/felhő → D1, D2 · 6 runtime/port-vs-keep → D5, §4.3, P0 · 7 HU→EN, nyelvfelismerés → §5, AC-05b · 8 DB → §7 · 9 parancs/UI/i18n → §10 · 10 glossary eredete, korpusz → §8, §14, AC-30 · 11 P2 szűkítés → §5, §16 · 12 P6 szűkítés → §11 · 13 prioritás, kihagyott tesztek → D4, §14 · 14 új AC-k → AC-25…31.

## Nyitott tételek: eldöntve (István, 2026-12-06)

| # | Tétel | Döntés |
|---|---|---|
| N1 | VISION §5 pontosítása | A „nincs GPU nélküli AI-út” mondat után új mondat: „A CPU-s futás validált végrehajtási útvonal lehet (mérésekkel igazolva, a felhasználó a becsült időt látja és dönt), de nem ígér GPU nélküli AI-támogatást; az AI alsó határa változatlan.” Külön, egyetlen témájú módosítás (VISION + ACS + Media Intelligence összhangja), tulajdonosi jóváhagyással; a HTE fejlesztése nem várja meg, mert a P0–P2 a CPU-s utat csak mérésre használja |
| N2 | Subtitle Studio 1.2 hivatkozó sor | Külön, kis módosítás a Subtitle Studio tervén: §7 (Fordítás) és a hiánylista „terminológia, memória” sora egy mondatot kap: „A fordítás, a terminológia és a memória adatmodellje és motorjai a CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 tervé; a feliratozó fogyasztó.” A lektorálási állapot a feliratsávban marad. A gazda és a tulajdonos hagyja jóvá (§2.8) |
| N3 | A HTE-terv beemelése `docs/plans/`-ba | Jóváhagyás után egy PR, csak a terv fájlja (`docs/plans/CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1.md`), „CodeRabbit: nem kell”; a fejlesztés csak ezután indulhat |
| N4 | Kapcsolódó P0-feladatok sorrendje | 1. licenc/formátum, 2. runtime-mérés a referenciagépen, 3. korpusz és glossary-seed eredete, 4. duplikációs tábla ellenőrzése; a P0 jelentés kapuja a P1 |
| N5 | Emberi magyar minőségértékelés felelőse | István (vagy általa kijelölt magyar anyanyelvű értékelő), a P2 kapuja előtt; ha kimarad, deferred-physical-tests sor |

## P0 jelentés, 3. rész (Marian-lelet, nyelvfelismerés)

> JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-12). Kiegészíti a P0 2. részt ([`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md)). Változatlan tartalommal került a projekt tervfájljának fejezeteként ide (R1.14b: a tervfájl új fejezete, nem új fájl).

### 1. NYTK Marian EN→HU: a hiba forrása nem az én konverzióm
Három ellenpróba, mind értelmetlen, ismétlődő kimenetet adott ugyanarra a mondatra:
1. transformers 5.27.1, safetensors-ra konvertált súly, fp16 és fp32;
2. transformers 4.46.3 (a modell 4.15-tel készült; közelebbi verzió), safetensors súly, fp32;
3. transformers 4.46.3, **az eredeti, át nem konvertált `pytorch_model.bin`**, fp32.
Kizárt okok: a súlybetöltés (nincs hiányzó vagy felesleges kulcs), a konverzió, a pontosság, a tokenizálás (a spm-darabok és a `vocab.json` azonosítói egyeznek), a CTranslate2 int8 kvantálás, a transformers 5.x. Marad: a HF-ben közzétett NYTK Marian-súly és a HF Marian-implementáció nem illeszkedik (a modellkártya szerint a modell MarianNMT 1.10.23-mal, „transformer-big typed” környezetben készült).
**Javaslat:** a Marian EN→HU a HTE 1.1 első kapujából kikerül, amíg nincs bizonyítottan működő futtatási út; az AC-04 az M2M100 multi12 en→hu irányával teljesítendő. A kivizsgálás (a modell GitHub-repója, `nytud/machine-translation` futtatási leírása; natív Marian külön folyamatban) a P2-be kerül; a natív Marian nem-Rust komponens volna, ezért port-vs-keep indoklás és a referenciagépes lassulásmérés kellene hozzá (AGENTS R5.4).

### 2. Nyelvfelismerés: a fastText-jelölt nem használható alapértelmezettnek
A `facebook/fasttext-language-identification` licence **CC-BY-NC-4.0** (nem kereskedelmi), ezért alapértelmezett modellnek nem felel meg. Alternatívák, **még nem ellenőrizettek**: Lingua-rs (Rust, Apache-2.0 jelölt; magyar támogatás és `cargo deny`-megfelelés ellenőrzendő), vagy az M2M100-ból származtatott nyelvazonosítás. A döntés a P0 záró jelentésben.

### 3. Döntések (jóváhagyva)
1. A Marian EN→HU kikerül az első kapuból (AC-04 az M2M100-zal), a kivizsgálás P2-be kerül.
2. A nyelvfelismerésnél a fastText NC-jelölt elvetve; a Lingua-rs licencvizsgálata a következő P0-lépés.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | P0 jelentés 3. rész fejezetként felvéve (István jóváhagyta, 2026-12-12) |
| 2026-12-12 | P0 záró jelentés (4. rész) fejezetként felvéve; runtime-döntés: A, CTranslate2 saját build MKL nélkül, felügyelt worker (István jóváhagyta, 2026-12-12) |
