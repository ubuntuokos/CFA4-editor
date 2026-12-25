# texture-nntc: the pinned `nntc_encode` tool (CFA4-TECH-INTEL-TSNC-001, P4-2)

The NNTC worker is the unmodified `nntc_encode` command line tool of
[richgel999/nntc](https://github.com/richgel999/nntc) (Non-Neural Texture Compression, Richard Geldreich Jr., Apache-2.0), commit
`8e1864079ce4a768b3347b0580d7e5d4cbc5a5fe` (pinned by commit; the repository has no tags). It packs a PBR material set of up to six
three-channel textures into two mipmapped latent DDS textures and a JSON descriptor with the fitted decoder. It parses hostile image
files, so it never runs inside the editor process: `crates/texture-host` starts it as a separate process under Landlock and seccomp,
lets it write only into one staging directory and bounds its time, output and memory; `crates/texture-nntc` then checks every file it
wrote. **No NNTC source is copied into this repository** (R3.1, R3.2): the script below fetches the one commit into a work directory
and builds it there.

Build (optional, never part of `cargo` or CI; about 20 s):

    cmake -DCFA4_NNTC_PREFIX=$PWD/target/nntc-install -P workers/texture-nntc/build-nntc.cmake
    export CFA4_NNTC=$PWD/target/nntc-install/bin/nntc_encode
    cargo build -p cfa4-texture-host --release --bin cfa4-texture-launch
    export CFA4_TEXTURE_LAUNCHER=$PWD/target/release/cfa4-texture-launch
    cargo test -p cfa4-texture-nntc --release

Without `CFA4_NNTC` the real-worker test returns early and `NntcBackend::discover` reports `RuntimeBlocked` (the engine works as before).

## Build options (plan 16.3, P4-2)

| Option | Value | Why |
|---|---|---|
| `CMAKE_CUDA_COMPILER` | `NOTFOUND` | the CPU backend only: R5.3 allows CUDA only as an accelerator next to a CPU path, and the CPU path is the base. The output is byte-identical at any thread count (README of the donor). |
| target | `nntc_encode` | the viewers (Vulkan, GLFW, Direct3D) are not built |

The worker is always run with `--backend cpu --quiet`. The checks that the script performs: the checked-out commit is the pinned one, the build
produced `nntc_encode`, a licence bundle is installed in `share/licenses/nntc/`.

## Components and licences (R8.3; from the licence table in the README of the pinned commit)

| Component | Licence | State |
|---|---|---|
| NNTC `src/`, `shared/` (except `json.h`), `tools/`, `tests/`, `docs/`, `CMakeLists.txt` | Apache-2.0, Copyright 2026 Richard Geldreich Jr. | built (`src/`, `shared/`) |
| `shared/json.h` (sheredom) | public domain (Unlicense) | built |
| `src/stb_image.h`, `stb_image_write.h`, `stb_image_resize2.h` (Sean Barrett) | public domain / MIT | built |
| `viewer/bcdec.h` (iOrange) | MIT / Unlicense | not built (viewer) |
| `examples/` images (ambientCG) | CC0 | not fetched into CFA4 |
| CUDA backend (`*.cu`) | Apache-2.0 | not built |

Open: the patent review row (`docs/patent-review.md`) is the process owner's (P1-M4) and is a precondition of the P4-6 gate, not of this change.

## What the backend relies on (plan 16.6, read from `docs/FORMAT.md` and the README of the pinned commit)

- `nntc_encode IN… -o DIR/nntc.json --backend cpu --quiet [--c0 N] [--c1 N] [--rounds N] [-j N] [--mips 0]` writes `nntc_lat0.dds`, `nntc_lat1.dds`
  and exactly the descriptor named by `-o`; the file names are taken from the descriptor's own entries.
- Base profile `--c0 2 --c1 4`; `--c0 3` and `--c0 4` write a two-file level 0 (`lat0a`, `lat0b`) and are refused as unsupported until the plan allows a payload
  role for the second file (P4-M4).
- The encoder pads inputs whose size is not a multiple of 4: the backend refuses a manifest whose extent differs from the padded one.
