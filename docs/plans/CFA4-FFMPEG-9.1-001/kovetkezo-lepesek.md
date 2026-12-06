# FFmpeg 9.1 – következő lépések (javaslat jóváhagyásra)

**Dátum:** 2026-11-27 · **Állapot:** JÓVÁHAGYVA (István, 2026-11-27 23:20: „a. jóváhagyom b: ahogy javaslod c: a leírás szerint”)
**Alap:** [dontesek-2026-11-27.md](dontesek-2026-11-27.md) (VÉGLEGES), terv: `docs/plans/CFA4-FFMPEG-9.1-001.md` FINAL 1.4

A már meghozott döntéseket (D10 később; P3: fő mérés RTX A1000, kiegészítő RTX A4000; a három PR igazítása) ez a javaslat nem nyitja újra, csak a végrehajtás sorrendjét és módját írja le.

## 1. P3 (R9) – a mérés előkészítése

A `scripts/dev/audit-ffmpeg-hwaccel.sh` a verziót már a `packaging/ffmpeg-version.env`-ből veszi (F0). A kétkártyás referenciagépen viszont négy gond van vele:

| # | Gond | Következmény a referenciagépen | Javítás |
|---|---|---|---|
| 1 | Mindig az **első** NVIDIA-kártyát veszi (`nvidia-smi … \| head -n 1`), nincs kártyaválasztás | Az A4000-es kiegészítő mérés nem futtatható | Új `CFA4_NVIDIA_GPU` változó (az `nvidia-smi` indexe, alapból 0). Ez kerül az NVENC-be (`-gpu`), az NVDEC-be (`-hwaccel_device`), a Vulkanba (a kártya neve) és az OpenCL-be (`device_name`) |
| 2 | A CUDA alapból „leggyorsabb elöl” sorrendet használ, az `nvidia-smi` viszont PCI-sorrendet | A 0-s index az `nvidia-smi`-ben az A1000 lehet, a CUDA-ban viszont az A4000, vagyis a mérés rossz kártyán fut | `CUDA_DEVICE_ORDER=PCI_BUS_ID` beállítása, és a jelentés rögzíti, melyik kártyán futott |
| 3 | Az AV1 NVENC „nem támogatott” jelzése csak az A1000-re van beírva | Az A4000 is Ampere, AV1 NVENC nélkül, ezért ott hamis FAIL jönne | Az A4000 is kerüljön a kivételbe |
| 4 | Az NVDEC-referenciához libx264 / libx265 kell, ezek viszont csak a restricted buildben vannak meg | Az alap buildden a h264/hevc NVDEC-esetek BLOCKED lesznek, a mérés pedig hiányos | A mérés a **restricted builddel** fusson (`build-ffmpeg.sh --restricted`). Tartaléknak: ha nincs szoftveres kódoló, az NVDEC a sikeres NVENC-kimenetet dekódolja, és ezt a jelentés külön jelöli |

**Ismert korlát:** a libplacebo szűrő saját maga választ Vulkan-eszközt, és ezt a szkript szándékosan nem írja felül (régebbi hiba miatt). Ha az A4000-es futásnál a libplacebo az A1000-et választja, a `libplacebo_adapter` eset FAIL lesz. Ezt a jelentés külön kezeli, és nem hiba a 9.1-ben.

Az 1–4. javítás elkészült, draft PR-ként: [#1905](https://github.com/ubuntuokos/CinemaFundArchitecture4/pull/1905).

**Mérési menet** (István futtatja a referenciagépen, CI-ben nem fut):
1. Fő mérés az A1000-en: `CFA4_NVIDIA_GPU=<A1000 indexe> bash scripts/dev/audit-ffmpeg-hwaccel.sh`
2. Kiegészítő mérés az A4000-en: ugyanez az A4000 indexével.
3. Jelentés: `docs/audit/P3-FFMPEG-9.1-HWACCEL-<dátum>.md`, mindkét kártya eredménytáblájával (`results.tsv`) és az összevetéssel a régi `R0-FFMPEG-HWACCEL-2026-10-22.md`-vel.
4. Ha valamelyik mérés kimarad, egy sor kell a `docs/development/deferred-physical-tests.md` listába.

**A terv R9-sora** frissül: „fő mérés RTX A1000 (alsó korlát), kiegészítő RTX A4000”. A CUARRAY-mérés kikerül belőle, mert a D10 „később” döntés miatt az F2f-fel együtt jön.

Ez egy PR: a szkript javítása és az R9-sor módosítása. Hardver nélkül is ellenőrizhető (`check-linux-amd64.sh`, `bash -n`, shellcheck).

## 2. Az F2 sorrendje

Mindegyik rész külön PR, és mindegyikhez külön tulajdonosi jóváhagyás kell (a terv szerint). A javasolt sorrend a kis kockázatú, csak orákulumot adó részekkel kezd:

| Sor | Rész | Miért ekkor |
|---|---|---|
| 1 | **F2b** APV-kódolás orákulumként | Csak teszt (`crates/apv` oda-vissza), nincs router, nincs GPU |
| 2 | **F2c** LCEVC BSF és TS | Tesztanyag a `crates/lcevc` hátralékához, csak teszt |
| 3 | **F2n** natív AAC-kódoló | Orákulum, és FFmpeg-tartalék az „AAC-only” exporthoz |
| 4 | **F2m** H.264 data partitioning | Csak akkor, ha a dekóder támogatása bekerül a kodek-hátralékba; addig vár |
| 5 | **F2d** Panasonic RW2 | Az első kamera-RAW a routeren át (D3: saját dekóder később) |
| 6 | **F2g** gainmap, JPEG MPF | HDR gain map be- és kivitel, router, CPU-tartalék |
| 7 | **F2h** DVD-Audio LPCM, DSD | Hiányzó audioútvonal |
| 8 | **F2i** ritka formátumok | A kodek-hátralékba kerülnek a szokásos döntéshez |
| 9 | **F2e** AMF (AMD) | GPU-útvonal; AMD-kártya kell a méréshez, ilyen nincs a referenciagépen, ezért a fizikai mérése a halasztott listára kerül |
| 10 | **F2a** APV Vulkanon | GPU-útvonal; előbb a P3 eredménye kell hozzá |

**Várakoznak:** F2f (D10, 610-es meghajtóminimum), F2l (Qt6 utánra), F2j (3D/animációs tervek), F2k (csak gyártófüggetlen párral, D6).

## Jóváhagyásra
- **A)** A P3-előkészítés (1. pont) PR-ja a négy javítással és az R9-sor frissítésével. Ezt a jóváhagyásig elkészítem draft PR-ként, de Ready for review-ra csak a jóváhagyás után teszem.
- **B)** Az F2 sorrendje a 2. pont szerint, az F2b-vel kezdve. Mindegyik rész indítása előtt külön rákérdezek.
- **C)** A P3 mérése a restricted builddel fusson (1. pont, 4. sor).
