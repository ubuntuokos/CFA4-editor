# CFA4-THREEJS-PLAN-001 G1 – megvalósíthatósági jegyzőkönyv

| Mező | Érték |
|---|---|
| Terv | `CFA4-THREEJS-PLAN-001` FINAL 1.1 (2026-12-22, tulajdonosi jóváhagyás, G1 engedélyezve) |
| Kapu | **G1 – megvalósíthatóság**. G2–G6 **nincs** elindítva. |
| Dátum | 2026-12-22 |
| Repóalap | `ubuntuokos/CFA4-editor` `main` @ `2dce5860` |
| PoC | `scripts/dev/g1-viewport/` (izolált; nem workspace-tag, nem kerül csomagba, a Qt GUI nem importálja) |
| Futtatás | `bash scripts/dev/g1-viewport/run.sh` |

Ez a jegyzőkönyv a G1 kilépési feltétele: reprodukálható mérés, működő útvonal vagy indokolt elutasítás. A hiányzó hardveres / Ubuntu 26.04 / KDE-üléses vizsgálat **`NOT TESTED`**, soha nem `PASS`.

## 1. Környezet

A mérés **nem** a tulajdonos referenciagépén futott (`docs/development/reference-machine.md`: Ubuntu Studio 26.04, KDE Plasma 6.6.7, Wayland, RTX A1000 + RTX A4000). A felhős munkagép:

| | Mért érték |
|---|---|
| OS | Ubuntu 24.04.5 LTS (Noble), kernel `6.12.120+`, x86_64, KVM |
| CPU | 4 × Intel Xeon, 1 szál/mag |
| RAM | 15 GiB |
| GPU | **nincs** `/dev/dri`, nincs NVIDIA. OpenGL: Mesa 25.2.8 **llvmpipe** (szoftver). Vulkan: lavapipe / llvmpipe, `PHYSICAL_DEVICE_TYPE_CPU` |
| Kijelző | X11 `DISPLAY=:1` ( Mesa, DRI3 nélkül). Wayland: Weston 13.0.0 `--backend=headless`. KDE Plasma: **NOT TESTED** |
| Rust | 1.97.1 |
| Python / PySide6 | 3.12.3 / **6.12.1** (a lockolt fejlesztői környezet a `pyside6-webengine==6.12.1.140` kereket is telepíti) |
| Qt WebEngine / Chromium | **140.0.7339.264** |
| wgpu | 30.0.2, Vulkan backend, adapter: `llvmpipe (LLVM 20.1.2, 256 bits)` |
| Three.js | **r188** (`three@0.188.0`), MIT. Fájlok a méréshez, nem a repóban: `three.module.js` `39285d39…e25d`, `three.core.js` `d1b39908…19a7`, LICENSE `8b378ebe…b5bc` |

Ubuntu 26.04, KDE Wayland, NVIDIA RTX A4000 / A1000, AMD/Intel GPU: **NOT TESTED**.

## 2. Mit szállít a G1 PoC

- **Jelölt A:** `scripts/dev/g1-viewport/python/candidate_a.py` + `html/viewport.html`. Helyi `127.0.0.1` HTTP, Three.js r188 helyi fájlból, nincs CDN a viewportban. Snapshot / delta / elavult revízió körút `window.cfa4Apply`-jal.
- **Jelölt B:** `cfa4-g1-viewport` – wgpu 30 off-screen mesh, geometria a `crates/model3d` GLB-olvasójából, `cfa4_gpu::ExportRenderer` füstpróba, `cfa4-frames-*` megosztott memória, JSON protokoll v1. Host: `python/candidate_b.py` a meglévő `FrameMaps` + `QLabel`.
- **Csomagolás:** `python/packaging_impact.py` csak olvas; `stage-pyside6.py`, `nfpm.yaml`, Flatpak, `test_qt_not_bundled.py` **változatlan**.

A `crates/gpu` ma 2D kompozitor. A G1 B-ág ugyanazt a wgpu 30 / Vulkan utat használja, de a 3D mesh-pipeline **új, PoC-kód**. Gizmo, PBR, glTF-anyag: G3, nem G1.

## 3. Jelölt A – Qt WebEngine + Three.js

| Vizsgálat | Eredmény | Megjegyzés |
|---|---|---|
| `PySide6.QtWebEngineWidgets` import a fejlesztői `.venv`-ben | **PASS** | A metacsomag behúzza; a **csomagolt** CFA4 továbbra sem tartalmazza |
| Oldalbetöltés, helyi Three.js r188 | **PASS** | `REVISION` = 188, indulás ~1,5–1,7 s |
| WebGL2, alapértelmezett Chromium | **FAIL** | `WebGL2 blocklisted`; llvmpipe |
| WebGL2 + `QTWEBENGINE_CHROMIUM_FLAGS=--ignore-gpu-blocklist` X11-en | **PASS** (szoftver) | ANGLE / llvmpipe, ~73 képkocka a mintában; dma_buf / null texture figyelmeztetések |
| WebGL2 + blocklist-feloldás Weston headless Waylanden | **PASS** (szoftver) | ~49 képkocka; `/dev/dri` hiányzik, GBM/EGL figyelmeztetések |
| WebGPU (`navigator.gpu`) | API jelen van | |
| WebGPU adapter (`requestAdapter`) | **FAIL** | `Failed to create WebGPU Context Provider`; adapter = false. **Nincs hamis WebGPU-állítás.** |
| Three.js `WebGPURenderer` | **NOT TESTED** | adapter nélkül nem mérhető |
| Snapshot / delta / elavult revízió | **PASS** | csak ott, ahol a WebGL2 kontextus létrejött |
| Offscreen Qt + WebEngine, alap zászlók | **FAIL** | WebGL2 tiltva; SwiftShader / blocklist zászlókkal a folyamat elszállt (trap) |
| Csomagolási hatás | **FAIL a jelenlegi kapukon** | lásd §5; G1 **nem** módosította a csomagolást |
| Ubuntu 26.04 / KDE / NVIDIA WebEngine | **NOT TESTED** | |

Jelölt A offline: a PoC csak `127.0.0.1`-et hív. A Three.js letöltése a **mérőszkript** dolga (SHA-256 ellenőrzéssel), nem a termék futásideje.

## 4. Jelölt B – natív wgpu 30

| Vizsgálat | Eredmény | Megjegyzés |
|---|---|---|
| Adapter | **PASS** | Vulkan, llvmpipe, software=true |
| `cfa4_gpu::ExportRenderer::new` | **PASS** | ugyanazon a szoftveres adapteren |
| `model3d` GLB kocka (8 csúcs, 12 háromszög) | **PASS** | |
| Off-screen rajz, látható kocka | **PASS** | 640×360: 1874 narancs pixel; 1920×1080: 18937 |
| Képkockaidő 640×360, 30 kép, debug build, readbackkel | p50 **1,08 ms**, p95 **1,78 ms** | szoftveres lavapipe, **nem** 30 fps-kapu igazolása |
| Képkockaidő 1920×1080, 12 kép, debug + readback | p50 **3,43 ms**, p95 **8,13 ms** | ugyanaz a korlát; a terv 30 fps / 100 ms célja a referenciagépen **NOT TESTED** |
| Snapshot / delta / elavult revízió / ismeretlen verzió | **PASS** | |
| FrameMaps + QLabel, Qt offscreen | **PASS** | host ~167 ms (folyamatindítással) |
| FrameMaps + QLabel, X11 xcb | **PASS** | ~169 ms |
| FrameMaps + QLabel, Weston Wayland | **PASS** | ~156 ms |
| Chromium / WebEngine függőség | nincs | |
| Csomagolási változás | nem kell | |
| Hardveres GPU, KDE, Ubuntu 26.04 | **NOT TESTED** | |

A B-ág RSS-e a 1080p debug render alatt nem lett külön `time(1)`-gyel rögzítve (`/usr/bin/time` hiányzott). A WebEngine nézet létrehozása után a Python folyamat RSS-e **289884 KiB** (~283 MiB) volt ezen a gépen.

## 5. Csomagolás, licenc, offline

Jelenlegi, érintetlen állapot (`test_qt_not_bundled.py`: 8 teszt zöld):

- `stage-pyside6.py` modulok: QtCore, QtGui, QtWidgets, QtNetwork, QtTest, QtMultimedia, QtDBus; WebEngine szándékosan kimarad.
- `.deb` (`nfpm.yaml`): `python3-pyside6.qtcore/gui/widgets/network/test`, multimedia recommends; **nincs** `qtwebengine`.
- Flatpak: `stage-pyside6.py`, WebEngine nélkül.
- A teszt tiltja a `QtWebEngineCore.abi3.so` és `QtWebEngineProcess` becsomagolását.

Ha A nyerne (csak későbbi, külön jóváhagyott G6):

- `.deb` / tar.gz: új függőség (`python3-pyside6.qtwebenginewidgets` / core) Ubuntu 26.04-en – **NOT TESTED**.
- AppImage / Flatpak: `pyside6-webengine` kerék (~117 MB letöltés), `libQt6WebEngineCore.so.6` **196 MiB** a fejlesztői fában; Chromium harmadik feles licenclista, kodek/szabadalmi kérdések (F1-01 §4).
- `test_qt_not_bundled.py` és a 2026-11-09-es „WebEngine nincs a csomagban” döntés módosítása kellene.

Licencek (G1 jelölés, nem terjesztési jóváhagyás):

| Komponens | Licenc | GPL-3.0-or-later |
|---|---|---|
| Three.js r188 | MIT | kompatibilis, ha bekerül: fejléc + attribúció |
| Qt WebEngine | LGPL-3.0 + Chromium értesítők | külön felülvizsgálat |
| wgpu 30 | MIT OR Apache-2.0 | már a CFA4 függősége |
| PySide6 | LGPL-3.0 | már használt |

## 6. Összehasonlítás

| Szempont | A: WebEngine + Three.js | B: wgpu 30 + model3d + FrameMaps |
|---|---|---|
| Ezen a VM-en működő előnézet | csak `--ignore-gpu-blocklist` + szoftveres GL | igen, extra zászló nélkül |
| WebGL2 | blocklist, feloldással PASS (llvmpipe) | nem értelmezett (natív Vulkan) |
| WebGPU | adapter **FAIL** | wgpu Vulkan PASS (szoftver) |
| IPC snapshot/delta | PASS, ha van WebGL2 | PASS |
| Qt megjelenítés | WebEngine view | FrameMaps → QLabel, offscreen/X11/Wayland PASS |
| Indulás | ~1,5–1,7 s | host ~0,16 s (PoC, hideg folyamat) |
| Csomagméret | + WebEngine (~196 MiB csak a Core .so) | nincs Chromium |
| Licenc | Chromium lista + LGPL | meglévő wgpu |
| Offline | helyi JS megoldható | natív, nincs JS |
| `scene3d` v19 / `model3d` | JS-be újra kell tölteni a geometriát | G1 már a `model3d` olvasót használja |
| Wayland kockázat | dma_buf / GBM figyelmeztetés, nincs `/dev/dri`; KDE **NOT TESTED** | Weston headless PASS; KDE **NOT TESTED** |
| Gizmo / anyag / kamera | Three.js készlet | saját WGSL, G3 munka |
| Összeomlás-izoláció | Chromium folyamat | PoC in-process; Jelölt C később |

## 7. G1 → G2 javaslat

**Javaslat: Jelölt B** (natív Rust `wgpu 30` viewport, `crates/gpu` eszköz + `crates/model3d` + `FrameMaps` / `cfa4-cli serve`).

Indoklás a mért tényekből:

1. B ezen a gépen WebEngine-zászló, Chromium GPU-tiltás és `/dev/dri` nélkül is rajzol, és a kép a meglévő FrameMaps úton Qt-ba jut (offscreen, X11, Weston).
2. A WebGL2 alapból tiltott a szoftveres Mesa-n; WebGPU adapter nincs. A termékcél GPU-semleges (R5.3); A KDE/NVIDIA viselkedése **NOT TESTED**.
3. A jelenlegi csomagolás és a `test_qt_not_bundled.py` WebEngine-mentes. A G1 ezt nem törte fel.
4. Three.js MIT és technikailag betölthető, de A G6-ig csomagolási és Chromium-licenc kaput nyitna.

**A G2 nem indul**, amíg a tulajdonos a G1→G2 kaput jóvá nem hagyja. G2 tárgya a terv szerint a `scene3d` bővítés és a viewport-adapter szerződés, nem a gizmo.

Jelölt C (külön megjelenítőfolyamat) G1-ben nem készült; B későbbi összeomlás-izolálására nyitva marad.

## 8. Regresszió

- Csomagolófájlok és `test_qt_not_bundled.py`: változatlan, 8/8 zöld.
- A PoC nem tagja a workspace-nek (`[workspace]` a saját `Cargo.toml`-jában), ezért `cargo xtask layers` és a kiadási binárislista nem látja.
- G2–G6 kód (séma v20, gizmo, AI-javaslat) nincs a PR-ban.
- `cargo xtask ci`: zöld (fmt, clippy `-D warnings`, layers, assets).
- Python: `ruff`, `mypy` zöld; `pytest -q python/tests --ignore=python/tests/test_qt_gui.py`: 1543 passed, 352 skipped.
- `cargo test --workspace --exclude cfa4-ui --release` a pinelt FFmpeg 9.1 orákulummal: a G1-től független `cfa4-ui-egui` időtúllépések (`export_ui`, `masks_ui`, `tts_ui`) és egy `media_ui` proxy-állítás a terhelt 4 magos gépen egyszer elbuktak; ugyanazok a tesztek külön újrafuttatva zöldek. Ubuntu `ffmpeg` 6.1.1 mellett az `cfa4-adpcm` orákulum elbukik; a pinelt 9.1-gyel zöld.

## 9. Reprodukálás

```sh
# előfeltétel: .venv a docs/development/linux.md szerint; lavapipe ajánlott
bash scripts/dev/g1-viewport/run.sh
```

Kézi B-mérés:

```sh
cd scripts/dev/g1-viewport && cargo test && cargo build
env -u DISPLAY ./target/debug/cfa4-g1-viewport probe
env -u DISPLAY ./target/debug/cfa4-g1-viewport render --width 1920 --height 1080 --frames 12
```

Kézi A-mérés (X11):

```sh
QT_QPA_PLATFORM=xcb QTWEBENGINE_CHROMIUM_FLAGS=--ignore-gpu-blocklist \
  .venv/bin/python scripts/dev/g1-viewport/python/candidate_a.py
```

## 10. Nyitott, halasztott fizikai tesztek

Lásd `docs/development/deferred-physical-tests.md` G1 sorai: Ubuntu 26.04, KDE Wayland, NVIDIA A4000/A1000, AMD/Intel, WebEngine a disztribúciós PySide6-tal, 1080p 30 fps a referenciagépen.
