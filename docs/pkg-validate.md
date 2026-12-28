# Broadcast package validator (`cfa4-pkg-validate`, TV-F2)

Read-only validation of a broadcast delivery package, in the pattern of `cfa4-dcp-validate`:
rules with stable ids, versioned profiles, a verdict kept apart from the findings. Plan:
CFA4-TV-F2-CSOMAG-VALIDATOR-RESZLETES-TERV (steps PV-0 … PV-5). PV-1 added the structure, name and integrity rules, PV-2 the QC evidence and version
rules, PV-3 the metadata and subtitle rules (plan: CFA4-TV-F2-PV-3-META-SUB-TERV). PV-4 the `pkg.validate` command, `cfa4-cli pkg validate` and the result codes (section "Command and CLI").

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

## Metadata and subtitles (PV-3)

The package declares its master's metadata and its subtitles in one `cfa4-pkg-meta/1` JSON file
(`*.cfa4meta.json`, exactly one; unknown fields are refused): `master`, `duration` (`{"ticks"}`,
`cfa4_time::Tick`), `width`, `height`, `frame_rate` (`{"num","den"}`), `audio` (`channels`, optional
`layout` such as `"L,R"`, compared only where the file knows its own layout) and `subtitles` (`file`,
BCP 47 `language`, optional `format`). The master is measured with the `cfa4-qc` inspection (no
decoding); duration and the end of a subtitle may differ by the profile's `meta.tolerance_frames`
(default 1 frame).

| Rule | Checks |
|---|---|
| `PKG.META.001` | exactly one metadata file, readable, well formed, format `cfa4-pkg-meta/1` |
| `PKG.META.002` | the declared master is a file of the package (a path that leaves the package is not) |
| `PKG.META.003` | declared duration matches the measured master |
| `PKG.META.004` | declared resolution matches |
| `PKG.META.005` | declared frame rate matches (exact fraction, a zero denominator never matches) |
| `PKG.META.006` | declared audio streams and channels match |
| `PKG.SUB.001` | every declared subtitle file is in the package and not empty |
| `PKG.SUB.002` | every subtitle is a format `cfa4-captions` recognises and parses; a declared format must match |
| `PKG.SUB.003` | no subtitle ends after the master |
| `PKG.SUB.004` | language codes are valid BCP 47 shapes, no language and format twice |

A profile without a `meta` section makes these rules not applicable. Whatever cannot be compared
(no metadata file, a master that cannot be measured, an unreadable subtitle) is `UNCHECKED`, never
`PASS`.

## Command and CLI (PV-4)

The engine command `pkg.validate` (`{"root": folder, "profile": id or .json file, "out": file?}`; default profile
`broadcast-delivery-basic`) checks a package folder and answers with `report` (`cfa4-pkg-report/1`), `overall`,
`verdict`, `exitCode`, a text `summary` and `savedTo`. It reads the package and writes nothing into it: an
`out` path inside the package is refused. Every entry point (control channel, MCP, CLI) dispatches this one id.

```
cfa4-cli pkg validate <folder> [--profile ID|file.json] [--report out.json]
```

Without `--report` the report JSON is printed; with it the report is saved atomically and a summary is printed.
`overall` is `PASS` (verdict PASS, no warning), `WARN` (verdict PASS with at least one warning) or `FAIL`
(a failed rule, and also an incomplete or interrupted check: a package that was not fully checked is never a pass).

The report also carries `manifest_sha256`: the SHA-256 of the manifest file, which lists the hash of every
file and so identifies the content of the package (owner decision 2026-12-24). It is absent when the profile has no
manifest or the manifest is missing, too large or unreadable.

| Exit code | Meaning |
|---|---|
| 0 | PASS |
| 1 | WARN |
| 2 | FAIL |

The plan fixes these codes (D4). They overlap with the CLI's general codes (1 is an error, 2 a usage error, as for
every subcommand), so a script that must tell them apart reads `overall` in the JSON or `exitCode` from the
`pkg.validate` command instead of the process status.

## Profiles

Built in: `broadcast-delivery-basic` (BLAKE3 manifest `MANIFEST.blake3`) and `broadcast-master-archive`
version 3 (one `*.mxf`/`*.mov`/`*.mkv` master, a SHA-256 manifest `MANIFEST.sha256`, and a `*.cfa4qc.json` report made
with `broadcast-ebu-r128`; version 1 had no QC evidence, version 2 no metadata declaration; version 3 adds a `*.cfa4meta.json`). Profile files use
`cfa4-pkg-profile/1` (JSON; unknown rules or fields are refused). Reports use `cfa4-pkg-report/1`.


(`PackageProfile::load(path)` reads a profile file.)
