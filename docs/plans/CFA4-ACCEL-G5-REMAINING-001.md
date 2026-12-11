# CFA4-ACCEL-G5-REMAINING-001 – Az ADR 0004 teljes hátralévő megvalósítása (egy terv)

**Verzió:** FINAL 1.2 (jóváhagyva 2026-12-11, tulajdonos: „jóváhagyom véglegesítsd”; a D1–D9 döntések ugyanaznap elfogadva: „d1-d9 javaslatokat elfogadom”)
**Dátum:** 2026-12-11
**Kérte:** István (tulajdonos): „ne minden lépéshez külön terv, hanem a teljes hátralévő megvalósításhoz egyben”
**Előzmények:** [CFA4-ACCEL-G5-PATCH-REVIEW-001](CFA4-ACCEL-G5-PATCH-REVIEW-001.md) (FINAL, sorrend elfogadva 2026-12-07), [CFA4-ACCEL-G5-IV1-001](CFA4-ACCEL-G5-IV1-001.md) (FINAL; a megvalósítás a `main`-ben, #425), ADR 0004
**Vizsgált állapot:** `main` @ `a2385623` (2026-12-11). Olvasott: VISION.md, docs/coordination.md, AGENTS.md, ADR 0004, a két előzmény-terv, `crates/route`, `crates/platform/src/{routes.rs,vaapi,nvenc}`, `crates/export` (`VideoEncoder`), `crates/speech`, `crates/tts`, `python/cfa4_qt/hardware_report.py`, `panels/settings_hardware.py`, `docs/development/reference-machine.md`, `deferred-physical-tests.md`. **Semmit nem fordítottam és nem futtattam**; ahol egy tényt nem ellenőriztem, „ellenőrizendő” jelzi.

---

## I. Összefoglaló

Az ADR 0004 fázisai közül kész a 0. (`cfa4-route`) és az 1. (a mai utak a routeren át, IV/1). Hátra van négy fejlesztési fázis és egy mérés:

| Jel | Tartalom | ADR 0004 | Mérhető a referenciagépen? | Becslés |
|---|---|---|---|---|
| **R0** | Az IV/1 mérése a referenciagépen | 1. fázis lezárása | igen | 4–8 h |
| **R1** | Qt6 útvonal-nézet (IV/2), két PR | 5. fázis | igen (felület) | 18–27 h (a: 10–15, b: 8–12) |
| **R2** | Saját VA-API kódolás (H.264, majd HEVC) | 3. fázis | **nem** (nincs Intel/AMD GPU) | 40–70 h |
| **R3** | Burn Vulkan/CUDA: Whisper és Kokoro GPU-n | 2. fázis | részben (CUDA igen, Vulkan az NVIDIA-n igen, AMD/Intel nem) | 60–100 h |
| **R4** | Intel NPU OpenVINO-val | 4. fázis | **nem** (nincs NPU) | 40–70 h |
| | **Összesen** | | | **162–275 h** |

Ez több, mint a `docs/gaps.md` G5 100–170 h-ja, mert a G5 a Burn- és NPU-munkát nem számolja külön, és az R1 felület is hozzájön; a G5 sorát a jóváhagyás után frissíteni kell (R1 része).

**Sorrend (a tulajdonos 2026-12-07-i döntése, nem nyitom újra, R0.2): R0 → R1 → R2 → R3 → R4.** Az R2 és az R3 egymástól független (ADR 0004), egymás után megy, mert egy munkamenet = egy projekt (R1.3); két külön munkamenet párhuzamosan is vihetné, ha a tulajdonos úgy kéri. Az R4 az R3 modell-szerkezetére épít (R3.1, R4 szakasz), ezért tényleg utolsó.

**Egy jóváhagyás minden fázisra:** ez a terv jóváhagyva az összes fázis indítását fedi (R1.1). A fázisok között nem kérek újabb tervjóváhagyást. **Megállok és kérdezek** csak itt: (1) az R3 spike go/no-go kapuján (D9: bukás esetén a javaslat az ONNX Runtime, de a döntés akkor is a tiéd), (2) ha egy fázis eltérne ettől a tervtől (R1.2), (3) ha egy előfeltétel nem teljesül (pl. nincs mérőgép). Minden fázis külön PR(ok), „Ready for review”, „Gazda: …” issue a beolvasztandó PR-okkal; a `main`-be a gazda olvaszt (R1.7, R1.12).

---

## II. Közös tények a `main`-ből

| Téma | Megállapítás |
|---|---|
| Router | `crates/route` (L1, `cfa4-route`): `Router::choose`, `fallback_chain`, `next_after`, `Preferences` (családonként Automatikus / egy eszköz / Csak CPU), `allow_vendor_locked`, `coverage()`, `/sys`-felmérés, `report::publish` → `perf.stats` `route.*`. Táblázat: `crates/route/routing.toml`. |
| Táblázat | `codec_encode = ["nvenc","vaapi","software","ffmpeg","gstreamer-va"]`; `ai = ["openvino-npu","burn-cuda","burn-vulkan","candle-cpu"]`; `ai.speech.whisper`: `["burn-cuda","burn-vulkan","candle-cpu"]`, `min_free_vram_mb = 2048`. A `vaapi`, `burn-*`, `openvino-npu` backend a katalógusban **tervezett** (`not_implemented`). |
| Routing a `platform`-ban | `crates/platform/src/routes.rs`: `DECODE_TASK`, `ENCODE_TASK` (`video.encode.h264`), `ENCODE_HEVC_TASK`, `DISPLAY_TASK`; `Hardware` és `Software` backend struktúrák, driver-próba `accepts`-ben. Az IV/1 kész. |
| VA-API ma | `crates/platform/src/vaapi/`: **csak dekódolás** (`va.rs` `Display`/`Session`, libva futásidőben betöltve, `ffi.rs` + `abi_tests.rs`, `h264.rs`, `hevc.rs`). Kódolás nincs. |
| NVENC minta | `nvenc/export.rs`: `factory(format,w,h,rate,&ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>>`, `cfa4_export::register_encoder`; HEVC külön (`nvenc/hevc.rs`). Ez a kötés a VA-API-é is lesz. |
| Export | `cfa4_export::VideoEncoder` trait (`sample_entry`, `encode`, `flush`, `media_start`). `HardwareEncoding` kapcsoló, alapérték: ki; a kódolási család alapértéke „Csak CPU” (ADR 0004 7. döntés). |
| MI ma | `crates/speech/src/whisper/model.rs:264` és `crates/tts/src/kokoro/model.rs:344`: `candle`, **`Device::Cpu`**, feature-kapu (`whisper`, `kokoro`), alapból ki. Burn/OpenVINO függőség a munkaterületen nincs. |
| Felület ma | `python/cfa4_qt/hardware_report.py` + `panels/settings_hardware.py`: a Beállítások ▸ Gyorsítók oldal a `hardware.inventory`-t olvassa; a `plans` tömb (`workload`, `chain`, `skipped`) már megjelenik táblázatban (`WORKLOAD_TITLES`, `SKIP_REASONS`). `panels/device_page.py` a közös eszközoldal. |
| Referenciagép | 2 × Xeon E5-2696 v4 (88 szál), 512 GiB, RTX A1000 (csak monitor) + RTX A4000 (csak számítás), NVIDIA 615.71.09. **Nincs Intel/AMD GPU, nincs NPU.** |
| ADR-eltérés | Az ADR 0004 2. fázisának kapuja „az RTX A1000-en” teljesül; a referenciagép 2026-11-i frissítése óta a **számító kártya az RTX A4000**, az A1000 a kijelzőé. Ezt a D6 javítja. |

**Közös szabályok minden fázisra** (R0.5): nincs `unsafe` a `platform`-on kívül, `// SAFETY:` megjegyzéssel (R2.3); nincs `unwrap`/`panic` (R2.2); minden bemenet ellenséges (R2.4); minden háttér- és szálmunka `catch_unwind` alatt (R2.5); minden új kijelzett szöveg az `i18n/<nyelv>.tsv`-be (R5.8); a felület csak Qt6-ban (R5.7); Python csak `.venv/bin/`; új függőség GPL-3-kompatibilis (R3.3, `cargo deny check`); minden gyártóhoz kötött út mellett gyártófüggetlen vagy CPU-tartalék (R5.3); mérés a `reference-machine.md` szabályai szerint, szűretlen naplóval (R6.3). Kihagyott fizikai teszt: sor a `deferred-physical-tests.md`-be (R1.15).

---

## R0. Az IV/1 mérése a referenciagépen

**Cél.** Lezárni az ADR 0004 1. fázisát: az IV/1-terv V. része szerinti méréseket elvégezni, hogy a „nem lassul” és a „jó GPU-n nyílik” állítás bizonyíték legyen (VISION 2.5, R5.5).

**Tények.** A megvalósítás a `main`-ben van (#425); a `deferred-physical-tests.md` 68. sora már rögzíti az Intel/AMD párosítás elmaradt fizikai tesztjét. Hogy a referenciagépes mérés elkészült-e, azt nem találtam a `docs/audit/`-ban (ellenőrizendő a PR #425 leírásában).

**Megoldás (mérési jegyzőkönyv, nem kód).**
1. `perf.stats` → `route.display`: a választott eszköz és a kompozitor megnyitott adaptere ugyanaz az NVDEC GPU-ja (az RTX A4000, mert az a számítókártya; ellenőrizendő, melyiket választja a `nvdec_gpu_adapter`).
2. Ugyanaz az export (H.264 NVENC, 1080p és 2160p, ugyanaz a projekt) a #425 előtti és utáni `main`-nel, váltakozó sorrendben, ≥ 6 futás, medián és tartomány (a `docs/performance.md` táblaformátumában). Elfogadás: az eltérés a mérési szóráson belül.
3. CPU-only: mindkét NVIDIA kártya elrejtve (`CUDA_VISIBLE_DEVICES=""`, a Vulkan-eszközök elrejtése), `--hw off`: az export a CPU-rendererrel fut, nem lavapipe-on; a napló és a `route.display` `Declined`-oka egyezik.
4. Rögzíteni az `lscpu` kimenetét, a rögzített magokat (`taskset`, egy NUMA-csomóponton), a meghajtó verzióját.

**Tesztek / kimenet.** `docs/audit/accel-g5-iv1-measure-<időbélyeg>.md` jegyzőkönyv; ha valamelyik pont nem teljesül, hibajavítás-PR (R2.6: regressziós teszttel).

**Függőségek.** Hozzáférés a referenciagéphez: ehhez a tulajdonos gépén fut munkamenet kell (D3). Más fázis nem függ tőle, de az R1 előtt érdemes lefuttatni, mert az R1 a `route.*` adatot jeleníti meg, és hibás adatot nem szeretnénk kitenni a felületre.

**Becslés.** 4–8 h (előkészítés, futtatás, jegyzőkönyv).

---

## R1. Qt6 útvonal-nézet (IV/2, ADR 0004 5. fázis)

**Cél.** A tulajdonos és a hibakereső lássa a felületen, hogy melyik feladat melyik háttéren és eszközön fut, és miért maradt ki a többi. Második lépésként a családonkénti eszközválasztás (Automatikus / egy eszköz / Csak CPU) legyen beállítható, ahogy az IV/1 D3 az IV/2-re halasztotta.

**Tények.**
- A Beállítások ▸ Gyorsítók oldal már mutat egy „terv” táblát a `hardware.inventory` `plans` mezőjéből, **családonként** (`display`, `codec_decode`, …), kihagyási okokkal (`SKIP_REASONS`).
- A feladatonkénti, élő döntés (`display.composite`, `video.decode`, `video.encode.h264`, `video.encode.hevc`) a `perf.stats` `route.*` kulcsán van, a Qt kliens a `perf.stats`-ot a vezérlőcsatornán át tudja kérni (`control.py:462`).
- A `Preferences` a `crates/route`-ban van; hogy a felhasználói beállítások hol és hogyan tárolódnak (Beállítások ▸ Teljesítmény), **ellenőrizendő** az R1/b előtt (a `docs/settings-menu.md` és a CFA4-SETTINGS-HW-* tervek szerint).
- A katalógus „megvalósult / tervezett” állapotot ismer; „kísérleti” jelölés nincs (ellenőrizendő).

**Megoldás.**
- **R1/a – csak olvasó nézet** (egy PR): új „Útvonalak” lap a Beállítások ▸ Gyorsítók mellé (a `device_page.py` mintáján): feladat → választott háttér @ eszköz → a lánc többi tagja → kihagyott utak oka (`Declined`), a megnyitott wgpu-adapter neve. Forrás: a meglévő `hardware.inventory` és `perf.stats`; ha a kettő nem ad meg valamit (pl. az élő feladatsorok), egy `route.report` parancs a motorban (minden parancs: id, felirat, menü, `enabled()`, `run()`; az automatizálási azonosítók a widgeteken). A „kísérleti” és „csak a CPU-n” jelölések a katalógus új `experimental` mezőjéből jönnek, hogy az R2 és R4 háttere csak egy sort adjon hozzá.
- **R1/b – családonkénti eszközválasztás** (külön PR): három állású választó családonként a `Preferences`-hez; a motor `route.setPreference` parancsa írja, a router a következő feladatnál veszi figyelembe; mentés a felhasználói beállításokba; „Alapértelmezés” gomb. A `human_only` jelölés **nem** kell (nem emberi döntést kikényszerítő parancs, R5.12 szerint), a vezérlőcsatornán is hívható.
- A Burn/NPU/VA-API háttér a megérkezésekor magától megjelenik (a nézet a router adatából dolgozik, nem beégetett listából).

**Tesztek.**
- Python: a parser részleges/ellenséges válaszokkal (mint a `hardware_report.py` ma), a nézet fixture-JSON-ból (nincs szükség GPU-ra); a `test_qt_gui.py` ugyanezen oldal gyújtása a valós motorral (nem blokkoló, `docs/coordination.md` §3.4).
- Rust: a `route.setPreference` visszautasítja az ismeretlen családot/eszközt; a beállított „Csak CPU” a `choose`-ban `not_preferred` okkal kihagy minden GPU-utat; hibás eszköz után a tábla nem sérül.
- `ruff`, `mypy` (új fájl szigorúan átmegy), `pytest`; az `i18n` kulcsok mindhárom nyelven (`i18n/*.tsv`).
- Képernyőkép: `.venv/bin/cfa4-qt --smoke --screenshot out.png` az oldalról; a képet megnézem a PR előtt.

**Mérés.** Nincs teljesítménykapu; kézi átnézés a referenciagépen: két NVIDIA kártya, a nézet a számítókártyát mutatja kompozitor- és dekóderútvonalnak; „Csak CPU” beállításkor az export CPU-n fut.

**Függőségek.** R0 ajánlott előtte. Nincs más. A `docs/qt-parity.md` és a `docs/gaps.md` G5 sora frissül (R1.10: csak a saját sorom).

**Becslés.** R1/a 10–15 h, R1/b 8–12 h.

---

## R2. Saját VA-API kódolás AMD-n és Intelen (ADR 0004 3. fázis)

**Cél.** A G5 legnagyobb gyártófüggetlenségi hiánya: Intel és AMD gépen az export ma CPU-n kódol. Cél: H.264, majd HEVC hardveres kódolás a `vaapi` backenddel a `codec_encode` családban, a CPU-tartalék és a „Csak CPU” alapérték (ADR 7. döntés) változatlanul.

**Tények.**
- A libva-kötés dekódolásra kész: futásidejű betöltés (nincs libva = nincs hardveres út, nem hiba), `Display`/`Session`, `ffi.rs` ABI-tesztekkel. A kódoláshoz új belépési pontok, paraméterpufferek és a kódolt puffer olvasása kell (`VAEntrypointEncSlice`, `EncSliceLP`).
- A `h264enc` crate (saját H.264-kódoló) tartalmaz NAL- és szintaxis-íróprogramot (`nal.rs`, `syntax.rs`): ezzel a csomagolt fejlécek (SPS/PPS/szelet) a gyártótól függetlenül előállíthatók.
- Az `nvenc/export.rs` `factory` és a `register_encoder` adja az export-kötési mintát; a `hevc.rs` a külön HEVC-feladat mintáját.
- Referenciagép: **nincs Intel/AMD GPU**; az NVIDIA nyílt VA-API-meghajtója csak dekódol. A kódolás valós hardveren a referenciagépen nem próbálható (ADR 0004 5. döntés: „kísérleti” jelölés, `deferred-physical-tests.md` sor, R1.15).

**Megoldás (lépések).**
1. **R2.1 Képességfelmérés:** `vaQueryConfigEntrypoints`, `vaGetConfigAttributes` (RT formátum, rate control, packed header támogatás, max felbontás), profilonként (H.264 CB/Main/High, HEVC Main/Main 10); az eredmény a `vaapi` encode-backend `accepts`-ében és a `codecs.capabilities`-ben (a Gyorsítók oldalon megjelenik).
2. **R2.2 FFI bővítés:** kódolási struktúrák (`VAEncSequenceParameterBufferH264`, `…PictureParameter…`, `…SliceParameter…`, `VAEncMiscParameter*`, `VAEncPackedHeaderParameter`), ABI-tesztek méret/eltolás szerint (mint a meglévő `abi_tests.rs`).
3. **R2.3 H.264 kódoló:** NV12 felület feltöltése az `EncoderFrame`-ből (a képformátum-átalakítás a `h264enc` meglévő színkonverziójával, ellenőrizendő), IDR + P képek (**B-kép nélkül**, D5), CQP és CBR/VBR a `ExportSettings` bitráta-módjai szerint, packed fejlécek a `h264enc` NAL-íróival, a kódolt puffer kiolvasása, `VideoEncoder` implementáció (`sample_entry` az SPS/PPS-ből, `flush`).
4. **R2.4 Routing és kötés:** `video.encode.h264` a `vaapi` backenddel a routerben (`Hardware` backend, `accepts` = a felmérés), `register_encoder` mögött; futás közbeni hiba a hívó hibája marad (félig megírt folyam nem újrakezdhető, ADR 0004); induláskori hiba (nincs eszköz, nincs profil, felbontás a határon túl) → `Declined` ok, CPU-tartalék.
5. **R2.5 HEVC:** ugyanez Main/Main 10-re (`video.encode.hevc`, ma csak NVENC); a CFA4-nek nincs szoftveres HEVC-kódolója, ezért az Export ▸ H.265 menüpont ott érhető el, ahol hardveres út van: az Intel/AMD gépen a `vaapi` ezt kinyitja. Külön PR, az R2.1–R2.4 után.
6. **R2.6 Jelölések és dokumentáció:** „kísérleti” a katalógusban és a felületen; `docs/hardware-parity.md`, `docs/gaps.md` G5, ADR 0004 Lépések, `crates/route/README.md` gyártófüggetlenségi tábla; sor a `deferred-physical-tests.md`-be.

**Tesztek (a referenciagép nélkül is futnak).**
- ABI-tesztek (méret, eltolás), a paraméterek származtatása tiszta függvényekből (ismert bemenet → várt paraméterpuffer), packed fejléc bájtra egyezik a `h264enc` saját kimenetével.
- **Hamis libva-tábla** (a `va.rs` `Api` táblája helyettesíthető, ahogy a dekóder tesztjei is dolgoznak, ellenőrizendő): állapotgép-teszt (init → surface → render → sync → coded buffer), hibainjektálás minden hívásnál (`vaCreateConfig` hiba, `vaSyncSurface` hiba, üres coded buffer, túl nagy coded buffer: korlátos foglalás, R2.4), nincs panic; regressziós teszt minden hibára (R2.6).
- Routing: csak NVIDIA, NVIDIA + Intel, csak AMD, semmi; `allow_vendor_locked = false` mellett minden kódolási család fut (a `coverage_matches_the_workspace` teszt frissül).
- Export-integráció: a kötés a hamis libva-val a teljes exportcsövet végigjárja, és a kimenet MP4-be csomagolható.
- **Valós hardveren (R2.6 sor):** a kimenet saját szoftveres dekóderünkkel visszaolvasva a forráshoz mért **PSNR ≥ küszöb** (ADR 0004 2. döntés: kódolás = PSNR-küszöb; javasolt: ≥ 38 dB 1080p, azonos bitráta mellett legfeljebb 1,5 dB-lel a saját szoftveres kódoló mögött; D4), és `ffprobe` szerint szabványos folyam.

**Mérés.** Referenciagépen csak a „nem árt” rész: NVIDIA-n a `vaapi` kódolás nem választódik (a `nvenc` előbb), az NVENC-export és a CPU-export ideje a szóráson belül változatlan (R0 módszere); a „vaapi nem akadályoz” bizonyíték. Az Intel/AMD teljesítménymérés (képkocka/s, CPU-idő) elmarad, a deferred táblában.

**Függőségek.** R1 (hogy a „kísérleti” jelölés és a háttér látszik) ajánlott; kemény függés nincs. A libva fejlécek (`libva-dev`) csak build-időben a kötés ellenőrzéséhez nem kellenek, ha a kötés kézzel írt (mint ma).

**Kockázat.** A legnagyobb: meghajtófüggő viselkedés, amit hardver nélkül nem látunk (Intel iHD vs Mesa radeonsi, packed header- és rate control-eltérések). Ezért a kódolás **kísérleti**, alapból ki, és a hibát a CPU-tartalék fogja fel. Ha a tulajdonos tud Intel- vagy AMD-gépet adni, az a legolcsóbb kockázatcsökkentés (D3).

**Becslés.** R2.1 4–6 h, R2.2 5–8 h, R2.3 14–22 h, R2.4 5–8 h, R2.5 8–14 h, R2.6 4–6 h: **40–70 h**. (Elfogadott becslés a PATCH-REVIEW-ból, a lépésbontás újonnan.)

---

## R3. Burn: Whisper és Kokoro GPU-n (ADR 0004 2. fázis)

**Cél.** A beszédfelismerés (Whisper) és a beszédszintézis (Kokoro) ne csak CPU-n fusson: `burn-cuda` (NVIDIA) és `burn-vulkan` (bármely GPU) háttérrel, a `candle-cpu` tartalékkal, a routerben (`ai.speech.whisper`, `ai.speech.kokoro`).

**Tények.**
- A modellek ma `candle`-ben vannak, CPU-n (`Device::Cpu`), feature-kapu mögött (`whisper`, `kokoro`), alapból kikapcsolva; a modellsúlyok letöltése a `cfa4-fetch` crate-ben megy.
- A `cfa4-route` L1: a `speech`/`tts` (L2) függhet tőle, ahogy az ADR 0004 „Rétegek” része mondja.
- Burn: a legutóbbi kiadás, amit láttam, a 0.22.1 ([docs.rs](https://docs.rs/crate/burn/0.22.1)); háttere CubeCL-alapú (CUDA, ROCm, Vulkan, WebGPU, CPU) ([README](https://docs.rs/crate/burn/0.20.0/source/README.md)). A keresésben **nem találtam kész Whisper- vagy Kokoro-implementációt Burnben**: a modellgráfot a mai candle-kódból át kell írni (ellenőrizendő a Burn `models` tárolóban).
- A `routing.toml` már tartalmazza a `burn-cuda`/`burn-vulkan` sorrendet és a 2 GiB szabad VRAM-keretet a Whisperre.
- A számító kártya az RTX A4000 (a referenciagép-fájl szerint); az ADR kapuja még az A1000-et írja.

**Megoldás.**
- **R3.0 Spike (go/no-go kapu, 8–12 h):** a Whisper **kódolóblokkját** és egy Kokoro-réteget Burnben megírni, ugyanazokkal a súlyokkal futtatni CUDA-n (RTX A4000), Vulkanon (RTX A4000 és lavapipe) és a Burn CPU-háttéren, és a candle CPU-kimenettel összevetni (numerikus eltérés, sebesség, memória). Kimenet: rövid jelentés a `docs/audit/`-ba. Ellenőrizendők: (a) a Burn és a CubeCL függőségfa licence és `cargo deny` (R3.3), (b) kell-e CUDA-toolkit/nvrtc a futtatáshoz (a csomagnak nem szabad ezt kötelezővé tennie, R5.3: a CUDA-út csak kiegészítő), (c) a Rust 1.97.1-gyel fordul-e, (d) a fordítási idő és a bináris mérete. **Ha a spike elbukik** (nincs gyártófüggetlen út Vulkanon elfogadható hibával, vagy a függőségfa nem fér a licencbe), megállok, és a tulajdonos dönt az ADR 4. döntésének alternatívájáról (ONNX Runtime); azt nem választom magam (R1.2, R0.2).
- **R3.1 Közös gyorsítófelület az MI-ben:** egy kis, `speech` és `tts` által közösen használt réteg (hol: új L2 crate, vagy a `cfa4-route` melletti kis crate; D8): az „MI-futtató” trait (`load(model, device)`, `run`, `device_info`), a candle-CPU mint első megvalósítás. Erre az R4 is épül.
- **R3.2 Whisper Burnben:** teljes modell (kódoló, dekódoló, KV-gyorsítótár, szószint-időbélyegek a meglévő kóddal), `burn-cuda` és `burn-vulkan` backend a routerben; a `min_free_vram_mb` ellenőrzés a meglévő `Router` logikával; futás közben OOM/eszközhiba → `next_after` a következő útra (újrakezdhető MI-darab, ADR 0004).
- **R3.3 Kokoro Burnben:** ugyanígy; a valós idejű előnézet kivétel (GPU nélkül kikapcsol, exportkor CPU-n fut; ADR 1. döntés).
- **R3.4 Feature-ek és csomagolás:** új feature-ek (`whisper-burn`, `kokoro-burn`) alapból ki, mint a candle-é; a CI-ben a lavapipe-os Vulkan-teszt; a modellek ugyanazok a letöltött súlyok (nincs új asset, R4.2 nem érintett).
- **R3.5 Felület és dokumentáció:** az R1 nézetében a GPU-s MI-útvonal megjelenik; az ADR/gaps/hardware-parity frissül.

**Tesztek.**
- Numerikus egyezés a candle-CPU-val: Whisper kimeneti logitok relatív hibája ≤ 1e-3 f32-ben (küszöb a spike után pontosítva), a dekódolt szöveg **szóról szóra azonos** a teszthangon; Kokoro kimenet SNR ≥ 40 dB a candle-CPU hanghoz képest.
- Routing: nincs GPU (CPU-tartalék), kevés szabad VRAM (a következő út), csak AMD/Intel (a `burn-vulkan`), `allow_vendor_locked = false` (a `burn-cuda` kimarad, az MI így is fut), hamis `Backend` a hibainjektáláshoz.
- Ellenséges bemenet: üres hang, extrém hosszú hang (korlátos foglalás), sérült modellfájl (hiba, nem panic), félbeszakított futás.
- CI: lavapipe (Vulkan, CPU-n) a gyártófüggetlen út helyességére, nem sebességére.

**Mérés (referenciagép, RTX A4000).** Whisper valós idejű tényező (RTF) és Kokoro szintézisidő: candle-CPU (88 szál, és 8 szálra rögzítve), `burn-cuda`, `burn-vulkan`; ugyanaz a hanganyag, váltakozó sorrend, ≥ 6 futás, VRAM-csúcs. **Kapu (javaslat, D6):** a GPU-út legalább 3× gyorsabb a candle-CPU 8 magos futásánál, a transzkripció szóról szóra azonos, a VRAM-csúcs ≤ 2 GiB a `small`-méretű Whisperre (a mai alapmodell méretét a spike-ban ellenőrzöm). Intel/AMD GPU-n a `burn-vulkan` mérése elmarad (deferred sor).

**Függőségek.** Nincs kemény függés R1/R2-től; az R3.1 közös felület az R4 előfeltétele. A modellek a `cfa4-fetch`-en át jönnek (sha256 rögzítve).

**Kockázat.** A modellportolás a fő költség és a fő bizonytalanság: ezért a spike először. A Burn gyorsan fejlődik (API-törések), ezért a verziót rögzítem, és az első PR-ban a `Cargo.lock` mellett a verzió okát leírom.

**Becslés.** R3.0 8–12 h, R3.1 6–10 h, R3.2 22–32 h, R3.3 14–22 h, R3.4–R3.5 10–16 h: **60–92 h**, felkerekítve **60–100 h** a spike kimenetétől függően (ez a terv új becslése, az ADR nem adott).

---

## R4. Intel NPU OpenVINO-val (ADR 0004 4. fázis)

**Cél.** Intel NPU-s gépen a beszédfelismerés a lehető legnagyobb részben az NPU-n fusson (`openvino-npu`, az `ai` család első útja), CPU/GPU-tartalékkal; AMD NPU csak felismerés marad (ADR 3. döntés).

**Tények.**
- Az Intel NPU-meghajtó 1.38 hivatalosan támogatja az Ubuntu 26.04 LTS-t, a Linux 7.0 kernellel tesztelve (Meteor Lake, Arrow Lake, Lunar Lake, Panther Lake, Wildcat Lake) ([Phoronix](https://www.phoronix.com/news/Intel-Linux-NPU-Driver-1.38)). Az OpenVINO rendszerkövetelmény-oldala Ubuntu 26.04-et listáz, de az NPU-szakasz még a régebbi kiadásokat mutatja ([OpenVINO docs](https://docs.openvino.ai/system_requirements)), tehát az NPU+26.04 kombináció a gyártói dokumentációban még nem teljes.
- A Rust-kötés (`openvino` crate) licencét és futásidejű betöltési módját **nem találtam meg**; ellenőrizendő az R4.0-ban (GPL-3-kompatibilitás, R3.3; futásidejű dinamikus betöltés, hogy OpenVINO nélküli gépen a CFA4 ugyanúgy induljon).
- A `routing.toml`-ban az `openvino-npu` az `ai` család **első** útja; a katalógusban tervezett, gyártóhoz kötött (Intel). Az `ai.speech.whisper` sorrendjében még nincs benne.
- A referenciagépen nincs NPU; a CI-ben sincs.

**Megoldás.**
- **R4.0 Megvalósíthatósági jegyzet (4–8 h):** kötés, licenc, futásidejű betöltés; milyen modellformátum kell (OpenVINO IR vagy ONNX), és a Whisper melyik része fér az NPU-ra. Hipotézis: az NPU statikus alakot szeret, ezért a **Whisper kódoló** (rögzített 30 s-os ablak) megy az NPU-ra, a **dekódoló** (változó hosszú, KV-gyorsítótár) marad a GPU/CPU-n. A Kokoro NPU-ra **nem** kerül ebben a fázisban (D7).
- **R4.1 Eszközfelmérés bővítése:** a `cfa4-route` `/sys`-felmérése már ismeri az `accel*` eszközöket; ide jön az OpenVINO saját képességvizsgálata (`accepts`): elérhető-e az NPU-plugin, melyik meghajtóverzió.
- **R4.2 Háttér:** `openvino-npu` backend a Whisper kódolóra az R3.1 közös felületen át; a modell-átalakítás (Whisper → OpenVINO IR) **egyszeri, fejlesztői lépés**, nem a szerkesztő futásidejű része: az átalakított modell a többi modellel azonos módon, letöltéssel és rögzített sha256-tal jön (`cfa4-fetch`), a konvertáló szkript a repóban, a modell licence és forrása a `ATTRIBUTION.md`-ben/`licensing.md` átvett-kód nyilvántartásában (R3.1, R4.2). Az átalakítás eszköze Python lehet (szerkesztőfolyamaton kívüli fejlesztői eszköz, R5.4), ezt a tervbe írom, és az R4.0 jegyzetben megerősítem (D7).
- **R4.3 Tartalék és hibakezelés:** NPU-hiba/időtúllépés → `next_after` a következő útra; az NPU-s kódoló kimenete a tartalék (burn-vulkan/candle) kódolóval **ugyanarra a szövegre** vezet (küszöb: szóról szóra azonos a tesztanyagon).
- **R4.4 AMD NPU:** csak felismerés (már megvan a `/sys`-felmérésben), a Gyorsítók oldalon „felismerve, nem használt”; kód nem készül.
- **R4.5 Felület, dokumentáció, deferred sor, „kísérleti” jelölés.**

**Tesztek (NPU nélkül is futnak).**
- Az OpenVINO **CPU-eszköze** helyettesíti az NPU-t: ugyanaz a modell, ugyanaz a csővezeték, így a konverzió, a bemeneti előkészítés és a kimenet egyezése CI-ben is ellenőrizhető (ha az OpenVINO telepíthető a CI-ben; különben a teszt kihagyja magát, és sor kerül a deferred táblába).
- Routing: nincs OpenVINO (a lánc a következő útra lép), NPU jelen van/nincs, `allow_vendor_locked = false` (kimarad, az MI fut), hamis `Backend` hibainjektálással, sérült/hiányzó modell, túl hosszú bemenet (korlátos).
- Valós NPU-n (deferred sor): szóról szóra azonos transzkripció, RTF és energiahasználat az R3 CPU/GPU-útjához mérve.

**Mérés.** Referenciagépen csak a „nem árt” rész: OpenVINO/NPU nélkül a lánc és az MI-teljesítmény változatlan (R3 mérése ismételve, szóráson belül). Valós NPU-mérés elmarad.

**Függőségek.** **R3.1** (közös MI-futtató felület) és az R3 Whisper-szerkezete; R1 a megjelenítéshez. Tulajdonosi gép NPU-val (Intel Core Ultra) a valós ellenőrzéshez (D3).

**Kockázat.** Magas: hardver nélkül nem ellenőrizhető, a modell NPU-kompatibilitása (statikus alakok, támogatott műveletek) csak az R4.0-ban derül ki. Ha az R4.0 szerint a Whisper-kódoló nem fér az NPU-ra elfogadható hibával, megállok, és a tulajdonos dönt (R1.2); ez a fázis a legkönnyebben elhagyható anélkül, hogy a többi sérülne.

**Becslés.** R4.0 4–8 h, R4.1 3–5 h, R4.2 18–32 h, R4.3 5–9 h, R4.4–R4.5 6–12 h: **36–66 h**, felkerekítve **40–70 h**.

---

## III. Sorrend, függőségek, kapuk

```
R0 (mérés) → R1/a (nézet) → R1/b (beállítás) → R2 (VA-API kódolás) → R3 (Burn) → R4 (NPU)
                                                    └ függetlenek ┘      └── R3.1 előfeltétele R4-nek
```

| Fázis | PR-ok | Kapu a lezáráshoz |
|---|---|---|
| R0 | 1 (jegyzőkönyv, esetleg hibajavítás) | a három mérési pont teljesül, vagy javítás-PR |
| R1 | 2 | CI zöld; képernyőkép átnézve; `route.setPreference` tesztek |
| R2 | 3–4 (infrastruktúra+H.264; HEVC) | CI zöld hamis libva-val; deferred sor; „kísérleti” jelölés; NVENC/CPU-export változatlan |
| R3 | 4–5 (spike-jelentés; közös felület; Whisper; Kokoro) | spike go; numerikus egyezés; referenciagépes mérés a D6 kapuval |
| R4 | 3–4 (R4.0 jegyzet; backend; felület) | CI zöld OpenVINO-CPU-val vagy kihagyva+deferred sor; „kísérleti” jelölés |

Minden PR: egy téma (R1.6), új ág friss `main`-ből (R1.5), a leírásban `Munkamenet:` sor és a commitokban `Claude-Session:` (R1.9), kapuk: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, Pythonnál `ruff`/`mypy`/`pytest` (R6.1); kockázatos PR-on (coordination §2.9) CodeRabbit (R1.13). A kapukat a `cfa4-ci-runner` segéddel futtatom. 30-nál több nyitott PR esetén nem kezdek új témát a tulajdonos kifejezett kérése nélkül (R1.11).

A terv jóváhagyása után a fájl **változatlan tartalommal** a `docs/plans/CFA4-ACCEL-G5-REMAINING-001.md` helyre kerül (R1.14a), és onnan a gazda olvasztja a `main`-re.

---

## IV. Döntések (elfogadva 2026-12-11)

A tulajdonos a javasolt döntéseket mind elfogadta. A „Döntés” oszlop kötelező érvényű (R0.2), változtatásához tervmódosítás és jóváhagyás kell (R1.2).

| # | Kérdés | Döntés |
|---|---|---|
| D1 | Az R1 hatóköre: csak olvasó nézet, vagy a családonkénti eszközválasztás is (az IV/1 D3 az IV/2-re halasztotta)? | **Mindkettő, két külön PR** (R1/a, R1/b); az R1/a önmagában kiadható. |
| D2 | A „kísérleti” jelölés új katalógusmező és felületi jelvény legyen-e (az ADR 5. döntése szerint)? | **Igen**, az R1/a-ban, hogy az R2/R4 háttere csak egy sort adjon hozzá. |
| D3 | Ki végzi az R0 mérést, és van-e Intel/AMD GPU-s, illetve Intel NPU-s gép a tesztekhez? | A mérőszkriptet és a jegyzőkönyvet én készítem; a futtatást **a tulajdonos vagy az általa indított Remote Control munkamenet a referenciagépen** végzi. Ha van elérhető Intel/AMD/NPU-s gép, az R2 és R4 kockázata jelentősen csökken; ha nincs, marad a deferred tábla. |
| D4 | R2 hatóköre és küszöbei: H.264 először, HEVC utána; P-kép (B-kép nélkül) első körben; PSNR-küszöb (javaslat: ≥ 38 dB 1080p, legfeljebb 1,5 dB-lel a szoftveres kódoló mögött). Az FFmpeg 9 / GStreamer VA kódoló (ADR 3. fázis szövegének „kiegészítőként” része) benne van-e? | H.264 → HEVC; P-kép először, B-kép csak mérés után; a számok így. **Az FFmpeg/GStreamer-kódoló NEM része** ennek a tervnek: külön terv, mert az ADR „Szabályütközés az FFmpeg-háttérrel” pontja előbb tisztázást kér. |
| D5 | R2: a fejléceket (SPS/PPS/szelet) a `h264enc` saját íróival készítsük (csomagolt fejléc), vagy a meghajtóra bízzuk? | **Saját írók** (gyártófüggetlen, bájtra reprodukálható a teszt); ahol a meghajtó nem támogatja a csomagolt fejlécet, az út `Declined`. |
| D6 | R3 kapuja: az ADR „MI-küszöbök az RTX A1000-en” helyett az **RTX A4000** (számítókártya), és a küszöbök: GPU ≥ 3× gyorsabb a candle-CPU 8 magos futásánál, szóról szóra azonos transzkripció, Kokoro SNR ≥ 40 dB, VRAM ≤ 2 GiB (Whisper small)? | **Igen** a számokkal; a spike után pontosítom, és a pontosítás nem tervmódosítás, ha szigorúbb irányba megy. |
| D7 | R4: csak a Whisper-kódoló kerüljön NPU-ra (a Kokoro és a dekódoló nem), és a modell-átalakítás egyszeri fejlesztői lépés (Python, szerkesztőfolyamaton kívül, R5.4), az eredmény letöltött, sha256-tal rögzített modell? | **Igen.** |
| D8 | R3.1: hol éljen a közös MI-futtató felület: új L2 crate (`cfa4-ai-runtime`), vagy a `speech` és `tts` külön-külön? | **Új kis L2 crate**, hogy az R4 egyszer épüljön rá; a névnek a függetlenségi tiltólistát (`test_independence.py`) ellenőrzöm. |
| D9 | Ha az R3.0 spike elbukik: ONNX Runtime (az ADR 4. döntésének alternatívája) vagy az R3 elhagyása? | **A spike eredménye után kérdezek**, nem előre; a javaslatom akkor az ONNX Runtime. |

A D3 (mérőgép és tesztgépek) és a D9 (spike-bukás) nyitott feltétel, nem nyitott döntés: az R0 futtatásához a tulajdonos (vagy az általa indított Remote Control munkamenet) kell a referenciagépen, a D9 csak a spike bukása esetén lép életbe.

---

## V. Nem része

- Zero-copy dekódolt kép a wgpu-ba (VA-API → DMA-BUF): CFA4-GPU-INTEROP-001 hatóköre.
- FFmpeg 9 / GStreamer kódoló háttér (lásd D4).
- AMD NPU használata; AV1/VP9 hardveres kódolás; a G5 egyéb pontjai (effektek, külső videó I/O).
- A `filmcraft-accel` patch (elvetve, PATCH-REVIEW D1).

## VI. Összes becslés

| Fázis | Becslés |
|---|---|
| R0 | 4–8 h |
| R1 (a+b) | 18–27 h |
| R2 | 40–70 h |
| R3 | 60–100 h |
| R4 | 40–70 h |
| **Összesen** | **162–275 h** |

A becslések embernyi óra-nagyságrendek, nem ígéretek; a fizikai hardverhez kötött részek (R2, R4) határideje a tesztgép elérhetőségétől függ.
