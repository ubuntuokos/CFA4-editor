# CFA4-ROCM-TECHNOLOGY-ADAPTATION-001
## AMD ROCm-technológiák adaptációs terve a CFA4 jelenlegi állapotához igazítva

**Állapot:** JÓVÁHAGYVA, VÉGLEGES 1.1 (István, 2026-12-12: „a tervet jóváhagyom és véglegesítsd mehet”). A jóváhagyás a terv elfogadása, **nem implementációs engedély** (AGENTS.md R1.1, R1.2a, coordination §2.10): implementáció, telepítés, konfigurálás, repó-módosítás nincs. Minden fázis külön tulajdonosi engedélyt igényel.
**Dátum:** 2026-12-12 · **Alap:** az 1.0 terv (CFA4-ROCM-TECHNOLOGY-ADAPTATION-001-FINAL-1.0) és a CFA4-editor `main` @ `a8b6a2a7`, CFA4-AI_modules `main` @ `bc334a3c`, CFA4-sdk `main` @ `548b84c`
**Javasolt végleges hely (jóváhagyás után, a gazda olvasztja be):** `CFA4-editor/docs/plans/CFA4-ROCM-TECHNOLOGY-ADAPTATION-001.md`, projektsorral a `docs/plans/README.md` jegyzékben (R1.14b, `cfa4-plan-index`). Új projekt, ezért tulajdonosi jóváhagyás kell a saját tervfájlhoz (lásd 9. pont, D-R6).
**Jelölések:** **[R]** a repóból igazolt (fájl megnevezve) · **[W]** webes forrásból igazolt (10. pont) · **[?]** ellenőrizetlen, az F0-ban igazolandó; ilyen állítás nem lehet döntés alapja.

---

## 0. Mi változott az 1.0-hoz képest (röviden)

1. **Nincs új párhuzamos infrastruktúra.** A CFA4-ben már megvan, amit az 1.0 újraépítene: útválasztó (`cfa4-route`, ADR 0004), feladatsor és erőforrás-kezelő (`cfa4-tasks`), AI runtime-szerződés (`cfa4-ai-runtime-api`), worker-felügyelő (`cfa4-runtime-supervisor`), modellkezelő (`cfa4-ai-models`), worker-protokoll (CFA4-sdk). A `GpuBackend` trait, a `JobState`, az új job-állapotgép, az új modell-regiszter és a „GPU Capability Registry” kikerül; helyette megfeleltetés (4. pont).
2. **Az AMD már részben támogatott.** VA-API dekódolás AMD-n (H.264, HEVC) kész [R]; az `amdgpu` VRAM- és terhelésadatai sysfs-ből már olvasottak [R]. Ez a rocDecode értékét lényegesen csökkenti (3.1).
3. **Prioritás átrendezve.** Az 1.0 sorrendje (rocDecode → rocAL → MIVisionX/RPP → PyTorch) helyett: F0 audit és hardverhelyzet → gyártófüggetlen AMD-utak (VA-API kódolás, VP9/AV1; ez már a G5 hiánylistán van) → AI-útvonalak (az ONNX-első-kör AMD-párja, majd a közös PyTorch-ROCm worker) → opcionális ROCm-diagnosztika → a többi kutatás.
4. **Az AMD-hardver hiánya első osztályú kockázat.** A referenciagépen csak NVIDIA van [R: `reference-machine.md`]; az AMD-utak tesztje a `deferred-physical-tests.md`-be kerül (R1.15), státuszuk „kísérleti” (ADR 0004 D5).
5. **Ellenőrizetlen állítások jelölve** (8. pont), és három tényszerű pontosítás: az Ubuntu 26.04 archívum ROCm 7.1-et ad, nem 7.2-t [W]; az AMD hivatalos 7.2.x mátrixa 26.04-et nem sorol fel [W]; a rocDecode a Mesa VA-API-meghajtóra épül [W].
6. **Szabályillesztés:** R5.3 (gyártósemlegesség), R5.4 (nem-Rust komponens csak mérten gyors), R5.6 (nincs Conda), R5.12 (emberi döntés `human_only`), R2.3 (`unsafe` csak `crates/platform`), R5.8 (i18n TSV), R1.15 (kihagyott fizikai teszt).

---

## 1. A CFA4 mai állapota (leltár, 2026-12-12)

| Terület | Mi van már | Forrás |
|---|---|---|
| Útválasztó | `cfa4-route` (L1): `Backend` trait (`id`, `devices`, `accepts`, `serves`), családonkénti tábla + feladatsorok, `Declined` okok, `perf.stats` `route.*`, katalógus + `coverage()` gyártófüggetlenségi jelentés. Családok: `display`, `codec_decode`, `codec_encode`, `ai`, `compute`. | `docs/adr/ADR-0004-compute-routing.md`, `crates/route/src/catalog.rs`, `routing.toml` [R] |
| Dekódolás | `nvdec` (kész), `vaapi` (kész: H.264, HEVC Main/Main10, AMD/Intel/nouveau; VP9/AV1 nincs), `software`, `ffmpeg`, `gstreamer`, `gstreamer-vulkan-video` (tervezett) | `catalog.rs`, `crates/platform/src/routes.rs` (teszt: `amd_and_intel_decode_on_vaapi_and_encode_on_the_cpu`) [R] |
| Kódolás | `nvenc` (kész); AMD/Intel kódolás ma CPU; `vaapi` kódolás tervezett (G5, ADR 0004 3. fázis) | `docs/gaps.md` G5, `catalog.rs` [R] |
| AI-útvonalak | `ai` család: `openvino-npu`, `burn-cuda`, `burn-vulkan` (tervezettek), `candle-cpu` (kész). ADR 0004 D4: a **Burn** a candle mellé (Vulkan, CUDA, **ROCm**, CPU egy kódból). | `routing.toml`, ADR 0004 D4 [R] |
| Feladatsor, erőforrás | `cfa4-tasks`: queue (in-memory és PostgreSQL-backend), P0/P1/P2/R osztályok, befogadás, GPU-nkénti VRAM-nyilvántartás, `gpumem`: `amdgpu` `mem_info_vram_*`, `gpu_busy_percent`; NVIDIA/Intel VRAM-ja ismeretlen, nem nulla | `crates/tasks/src/*`, `docs/ai/acs-adaptiv-eroforras.md` [R] |
| AI-réteg | ADR 0008: orchesztrátor (`ai-jobs`, `ai-registry`, `ai-models`, `ai-workers`), első kör **ONNX Runtime külön worker**, candle F5, **közös PyTorch-környezet F6** (uv, egy CUDA 12.x). „Gyártóspecifikus választható worker” döntés (2026-11-08): AMD-n ROCm-mel futhat, ahol működik; ahol nem kompatibilis, a funkció nem jelenik meg. | `CFA4-AI_modules/docs/adr/ADR-0008-ai-processing-layer.md` §6, §8, §9 [R] |
| Runtime-szerződés | `cfa4-ai-runtime-api` (L2): runtime/model/job állapotok ellenőrzött átmenetekkel, `InferenceRuntime`, `RuntimeProviderFactory`, `BackendKind` (`Cuda`, `Vulkan`, …), csendes fallback tilos (`device_requested`). | `crates/ai-runtime-api/README.md`, `src/types.rs` [R] |
| Worker-felügyelet | `cfa4-runtime-supervisor`: privát gyermekfolyamat, loopback + 256 bites token, ready-rekord ellenőrzés, nincs automatikus újraindítás. Magnitude-adaptáció: CPU + **Vulkan** profil; CUDA-profil blokkolt (NVRTC licenc). | `crates/runtime-supervisor/README.md`, `CFA4-MAGNITUDE-RUNTIME-ADOPTION-001-TELJES-VEGREHAJTASI-TERV.md` D3, F5 [R] |
| Worker-protokoll | CFA4-sdk: verziózott JSON-lines, 0700 Unix socket, `hello/caps/load/run/cancel/unload/progress/result/error`, `device`: `"cpu"` vagy GPU-index; manifest-séma (`paths`, `validated.golden`). | `CFA4-sdk/docs/protocol.md`, `schemas/` [R] |
| Modellkezelő | `cfa4-ai-models`: nincs hálózat, nincs letöltés; SHA-256, négy licencmező, formátum-ellenőrzés, karantén, modelscan; csak `.onnx`/`.safetensors` az első körben, pickle csak a PyTorch-kapuban. | `crates/ai-models/README.md`, ADR 0008 §2 [R] |
| Alsó határ | AI: ≥12 GB VRAM, kijelzőt nem hajtó GPU, ≥16 GB RAM; GPU nélküli AI-út nincs; a CPU-tartalék (VISION 2.4) a médiamotorra vonatkozik. | VISION §5, ADR 0008 §9, ACS-terv [R] |
| Python | `requires-python >=3.12`; CI 3.13 blokkoló, 3.14 nem blokkoló. A PyTorch-worker saját, rögzített környezete ettől független. | `pyproject.toml`, `docs/development/linux.md` [R] |
| Hardver | Referenciagép: RTX A1000 (kijelző) + RTX A4000 (számítás); **nincs AMD GPU**; a kompozitor AMD/Intel-párosítás tesztje már halasztott. | `reference-machine.md`, `deferred-physical-tests.md` (2026-12-07 sor) [R] |

**Következmény:** az 1.0 „új AMD-backend rétege” helyett a feladat: *meglévő interfészek mögé új, opcionális AMD-hátterek*, ahol bizonyítottan van haszon, és minden más AMD-képesség (VA-API, Vulkan) gyártófüggetlenül.

---

## 2. Alapelvek (az 1.0-ból megtartva, a CFA4-szabályokhoz igazítva)

- Rust/Cargo + Qt6 marad; a Qt6 UI csak a motoron át (`cfa4-cli serve`) éri el a háttereket; ROCm-típus nem kerül a domain modellbe (R5.7, ADR F8).
- **Gyártósemlegesség (R5.3, VISION 2.4):** minden ROCm-specifikus háttér (vendor-lock: AMD) csak gyártófüggetlen pár mellett kerül a táblába, és az AMD-n *előbb* a gyártófüggetlen út (VA-API, Vulkan) készül el. A gyártóspecifikus választható worker kivétel (ADR 0008 §8) csak funkcióleírással és „nem kompatibilis → nem jelenik meg” szabállyal.
- **Nincs rendszertelepítő (SG-03), nincs automatikus modellletöltés, nincs bundling.** A ROCm-et a felhasználó/rendszergazda telepíti; a CFA4 csak felderíti.
- **Nincs Conda és rokonai (R5.6)**, a PyTorch-worker környezete uv-vel, rögzített verziókkal, hash-ellenőrzéssel (`--require-hashes`, `docs/development/linux.md`).
- **Nem-Rust komponens csak ha nem lassít (R5.4), `unsafe` csak `crates/platform`-ban (R2.3).** A ROCm C-könyvtárakat az 1.0 „C++ shim” helyett a meglévő VA-API-mintán, **futásidejű betöltéssel** (`dlopen`, fejléc nélküli build) kell kötni, `crates/platform` alatt, ADR 0001 szerint [R: `crates/platform/README.md`, VA-API leírás]. Külön C++ shim csak írásos indokkal, ADR-ben.
- **Bizonyíték, nem állítás (VISION 2.5, AC-10):** „gyorsított” jelölés csak mérés alapján; AMD-hardver nélkül „kísérleti”.
- **Nem tilt funkciót lassúság miatt** (ACS-elv), de az AI alsó határa (12 GB / 16 GB) érvényes: AMD-n sem lazul, a „nem végrehajtható” állapot okkal jelenik meg.
- **Kikötések:** ROCm teljes stack bundlingja, driver/kernelmodul-telepítés, rocCV production, AITER közvetlen függés, FastFlowLM (külön NPU-kutatás; az AMD NPU ma csak felismerés, ADR 0004 D3) nem cél.

---

## 3. ROCm-komponensek újraértékelése (döntés a CFA4 jelenlegi állapotában)

| Komponens | 1.0 | 1.1 | Indoklás (a CFA4 állapotából) |
|---|---|---|---|
| **rocDecode** | P1 | **P2, csak mérés után** | A rocDecode a Mesa VA-API-meghajtóra támaszkodik (`mesa-amdgpu-va-drivers` előfeltétel) és ROCm-hardverlistához kötött [W]; a CFA4-nek AMD-n már van VA-API dekódere H.264/HEVC-re [R]. Új érték csak ott, ahol a saját VA-API-útból hiányzik valami (AV1; zero-copy), és ez [?]. Az AV1/VP9 hiányt előbb a saját `vaapi` háttér pótolja (gyártófüggetlen, G5). |
| **VA-API kódolás, VP9/AV1 dekód (nem ROCm)** | nincs | **új P1** | Ez az AMD (és Intel) legnagyobb valós hiánya [R: G5, ADR 0004 3. fázis, `catalog.rs`]. Nem ROCm-feladat, de ennek a tervnek a gyártósemleges előfeltétele; saját terve a G5-nél van, itt csak függőségként szerepel. |
| **PyTorch ROCm** | P1 | **P1 (F6-kapu, közös PyTorch-worker AMD-profilja)** | Illeszkedik az ADR 0008 F6-hoz és a „választható ROCm-worker” döntéshez [R]. A CFA4-sdk worker-protokollján és a `cfa4-ai-models`-en át, nem új IPC-vel. Cél-OS/Python a hivatalos mátrixból (8. pont). |
| **MIGraphX / ONNX AMD-út** | P3 | **P1/P2, az ONNX-kör részeként vizsgálandó** | Az első AI-kör az ONNX Runtime (F2–F4) [R]; AMD-n ennek a végrehajtó-szolgáltatója a kérdés. Az ONNX Runtime ROCm EP megszűnése és a MIGraphX EP maradása **[?]**: F0-ban ellenőrzendő. Ha igaz, a MIGraphX nem „későbbi”, hanem az ONNX-út AMD-ága. Gyártófüggetlen pár: Burn-Vulkan/ORT CPU. |
| **Burn ROCm-háttér** | nincs | **új, vizsgálandó** | ADR 0004 D4 már a Burnt jelöli (Vulkan, CUDA, ROCm, CPU) [R]; a `burn-rocm` háttér a katalógusba `Planned` sorként kerülhet. Burn ROCm-támogatásának jelenlegi állapota [?]. |
| **Magnitude (Vulkan)** | nincs | **hivatkozás** | A Magnitude-adaptáció Vulkan-profilja AMD-n ROCm nélkül is fut [R]; az AMD LLM-/inferencia-út első jelöltje ez, nem a vLLM. |
| **vLLM ROCm** | P2 | **P3, csak ha a Magnitude nem elég** | LLM-kiszolgálás már van tervezve és részben épül (`runtime-supervisor`, `magnitude-adapter`). A vLLM csak egy további `RuntimeProviderFactory` lehet, ugyanazon szerződés és felügyelet alatt, nem külön életciklus. |
| **rocAL** | P1 | **P3, kutatási benchmark** | Betöltő/augmentáló pipeline, a CFA4-ben a szerkesztői útvonalat nem váltja. Az előfeldolgozás a `crates/gpu` (wgpu) és a tervezett `wgpu-compute` család [R]; rocAL csak ha mérés mutat előnyt, és build/csomagolási terhe vállalható [?]. |
| **MIVisionX + RPP** | P1/P2 | **P3, benchmark** | Ugyanaz: előbb a `wgpu-compute`/Burn legyen a viszonyítás. Eredmény csak CFA4-típusban (Media Intelligence), nem OpenVX-formátumban. |
| **ROCm CLI** | P2 | **P3, csak olvasó diagnosztika először** | Rendszerszintű install-parancsot a CFA4 nem futtat. Bármely engedélyezett művelet jóváhagyása **`human_only`** parancs (R5.12, ADR 0017-human-only); a vezérlőcsatorna/MCP/CLI elutasítja. |
| **AITER** | P3 | **P3, csak upstream-kereten át** | Változatlan. |
| **HIP / HIPIFY / TheRock / ROCprofiler** | P3 | **P3, fejlesztői eszköz** | Változatlan; nem végfelhasználói funkció. HIP-kernel csak library-hiány és benchmark után. |
| **rocCV** | P4 | **P4, tiltott production** | Változatlan (korai hozzáférés [?]: az 1.0 állítása, F0-ban a dokumentációból újra igazolandó). |
| **rocJPEG, FastFlowLM, rocm-libraries, rocm-systems, examples** | kiegészítő | **kiegészítő** | Változatlan; FastFlowLM külön NPU-kutatás. |

---

## 4. Célarchitektúra: illesztés a meglévő interfészekhez

Az 1.0 5. pontjának trait/enum-vázát **nem vesszük át**. Megfeleltetés:

| 1.0 elem | Helyette (meglévő) | Teendő |
|---|---|---|
| `GpuBackend` trait (`probe`, `estimate`, `submit`, `cancel`) | `cfa4_route::Backend` (`devices`, `accepts`, `serves`) + a háttér saját crate-je | Új ROCm-hátterek ugyanezen a traiten; a futtatás (submit/cancel) a feladatsor `Task`-jain át |
| `GpuCapability`, `DeviceId`, `GpuVendor` | `cfa4_route::Inventory`/`Device`/`Vendor` (sysfs-felmérés, PCI-id) + `gpumem` | Az AMD-eszközt a felmérés már látja; ROCm-futásidő-verziót a háttér `accepts` indokaiban, nem új típusban |
| `JobState`, 7.1 job-életciklus | `cfa4-tasks` `State` + `cfa4-ai-runtime-api` `JobState`/`RuntimeState`/`ModelState` | **Nincs új állapotgép.** F1: megfeleltetési táblázat (az 1.0 invariánsai — `Completed` csak validált kimenet után; `Cancelled` nem módosít forrást — tesztként kerülnek a meglévő gépbe) |
| `ResourcePolicy`, `ResourceEstimate`, Resource Gate | `cfa4-tasks` `budget`/`manager`/`plan`: befogadás, OOM-létra, nincs néma minőségcsökkentés | Nincs új gate; AMD-n a `gpumem` az `amdgpu` VRAM-ját már adja |
| Model & Runtime Registry | `cfa4-ai-models` (+ `ai-registry` az orchesztrátorban) | Nincs második regiszter; ROCm-futtató csak új `runtime`/`BackendKind` érték (szerződésmódosítás, lásd 5. pont) |
| PyTorch/vLLM „worker” és IPC | CFA4-sdk protokoll (Unix socket, JSON-lines) a PyTorch-workerhez; `runtime-supervisor` (loopback+token) HTTP-szolgáltatásokhoz | Nincs új IPC |
| Backend Selection Policy | `Router::choose`, felhasználói `routing.toml`, `Preferences` (`allow_vendor_locked`) | Új háttér-azonosítók a katalógusban és a táblában |
| Capability reporting a UI-ban | `perf.stats` `route.*`, `coverage()`, Beállítások ▸ Hardver (`python/cfa4_qt/panels/settings_hardware.py`) | Új szövegek `i18n/*.tsv`-be (R5.8) |
| „SBOM és notices” | meglévő licenc-/attribution-/`cargo deny`-folyamat (`docs/licensing.md`, R3.3) | A ROCm-alkomponensek külön audit-sorokat kapnak |

**Új katalógussorok (tervezett, `Planned`, csak jóváhagyott fázisban):** `rocdecode` (`codec_decode`, GPU, `vendor_lock: AMD`), `burn-rocm` / `migraphx` / `pytorch-rocm` (`ai`, GPU, AMD). Mindegyik a `coverage_matches_the_workspace` teszt frissítésével együtt kerül be; a gyártófüggetlen párjuk (`vaapi`, `burn-vulkan`, Magnitude-Vulkan) már a táblában van vagy tervezett.

**Szerződésmódosítás (csak jóváhagyással):** a `cfa4-ai-runtime-api` `BackendKind` bővítése `Rocm` értékkel és a CFA4-sdk manifest/`caps.devices` eszközleírásának ellenőrzése. A CFA4-sdk szabálya: a protokoll/séma változása új verziót jelent (`AGENTS.md` 2. pont), ezért ez külön, verziózott lépés.

**Határszabályok (megtartva):** worker nem ír PostgreSQL-be vagy projektfájlba; kimeneti könyvtár a CFA4-é; local-only; cache csak explicit policy szerint (méretkorlát, törölhetőség, verziókulcs); backend-összeomlás nem sértheti a projektet és az eredeti médiát.

---

## 5. Fázisok és kapuk (újrarendezve)

Minden fázis külön tulajdonosi engedély; minden kód-PR a CFA4 kapuin (R6.1) megy át.

**F0 – Upstream-, licenc- és hardveraudit (csak dokumentum).** Eredmény: a 8. pont minden `[?]` sora lezárva forrással.
- Cél-ROCm verzió: Ubuntu 26.04 archívum (ROCm 7.1) vs AMD 7.2.x; hivatalos mátrix-sor GPU/OS/kernel/framework szerint [W: a 7.2.x mátrix 26.04-et nem listáz].
- Komponensenként tag/SHA, licenc, újraterjeszthetőség, függőségek (rocDecode, MIGraphX, PyTorch-ROCm, Burn-ROCm, ORT-EP-k).
- ONNX Runtime AMD-szolgáltatók, Burn ROCm-állapot, rocDecode AV1/VA-API-függés.
- AMD tesztgép-kérdés (D-R2). **Kapu:** az audit jóváhagyva; döntés a P1/P2 sorrendről.

**F1 – Illesztési terv (csak dokumentum).** A 4. pont megfeleltetési táblázata kódszintű pontossággal (állapotok, `BackendKind`, manifest), tesztterv, `deferred-physical-tests` sorok. **Kapu:** nincs új párhuzamos típus; a szerződésmódosítások listázva.

**F2 – AMD felderítés és jelentés (kis kód).** `cfa4-route` felmérés/`perf.stats`: ROCm-futásidő jelenléte (csak olvasás: fájlok/könyvtárak léte, verzió), AMD-eszköz állapota a Hardver panelen; „AMD GPU-val gyorsítható / CPU-val elérhető / nem elérhető” jelölés. Nincs `sudo`, nincs telepítés. **Kapu:** ROCm nélküli gép változatlanul működik (AC-09); CI-teszt álfelméréssel (lavapipe/fake sysfs, ADR 0004 D5).

**F3 – AMD gyártófüggetlen utak (hivatkozott függőség, nem ennek a tervnek a munkája).** VA-API kódolás és VA-API VP9/AV1 a G5 terve szerint. Ennek kapuja előfeltétele a rocDecode-mérésnek (F6).

**F4 – AMD AI-út, ONNX-kör.** Az F0 szerinti AMD-szolgáltató (pl. MIGraphX EP, ha igazolt [?]) a `ai` családba, `Planned` → `Implemented` csak AMD-gépes méréssel. Pár: ORT CPU / Burn-Vulkan. **Kapu:** golden-eredmények a manifest `validated.golden` szerint (ADR 0008 §9), VRAM-csúcs a `gpumem`-ből.

**F5 – Közös PyTorch-ROCm worker (az ADR 0008 F6-kapuhoz kötve).** Rögzített uv-környezet AMD-profilja, a modell csak a felhasználó által választott útról, hash/licenc a `cfa4-ai-models`-en át; pickle csak a PyTorch-kapu szabályaival. **Kapu:** egy hivatalos mátrixban szereplő GPU + ROCm + PyTorch + modell end-to-end; crash/timeout/OOM/cancel tesztek.

**F6 – rocDecode mérés (P2, feltételes).** Csak ha F0/F3 után marad mérhető hiány a saját VA-API-úthoz képest. `dlopen`-os kötés `crates/platform` alatt (R2.3, ADR 0001); bitazonos dekódolás-ellenőrzés a `software` úthoz képest (ADR 0004 D2). **Kapu:** mérés + AMD-gép; különben a sor `Planned` marad.

**F7 – Opcionális kutatások (P3):** rocAL/RPP/MIVisionX benchmark a `wgpu-compute`/Burn viszonyítóval; vLLM mint további `RuntimeProviderFactory`; ROCm CLI olvasó diagnosztika; ROCprofiler/HIP fejlesztői használat. Mindegyik külön engedéllyel, mérés nélkül nincs integráció.

**F8 – Csomagolás és kiadás.** Az AMD-háttér opcionális; ROCm nélküli telepítés/indítás hibátlan; release notes pontos hardver/runtime-körrel; licenc-/attribution-sorok; visszagörgetés: az előző validált adapter/runtime (SG-10).

---

## 6. Biztonsági kapuk (az 1.0 SG-01…10 egyesítve a meglévő modellel)

- **SG-01 Platform:** csak Linux x86_64 (R5.1); más platformon az adapter nem aktiválható.
- **SG-02 Kompatibilitás:** a hivatalos AMD-mátrix az igazság; ismeretlen kombináció „kísérleti”, soha „támogatott”. Jelenleg Ubuntu 26.04 + ROCm 7.2.x hivatalos sora nincs [W] → **minden AMD-ROCm-út kísérleti**, amíg ez nem változik vagy saját validáció nem készül.
- **SG-03 Nincs rendszertelepítő:** a CFA4 nem fut `sudo`/driver/kernelmodul/csomagkezelő parancsot. A ROCm CLI install-parancsai kizártak; engedélyezett művelet jóváhagyása `human_only` (R5.12).
- **SG-04 Modell és útvonal:** `cfa4-ai-models` szabályai (kanonikus útvonal, symlink-policy, hash, formátum, karantén, modelscan); a worker nem lát home-könyvtárat vagy projektet.
- **SG-05 Worker-izoláció:** külön folyamat; CFA4-sdk Unix socket (0700) vagy supervisor-loopback+token; a hálózat korlátozása (seccomp/namespace) a Magnitude F7-hez hasonlóan későbbi keményítés [R: supervisor README], ezt a ROCm-workerre is ugyanúgy kell tervezni.
- **SG-06 Titkok:** token/API-kulcs nem kerül logba, crash dumpba, UI-diagnosztikába; távoli kötés csak kifejezett felhasználói engedéllyel.
- **SG-07 Erőforrás:** a `cfa4-tasks` befogadása és OOM-létrája; nincs OOM-hurok, nincs néma minőségcsökkentés.
- **SG-08 Ellátási lánc és licenc:** komponensenként tag+SHA, LICENSE/NOTICE, függőség- és újraterjeszthetőségi audit (a superrepo licence nem azonos az alkomponensekével); GPL-3 kompatibilitás és R3.2 tiltások (AGPL, licenc nélküli kód nem kerül be); `cargo deny check`.
- **SG-09 Audit:** job, backend, eszköz, driver/runtime verzió, modell-hash, input/output, fallback-ok; a `cfa4-audit` és a `perf.stats` meglévő kulcsain át; személyes útvonal/token redaktálva.
- **SG-10 Visszagörgetés:** projektadatbázis és média nem függ a ROCm-frissítéstől; az előző validált adapter visszaállítható.

---

## 7. Tesztelés és elfogadási kritériumok

**Tesztszintek:** unit (útválasztási döntések, `accepts` indokok, megfeleltetett állapotátmenetek); ABI/`dlopen` (puffer-tulajdon, hibaleképezés, megszakítás); hardveres validáció (AMD-gép); médiahelyesség (időbélyeg, pixelformátum, színtér, bitazonosság); AI-helyesség (golden, tűrés); teljesítmény (CPU vs AMD, hideg/meleg indítás, VRAM-csúcs); biztonság; hibainjektálás (GPU-reset, driver/runtime eltérés, OOM, worker-összeomlás, időtúllépés, lemez betelt); csomagolás; regresszió (CUDA, CPU, FFmpeg/GStreamer, Qt6 változatlan).
**Kötelező tesztmátrix-mezők:** AMD GPU és VRAM; ROCm-verzió és forrása (archívum/AMD-tároló); driver; distro, kernel; CFA4-build; Python/PyTorch (ha érintett); kodek/profil/bitmélység/felbontás vagy modell-ID; várt/mért eredmény; napló.
**Mérési szabály (referenciagép):** normál állapotban NVIDIA-s; az AMD-tesztek a kártyacserés ablakban (D-R2) futnak, ütemezésük a `deferred-physical-tests.md`-ben (R1.15). A CPU-only mérés szabálya (GPU-k elrejtése, `--hw off`) érvényes. A `reference-machine.md` módosítása külön, jóváhagyott lépés.

| AC | Kritérium (1.1) |
|---|---|
| AC-01 | A CFA4 core, Qt6 UI és domain modell nem függ ROCm-típustól; a ROCm-háttér a meglévő `Backend` traiten át kapcsolódik. |
| AC-02 | Az AMD-eszköz és ROCm-futásidő állapota pontosan látszik; hivatalos mátrix nélküli kombináció nem „támogatott”. |
| AC-03 | **Feltételes:** ha F6 fut, legalább egy AMD GPU + futásidő + kodek kombináción a rocDecode-háttér helyes frame-et/időbélyeget ad és bitazonos a szoftveres úttal. |
| AC-04 | **Feltételes (F7):** előfeldolgozási benchmark dokumentált kimeneti formátummal, a `wgpu-compute`/Burn viszonyítóval. |
| AC-05 | Az AMD AI-út (F4/F5) legalább egy licenc- és runtime-kompatibilis, a felhasználó által telepített modellen inferenciát végez; golden-ellenőrzés. |
| AC-06 | ROCm hiányában vagy hibánál a CFA4 a gyártófüggetlen/CPU-utat kínálja, ahol van, és jelzi a lassulást; a fallback oka naplózott, nincs csendes váltás. |
| AC-07 | Cancel, timeout, OOM, worker-összeomlás esetén a feladatállapot konzisztens, a projekt/forrás nem sérül. |
| AC-08 | Nincs automatikus ROCm/driver-telepítés vagy modellletöltés; a worker-izoláció és a titokredaktálás tesztje sikeres. |
| AC-09 | ROCm nélkül a telepítés és indítás nem hibásodik; az AMD-háttér opcionális. |
| AC-10 | „Gyorsított” jelölés csak dokumentált mérésre; AMD-hardver nélkül „kísérleti”. |
| AC-11 | Minden beemelt komponens licencauditált, verziórögzített, attribution/NOTICE-sorral. |
| AC-12 | Ubuntu 26.04 + AMD GPU/runtime kombináció külön hardveres teszttel validált, különben „kísérleti”. |
| **AC-13 (új)** | A `coverage()` jelentés és a katalógus-teszt tükrözi az új AMD-sorokat, és minden új gyártóhoz kötött háttérnek van gyártófüggetlen párja (R5.3). |
| **AC-14 (új)** | Nincs új párhuzamos állapotgép, regiszter vagy IPC: a megfeleltetési táblázat (4. pont) teljesül. |

---

## 8. Ellenőrizetlen vagy pontosított állítások

| # | Állítás (1.0 vagy e terv) | Állapot | Teendő |
|---|---|---|---|
| U-1 | Az Ubuntu 26.04 archívuma ROCm 7.1-et szállít, a 7.2 csomagolása folyamatban | **[W]** (Canonical, Phoronix) | F0: cél-verzió döntése |
| U-2 | AMD hivatalos mátrixa (7.2.1–7.2.3) Ubuntu 24.04.x/22.04.5-öt listáz, 26.04-et nem | **[W]** részben (a 7.2.4 oldal OS-táblája nem látszott) | F0: a 7.2.4 és a legújabb „Supported OS” oldal közvetlen ellenőrzése |
| U-3 | AMD Radeon Software 26.12 hivatalosan támogatja az Ubuntu 26.04-et | [?] másodlagos forrás | F0: AMD kiadási jegyzet |
| U-4 | A rocDecode Mesa VA-API-ra épül; HEVC 8/10 bit, AVC 8 bit, AV1 8/10 bit; gfx908+ | [W] részben (dokumentációs oldalak, régebbi verziókról); AV1 oszlop nem látszott | F0: az aktuális oldal és a forrás |
| U-5 | A rocDecode „forrása a `rocm-systems`-be költözött” | [W] (a dokumentáció szerint) | F0: tag/SHA |
| U-6 | ONNX Runtime ROCm EP megszűnt, MIGraphX EP marad | [?] (emlékezetből, nem igazolt) | F0: ORT kiadási jegyzet |
| U-7 | Burn ROCm-háttér állapota | [?] | F0 |
| U-8 | rocCV „korai hozzáférés, production nem ajánlott” | [?] (az 1.0 állítása) | F0 |
| U-9 | rocAL/MIVisionX/RPP jelenlegi build-/csomagolási állapota, licence | [?] | F0 (csak ha F7 indul) |
| U-10 | Az 1.0 szerinti „Python 3.14 cél” | **[R] pontosítva:** a repó 3.12+ / CI 3.13 blokkoló, 3.14 nem blokkoló; a worker Python-verziója a ROCm/PyTorch hivatalos mátrixából jön | F5 |
| U-11 | A rocm-cli kimenete „strukturált JSON” | [?] | F0 (csak ha F7 indul) |
| U-12 | A `CFA4-Codecs` és a `CFA4--ffmpeg` repóban nincs ROCm-hez kapcsolódó kód/terv | **[R]** (a `CFA4-Codecs` csak README; a `CFA--ffmpeg` csak README/SOURCE; a `mlt` MLT-forrás) | – |
| U-13 | A `CFA4-ffmpeg` előre fordított csomag AMD-gyorsítást (VAAPI) tartalmaz-e | [?] | F0: `docs/ffmpeg.md`, `SOURCE.md` olvasása; nem olvastam |

---

## 9. Tulajdonosi döntések (a jóváhagyás idején nyitva maradtak: D-R1, D-R3…D-R7 a terv javaslatával az F0/F1 kapuban erősítendők meg; D-R2 eldőlt)

- **D-R1 ROCm cél-verzió:** javaslat: F0-ban az Ubuntu 26.04 archívum (7.1) a viszonyítási alap, mert nem igényel külső tárolót és rendszerszintű beavatkozást; a 7.2.x csak hivatalos mátrix-sor vagy saját validáció esetén. (Jóváhagyásig nincs döntve.)
- **D-R2 AMD tesztgép: ELDŐLT (István, 2026-12-12).** A teszt idejére a referenciagépben (Dell Precision 7910) kicserélik a GPU-kat AMD-re. Következmények: (a) az AMD-kapuk nem `Blocked`, hanem **ütemezett fizikai tesztek**: az AMD-kártya modelljét, VRAM-ját, ROCm-verzióját a gép adja (`lspci`, `rocminfo`; R0.4 szerint nem kérdezem), a mátrixba a tényleges adatok kerülnek; (b) az ablak idejére a `reference-machine.md` NVIDIA-adatai nem érvényesek, a mérési jegyzőkönyv rögzítse a kártyacserét; a korábbi NVIDIA-mérések (R0, F7, F9, NVDEC) érvényben maradnak; (c) a `deferred-physical-tests.md` sorok „ütemezett (kártyacserés ablak)” állapotot kapnak; (d) az NVIDIA-regressziós és CPU-only tesztek az ablak előtt/után futnak; (e) a Precision 7910 (Broadwell-EP) és az Ubuntu 26.04 ROCm-kompatibilitása (PCIe-képességek, driver; U-1…U-3) [?] F0-ban tisztázandó; (f) a kártya típusát a rendelkezésre álló keret szabja meg (István, 2026-12-12); a vásárlás/kölcsönzés előtt F0-ban ellenőrizendő, hogy a jelölt szerepel-e az AMD hivatalos mátrixában, és legalább 12 GB VRAM-os-e (az AI alsó határa, ADR 0008 §9). Ha nem, a kártya csak „kísérleti” mérésre jó.
- **D-R3 rocDecode lefokozása P1 → P2 (feltételes)** és a VA-API-kódolás/VP9/AV1 előrehozása (a G5 terv szerint).
- **D-R4 A MIGraphX előrehozása** az ONNX-körbe, ha U-6 igazolódik.
- **D-R5 Hely:** a végleges terv a CFA4-editor `docs/plans/` mappájában éljen-e? A CFA4-AI_modules saját `docs/plans/` mappát és részben azonos crate-fát tartalmaz (pl. `route`, `tasks`, `platform`), ahol a `route` már eltér (pl. a `gpu_unlock*` csak az editorban van). Melyik tár az irányadó, azt nem döntöttem el; a javaslat az editor, az AI-fázisok (F4, F5) végrehajtási PR-jai pedig a CFA4-AI_modules-ba mennének. Az AI_modules-beli terveket (ADR 0008, Magnitude) az editor README-jegyzéke nem sorolja fel [?].
- **D-R6 Új projekt:** `CFA4-ROCM-TECHNOLOGY-ADAPTATION-001` önálló projekt-e saját tervfájllal (R1.14b), vagy a CFA4-ACCEL/GPU-INTEROP család fejezete? Javaslat: önálló, mert az AMD-ROCm szűk és külön hardverfüggő.
- **D-R7 Szerződésmódosítás:** engedélyezi-e a `BackendKind::Rocm` felvételét és a CFA4-sdk manifest bővítését (F1 után, új protokollverzióval).

---

## 10. Források

**Repó (olvasva):** `CFA4-editor`: `VISION.md`, `AGENTS.md`, `CLAUDE.md`, `docs/coordination.md`, `docs/adr/ADR-0004-compute-routing.md`, `docs/gaps.md` (G5), `docs/development/reference-machine.md`, `docs/development/deferred-physical-tests.md`, `docs/plans/CFA4-ACCEL-G5-IV1-001.md`, `crates/route/{routing.toml,src/catalog.rs,src/router.rs}`, `crates/tasks/src/{backend.rs,gpumem.rs}`, `crates/platform/{README.md,src/routes.rs}`. `CFA4-AI_modules`: `docs/adr/ADR-0008-ai-processing-layer.md`, `docs/ai/acs-adaptiv-eroforras.md`, `docs/plans/CFA4-MAGNITUDE-*`, `docs/plans/CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md`, `crates/{ai-models,ai-runtime-api,runtime-supervisor}/README.md`, `pyproject.toml`. `CFA4-sdk`: `AGENTS.md`, `docs/protocol.md`. **Nem olvastam végig:** `docs/coordination.md` 3. pontját (köteg), `ADR-0018-system-components.md`, `docs/ffmpeg.md`, `CFA4-editor/docs/plans/CFA4-GPU-INTEROP-001.md` (csak a létezését láttam, F1-ben olvasandó), a `CFA4-private`, `mlt` tartalmát az ROCm-kapcsolat kereséséig.

**Web (2026-12-12):**
- [Ubuntu 26.04 Allows "sudo apt install rocm" But It's Months Out-Of-Date (Phoronix)](https://www.phoronix.com/news/Ubuntu-26.04-With-ROCm)
- [AMD ROCm on Ubuntu (Canonical)](https://canonical.com/blog/2026/06/03/amd-rocm-on-ubuntu)
- [ROCm 7.2.3 compatibility matrix](https://rocm.docs.amd.com/en/docs-7.2.3/compatibility/compatibility-matrix.html), [7.2.2](https://rocm.docs.amd.com/en/docs-7.2.2/compatibility/compatibility-matrix.html)
- [rocDecode telepítés (6.2.0)](https://rocm.docs.amd.com/projects/rocDecode/en/docs-6.2.0/install/install.html), [támogatott kodekek és hardver (6.3.0)](https://rocm.docs.amd.com/projects/rocDecode/en/docs-6.3.0/reference/rocDecode-formats-and-architectures.html), [rocDecode dokumentáció](https://rocm.docs.amd.com/projects/rocDecode)

Az 1.0 hivatkozásait (ROCm GitHub, 7.2.3 mátrix, install guide, rocAL, TheRock, AITER, rocm-cli, rocm-systems) nem ellenőriztem újra, kivéve a fent felsoroltakat.

---

## 11. F0 – upstream-, licenc- és hardveraudit (jóváhagyva: István, 2026-12-13)

**Alap:** a terv 1.1 FINAL. Módszer: webes keresés; csak keresési kivonatokat láttam, teljes oldalszöveget nem. Ami így nem igazolt, [?] marad. Csak dokumentum, kód nem változott.

### 11.1 A 8. pont (ellenőrizetlen állítások) lezárása

| # | Eredmény | Állapot | Hatás a tervre |
|---|---|---|---|
| U-1 | Az Ubuntu 26.04 archívum ROCm 7.1-et szállít; a 7.2.4-re frissítés Stable Release Update-ként folyamatban van ("In Progress") | [W] | A viszonyítási alap 7.1 (D-R1 javaslat marad); az SRU állapota az ablak előtt újra nézendő |
| U-2 | Az AMD 7.2.4 mátrixa Ubuntu 24.04.4 és 22.04.5-öt listáz, 26.04-et nem | [W] (a 7.2.4 táblázat OS-sorai; a részletes „Supported operating systems” oldalt nem olvastam) | SG-02 változatlan: 26.04 + ROCm = kísérleti |
| U-3 | A Radeon Software 26.12 hivatalosan támogatja az Ubuntu 26.04-et | [?] csak másodlagos összefoglaló (DEV Community, Phoronix hivatkozással); AMD kiadási jegyzet nem látszott | Nem döntési alap; a *grafikus* meghajtóra vonatkozhat, nem a ROCm-számításra |
| U-4 | rocDecode: Mesa VA-API-ra épül; HEVC 8/10 bit, AVC 8 bit, AV1 8/10 bit a dokumentáció szerint; gfx908+ | [W] részben (6.x dokumentációs oldalak; a 6.2 telepítési oldal csak HEVC-t említ) | P2 marad; az AV1-állítás verziófüggő, F6 előtt az aktuális oldalból igazolandó |
| U-6 | ONNX Runtime 1.23.0-tól a ROCm EP kikerült a forrásfából; az AMD-nek a MIGraphX (vagy Vitis AI) EP ajánlott | **[W] igazolt** (kiadási jegyzet, törlő commit #25181) | **D-R4 alátámasztva:** az ONNX-kör AMD-ága a MIGraphX EP. Az ORT MIGraphX-szolgáltató külön wheelben jön, a MIGraphX-et pipből kell telepíteni; a MIGraphX 2.18 az MI300X/MI325X/MI350 sorozatot és „kiválasztott Radeon/Ryzen AI” típusokat támogatja: a konkrét Radeon-típus nem látszott [?] |
| U-7 | Burn ROCm-háttér: a `burn-rocm` crate él (0.21.0), a CubeCL HIP-futtatóra épül; a dokumentáció ROCm 6.2.2-t vagy kompatibilisat kér | [W] | Lehetséges `burn-rocm` katalógussor (`Planned`). Operátorlefedettség, GPU-támogatás, 7.1-gyel való működés [?] |
| U-8 | rocCV „korai hozzáférés” | **[?] nem igazolt** (a keresés rocCV-oldalt nem hozott, csak a ROCm 7.0 RC1 általános előnézeti megjegyzését) | A tiltás (P4) ettől még óvatosságból marad, de az indok „nem igazolt” |
| U-9, U-11, U-13 | rocAL/MIVisionX/RPP állapot; rocm-cli JSON-kimenete; az előre fordított FFmpeg VAAPI-tartalma | [?] nem vizsgálva | Csak F7 / külön engedély esetén; U-13: a `docs/ffmpeg.md` és a `CFA--ffmpeg` `SOURCE.md` olvasása hátra van |

### 11.2 Hardver-előkészítés a kártyacserés ablakhoz (D-R2)

- Jelölt kártya feltételei (D-R2 f): szerepel az AMD hivatalos mátrixában *és* a MIGraphX-támogatási listán, ha az ONNX-utat is mérni akarjuk; legalább 12 GB VRAM; PCIe-kompatibilitás a Precision 7910-zel (Broadwell-EP) [?] nem vizsgálva.
- Kérdés a tulajdonosnak: a keret ismeretében melyik kártyatípus jön szóba? Ezt a lista ellenőrzéséhez kérem; a gép adatait nem kérdezem (R0.4).

### 11.3 Javasolt döntések (F0 után)

- **D-R1:** viszonyítási alap ROCm 7.1 (Ubuntu-archívum); 7.2.x csak hivatalos mátrix-sorral vagy saját validációval.
- **D-R4:** a MIGraphX előrehozása az ONNX-körbe: **indokolt** (U-6 igazolt).
- **D-R3, D-R5, D-R6, D-R7:** változatlan javaslat.


### 11.4 Források (F0)
- [ONNX Runtime MIGraphX EP](https://onnxruntime.ai/docs/execution-providers/MIGraphX-ExecutionProvider.html), [AMD: Install MIGraphX](https://rocm.docs.amd.com/projects/ai-ecosystem/en/latest/inference/migraphx.html), [ROCm EP törlése (commit)](https://github.com/microsoft/onnxruntime/commit/c2ec3b734bb1816421fbf5dc6d8e162671aa0cd8)
- [burn-rocm 0.21.0](https://docs.rs/crate/burn-rocm/0.21.0)
- [ROCm 7.2.4 compatibility matrix](https://rocm.docs.amd.com/en/docs-7.2.4/compatibility/compatibility-matrix.html), [Phoronix: Ubuntu 26.04 ROCm állapot](https://phoronix.com/news/Ubuntu-26.04-ROCm-State), [Phoronix: sudo apt install rocm](https://www.phoronix.com/news/Ubuntu-26.04-With-ROCm), [DEV Community összefoglaló (másodlagos)](https://dev.to/soytuber/amd-rocm-724-radeon-software-2612-fwupd-214-boost-linux-gpu-support-3c)
- [rocDecode 6.3.0 támogatott kodekek](https://rocm.docs.amd.com/projects/rocDecode/en/docs-6.3.0/reference/rocDecode-formats-and-architectures.html), [rocDecode 6.2.0 telepítés](https://rocm.docs.amd.com/projects/rocDecode/en/docs-6.2.0/install/install.html)

---

## Változásnapló

| Verzió | Dátum | Változás |
|---|---|---|
| 1.0 | 2026-12-12 | Kiinduló terv (felhasználói bemenet). |
| 1.1 FINAL | 2026-12-12 | A CFA4 `main` állapotához igazítva: duplikált infrastruktúra kivéve (4. pont), prioritás átrendezve (3., 5. pont), AMD-hardverhiány és VA-API-helyzet beépítve, szabályillesztés (R5.3, R5.4, R5.6, R5.12, R2.3, R1.15), ellenőrizetlen állítások jelölve (8. pont), tulajdonosi döntések (9. pont), AC-13/AC-14 új. Jóváhagyva és véglegesítve (1.1) István 2026-12-12-i jóváhagyásával; D-R2 (AMD tesztgép: kártyacserés ablak a referenciagépben) beírva. |
| 1.2 | 2026-12-13 | F0 fejezet (11. pont): U-1, U-2, U-4, U-6, U-7 webes forrással lezárva/pontosítva; U-3, U-8, U-9, U-11, U-13 nyitva; D-R4 alátámasztva. Jóváhagyta István, 2026-12-13. |
