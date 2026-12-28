#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 v1.13, chapter 19 (F5, D-G18): read-only proof that a built
# package carries no GPUOpen/ROCm component: no OIDN, libplacebo, AMD SMI or ROCm/HIP file and no such
# dependency (R4.7, D-G11, chapter 18). Nothing is installed, extracted to disk or run.
#
# Usage: check-gpuopen-packaging.sh PACKAGE...   (.deb, tar archive, or an unpacked directory)
#        check-gpuopen-packaging.sh --self-test
# Exit 0: every checked package is clean (a skipped one is printed as SKIP, never as PASS);
#      1: a forbidden file or dependency was found; 2: nothing could be checked, or bad usage.
set -euo pipefail

# File base names (case-insensitive) that must not be shipped.
FILES='(^|/)(lib)?(oidn[a-z_]*|openimagedenoise[a-z_]*|placebo|amd[-_]?smi|amdhip64|rocm[a-z_]*|rocdecode|rpp|migraphx[a-z_]*|miopen)[^/]*$'
FILES_EXTRA='(^|/)(oidnDenoise|oidnBenchmark|amd-smi|amdsmi|rocminfo)$'
# Package names that must not appear in Depends, Pre-Depends, Recommends or Suggests.
DEPS='(^|[^a-z0-9])(libopenimagedenoise[a-z0-9.-]*|libplacebo[a-z0-9.-]*|amd-?smi[a-z0-9.-]*|rocm[a-z0-9.-]*|libamdhip64[a-z0-9.-]*|hip-runtime[a-z0-9.-]*)([^a-z0-9]|$)'

fails=0 checked=0
note() { printf '%s\n' "$*"; }

scan_list() { # label, listing on stdin
    local label="$1" hits
    hits="$(grep -Eio "$FILES" || true)"
    hits+=$'\n'"$(grep -Eio "$FILES_EXTRA" <<<"${LISTING:-}" || true)"
    hits="$(grep -v '^$' <<<"$hits" | sort -u || true)"
    if [[ -n "$hits" ]]; then
        note "FAIL  $label: forbidden file(s):"; sed 's/^/        /' <<<"$hits"
        return 1
    fi
}

check_one() {
    local pkg="$1" listing
    case "$pkg" in
    *.deb)
        command -v dpkg-deb >/dev/null || { note "SKIP  $pkg: dpkg-deb not found"; return 0; }
        listing="$(dpkg-deb -c "$pkg" | awk '{ $1=$2=$3=$4=$5=""; sub(/^ +/, ""); print }')"
        local rc=0 deps
        LISTING="$listing" scan_list "$pkg" <<<"$listing" || rc=1
        deps="$(dpkg-deb -f "$pkg" Depends Pre-Depends Recommends Suggests 2>/dev/null || true)"
        if grep -Eiq "$DEPS" <<<"$deps"; then
            note "FAIL  $pkg: forbidden dependency:"; grep -Eio "$DEPS" <<<"$deps" | sort -u | sed 's/^/        /'
            rc=1
        fi
        checked=$((checked + 1))
        [[ "$rc" == 0 ]] && note "PASS  $pkg: no GPUOpen/ROCm file or dependency"
        return "$rc" ;;
    *.tar | *.tar.gz | *.tgz | *.tar.xz | *.tar.zst | *.tar.bz2)
        listing="$(tar -tf "$pkg")"
        checked=$((checked + 1))
        if LISTING="$listing" scan_list "$pkg" <<<"$listing"; then note "PASS  $pkg: no GPUOpen/ROCm file"; else return 1; fi ;;
    *)
        if [[ -d "$pkg" ]]; then
            listing="$(cd "$pkg" && find . -mindepth 1 | sed 's|^\./||')"
            checked=$((checked + 1))
            if LISTING="$listing" scan_list "$pkg" <<<"$listing"; then note "PASS  $pkg: no GPUOpen/ROCm file"; else return 1; fi
        else
            note "SKIP  $pkg: not a .deb, tar archive or directory (an AppImage or Flatpak bundle is not run or unpacked here; point the script at the unpacked AppDir or build directory)"
        fi ;;
    esac
}

self_test() {
    local t
    t="$(mktemp -d)"
    trap 'rm -rf "$t"' RETURN
    mkdir -p "$t/clean/usr/lib" "$t/dirty/usr/lib/cfa4"
    : > "$t/clean/usr/lib/libfoo.so"
    : > "$t/dirty/usr/lib/cfa4/libOpenImageDenoise.so.2"
    tar -C "$t/clean" -cf "$t/clean.tar" .
    tar -C "$t/dirty" -cf "$t/dirty.tar" .
    "$0" "$t/clean.tar" "$t/clean" >/dev/null || { echo "self-test: clean package must PASS" >&2; return 1; }
    if "$0" "$t/dirty.tar" >/dev/null 2>&1; then echo "self-test: planted libOpenImageDenoise must FAIL" >&2; return 1; fi
    if "$0" "$t/dirty" >/dev/null 2>&1; then echo "self-test: planted file in a directory must FAIL" >&2; return 1; fi
    if "$0" "$t/none.AppImage" >/dev/null 2>&1; then echo "self-test: only skipped inputs must exit 2, not 0" >&2; return 1; fi
    echo "self-test: ok"
}

[[ $# -ge 1 ]] || { echo "usage: $0 PACKAGE... | --self-test" >&2; exit 2; }
if [[ "$1" == --self-test ]]; then self_test; exit $?; fi
for pkg in "$@"; do check_one "$pkg" || fails=1; done
[[ "$fails" == 0 ]] || { note "FAIL: a GPUOpen/ROCm component is in the package (R4.7)"; exit 1; }
[[ "$checked" -gt 0 ]] || { note "nothing could be checked (all inputs skipped): not a pass"; exit 2; }
note "PASS: $checked package(s) checked"
