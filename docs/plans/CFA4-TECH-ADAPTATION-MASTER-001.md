# CFA4 – Belső architektúra és technológiai fejlesztési főterv
**Dokumentumazonosító:** `CFA4-TECH-ADAPTATION-MASTER-001`  
**Verzió:** 1.2  
**Dátum:** 2026-12-22  
**Státusz:** JÓVÁHAGYVA (István, 2026-12-22) — v1.2 véglegesítve; F0 (AR-0 leltár és licencmátrix) indítható, sorba állított beolvasztással  
**Elsődleges célrepo:** `ubuntuokos/CFA4-editor` (`https://github.com/ubuntuokos/CFA4-editor`)  
**Igazolt kódbázis-alap:** `main` @ `2dce5860ab3e24666159c538fe2ad67027e3bf3c` (2026-12-21 23:46 UTC+1; workspace `0.10.0`, Rust `1.97.1`, edition `2024`)  
**Társrepók:** `ubuntuokos/CFA4-AI_modules` (MI-workerek, Model Manager, `docs/ai/`), `CFA4-sdk` (`cfa4-ai-protocol` v3), `CFA4-Plans` (kanonikus tervpéldányok)  
**Licenc:** `GPL-3.0-or-later` (kód); a CFA4 logó/ikonok nem nyíltak (`assets/cfa4/LICENSE-logo.txt`)  
**Hatókör:** A CFA4 saját belső architektúrája, közös magrétegei (köztük az egységes Adapter Registry), a hiányzó belső modulok és az R1-Gate → P0–P4 végrehajtási sorrend. Külső projektek integrációja **nem** része a tervnek.

---

## 0. Változásnapló

**v1.2 véglegesítés és jóváhagyás (2026-12-22, István):**
- István 2026-12-22-én jóváhagyta a tervet, szó szerint: „a tervet jóváhagyom véglegesítsd és olvaszd be mehet a fejlestése, beolvasztásnál ne versenyezz állítsd sorba”.
- A v1.2 véglegesítve. Státusz: JÓVÁHAGYVA (István, 2026-12-22) — v1.2 véglegesítve; F0 (AR-0 leltár és licencmátrix) indítható, sorba állított beolvasztással.
- A jóváhagyott szöveg a `docs/plans/CFA4-TECH-ADAPTATION-MASTER-001.md` tervfájlba kerül; a tartalom a státuszsoron és ezen a változásnapló-bejegyzésen kívül változatlan.

**1.1 → 1.2 (2026-12-22, István kérése alapján):**
- A terv fókusza a CFA4 saját belső architektúrájára szűkült; a külső projektek integrációs katalógusa (korábbi 3. fejezet) és minden beépítési pontja törölve.
- Unsloth eltávolítva a tervből.
- Új, kiemelt fejezet: **Egységes Adapter Registry** (4. fejezet) – István megerősítése: „az egységes adapter regisztri szükséges”.
- Új fejezet: a hiányzó és részben kész belső rétegek fejlesztőnek átadható specifikációja (5. fejezet), köztük a **Voice Studio** önálló Qt6 UI-modul.
- A prioritások (7. fejezet) és a fázisok (8. fejezet) csak belső munkacsomagokat tartalmaznak.

**1.0 → 1.1 (2026-12-22):** célrepo javítva (`CinemaFundArchitecture4` → `CFA4-editor`), médiaútvonal pontosítva (saját Rust motor + FFmpeg/GStreamer fallback), GPL-3.0-or-later kapu, meglévő modulok leltára, R1-Gate bevezetése, `/mnt/data` Python-burok eltávolítva.

---

## 1. Vezetői összefoglaló

A CFA4 egyetlen, integrált, Qt6-os asztali alkalmazás Ubuntu 26.04 amd64-re (videóvágás, konvertálás, publikálás, feliratozás, szinkron, hangszerkesztés, 2D/3D, helyi MI; `VISION.md`). A kódbázis jelentős része már elkészült; ez a főterv a **meglévő közös magrétegek befejezését**, a **hiányzó belső rétegek pótlását** és ezek sorrendjét rögzíti.

Alapelvek (a repóban érvényesek):
- **Platform:** Linux-only, x86_64/amd64, Ubuntu 26.04 LTS és asztali változatai.
- **Technológia:** Rust headless motor (`Session::execute`, minden funkció parancs); PySide6/Qt6 Widgets GUI (`python/cfa4_qt/`, Python `>=3.12`, `PySide6>=6.10,<7`); az egui fagyasztott, törlése csak teljes paritás + tulajdonosi jóváhagyás után (`docs/qt-parity.md`).
- **Média:** saját, tiszta Rust médiamotor (natív kodek-/konténer-crate-ek, `crates/gpu` `wgpu` 30 / WGSL); FFmpeg 9 és GStreamer csak a `crates/route` útválasztón át elérhető kiegészítő hátterek (ADR-0002, ADR-0004, ADR-0005). Az OxiMedia nem renderelőmotor-jelölt.
- **Adat:** PostgreSQL (ADR-0006, `crates/store`), vektoros keresés `pgvector`-ral; második adatbázis nincs. Vágás, lejátszás, mentés adatbázis nélkül is működik.
- **Helyi-first:** nincs kötelező felhő, nincs automatikus modellletöltés, nincs csomagolt modellsúly; letöltés csak az elkülönített `apps/cfa4-fetch` folyamatban, licenc-elfogadás után.
- **Izoláció:** nehéz vagy nem-Rust végrehajtók csak izolált workerként, `cfa4-ai-protocol` v3 szerződéssel (mint a meglévő `workers/usd-import`, `workers/usd-probe`, `workers/vdb`).
- **Licenc:** minden új függőségnek `GPL-3.0-or-later`-kompatibilisnek kell lennie (`docs/licensing.md`).
- **Kapuk:** tervkészítés nem jelent implementációs, telepítési, konfigurációs vagy repómódosítási engedélyt.

---

## 2. A közös magrétegek állapotleltára (`CFA4-editor` @ `2dce5860ab`)

| Réteg | Állapot | Meglévő alap | Hátralévő munka (5. fejezet) |
|---|---|---|---|
| Compute routing / capability | ✅ kész alap | `crates/route` (`routing.toml`, eszközfelmérés, felhasználói felülbírálás) | Adapter Registry-bekötés (4. fejezet) |
| **Egységes Adapter Registry** | ❌ hiányzik | csak eszközkatalógus: `crates/surface-catalog` | **teljes réteg (4. fejezet)** |
| Job/Task runtime, erőforrás | 🟡 részben | `crates/tasks` (ACS: `budget`, `gpumem`, `queue`, `schedule`, `resources`, `monitor`, `journal`), `crates/store/src/tasks.rs`; terv: `docs/plans/CFA4-AI-JOBS-001.md` v1.2 | `cfa4-ai-jobs`, egységes állapotgép (5.4) |
| Approval Gate | 🟡 részben | `crates/approval` (S1/S4, 6 állapot), `python/cfa4_qt/external_approval_dialog.py` | E1 `plan.prepare/commit/discard` (5.1) |
| Sandbox | 🟡 részben | `crates/sandbox` B1 (Landlock + seccomp-bpf profilok) | B3 motor, B4 külön media/worker host (5.2) |
| Audit Trail | 🟡 mag kész | `crates/audit` AU-1 (RFC 8785 kanonikus forma + hash, ADR-0008) | PostgreSQL-író EF-R1 (5.3) |
| Media Intelligence | 🟡 részben | `crates/mi`, `crates/store/src/mi*` (pgvector `embedding.rs`), `crates/objtrack`, `crates/face`; terv: `CFA4-MEDIA-INTELLIGENCE-001.md` | bővítés (5.5) |
| Control Surface / MIDI | 🟡 részben | `crates/surface`, `surface-adapters`, `surface-catalog`, `surface-model` (`midi.rs`, `gesture.rs`), `settings_surfaces.py`; ADR-0012 | R1-hez szükséges MIDI-profilok (5.6) |
| Helyi MI-futtató híd | 🟡 kísérleti | `crates/engine/src/ai_runtime.rs` (`aiRuntime.status/start/stop`), `docs/ai-runtime.md`, `settings_runtime.py` | modellregisztráció, betöltés, inferencia, Qt-kapcsoló (5.7) |
| SkillEvaluator | 🟡 D1 kész | `python/cfa4_devtools/skillqa/` | D2+ ellenőrzések, blokkolás (5.8) |
| Model Manager | 🟡 társrepóban | `CFA4-AI_modules/docs/ai/CFA4-MODEL-MANAGER-001.md`, `crates/ai-models`; `apps/cfa4-fetch`; minták: `crates/speech`, `crates/face` | editor-bekötés, Qt-felület (5.9) |
| **Voice Studio** | ❌ hiányzik | építőelemek: `crates/tts`, `crates/speech`, `panels/tts.py`, `panels/voiceover.py`, `essential_sound.py` | **önálló Qt6 modul (5.10)** |
| Qt6 GUI | 🟡 közel paritás | 100 panelmodul; `docs/qt-parity.md`: ✅ 116 / 🟡 7 / ❌ 1 | R1-Gate (7. fejezet) |

Szabály: új, párhuzamos réteg nem készülhet; minden munka a fenti crate-ekre és szerződésekre épül.

---

## 3. Integrációs formák belső végrehajtókhoz

| Végrehajtó jellege | Forma | Célrepó | Kötelező elv |
|---|---|---|---|
| Saját Rust backend (kodek, szűrő, render) | `crates/route` backend + Adapter Registry bejegyzés | `CFA4-editor` | in-process, `unsafe` csak indokolt FFI-határon |
| Saját C++/natív worker | külön folyamat (`workers/*` minta) | `CFA4-editor` | sandbox-profil, verziózott IPC |
| Saját MI-worker | `cfa4-ai-protocol` v3 worker | `CFA4-AI_modules` | külön környezet, idő-/VRAM-korlát, Model Manager |
| Rendszerkönyvtár-háttér (FFmpeg, GStreamer) | `crates/route` fallback | `CFA4-editor` | alapsorrend: saját út → FFmpeg → GStreamer |
| Fejlesztői/CI eszköz | `.github/workflows/`, `python/cfa4_devtools/` | `CFA4-editor` | nem kerül a végfelhasználói runtime-ba |

Új saját/helyi worker bevezetése mindig külön tulajdonosi jóváhagyást igényel.

---

## 4. Egységes Adapter Registry (kiemelt fejezet)

### 4.1. Cél és felelősség
Az Adapter Registry a CFA4 **egyetlen nyilvántartása minden végrehajtó backendről**: saját in-process Rust backendekről, rendszerkönyvtár-hátterekről (FFmpeg, GStreamer), saját natív workerekről (`workers/*`) és a külön jóváhagyott saját/helyi MI-workerekről (`CFA4-AI_modules`). Felelőssége:
1. mit tud egy backend (képességek, bemeneti/kimeneti séma);
2. milyen verzióban, milyen forrásrevízióból és licenccel;
3. milyen platformon, hardveren és erőforrásigénnyel futtatható;
4. engedélyezett-e (licenckapu, jóváhagyás, egészségi állapot);
5. hogyan indítható, szakítható meg és takarítható.

**Nem felelőssége:** útvonalválasztás (az `crates/route` dolga), ütemezés (`crates/tasks`), modellfájlok kezelése (Model Manager), jóváhagyási döntés (`crates/approval`). A Registry ezeknek adatot szolgáltat.

### 4.2. Elhelyezés
- Új crate: `crates/adapters` (`cfa4-adapters`), réteg **L1** (függ: `cfa4-time`, `cfa4-audit` típusok; nincs UI, nincs hálózat, nincs adatbázis-függés).
- Perzisztencia (állapot, előzmények): `crates/store` új migrációja (`adapter_registry`, `adapter_events` tábla); a Registry adatbázis nélkül is működik a beépített, statikus bejegyzésekkel.
- Beépített bejegyzések: `crates/adapters/builtin/*.toml` (a `crates/route/routing.toml` mintájára), a build részeként validálva.
- Engine-parancsok: `adapters.list`, `adapters.get`, `adapters.health`, `adapters.enable`, `adapters.disable` (GUI, CLI, vezérlőcsatorna és MCP ugyanazt látja).
- Qt6: Beállítások ▸ Futtatókörnyezet ▸ Adapterek oldal (`settings_runtime.py` bővítése).

### 4.3. Adatmodell (`AdapterDescriptor`, séma `cfa4.adapter/v1`)
| Mező | Típus | Leírás |
|---|---|---|
| `adapter_id` | string, stabil, `cfa4.<terület>.<név>` | egyedi azonosító |
| `adapter_version` | SemVer | a backend saját verziója |
| `schema_version` | `cfa4.adapter/v1` | a leíró sémaverziója |
| `kind` | `in_process` / `system_library` / `native_worker` / `ai_worker` | végrehajtási forma |
| `source_revision` | git SHA vagy csomagverzió | pontos forrás |
| `license` | SPDX-kifejezés | pl. `GPL-3.0-or-later`, `LGPL-2.1-or-later` |
| `license_status` | `compatible` / `pending_review` / `incompatible` | GPL-3-kapu eredménye |
| `capabilities` | `[CapabilityRef]` | `{ id: "video.decode.h264", version: 1, params }` |
| `input_schema`, `output_schema` | JSON Schema hivatkozás | szerződés |
| `platform` | `{ os: "ubuntu-26.04", arch: "x86_64" }` | támogatott platform |
| `runtime_requirements` | GPU-család, min. VRAM/RAM, driver, rendszercsomag | futtathatóság |
| `resource_estimate` | függvény-hivatkozás vagy tábla | `crates/tasks` számára |
| `entrypoint` | Rust trait-objektum / bináris út + `cfa4-ai-protocol` v3 manifest | indítás |
| `sandbox_profile` | `crates/sandbox` profilnév | kötelező worker-típusoknál |
| `network` | `none` (alap) / `approved_capability` | hálózati igény |
| `models` | `[ModelRef]` (Model Manager azonosítók) | csak `ai_worker` |
| `provenance` | forrás, build, aláírás/hash | audit |
| `state` | lásd 4.4 | életciklus |

### 4.4. Regisztrációs életciklus
`Declared → Validated → LicenseChecked → Installed → HealthChecked → Enabled ⇄ Disabled → Deprecated → Removed`

Blokkoló állapotok: `BlockedByLicense`, `BlockedByPlatform`, `BlockedByDependency`, `Unhealthy`, `AwaitingApproval`.
- `Declared`: leíró betöltve (beépített TOML vagy telepített worker-manifest).
- `Validated`: séma, azonosító-egyediség, képesség-hivatkozások rendben.
- `LicenseChecked`: SPDX-kifejezés `GPL-3.0-or-later`-kompatibilis; `incompatible` vagy `pending_review` → `BlockedByLicense`, nem engedélyezhető.
- `Installed`: a futtatható/rendszerkönyvtár jelen van (pl. FFmpeg ≥ `CFA4_FFMPEG_MIN_VERSION`).
- `HealthChecked`: `health_check` sikeres időkorláton belül.
- `Enabled`: a `crates/route` választhatja. Worker-típusnál az első engedélyezés `crates/approval` jóváhagyást kér.
- Minden állapotváltás `crates/audit` eseményt ír (`adapter.state_changed`).

### 4.5. Képesség- és verziókezelés
- Képességazonosító: `<terület>.<művelet>.<részlet>` (pl. `audio.tts.synthesize`, `speech.transcribe`, `video.decode.hevc`), egész verziószámmal; törő változás = új verzió.
- Egy képességet több adapter is nyújthat; a választás a `crates/route` dolga, a Registry csak a jelöltlistát adja.
- `adapter_version` SemVer; főverzió-váltás új szerződés-ellenőrzést és újbóli `Validated` lépést kér.
- Kompatibilitás: `requires: { cfa4_ai_protocol: "^3", cfa4: ">=0.10" }`; nem teljesülő követelmény → `BlockedByDependency`.
- Elavulás: `Deprecated` állapot + utód `adapter_id`; projekt nem törik el, a GUI figyelmeztet.

### 4.6. Kapcsolat a `crates/route`-tal
- A `Router` jelöltjeit a Registry `Enabled` adapterei adják (`Registry::candidates(capability)`); a meglévő `router.register(backend)` hívások a Registry-n keresztül történnek.
- A `routing.toml` sorrendi szabályai és a felhasználói felülbírálás (`~/.config/cfa4/routing.toml`) változatlanul érvényesek.
- A `media.backends` és `perf.stats` jelentés az `adapter_id`-t és a kihagyás okát (állapot) is mutatja.

### 4.7. Kapcsolat a `cfa4-ai-protocol` v3-mal
- Worker-típusú adapter manifestje a `CFA4-sdk` v3 sémája; a Registry ebből képzi a leírót (nincs kettős forrás).
- Handshake: indításkor a worker visszaküldi `adapter_id`, `adapter_version`, protokollverzió, képességlista adatait; eltérés → `Unhealthy`.
- `cancel`, `heartbeat`, `progress` kötelező; a Registry health-checkje a handshake + egy üres kérés.

### 4.8. Licenc- és biztonsági kapu
- Engedélyezés feltétele: `license_status = compatible` és ismert `source_revision`.
- Modellsúly licence külön, a Model Manager rögzíti; `ai_worker` csak akkor `Enabled`, ha minden hivatkozott modell licence elfogadott.
- Worker-típus csak `sandbox_profile`-lal futhat; `network = approved_capability` csak `crates/approval` jóváhagyással.
- SBOM: `cargo xtask` / `python/cfa4_devtools/third_party_licenses.py` a Registry-ből is generál jelentést.

### 4.9. Rust interfész (logikai szerződés)
```rust
pub trait Adapter: Send + Sync {
    fn descriptor(&self) -> &AdapterDescriptor;
    fn health_check(&self, deadline: Duration) -> Result<Health, AdapterError>;
    fn prepare(&self, req: &PrepareRequest) -> Result<Prepared, AdapterError>;
    fn execute(&self, job: &JobContext, input: Input) -> Result<Output, AdapterError>;
    fn cancel(&self, job_id: JobId) -> Result<(), AdapterError>;
    fn cleanup(&self, job_id: JobId);
    fn resource_estimate(&self, input: &InputMeta) -> ResourceEstimate;
}
pub struct Registry { /* ... */ }
impl Registry {
    pub fn load_builtin() -> Result<Self, RegistryError>;
    pub fn register(&mut self, d: AdapterDescriptor) -> Result<AdapterId, RegistryError>;
    pub fn candidates(&self, cap: &CapabilityRef) -> Vec<&AdapterDescriptor>;
    pub fn set_state(&mut self, id: &AdapterId, s: AdapterState, reason: &str) -> Result<(), RegistryError>;
}
```
Hibakódok: `ADAPTER_SCHEMA_INVALID`, `ADAPTER_DUPLICATE_ID`, `ADAPTER_LICENSE_BLOCKED`, `ADAPTER_PLATFORM_UNSUPPORTED`, `ADAPTER_DEPENDENCY_MISSING`, `ADAPTER_UNHEALTHY`, `ADAPTER_CANCELLED`.

### 4.10. Munkacsomagok
- **AR-0:** leltár – a meglévő backendek (`crates/route` regisztrációk, `crates/ffmpeg`, `crates/gstreamer`, `workers/*`, `crates/speech`, `crates/tts`, `crates/face`) listája leíró-tervezettel.
- **AR-1:** `cfa4.adapter/v1` séma, `crates/adapters` típusok, validátor, beépített TOML-ok.
- **AR-2:** életciklus-állapotgép, audit-események, licenckapu.
- **AR-3:** `crates/route` bekötése (`candidates`), `media.backends` jelentés bővítése.
- **AR-4:** `cfa4-ai-protocol` v3 manifest-import és handshake-ellenőrzés.
- **AR-5:** `crates/store` migráció, engine-parancsok, Qt6 Adapterek oldal, i18n kulcsok minden teljes katalógusban.

### 4.11. Elfogadási kritériumok
- **AR-AC-01:** minden meglévő backend leíróval rendelkezik; a `crates/route` csak Registry-n keresztül regisztrál.
- **AR-AC-02:** érvénytelen séma, duplikált azonosító, inkompatibilis licenc tesztben elutasítva, a megfelelő hibakóddal.
- **AR-AC-03:** `incompatible`/`pending_review` licencű adapter semmilyen úton nem kapcsolható `Enabled`-re.
- **AR-AC-04:** minden állapotváltás audit-eseményt ír, kanonikus hash-sel.
- **AR-AC-05:** worker handshake-eltérés → `Unhealthy`, a router kihagyja, a jelentés okot mutat.
- **AR-AC-06:** PostgreSQL nélkül a beépített adapterek működnek; regresszió nélkül marad a médiaútvonal (golden tesztek).
- **AR-AC-07:** Qt6-oldal: lista, állapot, ok, engedélyezés/tiltás; offscreen smoke-teszt és i18n teljesség (`test_i18n_complete.py`).
- **AR-AC-08:** fuzz-cél a leíró-parserre (`fuzz/`).

---

## 5. Hiányzó és részben kész belső rétegek – specifikáció

Minden alfejezet: cél, interfész, munkacsomagok, elfogadási kritériumok. A meglévő tervek (zárójelben) irányadók; ez a fejezet azokat nem írja felül, csak összefogja.

### 5.1. Approval Gate – E1 (`crates/approval`)
- **Cél:** a jóváhagyott terv atomikus, revízióhoz kötött alkalmazása a projektre, egy undo-lépésben.
- **Interfész:** `plan.prepare(plan, base_revision) → PreparedPlan{token, diff}`; `plan.commit(token) → new_revision`; `plan.discard(token)`. Eltérő revízió → `PLAN_REVISION_CONFLICT`.
- **Munkacsomagok:** E1-a engine-parancsok; E1-b undo-integráció (`Arc<Project>` pillanatkép); E1-c Qt-párbeszéd (`external_approval_dialog.py`).
- **AC:** egy commit = egy undo-lépés; mentés-újratöltés után azonos; forrásmédia-hash változatlan; ütköző revízió elutasítva.

### 5.2. Sandbox – B3/B4 (`crates/sandbox`, CFA4-SECURITY-001)
- **Cél:** B3: a motor induláskor alkalmazza a saját profilját; B4: külön media host folyamat az FFmpeg/GStreamer háttereknek és a workereknek.
- **Interfész:** `sandbox::apply(profile)`; media host: `cfa4-ai-protocol` v3-hoz hasonló, verziózott IPC, `shm` pufferekkel.
- **AC:** profilsértés tesztben `EPERM`; parser-összeomlás nem dönti le a motort; mért többletköltség dokumentált (`examples/overhead.rs`); Ubuntu 26.04 kernel-ABI tartalékkal.

### 5.3. Audit Trail – EF-R1 PostgreSQL-író (`crates/audit`, ADR-0008)
- **Cél:** az első Rust-író: események tartós, hash-láncolt tárolása.
- **Interfész:** `AuditWriter::append(event) → EventId`; outbox-minta (`crates/store/src/outbox.rs`), adatbázis-hiánynál helyi sor és későbbi szinkron.
- **AC:** Rust és Python oldali hash bájtra azonos (`tests/vectors.rs`); adatbázis-kiesésnél nincs eseményvesztés; Registry-, worker-, jóváhagyási és hálózati események mind naplózva.

### 5.4. Job/Task runtime – `crates/tasks` + `cfa4-ai-jobs` (CFA4-AI-JOBS-001 v1.2)
- **Cél:** egyetlen erőforrás-kezelő; a `cfa4-ai-jobs` ennek kliense.
- **Egységes állapotgép:** `Draft → Validating → AwaitingApproval → Queued → Preparing → Running → Checkpointing → Paused/Resuming → Succeeded/Failed/Cancelled`; blokkoló: `BlockedByPolicy`, `BlockedByLicense`, `BlockedByDependency`, `ResourceUnavailable`, `NeedsUserInput`.
- **Job-szerződés:** `job_id`, `workflow_id`, `parent_job_id`, immutable input-pillanatkép, `adapter_id`+verzió, prioritás, timeout, retry-policy, erőforráskeret, approval-token, progress, checkpoint, eredmény, hibakód.
- **AC:** minden futó job megszakítható; VRAM-hiány → queue vagy lassabb mód, nem csendes eltűnés; újraindítás után a napló (`journal.rs`) helyreállít; állapotváltás csak validált eseményből.

### 5.5. Media Intelligence bővítés (`crates/mi`, `crates/store/src/mi*`, CFA4-MEDIA-INTELLIGENCE-001)
- **Cél:** jelenet-, objektum-, arc-, beszéd- és hangesemény-indexelés pgvector-keresővel, magyar természetes nyelvű lekérdezéssel.
- **Adatmodell:** `MediaAsset`, `MediaSegment`, `FrameObservation`, `ObjectTrack`, `TranscriptSegment`, `AudioEvent`, `ModelExecution`, `ProvenanceRecord`; mind `TimeAnchor` (`Tick`), koordinátarendszer, `adapter_id`+verzió, confidence, provenance-osztály.
- **AC:** időhorgony-pontosság frame-szinten; minden megfigyelés visszavezethető adapterre és modellre; második adatbázis nincs; arcdetektálásból nem lesz automatikus személyazonosítás.

### 5.6. Control Surface / MIDI (`crates/surface*`, ADR-0012, F1b–F2 terv)
- **Cél (R1):** előre sorolt MIDI-vezérlés: profilok, tanuló mód, visszajelzés.
- **AC:** a katalógusban szereplő eszközcsaládok udev-szabállyal felismerve; profil-séma validálva; leválasztás/újracsatlakozás összeomlás nélkül; minden parancs a parancsrendszeren át fut.

### 5.7. Helyi MI-futtató híd (`crates/engine/src/ai_runtime.rs`)
- **Cél:** a meglévő `aiRuntime.status/start/stop` kiegészítése: `aiRuntime.models`, `aiRuntime.load`, `aiRuntime.infer`, `aiRuntime.unload`; a szolgáltatás Adapter Registry-bejegyzést kap (`kind = ai_worker`).
- **AC:** csak loopback, privát token; szakértői megerősítés; Qt-kapcsoló csak bekötött parancsokkal aktív; nincs letöltés és nincs adatkiküldés.

### 5.8. SkillEvaluator (`python/cfa4_devtools/skillqa/`)
- **Cél:** D1 utáni munkacsomagok: statikus ellenőrzés, jogosultság-összevetés, kockázati besorolás, blokkolás.
- **AC:** bizonytalan vagy jogosultságot emelő skill blokkolva; eredmény auditálva; fejlesztői eszköz, nem runtime-függőség.

### 5.9. Model Manager bekötés (`CFA4-AI_modules`, `apps/cfa4-fetch`)
- **Modellrekord:** név, kiadó, verzió, forrás-URL, fájlméret, SHA-256, kód- és súlylicenc, VRAM/RAM/lemez becslés, támogatott backend, letöltési állapot, licenc-elfogadás, cache-út, deduplikációs azonosító.
- **Interfész az editorban:** `models.list`, `models.download{licenseAccepted}`, `models.verify`, `models.remove`; a meglévő `speech` és `face` modellkatalógusok erre migrálnak.
- **AC:** hash-ellenőrzés minden betöltés előtt; közös cache, deduplikált; csomag nem tartalmaz súlyt; Qt-felület mutatja a licencet és a tárhelyigényt.

### 5.10. Voice Studio – önálló Qt6 UI-modul (új)
- **Cél:** egységes hangmunkaterület narrációhoz, szinkronhoz és felolvasáshoz a meglévő `crates/tts`, `crates/speech`, `panels/tts.py`, `panels/voiceover.py` elemeire építve. Külön indítható modulként is (VISION.md 7. alapelv), de ugyanannak a CFA4-nek része.
- **Funkciók:** szövegszerkesztő szünetjelölőkkel; hangválasztó (Registry `audio.tts.*` képességű adapterei); tempó/hangmagasság; előnézet; felvétel (voiceover); átirat-alapú szinkron-igazítás (`speech.transcribe`); export szerkeszthető timeline-klipként.
- **Architektúra:** `python/cfa4_qt/voice_studio/` (panel, munkaterület), engine-parancsok `voice.*` (`voice.voices`, `voice.render`, `voice.preview`, `voice.alignToTranscript`), minden hosszú művelet `crates/tasks` jobként.
- **Munkacsomagok:** VS-0 UX-terv és parancslista; VS-1 munkaterület és szkriptszerkesztő; VS-2 hangválasztó Registry-ből; VS-3 render/előnézet jobként; VS-4 timeline-export és undo; VS-5 i18n és hozzáférhetőség.
- **AC:** offline működik a beépített hangokkal; megszakítható render; eredmény szerkeszthető klip, egy undo-lépés; minden UI-szöveg minden teljes katalógusban; nem keveredik a videós MI-felülettel, de közös Model Managert és erőforrás-kezelőt használ.

---

## 6. GPU- és backend-infrastruktúra
- Egységes backend-képesség a `crates/route` fölött: saját GPU-utak (`wgpu`/WGSL, VAAPI), CUDA- és ROCm-családú backendek, CPU-fallback; minden backend Adapter Registry-bejegyzés.
- Hardver- és driver-kompatibilitási mátrix (a meglévő `CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001` és `CFA4-ROCM-TECHNOLOGY-ADAPTATION-001` mérési kapui szerint).
- Több GPU eszközazonosítóval és külön VRAM-kerettel (`crates/tasks/src/gpumem.rs`); a funkció kisebb gépen sem tűnik el csendben.
- A vektoros keresés PostgreSQL + pgvector marad.

---

## 7. Prioritások

### R1-Gate – első terjesztés és 2–4 hetes tesztprogram (elsőbbség)
1. Qt6 átállás használható állapota (`docs/qt-parity.md` maradék 7 🟡 + 1 ❌).
2. Hiányzó kodekek és hardvergyorsítás stabilizálása.
3. Előre sorolt MIDI-vezérlés (5.6).
4. Fejlettebb feliratozó (`crates/captions`, `caption_properties.py`).
5. Stáblistagenerátor (`crates/credits`, `credits*.py`).
6. Csomagolás és kiadás (`docs/releasing.md`: .deb, AppImage, Flatpak, tarball).

A P0–P4 munka nem lassíthatja és nem törheti el az R1-Gate tételeit.

### P0 – közös magrétegek
1. Egységes Adapter Registry (AR-0…AR-5).
2. `crates/tasks` + `cfa4-ai-jobs`, egységes állapotgép (5.4).
3. Approval E1 (5.1), Audit EF-R1 (5.3).
4. Sandbox B3/B4 (5.2).
5. Model Manager bekötés (5.9).

### P1 – belső médiaképességek
1. Media Intelligence bővítés (5.5).
2. Beszédfeldolgozás áthelyezése workerbe (`CFA4-AI-MODULES-ATHELYEZES-001` 2a–4. fázis), Registry-bejegyzéssel.
3. Helyi MI-futtató híd kiegészítése (5.7).

### P2 – Voice Studio és alkotói modulok
1. Voice Studio VS-0…VS-5 (5.10).
2. 3D/OpenUSD munkafolyamat folytatása (`CFA4-OPENUSD-3D-001-1.1.md`, `crates/model3d`, `workers/usd-*`).

### P3 – GPU-backendek
1. CUDA- és ROCm-családú backendek a meglévő tervek mérési kapui szerint, Registry-bejegyzéssel.
2. Multi-GPU ütemezés és VRAM-korlátok.

### P4 – fejlesztői minőség
1. SkillEvaluator D2+ (5.8).
2. CI: licenc- és függőségvizsgálat, SBOM a Registry-ből, reprodukálható build.

---

## 8. Fázisok és kapuk

| Fázis | Tartalom | Kötelező eredmény | Kapu |
|---|---|---|---|
| F0 – Leltár | meglévő backendek, workerek, modellek, licencek | AR-0 leltár, licencmátrix | STOP, ha licenc vagy eredet tisztázatlan |
| F1 – Interfészek | `cfa4.adapter/v1`, Job-szerződés, E1, EF-R1, Voice Studio parancslista | verziózott specifikáció | STOP, ha nincs hibakezelés/megszakítás |
| F2 – Közös runtime | Registry, `cfa4-ai-jobs`, E1, EF-R1, B3/B4 | tesztelt állapotgépek | STOP, ha nincs megszakítás vagy sandbox |
| F3 – Médiaképességek | MI-bővítés, beszédworker, MI-híd | lokális E2E feldolgozás | STOP, ha nincs provenance |
| F4 – Voice Studio | VS-0…VS-5 | használható modul | STOP, ha timeline-integráció hibás |
| F5 – GPU | backendek, mátrix, fallback | kompatibilitási mátrix | STOP, ha fallback nem igazolt |
| F6 – Validáció | Qt6 UX, teljesítmény, csomagolás, regresszió | release-readiness jelentés | release csak minden kritikus kapu PASS esetén |

Minden fázis végén bizonyítékokkal alátámasztott PASS/FAIL/BLOCKED jelentés; minden fázis indítása külön tulajdonosi engedély.

---

## 9. Worker-protokoll (`cfa4-ai-protocol` v3, `CFA4-sdk`)
- verziózott üzenetek + `shm` pufferek; korrelációs azonosító; heartbeat, progress, cancel, timeout;
- elkülönített stdout/stderr napló;
- fájlhozzáférés csak deklarált könyvtárakra (`crates/sandbox`);
- hálózat tiltott, kivéve jóváhagyott képesség (`apps/cfa4-fetch` minta);
- handshake az Adapter Registry-vel (4.7).

---

## 10. Biztonság, adatvédelem, licenc
1. Minden komponens rögzített revízióval és SPDX-licenccel; `GPL-3.0-or-later`-kompatibilitás kötelező.
2. Modellsúly-licenc a kódlicenctől külön kezelve.
3. Inkompatibilis vagy ismeretlen licenc: nincs csomagolás, nincs engedélyezés.
4. Hálózat, publikálás, törlés, repoírás csak kifejezett jóváhagyással.
5. Least-privilege sandbox minden workerre.
6. Felhasználói média alapból nem hagyja el a gépet.
7. Minden eredmény provenance-szal és audit-eseménnyel.

---

## 11. Elfogadási kritériumok (általános)
- **AC-01:** minden komponens rögzített verzióval és Registry-leíróval.
- **AC-02:** licenc és modellhasználati feltételek dokumentáltak.
- **AC-03:** Ubuntu 26.04 amd64-en buildelhető.
- **AC-04:** Qt6-ból indítható, követhető, megszakítható; i18n 100% a teljes katalógusokban.
- **AC-05:** nincs kötelező felhő és automatikus modellletöltés.
- **AC-06:** erőforrásigény becsült és monitorozott (`crates/tasks`).
- **AC-07:** GPU/VRAM-hiány szabályos fallbacket vagy queue-t ad.
- **AC-08:** minden kimenet visszavezethető bemenetre, adapterre, modellre, paraméterekre.
- **AC-09:** hibás input, worker-összeomlás, timeout, cancel tesztelt.
- **AC-10:** egyetlen központi adatbázis (PostgreSQL); szerkesztés adatbázis nélkül is működik.
- **AC-11:** hálózati és destruktív művelet engedélyköteles.
- **AC-12:** csomag nem tartalmaz modellsúlyt.
- **AC-13:** unit, integrációs, E2E és regressziós tesztek.
- **AC-14:** SBOM és licencjelentés előállítható.
- **AC-15:** a saját Rust médiamotor és a `crates/route` FFmpeg/GStreamer fallback regressziómentes.

---

## 12. Dokumentációs kimenetek (duplikációmentesen)
| Kimenet | Hely | Teendő |
|---|---|---|
| Főterv | jelen dokumentum (`docs/plans/`, beolvasztás külön jóváhagyással) | karbantartás |
| `CFA4-ADAPTER-REGISTRY-001` | új terv `docs/plans/` alatt (4. fejezet kibontása) | F1-ben létrehozni |
| `CFA4-VOICE-STUDIO-001` | új terv `docs/plans/` alatt (5.10 kibontása) | VS-0-ban létrehozni |
| Modellkatalógus | `CFA4-AI_modules/docs/ai/CFA4-MODEL-MANAGER-001.md` | erre hivatkozni |
| Worker-protokoll | `CFA4-sdk` (`cfa4-ai-protocol` v3) | erre hivatkozni |
| Job-állapotgép | `docs/plans/CFA4-AI-JOBS-001.md` | bővíteni |
| GPU-mátrix | `ADR-0004`, NVIDIA/ROCm adaptációs tervek | összevonni F5-ben |
| Media Intelligence séma | `docs/plans/CFA4-MEDIA-INTELLIGENCE-001.md` | naprakészen tartani |
| Biztonság/jóváhagyás | `docs/plans/CFA4-SECURITY-001.md`, `docs/security/threat-model.md`, ADR-0008 | összefésülni |
| Teszt | `docs/testing.md`, `docs/qt-parity.md` | AC-mátrixszal bővíteni |

---

## 13. Kockázatok és STOP-feltételek
**Azonnali STOP:** tisztázatlan vagy GPL-3-inkompatibilis licenc; nem támogatott platform; jóváhagyás nélküli adatküldés; nem megszakítható worker; nem korlátozható erőforrás; nem reprodukálható build; adatvesztés vagy projektsérülés; jogosultságemelés; az R1-Gate regressziója.

**Kiemelt kockázatok:** Python-verziók eltérése (`>=3.12` az editorban, eltérő worker-környezetek → izoláció kötelező); többrepós tervdrift (R1.14 kanonikus-példány szabály); CUDA/ROCm/Vulkan képességkülönbségek; modellméret és VRAM; Registry bevezetésekor útválasztási regresszió.

---

## 14. Fejlesztői átadási utasítás
1. Alap: `ubuntuokos/CFA4-editor` `main` @ `2dce5860ab` (vagy frissebb) és a társrepók modulhatárai.
2. A FilmCraft upstream nem módosítható; a függetlenségi teszt (`test_independence.py`) és az `ATTRIBUTION.md` megmarad.
3. Elfogadott tervek, ADR-ek és a `VISION.md` érvényesek.
4. Első lépés az F0/AR-0 leltár, nem implementáció.
5. Előbb specifikáció, utána külön jóváhagyással prototípus.
6. Minden fázis végén PASS/FAIL/BLOCKED jelentés bizonyítékkal.
7. Implementáció, telepítés, konfiguráció, repoírás vagy merge csak kifejezett tulajdonosi jóváhagyás után.

**Végső elv:** a CFA4 egyetlen integrált, `GPL-3.0-or-later` licencű Qt6-os termék marad, saját Rust médiamotorral, adatmodellel, feladatkezeléssel, egységes Adapter Registry-vel, biztonsági modellel és felhasználói kontrollal.
