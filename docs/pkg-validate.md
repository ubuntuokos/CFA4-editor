# Broadcast package validator (`cfa4-pkg-validate`, TV-F2)

Read-only validation of a broadcast delivery package, in the pattern of `cfa4-dcp-validate`:
rules with stable ids, versioned profiles, a verdict kept apart from the findings. Plan:
CFA4-TV-F2-CSOMAG-VALIDATOR-RESZLETES-TERV (steps PV-0 … PV-5). PV-1 added the structure, name and integrity rules, PV-2 adds the QC evidence and version
rules. Metadata and subtitle rules come in PV-3; the `pkg.validate` command and CLI in PV-4.

The result states (`PASS`, `NOT_APPLICABLE`, `WARNING`, `SKIPPED`, `UNCHECKED`, `INTERRUPTED`, `FAIL`), their
JSON form and the mapping to the Media QC states are the same as the DCP validator's. No code is shared
(PV-0, option C), so this crate pulls in no DCP dependency; `tests/conformance.rs` keeps the two aligned.

Principles: a rule the validator cannot run is `UNCHECKED`, never `PASS`; a required rule without a finding keeps
the verdict from `PASS`; nothing is written, repaired or followed through a symbolic link; file count, depth,
manifest size and findings per rule are bounded.

## Rules

| Id | Checks |
|---|---|
| `PKG.STRUCT.001` | every required file (a list of alternative patterns) is present |
| `PKG.STRUCT.002` | no file outside the profile's allowed patterns (N/A when the profile allows any) |
| `PKG.STRUCT.003` | no empty file |
| `PKG.STRUCT.004` | only regular files and directories; symbolic links are reported, never followed |
| `PKG.STRUCT.005` | file count, directory depth and readability within the limits |
| `PKG.NAME.001` | file names match the profile's pattern (N/A without one) |
| `PKG.NAME.002` | names use ASCII letters, digits and the profile's extra characters only |
| `PKG.NAME.003` | names not longer than the profile's limit (warning) |
| `PKG.NAME.004` | no two paths differ only in case |
| `PKG.INTEG.001` | the manifest is present and every line is well formed (`<hex>  <relative path>`) |
| `PKG.INTEG.002` | every file except the manifest is listed |
| `PKG.INTEG.003` | every listed file's hash matches (BLAKE3 or SHA-256 per profile) |
| `PKG.INTEG.004` | every manifest entry has a file |
| `PKG.INTEG.005` | no `.INCOMPLETE` delivery left behind (see `cinema-pkg::delivery`) |
| `PKG.QC.001` | exactly one QC report matches the profile's report pattern |
| `PKG.QC.002` | the report is read with `cfa4_qc::QcReport::from_json`: well formed and consistent (a hand-edited verdict is refused) |
| `PKG.QC.003` | the report covers the master: its SHA-256 and size equal the master file's (a different name is only a warning; every file matching the master patterns must be covered, so one master per report) |
| `PKG.QC.004` | the QC verdict allows delivery: PASS passes, WARN is a warning, FAIL and INCOMPLETE fail |
| `PKG.VER.001` | the report's schema is one `cfa4-qc` reads (`cfa4-qc-report/1` or `/2`) |
| `PKG.VER.002` | the report was made with the QC profile (and at least the version) the package profile asks for |

The QC and version rules are not applicable for a profile without a `qc` section. A missing, ambiguous,
unreadable or invalid report makes the dependent rules `UNCHECKED`, never `PASS`.

## Profiles

Built in: `broadcast-delivery-basic` (BLAKE3 manifest `MANIFEST.blake3`) and `broadcast-master-archive`
version 2 (one `*.mxf`/`*.mov`/`*.mkv` master, a SHA-256 manifest `MANIFEST.sha256`, and a `*.cfa4qc.json` report made
with `broadcast-ebu-r128`; version 1 had no QC evidence). Profile files use
`cfa4-pkg-profile/1` (JSON; unknown rules or fields are refused). Reports use `cfa4-pkg-report/1`.


(`PackageProfile::load(path)` reads a profile file.)
