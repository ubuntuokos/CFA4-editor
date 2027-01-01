# cfa4-expr

The expression engine of CFA4-VFX-001 VFX-4 (decision D-2: one expression core). After Effects-style
property expressions on the boa JavaScript engine; the crate knows no project model, it reads other
properties only through the `Host` trait.

- **Language**: JavaScript plus the legacy array maths (`value + [10, 0]`), by a source rewrite
  (`rewrite.rs`). **Object model** (`src/prelude.js`): `time`, `value`, `index`, `thisProperty`,
  `prop(path)`, `valueAtTime`, `wiggle`, `loopIn/Out`, `smooth`, `linear`/`ease`, `random`, `noise`…
- **Deterministic**: `wiggle` and `random` are seeded by layer index, property id and time.
- **Limits**: a fixed count of VM instructions per evaluation (no clock, so the result never depends
  on the machine), a loop limit, an expression-nesting limit, a source-nesting limit and a
  nested-value depth counter. A hostile expression fails with an error; it does not panic or hang.
- **Sparse arrays**: an array (or array-like) whose `length` exceeds 2^20 is refused by every native that
  walks its elements (spread, `for…of`, `join`, `fill`, `map`, `sort`, `Array.from`, `apply`,
  `JSON.stringify`, …) with a `RangeError`; the length itself can still be read. Memory and wall-clock
  limits for a hostile project still belong to a confined worker (`cfa4-sandbox`, CFA4-SECURITY-001);
  the confined worker is the crate [`cfa4-expr-host`](../expr-host) (`cfa4-expr-worker`, separate process, Landlock and seccomp, `prlimit` address-space limit, timeout): a host should not evaluate expressions from untrusted projects in the editor process.
- **Not here yet**: the layer, comp and effect object model of After Effects, text and path values,
  and the `VfxGraph` binding (VFX-2); those need the `VfxGraph` edit model, which does not exist yet.

Origin: ported from the EC-donor (#11) expression crate, MIT OR Apache-2.0 (`LICENSE-MIT`,
`LICENSE-APACHE`; register row in [`docs/licensing.md`](../../docs/licensing.md) §5). Audit and
decision: [`CFA4-VFX-001-VFX-4-EXPRESSION-CORE-AUDIT.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VFX-001-VFX-4-EXPRESSION-CORE-AUDIT.md).
Dependency: `boa_engine` 0.22 (`Unlicense OR MIT`).
