# CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001 – optimalizált terv a `main` jelenlegi állapotához – VÉGLEGES 1.1

> **Kanonikus: CFA4-Plans** (`CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001.md` a tároló gyökerében, 1.3 VÉGLEGES, CFA4-Plans PR #47). Ez a példány másolat (R1.14); az érvényes tartalom a CFA4-Plansban van. Törlése csak István jóváhagyásával.

> **Állapot:** JÓVÁHAGYVA (István, 2026-12-12 03:50, Europe/Budapest: „jóváhagyom véglegesítsd és mehet”), VÉGLEGES 1.0. Az §5 D1–D6 javaslatai a döntések. A jóváhagyott, változatlan tartalom kerül a `main`-re (R1.14a); a gazda olvasztja be (R1.7). **Kód nem módosult.**
> **1.1 (2026-12-19):** a G4 és G5 csak-dokumentum előtanulmányai (§7, §8) a GPU-mérések elé kerültek (István, 2026-12-18, döntéskártya „Igen, csak dokumentumok”; 2026-12-19: „jóváhagyom véglegesítsd mehet”). A kapuk többi része, a G2/G3 és minden kód- vagy mérési lépés változatlanul a GPU-s méréseken áll.
> **Dátum:** 2026-12-11 · **Kérte:** István · **Alap:** `CFA4-editor` `main` @ `a2385623` (2026-12-08), `CFA4-AI_modules` `main` @ `f03b2b21`.
> Fejlesztést ez a dokumentum **nem** engedélyez: minden fázis külön tulajdonosi engedélyt kér (coordination §2.10).

## 0. Az olvasatom (kérlek, ezt javítsd, ha tévedek)

A repókban **nincs** `CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001` nevű terv (a `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-1.0` testvére sincs NVIDIA-ra). Ezért „a terv” alatt azt a tervcsaládot értem, amely ténylegesen NVIDIA-technológiát vezet be a CFA4-be, és ezt **egyetlen, rendezett fázisrenddé** fogtam össze:

`NVENC-131-002` (jóváhagyva 2026-11-28) · `NVDEC-CUARRAY-001` · `GPU-INTEROP-001` · `ACCEL-G5-IV1-001` / `ACCEL-G5-PATCH-REVIEW-001` · `FFMPEG-9.1-001` F2f/F2k · `ADAPTIVE-CAPABILITY-001` (NVML) · `DEV-NVIDIA-SKILLEVALUATOR-001` (AI_modules).

Ha te ennél szűkebb vagy másik tervre gondoltál (pl. egy új, még nem leírt NVIDIA-terv: NIM, TensorRT, Maxine…), szólj; ennek a váznak a kapui és szabályai akkor is használhatók.

## 1. Mi van ténylegesen a `main`-ben (ellenőrizve a repókból)

| Terület | Állapot | Bizonyíték |
|---|---|---|
| NVDEC H.264/HEVC (Main/Main10), saját kötés | **kész**, CPU-ra másol vissza | `crates/platform/src/nvdec`, `docs/hardware-parity.md` |
| NVENC H.264 / HEVC Main / Main10 HDR | **kész** | `hardware-parity.md` (48,9 dB / 71,1 dB, RTX 5060) |
| NVENC 13.1 **(a)** lépés: UHQ, lookahead, egyirányú B, `export.hardwareCaps`, Qt6 sorok | **beolvasztva** (`c8e0838b`, `d4b59f21`); csak **elrendezés-tesztelt**, valódi GPU-s munkamenet még nem futott | `hardware-parity.md`; a #83 issue **még nyitva** (valószínűleg elavult, lásd D3) |
| NVENC 13.1 **(b)**: hierarchikus B, temporal filter (`frameIntervalP ≥ 5`) | **nincs** | terv §3 B döntés |
| NVDEC CUDA Array (opaque kimenet) | **kész, de alapból KI**: bitazonos, de 5–14 %-kal **lassabb** | `docs/audit/nvdec-cuarray-measure-20261128T212118Z.md` |
| GPU-interop (NVDEC→wgpu, B1), P0–P5 | **kész, alapérték KI** (`playback.gpuInterop`); M0 próba: B1 bitazonos, eszközön belüli másolás 0,029 ms vs. 1,225 ms; B2 leképezés elfogadva | `docs/audit/gpu-interop-probe-20261129T060351Z.md` |
| Kompozitor adaptere a routeren át, szoftveres adapteren CPU-export (#632) | **beolvasztva** (`47bcf8d9`) | ACCEL-G5-IV1 |
| Eszközegyeztetés (UUID, A4000 vs. A1000) | **kész** (M1) | interop-jelentés, `reference-machine.md` |
| Mérések: interop **N3 (bitazonos export) és N6 (sebesség)** | **NYITOTT** | `deferred-physical-tests.md`, 2026-11-29 sor |
| CUARRAY N3/N4 sorai | a jelentés kész, de a halasztott-lista két ismétlődő sora még „nyitott” (kettős sor) | `deferred-physical-tests.md` 17–18. és 21–22. sor |
| AV1 hardveres kódolás (#1830), H.264 High10/4:2:2 és MV-HEVC (#1832), CUarray-felületek (#1833), NVDEC-statisztika (#1834) | **csak említve**, tervük nincs | NVENC-131-002 §6 |
| F2k NVIDIA optikai folyam | **NEM** döntve (nincs gyártófüggetlen pár) | `ffmpeg-f2-dontesi-anyag-2026-12-08.md` |
| Gyártófüggetlen pár a GPU-interophoz (VA-API DMA-BUF → wgpu) | **nincs terv**; a referenciagépen nincs Intel/AMD GPU | GPU-INTEROP G3: „külön terv” |
| AI/NVIDIA: Parakeet v3 felirat-időzítés, NVML-olvasó (ACS-3), SkillEvaluator D0/D1 | **kész** (AI_modules PR-ok #35, #44; D0/D1 beolvasztva) | AI_modules PR-ok |
| SkillEvaluator D2–D5 | terv jóváhagyva (FINAL 1.2), **kód nincs** | AI_modules `docs/plans/…FINAL-1.2-terv.md` |

A referenciagép: RTX A1000 (kijelző) + RTX A4000 (számítás), meghajtó 615.71.09, nyílt kernelmodul. **Nincs AMD/Intel GPU**, ezért a gyártófüggetlen párok fizikailag nem mérhetők (AGENTS R5.3 továbbra is kötelez).

## 2. Mi változik a tervben és miért

1. **Egy fázisrend egy helyen.** A jelenlegi anyag hat külön tervben szétszórt; az ütközéseket (pl. CUARRAY „gyorsít” vs. mért lassulás) a mért állapot szerint feloldom.
2. **A kész szeletek lezárása.** NVENC (a), CUARRAY, interop P0–P5, G5-IV1 **kész**: új fejlesztés nem kell rájuk, csak a hiányzó mérések (lásd 3. G1).
3. **Mérés előbb, fejlesztés utána (VISION 5. alapelv).** Az NVENC (b) és minden további NVIDIA-fejlesztés a **még nem futott GPU-s méréseknek** (NVENC (a) valódi munkamenet, interop N3/N6) van alávetve. Eddig a „kész” állítás csak elrendezés-tesztet jelent.
4. **A CUARRAY nem fejlődik tovább önmagában.** A mérés szerint lassabb; a javasolt út: marad kikapcsolva, a B2 (importált tömb a dekódernek) csak az interop N6 eredménye után kapjon új döntést. A #1833 (CUarray-felületek) ezért **később**, nem most.
5. **Gyártófüggetlenség mint kapu.** Az interop alapértékét **nem** kapcsoljuk be addig, amíg a router a CPU-memórián át futó tartalék útját és a VA-API DMA-BUF-pár tervét nem rögzítette (R5.3). A VA-API-pár külön, kis terv (G5), a mérése AMD/Intel gép nélkül a halasztott fizikai tesztekbe kerül (R1.15).
6. **Új szeletek csak igény szerint.** AV1-hardverkódolás (#1830) és H.264 High10/4:2:2 (#1832, ez a gaps.md G3 hiány) értékes, de nagy `unsafe`-ABI-munka a `crates/platform`-ban; külön előtanulmány (F0) után, nem most.
7. **F2k (optikai folyam) marad „NEM”**; az NVIDIA-specifikus AI-utak (CUDA/TensorRT) csak CPU/Vulkan-párral (ADR 0006 minimumgép: Ampere 12 GB).
8. **AI_modules oldal:** az NVIDIA-modellek (Parakeet stb.) és a SkillEvaluator D2–D5 külön tervükön maradnak; ebben a tervben csak a közös erőforrás-kapu (NVML/ACS) hivatkozott, új rendszer nem készül.

## 3. Fázisrend és kapuk

| Kapu | Tartalom | Belépés | Kilépés (bizonyíték, nem állítás) |
|---|---|---|---|
| **G0** | Terv-alap: ez a terv jóváhagyva és a `docs/plans/` alatt a `main`-ben; a #83 és a kettős halasztott-sor rendezése | tulajdonosi jóváhagyás | a halasztott-lista egyetlen sora/tétel; #83 lezárva vagy indokolva |
| **G1** | **Valódi GPU-s mérések** (referenciagép, A4000): (i) NVENC (a) munkamenet: UHQ/lookahead/uni-B kódolás lefut, PSNR/méret a régi úthoz; (ii) interop N3 bitazonos export, N6 sebesség; jelentés a `docs/audit/` alatt | G0; a gép elérhető | három jelentés; ha elmarad: sor a `deferred-physical-tests.md`-ben |
| **G2** | **Döntés az interop alapértékéről** (be/ki) a G1 mérése alapján; B2 (importált tömb) igen/nem | G1 | tulajdonosi döntés + egy kis, külön PR a beállításra |
| **G3** | **NVENC 13.1 (b)**: hierarchikus B + temporal filter; `bframes` darabszám, késleltetés/ctts/hang-szinkron tesztek | G1(i) zöld | az NVENC-131-002 §3 szerinti tesztek; CodeRabbit-review kötelező (`crates/platform`) |
| **G4** | **VA-API DMA-BUF-pár** (az előtanulmány §7, 1.1-től előrehozva; a fejlesztés G2 után) a GPU-interophoz (gyártófüggetlen) – külön, kis terv | G2 | terv jóváhagyva; fizikai mérés halasztva (nincs AMD/Intel gép) |
| **G5** | **Előtanulmány (F0, csak dokumentum; §8, 1.1-től előrehozva):** AV1 NVENC (#1830), H.264 High10/4:2:2 és MV-HEVC (#1832), NVDEC-statisztika (#1834) | G3 | egy-egy 0.1 terv, igen/nem döntéssel, becsléssel |
| **G6** | AI-oldal: SkillEvaluator D2–D5 és NVIDIA-modellek a saját tervük szerint, az ACS/NVML kapuval | AI_modules saját engedélyei | nem része e terv fejlesztésének |
| – | F2k optikai folyam, CUARRAY mint alapérték, NVIDIA-only funkció | – | **nincs scope** (R5.3) |

Sorrend: G0 → G1 → G2 → (G3 ∥ G4) → G5. Egyszerre legfeljebb 2 nyitott PR; minden kész PR „Ready for review”, a beolvasztandókról „Gazda: …” issue nyílik (coordination §3a).

## 4. Szabályok, amelyek minden fázisra kötelezők

Never crash (R2): meghajtó-, CUDA- vagy FFI-hiba soha nem állítja le az alkalmazást, a tartalék út fut, naplóval · `unsafe` csak a `crates/platform`-ban, `// SAFETY:` · minden szám hostile (R2.4) · nincs NVIDIA-only funkció (R5.3) · minden hardveres út mögött CPU-tartalék · Qt6-felület csak `python/cfa4_qt`-ban, automation-id-vel, fordítással az `i18n/*.tsv`-be (R5.7, R5.8) · FFmpeg csak a `cfa4-route`-on át (R5.2) · clean-room: csak az NVIDIA nyilvános dokumentációja és MIT-fejlécek (nv-codec-headers), FFmpeg-kódot nem másolunk · regressziókapu: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, teljes validáció (`cfa4-full-validation`) a PR fején, szűretlen napló bizonyítékként (R6.3).

## 5. Döntések (elfogadva: a Javaslat oszlop a döntés)

| # | Kérdés | Javaslatom |
|---|---|---|
| D1 | Jó-e az olvasatom a 0. pont szerint (a meglévő NVIDIA-tervek egy fázisrendbe fogása)? | Igen; ha új terv kell (pl. NIM/TensorRT), az külön 0.1 |
| D2 | A G1 (valódi GPU-s mérések) legyen az első lépés, és minden további NVIDIA-fejlesztés ettől függjön? | Igen |
| D3 | A nyitott #83 issue (NVENC (a) lépés) lezárható, mivel a munka beolvasztva (#310, `c8e0838b`)? | Igen, a G1(i) mérés után, a mérési jelentésre hivatkozva |
| D4 | A CUDA Array marad kikapcsolva, és a #1833 később? | Igen |
| D5 | Az interop alapértéke marad „ki” a G2 döntésig? | Igen |
| D6 | AV1-hardverkódolás és H.264 High10/4:2:2: előtanulmány (G5), nem fejlesztés? | Igen |

## 6. Amit nem tudtam ellenőrizni

- A régi tároló #1830–#1834 issue-i nem érhetők el ebből a környezetből; a leírásuk az NVENC-131-002 §6 egy mondatából való.
- Nem futtattam GPU-s tesztet (a felhő-konténerben nincs NVIDIA GPU); az állapot a repóban lévő jelentésekből és a kódból következik.
- A #83 issue tényleges állapotát a GitHubon láttam (nyitott), de a miértjét nem.

## 7. G4 előtanulmány: VA-API DMA-BUF-pár a GPU-interophoz (csak dokumentum, 1.1)

**Cél.** Az NVDEC→wgpu interop (GPU-INTEROP-001) gyártófüggetlen párja: a VA-API-val (Intel/AMD) dekódolt kép se menjen át a CPU-memórián, ha úgyis a GPU-s kompozitor dolgozza fel (R5.3).

**Ténylegesen a `main`-ben (ellenőrizve a kódból):** a VA-API-dekóder (`crates/platform/src/vaapi`) ma `vaGetImage`-dzsel a CPU-memóriába másol vissza (`va.rs`); `vaExportSurfaceHandle` kötés és DMA-BUF-import a `crates/`-ban nincs. A GPU-s képábrázolás (`PixelData::Gpu`, `SlotPool`, a `cfa4-gpu` biplanáris mintavételezése) a GPU-INTEROP P3–P5-ből megvan, és gyártófüggetlen.

**Változatok.**

| Változat | Mit jelent | Megítélés |
|---|---|---|
| **V1 (javaslat)** | `vaExportSurfaceHandle` (DRM PRIME 2) → DMA-BUF fd-k → a wgpu Vulkan-eszközén importálás (`VULKAN_EXTERNAL_MEMORY_DMA_BUF`), a kép a meglévő `PixelData::Gpu` rétegen át a kompozitorba | a legkisebb új felület; a Qt6/CPU-s fogyasztók a lusta letöltést kapják (N4) |
| V2 | VA-API → Vulkan Video közvetlenül | nagyobb, a wgpu nem ad rá biztonságos API-t; nem javasolt most |
| V3 | nincs gyártófüggetlen pár, az interop csak NVIDIA marad | R5.3 szerint az alapértékként nem kapcsolható be |

**Kapuk és korlátok.** (1) A fejlesztés a G2 döntése után indul (az interop alapértéke és a B2 sorsa). (2) A referenciagépen nincs Intel/AMD GPU: az import fizikailag nem mérhető, a bitazonosság csak szoftveres adapteren és unit-teszttel igazolható; a fizikai mérés sora a `deferred-physical-tests.md`-be kerül (R1.15). (3) Új `unsafe` (libva, Vulkan külső memória) csak a `crates/platform`-ban, `// SAFETY:` megjegyzéssel, CodeRabbit-review kötelező. (4) Bármely hiba esetén a mai CPU-s út fut, naplóval (never crash).

**Becslés:** kb. 14–20 ügynökóra (kötés + import + teszt + dokumentáció), mérés nélkül.

## 8. G5 előtanulmány: AV1 NVENC, H.264 High10/4:2:2 és MV-HEVC, NVDEC-statisztika (csak dokumentum, 1.1)

**Állapot a `main`-ben:** az NVENC `Params.bframes` már darabszám, a `Caps.max_bframes` képesség is megvan; a `Config.bframes` viszont még `bool` (`nvenc/mod.rs`), ezért a G3 (hierarchikus B, `frameIntervalP ≥ 5`) a `Config` változtatását igényli. Saját szoftveres AV1-kódoló van az exportban (SCE-001 audit); hardveres AV1-kódoló nincs. A H.264 10 bit/4:2:2 dekódolás elutasítva (hardware-parity, gaps G3).

| Pont | Mi lenne | Javaslat | Kockázat |
|---|---|---|---|
| **A. AV1 NVENC (#1830)** | NVENC AV1 a `crates/platform/src/nvenc`-ben, a Codec bővítésével | **KÉSŐBB**, a G3 után; csak ha a mért sebességelőny a szoftveres AV1-hez képest igazolt (R5.5); AMD/Intel-pár (VA-API AV1) nélkül nem alapérték | közepes (ABI) |
| **B. H.264 High10 / 4:2:2 és MV-HEVC (#1832)** | NVDEC-képesség (`cuvidGetDecoderCaps`) szerinti 10 bit/4:2:2 dekódolás, kódolás csak ahol a GPU tudja | **IGEN, előbb képességfelmérés** (csak a kártya jelzése, nincs kódváltozás); a G3 gap szoftveres fallbackja külön döntés | közepes; Blackwell-függő, a referenciagépen (Ampere) nem mérhető |
| **C. NVDEC-statisztika (#1834)** | az NVDEC-számlálók (hardveres/szoftveres kép, elutasítás) a `perf.stats`-ban | **IGEN**, kicsi, GPU nélkül tesztelhető; a meglévő `bench-decode` számlálókra épül | alacsony |
| **D. CUarray-felületek (#1833)** | marad kikapcsolva (D4) | **NEM MOST**, az interop N6 után | – |

**Sorrend, ha jóváhagyod:** C (kicsi, mérés nélkül) → B felmérése → A. Mindegyik külön engedélyt kér; ez a fejezet nem implementációs engedély.

**Nyitott döntések a tulajdonosnak (D7–D9).**

| # | Kérdés | Javaslat |
|---|---|---|
| D7 | A G4 V1 változata (VA-API DMA-BUF → meglévő `PixelData::Gpu`) az irány? | Igen |
| D8 | A C pont (NVDEC-statisztika) indulhat-e a G2 előtt, mivel GPU nélkül tesztelhető? | Igen, külön engedéllyel |
| D9 | Az AV1 NVENC maradjon a G3 utánra, mért előnyhöz kötve? | Igen |

## 9. AGENTS R8 leképezés (1.1, a 2026-12-19-i szabálykiegészítés szerint)

A hiányzó bizonyíték nem `PASS` (R8). Az állapot a repóban lévő jelentésekből következik; semmit nem jelölök teljesítettnek, amit nem mértek.

| R8 lépés | NVIDIA-technológia (NVENC 13.1, NVDEC/CUARRAY, GPU-interop) | Állapot |
|---|---|---|
| R8.1 funkcionális átvétel | §1 táblázat és §3 kapuk (UHQ, lookahead, uni-B, hierarchikus B, interop) | kész (terv) |
| R8.2 technikai integráció | `crates/platform` (nvenc, nvdec, interop), `cfa4-gpu`, `cfa4-route`; Rust/Qt6 adapter: `export.hardwareCaps`, `playback.gpuInterop` | kész a (a) lépésre és az interopra; (b), G4, G5 §7–8 szerint nyitott |
| R8.3 licenc/függőség | NVIDIA nyilvános dokumentáció és MIT-fejlécek (nv-codec-headers); nincs kódátvétel | kész; új komponensnél (VA-API-kötés) újra kell |
| R8.4 kompatibilitás | Ubuntu 26.04 amd64, RTX A4000/A1000, meghajtó 615.71.09 | CUARRAY és interop M0 igazolt; **NVENC (a) munkamenet és interop N3/N6 nyitott** (halasztott-lista) |
| R8.5 teljesítmény | CUARRAY mérés (5–14 % lassulás), interop M0 másolási idők | részleges; **interop N6 nyitott** |
| R8.6 biztonság/adatkezelés | lokális, nincs hálózat; `unsafe` csak `crates/platform`-ban, SAFETY-megjegyzéssel | tervszinten kész; G4 új `unsafe`-nál külön átnézés |
| R8.7 elfogadási döntés | tulajdonosi döntések D1–D6 (jóváhagyva); D7–D9 nyitott | részleges: a G2 döntése a mérések után |

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | 1.0: a jóváhagyott terv (István: „jóváhagyom véglegesítsd és mehet”); a projekt egy tervfájlja (R1.14b). |
| 2026-12-19 | 1.1: új §7 (G4 előtanulmány) és §8 (G5 előtanulmány) fejezet, a G4/G5 sor megjegyzése; a kapusorrend (G2/G3 a GPU-méréseken) változatlan. Jóváhagyás: István, 2026-12-18 (döntéskártya) és 2026-12-19. |
| 2026-12-19 | 1.1: új §9 (az AGENTS R8 leképezése, a hiányzó bizonyítékok jelölésével). |
