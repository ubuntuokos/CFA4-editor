# DCP validation – development dependencies

Plan: [CFA4-DCP-VALIDATION-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/DCP-VALIDATION-2026-10-27.md). Audits:
[DCP-00 capability audit](../audit/DCP-00-CAPABILITY-AUDIT-2026-10-27.md),
[DCP-01 source and licence audit](../audit/DCP-01-SOURCE-LICENSE-AUDIT-2026-10-27.md).

DCP validation has two engines that must give the same answers on the same packages:

| Engine | What it is | Needed for |
|---|---|---|
| **Native** (planned crates `cfa4-dcp`, `cfa4-dcp-validate`) | CFA4's own Rust code, written from the SMPTE / Interop specifications | the product; works offline and needs nothing outside the Rust workspace |
| **Reference** (dcp_inspect, `wolfgangw/backports`) | an external Ruby program run as a separate process (planned adapter `cfa4-dcp-inspect`) | development, parity tests (DCP-17) and an optional backend |

The reference engine is **never vendored** into this repository and never touches the system:
it is fetched at one audited commit into a CFA4-owned cache, with its own gem directory.

## Native engine

Nothing beyond the normal Rust setup ([linux.md](linux.md)). The Rust dependencies proposed in
DCP-00 §6.5 (`sha1`, later `rsa` and `x509-cert`) are added to `Cargo.toml` by the PR that adds the
crate using them, and must pass `cargo deny check licenses advisories`.

## Reference engine (dcp_inspect)

~~~bash
bash scripts/dev/setup-dcp-inspect.sh            # read-only check (default)
bash scripts/dev/setup-dcp-inspect.sh --install  # pinned checkout + pinned gems, no sudo
bash scripts/dev/setup-dcp-inspect.sh --verify   # the engine's own tests and XSD check
eval "$(bash scripts/dev/setup-dcp-inspect.sh --print-env)"
"$CFA4_DCP_INSPECT" --dump-result /tmp/dcp-result.json /path/to/DCP
~~~

What `--install` does, and nothing more:

- fetches `wolfgangw/backports` at `99d0fd863fe05eb806f1625233f2e93676ead268` (dcp_inspect
  1.2026.10.03) into `${CFA4_DCP_INSPECT_DIR:-~/.cache/cfa4/dcp-inspect}/<commit>/src`, refuses any
  other commit or a modified checkout, and checks `xsd/MANIFEST.sha256`;
- installs exactly `racc 1.8.1`, `nokogiri 1.19.4`, `bigdecimal 3.3.1`, `ttfunk 1.8.0` (and
  `base64 0.2.0` on Ruby ≥ 3.4) into `<commit>/gems` with `--ignore-dependencies`;
- writes the wrapper `<commit>/bin/cfa4-dcp-inspect`, which clears `RUBYOPT`, `RUBYLIB` and
  `BUNDLE_GEMFILE`, uses only that gem directory, and puts the pinned FFmpeg oracle and an
  optional asdcplib prefix first on its own `PATH`.

It never runs `apt`, `sudo` or a global `gem install`, and never changes the user's Ruby, gem or
FFmpeg setup. Remove the cache directory to uninstall.

### System prerequisites (installed by you, not by the script)

| Tool | Ubuntu 26.04 | Notes |
|---|---|---|
| Ruby ≥ 3.0 and headers | `sudo apt install ruby ruby-dev build-essential` | `racc` and `bigdecimal` build native extensions |
| git, sha256sum, mkfifo | base system | |
| FFmpeg (version: `packaging/ffmpeg-version.env`) | `bash scripts/ci/install-ffmpeg.sh` | the existing pinned oracle in `~/.cache/cfa4/`; the system FFmpeg stays untouched |
| asdcplib CLI (`asdcp-info`, `asdcp-unwrap`) | `cargo xtask cinema-oracles --install asdcplib` builds the pinned 2.13.2 into its own prefix ([cinema-oracles.md](cinema-oracles.md)); `--print-env` gives `CFA4_ASDCPLIB_PREFIX` | BSD-3-Clause (CineCert). Without it the engine's deep MXF and audio checks report missing tools |
| fd (optional) | `sudo apt install fd-find` | faster discovery; the engine has a Ruby fallback |

### Isolation rules for the adapter (DCP-04)

- Start the engine with an argument array (no shell), its own process group, a time limit, and a
  scratch working directory, `HOME` and `TMPDIR`; read the result from `--dump-result`.
- The DCP is only read. Reports, logs and temporary files go outside the DCP directory.
- Never run it with elevated privileges. No network access is needed: schemas resolve through the
  engine's local XML catalogue.
- The Qt GUI never talks to Ruby: it asks the Rust engine, which runs the backend.

### Parity of the two engines (DCP-17)

`cargo test -p cfa4-dcp-inspect --test parity -- --nocapture` runs structural cases (valid package, asset map missing or not XML, packing list missing or not XML, composition not XML, track
file missing, changed byte, truncated file) through the native backend and through dcp_inspect with
`full-integrity`, and writes `target/dcp-parity/report.md`: per case the two verdicts and the rules only one
engine failed. It is a measurement: only the valid package is asserted (neither engine may fail it); a case
where one engine fails and the other does not is a divergence to read, not a test failure. Without the engine
(`DcpInspect::locate()` finds nothing) it says so and passes. The media cases (picture, sound) are not in it
yet: they need the engine's asdcplib ([cinema-oracles.md](cinema-oracles.md)).

**Running it on the reference machine (DCP-34).** `bash scripts/dev/dcp-parity-run.sh --check` lists the
prerequisites (Ubuntu 26.04 x86_64, ruby, asdcp-info) and ends with `READY` or `NOT READY`; it is read-only and
works on any host. `--run` installs the pinned engine (`setup-dcp-inspect.sh --install --verify`), runs the
`parity` and `real_engine` tests and writes a measurement record (`target/dcp-parity/jegyzokonyv-*.md`: date,
CPU, OS, CFA4 commit, engine commit and gems, asdcp-info version, SHA-256 of `report.md` and of the unfiltered
log). `--protocol REPORT [LOG]` builds only the record from an existing report. The script never writes to the
system and never calls apt or sudo. The record belongs in the CFA4-Plans measurement folder, not in this repository.

## Commands and the Qt window (DCP-12)

The engine runs the native backend as a background job; the Qt6 GUI and the control channel drive it
through these commands (none writes into the package):

| Command | What it does |
|---|---|
| `dcp.validate.profiles` | the built-in profiles with their rules (required / optional) |
| `dcp.validate` `{root, profile?, wait?}` | validates the DCP folder `root` (default profile `quick-scan`, or a `.json` profile file) as a job followed in `jobs.list`; `wait` returns the report |
| `dcp.validate.report` `{root}` | the latest report of that package (`cfa4-dcp-report/1`) and its Markdown |
| `dcp.validate.save` `{root, path, format?}` | writes the report as `json`, `md` or `html` (self-contained page, no scripts, every value escaped; the format follows the file extension when not given); refuses a path inside the package |

The window is **File ▸ Validate DCP…** (`python/cfa4_qt/panels/dcp_validation.py`): folder field, profile
selector, Validate / Cancel, the verdict with its counts, the findings (worst first, with rule id,
location, evidence and how to fix it), the profile rules with their result so Unchecked and Skipped rules
stay visible, the Markdown report, and Save JSON / Markdown. The package browser, tree and the
audio / video / subtitle / security detail pages of the plan's DCP-F19 follow in later steps.

## Export integration (DCP-13)

Plan DCP-F20. A DCP export goes through the export queue (`export.queue.add`, the Export window's Queue):

- **Preflight**, before anything is queued: `dcp.preflight` (the parameters of `export.resolve`, the format
  defaults to `dcp`) and every `export.queue.add` of a DCP return findings `DCP.PRE.nnn` with a severity
  (`error`, `warning`, `info`) and how to fix it. An `error` refuses the whole add: invalid DCP settings, an
  empty range, and a target folder that is not empty (the exporter would mix the new track files into the
  package that is there, so an earlier valid export is never touched). Warnings: the frame rate is converted
  to a DCI rate, no language, no sound. Info: picture scaled with black bars, shortened ISDCF title, and
  that the package is unencrypted and unsigned. A format other than DCP gets one `DCP.PRE.000` info and no
  validation.
- **Postflight**, when the package is written: `dcpValidate` on `export.queue.add` names the profile (a
  built-in id or a `.json` profile; default for a DCP `delivery-preflight`; `false` switches it off). The
  result is the queue item's `dcpValidation` (`status` `notChecked`, `running`, `passed`, `failed`,
  `incomplete`; `profile`, `report`, `error`), kept apart from the render `status` as `qc` is. The report
  (`cfa4-dcp-report/1`) is written next to the package as `<package>.cfa4dcp.json`, never inside it, and
  is also the latest report of `dcp.validate.report`. A failed package keeps its files; fix the cause,
  then `export.queue.retry` validates the new render. Qt6: the queue's Quality column shows the DCP result.

Not covered: a direct `file.exportMedia` of a DCP is not validated (queue only); validation does not say
that CFA4 writes complete DCPs (encryption, signing and KDMs are other projects).

## Package structure (DCP-22)

`dcp.package.info {root}` is the read-only model behind the Qt6 package views (plan DCP-F19), schema
`cfa4-dcp-package/1`: the asset map with the state of every file (`file`, `missing`, `notAFile`, `unsafe`,
size), the packing lists (each asset with `inAssetMap`), the compositions with their reels, assets, markers and
the file of every reel asset, and `security` (signed documents; encrypted assets by `KeyId` only, never key
material). It reads only the XML documents under the `cfa4-dcp` limits, opens no track file, writes nothing and
runs no program, so it answers at once and is not a job. DCP-27 adds `security.certificateChains`: for every signed
packing list or composition the certificates of its `KeyInfo`, signer first, root last (subject, issuer, serial,
validity, thumbprints, ST 430-2 problem), whether the signature verifies (`signatureVerifies`, `signatureProblem`)
and why the chain does not keep ST 430-2 6.2 (`chainProblem`). A document whose chain cannot be read gets an
`error` and no certificates. Whether the root is trusted is not decided (`DCP.SIG.002` is the check).

`dcp.drive.scan {root, image?}` (ISDCF-07) checks a mounted delivery drive against ISDCF Doc 3, schema `cfa4-dcp-drive/1`: the asset maps found by the Doc 3 7.3 algorithm (`maps`), asset map references that leave their directory, files other users cannot read (`findings`, `DRIVE.*`), and with `image` (a disk image or block device, opened read-only) the partition table, file system, inode size and the 2 TB limit. It never writes; the commands that format a drive are only shown (`device.formatCommands`).

Qt6 (DCP-23): after a check the window reads `dcp.package.info` and fills the **Package** (asset map, files with
their state), **Composition** (reels, assets, markers) and **Security** (signed documents, encrypted assets by
KeyId) tabs; double-clicking (or Enter on) a finding that names a file or an asset id shows it in the Package tree;
**Save HTML…** writes the HTML report. DCP-27 adds the **Details** tab (picture, sound and subtitle assets of every
composition with edit rate, frame rate, aspect ratio, duration, language and whether encrypted, all as the CPL says;
no track file is opened) and the certificate chains on the **Security** tab. The window only shows what the engine sends; it never reads the package itself.

## Snapshot, manifest and repair log (DCP-24)

Every repair starts from an exact, traceable copy (owner decision 2026-11-25). `dcp.snapshot {root, dest, wait}` copies the
package byte for byte to the **new** folder `dest` outside it (`dest/package/`), writes `dest/manifest.json`
(`cfa4-dcp-manifest/1`: path, size, SHA-256, SHA-1 and modification time of every file; links and devices are listed
as `skipped`, never copied), reads the copy back against the manifest, and starts `dest/repair-log.jsonl`
(`cfa4-dcp-repair-log/1`, JSON lines, append only: time, action, rule, the manifest's SHA-256, the SHA-256 of the report
before and after, the result). A `dest` inside the package, one that exists, or one with `..` is refused; a cancelled or
failed snapshot removes what it made. `dcp.manifest.verify {root, manifest, wait}` compares a package with a manifest
(`same`, `changed`, `missing`, `extra`), so it can be shown that a package is the same before and after.
`dcp.repair.job {job}` reads the answer of either background job, `dcp.repair.log {path}` the log. The Qt dialog (DCP-26) follows.

## Re-export under a new name (DCP-25)

`dcp.repair.reexport {root, path?, dest?, wait?, …}` answers a package with bad content. It first makes the exact copy
above (`dest`, default `<package>.cfa4repair-<UTC time>` next to the package) and logs a `snapshot` entry, then queues
an export of the **current** project as a DCP under a new name, `<base>_r2`, `_r3`, … (in `path`, default next to the
package; never a name that exists or is queued), validated with `dcpValidate` (default `delivery-preflight`). Other
parameters (`sequence`, `preset`, `settings`, `range`, `start`, `wait`) go to `export.queue.add`. The old package and its
report are not touched; the log gets a `reexport` entry that names the new package (its report is
`<new>.cfa4dcp.json`). If the export is refused (preflight) the copy stays and the entry says `not queued: …`. With no
project open the command says so and writes nothing. The copy is made inside the command, so a very large package
blocks the engine for the time it takes to read it. With `plan: true` the command only answers `{snapshot, newPackage}`
(the places it would use) and writes nothing.

**Qt (DCP-26).** The DCP Validation window has a **Repair…** button, enabled when the report has a failure or a warning. It
asks the engine for the plan, shows the copy folder and the new package name in a confirmation, and only after a yes runs
`dcp.repair.reexport` with that copy folder and `start: true`. Nothing is edited in the package or the project.

## Repair proposals (DCP-14)

`dcp.repair.plan {root}` turns the latest report of a package into `cfa4-dcp-repair/1`: every failure or
warning gets one of five classes (plan DCP-F21) and an action, the finding's own remedy when it has one.
`projectMetadata` (title, language, container, markers: fix in the project, export again), `reexport`
(the content is wrong: export again, or ask the supplier of an imported package), `userDecision`
(loudness, subtitle timing), `externalTool` (certificates, the reference engine) and `unsupported` (the rule
did not run, so there is nothing to repair and the result is unknown). Failures come first. The plan only
proposes: `modifiesPackage` is always `false`, and the original package is never changed. The classes are
in `crates/dcp-validate/src/repair.rs`; applying a repair to a project or an approved working copy is not
part of this step.

## Interface language (DCP-28)

The Qt window translates what it can name by a stable English text: its own labels, the **rule titles** (the
`title` of every rule in `crates/dcp-validate/src/rules.rs`, sent by `dcp.validate.profiles` next to each rule of
a profile and shown in the Rules tab's **Title** column) and the **profile names**. A text without a catalogue
entry shows in English; nothing fails. The finding's `message` and `evidence` are built from the checked values,
and the saved reports (JSON, Markdown, HTML) keep the English text so that they compare across machines and
languages; the window says so ("The details of a finding are shown in English.").

Every rule title and profile name is a required key of `i18n/required/CFA4-DCP-VALIDATION-001.keys`, so all 32
full catalogues must translate it (`python/tests/test_i18n_complete.py`, owner decisions 2026-12-19 and 2026-12-21).
`cargo test -p cfa4-dcp-validate` fails when a rule title or profile name is not in that list (a new or reworded rule
needs its key and its 32 translations in the same PR), and `python/tests/test_dcp_translations.py` checks every literal
of `panels/dcp_validation.py` in every catalogue. A finding's own `remedy` is passed through `tr()` too, so a remedy
text added to the engine is translated once it is in the catalogues.

## Language values (DCP-29)

`DCP.LANG.001` checks the **syntax** of every `Language` value the native pass has already read: the reel assets
of each composition playlist and the subtitle documents (`DCP.SUB.001` reads them; no document is read twice). A
value must be a well-formed language tag of RFC 5646 (BCP 47), case ignored: a two or three letter language
(plus up to three extended language subtags), an optional script, region, variants, extensions and a private use
part, separated by `-`. A wrong value (`english`, `en_US`, `e`, empty, `en--US`, `123`, white space) is a **warning**
with the value and the reason; one finding for each different wrong value, with the number of places. At most 64
bytes of a value are examined and shown, and at most 200 different values get a finding of their own. The
registry (IANA) is not checked, and the grandfathered tags are not accepted. A missing `Language` is the other
rules' business (a subtitle document without one is `DCP.RDD52.010`'s). The subtitle `Language` element is an
`xs:language` (SMPTE ST 428-7:2014 section 5.7), which is looser than a language tag; the rule is the stricter
language-tag reading (R0.1). It is an optional rule of `smpte-cinema` 5, `interop-cinema` 4,
`subtitle-accessibility` 2 and `delivery-preflight` 5; older versions are unchanged.

## Key Delivery Messages (DCP-31, DCP-32)

`cfa4_dcp::kdm_public::read_public` reads the **public part** of a KDM and checks its XML signature **without any
key**: the message id, the composition, the validity window, the `KeyIdList`, the `Recipient` and the number of
`EncryptedKey` blocks (their content is never read), so no key material can reach a result, a log line or a report.
`DCP.KDM.001` to `007` use it; they belong to the built-in profile `kdm-delivery` (version 1) and to no other,
so the other profiles and their reports are unchanged. `dcp.validate` takes `kdm` (a path or a list of paths,
at most 64), `recipientCertificate` (PEM or DER) and `at` (an RFC 3339 time; the time of the run when absent).
Without a KDM every KDM rule is `SKIPPED` ("no KDM was given"), never `PASS`.

| Rule | Checks | Result when it does not hold |
|---|---|---|
| `DCP.KDM.001` | well-formed, names a composition, a readable validity window, key ids and an encrypted key block | FAIL |
| `DCP.KDM.002` | the signature verifies and covers both authenticated parts | FAIL; WARNING when only the signer's chain breaks ST 430-2 (trust is not decided here) |
| `DCP.KDM.003` | the validity window contains `at` | WARNING |
| `DCP.KDM.004` | the KDM's composition is one of the package | FAIL |
| `DCP.KDM.005` | the KDM has a key id for every encrypted track file of that composition | FAIL (the key id is named) |
| `DCP.KDM.006` | the `Recipient` (issuer name and serial number) is the given target certificate | WARNING; `SKIPPED` without a certificate |
| `DCP.KDM.007` | the KDM has no key id the composition does not use | informational (`PASS` with a message) |

`DCP.KDM.006` compares issuer and serial number, not a thumbprint: the public part of a KDM does not carry one (only
the encrypted blocks do; plan chapter 20.4, owner decision 2026-12-28). The KDM is named in a finding by its file
name and SHA-256 and the time of the check. A KDM's own decryption (`dcp.loadKdm`) is another project's and is
unchanged. The titles of the rules and of the profile (`KDM Delivery`) are in
`i18n/required/CFA4-DCP-VALIDATION-001-kdm.keys` and in all 32 full catalogues.

## Linux packages (DCP-18, DCP-30)

The `.deb` and the tarball both ship `cfa4-cli`, the engine that serves `dcp.validate*`,
`dcp.repair.*`, `dcp.package.info` and the export checks, so the native validator (`cfa4-dcp-validate`, pure
Rust) works in every package with no extra step.

**Decision D3 (CFA4-DCP-VALIDATION-001 chapter 19, owner-approved 2026-12-23): the reference engine is not
part of any package.** dcp_inspect, Ruby, its gems and asdcplib are not bundled, not built and not
installed by a package script, and nothing writes into the system's or the user's global gem
environment. The reasons: dcp_inspect is a Ruby program with gems and a native asdcplib dependency, which the
rule on non-Rust components (R5.4) allows only outside the editor process and with a measured, documented
reason; bundling it would add a second runtime and its licence and security review to every format for a
tool that is a *reference for comparison*, not part of the product. It stays the optional,
user-installed `scripts/dev/setup-dcp-inspect.sh` setup, which keeps its own gems in
`~/.cache/cfa4/dcp-inspect`. Without it the validator reports the engine as
unavailable (`DCP.REF.001`, Unchecked) and the native result stands.

`packaging/linux/test_dcp_validation.py` checks the package rules statically.

### Content inventory, DCP rows (L-16)

The rows below are the DCP part of the package content inventory (`docs/plans/CFA4-FINAL-PLAN.md` L-16). The
common inventory and the common release gate (L-18) belong to the packaging project; copy these rows into it
when it exists (R1.10: only these rows).

| Component | Package formats | Installed at | Permission | Test step |
|---|---|---|---|---|
| `cfa4-cli` (`dcp.validate*`, `dcp.package.info`, `dcp.repair.*`, `dcp.snapshot`, `dcp.manifest.verify`, `dcp.preflight`, `dcp.keys`) | .deb, tar.gz | the existing `cfa4-cli` path (`usr/bin/cfa4-cli`) | none | installed binary validates a synthetic package (`test_dcp_validation.py`, installed mode) |
| Qt window and its translations | both | `usr/lib/cfa4/python/cfa4_qt/panels/dcp_validation.py`, `.../cfa4_qt/i18n/*.tsv` | none | installed mode: the window opens offscreen in `hu`, its title is translated |
| Built-in profiles (`cfa4-dcp-profile/1`) | in the binary | none | none | installed mode: `dcp.validate.profiles` lists them |
| Report, package, manifest and repair-log formats (`cfa4-dcp-report/1`, `cfa4-dcp-package/1`, `cfa4-dcp-manifest/1`, `cfa4-dcp-repair-log/1`) | in the binary | none | none | installed mode: the report names its schema |
| dcp_inspect, Ruby, gems, asdcplib | **none (D3)** | none | none | the static negative tests, and the installed-mode scan of the tree, its SBOM and attribution files |

### Installed-tree test (DCP-30, L-18 DCP rows)

`packaging/linux/test_dcp_validation.py` has a second mode. With `CFA4_INSTALLED_ROOT=/path/to/tree` (the
root of an installed or unpacked package: `usr/bin/cfa4-cli`, `usr/lib/cfa4/python`) it runs against the
**installed** files; without it the mode is reported as skipped, loudly, never silently passed. It checks:

1. a synthetic SMPTE package exported by the installed `cfa4-cli` (made in a temporary folder, never
   committed, R6.4) validates with the `full-integrity` profile to a verdict that is not FAIL, and `dcp.validate.profiles` lists the nine built-in profiles;
2. the same package with one byte changed in a sound MXF file is a FAIL (`DCP.PKL.004`, the hash), so the validator never reports success
   for a package it could not verify;
3. on a clean path with no reference engine and no Ruby, the report is the native backend's, complete: no
   unchecked and no interrupted rule (`dcp.validate` runs the native validator only, so there is no
   "engine unavailable" state to show; the optional reference engine is a separate, user-run comparison);
4. the Qt window opens offscreen in `hu` and its title is the translated one (skipped with the reason when
   PySide6 is not importable from the tree or the host);
5. the tree has no file or folder named like dcp_inspect, Ruby, a gem or asdcplib, and no `.cdx.json`,
   attribution or copyright file of it names them (the scan is skipped, with the reason, when the tree has none of
   these files yet).

`CFA4_INSTALLED_PYTHON` names the Python to use for step 4 (default: the one running the test).

This step runs on a staged tree here; building and installing a real package of each format is the packaging
project's release gate. When that gate does not run, the PR says so and `deferred-physical-tests.md` has a
row for it (R1.15).

## Test data

### Known-result regression matrix (DCP-16)

`crates/dcp-validate/tests/fixture_matrix.rs` writes one valid SMPTE package with CFA4's own export, copies
it per case, damages it in one named way and states which rules must fail (and which must warn) under
`delivery-preflight`: a broken or missing asset map, a missing or broken packing list or composition, a
missing track file, a changed byte (hash), a truncated file (size), a duplicated asset, a path that leaves
the package, a composition reference to an asset that is not in the package (a warning: it may be a version
file), a reel duration that is not the track file's, a frame rate that differs from the track files', and an
invalid JPEG 2000 header, and a track file that cannot be read (DCP-20: a directory stands in, since permission bits do not stop root). The valid package must not fail any rule, and an empty folder must fail.

The plan's §12 list is covered elsewhere for: subtitle timing, fonts and PNG resources
(`tests/subtitles.rs`), signatures and certificate identity (`tests/signatures.rs`), audio channels and
format (`src/tests.rs`), a cancelled run and bad paths (`src/tests.rs`), and a valid Interop package
(`src/tests.rs`). **Not covered yet:** an encrypted DCP, a package with several composition or packing lists
(a stray PKL or CPL the asset map does not list is now a warning, `DCP.AM.007`, in `full-integrity` v2 and the cinema and preflight profiles v3; older versions stay as they were),
a very large DCP, and the host-application, packaging and leak checks of the plan's
second list.

No DCP media is committed (`AGENTS.md`). Fixtures are generated into `target/fixtures/` from
synthetic XML and the existing J2K / PCM MXF writers, or fetched pinned by commit and sha256.
