# CFA4-GPU-INTEROP-001 – A dekódolt kép a GPU-n marad (NVDEC → wgpu/Vulkan)

**Verzió:** FINAL 1.1 (jóváhagyva 2026-11-29: N2, N5, N7 igazítva a megvalósításhoz; a FINAL 1.0 jóváhagyva 2026-11-28: „A tervet jóváhagyom, véglegesítsd és utűnna kezd el a tervnek megfelelő fejlesztést”; a VI. döntései: „VI. Döntendő kérdések javaslatok elfogadva”)
**Projekt:** CinemaFundArchitecture4 (CFA4)
**Előzmény:** [CFA4-NVDEC-CUARRAY-001](CFA4-NVDEC-CUARRAY-001.md) E2 (tulajdonos, 2026-11-28: „igen”) és
annak mérése ([`nvdec-cuarray-measure-20261128T212118Z.md`](../audit/nvdec-cuarray-measure-20261128T212118Z.md)):
a CUDA-tömbös kimenet bitre azonos, de a CPU-memóriába való visszamásolással 5–14 %-kal lassabb, ezért
kikapcsolva marad. A tulajdonos 2026-11-28-án kérte ezt a külön tervet („írd meg”).

---

## I. Cél

A hardveresen dekódolt kép **ne menjen át a CPU-memórián**, ha úgyis a GPU-s kompozitor (`cfa4-gpu`)
dolgozza fel: az NVDEC kimenete ugyanazon a GPU-n, GPU-n belüli másolással kerüljön a wgpu (Vulkan)
textúráiba. Minden más fogyasztó (CPU-renderer, export, scope-ok, bélyegképek) ugyanúgy megkapja a
képet, mint ma, és ahol az interop nem megy, minden a mai úton fut.

## II. Tények (2026-11-28)

| Téma | Megállapítás |
|------|--------------|
| Mai út | NVDEC → `cuvidMapVideoFrame` → `cuMemcpy2D` a CPU-memóriába (NV12 / P016) → biplanáris → planáris `Yuv8` / `Yuv16` (`platform::biplanar`) → GOP-gyorsítótár → `cfa4-gpu` `upload()` síkonként `R8Unorm` / 16 bites textúrába → kompozíció → visszaolvasás RGBA8-ként → `frame.render` (shm) → Qt6 GUI. Egy 2160p 10 bites kép így oda-vissza ~24 MB-ot mozgat a PCIe-n, plusz a CPU-s átrendezés. |
| Architektúra | `docs/architecture.md`: „Zero-copy (the surface straight to wgpu) is not done yet.” |
| wgpu 30 | `Features::VULKAN_EXTERNAL_MEMORY_FD` (bekapcsolja a `VK_KHR_external_memory_fd`-t), `VULKAN_EXTERNAL_MEMORY_DMA_BUF`; a HAL-szinten `Device::raw_device()` (ash), `texture_from_raw`, `texture_from_dmabuf_fd` (egysíkú). A wgpu-hal 30.0.1 forrásából ellenőrizve. |
| CUDA ↔ Vulkan | CUDA Driver API külső memória: `cuImportExternalMemory` (`OPAQUE_FD`), `cuExternalMemoryGetMappedBuffer` / `…MappedMipmappedArray`; szinkron: `cuImportExternalSemaphore` vagy egyszerű `cuStreamSynchronize`. Vulkan oldalon `VkExportMemoryAllocateInfo` + `vkGetMemoryFdKHR`. Az eszközök egyeztetése UUID-vel: `cuDeviceGetUuid` ↔ `VkPhysicalDeviceIDProperties.deviceUUID`. |
| Eszközválasztás | A CUDA ma a 0. eszközt veszi (`nvenc::device`); a `cfa4-gpu` `ExportRenderer` a wgpu alapértelmezett adapterét (`RequestAdapterOptions::default()`). A referenciagépen két NVIDIA kártya van (A1000 a kijelzőhöz, A4000 számításra), tehát **ma nem garantált, hogy a kettő ugyanaz a GPU** – ez az interop előfeltétele. |
| Rétegek | `unsafe` csak a `crates/platform`-ban (L5, ADR 0001); a `cfa4-gpu` (L3) `unsafe_code = "forbid"`. A `platform` függhet a `cfa4-gpu`-tól, fordítva nem. A `cfa4-frame` (L1) nem függhet a wgpu-tól. |
| Képábrázolás | `VideoFrame.data: PixelData` ma csak CPU-memóriás változatokat ismer (`Yuv8`, `Yuv16`, `Rgba8`, …); a GOP-gyorsítótár bájtkerettel dolgozik. |
| VA-API | A CFA4 VA-API-dekódere (`crates/platform/src/vaapi`) ma szintén visszamásol. A `vaExportSurfaceHandle` DRM PRIME DMA-BUF-ot ad, ami a wgpu `texture_from_dmabuf_fd`-jével importálható – ez a gyártófüggetlen párja. A referenciagépen nincs Intel/AMD GPU, így ezt ott fizikailag nem lehet mérni. |

## III. Megoldási változatok (G2)

| Változat | Mit jelent | Megítélés |
|----------|------------|-----------|
| **B1 (javaslat)** | A Vulkan oldal (wgpu eszköze) exportálható **puffert** foglal képenként (NV12 / P016 elrendezés), a CUDA importálja (`cuExternalMemoryGetMappedBuffer`), és a `cuvidMapVideoFrame` után egy GPU-n belüli `cuMemcpy2D` (eszköz → eszköz) tölti. A `cfa4-gpu` a pufferből olvas (puffer → textúra másolás vagy közvetlen tárolópuffer-olvasás a shaderben). | Egy GPU-n belüli másolás marad (a PCIe-forgalom és a CPU-munka eltűnik). Nincs csempézési/elrendezési kockázat, a pitch-elt dekóderút változatlan. |
| B2 | A dekóder közvetlenül Vulkan-ból importált CUDA-tömbökbe ír (a CUARRAY-001 opaque kimenete + `cuExternalMemoryGetMappedMipmappedArray`). | Valódi nulla másolás, de **nem tudni**, hogy a meghajtó elfogadja-e a dekóderfelületnek szükséges `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE` jelzőt importált memórián; a Vulkan-kép elrendezése is egyeztetendő. M0-ban csak próba, a fejlesztés a B1-en. |

## IV. Követelmények

| # | Követelmény | Ellenőrzés |
|---|-------------|------------|
| N1 | **Soha nem omlik össze** (AGENTS.md §0): ha az interop bármely lépése nem megy (nincs `VULKAN_EXTERNAL_MEMORY_FD`, eltér a UUID, import-, foglalás- vagy szinkronhiba), a mai út fut, naplóbejegyzéssel; meghajtópánik a kompozitor indításakor továbbra is CPU-ra vált. | Egységtesztek a döntési logikára; hibainjektálás a hiányzó képességekre. |
| N2 | **Ugyanaz a GPU:** az interop csak akkor indul, ha a wgpu adapter és a CUDA-eszköz UUID-je egyezik. Az adapterválasztás a CUDA-eszközhöz igazodik (a referenciagépen az A4000), ha az hardveres adapter. | Teszt UUID-egyeztetésre; a `perf.stats` `decode.hardware.gpuInterop.devices` mutatja a CUDA-eszköz és a wgpu-adapter UUID-jét és nevét (új, a kódban még hiányzik). |
| N3 | **Bitazonos kép:** a `frame.render` (GPU-s kompozitor) kimenete az interop úton bájtra egyezik a mai GPU-s úttal ugyanarra a sorozatra és időre (H.264 8 bit, HEVC Main 10, 1080p és 2160p, effekttel és anélkül). A biplanáris (NV12 / P016) mintavételezés a shaderben ugyanazokat a kódértékeket adja, mint a mostani planáris textúrák. | Teszt a referenciagépen (CI-ben nincs NVIDIA GPU → halasztott fizikai teszt), és GPU-független egységteszt a mintavételezésre szoftveres adapteren (lavapipe) CPU-n előállított NV12-pufferrel. |
| N4 | **A CPU-s fogyasztók változatlanok:** a GPU-n tartott kép CPU-memóriás változatot ad, amikor CPU-s fogyasztó kéri (export, CPU-renderer, scope-ok, bélyegképek, `alpha: true`), bitre ugyanazt, mint ma. | Meglévő tesztek változatlanul zöldek; új teszt a lusta letöltésre. |
| N5 | **GPU-memóriakeret:** a GPU-n tartott képek memóriáját a `SlotPool` korlátozza: rögzített számú rés (2–64), dekóderenként legfeljebb 512 MiB; a gyorsítótárak a GPU-s képet a GPU-memóriájával terhelik (`VideoFrame::cache_bytes`). Betelt készletnél a dekóder a host-úton ad képet. Állítható keret a mérés (M5) után, ha kell. Az dekóderfelületek száma (≤ 32) nem változik. | Teszt a keretre; mérés a referenciagépen (A4000, 16 GB). |
| N6 | **Mérés** a referenciagépen: `frame.render` képsebesség és késleltetés, CPU-idő, GPU-memória, a két úton (mai GPU-s út vs. interop), váltakozó sorrendben, 1080p és 2160p, H.264 és HEVC 10 bit; a lejátszás (Qt6 GUI) eldobott képei. Szkript a `measure-nvdec-cuarray.sh` mintájára. | Jelentés a `docs/audit/` alatt; ha kimarad, sor a `deferred-physical-tests.md`-ben. |
| N7 | **Látható és vezérelhető:** beállítás (`playback.gpuInterop`, a Qt6 GUI Decoding & Encoding oldalán, automation id-val), `perf.stats` `decode.hardware.gpuInterop` (`enabled`, `frames`, `fallbacks`, és az N2 szerinti `devices`), `bench-decode`-kimenet (az interop-számlálókkal); `CFA4_GPU_INTEROP=0/1` hibakereséshez. Fordítás mind a 32 kész nyelvre. | Parancs-, beállítás- és GUI-teszt. |
| N8 | **Rétegek és `unsafe`:** minden `unsafe` (CUDA külső memória, ash/wgpu-hal hívások) a `crates/platform`-ban; a `cfa4-gpu` biztonságos API-t kap (megosztott eszköz, „GPU-n lévő NV12/P016 forrás” réteg); a `cfa4-frame` csak egy wgpu-mentes, átlátszatlan változatot kap (trait object letöltő függvénnyel). `cargo xtask layers` zöld. | CI-kapuk. |
| N9 | **Clean-room:** forrás az NVIDIA (CUDA Driver API, Video Codec SDK) és a Khronos (Vulkan) nyilvános dokumentációja, valamint a wgpu (MIT/Apache-2.0) API-ja; FFmpeg-kódot nem másolunk. | Átnézés a PR-ban. |

## V. Fázisok

| Fázis | Tartalom |
|-------|----------|
| M0 | Megvalósíthatósági próba a referenciagépen egy `cfa4-cli` alparanccsal (`gpu-interop-probe`): UUID-egyeztetés, `VULKAN_EXTERNAL_MEMORY_FD` megléte, egy exportált puffer importja CUDA-ba, egy dekódolt kép eszköz → eszköz másolása és visszaellenőrzése; B2-próba (importált tömb a dekódernek). Jelentés a `docs/audit/` alatt. **Ha a B1 nem megy, a munka itt megáll, és visszajövök döntésért.** |
| M1 | Eszközegyeztetés (N2): a `cfa4-gpu` megosztott eszköze a CUDA-eszközhöz igazítva; önmagában is hasznos (ma nem biztos, hogy a kompozitor az A4000-en fut). |
| M2 | Képábrázolás (N4, N5, N8): a `PixelData` GPU-s változata lusta letöltéssel; a GOP-gyorsítótár GPU-kerete; a `cfa4-gpu` biplanáris mintavételezése (N3 szoftveres adapteren tesztelve). |
| M3 | Interop (N1, N3): exportált pufferek, CUDA-import, eszköz → eszköz másolás, szinkron (először `cuStreamSynchronize`, külső szemafor csak ha a mérés szerint kell); a `HybridDecoder` GPU-s képet ad, ha a kép a GPU-s kompozitorhoz megy. |
| M4 | Beállítás, lekérdezés, Qt6 GUI, fordítások, dokumentáció (N7): `crates/platform` és `crates/gpu` README, `docs/architecture.md` (a „not done yet” mondat), `docs/settings-menu.md`. Alapérték a mérésig: **ki**. |
| M5 | Mérőszkript és mérés (N6) → döntés az alapértékről (G4). |

## VI. Döntendő kérdések

| # | Kérdés | Javaslat | Döntés |
|---|--------|----------|--------|
| G1 | Hogyan jelenjen meg a GPU-n lévő kép? | **A `PixelData` új, átlátszatlan GPU-s változata** lusta letöltéssel, így minden CPU-s fogyasztó automatikusan CPU-memóriás képet kap (N4); a másik lehetőség, egy külön csatorna csak a kompozitornak, kevesebb belenyúlással jár, de a GOP-gyorsítótárat és a lejátszás-előtöltést nem tudná kihasználni. | **új `PixelData`-változat, lusta letöltéssel** (tulajdonos, 2026-11-28) |
| G2 | Melyik megoldás? (III.) | **B1** (exportált puffer, GPU-n belüli másolás); B2 csak M0-próba | **B1** (tulajdonos, 2026-11-28) |
| G3 | Gyártófüggetlenség: a VA-API (Intel/AMD) DMA-BUF párja ebben a tervben készüljön, vagy külön? | **Külön terv**, de a GPU-s képábrázolás (G1) és a `cfa4-gpu` biplanáris rétege már gyártófüggetlen. Az AGENTS.md szabályát a mai út (CPU-memórián át) mint tartalék teljesíti, és a VA-API-párt a referenciagépen nem lehetne fizikailag mérni (nincs Intel/AMD GPU). Ha a tulajdonos most kéri, M3 után külön fázisként kerül be, halasztott fizikai teszttel. | **külön terv** (tulajdonos, 2026-11-28) |
| G4 | Az alapérték a mérés után? | A CUARRAY-001 E2 mintájára: **be**, ha az N3 bitazonos és az N6 szerint gyorsabb (képsebesség vagy kevesebb CPU-idő azonos sebességnél); különben ki marad, és a jelentés rögzíti. | **be, ha bitazonos és gyorsabb; különben ki** (tulajdonos, 2026-11-28) |
| G5 | A CUARRAY-001 CUDA-tömbös kimenete maradjon a kódban (kikapcsolva)? | **Igen**: a B2-próba erre épül; ha a B2 nem megy, egy későbbi takarítás döntheti el az eltávolítását. | **igen** (tulajdonos, 2026-11-28) |

## VII. PR-bontás

| PR | Tartalom | CodeRabbit (§2.9) |
|----|----------|-------------------|
| P0 | Ez a terv (a jóváhagyott, végleges változat) | nem |
| P1 | M0 próba-alparancs és jelentés | igen (platform/FFI) |
| P2 | M1 eszközegyeztetés | igen |
| P3 | M2 képábrázolás és biplanáris mintavételezés | igen |
| P4 | M3 interop | igen (platform/FFI) |
| P5 | M4 beállítás, GUI, dokumentáció + M5 mérőszkript | igen |

A mérés (M5) a tulajdonos referenciagépén fut; a jelentés után külön lépés dönt az alapértékről (G4).

**Megvalósítás (2026-11-28).** P1 (M0): `crates/platform/src/interop/` (Vulkan: eszköz-UUID,
exportálható wgpu-puffer; CUDA: import, eszköz → eszköz másolás), a `cfa4-cli gpu-interop-probe`
alparancs és a `scripts/dev/probe-gpu-interop.sh` szkript a referenciagéphez. A próba a megosztott
pufferben 256 bájtra igazított sorokat használ (a wgpu puffer → textúra másolásának feltétele), és a
B1 mellett a B2 tömb-leképezését is kipróbálja.

**M0 eredménye (2026-11-29,** [jelentés](../audit/gpu-interop-probe-20261129T060351Z.md)**):** a referenciagépen
(A4000, meghajtó 615.71.09) a B1 mind a négy fájlon működik, 8/8 kép bitre azonos; a GPU-n belüli
másolás képenként 0,03–0,13 ms a mai visszaolvasás 1,2–8,0 ms-ával szemben. A B2 tömb-leképezését a
meghajtó elfogadja. A munka folytatódik.

P2 (M1): `cfa4_gpu::register_adapter_selector` / `shared_adapter`; a `cfa4-cli` a
`cfa4_platform::nvdec_gpu_adapter`-t regisztrálja (a CUDA 0. eszközének UUID-jével egyező Vulkan-adapter),
így a GPU-s kompozitor (az export és a Qt-monitorok Program-képe) azon a GPU-n fut, amelyiken az NVDEC
dekódol; tartalék az eddigi alapértelmezett adapter. Az eszköz ott, ahol az adapter tudja, a
`VULKAN_EXTERNAL_MEMORY_FD`-vel nyílik.

P3 (M2): `cfa4_frame::PixelData::Gpu` (`cfa4_frame::gpu`: a `GpuPicture` trait, `GpuFrame` a host-másolattal,
amely első használatkor egyszer töltődik le) és `VideoFrame::host()`, amely soha nem ad GPU-s képet (sikertelen
letöltésnél fekete, naplózva). Minden CPU-s fogyasztó a host-másolaton dolgozik; ahol a fordító nem kényszerítette
(joker-ágak, `matches!`), a helyeket átnéztem: LCEVC-alap, MPEG-TS-próba, színkezelés, CPU-renderer. A
`cfa4_frame::biplanar` (a dekóderek NV12/P010 → planáris átalakítása) a `cfa4-platform`-ból a `cfa4-frame`-be
költözött, hogy a letöltés ugyanazt az átalakítást használja. `cfa4_gpu::shared`: `SharedBiplanar` (a kép a
kompozitor eszközén lévő wgpu-pufferben, `lease`-szel a dekóder oldali erőforrásokhoz), letöltés wgpu-visszaolvasással,
és `Unpacker`: puffer → átmeneti textúra másolás, majd egy menet, amely a krómát szétválasztja és a 10 bites kódokat
`kód / 2^bit` félpontos értékké alakítja – így a textúrák bitre azonosak a host-másolat planáris feltöltésével
(teszt lavapipe-on 8 és 10 biten, nagyított, eltolt rétegen; a tiszta-apertúra vágás is a GPU-n marad). N5: a
gyorsítótárak egy GPU-s képet a GPU-memóriájával terhelnek (`VideoFrame::cache_bytes`, a letöltéstől függetlenül
állandó); a GPU-memória külön felső korlátja az M3 pufferkészlete (rögzített számú rés, betelve a dekóder a host-úton ad képet).

P4 (M3): `cfa4_platform::interop::pool::SlotPool` – a kompozitor megosztott eszközén (`cfa4_gpu::shared_device`,
csak hardveres adapter és a CUDA 0. eszközének UUID-je) rögzített számú exportált puffer, mindegyik egyszer
importálva a CUDA-ba; dekóderenként legfeljebb 512 MiB (2–64 rés). Bekapcsolt állapotban
(`cfa4_codecs::hw::gpu_interop_wanted`: kapcsoló, különben `CFA4_GPU_INTEROP=1`; alapból ki) az NVDEC a leképezett
képet eszköz → eszköz egy szabad résbe másolja, `cuCtxSynchronize` után `SharedBiplanar` keretként adja ki; a
visszaadott rés csak a kompozitor olvasásai utáni sor-beküldés után íródik újra. Ha nincs szabad rés, más a GPU,
CUDA-tömbös kimenet fut, vagy hiba van, a kép a mai úton jön (`gpu_interop_counts`). A kompozitor eszközének
megnyitása előtt nem dől el semmi, később újra próbálja.

P5 (M4, M5): beállítás `playback.gpuInterop` („Keep decoded pictures on the GPU (NVIDIA, GPU rendering)”, a Qt6 GUI
Media & Playback ▸ Decoding & Encoding oldalán, automation id `settings.playback.gpuInterop`, alapból ki) magyarázó
megjegyzéssel, fordítás mind a 32 kész nyelvre; `perf.stats` `decode.hardware.gpuInterop` (`enabled`, `frames`,
`fallbacks`). A `CFA4_GPU_INTEROP=1` csak beállítást nem alkalmazó folyamatokban (pl. `bench-decode`) dönt; a munkamenet
a beállítást alkalmazza. `scripts/dev/measure-gpu-interop.sh`: N3 (PNG-export bájtra azonos a két módban, a futás a
várt úton) és N6 (H.264/NVENC export, váltakozó sorrend). A G4 döntés a jelentés után.



**1.1 változás (2026-11-29, jóváhagyva).** Az N2, N5 és N7 a megvalósításhoz igazítva (a `perf.stats` mezői `enabled, frames, fallbacks`; fix 512 MiB-os rés-keret, beállítás nélkül). Kódban még teendő: a `devices` mező (N2), a `bench-decode` interop-sora, `crates/gpu` README, sor a `codec-parity.md`-be és az ADR 0003-ba (a CUARRAY-001 M3 szerint).
