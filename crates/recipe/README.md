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
| `schema` | The version-1 types (`Recipe`, `Parameter`, `Step`, `Key`, `LicenseRecord`, `Provenance`). Unknown fields are rejected. |
| `parse` | `parse_recipe(bytes)`: size, nesting depth, UTF-8, JSON, schema, then `validate`. `content_hash` is the SHA-256 of the canonical content without the id. |
| `validate` | Ranges, key order, parameter references, licence (open list only, attribution where required), determinism. |
| `registry` | Versions per id (`Draft` on import, `Superseded` when a newer version replaces an approved one), duplicate detection, approval transitions, search. A rejected import never changes the registry. |
| `search` | Inverted index over name, tags, id, category and summary: prefix match, every token must match, ranked by field weight. |
| `fsload` | `load_dir`: folder load that follows no symlink, leaves no root, takes only regular `.json` files and reports bad files without stopping. `check_relative_path` for manifest paths. |
| `artifact` | `ApprovalStatus` and `ArtifactMeta`, the F1 form of the shared `VersionedArtifact` contract. |
| `limits` | Every size, depth and count limit in one place. |

Errors are `RecipeError { class, code, message, path }` with stable `RECIPE_*` codes.

**Not here yet:** mapping steps onto the existing effect and keyframe system (F2), preview and cache
(F3), the shared transaction and approval core (F4), the Qt6 browser (F5). Loading a recipe does not
touch a project.

Tests: `cargo test -p cfa4-recipe` (acceptance tests, a deterministic mutation run of 4000 inputs
and the folder-loading tests). Fuzz target: `recipe` in [`fuzz/`](../../fuzz/README.md).
