# CFA4-FFMPEG-BACKEND-R1 — Natív FFmpeg 9 médiabackend

> **Állapot:** tulajdonos által jóváhagyott, végleges megvalósítási terv (2026-10-27). **Nem** jelenti a funkció implementálását vagy a CI-kapuk teljesülését.
>
> **Célrepo:** [ubuntuokos/CinemaFundArchitecture4](https://github.com/ubuntuokos/CinemaFundArchitecture4)
> **Kiinduló `main`:** `85b4fc1d6d40d37df65282b177946aff64ec8b9d` (2026-10-27, ADR 0005 / #224 egyesítve).
> **Platform:** Ubuntu 26.04 LTS és grafikus változatai, kizárólag Linux AMD64 / x86_64.
> **Hatókör:** architektúra, függőségek, integrációs sorrend, tesztek, csomagolás és elfogadás.
> **Tulajdonosi döntés:** az eredeti integrációs javaslat és annak FF-00–FF-09 munkacsomagjai jóváhagyva.
>
> **Projektfájl (R1.14b):** ez a projekt egyetlen tervfájlja. A 15. fejezet az eredeti, részletes 2026-10-27-i terv (korábban `CFA4-FFMPEG-BACKEND-R1-2026-10-27.md`); a kötés-kiválasztást és a döntéseket érintő részekben ezen fájl 0.–14. fejezete, a legfrissebben elfogadott tulajdonosi döntéssel, felülírja a 15. fejezetet (CFA4-PLANS-DUPLIKACIO-001, 2.6).

## 0. Véglegesített döntések és határok

1. **A saját CFA4 Rust médiamotor az elsődleges.** Megmaradnak a saját demuxerek, kodekek, kompozitor, export, időzítés és projektmodell. Az FFmpeg nem második szerkesztőmotor.
2. **Egy FFmpeg-adapter:** `crates/ffmpeg`, Cargo-név `cfa4-ffmpeg`, az L5 rétegben. A médiafeladatok a meglévő `cfa4-route`, `cfa4-media`, `cfa4-codecs`, `cfa4-export` interfészeken keresztül jutnak hozzá; közvetlen FFmpeg-hívás a GUI-ból vagy a projektmodellből tilos.
3. **Kötelező cél ABI/runtime:** az első ellenőrzött cél az FFmpeg **9.0.2**; régebbi libav-könyvtárak nem fogadhatók el. Újabb 9.x kizárólag külön verzió-/ABI-/funkcionális validáció után.
4. **Kötés kiválasztása méréssel:** **nincs előre kijelölt elsődleges jelölt; az FF-01 mérése dönt** (tulajdonosi döntés, 2026-10-27; az ADR 0005 az `rsmedia`-t rögzíti). A két jelölt, `zmwangx/rust-ffmpeg` (`ffmpeg-next`) és `dromara/rsmedia` / `rsmpeg`, azonos feltételekkel mérendő. A WTFPL és a tranzitív függőségek licencellenőrzése kötelező. Egyetlen kötés kerülhet a végleges adapterbe.
5. **Hibahatár:** az FFmpeg C-könyvtárakat használó tényleges médiafeldolgozás külön, belső `cfa4-ffmpeg-worker` folyamatban történik; az adapter biztonságos, verziózott IPC-n át vezérli. A worker **nem** külön felhasználói alkalmazás, és **nem** FFmpeg CLI-wrapper.
6. **Nincs új, jogosulatlan `unsafe` kivétel:** a CFA4 adapterkódja biztonságos Rust; szükséges saját FFI esetén külön ADR, biztonsági és szabályzati döntés előzi meg az implementációt. A kiválasztott harmadik fél crate-jének saját FFI-jét külön auditálni kell.
7. **Natív Stream Copy, GOP Smart Cut, Smart Render:** végrehajtásuk a CFA4 saját Rust rendszerében marad; az FFmpeg nem válhat a két stream-copy garancia rejtett végrehajtójává, és nem hajthat végre észrevétlen újrakódolást.
8. **GPU és fallback:** feladatonként a már meglévő `cfa4-route` választ; saját utak → FFmpeg → GStreamer → saját CPU/szoftveres végső út, a képesség- és profilmátrix szerint. Méréssel indokolt, feladatspecifikus felülírás megengedett; hardveres kódolás továbbra is kifejezett felhasználói választás.
9. **Csomagolás:** a CFA4 FFmpeg 9.0.2 megosztott könyvtárai elkülönítve települnek; a rendszer FFmpeg-jét nem cseréljük le. GPLv3-kompatibilis build, `--enable-nonfree` nélkül. Az opcionális, szabadalmilag korlátozott komponensek a jóváhagyott `cfa4-restricted-extras` modellbe tartoznak.
10. **Nincs upstream módosítás:** minden CFA4-bővítés downstream történik; az upstream projekt változatlan.

## 1. Kapcsolódó, már elfogadott architektúra

- [ADR 0005 — FFmpeg/GStreamer médiahátterek](../adr/ADR-0005-media-backends.md): az elfogadott keret, kötelező sorrend és FFmpeg 9.0.2 minimum.
- [ADR 0004 — compute routing](../adr/ADR-0004-compute-routing.md): feladatalapú döntés és naplózható fallback.
- [ADR 0002 — GStreamer](../adr/ADR-0002-gstreamer-backend.md): GStreamer kiegészítő backend, nem FFmpeg-helyettesítő.
- [VISION.md](../../VISION.md): Qt6 az első felületi prioritás, saját Rust-motor, Linux AMD64, gyártófüggetlen gyorsítás.
- [AGENTS.md](../../AGENTS.md) és [CLAUDE.md](../../CLAUDE.md): biztonsági, minőségi és tiszta rétegezési szabályok.
- [Licencszabályzat](../licensing.md): GPL-3.0-or-later alap, elkülönített korlátozott extrák.
- [GOP Smart Cut terv](GOP-SMART-CUT-2026-10-27.md) és [Smart Render terv](SMART-RENDER-2026-10-27.md): natív exportfolyamat.
- A folyamatban lévő CFA4-SCE-001 v1.5 és WP-00/WP-01/WP-02 dokumentációja/PR-jei a saját Smart Editre vonatkoznak: **nem** képezik az FFmpeg adapter kódfüggőségét.

**Állapotkód:** `IMPLEMENTED` = összevont és igazolt forráskód, `PR_OPEN` = még nem a `main`, `PLANNED` = e tervben vállalt munka, `BLOCKED` = feltétel teljesítéséig tiltott. A terv státusza nem azonos a funkció állapotával.

A vizsgált `main`:
- `cfa4-route`: **IMPLEMENTED**, a `routing.toml` már tartalmazza a tervezett `ffmpeg` backendet.
- `cfa4-gstreamer`: **IMPLEMENTED**, opcionális médiafelfedezés és import-fallback; encode/capture további fázis.
- `cfa4-media/src/fallback.rs`: **IMPLEMENTED**, regisztrációs sorrendű import fallback.
- `cfa4-platform`: **IMPLEMENTED**, Linux hardveres dekódoló és NVENC-kódoló útvonalak.
- `cfa4-ffmpeg` és `ffmpeg-next` a munkaterületben: **PLANNED**, jelenleg nincs.
- Natív Smart Edit-végrehajtás: terve egyesítve (#222), a további fejlesztési PR-ek (#215, #216, #219) önmagukban nem tekinthetők egyesített megvalósításnak.
- A Qt6 már átvette az idővonalat, a forrásmonitort, az exportpanelt és az effektvezérlés több elemét; az egui befagyasztva. Új funkció UI-ja kizárólag Qt6.

## 2. Kötésértékelés és kötelező döntési kapu (FF-01)

| Kritérium | `ffmpeg-next` | `rsmedia/rsmpeg` |
|---|---|---|
| Modell | FFmpeg-hez közeli Rust wrapper | Magasabb szintű médiaszolgáltatások |
| CFA4 saját absztrakcióival átfedés | Kisebb | Nagyobb |
| FFmpeg 9 API | Upstream FFmpeg 9 CI és 9.0.1 forrás; helyi 9.0.2 teszt kell | FFmpeg 9 feature; pontos fork/revízió ellenőrizendő |
| Stream/packet hozzáférés | Közvetlenebb | Magasabb szintű és alacsonyabb szintű elérési út |
| Függőségi jogállás | WTFPL (`ffmpeg-next`, `ffmpeg-sys-next`): jelenleg a CFA4 deny listán nincs | MIT/Apache wrapper; pontos tranzitív ellenőrzés |
| Kockázat | FFI és helyenként low-level műveletek | Git-függőség, eltérő saját pipeline-fogalmak |

Tulajdonosi döntés (2026-10-27): **nincs előre kijelölt elsődleges jelölt; az FF-01 mérése dönt** (ADR 0005: `rsmedia`; az ADR-t csak akkor kell igazítani, ha a mérés az `ffmpeg-next`-et választja). Az `ffmpeg-next` egyike a két tesztjelöltnek, **nem előre jóváhagyott Cargo-függőség**. A GitHub-forrásban ellenőrzött `ffmpeg-next` verzió 9.0.1; a publikált és a forráskód-verzió külön rögzítendő. A `ffmpeg-sys-next` külön frissülhet: a lockfile és `cargo tree` dönti el, hogy valójában mit építünk.

**FF-01 PASS feltétele:** a kiválasztott egyetlen kötés FFmpeg 9.0.2 libav-könyvtárakkal `cargo build/test/clippy` kapukat teljesít, a szükséges decode/encode/demux/remux/seek API-kat teszt bizonyítja, a biztonsági és licenc/SBOM ellenőrzés dokumentált, és a fork/release pontos SHA/verziója rögzített. Ha bármelyik kapu bukik: másik kötés vizsgálata vagy `BLOCKED`; nincs csendes függőségi kivétel.

## 3. Rétegezés és komponensek

```text
Qt6/PySide6 GUI | cfa4-cli | Control/MCP
                |
           cfa4-engine
                |
    cfa4-route + capability/probe
                |
+---------------+--------------+---------------+
| CFA4 natív    | cfa4-ffmpeg  | cfa4-gstreamer|
| media/codecs  | (L5 adapter) | (L5)          |
| platform GPU  |              |               |
+---------------+------+-------+---------------+
                       |
                 verziózott IPC
                       |
              cfa4-ffmpeg-worker
                       |
      saját, elkülönített FFmpeg 9.0.2 .so
                |
       cfa4-export / render (közös workflow)
```

Az ábra **logikai integráció**, nem újraépített függőségi gráf: az L1–L4 crate-ek nem függhetnek az L5 FFmpeg crate-től. A felső L5/L6 réteg regisztrálja az adaptert a meglévő trait-ekhez, és onnan érhető el a `cfa4-media` és `cfa4-export` funkciója. A `cfa4-route` csak döntést hoz, FFmpeg-könyvtárat nem tölt be.

### Új tervezett útvonalak

- `crates/ffmpeg/Cargo.toml` — `cfa4-ffmpeg`, L5, kezdetben default feature nélkül.
- `crates/ffmpeg/src/probe.rs` — FFmpeg-verzió, konfiguráció, codec, hwaccel, licencek, ABI.
- `crates/ffmpeg/src/discovery.rs` — média-/stream-adatok, profilok, metadata.
- `crates/ffmpeg/src/source.rs` és `decode.rs` — `MediaSource`, `VideoDecoder` adapter.
- `crates/ffmpeg/src/encode.rs` és `mux.rs` — `VideoEncoder`, esetleges mux bridge.
- `crates/ffmpeg/src/frame.rs`, `timestamp.rs`, `metadata.rs` — CFA4 típuskonverzió.
- `crates/ffmpeg/src/route.rs` — `Backend` regisztráció és döntési indok.
- `crates/ffmpeg/src/error.rs`, `ipc.rs` — biztonságos hibák, vezérlőprotokoll.
- `apps/cfa4-ffmpeg-worker/` — belső folyamat a tényleges libav-kötéssel.

A fájlnevek tervezettek; megvalósításkor a meglévő interfészekhez igazítandók. Ugyanazt a funkciót két új crate nem implementálhatja.

### IPC-protokoll minimális követelménye

- Protokollverzió, verzió-/capability-handshake és explicit worker-build azonosító.
- Bounded, típusos request/response; validált elérési út, stream index, méret, timestamp és codec option.
- Decode, encode, probe, cancel, progress, error és shutdown műveletek.
- Műveletenkénti timeout, teljes worker-leállítás és újraindítás.
- Kezdetben korlátozott méretű chunk/frame átvitel; nagy felbontású megosztott memória csak külön mérés és jogosultság-/élettartam-audit után.
- Üzenetben nincs nyers FFmpeg pointer, memória- vagy fájlleíró korlátlan átadás.
- Nem megengedett nem megbízható bemenetből tetszőleges szűrőparancs, protokoll vagy hálózati URL automatikus futtatása.

## 4. A jelenlegi import-fallback és route összehangolása

A `cfa4-media/src/fallback.rs` jelenleg regisztrációs sorrendben próbálkozik; a `cfa4-route` feladatalapú sorrendje ettől eltérhet. **Ezt egyetlen döntéssé kell összevezetni**:

1. Beépített CFA4 megnyitó kísérlete.
2. `Unsupported`/`Decode` vagy hiányos videó esetén az L5/L6 regisztrációs réteg kikéri a `cfa4-route` döntését.
3. A router által jóváhagyott, ténylegesen rendelkezésre álló FFmpeg/GStreamer háttér sorrendben következik.
4. I/O, jogosultsági vagy offline médiahiba nem válthat át automatikusan másik decoderre.
5. Minden elutasítás `Declined`/log/`perf.stats` rekordban megjelenik.
6. Ha a natív megnyitás helyes, az alternatív háttér nem ronthatja el.

A `routing.toml` meglévő feladatsorait kell bővíteni; új, párhuzamos routing motor nem létesül. Profil- és színmélység-próba hiányában nem szabad `Supported` eredményt visszaadni.

## 5. Időzítés, kép/hang és formátumintegritás

**Időalap:** `cfa4_time::Tick` = 254 016 000 000 tick/s. Az FFmpeg racionális timebase és a CFA4 `Tick` között **ellenőrzött `i128` köztes aritmetika** történjen; nincs f64-alapú szerkesztési matematika.

Megőrzendő:
- PTS és DTS, eredeti timebase, start offset, negatív PTS/DTS.
- B-frame decode/display reorder; open/closed GOP és a seek safe point.
- VFR és 33 bites MPEG-TS timestamp-wrap.
- AAC priming/padding; hangmintaszám, delay, channel layout és A/V szinkron.
- Pixel formátum, 8/10/12-bit, 4:2:0/4:2:2/4:4:4, alpha, SAR/DAR.
- Color primaries, matrix, range, transfer PQ/HLG, mastering/CLL, ICC ahol releváns.
- Codec extradata, side data, stream disposition és nyelvi/metaadat-jelzések.

**Tilos a rejtett minőségromlás.** Ha egy CFA4 Frame/Media típus a forrásformátumot nem tudja reprezentálni, az adott út `Unsupported` vagy explicit, felhasználó által kért konverzió; nem csendes 8-bit/4:2:0 normalizálás.

## 6. Funkcionális bevezetési prioritás

### Import/dekódolás (FF-04)

Első körben csak célzottan hiányzó professzionális formátumok:
- H.264 High 10, High 4:2:2, High 4:4:4 és interlaced/MBAFF/PAFF.
- HEVC RExt 4:2:2, 4:4:4, 12-bit.
- DV/DVCPRO, MPEG-4 Part 2 és WMV/VC-1, bizonyítottan szükséges profilokra.
- Más, csak FFmpeg által támogatott formátum esetén előbb codec/container/profile teszt.

A CFA4 meglévő H.264 8-bit, HEVC Main/Main 10, ProRes, DNx, AV1, JPEG 2000 és más natív dekódolói **nem kerülnek lecserélésre**.

### Kódolás/GPU (FF-06)

- VA-API alapú H.264/HEVC/AV1 encode AMD/Intel eszközön, csak valós init és encode+decode teszt után.
- Intel QSV / Vulkan Video / AV1 hardveres dekódolás csak az adott eszközön elérhető, igazolt profilokkal.
- Natív NVDEC/NVENC és a saját szoftveres encoder útvonalak regressziómentesek.
- A hardveres encode gyárilag opt-in; CPU-only működés teljes.
- A GPU-választás támogatási kijelentése nem alapulhat kizárólag encoderlista vagy PCI-vendor felismerésén.

### Konverzió/export (FF-07)

A meglévő `cfa4-export` exportjob, renderer, progress/cancel és atomic writer marad. Az FFmpeg a hiányzó encoder-, filter-, resampler- vagy konténerképességet adhatja; új export-munkasor vagy párhuzamos Qt6 exportfelület nem készül.

## 7. Stream Copy / Smart Cut / Smart Render: kötelező határ

A jóváhagyott `CFA4-SCE-001 v1.5` és a két külön `Bitazonos` / `Kompatibilis` stream-copy garancia **saját CFA4 végrehajtást** követel.

- **Bitazonos Stream Copy:** változatlan tömörített payload és sorrend; ha nem teljesíthető, elutasítás. FFmpeg bitstream-filter/újrakódolás nem használható a garancia megtartására.
- **Kompatibilis Stream Copy:** csak az előre megengedett container/timestamp/metadata transzformációk; nincs néma újrakódolás.
- **GOP Smart Cut:** saját GOP/függőség-index, safe point, határ-újrakódolás; saját mux/packet copy.
- **Smart Render:** saját timeline planner és végrehajtó; FFmpeg codec-művelet csak explicit képességként, nem a teljes szakasztervezés helyett.
- **MPEG-TS/M2TS mux:** külön jóváhagyott natív CFA4 fejlesztés, nem FFmpeg-muxerre áttolt kötelezettség.
- **Auto mód:** csak javaslatot tehet; re-encode előtt kifejezett megerősítés.

Kapcsolódó fejlesztési munkákat/PR-eket nem kell az FFmpeg miatt újranyitni vagy megszakítani. FFmpeg import/decode profilok hozzáadhatók később, de ettől a Smart Copy képességek nem válhatnak automatikusan `Supported`-dé.

## 8. Biztonság, fallback és hibaállapotok

- A fő alkalmazás **FFmpeg nélkül is indul**; a worker-hiány `Unavailable`, nem linker/crash.
- A workerben történő natív hibát a főfolyamat izoláltan érzékeli, naplózza és kezelhető hibaként jelzi.
- Max. streamszám, képméret, felbontás, demux byte-size, időkód, csomaghossz, allokáció és időkorlát konfigurált; bemenet ellenséges.
- Nem fogadunk tetszőleges network protocol/probing URL-t automatikusan; az első kör helyi fájlokra korlátozott.
- Az eredeti média érintetlen marad, a végleges export kizárólag ellenőrzés és atomikus commit után kerül a helyére.
- Dekódolás újraindítható a következő backenddel, a codec állapotának újraépítésével.
- Félkész export nem folytatható észrevétlenül másik encoderrel; a temp kimenetet vissza kell vonni és a műveletet újra kell kezdeni.
- Crash, cancel, timeout, lemezmegtelés, könyvtárhiány, sérült packet, nem dekódolható stream és process-kill mind kap szintetikus regressziótesztet.

## 9. Runtime, licenc, disztribúció

### FFmpeg 9.0.2 build

- Reprodukálható, verziózott forrás és build recept; FFmpeg-forráskód nem kerül a CFA4 Git repóba.
- `--enable-gpl --enable-version3 --disable-nonfree`, FFmpeg-kötések és külső codec-könyvtárak pontos licence auditált.
- Az alapcsomag x264/x265 nélkül is funkcionálisan működik.
- `cfa4-restricted-extras` csak explicit felhasználói megerősítéssel, külön kompatibilis FFmpeg libav builddel vagy elkülönített workerrel; a dinamikus `libx264` telepítése önmagában nem aktiválja egy azt nélkülöző build encoderét.
- Az FFmpeg runtime és a CI külső orákulum **külön forrás/build/teszt-artefaktum**; nem szabad összekeverni.

### DEB

FFmpeg megosztott könyvtárak például `/opt/cfa4/ffmpeg-9.0.2/lib` alatt, ellenőrzött `RUNPATH`-szal; nem írhatják felül a rendszer `/usr/lib` FFmpeg-jét. A worker hiánya nem akadályozhatja a fő alkalmazás indulását.

### AppImage

AppDir-be kerülő elkülönített libav; relatív betöltési útvonal, `/opt` függőség nélkül, a rendszer FFmpeg-jének módosítása nélkül.

### Flatpak

Az alkalmazási sandbox saját FFmpeg runtime-ja, a Flatpak-jogosultságokkal és terjesztési/licencfeltételekkel összhangban.

### Ellenőrzések

`readelf -d`, `ldd`, `pkg-config`, ténylegesen betöltött libav verzió/fájlút, build flags, codec/hwaccel `probe()`, `NOTICE`/attribution/SBOM, nulla nem jóváhagyott külső Git-függőség.

**A `ffmpeg -version` CLI nem bizonyíték a worker által betöltött libav verziójára.**

## 10. Végrehajtási munkacsomagok

| ID | Feladat | Kimenet | Kötelező kapu |
|---|---|---|---|
| **FF-00** | Szabályok és ADR összhangja | AGENTS/CLAUDE/VISION/licenc politika feloldása | Nincs kötelező szabályütközés |
| **FF-01** | Wrapper és FFmpeg 9.0.2 ABI kiválasztása | Reprodukálható `ffmpeg-next` vs. `rsmedia/rsmpeg` audit | Egy kötés, lock, cargo-deny PASS |
| **FF-02** | `cfa4-ffmpeg` adapter alap | L5 crate, feature, probe, errors | FFmpeg nélkül teljes build és teszt |
| **FF-03** | Izolált `cfa4-ffmpeg-worker` | Verziózott IPC + process supervision | Worker-kill nem omlasztja össze GUI-t |
| **FF-04** | Import és decode | `MediaSource`, timestamp, frame/meta | Profilonként E2E + natív regresszió |
| **FF-05** | Egységes routing/fallback | Router-regisztráció, legacy fallback illesztés | Megismételhető döntés és napló |
| **FF-06** | Kódolás/GPU | `VideoEncoder`, VA-API/QSV/NVENC próba | HW+CPU oracle, nincs gyártói kizárás |
| **FF-07** | Export és konverzió | Export adapter, cancel, atomic writer | Import→export→reimport PASS |
| **FF-08** | DEB/Flatpak/AppImage | Izolált FFmpeg 9.0.2 runtime | Loader/licenc/csomag E2E |
| **FF-09** | Teljes regresszió | Qt6, CLI, media E2E, hibaforgatókönyvek | Kötelező CI + célgépes bizonyíték |

**Sorrend:** FF-00 → FF-01 → FF-02 → FF-03 → FF-04 → FF-05 → FF-06 → FF-07 → FF-08 → FF-09. Az FF-06 utáni codec-specifikus munkák a közös API stabilizálása után párhuzamosíthatók.

Minden munkacsomag önálló, kis PR, saját teszttel és visszavonási lehetőséggel. A dokumentum jóváhagyása **nem** jelent felhatalmazást a hiányzó minőségi/licenckapuk megkerülésére.

## 11. Tesztmátrix és igazolási bizonyíték

| Tesztosztály | Minta / környezet | PASS feltétel |
|---|---|---|
| Natív regresszió | H.264 8-bit, HEVC Main/Main10, AV1 Main, ProRes, DNx, MXF | Korábban igazolt kimenet nem romlik |
| Hiányzó professzionális import | H.264 High10/422/444/interlaced; HEVC RExt 422/444/12bit | Pontos profil- és mintamélység-egyezés |
| További formátumok | DV/DVCPRO, MPEG-4 Part 2, WMV/VC-1 | Hibamentes import és helyes seek |
| Időzítés | VFR, B-frame, negatív PTS, TS wrap, audio priming | PTS/DTS és A/V mintapontosság igazolt |
| Kép- és HDR-metadata | PQ/HLG, full/limited range, alpha, SAR | Nincs néma konverzió/metaadatvesztés |
| GPU | Nvidia, AMD, Intel / szintetikus kihagyás | Csak valós képesség; mindig CPU-fallback |
| Crash/fault | sérült bitstream, worker-kill, timeout, disk full | GUI/projekt túlél, temp cleanup |
| Stream Copy & Smart Edit | saját fejlesztések referenciatesztjei | FFmpeg nélkül is átmennek |
| Csomag | DEB/Flatpak/AppImage | Saját libav, rendszer könyvtár érintetlen |
| Futtatás FFmpeg nélkül | worker nincs vagy disabled | Natív és GStreamer utak működnek |

Kötelező ellenőrzések az aktuális CI szabályoknak megfelelően:
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`;
- `cargo xtask layers`, `cargo xtask assets`, `cargo deny check licenses sources advisories`;
- az új crate/worker célzott buildje és a FFmpeg 9.0.2 célzott oracle/E2E tesztek;
- Qt6/PySide6 regresszió, CLI/control tesztek és export-reimport;
- kiadott csomagok loader- és licenctesztjei.

A CFA4 automatikus PR/push kapuja a jelenlegi szabály szerint gyors, nem fordít; teljes validáció a dokumentált manuális workflow/PR `cfa4-full-validation` címkével indul. A lokálisan hiányzó FFmpeg- orákulumtesztet nem szabad sikeresnek feltüntetni.

## 12. Részletes elfogadási kritériumok

- [ ] Az ADR 0005 és AGENTS/CLAUDE/licenc szabályok a termékbeli FFmpeg-háttérre egységesek.
- [ ] A wrapper licenc- és verzióauditja, commit/release rögzítése kész.
- [ ] A kiválasztott kötés FFmpeg 9.0.2 mellett tesztelt; nincs nem ellenőrzött ABI.
- [ ] A CFA4 **FFmpeg nélkül is fordul és elindul**.
- [ ] A worker összeomlása nem veszít projektet és nem omlasztja a főfolyamatot.
- [ ] Egyetlen központi route/fallback döntés van, naplózott elutasításokkal.
- [ ] A professzionális profilok, időbélyegek, HDR és hangmetadata megfelelősége igazolt.
- [ ] AMD/Intel/NVIDIA út, ahol támogatott, illetve CPU fallback igazolt.
- [ ] A natív Stream Copy/Smart Cut/Smart Render teljesen független marad.
- [ ] A Qt6 import-export-reimport végponttól végpontig validált.
- [ ] A DEB, AppImage és Flatpak nem cseréli le az Ubuntu rendszer-FFmpeg-jét.
- [ ] A licencek, SBOM, notice, Cargo deny és teljes kiadási tesztkapuk PASS állapotúak.

## 13. Kockázatok, leállási és visszavonási szabályok

| Kockázat | Kezelés |
|---|---|
| WTFPL nem felel meg a `deny.toml`-nak | Licencdöntés; másik wrapper, ha nem engedélyezhető |
| Dinamikus FFmpeg ABI eltérés | Worker runtime verzió-/szimbólum- és linkellenőrzés, művelet letiltása |
| Natív C crash | Process-határ és hibatűrő IPC |
| Szín/HDR adatvesztés | Profilmátrix és explicit `Unsupported` |
| GPU-gyártóhoz kötött hiány | Route/képesség probe + CPU-fallback |
| Rejtett, második exportlánc | A `cfa4-export` egyetlen job/execution path marad |
| Smart Edit garanciák sérülése | Smart Edit natív, izolált céltesztjei kötelezők |
| GStreamer fallback ütközés | Egyetlen router sorrend + előre rögzített hibapolitika |
| Rendszer FFmpeg felülírása | Saját `RUNPATH`, sandbox/bundle izoláció és kiadási teszt |
| Szabadalmilag korlátozott kodek | Explicit telepítés külön csomagból, licenc- és működési próba |

Hibás PR nem olvasztható egybe; rollback a korábbi natív backend útvonalra. Már használt, stabil saját médiakomponenst nem szabad kizárólag helyettesítő FFmpeg út miatt eltávolítani.

## 14. Definition of Done és indulási pont

**Az R1 terv végleges**, a megvalósítás státusza **NOT_STARTED** mindaddig, amíg önálló bizonyítékkal rendelkező kód-PR-ek nem jelennek meg. A munkacsomagok `PASS` státusza kizárólag konkrét teszteredmény, CI-run és célgépes futtatási bizonyíték alapján rögzíthető.

**Első végrehajtási csomag: FF-00 + FF-01.** Az ADR- és szabálykonzisztencia, WTFPL/licenc-kapu, kötés és FFmpeg 9.0.2 ABI-prototípus nélkül semmilyen termékbeli `ffmpeg-next`/rsmpeg függőséget nem szabad véglegesíteni.

**A jóváhagyott terv célja:** a CFA4 saját Rust médiamotorja mellett célzott, profi formátumokat lefedő FFmpeg 9 háttér működjön, biztonságosan, visszavonhatóan és az új natív Smart Edit funkcióktól függetlenül.

---

**Dokumentum verziója:** R1 FINAL · **Jóváhagyva:** 2026-10-27 · **Kódváltoztatás:** a terv közzététele nem módosít médiamotort vagy buildfüggőséget.

---

## 15. Eredeti részletes terv (2026-10-27)

A következő a korábbi `CFA4-FFMPEG-BACKEND-R1-2026-10-27.md` változatlan szövege (a fejezetcímek egy szinttel lejjebb kerültek, a számozás a saját 1.–13. fejezeteié). Elsőbbség: a 0.–14. fejezet; különösen a kötés-kiválasztás a 0. fejezet 4. pontja és a lenti „Tulajdonosi döntés (2026-10-27)” szerint, azaz nincs előre kijelölt elsődleges jelölt.

### FFmpeg 9.0.2 natív integráció – végrehajtási terv

**Verzió:** R1  
**Dátum:** 2026-10-27  
**Státusz:** Megvalósításra javasolt terv  
**CFA4 repository:** https://github.com/ubuntuokos/CinemaFundArchitecture4  
**Vizsgált main:** `2f0371fc2e45`  
**Cél:** a CFA4 natív Rust médiamotorjának kiegészítése FFmpeg 9.0.2-alapú funkciókkal, a meglévő architektúra és fejlesztések megőrzésével.  
**Kapcsolódó tervek:** [ADR 0005](../adr/ADR-0005-media-backends.md), [CFA4-SCE-001 v1.5](CFA4-SCE-001.md), [GOP-alapú Smart Cut](GOP-SMART-CUT-2026-10-27.md), [Smart Render](SMART-RENDER-2026-10-27.md)

> **Állapot-megjegyzés (2026-10-27, a repóba emeléskor):** a tulajdonos által megadott terv szövege
> változatlan; e megjegyzésen kívül két módosítás történt: az upstream ős nevét a repository függetlenségi szabálya miatt
> (`python/tests/test_independence.py`) általános megnevezés helyettesíti, és a 2. fejezet PR-táblázata
> a #224 állapotát frissíti. A 3. fejezet wrapper-jelöltjét a tulajdonos 2026-10-27-i döntése semlegesítette. A #224 2026-10-27-én egyesült (`85b4fc1`): az ADR 0005 a `main`-ben van,
> az `AGENTS.md` és a `CLAUDE.md` a tervezett `cfa4-ffmpeg` crate-en keresztül, a `VISION.md` kiegészítő
> háttérmotorként engedi az FFmpeg ≥ 9.0.2-t. Az FF-00-ból így a licencvizsgálat (WTFPL nincs a `deny.toml`
> listáján), a worker/FFI biztonsági határ dokumentálása és a Smart Cut különválasztásának rögzítése
> marad. A CFA4-SCE-001 v1.5 „FFmpeg csak CI-orákulum” szabálya a Stream Copy, GOP Smart Cut, Smart
> Render és a natív MPEG-TS muxer végrehajtására vonatkozik, összhangban e terv 9. fejezetével.

---

### 1. Kötelező technológiai keretek

| Terület | Követelmény |
|---|---|
| Operációs rendszer | Ubuntu 26.04 LTS és változatai |
| Architektúra | Linux AMD64 / x86_64 |
| Rust | CFA4 toolchain: 1.97.1 |
| Fő médiamotor | CFA4 saját Rust médiamotor |
| FFmpeg | Minimum 9.0.2 |
| Integráció | Rust API és natív FFmpeg-könyvtárak |
| Alternatív médiamotor | Meglévő GStreamer |
| Útválasztás | `cfa4-route` |
| Felület | Qt6 / PySide6 |
| Licenc | CFA4: GPL-3.0-or-later |
| Csomagolás | DEB, Flatpak, AppImage |
| GPU | NVIDIA, AMD, Intel; CPU fallback |
| Conda | Nem alkalmazható |
| Windows/macOS/Android | Nem célplatform |

Az upstream (örökölt ős) projekt változatlan marad. Minden módosítás kizárólag a CFA4-ben történik.

#### Alapelvek

1. A meglévő saját Rust kodekek és médiakomponensek megmaradnak.
2. Nem épül második szerkesztőmotor vagy párhuzamos exportvezérlő.
3. A médiaháttereket a meglévő CFA4 infrastruktúrán keresztül kell elérni.
4. A hiányzó képességeket FFmpeg-ből egészítjük ki, nem írjuk újra indokolatlanul.
5. A már igazolt saját dekódolókat és enkódereket csak tesztelt előny esetén válthatja fel egy alternatív útvonal.
6. Az FFmpeg nem módosíthatja a CFA4 projekt- és időzítésmodelljét.
7. Hibás vagy hiányzó FFmpeg esetén a CFA4 főalkalmazásnak működőképesnek kell maradnia.
8. Smart Cut/Smart Render alatt nincs automatikus, felhasználó elől rejtett újrakódolás.

---

### 2. Ellenőrzött CFA4 kiindulási állapot

#### Meglévő rendszerek

- `crates/route`: központi GPU/NPU/CPU feladatútválasztó.
- `crates/gstreamer`: opcionális GStreamer backend, médiafelismerés és import.
- `crates/platform`: natív Linux hardveres dekódolás és NVENC integráció.
- `crates/media`: médiaforrások és fallback-regisztráció.
- `crates/codecs`: saját kodekek és GOP-dekódolási infrastruktúra.
- `crates/export`: saját kódolási, renderelési és muxolási rendszer.
- `crates/render`: natív CPU/GPU kompozitor.
- `crates/isobmff`, `matroska`, `mxf`, `mpegts`: saját konténerkezelés.
- `python/cfa4_qt`: Qt6 szerkesztőfelület.

A `cfa4-route` táblájában már szerepel az `ffmpeg` háttér, de végrehajtó implementáció még nincs hozzá.

A `cfa4-media` fallback-regisztere több háttér kezelésére alkalmas, de a sorrend jelenleg regisztrációs sorrendhez kötött. Ezt össze kell hangolni a központi útválasztóval.

#### Kapcsolódó PR-ek

| PR | Tárgy | Ellenőrzött állapot |
|---|---|---|
| #224 | ADR 0005 – médiahátterek | Egyesítve (2026-10-27, `85b4fc1`) |
| #222 | GOP Smart Cut / Smart Render tervek | Egyesítve |
| #228 | CFA4-SCE-001 v1.5 végleges terv | Nyitott |
| #229 | Smart Cut R1 terv összehangolása | Nyitott |
| #215 | Smart Edit kiindulási audit | Nyitott |
| #216 | Smart Edit Capability Registry | Nyitott |
| #219 | MPEG-2 és H.264 GOP-indexelő | Nyitott |

Az új FFmpeg-integráció nem készíthet második Capability Registryt, GOP-indexelőt vagy export-plannert.

#### Dokumentációs szabályütközések

A jelenlegi `AGENTS.md` és `CLAUDE.md` az FFmpeg-et még csak külső tesztorákulumként engedi használni.

Az ADR 0005 ezzel szemben már megengedi a natív FFmpeg-háttér tervezett termékbeli integrációját.

Az új szabály csak a #224 megfelelő egyesítése, valamint a kötelező fejlesztői szabályok összehangolása után alkalmazható.

---

### 3. A Rust–FFmpeg kötés kiválasztása

#### Jelöltek

**A – rust-ffmpeg / ffmpeg-next**

Repository: https://github.com/zmwangx/rust-ffmpeg

- Közvetlen Rust wrapper a natív FFmpeg-könyvtárakhoz.
- FFmpeg 9 támogatás.
- Saját demux, decode, encode és filtervezérlés.
- Alacsony szintű hozzáférés a médiacsomagokhoz.
- Viszonylag könnyen illeszthető a CFA4 egyedi absztrakcióihoz.
- A crate elsősorban karbantartási üzemmódban működik.

Ellenőrzött verzióállapot:
- crates.io `ffmpeg-next`: 9.0.0
- GitHub-forrás: 9.0.1
- crates.io `ffmpeg-sys-next`: 9.0.1
- FFmpeg célverzió: 9.0.2

**B – rsmedia / rsmpeg**

Repository: https://github.com/dromara/rsmedia

- Magasabb szintű Rust médiakezelés.
- FFmpeg 9 támogatási útvonal.
- Integrált dekódolási, kódolási és remuxolási API-k.
- Készebb media-pipeline építőelemek.
- Hátránya, hogy az absztrakciói részben átfednek a CFA4 meglévő rendszereivel.
- A vizsgált `rsmedia` verzió Git-függőségen keresztül hivatkozik az `rsmpeg` egy forkjára.

#### Javasolt kiválasztási eljárás

Mindkét jelöltet ugyanazzal az FFmpeg 9.0.2 builddel kell kipróbálni, egymástól izolált teszt-crate-ekben.

A vizsgálat összehasonlítja:

1. Fordíthatóság Rust 1.97.1 alatt.
2. H.264/HEVC/AV1 dekódolási API-t.
3. 10/12 bites és 4:2:2/4:4:4 formátumok megőrzését.
4. DTS/PTS és codec extradata kezelését.
5. Remux és csomagszintű hozzáférést.
6. GPU-API és hardveres enkóder kezelését.
7. Memóriaélettartam- és szálbiztonságot.
8. Licenc- és függőségi megfelelőséget.
9. Futásidejű hibák kezelését.
10. A szükséges CFA4-specifikus adapterkód mennyiségét.

**Tulajdonosi döntés (2026-10-27): nincs előre kijelölt elsődleges jelölt; az FF-01 mérése dönt.**

Az eredeti javaslat az `ffmpeg-next`-et nevezte meg elsődlegesnek a közvetlenebb API miatt, az elfogadott ADR 0005 viszont az rsmediát rögzíti („az FFmpeg-háttér (rsmedia) a kiadott csomagokba is bekerül”). A két jelöltet az FF-01 azonos feltételekkel hasonlítja össze; az ADR 0005-öt csak az FF-01 eredménye után kell igazítani, ha a mérés az `ffmpeg-next`-et választja. A kiválasztás csak a licenc- és fordítási kapu teljesülése után véglegesíthető.

A `ffmpeg-next` és `ffmpeg-sys-next` WTFPL licencű. A WTFPL nincs a jelenlegi `deny.toml` engedélyezési listájában. Az átvétel előtt külön licencellenőrzés és dokumentált policy-módosítás szükséges. Ezt nem szabad automatikusan átírni.

Ha az `ffmpeg-next` licence nem fogadható el, az `rsmedia/rsmpeg` útvonalat kell választani, rögzített és auditált függőségekkel.

**Egyetlen FFmpeg-kötés kerülhet a végleges CFA4-adapterbe.** Párhuzamos wrapper-rendszer nem épülhet.

---

### 4. Végleges architekturális cél

A CFA4 teljes médiafolyamának felépítése:

**CFA4 Qt6 GUI / CLI / Control / MCP**

↓

**CFA4 Engine**

↓

**cfa4-route + egységes médiaképesség-nyilvántartás**

↓

- CFA4 natív Rust média- és kodekútvonal
- CFA4 platform GPU backend
- CFA4 FFmpeg 9.0.2 backend
- CFA4 GStreamer backend
- CFA4 szoftveres tartalék

↓

**Meglévő render/export pipeline**

A tényleges sorrend feladatonként és igazolt képesség alapján érvényesül, az ADR 0004 és ADR 0005 szabályai szerint.

#### Új komponensek

**`crates/ffmpeg/`**

Cargo-név: `cfa4-ffmpeg`

Réteg: L5.

Feladata:
- FFmpeg backend állapotának vizsgálata.
- Biztonságos médiainterfészek.
- FFmpeg-műveletek indítása.
- CFA4 adatmodell-konverzió.
- Hibák és képességek publikálása.
- Backend-regisztráció.

Javasolt modulok:

- `probe.rs`
- `backend.rs`
- `discovery.rs`
- `decode.rs`
- `encode.rs`
- `mux.rs`
- `filter.rs`
- `frames.rs`
- `timestamps.rs`
- `metadata.rs`
- `errors.rs`
- `ipc.rs`

**`apps/cfa4-ffmpeg-worker/`**

Opcionális, belső natív Rust segédfolyamat.

Feladata az FFmpeg C-könyvtárakat használó műveletek izolált végrehajtása.

Ez nem önálló felhasználói alkalmazás, nem külön GUI és nem `ffmpeg` CLI-meghívás.

#### Miért javasolt az elkülönített worker?

A Rust wrapper biztonságos API-ja sem akadályozza meg minden esetben, hogy egy natív C-könyvtár hibája megszakítsa a teljes folyamatot.

Az FFmpeg-feldolgozás külön folyamatban történő futtatása:

- csökkenti a CFA4 szerkesztő összeomlásának kockázatát;
- megengedi a worker újraindítását;
- elválasztja a natív könyvtárak betöltését a főalkalmazástól;
- lehetővé teszi, hogy a főalkalmazás hiányzó FFmpeg mellett is elinduljon.

A két komponens között típusos, verziózott és korlátozott méretű IPC-protokoll legyen. Az első implementáció vezérlőüzeneteket és korlátozott képkocka-/csomagátvitelt használjon; a nagy teljesítményű memóriamegosztást csak mérések után kell bevezetni.

A Smart Cut és Smart Render saját Rust-végrehajtása **nem függhet a workertől**.

---

### 5. FFmpeg verzió- és futtatókörnyezet-kezelés

#### Kötelező változat

FFmpeg 9.0.2 vagy megfelelően auditált, kompatibilis 9.x patch-verzió.

A kezdeti reprodukálható referencia pontosan FFmpeg 9.0.2.

#### Build

- Csak Linux AMD64.
- Megosztott FFmpeg-könyvtárak.
- GPLv3-kompatibilis konfiguráció.
- `--enable-gpl`
- `--enable-version3`
- `--disable-nonfree`
- Kezdetben x264/x265 nélküli alapbuild.
- A szükséges VA-API/Vulkan képességek külön ellenőrzéssel.
- Nincs rendszer FFmpeg-csere.

A build összes külső könyvtárának és licencének ellenőrzése kötelező.

#### Verzióvizsgálat

A `probe()` ellenőrizze:

- a ténylegesen betöltött libav könyvtárak verzióját;
- az egyes libav komponensek ABI-kompatibilitását;
- az FFmpeg build konfigurációját;
- a szükséges dekódereket és enkódereket;
- a hardveres gyorsítási képességeket;
- a tényleges könyvtárbetöltési útvonalat.

Nem elegendő az `ffmpeg -version` parancs kimenete: az nem bizonyítja, hogy a CFA4 ugyanazokat a megosztott könyvtárakat használja.

#### Verziórögzítés

A kiválasztott Rust wrapper:
- pontos release-verzióval vagy commit SHA-val rögzítendő;
- átmeneti Git-tesztfüggőségből csak auditált, reprodukálható kiadási függőség lehet;
- külön SBOM- és licencnyilvántartási bejegyzést kap.

---

### 6. MediaBackend adapter

#### Kötelező interfészek

Az FFmpeg-adapter a meglévő CFA4 interfészeket valósítsa meg, vagy azokhoz biztosítson adaptert:

- `MediaSource`
- `VideoDecoder`
- `VideoEncoder`
- Audio-dekódolási és kódolási interfészek
- Konténer-demux/mux szolgáltatások
- Filter/feldolgozó interfészek
- Backend capability/probe

A CFA4 projektmodellje nem függhet FFmpeg-specifikus típusoktól.

#### Időzítés

Minden FFmpeg időbélyeg a CFA4 pontos időmodelljére legyen leképezve.

Alap:
`cfa4_time::Tick`

Követelmények:
- racionális timebase megőrzése;
- ellenőrzött `i128` köztes műveletek;
- DTS és PTS külön kezelése;
- B-frame reorder;
- negatív kezdő PTS/DTS;
- hiányzó időbélyeg;
- változó képkockasebesség;
- MPEG-TS timestamp wrap;
- audio encoder delay, priming és padding.

Szerkesztési időzítésben lebegőpontos másodperc nem használható elsődleges reprezentációként.

#### Képkocka- és metaadatkezelés

A dekódolt média CFA4-formátumba történő átalakításakor meg kell őrizni:

- felbontás és sample aspect ratio;
- 8/10/12 bites mintamélység;
- 4:2:0, 4:2:2 és 4:4:4 chroma;
- alpha, ha támogatott;
- color primaries;
- transfer characteristics;
- matrix coefficients;
- teljes/korlátozott színtartomány;
- PQ/HLG és HDR mastering metadata;
- pixel- és hangminták időzítése;
- audio channel layout;
- codec extradata és szükséges side data.

Ha a CFA4 aktuális `Frame` típusa nem tud veszteségmentesen átvenni egy formátumot, az adapter nem végezhet észrevétlen 8 bites konverziót. Előbb megfelelő típusbővítés vagy explicit, felhasználó által engedélyezett konverzió szükséges.

---

### 7. Kapcsolat a cfa4-route rendszerrel

A meglévő `cfa4-route` marad az egyetlen központi útválasztó.

Az FFmpeg backend `ffmpeg` azonosítóval regisztrálódik.

#### Példafeladatok

- `video.decode.h264`
- `video.decode.hevc`
- `video.decode.av1`
- `video.encode.h264`
- `video.encode.hevc`
- `video.encode.av1`

A demux, médiafelismerés és filterfeldolgozás további képességeit a meglévő média- és backend-interfészeken keresztül kell kezelni. Új útválasztó-család csak akkor létesülhet, ha a jelenlegi modell bizonyítottan elégtelen.

#### Kötelező döntési szabály

A backend kiválasztása az alábbiaktól függjön:

1. Támogatja-e a műveletet?
2. Támogatja-e a pontos profilt?
3. Megőrzi-e a szükséges formátumot és metaadatokat?
4. Van-e megfelelő GPU vagy CPU végrehajtási út?
5. Teljesülnek-e a licenc- és runtime-követelmények?
6. Átment-e az adott képesség a tesztkapun?
7. A választás megfelel-e a felhasználó beállításának?

A `routing.toml` már tartalmazza az FFmpeg helyét. A háttér csak sikeres próba után kaphat működőképes státuszt.

#### MediaSource fallback

A meglévő `crates/media/src/fallback.rs` regisztrációs mechanizmusát össze kell hangolni a routerrel:

- Natív megnyitás elsőként.
- FFmpeg és GStreamer sorrendje a router döntése szerint.
- I/O-hibára és offline médiára nem indul automatikus másik dekóder.
- Ha a natív megnyitás már helyes médiaeredményt ad, a fallback nem ronthatja el.
- Minden választás és elutasítás oka naplózandó.

A két útválasztási mechanizmus nem adhat egymásnak ellentmondó eredményt.

---

### 8. A FFmpeg elsőként megvalósítandó képességei

#### R1 – Import és dekódolási kiegészítések

Elsődlegesen azokat a hiányokat kell kezelni, amelyek ma akadályozzák a professzionális média importálását:

| Terület | Javasolt FFmpeg-feladat |
|---|---|
| H.264 High 10 | Kiegészítő dekódolás |
| H.264 High 4:2:2 / 4:4:4 | Kiegészítő dekódolás |
| H.264 interlaced/MBAFF/PAFF | Kiegészítő dekódolás |
| HEVC RExt | Hiányzó 4:2:2/4:4:4/12-bit profilok |
| DV/DVCPRO | Import |
| MPEG-4 Part 2 | Import |
| WMV/VC-1 | Import |
| Egyéb FFmpeg által kezelt konténerek | Csak igazolt fallback |

Minden profil külön képességként szerepeljen, ne általános „H.264 támogatott” állapotként.

A meglévő ProRes, DNx, AV1, JPEG 2000 és más saját dekódolók megmaradnak. Ezek helyettesítésére nincs automatikus felhatalmazás.

#### R2 – Hardveres kódolás és dekódolás

- FFmpeg VA-API kódolási lehetőségek AMD/Intel gépeken.
- Intel QSV támogatás, ha az adott FFmpeg-build és rendszer ténylegesen biztosítja.
- FFmpeg Vulkan Video képességek vizsgálata.
- AV1 hardveres dekódolás, ahol a GPU támogatja.
- Meglévő NVDEC/NVENC CFA4 útvonal regressziómentes megtartása.
- CPU fallback.

Az adott GPU képessége nem következtethető kizárólag az FFmpeg encoder/decoder listájából. Valós inicializálási és mintafeldolgozási próba szükséges.

#### R3 – Formátumkonverzió

- Natív konténerkonverzió kiegészítése.
- FFmpeg filtergráfok használata, ahol a saját motor még nem rendelkezik megfelelő feldolgozóval.
- Hangformátumok konverziója.
- Átméretezés és pixel-formátum átalakítás.
- Professzionális bitmélység- és HDR-megőrzés.

Nem készül új párhuzamos képfeldolgozó vagy effektvezérlő.

---

### 9. Smart Cut, Stream Copy és Smart Render elhatárolása

A következő projektek különállóan megmaradnak:

- `CFA4-SCE-001 v1.5`
- GOP Smart Cut
- Smart Render
- Strict / Compatible Stream Copy
- Natív MPEG-TS/M2TS muxer

**Ezek végrehajtó motorja a CFA4 saját Rust-motorja.**

Az FFmpeg-adapter nem helyettesíti:
- a saját GOP-indexelőt;
- a referenciafüggőség-vizsgálatot;
- a Stream Copy garanciáinak ellenőrzését;
- a Smart Render szakasztervezőt;
- a natív muxereket;
- az atomi exportírót.

A `cfa4-smart-edit` képességmodellje és a `cfa4-route` backend-döntése egységesen legyen felhasználva, de a kettő eltérő felelőssége maradjon világos.

#### Bitazonos Stream Copy

A szigorú módot kizárólag az igazolt natív CFA4 csomagmásolás teljesítheti.

Ha FFmpeg bitstream-filter, transzkódoló vagy egyéb payload-módosító művelet kellene, a Strict mód nem engedélyezhető.

#### Kompatibilis Stream Copy

A szükséges konténer- és időbélyeg-módosításokat a jóváhagyott szabályok szerint lehet elvégezni. A másolt tömörített payload integritását külön kell igazolni.

A mód nem változhat automatikusan teljes transzkódolássá.

#### Smart Render

A Smart Render planner továbbra is a `cfa4-smart-edit` modulban, a végrehajtó pedig a `cfa4-export` rendszerben marad.

FFmpeg használata legfeljebb külön igazolt codec- vagy feldolgozási háttérként jöhet szóba. Ettől egy szakasz nem válik automatikusan biztonságosan másolhatóvá.

---

### 10. Biztonság és hibakezelés

#### Kötelező elvárások

- Sérült média nem okozhat CFA4 összeomlást.
- Hibás FFmpeg runtime nem akadályozhatja a főalkalmazás indulását.
- Minden adapterhiba tipizált hibakóddal és magyarázattal térjen vissza.
- Védett legyen a túlméretes felbontás, packet, időbélyeg és stream-szám.
- Legyen műveleti timeout, memóriahatár és megszakítás.
- A forrásfájl ne módosuljon.
- Export során csak validált ideiglenes kimenetből lehessen végleges fájl.
- Worker-crash esetén a szerkesztő állapota maradjon meg.

#### Unsafe kezelés

A CFA4 által írt adapterkód maradjon `unsafe`-mentes.

Az FFmpeg natív FFI-hívásai a kiválasztott wrapperben és a külön workerben legyenek elszigetelve. Ha saját `unsafe` FFI-kód válik szükségessé, a meglévő `crates/platform`-ra korlátozott szabály alól nem lehet csendben kivételt tenni.

Előbb új, kifejezett architekturális szabály és biztonsági audit szükséges.

#### Fallback

Dekódolásnál a feladat biztonságosan újraindítható a következő backenddel.

Exportnál részlegesen kiírt kimeneten nem szabad észrevétlen backendváltást végezni. Csak törlés/rollback és teljes újraindítás engedhető meg a kiválasztott vagy a felhasználó által jóváhagyott tartalék útvonalon.

---

### 11. FFmpeg 9.0.2 csomagolása

#### DEB

A CFA4 saját FFmpeg megosztott könyvtárai elkülönített, verziózott telepítési helyre kerüljenek, például:

`/opt/cfa4/ffmpeg-9.0.2/lib/`

A saját FFmpeg build nem írhatja felül az Ubuntu rendszerkönyvtárait.

Az adapter/worker betöltési útvonala kizárólag az erre kijelölt könyvtárra mutasson, ellenőrzött `RUNPATH`/loader-konfigurációval.

#### AppImage

Az FFmpeg-könyvtárak az AppDir külön belső könyvtárába kerüljenek.

A futtatás relatív könyvtárbetöltési útvonalat használjon. Ne igényeljen `/opt/cfa4` telepítést.

#### Flatpak

Az FFmpeg-könyvtárak a Flatpak csomag saját alkalmazási területére kerüljenek, az alkalmazás futtatókörnyezetének szabályai szerint.

#### Korlátozott kodekkiegészítők

Az x264/x265 és minden más, külön kezelt komponens a `cfa4-restricted-extras` telepítési modelljét kövesse.

Fontos: egy x264 nélkül fordított FFmpeg nem feltétlenül válik x264-képessé pusztán egy könyvtár utólagos telepítésével. A kiegészítő csomaghoz kompatibilis FFmpeg-build vagy külön végrehajtó szükséges, amelyet a CFA4 futáskor felismer.

A licenc- és szabadalmi tájékoztatás, valamint a felhasználói jóváhagyás kötelező.

#### Kiadási ellenőrzések

- `readelf -d`
- `ldd`
- `pkg-config`
- FFmpeg runtime probe
- licencfájlok/NOTICE
- SBOM
- csomagból telepített indítás
- eltávolított vagy hibás backend melletti indítás
- rendszer FFmpeg sértetlensége

---

### 12. Végrehajtási munkacsomagok

#### FF-00 – Architektúra és szabályok összehangolása

**Függőség:** #224 ADR 0005.

Feladatok:
1. `VISION.md`, `AGENTS.md`, `CLAUDE.md` összehangolása.
2. ADR 0005 véglegesítés.
3. A saját Rust Smart Cut és az opcionális FFmpeg-backend különválasztásának rögzítése.
4. `docs/licensing.md` és `deny.toml` licencvizsgálata.
5. A worker-folyamat és az FFI biztonsági határának dokumentálása.

**Elfogadás:** nincs ellentmondás a kötelező fejlesztői szabályok és az FFmpeg integrációja között.

#### FF-01 – Wrapper kiválasztása

Feladatok:
1. `ffmpeg-next` és `rsmedia/rsmpeg` izolált prototípus.
2. FFmpeg 9.0.2 build teszt.
3. Dinamikus linkelés ellenőrzése.
4. Demux, dekódolás, seek, remux API-összevetés.
5. Függőségi és licencellenőrzés.

**Elfogadás:** egyetlen választott Rust-kötés, rögzített forrásrevízióval és dokumentált mérési eredményekkel.

#### FF-02 – cfa4-ffmpeg crate

Feladatok:
1. Új L5 crate.
2. Feature-gate és `Unavailable` állapot.
3. `probe()` és képességriport.
4. Biztonságos adapterinterfészek.
5. Backend-hibaosztályok.

**Elfogadás:** a teljes Rust workspace FFmpeg nélkül is fordul, és az adapter tesztjei zöldek.

#### FF-03 – Natív FFmpeg worker

Feladatok:
1. Belső worker futtatható állomány.
2. Verziózott IPC.
3. FFmpeg 9.0.2 könyvtárbetöltés.
4. Timeout, cancel és crash kezelés.
5. Biztonságos worker-életciklus.

**Elfogadás:** worker-megszakításkor a CFA4 nem omlik össze, nem veszít projektadatot, és a hibát jelenteni tudja.

#### FF-04 – MediaSource és dekódolás

Feladatok:
1. FFmpeg `MediaSource` adapter.
2. Médiafelismerés és metaadatok.
3. Pontos PTS/DTS kezelés.
4. H.264/HEVC professzionális profilok.
5. Seek, VFR és interlace.
6. Formátum- és HDR-konverzió ellenőrzése.

**Elfogadás:** az első kiválasztott profilok importja, seekje és dekódolása regresszió nélkül működik.

#### FF-05 – Route és GStreamer integráció

Feladatok:
1. FFmpeg regisztráció a `cfa4-route` rendszerben.
2. `cfa4-media` fallback sorrendjének összehangolása.
3. Capability Registry integráció.
4. `perf.stats` route-állapot.
5. Backend kiesése és fallback-tesztek.

**Elfogadás:** a kiválasztott backend, az elutasított lehetőségek és a fallback sorrendje reprodukálható.

#### FF-06 – Kódolás és hardveres gyorsítás

Feladatok:
1. `VideoEncoder` adapter.
2. H.264/HEVC/AV1 képességvizsgálat.
3. VA-API kódolás.
4. NVIDIA/AMD/Intel kompatibilitás.
5. CPU fallback.
6. HDR és professzionális profilok.

**Elfogadás:** csak ténylegesen működő profilok kapcsolhatók be, a kimenet visszaolvasható és validált.

#### FF-07 – Export és konverzió

Feladatok:
1. FFmpeg encoder és mux adapter.
2. Egységes CFA4 exportjob-kezelés.
3. A közös `cfa4-export` atomikus író használata (CFA4-SCE-001 v1.5, 6. döntés; nem készül második író).
4. Filter- és resample-illesztés.
5. Cancel/progress.
6. Kimeneti visszaellenőrzés.

**Elfogadás:** import → feldolgozás → export → reimport tesztek sikeresek. A natív Smart Cut/Smart Render változatlanul működik.

#### FF-08 – Csomagolás

Feladatok:
1. FFmpeg 9.0.2 reprodukálható build.
2. DEB integráció.
3. AppImage integráció.
4. Flatpak integráció.
5. `cfa4-restricted-extras` kompatibilitás.
6. Runtime és licencellenőrzések.

**Elfogadás:** a három támogatott csomagformátum elindul a célplatformon, a rendszer FFmpeg-jét nem módosítja, és hiányzó backend mellett megfelelően viselkedik.

#### FF-09 – E2E validáció

Feladatok:
1. Qt6 médiaimport.
2. Lejátszás és pontos seek.
3. Kódolás és export.
4. Reimport.
5. CPU/GPU váltás.
6. Sérült médiák.
7. Hiányzó runtime.
8. Teljes regressziós teszt.

**Elfogadás:** reprodukálható zöld CI és célgépes E2E bizonyíték.

---

### 13. Tesztelési követelmények

#### Kötelező tesztmátrix

| Terület | Követelmény |
|---|---|
| H.264 8-bit 4:2:0 | Natív regresszió |
| H.264 High 10 | FFmpeg fallback |
| H.264 4:2:2 | FFmpeg fallback |
| HEVC Main/Main 10 | Natív regresszió |
| HEVC RExt | Profilfüggő fallback |
| AV1 Main | Natív regresszió + GPU probe |
| ProRes/DNx | Natív export és import megtartása |
| MPEG-2 | Natív dekóder regresszió |
| DV/VC-1/MPEG-4 Part 2 | FFmpeg importpróbák |
| VFR | Pontos PTS/DTS |
| B-frame | Decode/display sorrend |
| HDR PQ/HLG | Jelzés és mintahelyesség |
| Audio | Mintaszám, channel layout, szinkron |
| Sérült bitstream | Hiba, nincs főalkalmazás-crash |
| Backend hiánya | Működő fallback |
| Full disk / cancel | Atomic output és cleanup |

#### Minőség

A saját és FFmpeg dekóder eredményét ugyanazon referenciaanyagokon kell összehasonlítani.

Elvárás:
- bitazonosság, ahol az algoritmus és a formátum ezt garantálja;
- megfelelő toleranciával végzett pixel-/hangminta-összehasonlítás más esetekben;
- felbontás, krominancia és bitmélység megőrzése;
- időbélyeg- és mintaszámhelyesség;
- dekódolási és export-regresszió kizárása.

#### CI

Kötelező ellenőrzési csoportok:

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo xtask layers`
- `cargo xtask assets`
- `cargo deny check licenses sources advisories`
- FFmpeg 9.0.2 adaptertesztek
- Qt6 integrációs tesztek
- natív export/reimport
- csomagolási tesztek

A teljes vizsgálat az aktuális CFA4 CI-szabályok szerint indítandó. Az FFmpeg-et igénylő tesztek és a FFmpeg nélküli build külön ellenőrzési konfigurációban fussanak.

A Smart Cut/Smart Render tesztjeinek FFmpeg nélkül is sikeresen le kell futniuk, a külön CI-orákulumokat kivéve.

---

### 14. Végrehajtási sorrend és függőségek

| Sorrend | Munkacsomag | Előfeltétel |
|---|---|---|
| 1 | FF-00 szabályok | ADR 0005 rendezése |
| 2 | FF-01 wrapper-audit | FF-00 |
| 3 | FF-02 adapter alap | FF-01 |
| 4 | FF-03 worker | FF-02 |
| 5 | FF-04 import/decode | FF-03 |
| 6 | FF-05 route | FF-04 |
| 7 | FF-06 encode/GPU | FF-05 |
| 8 | FF-07 export | FF-06 |
| 9 | FF-08 packaging | Stabil backend |
| 10 | FF-09 E2E | FF-04–FF-08 |

Az FF-06 egyes kodekfeladatai önálló PR-ekben párhuzamosíthatók, miután az egységes adapter stabil.

#### Kapcsolat a folyamatban lévő fejlesztésekkel

- #224: médiaháttér szabályrendszer.
- #228/#229: Smart Cut/Stream Copy terveinek összehangolása.
- #215/#216/#219: natív Smart Edit munkacsomagok.
- Qt6-paritás: a backend nem késleltetheti a már folyó UI-migrációt.

Az FFmpeg-integráció nem blokkolhatja a natív Smart Edit munkát.

---

### 15. Visszaállítás és kompatibilitás

A régi rendszer minden szakaszban működőképes marad.

Kötelező kiadási állapotok:

1. FFmpeg nélküli fejlesztői build.
2. FFmpeg-backenddel rendelkező build.
3. FFmpeg-backendet letiltó konfiguráció.
4. GStreamerrel rendelkező és GStreamer nélküli futtatás.
5. CPU-only üzemmód.
6. GPU-gyorsított üzemmód.
7. Hibás/hiányzó FFmpeg worker kezelése.

Ha egy FFmpeg-funkció regressziót okoz, backend-szinten letiltható legyen a teljes CFA4 médiamotor visszaállítása vagy újraírása nélkül.

---

### 16. Végső elfogadási kapuk

Az integráció csak akkor jelölhető befejezettnek, ha:

- [ ] Az ADR- és fejlesztői szabályok ütközésmentesek.
- [ ] Egyetlen, jóváhagyott Rust–FFmpeg kötés van kiválasztva.
- [ ] Az FFmpeg 9.0.2 verzió- és ABI-ellenőrzés igazolt.
- [ ] A licencek és a Cargo-függőségek megfelelnek.
- [ ] FFmpeg nélkül is működik a CFA4 alapbuild.
- [ ] A worker hibája nem dönti meg a főalkalmazást.
- [ ] Az FFmpeg a meglévő `cfa4-route` rendszerhez kapcsolódik.
- [ ] A GStreamer és az FFmpeg fallbackje nem ütközik.
- [ ] A professzionális profilok bitmélysége és metaadatai megmaradnak.
- [ ] A meglévő Rust dekódolók és enkóderek regressziómentesek.
- [ ] A natív Smart Cut, Stream Copy és Smart Render független marad.
- [ ] A Qt6 import/export munkafolyamat igazolt.
- [ ] A DEB, Flatpak és AppImage ellenőrzött.
- [ ] A teljes CI és célgépes E2E validáció sikeres.

---

### 17. Záró műszaki döntési javaslat

A CFA4-be **egyetlen FFmpeg 9.0.2 backend** kerüljön, `cfa4-ffmpeg` néven.

Ennek részei:

1. Az elsődleges saját CFA4 médiamotor megtartása.
2. FFmpeg-kötés kiválasztása `ffmpeg-next` és `rsmedia/rsmpeg` összehasonlításával; előre kijelölt elsődleges jelölt nélkül (tulajdonosi döntés, 2026-10-27).
3. FFmpeg C-könyvtárak elkülönített, biztonságos végrehajtási környezete.
4. Beillesztés a meglévő `cfa4-route` rendszerbe.
5. A natív médiaképességek hiányainak célzott kiegészítése.
6. Professzionális kodekprofilok és gyártófüggetlen hardveres gyorsítás bővítése.
7. A teljes Smart Cut/Smart Render saját Rust-végrehajtásának megőrzése.
8. Reprodukálható, rendszerfüggetlen FFmpeg-csomagolás.
9. Bizonyítékalapú integráció külön PR-ekkel és elfogadási kapukkal.

**A bevezetés első kötelező lépése az FF-00 és FF-01.** Az API-választás, a licenc és a natív FFmpeg-könyvtárak kezelése addig nem tekinthető lezártnak.

**A végső cél nem az FFmpeg beépítése önmagáért, hanem az, hogy a CFA4 a saját médiamotorjának megtartásával hozzáférjen azokhoz a professzionális FFmpeg-képességekhez, amelyekből ténylegesen hiánya van.**

---

## 16. Változásnapló

- 2026-12-19: a 813 soros részletes terv a 15. fejezetbe került (egy projekt, egy tervfájl, R1.14b); a 0. fejezet 4. pontja és a 2. fejezet a tulajdonosi döntés (2026-10-27: nincs előre kijelölt elsődleges jelölt) szerint javítva (CFA4-PLANS-DUPLIKACIO-001, 2.6; István jóváhagyta 2026-12-19).
