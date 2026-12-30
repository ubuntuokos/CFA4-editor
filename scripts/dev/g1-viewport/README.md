# G1 viewport feasibility PoC (`CFA4-THREEJS-PLAN-001`)

Isolated, non-invasive probes for the G1 gate. Nothing here is imported by `python/cfa4_qt/`,
linked into `cfa4-cli`, or copied into Linux packages.

- **Candidate A:** `python/candidate_a.py` — PySide6 Qt WebEngine, local HTTP, pinned Three.js r188.
- **Candidate B:** `cfa4-g1-viewport` — wgpu 30 off-screen mesh from `crates/model3d`, FrameMaps shm,
  snapshot/delta JSON. Host display: `python/candidate_b.py`.
- **Packaging (read-only):** `python/packaging_impact.py`.

```sh
bash scripts/dev/g1-viewport/run.sh
```

The runner writes `target/g1-viewport/results.json`. Three.js is downloaded into
`target/g1-viewport/` for the measurement only (SHA-256 pinned in `run.sh`); it is not committed.
G2–G6 are out of scope.
