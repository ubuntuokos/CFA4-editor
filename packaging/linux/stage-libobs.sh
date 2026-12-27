#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Stage CFA4's own libobs build for the cfa4-live-studio .deb (CFA4-LIVE-STUDIO-001 1.7, S0p, D1/D14).
# Called by package.sh; it never builds, downloads or installs anything.
#
#   stage-libobs.sh --build DIR --dest DIR [--depends-out FILE] [--bundle --ffmpeg-name NAME]
#
#   --build DIR        the prefix scripts/dev/build-libobs-33.0.1.sh installed (default layout
#                      /opt/cfa4/libobs-33.0.1): lib/libobs.so.30, lib/libobs-opengl.so*, the three
#                      capture modules in lib/obs-modules/core, share/doc/libobs/{COPYING,BUILDINFO,SHA256SUMS}
#   --dest DIR         the package root: DIR/opt/cfa4/libobs-VERSION/ and
#                      DIR/usr/share/doc/cfa4-live-studio/libobs/
#   --depends-out FILE the Ubuntu packages that provide the libraries libobs and its modules load,
#                      one per line (.deb Depends; glibc and libgcc are already in nfpm-live-studio.yaml)
#
#   --bundle           the relocatable layout of the tarball and the AppImage (plan XII.4: the same content in
#                      every format): DIR/usr/lib/cfa4/libobs-VERSION/ instead of /opt/cfa4, with the RUNPATH of
#                      every library and module rewritten to $ORIGIN-relative paths, so libobs finds itself and
#                      CFA4's FFmpeg (DIR/usr/lib/cfa4/NAME/lib, from --ffmpeg-name, e.g. ffmpeg-8.1.1) wherever
#                      the bundle is unpacked. The Ubuntu libraries stay the host's (listed by --depends-out)
#
# The build prefix's own path is the install path (the build leaves RUNPATH entries for it), so the
# directory name must be libobs-VERSION. Headers, pkg-config and CMake files stay out (no development
# files in a package). The modules are exactly the allow-list of scripts/dev/libobs-modules.cmake; no
# JPEG XS library may be in the tree (plan D10, EX-060).
set -euo pipefail

fail() { echo "error: $*" >&2; exit 1; }

build="" dest="" depends_out="" bundle=0 ffmpeg_name=""
while [ $# -gt 0 ]; do
  case "$1" in
    --build) build="${2:?--build needs a directory}"; shift 2 ;;
    --dest) dest="${2:?--dest needs a directory}"; shift 2 ;;
    --depends-out) depends_out="${2:?--depends-out needs a file}"; shift 2 ;;
    --bundle) bundle=1; shift ;;
    --ffmpeg-name) ffmpeg_name="${2:?--ffmpeg-name needs a directory name}"; shift 2 ;;
    *) echo "error: unknown option $1" >&2; exit 2 ;;
  esac
done
[ -n "$build" ] && [ -n "$dest" ] || { echo "usage: $0 --build DIR --dest DIR [--depends-out FILE]" >&2; exit 2; }
if (( bundle )); then
  [[ "$ffmpeg_name" =~ ^ffmpeg-[0-9][0-9A-Za-z.+~-]*$ ]] || { echo "error: --bundle needs --ffmpeg-name ffmpeg-VERSION" >&2; exit 2; }
fi
for tool in readelf ldd dpkg-query sha256sum $( ((bundle)) && echo patchelf ); do
  command -v "$tool" >/dev/null || fail "$tool is required to stage libobs"
done

build="$(cd "$build" && pwd)"
name="$(basename "$build")"
[[ "$name" =~ ^libobs-[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$build must be named libobs-VERSION (the install path is the build path)"
rebuild="scripts/dev/build-libobs-33.0.1.sh builds it"
doc="$build/share/doc/libobs"
for f in COPYING BUILDINFO SHA256SUMS; do
  [ -f "$doc/$f" ] || fail "$doc/$f is missing; $rebuild"
done
[ -e "$build/lib/libobs.so.30" ] || fail "$build/lib/libobs.so.30 is missing; $rebuild"
ls "$build"/lib/libobs-opengl.so* >/dev/null 2>&1 || fail "no libobs-opengl in $build/lib; $rebuild"

# the installed capture modules are exactly the allow-list (S2, D-S2-1)
modules="$(cd "$build/lib/obs-modules/core" 2>/dev/null && ls | sort | tr '\n' ' ' || true)"
expected="linux-pipewire.so linux-pulseaudio.so linux-v4l2.so "
[ "$modules" = "$expected" ] || fail "OBS modules are '${modules}', expected only '${expected}'"

# no JPEG XS anywhere in the tree (plan D10, register row EX-060)
if find "$build" \( -iname '*jpegxs*' -o -iname '*jpeg-xs*' -o -iname '*jpeg_xs*' -o -iname '*libjxs*' \) | grep -q .; then
  fail "a JPEG XS library is in $build; the CFA4 packages carry none (plan D10)"
fi

# the checksums the build recorded must match the libraries about to ship
( cd "$build" && sha256sum --quiet --check "$doc/SHA256SUMS" ) || fail "the libraries differ from share/doc/libobs/SHA256SUMS; $rebuild"

needed() { readelf -d "$1" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'; }
soname() { readelf -d "$1" | sed -n 's/.*(SONAME).*\[\(.*\)\]/\1/p'; }

mapfile -t libs < <(find "$build/lib" -type f \( -name '*.so' -o -name '*.so.*' \) | sort)
(( ${#libs[@]} )) || fail "$build/lib has no shared libraries"
own=" "
for lib in "${libs[@]}"; do own+="$(soname "$lib") "; done

# FFmpeg is CFA4's own build, which the cfa4 package carries (/opt/cfa4/ffmpeg-VERSION): the libav*, libsw*
# libraries must not come from Ubuntu, and are not in this package's own tree.
ffmpeg_re='^(libavcodec|libavformat|libavutil|libswscale|libswresample|libavfilter|libavdevice|libpostproc)\.so'
glibc_re='^(linux-vdso|ld-linux|libc\.so|libm\.so|libdl\.so|libpthread\.so|librt\.so|libresolv\.so|libmvec\.so|libgcc_s\.so)'

owner() { # the Ubuntu package that installed a library (usrmerge: try /lib and /usr/lib spellings)
  local path="$1" candidate pkg
  for candidate in "$path" "$(readlink -f -- "$path")" "${path#/usr}" "/usr${path#/usr}"; do
    pkg="$(dpkg-query -S -- "$candidate" 2>/dev/null | grep -v '^diversion' | head -n1 | cut -d: -f1 || true)"
    [ -n "$pkg" ] && { printf '%s\n' "$pkg"; return 0; }
  done
  return 1
}

declare -A resolved=()
for lib in "${libs[@]}"; do
  while read -r libname arrow path _; do
    [[ "$arrow" == "=>" ]] || continue
    [[ "$path" == "not" ]] && fail "$(basename "$lib") needs $libname, which is not found (RUNPATH or a missing library)"
    resolved["$libname"]="$path"
  done < <(ldd "$lib")
done

declare -A depends=()
for lib in "${libs[@]}"; do
  while read -r libname; do
    [[ "$own" == *" $libname "* || "$libname" =~ $glibc_re || "$libname" =~ $ffmpeg_re ]] && continue
    path="${resolved[$libname]:-}"
    [ -n "$path" ] || fail "cannot resolve $libname for $(basename "$lib")"
    case "$path" in "$build"/*|/opt/cfa4/*) continue ;; esac
    pkg="$(owner "$path")" || fail "$path ($libname) does not come from an Ubuntu package"
    depends["$pkg"]=1
  done < <(needed "$lib")
done

if (( bundle )); then root="$dest/usr/lib/cfa4/$name"; else root="$dest/opt/cfa4/$name"; fi
install -d "$root" "$dest/usr/share/doc/cfa4-live-studio/libobs"
# lib/ (libraries with their links, the modules) and the doc directory; include/, pkgconfig and cmake files stay out
( cd "$build" && find lib \( -path 'lib/pkgconfig' -o -path 'lib/cmake' \) -prune -o \( -type f -o -type l \) -print0 \
    | xargs -0 cp -a --parents -t "$root" ) || fail "copying $build/lib failed"
# data files the modules read (locale and plugin data), when the build installed any
for dir in share/obs; do [ -d "$build/$dir" ] && { install -d "$root/$dir"; cp -a "$build/$dir/." "$root/$dir/"; }; done
cp -a "$doc/." "$dest/usr/share/doc/cfa4-live-studio/libobs/"
if (( bundle )); then
  # relocatable: the libraries find each other and CFA4's FFmpeg (a sibling of this directory) by $ORIGIN
  # (the FFmpeg bundle is staged by the caller next to this directory in the package tree)
  while IFS= read -r -d '' lib; do
    rel="${lib#"$root"/}"
    depth="$(awk -F/ '{print NF-1}' <<<"$rel")"
    up="$(printf '../%.0s' $(seq 1 "$depth"))"
    # $ORIGIN/<up> is the prefix root (libobs-VERSION); the FFmpeg sits next to it
    patchelf --set-rpath "\$ORIGIN/${up}lib:\$ORIGIN/${up}../$ffmpeg_name/lib" "$lib"
  done < <(find "$root/lib" -type f \( -name '*.so' -o -name '*.so.*' \) -print0)
  printf '%s\n' "The libraries of this bundle are the build of BUILDINFO with one change: their RUNPATH was rewritten to" \
    "\$ORIGIN-relative paths (patchelf), so SHA256SUMS lists the unrelocated build's files." \
    >"$dest/usr/share/doc/cfa4-live-studio/libobs/RELOCATED"
else
  install -d "$root/share/doc"
  ln -sfn "/usr/share/doc/cfa4-live-studio/libobs" "$root/share/doc/libobs"
fi

if [ -n "$depends_out" ]; then
  if (( ${#depends[@]} )); then printf '%s\n' "${!depends[@]}" | sort -u >"$depends_out"; else : >"$depends_out"; fi
fi
echo "staged libobs ($name) in $root"
