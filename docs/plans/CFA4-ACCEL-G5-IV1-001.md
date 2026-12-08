# CFA4-ACCEL-G5-IV1-001 – A kompozitor GPU-ja a routeren át, és a szoftveres adapter (#632)

**Verzió:** FINAL 1.0 (jóváhagyva 2026-12-07, tulajdonos: „igen jóváhagyom”; D1–D3 a javasolt döntésekkel)
**Dátum:** 2026-12-07
**Előzmény:** [CFA4-ACCEL-G5-PATCH-REVIEW-001](CFA4-ACCEL-G5-PATCH-REVIEW-001.md) IV/1 és D2 (jóváhagyva 2026-12-07); ADR 0004 1. fázis hátralévő része
**Érintett:** `crates/platform/src/routes.rs`, `crates/gpu/src/export_renderer.rs`, `apps/cfa4-cli/src/{main,serve}.rs`, `crates/route/README.md`, dokumentáció

---

## I. Cél

1. A GPU-s kompozitor (előnézet és export, `cfa4-gpu` közös eszköze) adapterét a **`cfa4-route` `display` családja** döntse el, ugyanúgy, mint a dekódert és az NVENC-et; a döntés és a kihagyott utak oka látsszon a `perf.stats` `route.display` kulcsán.
2. **#632:** szoftveres raszterizálón (llvmpipe, lavapipe, SwiftShader) az export se fusson „csendben” a GPU-s úton, amely ott lassabb a CPU-renderernél: ilyenkor a CPU-renderer dolgozzon, okkal naplózva, és csak kifejezett kérésre fusson a szoftveres adapteren.

## II. Tények (2026-12-07, `main` @ `ccc23e03`)

| Téma | Megállapítás |
|---|---|
| Router | `crates/platform/src/routes.rs` csak a `codec_decode` és `codec_encode` családot routolja (`nvdec`, `vaapi`, `nvenc`, `software`). A `display` család (`wgpu`, `cpu-compositor`) a katalógusban és a `routing.toml`-ban megvan, de backend nincs rá regisztrálva. |
| Adapterválasztás | `cfa4_gpu::register_adapter_selector` (CFA4-GPU-INTEROP-001 M1). Ma a `cfa4-cli` az `nvdec_gpu_adapter`-t regisztrálja: CUDA 0. eszköz, UUID-egyezéssel. NVIDIA nélkül a wgpu alapértelmezett adaptere marad (`RequestAdapterOptions::default()`). A választó szoftveres adaptert nem választhat. |
| Monitorok | `serve.rs` `display_renderer()`: szoftveres adapteren a monitorok már a CPU-n renderelnek, hacsak a kérés nem kényszeríti a GPU-t (`gpu == Some(true)`). |
| Export | `register_gpu_frame_renderer()`: az `ExportRenderer::new()` szoftveres adapteren is visszaad renderert, és az export azon fut. **Ez a #632 megmaradt része.** |
| Referenciagép | RTX A1000 (kijelző) + RTX A4000 (számítás), mindkettő NVIDIA; Intel/AMD GPU nincs. A két kártya PCI-eszközazonosítója különbözik. |

## III. Megoldás

### M1 – A `display` család routolása (`crates/platform/src/routes.rs`)

- Új backendek a routerben: `wgpu` (`Family::Display`, bármely GPU, amely nem szoftveres) és `cpu-compositor` (szoftveres, mindig elérhető).
- Új feladat: `display.composite`; a `Routes` kap egy `display: TaskRoute` mezőt, a választott eszköz azonosítójával (`gpu:renderd128`).
- Az eszközleltár ugyanaz, mint ma (`/sys`); a router nem nyit wgpu-eszközt, csak dönt.

### M2 – Az adapterválasztó a router döntését követi

Új választó a `platform`-ban (`routed_gpu_adapter`), sorrendben:

1. Ha a dekóder-útvonal az `nvdec`: a mai `nvdec_gpu_adapter` (UUID-egyezés), hogy a GPU-interop (CFA4-GPU-INTEROP-001) változatlanul működjön.
2. Különben a `display` útvonal választott eszköze, a wgpu-adapterhez **PCI gyártó- és eszközazonosítóval** párosítva (`AdapterInfo.vendor` / `.device` ↔ a `/sys` `vendor` / `device`).
3. Ha nincs egyezés, vagy a `display` útvonal a `cpu-compositor`: nincs választás (a mai alapértelmezés marad), okkal naplózva.

A párosító logika `AdapterInfo`-listán dolgozó tiszta függvény, így GPU nélkül tesztelhető. Ismert korlát: két azonos típusú kártyánál a párosítás a sorrendre hagyatkozik; ezt a terv nem oldja meg, a naplóban jelezzük.

### M3 – #632: export szoftveres adapteren

- A `register_gpu_frame_renderer()` gyára szoftveres adapteren `None`-t ad, így az export a CPU-rendererrel fut; a napló egyszer leírja az okot.
- Kivétel: kifejezett GPU-kényszer (ugyanaz a jelentés, mint a monitoroknál a `gpu == Some(true)`), hogy a lavapipe-os CI-tesztek továbbra is a GPU-s utat ellenőrizhessék.
- A `route.display` a szoftveres adaptert `Declined` okként mutatja (`software rasteriser`).

### M4 – Jelentés és dokumentáció

- `perf.stats` → `route.display` (választott út, eszköz, kihagyott utak okai) és a megnyitott adapter neve.
- `crates/route/README.md`: a gyártófüggetlenségi állapottábla (PATCH-REVIEW D3).
- `docs/gaps.md` G5, `docs/hardware-parity.md` (#632 sor), ADR 0004 Lépések: 1. fázis „kész”.

## IV. Tesztek

| Teszt | Hol | GPU kell? |
|---|---|---|
| `display` routolás: csak NVIDIA, NVIDIA + Intel, két NVIDIA, csak szoftveres, semmi; `allow_vendor_locked = false` | `routes.rs` | nem (hamis leltár) |
| Párosítás: PCI-egyezés, nincs egyezés, csak szoftveres adapter, NVDEC-elsőbbség | `platform` tiszta függvény | nem |
| Export szoftveres adapteren a CPU-rendererrel fut, GPU-kényszerrel a GPU-s úton | `cfa4-cli` / `cfa4-gpu` | lavapipe (CI-ben van) |
| A mai tesztek változatlanul zöldek (ADR 0004 1. fázis kapuja) | munkaterület | — |

Kapuk: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`; a Python-oldalt nem érinti.

## V. Mérés a referenciagépen

- A napló és a `route.display` szerint a kompozitor az NVDEC GPU-ján nyílik (változatlan viselkedés).
- Ugyanaz az export előtte és utána: időeltérés a mérési szórásán belül (nem lassulhat, R5.4 szellemében).
- `--hw off` és elrejtett NVIDIA-kártyák mellett (CPU-only mérés): az export a CPU-rendererrel fut, nem lavapipe-on.
- Intel/AMD gépen a párosítás fizikai tesztje nem végezhető el: sor a `docs/development/deferred-physical-tests.md`-be (R1.15).

## VI. Nem része

- VA-API → wgpu DMA-BUF interop (CFA4-GPU-INTEROP-001 hatóköre).
- Eszközválasztás a felületen: IV/2 (Qt6 útvonal-nézet), külön terv.
- Felhasználói eszköz-preferencia a `display` családra: IV/1-ben csak Automatikus; a választás az IV/2-ben kerül a felületre.

## VII. Lépések és becslés

| # | Lépés | Commit | Becslés |
|---|---|---|---|
| 1 | M1 + tesztek | `G5-IV1: display family routed` | 4–6 h |
| 2 | M2 + tesztek | `G5-IV1: compositor adapter follows the route` | 5–8 h |
| 3 | M3 + tesztek | `G5-IV1: software adapter exports on the CPU (#632)` | 3–5 h |
| 4 | M4 + mérés + dokumentáció | `G5-IV1: route.display report and docs` | 3–6 h |

Egy PR, „Ready for review” jelöléssel, „Gazda:” issue-val. Összesen 15–25 h (becslés).

## VIII. Döntések (elfogadva 2026-12-07)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | Átfedés a CFA4-GPU-INTEROP-001-gyel: az adapterválasztót (M1-jük) ez a terv bővíti. Szabad-e? | **Igen, az NVDEC-elsőbbség megtartásával**; a PR-ban jelzem az átfedést a gazdának (R1.4). |
| D2 | Szoftveres adapteren az export alapból a CPU-renderert használja? | **Igen**, GPU-kényszerrel felülírható. |
| D3 | Felhasználói eszközválasztás a `display` családra már most? | **Nem**, az IV/2-ben a felülettel együtt. |
