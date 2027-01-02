# cfa4-sfx

Sound-effect catalogue (layer L2), phase F7 of `CFA4-FINAL-PLAN` (decision C-11), plus M5 Sound Design
from `CFA4-AUDIO-LAYER-MASTER-PLAN-001`: deterministic procedural Foley / nature / machine synthesis,
a `pgvector`-ready search descriptor and an optional AI Foley hook. Pure logic: no UI, no donor code.
Rust only, `unsafe` forbidden, no `unwrap`/`expect`/`panic!` outside tests.

**No sound is committed or shipped** (R6.4, R4.2). The donor's shared sound library was removed and nothing
of it is used. A person fills a folder from a source whose licence allows it and lists each sound in
`sfx.json` with its source and licence, so the licence can be shown and re-checked later.

```json
{ "schema_version": 1, "name": "My sounds",
  "entries": [ { "id": "door-slam-1", "name": "Door slam", "tags": ["door", "impact"],
                 "file": "doors/slam1.wav", "sha256": "<64 hex>",
                 "license": { "spdx": "CC-BY-4.0", "source": "https://…", "attribution": "“Door slam” by …, CC BY 4.0" } } ] }
```

| Rule | Where |
|---|---|
| id `a–z 0–9 - _`, ≤ 64; file path relative, no `..`, no root, no backslash, no symlink on the way | `manifest.rs`, `library.rs` |
| file type `wav flac ogg opus mp3 m4a aif aiff`; ≤ 64 MiB; manifest ≤ 1 MiB; ≤ 5000 entries | `limits.rs` |
| file must match its `sha256` (read, and again right before placing) | `library.rs` |
| licence on the application's open list; a licence that asks for a credit needs `attribution` | engine `sfx.rs` |
| one bad entry is rejected with a reason; the rest loads | `parse_manifest`, `Library::read` |

## Sound Design (M5)

AI-free, seed-deterministic synthesis into planar `f32` (default 48 kHz; also 44.1 / 88.2 / 96 / 176.4 kHz).
Layer start, duration and fades are `cfa4_time::Tick`.

| Item | Where |
|---|---|
| `SoundDesignScene` / `FoleyLayer` (gain, pan, fade-in/out, mix) | `scene.rs` |
| Foley: `Impact`, `Footstep`, `ClothRustle` | `generators.rs` |
| Nature: `Wind`, `Rain`, `Water` | `generators.rs` |
| Machine / vehicle: `EngineRpm`, `MechanicalHum` | `generators.rs` |
| `SfxCatalogEntry` + `AudioSearchDescriptor` (category, tags, Tick duration, loudness/spectrum, optional embedding dim/version) | `catalog.rs` |
| `AiFoleyProvider`; default `None` / offline, zero download (R4.7) | `ai.rs` |

The existing `sfx.json` schema and `Library` search stay unchanged.

## Commands and panel

The engine offers `soundDesign.generators`, `soundDesign.preview` and `soundDesign.create` (`crates/engine/src/sound_design.rs`);
the Qt GUI shows them in Window ▸ Sound Design. `soundDesign.create` writes a new float WAV, places it as one undo step and
records the scene and the SHA-256 on the project item.

## Open items (registered, not forgotten)

- **SFX panel** in the Qt GUI: done (Window ▸ Sound Effects: open a folder, search, licence and credit, Place at playhead). Tag filter: done. Preview (listen before placing): done, see the Listen button (Qt Multimedia on the default output).
- **Credits into the credits composer**: `sfx.attribution` returns the lines; wiring them into TITLE-CREDITS' credits
  roll belongs to that project (R1.4) and is reported to the merge host.
- **Downloading**: nothing downloads a sound. A fetcher (Freesound or similar, with an API key the person holds) would
  need its own approved plan; today the person puts files in the folder.
- **Licence list**: the engine checks `cfa4_recipe::validate::ALLOWED_LICENSES`; the credit-asking set is a copy
  of the one recipes use, kept next to it in `sfx.rs`.
- **Metadata `sfx.*` shown in the Metadata panel**: not done.

## Similar sounds (plan 5.3)

`SoundProfile` (`catalog.rs`) describes a sound by length, loudness, crest factor, spectral centroid and
zero-crossing rate, measured on its first 10 s; the engine command `sfx.similar` ranks the catalogue by the
distance. No model and no database: profiles live as long as the loaded catalogue. **Not done:** storing
them in `pgvector` (`cfa4-mi`) and embeddings from a model.
