#!/usr/bin/env bash
# CFA4 VVC hardware test package (plan CFA4-VVC-PLAN-001, VVC-05; VVC-TEST-013, 014, 015).
#
# One script for every machine. It detects the GPUs that are present, asks each one what it can
# really do, and records PASS, FAIL, NOT_SUPPORTED or SKIP with the reason. Nothing here is tied to
# one GPU model: the decision is made from what the driver and FFmpeg report, and a vendor only
# chooses which FFmpeg hardware paths are tried.
#
#   Intel / AMD  -> VA-API (and QSV on Intel): the driver must list VAProfileVVCMain10 + VLD.
#                   Listed -> the decode must be bit-identical to the CPU decode, else FAIL.
#                   Not listed -> NOT_SUPPORTED (for example Battlemage / Arc B; only Lunar Lake
#                   Xe2-LPG and Xe3 are expected to list it, plan §2 "Hardver").
#   NVIDIA       -> CUDA/NVDEC: no VVC decoder is expected; success is reported as PASS (a
#                   surprise worth recording), failure as NOT_SUPPORTED.
#   No GPU       -> the CPU decode still runs; the hardware cases are SKIP.
#
# Only a FAIL makes the exit code non-zero. NOT_SUPPORTED and SKIP are recorded results
# (plan R1.15: a skipped physical test is written into the project plan with its status).
#
# Usage:  bash scripts/dev/vvc-hw-test.sh [--fixture FILE] [--out DIR]
# Env:    CFA4_FFMPEG_BIN (ffmpeg to test; default: ffmpeg in PATH), CFA4_VVC_FIXTURE,
#         CFA4_VVC_HW_OUT, CFA4_VVC_HW_DRM_ROOT (test hook, default /sys/class/drm).
# No installs, no downloads, no Rust build.
set -uo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
FIXTURE="${CFA4_VVC_FIXTURE:-}"
OUT_BASE="${CFA4_VVC_HW_OUT:-$ROOT/target/audit/vvc-hw}"
DRM_ROOT="${CFA4_VVC_HW_DRM_ROOT:-/sys/class/drm}"
FFMPEG="${CFA4_FFMPEG_BIN:-$(command -v ffmpeg || true)}"
STEP_TIMEOUT="${CFA4_VVC_HW_TIMEOUT:-180}"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --fixture) FIXTURE="${2:?--fixture needs a file}"; shift 2 ;;
        --out) OUT_BASE="${2:?--out needs a directory}"; shift 2 ;;
        -h|--help) sed -n '2,28p' "${BASH_SOURCE[0]}"; exit 0 ;;
        *) echo "usage: bash scripts/dev/vvc-hw-test.sh [--fixture FILE] [--out DIR]" >&2; exit 2 ;;
    esac
done

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
OUT="$OUT_BASE/$STAMP"
mkdir -p "$OUT/logs" || { echo "cannot create $OUT" >&2; exit 2; }
printf 'case\tplan_test\tstatus\tnote\n' > "$OUT/results.tsv"

failures=0
record() { # case plan_test status note
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >> "$OUT/results.tsv"
    printf '%-34s %-14s %-14s %s\n' "$1" "$2" "$3" "$4"
    [[ "$3" == FAIL ]] && failures=$((failures + 1))
    return 0
}

# --- metadata (measuring rule: every record names the machine) --------------------------------
{
    printf 'Date UTC: %s\n' "$(date -u --iso-8601=seconds)"
    printf 'Commit: %s\n' "$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
    printf 'Kernel: %s\n' "$(uname -r)"
    # shellcheck source=/dev/null
    [[ -r /etc/os-release ]] && { . /etc/os-release; printf 'OS: %s\n' "${PRETTY_NAME:-unknown}"; }
    printf 'FFmpeg: %s\n' "${FFMPEG:-none}"
    printf '\n--- lscpu ---\n'; lscpu 2>&1 || true
    printf '\n--- nvidia-smi ---\n'; nvidia-smi 2>&1 || echo "nvidia-smi: not available"
    printf '\n--- vainfo ---\n'; vainfo 2>&1 || echo "vainfo: not available"
    printf '\n--- lspci (display) ---\n'; lspci -nn 2>/dev/null | grep -Ei 'vga|3d|display' || echo "lspci: not available"
} > "$OUT/metadata.txt" 2>&1
echo "CFA4 VVC hardware test, evidence: $OUT"

have_ffmpeg() { [[ -n "$FFMPEG" && -x "$FFMPEG" ]]; }
if have_ffmpeg; then
    "$FFMPEG" -hide_banner -hwaccels  > "$OUT/hwaccels.txt"  2>&1
    "$FFMPEG" -hide_banner -decoders  > "$OUT/decoders.txt"  2>&1
    "$FFMPEG" -hide_banner -encoders  > "$OUT/encoders.txt"  2>&1
else
    : > "$OUT/hwaccels.txt"; : > "$OUT/decoders.txt"; : > "$OUT/encoders.txt"
fi
has_hwaccel() { grep -Fxq "$1" "$OUT/hwaccels.txt"; }
has_decoder() { awk -v n="$1" '$1 ~ /^V/ && $2 == n { f=1 } END { exit !f }' "$OUT/decoders.txt"; }
has_encoder() { awk -v n="$1" '$1 ~ /^V/ && $2 == n { f=1 } END { exit !f }' "$OUT/encoders.txt"; }

# --- GPU detection (VVC-TEST-013) --------------------------------------------------------------
# Lines: vendor|pci_device_id|render_node|name
GPUS=()
detect_gpus() {
    local card dev vendor id node name
    for card in "$DRM_ROOT"/card[0-9]*; do
        [[ -d "$card" && "$(basename "$card")" != *-* ]] || continue
        dev="$card/device"
        [[ -r "$dev/vendor" ]] || continue
        case "$(<"$dev/vendor")" in
            0x8086) vendor=intel ;; 0x10de) vendor=nvidia ;; 0x1002) vendor=amd ;; *) vendor=other ;;
        esac
        id="$(cat "$dev/device" 2>/dev/null || echo unknown)"
        node=""
        for n in "$dev"/drm/renderD*; do [[ -e "$n" ]] && node="/dev/dri/$(basename "$n")"; done
        name="$(lspci -nn -d "$(<"$dev/vendor"):${id#0x}" 2>/dev/null | head -n1 | cut -d' ' -f2- )"
        GPUS+=("$vendor|$id|$node|${name:-unnamed}")
    done
    # Fallback without sysfs DRM (container, driver not loaded): NVIDIA through nvidia-smi.
    if [[ ${#GPUS[@]} -eq 0 ]] && command -v nvidia-smi >/dev/null 2>&1; then
        while IFS= read -r name; do [[ -n "$name" ]] && GPUS+=("nvidia|unknown||$name"); done \
            < <(nvidia-smi --query-gpu=name --format=csv,noheader 2>/dev/null)
    fi
}

# --- fixture ------------------------------------------------------------------------------------
resolve_fixture() {
    [[ -z "$FIXTURE" && -r "$ROOT/target/fixtures/vvc/testsrc-330x202-24f-ip8.266" ]] \
        && FIXTURE="$ROOT/target/fixtures/vvc/testsrc-330x202-24f-ip8.266"
    if [[ -z "$FIXTURE" ]] && have_ffmpeg && has_encoder libvvenc; then
        FIXTURE="$OUT/fixture-1280x720-24f.266"
        "$FFMPEG" -hide_banner -y -f lavfi -i testsrc=size=1280x720:rate=24 -frames:v 24 \
            -pix_fmt yuv420p10le -c:v libvvenc -preset faster "$FIXTURE" \
            > "$OUT/logs/fixture.log" 2>&1 || FIXTURE=""
    fi
    [[ -n "$FIXTURE" && -r "$FIXTURE" ]]
}

pix_bits() { # prints 10 or 8
    local fmt
    fmt="$("${FFMPEG%/*}/ffprobe" -v error -select_streams v:0 -show_entries stream=pix_fmt \
        -of csv=p=0 "$1" 2>/dev/null)"
    [[ "$fmt" == *10* || "$fmt" == *12* ]] && echo 10 || echo 8
}

frame_hashes() { awk '!/^#/ && NF { print $NF }' "$1"; }

# decode_hw <label> <hwaccel> <extra ffmpeg args...> -> 0 equal to CPU, 1 decode failed, 2 differs
decode_hw() {
    local label="$1" accel="$2"; shift 2
    local fmt=nv12 log="$OUT/logs/$label.log"
    [[ "$BITS" == 10 ]] && fmt=p010le
    timeout "$STEP_TIMEOUT" "$FFMPEG" -hide_banner -v error -y "$@" -hwaccel "$accel" \
        -hwaccel_output_format "$accel" -i "$FIXTURE" -vf "hwdownload,format=$fmt" -f framemd5 \
        "$OUT/$label.md5" > "$log" 2>&1 || return 1
    [[ "$(frame_hashes "$OUT/$label.md5" | wc -l)" -gt 0 ]] || return 1
    [[ "$(frame_hashes "$OUT/$label.md5")" == "$(frame_hashes "$OUT/cpu-$fmt.md5")" ]] || return 2
}
last_error() { tail -n 1 "$1" 2>/dev/null | cut -c1-160; }

cpu_reference() { # writes cpu-<fmt>.md5; return 0 ok
    local fmt=nv12
    [[ "$BITS" == 10 ]] && fmt=p010le
    timeout "$STEP_TIMEOUT" "$FFMPEG" -hide_banner -v error -y -i "$FIXTURE" -vf "format=$fmt" \
        -f framemd5 "$OUT/cpu-$fmt.md5" > "$OUT/logs/cpu-reference.log" 2>&1 \
        && [[ "$(frame_hashes "$OUT/cpu-$fmt.md5" | wc -l)" -gt 0 ]]
}

hw_case() { # label plan_test accel advertised(1/0 = failure is a FAIL) note-prefix [extra args]
    local label="$1" test="$2" accel="$3" strict="$4" prefix="$5"; shift 5
    if ! has_hwaccel "$accel"; then
        record "$label" "$test" SKIP "$prefix: this FFmpeg has no '$accel' hwaccel"; return
    fi
    decode_hw "$label" "$accel" "$@"; local rc=$?
    case "$rc" in
        0) record "$label" "$test" PASS "$prefix: hardware decode is bit-identical to the CPU decode" ;;
        2) record "$label" "$test" FAIL "$prefix: hardware decode differs from the CPU decode" ;;
        *) if [[ "$strict" == 1 ]]; then
               record "$label" "$test" FAIL "$prefix: the driver lists VVC but the decode failed: $(last_error "$OUT/logs/$label.log")"
           else
               record "$label" "$test" NOT_SUPPORTED "$prefix: $(last_error "$OUT/logs/$label.log")"
           fi ;;
    esac
}

# --- run ---------------------------------------------------------------------------------------
detect_gpus
if [[ ${#GPUS[@]} -eq 0 ]]; then
    record gpu-detect VVC-TEST-013 SKIP "no GPU found (no DRM device, no nvidia-smi); only the CPU path is checked"
else
    for g in "${GPUS[@]}"; do
        IFS='|' read -r v i _ n <<< "$g"
        record "gpu-detect-$v" VVC-TEST-013 PASS "$v device $i: $n"
    done
fi

CPU_OK=0
if ! have_ffmpeg; then
    record cpu-decode VVC-TEST-014 SKIP "ffmpeg not found (CFA4_FFMPEG_BIN may name it)"
elif ! has_decoder vvc; then
    record cpu-decode VVC-TEST-014 SKIP "this FFmpeg has no vvc decoder (needs FFmpeg 7.1 or newer)"
elif ! resolve_fixture; then
    record cpu-decode VVC-TEST-014 SKIP "no VVC fixture (give --fixture FILE, or an FFmpeg with libvvenc)"
else
    BITS="$(pix_bits "$FIXTURE")"
    if cpu_reference; then
        CPU_OK=1
        record cpu-decode VVC-TEST-014 PASS "CPU reference decode of $(basename "$FIXTURE"), ${BITS}-bit"
    else
        record cpu-decode VVC-TEST-014 FAIL "the CPU decode failed: $(last_error "$OUT/logs/cpu-reference.log")"
    fi
fi

for g in "${GPUS[@]:-}"; do
    [[ -n "$g" ]] || continue
    IFS='|' read -r vendor devid node name <<< "$g"
    tag="$vendor-${devid#0x}"
    if [[ "$CPU_OK" != 1 ]]; then
        record "hw-decode-$tag" VVC-TEST-014 SKIP "no CPU reference to compare with"; continue
    fi
    case "$vendor" in
        intel|amd)
            if [[ -z "$node" ]]; then
                record "hw-decode-$tag" VVC-TEST-014 SKIP "no render node for $name"; continue
            fi
            if ! command -v vainfo >/dev/null 2>&1; then
                record "hw-decode-$tag" VVC-TEST-014 SKIP "vainfo not installed (package vainfo)"; continue
            fi
            vainfo --display drm --device "$node" > "$OUT/logs/vainfo-$tag.log" 2>&1
            if grep -Eq 'VAProfileVVCMain10[[:space:]]*:[[:space:]]*VAEntrypointVLD' "$OUT/logs/vainfo-$tag.log"; then
                hw_case "hw-decode-vaapi-$tag" VVC-TEST-014 vaapi 1 "$name" -hwaccel_device "$node"
                [[ "$vendor" == intel ]] && \
                    hw_case "hw-decode-qsv-$tag" VVC-TEST-014 qsv 0 "$name (QSV)"
            else
                record "hw-decode-vaapi-$tag" VVC-TEST-014 NOT_SUPPORTED \
                    "$name: the driver does not list VAProfileVVCMain10 (only Lunar Lake Xe2-LPG and Xe3 do)"
            fi ;;
        nvidia)
            if ! command -v nvidia-smi >/dev/null 2>&1; then
                record "hw-decode-$tag" VVC-TEST-014 SKIP "nvidia-smi not installed (no NVIDIA driver)"; continue
            fi
            hw_case "hw-decode-cuda-$tag" VVC-TEST-014 cuda 0 "$name (NVDEC)" ;;
        *) record "hw-decode-$tag" VVC-TEST-014 SKIP "$name: no hardware path for this vendor" ;;
    esac
done

# Hardware encode (VVC-TEST-015): no GPU vendor ships a VVC encoder; any FFmpeg encoder that
# names VVC and a hardware API would change that, so list them.
enc="$(awk '$1 ~ /^V/ && ($2 ~ /(vvc|h266).*(vaapi|nvenc|qsv|amf|vulkan)|(vaapi|nvenc|qsv|amf|vulkan).*(vvc|h266)/) { print $2 }' "$OUT/encoders.txt" | paste -sd, -)"
if ! have_ffmpeg; then
    record hw-encode VVC-TEST-015 SKIP "ffmpeg not found"
elif [[ -z "$enc" ]]; then
    record hw-encode VVC-TEST-015 NOT_SUPPORTED "this FFmpeg lists no hardware VVC encoder"
else
    record hw-encode VVC-TEST-015 SKIP "hardware VVC encoder(s) present ($enc): no encode test is defined yet, add one to the plan"
fi

echo
echo "Results: $OUT/results.tsv  (metadata: $OUT/metadata.txt)"
echo "Record NOT_SUPPORTED and SKIP rows in the CFA4-VVC-PLAN-001 plan file (R1.15)."
if [[ "$failures" -gt 0 ]]; then echo "RESULT: $failures FAIL"; exit 1; fi
echo "RESULT: no FAIL"
