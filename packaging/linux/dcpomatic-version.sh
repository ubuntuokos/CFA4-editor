#!/usr/bin/env bash
# Prints the DCP-o-matic release CFA4 ships (e.g. 2.18.51): the DCPOMATIC_VERSION line of
# scripts/dev/build-dcpomatic.sh, the one place it is pinned (plan CFA4-DCPOMATIC-002 K5).
# Used by stage-dcpomatic.sh, package.sh and scripts/release/build-cfa4-four-formats.sh;
# scripts/release/verify_cfa4_packages.py reads the same line.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
v="$(sed -n 's/^DCPOMATIC_VERSION=\([0-9][0-9.]*\)$/\1/p' "$ROOT/scripts/dev/build-dcpomatic.sh")"
[[ "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "dcpomatic-version: no DCPOMATIC_VERSION in scripts/dev/build-dcpomatic.sh" >&2; exit 1; }
printf '%s\n' "$v"
