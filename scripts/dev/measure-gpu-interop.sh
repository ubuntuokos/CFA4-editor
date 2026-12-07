#!/usr/bin/env bash
# CFA4-GPU-INTEROP-001 M5: decoded pictures through the host (today) vs kept on the GPU, through
# the GPU compositor of an export, on the owner's reference machine (docs/development/
# reference-machine.md: the RTX A4000 is the compute card). Ubuntu 26.04 Linux AMD64 with the
# NVIDIA driver; run locally, never on a hosted CI runner. No installs or downloads.
#
#   cargo build --release -p cfa4-cli
#   bash scripts/dev/measure-gpu-interop.sh [--identity-only] [report.md]
#
# Fixtures: the H.264 8-bit and HEVC Main 10, 1080p and 2160p files of
# scripts/dev/measure-nvdec-cuarray.sh (target/fixtures/nvdec-cuarray/, reused when present).
# Each run is one `cfa4-cli run` of a fresh session: hardware decoding on, `playback.gpuInterop`
# off or on, the file imported (item 1 of the fresh project), a sequence made from it, its first
# FRAMES frames exported with GPU rendering, then `perf.stats` (the decoder and interop counters of
# the run).
#   N3 – bit identity: PNG export, both modes; the SHA-256 of every exported file must match, the
#        on-mode run must have kept its pictures on the GPU and the off-mode run none.
#   N6 – speed: H.264 export (NVENC) RUNS times per file and mode, the order alternating; wall
#        time, CPU time and peak RSS from /usr/bin/time, and the counters of each run.
# The report goes to docs/audit/gpu-interop-{identity|measure}-<UTC time>.md; the script fails after
# writing it when N3 does not hold or a run left its path.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
die() { echo "CFA4 GPU INTEROP MEASUREMENT FAILED: $*" >&2; exit 1; }

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || die "Linux AMD64 required"
# shellcheck source=/dev/null
source /etc/os-release
[[ "${ID:-}" == ubuntu && "${VERSION_ID:-}" == 26.04 ]] || die "Ubuntu 26.04 required"
IDENTITY_ONLY=0
if [[ "${1:-}" == --identity-only ]]; then IDENTITY_ONLY=1; shift; fi
[[ "$#" -le 1 ]] || die "usage: bash scripts/dev/measure-gpu-interop.sh [--identity-only] [report.md]"
command -v nvidia-smi >/dev/null 2>&1 || die "missing nvidia-smi"
[[ -r /proc/driver/nvidia/version ]] || die "no NVIDIA kernel driver loaded"
[[ -x /usr/bin/time ]] || die "missing /usr/bin/time"

CLI="${CFA4_CLI_BIN:-target/release/cfa4-cli}"
[[ -x "$CLI" ]] || die "$CLI missing: cargo build --release -p cfa4-cli (or set CFA4_CLI_BIN)"
CLI="$(cd -- "$(dirname -- "$CLI")" && pwd)/$(basename -- "$CLI")"
FFMPEG="${CFA4_FFMPEG_BIN:-$(command -v ffmpeg || true)}"
[[ -x "$FFMPEG" ]] || die "ffmpeg not executable; CFA4_FFMPEG_BIN may override the path"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
version="$("$FFMPEG" -version | awk 'NR == 1 { print $3 }')"
[[ "$version" == "$CFA4_FFMPEG_VERSION" ]] || die "requires ffmpeg $CFA4_FFMPEG_VERSION; found $version"
RUNS="${CFA4_MEASURE_RUNS:-3}"
[[ "$RUNS" =~ ^[1-9][0-9]{0,2}$ ]] || die "CFA4_MEASURE_RUNS must be 1..999, not '$RUNS'"
FRAMES="${CFA4_MEASURE_FRAMES:-120}"
# the fixtures are 12 s at 25 fps
[[ "$FRAMES" =~ ^[1-9][0-9]{0,2}$ && "$FRAMES" -le 300 ]] || die "CFA4_MEASURE_FRAMES must be 1..300, not '$FRAMES'"
SECONDS_OUT="$(python3 -c "print($FRAMES / 25)")"
kind="measure"
[[ "$IDENTITY_ONLY" == 1 ]] && kind="identity"
REPORT="${1:-docs/audit/gpu-interop-$kind-$(date -u +%Y%m%dT%H%M%SZ).md}"

# The compute card: the first GPU whose name has A4000, else GPU 0 (named in the report).
gpu_line="$(nvidia-smi --query-gpu=index,name,driver_version,uuid --format=csv,noheader | awk -F', ' '$2 ~ /A4000/ { print; exit }')"
[[ -n "$gpu_line" ]] || gpu_line="$(nvidia-smi --query-gpu=index,name,driver_version,uuid --format=csv,noheader | head -n 1)"
IFS=',' read -r gpu_index gpu_name driver gpu_uuid <<<"$gpu_line"
gpu_name="${gpu_name# }"
driver="${driver# }"
gpu_uuid="${gpu_uuid# }"
[[ "$gpu_uuid" == GPU-* ]] || die "no GPU UUID from nvidia-smi: '$gpu_line'"
# CUDA (and so NVDEC) on the compute card; the compositor follows it by UUID (CFA4-GPU-INTEROP-001 M1)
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

WORK="$(mktemp -d)"
trap 'rm -rf -- "$WORK"' EXIT

# run <on|off> <file> <png|h264>: one fresh session exporting FRAMES frames into $WORK/out;
# sets TIME_LINE ("wall user sys rss_kib") and COUNTERS ("backend hw fallbacks kept readback")
run() {
    local mode="$1" file="$2" format="$3" interop=false settings script stats
    [[ "$mode" == on ]] && interop=true
    rm -rf -- "$WORK/out"
    mkdir -p "$WORK/out"
    settings='"settings":{"gpuRendering":"auto"}'
    [[ "$format" == h264 ]] && settings='"hardwareEncoding":"auto","settings":{"gpuRendering":"auto"}'
    local target="$WORK/out/frame.png"
    [[ "$format" == h264 ]] && target="$WORK/out/out.mp4"
    script="$WORK/run.jsonl"
    cat >"$script" <<JSONL
{"id":"prefs.set","params":{"values":{"playback.hardwareDecoding":"auto","playback.gpuInterop":$interop}}}
{"id":"file.import","params":{"paths":["$ROOT/$FIX/$file"]}}
{"id":"file.newSequenceFromClip","params":{"items":[1]}}
{"id":"file.exportMedia","params":{"path":"$target","format":"$format","audio":false,"range":"custom","startSeconds":0,"endSeconds":$SECONDS_OUT,$settings,"wait":true}}
{"id":"perf.stats","params":{}}
JSONL
    if ! /usr/bin/time -f '%e %U %S %M' -o "$WORK/time" "$CLI" run "$script" >"$WORK/stdout" 2>"$WORK/stderr"; then
        tail -n 20 "$WORK/stderr" >&2
        die "cfa4-cli run failed ($file, interop $mode, $format)"
    fi
    TIME_LINE="$(tail -n 1 "$WORK/time")"
    stats="$(grep '"perf.stats"' "$WORK/stdout" | tail -n 1)"
    [[ -n "$stats" ]] || stats='{}'
    COUNTERS="$(python3 -c '
import json, sys
line = json.loads(sys.argv[1])
hw = (line.get("result") or {}).get("decode", {}).get("hardware", {})
gi = hw.get("gpuInterop", {})
print(hw.get("backend"), hw.get("frames", 0), hw.get("fallbacks", 0), gi.get("frames", 0), gi.get("fallbacks", 0))
' "$stats")"
}

# check <on|off>: NVDEC decoded on the hardware without falling back; on keeps pictures on the GPU,
# off keeps none
check() {
    local backend hw fallbacks kept readback
    read -r backend hw fallbacks kept readback <<<"$COUNTERS"
    [[ "$backend" == NVDEC && "$hw" -ge "$FRAMES" && "$fallbacks" == 0 ]] || return 1
    if [[ "$1" == on ]]; then [[ "$kept" -gt 0 ]]; else [[ "$kept" == 0 && "$readback" == 0 ]]; fi
}

digest() { (cd "$WORK/out" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -c1-16); }

identity=()
identity_ok=1
for file in "${FILES[@]}"; do
    run off "$file" png
    off_hash="$(digest)"
    off_files="$(find "$WORK/out" -type f | wc -l)"
    check off && off_path=ok || off_path=NO
    run on "$file" png
    on_hash="$(digest)"
    on_counters="$COUNTERS"
    check on && on_path=ok || on_path=NO
    verdict=identical
    if [[ "$off_hash" != "$on_hash" || "$off_files" -eq 0 ]]; then verdict=DIFFERENT; identity_ok=0; fi
    if [[ "$off_path" != ok || "$on_path" != ok ]]; then verdict="$verdict, NOT ALL IN THE EXPECTED PATH"; identity_ok=0; fi
    identity+=("| $file | $off_files | \`$off_hash\` | \`$on_hash\` | $verdict | $on_counters |")
done

rows=()
speed_ok=1
if [[ "$IDENTITY_ONLY" == 0 ]]; then
    for file in "${FILES[@]}"; do
        for r in $(seq 1 "$RUNS"); do
            # alternate which mode goes first, so drift (clocks, heat, caches) does not favour one
            if (( r % 2 )); then order=(off on); else order=(on off); fi
            for position in 0 1; do
                mode="${order[$position]}"
                run "$mode" "$file" h264
                read -r wall user sys rss <<<"$TIME_LINE"
                fps="$(python3 -c "print(round($FRAMES / max(float('$wall'), 1e-3), 1))")"
                path=ok
                check "$mode" || { path="NOT THE EXPECTED PATH"; speed_ok=0; }
                rows+=("| $file | $mode | $r | $((position + 1)) of 2 | $wall | $fps | $user | $sys | $((rss / 1024)) | $path | $COUNTERS |")
            done
        done
    done
fi

mkdir -p "$(dirname -- "$REPORT")"
{
    echo "# Decoded pictures through the host vs kept on the GPU (CFA4-GPU-INTEROP-001 M5)"
    echo
    echo "- Date (UTC): $(date -u +%Y-%m-%dT%H:%MZ); CFA4 $(git rev-parse --short=9 HEAD)"
    echo "- GPU: $gpu_name (nvidia-smi index $gpu_index, CUDA_VISIBLE_DEVICES=$gpu_uuid); driver $driver"
    echo "- Kernel module: \`$kernel_module\`"
    echo "- Method: one \`cfa4-cli run\` per row: hardware decoding, \`playback.gpuInterop\` off or on, the"
    echo "  file's first $FRAMES frames exported with GPU rendering; counters from \`perf.stats\` of the run"
    echo "  (backend, hardware pictures, fallbacks to software, pictures kept on the GPU, read back although wanted)."
    echo
    echo "## N3 – bit identity (PNG export, SHA-256 over every exported file)"
    echo
    echo "| File | Files | interop off | interop on | Result | Counters (on) |"
    echo "|------|-------|-------------|------------|--------|---------------|"
    printf '%s\n' "${identity[@]}"
    echo
    if [[ "$IDENTITY_ONLY" == 0 ]]; then
        echo "## N6 – speed (H.264 export with NVENC, $RUNS runs per file and mode, the order alternating)"
        echo
        echo "| File | Interop | Run | Order | wall s | fps | user s | sys s | peak MiB | Path | Counters |"
        echo "|------|---------|-----|-------|--------|-----|--------|-------|----------|------|----------|"
        printf '%s\n' "${rows[@]}"
    fi
} >"$REPORT"
echo "report: $REPORT"
[[ "$identity_ok" == 1 ]] || die "N3: the exports differ or a run left the expected path (see $REPORT)"
[[ "$speed_ok" == 1 ]] || die "N6: a run left the expected path; its row is marked (see $REPORT)"
