#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Stage the H.266/VVC decoder helper for cfa4-restricted-extras (ADR 0013, VVC-07). Called by
# package.sh; it never builds, downloads or installs anything.
#
#   stage-vvc.sh --build DIR --dest DIR
#
#   --build DIR  the prefix scripts/dev/vvc-decoder.py build made (default target/vvc-decoder):
#                bin/cfa4-vvc-decode, lib/libvvdec.so.*, work/src/LICENSE.txt (VVdeC)
#   --dest DIR   the package root: DIR/opt/cfa4/vvc/{bin,lib} and
#                DIR/usr/share/doc/cfa4-restricted-extras/vvdec/
#
# The helper finds its library through RUNPATH `$ORIGIN/../lib`, so the directory is relocatable.
# CFA4 looks for /opt/cfa4/vvc/bin/cfa4-vvc-decode when CFA4_VVC_DECODER is not set
# (crates/codecs/src/vvc.rs DEFAULT_HELPER). VVdeC is BSD-3-Clause-Clear, which grants no patent
# rights: this is why it ships in the restricted package and never in the base package.
set -euo pipefail

build="" dest=""
while [ $# -gt 0 ]; do
  case "$1" in
    --build) build="${2:?--build needs a directory}"; shift 2 ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    *) echo "error: unknown option $1" >&2; exit 2 ;;
  esac
done
[ -n "$build" ] && [ -n "$dest" ] || { echo "usage: stage-vvc.sh --build DIR --dest DIR" >&2; exit 2; }

helper="$build/bin/cfa4-vvc-decode"
[ -x "$helper" ] || { echo "error: no helper in $build (scripts/dev/vvc-decoder.py build)" >&2; exit 1; }
runpath="$(readelf -d "$helper" | sed -n 's/.*RUNPATH.*\[\(.*\)\].*/\1/p')"
[ "$runpath" = '$ORIGIN/../lib' ] || { echo "error: $helper has RUNPATH '$runpath', expected \$ORIGIN/../lib" >&2; exit 1; }
shopt -s nullglob
libs=("$build"/lib/libvvdec.so.*)
[ ${#libs[@]} -gt 0 ] || { echo "error: no libvvdec in $build/lib" >&2; exit 1; }
licence="$build/work/src/LICENSE.txt"
[ -f "$licence" ] || { echo "error: no VVdeC licence at $licence" >&2; exit 1; }

install -d "$dest/opt/cfa4/vvc/bin" "$dest/opt/cfa4/vvc/lib" "$dest/usr/share/doc/cfa4-restricted-extras/vvdec"
install -m755 "$helper" "$dest/opt/cfa4/vvc/bin/cfa4-vvc-decode"
# the real library and its SONAME link; the development link and headers stay out
for lib in "${libs[@]}"; do
  if [ -L "$lib" ]; then ln -sfn "$(readlink "$lib")" "$dest/opt/cfa4/vvc/lib/$(basename "$lib")"; else install -m644 "$lib" "$dest/opt/cfa4/vvc/lib/"; fi
done
install -m644 "$licence" "$dest/usr/share/doc/cfa4-restricted-extras/vvdec/LICENSE.txt"
cp "$build/VVDEC_COMMIT" "$dest/usr/share/doc/cfa4-restricted-extras/vvdec/SOURCE-COMMIT" 2>/dev/null || true
echo "staged the VVC decoder helper in $dest/opt/cfa4/vvc"
