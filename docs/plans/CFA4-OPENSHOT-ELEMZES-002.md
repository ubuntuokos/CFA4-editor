# CFA4-OPENSHOT-ELEMZES-002 — Az új OpenShot-kiadások elemzése és kiegészítő terv

Állapot: **Jóváhagyva** 2026-12-12, ubuntuokos (István): „jóváhagyom véglegesítsd és kezd a fejlesztést haladj a véglegesített tervnek megfelelően soha többet ne nyúlj más projekt feladatához és csak döntésnél állj le”. Végrehajtási hatókör: csak a saját projekt lépései, **OSR-4, OSR-5, OSR-6**. Az OSR-1…3 (GPU-INTEROP/G5) és az OSR-7 (ADR 0008) más projekt feladata: nem végzem, a gazdának jelzem (R1.3, R1.4).
Dátum: 2026-12-11 · Tulajdonos, jóváhagyó: ubuntuokos (István)
Kiegészíti: [OBJECT-MASK-PLAN-001](OBJECT-MASK-PLAN-001-2026-11-03-OM-A6b-elfogadva.md) (2026-11-03 elemzése a libopenshot `develop` 528ebb1 (2026-11-01) állapotáról).
Vizsgálta: a hat OpenShot-tároló sekély/300 kommitos klónja, 2026-12-11. Kódot nem futtattam, mérést nem végeztem; ahol a leírás csak a tároló szövegén alapul, jelzem.

## 1. Összefoglaló

- **Mi új.** A libopenshot 1.3.0 és az OpenShot 4.3.0 (mindkettő 2026-12-06) **teljes Vulkan-képfeldolgozó láncot** hoz: dekódolás, kompozitálás, 35 effekt, 24 keverési mód és kódolás a GPU-n marad (másolás nélküli út), CPU-tartalékkal. A hírek szerint „legfeljebb 71,4×” a régi CPU-útvonalhoz képest ([Phoronix](https://phoronix.com/news/OpenShot-4.3)). Ezt a számot a tárolókban nem találtam meg, mérési módszert sem; az összehasonlítás alapja az OpenShot **saját** CPU-útja.
- **Mit jelent ez a CFA4-nek.** A szám nem átvehető gyorsulás: a CFA4-nek már van wgpu (Vulkan) kompozitora, 34 effekt-azonosítóval és GPU-s exporttal (`docs/gaps.md` G5). Átvehető **tervezési tanulság**, nem kód: másolás nélküli dekód–kompozit–kódolás gyártófüggetlen úton, GPU-mérőszámok, hardveres dekódolás hibatűrése, szerkesztési késleltetés mérése.
- **Objektummaszk (OM).** Az OpenShot lánca (detektálás → EfficientSAM → Cutie, RLE-maszk képkockánként) megerősíti az OM-A1/OM-A6b irányát; **nem nyitja újra** a tulajdonosi döntéseket (SAM2, 2026-11-20; AGPL csak opcionális worker, 2026-11-22).
- **Az elkészülteken** (OM-A6b-2 #440, S4 #385, P1 #399, T1 #443) **nem kell kódot visszavonni.** Az #440-hez két kiegészítő tesztet javaslok (§6.1); a többihez nincs változás.
- **Új lépések:** hét kis lépés (§5, OSR-1…OSR-7), ebből három átfedés más projektekkel, ezeket csak a gazdának jelzem (§8).

## 2. Vizsgált források

| Tároló | Új állapot (2026-12-11) | Licenc (a tárolóból) | Fontos változás 2026-11-01 óta |
|---|---|---|---|
| libopenshot | 1.3.0 (2026-12-06); 1.1.0 volt az előző elemzéskor | LGPL-3.0-or-later (280 fájlfejléc), harmadik fél: jsoncpp, signalsmith (MIT), BSD-3; FFmpeg-javítás: LGPL-2.1-or-later | Vulkan-lánc teljessé vált, GPU-mérőszámok, hardveres dekódolás hibatűrése, Pitch Shift, Distort (háló-torzítás) |
| openshot-qt | 4.3.0 (2026-12-06) | GPL-3.0-or-later | GPU Inspector, projekt-mentés javítás és -helyreállítás, szerkesztési késleltetés-mérő, Qt6-dokumentáció Ubuntu 26.04-re (a Linux AppImage még Qt 5.15) |
| libopenshot-audio | 1.2.0 (2026-12-05) | GPL-3 (JUCE-alapú) | csak verzió-API és csomagolás; **nincs átveendő** |
| openshot-onnx | v0.2.0 (2026-05), azóta nincs commit | kód MIT; a modellek a felső szerzők licencén (YOLO: Ultralytics) | nincs új; modellkatalógus-formátum (§3.3) |
| openshot-replay | 2026-04 óta nincs commit | GPL-3.0 | nincs új |
| OpenShot-ComfyUI | 2026-04 óta nincs commit | GPL-3.0 | nincs új; SAM2, GroundingDINO, TransNetV2, DeepFilterNet, LavaSR csomópontok |

## 3. Mi új, és mi vehető át

### 3.1 Vulkan-lánc (libopenshot `src/Vulkan*`, `src/vulkan/*.comp|glsl`, ~6000 sor C++/GLSL)

Amit a kommitok és a `doc/HW-ACCEL.md`, `docs/gpu-metrics.md` mutat:

1. **Másolás nélküli út**: a dekódolt kép (FFmpeg Vulkan-hwaccel) Vulkan-felületként marad, a kompozitálás és az effektek ugyanott futnak, a kódolás NV12 compute-shaderrel (`encode_nv12.comp`) közvetlenül a kódoló képkockáiba ír; VA-API-megosztás és CUDA-NV12 külön út. CPU-tartalék, ha a Vulkan kikapcsol vagy hibázik.
2. **GPU-mérőszámok** (`GpuMetrics`): négy szegmens (dekód, render, másolásmentesség, megjelenítés, kódolás); korlátos, relaxed atomikus számlálók; a visszaolvasásnak rögzített okkategóriái vannak. A leírás maga hangsúlyozza, hogy ez munkautak aránya, nem GPU-terhelés vagy idő.
3. **Hibatűrés**: eszközvesztés után a szerkesztés CPU-n folytatódik; hardveres dekódolási hiba esetén **fájlonként** újranyit szoftveres dekódolással; Intel Vulkan dekóder-összeomlások kerülő megoldásai (AV1 CPU-n Intel GPU-n, állandó képszerkezetek, üres film-szemcse paraméter); FFmpeg H.264 Vulkan-javítás (`ci/patches/ffmpeg-vulkan-h264-lifetime.patch`).
4. **Szerkesztési késleltetés**: javított JSON-kulcskocka-frissítés, növekményes transzformpontok gyorsítótár-törlés nélkül, elavult gyorsítótár-töltés megszakítása, alkalmazkodó előgörgetés; az openshot-qt `benchmarks/editing_latency.py` fájlja és a mért alap/új JSON-ok (libopenshot 1.0.1, Python 3.8, Linux 5.15; például „hosszú hullámformok / vágás”: 694 ms → 51 ms, „átfedő A/V / vágás”: 7,4 ms → 2,3 ms). Ez az OpenShot **saját** többletköltségének csökkenése, nem általános mérce.

**Átvétel.** Licenc szerint a LGPL-3.0-or-later kód GPL-3.0-or-later alatt átvehető (R3.1, `docs/licensing.md` §5 sor kell). Gyakorlatilag **nem érdemes**: a kód Qt-típusokra (`QImage`, `QTransform`, `QPainter`) és „Qt-kompatibilis” számolásra épül, a CFA4 viszont Rust + wgpu + WGSL, lineáris fényű, prémultiplikált kompozitálással. A memória szerinti szabály (nem-Rust maradhat, ha nem lassít) itt nem segít: a kompozitálás a médiaútban van, külön folyamatba nem tehető (R5.4, R5.4a). Ezért: **csak tervezési hivatkozás**, kódátvétel nélkül.

**CFA4 állapota.** A másolás nélküli dekódolás a CFA4-ben is a G5 hiánya, és van rá terv: [CFA4-GPU-INTEROP-001](CFA4-GPU-INTEROP-001.md) (NVDEC → wgpu) és a VA-API DMA-BUF párja. Az OpenShot a gyártófüggetlen utat a **Vulkan Video / FFmpeg Vulkan-hwaccel** felé vitte (kódolás Radeon 780M-en igazolva a kommit szerint; NVIDIA-tesztelés ott még „függőben”). Ez a VISION 4. alapelvhez (nincs gyártóhoz kötött út) illik, és az OpenShot zavarai (Intel-összeomlások) mutatják a kockázatát.

### 3.2 Objektummaszk (libopenshot `CVObjectMask`, `effects/ObjectMask`)

- Lánc: YOLO-detektálás → **EfficientSAM** magmaszk (pont- és téglalap-promptok, 6 hely) → **Cutie** videópropagálás négy minőségi szinten (480×272 … 1280×720); az eredmény képkockánként **RLE-maszk** protobufban. A CFA4 OM-A1 adatmodellje (RLE, `MaskRef`) ugyanezt az alakot követi.
- **Hiányzó maszk viselkedése**: ha egy képkockához nincs maszk, a maszkfelület **fekete** (0 lefedés), az átfedő effekt pedig átengedi a képet (`TrackedObjectMaskSurface`, `GetFrame`). Ez azonos a jóváhagyott OM-A6b szabállyal (hiányzó objektum → lefedés 0, invertálva 1). **Megerősítés, nincs változás.**
- **Maszkforrás-igazítás** (2026-11-24, „Align Object Mask sources and preserve legacy Scale None sizing”): az OpenShot hibát javított, amikor az objektummaszk nem a forráshoz, hanem a vászonhoz igazodott. A CFA4 OM-A6b ezt a tervben forráspixel-térrel kezeli, de transzformált klipre nincs külön teszt: lásd §6.1.
- **SAM2 mellett szól**: az OpenShot saját, újabb ComfyUI-útja is SAM2.1-et használ (tiny/small/base+), nem EfficientSAM-ot. Az EfficientSAM/Cutie a 2026-11-20-i döntés szerint **nem** kerül be; ezt nem nyitom újra (R0.2).
- **Licenc**: a `openshot-onnx` az Ultralytics YOLO (AGPL-3.0, a felső tároló szerint külön licenc) súlyokat és exportált ONNX-fájlokat terjeszti. Ezek **nem** kerülhetnek a CFA4-be vagy az alapértelmezett letöltésbe; csak a 2026-11-22-i döntés szerinti, külön letöltött, szandboxolt, opcionális AGPL-worker lehet (`docs/licensing.md` §3). A Cutie és az EfficientSAM súlylicencét **nem ellenőriztem**; a tároló maga is csak „nézd meg a felső feltételeket”-et ír.
- **ADR-szám**: a kérésben „ADR 0006 AI-kapu” szerepel. A jelenlegi `CFA4-AI_modules` tárolóban az ADR 0006 a BacklotHub PostgreSQL-je; az **AI-feldolgozó réteg ADR 0008**, F0 kapuja: a teljes Qt 6 átállás kész és az egui kikerült. Ezért AI-kódot (OM fázis B–F) most sem lehet kezdeni; ez a terv ilyet nem tartalmaz.

### 3.3 Modellcsomag-katalógus (openshot-onnx)

`models.json`: `id`, `name`, `description`, `asset`, `sha256`, `bytes`, `recommended`, kiadási URL; a csomag zip (`model.onnx` + osztálynevek). Ez jól illik az ADR 0008 §2 modellkezelőjéhez (ellenőrzőösszeg, ajánlott szint, méret a letöltés előtt). Átvétel **csak formátum-ötletként**, kód nélkül, és csak az F0 kapu után.

### 3.4 Követők és stabilizátor

Az OpenShot OpenCV-követőket használ (KCF, MIL, TLD, MEDIANFLOW, BOOSTING), és a 2026-11-01 óta a követő/stabilizátor változásai csak Vulkan-megjelenítést és OpenCV 5-kompatibilitást érintenek. A CFA4 saját pontkövetője (Lucas–Kanade + RANSAC), korrelációs szűrője (KCF/CSRT/DSST/MOSSE) és az altér-stabilizátor ennél többet tud. **Nincs átveendő**, a CLASSIC-TRACKERS és STABILIZER terv változatlan.

### 3.5 Egyéb, a CFA4-hez viszonyítva

| OpenShot-újdonság | CFA4 | Teendő |
|---|---|---|
| Distort (interaktív háló-torzítás, mozgáspresetek) | a `subspace_warp` belül hálót használ, önálló, kulcskockázható háló-torzító effektet nem találtam | átfedés a VFX projekttel: jelzés (§8), saját lépés nincs |
| Pitch Shift hangeffekt | van `pitch` kód (11 fájl) | nincs |
| Timer, klip-margó és -sarokrádiusz, szöveg betűköz-/sortávolság | részben van (sarokrádiusz, szövegkövetés találat) | nincs, a VFX/szöveg projektek dolga |
| Képernyő- és kamerarögzítés (PipeWire, V4L2, rendszerhang) | van `capture` crate, PipeWire-említés | nincs |
| `--cli` ügynökvezérlés | van vezérlőcsatorna és MCP | nincs |
| Exportok színcímkézése, HDR | az export `colr`/nclx dobozt ír (`crates/export/src/tests.rs`) | nincs |
| Projektmentés: atomikus, javító és helyreállító eszköz, pickle → JSON | az atomikus írás megvan (`crates/export/src/atomic.rs`; a projektmentés külön kódút) | OSR-5 ellenőrzés |
| Auto-Optimize (proxy időmérés alapján) | van proxy | nincs |
| `openshot-replay` (X11/xdotool UI-felvétel és -lejátszás) | Wayland az alap, saját automation-azonosítók vannak | nincs |

## 4. Licenc- és szabályösszefoglaló

- Kódátvétel csak az LGPL-3.0-or-later libopenshot és a GPL-3.0 openshot-qt/-comfyui/-replay részeiből lehetséges (fejléc marad, sor a `docs/licensing.md` §5-be, R3.1). **Egyik lépés sem vesz át kódot**; ha egy későbbi lépés mégis, külön jóváhagyás kell.
- Nincs AGPL kód vagy súly a CFA4-ben (R3.2); az Ultralytics-exportok kizártak.
- Minden új GPU-lépés gyártófüggetlen (R5.3): NVIDIA-út csak AMD/Intel-út vagy CPU-tartalék mellett.
- Fizikai teszt, amelyhez nincs gépünk (AMD, Intel GPU), a `docs/development/deferred-physical-tests.md`-be kerül (R1.15).

## 5. Javasolt új lépések (jóváhagyásra)

A becslés Opus 5.5 ügynökórában, mérés nélkül, durva.

| ID | Lépés | Átvételi feltétel | Becslés | Kapu / megjegyzés |
|---|---|---|---|---|
| OSR-1 | **GPU-mérőszámok**: korlátos, allokációmentes számlálók a `cfa4-gpu`-ban (dekód, render, visszaolvasás okkal, kódolás); parancsból olvashatók; Qt-oldali kijelzés külön lépés | a visszaolvasások száma és oka egy teszt-exporton ellenőrizhető; „arány, nem idő” felirattal; nincs képkockánkénti allokáció | 8–14 h | G5/G1 mérés; **átfedés a GPU-INTEROP-001-gyel** (§8) |
| OSR-2 | **Hardveres dekódolás hibatűrése**: audit, majd teszt injektált hibával (a dekóder hibázik / üres kép / eszközvesztés): fájlonként visszalépés szoftveres dekódolásra, hiba jelzése, nincs fekete/zöld kép | injektált hibára a lejátszás és az export folytatódik; a „hardveres dekód sikeres” jelzés lekérdezhető | 6–12 h | R2.5, R2.6; a meglévő `platform` útvonalon, **átfedés a G5/ACCEL tervekkel** |
| OSR-3 | **Vulkan Video elemző vizsgálat** (kód nélküli jelentés): az FFmpeg Vulkan-hwaccel mint gyártófüggetlen alternatíva az NVDEC–CUDA interop mellé; wgpu-eszköz és FFmpeg `VkDevice` megosztásának megvalósíthatósága, az OpenShot FFmpeg-javításainak áttekintése | jelentés (md, jóváhagyásra) a referenciagépen (A4000/A1000) elérhető tényekkel; AMD/Intel-mérés a halasztott tesztek közé | 6–10 h | **átfedés a GPU-INTEROP-001-gyel**; a döntés a tulajdonosé |
| OSR-4 | **Szerkesztési késleltetés mérőkészlet**: reprodukálható mérés a motorparancsokra (vágás, vágás-szél, mozgatás) átfedő A/V és hosszú hullámformú idővonalon; alap- és változtatott JSON, mint az OpenShot `benchmarks/` | futási idő és p95 egy parancsra; a mérés a referenciagépen; az eredmény a `docs/`-ban | 6–10 h | G16; a T1 mérőkészlet mintájára |
| OSR-5 | **Projektfájl-helyreállítás ellenőrzése**: sérült, csonka, óriás, részben felülírt projektfájlok és gyorsítótárak (hullámforma, előzmény) betöltése; mentés közbeni megszakítás | minden hibás eset hibaüzenettel és működő tartalékkal zárul, összeomlás nélkül (R2.4); hiány esetén javítás külön PR-ban | 6–12 h | R2.4, R2.6; a P1 mintájára |
| OSR-6 | **Maszkforrás-igazítás tesztjei** (lásd §6.1): OM-A6b-2 kiegészítése; OM fázis C-hez rögzített átvételi feltétel | lásd §6.1 | 2–4 h + C-ben | csak teszt; fázis C az F0 kapu mögött |
| OSR-7 | **Modellkatalógus-formátum** rögzítése az ADR 0008 §2-hez (`id`, `asset`, `sha256`, `bytes`, `recommended`, szintek) | egy bekezdés az ADR 0008 modellkezelő részében, a tulajdonos jóváhagyásával | 1–2 h | **ADR-módosítás**: csak jóváhagyás után; kód F0 előtt nincs |

Sorrend: OSR-6 (a nyitott PR-hoz) → OSR-4 → OSR-5 → OSR-2 → OSR-1 → OSR-3; OSR-7 az ADR 0008 gazdájával.

## 6. Az elkészültek újraelemzése

### 6.1 OM-A6b-2 (#440, nyitott)

- **A szemantika egyezik** az OpenShot viselkedésével (hiányzó maszk → 0 lefedés), ezért a terv nem változik.
- **Javasolt két kiegészítő teszt** (a PR-ban szereplő „nincs benne” lista mellé; a sebességváltoztatott klip tesztje már ott szerepel):
  1. transzformált klip (vágás/skálázás/pozíció) objektumforrású maszkkal: a maszk a **forráshoz** igazodik, nem a vászonhoz (az OpenShot 2026-11-24-i hibájának mintája);
  2. átméretezett elemzési felbontás: a követett doboz forráspixelben van, akkor is, ha az objektumot kisebb felbontású proxyn követték (a `ObjectTrack` koordinátáinak forráspixel-szerződése).
  Ha a #440 már a gazdánál van, ez külön kis PR; a #440 tartalmát nem érinti.
- **Névhasználat**: a felületen „doboz-maszk” legyen (a terv §5 szerint); az OpenShot raszteres maszkot ad, ezért a CFA4 doboz-maszk nem azonos funkció, amíg a C fázis nincs meg.

### 6.2 S4 (#385, Subspace Warp elemzés lemezre) — változás nincs

Az OpenShot-stabilizátor egyszerűbb; nincs rá átvehető. A formátum-szigor (verzió, korlátok, atomikus írás) a kiegészítő tervben OSR-5 mintája.

### 6.3 P1 (#399, profilfájlok ellenséges tesztjei) — változás nincs

Az OpenShot-profilok (`src/profiles`) a CFA4-ből független formátum; a terv szerint más projekt profilfájlját nem importáljuk (R3.2). Az OSR-5 ugyanazt a tesztmódszert használja.

### 6.4 T1 (#443, követési jegyzőkönyv) — változás nincs

A T1 mérései (pontkövető: zajra 4,16 px, takarásnál 7. kockánál megáll; korrelációs: gyors mozgásnál 2,10 px) a CFA4 saját követőit mérik, az OpenShot OpenCV-követőinek nincs mérése, amellyel összevethető lenne. A T2 (elvesztés-kezelés) sorrendje marad. Az OpenShot-követő is újraindítási számlálót tart (`lostCount`), de új ötletet nem ad.

## 7. Amit nem veszünk át, és miért

- A Vulkan-lánc **kódját** (C++/Qt-függő, a CFA4 wgpu/WGSL-lal már megoldja a kompozitálást).
- A „71,4×” számot, bármilyen CFA4-gyorsulási becslésként.
- EfficientSAM, Cutie, YOLO (döntések 2026-11-20 és 2026-11-22; az Ultralytics-súlyok AGPL-hatókörűek).
- ComfyUI-kapcsolatot a szerkesztőbe: az ADR 0008 §11 külön, CFA4-kezelt workerként tárgyalja; ez a terv nem nyúl hozzá.
- `openshot-replay`, `libopenshot-audio`: nincs átveendő.

## 8. Átfedések más projektekkel (R1.3, R1.4: jelzés a gazdának, ott nem dolgozom tovább)

1. **CFA4-GPU-INTEROP-001 / G5 / ACCEL**: OSR-1, OSR-2 és OSR-3 e projekt területén vannak. Javaslat: a GPU-INTEROP projekt gazdája döntsön, hogy beveszi-e őket, vagy külön lépésként marad.
2. **CFA4-VFX-001**: a háló-torzító effekt (Distort) lehetséges katalóguselem; csak jelzés, mert a VFX-katalógus hiánylistája nem az enyém.
3. **ADR 0008** (OSR-7): a módosítást az ADR gazdája és a tulajdonos hagyja jóvá.

## 9. Döntések a tulajdonosnak

1. Jóváhagyod-e az OSR-4, OSR-5 és OSR-6 lépéseket (nincs átfedés más projekttel, kis kockázat)? Javaslat: igen.
2. Az OSR-1…3 menjen-e a GPU-INTEROP projekthez? Javaslat: igen; az OSR-3 jelentés megírása addig nem indul.
3. Az OSR-7 felvehető-e az ADR 0008-ba? Javaslat: igen, F0 után kódolva.

## 10. Amit nem ellenőriztem

- A „71,4×” és más OpenShot-teljesítményállítások méréseit nem találtam, nem reprodukáltam; a Vulkan-lánc működését nem futtattam.
- A Cutie, EfficientSAM, GroundingDINO, TransNetV2 súlylicencét nem néztem meg.
- Azt, hogy a CFA4 jelenlegi hardveres dekódolási útja pontosan hogyan viselkedik hibára (OSR-2 éppen ez), és hogy a VFX-katalógus tartalmaz-e háló-torzítót.
- Az OpenShot 4.2.0 kiadási jegyzeteit nem találtam meg; a kommitnapló alapján 4.1.1 (2026-11-01) → 4.3.0 (2026-12-06) között nincs külön 4.2.0 címke a klónban.

## 11. Változások

| Dátum | Változás |
|---|---|
| 2026-12-11 | Első változat, jóváhagyásra. |
| 2026-12-12 | Jóváhagyva; hatókör OSR-4/5/6, az OSR-1…3 és OSR-7 nem a saját projektem. Az OSR-6 a #440 beolvasztása után indul (R1.5: nyitott PR ágára nem építek). |
