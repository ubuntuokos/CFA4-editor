# CFA4-ACCEL-G5-PATCH-REVIEW-001 – A „G5: film…craft-accel” patch elemzése és javaslat

**Verzió:** FINAL 1.0 (jóváhagyva 2026-12-07, tulajdonos: „Javasolt következő lépések és a Döntendő kérdések: elfogadom, írd át eldöntöttre”; majd „jóváhagyom, véglegesítsd és mehet a fejlesztés”)
**Dátum:** 2026-12-07
**Vizsgált anyag:** `fd2197d5` „G5: film…craft-accel, vendor-neutral acceleration planning” (2026-10-24, session `01DXkz…`), 12 fájl, +1132 sor
**Összevetve:** `main` @ `ccc23e03` (2026-12-07)

---

## I. Rövid válasz

**A patch nem kerül be (D1).** A tartalma (eszközleltár `/sys`-ből, backend-katalógus,
CPU-ra végződő tartaléklánc, gyártói kötés kikapcsolása, gyártófüggetlenségi lefedettség) **már
benne van a `main`-ben, bővebben**, a `cfa4-route` crate-ben (ADR 0004 0. fázisa, ugyanazon a
napon indult, 2026-10-24; tulajdonosi elfogadás 2026-10-25). A patch ennek egy korábbi, párhuzamos
változata. Ha bekerülne, két egymással versengő „melyik háttér fusson” forrás lenne a kódban.

A valódi teendő a patch README „Not yet” részéből és a G5-ből: az **ADR 0004 hátralévő fázisai**
(II. és IV. rész).

## II. Tények

### 1. Ráilleszthetőség

| Pont | Eredmény |
|---|---|
| `Cargo.toml` / `Cargo.lock` | Nem illeszkedik: a munkaterület `film…craft-*` neveit közben `cfa4-*`-ra cseréltük. |
| `film…craft-accel` név | **Szabálysértő** (R3.5): a `python/tests/test_independence.py` a `film…craft` mintát tiltja. |
| `docs/architecture.md`, `xtask/src/main.rs` | A környező sorok megváltoztak; az L1-listában már ott a `route`. |
| `probe()` | `cfg!(target_os = "linux")` ágat tartalmaz; a CFA4 csak Linux, ilyen feltételt új kódba nem írunk. |

### 2. A patch és a `cfa4-route` megfeleltetése

| Patch (`crates/accel`) | Ma a `main`-ben (`crates/route`) | Különbség |
|---|---|---|
| `probe.rs`: `renderD*`, `accel*`, 64 bájt/attribútum, 64 csomópont, gyanús nevek kiszűrése | `probe.rs`: ugyanez (`MAX_ATTR_BYTES = 64`, `MAX_DEVICES`, `MAX_NAME_LEN`), plusz a CPU mint eszköz, szabad memória, USB-kamerák, memória/zram/cgroup | a route bővebb |
| `catalog.rs`: 5 workload, `Maturity`, `vendor_lock` | `catalog.rs`: 5 család (display, codec_decode, codec_encode, ai, compute), ugyanez a mező-készlet plusz `runs_on`; teszt, hogy a katalógus és a `routing.toml` egyezik | a route bővebb |
| `plan.rs`: rögzített sorrend a kódban | `router.rs` + `routing.toml`: sorrend táblából, felhasználói felülírással, memóriakerettel, futás közbeni továbblépéssel (`next_after`) | a route bővebb |
| `Settings { preferences, allowVendorLocked, includePlanned }` | `Preferences` (családonként Automatikus / egy eszköz / csak CPU), `allow_vendor_locked` | megfelel |
| `coverage()` + `coverage_matches_the_workspace` | `coverage()` + azonos nevű teszt | megfelel |
| „Not yet: `platform::register()` a tervet kérdezze” | **kész**: `crates/platform/src/routes.rs`, a dekóder és az NVENC-export a routeren át; `perf.stats` → `route.*` | kész |

### 3. Elavult állítások a patchben

- „NVENC HEVC Windows-only so far”: ma Linuxon is van NVENC HEVC, Main 10 HDR-rel (`crates/platform/src/nvenc/hevc.rs`, gaps G5).
- AI GPU-háttérként „wgpu compute”: az ADR 0004 4. döntése szerint a GPU-s MI-futtató a **Burn** (Vulkan, CUDA), nem saját wgpu-shader.
- „NPU: tulajdonosi döntés kell”: a döntés megvan (ADR 0004, 3. döntés: először Intel NPU OpenVINO-val, AMD csak felismerés).

### 4. Amit érdemes megtartani a patchből

Semmi olyat, ami a `cfa4-route`-ból hiányzik. Egy apróság: a patch README-jének táblázata
(„workload / gyártófüggetlen ma / gyártóhoz kötött / tervezett”) jól olvasható összefoglaló; ha
kell, a `crates/route/README.md`-be a `coverage()` alapján átvehető. Ez nem önálló munka.

## III. A G5 mai állása a gyorsítási terv szemszögéből

ADR 0004, Lépések:

| Fázis | Tartalom | Állapot |
|---|---|---|
| 0 | `cfa4-route` | kész |
| 1 | mai utak a routeren át | **részben**: dekóder + NVENC kész; **wgpu-adapterválasztás és #632 hátra** |
| 2 | Burn (Vulkan, CUDA) Whisperhez és Kokoróhoz | tervezett |
| 3 | saját VA-API kódolás AMD-n és Intelen | tervezett |
| 4 | Intel NPU OpenVINO-val | tervezett |
| 5 | Beállítások ▸ Teljesítmény, útvonal-nézet (Qt6) | tervezett |

A referenciagépen (`docs/development/reference-machine.md`) csak NVIDIA GPU van (RTX A1000
kijelzőhöz, RTX A4000 számításra), Intel/AMD GPU és NPU nincs.

## IV. Elfogadott következő lépések (sorrendben)

A sorrendet a tulajdonos 2026-12-07-én elfogadta. Mind az ADR 0004 keretén belül; mindegyikhez külön,
részletes terv készül jóváhagyásra, fejlesztés csak annak jóváhagyása után indul (R1.1, R1.2a).

1. **ADR 0004 1. fázis befejezése: wgpu-adapterválasztás a routeren át, #632.**
   - A `cfa4-gpu` adapterlistáját (diszkrét / integrált / szoftveres llvmpipe) a router
     `Inventory`-jához kötni, és a `display` család döntése válassza ki az adaptert.
   - #632: szoftveres adapteren ne „csendben” fusson minden CPU-n, hanem a router `cpu-compositor`
     útja vagy figyelmeztetés legyen, a döntés okával a `perf.stats`-ban.
   - Indok: ez a [CFA4-GPU-INTEROP-001](CFA4-GPU-INTEROP-001.md) előfeltétele is
     (az NVDEC és a wgpu ugyanazt a GPU-t használja; a referenciagépen két kártya van).
   - Mérhető a referenciagépen. Becslés: 15–25 h.
2. **ADR 0004 5. fázis, minimális rész: a router döntéseinek megjelenítése a Qt6 GUI-ban.**
   - Csak olvasó nézet (család → választott út → kihagyott utak okai), a meglévő `route.*`
     `perf.stats` adatból. A Hardver beállításoldal (`CFA4-SETTINGS-HW-*`) mellé.
   - Becslés: 10–15 h.
3. **ADR 0004 3. fázis: saját VA-API H.264 / HEVC kódolás.**
   - A G5 legnagyobb gyártófüggetlenségi hiánya: AMD és Intel ma CPU-n kódol.
   - Csak „kísérleti” jelöléssel szállítható (ADR 0004, 5. döntés), mert a referenciagépen nincs
     Intel/AMD GPU; a fizikai teszt sort kap a `docs/development/deferred-physical-tests.md`-ben
     (R1.15). Becslés: 40–70 h.
4. **2. és 4. fázis** (Burn, Intel NPU): a referenciagépen a Burn CUDA mérhető, a Burn Vulkan és az
   NPU nem; ezek a 3. lépés után, külön tervvel.

## V. Döntések (elfogadva 2026-12-07)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | Elvetjük-e a patchet, mert a `cfa4-route` lefedi? | **Igen, a patch elvetve.** |
| D2 | Melyik lépéssel induljon a munka? | **IV/1** (wgpu-adapter + #632): a referenciagépen mérhető, és a GPU-interop tervet is feloldja. |
| D3 | Átvegyük-e a patch README-jének állapottáblázatát a `crates/route/README.md`-be? | Igen, de csak az IV/1 PR-jában, mellékesen. |
