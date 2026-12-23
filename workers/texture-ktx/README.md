# texture-ktx: the pinned `ktx` tool (CFA4-TECH-INTEL-TSNC-001, P3a)

The texture worker is the unmodified `ktx` command line tool of
[KTX-Software](https://github.com/KhronosGroup/KTX-Software) **v4.4.2**, commit
`4d6fc70eaf62ad0558e63e8d97eb9766118327a6` (pinned by commit, not by tag). It encodes images into KTX2
(UASTC, ETC1S/Basis LZ, ASTC LDR), transcodes UASTC to BC1, BC3, BC4, BC5 and BC7, and validates KTX2 files. It parses hostile image files, so
it never runs inside the editor process: `crates/texture-host` (`cfa4-texture-host`) starts it as a separate process under
Landlock and seccomp (`cfa4-texture-launch`), lets it write only into one staging directory, bounds its time and output, and turns
every failure into an `Err`. **No KTX-Software source is copied into this repository** (R3.1, R3.2): the script below fetches the one
commit into a work directory and builds it there.

Build (optional, never part of `cargo` or CI):

    cmake -DCFA4_KTX_PREFIX=$PWD/target/ktx-install -P workers/texture-ktx/build-ktx.cmake
    export CFA4_KTX=$PWD/target/ktx-install/bin/ktx
    cargo test -p cfa4-texture-host --release

Without `CFA4_KTX` the real-worker tests return early and the host reports `Error::Unavailable` (the engine works as before).
The script checks that the checked-out commit is the pinned one, fails if an `etcdec` object was compiled, installs
`bin/ktx` (RUNPATH `$ORIGIN:$ORIGIN/../lib`), `lib/libktx.so*` and a licence bundle in `share/licenses/ktx/` (the licence texts of the
pinned tree, `REUSE.toml`, `NOTICE.md` and `COMPONENTS.txt`).

## Build options (plan 14.1, P3-M2)

| Option | Value | Why |
|---|---|---|
| `KTX_FEATURE_ETC_UNPACK` | `OFF` | `lib/etcdec.cxx` and `external/etcdec/etcdec.cxx` have the Ericsson licence (`LicenseRef-ETCSLA`), which is not GPL-3 compatible (R3.2): it is not compiled. (The name `LIBKTX_FEATURE_ETC_UNPACK` belongs to `main` and has no effect on v4.4.2.) |
| `KTX_FEATURE_GL_UPLOAD`, `KTX_FEATURE_VK_UPLOAD` | `OFF` | no GPU upload in the worker; the engine uploads through `cfa4-gpu` |
| `KTX_FEATURE_TESTS`, `KTX_FEATURE_DOC` | `OFF` | the conformance-test submodule is not fetched |
| `KTX_FEATURE_TOOLS` | `ON` | the `ktx` tool |

## Components and licences (R8.3; from `REUSE.toml` and the file headers of the pinned commit)

What the `ktx` tool contains. The worker is a separate program started through a process boundary, so these licences apply to the
tool as distributed with the licence bundle; none of it is linked into a CFA4 Rust crate.

| Component (path in the pinned tree) | Licence | State |
|---|---|---|
| KTX-Software: `lib/`, `tools/` | Apache-2.0 (some files MIT or other, per `REUSE.toml`; the review of the `REUSE.toml` annotations is done by reading, not by a scan tool) | built |
| `external/basisu/encoder/`, `external/basisu/transcoder/` (Binomial LLC and Basis Universal contributors) | Apache-2.0 | built |
| the miniz fork `external/basisu/encoder/basisu_miniz.h` and the public-domain parts named in `basisu_enc.cpp` | public domain / unlicense (per the file headers) | built |
| `external/basisu/encoder/jpgd.*`, `pvpngreader.*` (public domain) | public domain | in the tree, not in the KTX CMake source list: not built |
| `external/basisu/zstd/` (Zstandard, Meta Platforms) | BSD-3-Clause (the BSD alternative of Zstandard's dual licence; `external/basisu/zstd/LICENSE`) | built |
| `external/astc-encoder/` (Arm) | Apache-2.0 | built |
| `external/fmt/` | `LicenseRef-fmt`: MIT with an optional exception for embedded object code (`external/fmt/LICENSE`) | built; MIT is GPL-3 compatible, and the exception only widens what the user may do, so the text is shipped unchanged |
| `external/lodepng/` | Zlib | built |
| `external/dfdutils/` (Khronos, Mark Callow) | Apache-2.0 | built |
| `external/cxxopts/` | MIT | built |
| `lib/etcdec.cxx` and `external/etcdec/etcdec.cxx` | `LicenseRef-ETCSLA` (Ericsson) | **not built** (`KTX_FEATURE_ETC_UNPACK=OFF`; the script fails if an `etcdec` object appears) |
| `external/basisu/OpenCL/`, `external/basisu/webgl/`, `contrib/`, `external/SDL_gesture/` | various | not built (`BASISU_SUPPORT_OPENCL` defaults to `OFF` and is not requested; `SDL_gesture` belongs to the load tests) |
| `tests/` (CTS submodule, test images) | various (CC-BY, CC0, `LicenseRef-Kodak`, …) | not fetched |

Open (plan 14.5): the patent review row for Basis/KTX/ASTC in `docs/patent-review.md` is the process owner's (P1-M4) and is not part of
this change.

## Findings from the v4.4.2 tool (what the host relies on)

- `ktx create --encode` accepts `basis-lz` and `uastc` only; ASTC is chosen with `--format ASTC_4x4_SRGB_BLOCK` (or `ASTC_6x6_*`).
- `--astc-quality` accepts the presets `fastest`, `fast`, `medium`, `thorough`, `exhaustive` only; the numbers its help text mentions are rejected.
- `--assign-tf srgb|linear` makes the colour space explicit and silences the "no transfer function" warning.
- `ktx validate -f mini-json` prints `{"valid": …, "messages": […]}` on stdout; an invalid file is a non-zero exit with that JSON.
- A tiny NetPBM (PPM) input failed with "Image buffer too small" on 8 × 8 pixels; the tests use PNG.
