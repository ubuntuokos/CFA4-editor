# CFA4-ADAPTER-REGISTRY-001 — Egységes Adapter Registry (F1 specifikáció)

**Dokumentumazonosító:** `CFA4-ADAPTER-REGISTRY-001`  
**Verzió:** 1.0  
**Dátum:** 2026-12-22  
**Státusz:** TERV — F1 specifikáció; implementáció az F0/AR-0 kapu PASS és külön jóváhagyás után  
**Szülőterv:** `CFA4-TECH-ADAPTATION-MASTER-001` v1.2 (4. és 12. fejezet)  
**Célrepo:** `ubuntuokos/CFA4-editor`  
**Igazolt kódbázis-alap:** `main` @ `bd67a4a6e06dc01437e04635db0cdd93a6cc1573` (2026-12-22)  
**Licenc:** `GPL-3.0-or-later`  
**Platform:** Linux-only, Ubuntu 26.04, `x86_64-unknown-linux-gnu`  
**Hatókör:** a CFA4 saját belső Adapter Registry specifikációja. Unsloth és külső projektek integrációja **nincs** a hatókörben. Az OxiMedia nem renderelőmotor-jelölt.

Ez a dokumentum a szülőterv 4. fejezetének fejlesztőnek átadható kibontása (szülőterv 12. fejezet: F1-ben létrehozni). Kódot, CI-workflow-t, szabályfájlt és az eredeti upstream tároló fájljait nem módosítja. A „kötelező” szó a későbbi, külön jóváhagyott implementációra vonatkozik.

---

## 0. Változásnapló

| Verzió | Dátum | Változás |
|---|---|---|
| 1.0 | 2026-12-22 | Első F1 specifikáció a `CFA4-TECH-ADAPTATION-MASTER-001` v1.2 4. és 12. fejezete, valamint a `main` @ `bd67a4a6e` kódbázis alapján. |

---

## 1. Cél, felelősség, alapelvek

### 1.1 Cél

Az Adapter Registry a CFA4 **egyetlen nyilvántartása minden végrehajtó backendről**:

1. saját in-process Rust backendek (kodek, szűrő, render, `wgpu`);
2. rendszerkönyvtár-hátterek (FFmpeg 9, GStreamer), kizárólag a `crates/route` útválasztón át, saját Rust motor utáni fallbackként (ADR-0002, ADR-0004, ADR-0005);
3. saját natív workerek (`workers/usd-import`, `workers/usd-probe`, `workers/vdb`);
4. külön jóváhagyott saját/helyi MI-workerek (`CFA4-AI_modules`, `cfa4-ai-protocol` v3).

A Registry megmondja: mit tud egy backend; milyen verzióban, forrásrevízióval és licenccel; milyen platformon és erőforrással futtatható; engedélyezett-e; hogyan indítható, szakítható meg és takarítható.

### 1.2 Nem felelőssége

| Terület | Hol marad |
|---|---|
| Útvonalválasztás (melyik backend, melyik eszköz) | `crates/route` (`Router::choose`, `Router::chain`, `routing.toml`) |
| Ütemezés, erőforráskeret | `crates/tasks` |
| Modellfájlok, súlylicencek | Model Manager (`CFA4-AI_modules`) |
| Jóváhagyási döntés | `crates/approval` |
| Média megnyitása | saját Rust motor először; FFmpeg/GStreamer csak fallback |

A Registry **adatot szolgáltat**. Nem választ útvonalat, nem ütemez, nem tölt modellt, nem hagy jóvá.

### 1.3 Kötelező CFA4-alapelvek

- Platform: Ubuntu 26.04 amd64. Más OS-ág nincs.
- Licenckapu: `GPL-3.0-or-later` kompatibilitás (`docs/licensing.md`). `incompatible` vagy `pending_review` adapter **semmilyen úton** nem válthat `Enabled`-re.
- Média: saját Rust médiamotor az alap; FFmpeg 9 (`CFA4_FFMPEG_MIN_VERSION=9.1`) és a rendszer GStreamer csak `crates/route` fallback. Sorrend: saját út → FFmpeg → GStreamer.
- Adat: PostgreSQL a `crates/store` kliensen át; második adatbázis nincs. Vágás, lejátszás, mentés adatbázis nélkül megmarad. A beépített adapterek DB nélkül is működnek.
- Rétegezés: új crate `crates/adapters` (`cfa4-adapters`), **L1**. Nincs UI, nincs hálózat, nincs adatbázis-függés. Perzisztencia: `crates/store` (L5). Parancsok: `crates/engine` `Session::execute`. GUI: `python/cfa4_qt/`, csak `cfa4-cli serve`.
- Never crash: minden hiba `Result`; parser korlátos; worker-összeomlás `Unhealthy`, nem CFA4-összeomlás.
- Idő: `cfa4_time::Tick` a médiaidőre; naptári idő `chrono` / UTC ezredmásodperc a store-ban, a meglévő `tasks` minta szerint.
- Minden funkció parancs. A Qt6 oldal csak engine-parancsot hív.

### 1.4 Jelenlegi kódbázis (ellenőrzött tények, 2026-12-22)

| Tény | Bizonyíték |
|---|---|
| `crates/adapters` **nem létezik** | a `crates/` listában nincs `adapters` |
| A router jelöltjei ma a `Router::register` + `routing.toml` + `catalog::CATALOG` | `crates/route/src/lib.rs`, `router.rs`, `catalog.rs`, `routing.toml` |
| Nincs `candidates(capability, constraints)` API a route crate-ben | `crates/route` nyilvános felülete: `Table`, `Router`, `catalog`, `report` |
| `cfa4-route` L1, **nincs workspace-crate függése** | `crates/route/Cargo.toml`; `docs/architecture.md` §1 |
| `media.backends` a `cfa4_media::backend_reports()` + fallback-lánc | `crates/engine/src/commands.rs`, `crates/media/src/backends.rs`, `crates/engine/src/media_route.rs` |
| Fallback sorrend golden teszt: saját motor → FFmpeg → GStreamer | `media_route.rs` `the_engine_comes_first_then_ffmpeg_then_gstreamer` |
| `crates/audit` AU-1: kanonikus forma + hash, **nincs adatbázis-író** | `crates/audit/src/lib.rs`, ADR-0008 |
| Store migráció: komponensenként `Step { version, up, down }` | `crates/store/src/migrate.rs`: `tasks`, `ai`, `cache`, `mi`, `plan` |
| DB nélkül a store `StoreError::Unavailable` (`DB_SERVER_MISSING` / `DB_SERVER_STOPPED`) | `crates/store/src/lib.rs` |
| `workers/usd-import` külön folyamat, **nem** `cfa4-ai-protocol` v3 | `workers/usd-import/README.md`, `crates/usd-import` |
| Sandbox profilok: `ProcessKind` 11 érték, köztük `MediaHost`, `PluginHost` | `crates/sandbox/src/profile.rs` |
| Engine parancsok: `cmd!` / `query!`, JSON params | `crates/engine/src/commands.rs` |
| Qt Media Backends: `python/cfa4_qt/media_backends.py` | `media.backends` + `prefs.set` |
| Inference Runtime oldal: `python/cfa4_qt/panels/settings_runtime.py` | szülőterv 4.2: Adapterek oldal ennek bővítése |
| i18n kapu: `python/tests/test_i18n_complete.py`, 32 teljes katalógus, 100% | `docs/localization-parity.md` |
| Fuzz: külön workspace `fuzz/`, célonként `fuzz/fuzz_targets/<név>.rs` | `fuzz/README.md` |

A szülőterv `main` @ `2dce5860ab` alapja óta a fenti szerződések érdemben nem változtak; ez a spec a `bd67a4a6e` állapotra épül.

---

## 2. `cfa4.adapter/v1` leíróséma

### 2.1 Azonosítók és korlátok

A `crates/route` azonosítószabálya az irányadó (`MAX_ID_LEN = 64`, `a-z 0-9 . _ - :`):

| Azonosító | Szabály |
|---|---|
| `adapter_id` | `cfa4.<terület>.<név>`, 1–64 bájt, a route `check_id` készlete; egyedi a Registryben |
| képesség `id` | `<terület>.<művelet>.<részlet>` (pl. `video.decode.hevc`), ugyanaz a készlet; egész `version` ≥ 1 |
| `kind` | `in_process` \| `system_library` \| `native_worker` \| `ai_worker` |
| `version` | SemVer 2.0.0 (`MAJOR.MINOR.PATCH`, előzetes és build meta megengedett) |
| TOML fájl | legfeljebb 256 KiB (a `routing.toml` korlátja) |
| képességek száma | legfeljebb 64 adapterenként |
| `display_name` | 1–128 Unicode skalár, vezérlőkarakter nélkül |

Ismeretlen mező: **elutasítás** (`ADAPTER_SCHEMA_INVALID`). A séma zárt (`additionalProperties: false`).

A szülőterv 4.3 mezőnevei és ez az F1 séma:

| Szülőterv 4.3 | F1 `cfa4.adapter/v1` | Megjegyzés |
|---|---|---|
| `adapter_version` | `version` | SemVer; a handshake ugyanezt küldi |
| `license` + `license_status` | `[license]` `spdx` + `gpl3_compat` | `gpl3_compat` ∈ `compatible` / `pending_review` / `incompatible` |
| `runtime_requirements` + `resource_estimate` | `[resource_profile]` | CPU/RAM/GPU/VRAM, egész MiB |
| `source_revision` | `[provenance].source_revision` | git SHA vagy csomagverzió |
| `entrypoint` | `[entrypoint]` + opcionális `worker_protocol` | worker: protokoll **3** |

### 2.2 Kötelező mezők

| Mező | Típus | Szabály |
|---|---|---|
| `schema_version` | string | pontosan `cfa4.adapter/v1` |
| `adapter_id` | string | 2.1 |
| `display_name` | string | megjelenített név; a GUI `tr()` kulcsa a `display_name`, a katalógus fordítja |
| `kind` | enum | 2.1 |
| `version` | SemVer string | |
| `capabilities` | tömb | legalább 1 elem; lásd 2.4 |
| `license.spdx` | SPDX-kifejezés | pl. `GPL-3.0-or-later`, `LGPL-2.1-or-later` |
| `license.gpl3_compat` | enum | a kapu eredménye; a parser **nem** találgat: a beépített TOML-ban a kiadó állítja, telepített workernél a licenckapu írja felül |
| `entrypoint` | tábla | `kind`-függő; lásd 2.5 |
| `resource_profile` | tábla | CPU/RAM kötelező; GPU/VRAM ha a backend gyorsítót használ |
| `sandbox_profile` | string | in-process: `engine`; `system_library`: `mediaHost`; worker: kötelező, a `ProcessKind::id()` egyike vagy a worker saját, később felvett profilja |
| `fallback_priority` | egész | 0–1000; kisebb = előrébb a Registry jelöltlistáján; a `routing.toml` sorrendje **felülírja** a route döntésében |
| `provenance` | tábla | forrás, revízió, hash; lásd 2.6 |

### 2.3 Opcionális mezők

| Mező | Típus | Mikor |
|---|---|---|
| `worker_protocol` | egész | kötelező `native_worker` és `ai_worker` esetén; értéke **3** (`cfa4-ai-protocol` v3). Más érték → `ADAPTER_PROTOCOL_UNSUPPORTED` |
| `input_schema` / `output_schema` | JSON Schema URI vagy beágyazott objektum | szerződés |
| `platform.os` | string | alap: `ubuntu-26.04`; más érték → `ADAPTER_PLATFORM_UNSUPPORTED` |
| `platform.arch` | string | alap: `x86_64` |
| `network` | `none` \| `approved_capability` | alap: `none` |
| `models` | Model Manager azonosítók | csak `ai_worker` |
| `requires.cfa4_ai_protocol` | SemVer tartomány | worker: alap `^3` |
| `requires.cfa4` | SemVer tartomány | alap `>=0.10` |
| `route_backend_id` | string | a `crates/route` mai backend-azonosítója (`ffmpeg`, `software`, `candle-cpu`…), ha a bejegyzés route-backend |
| `min_ffmpeg_version` | string | csak FFmpeg; a futásidejű kapu `CFA4_FFMPEG_MIN_VERSION` (`packaging/ffmpeg-version.env`) |
| `successor_id` | `adapter_id` | `Deprecated` állapotban az utód |
| `notes` | string | legfeljebb 256 bájt, a route backend-reason korlátja |

### 2.4 `capabilities` (verziózva)

```toml
[[capabilities]]
id = "video.decode.hevc"
version = 1
params = { bit_depth_max = 10, chroma = "4:2:0" }
```

- `id` + `version` együtt azonosít egy szerződést. Törő változás = új `version`.
- `params` zárt kulcskészlet képességenként; ismeretlen kulcs → `ADAPTER_SCHEMA_INVALID`.
- Egy képességet több adapter is nyújthat. A választás a `crates/route` dolga.

### 2.5 `entrypoint` és `worker_protocol`

| `kind` | Kötelező `entrypoint` mezők |
|---|---|
| `in_process` | `rust_crate` (pl. `cfa4-codecs`), `rust_symbol` (a regisztráló függvény vagy típus útja) |
| `system_library` | `library` (`ffmpeg` \| `gstreamer`), `min_version` ha van |
| `native_worker` | `binary` (abszolút vagy `$PATH` név), `host_crate` (pl. `cfa4-usd-import`), `worker_protocol = 3` a célállapot; a mai usd-import átmeneti kivétele a 5.2 |
| `ai_worker` | `manifest` (SDK v3 manifest út), `worker_protocol = 3` |

`native_worker` / `ai_worker` `sandbox_profile` nélkül → `ADAPTER_SANDBOX_REQUIRED`.

### 2.6 `resource_profile` és `provenance`

```toml
[resource_profile]
cpu_threads_max = 8          # egész, 1–1024
ram_mib_max = 2048           # egész MiB, nincs lebegőpont
gpu = "optional"             # none | optional | required
vram_mib_min = 0             # egész MiB; 0 ha gpu = none
npu = "none"                 # none | optional | required

[provenance]
source = "crates/codecs"
source_revision = "workspace"
build = "in-tree"
sha256 = ""                  # 64 hex, vagy üres beépített, forrásból épülő backendnél
signature = ""               # opcionális
```

Lebegőpontos szám a leíróban tilos (ugyanaz a szűkítés, mint az audit kanonikus formában). Méret, időkorlát, VRAM: egész.

### 2.7 JSON Schema (`cfa4.adapter/v1`)

A gépi séma a terv része; külön `docs/plans/CFA4-ADAPTER-REGISTRY-001/` mappa **nem** készül ebben az F1 körben (R1.14b: projektmappa csak gépi adatnak, jóváhagyás után). A kanonikus szöveg:

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://cfa4.local/schemas/cfa4.adapter.v1.json",
  "title": "cfa4.adapter/v1",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "schema_version", "adapter_id", "display_name", "kind", "version",
    "capabilities", "license", "entrypoint", "resource_profile",
    "sandbox_profile", "fallback_priority", "provenance"
  ],
  "properties": {
    "schema_version": { "const": "cfa4.adapter/v1" },
    "adapter_id": { "type": "string", "pattern": "^cfa4\\.[a-z0-9._:-]{1,59}$", "maxLength": 64 },
    "display_name": { "type": "string", "minLength": 1, "maxLength": 128 },
    "kind": { "enum": ["in_process", "system_library", "native_worker", "ai_worker"] },
    "version": { "type": "string", "pattern": "^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)(?:-[0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?$" },
    "capabilities": {
      "type": "array", "minItems": 1, "maxItems": 64,
      "items": {
        "type": "object", "additionalProperties": false,
        "required": ["id", "version"],
        "properties": {
          "id": { "type": "string", "pattern": "^[a-z0-9._:-]{1,64}$" },
          "version": { "type": "integer", "minimum": 1, "maximum": 65535 },
          "params": { "type": "object" }
        }
      }
    },
    "license": {
      "type": "object", "additionalProperties": false,
      "required": ["spdx", "gpl3_compat"],
      "properties": {
        "spdx": { "type": "string", "minLength": 1, "maxLength": 256 },
        "gpl3_compat": { "enum": ["compatible", "pending_review", "incompatible"] }
      }
    },
    "entrypoint": { "type": "object" },
    "worker_protocol": { "type": "integer", "minimum": 1, "maximum": 16 },
    "resource_profile": {
      "type": "object", "additionalProperties": false,
      "required": ["cpu_threads_max", "ram_mib_max", "gpu", "vram_mib_min"],
      "properties": {
        "cpu_threads_max": { "type": "integer", "minimum": 1, "maximum": 1024 },
        "ram_mib_max": { "type": "integer", "minimum": 1, "maximum": 1048576 },
        "gpu": { "enum": ["none", "optional", "required"] },
        "vram_mib_min": { "type": "integer", "minimum": 0, "maximum": 1048576 },
        "npu": { "enum": ["none", "optional", "required"] }
      }
    },
    "sandbox_profile": { "type": "string", "minLength": 1, "maxLength": 64 },
    "fallback_priority": { "type": "integer", "minimum": 0, "maximum": 1000 },
    "provenance": {
      "type": "object", "additionalProperties": false,
      "required": ["source", "source_revision", "build"],
      "properties": {
        "source": { "type": "string", "minLength": 1, "maxLength": 256 },
        "source_revision": { "type": "string", "minLength": 1, "maxLength": 128 },
        "build": { "type": "string", "minLength": 1, "maxLength": 64 },
        "sha256": { "type": "string", "pattern": "^$|^[0-9a-f]{64}$" },
        "signature": { "type": "string", "maxLength": 256 }
      }
    },
    "input_schema": {},
    "output_schema": {},
    "platform": {
      "type": "object", "additionalProperties": false,
      "properties": {
        "os": { "const": "ubuntu-26.04" },
        "arch": { "const": "x86_64" }
      }
    },
    "network": { "enum": ["none", "approved_capability"] },
    "models": { "type": "array", "items": { "type": "string", "maxLength": 128 }, "maxItems": 32 },
    "requires": {
      "type": "object", "additionalProperties": false,
      "properties": {
        "cfa4_ai_protocol": { "type": "string", "maxLength": 32 },
        "cfa4": { "type": "string", "maxLength": 32 }
      }
    },
    "route_backend_id": { "type": "string", "pattern": "^[a-z0-9._:-]{1,64}$" },
    "min_ffmpeg_version": { "type": "string", "maxLength": 32 },
    "successor_id": { "type": "string", "maxLength": 64 },
    "notes": { "type": "string", "maxLength": 256 }
  },
  "allOf": [
    {
      "if": { "properties": { "kind": { "enum": ["native_worker", "ai_worker"] } }, "required": ["kind"] },
      "then": { "required": ["worker_protocol"], "properties": { "worker_protocol": { "const": 3 } } }
    }
  ]
}
```

A TOML betöltő a táblát JSON-ná alakítja, majd ezt a sémát (vagy azzal bájtra egyező szabálykészletet) futtatja. A parser soha nem pánikol.

### 2.8 Példa: beépített Rust backend

Fájl (implementációkor): `crates/adapters/builtin/cfa4.codec.software.toml`

```toml
schema_version = "cfa4.adapter/v1"
adapter_id = "cfa4.codec.software"
display_name = "CFA4 software codecs"
kind = "in_process"
version = "0.10.0"
sandbox_profile = "engine"
fallback_priority = 10
route_backend_id = "software"

[[capabilities]]
id = "video.decode.h264"
version = 1

[[capabilities]]
id = "video.decode.hevc"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "compatible"

[entrypoint]
rust_crate = "cfa4-codecs"
rust_symbol = "cfa4_codecs::software"

[resource_profile]
cpu_threads_max = 88
ram_mib_max = 4096
gpu = "none"
vram_mib_min = 0
npu = "none"

[provenance]
source = "crates/codecs"
source_revision = "workspace"
build = "in-tree"
sha256 = ""

[platform]
os = "ubuntu-26.04"
arch = "x86_64"

network = "none"
```

### 2.9 Példa: FFmpeg fallback

Fájl: `crates/adapters/builtin/cfa4.media.ffmpeg.toml`

```toml
schema_version = "cfa4.adapter/v1"
adapter_id = "cfa4.media.ffmpeg"
display_name = "FFmpeg"
kind = "system_library"
version = "9.1.0"
sandbox_profile = "mediaHost"
fallback_priority = 80
route_backend_id = "ffmpeg"
min_ffmpeg_version = "9.1"

[[capabilities]]
id = "video.decode.fallback"
version = 1

[[capabilities]]
id = "media.fallback"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "compatible"

[entrypoint]
library = "ffmpeg"
min_version = "9.1"

[resource_profile]
cpu_threads_max = 16
ram_mib_max = 2048
gpu = "optional"
vram_mib_min = 0
npu = "none"

[provenance]
source = "packaging/ffmpeg-version.env"
source_revision = "9.1"
build = "cfa4-prebuilt-or-system"
sha256 = ""

[platform]
os = "ubuntu-26.04"
arch = "x86_64"

network = "none"

notes = "Supplementary decoder; CFA4 own engine first (ADR 0005). Min version from CFA4_FFMPEG_MIN_VERSION."
```

A GStreamer bejegyzés ugyanez a minta: `adapter_id = "cfa4.media.gstreamer"`, `route_backend_id = "gstreamer"`, `fallback_priority = 90`, licenc a rendszer csomagja szerint (`LGPL-2.1-or-later`, `gpl3_compat = "compatible"` a `docs/licensing.md` szerint).

### 2.10 Példa: izolált worker (`workers/usd-import`)

Fájl: `crates/adapters/builtin/cfa4.worker.usd-import.toml`

```toml
schema_version = "cfa4.adapter/v1"
adapter_id = "cfa4.worker.usd-import"
display_name = "OpenUSD import worker"
kind = "native_worker"
version = "0.10.0"
worker_protocol = 3
sandbox_profile = "pluginHost"
fallback_priority = 50
route_backend_id = ""

[[capabilities]]
id = "scene3d.import.usd"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "compatible"

[entrypoint]
binary = "/opt/cfa4/bin/cfa4-usd-import"
host_crate = "cfa4-usd-import"
env_override = "CFA4_USD_IMPORT"

[resource_profile]
cpu_threads_max = 8
ram_mib_max = 4096
gpu = "none"
vram_mib_min = 0
npu = "none"

[provenance]
source = "workers/usd-import"
source_revision = "workspace"
build = "optional-cmake"
sha256 = ""

[platform]
os = "ubuntu-26.04"
arch = "x86_64"

[requires]
cfa4_ai_protocol = "^3"
cfa4 = ">=0.10"

network = "none"

notes = "OpenUSD TOST-1.0 stays in the worker process (R5.4). Host: crates/usd-import."
```

A worker saját licence a host GPL-3.0-or-later leírójától külön mező a provenance-ban az AR-0 leltárban; a Registry a **CFA4-be kötött komponens** licenckapuját futtatja. Tisztázatlan OpenUSD-terjesztési kérdés → `pending_review`, nem `Enabled`.

---

## 3. Életciklus-állapotgép

### 3.1 Állapotok

Főút (szülőterv 4.4 + a feladat kötelező készlete):

`Declared → Validated → LicenseChecked → Installed → HealthChecked → Enabled`

További állapotok:

| Állapot | Jelentés |
|---|---|
| `Disabled` | felhasználó vagy policy kikapcsolta; újra `Enabled` csak a kapukon át |
| `Unhealthy` | health-check vagy handshake elbukott; a router kihagyja |
| `Rejected` | séma, duplikátum, platform vagy függőség miatt véglegesen (vagy új leíróig) elutasítva |
| `Deprecated` | elavult; utód `successor_id`; projekt nem törik el |
| `Removed` | nincs a futó nyilvántartásban; előzmény megmarad |

A szülőterv blokkoló nevei (`BlockedByLicense`, `BlockedByPlatform`, `BlockedByDependency`, `AwaitingApproval`) **okok**, nem külön perzisztált főállapotok: a rekord `Rejected` / `Disabled` / `HealthChecked` marad, a `reason_code` hordozza a blokkolást. `AwaitingApproval`: worker első engedélyezése `HealthChecked`-en áll, amíg a `crates/approval` jóvá nem hagyja; `Enabled` csak utána.

### 3.2 Engedélyezett átmenetek

| Honnan | Hova | Feltétel |
|---|---|---|
| *(nincs)* | `Declared` | leíró betöltve (beépített TOML vagy worker-manifest) |
| `Declared` | `Validated` | séma, azonosító, képesség-hivatkozás rendben |
| `Declared` | `Rejected` | `ADAPTER_SCHEMA_INVALID` vagy `ADAPTER_DUPLICATE_ID` |
| `Validated` | `LicenseChecked` | SPDX kiértékelve |
| `Validated` | `Rejected` | `ADAPTER_LICENSE_INCOMPATIBLE` vagy `ADAPTER_LICENSE_PENDING_REVIEW` |
| `LicenseChecked` | `Installed` | a futtatható / könyvtár jelen van (FFmpeg ≥ min. verzió) |
| `LicenseChecked` | `Rejected` | `ADAPTER_PLATFORM_UNSUPPORTED` |
| `LicenseChecked` | `Disabled` | hiányzó függőség: `ADAPTER_DEPENDENCY_MISSING` (újrapróbálható) |
| `Installed` | `HealthChecked` | `health_check` időkorláton belül siker |
| `Installed` | `Unhealthy` | `ADAPTER_UNHEALTHY` vagy `ADAPTER_HANDSHAKE_MISMATCH` |
| `HealthChecked` | `Enabled` | `license.gpl3_compat = compatible` **és** ismert `source_revision` **és** (worker esetén) approval, ha az első engedélyezés |
| `HealthChecked` | `Disabled` | felhasználói tiltás még engedélyezés előtt |
| `Enabled` | `Disabled` | `adapter.disable` |
| `Enabled` | `Unhealthy` | futás közbeni health/handshake hiba |
| `Enabled` | `Deprecated` | új főverzió / kivonás |
| `Disabled` | `HealthChecked` | `adapter.enable` után új health; licenc továbbra is `compatible` |
| `Disabled` | `Enabled` | **tilos közvetlenül**; mindig health + licenckapu |
| `Unhealthy` | `HealthChecked` | sikeres új `adapter.health_check` |
| `Unhealthy` | `Disabled` | felhasználói tiltás |
| `Unhealthy` | `Rejected` | ismételt handshake-eltérés policy szerint, vagy licencromlás |
| `Deprecated` | `Disabled` | kivezetés |
| `Deprecated` | `Removed` | nincs élő hivatkozás |
| `Rejected` | `Declared` | **csak** új vagy javított leíró újrabetöltésével |

### 3.3 Tiltott átmenetek (nem teljes lista, a kapu zárt)

- Bármely állapot → `Enabled`, ha `gpl3_compat` ∈ {`incompatible`, `pending_review`}.
- `Declared` → `Enabled`, `Validated` → `Enabled`, `LicenseChecked` → `Enabled`, `Installed` → `Enabled` (kihagyott kapu).
- `Rejected` → `Enabled`.
- `Unhealthy` → `Enabled` health nélkül.
- `Removed` → bármi, kivéve új `Declared` új telepítéssel.
- `incompatible` / `pending_review` adapter `adapter.enable`, Qt gomb, CLI, MCP, vezérlőcsatorna, automation, közvetlen store-írás: mind `ADAPTER_LICENSE_INCOMPATIBLE` vagy `ADAPTER_LICENSE_PENDING_REVIEW`. A store réteg ugyanezt a CHECK constraintet kapja (5.4).

### 3.4 Hibakódok

Stabil angol kód; a GUI fordít. A szülőterv 4.9 kódjai megmaradnak; a feladat által kért finomabb licencekódok elsődlegesek.

| Kód | Mikor | Állapot |
|---|---|---|
| `ADAPTER_SCHEMA_INVALID` | séma, ismeretlen mező, korlát | `Rejected` |
| `ADAPTER_DUPLICATE_ID` | `adapter_id` már foglalt | `Rejected` |
| `ADAPTER_LICENSE_INCOMPATIBLE` | `gpl3_compat = incompatible` | `Rejected`; soha nem `Enabled` |
| `ADAPTER_LICENSE_PENDING_REVIEW` | `gpl3_compat = pending_review` | `Rejected`; soha nem `Enabled` |
| `ADAPTER_LICENSE_BLOCKED` | gyűjtőkód a szülőtervből; a jelentés a fenti kettő egyikét is tartalmazza | mint fent |
| `ADAPTER_PLATFORM_UNSUPPORTED` | nem Ubuntu 26.04 / nem x86_64 | `Rejected` |
| `ADAPTER_DEPENDENCY_MISSING` | hiányzó könyvtár, worker, FFmpeg < min | `Disabled` |
| `ADAPTER_PROTOCOL_UNSUPPORTED` | `worker_protocol` ≠ 3 | `Rejected` |
| `ADAPTER_SANDBOX_REQUIRED` | worker profil nélkül | `Rejected` |
| `ADAPTER_HANDSHAKE_MISMATCH` | worker `adapter_id` / `version` / protokoll / képességlista eltér | `Unhealthy` |
| `ADAPTER_UNHEALTHY` | health timeout, összeomlás, hibás válasz | `Unhealthy` |
| `ADAPTER_NOT_FOUND` | ismeretlen `adapter_id` | parancshiba |
| `ADAPTER_INVALID_TRANSITION` | tiltott átmenet | állapot változatlan |
| `ADAPTER_APPROVAL_REQUIRED` | worker első `Enabled` jóváhagyás nélkül | `HealthChecked` marad |
| `ADAPTER_CANCELLED` | megszakított health vagy prepare | előző stabil állapot |
| `ADAPTER_STORE_DEGRADED` | DB hiány; a művelet memóriában sikerült, tartós előzmény nincs | figyelmeztetés a válaszban |
| `ADAPTER_ENABLE_REFUSED` | `adapter.enable` licenc vagy állapot miatt | állapot változatlan |

`EngineError::Other` a kódot az üzenet elején viszi, a meglévő `HUMAN_ONLY_REFUSED` mintára: `"ADAPTER_LICENSE_INCOMPATIBLE: …"`.

### 3.5 Szigorú licencszabály

`incompatible` vagy `pending_review` licencű adapter **semmilyen úton** nem válthat `Enabled`-re. Ez vonatkozik:

- `AdapterRegistry::set_state`;
- `adapter.enable`;
- Qt Engedélyezés gomb;
- CLI, MCP, vezérlőcsatorna, automation;
- `PgAdapterStore` `UPDATE`;
- Registry újratöltés / migráció.

A CHECK: `Enabled` sor csak `gpl3_compat = 'compatible'` mellett létezhet. A memóriabeli registry ugyanezt a predikátumot futtatja **minden** `set_state` előtt.

---

## 4. Rust interfész (`crates/adapters`)

Crate: `cfa4-adapters`, könyvtár `crates/adapters`. Réteg **L1**. Függés: `cfa4-time` (ha Tick kell), `cfa4-audit` (esemény hash), `serde`, `toml`, `thiserror`. **Nem** függ: `cfa4-store`, `cfa4-engine`, Qt, hálózat, `cfa4-route` (lásd 5.1 nyitott illesztés).

`xtask` `LAYERS`: `("adapters", 1)` az implementációs PR-ban; ez a dokumentációs PR nem módosítja.

Never crash: `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]`.

### 4.1 Típusok

```rust
// crates/adapters/src/lib.rs  (F1 szerződés; implementáció külön jóváhagyás után)

use std::time::Duration;

/// `cfa4.adapter/v1` azonosító. Ugyanaz a készlet, mint `cfa4_route` id-knél, de a crate
/// nem függ a route-tól: a szabályt helyben, 64 bájtos korláttal ellenőrzi.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdapterId(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    InProcess,
    SystemLibrary,
    NativeWorker,
    AiWorker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseStatus {
    Compatible,
    PendingReview,
    Incompatible,
}

impl LicenseStatus {
    /// Enabled csak Compatible mellett engedett.
    pub fn may_enable(self) -> bool {
        matches!(self, LicenseStatus::Compatible)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilitySpec {
    pub id: String,
    pub version: u32,
    pub params: Vec<(String, String)>, // csak string/egész értékek; lebegőpont tilos
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceProfile {
    pub cpu_threads_max: u32,
    pub ram_mib_max: u32,
    pub gpu: GpuNeed,          // None, Optional, Required
    pub vram_mib_min: u32,
    pub npu: GpuNeed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseSpec {
    pub spdx: String,
    pub gpl3_compat: LicenseStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub source: String,
    pub source_revision: String,
    pub build: String,
    pub sha256: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterDescriptor {
    pub schema_version: String, // "cfa4.adapter/v1"
    pub adapter_id: AdapterId,
    pub display_name: String,
    pub kind: AdapterKind,
    pub version: String,        // SemVer
    pub capabilities: Vec<CapabilitySpec>,
    pub license: LicenseSpec,
    pub entrypoint: Entrypoint,
    pub worker_protocol: Option<u32>,
    pub resource_profile: ResourceProfile,
    pub sandbox_profile: String,
    pub fallback_priority: u32,
    pub provenance: Provenance,
    pub route_backend_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterState {
    Declared,
    Validated,
    LicenseChecked,
    Installed,
    HealthChecked,
    Enabled,
    Disabled,
    Unhealthy,
    Rejected,
    Deprecated,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterRecord {
    pub descriptor: AdapterDescriptor,
    pub state: AdapterState,
    pub reason_code: Option<String>,
    pub reason_detail: String, // angol, ≤ 256 bájt
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityRef {
    pub id: String,
    pub version: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidateConstraints {
    pub require_gpu: bool,
    pub max_vram_mib: Option<u32>,
    pub allow_unhealthy: bool, // mindig false a route felé
}
```

### 4.2 `AdapterError`

```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdapterError {
    #[error("ADAPTER_SCHEMA_INVALID: {0}")]
    SchemaInvalid(String),
    #[error("ADAPTER_DUPLICATE_ID: {0}")]
    DuplicateId(String),
    #[error("ADAPTER_LICENSE_INCOMPATIBLE: {0}")]
    LicenseIncompatible(String),
    #[error("ADAPTER_LICENSE_PENDING_REVIEW: {0}")]
    LicensePendingReview(String),
    #[error("ADAPTER_PLATFORM_UNSUPPORTED: {0}")]
    PlatformUnsupported(String),
    #[error("ADAPTER_DEPENDENCY_MISSING: {0}")]
    DependencyMissing(String),
    #[error("ADAPTER_PROTOCOL_UNSUPPORTED: {0}")]
    ProtocolUnsupported(String),
    #[error("ADAPTER_SANDBOX_REQUIRED: {0}")]
    SandboxRequired(String),
    #[error("ADAPTER_HANDSHAKE_MISMATCH: {0}")]
    HandshakeMismatch(String),
    #[error("ADAPTER_UNHEALTHY: {0}")]
    Unhealthy(String),
    #[error("ADAPTER_NOT_FOUND: {0}")]
    NotFound(String),
    #[error("ADAPTER_INVALID_TRANSITION: {from} -> {to}: {why}")]
    InvalidTransition { from: String, to: String, why: String },
    #[error("ADAPTER_APPROVAL_REQUIRED: {0}")]
    ApprovalRequired(String),
    #[error("ADAPTER_CANCELLED: {0}")]
    Cancelled(String),
    #[error("ADAPTER_ENABLE_REFUSED: {0}")]
    EnableRefused(String),
}

impl AdapterError {
    pub fn code(&self) -> &'static str { /* a 3.4 tábla */ }
}
```

### 4.3 `Adapter` trait (végrehajtó)

A szülőterv 4.9 végrehajtói felülete. A health-check **megszakítható** (`deadline` + cancel flag).

```rust
pub trait Adapter: Send + Sync {
    fn descriptor(&self) -> &AdapterDescriptor;
    fn health_check(&self, deadline: Duration) -> Result<Health, AdapterError>;
    fn prepare(&self, req: &PrepareRequest) -> Result<Prepared, AdapterError>;
    fn execute(&self, job: &JobContext, input: Input) -> Result<Output, AdapterError>;
    fn cancel(&self, job_id: &str) -> Result<(), AdapterError>;
    fn cleanup(&self, job_id: &str);
    fn resource_estimate(&self, input: &InputMeta) -> ResourceEstimate;
}

pub struct Health {
    pub ok: bool,
    pub detail: String,
}
```

`cleanup` nem ad hibát kifelé úgy, hogy a hívó eldobja a folyamatot; a hiba napló + `Unhealthy`.

### 4.4 `AdapterRegistry` trait

```rust
pub trait AdapterRegistry: Send + Sync {
    fn load_builtin(&mut self) -> Result<(), AdapterError>;
    fn register(&mut self, d: AdapterDescriptor) -> Result<AdapterId, AdapterError>;
    fn get(&self, id: &AdapterId) -> Result<AdapterRecord, AdapterError>;
    fn list(&self) -> Vec<AdapterRecord>;
    /// Csak `Enabled` + `compatible` adapterek. A route jelöltlistája.
    fn candidates(
        &self,
        capability: &CapabilityRef,
        constraints: &CandidateConstraints,
    ) -> Vec<AdapterRecord>;
    fn set_state(
        &mut self,
        id: &AdapterId,
        to: AdapterState,
        reason: &str,
    ) -> Result<AdapterRecord, AdapterError>;
    fn health_check(&mut self, id: &AdapterId, deadline: Duration) -> Result<Health, AdapterError>;
}
```

`set_state` minden hívása:

1. ellenőrzi az átmeneti táblát;
2. `Enabled` célnál `license.gpl3_compat.may_enable()` hamis → `LicenseIncompatible` / `LicensePendingReview`, állapot változatlan;
3. siker esetén audit-esemény (5.3);
4. ha van store, ugyanabban a lépésben tartósít (5.4); store-hiba DB nélküli módban nem görgeti vissza a memóriaállapotot, `ADAPTER_STORE_DEGRADED` a jelentésben.

### 4.5 `InMemoryRegistry`

DB nélküli mód és tesztek. A beépített TOML-ok a binárisba ágyazva (`include_str!`), mint a `crates/route/routing.toml` (`Table::builtin`).

```rust
pub struct InMemoryRegistry {
    records: Vec<AdapterRecord>,
}

impl InMemoryRegistry {
    pub fn new() -> Self { Self { records: Vec::new() } }
}

impl AdapterRegistry for InMemoryRegistry { /* … */ }
```

Induláskor: `load_builtin` → minden beépített leíró végigmegy a `Declared…HealthChecked` kapun. Ami nincs telepítve (FFmpeg hiányzik, usd-import nincs a gépen), `Disabled` + `ADAPTER_DEPENDENCY_MISSING`, a saját Rust motor ettől még megy.

### 4.6 `PgAdapterStore` (`crates/store` kiegészítés)

A store L5. A `PgAdapterStore` **nem** kerül a `cfa4-adapters` crate-be.

```rust
// crates/store/src/adapters.rs  (implementáció AR-5)
pub struct PgAdapterStore { /* pool a Store-ból */ }

impl PgAdapterStore {
    pub fn upsert_record(&self, rec: &AdapterRecord) -> Result<(), StoreError>;
    pub fn append_event(&self, ev: &AdapterEvent) -> Result<(), StoreError>;
    pub fn load_all(&self) -> Result<Vec<AdapterRecord>, StoreError>;
}
```

Szerződésteszt: ugyanaz a viselkedés `InMemoryRegistry` és (ha van PostgreSQL) `PgAdapterStore` felett, a `MemoryTaskStore` / `TaskStore` minta szerint. `CFA4_PG_REQUIRE=1` a store teszteknél.

---

## 5. Integrációs szerződések

### 5.1 `crates/route`

**Mai állapot:** a router nem ismer Registry-t. Jelöltek: `Router::register(backend)`, sorrend: `routing.toml` + felhasználói `~/.config/cfa4/routing.toml`. A `catalog::CATALOG` érettséget és vendor-lockot ír le. Nincs `candidates(capability, constraints)`.

**Cél (AR-3), nulla regresszió:**

1. A Registry `candidates(capability, constraints)` adja az `Enabled` adaptereket.
2. A `Router` továbbra is a `routing.toml` sorrendjét, az eszközkészletet, a preferenciákat és a `Reason` kihagyási okokat használja. A tábla és a felhasználói felülbírálás **változatlan**.
3. Adapter, amely nincs `Enabled`, a láncban `declined` + ok (`Disabled`, `Unhealthy`, licenckód).
4. `cfa4-route` ma nem függ workspace crate-től. Két megengedett illesztés (az implementációs PR választ, rétegellenőrzéssel):
   - **A (ajánlott):** a `crates/engine` (L4) kérdez `candidates`-t, és csak az `Enabled` + `route_backend_id` párosokat regisztrálja a `Router`-en. A route crate függései nem bővülnek.
   - **B:** `cfa4-route` L1 → `cfa4-adapters` L1 azonos rétegű él, `xtask` engedélyezett éllistával. Csak akkor, ha az A mérhetően nem tartható.
5. `media.backends` bővítés (meglévő mezők megmaradnak, camelCase a mai `BackendReport` szerint):
   - `adapterId`
   - `adapterState`
   - `adapterReason` (kód + angol részlet)
   - `licenseStatus`
6. A saját motor (`id: "builtin"`) továbbra is első, `canDisable: false`.
7. Golden / egységtesztek, amelyeknek változatlannak kell maradniuk:
   - `crates/engine/src/media_route.rs`: `the_engine_comes_first_then_ffmpeg_then_gstreamer`, `a_switched_off_backend_is_left_out_and_reported`, `a_user_table_can_swap_or_drop_the_fallbacks`;
   - `crates/route` tábla- és coverage tesztek (`coverage_matches_the_workspace`);
   - `perf.stats` `route.<task>` lánc alakja bővülhet `adapterId`-vel, a meglévő `backend` / `declined` mezők megmaradnak.

`candidates` a route felé **soha** nem ad `Unhealthy`, `Disabled`, `Rejected`, `pending_review` vagy `incompatible` adaptert.

### 5.2 `cfa4-ai-protocol` v3 (`CFA4-sdk`)

- Worker-típusú adapter manifestje a SDK v3 sémája. A Registry ebből képez leírót; **nincs kettős forrás**.
- Handshake indításkor: a worker visszaküldi `adapter_id`, `version`, protokollverzió, képességlista. Eltérés → `Unhealthy` + `ADAPTER_HANDSHAKE_MISMATCH`, az ok a `adapter.inspect` és a `media.backends` / worker-jelentésben.
- Kötelező üzenetek: `cancel`, `heartbeat`, `progress`. Health = handshake + egy üres kérés, időkorláttal.
- Hálózat tiltott, kivéve `network = approved_capability` + `crates/approval`.
- **Mai eltérés (nyitott, AR-0/AR-4):** a `workers/usd-import` egy parancs / folyamat, JSON sor a stdouton, host: `cfa4-usd-import`. Ez **nem** v3 handshake. Átmenet: AR-4-ig a health a meglévő host `Error` útját használja (`Unavailable`, `Worker`, `BadScene`); a leíró `worker_protocol = 3` a **cél**. A v3-ra állítás külön worker-jóváhagyás (szülőterv 3. fejezet). Ugyanez vonatkozik `usd-probe` és `vdb` workerekre.

### 5.3 `crates/audit` (ADR-0008)

Minden állapotváltás kanonikus hash-ű eseményt ír.

- Crate ma: `canonical_bytes`, `event_hash`, domain `cfa4-audit/v1`. Nincs DB-író (EF-R1 a szülőterv 5.3, külön munka).
- Esemény `type`: `adapter.state_changed`.
- Kötelező mezők (nincs lebegőpont): `schema_ver`, `type`, `adapter_id`, `from_state`, `to_state`, `reason_code`, `actor_kind`, `seq`, `prev_hash`. A `hash` az `event_hash` szerint.
- Fail-closed, ha az audit-író már él: az állapotváltás nem történik meg, ha az esemény nem írható (ADR-0008). Amíg csak a hash-könyvtár van, az F2 implementáció a kanonikus eseményt előállítja és a store `adapter.event` sorába teszi; a hash egyezését a `crates/audit` vektorok mintájára teszteli.
- Személyes adat nem kerül a láncba.

Példa (hash nélkül, szemléltetés):

```json
{
  "schema_ver": 1,
  "type": "adapter.state_changed",
  "adapter_id": "cfa4.media.ffmpeg",
  "from_state": "HealthChecked",
  "to_state": "Enabled",
  "reason_code": "ADAPTER_OK",
  "actor_kind": "os_user"
}
```

### 5.4 `crates/store` — PostgreSQL séma és DB nélküli degradáció

Új migrációs komponens: `"adapters"` a `migrate::components()` listában, a meglévő `Step` mintával. Séma neve: `adapters` (nem ütközik a `tasks` / `ai` / `cache` / `mi` / `plan` sémákkal). A szülőterv `adapter_registry` / `adapter_events` neveit a PostgreSQL séma + tábla bontás váltja: `adapters.registry`, `adapters.event`.

```sql
CREATE SCHEMA adapters;

CREATE TABLE adapters.registry (
    adapter_id text PRIMARY KEY CHECK (length(adapter_id) BETWEEN 1 AND 64),
    state text NOT NULL CHECK (state IN (
        'Declared','Validated','LicenseChecked','Installed','HealthChecked',
        'Enabled','Disabled','Unhealthy','Rejected','Deprecated','Removed'
    )),
    gpl3_compat text NOT NULL CHECK (gpl3_compat IN ('compatible','pending_review','incompatible')),
    descriptor jsonb NOT NULL,
    reason_code text,
    reason_detail text NOT NULL DEFAULT '',
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT adapters_enabled_requires_compatible
        CHECK (state <> 'Enabled' OR gpl3_compat = 'compatible')
);

CREATE INDEX adapters_registry_state ON adapters.registry (state);
CREATE INDEX adapters_registry_compat ON adapters.registry (gpl3_compat);

CREATE TABLE adapters.event (
    seq bigserial PRIMARY KEY,
    adapter_id text NOT NULL REFERENCES adapters.registry (adapter_id),
    from_state text NOT NULL,
    to_state text NOT NULL,
    reason_code text NOT NULL,
    event jsonb NOT NULL,
    prev_hash text NOT NULL CHECK (prev_hash ~ '^[0-9a-f]{64}$'),
    hash text NOT NULL CHECK (hash ~ '^[0-9a-f]{64}$'),
    at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX adapters_event_adapter ON adapters.event (adapter_id, seq);
```

`adapters.event` csak hozzáfűzés: `UPDATE`/`DELETE`/`TRUNCATE` triggerrel tiltva, az ADR-0008 / `plan.forbid_change` minta szerint. Nincs idegen kulcs más sémába.

**DB nélküli viselkedés:**

- `Store::connect` → `DB_SERVER_MISSING` / `DB_SERVER_STOPPED`: a motor `InMemoryRegistry`-t használ.
- Beépített adapterek betöltődnek, health lefut, `Enabled` a licenckapu után.
- Felhasználói `enable`/`disable` a folyamat élettartamáig él; újraindítás után a beépített alapállapot áll vissza (FFmpeg/GStreamer kapcsoló ma is preference: `media.<id>Backend` — ezt az AR-5 **nem** töri el; a preference és a Registry `Disabled` állapota egyeztetendő, lásd 8. fejezet).
- Vágás, lejátszás, mentés változatlan.
- A válasz `store: "memory"` vagy `store: "postgres"` mezőt kap.

---

## 6. Engine-parancsok és Qt6 UI

Minden parancs `Session::execute` / `cfa4-cli serve`. A Qt csak ezeket hívja. JSON kulcsok: a motor parancsainál a meglévő camelCase a kimeneten (`media.backends`); a bemenet kövesse a parancs `params` leírását.

Lekérdezések: `query!` (`journal: false`). Állapotváltók: `cmd!` (`journal: true`). Egyik `adapter.*` parancs sem `human_only`, **kivéve** ha a worker első engedélyezése approvalt kér: akkor az approval a meglévő `human_only` / approval úton megy, az `adapter.enable` önmagában nem kerül a `HUMAN_ONLY` listára új ADR nélkül.

Hosszú `adapter.health_check`: `jobs.*` / cancel zászló, a `jobs.cancel` mintára; `deadline_ms` kötelező felső korlát (alap 5000, max 60000). Megszakítás → `ADAPTER_CANCELLED`.

### 6.1 Parancslista

A szülőterv 4.2 azonosítói (`adapters.list`, `adapters.get`, `adapters.health`, `adapters.enable`, `adapters.disable`) és ez a spec:

| F1 parancs (ez a spec) | Szülőterv 4.2 | Szerep |
|---|---|---|
| `adapter.list` | `adapters.list` | lista |
| `adapter.inspect` | `adapters.get` | egy rekord |
| `adapter.health_check` | `adapters.health` | health + handshake |
| `adapter.enable` | `adapters.enable` | engedélyezés a kapukon át |
| `adapter.disable` | `adapters.disable` | tiltás |

Az implementáció **ezeket** az `adapter.*` azonosítókat használja (a feladat kötelező listája). A szülőterv többes számú neveit nem kell második parancsként felvenni.

#### `adapter.list`

- params: `{"kind": optional, "state": optional, "capability": optional}`
- kimenet: `{"adapters":[ AdapterSummary ], "store":"memory"|"postgres"}`
- `AdapterSummary`: `adapterId`, `displayName`, `kind`, `version`, `state`, `reasonCode`, `reasonDetail`, `licenseSpdx`, `gpl3Compat`, `routeBackendId`

#### `adapter.inspect`

- params: `{"adapterId": str}`
- kimenet: teljes `AdapterRecord` JSON + `health` utolsó eredménye + `candidates` képességenként nem kell
- hiba: `ADAPTER_NOT_FOUND`

#### `adapter.enable`

- params: `{"adapterId": str}`
- előfeltétel: `HealthChecked` vagy (`Disabled` és új health siker); licenc `compatible`
- kimenet: frissített summary
- hiba: `ADAPTER_ENABLE_REFUSED`, `ADAPTER_LICENSE_*`, `ADAPTER_APPROVAL_REQUIRED`, `ADAPTER_INVALID_TRANSITION`

#### `adapter.disable`

- params: `{"adapterId": str, "reason": optional str}`
- `builtin` saját motor (`cfa4.codec.software` és a kötelező CPU út) **nem** tiltható, a mai `canDisable: false` mintára
- kimenet: summary `state=Disabled`

#### `adapter.health_check`

- params: `{"adapterId": str, "deadlineMs": optional int}`
- kimenet: `{"adapterId", "ok", "state", "reasonCode", "reasonDetail", "elapsedMs"}` — `elapsedMs` egész
- worker eltérés: `ok=false`, `state=Unhealthy`, `reasonCode=ADAPTER_HANDSHAKE_MISMATCH`
- megszakítható

További, AR-5-ben kötelező lekérdezés: `adapter.candidates` `{"capability": str, "version": int}` → a route-nak átadható lista (csak `Enabled`).

### 6.2 Hibakezelés és megszakíthatóság

- Ismeretlen parancs: meglévő `EngineError::UnknownCommand`.
- Rossz params: `EngineError::BadParams`.
- A parancs soha nem pánikol worker-kimenetre.
- `adapter.health_check` figyeli a cancel zászlót; timeout = `ADAPTER_UNHEALTHY`.
- A Qt `on_error` a kódot és a lefordított szöveget mutatja; a motor angolul marad.

### 6.3 Qt6 Adapterek oldal

**Hely:** Beállítások ▸ Futtatókörnyezet ▸ Adapterek. A szülőterv a `settings_runtime.py` bővítését írja. A mai fájl a Local AI ▸ Inference Runtime oldal (`RUNTIME_PAGE = "localAiRuntime"`). Az Adapterek oldal **külön** oldal ugyanebben a Settings-fában, új modul: `python/cfa4_qt/panels/settings_adapters.py`. A runtime oldal megmarad.

**Object name-ek:** `settings.adapters`, `settings.adapters.table`, `settings.adapters.enable`, `settings.adapters.disable`, `settings.adapters.health`, `settings.adapters.reason`, `settings.adapters.error`, `settings.adapters.refresh`.

**Táblázat oszlopai:**

| Oszlop | Forrás |
|---|---|
| Név | `displayName` (i18n) |
| Azonosító | `adapterId` |
| Kind | `kind` |
| Verzió | `version` |
| Állapot | badge: `Enabled` / `Disabled` / `Unhealthy` / `Rejected` / egyéb |
| Licenc | `licenseSpdx` + `gpl3Compat` |
| Ok | `reasonCode` + `reasonDetail` (elutasítás vagy hiba) |
| Route backend | `routeBackendId` |

**Műveletek:** Engedélyezés, Tiltás, Állapotellenőrzés, Frissítés. Az Engedélyezés gomb inaktív, ha `gpl3Compat != compatible` vagy az állapot nem engedi; a tiltás oka a Reason oszlopban látszik. Nincs hálózati hívás a panelből.

**Offscreen smoke:** `QT_QPA_PLATFORM=offscreen`, a meglévő Qt tesztek mintája (`python/tests/test_qt_gui.py` nem blokkoló a coordination §3.4 szerint; a spec a smoke-ot az AR-AC-07-hez köti). A panel `adapter.list` hamis motorral is felépül.

**i18n:** minden `tr()` / `fmt()` / `N_()` szöveg mind a 32 teljes `i18n/<kód>.tsv` katalógusban 100%, `python/tests/test_i18n_complete.py`. Kötelező kulcsok (angol forrás a kódban):

- `Adapters`
- `Adapter`
- `Enable adapter`
- `Disable adapter`
- `Check adapter health`
- `Adapter state`
- `Adapter reason`
- `License status`
- `Compatible`
- `Pending review`
- `Incompatible`
- `Declared`
- `Validated`
- `License checked`
- `Installed`
- `Health checked`
- `Enabled`
- `Disabled`
- `Unhealthy`
- `Rejected`
- `Deprecated`
- `Removed`
- `The adapter cannot be enabled because its license is not compatible.`
- `The adapter license is pending review and cannot be enabled.`
- `The worker handshake did not match the registry descriptor.`
- `Adapter health check was cancelled.`
- `Built-in adapters keep working without the database.`

Új kulcs az implementációs PR-ban a fenti lista bővítése nélkül nem kerülhet a panelre.

---

## 7. Munkacsomagok és elfogadás

Implementáció csak F0/AR-0 **PASS** és **külön tulajdonosi jóváhagyás** után. Ez az F1 dokumentum nem indít kódot.

### 7.1 Munkacsomagok

| Csomag | Tartalom | Kapu |
|---|---|---|
| **AR-0** | Leltár: `crates/route` `CATALOG` + `routing.toml` backendek, `crates/ffmpeg`, `crates/gstreamer`, `workers/*`, `crates/speech`, `crates/tts`, `crates/face`; leíró-tervezet; licencmátrix | STOP, ha licenc vagy eredet tisztázatlan |
| **AR-1** | `cfa4.adapter/v1` séma, `crates/adapters` típusok, validátor, `builtin/*.toml`, parser korlátok | AR-AC-02, AR-AC-08 |
| **AR-2** | Állapotgép, licenckapu, audit-esemény kanonikus hash-sel | AR-AC-03, AR-AC-04 |
| **AR-3** | Route bekötés (`candidates` az engine-en át), `media.backends` bővítés, golden tesztek | AR-AC-01, AR-AC-06 |
| **AR-4** | SDK v3 manifest-import + handshake; usd-import átmenet dokumentálva | AR-AC-05 |
| **AR-5** | `crates/store` `adapters` migráció, `adapter.*` parancsok, Qt6 oldal, i18n 100% | AR-AC-06, AR-AC-07 |

Minden csomag végén PASS/FAIL/BLOCKED jelentés bizonyítékkal. F1 kapu (szülőterv 8. fejezet): STOP, ha nincs hibakezelés vagy megszakítás — ez a spec a 3.4, 6.1 és 6.2 pontban rögzíti.

### 7.2 Elfogadási kritériumok

| ID | Kritérium |
|---|---|
| **AR-AC-01** | Minden meglévő backend leíróval rendelkezik; a `crates/route` csak Registry-n keresztül kap `Enabled` jelöltet (illesztés A vagy B). |
| **AR-AC-02** | Érvénytelen séma, duplikált azonosító, inkompatibilis licenc tesztben elutasítva, a 3.4 kóddal. |
| **AR-AC-03** | `incompatible` / `pending_review` adapter semmilyen úton nem kapcsolható `Enabled`-re (memória, store CHECK, minden parancsút). |
| **AR-AC-04** | Minden állapotváltás audit-eseményt ír, kanonikus hash-sel (`crates/audit` `event_hash`). |
| **AR-AC-05** | Worker handshake-eltérés → `Unhealthy`, a router kihagyja, a jelentés okot mutat. |
| **AR-AC-06** | PostgreSQL nélkül a beépített adapterek működnek; a médiaútvonal golden tesztjei regresszió nélkül maradnak (saját motor → FFmpeg → GStreamer). |
| **AR-AC-07** | Qt6 oldal: lista, állapot-badge, ok, engedélyezés/tiltás; offscreen smoke; i18n teljesség (`test_i18n_complete.py`). |
| **AR-AC-08** | Fuzz-cél a leíró-parserre: `fuzz/fuzz_targets/adapter_descriptor.rs`, harness a `fuzz/src/lib.rs` `TARGETS` listában; soha nem pánikol, a kimenet `Ok` vagy `ADAPTER_SCHEMA_INVALID`. |

### 7.3 Teszt- és fuzz-terv

**Egység (`crates/adapters`):**

- érvényes három példa (2.8–2.10) betöltődik;
- ismeretlen mező, túl hosszú id, üres capabilities → `ADAPTER_SCHEMA_INVALID`;
- két azonos `adapter_id` → `ADAPTER_DUPLICATE_ID`;
- `pending_review` → `set_state(Enabled)` hiba, állapot nem `Enabled`;
- tiltott átmenet tábla minden tiltott cellája;
- `candidates` kihagyja a nem `Enabled` rekordokat;
- hostile TOML: 256 KiB fölött elutasítás, nem OOM.

**Integráció:**

- `InMemoryRegistry` DB nélkül;
- store tesztek skip PostgreSQL nélkül, `CFA4_PG_REQUIRE=1` kötelezővé teszi;
- `media.backends` régi mezői megmaradnak;
- `media_route` golden tesztek zöldek.

**Parancs / Qt:**

- `adapter.enable` pending licenccel hibakód;
- health cancel;
- offscreen panel felépül;
- i18n 100%.

**Fuzz (AR-AC-08):**

- cél neve: `adapter_descriptor`;
- bemenet: nyers bájtok, TOML-ként és JSON-ként is megkísérelve;
- elvárt: nincs pánik, nincs korlátlan foglalás;
- seed: a 2.8–2.10 példák;
- a `fuzz/` saját workspace; a minőségi kapuk nem futtatják a libFuzzer-t; `(cd fuzz && cargo test --lib --release)` smoke az új célra az implementációs PR-ban.

Ez a dokumentációs kör **nem** futtat `cargo` fordítást vagy tesztet.

### 7.4 F1 kapukritériumok (ez a dokumentum)

Az F1 specifikáció akkor kész, ha:

1. a 2–7. fejezet minden kötelező szerződést tartalmaz (séma, állapotgép, Rust felület, route/SDK/audit/store, parancsok, Qt, AC);
2. a hibakódok és a licenc-tiltás zártak;
3. a health-check megszakítható;
4. a kódbázis-eltérések a 8. fejezetben nyitott kérdésként szerepelnek;
5. implementáció nincs ebben a körben.

---

## 8. Nyitott kérdések és feltárt ütközések

Ezek **nem** döntések. Az implementáció előtt a tulajdonos vagy a szülőterv következő revíziója zárja le őket. A szűkebb olvasat addig érvényes (R0.1).

1. **Nincs `candidates` a mai `crates/route`-ban.** A bekötés új API vagy engine-oldali szűrés. A route crate ma workspace-függés nélküli L1; a 5.1 **A** illesztés ezt megőrzi.
2. **Parancsnevek:** szülőterv `adapters.list` / `adapters.get` / `adapters.health` vs. ez a spec `adapter.list` / `adapter.inspect` / `adapter.health_check`. Az F1 a feladat szerinti `adapter.*` neveket rögzíti.
3. **Állapotnevek:** a szülőterv `BlockedByLicense` stb. Itt okkódok; a perzisztált állapot a 3.1 készlet. Ha a tulajdonos külön blokkoló állapotokat kér, az állapotgép bővül, a licencszabály nem lazul.
4. **`workers/usd-import` nem v3 protokoll.** Az AR-4 cél a v3 handshake; a mai host JSON. A worker v3-ra állítása külön jóváhagyás.
5. **`crates/audit` még nem ír adatbázisba.** AR-AC-04 a kanonikus hash-t követeli; a tartós lánc az EF-R1 írótól függ. Addig a store `adapters.event` sor + hash a minimum.
6. **FFmpeg/GStreamer ki/be ma preference** (`media.<id>Backend`, `set_backend_enabled`). A Registry `Disabled` és ez a kapcsoló egy igazságforrást kíván; az AR-3/AR-5 nem vezethet be második kapcsolót.
7. **`settings_runtime.py` ma Inference Runtime**, nem Adapterek oldal. A spec külön `settings_adapters.py` oldalt ír elő ugyanabban a Settings-fában.
8. **OpenUSD TOST-1.0** a workerben marad; a leíró `gpl3_compat` értékét az AR-0 licencmátrix állítja. Tisztázatlanság = `pending_review` = nem `Enabled`.
9. **Szülőterv a `main`-en:** a v1.2 szöveg a nyitott [#1229](https://github.com/ubuntuokos/CFA4-editor/pull/1229) PR-ban van. Ez a spec arra a v1.2 4. és 12. fejezetre épül. A `docs/plans/README.md` jegyzéket a #1229 is módosítja (új sor); ez a PR csak a saját `CFA4-ADAPTER-REGISTRY-001` sorát adja hozzá a `main` jegyzékéhez.
10. **Rétegtábla:** `cfa4-adapters` felvétele a `xtask` `LAYERS` és a `docs/architecture.md` §1 sorába implementációs feladat, nem ez a PR.

---

## 9. Hivatkozások

- Szülőterv: `CFA4-TECH-ADAPTATION-MASTER-001` v1.2, 4. és 12. fejezet
- [ADR-0004](../adr/ADR-0004-compute-routing.md), [ADR-0005](../adr/ADR-0005-media-backends.md), [ADR-0008](../adr/ADR-0008-cfa4-audit.md)
- [`docs/licensing.md`](../licensing.md), [`docs/architecture.md`](../architecture.md), [`docs/rules/never-crash.md`](../rules/never-crash.md)
- [`crates/route/README.md`](../../crates/route/README.md), [`crates/store/README.md`](../../crates/store/README.md), [`crates/audit/src/lib.rs`](../../crates/audit/src/lib.rs)
- [`workers/usd-import/README.md`](../../workers/usd-import/README.md)
- [`docs/localization-parity.md`](../localization-parity.md), [`fuzz/README.md`](../../fuzz/README.md)
- [`packaging/ffmpeg-version.env`](../../packaging/ffmpeg-version.env)
