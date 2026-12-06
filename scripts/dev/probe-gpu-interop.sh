#!/usr/bin/env bash
# CFA4-GPU-INTEROP-001 M0: can a decoded NVDEC picture reach a wgpu (Vulkan) buffer through a
# GPU-internal copy, bit for bit (B1), and can imported Vulkan memory be a decoder CUDA array (B2)?
# On the owner's reference machine (docs/development/reference-machine.md: the RTX A4000 is the
# compute card). Ubuntu 26.04 Linux AMD64 with the NVIDIA driver; run locally, never on a hosted CI
# runner. No installs or downloads.
#
#   cargo build --release -p cfa4-cli
#   bash scripts/dev/probe-gpu-interop.sh [report.md]
#
# Fixtures: the same H.264 8-bit and HEVC Main 10, 1080p and 2160p files as
# scripts/dev/measure-nvdec-cuarray.sh (encoded with the pinned FFmpeg's NVENC into
# target/fixtures/nvdec-cuarray/, never committed); existing ones are reused.
# Each file runs `cfa4-cli gpu-interop-probe` (CUDA device 0 is the A4000 through
# CUDA_VISIBLE_DEVICES; the probe finds the Vulkan adapter with the same UUID). The report goes to
# docs/audit/gpu-interop-probe-<UTC time>.md; the script fails after writing it when B1 does not
# work on every file.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
die() { echo "CFA4 GPU INTEROP PROBE FAILED: $*" >&2; exit 1; }

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || die "Linux AMD64 required"
# shellcheck source=/dev/null
source /etc/os-release
[[ "${ID:-}" == ubuntu && "${VERSION_ID:-}" == 26.04 ]] || die "Ubuntu 26.04 required"
[[ "$#" -le 1 ]] || die "usage: bash scripts/dev/probe-gpu-interop.sh [report.md]"
command -v nvidia-smi >/dev/null 2>&1 || die "missing nvidia-smi"
[[ -r /proc/driver/nvidia/version ]] || die "no NVIDIA kernel driver loaded"

CLI="${CFA4_CLI_BIN:-target/release/cfa4-cli}"
[[ -x "$CLI" ]] || die "$CLI missing: cargo build --release -p cfa4-cli (or set CFA4_CLI_BIN)"
FFMPEG="${CFA4_FFMPEG_BIN:-$(command -v ffmpeg || true)}"
[[ -x "$FFMPEG" ]] || die "ffmpeg not executable; CFA4_FFMPEG_BIN may override the path"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
version="$("$FFMPEG" -version | awk 'NR == 1 { print $3 }')"
[[ "$version" == "$CFA4_FFMPEG_VERSION" ]] || die "requires ffmpeg $CFA4_FFMPEG_VERSION; found $version"
FRAMES="${CFA4_PROBE_FRAMES:-8}"
[[ "$FRAMES" =~ ^([1-9]|1[0-6])$ ]] || die "CFA4_PROBE_FRAMES must be 1..16, not '$FRAMES'"
REPORT="${1:-docs/audit/gpu-interop-probe-$(date -u +%Y%m%dT%H%M%SZ).md}"

# The compute card: the first GPU whose name has A4000, else GPU 0 (named in the report).
gpu_line="$(nvidia-smi --query-gpu=index,name,driver_version,uuid --format=csv,noheader | awk -F', ' '$2 ~ /A4000/ { print; exit }')"
[[ -n "$gpu_line" ]] || gpu_line="$(nvidia-smi --query-gpu=index,name,driver_version,uuid --format=csv,noheader | head -n 1)"
IFS=',' read -r gpu_index gpu_name driver gpu_uuid <<<"$gpu_line"
gpu_name="${gpu_name# }"
driver="${driver# }"
gpu_uuid="${gpu_uuid# }"
[[ "$gpu_uuid" == GPU-* ]] || die "no GPU UUID from nvidia-smi: '$gpu_line'"
export CUDA_VISIBLE_DEVICES="$gpu_uuid"
kernel_module="$(head -n 1 /proc/driver/nvidia/version)"

FIX="target/fixtures/nvdec-cuarray/ffmpeg-$CFA4_FFMPEG_VERSION"
mkdir -p "$FIX"
make_fixture() { # name size encoder extra...
    local name="$1" size="$2" encoder="$3" partial
    shift 3
    [[ -s "$FIX/$name" ]] && return 0
    partial="$(mktemp "$FIX/.partial-XXXXXX.mp4")"
    if ! "$FFMPEG" -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=$size:rate=25" -t 12 \
        -c:v "$encoder" "$@" -an "$partial"; then
        rm -f "$partial"
        die "cannot encode $name with $encoder"
    fi
    mv -f "$partial" "$FIX/$name"
}
make_fixture h264_1080p.mp4 1920x1080 h264_nvenc -profile:v high -pix_fmt yuv420p -b:v 20M
make_fixture h264_2160p.mp4 3840x2160 h264_nvenc -profile:v high -pix_fmt yuv420p -b:v 60M
make_fixture hevc10_1080p.mp4 1920x1080 hevc_nvenc -profile:v main10 -pix_fmt p010le -b:v 20M
make_fixture hevc10_2160p.mp4 3840x2160 hevc_nvenc -profile:v main10 -pix_fmt p010le -b:v 60M
FILES=(h264_1080p.mp4 h264_2160p.mp4 hevc10_1080p.mp4 hevc10_2160p.mp4)

all_ok=1
summary=()
sections=()
for file in "${FILES[@]}"; do
    log="$(mktemp)"
    if "$CLI" gpu-interop-probe "$FIX/$file" --frames "$FRAMES" >"$log" 2>&1; then
        verdict="B1 works"
    else
        verdict="B1 DOES NOT WORK"
        all_ok=0
    fi
    b2="$(sed -n 's/.*\*\*B2 (array mapping): \([a-z]*\)\.\*\*.*/\1/p' "$log" | head -n 1)"
    summary+=("| $file | $verdict | ${b2:-?} |")
    # the probe's own report, one heading level down
    sections+=("$(printf '## %s\n\n' "$file"; sed -e '1{/^# /d}' -e 's/^## /### /' "$log")")
    rm -f "$log"
done

{
    printf '# GPU interop probe (CFA4-GPU-INTEROP-001 M0)\n\n'
    printf -- '- Date (UTC): %s; CFA4 %s\n' "$(date -u +%Y-%m-%dT%H:%MZ)" "$(git rev-parse --short=9 HEAD)"
    printf -- '- GPU: %s (nvidia-smi index %s, CUDA_VISIBLE_DEVICES=%s); driver %s\n' "$gpu_name" "$gpu_index" "$gpu_uuid" "$driver"
    printf -- '- Kernel module: `%s`\n' "$kernel_module"
    printf -- '- Method: `cfa4-cli gpu-interop-probe <file> --frames %s` per file\n\n' "$FRAMES"
    printf '## Summary\n\n| File | B1 (GPU-internal copy into a wgpu buffer, bit-identical) | B2 (imported memory as a decoder CUDA array) |\n|------|------|------|\n'
    printf '%s\n' "${summary[@]}"
    printf '\n'
    printf '%s\n\n' "${sections[@]}"
} >"$REPORT"
echo "report: $REPORT"
[[ "$all_ok" == 1 ]] || die "B1 does not work on every file (see $REPORT)"
