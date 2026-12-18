# CFA4-ROCM-TECHNOLOGY-ADAPTATION-001
## AMD ROCm-technológiák adaptációs terve a CFA4 jelenlegi állapotához igazítva

**Állapot:** v1.3 – F1 ILLESZTÉSI TERV JÓVÁHAGYÁSRA (az F0 audit a tulajdonos által jóváhagyva 2026-12-12: D-R1 = 7.1 archívum, D-R3, D-R4, D-R8 a javaslat szerint; új 12. fejezet). Az F2 és a további fázisok külön engedélyt igényelnek. Korábbi állapot: TERV JÓVÁHAGYÁSRA (v1.1, optimalizált). Nem implementációs engedély (AGENTS.md R1.1, R1.2a, coordination §2.10): implementáció, telepítés, konfigurálás, repó-módosítás nincs. Minden fázis külön tulajdonosi engedélyt igényel.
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

| # | Állítás (1.0 vagy e terv) | Állapot | Teendő | F0-eredmény (11. fejezet) |
|---|---|---|---|---|
| U-1 | Az Ubuntu 26.04 archívuma ROCm 7.1-et szállít, a 7.2 csomagolása folyamatban | **[W]** (Canonical, Phoronix) | F0: cél-verzió döntése | **F0:** lezárva [W], 11.2 |
| U-2 | AMD hivatalos mátrixa (7.2.1–7.2.3) Ubuntu 24.04.x/22.04.5-öt listáz, 26.04-et nem | **[W]** részben (a 7.2.4 oldal OS-táblája nem látszott) | F0: a 7.2.4 és a legújabb „Supported OS” oldal közvetlen ellenőrzése | **F0:** részben lezárva [W] (7.2.0 és 7.2.x oldalak: csak 24.04.x/22.04.5); a 7.2.4 oldal közvetlen olvasása nyitva |
| U-3 | AMD Radeon Software 26.12 hivatalosan támogatja az Ubuntu 26.04-et | [?] másodlagos forrás | F0: AMD kiadási jegyzet | **F0:** nyitva [?], nem sikerült elsődleges forrást találni |
| U-4 | A rocDecode Mesa VA-API-ra épül; HEVC 8/10 bit, AVC 8 bit, AV1 8/10 bit; gfx908+ | [W] részben (dokumentációs oldalak, régebbi verziókról); AV1 oszlop nem látszott | F0: az aktuális oldal és a forrás | **F0:** részben lezárva [W]: AV1+VP9 8/10 bit szerepel a jelenlegi README-ben, AV1 gfx942-től és RDNA2/3-tól; a Mesa-függés régebbi dokumentációból, a jelenlegi verzióra nyitva |
| U-5 | A rocDecode „forrása a `rocm-systems`-be költözött” | [W] (a dokumentáció szerint) | F0: tag/SHA | **F0:** lezárva [W]: a projekt a `ROCm/rocm-systems` `projects/rocdecode` alatt van; tag/SHA rögzítése F0-folytatásban |
| U-6 | ONNX Runtime ROCm EP megszűnt, MIGraphX EP marad | [?] (emlékezetből, nem igazolt) | F0: ORT kiadási jegyzet | **F0:** LEZÁRVA [W]: igaz. Az ORT ROCm EP az 1.23-tól megszűnt, MIGraphX a javasolt út (ORT dokumentáció). Új jelzés: egyetlen issue szerint a ROCm 10-ben a MIGraphX plugin-EP lesz [?] |
| U-7 | Burn ROCm-háttér állapota | [?] | F0 | **F0:** LEZÁRVA [W]: `burn-rocm` létezik (átnevezve burn-hip-ből a v0.17.0-ban), aktív (0.22.0-pre.3, 2026-08), HIP-könyvtárak futásidőben töltődnek |
| U-8 | rocCV „korai hozzáférés, production nem ajánlott” | [?] (az 1.0 állítása) | F0 | **F0:** részben [W]: a ROCm 7.0.0 jegyzet szerint korai hozzáférés; újabb hivatalos állítás nem található |
| U-9 | rocAL/MIVisionX/RPP jelenlegi build-/csomagolási állapota, licence | [?] | F0 (csak ha F7 indul) | **F0:** nem vizsgálva (F7-ig nem szükséges) |
| U-10 | Az 1.0 szerinti „Python 3.14 cél” | **[R] pontosítva:** a repó 3.12+ / CI 3.13 blokkoló, 3.14 nem blokkoló; a worker Python-verziója a ROCm/PyTorch hivatalos mátrixából jön | F5 | **F0:** nem érintett; PyTorch-ROCm 7.2.x kerekek: 2.9.1/2.10.0, Python 3.12 (AMD docker/Radeon-útmutató) [W]; végleges verzió F5-ben |
| U-11 | A rocm-cli kimenete „strukturált JSON” | [?] | F0 (csak ha F7 indul) | **F0:** nem vizsgálva (F7-ig nem szükséges) |
| U-12 | A `CFA4-Codecs` és a `CFA4--ffmpeg` repóban nincs ROCm-hez kapcsolódó kód/terv | **[R]** (a `CFA4-Codecs` csak README; a `CFA--ffmpeg` csak README/SOURCE; a `mlt` MLT-forrás) | – | **F0:** változatlan [R] |
| U-13 | A `CFA4-ffmpeg` előre fordított csomag AMD-gyorsítást (VAAPI) tartalmaz-e | [?] | F0: `docs/ffmpeg.md`, `SOURCE.md` olvasása; nem olvastam | **F0:** LEZÁRVA [R]: a `docs/ffmpeg.md` és a `CFA--ffmpeg/SOURCE.md` nem tartalmaz VAAPI/AMF/ROCm-említést a keresésben; a csomag AMD-gyorsítási tartalma tehát nem igazolt, F1-ben közvetlen olvasás kell |

---

## 9. Tulajdonosi döntések (jóváhagyás előtt)

- **D-R1 ROCm cél-verzió:** javaslat: F0-ban az Ubuntu 26.04 archívum (7.1) a viszonyítási alap, mert nem igényel külső tárolót és rendszerszintű beavatkozást; a 7.2.x csak hivatalos mátrix-sor vagy saját validáció esetén. (Jóváhagyásig nincs döntve.)
- **D-R2 AMD tesztgép: ELDŐLT (István, 2026-12-12).** A teszt idejére a referenciagépben (Dell Precision 7910) kicserélik a GPU-kat AMD-re. Következmények: (a) az AMD-kapuk nem `Blocked`, hanem **ütemezett fizikai tesztek**: az AMD-kártya modelljét, VRAM-ját, ROCm-verzióját a gép adja (`lspci`, `rocminfo`; R0.4 szerint nem kérdezem), a mátrixba a tényleges adatok kerülnek; (b) az ablak idejére a `reference-machine.md` NVIDIA-adatai nem érvényesek, a mérési jegyzőkönyv rögzítse a kártyacserét; a korábbi NVIDIA-mérések (R0, F7, F9, NVDEC) érvényben maradnak; (c) a `deferred-physical-tests.md` sorok „ütemezett (kártyacserés ablak)” állapotot kapnak; (d) az NVIDIA-regressziós és CPU-only tesztek az ablak előtt/után futnak; (e) a Precision 7910 (Broadwell-EP) és az Ubuntu 26.04 ROCm-kompatibilitása (PCIe-képességek, driver; U-1…U-3) [?] F0-ban tisztázandó; (f) a kártya típusa az ablak előtt jelzendő, mert ez dönti el, szerepel-e a hivatalos mátrixban.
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

## 11. F0 – Upstream-, licenc- és hardveraudit (eredmény, 2026-12-12)

**Hatókör és őszinteség.** Csak dokumentum; nincs kód-, telepítés- vagy konfigurációváltozás. A webes állítások kereső-összefoglalókon alapulnak, nem a primer oldalak soronkénti olvasásán: a döntés alapja csak a „lezárva” jelölésű sor lehet, és azt is az F1 előtt a primer oldalon kell rögzíteni (tag/SHA). Nincs AMD-hardver, ezért semmi nem hardveresen igazolt.

### 11.1 Eredmények összefoglalója

| Kérdés | Eredmény | Hatás a tervre |
|---|---|---|
| ONNX Runtime ROCm EP (U-6) | Az 1.23-tól megszűnt, a javasolt út a **MIGraphX EP** [W: [ORT ROCm EP oldal](https://onnxruntime.ai/docs/execution-providers/ROCm-ExecutionProvider.html)]. Immich és VOICEVOX is MIGraphX-re váltott; az AMD-barát előépített ORT-kerék nem mindenhol elérhető (saját build kellhet) [W]. | D-R4 megalapozott: a MIGraphX az ONNX-kör AMD-ága (F4), nem P3. Plusz kockázat: ORT-build és csomagolás (SG-08). |
| Burn ROCm (U-7) | `burn-rocm` létezik és aktív [W: [crates.io](https://crates.io/crates/burn-rocm), [docs.rs](https://docs.rs/burn-rocm)]; futásidejű HIP-betöltés (build ROCm nélkül is megy). A README ROCm 6.2.2-t említ, ez elavult lehet [?]. | A `burn-rocm` `Planned` katalógussor indokolt; a Burn-Vulkan párja (R5.3) marad. |
| rocDecode (U-4, U-5) | A forrás a `rocm-systems` repóban van [W: [rocdecode](https://github.com/ROCm/rocm-systems/tree/develop/projects/rocdecode)]. Kodekek: HEVC 8/10, AVC 8, AV1 8/10, VP9 8/10 bit; **AV1 csak gfx942+ és RDNA2/3 egyes részein**, VP9-től gfx908 [W: [támogatott kodekek](https://rocm.docs.amd.com/projects/rocDecode/en/develop/reference/rocDecode-formats-and-architectures.html)]. Linux: Ubuntu 22.04/24.04; függés: HIP, libva + VA-API-meghajtók, libdrm [W]. | A P2 lefokozás (D-R3) megerősítve: a rocDecode értéke éppen az AV1/VP9, de ezt a G5 szerinti `vaapi` háttér gyártófüggetlenül is adhatja; a rocDecode ugyanarra a Mesa/VA-API alapra épül. A mérés F6-ban marad feltételes. |
| Hivatalos OS-mátrix (U-1, U-2) | A 7.2.0 mátrix Ubuntu 24.04.3 / 22.04.5-öt listáz; a 7.2.x rendszerkövetelmény Ubuntu 24.04.4-et (kernel 6.8 GA, 6.17 HWE) és 22.04.5-öt [W: [7.2.0 mátrix](https://rocm.docs.amd.com/en/docs-7.2.0/compatibility/compatibility-matrix.html), [7.2.1 követelmények](https://rocm.docs.amd.com/projects/install-on-linux/en/docs-7.2.1/reference/system-requirements.html)]. Az Ubuntu 26.04 archívum saját csomagja nem AMD-támogatási nyilatkozat [W: [Canonical](https://canonical.com/blog/2026/06/03/amd-rocm-on-ubuntu)]. | SG-02 érvényes: **Ubuntu 26.04 + ROCm = kísérleti**. |
| rocCV (U-8) | A ROCm 7.0.0 jegyzet: korai hozzáférés, production nem ajánlott [W: [ROCm 7.0.0](https://github.com/ROCm/ROCm/releases/tag/rocm-7.0.0)]; újabb hivatalos állítás nem található. | P4, változatlan. |
| Referenciagép és PCIe-atomics (D-R2/e) | A Precision Tower 7910 Xeon E5 v3/v4 (Haswell/Broadwell)-alapú; a ROCm a PCIe-atomicokat igénylő CPU-kat támogatja, a Haswell-es Xeon E5 v3 vagy újabb a dokumentált alap [W: [ROCm PCIe atomics](https://rocm.docs.amd.com/en/docs-6.3.1/conceptual/pcie-atomics.html)]. Hogy a **konkrét CPU-modell és az alaplap** valóban kínál-e atomicokat, csak a gépen dönthető el (`dmesg`, `rocminfo`). | A gép elvben nem kizáró ok. A kártyacsere előtt egy írásos, csak olvasó ellenőrzés kell (F1/F2 előtti fizikai teszt, `deferred-physical-tests.md`). |
| Előépített FFmpeg (U-13) | A `docs/ffmpeg.md` és a `CFA--ffmpeg/SOURCE.md` nem említ VAAPI-t/AMF-et/ROCm-et. | Nyitott: F1-ben a build-konfiguráció közvetlen elolvasása. |

### 11.2 Licenc- és újraterjeszthetőségi audit (SG-08, AC-11)

**Nem sikerült igazolni** (nem kereshető fel a kereső-összefoglalókból): a rocDecode, MIGraphX, rocAL, MIVisionX, RPP licence és tag/SHA-ja; a ROCm-alkomponensek újraterjeszthetősége. Ezek **[?] maradnak**, és az F1 előtt primer forrásból (LICENSE/NOTICE fájlok) rögzítendők. Elv: a CFA4 nem csomagol és nem terjeszt ROCm-et (nincs bundling, nincs rendszertelepítő), tehát a licencteher a felhasználó által telepített runtime-ra hárul; a CFA4-be csak `dlopen`-os, fejléc nélküli kötés kerülhet (R2.3, R3.2 megtartva).

### 11.3 AMD tesztgép és ütemezés

D-R2 szerint kártyacsere történik. A kártya típusa az ablak előtt jelzendő (a gépből `lspci`/`rocminfo`, R0.4). **Javaslat a döntéshez (D-R8):** az elsődleges validálási cél legyen **Ubuntu 26.04 + az archívum ROCm 7.1-e**, kísérleti jelöléssel; a hivatalos 24.04/7.2.x mátrixot külön ablakban (második gépképpel) csak akkor, ha a tulajdonos kéri.

### 11.4 Javasolt prioritás (az F0 kapuja: döntés a P1/P2 sorrendről)

1. **P1:** F3 függőség (VA-API kódolás, VP9/AV1; a G5 terve szerint, nem ennek a tervnek a munkája).
2. **P1:** F4 – ONNX/MIGraphX EP (U-6 igazolt), pár: ORT CPU / Burn-Vulkan.
3. **P1/P2:** F5 – közös PyTorch-ROCm worker (ADR 0008 F6-kapu).
4. **P2:** `burn-rocm` mint `Planned` katalógussor; F6 rocDecode csak G5 után, mérés alapján.
5. **P3/P4:** a többi változatlan.

### 11.5 Nyitott pontok és tulajdonosi döntések

- **D-R1** (cél-verzió): az F0 megerősíti a 7.1-es archívum mint viszonyítási alap javaslatát; döntést kér.
- **D-R3, D-R4:** az F0 adatai megalapozzák; döntést kér.
- **D-R5, D-R6, D-R7** változatlanul nyitottak. **A `BackendKind::Rocm` felvétele nem F0-munka; nem döntöttem el.**
- **D-R8 (új):** a 11.3 szerinti elsődleges validálási cél.
- Primer forrásból még rögzítendő: licencek és tag/SHA (11.2), 7.2.4 OS-oldal, AMD Radeon Software 26.12 (U-3), `docs/ffmpeg.md`/`SOURCE.md` közvetlen tartalma, a 7910 PCIe-atomics ténye.

## 12. F1 – Illesztési terv (csak dokumentum, 2026-12-12)

Az F0 jóváhagyva (István, 2026-12-12): D-R1 (7.1 archívum viszonyítás), D-R3 (rocDecode P2), D-R4 (MIGraphX előre), D-R8 (26.04 + 7.1, kísérleti). Itt a 4. pont táblázata kódszintű. Olvasott fájlok: `crates/route/src/{router.rs,catalog.rs}`, `crates/route/routing.toml`, `crates/tasks/src/queue.rs`; CFA4-AI_modules `crates/ai-runtime-api/src/types.rs`; CFA4-sdk `schemas/{protocol,manifest}.schema.json`. **Nem olvastam:** `docs/plans/CFA4-GPU-INTEROP-001.md`, ADR-0018, a `crates/tasks` többi modulja (`budget`, `manager`).

### 12.1 Megfeleltetés kódszinten

| Elem | Meglévő típus [R] | Eredmény |
|---|---|---|
| Háttér | `cfa4_route::Backend` (`id`, `devices`, `accepts`, `serves`) | A ROCm-hátterek ugyanezt implementálják. Az „ROCm-futásidő hiányzik” ok az `accepts` `Err(String)` szövege, ami a `Declined` útján jelenik meg. Nincs új trait. |
| Feladatállapot | `cfa4_tasks::State`: Scheduled, Queued, Waiting, Blocked, Running, Paused, Cancelling, Succeeded, Failed, Cancelled; `transition(from,to)` | Nincs új állapot. Az 1.0 invariánsai tesztként kerülnek a `transition` mellé (F4/F5-ben): `Succeeded` csak validált kimenet után; `Cancelled` nem módosítja a forrást. |
| Runtime-állapot | `ai-runtime-api`: `RuntimeState` (NotInstalled, Disabled, Starting, Ready, Stopping, Stopped, Failed), `ModelState`, `RuntimeHealth` | A ROCm-runtime hiánya `NotInstalled`, nem új állapot. |
| Eszközleírás | `DeviceDescriptor{backend: BackendKind, vendor: Option<String>, …}` | AMD-eszköz `vendor = Some("AMD")`, `capability_tags` hordozza a gfx-architektúrát. |
| Worker-protokoll | `protocol.schema.json`: `device` = `"cpu"` vagy GPU-index; `caps.devices` | **Nem kell protokollváltozás:** a ROCm-eszköz a host által látható GPU-index. |
| Manifest | `manifest.schema.json` `runtimes` enum: `cuda, tensorrt, migraphx, rocm, openvino, cpu` | **Már tartalmazza** a `migraphx` és `rocm` értéket, nincs sémaváltozás. |
| Katalógus | `catalog.rs` `entry(Family, id, Maturity, …, vendor_lock, …)`, `coverage_matches_the_workspace` | Új `Planned` sorok: `burn-rocm`, `migraphx`, `pytorch-rocm` (`ai`, AMD-lock); `rocdecode` (`codec_decode`, AMD-lock, F6-ig). A teszt várt listái frissülnek. |
| Tábla | `routing.toml`: `ai = ["openvino-npu","burn-cuda","burn-vulkan","candle-cpu"]` | Az AMD-sor a gyártófüggetlen pár (`burn-vulkan`) elé kerülhet csak, ha `allow_vendor_locked`; alapértelmezett sorrend nem változik. |

### 12.2 Szerződésmódosítások (listázva, egyik sem indul)

1. **`BackendKind::Rocm` (D-R7):** az F1 olvasata szerint **nem szükséges**: az enumban már van `Other { name }`, amellyel `Other{name:"rocm"}` kifejezhető. Új variáns csak akkor, ha a tulajdonos típusbiztos értéket kér; ez a CFA4-AI_modules `ai-runtime-api` szerződésmódosítása. **Javaslat: ne vegyük fel; `Other{"rocm"}` az F4/F5-ig.**
2. **CFA4-sdk protokoll/manifest:** nincs szükség változásra (12.1), tehát a „új protokollverzió” lépés elmarad.
3. **`cfa4-route` katalógus:** csak `Planned` sorok és a teszt frissítése (F2-ben, kicsi kód).

### 12.3 Tesztterv

- **Egység (F2):** `accepts` indokok álfelméréssel (fake sysfs, ADR 0004 D5): AMD-eszköz + ROCm-futásidő nincs → „nem elérhető”; van → „kísérleti”; NVIDIA-gép változatlan.
- **Katalógus:** `coverage_matches_the_workspace` az új sorokkal; minden AMD-lock háttérnek van gyártófüggetlen párja (AC-13).
- **Regresszió:** ROCm nélküli gép változatlan (AC-09), CPU-only és NVIDIA-utak az ablak előtt/után.
- **Fizikai (AMD, kártyacserés ablak):** lásd 12.4.

### 12.4 `deferred-physical-tests.md` tervezett sorok (R1.15; az F2 PR-jával kerülnek be, állapot: „ütemezett (kártyacserés ablak)”)

| Teszt | Mit mér | Fázis |
|---|---|---|
| AMD-eszköz és ROCm-futásidő felismerése a Hardver panelen | `lspci`, `rocminfo`, `/sys` adatok = panel | F2 |
| PCIe-atomics ellenőrzés a Precision 7910-en (csak olvasó) | `dmesg`/`rocminfo` kimenet | az ablak előtt |
| MIGraphX EP golden-egyezés + VRAM-csúcs | `validated.golden`, `gpumem` | F4 |
| PyTorch-ROCm worker end-to-end, cancel/timeout/OOM | worker-protokoll | F5 |
| rocDecode bitazonosság a `software` úthoz | csak ha F6 indul | F6 |

### 12.5 F1 kapu és következő lépés

Kapu: nincs új párhuzamos típus (teljesül: 12.1), a szerződésmódosítások listázva (12.2). **Döntés kell:** D-R7 az F1 olvasata szerint (nincs `BackendKind::Rocm`), D-R5 (hely) és D-R6 (önálló projekt). Az F2 (kis kód a `cfa4-route`-ban) csak ezek után és külön „mehet”-tel indulhat.

## Változásnapló

| Verzió | Dátum | Változás |
|---|---|---|
| 1.0 | 2026-12-12 | Kiinduló terv (felhasználói bemenet). |
| 1.1 | 2026-12-12 | A CFA4 `main` állapotához igazítva: duplikált infrastruktúra kivéve (4. pont), prioritás átrendezve (3., 5. pont), AMD-hardverhiány és VA-API-helyzet beépítve, szabályillesztés (R5.3, R5.4, R5.6, R5.12, R2.3, R1.15), ellenőrizetlen állítások jelölve (8. pont), tulajdonosi döntések (9. pont), AC-13/AC-14 új. Jóváhagyásra vár. |
| 1.2 | 2026-12-12 | F0 audit eredménye (11. fejezet), a 8. pont U-sorainak frissítése, D-R8 új. Jóváhagyásra vár; fejlesztés nem indult. |
| 1.3 | 2026-12-12 | F0 jóváhagyás rögzítve; F1 illesztési terv (12. fejezet): kódszintű megfeleltetés, szerződésmódosítások listája, tesztterv, deferred-physical-tests sorok. Jóváhagyásra vár. |
