#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Stage the MKL-free CTranslate2 library for the base package (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, chapter N-2,
# István 2026-12-20: "alapcsomagba"). Called by package.sh once the HTE worker is wired in; it never builds,
# downloads or installs anything.
#
#   stage-ctranslate2.sh --build DIR --dest DIR
#
#   --build DIR  the prefix scripts/dev/build-ctranslate2.sh made (default target/ctranslate2): lib/libctranslate2.so.*,
#                work/LICENSES/*.LICENSE
#   --dest DIR   the package root: DIR/opt/cfa4/ctranslate2/lib and DIR/usr/share/doc/cfa4/ctranslate2/
#
# The staged library must carry no Intel MKL or Intel OpenMP (AGENTS R3.3, R3.4): it is refused if it NEEDs libmkl*
# or libiomp5 or mentions them. OpenBLAS (libopenblas0) and libgomp are system libraries, declared as package
# dependencies, never bundled. The models are not part of the package (AGENTS R4.7).
set -euo pipefail

build="" dest=""
while [ $# -gt 0 ]; do
  case "$1" in
    --build) build="${2:?--build needs a directory}"; shift 2 ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    *) echo "error: unknown option $1" >&2; exit 2 ;;
  esac
done
[ -n "$build" ] && [ -n "$dest" ] || { echo "usage: stage-ctranslate2.sh --build DIR --dest DIR" >&2; exit 2; }

shopt -s nullglob
libs=("$build"/lib/libctranslate2.so.*)
[ ${#libs[@]} -gt 0 ] || { echo "error: no libctranslate2 in $build/lib (scripts/dev/build-ctranslate2.sh --yes)" >&2; exit 1; }
for lib in "${libs[@]}"; do
  [ -L "$lib" ] && continue
  if readelf -d "$lib" | grep -Eiq 'NEEDED.*(mkl|iomp5)'; then echo "error: $lib needs Intel MKL or Intel OpenMP, which CFA4 cannot ship" >&2; exit 1; fi
  if grep -aqE 'mkl_(blas|rt|core)|libmkl|libiomp5' "$lib"; then echo "error: $lib mentions Intel MKL" >&2; exit 1; fi
done
licences=("$build"/work/LICENSES/*.LICENSE)
[ ${#licences[@]} -gt 0 ] || { echo "error: no licence files in $build/work/LICENSES" >&2; exit 1; }
[ -f "$build/work/LICENSES/CTranslate2.LICENSE" ] || { echo "error: no CTranslate2 licence" >&2; exit 1; }

install -d "$dest/opt/cfa4/ctranslate2/lib" "$dest/usr/share/doc/cfa4/ctranslate2"
for lib in "${libs[@]}"; do
  if [ -L "$lib" ]; then ln -sfn "$(readlink "$lib")" "$dest/opt/cfa4/ctranslate2/lib/$(basename "$lib")"; else install -m644 "$lib" "$dest/opt/cfa4/ctranslate2/lib/"; fi
done
# the development link and the CMake files stay out
rm -f "$dest/opt/cfa4/ctranslate2/lib/libctranslate2.so"
for f in "${licences[@]}"; do install -m644 "$f" "$dest/usr/share/doc/cfa4/ctranslate2/$(basename "$f")"; done
cp "$(dirname "$0")/../ctranslate2-version.env" "$dest/usr/share/doc/cfa4/ctranslate2/SOURCE-PINS.env"
echo "staged CTranslate2 in $dest/opt/cfa4/ctranslate2"
