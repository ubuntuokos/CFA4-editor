# cfa4-redline

R3D import through RED's REDline (plan CFA4-PROCODEC-002, section 11.2). CFA4 does not link the R3D SDK and
ships no RED code: the user installs REDline, CFA4 starts it as a separate program and reads the frames it
writes. A REDline crash, hang or refusal is a `RedlineError`, never a crash of CFA4.

- `locate`: `$CFA4_REDLINE`, then `REDline` / `redline` on `PATH`; `probe` reads the build and the R3D SDK
  version from `--help`; `build_at_least` compares builds.
- `meta`: tolerant parser for `--printMeta` text (all `key: value` pairs and the CSV table are kept; fields are
  looked up by normalised names). **The exact `--printMeta` layout is still to be checked with a real R3D clip on
  the reference machine** (docs/development/redline.md section 6); the parser is written so that a layout
  difference loses no data.
- `job`: `ImportJob` (the fixed reference settings of `scripts/dev/r3d-reference.sh`: CPU, IPP2, ungraded
  RWG / Log3G10 or the clip's look, uncompressed EXR or DPX), `run` (own process group, cleared environment, cancel,
  timeout, progress), `read_meta`.

Progress is the count of frame files REDline has written, not a parse of its text output, so it does not
depend on a message format that can change between builds. Cancel and timeout kill the whole process group.

The tests run against a fake REDline (a shell script); no R3D clip and no vendor program are in the repository.
