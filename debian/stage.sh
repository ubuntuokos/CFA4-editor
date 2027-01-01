#!/usr/bin/env bash
# Stage the built tree into the package directory. Same file list as packaging/linux/package.sh,
# without FFmpeg (package cfa4-ffmpeg) and DCP-o-matic (CFA4-TERJESZTES-001 D4).
set -euo pipefail
ROOT="$1"
STAGE="$2"
HERE="$ROOT/packaging/linux"
APP_ID=io.github.ubuntuokos.cfa4
BIN="$CARGO_TARGET_DIR/release"
# shellcheck source=packaging/env.sh
. "$ROOT/packaging/env.sh"

install -Dm755 "$BIN/cfa4-cli" "$STAGE/usr/bin/cfa4-cli"
install -Dm755 "$BIN/cfa4-fetch" "$STAGE/usr/bin/cfa4-fetch"
install -Dm755 "$BIN/cfa4-provider-host" "$STAGE/usr/bin/cfa4-provider-host"
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4-qt"
install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4"
install -Dm755 "$BIN/cfa4-system-helper" "$STAGE/usr/libexec/cfa4/cfa4-system-helper"
install -Dm755 "$BIN/cfa4-db-setup" "$STAGE/usr/libexec/cfa4/cfa4-db-setup"

QT_PY="$STAGE/usr/lib/cfa4/python"
mkdir -p "$QT_PY"
cp -R "$ROOT/python/cfa4_qt" "$QT_PY/"
find "$QT_PY" -name __pycache__ -type d -prune -exec rm -rf {} +
mkdir -p "$QT_PY/cfa4_qt/i18n" "$QT_PY/cfa4_qt/credits"
cp "$ROOT"/i18n/*.tsv "$ROOT"/i18n/*.tsv.attribution "$QT_PY/cfa4_qt/i18n/"
cp "$ROOT/contributors/contributors.json" "$ROOT/contributors/people.toml" "$QT_PY/cfa4_qt/credits/"

APPS="$STAGE/usr/share/applications"
python3 "$HERE/l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.desktop" "$APPS/$APP_ID.desktop"
python3 "$HERE/l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.quickclip.desktop" "$APPS/$APP_ID.quickclip.desktop"
python3 "$HERE/l10n_entries.py" desktop --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.credits.desktop" "$APPS/$APP_ID.credits.desktop"
mkdir -p "$STAGE/usr/share/mime/packages" "$STAGE/usr/share/metainfo"
python3 "$HERE/l10n_entries.py" mime --i18n "$ROOT/i18n" \
  "$HERE/$APP_ID.mime.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
VERSION="$(dpkg-parsechangelog -l "$ROOT/debian/changelog" -S Version)"
sed -e "s/@VERSION@/${VERSION%%-*}/g" -e "s/@DATE@/$(date -u -d "@${SOURCE_DATE_EPOCH:?}" +%F)/g" \
  "$HERE/$APP_ID.metainfo.xml.in" >"$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
python3 "$HERE/l10n_entries.py" metainfo --i18n "$ROOT/i18n" \
  "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml" "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"

install -d "$STAGE/usr/share/cfa4/mpv-shaders" "$STAGE/usr/share/icons" "$STAGE/usr/share/doc/cfa4"
install -m644 "$ROOT"/packaging/mpv-shaders/*.glsl "$ROOT/packaging/mpv-shaders/README.md" "$STAGE/usr/share/cfa4/mpv-shaders/"
cp -R "$ROOT/assets/cfa4/hicolor" "$ROOT/assets/credits/hicolor" "$STAGE/usr/share/icons/"
copy_docs "$STAGE/usr/share/doc/cfa4"
install -Dm644 "$HERE/copyright" "$STAGE/usr/share/doc/cfa4/copyright"
install -Dm644 "$HERE/70-cfa4-surfaces.rules" "$STAGE/usr/lib/udev/rules.d/70-cfa4-surfaces.rules"
install -Dm644 "$HERE/71-cfa4-deck-adapters.rules" "$STAGE/usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules"
python3 "$HERE/l10n_entries.py" policy --i18n "$ROOT/i18n" \
  "$HERE/org.cfa4.system-helper.policy" "$STAGE/usr/share/polkit-1/actions/org.cfa4.system-helper.policy"

bash "$ROOT/scripts/ci/check-package-docs.sh" "$STAGE/usr/share/doc/cfa4"
desktop-file-validate "$APPS"/*.desktop
appstreamcli validate --no-net "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
