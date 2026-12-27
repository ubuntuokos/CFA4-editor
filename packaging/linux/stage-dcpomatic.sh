#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Stage CFA4's own DCP-o-matic build (plan CFA4-DCPOMATIC-001 D9, phase DCPOM-5) for the .deb.
# Called by package.sh; it never builds, downloads or installs anything.
#
#   stage-dcpomatic.sh --build DIR --dest DIR [--depends-out FILE] [--source-out FILE]
#
#   --build DIR        the DCPOM_DIR of scripts/dev/build-dcpomatic.sh, built with
#                      DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic (its sources and prefix/)
#   --dest DIR         the staged /usr/lib/cfa4/dcpomatic
#   --depends-out FILE the Ubuntu packages that provide the system libraries the tools load, one
#                      per line (.deb Depends; glibc and libgcc are already in nfpm.yaml)
#   --source-out FILE  a .tar.gz with the exact source of every component at its pinned commit,
#                      CFA4's build script and this script (GPL: published next to the release)
#
# Layout of DIR (= /usr/lib/cfa4/dcpomatic, off PATH, no .desktop file, icon or man page):
#   bin/         dcpomatic2_create, dcpomatic2_cli, dcpomatic2_kdm_cli and the patched
#                dcpomatic2_openssl (RUNPATH $ORIGIN/../lib and CFA4's FFmpeg; DCP-o-matic finds
#                its OpenSSL and its share/dcpomatic2 from the real path of the running program)
#   lib/         the libraries of the pinned chain (libdcp, libsub, asdcplib, ...) under the names
#                the tools load them by, RUNPATH $ORIGIN
#   share/       dcpomatic2 (fonts) and libdcp (language tags, schemas, ratings)
#   share/doc/   the licence files of every component and BUILDINFO (versions, commits, URLs)
#   the four tool names in DIR itself, as links into bin/: CFA4 runs them from there
#                (cfa4-dcpomatic PRIVATE_DIR)
# libdcp and DCP-o-matic load CFA4's own FFmpeg in /opt/cfa4/ffmpeg-VERSION, which the .deb carries
# (never Ubuntu's, which pulls in x264 and x265). The other system libraries (Boost, xmlsec,
# xerces-c, ...) come from Ubuntu's archive as Depends.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RUNTIME=/usr/lib/cfa4/dcpomatic
# the pinned release, from the build script (one source of truth, CFA4-DCPOMATIC-002 K5)
VERSION="$(bash "$ROOT/packaging/linux/dcpomatic-version.sh")"
TOOLS=(dcpomatic2_create dcpomatic2_cli dcpomatic2_kdm_cli dcpomatic2_openssl)
build="" dest="" depends_out="" source_out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --build) build="${2:?--build needs a directory}"; shift 2 ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    --depends-out) depends_out="${2:?--depends-out needs a file}"; shift 2 ;;
    --source-out) source_out="${2:?--source-out needs a file}"; shift 2 ;;
    -h | --help) sed -n '3,25p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
[[ -n "$build" && -n "$dest" ]] || { echo "usage: $0 --build DIR --dest DIR [--depends-out FILE] [--source-out FILE]" >&2; exit 2; }
fail() { echo "error: $*" >&2; exit 1; }
for tool in readelf patchelf ldd dpkg-query git strings; do
  command -v "$tool" >/dev/null || fail "$tool is required to stage DCP-o-matic (apt: binutils patchelf libc-bin dpkg git)"
done
# Canonical: the libraries are told apart from the system ones by their real path (readlink -f),
# so a DCPOM_DIR spelled with `..` or a link (CI: $GITHUB_WORKSPACE/../dcpom) must match it.
build="$(cd "$build" 2>/dev/null && pwd -P)" || fail "no DCP-o-matic build folder $build"
rebuild="build it with DCPOM_DIR=$build DCPOM_RUNTIME_DIR=$RUNTIME scripts/dev/build-dcpomatic.sh"
P="$build/prefix"
[ -d "$P/bin" ] || fail "no DCP-o-matic build in $build; $rebuild"
for t in "${TOOLS[@]}"; do
  [ -x "$P/bin/$t" ] || fail "$P/bin/$t is missing; $rebuild"
done
# The build must be the one for the installed folder (DCP-o-matic compiles in where libdcp's data
# is, share/libdcp) and against CFA4's FFmpeg in its installed folder (/opt/cfa4/ffmpeg-VERSION,
# which the .deb carries; Ubuntu's would pull in x264 and x265, docs/licensing.md section 7).
# build-dcpomatic.sh records both in .mode.
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
FFMPEG="/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION"
[[ "$(cat "$build/.mode" 2>/dev/null)" == "$RUNTIME ffmpeg=$FFMPEG" ]] \
  || fail "$build was not built for $RUNTIME with CFA4's FFmpeg in $FFMPEG; $rebuild"
[ -s "$FFMPEG/lib/pkgconfig/libavcodec.pc" ] || fail "CFA4's FFmpeg is not in $FFMPEG (scripts/dev/fetch-ffmpeg.sh)"
export LD_LIBRARY_PATH="$P/lib64:$P/lib:$FFMPEG/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# The build looks for libdcp's data in $RUNTIME/share, which is not installed yet: DCP-o-matic's
# APPDIR setting (never passed by CFA4) points it at the build's copy for this check only.
appdir="$(mktemp -d)"
mkdir -p "$appdir/usr/share"
ln -s "$P/share/libdcp" "$appdir/usr/share/libdcp"
v="$(APPDIR="$appdir" "$P/bin/dcpomatic2_cli" --version 2>&1 | head -n1)"
rm -rf "$appdir"
[[ "$v" == "dcpomatic version $VERSION"* && "$v" != *fatal* ]] || fail "$P/bin/dcpomatic2_cli is '$v', CFA4 ships $VERSION from a tagged checkout; $rebuild"

# The pinned commits, read from the build script (the one source of truth), checked in each clone.
declare -A commits=()
mapfile -t pins < <(sed -n 's/^ *fetch \([a-z0-9_-]*\) \([^ ]*\) \([0-9a-f]\{40\}\).*/\1 \2 \3/p' "$ROOT/scripts/dev/build-dcpomatic.sh")
(( ${#pins[@]} >= 8 )) || fail "could not read the pinned sources from scripts/dev/build-dcpomatic.sh"
for pin in "${pins[@]}"; do
  read -r name url commit <<<"$pin"
  [[ "$(git -C "$build/$name" rev-parse HEAD 2>/dev/null)" == "$commit" ]] || fail "$build/$name is not at the pinned $commit; $rebuild"
  commits["$name"]="$url $commit"
done

needed() { readelf -d "$1" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'; }
soname() { readelf -d "$1" | sed -n 's/.*(SONAME).*\[\(.*\)\]/\1/p'; }
glibc_re='^(linux-vdso|ld-linux|libc\.so|libm\.so|libdl\.so|libpthread\.so|librt\.so|libresolv\.so|libmvec\.so|libgcc_s\.so)'
owner() { # the Ubuntu package that installed a library (usrmerge: try /lib and /usr/lib spellings)
  local path="$1" candidate pkg
  for candidate in "$path" "$(readlink -f -- "$path")" "${path#/usr}" "/usr${path#/usr}"; do
    pkg="$(dpkg-query -S -- "$candidate" 2>/dev/null | grep -v 'diversion' | head -n1 | cut -d: -f1 || true)"
    [ -n "$pkg" ] && { printf '%s\n' "$pkg"; return 0; }
  done
  return 1
}

rm -rf "$dest"
mkdir -p "$dest/bin" "$dest/lib" "$dest/share/doc"
for t in "${TOOLS[@]}"; do
  install -m755 -- "$P/bin/$t" "$dest/bin/$t"
  ln -s "bin/$t" "$dest/$t"
done

# Every library the tools load, directly or not (ldd), resolved once: the chain's own ones are
# copied under the name they are loaded by; CFA4's FFmpeg is in the .deb already; the rest must
# come from an Ubuntu package. Depends lists the packages of the direct NEEDED entries only (each
# Ubuntu package brings its own dependencies). No patent-restricted library may be reachable.
declare -A resolved=()
while read -r name arrow path _; do
  [[ "$arrow" == "=>" ]] || continue
  [[ "$path" == "not" ]] && fail "the DCP-o-matic tools need $name, which is not installed"
  [[ "$name" =~ ^libx26[45]\.so ]] && fail "the DCP-o-matic tools load the patent-restricted $name (docs/licensing.md section 7): link them against CFA4's FFmpeg; $rebuild"
  resolved["$name"]="$path"
done < <(for t in "${TOOLS[@]}"; do ldd "$P/bin/$t"; done | sort -u)
own=0
for name in "${!resolved[@]}"; do
  real="$(readlink -f -- "${resolved[$name]}")"
  if [[ "$real" == "$P"/* ]]; then
    install -m644 -- "$real" "$dest/lib/$name"
    own=$((own + 1))
  fi
done
(( own > 0 )) || fail "no library of the pinned chain found under $P"
declare -A depends=()
for elf in "$dest"/bin/* "$dest"/lib/*; do
  while read -r name; do
    [[ "$name" =~ $glibc_re || -e "$dest/lib/$name" ]] && continue
    path="${resolved[$name]:-}"
    [ -n "$path" ] || fail "cannot resolve $name for $(basename "$elf")"
    [[ "$(readlink -f -- "$path")" == "$FFMPEG"/lib/* ]] && continue
    pkg="$(owner "$path")" || fail "$path ($name) does not come from an Ubuntu package; install its -dev package from the archive and rebuild"
    depends["$pkg"]=1
  done < <(needed "$elf")
done
for lib in "$dest"/lib/*; do
  # waf builds most of the chain without a SONAME: then the NEEDED name is the file name
  so="$(soname "$lib")"
  [[ -z "$so" || "$so" == "$(basename "$lib")" ]] || fail "$(basename "$lib") is not staged under its SONAME ($so)"
  patchelf --set-rpath "\$ORIGIN:$FFMPEG/lib" "$lib"
  strip --strip-unneeded "$lib" 2>/dev/null || true
done
for t in "${TOOLS[@]}"; do
  patchelf --set-rpath "\$ORIGIN/../lib:$FFMPEG/lib" "$dest/bin/$t"
  strip "$dest/bin/$t" 2>/dev/null || true
done

# Data: the fonts DCP-o-matic renders subtitles with, and libdcp's language tags and schemas.
[ -d "$P/share/dcpomatic2" ] || fail "$P/share/dcpomatic2 is missing; $rebuild"
[ -d "$P/share/libdcp/tags" ] || fail "$P/share/libdcp (language tags) is missing; $rebuild"
cp -R "$P/share/dcpomatic2" "$P/share/libdcp" "$dest/share/"
grep -rqF -- "$RUNTIME/share" "$dest/lib" || fail "no staged library names $RUNTIME/share (libdcp's data folder); $rebuild"

# Licences and source information.
buildinfo="$dest/share/doc/BUILDINFO"
{
  echo "DCP-o-matic $VERSION, command-line tools only (no GUI), as shipped by CFA4 in $RUNTIME."
  echo "Built by scripts/dev/build-dcpomatic.sh with DCPOM_RUNTIME_DIR=$RUNTIME, staged by"
  echo "packaging/linux/stage-dcpomatic.sh; the exact source of every component (and these two"
  echo "scripts) is published next to each CFA4 release as cfa4-VERSION-dcpomatic-$VERSION-source.tar.gz."
  echo "CFA4 does not change the DCP-o-matic source; dcpomatic2_openssl is the patched OpenSSL"
  echo "of the DCP-o-matic project (the commit below)."
  echo
  echo "component  commit  source"
} >"$buildinfo"
for name in $(printf '%s\n' "${!commits[@]}" | sort); do
  read -r url commit <<<"${commits[$name]}"
  echo "$name  $commit  $url" >>"$buildinfo"
  mkdir -p "$dest/share/doc/$name"
  found=0
  while IFS= read -r -d '' f; do
    cp -- "$f" "$dest/share/doc/$name/"
    found=1
  done < <(find "$build/$name" -maxdepth 1 -type f \( -iname 'COPYING*' -o -iname 'LICEN[CS]E*' -o -iname 'NOTICE*' \) -print0)
  if (( ! found )); then
    # libsub and leqm-nrt state their licence only in the file headers: ship that text
    case "$name" in
      libsub) text="$build/dcpomatic/COPYING" licence="GPL-2.0-or-later" ;;
      leqm-nrt) text="$ROOT/LICENSE" licence="GPL-3.0-or-later" ;;
      *) fail "$build/$name has no licence file (COPYING, LICENSE, NOTICE); its licence must ship" ;;
    esac
    [ -s "$text" ] || fail "$text is missing"
    cp -- "$text" "$dest/share/doc/$name/COPYING"
    echo "$name has no licence file of its own; its source files state $licence, whose text is COPYING here." \
      >"$dest/share/doc/$name/LICENSE-NOTE"
  fi
done

if [ -n "$source_out" ]; then
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  top="dcpomatic-$VERSION-cfa4-source"
  mkdir -p "$work/$top"
  for name in "${!commits[@]}"; do
    read -r _ commit <<<"${commits[$name]}"
    git -C "$build/$name" archive --format=tar --prefix="$name/" "$commit" | tar -C "$work/$top" -xf -
  done
  install -m755 "$ROOT/scripts/dev/build-dcpomatic.sh" "$ROOT/packaging/linux/stage-dcpomatic.sh" "$work/$top/"
  cp "$buildinfo" "$work/$top/BUILDINFO"
  mkdir -p "$(dirname "$source_out")"
  tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner --mtime='@0' -czf "$source_out" "$top"
  echo "wrote $source_out"
fi

if [ -n "$depends_out" ]; then
  if (( ${#depends[@]} )); then printf '%s\n' "${!depends[@]}" | sort -u >"$depends_out"; else : >"$depends_out"; fi
fi
echo "staged DCP-o-matic $VERSION ($own libraries, $(du -sh "$dest" | cut -f1)) in $dest"
