# A CFA4-ben kizárt technológiák nyilvántartása

Terv: [CFA4-EXCLUSION-REGISTER-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EXCLUSION-REGISTER-001.md) (FINAL 1.2, a tulajdonos
jóváhagyta 2026-11-29-én). Szabály: [`AGENTS.md`](../AGENTS.md) R5.5 és R5.6, részletesen a
[`docs/rules/platform.md`](rules/platform.md) „Conditionally excluded technologies: the performance gate”
pontja (CFA4-RULE-PERF-GATE-001).

Ez a nyilvántartás **nem old fel** egyetlen kizárást sem. Azt rögzíti, hogy egy technológiát
**miért** zártunk ki, és hogy a teljesítménykapu alá eshet-e. A „Kapu: igen” tétel bevonása is
mindig külön terv, mérés a referenciagépen és tulajdonosi jóváhagyás. A forrásként megnevezett
tervek archív rögzítések; ha egy tétel és egy terv eltér, az `AGENTS.md` és ez a nyilvántartás az
irányadó.

**Új tervre vonatkozó szabály (D3):** minden új terv, amely technológiát kizár vagy bevon, erre a
nyilvántartásra hivatkozik (`EX-NNN`), és a nyilvántartást ugyanabban a PR-ban frissíti. Az `id`
sosem használható újra, és tétel sosem törlődik: az azonosítók EX-001-től hézag nélkül, sorrendben
követik egymást. A feloldott tétel állapota `feloldva (ÉÉÉÉ-HH-NN, hivatkozás)`, ahol a hivatkozás
egy PR (`#NNNN`) vagy egy létező fájl backtickben (pl. egy ADR vagy terv).

Gépi ellenőrzés: `python3 scripts/ci/check_excluded_technologies.py` (a gyors, nem fordító
`scripts/ci/check-linux-amd64.sh` része, blokkoló). Ha az alapváltozat elérhető (`CFA4_EXCLUSION_BASE`,
alapból `origin/main`), azt is ellenőrzi, hogy onnan egy azonosító sem tűnt el.

## Ok-kategóriák

| Kód | Ok | A teljesítménykapu alá eshet? |
|---|---|---|
| `TELJ` | teljesítmény, erőforrás, responsivitás, skálázás | igen |
| `INTEG` | integrációs költség: új folyamat, második adatbázis, második motor vagy ABI | igen |
| `STAB` | összeomlási kockázat az editorfolyamatban (C/C++ FFI, `unsafe`) | igen, ha külön folyamatba izolálható |
| `MIN` | minőségi korlát (pl. 8 bites csővezeték a 10/16 bites láncban) | csak tulajdonosi döntéssel, tételenként (D2) |
| `LIC` | licenc (GPL-2.0-only, AGPL a folyamatban, NC/ND, licenc nélküli, zárt) | nem |
| `BIZT` | biztonság (pickle, automatikus letöltés, felhő alapértelmezésként) | nem |
| `GYF` | gyártófüggetlenség | nem |
| `SZAB` | szabadalom (`cfa4-restricted-extras` modell) | nem |
| `PLAT` | platform- és architektúradöntés (csak Qt6, csak Linux AMD64, Ubuntu 26.04, rétegszabályok, a router dönt) | nem |
| `TULAJ` | kifejezett, végleges tulajdonosi kizárás | nem |
| `ELÉR` | nem elérhető (nincs az Ubuntu 26.04-ben, kísérleti, archivált, más platformra készült) | igen, ha elérhetővé válik |

A „Kapu” oszlop értéke: `igen`, `nem` vagy `tulajdonosi döntés kell`. Ha egy tétel bármelyik oka a
„nem” csoportba tartozik (`LIC`, `BIZT`, `GYF`, `SZAB`, `PLAT`, `TULAJ`), a Kapu nem lehet `igen`.

## Nyilvántartás

| id | Technológia | Ok | Kapu | Hatókör | Forrás | Állapot |
|---|---|---|---|---|---|---|
| EX-001 | Conda-család (Anaconda, Miniconda, Miniforge, Mamba, micromamba, conda-forge-környezetek) | TULAJ | nem | minden: termék, csomagok, CI, fejlesztői eszközök, AI-workerek | `AGENTS.md` R5.6; `docs/rules/platform.md` (performance gate); `docs/plans/CFA4-RULE-PERF-GATE-001.md`; `docs/plans/CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-1.0.md`; `docs/plans/CFA4-SMART-CUT-RENDER-R1.md`; `docs/plans/DCP-VALIDATION-2026-10-27.md`; `docs/plans/README.md` ([központi terv](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.0.md)) 8.13 | kizárva |
| EX-002 | GPL-2.0-only kód (pl. HandBrake, a Linux-kernel részei) | LIC | nem | a CFA4 kódja és függőségei; külső programként hívható | `AGENTS.md` R3.2; `docs/licensing.md` §3; `VISION.md` | kizárva |
| EX-003 | AGPL-3.0 kód és modell a CFA4-folyamatban vagy kódjában | LIC | nem | a CFA4 folyamata és kódja; választható, homokozós workerként megengedett | `AGENTS.md` R3.2; `docs/licensing.md` §3 (2026-11-22) | feltételesen kizárva |
| EX-004 | Ultralytics YOLO (v5/v8/11) a CFA4-folyamatban | LIC | nem | a CFA4 folyamata; csak választható AGPL-workerként (EX-003) | `docs/plans/OBJECT-MASK-PLAN-001-2026-11-03.md` | feltételesen kizárva |
| EX-005 | Kitsu / Zou kódja (AGPL-3.0) | LIC | nem | kód nem vehető át; viselkedési referencia lehet | `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md`; `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-13-REVIEW-APPROVAL-2026-11-21.md` | kizárva |
| EX-006 | TaskJuggler (GPL-2.0) | LIC | nem | kód nem vehető át, külső programként sem fut | `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-15-RESOURCE-PLANNING-2026-11-21.md`; `docs/plans/backlothub/CFA4-BACKLOTHUB-G3-FUGGOSEG-ES-LICENCNYILVANTARTAS-2026-11-21.md` | kizárva |
| EX-007 | Zárt (nem GPL) kód, kódmodul és harmadik fél zárt bővítménye | LIC, TULAJ | nem | folyamaton belül és külön folyamatként is; egyetlen kivétel a BRAW-adapter (GPL-3 7. pont) | `AGENTS.md` R3.4; `docs/licensing.md` §4; `docs/adr/ADR-0003-aswf-and-conversion-sources.md` §4 | kizárva |
| EX-008 | Adobe- és DaVinci Resolve-kód, -eszközök, -ikonok, -betűtípusok, -LUT-ok, -előbeállítások | LIC | nem | minden | `AGENTS.md` R3.2, R4.1, R4.6; `docs/rules/assets.md` §1, §2; `docs/licensing.md` §3 | kizárva |
| EX-009 | Licenc nélküli kód (pl. `mcp-kdenlive`, `kdenlive-api`) | LIC | nem | kód nem vehető át; nyilvános eszköznevek ötletként | `docs/plans/CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md` ([CFA4-KDENLIVE-EXECUTION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md)) | kizárva |
| EX-010 | BBC BEAR adatfájl (licenc nincs megadva) | LIC | nem | adat nem vehető át; a `libear` ötletként | `docs/plans/CFA4-BINAURAL-MONITOR-001.md` | kizárva |
| EX-011 | NC vagy licenc nélküli tesztanyagok (pl. CC BY-NC tesztképek, SMPTE-bizottsági jelszavas anyagok, harmadik fél zenéje) | LIC | nem | repó, tesztkorpusz, csomag | `docs/plans/MEDIA-QC-2026-10-27.md` | kizárva |
| EX-012 | Szerződés vagy rögzített licenc nélküli modell beépítése; modell szállítása a CFA4-gyel | LIC | nem | minden AI-funkció | `docs/plans/CFA4-MEDIA-INTELLIGENCE-001.md` | kizárva |
| EX-013 | FFmpeg `--enable-nonfree`, ezen belül az FFmpeg DeckLink-eszköze | LIC | nem | a CFA4 FFmpeg-buildje | `docs/rules/platform.md` (Media backends); `docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md` | kizárva |
| EX-014 | GStreamer `ugly` és `libav` bővítménykészletei | LIC, SZAB | nem | a CFA4 GStreamer-backendje | `docs/rules/platform.md` (GStreamer) | kizárva |
| EX-015 | NDI és más zárt SDK-t igénylő protokoll | TULAJ, LIC | nem | élő stúdió, minden I/O | `docs/plans/CFA4-LIVE-STUDIO-001.md` D4 (2026-11-09) | kizárva |
| EX-016 | Pickle-alapú modellfájlok (`.pth`, `.ckpt`) betöltése | BIZT | nem | minden AI-worker; csak elszigetelt átalakítóval vihető át | `docs/plans/CFA4-GREENSCREEN-MATTING-INTEGRATION-001-0.1.md` S9; `docs/security/threat-model.md` | kizárva |
| EX-017 | Automatikus letöltés: letöltő build-szkriptek (pl. `build_usd.py`), automatikus modelltelepítés vagy -frissítés | BIZT | nem | build, termék, AI-workerek | `docs/plans/CFA4-OPENUSD-3D-001-0.1.md`; `docs/plans/CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-AUDIT-D1-D9.md`; `docs/plans/CFA4-AI-MATTING-ENGINE-001-1.0.md` §11 | kizárva |
| EX-018 | Felhős AI alapértelmezésként; engedély nélküli felhős adatküldés | BIZT, TULAJ | nem | minden AI-funkció | `VISION.md` 2.3; `docs/plans/CFA4-ADAPTIVE-CAPABILITY-001.md`; `docs/plans/CFA4-MEDIA-INTELLIGENCE-001.md` | kizárva |
| EX-019 | `wandb` és hasonló felhős telemetria a modelltréningben | BIZT | nem | modelltréning | `VISION.md` 2.3 | kizárva |
| EX-020 | Harmadik fél scraperei külső videóforrásokhoz | LIC, BIZT | nem | külső források letöltése | `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` V-2 | kizárva |
| EX-021 | A `kdenlive-network-render` megoldásai (nyers socket, SSHFS, interaktív `input()`, alfolyamatnak átadott SSH-parancs) | BIZT | nem | hálózati render | `docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md` ([CFA4-KDENLIVE-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md)) 11.1 | kizárva |
| EX-022 | FLTK grafikus felület (a CineCert-eszközökből) | PLAT | nem | felület | `docs/plans/CFA4-CINECERT-001-v2.3.md` | kizárva |
| EX-023 | Flutter (`lumit-bridge`) | PLAT | nem | felület | `docs/plans/CFA4-VFX-001-VFX-1-DONOR-INVENTORY.md` | kizárva |
| EX-024 | Potree viewer (JavaScript/WebGL) | PLAT | nem | felület | `docs/plans/CFA4-POINTCLOUD-001-0.1.md` | kizárva |
| EX-025 | Streamlit-felület | PLAT | nem | felület | `AGENTS.md` R5.7; `docs/rules/platform.md` | kizárva |
| EX-026 | Új funkció az egui-szerkesztőben, egui-frissítés, közös UI-könyvtárra átállás, az upstream winit-fork | PLAT | nem | felület (az egui befagyasztva, a Qt6 a szerkesztő) | `AGENTS.md` R5.7; `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md`; `docs/plans/CFA4-UPSTREAM-SYNC-001.md`; `docs/plans/CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md` | kizárva |
| EX-027 | Nem Linux x86_64 build- és kiadási célok (Android, ARM64, RISC-V, Windows, macOS, FreeBSD, WebAssembly) | PLAT | nem | build, CI, kiadás | `AGENTS.md` R5.1 | kizárva |
| EX-028 | Windows-központú médiaútvonalak (DirectShow, Media Foundation) | PLAT | nem | capture és lejátszás | `docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md` | kizárva |
| EX-029 | Az upstream önfrissítője, közös CI-akciói (`@main`) és infrastruktúrája | PLAT | nem | csomagolás, CI | `docs/plans/CFA4-UPSTREAM-SYNC-001.md` (F kategória) | kizárva |
| EX-030 | Qt `QGestureRecognizer` a gesztusfelismeréshez | PLAT | nem | vezérlőfelület (a felismerés Rustban, L1/L4) | `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1-VALTOZASOK.md` V-04 | kizárva |
| EX-031 | `evdev`, `udev`, `alsa`, `alsa-sys`, `inotify` crate az L5 réteg alatt | PLAT | nem | rétegszabály (`cargo xtask layers`) | `docs/adr/ADR-0012-control-surface.md`; `docs/plans/CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW.md` | kizárva |
| EX-032 | A libopenshot automatikus CUDA → OpenCL → CPU visszalépése | PLAT | nem | a backend-választás a `cfa4-route` dolga | `docs/plans/OBJECT-MASK-PLAN-001-2026-11-03.md` | kizárva |
| EX-033 | Új funkció NVIDIA-only útvonalon (gyártófüggetlen út vagy CPU-tartalék nélkül) | GYF | nem | minden GPU/NPU-funkció | `AGENTS.md` R5.3 | kizárva |
| EX-034 | Az Ubuntu rendszer-GStreamerjét felváltó csomagforrás | TULAJ | nem | csomagolás; újabb GStreamer csak izolált `/opt/cfa4` futtatókörnyezetben | `docs/rules/platform.md` (Media backends); `docs/adr/ADR-0005-media-backends.md` | kizárva |
| EX-035 | x264, x265 az alapcsomagban | SZAB | nem | alapcsomag; a `cfa4-restricted-extras` csomagban megengedett | `docs/licensing.md` §7 | feltételesen kizárva |
| EX-036 | H.266/VVC-komponensek (VVdeC, VVenC, FFmpeg `libvvenc`; az uvg266 kikerült, ADR 0013, 2026-11-14) az alapcsomagban | SZAB | nem | alapcsomag; a `cfa4-restricted-extras` csomagban megengedett | `docs/licensing.md` §7; `docs/adr/ADR-0013-vvc-integration.md` | feltételesen kizárva |
| EX-037 | SMPTE ST 2117 (VC-6) | SZAB | nem | élő stúdió ST 2110; szabadalmi vizsgálat nélkül nem kerül be | `docs/plans/CFA4-LIVE-STUDIO-001-ST2110.md` | kizárva |
| EX-038 | hidapi, libusb / `rusb`, saját `unsafe` ioctl, `udev` / `libudev-sys` a szerkesztőfolyamatban | STAB | igen | vezérlőfelületek; a hidapi az `elgato` gyermekfolyamatban már izolálva fut | `docs/adr/ADR-0012-control-surface.md`; `docs/plans/CFA4-CONTROL-SURFACE-HID-EVALUATION.md`; `docs/plans/CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1-CFA4-ILLESZTES.md` | feltételesen kizárva |
| EX-039 | libdcp / DCP-o-matic linkelése a CFA4-folyamatba (FFI) | STAB | igen | DCP-mastering; külön folyamatként megengedett (ADR 0011) | `docs/adr/ADR-0011-dcpomatic-external-mastering.md`; `docs/plans/CFA4-DCPOMATIC-001-FINAL-1.0.md` | feltételesen kizárva |
| EX-040 | Meilisearch (külön keresőmotor) | INTEG | igen | BacklotHub-keresés | `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-07-SEARCH-2026-11-11.md` | kizárva |
| EX-041 | Második adatbázismotor (pl. redb tartós jobtárként, SQLite a PostgreSQL mellett) | INTEG, TULAJ | nem | jobtár, BacklotHub, Media Intelligence (PostgreSQL a döntés) | `docs/adr/ADR-0016-backlothub-konfliktuskezeles.md`; `docs/plans/CFA4-GREENSCREEN-MATTING-INTEGRATION-001-0.1.md` | kizárva |
| EX-042 | SpiffWorkflow (BPMN-motor) | INTEG | igen | BacklotHub workflow-motor; második motor lenne a saját mellett | `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md`; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 7 nyitott besorolásról”) (2026-11-29) | kizárva |
| EX-043 | OpenRV, xSTUDIO beágyazása | INTEG | igen | review és jóváhagyás (saját dekódert hozna a Rust-motor mellé); mintaként használható | `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-13-REVIEW-APPROVAL-2026-11-21.md`; `docs/plans/backlothub/CFA4-BACKLOTHUB-G3-FUGGOSEG-ES-LICENCNYILVANTARTAS-2026-11-21.md` | kizárva |
| EX-044 | PyAV (második libav ABI) | INTEG | igen | render-alrendszer | `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` ([CFA4-RENDER-INTEGRATION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) A7, A11 | kizárva |
| EX-045 | MoviePy, VidGear (8 bites csővezeték) | MIN, TULAJ | nem | minden útvonal; nincs olyan képességük, amely a CFA4-ben ne lenne meg, és második FFmpeg-et, illetve OpenCV-t hoznának | `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` ([CFA4-RENDER-INTEGRATION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) A11; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 8 bites Python-videókönyvtárakról”) (2026-11-29) | kizárva |
| EX-046 | Movis | MIN, TULAJ | nem | minden útvonal; második kompozíciós motor lenne, mozis láncba nem | `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` ([CFA4-RENDER-INTEGRATION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) A11; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 8 bites Python-videókönyvtárakról”) (2026-11-29) | kizárva |
| EX-047 | Lumen / Lumiscia (kísérleti Vulkan GPU-benchmark) | ELÉR | igen | render-benchmark; csak ebből a ciklusból kizárva | `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` ([CFA4-RENDER-INTEGRATION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) | kizárva |
| EX-048 | MLT a termékben (az FFmpeg 9 + MLT 7 motorjavaslat) | INTEG, TULAJ | nem | termék; MLT csak teszt-orákulumként | `docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md` ([CFA4-KDENLIVE-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md)) | kizárva |
| EX-049 | OxiMedia mint egész (a CIEDE2000/SSIM átírása megengedett) | INTEG | igen | média-alrendszer; második médiamotor lenne, újraértékelés 2027 elején | `docs/plans/OXIMEDIA-FOLLOWUP-2026-11-15.md`; `docs/audit/RENDER-F0a-BASELINE-2026-11-14.md`; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 7 nyitott besorolásról”) (2026-11-29) | kizárva |
| EX-050 | Natron kódja (`openfx-misc`) és a Natron mint kimenet-orákulum | PLAT, ELÉR | nem | OFX-effektek; régebbi (Qt4) Qt-re épül, a referenciagépen nem fut; átvétel csak új tulajdonosi döntéssel (ADR 0003) | `docs/adr/ADR-0003-aswf-and-conversion-sources.md`; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 7 nyitott besorolásról”) (2026-11-29) | kizárva |
| EX-051 | asdcplib libphdr (kísérleti PHDR) | ELÉR | igen | DCP; alaptelepítésből kizárva, későbbi kutatási döntés | `docs/plans/CFA4-CINECERT-001-v2.3.md` | kizárva |
| EX-052 | DNEG OpenVDB- és USD-forkok, `dneg/openvdb_points_dev` (az upstream ASWF-projektek használandók) | ELÉR | igen | VFX, 3D | `docs/plans/CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-AUDIT-D1-D9.md` | kizárva |
| EX-053 | DNEG AAF SDK | INTEG | igen | interchange; a meglévő AAF-tervek fedik az igényt | `docs/plans/CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-AUDIT-D1-D9.md` F4 | kizárva |
| EX-054 | WPE WebKit (böngészőforrás) | ELÉR | igen | élő stúdió; nincs az Ubuntu 26.04-ben, a Qt WebEngine váltotta | `docs/plans/CFA4-LIVE-STUDIO-001.md` D3 | kizárva |
| EX-055 | Ubuntu `libdav2d1` csomag (0.0.1) | ELÉR | igen | AV2-dekódolás; a dav2d rögzített commitról épül | `docs/adr/ADR-0010-av2-external-decoder.md` | kizárva |
| EX-056 | AMF Video Quality Enhancer (`vf_vqe_amf`) és `frc_amf` | ELÉR | igen | FFmpeg-build; csak Windowson épül | `docs/plans/CFA4-FFMPEG-9.1-001.md` | kizárva |
| EX-057 | Sony RAW X-OCN AMA Plugin (nablet) | ELÉR, LIC | nem | kamera-RAW; zárt, csak macOS-re és Windowsra; Linuxos SDK esetén új tulajdonosi döntés a BRAW-kivétel mintájára | `docs/plans/CFA4-PROCODEC-002-2026-11-11.md`; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 7 nyitott besorolásról”) (2026-11-29) | kizárva |
| EX-058 | Az upstream segédkönyvtár-gyűjtemény (a felsőbb projekt `…-libs` gyűjteménye) opcionális DWG-hídja (`craft-dwg`) és a mögötte álló `acadrust` 0.6.6 crate | INTEG | igen | DWG↔DXF átalakítás; a licencvizsgálat (2026-11-29) szerint az `acadrust` tiszta Rust, MPL-2.0 (Exhibit B nélkül, GPL-3-kompatibilis), benne MIT licencű ACadSharp-eredetű kód; bevonás csak külön folyamatban (a híd saját gyermekfolyamat-workerrel jön), a regiszter sorával | `docs/plans/CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md`; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 7 nyitott besorolásról”) (2026-11-29, 3. pont) | kizárva |
| EX-059 | Manim (közösségi változat; matematikai animáció, LaTeX-képletek) | MIN | tulajdonosi döntés kell | mozis render-láncban nem; egy későbbi terv javasolhatja választható, külön folyamatban futó grafikagenerátorként (kész klipet ad át), tételenként döntéssel (D2) | `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` ([CFA4-RENDER-INTEGRATION-PLAN-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) A11; `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` („Döntések a 8 bites Python-videókönyvtárakról”) (2026-11-29) | kizárva |
| EX-060 | JPEG XS (ISO/IEC 21122; RFC 9134 `jxsv`; SVT-JPEG-XS és más kódoló/dekódoló) | SZAB, TULAJ | nem | élő stúdió ST 2110-22 és minden CFA4-csomag (a `cfa4`, a `cfa4-restricted-extras`, az AppImage, a Flatpak és a `tar.gz` is): a CFA4 semmilyen csomagjában nincs JPEG XS, mert a tulajdonos az extrákat is terjeszti; a -22 tömörített képe csak VC-2; az SDP-ellenőrző a `jxsv` folyamatot elutasítja, a `scripts/ci/check_no_jpegxs.py` a csomagokat és a build-szkripteket ellenőrzi | `docs/plans/CFA4-LIVE-STUDIO-001-ST2110.md` (D10, tulajdonosi döntés 2026-11-11); CFA4-LIVE-STUDIO-001 1.7 XII.5 (CFA4-Plans) | kizárva |

## Tulajdonosi döntések a besorolásokról

A besorolásokról szóló tulajdonosi döntések: [CFA4-EXCLUSION-REGISTER-001, „Döntések a 7 nyitott besorolásról”](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EXCLUSION-REGISTER-001.md)
(EX-042, EX-049, EX-050, EX-057, EX-058) és [„Döntések a 8 bites Python-videókönyvtárakról”](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EXCLUSION-REGISTER-001.md)
(EX-045, EX-046, EX-059), mindkettő 2026-11-29.

Tulajdonosi döntéshez kötött:

- **EX-059 Manim:** a mozis láncban nem használható; egy terv választható, külön folyamatban
  futó grafikagenerátorként javasolhatja, tételenként döntéssel (D2).

## Átvizsgálási jegyzőkönyv (R1)

**Alap:** `main` @ `4e6f9b0` (2026-11-28). **Hatókör:** `docs/plans/**`, `docs/adr/**`,
`docs/security/**`, `docs/audit/**`, `AGENTS.md`, `CLAUDE.md`, `VISION.md`, `docs/licensing.md`,
`docs/coordination.md`, `docs/agents.md`.

**Keresett kifejezések:** kizárva, kizárt, tilos, nem használható, nem preferált, elvetve,
elutasítva, nem építünk, nem kerül be, nem javasolt, helyett, nem vesszük át, nem veszi át,
forbidden, not allowed, never use, must not, excluded, never. **Találat:** 532 sor; az
adatvalidációs hibakódok (`*_FORBIDDEN`, `*_INVALID`) és a tranzakciós szabályok előszűrése után
521 sor.

**Kiszűrt találatcsoportok (nem technológiai kizárás):**

| Csoport | Példa | Miért nem tétel |
|---|---|---|
| Adatvalidáció, állapotgép | „üres időlap nem adható be”, „DTD/ENTITY elutasítva” | bemenet-ellenőrzés, nem technológia |
| Kódolási szabályok | `unwrap`/`unsafe` tilos, lebegőpontos másodperc tilos, `chrono` kötelező | `AGENTS.md` §0, `CLAUDE.md`; nem kizárt technológia |
| „Never crash” és hibakezelési mondatok | „never unwind into C” | szabály, nem technológia |
| Átnevezés, „X helyett Y” szerkezet | „`K<n>` helyett `KDN-<n>`” | nyelvi fordulat |
| Hatókörön kívüli funkció | ST 2112 OBID, ISDCF-regiszter, Smart Cut-részek várakozása | nem kizárás, csak nem tervezett |
| Szerepkör-korlát | a Valkey nem lehet tartós eseményforrás | a technológia használt, csak a szerepe korlátozott |
| Koordinációs és munkamenet-szabályok | gyűjtő-PR tilos, `--force` tilos | `docs/coordination.md`; nem technológia |
| Tesztek eredménye | a Smart Cut MKV-forrást elutasítja | mért viselkedés, nem kizárás |
| Tervezési döntés | CRDT az egész adatmodellre, csak online írás | architektúra-változat, nem külső technológia |
| Feloldott korábbi kizárás | SeamlessM4T, NLLB, MMS (CC-BY-NC) – áthúzva, választható | már nem kizárás (2026-11-07, 2026-11-08) |
