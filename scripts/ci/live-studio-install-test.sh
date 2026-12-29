#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Install test of the live studio on a clean Ubuntu 26.04 (CFA4-LIVE-STUDIO-001 1.7, S0p, XII.6: "tiszta
# Ubuntu 26.04-re telepítve a cfa4-studio-host elindul").
#
#   scripts/ci/live-studio-install-test.sh TARBALL           runs the test in a fresh ubuntu:26.04 container
#   scripts/ci/live-studio-install-test.sh --inside TARBALL  the test itself (as root, in that container)
#
# TARBALL is the output of `packaging/linux/package.sh --formats "tar live-studio"`: the tarball carries CFA4's
# libobs, the studio host, CFA4's FFmpeg and the list of the Ubuntu packages they load
# (share/doc/cfa4-live-studio/DEPENDS.txt). The test installs them with the tarball's install.sh, checks that
# nothing is missing and that no JPEG XS file is there (D10), and starts the host with the libobs backend under
# Xvfb: its `ready` event must name libobs. It never writes outside the container.
set -euo pipefail

fail() { echo "FAIL: $*" >&2; exit 1; }

if [ "${1:-}" != "--inside" ]; then
  tarball="${1:?usage: $0 TARBALL}"
  [ -f "$tarball" ] || fail "$tarball not found"
  command -v docker >/dev/null || fail "docker is required"
  here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  exec docker run --rm \
    -v "$(cd "$(dirname "$tarball")" && pwd)/$(basename "$tarball"):/in/cfa4.tar.gz:ro" \
    -v "$here/live-studio-install-test.sh:/in/test.sh:ro" \
    ubuntu:26.04 bash /in/test.sh --inside /in/cfa4.tar.gz
fi

tarball="${2:?usage: $0 --inside TARBALL}"
. /etc/os-release
[ "${ID:-}" = ubuntu ] && [ "${VERSION_ID:-}" = 26.04 ] || fail "not a clean Ubuntu 26.04 (${PRETTY_NAME:-unknown})"

export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q --no-install-recommends ca-certificates tar gzip xvfb xauth libegl-mesa0 libgl1-mesa-dri libglx-mesa0 \
  libva2 libva-drm2 libdrm2 libgstreamer1.0-0 libgstreamer-plugins-base1.0-0

work="$(mktemp -d)"
tar -xzf "$tarball" -C "$work"
src="$(find "$work" -mindepth 1 -maxdepth 1 -type d | head -n1)"
[ -x "$src/install.sh" ] || fail "the tarball has no install.sh"
deps="$src/share/doc/cfa4-live-studio/DEPENDS.txt"
[ -f "$deps" ] || fail "the tarball has no share/doc/cfa4-live-studio/DEPENDS.txt (built without live-studio?)"
# the Ubuntu packages libobs and its modules load, from the package build
if [ -s "$deps" ]; then xargs -a "$deps" apt-get install -y -q --no-install-recommends; fi

prefix=/opt/cfa4-install-test
bash "$src/install.sh" --prefix "$prefix"

host="$prefix/bin/cfa4-studio-host"
[ -x "$host" ] || fail "$host was not installed"
obs="$(find "$prefix/lib/cfa4" -mindepth 1 -maxdepth 1 -type d -name 'libobs-*' | head -n1)"
[ -n "$obs" ] || fail "no libobs under $prefix/lib/cfa4"

# every library and module resolves on the clean system
missing=0
for f in "$host" "$prefix/bin/cfa4-cli" "$obs"/lib/libobs.so.30 "$obs"/lib/obs-modules/core/*.so; do
  if ldd "$f" | grep -q 'not found'; then ldd "$f" | grep 'not found' >&2; echo "missing libraries for $f" >&2; missing=1; fi
done
[ "$missing" = 0 ] || fail "libraries are missing on a clean Ubuntu 26.04 (list them in DEPENDS.txt)"

# D10 / EX-060: no JPEG XS in the installed tree
if find "$prefix" \( -iname '*jpegxs*' -o -iname '*jpeg-xs*' -o -iname '*libjxs*' \) | grep -q .; then
  fail "a JPEG XS file is installed (plan D10)"
fi

# the host creates the ring file itself (--test-create-ring: it only opens an existing ring, the engine makes it)
# the host starts with libobs (no libobs-dir argument: the bundle next to the program is found) and says so
events="$work/events.jsonl"
if ! printf '{"cmd":"quit"}\n' | timeout 90 xvfb-run -a "$host" --frames "$work/ring" --test-create-ring --backend libobs >"$events" 2>"$work/host.err"; then
  cat "$work/host.err" >&2
  fail "cfa4-studio-host exited with an error"
fi
grep -q '"event":"ready"' "$events" && grep -q '"backend":"libobs"' "$events" || { cat "$events" "$work/host.err" >&2; fail "no ready event from the libobs backend"; }
echo "PASS: cfa4-studio-host started with libobs on a clean Ubuntu 26.04"
