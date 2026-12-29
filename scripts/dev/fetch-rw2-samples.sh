#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Downloads the public Panasonic RW2 test samples of the FFmpeg RW2 tests (F2d,
# docs/plans/CFA4-FFMPEG-9.1-001.md; crates/ffmpeg/src/rw2.rs) into target/fixtures/rw2 (or DIR).
# Every file comes from the RawDB archive (rawdb.dnglab.org, the successor of raw.pixls.us, which is down) under
# the CC0 1.0 public domain dedication (RawDB lists the licence per file), and is checked against the SHA-256 pinned below. The samples are
# never committed (docs/testing.md: no media in the repository).
#
#   scripts/dev/fetch-rw2-samples.sh [DIR]
#
# The samples are mirrored in the CFA4-editor release `rw2-samples-cc0-1` (same file names, same
# SHA-256, CC0 1.0); the script takes them from there first (CFA4_RW2_MIRROR overrides the base URL)
# and falls back to the original RawDB download when the mirror does not have a file. Either way the SHA-256 below decides. The mirror is made by the manual
# workflow `rw2-mirror` (.github/workflows/rw2-mirror.yml).
#
# The tests read CFA4_RW2_SAMPLES (default: target/fixtures/rw2) and skip when a sample is missing
# (CFA4_REQUIRE_ORACLES=1 makes that a failure).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
dir="${1:-${CFA4_RW2_SAMPLES:-$root/target/fixtures/rw2}}"
mkdir -p "$dir"
mirror="${CFA4_RW2_MIRROR:-https://github.com/ubuntuokos/CFA4-editor/releases/download/rw2-samples-cc0-1}"
command -v curl >/dev/null || { echo "missing tool: curl" >&2; exit 1; }

# file name | RawDB URL | SHA-256
samples=(
  # Panasonic DC-GH6, 4:3 (16-bit raw, RawFormat 8): decoded by FFmpeg
  "DC-GH6.rw2|https://rawdb.dnglab.org/api/download/Panasonic/DC-GH6/raw_modes/DC-GH6_ISO_800_8fmt_4x3.RW2|1fb50959356e25d836ce8ba051decb2281f0351654f7c7d3f5da697383ff6e15"
  # Panasonic DC-S5M2, 3:2: decoded by FFmpeg
  "DC-S5M2.rw2|https://rawdb.dnglab.org/api/download/Panasonic/DC-S5M2/raw_modes/DC-S5M2_3x2.RW2|14a4acd1680f5819ddbc03990c9a8c5ebd0ba4f4a83dddeb6b59bcb8a8a40b51"
  # Panasonic DMC-LX7 (RawFormat 4): FFmpeg does not decode it; the tests expect a clear error
  "DMC-LX7.rw2|https://rawdb.dnglab.org/api/download/Panasonic/DMC-LX7/raw_modes/DMC-LX7_ISO_100_Panasonic%20RAW%201_3648x2736.RW2|c2a8ca64c8d8d520ec2040a6e74ca51c8ed0d353a48f99235744f9ecf7424fc8"
)

for entry in "${samples[@]}"; do
  IFS='|' read -r name url sha256 <<<"$entry"
  out="$dir/$name"
  if [[ -f "$out" ]] && printf '%s  %s\n' "$sha256" "$out" | sha256sum --check --quiet --status; then
    echo "$name: present"
    continue
  fi
  part="$out.part.$$"
  trap 'rm -f "$part"' EXIT
  got=0
  for src in "$mirror/$name" "$url"; do
    rm -f "$part"
    if curl --fail --location --show-error --silent --retry 3 --retry-all-errors --retry-delay 5 \
      --connect-timeout 20 --max-time 300 --proto '=https' --tlsv1.2 "$src" --output "$part" &&
      printf '%s  %s\n' "$sha256" "$part" | sha256sum --check --quiet --status; then
      got=1
      break
    fi
    echo "$name: not usable from $src" >&2
  done
  if [[ $got -ne 1 ]]; then
    echo "$name: no source gave a file with the pinned SHA-256; refusing" >&2
    rm -f "$part"
    exit 1
  fi
  mv -f "$part" "$out"
  trap - EXIT
  echo "$name: downloaded"
done
