# cfa4-preview

F3 of `CFA4-FINAL-PLAN`: preview planning for recipes and motion. Pure Rust (layer L2), no UI, no file, clock,
GPU or random access; all time is `cfa4_time::Tick`. Rule C-6: the editor's own preview machinery is not rebuilt.

## What the editor already has (not rebuilt)

| Part | Where | Note |
|---|---|---|
| preview render into a content-addressed folder | `crates/engine/src/previews.rs` | segments named by content hash, written as `.part` then renamed, parts reused after ripple edits |
| deterministic invalidation | same | an edit changes the hash of the touched segments only; undo brings the old hash back |
| yellow/red cost estimate, render bar | `cfa4_render::preview` (`effect_cost_ms`, `video_segments`) | measured per-effect cost tiers at 1080p |
| reduced-resolution playback | `PreviewStore::frame(.., scale)`, `playback.draftDecode` | the `scale` this crate's `Quality::scale` matches |
| cache index (LRU by tier) | `crates/store/src/cache.rs` (`CacheIndex`, PG-3) | S3 uses it for large artefacts |

## What this crate adds

| Module | Purpose |
|---|---|
| `quality` | `Draft` (¼ scale), `Standard` (½), `Hq` (full), `Frame` (one full-quality still); cost model `frame_cost_ms`; `estimate_render_time` (exact in ticks, saturating, unknown cost = `Tick::MAX`) |
| `adaptive` | `choose(cost, budget, device, wanted)`: best playback quality that fits the frame budget, never worse than `Draft`; `AdaptiveState`: steps down fast (3 frames over budget, or one frame over twice the budget) and up slowly (30 frames under 70 %), never above the cap |
| `key` | `PreviewKey`: SHA-256 id over content hash, quality and render-contract version; `serves(want)`: higher or equal playback quality serves lower, a still serves only a still, changed content or contract never serves |
| `compare` | `ComparePlan`: A/B at one quality over one range; identical content refused |
| `isolate` | `run_isolated`: a panic in preview work becomes a value (R2.5) |

Acceptance (plan F3): `Draft` is reachable on every device whatever the cost (test
`draft_is_reachable_on_every_device_whatever_the_cost`); a preview failure does not unwind into the engine
(test `a_preview_panic_becomes_a_value_and_the_caller_keeps_running`); cache invalidation is deterministic
(keys test).

## Open, registered (not forgotten)

| Item | Why | Where it goes |
|---|---|---|
| wiring into the engine (a quality setting for `PreviewStore`, quality in the preview file name) and the UI (quality picker, A/B view) | touches shared engine and Qt6 files and needs the recipe preview the Recipe Browser provides | F5 |
| cost-model constants (`effect_factor`: 0.25 / 0.6 / 1.0) are initial, not measured | rule R5.5: measure on the reference machine before relying on them | measurement task with the F5 wiring |
| `DeviceClass` detection (CPU / weak GPU / GPU) | uses `cfa4-route` / `cfa4-tasks` resource probes, not this crate | F5 wiring |
