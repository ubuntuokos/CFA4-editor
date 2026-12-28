# DCP-o-matic – the DCP mastering backend (part of CFA4 only)

Plan: [CFA4-DCPOMATIC-001 v1.0](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DCPOMATIC-001-FINAL-1.0.md) · [ADR 0011](../adr/ADR-0011-dcpomatic-external-mastering.md) ·
crate: [`cfa4-dcpomatic`](../../crates/dcpomatic/README.md) · commands: `dcpomatic.status`, `dcpomatic.makeDcp`, `dcpomatic.makeKdm`.

> **Status (2026-12-07, phase DCPOM-5):** all five phases of the plan are done: the engine and its commands
> (encrypted DCPs, KDMs, subtitle tracks), the Qt6 interface (Export window, Tools ▸ Video Tools ▸ Publish,
> File ▸ Export) and the `.deb` that ships the build (see [In the package](#in-the-package-phase-5)).

DCP-o-matic is a function of CFA4, not a separate program. CFA4 ships its own pinned, command-line-only build
(2.18.51) in `/usr/lib/cfa4/dcpomatic/`, off `PATH`, with no menu entry, `.desktop` file or GUI, and runs
`dcpomatic2_create`, `dcpomatic2_cli` and `dcpomatic2_kdm_cli` from there as separate processes. A DCP-o-matic the user installed
(on `PATH` or anywhere else) is never used. If the folder is missing a tool (`dcpomatic2_create`,
`dcpomatic2_cli`, or the patched OpenSSL `dcpomatic2_openssl`), `dcpomatic.status` says `"available": false`
and why; the rest of CFA4 works as before.

## Build for development

Build the pinned tool chain from source as the [DCPOM-01 audit](../audit/DCPOM-01-DCPOMATIC-SURVEY-2026-11-13.md)
did (script: [`DCPOM-01-build.sh`](../audit/DCPOM-01-build.sh), about 12 minutes on 4 cores; the CI job
`dcpomatic.yml` does the same with a cache). Build from a full clone with tags: the version string comes from
`git describe`. Copy the patched `dcpomatic2_openssl` next to the tools. Then point CFA4 at the build (the
development override for `/usr/lib/cfa4/dcpomatic/`):

```sh
export CFA4_DCPOMATIC_BIN_DIR=$DCPOM_DIR/prefix/bin
export LD_LIBRARY_PATH=$DCPOM_DIR/prefix/lib64:$DCPOM_DIR/prefix/lib
cargo build --release -p cfa4-cli
echo '{"id":1,"method":"engine.execute","params":{"command":"dcpomatic.status","params":{}}}' \
  | target/release/cfa4-cli serve   # "available": true, "version": "2.18.51"
```

## Make a DCP

1. Export a master from CFA4 (`file.exportMedia`), e.g. ProRes 4444 in MOV with PCM audio, or a TIFF
   sequence plus a WAV.
2. Run `dcpomatic.makeDcp` (here over `cfa4-cli serve`, [qt-gui.md](../qt-gui.md)):

```json
{"id": 2, "method": "engine.execute", "params": {"command": "dcpomatic.makeDcp", "params": {
  "content": ["/work/master.mov"],
  "output": "/work/MyFilm-dcpomatic",
  "name": "My Film",
  "contentKind": "feature",
  "audioLanguage": "hu-HU",
  "container": "flat",
  "resolution": "2k",
  "standard": "smpte"
}}}
```

It returns `{"job": N}`; follow it with `jobs.list` and stop it with `jobs.cancel`. With `"wait": true` it
returns `{"dcp": …, "filmDir": …, "bytes": …}` when done. The DCP is the folder inside `output` that holds the
asset map; the rest of `output` is DCP-o-matic's film directory (settings and log).

`audioLanguage` is required (an RFC 5646 tag): DCP-o-matic 2.18.51 has no language option on its command line
and, left alone, marks the sound `en-US` and writes no subtitle language (plan CFA4-DCPOMATIC-002 K3, D5). CFA4
writes it into the film's `metadata.xml` between `dcpomatic2_create` and `dcpomatic2_cli`: `AudioLanguage` and
`NameLanguage` (the language of the CPL title, otherwise `en-US` too), and the `Language` of each subtitle.
`subtitleLanguage` is optional and defaults to `audioLanguage`. A missing or malformed tag is refused before
anything runs.

Other parameters: `standard: "interop"`; `container`: `flat` (1.85), `scope` (2.39), `1.19`, `1.33`, `1.37`,
`1.38`, `1.66`, `1.78` (DCP-o-matic 2.18.51 has no 1.90 container); `fps`; `audioChannels`;
`videoBitRateMbps`; `threeD` with `{"path": …, "eye": "left" | "right"}` content; mono audio files mapped with
`{"path": …, "channel": "L" | "R" | "C" | "Lfe" | "Ls" | "Rs" | "BsL" | "BsR" | "HI" | "VI", "gainDb": …}`;
`isdcfName: false` (folder named exactly `name`); `threads`; `configDir`; `subtitles` (below); `encrypt`
(below). Flags must be `true` or `false` and numbers whole numbers: anything else is refused, never read as the
default. Two jobs never write into the same `output` folder at once.

## Subtitles

`"subtitles": ["/work/film.srt"]` (or one path) adds a subtitle file (`.srt`, `.ssa`, `.ass`, or a DCP subtitle
`.xml`) as an open subtitle track: not burnt into the picture, starting at the beginning of the film. Only one
file is taken (`dcpomatic2_create` would place a second one after the end of the first). In a
SMPTE DCP it is a `sub_*.mxf` track file, in an Interop DCP an XML file in its own folder; the CPL lists it
either way.

## Encrypted DCPs and KDMs

`"encrypt": true` encrypts the picture, sound and subtitle track files. The film directory, whose
`metadata.xml` holds the content keys, is made readable only by its owner (mode 0700). The answer then has
`"encrypted": true` and a `keepFilmDir` note: the content keys exist only in the film folder (`filmDir`), and
every KDM is made from it, so keep that folder (privately) for as long as KDMs are needed.

A KDM for one projector (its media block's certificate, a PEM file the cinema sends):

```json
{"id": 3, "method": "engine.execute", "params": {"command": "dcpomatic.makeKdm", "params": {
  "film": "/work/MyFilm-dcpomatic",
  "certificate": "/work/cinema/projector.pem",
  "output": "/work/kdm",
  "cinema": "Uránia", "screen": "1",
  "validFrom": "2026-11-20 10:00:00",
  "validFor": {"count": 7, "unit": "days"}
}}}
```

- The answer lists only the KDMs of this call. A KDM never replaces one already in `output`: a taken name
  gets a ` (2)`, ` (3)`… suffix.
- Times are UTC (`YYYY-MM-DD HH:MM:SS`); `validFrom` defaults to `now`. Give either `validFor` (`hours`,
  `days`, `weeks`, `years`) or `validUntil`.
- `formulation`: `modifiedTransitional1` (default), `multipleModifiedTransitional1`, `dciAny`, `dciSpecific`
  (with `trustedDevices`: certificate files). The two DCI forms are refused for an Interop DCP, which takes only
  the transitional ones (ISDCF-08); nothing runs then.
- `disableForensicMarkingPicture`, `disableForensicMarkingAudio`: only when the distributor asks for it.
- It returns `{"kdms": [...]}`, the KDM file(s) written into `output`. The signing chain is the one in the configuration folder
  (`configDir`, by default `~/.config/cfa4/dcpomatic`), the same one that signed the DCP.

To play the encrypted DCP in CFA4 itself, load the KDM with `dcp.loadKdm` (`{"kdm": …, "privateKey": …}`, the
projector's private key). The phase 3 acceptance test does exactly this with a test certificate:
`cargo test -p cfa4-engine --lib dcpomatic::real_tests` (needs `CFA4_DCPOMATIC_BIN_DIR`) makes an encrypted DCP
with a 1 kHz tone, a KDM for a self-signed test projector, checks that the sound is silent without keys, then
loads the KDM and checks that the tone plays.

DCP-o-matic's configuration and signing chain live in `~/.config/cfa4/dcpomatic` (it adds a `2.18/`
subfolder), so the user's own DCP-o-matic settings are never touched.

Check the result with CFA4's DCP validation ([dcp-validation.md](dcp-validation.md)); the acceptance is the
`full-integrity` and `smpte-cinema` / `interop-cinema` profiles, for SMPTE and Interop, with a subtitle track,
and libdcp's `dcpverify` (built with DCP-o-matic, not shipped) must report no error.

## In the Qt GUI (phase 4)

DCP-o-matic looks like one more CFA4 export, never like DCP-o-matic (plan D6): its own window never opens.

- **File ▸ Export ▸ DCP with DCP-o-matic…** opens the Export window for the current sequence with the DCP format
  and the **DCP engine** row on DCP-o-matic (`export.dcpEngine`). The DCP-o-matic rows (DCP standard, Audio
  channels, Video bit rate, Encrypt) are ordinary rows of the window; the DCP rows DCP-o-matic does not use
  (Stereoscopic 3D, immersive audio, the subtitle font) are greyed, and the 1.90 container cannot be chosen. The
  Package language and Subtitle language rows stay on and go to DCP-o-matic; without a package language the
  Summary shows the problem (`export.resolve` answers `dcpomatic.languageMissing`) and nothing is queued. The
  Summary says that DCP-o-matic makes the DCP and how much disk space it needs. The export goes to the queue like
  any other: the engine renders an intermediate ProRes 4444 master (with its sound, and the first caption track
  as an SRT when subtitles are on) into a hidden working folder beside the output, DCP-o-matic makes the DCP from
  it, and the working folder is removed however the job ends. The File Name row is the DCP-o-matic film folder
  (it must not exist yet); the DCP is the folder inside it. Engine parameters: `export.queue.add` /
  `export.resolve` with `"dcpEngine": "dcpomatic"` and `"dcpomatic": {"standard", "encrypt", "audioChannels",
  "videoBitRateMbps"}`; `export.resolve` answers with `dcpomatic.available` and `dcpomatic.space`
  (`masterBytes`, `dcpBytes`, `neededBytes`, `freeBytes`, `enough`). Too little space refuses the export before
  anything is queued, and again before it starts.
- **Tools ▸ Video Tools ▸ Publish ▸ DCP with DCP-o-matic…** makes a DCP from any video file on the computer
  (`dcpomatic.makeDcp`): a file chooser first, then the same rows, with a required Sound language
  (`publish.audioLanguage`) and an optional Subtitle language (`publish.subtitleLanguage`). For 3D the left and
  the right eye are two files.
- **Create KDM…** (in both menus) is a window in the shape of File ▸ Load KDM… over `dcpomatic.makeKdm`.
- Every item is greyed while the DCP-o-matic CFA4 ships is missing or damaged, and its tooltip says why.

3D from the timeline stays with CFA4's own DCP export: CFA4 keeps both eyes in one frame, DCP-o-matic takes them
as two files. The Qt test `python/tests/test_qt_dcpomatic.py` runs File ▸ Export ▸ DCP with DCP-o-matic… through
the real engine and the export queue against fake tools.

## In the package (phase 5)

Only the `.deb` carries DCP-o-matic (plan D9; CFA4-DCPOMATIC-002 D8 keeps it so beside FINAL-PLAN L-15); the
tarball, the AppImage and the Flatpak do not. There `dcpomatic.status` answers `"notInThisPackage": true` (no
`/usr/lib/cfa4/dcpomatic` at all and no `CFA4_DCPOMATIC_BIN_DIR`), and the greyed menu items say "DCP-o-matic is
only available in CFA4's .deb package." instead of "missing or damaged" (CFA4-DCPOMATIC-002 K5, D6). The `.deb` holds it in `/usr/lib/cfa4/dcpomatic/`:

| Path | What |
|---|---|
| `bin/` | `dcpomatic2_create`, `dcpomatic2_cli`, `dcpomatic2_kdm_cli` and the patched `dcpomatic2_openssl`, RUNPATH `$ORIGIN/../lib` |
| `dcpomatic2_create`, … (the four names) | links into `bin/`: CFA4 runs the tools from here (`PRIVATE_DIR`); DCP-o-matic finds its OpenSSL and its data from the real path |
| `lib/` | the libraries of the pinned chain (libdcp, libsub, libcxml, libttf, leqm-nrt, asdcplib, DCP-o-matic's own), RUNPATH `$ORIGIN` |
| `share/dcpomatic2/`, `share/libdcp/` | the subtitle fonts; libdcp's language tags, schemas and ratings |
| `share/doc/` | the licence of every component and `BUILDINFO` (versions, commits, source URLs) |

Nothing is on `PATH`, and there is no `.desktop` file, icon, man page or GUI. The system libraries the tools
load are `.deb` dependencies from Ubuntu's archive (Boost, xmlsec, xerces-c, …), except FFmpeg: libdcp and
DCP-o-matic are linked against CFA4's own FFmpeg in `/opt/cfa4/ffmpeg-VERSION`, which the `.deb` carries anyway
(RUNPATH), because Ubuntu's libavcodec pulls in x264 and x265, which belong only in `cfa4-restricted-extras`
([`docs/licensing.md`](../licensing.md) §7). The staging refuses a build that can reach either. Licences:
[`docs/licensing.md`](../licensing.md) §3 ("Bundled program: DCP-o-matic").

DCP-o-matic compiles in the folder of libdcp's data, so the package needs a build made for the installed folder,
against CFA4's FFmpeg (`scripts/dev/fetch-ffmpeg.sh` first; `libpostproc-dev` must not be installed, or Ubuntu's
older FFmpeg would be linked beside it):

```sh
scripts/dev/fetch-ffmpeg.sh   # /opt/cfa4/ffmpeg-VERSION
DCPOM_DIR=/opt/cfa4/dcpomatic-build DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic scripts/dev/build-dcpomatic.sh
CFA4_ALLOW_LOCAL_PACKAGING=1 packaging/linux/package.sh --formats deb   # CFA4_DCPOMATIC_BUILD moves the build
```

`packaging/linux/stage-dcpomatic.sh` stages it, works out the `Depends`, and writes the exact source of every
component (with the build and staging scripts) as `dist/cfa4-VERSION-dcpomatic-DCPVERSION-source.tar.gz`
(`DCPVERSION` is the `DCPOMATIC_VERSION` line of `scripts/dev/build-dcpomatic.sh`, printed by
`packaging/linux/dcpomatic-version.sh`), which is published next to each release that ships the `.deb` (GPL).
`scripts/release/build-cfa4-four-formats.sh` stops without it and puts it into `SHA256SUMS` with the four
packages; `scripts/release/verify_cfa4_packages.py` (`verify_dcpomatic_source`) checks that it holds every pinned
component, this checkout's build and staging scripts, and a `BUILDINFO` naming exactly the pinned commits. A development build (without `DCPOM_RUNTIME_DIR`)
is refused, because it would look for libdcp's data in its build folder.

**In CI:** a clone is retried (`DCPOM_FETCH_TRIES`, default 5), since `git.carlh.net` is at times unreachable,
and the cache is saved after a failed build too, so the next run fetches only what is missing. A pull request's
cache is not visible to other pull requests: after `scripts/dev/build-dcpomatic.sh` changed on `main`, run
`dcpomatic.yml` there once (workflow_dispatch) to fill the shared one. The job is not a required check, but its
failure shows as a failure.

**Package test:** `DCPOM_DIR=… packaging/linux/test-dcpomatic-install.sh` (CI: the last steps of
`dcpomatic.yml`, with the build in `/opt/cfa4/dcpomatic-build`, whose cache `cfa4-four-formats-hosted.yml` shares) stages the build, installs it into `/usr/lib/cfa4/dcpomatic/` as the `.deb` would, and checks
that every library resolves from there or from a `Depends` package, that no DCP-o-matic program is on `PATH` and
there is no menu entry or man page, that `cfa4-cli`'s `dcpomatic.status` finds it with no setting, and that CFA4
makes real DCPs with it (SMPTE and Interop, validated `full-integrity`; encrypted with a KDM, played after
`dcp.loadKdm`). The `.deb` layout itself is audited by `scripts/release/verify_cfa4_packages.py`
(`verify_dcpomatic`, also in the CI `package-contents` job).

Measured on 2026-12-07 (cloud container, Ubuntu 24.04, 4 cores; the CI job repeats it on Ubuntu 26.04): the
package build of the whole chain takes about 6 minutes; the installed folder is 24 MB (tools 7.1 MB, 8 libraries
16 MB, data 1.2 MB), with 29 Ubuntu packages as direct dependencies; the source archive is 56 MB. Installed,
`dcpomatic.status` answered `"available": true, "version": "2.18.51"` with no setting, the SMPTE and Interop DCPs
passed `full-integrity` (16 findings, none failing), and the encrypted DCP with its KDM played in CFA4 after
`dcp.loadKdm`.

### Package contents inventory (FINAL-PLAN L-16, CFA4-DCPOMATIC-002 K5)

The DCP-o-matic rows of the package contents inventory, in the L-16 form. Flatpak permissions do not apply:
no Flatpak carries it (D8). *Base* or *optional* is L-24: nothing of DCP-o-matic is a separate download. The last
column is L-33.

| Content | `.deb` | tar.gz | AppImage | Flatpak | Installed at | Test step | Base / optional | Gate → workflow → evidence |
|---|---|---|---|---|---|---|---|---|
| The four tools (`dcpomatic2_create`, `dcpomatic2_cli`, `dcpomatic2_kdm_cli`, `dcpomatic2_openssl`) and their links | yes | no (D8) | no (D8) | no (D8) | `/usr/lib/cfa4/dcpomatic/bin/`, links in `/usr/lib/cfa4/dcpomatic/` | `packaging/linux/test-dcpomatic-install.sh`; `verify_cfa4_packages.py` `verify_dcpomatic` | base | package test → `dcpomatic.yml` → log of the step "Package test"; `.deb` audit → `cfa4-four-formats-hosted.yml` → `SHA256SUMS` and F5 report in the job summary |
| The libraries of the pinned chain | yes | no | no | no | `/usr/lib/cfa4/dcpomatic/lib/` | the same (every library resolves) | base | package test → `dcpomatic.yml` → the same log |
| Fonts and libdcp data (language tags, schemas, ratings) | yes | no | no | no | `/usr/lib/cfa4/dcpomatic/share/{dcpomatic2,libdcp}/` | the same (real SMPTE and Interop DCPs, `full-integrity`) | base | package test → `dcpomatic.yml` → the same log |
| Licences and `BUILDINFO` | yes | no | no | no | `/usr/lib/cfa4/dcpomatic/share/doc/` | `verify_dcpomatic` | base | `.deb` audit → `cfa4-four-formats-hosted.yml` → its log |
| GPL source of all of it | released beside the `.deb` | | | | `cfa4-VERSION-dcpomatic-DCPVERSION-source.tar.gz` in `SHA256SUMS` | `verify_dcpomatic_source`, `scripts/release/test_four_formats.py` | beside the package | `verify_dcpomatic_source` → `cfa4-four-formats-hosted.yml` → its log and `SHA256SUMS` |
| The CFA4 Qt and engine code for DCP-o-matic, and its translations | yes | yes | yes | yes | with the rest of CFA4 | `python/tests/test_qt_dcpomatic.py`, `python/tests/test_i18n_dcpomatic.py`; without the tools the items say why (D6) | base | Python tests → `ci-linux.yml` (`cfa4-full-validation`) → its log; the real-engine DCP test of `test_qt_dcpomatic.py` runs only by hand |
