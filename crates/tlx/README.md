# cfa4-tlx

SMPTE Extensible Time Label (ST 2120-1 structure, ST 2120-2 items, RP 2120-3 profiles) for CFA4.
Plan: `docs/plans/CFA4-SMPTE-GAP-002.md`, package SG-03. Layer L1; depends on `cfa4-time` only
(plus `serde_json`, `thiserror`). Pure logic, no I/O.

| Part | What it does |
|---|---|
| `Tlx` and the items | `TLXptpTimestamp`, `TLXmediaCount`, `TLXmediaUnitInterval`, `TLXuniqueSourceID`, `TLXsourceName`, `TLXst12`; JSON read (`Tlx::from_json`, strict value limits) and write; unknown items and attributes are kept |
| `profile` | the ten RP 2120-3 profiles (`DBC`, `ptpSEQ`, `countSEQ`, `ST12-1`, `ST12-3`, `US-ASCII`, `TimeOnly`, `TimeLoc`, `TimeLike`, `TLXv1`): `Profile::check` names every violation, `Tlx::conforming_profiles` lists the matching ones |
| `convert` | `St12::from_frame` / `to_frame` / `to_tick` / `from_tick` (24 h, drop-frame, every modulus up to 100; the two 120-frame moduli are ambiguous and refused), `MediaCount::to_tick` / `from_tick`, `PtpTimestamp::since` / `after` |

## Decisions and limits

- A tick count covers about 100 days, so an absolute PTP time (1970-based) is not a `Tick`: the
  PTP conversions take an origin time stamp and give or take the span.
- The frame field of `timeAddress` is below the `modulus` when there is one, below 30 otherwise.
  The informative schema limits it to below 30 always, which contradicts its own ST 12-3 example
  (frame 71), so a modulus lifts the limit.
- `subFrame` is accepted from `00` to `1f` (the SMPTE test suite); the ST 12-3 profile allows
  the six values it lists.
- Clean-room: structure and limits follow the BSD-3-Clause informative schemas of
  `SMPTE/smpte-32nf-tlx`; no SMPTE text and no code is copied. The SMPTE test suites are an oracle
  only, run locally: `CFA4_TLX_SUITE_DIR=/path/to/json/tests/smpte-tlx-items cargo test -p cfa4-tlx`
  (all 71 vectors of `TLXst12.json` agreed when this was written; the other suites were not in
  the local copy used).

## Not here yet

Writing a label into the project and export metadata (and ST 12 / TLX in `cfa4-anc` packets) is
left to the owners of those areas (TIMECODE-SYNC, DECKLINK); this crate is the shared model.
