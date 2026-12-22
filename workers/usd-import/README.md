# cfa4-usd-import (U2 worker)

The OpenUSD importer of `docs/plans/CFA4-OPENUSD-3D-001-1.1.md` phase U2. C++ (TOST-1.0 library, kept in its original
language, `AGENTS.md` R5.4) in a **separate process**, behind the Rust crate `cfa4-usd-import` (L1), which reuses the
host plumbing of `cfa4-usd-probe`: one command per process, Landlock and seccomp when `cfa4-usd-probe-launch` is found,
a time, output and address-space limit, an emptied environment. A crash, a hang, garbage output or a reported error is
an `Err`, never a crash of CFA4. Nothing is written, no network, CPU only.

    import <file>   ->  one JSON line, a `cfa4_model3d::Scene3d` with `"format":"usd"`

What it reads (all payloads loaded): the prim hierarchy of every Xformable (local transform at the default time, the
same 16 numbers as a column-major matrix), mesh vertex and triangle counts and bounds (never the geometry), cameras
(perspective / orthographic), one animation entry for the stage's time range when a transform is animated, the number of
Material prims, and the layers and assets the stage needs (`UsdUtilsComputeAllDependencies`; the host hashes them).

What it reports as unsupported (no silent loss, U2-A1): `usd.up_axis` (Z-up), `usd.units` (not metres),
`usd.unresolved_reference`, `usd.light`, `usd.prim.<Type>` (any other prim type), `usd.instancing`, `usd.variants`,
`usd.deforming_mesh`, `usd.reset_xform_stack`, `usd.non_finite`, `usd.truncated` (past 100 000 nodes, 1 000 000 prims or
depth 512).

Build (optional, never part of `cargo` or CI; nothing is downloaded):

    scripts/dev/fetch-usd-source.sh onetbb --yes && scripts/dev/fetch-usd-source.sh usd --yes
    scripts/dev/build-usd.sh                                   # target/usd-install
    cmake -S workers/usd-import -B target/usd-import -G Ninja -DCFA4_USD_PREFIX=$PWD/target/usd-install
    cmake --build target/usd-import
    export CFA4_USD_IMPORT=$PWD/target/usd-import/cfa4-usd-import CFA4_USD_ROOT=$PWD/target/usd-install
    cargo test -p cfa4-usd-import -p cfa4-engine --release

Without the worker the USD tests that need it return early, and `scene3d.import` of a `.usd*` file is refused with
"USD import needs the OpenUSD worker, which is not installed" (route A, the external EXR exchange, needs no worker).
