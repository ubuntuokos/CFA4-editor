# CFA4-PIXAR-DONOR-001 – egyesített terv: Pixar-donorok (OpenUSD, OpenSubdiv), forrásbuild és 3D-integráció, 1.1

> **Állapot:** JÓVÁHAGYVA (István, 2026-11-27 22:22, Europe/Budapest; a döntések rögzítése a 15. fejezetben). **1.1 (István listájával, jóváhagyva 2026-11-27 22:26): csak a Pixar-leltár frissült (16. fejezet) és két korábbi állítás javult (OTIO nem Pixar-repó; a donor-terv 7. állítása igazolt); a fázisok, kapuk, döntések nem változtak.** **Dokumentum-szintű terv; kódot nem indít, a megvalósítás indításához a 15. fejezet szerinti „indulhat” jel kell.** A jóváhagyás **nem kerüli meg a fázisok saját kapuit** (G-USD-1, render C0, SB-G1…G9, D-SB-4, SB-G7); terv-változtatás újra jóváhagyást kér (`docs/coordination.md` §2.10). A terv **nem PR-ben** készült; repóba csak István utasítására kerül.
> **Dátum:** 2026-11-27 · **Kérte:** István (ubuntuokos).
> **Egyesíti:** (1) István `CFA4-PIXAR-DONOR-001` 1.0 tervét (feltöltött fájl; a továbbiakban **„donor-terv”**; OpenUSD + OpenSubdiv, Scene Studio, közös 3D-adapterréteg, F0–F7, PX-001…017) és (2) a [`CFA4-OPENUSD-SOURCEBUILD-001`](CFA4-OPENUSD-SOURCEBUILD-001-0.1.md) 0.1 tervet (jóváhagyott melléklet) (**„forrásbuild-terv”**; G-USD-1 (b) út). Alapja továbbá: [`CFA4-OPENUSD-3D-001`](CFA4-OPENUSD-3D-001-1.0.md) 1.1 és [`CFA4-OPENUSD-3D-EXPORT-001`](CFA4-OPENUSD-3D-EXPORT-001-1.0.md) 1.0 (jóváhagyott, érvényes). Ha ez a terv és a forrásbuild-terv eltér, **ez a terv irányadó** (jóváhagyás után a forrásbuild-terv részletező melléklet).
> **Repó-állapot:** `main` @ `9f38bfea`. Olvasva: `VISION.md`, `AGENTS.md`, `CLAUDE.md`, `docs/coordination.md`, `docs/qt-gui.md` (monitor-rész), `docs/development/reference-machine.md`, a render-, VFX-, Title-terv releváns részei.

## 1. Összevetés (a donor-terv és a forrásbuild-terv)

### 1.1 Ellenőrzött állítások a donor-tervben (repóban/forrásban nézve, nem készpénzként véve)

| # | A donor-terv állítása | Ellenőrzés | Eredmény |
|---|---|---|---|
| 1 | OpenUSD C++ alapú, Linuxon buildelhető; „TBB + opcionális grafikai/képkezelő függőségek” | `cmake/defaults/Packages.cmake`, a `v26.11.1` klónja, konfigurálás kipróbálva | **Igaz, és szűkíthető:** a mag (Python, imaging, MaterialX ki) csak a oneTBB-t kéri; a konfigurálás a TBB-nél áll meg. A **fordítást nem futtattam** (nincs TBB a gépen): a PX-001 „sikeres build” **még nem igazolt** |
| 2 | „Hydra-alapú megjelenítés” (Scene Viewport, PX-006) | `Packages.cmake` imaging-blokk | **Ára van:** `PXR_BUILD_IMAGING` esetén az **OpenSubdiv kötelező** (`find_package(OpenSubdiv 3.6…<4 REQUIRED)`), és ha a GL-támogatás be van kapcsolva, az **OpenGL kötelező**. A Storm (hgiGL) GL-t kér; a Vulkan-út kísérleti, a CPU-s Embree-plugin alapból ki van kapcsolva és külön függőség. Tehát a Hydra nem „ingyenes” kiegészítő: a nézet az **OpenSubdiv + GL** auditját húzza maga után |
| 3 | „CPU-only használat nem lehet kizáró ok”, de a viewport Hydra | 2. sor | **Feszültség:** Hydra/Storm GPU-t (GL) igényel; CPU-ra csak szoftveres GL (lavapipe/llvmpipe, amelyről a `docs/qt-gui.md` is szól: lassabb) vagy Embree jönne. A „CPU-only is működik” a **geometriai feldolgozásra** igazolható (OpenSubdiv CPU), a Hydra-nézetre csak lassított szoftveres úton |
| 4 | OpenSubdiv „CPU/GPU backend” | OSD `v3_6_1` klón: `CMakeLists.txt`, `README.md`, `opensubdiv/osd/` | **Igaz:** a mag (Far/Vtr/Sdc/Bfr) csak C++ szabványkönyvtárat kér; az Osd opcionális backendjei: OpenMP, TBB, OpenCL, **CUDA**, OpenGL, Metal, DirectX. **A CUDA csak NVIDIA-n fut** → az `AGENTS.md` gyártófüggetlenség szabálya szerint csak AMD/Intel-útvonal vagy CPU mellett szabad; a donor-terv ezt kimondja (PX-009), de a CUDA konkrét kizárását nem |
| 5 | „USD / USDA / USDC” import | `pxr/usd/sdf/usdzFileFormat.*`, a 3D-terv §4 táblája | **Hiányos:** a `.usdz` is támogatott formátum (a jóváhagyott 3D-terv listáján is szerepel); fuzz-felülete nagyobb (zip-tároló) |
| 6 | „Nem készül Pixar-szintű 3D…; nem módosítjuk az upstream repókat” | 3D-terv §5, forrásbuild-terv §7 | **Egyezik:** upstream-patch nincs; ha kell, külön döntés + reused-code register |
| 7 | „A többi Pixar-repóból nem azonosítottunk közvetlenül relevánsat” | István által beillesztett org-lista (2026-11-27 22:26, 10 repó; 16. fejezet) | **Igazolt:** a 10 repóból csak az OpenUSD és az OpenSubdiv kód a CFA4-nek; az OpenUSD-proposals dokumentáció; a többi Jamf/macOS-Ruby eszköz és egy conda-fork. (Az OpenTimelineIO **nincs** a listán: a korábbi, „olvasható a Pixar-útvonalon” megállapításom egy átirányítás volt, lásd 16. fejezet) |
| 8 | „Scene Studio” új Qt6-munkaterület, 10 panel | `git grep "Scene Studio"` a `main`-en | **Új név, nincs a repóban.** A jóváhagyott 3D-terv **11b javaslata** („3D-elem az idővonalon, nem 3D-szerkesztő”, minimális asset-panel U1-ben) **döntésre vár**; a donor-terv panelkészlete ennél szélesebb (Object Inspector, Material View, Animation View). `VISION.md` §8: a 3D mélysége **nyitott tulajdonosi döntés** |
| 9 | „C++ adapter”, a GUI ne hívja közvetlenül a donor API-t; „hibás scene ne okozzon editor-összeomlást” | `AGENTS.md` §0, 3D-terv §6 | **Az elv egyezik, a megvalósítás eltér:** folyamaton belüli C++ adapterrel a „nincs összeomlás” nem garantálható (USD-parser hostile bemenet; a fában korábbi USDC-biztonsági hiba regressziós tesztje: `testUsdUsdcBugGHSA02.cpp`). A jóváhagyott modell: **külön felügyelt worker-folyamat** Rust-interfész mögött (`workers/vdb` + `crates/vdb` mintára) |
| 10 | Viewport a Qt6 GUI-ban | `docs/qt-gui.md` (`frame.render`, shm-gyűrű; GL-monitor csak kísérleti) | **A jelenlegi architektúra:** a GUI a motor által adott képkockákat jeleníti meg (shm, GL opcionális). Egy folyamaton belüli Hydra-ablak ezt megkerülné |
| 11 | Title Studio 3D (extrudált szöveg, 3D logó), F5 | `CFA4-TITLE-CREDITS-001-1.1.md` (sand3d, izolált Blender-worker, Q9 donorvizsgálat) | **Átfedés:** a 3D-cím a Title-terv hatóköre; ott a 3D-hez izolált worker és donorvizsgálat van előírva. Ez a terv csak a cserét (USD/háló) adja |
| 12 | F4: scene render → Media Pool → timeline | `CFA4-VFX-001` VFX-8/X-4/X-5; render-terv C0, F5 | **Átfedés:** a külső 3D-render (Blender, majd Gaffer, EXR/AOV) a VFX-8 dolga a render-terv C0 szerződésén; a VFX-8 az X-4/X-5 döntésig áll. A donor-terv nem említi a C0-t |
| 13 | Prioritás P1/P2, F0–F7 | – | A prioritás tervezési sorrend; a jóváhagyott fázisok (U1/U2/U3) és kapuk (G-USD-1) mellé kell igazítani (2. fejezet) |

### 1.2 Mi van a donor-tervben, ami a forrásbuild-tervből hiányzik

- **OpenSubdiv:** a forrásbuild-terv csak leltárba vette („később”); a donor-terv teljes funkciókészletet ad (0–6 szint, minőségi szintek, CPU/GPU, cache, adaptív kiértékelés, beállítások táblája, F3).
- **Scene Studio** panelkészlete, a **közös 3D-adapterréteg** (4. fejezet), az **F0–F7** fázisolás és a **PX-001…017** elfogadási kritériumok.
- **Felhasználói oldal:** Title Studio, Motion Graphics, AI Layer, Media Intelligence kapcsolatok és a „nincs automatikus timeline-elhelyezés jóváhagyás nélkül” szabály (ez egyezik a `VISION.md` MI-elveivel; megtartjuk).
- A **teljesítménystratégia** (queue, figyelmeztetés, adaptív előnézet, a fő Qt-szál szabad marad): megtartjuk; a render-terv A8 (Qt6 izoláció) és a C0 job API adja a technikai alapot.

### 1.3 Mi van a forrásbuild-tervben, ami a donor-tervből hiányzik

- A **G-USD-1 kapu** (István a (b) utat választotta): rögzített `v26.11.1` címke, commit-SHA, **nincs letöltő `build_usd.py`**, nincs automatikus letöltés.
- A **minimális konfiguráció** (csak oneTBB; Boost, Python, imaging, MaterialX, OpenVDB nem kell), a függőségek rögzített verzióval, a fában szállított harmadik fél kód, a licenc- és eredetaudit, SBOM, BUILDINFO, **reprodukálható build**, offline mód.
- **Csomagolás** a repó konvencióival (külön opcionális `cfa4-usd-worker` deb, AppImage/Flatpak/tar.gz, Flatpak forrás-SHA-256).
- **Külön folyamat + sandbox (Landlock/seccomp) + fuzz-kapu**, plugin-zárolás, fájlhozzáférési szabály.
- A **CFA4-szabályok**: §0 „soha ne omoljon össze”, `unsafe` tilalom, Rust-first / port-vagy-marad, vendor-semlegesség és a referenciagép (két NVIDIA kártya; AMD/Intel nem mérhető → `deferred-physical-tests.md`), Qt6-only új UI, `i18n/` katalógus, automation-id, eszköz-licencszabályok (`docs/licensing.md` §5), PR-/Gazda-rend.
- A **meglévő jóváhagyott tervek** figyelembevétele: OPENUSD-3D 1.1 (U1/U2/U3, projektfüggő 3D, A/B út, `scene3d`), EXPORT (U3a/U3b), VFX-8, render C0, OTIO-terv, Title-terv.

### 1.4 Ellentmondások és eltérések – a feloldásuk

| # | Ellentmondás | Feloldás az egyesített tervben |
|---|---|---|
| E1 | Hydra-nézet a GUI-ban vs. „nincs GL-függés, CPU-only, minimális mag” | A **nézet a worker-képkocka útján** megy (shm, mint a monitorok); a Hydra **opcionális, külön döntés** (D-PX-2), külön build-konfiguráció, külön audit; az U2 Hydra nélkül teljes |
| E2 | Folyamaton belüli C++ adapter vs. külön folyamat | Az „adapter” = Rust host + worker-protokoll (C0); a GUI donor-API-t nem lát (a donor-terv elve szigorúbban teljesül) |
| E3 | OpenSubdiv GPU-backend, CUDA lehetősége | Első kör: **CPU** (core + opcionális TBB/OpenMP). **CUDA nincs**; GPU-út csak gyártófüggetlen (OpenGL-compute/OpenCL) és csak külön döntéssel (D-PX-4) |
| E4 | Scene Studio (széles panelkészlet) vs. 11b (szűk) és VISION §8 (nyitott) | A mélység **tulajdonosi döntés** (D-PX-3). Alap: a jóváhagyott 3D-terv; a Scene Studio csak **olvasó/felülíró** panelekkel indul (böngésző, hierarchia, metaadat, asset-panel), a szerkesztő jellegű rész a döntésig áll |
| E5 | `.usd/.usda/.usdc` vs. `.usdz` is | `.usdz` bekerül (PX-003 bővítve) |
| E6 | F5 Title Studio 3D vs. Title-terv | A Title-terv gazdája; itt csak a csere és a kapu-hivatkozás |
| E7 | F4 render vs. VFX-8/C0 | A VFX-8 gazdája; itt csak a szerződéshivatkozás és a Hydra mint **lehetséges** harmadik backend (D-PX-2) |
| E8 | donor-terv F2 „scene mentés” | A projekt a `scene3d` szakaszban hivatkozik és felülír (út + SHA-256); az USD-fájl **írása** az U3b (EXPORT-terv) |
| E9 | P1/P2 prioritás vs. U1→U2→U3 | A jóváhagyott fázisok és kapuk érvényesek; a prioritás a 3. fejezetben a fázisokra leképezve |

## 2. Egyesített cél és alapelvek

**Cél:** a CFA4 videó-projektjébe 3D-tartalom (USD, glTF/OBJ/STL) és subdivision-felületek bekötése **a jóváhagyott projektfüggő modellel** (`scene3d`, A/B út), két Pixar-donorból (OpenUSD, OpenSubdiv), rögzített forrásból, külön folyamatban, a meglévő Qt6/Rust architektúrára illesztve. A 3D a videós timeline-ra dolgozik (a timeline nem válik 3D-szerkesztővé).

**Alapelvek (összefésülve):**
1. **Projektfüggő 3D** (István, 2026-11-22): nincs globális 3D-mód; 3D-tartalom nélküli projektet semmi nem érint (P-A1…A4).
2. **A/B út** asset-enként: A) külső EXR-csere (Blender, majd Gaffer, VFX-8/C0), B) natív import (U1: glTF/OBJ/STL Rust; U2: USD worker). Alapértelmezés A.
3. **Egy worker/job-szerződés** (render-terv C0); nincs saját protokoll.
4. **Közös 3D-integrációs réteg** = Rust crate-ek + külön worker-folyamatok; a GUI és a motor csak a Rust-interfészt látja; donor-verzió cserélhető (pin-fájl), donor nélkül is kontrollált állapot („unavailable”, mint a `cfa4-vdb`).
5. **Soha ne omoljon össze** (`AGENTS.md` §0): hibás/hostile scene = `Err`; worker-összeomlás = hiba.
6. **Rögzített forrás, nincs automatikus letöltés, reprodukálható build**, audit előbb (donor-terv §10 „nem kerül be ellenőrizetlen donor” – megtartva).
7. **CPU-only is működik**; GPU opcionális, gyártófüggetlen; CUDA nem kötelező és nincs (`AGENTS.md`).
8. **Qt6 az egyetlen új UI**; automation-id minden elemen; `i18n/` katalógus; a főszálon nincs hosszú művelet.
9. **Az AI által adott asset nem kerül automatikusan a végleges timeline-ra jóváhagyás nélkül.**
10. Az USD **upstream OpenUSD**, DNEG-fork nincs.

## 3. Architektúra

```
Qt6 GUI (python/cfa4_qt)            motor (Rust)                         külön folyamatok (felügyelt)
  panelek, automation-id   ─ parancs ─►  scene3d.* parancsok       ┌──► cfa4-usd-launch → workers/usd   (OpenUSD core, U2)
  frame-megjelenítés (shm) ◄─ képkocka ─ cfa4-model3d (U1, Rust)  ──┤──► (később) subdiv-modul: OpenSubdiv CPU (F3)
                                         cfa4-usd host (U2)  ◄C0──┘──► külső render (Blender/Gaffer: VFX-8, EXR/AOV)
                                         cfa4-tasks / job API (C0)
```

- **3D Integration Layer (a donor-terv 4.1 pontja):** feladatai (asset-életciklus, belső azonosítók, metaadat-leképezés, hibakezelés, képesség-felismerés, cache, donor-verziók, GUI-független tesztelhetőség) a Rust host crate-ekben vannak: az **U1** `scene3d`/`cfa4-model3d` (a jóváhagyott terv szerint; a `main`-ben még **nincs**, az U1 PR-ja nyitott/nem beolvasztott), az **U2** `cfa4-usd` host. Új, harmadik „adapter” nem készül; az OpenSubdiv a **USD-workerrel azonos modellbe** kerül (ugyanaz az indító, ugyanaz a sandbox-profil), külön parancsként vagy külön worker-bináris, ahogy az S-fázis dönti.
- **Nézet (viewport):** a GUI a worker/motor képkockáit mutatja, mint a monitorok (`frame.render`, shm-gyűrű). A B úton az előnézet-forrás **döntés** (D-PX-2): **(V-a)** saját Rust-nézet a workertől kapott geometriából (`cfa4-gpu`, wgpu; a repó GPU-rétege vendor-neutral Vulkan/GL-en); **(V-b)** Hydra/Storm a workerben (`PXR_BUILD_IMAGING`, OpenGL + OpenSubdiv kötelező, külön konfiguráció); **(V-c)** csak külső EXR (A út). Ajánlás: **V-a** az első szeletre (nincs GL/OSD-kényszer a magban), a V-b külön, mért döntéssel később.

## 4. Függőségek (minimális mag; a forrásbuild-terv 4. fejezete érvényes)

- **U2-mag:** csak **oneTBB** (ajánlás: saját, rögzített `v2021.12.0`, `9afd759b72c0c233cd5ea3c3c06b0894c9da9c54`; az Ubuntu 26.04 csomagja `2022.3.0-2`, az USD-t a Pixar a 2021.12-vel teszteli → D-SB-2). Boost, Python, Jinja2, zlib (build után `ldd`), OpenSubdiv, OIIO, OCIO, OpenEXR, Imath, Ptex, Embree, Alembic, Draco, OpenVDB, MaterialX, Vulkan/GL, Qt: **nem**.
- **A fában szállított:** PEGTL 3.2.7 (MIT), RapidJSON (MIT), pxrLZ4 (BSD-2), robin-map (MIT), double-conversion (BSD-3); CLI11 csak eszközökkel (ki).
- **OpenSubdiv (F3):** mag = csak C++ szabványkönyvtár (Apache-szerű „Modified Apache 2.0”, csak a 6. szakasz tér el); CPU-kiértékelés (Far/Vtr/Sdc/Bfr, opcionális TBB/OpenMP); **kikapcsolva:** CUDA, OpenCL, OpenGL, Metal, DX, példák, Ptex-nézők, tesztek (`NO_CUDA NO_OPENCL NO_OPENGL NO_METAL NO_DX NO_EXAMPLES NO_TUTORIALS NO_REGRESSION NO_PTEX NO_DOC NO_GLFW`; kapcsolók a `v3_6_1` `CMakeLists.txt`-jéből, a `v3_8_0`-ra külön ellenőrizendő). Pin: **USD-tesztelt `v3_6_1`**, commit `f26d0dedeaf846ea321865a527bb4489691c2f04` (a `v3_8_0` → `1d90921ea32b9dcae31d30b907cbacefc0c616bf` csak külön mérés/kompatibilitás után; ha a Hydra (V-b) is kerül, az USD `3.6…<4`-et kér).
- **Pixar-leltár és átvételi elv:** a **16. fejezet** (teljes lista) érvényes (OpenUSD most; OpenSubdiv F3-ban; a többi nem; az OTIO nem Pixar-repó, a saját tervében), kiegészítve: az OpenSubdiv **átvétele ezzel a tervvel jóváhagyottá válik** (D-PX-1), mert van CFA4-célja.

## 5. Forrás, audit, build, csomagolás, worker, fuzz

A forrásbuild-terv **3., 5., 6., 7., 8., 9., 10. fejezete** változtatás nélkül érvényes az OpenUSD-re, és **ugyanazt az eljárást** kapja az OpenSubdiv és a oneTBB is:
- hivatalos forrás: `github.com/PixarAnimationStudios/OpenUSD` (címke `v26.11.1`, commit `96c1989167d2aaab5bd34627f32a321a6b79866b`, annotált, SSH-aláírású; az aláírás hitelesítése: D-SB-4), `…/OpenSubdiv` (`v3_6_1`, annotált), `oneapi-src/oneTBB`;
- rögzítés `packaging/usd-version.env`-ben (kulcsok: tag, commit, tömörítetlen `git archive` tar SHA-256, LICENSE/NOTICE SHA-256), kézi `fetch-usd-source.sh` (`--yes`, `--from-tarball`), a repóba forrás nem kerül;
- licenc- és eredetaudit fájlonként, SBOM, BUILDINFO, `docs/licensing.md` §5 sorok; **az OpenSubdiv „Modified Apache 2.0” és a TOST-1.0 6. szakasza együtt a SB-G7 tulajdonosi döntés tárgya**;
- reprodukálható build (bájtazonos kétszeri build), `/opt/cfa4/usd-26.11.1`, kézi CI;
- csomagolás: külön opcionális `cfa4-usd-worker` deb (Recommends), AppImage/tar.gz `stage-usd.sh`, Flatpak-modul forrás-SHA-256-tal;
- külön folyamat: Landlock+seccomp indító, `RLIMIT_AS`, időkeret, plugin-zárolás (`PXR_PLUGINPATH_NAME` rögzítve), olvasás csak a fájl mappájában, nincs hálózat;
- fuzz/biztonsági kapu **USDA/USDC/USDZ** magokkal (a `.usdz` új, a zip-tároló miatt külön eset), memória-/időkeret, ciklikus referencia.

**Új az egyesítésből:** (a) a `.usdz` a fuzz- és importkörbe; (b) az OpenSubdiv a **mesh-bemenetet is hostile**nak veszi (index-, él- és vertex-számok korlátja, memóriakeret a felosztási szinttel négyzetesen/exponenciálisan nő: a szint 0–6 korlátja **memóriakeret-ellenőrzéssel** együtt él, `AGENTS.md` §0.4); (c) a **mintafájlok** (USD-jelenetek, hálók a tesztekhez) is *asset*: csak nyílt licencűek, `.attribution` sidecar + `ATTRIBUTION.md` (`AGENTS.md` §1), ne kerüljön be szerzői jogi vagy Adobe-eredetű tartalom; nagy bináris fixture nem a repóba megy (előállítás/pin).

## 6. OpenSubdiv-integráció (donor-terv §3, a CFA4-szabályokhoz igazítva)

- **Szerep:** subdivision-felületek kiértékelése a workerben (Catmull-Clark; USD-háló `subdivisionScheme` esetén), a Rust host felé kész, tesszellált háló + a „subdiv” jelző. Az U2 első szelete a vezérlőhálót + jelzőt adja jelentéssel; az OpenSubdiv a **F3** (az U2 után).
- **Beállítások (donor-terv §3.4, megtartva, a korlátokkal):** Subdivision Level 0–6 (memóriakeret-ellenőrzéssel és figyelmeztetéssel), Preview Quality (Draft/Normal/High/Adaptive), Evaluation (Auto/CPU; **GPU csak ha külön döntés engedi**, D-PX-4), Render Quality (Preview/Production), Adaptive Quality, Cache (Auto/Limited/Off), Performance Warning. A beállítások a **projektben** élnek (nem globális): a 3D-tartalmú projekt része (`scene3d`), automation-id-vel; a régi projektet nem érintik.
- **Cache:** a háló-SHA-256 + szint + minőség a kulcs; a memóriakeret az ACS szerint; a minőségcsökkentés jóváhagyási kapuval (a jóváhagyott `lod` szabály elve).
- **Nem cél:** mesh-javítás, retopológia (donor-terv §3.4 megtartva).
- **GPU-út (opció, D-PX-4):** gyártófüggetlen (OpenGL-compute vagy OpenCL) **és** CPU-tartalék; CUDA nincs; az AMD/Intel út a referenciagépen (két NVIDIA kártya) **nem mérhető** → fizikai teszt a `deferred-physical-tests.md`-ben, amíg nincs hardver.

## 7. Scene Studio – a jóváhagyott 3D-modellbe illesztve

- **Elv:** Qt6-munkaterület/panelcsoport, **csak ha a projekt 3D-assetet tartalmaz vagy éppen importálnak** (3D-terv §4/5); nem külön alkalmazás (donor-terv megtartva).
- **1. szelet (U1-UI, jóváhagyás alatt a 11b-ben):** asset-panel (`scene3d.list`), A/B út-választó, unsupported-lista, relink, hiányzó-fájl jelzés.
- **2. szelet (U2 után, olvasó panelek):** Scene Browser, Scene Hierarchy (kiválasztás), Scene Metadata (FPS, időtartam, verzió, forrás, `upAxis`, `metersPerUnit`), Camera Panel (kameraválasztás, időponttól függő nézet), Animation View (időtartomány, csak olvasás), Material View (**csak olvasás**: anyag-hivatkozás, MaterialX nélkül „unsupported”), Asset Panel.
- **3. szelet (szerkesztő jellegű, döntésre vár – D-PX-3):** Object Inspector szerkesztéssel, jelenetépítés, anyagszerkesztés. A jóváhagyott 11b-javaslat szerint **kívül marad** (csomópont-szintű láthatóság és transzform-**felülírás a projektben** igen, az asset fájlja érintetlen). Szélesíteni csak új tulajdonosi döntéssel lehet, és a `VISION.md` §8 nyitott kérdésére épül.
- **Render/Export panel:** az előnézeti/renderelt kimenet a **C0 job-szerződésen** megy (A út: Blender/Gaffer EXR/AOV, VFX-8; B út: V-a/V-b szerint), az eredmény sima médiaként a Media Poolba; shot–scene–forrásasset kapcsolat a `scene3d` hivatkozásban (út + SHA-256).

## 8. Kapcsolatok más modulokkal (donor-terv F4–F6, a hatókörök tiszteletben tartva)

| Terület | Viszony |
|---|---|
| VFX / Motion Graphics | A VFX-8 (X-4/X-5 döntésig áll) a gazda; a `scene3d` hivatkozás a közös csatlakozás. Hydra mint harmadik backend csak D-PX-2 után |
| Title Studio 3D | `CFA4-TITLE-CREDITS-001` gazda (izolált Blender-worker, donorvizsgálat Q9); itt: USD/háló csere, **kód nincs** |
| AI Layer | `CFA4-AI-…` tervek gazdák; itt: az asset-fogadás **jóváhagyási kapuja** (nem kerül automatikusan végleges timeline-ra); az AI-generált USD/háló ugyanazon import- és fuzz-kapun megy |
| Media Intelligence | `CFA4-MEDIA-INTELLIGENCE-001` gazda; itt: scene-metaadat-leírók az ARF-szabállyal (nincs második leírórendszer); **az U2 után** |
| OTIO | `OTIO-INTEGRATION` gazda; itt nincs beszerzés |
| ARF, POINTCLOUD, VDB | a jóváhagyott tervek szerint (nincs átfedés) |

## 9. Fázisok (egyesítve; a jóváhagyott U1/U2/U3 és G-USD-1 kapukkal)

| Fázis | Tartalom | Kapu / előfeltétel | Állapot |
|---|---|---|---|
| **U0** | jóváhagyott 3D-terv + e terv | tulajdonosi jóváhagyás | e terv: S0 |
| **U1** | glTF/OBJ/STL olvasó, `scene3d`, unsupported-jelentés, U1-UI asset-panel | jóváhagyott, fázisengedély megvan; a terv `main`-be kerülése után | a `main`-ben kód nincs |
| **G-USD-1 zárás** (S1–S6) | forrás-rögzítés, audit, reprodukálható build, csomagolási próba, próba-worker + fuzz, SB-G1…G9 | e terv jóváhagyása; D-SB-1…8, SB-G7 | **új** |
| **U2** | USD-import worker (B út), `.usdz` is; Scene Studio 2. szelet | G-USD-1 zárt, render C0 kész, U2-A1…A5 | feltételes |
| **F3 (OpenSubdiv)** | subdiv-kiértékelés CPU-n, beállítások, cache, adaptív minőség | U2 kész; OpenSubdiv-pin (S1-bővítés); F3-kapuk (10. fejezet) | **új** |
| **Nézet** | V-a (saját Rust-nézet) vagy V-b (Hydra) | D-PX-2 | döntésre vár |
| **U3a/U3b** | export (glTF/OBJ/STL; USD) | EXPORT-terv szerint | változatlan |
| **Kapcsolatok** | VFX-8, Title, AI, MI | a gazdaterv kapui | a saját tervekben |

**Becslés (munkanap, ügynöki munka, becslés – nem mérés):** G-USD-1 zárás **13–18** nap (forrásbuild-terv 13. fejezete; az OpenSubdiv-pin és -build +2–3 nap az S1–S3-ban, **összesen 15–21**); F3 **kb. 8–12** nap (a viszonyítási alap az U2; ismeretlenek: a háló-átadás protokollja, a memóriakeret mérése); a nézet (V-a vagy V-b) **spike nélkül nem becsülhető**, a V-a 1 hetes spike-kal indul. A fordítási idő és a telepített méret **nincs mérve**.

## 10. Elfogadási kritériumok (donor-terv PX-001…017 leképezve + új kapuk)

| PX | Kritérium | Egyesített teljesítés |
|---|---|---|
| PX-001 | Ubuntu 26.04 amd64 build | **SB-G4** (a minimális konfiguráció épül; **még nem igazolt**, a konfigurálás a TBB-ig jutott) |
| PX-002 | adapter inicializálás, GUI-tól független | U2 host `Err(Unavailable)` worker nélkül; GUI nélkül tesztelhető (`cargo test`) |
| PX-003 | USD/USDA/USDC import | U2-A1, **+ `.usdz`** |
| PX-004/005 | hierarchia, metaadat | U1-A1 / U2-A1 (a közös leíró az ARF-szabály szerint) |
| PX-006 | viewport | a nézet döntése után (D-PX-2); a képkocka-út a `frame.render`/shm modellel |
| PX-007 | hibás scene → kontrollált hiba | U1-A2, U2-A2, **SB-G6** (fuzz) |
| PX-008 | OpenSubdiv CPU, GPU nélkül | **F3-A1** (új): CPU-n helyes kiértékelés, a referencia-háló és a CPU-eredmény egyezik (golden) |
| PX-009 | OpenSubdiv GPU csak támogatott hardveren | csak D-PX-4 után; CUDA nincs; AMD/Intel út `deferred-physical-tests.md` |
| PX-010 | adaptív minőség | F3-A3 (új): memóriakeret/idő szerint csökkenti a szintet **jelentéssel és jóváhagyási kapuval** |
| PX-011 | AI-asset import | az AI-tervek + jóváhagyási kapu; ugyanazon import/fuzz kapun |
| PX-012/013 | Media Pool export, timeline | VFX-8/C0, render F5 (EXR/AOV) |
| PX-014 | scene mentés/újranyitás | **P-A1, U1-A5** (a `scene3d` szakasz round-trip; a régi projekt bájtazonos) |
| PX-015 | offline működés | **SB-G8** (nincs automatikus letöltés, hálózat nélkül) |
| PX-016 | licenc-audit | **SB-G2 + SB-G7** |
| PX-017 | csomag-validáció | **SB-G5** |

**F3 új kapuk:** **F3-A1** CPU-kiértékelés golden (szintenként), **F3-A2** hostile háló (mutációs fuzz: hibás index/él/csúcs-szám, extrém szint) `Err`, nincs összeomlás/OOM; **F3-A3** adaptív minőség és memóriakeret; **F3-A4** a lejátszás-/render-képidő nem változik a worker közben (referenciagép, vagy `deferred-physical-tests.md` sor); **F3-A5** Qt6: beállítások a projektben, automation-id, Wayland és X11.

A forrásbuild-terv **SB-G1…SB-G9** kapui változatlanok; az OpenSubdiv ugyanezeken átmegy (SB-G1/G2/G3/G5/G7).

## 11. Kockázatok (a forrásbuild-terv R1…R9 mellett)

| # | Kockázat | Enyhítés |
|---|---|---|
| R10 | A Hydra kényszeríti az OpenGL-t és az OpenSubdivet; a „CPU-only” csak szoftveres GL-lel | V-a az első szelet; V-b külön döntés és külön konfiguráció |
| R11 | A felosztási szint robbanó memóriát/időt ad hostile hálón | szintkorlát + memóriabecslés a felosztás előtt, `Err` túllépésre, fuzz (F3-A2) |
| R12 | A Scene Studio szélesedése 3D-szerkesztővé csúszik (VISION §8 nyitott) | D-PX-3; szelet-bontás, a szerkesztő rész áll a döntésig |
| R13 | A GPU-út (OSD) NVIDIA-specifikussá válik | CUDA tiltva; csak gyártófüggetlen út + CPU-tartalék |
| R14 | Átfedés a Title-, VFX-, AI-, MI-tervekkel, második út épül | hatáskör-tábla (8. fejezet); a gazdaterv kapui |
| R15 | Az OpenSubdiv `v3_8_0` és az USD 26.11.1 kompatibilitása nem igazolt | pin: `v3_6_1`; a 3.8 csak külön méréssel |

## 12. Döntések (István)

A forrásbuild-terv **D-SB-1…D-SB-8** döntései változatlanul érvényesek (itt nem ismétlem; lásd a melléklet 15. fejezetét). Új döntések:

| # | Kérdés | Ajánlás |
|---|---|---|
| **D-PX-1** | Az OpenSubdiv átvétele jóváhagyott donor (F3, `v3_6_1` pin, CPU-mag), a forrásbuild-terv „később”-jét felváltva | igen |
| **D-PX-2** | A nézet (viewport) forrása: V-a saját Rust-nézet / V-b Hydra a workerben / V-c csak külső EXR | V-a az első szeletre; V-b csak külön, mért döntéssel (OpenGL + OpenSubdiv kényszer); V-c az alap (A út) mindenképp marad |
| **D-PX-3** | A Scene Studio mélysége: olvasó+felülíró panelek (a jóváhagyott 11b határ) vagy szerkesztő jellegű is (`VISION.md` §8 nyitott kérdése) | a szűk határ (11b); a szerkesztő rész az U1 tapasztalata után, külön döntéssel |
| **D-PX-4** | OpenSubdiv GPU-út: nincs / gyártófüggetlen (OpenGL-compute vagy OpenCL) opcióként | most nincs; CPU az F3-ban; GPU-út az F3 mérései után. CUDA egyik esetben sem |
| **D-PX-5** | A donor-terv F5 (Title 3D), F6 (AI), F7 (csomag) a hatáskörök szerint: a gazdatervekben dől el, itt csak a csere és a kapuhivatkozás | igen |
| **D-PX-6** | A `.usdz` bekerül az import- és fuzz-körbe | igen |
| **D-PX-7** | Az egyesített terv jóváhagyása után a forrásbuild-terv 0.1 melléklet marad (nem külön, érvényes terv) | igen |

## 13. Nem csináltam / nem állítom

Nem fordítottam le az USD-t és az OpenSubdivet (nincs TBB a gépen; az építési idő és méret ismeretlen); a címke-aláírást nem hitelesítettem; az OpenSubdiv `v3_8_0` CMake-kapcsolóit nem néztem (a lista a `v3_6_1`-é); az OpenSubdiv GPU-backendek viselkedését (OpenGL-compute/OpenCL) nem próbáltam; a Hydra/Storm tényleges futtatását nem mértem (csak a függőségeit olvastam); a Pixar-szervezet teljes repólistáját nem tudtam lekérni; a donor-terv webes forrásait (openusd.org, opensubdiv.org, pixar.com) nem olvastam; az U1 `scene3d` kód a `main`-ben nincs, ezért a rá épülő pontok terv-szintűek; a licencek szövegét fájlonként nem auditáltam.

## 14. Változásnapló

| Verzió | Dátum | Változás |
|---|---|---|
| 0.1 | 2026-11-27 | Első egyesítés: összevetés (13 ellenőrzött állítás, hiányok, 9 ellentmondás és feloldás), közös architektúra, OpenSubdiv-integráció, Scene Studio szeletek, fázisok, PX-leképezés, új kapuk (F3-A1…A5), döntések (D-PX-1…7). |
| 1.0 | 2026-11-27 | István jóváhagyta (22:22); új 15. fejezet: a döntések rögzítése (D-SB-1…8, D-PX-1…7 a javaslat szerint), a nyitott kapuk és az indítási rend; a fájl átnevezve (`…-0.1.md` → `…-1.0.md`). Tartalmi változás a 1–14. fejezetben nincs. |

## 15. Jóváhagyás és a döntések rögzítése (István, 2026-11-27 22:22)

**Értelmezés (jelezve):** István „Jóváhagyom, véglegesítsd” üzenetét úgy rögzítem, hogy a tervet és a benne **ajánlásként** szereplő döntéseket (D-SB-1…8, D-PX-1…7) a javaslat szerint fogadta el, ahogy a korábbi terveknél (3D-terv §11, EXPORT-terv §7). Ha valamelyik döntést másként akarja, a megfelelő sor módosítása új jóváhagyást kér.

### 15.1 A forrásbuild-terv döntései (D-SB)

| # | Döntés | Eredmény |
|---|---|---|
| D-SB-1 | minimális konfiguráció: csak a oneTBB külső függőség | **elfogadva**; Boost/OpenSubdiv-nézet/MaterialX stb. külön, későbbi döntéssel |
| D-SB-2 | oneTBB forrása | **saját, rögzített forrásbuild** (`v2021.12.0`, `9afd759b72c0c233cd5ea3c3c06b0894c9da9c54`); az Ubuntu 2022.3 csomag csak külön méréssel |
| D-SB-3 | forrástükör, előre épített artefakt | **forrástükör opcióként igen**; előre épített csak az S3 után, ha az építési idő indokolja |
| D-SB-4 | a címke-aláírás hitelesítése a Pixar-kulccsal | **LEZÁRVA (István, 2026-11-27): a jelölt elfogadva „első bizalom + GitHub Verified” szinten, NEM hivatalos hitelesítésként.** Kulcs: `SHA256:qwkmpTioL2use1ERFDXTRPH1ucQs7E2tRG+RjzQh+k8` (ed25519, GitHub-fiók `pixar-oss`; v26.08, v26.11.0, v26.11.1 címke és a két kiadási commit ugyanezzel aláírva; Pixar nem közöl saját ujjlenyomatot). Megvalósítás: `packaging/usd-allowed-signers`, `CFA4_USD_SIGNATURE_VERIFIED=tofu`, a letöltő szkript `git tag -v`-vel ellenőriz. Részletek: `CFA4-OPENUSD-SOURCEBUILD-001-D-SB-4-JELOLT.md` |
| D-SB-5 | csomagolás | **külön opcionális `cfa4-usd-worker` deb** (Recommends), önálló Flatpak-modul, AppImage/tar.gz `stage-usd.sh` |
| D-SB-6 | frissítés | csak új pin-PR; biztonsági javításnál gyorsított út |
| D-SB-7 | az audit-fájl helye | `docs/plans/` |
| D-SB-8 | Pixar-repók | most csak az OpenUSD (+ az OpenSubdiv a D-PX-1 szerint); a többi nem; az org-lista pótolva (1.1, 16. fejezet) |

### 15.2 Az egyesített terv döntései (D-PX)

| # | Döntés | Eredmény |
|---|---|---|
| D-PX-1 | OpenSubdiv mint jóváhagyott donor | **igen**: F3, `v3_6_1` pin, CPU-mag |
| D-PX-2 | a nézet forrása | **V-a** (saját Rust-nézet) az első szeletre; V-b (Hydra) csak külön, mért döntéssel; V-c (külső EXR, A út) mindig marad |
| D-PX-3 | Scene Studio mélysége | a szűk, jóváhagyott 11b határ (olvasó/felülíró panelek); a szerkesztő rész az U1 tapasztalata után, külön döntéssel (`VISION.md` §8 nyitott) |
| D-PX-4 | OpenSubdiv GPU-út | **most nincs**; CPU az F3-ban; GPU-út az F3 mérései után, külön döntéssel; **CUDA soha** |
| D-PX-5 | Title/AI/MI kapcsolatok | a gazdatervekben dőlnek el; itt csak a csere és a kapuhivatkozás |
| D-PX-6 | `.usdz` | bekerül az import- és fuzz-körbe |
| D-PX-7 | a forrásbuild-terv 0.1 státusza | **jóváhagyott részletező melléklet**; eltérésnél az egyesített terv az irányadó |

### 15.3 Mi marad nyitott (a jóváhagyás nem zárja)

| Nyitott | Ki / mikor |
|---|---|
| **SB-G7:** a TOST-1.0 6. szakaszának és a GPL-3.0-or-later kompatibilitásnak (OpenUSD és OpenSubdiv) tulajdonosi jóváhagyása | István, a G-USD-1 zárásakor (a 3D-terv §11 1. pontja szerint legkésőbb az U2 indításáig) |
| **SB-G2, SB-G5, SB-G7, SB-G9 (2026-11-28, István):** audit jóváhagyva; SB-G5 tar.gz + .deb szinten elfogadva (AppImage/Flatpak a D-SB-3-ig halasztva); SB-G7 elfogadva a delegált tulajdonosi döntéssel (nem jogi vélemény, kiadás előtt jogi átnézés); SB-G9 halasztva (`deferred-physical-tests.md`); részletek: `CFA4-OPENUSD-SOURCEBUILD-001-S6-ZAROJELENTES.md` | lezárva |
| ~~**D-SB-4:** a Pixar aláíró kulcs ujjlenyomata~~ | lezárva 2026-11-27 (tofu szint, lásd a 12. fejezet D-SB-4 sorát); egy Pixar által közzétett ujjlenyomat később „yes”-re emelné |
| ~~A Pixar-org teljes repólistája~~ | **Lezárva 1.1-ben** (István beillesztette 22:26-kor; 16. fejezet) |
| **SB-G9:** képidő-mérés a referenciagépen | fizikai teszt; kihagyás esetén `deferred-physical-tests.md` sor |
| A **fordítás tényleges igazolása** (PX-001/SB-G4), építési idő, telepített méret | az S1 mérése |
| Az **U1** (`scene3d`) kód a `main`-ben nincs; a render **C0** nem kész | a saját terveik kapui; az U2 előfeltételei |

### 15.4 Indítási rend

- **Fázisengedélyek:** a jóváhagyott terv alapján a **G-USD-1 zárás (S1–S6)** indítható; az **U2, F3 és a nézet** csak a saját kapuik (G-USD-1 zárt, render C0, D-PX-2 szerinti döntés) után. Az U1 és az U3 engedélyei a jóváhagyott 3D-/EXPORT-terv szerint változatlanok.
- **Indítási jel:** a megvalósítást **nem indítottam**; az S1 (forrás-rögzítés, pin-fájl, `fetch-usd-source.sh`, TBB-pin, minimális build) István „indulhat” jelére kezdődik.
- **Rend:** minden fázis külön PR-ban, egy témával, friss `main`-ből, egy PR-lánc nélkül; a PR „Ready for review”, **beolvasztás nincs**, a beolvasztandókról „Gazda:” issue (`docs/coordination.md`). A tervfájlok (ez és a forrásbuild-terv) a `docs/plans/` alatt vannak; a repóba vitelük István utasítására, PR-rel történik (a `coordination.md` §2.11 szerint), nem előbb.
| 1.1 (jóváhagyva, István 22:26) | 2026-11-27 | István beillesztette a Pixar-szervezet teljes repólistáját (10 repó): új 16. fejezet (teljes leltár, átvételi döntésekkel), az OTIO-állítás helyesbítve (nincs a listán), a donor-terv 7. állításának ellenőrzése lezárva. Fázis, kapu, döntés nem változott. |

## 16. A Pixar-szervezet teljes leltára (1.1; forrás: István beillesztett listája, 2026-11-27 22:26)

**Forrás és korlát:** István a `github.com/PixarAnimationStudios` repólistáját szövegesen beillesztette (10 repó; csillag-/fork-/frissítésadatok az ő pillanatképéből). **Nem ellenőriztem a repókat egyenként** (licenc, tartalom): a „CFA4-célja” oszlop a listán szereplő leírásokra épül; ahol licencet írok, az a már olvasott forrásból való (OpenUSD, OpenSubdiv) vagy „nincs ellenőrizve”. Az átvételi elv változatlan: rögzített forrás (címke + commit-SHA + saját SHA-256), kézi letöltés, csak jóváhagyott CFA4-cél mellé.

| # | Repó | Leírás (a listából) | CFA4-cél | Licenc | Döntés |
|---|---|---|---|---|---|
| 1 | **OpenUSD** | Universal Scene Description (C++) | 3D-jelenetcsere (U2/U3b) | TOST-1.0 (olvasva) | **MOST** (G-USD-1 zárás; `v26.11.1` / `96c1989167d2aaab5bd34627f32a321a6b79866b`) |
| 2 | **OpenSubdiv** | subdivision surface könyvtár (C++) | felosztott felület CPU-kiértékelése (F3) | „Modified Apache 2.0” (olvasva a `v3_6_1`-en) | **F3-ban** (D-PX-1; `v3_6_1` / `f26d0dedeaf846ea321865a527bb4489691c2f04`) |
| 3 | OpenUSD-proposals | javaslatok az USD fejlesztéséhez (Python) | csak olvasási hivatkozás a jövőbeli sémákhoz; kód/szabvány nincs | nincs ellenőrizve | **NEM** (nincs átvehető kód) |
| 4 | xolo | csomagtelepítés/patch-kezelés macOS-re, Jamf Pro-hoz (Ruby) | nincs: macOS/Jamf-eszköz, a CFA4 Linux-only | nincs ellenőrizve | **NEM** |
| 5 | depot3 (archivált) | az előző, Casper Suite-hoz (Ruby, macOS) | nincs | nincs ellenőrizve | **NEM** |
| 6 | ruby-jss | Jamf Pro REST API Ruby-hoz | nincs | nincs ellenőrizve | **NEM** |
| 7 | windoo | Jamf Title Editor REST API Ruby-hoz | nincs | nincs ellenőrizve | **NEM** |
| 8 | chook | Jamf Pro webhook-kezelő szerver (Ruby) | nincs | nincs ellenőrizve | **NEM** |
| 9 | pixar-ruby-extensions | Ruby-kiegészítések Pixar Ruby-projektjeihez | nincs | nincs ellenőrizve | **NEM** |
| 10 | conda (a `conda/conda` forkja, 2023) | csomagkezelő | nincs: nem Pixar-fejlesztés, a CFA4-nek nem része | nincs ellenőrizve | **NEM** |

**Következmények:**
1. **A „mind átvesszük, ami átvehető” elv eredménye:** a 10 repóból **kettő** hordoz a CFA4-nek használható kódot (OpenUSD, OpenSubdiv); mindkettő a tervben van. A többi vagy macOS/Jamf/Ruby eszköz (a CFA4 build- és release-célja Linux x86_64, `AGENTS.md`), vagy dokumentáció, vagy fork.
2. **Helyesbítés:** az 1.0 forrásbuild-terv szerint az **OpenTimelineIO** „a Pixar-útvonalon olvasható”. A te listádon **nincs** rajta: a `git ls-remote` a régi útvonalon egy átirányítás miatt válaszolt (az átirányítás célját nem néztem meg). Az OTIO tehát **nem a Pixar-szervezet repója**; a CFA4-ben a saját terve dönt (`OTIO-INTEGRATION-2026-10-24.md`), itt nincs beszerzés. A korábbi leltársorban megadott OTIO-commitot (`v0.18.1` / `44236713…`) **ne használja senki** ehhez a tervhez.
3. A donor-terv 7. állítása („más releváns Pixar-repó nincs”) **igazolt**.
4. A 3. sor (OpenUSD-proposals) csak akkor kerülne vissza, ha egy jóváhagyott CFA4-terv egy javaslatot (például fizikai világítás) konkrétan hivatkozna; addig nem.
5. A lista pillanatkép: ha a Pixar új, grafikai repót tesz közzé, az új leltársor és új jóváhagyás kérdése.
