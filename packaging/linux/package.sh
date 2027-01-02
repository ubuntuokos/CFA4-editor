#!/usr/bin/env bash
# CFA4 local Ubuntu 26.04 x86_64 (AMD64) packaging only.
# Outputs: .deb and .tar.gz (no AppImage, no Flatpak: owner decision 2026-12-29).
# Distribution remains blocked by the attribution/branding gate below.
# Other distributions and architectures are not CFA4 release targets.
# Usage: packaging/linux/package.sh [--skip-build] [--formats "deb tar restricted live-studio"]
#        [--without-ffmpeg] [--without-hte-worker].
# Prerequisites: cargo; for deb the pinned nfpm (nfpm.lock, scripts/release/install-nfpm.sh). Never
# auto-download tools.
# FFmpeg (ADR 0005 step 4): CFA4's own FFmpeg build from scripts/dev/build-ffmpeg.sh (VERSION:
# packaging/ffmpeg-version.env; CFA4_FFMPEG_BUILD, default /opt/cfa4/ffmpeg-VERSION) ships in every
# format: the .deb installs it into /opt/cfa4/ffmpeg-VERSION, the tarball carries it
# in lib/cfa4/ffmpeg-VERSION.
# `live-studio` (not a default format) builds cfa4-live-studio, the separate .deb with CFA4's own libobs build
# (CFA4_LIBOBS_PREFIX, default /opt/cfa4/libobs-33.0.1) and cfa4-studio-host (CFA4-LIVE-STUDIO-001 S0p).
# Together with `tar` the same content also goes into that archive, relocatable (XII.4).
# `restricted` (not a default format) builds cfa4-restricted-extras, the separate .deb with the same
# FFmpeg plus x264/x265 (`--restricted` build) in /opt/cfa4/ffmpeg-VERSION-restricted (Ubuntu
# model, docs/licensing.md §7). --without-ffmpeg is for local tests of the tarball only.
# DCP-o-matic (plan CFA4-DCPOMATIC-001 D9, DCPOM-5): the .deb carries CFA4's own pinned build of
# its command-line tools in /usr/lib/cfa4/dcpomatic (off PATH, no menu entry), built beforehand by
#   DCPOM_DIR=$CFA4_DCPOMATIC_BUILD DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic scripts/dev/build-dcpomatic.sh
# (CFA4_DCPOMATIC_BUILD, default /opt/cfa4/dcpomatic-build) and staged by stage-dcpomatic.sh, which
# also writes the exact source next to the packages. The other formats carry no DCP-o-matic.
# The Hungarian Translation Engine worker (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 N-2, base package): CFA4's MKL-free
# CTranslate2 (CFA4_CT2_BUILD, default target/ctranslate2, scripts/dev/build-ctranslate2.sh --yes) and the worker built
# from workers/hte (CFA4_HTE_WORKER, default target/hte-worker/cfa4-hte-worker), staged by stage-hte-worker.sh into
# /opt/cfa4/ctranslate2 (.deb) or lib/cfa4/ctranslate2 (tarball). --without-hte-worker is for local tests only.
set -euo pipefail
# CFA4 LICENSE/IDENTITY GATE: packaging is developer-only until the CFA4 icons,
# runtime identity and all third-party attribution have been audited.
if [[ "${CFA4_ALLOW_LOCAL_PACKAGING:-0}" != "1" ]]; then
  echo "CFA4 packaging blocked: set CFA4_ALLOW_LOCAL_PACKAGING=1 for a LOCAL TEST ONLY." >&2
  echo "No redistribution before brand/icon review and Qt6 migration." >&2
  exit 3
fi
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/linux"
APP_ID=io.github.ubuntuokos.cfa4

SKIP_BUILD=0
FORMATS="deb tar"
WITH_FFMPEG=1
WITH_HTE=1
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) SKIP_BUILD=1; shift ;;
    --formats) FORMATS="$2"; shift 2 ;;
    --without-ffmpeg) WITH_FFMPEG=0; shift ;;
    --without-hte-worker) WITH_HTE=0; shift ;;
    -h | --help) sed -n '2,28p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

read -r -a requested_formats <<< "$FORMATS"
if (( ${#requested_formats[@]} == 0 )); then
  echo "error: --formats requires one or more of: deb tar restricted live-studio" >&2
  exit 2
fi
for format in "${requested_formats[@]}"; do
  case "$format" in
    deb|tar|restricted|live-studio) ;;
    *) echo "error: unsupported CFA4 package format: $format (supported: deb tar restricted live-studio; AppImage and Flatpak are not distributed)" >&2; exit 2 ;;
  esac
  if [[ "$WITH_FFMPEG" == 0 && "$format" != tar ]]; then
    echo "error: --without-ffmpeg is for local tarball tests only; release formats ship CFA4's FFmpeg (ADR 0005)" >&2
    exit 2
  fi
  if [[ "$WITH_HTE" == 0 && "$format" != tar ]]; then
    echo "error: --without-hte-worker is for local tarball tests only; release formats ship the translation worker (HTE-001 N-2)" >&2
    exit 2
  fi
done

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "CFA4 packages only Ubuntu 26.04 Linux x86_64 (AMD64)." >&2
  exit 2
fi
. "$ROOT/scripts/ci/require-ubuntu-2604.sh"
if [[ -n "${CROSS_ARCH:-}" || -n "${CROSS_TARGET:-}" || -n "${CROSS_COMPILE:-}" || -n "${EMULATOR:-}" || -n "${CARGO_BUILD_TARGET:-}" ]]; then
  echo "Cross-compilation and CARGO_BUILD_TARGET overrides are not supported by CFA4 packaging." >&2
  exit 2
fi
ARCH=x86_64
export CFA4_MAINTAINER="${CFA4_MAINTAINER:-CFA4 contributors}"
BASENAME="cfa4-$VERSION-linux-$ARCH"

# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
FFMPEG_VERSION="$CFA4_FFMPEG_VERSION"
FFMPEG_BUILD="${CFA4_FFMPEG_BUILD:-/opt/cfa4/ffmpeg-$FFMPEG_VERSION}"
# the run-time search path the binaries must carry (apps/*/build.rs with the default prefix)
FFMPEG_RUNPATH="/opt/cfa4/ffmpeg-$FFMPEG_VERSION-restricted/lib:/opt/cfa4/ffmpeg-$FFMPEG_VERSION/lib:\$ORIGIN/../lib/cfa4/ffmpeg-$FFMPEG_VERSION/lib"
has() { case " $FORMATS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
if [[ "$WITH_FFMPEG" == 1 ]]; then
  builds=("$FFMPEG_BUILD")
  if has restricted; then builds+=("$FFMPEG_BUILD-restricted"); fi
  for build in "${builds[@]}"; do
    [ -x "$build/bin/ffmpeg" ] || { echo "error: no FFmpeg $FFMPEG_VERSION build in $build (scripts/dev/build-ffmpeg.sh$([[ "$build" == *-restricted ]] && echo ' --restricted'); CFA4_FFMPEG_BUILD moves it)" >&2; exit 1; }
  done
else
  warn "--without-ffmpeg: a local test tarball without the FFmpeg backend, not a release package"
fi

CT2_BUILD="${CFA4_CT2_BUILD:-$ROOT/target/ctranslate2}"
HTE_WORKER="${CFA4_HTE_WORKER:-$ROOT/target/hte-worker/cfa4-hte-worker}"
if [[ "$WITH_HTE" == 1 ]]; then
  [ -x "$HTE_WORKER" ] || { echo "error: no cfa4-hte-worker at $HTE_WORKER (scripts/dev/build-ctranslate2.sh --yes; cmake -S workers/hte -B target/hte-worker -DCMAKE_PREFIX_PATH=$CT2_BUILD; CFA4_HTE_WORKER moves it)" >&2; exit 1; }
else
  warn "--without-hte-worker: a local test tarball without the translation worker, not a release package"
fi

DCPOMATIC_BUILD="${CFA4_DCPOMATIC_BUILD:-/opt/cfa4/dcpomatic-build}"
if has deb && [[ ! -x "$DCPOMATIC_BUILD/prefix/bin/dcpomatic2_cli" ]]; then
  echo "error: no DCP-o-matic build in $DCPOMATIC_BUILD (DCPOM_DIR=$DCPOMATIC_BUILD DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic scripts/dev/build-dcpomatic.sh; CFA4_DCPOMATIC_BUILD moves it)" >&2
  exit 1
fi

echo "==> CFA4 $VERSION for Linux $ARCH ($FORMATS)"

if [ "$SKIP_BUILD" = 0 ]; then
  # Only the engine: the packages carry no egui editor (docs/plans/CFA4-QT6-FINISH-001.md Q4.3).
  # speech-download: the user downloads the speech models (Whisper, Silero VAD) after accepting their
  # licence; they are never bundled and run in the AI worker of CFA4-AI_modules (AI-MOVE phase 4).
  # face: YuNet face detection for Auto Reframe (Quick Clip F2); its model is downloaded the same way.
  # neural-voices: Kokoro TTS in the Qt `cfa4-cli serve` engine; models stay user-downloaded (R4.7).
  features=cfa4-cli/gstreamer,cfa4-cli/speech-download,cfa4-cli/face,cfa4-cli/neural-voices
  if [[ "$WITH_FFMPEG" == 1 ]]; then
    features+=,cfa4-cli/ffmpeg
    # Link against the build, but keep the canonical /opt/cfa4 run-time path (no CFA4_FFMPEG_PREFIX).
    (cd "$ROOT" && env -u CFA4_FFMPEG_PREFIX PKG_CONFIG_PATH="$FFMPEG_BUILD/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}" \
      cargo build --release --locked -p cfa4-cli --features "$features")
  else
    (cd "$ROOT" && cargo build --release --locked -p cfa4-cli --features "$features")
  fi
  # the live studio's host process (cfa4-live-studio package; the engine looks for it next to cfa4-cli)
  if has live-studio; then
    (cd "$ROOT" && cargo build --release --locked -p cfa4-studio-host)
  fi
  # the root helper of the Settings root page (ADR-0018)
  (cd "$ROOT" && cargo build --release --locked -p cfa4-system-helper)
  # the idempotent PostgreSQL cluster setup the helper's postgresql component and the postinst run (CFA4-DATA-PG-001 PG-V3)
  (cd "$ROOT" && cargo build --release --locked -p cfa4-store --bin cfa4-db-setup)
  # the sandboxed downloader of the speech models and voices (docs/transcripts.md; gaps.md G19)
  (cd "$ROOT" && cargo build --release --locked -p cfa4-fetch)
  # the sandboxed process that talks to local AI servers (CFA4-AG-UI-INTEGRATION-001 F5)
  (cd "$ROOT" && cargo build --release --locked -p cfa4-provider-host-bin)
fi
BIN="$CARGO_TARGET_DIR/release"
WORK="$CARGO_TARGET_DIR/linux-package"
STAGE="$WORK/root"
rm -rf "$WORK"
if [[ "$WITH_FFMPEG" == 1 ]]; then
  runpath="$(readelf -d "$BIN/cfa4-cli" | sed -n 's/.*(RUNPATH).*\[\(.*\)\]/\1/p')"
  if [[ "$runpath" != *"$FFMPEG_RUNPATH"* ]]; then
    echo "error: $BIN/cfa4-cli has RUNPATH '$runpath', expected '$FFMPEG_RUNPATH' (built without the ffmpeg feature, or with CFA4_FFMPEG_PREFIX?)" >&2
    exit 1
  fi
fi

# ---- stage an FHS tree (shared by every format) -------------------------------------------------
install -Dm755 "$BIN/cfa4-cli" "$STAGE/usr/bin/cfa4-cli"
strip "$STAGE/usr/bin/cfa4-cli" 2>/dev/null || true
# next to cfa4-cli, where the engine looks for it: the only program that downloads a model (G19)
install -Dm755 "$BIN/cfa4-fetch" "$STAGE/usr/bin/cfa4-fetch"
strip "$STAGE/usr/bin/cfa4-fetch" 2>/dev/null || true
# next to cfa4-cli, where the engine looks for it: the only program that talks to a local AI server
install -Dm755 "$BIN/cfa4-provider-host" "$STAGE/usr/bin/cfa4-provider-host"
strip "$STAGE/usr/bin/cfa4-provider-host" 2>/dev/null || true
# The Qt 6 GUI (ADR F8 phase 7): its Python package and the cfa4-qt launcher. In the .deb and the
# tarball PySide6 comes from Ubuntu's archive (python3-pyside6.*, LGPL-3.0). The top-level i18n/
# catalogs (with their attribution sidecars) go with it, so an installed GUI translates as a
# checkout does.
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4-qt"
# No package starts egui by any path (owner decisions 2026-11-12 and 2026-11-14; Q4.3): the familiar
# `cfa4` command is a copy of the Qt GUI's launcher (a file, not a link: the tarball audit takes no
# links), so it starts the Qt GUI too.
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4"
QT_PY="$STAGE/usr/lib/cfa4/python"
mkdir -p "$QT_PY"
cp -R "$ROOT/python/cfa4_qt" "$QT_PY/"
# The skill manager (CFA4-SKILLS-PLAN-001 chapter 16, D55/D56): the entry point the engine runs, its audit
# library, policy, schemas and the pinned scanner installer (the scanner itself only on the user's request).
bash "$HERE/stage-skillqa.sh" "$ROOT" "$STAGE/usr"
find "$QT_PY" -name __pycache__ -type d -prune -exec rm -rf {} +
mkdir -p "$QT_PY/cfa4_qt/i18n"
cp "$ROOT"/i18n/*.tsv "$ROOT"/i18n/*.tsv.attribution "$QT_PY/cfa4_qt/i18n/"
# the About window's credits (python/cfa4_qt/credits.py reads them from here)
mkdir -p "$QT_PY/cfa4_qt/credits"
cp "$ROOT/contributors/contributors.json" "$ROOT/contributors/people.toml" "$QT_PY/cfa4_qt/credits/"
# CFA4's FFmpeg (ADR 0005 step 4). Relocatable formats: the libraries with the third-party ones they
# load, beside the binaries ($ORIGIN RUNPATH). The .deb: /opt/cfa4/ffmpeg-VERSION, its dependencies
# from Ubuntu's archive as Depends.
FFMPEG_DEB="$WORK/deb-ffmpeg"
if [[ "$WITH_FFMPEG" == 1 ]]; then
  bash "$HERE/stage-ffmpeg.sh" --build "$FFMPEG_BUILD" --bundle --dest "$STAGE/usr/lib/cfa4/ffmpeg-$FFMPEG_VERSION"
  if has deb; then
    bash "$HERE/stage-ffmpeg.sh" --build "$FFMPEG_BUILD" --dest "$FFMPEG_DEB/opt/cfa4/ffmpeg-$FFMPEG_VERSION" \
      --depends-out "$WORK/ffmpeg-depends.txt"
  fi
fi
# CFA4's translation worker with its MKL-free CTranslate2 (HTE-001 N-2): in every format, one tree, found by
# the worker's $ORIGIN/../lib run-time path. The .deb installs it in /opt/cfa4/ctranslate2, the tarball in lib/cfa4/ctranslate2.
HTE_TREE="$WORK/hte-worker"
if [[ "$WITH_HTE" == 1 ]]; then
  bash "$HERE/stage-hte-worker.sh" --ct2 "$CT2_BUILD" --worker "$HTE_WORKER" --dest "$HTE_TREE" --depends-out "$WORK/hte-depends.txt"
else
  : >"$WORK/hte-depends.txt"
fi
# CFA4's DCP-o-matic, only in the .deb (D9): a tree of its own, like the .deb's FFmpeg.
DCPOM_DEB="$WORK/deb-dcpomatic"
if has deb; then
  DCPOMATIC_VERSION="$(bash "$HERE/dcpomatic-version.sh")"
  bash "$HERE/stage-dcpomatic.sh" --build "$DCPOMATIC_BUILD" --dest "$DCPOM_DEB/usr/lib/cfa4/dcpomatic" \
    --depends-out "$WORK/dcpomatic-depends.txt" --source-out "$DIST/cfa4-$VERSION-dcpomatic-$DCPOMATIC_VERSION-source.tar.gz"
fi
# the launcher entries, the software-centre metadata and the polkit prompt speak every finished language: their
# translations come from the i18n/ catalogs (R5.8; CFA4-FFMPEG-9.1-001 R15)
python3 "$HERE/l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
# credits files open in the Qt GUI's Credits workspace, which has its own menu entry
# (cfa4-qt --credits; CFA4-TITLE-CREDITS-001 1.1 §19.4 C23a);
# its translations come from the i18n/ catalogs (R5.8; CFA4-TITLE-CREDITS-001 1.1 §18 C25c)
python3 "$HERE/l10n_entries.py" desktop --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.credits.desktop" "$STAGE/usr/share/applications/$APP_ID.credits.desktop"
# Quick Clip (CREATIVE-001 0.4 F1): the quick mode's own menu entry (the same cfa4-qt, --quick-clip)
python3 "$HERE/l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.quickclip.desktop" "$STAGE/usr/share/applications/$APP_ID.quickclip.desktop"
# the credits types' comments are translated from the catalogs too (C25c)
python3 "$HERE/l10n_entries.py" mime --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.mime.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
mkdir -p "$STAGE/usr/share/metainfo"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@DATE@/$CFA4_BUILD_DATE/g" \
  "$HERE/$APP_ID.metainfo.xml.in" >"$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
python3 "$HERE/l10n_entries.py" metainfo --i18n "$ROOT/i18n" \
  "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml" "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
# the mpv playback shaders (projection-time corrections, not editor effects; CFA4-SHADERS-001 Z1):
# shipped for mpv --glsl-shader / libplacebo, with their README
install -d "$STAGE/usr/share/cfa4/mpv-shaders"
install -m644 "$ROOT"/packaging/mpv-shaders/*.glsl "$ROOT/packaging/mpv-shaders/README.md" "$STAGE/usr/share/cfa4/mpv-shaders/"
# the built-in control-surface profiles, one file each, the same files the engine embeds (F2-B2, D-9)
install -d "$STAGE/usr/share/cfa4/control-surfaces"
install -m644 "$ROOT"/crates/engine/profiles/*.json "$STAGE/usr/share/cfa4/control-surfaces/"
# the bundled CC0 brush presets with their attribution sidecars (CFA4-IMAGE-INTELLIGENCE-001 K2.3)
install -d "$STAGE/usr/share/cfa4/brushes"
cp -R "$ROOT/assets/brushes/." "$STAGE/usr/share/cfa4/brushes/"
mkdir -p "$STAGE/usr/share/icons"
cp -R "$ROOT/assets/cfa4/hicolor" "$STAGE/usr/share/icons/"
# the credits entry's own icon (F10-C23a), GPL, not part of the logo
cp -R "$ROOT/assets/credits/hicolor" "$STAGE/usr/share/icons/"
mkdir -p "$STAGE/usr/share/doc/cfa4"
copy_docs "$STAGE/usr/share/doc/cfa4"
# Debian-style copyright summary (the full texts sit next to it).
install -Dm644 "$HERE/copyright" "$STAGE/usr/share/doc/cfa4/copyright"
install -Dm644 "$HERE/70-cfa4-surfaces.rules" "$STAGE/usr/lib/udev/rules.d/70-cfa4-surfaces.rules"
# the adapter decks' rules are generated from the catalogue; a test compares this copy (AC-12 T1)
install -Dm644 "$HERE/71-cfa4-deck-adapters.rules" "$STAGE/usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules"
# the root helper and its polkit action (ADR-0018): pkexec runs only this program, with a password
install -Dm755 "$BIN/cfa4-system-helper" "$STAGE/usr/libexec/cfa4/cfa4-system-helper"
strip "$STAGE/usr/libexec/cfa4/cfa4-system-helper" 2>/dev/null || true
install -Dm755 "$BIN/cfa4-db-setup" "$STAGE/usr/libexec/cfa4/cfa4-db-setup"
strip "$STAGE/usr/libexec/cfa4/cfa4-db-setup" 2>/dev/null || true
python3 "$HERE/l10n_entries.py" policy --i18n "$ROOT/i18n" \
  "$HERE/org.cfa4.system-helper.policy" "$STAGE/usr/share/polkit-1/actions/org.cfa4.system-helper.policy"
bash "$ROOT/scripts/ci/check-package-docs.sh" "$STAGE/usr/share/doc/cfa4"

if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.credits.desktop"
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.quickclip.desktop"
fi
if command -v appstreamcli >/dev/null; then
  appstreamcli validate --no-net --explain "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
fi

# CFA4-LIVE-STUDIO-001 XII.4 (S0p): the tarball carries the same live-studio content as the
# cfa4-live-studio .deb, relocatable (libobs and the host under usr/lib/cfa4 and usr/bin, $ORIGIN RUNPATH,
# the Ubuntu libraries it loads are the host's: usr/share/doc/cfa4-live-studio/DEPENDS.txt). Only on request:
# --formats "tar live-studio". The .deb keeps its own /opt/cfa4 tree (below).
LIVE_BUNDLE="$WORK/live-bundle"
if has live-studio && has tar; then
  [[ "$WITH_FFMPEG" == 1 ]] || { echo "error: the live-studio bundle runs on CFA4's FFmpeg; drop --without-ffmpeg" >&2; exit 2; }
  LIBOBS_BUILD="${CFA4_LIBOBS_PREFIX:-/opt/cfa4/libobs-33.0.1}"
  bash "$HERE/stage-libobs.sh" --build "$LIBOBS_BUILD" --dest "$LIVE_BUNDLE" --bundle --ffmpeg-name "ffmpeg-$FFMPEG_VERSION" \
    --depends-out "$WORK/live-bundle-depends.txt"
  install -Dm755 "$BIN/cfa4-studio-host" "$LIVE_BUNDLE/usr/bin/cfa4-studio-host"
  strip "$LIVE_BUNDLE/usr/bin/cfa4-studio-host" 2>/dev/null || true
  install -Dm644 "$WORK/live-bundle-depends.txt" "$LIVE_BUNDLE/usr/share/doc/cfa4-live-studio/DEPENDS.txt"
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --tree "$LIVE_BUNDLE"
fi

# ---- .tar.gz ------------------------------------------------------------------------------------
if has tar; then
  mkdir -p "$WORK/tar"
  cp -R "$STAGE/usr" "$WORK/tar/$BASENAME"
  if [[ -d "$HTE_TREE" ]]; then
    mkdir -p "$WORK/tar/$BASENAME/lib/cfa4"
    cp -R "$HTE_TREE/opt/cfa4/ctranslate2" "$WORK/tar/$BASENAME/lib/cfa4/ctranslate2"
    # the tarball audit takes no links: the SONAME link becomes the file itself (the versioned name goes)
    while IFS= read -r -d '' link; do
      target="$(readlink -f "$link")"
      rm -- "$link"
      mv -- "$target" "$link"
    done < <(find "$WORK/tar/$BASENAME/lib/cfa4/ctranslate2" -type l -print0)
    cp -R "$HTE_TREE/usr/share/doc/cfa4/ctranslate2" "$WORK/tar/$BASENAME/share/doc/cfa4/ctranslate2"
    # the Ubuntu libraries the worker loads are the host's (no bundling)
    install -Dm644 "$WORK/hte-depends.txt" "$WORK/tar/$BASENAME/share/doc/cfa4/ctranslate2/DEPENDS.txt"
  fi
  [[ -d "$LIVE_BUNDLE" ]] && cp -R "$LIVE_BUNDLE/usr/." "$WORK/tar/$BASENAME/"
  install -m755 "$HERE/install.sh" "$WORK/tar/$BASENAME/install.sh"
  tar -C "$WORK/tar" -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
  echo "wrote $DIST/$BASENAME.tar.gz"
fi

# D10 / EX-060 (CFA4-LIVE-STUDIO-001 XII.5): no JPEG XS in any package. Every staged tree is checked
# before it is packed.
stage_trees=()
for tree in "$STAGE" "$FFMPEG_DEB" "$DCPOM_DEB" "$HTE_TREE"; do
  # the FFmpeg and DCP-o-matic trees do not exist in a --without-ffmpeg test tarball
  [[ -d "$tree" ]] && stage_trees+=(--tree "$tree")
done
python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" "${stage_trees[@]}"
# CFA4's own FFmpeg lists no JPEG XS codec (XII.5 point 2; the build enables no such library)
if [[ "$WITH_FFMPEG" == 1 && -x "$FFMPEG_BUILD/bin/ffmpeg" ]]; then
  LD_LIBRARY_PATH="$FFMPEG_BUILD/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$FFMPEG_BUILD/bin/ffmpeg" -hide_banner -codecs 2>&1 \
    | python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --codecs -
fi

# ---- .deb ----------------------------------------------------------------------------------------
if has deb; then
  export VERSION
  # nfpm.yaml pins arch=amd64; only VERSION is read from the environment. The FFmpeg libraries'
  # Ubuntu packages, with those of the DCP-o-matic tools, replace the @FFMPEG_DEPENDS@ line. Only
  # the pinned nfpm runs (check-nfpm.sh).
  sort -u "$WORK/ffmpeg-depends.txt" "$WORK/dcpomatic-depends.txt" "$WORK/hte-depends.txt" >"$WORK/deb-depends.txt"
  bash "$HERE/nfpm-package.sh" "$HERE/nfpm.yaml" "$WORK/deb-depends.txt" "$DIST/$BASENAME.deb" \
    STAGE="$STAGE" FFMPEG_DEB="$FFMPEG_DEB" DCPOM_DEB="$DCPOM_DEB" HTE_DEB="$HTE_TREE"
  # the finished package's file list, as users receive it (XII.5)
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --deb "$DIST/$BASENAME.deb"
fi

# ---- cfa4-restricted-extras .deb (only on request: --formats "... restricted") ---------------------
if has restricted; then
  bash "$HERE/check-nfpm.sh" >/dev/null
  RESTRICTED="$WORK/restricted"
  # A build with --enable-libvvenc (VVC-07f) also needs the pinned VVenC prefix (CFA4_VVENC_BUILD,
  # default /opt/cfa4/vvenc): its library goes next to the FFmpeg libraries, with licence and commit.
  bash "$HERE/stage-ffmpeg.sh" --restricted --build "$FFMPEG_BUILD-restricted" \
    --dest "$RESTRICTED/opt/cfa4/ffmpeg-$FFMPEG_VERSION-restricted" --depends-out "$WORK/restricted-depends.txt"
  # The H.266/VVC decoder helper (VVdeC; ADR 0013, VVC-07): /opt/cfa4/vvc, found by CFA4 without
  # any setting. Its build: scripts/dev/vvc-decoder.py build (CFA4_VVC_BUILD moves it).
  bash "$HERE/stage-vvc.sh" --build "${CFA4_VVC_BUILD:-$ROOT/target/vvc-decoder}" --dest "$RESTRICTED"
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --tree "$RESTRICTED"
  # The SBOM of this package (CFA4-SECURITY-001 C6): FFmpeg from its pinned source hash and commit,
  # x264/x265, VVdeC and the SHA-256 of every shipped file. Without it the package stays outside
  # the supply-chain record, so a missing x264/x265 or file stops the build.
  PYTHONPATH="$ROOT/python" python3 -m cfa4_devtools.sbom_restricted "$RESTRICTED" --version "$VERSION" \
    --ffmpeg-env "$ROOT/packaging/ffmpeg-version.env" --depends "$WORK/restricted-depends.txt" \
    -o "$RESTRICTED/usr/share/doc/cfa4-restricted-extras/cfa4-restricted-extras.cdx.json"
  # Exactly this cfa4: the extras replace its FFmpeg libraries through the binaries' RUNPATH.
  # nfpm's semver schema writes 0.2.0-rc.1 as 0.2.0~rc.1, release 1.
  deb_version="${VERSION/-/\~}-1"
  export VERSION
  bash "$HERE/nfpm-package.sh" "$HERE/nfpm-restricted.yaml" "$WORK/restricted-depends.txt" \
    "$DIST/cfa4-restricted-extras-$VERSION-linux-$ARCH.deb" RESTRICTED="$RESTRICTED" CFA4_DEB_VERSION="$deb_version"
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --deb "$DIST/cfa4-restricted-extras-$VERSION-linux-$ARCH.deb"
fi

# ---- cfa4-live-studio .deb (only on request: --formats "... live-studio"; CFA4-LIVE-STUDIO-001 S0p) ----
if has live-studio; then
  bash "$HERE/check-nfpm.sh" >/dev/null
  LIVE="$WORK/live-studio"
  # CFA4's own libobs build (scripts/dev/build-libobs-33.0.1.sh); its prefix name is its install path
  LIBOBS_BUILD="${CFA4_LIBOBS_PREFIX:-/opt/cfa4/libobs-33.0.1}"
  bash "$HERE/stage-libobs.sh" --build "$LIBOBS_BUILD" --dest "$LIVE" --depends-out "$WORK/live-depends.txt"
  install -Dm755 "$BIN/cfa4-studio-host" "$LIVE/usr/bin/cfa4-studio-host"
  strip "$LIVE/usr/bin/cfa4-studio-host" 2>/dev/null || true
  # D10 / EX-060 (XII.5): the staged live-studio tree has no JPEG XS file before it is packed ...
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --tree "$LIVE"
  # Exactly this cfa4 (the host speaks its engine's protocol); nfpm's semver schema writes 0.2.0-rc.1 as 0.2.0~rc.1.
  deb_version="${VERSION/-/\~}-1"
  export VERSION
  bash "$HERE/nfpm-package.sh" "$HERE/nfpm-live-studio.yaml" "$WORK/live-depends.txt" \
    "$DIST/cfa4-live-studio-$VERSION-linux-$ARCH.deb" LIVE="$LIVE" LIBOBS_NAME="$(basename "$LIBOBS_BUILD")" CFA4_DEB_VERSION="$deb_version"
  # ... and neither has the finished .deb
  python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --deb "$DIST/cfa4-live-studio-$VERSION-linux-$ARCH.deb"
fi

"$STAGE/usr/bin/cfa4-cli" --version
# AC-12 (plan CFA4-HW-CONTROL-SURFACES-001, 13.8.1): the adapter child process of the Controllers page
# starts from this binary; --probe lists HID devices without opening them (an empty list is fine)
# (a CI container without the kernel's HID subsystem fails to enumerate: CFA4_PACKAGE_SKIP_HID_PROBE=1 skips only this probe)
if [[ "${CFA4_PACKAGE_SKIP_HID_PROBE:-0}" != 1 ]]; then
  "$STAGE/usr/bin/cfa4-cli" surfaces --adapter mirabox-family --probe >/dev/null
fi
if [[ "$WITH_FFMPEG" == 1 ]]; then
  # The staged binaries must start on the bundled FFmpeg alone (no /opt/cfa4 needed) and report it.
  # the engine is the packages' only native program (Q4.3)
  if env -u LD_LIBRARY_PATH ldd "$STAGE/usr/bin/cfa4-cli" | grep -q 'not found'; then
    env -u LD_LIBRARY_PATH ldd "$STAGE/usr/bin/cfa4-cli" | grep 'not found' >&2
    echo "error: the staged cfa4-cli misses libraries" >&2
    exit 1
  fi
  backends="$(env -u LD_LIBRARY_PATH "$STAGE/usr/bin/cfa4-cli" media-backends --data-dir "$WORK/data")"
  python3 -c '
import json, sys
def walk(v):
    if isinstance(v, dict):
        yield v
        for x in v.values(): yield from walk(x)
    elif isinstance(v, list):
        for x in v: yield from walk(x)
ff = [d for d in walk(json.loads(sys.argv[1])) if d.get("id") == "ffmpeg" and "version" in d]
assert ff and ff[0].get("available") and sys.argv[2] in str(ff[0]["version"]), ff
' "$backends" "$FFMPEG_VERSION" || { echo "error: the staged cfa4-cli does not report FFmpeg $FFMPEG_VERSION as available" >&2; exit 1; }
fi
# -P: the staged package, never a checkout's python/ that the caller's directory would put first
PYTHONPATH="$QT_PY" python3 -P -c 'import cfa4_qt.i18n as i; assert i.CATALOG_DIR == i.PACKAGED_CATALOGS; miss = [c for c in i.LANGUAGES if c != "en" and not ((i.CATALOG_DIR / f"{c}.tsv").is_file() and (i.CATALOG_DIR / f"{c}.tsv.attribution").is_file())]; assert not miss, miss' \
  || { echo "error: the staged Qt GUI lacks a catalog or its attribution for a language code (Q6.3)" >&2; exit 1; }
# every Stream Copy panel text is translated in each finished language of the package (SCE-001 P7c.3)
PYTHONPATH="$QT_PY" python3 -P "$HERE/check_stream_copy_i18n.py" \
  || { echo "error: the staged Qt GUI lacks a translated Stream Copy panel text (SCE-001 P7c.3)" >&2; exit 1; }
# the design system imports without Qt (CFA4-DESIGN-SYSTEM-001 DS4)
PYTHONPATH="$QT_PY" python3 -P -c 'import cfa4_qt.design.tokens, cfa4_qt.design.qss, cfa4_qt.design.content, cfa4_qt.design.contrast as c; assert c.ratio("#000000", "#ffffff") > 20' \
  || { echo "error: the staged Qt GUI lacks a working cfa4_qt/design/" >&2; exit 1; }
PYTHONPATH="$QT_PY" python3 -P -c 'import cfa4_qt.credits as c; assert c.CREDITS_DIR.name == "credits" and c.load().contributors' \
  || { echo "error: the staged Qt GUI does not find its credits" >&2; exit 1; }
echo "==> done"
ls -lh "$DIST"
