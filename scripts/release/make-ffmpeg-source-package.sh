#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Assemble the cfa4-ffmpeg source package (CFA4-TERJESZTES-001 T2): the pinned upstream release
# as the orig tarball, the pinned AMF headers as its "amf" component, and the debian/ directory
# of packaging/ppa/cfa4-ffmpeg. The PPA build itself has no network.
#
#   make-ffmpeg-source-package.sh OUTDIR
#
# Leaves OUTDIR/cfa4-ffmpeg-VERSION/ with the two orig tarballs next to it; build and sign it
# there with `debuild -S -sa`. CFA4_PPA_REVISION (default 0ubuntu1~ppa1) sets the revision.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=packaging/ffmpeg-version.env
. "$root/packaging/ffmpeg-version.env"
out="${1:?usage: $0 OUTDIR}"
version="$CFA4_FFMPEG_VERSION"
revision="${CFA4_PPA_REVISION:-0ubuntu1~ppa1}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
tree="$out/cfa4-ffmpeg-$version"
[[ ! -e "$tree" ]] || { echo "error: $tree already exists" >&2; exit 1; }

orig="$out/cfa4-ffmpeg_$version.orig.tar.xz"
[[ -s "$orig" ]] || curl --fail --location --show-error --silent --retry 3 --proto '=https' --tlsv1.2 \
  "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" --output "$orig"
printf '%s  %s\n' "$CFA4_FFMPEG_SOURCE_SHA256" "$orig" | sha256sum --check --quiet

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
git clone --quiet --depth 1 --filter=blob:none --sparse --branch "$CFA4_AMF_HEADERS_TAG" \
  https://github.com/GPUOpen-LibrariesAndSDKs/AMF "$tmp/amf"
git -C "$tmp/amf" sparse-checkout set amf/public/include >/dev/null
actual="$(git -C "$tmp/amf" rev-parse HEAD)"
[[ "$actual" == "$CFA4_AMF_HEADERS_COMMIT" ]] || { echo "error: AMF $CFA4_AMF_HEADERS_TAG is $actual, expected $CFA4_AMF_HEADERS_COMMIT" >&2; exit 1; }
amf_orig="$out/cfa4-ffmpeg_$version.orig-amf.tar.xz"
tar -C "$tmp" --sort=name --owner=0 --group=0 --numeric-owner --mtime='@0' \
  -cJf "$amf_orig" amf/LICENSE.txt amf/amf/public/include

mkdir "$tree" "$tree/amf"
tar -C "$tree" --strip-components=1 -xJf "$orig"
tar -C "$tree/amf" --strip-components=1 -xJf "$amf_orig"
cp -R "$root/packaging/ppa/cfa4-ffmpeg/debian" "$tree/debian"
cp "$root/packaging/ffmpeg-version.env" "$tree/debian/"
cat >"$tree/debian/changelog" <<CHANGELOG
cfa4-ffmpeg ($version-$revision) resolute; urgency=medium

  * FFmpeg $version built for CFA4.

 -- CFA4 contributors <contributors@cfa4.invalid>  $(date -R)
CHANGELOG
echo "source tree: $tree"
