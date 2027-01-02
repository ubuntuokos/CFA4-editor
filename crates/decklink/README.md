# cfa4-decklink

DeckLink binding (layer L5) of CFA4-DECKLINK-001 (F1b.1, F1b.2, F1b.8; [ADR 0019](../../docs/adr/ADR-0019-decklink-io.md)).
It runs only in the `cfa4-io-host` process, never in the editor or the engine.

| Part | What |
| --- | --- |
| `shim/` | C++ layer: `extern "C"` functions and plain structs, a bounded event queue, no exception and no callback into Rust. `sdk_backend.cpp` is built only with the `decklink` feature; the Desktop Video library is loaded with `dlopen` at run time and never linked |
| `src/ffi.rs` | the `#[repr(C)]` mirrors and the only `unsafe`, with an ABI test that compares sizes and offsets with what the C++ compiler laid out |
| `src/shim.rs` | the safe wrapper (`Context`) |
| `src/provider.rs` | `DeckLinkProvider`: the `cfa4_capture::DeviceProvider` and the event mapping |

## Features

- none (default): the null backend, `available()` is `NotInstalled` with the install hint. The workspace builds with no vendor header.
- `decklink`: the real SDK backend. Needs `CFA4_DECKLINK_SDK_DIR` (the locally downloaded SDK; headers are not in the repository, `docs/decklink.md` 1.2).
- `fake`: a scripted device list and event source for tests; no SDK, no hardware. The two features exclude each other.

## State

F1b.1 (load, enumerate, attributes, profile, busy), F1b.2 (provider) and F1b.8 (the event pipeline: signal loss and return, format change, dropped frames, busy device, with a bounded queue that counts what it drops) work against the scripted backend. `sdk_backend.cpp` is not compiled in CI (no SDK there); compile it on the reference machine before F1b.4. Hot-plug (`IDeckLinkDiscovery`), mode support and the capture path (F1b.4 to F1b.7, F1b.9) need the reference card (plan D8) and are not built; `open_input` answers `Unsupported`.

```bash
cargo test -p cfa4-decklink --features fake
```
