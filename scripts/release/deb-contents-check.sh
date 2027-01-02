#!/usr/bin/env bash
# CI check (#220): build a real .deb with the pinned nfpm from the real packaging/linux/nfpm.yaml
# and the repository's real licence, attribution, desktop and Qt GUI files, then audit its
# contents with verify_cfa4_packages.verify_deb (dpkg-deb). Only the binaries, the FFmpeg
# libraries, the DCP-o-matic tree and the crate notices are stand-ins: building them needs the
# release toolchain and the FFmpeg and DCP-o-matic builds, which the self-hosted four-formats job has (it audits the real ones too).
#   deb-contents-check.sh [--keep DIR]    keep the staged tree and the .deb in DIR
# Needs: the pinned nfpm (scripts/release/install-nfpm.sh), dpkg-deb, python3.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
keep=""
while [ $# -gt 0 ]; do
  case "$1" in
    --keep) keep="$2"; shift 2 ;;
    -h | --help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
work="${keep:-$(mktemp -d)}"
if [[ -z "$keep" ]]; then trap 'rm -rf "$work"' EXIT; fi
mkdir -p "$work"
work="$(cd "$work" && pwd)"
export DIST="$work/dist" CARGO_TARGET_DIR="$work/target"
# shellcheck source=../../packaging/env.sh
. "$ROOT/packaging/env.sh"
HERE="$ROOT/packaging/linux"
APP_ID=io.github.ubuntuokos.cfa4
STAGE="$work/root"
FFMPEG_DEB="$work/deb-ffmpeg"
DCPOM_DEB="$work/deb-dcpomatic"
HTE_DEB="$work/deb-hte"
rm -rf "$STAGE" "$FFMPEG_DEB" "$DCPOM_DEB" "$HTE_DEB"

# stand-in for what needs the release build (bin/cfa4 is the Qt GUI's launcher, staged below)
install -d "$STAGE/usr/bin"
printf '#!/bin/sh\necho "cfa4-cli %s (deb-contents-check stand-in)"\n' "$VERSION" >"$STAGE/usr/bin/cfa4-cli"
chmod 755 "$STAGE/usr/bin/cfa4-cli"
# stand-in for the sandboxed model downloader (gaps.md G19)
printf '#!/bin/sh\necho "cfa4-fetch (deb-contents-check stand-in)"\n' >"$STAGE/usr/bin/cfa4-fetch"
chmod 755 "$STAGE/usr/bin/cfa4-fetch"
printf '#!/bin/sh\necho "cfa4-provider-host (deb-contents-check stand-in)"\n' >"$STAGE/usr/bin/cfa4-provider-host"
chmod 755 "$STAGE/usr/bin/cfa4-provider-host"
# stand-in for the root helper of the Settings root page (ADR-0018)
install -d "$STAGE/usr/libexec/cfa4"
printf '#!/bin/sh\necho "cfa4-system-helper (deb-contents-check stand-in)"\n' >"$STAGE/usr/libexec/cfa4/cfa4-system-helper"
chmod 755 "$STAGE/usr/libexec/cfa4/cfa4-system-helper"
# stand-in for the PostgreSQL cluster setup (CFA4-DATA-PG-001 PG-V3)
printf '#!/bin/sh\necho "cfa4-db-setup (deb-contents-check stand-in)"\n' >"$STAGE/usr/libexec/cfa4/cfa4-db-setup"
chmod 755 "$STAGE/usr/libexec/cfa4/cfa4-db-setup"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
ffmpeg="$FFMPEG_DEB/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION"
install -d "$ffmpeg/lib" "$ffmpeg/share/doc/ffmpeg"
for lib in libavcodec.so.62 libavformat.so.62 libavutil.so.60; do echo stand-in >"$ffmpeg/lib/$lib"; done
ln -s libavcodec.so.62 "$ffmpeg/lib/libavcodec.so"
for doc in BUILDINFO COPYING.GPLv3 LICENSE.md AMF-LICENSE.txt; do echo "FFmpeg $CFA4_FFMPEG_VERSION $doc (stand-in)" >"$ffmpeg/share/doc/ffmpeg/$doc"; done
printf 'CFA4 - third-party licence notices (deb-contents-check stand-in)\n' >"$work/THIRD-PARTY-LICENSES.txt"
printf '{"bomFormat": "CycloneDX", "specVersion": "1.6"}\n' >"$work/cfa4.cdx.json"
printf 'libzstd1\n' >"$work/ffmpeg-depends.txt"
# stand-in for CFA4's DCP-o-matic (stage-dcpomatic.sh layout: bin/, links to it, lib/, share/)
dcpom="$DCPOM_DEB/usr/lib/cfa4/dcpomatic"
install -d "$dcpom/bin" "$dcpom/lib" "$dcpom/share/libdcp/tags" "$dcpom/share/dcpomatic2"
for tool in dcpomatic2_create dcpomatic2_cli dcpomatic2_kdm_cli dcpomatic2_openssl; do
  printf '#!/bin/sh\necho "%s (deb-contents-check stand-in)"\n' "$tool" >"$dcpom/bin/$tool"
  chmod 755 "$dcpom/bin/$tool"
  ln -s "bin/$tool" "$dcpom/$tool"
done
echo stand-in >"$dcpom/lib/libdcp-1.0.so"
echo stand-in >"$dcpom/share/libdcp/tags/language"
echo stand-in >"$dcpom/share/dcpomatic2/LiberationSans-Regular.ttf"
for name in dcpomatic libdcp asdcplib openssl; do
  install -d "$dcpom/share/doc/$name"
  echo "$name licence (stand-in)" >"$dcpom/share/doc/$name/COPYING"
done
echo "DCP-o-matic BUILDINFO (stand-in)" >"$dcpom/share/doc/BUILDINFO"
printf 'libxmlsec1t64\n' >>"$work/ffmpeg-depends.txt"
# stand-in for the translation worker (stage-hte-worker.sh layout, HTE-001 N-2)
install -d "$HTE_DEB/opt/cfa4/ctranslate2/bin" "$HTE_DEB/opt/cfa4/ctranslate2/lib" "$HTE_DEB/usr/share/doc/cfa4/ctranslate2"
printf '#!/bin/sh\necho "cfa4-hte-worker (deb-contents-check stand-in)"\n' >"$HTE_DEB/opt/cfa4/ctranslate2/bin/cfa4-hte-worker"
chmod 755 "$HTE_DEB/opt/cfa4/ctranslate2/bin/cfa4-hte-worker"
echo stand-in >"$HTE_DEB/opt/cfa4/ctranslate2/lib/libctranslate2.so.4.9.2"
ln -s libctranslate2.so.4.9.2 "$HTE_DEB/opt/cfa4/ctranslate2/lib/libctranslate2.so.4"
for doc in BUILDINFO CTranslate2.LICENSE SOURCE-PINS.env; do echo "$doc (stand-in)" >"$HTE_DEB/usr/share/doc/cfa4/ctranslate2/$doc"; done
printf 'libsentencepiece0\nlibopenblas0\nlibgomp1\n' >"$work/hte-depends.txt"
cat "$work/hte-depends.txt" >>"$work/ffmpeg-depends.txt"

# the real files, staged as package.sh stages them
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4-qt"
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4"
install -d "$STAGE/usr/lib/cfa4/python"
cp -R "$ROOT/python/cfa4_qt" "$STAGE/usr/lib/cfa4/python/"
# the translation catalogs, as package.sh copies them (AC-12: verify_deb now requires them)
mkdir -p "$STAGE/usr/lib/cfa4/python/cfa4_qt/i18n"
cp "$ROOT"/i18n/*.tsv "$ROOT"/i18n/*.tsv.attribution "$STAGE/usr/lib/cfa4/python/cfa4_qt/i18n/"
find "$STAGE/usr/lib/cfa4/python" -name __pycache__ -type d -prune -exec rm -rf {} +
# the skill-QA entry point and the scanner installer, as package.sh stages them (SKILLEVALUATOR-001 PK-1..PK-3)
bash "$HERE/stage-skillqa.sh" "$ROOT" "$STAGE/usr"
python3 "$HERE/l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
# the credits entry, as package.sh stages it (C25c, C25d: verify_deb requires it)
python3 "$HERE/l10n_entries.py" desktop --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.credits.desktop" "$STAGE/usr/share/applications/$APP_ID.credits.desktop"
# the credits types' comments are translated from the catalogs too (C25c)
python3 "$HERE/l10n_entries.py" mime --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.mime.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
install -d "$STAGE/usr/share/metainfo" "$STAGE/usr/share/icons" "$STAGE/usr/share/doc/cfa4"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@DATE@/$CFA4_BUILD_DATE/g" \
  "$HERE/$APP_ID.metainfo.xml.in" >"$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
python3 "$HERE/l10n_entries.py" metainfo --i18n "$ROOT/i18n" \
  "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml" "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
install -d "$STAGE/usr/share/cfa4/control-surfaces"
install -m644 "$ROOT"/crates/engine/profiles/*.json "$STAGE/usr/share/cfa4/control-surfaces/"
install -d "$STAGE/usr/share/cfa4/brushes"
cp -R "$ROOT/assets/brushes/." "$STAGE/usr/share/cfa4/brushes/"
for f in "$ROOT"/crates/engine/profiles/*.json; do
  cmp -s "$f" "$STAGE/usr/share/cfa4/control-surfaces/$(basename "$f")" || { echo "profile $(basename "$f") differs from its source" >&2; exit 1; }
  [ "$(stat -c %a "$STAGE/usr/share/cfa4/control-surfaces/$(basename "$f")")" = 644 ] || { echo "profile $(basename "$f") is not mode 0644" >&2; exit 1; }
done
cp -R "$ROOT/assets/cfa4/hicolor" "$STAGE/usr/share/icons/"
cp -R "$ROOT/assets/credits/hicolor" "$STAGE/usr/share/icons/"
CFA4_THIRD_PARTY_LICENSES_FILE="$work/THIRD-PARTY-LICENSES.txt" CFA4_SBOM_FILE="$work/cfa4.cdx.json" \
  copy_docs "$STAGE/usr/share/doc/cfa4"
install -Dm644 "$HERE/copyright" "$STAGE/usr/share/doc/cfa4/copyright"
install -Dm644 "$HERE/70-cfa4-surfaces.rules" "$STAGE/usr/lib/udev/rules.d/70-cfa4-surfaces.rules"
# the adapter decks' rules are generated from the catalogue; a test compares this copy (AC-12 T1)
install -Dm644 "$HERE/71-cfa4-deck-adapters.rules" "$STAGE/usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules"
# AC-12 T2/T3: both rule files are staged mode 0644, and their syntax is valid where udevadm exists
for rule in 70-cfa4-surfaces.rules 71-cfa4-deck-adapters.rules; do
  [ "$(stat -c %a "$STAGE/usr/lib/udev/rules.d/$rule")" = 644 ] || { echo "udev rule $rule is not mode 0644" >&2; exit 1; }
done
if command -v udevadm >/dev/null 2>&1 && udevadm verify --help >/dev/null 2>&1; then
  udevadm verify "$STAGE/usr/lib/udev/rules.d/70-cfa4-surfaces.rules" "$STAGE/usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules"
fi
python3 "$HERE/l10n_entries.py" policy --i18n "$ROOT/i18n" \
  "$HERE/org.cfa4.system-helper.policy" "$STAGE/usr/share/polkit-1/actions/org.cfa4.system-helper.policy"
bash "$ROOT/scripts/ci/check-package-docs.sh" "$STAGE/usr/share/doc/cfa4"

deb="$DIST/cfa4-$VERSION-linux-x86_64.deb"
rm -f "$deb"
export CFA4_MAINTAINER="${CFA4_MAINTAINER:-CFA4 contributors}"
bash "$HERE/nfpm-package.sh" "$HERE/nfpm.yaml" "$work/ffmpeg-depends.txt" "$deb" \
  STAGE="$STAGE" FFMPEG_DEB="$FFMPEG_DEB" DCPOM_DEB="$DCPOM_DEB" HTE_DEB="$HTE_DEB"
python3 -I -c '
import sys
sys.path.insert(0, sys.argv[3])
import verify_cfa4_packages as audit
from pathlib import Path
try:
    audit.verify_deb(Path(sys.argv[1]), sys.argv[2])
except audit.AuditError as exc:
    sys.exit(f"FAIL .deb contents: {exc}")
' "$deb" "$VERSION" "$ROOT/scripts/release"
depends="$(dpkg-deb --field "$deb" Depends)"
grep -q 'libzstd1' <<<"$depends" || { echo "error: the FFmpeg Depends line was not filled in: $depends" >&2; exit 1; }
grep -q 'libxmlsec1t64' <<<"$depends" || { echo "error: the DCP-o-matic Depends were not filled in: $depends" >&2; exit 1; }
# D9: the tool links survive nfpm and point into bin/
contents="$(dpkg-deb --contents "$deb")"
grep -q '\./usr/lib/cfa4/dcpomatic/dcpomatic2_cli -> bin/dcpomatic2_cli$' <<<"$contents" \
  || { echo "error: the .deb lacks the dcpomatic2_cli link into bin/" >&2; exit 1; }
if grep -q '@FFMPEG_DEPENDS@\|\${' <<<"$(dpkg-deb --info "$deb")"; then
  echo "error: an unsubstituted template placeholder reached the .deb control file" >&2; exit 1
fi
dpkg-deb --info "$deb" | sed -n '1,12p'
echo "PASS: real nfpm $(sed -n 's/^CFA4_NFPM_VERSION=//p' "$HERE/nfpm.lock") .deb with the licence/attribution files: $deb"
