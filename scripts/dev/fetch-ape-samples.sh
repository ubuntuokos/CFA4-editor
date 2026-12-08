#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Downloads the four public Monkey's Audio test files of the cfa4-ape oracle tests
# (crates/ape/tests/oracle.rs, crates/codecs/tests/ape_oracle.rs) into target/fixtures/fate/ape
# (or DIR). ffmpeg has no APE encoder, so these real files are the only bit-exactness input. They
# come from FFmpeg's sample archives (https://samples.ffmpeg.org/ and the FATE suite
# https://fate-suite.ffmpeg.org/), each under the fixed name below and checked against the SHA-256
# pinned below. Owner decision 2026-12-08 (docs/plans, APE-orákulum, option A). The samples are
# never committed (R6.4: no large binaries in the repository).
#
#   scripts/dev/fetch-ape-samples.sh [DIR]
#
# The tests read APE_SAMPLES (default: target/fixtures/fate/ape) and skip when it is empty
# (CFA4_REQUIRE_ORACLES=1 makes that a failure).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
dir="${1:-${APE_SAMPLES:-$root/target/fixtures/fate/ape}}"
mkdir -p "$dir"
command -v curl >/dev/null || { echo "missing tool: curl" >&2; exit 1; }

# file name | URL | SHA-256
samples=(
  # version 3.99, level 2000 (A-codecs/lossless: one-minute CD sample, tagged)
  "luckynight.ape|https://samples.ffmpeg.org/A-codecs/lossless/luckynight.ape|6a7b79a6d530e9847c18119d627bd43c8d27dcefb3ec7ec979b9b6306e34ac15"
  # version 3.97, level 2000
  "sh3.ape|https://samples.ffmpeg.org/monkeyaudio/sh3.ape|9b8e89b81a87001648d58dc9ef440a5b9b8c214a4df07bd22776da1ff6e32004"
  # version 3.99, level 2000 (FFmpeg ticket 1662)
  "ticket1662-test.ape|https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket1662/test.ape|2a80d46e8a0271edfa20754bebcfc9a2a146935a7ad8291b652b93d1a4e22769"
  # version 3.99, level 5000 (FFmpeg ticket 1675; ticket 2388 holds the same file)
  "ticket1675-test_2.ape|https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket1675/test_2.ape|5d0060283f59e5c144578755d9fc76cb612621d317031d4b39984a95879575cc"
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
  curl --fail --location --show-error --silent --retry 5 --retry-all-errors --retry-delay 5 \
    --proto '=https' --tlsv1.2 "$url" --output "$part"
  if ! printf '%s  %s\n' "$sha256" "$part" | sha256sum --check --quiet; then
    echo "$name: SHA-256 mismatch; refusing it" >&2
    rm -f "$part"
    exit 1
  fi
  mv -f "$part" "$out"
  trap - EXIT
  echo "$name: downloaded"
done
