#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Stage the Hungarian Translation Engine worker for the base package (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001,
# chapter N-2: "alapcsomagba", the P2-end gate). It never builds, downloads or installs anything.
#
#   stage-hte-worker.sh --ct2 DIR --worker FILE --dest DIR [--depends-out FILE]
#
#   --ct2 DIR      the prefix scripts/dev/build-ctranslate2.sh made (default target/ctranslate2), see stage-ctranslate2.sh
#   --worker FILE  the built cfa4-hte-worker (cmake -S workers/hte -B target/hte-worker; target/hte-worker/cfa4-hte-worker)
#   --dest DIR     the package root: DIR/opt/cfa4/ctranslate2/{bin,lib} and DIR/usr/share/doc/cfa4/ctranslate2/
#   --depends-out  the Ubuntu packages the worker loads (one per line)
#
# The worker is found next to the library: its RUNPATH is $ORIGIN/../lib. It must carry no Intel MKL or Intel
# OpenMP (AGENTS R3.3, R3.4). The models are not part of the package (R4.7).
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

ct2="" worker="" dest="" depends_out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --ct2) ct2="${2:?--ct2 needs a directory}"; shift 2 ;;
    --worker) worker="${2:?--worker needs a file}"; shift 2 ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    --depends-out) depends_out="${2:?--depends-out needs a file}"; shift 2 ;;
    *) echo "error: unknown option $1" >&2; exit 2 ;;
  esac
done
[ -n "$ct2" ] && [ -n "$worker" ] && [ -n "$dest" ] || { echo "usage: stage-hte-worker.sh --ct2 DIR --worker FILE --dest DIR [--depends-out FILE]" >&2; exit 2; }
[ -f "$worker" ] && [ -x "$worker" ] || { echo "error: no cfa4-hte-worker at $worker (cmake -S workers/hte -B target/hte-worker -DCMAKE_PREFIX_PATH=$ct2)" >&2; exit 1; }

dyn="$(readelf -d "$worker")"
if grep -Eiq 'NEEDED.*(mkl|iomp5)' <<<"$dyn"; then echo "error: $worker needs Intel MKL or Intel OpenMP, which CFA4 cannot ship" >&2; exit 1; fi
grep -Eq 'RUNPATH.*\$ORIGIN/\.\./lib|RPATH.*\$ORIGIN/\.\./lib' <<<"$dyn" \
  || { echo "error: $worker has no \$ORIGIN/../lib run-time path, so it would not find libctranslate2 in the package" >&2; exit 1; }
grep -Eq 'NEEDED.*libctranslate2' <<<"$dyn" || { echo "error: $worker does not link libctranslate2" >&2; exit 1; }

# the library, its licences and pins first (refuses an MKL build)
bash "$HERE/stage-ctranslate2.sh" --build "$ct2" --dest "$dest"

install -d "$dest/opt/cfa4/ctranslate2/bin"
install -m755 "$worker" "$dest/opt/cfa4/ctranslate2/bin/cfa4-hte-worker"
strip "$dest/opt/cfa4/ctranslate2/bin/cfa4-hte-worker" 2>/dev/null || true

doc="$dest/usr/share/doc/cfa4/ctranslate2"
{
  echo "cfa4-hte-worker and CTranslate2 (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, chapter N-2)"
  echo "MKL-free: no libmkl* or libiomp5 in any NEEDED entry (checked by stage-hte-worker.sh)."
  echo "Libraries the worker needs (readelf -d):"
  grep -o 'NEEDED.*\[.*\]' <<<"$dyn" | sed 's/.*\[\(.*\)\]/  \1/' | sort -u
  echo "Models are not part of the package (AGENTS R4.7)."
} >"$doc/BUILDINFO"

if [ -n "$depends_out" ]; then
  # the worker's system libraries are Ubuntu's, never bundled: SentencePiece, OpenBLAS and the GNU OpenMP runtime
  printf '%s\n' libsentencepiece0 libopenblas0 libgomp1 >"$depends_out"
fi
echo "staged cfa4-hte-worker in $dest/opt/cfa4/ctranslate2/bin"
