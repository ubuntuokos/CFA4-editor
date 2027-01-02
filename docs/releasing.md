# Releasing CFA4

`.github/workflows/cfa4-release.yml` builds the Linux packages for Ubuntu 26.04 (deb and tarball
only; no AppImage, no Flatpak, no RPM) from `main` and creates or updates a **draft** GitHub Release
named `CFA4 v<version>` in
[`ubuntuokos/CinemaFundArchitecture4`](https://github.com/ubuntuokos/CinemaFundArchitecture4/releases),
where the packages are released. It runs only by hand. Nobody sees a draft until a maintainer
publishes it.

**Release hold (F9).** No release is published while the hold stands: the first real release needs
the owner's separate approval (plan CFA4-TERJESZTES-001, K4).

User-facing names say **CFA4**. Files, binaries and ids stay lowercase
(`cfa4-<version>-<platform>-<arch>.<ext>`, `io.github.ubuntuokos.cfa4`).

## Cutting a release

1. **Bump the version** on `main`. It lives in exactly one place, `[workspace.package] version`
   in the root `Cargo.toml`; every crate inherits it and the packaging scripts read it from there:

   ```sh
   cargo xtask version                 # prints the current version, e.g. 0.2.1
   cargo xtask version set 0.3.0       # or 0.3.0-rc.1; updates Cargo.toml and Cargo.lock
   ```

   Commit the change (`Cargo.toml` + `Cargo.lock`) through the normal review flow, as a
   `Release: CFA4 v0.3.0` commit whose message says what changed for users.
2. **Run the workflow:** *Actions › CFA4 release › Run workflow*, branch `main`, `version`
   `0.3.0` (no `v`). Any other branch is refused.
3. **Approve the `publish` job** (the `release` environment) and wait for it. The
   `CinemaFundArchitecture4` Releases page then has a draft `CFA4 v0.3.0` with every package,
   `SHA256SUMS.txt` and the DCP-o-matic source; the editor gets the tag `v0.3.0` on the built commit.
4. **Check it.** Download a package or two and read the job summaries. The pinned DCP-o-matic of the `.deb`
   is the one meant to ship: `packaging/linux/dcpomatic-version.sh` prints it (2.18.51), the installed
   `/usr/lib/cfa4/dcpomatic/dcpomatic2_cli --version` answers the same, and its source archive
   `cfa4-<v>-dcpomatic-<dcp version>-source.tar.gz` lies next to the packages (GPL). Add the FFmpeg
   source named in `share/doc/ffmpeg/BUILDINFO` (below).
5. **Publish** the draft in the GitHub UI. Publishing creates the `v0.3.0` tag of the release
   repository (on its `main`). A version with a pre-release suffix (`-rc.1`) is marked as a
   pre-release.

Running the workflow again before you publish rebuilds the same draft and replaces its assets.
Once the draft is published, the workflow refuses to touch that version again: bump it first. It
also refuses when the editor's `v<version>` tag already points at another commit: delete that tag or
bump the version.

**Dry run:** without the `CFA4_RELEASE_TOKEN` secret the build runs, keeps the packages and
`SHA256SUMS.txt` as the run artifact `cfa4-release-packages` (3 days), and the `publish` job skips
every publishing step. The editor repository is public, so signed-in GitHub users can download that
artifact. A `version` that differs from `Cargo.toml` is applied for a dry run only.

## What gets built

| Platform | Artifacts | Built on |
|---|---|---|
| Linux x86_64 | `cfa4-<v>-linux-x86_64.{deb,tar.gz}` | `ubuntu-26.04` |

`cfa4 --version` and `cfa4-cli --version` print the version from `Cargo.toml`.

**Fonts.** A build with `CFA4_FONTS_DIR` embeds the external Japanese fonts, and the packages then
carry each font's licence (`copy_font_licences` in `packaging/env.sh`). The hosted build of the
release workflow does not set it, so its packages carry no external fonts.

### Linux

`packaging/linux/package.sh` builds the release binaries and packages them as a
`.deb` (with [nfpm](https://nfpm.goreleaser.com), from `nfpm.yaml`) and a plain `.tar.gz` tree.
CFA4 ships no RPM. The packages install both programs, the desktop entry, the AppStream metainfo, the
icons and the licence files.

**Pinned nfpm (#220).** Only the nfpm in `packaging/linux/nfpm.lock` builds a `.deb`: its version,
the Go module hash recorded by sum.golang.org, the Go toolchain and the SHA-256 of the binary.
`scripts/release/install-nfpm.sh` builds exactly that binary from the module (reproducibly, so the
SHA-256 matches on every host) into `~/.cache/cfa4/tools/nfpm-<version>`; it is run once by whoever
provisions the packaging host, never by the packaging scripts. `packaging/linux/check-nfpm.sh`
(called by `package.sh` and the prerequisite check, through `nfpm-package.sh`) takes `NFPM`, then
`nfpm` on `PATH`, then that default location, checks the SHA-256 before running it and refuses any
other binary, including upstream's own release download. Bump all four values in `nfpm.lock` together.

**Package contents (#220).** `scripts/release/verify_cfa4_packages.py` lists the real `.deb`
(`dpkg-deb --contents`) and requires in it the programs, the Qt GUI, the FFmpeg libraries
with their licences and every licence/attribution file of `scripts/ci/check-package-docs.sh`
(including `THIRD-PARTY-LICENSES.txt` and the `cfa4.cdx.json` SBOM). It also rejects a package that carries `melt`, an MLT library or the Shotcut test
fixtures, and a MIME, `.desktop` or `nfpm.yaml` source that claims `.mlt`/`.kdenlive` or depends on `melt`
(plan CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001 §13.5). The self-hosted packaging job applies it to the real packages. On every
packaging pull request the hosted `package-contents` job of `cfa4-release-candidate.yml` builds the
pinned nfpm, builds a real `.deb` from `nfpm.yaml` with the repository's real licence, desktop
and Qt GUI files (`scripts/release/deb-contents-check.sh`; only the binaries, FFmpeg and the crate
notices are stand-ins) and audits it.

**SBOM of both `.deb` packages (CFA4-SECURITY-001 C6).** `cfa4.cdx.json` lists the Rust crates of
the base package. The separate `cfa4-restricted-extras` package (built on request with
`package.sh --formats "deb restricted"`) ships its own `cfa4-restricted-extras.cdx.json`
(`python/cfa4_devtools/sbom_restricted.py`): FFmpeg with its pinned source SHA-256 and git commit,
x264, x265, VVdeC and the SHA-256 of every file under `/opt/cfa4`. The build stops if x264, x265 or
a file is missing, and `verify_cfa4_packages.py` checks the SBOM of a restricted `.deb` found in
the distribution directory.

The Linux tarball includes `install.sh`. Extract it, open a terminal in the extracted
directory and run `./install.sh` to install both programs and their desktop integration
under `~/.local` (no administrator permissions needed). The application-menu entry uses
the installed binary's absolute path; add `~/.local/bin` to `PATH` for terminal commands.
Run the installer again to update. For a system-wide installation, use
`sudo ./install.sh --prefix /usr/local`. A custom absolute `--prefix` is also supported;
its `share` directory must be in the desktop's data search path to appear in the menu.
Prefixes containing `=`, `%` or control characters are rejected for desktop-launcher compatibility.

**FFmpeg ([ADR 0005](adr/ADR-0005-media-backends.md) step 4).** Every package carries CFA4's
own FFmpeg build (VERSION: `packaging/ffmpeg-version.env`), made beforehand on the packaging host with `scripts/dev/build-ffmpeg.sh`
(GPL-3, never `nonfree`, no x264/x265; `CFA4_FFMPEG_BUILD` points `package.sh` at another prefix).
`package.sh` links the binaries against it with the `ffmpeg` feature and checks their RUNPATH;
`packaging/linux/stage-ffmpeg.sh` copies only the run-time libraries, under their SONAMEs, with
`$ORIGIN` as their RUNPATH. The `.deb` installs them into `/opt/cfa4/ffmpeg-VERSION` and lists the
Ubuntu packages they load as `Depends`; the tarball carries them in
`lib/cfa4/ffmpeg-VERSION` next to the binaries, together with the third-party libraries they load
(except glibc, libstdc++, zlib, VA-API, DRM and the display stack) and those libraries' copyright
files. `share/doc/ffmpeg` holds FFmpeg's licences and `BUILDINFO` (upstream source, checksum or
commit, configure flags): publish that unmodified upstream source next to each release, as GPL-3
§6 requires for the binaries. `package.sh --formats "deb restricted"` also builds
`cfa4-restricted-extras-<v>-linux-x86_64.deb` from the `--restricted` build (x264, x265), the
separate package of the Ubuntu model (`docs/licensing.md` §7); it is never part of the two
default formats. `--without-ffmpeg` exists only for local tarball tests, and
`scripts/release/verify_cfa4_packages.py` rejects such a package.

**Translation worker (HTE-001 N-2, base package).** Every format carries `cfa4-hte-worker` with CFA4's own
CTranslate2 build without Intel MKL: `scripts/dev/build-ctranslate2.sh --yes`, then
`cmake -S workers/hte -B target/hte-worker -DCMAKE_PREFIX_PATH=$PWD/target/ctranslate2` and
`cmake --build target/hte-worker` (`CFA4_CT2_BUILD` and `CFA4_HTE_WORKER` move them).
`packaging/linux/stage-hte-worker.sh` refuses a worker or library that needs MKL or Intel OpenMP, or whose
run-time path is not `$ORIGIN/../lib`; the `.deb` installs `/opt/cfa4/ctranslate2/{bin,lib}` (Depends:
`libsentencepiece0`, `libopenblas0`, `libgomp1`), the tarball `lib/cfa4/ctranslate2` (its Ubuntu libraries in
`share/doc/cfa4/ctranslate2/DEPENDS.txt`). Models are never packaged (R4.7);
`verify_cfa4_packages.py` rejects MKL, OpenMP and model files there. `--without-hte-worker` exists only for local
tarball tests.

The jobs run on `ubuntu-26.04`, so the binaries need glibc 2.43 or newer (measured with
`scripts/dev/audit-runtime-deps.sh`, see `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-10-25.md`). The deb
declares `libc6 (>= 2.43)`, so older systems refuse the install. Moving the job to a newer image
raises the floor, so re-run the measurement and update `nfpm.yaml` with it.
After packaging, the job prints the `.deb`'s metadata and contents and runs `ldd` on the binary.

**`cfa4-cli ff` in the packages (CFA4-FF-CLI-001 §8, FF-5).** `ff` is a subcommand of `cfa4-cli`: no
new binary, and no `ffmpeg` or `ffprobe` command in any package. Entry points: the `.deb` puts
`cfa4-cli` on the `PATH` (`/usr/bin`); the tarball installs it into `<prefix>/bin` (`~/.local/bin` by
default, which the user adds to `PATH`). The
packaged FFmpeg libraries do the work; the base build has no x264/x265, so `-c:v libx264` is a usage
error there. The `docs/` folder is not packaged: the reference is `cfa4-cli help`, in English. The
packaging audit (`scripts/release/f5_staged_runtime.py`, `ff_smoke`) checks in every format that
`help` lists `ff`, that the `--dry-run` JSON has `schema_version` 1, that an unsupported option exits 2
and is named first, and that a real transcode runs and opens again. The state of each option goes
into the release notes; it can only widen between releases (N, then S, then T).

## The draft release

The `publish` job waits for the build, checks the downloaded files against `SHA256SUMS.txt` and
creates the draft in `CinemaFundArchitecture4`, tagged on that repository's `main`. The first line
of the notes and of `SHA256SUMS.txt` names the source: `Forrás: ubuntuokos/CFA4-editor@<full SHA>`.

## Secrets

Only the `publish` job runs in the `release` environment (required reviewer: the owner). It needs
the environment secret `CFA4_RELEASE_TOKEN`: a fine-grained token (or GitHub App) for
`CinemaFundArchitecture4` only, with `Contents: read and write` and nothing else. Create the
environment with its reviewer before adding the token: GitHub creates a missing environment without
any protection. The build jobs get no secrets. No signing secrets are used.
