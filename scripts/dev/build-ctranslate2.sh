#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Fetches (by hand) and builds CFA4's MKL-free CTranslate2 library from packaging/ctranslate2-version.env
# (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, chapter N-2). Nothing in CFA4's cargo, test, CI or install steps
# calls it: a person (or an agent working for one) runs it.
#
#   scripts/dev/build-ctranslate2.sh --yes [--dest DIR] [--jobs N]
#   scripts/dev/build-ctranslate2.sh --env FILE ...   read the pins from FILE (tests)
#
#   --yes      really download and build; without it the script only says what it would do (exit 2)
#   --dest DIR build prefix (default: target/ctranslate2): lib/libctranslate2.so*, include/, work/LICENSES/
#
# Every source is fetched with `git fetch --depth 1 <url> <commit>` (https only, no prompts); the fetched commit
# must be the pinned one and the `git archive` of it must have the pinned SHA-256 and LICENSE hash. The sources
# are unpacked from that archive (no .git directory) and are untrusted data: nothing from inside them is run
# except cmake/ninja by the build itself. Needs git, cmake, ninja or make, a C++17 compiler and libopenblas-dev
# (BSD-3-Clause, linked dynamically and declared as a package dependency, never bundled).
# MKL and oneDNN are switched off, and the result is checked: no libmkl/libiomp NEEDED entry, no MKL symbols.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
envfile="$root/packaging/ctranslate2-version.env"
dest="$root/target/ctranslate2" assume_yes=0 jobs="$(nproc 2>/dev/null || echo 2)"
fail() { echo "error: $*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --yes) assume_yes=1; shift ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    --jobs) jobs="${2:?--jobs needs a number}"; shift 2 ;;
    --env) envfile="${2:?--env needs a file}"; shift 2 ;;
    -h | --help) sed -n '3,17p' "$0"; exit 0 ;;
    *) fail "unknown option $1" ;;
  esac
done
case "$jobs" in '' | *[!0-9]*) fail "--jobs needs a number" ;; esac
[ -f "$envfile" ] || fail "no pin file $envfile"
# shellcheck disable=SC1090
set -a; . "$envfile"; set +a

work="$dest/work"
if [ "$assume_yes" -ne 1 ]; then
  echo "would fetch CTranslate2 $CFA4_CT2_VERSION ($CFA4_CT2_COMMIT) and cpu_features, ruy (with cpuinfo), spdlog into $work,"
  echo "build it without MKL/oneDNN into $dest; run again with --yes" >&2
  exit 2
fi
for tool in git cmake readelf; do command -v "$tool" >/dev/null || fail "$tool is needed"; done

# fetch NAME URL COMMIT ARCHIVE_SHA256 LICENSE_SHA256 DIR
fetch() {
  local name="$1" url="$2" commit="$3" want_archive="$4" want_licence="$5" dir="$6" tmp
  case "$url" in https://*) ;; *) fail "$name: only https sources are allowed" ;; esac
  tmp="$(mktemp -d)"
  git init -q "$tmp/repo"
  GIT_TERMINAL_PROMPT=0 git -C "$tmp/repo" fetch -q --depth 1 "$url" "$commit" || { rm -rf "$tmp"; fail "$name: fetch failed"; }
  [ "$(git -C "$tmp/repo" rev-parse FETCH_HEAD)" = "$commit" ] || { rm -rf "$tmp"; fail "$name: fetched commit is not $commit"; }
  git -C "$tmp/repo" archive --format=tar FETCH_HEAD >"$tmp/src.tar"
  [ "$(sha256sum "$tmp/src.tar" | cut -d' ' -f1)" = "$want_archive" ] || { rm -rf "$tmp"; fail "$name: archive SHA-256 differs from the pin"; }
  [ "$(git -C "$tmp/repo" show FETCH_HEAD:LICENSE | sha256sum | cut -d' ' -f1)" = "$want_licence" ] || { rm -rf "$tmp"; fail "$name: LICENSE SHA-256 differs from the pin"; }
  rm -rf "$dir"; mkdir -p "$dir"
  tar -xf "$tmp/src.tar" -C "$dir"
  mkdir -p "$work/LICENSES"; git -C "$tmp/repo" show FETCH_HEAD:LICENSE >"$work/LICENSES/$name.LICENSE"
  rm -rf "$tmp"
  echo "fetched $name at $commit"
}

mkdir -p "$work"
src="$work/CTranslate2-$CFA4_CT2_VERSION"
fetch CTranslate2 "$CFA4_CT2_URL" "$CFA4_CT2_COMMIT" "$CFA4_CT2_ARCHIVE_SHA256" "$CFA4_CT2_LICENSE_SHA256" "$src"
fetch cpu_features "$CFA4_CT2_CPU_FEATURES_URL" "$CFA4_CT2_CPU_FEATURES_COMMIT" "$CFA4_CT2_CPU_FEATURES_ARCHIVE_SHA256" "$CFA4_CT2_CPU_FEATURES_LICENSE_SHA256" "$src/third_party/cpu_features"
fetch ruy "$CFA4_CT2_RUY_URL" "$CFA4_CT2_RUY_COMMIT" "$CFA4_CT2_RUY_ARCHIVE_SHA256" "$CFA4_CT2_RUY_LICENSE_SHA256" "$src/third_party/ruy"
fetch cpuinfo "$CFA4_CT2_CPUINFO_URL" "$CFA4_CT2_CPUINFO_COMMIT" "$CFA4_CT2_CPUINFO_ARCHIVE_SHA256" "$CFA4_CT2_CPUINFO_LICENSE_SHA256" "$src/third_party/ruy/third_party/cpuinfo"
fetch spdlog "$CFA4_CT2_SPDLOG_URL" "$CFA4_CT2_SPDLOG_COMMIT" "$CFA4_CT2_SPDLOG_ARCHIVE_SHA256" "$CFA4_CT2_SPDLOG_LICENSE_SHA256" "$src/third_party/spdlog"

build="$work/build"
cmake -S "$src" -B "$build" -G "$(command -v ninja >/dev/null && echo Ninja || echo 'Unix Makefiles')" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$dest" \
  -DWITH_MKL=OFF -DWITH_DNNL=OFF -DWITH_ACCELERATE=OFF -DWITH_CUDA=OFF -DWITH_CUDNN=OFF \
  -DWITH_OPENBLAS=ON -DWITH_RUY=ON -DOPENMP_RUNTIME=COMP \
  -DBUILD_CLI=OFF -DBUILD_TESTS=OFF -DBUILD_SHARED_LIBS=ON
cmake --build "$build" --parallel "$jobs"
cmake --install "$build"

# the result must carry no MKL: not as a NEEDED library, not as a symbol or string
shopt -s nullglob
libs=("$dest"/lib/libctranslate2.so.*)
[ ${#libs[@]} -gt 0 ] || fail "the build made no libctranslate2 in $dest/lib"
for lib in "${libs[@]}"; do
  [ -L "$lib" ] && continue
  if readelf -d "$lib" | grep -Eiq 'NEEDED.*(mkl|iomp5)'; then fail "$lib needs MKL or Intel OpenMP"; fi
  if grep -aqE 'mkl_(blas|rt|core)|libmkl|libiomp5' "$lib"; then fail "$lib mentions MKL"; fi
done
echo "built an MKL-free CTranslate2 $CFA4_CT2_VERSION in $dest"
