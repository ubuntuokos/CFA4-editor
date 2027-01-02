# cfa4-recipe

The Recipe & Motion Engine core (layer L2), phase F1 of `CFA4-FINAL-PLAN`
(layer A). Pure logic: no UI, no database, no donor code. Rust only, `unsafe` forbidden, no
`unwrap`/`expect`/`panic!` outside tests.

A **recipe** is declarative data: id, name, category, tags, a `Tick` duration, parameters, timed
steps with keyframes on named targets, a licence record and a provenance record. Nothing in a recipe
can read a clock, a random source or other state (the determinism rule, plan G-8): every time is an
exact `cfa4_time::Tick`, and two steps may not write the same property of the same target at the same
time.

| Module | What it does |
|---|---|
| `schema` | The types of schema 2 (`Recipe`, `Parameter`, `Step`, `Key`, `PathSpec`, `Compat`, `LicenseRecord`, `Provenance`); schema 1 files are still read. Unknown fields are rejected. |
| `parse` | `parse_recipe(bytes)`: size, nesting depth, UTF-8, JSON, schema, then `validate`. `content_hash` is the SHA-256 of the canonical content without the id. |
| `validate` | Ranges, key order, parameter references, licence (open list only, attribution where required), determinism. |
| `registry` | Versions per id (`Draft` on import, `Superseded` when a newer version replaces an approved one), duplicate detection, approval transitions, search. A rejected import never changes the registry. |
| `search` | Inverted index over name, tags, id, category and summary: prefix match, every token must match, ranked by field weight. |
| `fsload` | `load_dir`: folder load that follows no symlink, leaves no root, takes only regular `.json` files and reports bad files without stopping. `check_relative_path` for manifest paths. |
| `artifact` | `ApprovalStatus` and `ArtifactMeta`, the F1 form of the shared `VersionedArtifact` contract. |
| `limits` | Every size, depth and count limit in one place. |

Errors are `RecipeError { class, code, message, path }` with stable `RECIPE_*` codes.

**Where it is used.** F2 (`cfa4-motion`) fixed how a recipe maps onto the clip's own parameters; F5 turned
that into the `recipe.*` engine commands (`crates/engine/src/recipes.rs`, protocol in
`docs/control-protocol.md`) and the Qt6 Recipes panel (`python/cfa4_qt/panels/recipes.py`). Loading and
previewing a recipe never touches a project; `recipe.apply` writes the clip's keyframes in one undo step.

## Registered open items (F5)

| Item | Status | Reason |
|---|---|---|
| Saving a recipe edited in the Source tab into the library folder | done (István chose "both": save and the import checks) | `recipe.save {source, dir, replace?}` (`crates/engine/src/recipes.rs`): the text goes through `parse_recipe` and a trial import against the folder, must be `user_made`, is written as `<id>.json` via a temporary file and rename (no symlink, no overwrite without `replace`), and enters the library on the next load as `Draft`; approval stays with the approval flow (E1, see the next row). The Source tab has a "Save to library" button (`recipes.save`; overwriting asks, `recipes.confirmOverwrite`, No by default) |
| Apply through the F4 approval ledger and the Timeline Adapter | open, waits for E1 (`plan.prepare/commit/discard`, ticket #49) | `recipe.apply` is one undo step on the clips directly; a `Draft` recipe can be applied today, which the shared gate should decide |
| A rendered frame in the preview (the clip with the recipe applied, at the scrub position) | open | the Preview tab draws the native curves; a picture needs a throw-away copy of the project through the F3 preview path |
| Choosing the slot-to-clip binding in the panel | done | with several slots and at least as many selected clips, the panel shows one choice per slot (the selected clips as `#id`, first slot on the first clip) and Apply sends `bind {slot: clip}` |
| A recipe library shipped with CFA4 | partly done (F6a) | `recipes/transitions/` ships six own-work transitions; F6b ships nine own-work typography recipes in `recipes/typography/` (clip-level motion of a title: fade, rise, slide, pop, bounce, blur, spin, zoom-out; no font file, no new asset). Style recipes (F6c) live in `styles/`, and the panel opens a folder the user picks (no "built-in library" entry yet) |
| Protected keyframes (J-1) | done | `recipe.apply` keeps the clip's keyframes outside the recipe's time range and refuses, changing nothing, when keyframes lie inside it unless `replace: true`; the panel asks ("Replace keyframes", No by default, automation id `recipes.confirmReplace`) and on Yes sends the same call again with `replace: true`, one undo step. The E1 approval gate (F4) is still separate |
| Negative scale values | refused by design | the clip's scale starts at 0 %; a recipe with a mirrored scale is refused with its slot and property named |
| Translations other than Hungarian | open | the new panel strings are in `i18n/hu.tsv`; the other catalogs fill in later within the 2 % rule of `test_qt_translations.py` |

Tests: `cargo test -p cfa4-recipe` (acceptance tests, a deterministic mutation run of 4000 inputs
and the folder-loading tests). Fuzz target: `recipe` in [`fuzz/`](../../fuzz/README.md).

## F6a: transition recipes

`recipe.applyTransition` (`crates/engine/src/recipes.rs`) applies a `transition` recipe across an edit.
Open items registered with it:

| Item | Status | Reason |
|---|---|---|
| Recipe duration is fixed by the recipe | open | the window is the recipe's `duration`; the default transition length of Settings is not used. A `duration` parameter that scales the steps would need a schema change (a plan change, needs the owner) |
| Boundary keys are linear | accepted | where a curve is cut at a clip edge, the boundary key is linear, so an eased curve is slightly reshaped inside that clip |
| Recipe transitions are clip keyframes, not `Transition` objects | by design | they appear as Motion/Opacity/Blur keyframes of the two clips, so they show no handle on the timeline edit point; the built-in transitions (`effects.applyTransition`) are unchanged |
| Panel support (pick an edit point, bind from/to) | done | the same per-slot choice sends `from` and `to` to `recipe.applyTransition`; the edit is fixed by the two clips, so no separate edit-point picker is needed |

## Schema 3 (free cubic Bézier)

`schema_version: 3` adds the easing `cubic_bezier` with `curve: [x1, y1, x2, y2]` on the key the segment arrives at
(x in 0..=1, y in -2..=3; y outside 0..1 overshoots). A recipe that uses it with `schema_version` 1 or 2 is refused
(`RECIPE_NEEDS_SCHEMA_3`); `curve` without `cubic_bezier` is `RECIPE_CURVE_EASING`, `cubic_bezier` without `curve`
is `RECIPE_CURVE_MISSING`. Natively the segment gets `Interpolation::Curve { y1, y2 }` (thousandths) on its left key;
x1 = the left key's `out_influence`, x2 = 1 − the right key's `in_influence`. It is additive: older projects open unchanged.

Spline paths (schema 3): `path.handles` gives one entry per point, `[in_x, in_y, out_x, out_y]` (offsets in pixels from the
point; `null` = the automatic smooth handles). Wrong length is `RECIPE_PATH_HANDLES`; a recipe with handles and
`schema_version` below 3 is `RECIPE_NEEDS_SCHEMA_3`. The engine passes them to `cfa4-motion`'s `Waypoint` handles.

## Masks (schema 3)

Properties `mask_shape`, `mask_feather` (0..2000 px), `mask_opacity` (0..1, native 0..100 %) and `mask_expansion`
(-2000..2000 px). A `mask_shape` step has no keys but `mask: {shape: ellipse|rect, center: [x, y], size: [w, h]}`
(clip pixels; `RECIPE_MASK_MISSING` / `_KEYS` / `_SIZE` / `_UNEXPECTED`). On apply the shape is drawn on the clip's
Opacity effect only when it has no mask yet; the other three steps then animate that effect's first mask, with the
same keyframe protection as every property. Animating a mask the clip lacks and the recipe does not draw is refused.
Open: animating the shape itself (a mask path track) and other shapes.

## Schema 2 (J-4, J-6)

`schema_version: 2` adds optional parts; a version 1 recipe reads, serialises and hashes exactly as before, and
a recipe that uses a version 2 part but says `schema_version: 1` is refused (`RECIPE_NEEDS_SCHEMA_2`).

| Part | Meaning | Native result (`crates/motion/README.md`) |
|---|---|---|
| easing `sine`, `expo`, `circ`, `back`, `elastic`, `bounce` | a preset curve for the segment arriving at the key | the native preset of the key that leaves (`Sine`, `Expo`, `Circ`, `Overshoot`, `Elastic`, `Bounce`) |
| `influence: [out, in]` on an `ease_in_out` key | how far the handles reach (0.01…1, default one third) | `out_influence` of the previous key, `in_influence` of this key |
| properties `anchor_x`, `anchor_y` | the anchor point in pixels | `motion` effect, `anchor` (an axis the recipe leaves alone stays "auto") |
| property `shutter_angle` | motion blur, 0…360° | `transform` effect, `shutter_angle`, with `shutter_override` switched on |
| properties `swivel`, `tilt` (−90…90°), `distance` (px) | the Basic 3D plane (J-8) | `basic_3d` effect, `swivel` / `tilt` / `distance`, switched on |
| property `position_path` with `path: {points, ease}` | a curved path through 2–64 points | baked into position keys (`cfa4-motion`, 0.5 px tolerance); no `keys` |
| `compat: {min_app_version, requires}` | the oldest CFA4 and the engine features the recipe needs (`schema::FEATURES`) | `recipe.search` lists `incompatible` (the reason, or null); `recipe.apply` and `recipe.applyTransition` refuse it |

## Registered items from the F1–F5 line-by-line check (J-1…J-12, decided 2026-12-07)

Source: `CFA4-FINAL-PLAN.md` section 17. Only the items that live in this crate or in the recipe commands are listed here.

| Item | Status | Reason / decision |
|---|---|---|
| J-1 `recipe.apply` replaces a parameter's whole keyframe list | done in the engine and the panel; F4 stays partly open for E1 | the plan's "protected keyframes" requirement forbids it; decided: keep the existing keyframes, or warn and ask for confirmation. F4 is not complete until this is done |
| J-2 `cfa4-motion`, `cfa4-preview`, `cfa4-approval` are not wired in | recorded | F2, F3 and F4 acceptance is met at crate level; the user level (rendered preview, route baking, the approval gate) is not |
| J-3 `ApprovalStatus` exists twice | done | one `ApprovalStatus` in `cfa4-approval`; the recipe-specific `usable()` is the `RecipeUse` trait (PR #373) |
| J-4 the schema is narrower than the F2 primitive list | partly done, schema 2 | done: preset easings (sine, expo, circ, back, elastic, bounce), custom handles (`influence`), anchor, motion blur (`shutter_angle`), curved path (`position_path`). Schema 3 (István 2026-12-19): arbitrary four-point cubic Bézier (`easing: cubic_bezier` + `curve: [x1,y1,x2,y2]`, see "Schema 3"). Spline handles (schema 3, `path.handles`) done; mask recipes (schema 3, see "Masks") done. The 2.5D depth is J-8 (below). See "Schema 2" below |
| J-5 F5 gaps: favourites, recently used, user/donor filter, search by motion type or target | done | `recipe.search` takes `origin`, `property`, `target` and `ids`, the free text reaches property and slot names, and the panel has the Show (all, favourites, recently used), Origin and Motion filters and a favourite button. Favourites and the 12 most recent recipes are the user's own lists in the Qt settings (`panels/recipes/favourites`, `panels/recipes/recent`), not part of a project |
| J-6 F1 gaps: a compatibility field, archive-extraction checks | compatibility field and archive extraction done | `compat` (`min_app_version`, `requires`) is checked on apply and shown in `recipe.search`; the archive import was approved on 2026-12-19 and is built in `cfa4-pack` (`pack.extract`, `crates/pack/README.md`); the Recipes panel has an "Import pack…" button (Styles and SFX panels: open) |
| J-8 2.5D depth (parallax) | partly done | done: the properties `swivel`, `tilt`, `distance` (the existing Basic 3D plane). Open and not ours (R1.4): the camera and parallax depth belong to TITLE-CREDITS C19 / VFX-001; a recipe can use them once that exists |
| J-10 `ApprovalStatus::usable()` accepts Draft and PendingReview | decided | a Draft recipe stays applicable, with a warning, until the E1 approval gate exists; Rejected, Superseded and Quarantined stay refused; after E1 only approved recipes apply |
| J-11 the preview is a curve, not a picture | accepted | F3/F5 "preview" is met in that sense; a rendered frame is a separate open item (see F5 items above) |

## F6b typography recipes (2026-12-12)

`recipes/typography/` holds nine own-work recipes that animate a title clip's own properties (position, scale, rotation,
opacity, blur) with the schema-2 easings, so a title made with the Titles tools gets native keyframes. Position
values are absolute pixels of the frame (a parameter has the 1080p default: change it for another size); scale is a factor.

Registered open (belongs to TITLE-CREDITS C18, R1.4, not built here): recipes that drive the C18a–d text-layer
features (text along an arc, perspective, glow, mask/reveal, per-character animation, credits letter styles) need
a recipe property vocabulary for those layer parameters. That is a schema addition to be agreed with the
TITLE-CREDITS owner; the clip-level recipes above work on every title today.
