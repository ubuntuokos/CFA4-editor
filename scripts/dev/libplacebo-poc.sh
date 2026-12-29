#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 F2, step 1: the physical R0 repeat of the FFmpeg libplacebo
# filter on the reference machine's compute GPU (docs/plans/CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001.md,
# chapters 12.2, 13.5). Measurement only: nothing is installed, no CFA4 code or build is changed.
#
# Two cases, each 8 frames of a synthetic 640x360 clip, framehash as evidence:
#   plain    libplacebo makes its own Vulkan device (as scripts/dev/recheck-libplacebo.sh);
#   inherit  FFmpeg's Vulkan device is chosen by index, frames are uploaded to it and libplacebo
#            uses it with inherit_device=1 (an option of the pinned FFmpeg, see packaging/ffmpeg-version.env).
# A case passes only if every "Device Name:" line libplacebo logs for the device in use is GPU_NAME (a name
# merely listed in the log proves nothing) and 8 real output frames exist. A failure is never reported as a CPU-fallback pass (R6.3).
#
# F2/2 (plan chapter 17.3, D-G15): with LIBPLACEBO_EXTRA=1 three more cases run after the two above, with the same
# pass criterion (the device libplacebo logs is GPU_NAME, 8 real frames). They never change the exit status of the
# two base cases; their result is only in results.tsv and the last line.
#   inherit-vk<N>-nv12   format=nv12 before hwupload (N = LIBPLACEBO_EXTRA_VK, default 1 = the A4000 in Vulkan order)
#   inherit-vk<N>-rgba   format=rgba before hwupload
#   plain-gpu<N>         the plain case with libplacebo's own device selection (gpu=N), if this build has the option
#
# Usage: GPU_NAME="NVIDIA RTX A4000" [LIBPLACEBO_EXTRA=1 [LIBPLACEBO_EXTRA_VK=1]] \
#        bash scripts/dev/libplacebo-poc.sh [output-dir]
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
die() { echo "CFA4 LIBPLACEBO POC FAILED: $*" >&2; exit 1; }

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || die "Linux x86_64 required"
# shellcheck source=/dev/null
source /etc/os-release
[[ "${ID:-}" == ubuntu && "${VERSION_ID:-}" == 26.04 ]] || die "Ubuntu 26.04 required"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"

GPU_NAME="${GPU_NAME:-}"
[[ -n "$GPU_NAME" ]] || die "set GPU_NAME to the exact GPU name (for example \"NVIDIA RTX A4000\")"
FFMPEG="${CFA4_FFMPEG_BIN:-$(command -v ffmpeg || true)}"
[[ -x "$FFMPEG" ]] || die "ffmpeg not found (set CFA4_FFMPEG_BIN)"
version="$("$FFMPEG" -version | awk 'NR == 1 { print $3 }')"
[[ "$version" == "$CFA4_FFMPEG_VERSION" ]] || die "FFmpeg $CFA4_FFMPEG_VERSION required, found $version"
# Capture first: `ffmpeg … | grep -q` under pipefail fails when grep exits early and ffmpeg gets SIGPIPE.
filters="$("$FFMPEG" -hide_banner -filters 2>/dev/null || true)"
grep -Eq '[[:space:]]libplacebo[[:space:]]' <<<"$filters" || die "this FFmpeg build has no libplacebo filter"
inherit_help="$("$FFMPEG" -hide_banner -h filter=libplacebo 2>&1)"
grep -q 'inherit_device' <<<"$inherit_help" || die "this FFmpeg build's libplacebo has no inherit_device option"

OUT="${1:-target/audit/libplacebo-poc/$(date -u +%Y%m%dT%H%M%SZ)}"
mkdir -p "$OUT"
{
    printf 'Date UTC: %s\n' "$(date -u --iso-8601=seconds)"
    printf 'Git SHA: %s\n' "$(git rev-parse HEAD)"
    printf 'FFmpeg: %s %s\n' "$(readlink -f -- "$FFMPEG")" "$version"
    sha256sum -- "$FFMPEG"
    printf 'GPU_NAME: %s\n' "$GPU_NAME"
    command -v nvidia-smi >/dev/null 2>&1 &&
        nvidia-smi --query-gpu=index,name,driver_version,memory.total --format=csv,noheader
    "$FFMPEG" -hide_banner -h filter=libplacebo 2>&1 | grep -E 'inherit_device|libplacebo' | head -n 5
} > "$OUT/metadata.txt" 2>&1 || true

SRC="$OUT/source.mkv"
"$FFMPEG" -nostdin -hide_banner -loglevel error -y \
    -f lavfi -i "testsrc2=size=640x360:rate=25:duration=0.32" -frames:v 8 -c:v mpeg4 "$SRC" ||
    die "cannot create the synthetic source"

RESULTS="$OUT/results.tsv"
printf 'case\tresult\tdetail\n' > "$RESULTS"
overall=0

# frames_ok HASHFILE: the number of real frame lines in a framehash file.
frames_ok() { awk '!/^#/ && NF { n++ } END { print n+0 }' "$1"; }

run_case() { # name, vulkan device index or "-", filter chain
    local name="$1" index="$2" chain="$3" log="$OUT/$1.log" hash="$OUT/$1.framehash" args=()
    [[ "$index" == - ]] || args=(-init_hw_device "vulkan=vk:$index" -filter_hw_device vk)
    {
        printf 'COMMAND:'
        printf ' %q' "$FFMPEG" -nostdin -hide_banner -loglevel debug -y "${args[@]}" -i "$SRC" -an \
            -frames:v 8 -vf "$chain" -f framehash "$hash"
        printf '\n'
    } > "$log"
    if ! "$FFMPEG" -nostdin -hide_banner -loglevel debug -y "${args[@]}" -i "$SRC" -an \
        -frames:v 8 -vf "$chain" -f framehash "$hash" >> "$log" 2>&1; then
        printf '%s\tFAIL\tffmpeg exited with an error (see %s)\n' "$name" "$log" >> "$RESULTS"
        return 1
    fi
    local n
    n="$(frames_ok "$hash")"
    if [[ "$n" != 8 ]]; then
        printf '%s\tFAIL\t%s output frames, expected 8\n' "$name" "$n" >> "$RESULTS"
        return 1
    fi
    # The log lists every Vulkan device, so a name in the log proves nothing. libplacebo prints one
    # "Device Name:" line for the device it actually uses; every such line must be GPU_NAME exactly.
    local used
    used="$(sed -n 's/.*Device Name: //p' "$log" | sort -u | paste -sd ';' -)"
    if [[ -z "$used" ]]; then
        printf '%s\tFAIL\tno "Device Name:" line in the log: the device in use is not proven\n' "$name" >> "$RESULTS"
        return 1
    fi
    if [[ "$used" != "$GPU_NAME" ]]; then
        printf '%s\tFAIL\tused device: %s (expected %s); 8 frames were produced there, not on the expected GPU\n' \
            "$name" "$used" "$GPU_NAME" >> "$RESULTS"
        return 1
    fi
    # inherit_device must really reuse FFmpeg's device; FFmpeg logs this when it creates a new context.
    if [[ "$name" == inherit-* ]] && grep -Fq 'Cannot reuse context' "$log"; then
        printf '%s\tFAIL\tlibplacebo did not inherit the device ("Cannot reuse context")\n' "$name" >> "$RESULTS"
        return 1
    fi
    printf '%s\tPASS\t8 frames, device in use: %s\n' "$name" "$used" >> "$RESULTS"
}

run_case plain - "libplacebo=w=320:h=180:format=yuv420p" || overall=1

# Try the Vulkan devices by index; the first one whose log names GPU_NAME is the case's result.
found=0
for index in 0 1 2 3; do
    if run_case "inherit-vk$index" "$index" \
        "hwupload,libplacebo=w=320:h=180:format=yuv420p:inherit_device=1,hwdownload,format=yuv420p"; then
        found=1
        break
    fi
done
[[ "$found" == 1 ]] || overall=1

extra_fail=0
if [[ "${LIBPLACEBO_EXTRA:-0}" == 1 ]]; then
    xvk="${LIBPLACEBO_EXTRA_VK:-1}"
    [[ "$xvk" =~ ^[0-3]$ ]] || die "LIBPLACEBO_EXTRA_VK must be 0..3"
    run_case "inherit-vk$xvk-nv12" "$xvk" \
        "format=nv12,hwupload,libplacebo=w=320:h=180:format=nv12:inherit_device=1,hwdownload,format=nv12" ||
        extra_fail=1
    run_case "inherit-vk$xvk-rgba" "$xvk" \
        "format=rgba,hwupload,libplacebo=w=320:h=180:format=rgba:inherit_device=1,hwdownload,format=rgba" ||
        extra_fail=1
    if grep -Eq '^[[:space:]]+gpu[[:space:]]' <<<"$inherit_help"; then
        run_case "plain-gpu$xvk" - "libplacebo=gpu=$xvk:w=320:h=180:format=yuv420p" || extra_fail=1
    else
        printf 'plain-gpu%s\tFAIL\tthis FFmpeg build'"'"'s libplacebo has no "gpu" option\n' "$xvk" >> "$RESULTS"
        extra_fail=1
    fi
fi

cat "$RESULTS"
if [[ "${LIBPLACEBO_EXTRA:-0}" == 1 ]]; then
    printf 'EXTRA cases (F2/2): %s\n' "$([[ "$extra_fail" == 0 ]] && echo 'all PASS' || echo 'at least one FAIL, see results.tsv')"
fi
if [[ "$overall" == 0 ]]; then
    printf 'PASS: both cases ran on %s. Evidence: %s\n' "$GPU_NAME" "$OUT"
else
    printf 'FAIL: see %s (logs and framehash files next to it). Not a pass.\n' "$RESULTS" >&2
    exit 1
fi
