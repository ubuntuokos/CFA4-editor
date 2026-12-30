#!/usr/bin/env bash
# CFA4-FFMPEG-9.1-001 F2a, X1: speed and quality of FFmpeg's `apv_vulkan` encoder against CFA4's own CPU APV encoder.
# Measurement only; no product code uses the result until the owner decides D17 (docs/plans, IV/a).
#
# Run on the reference machine (docs/development/reference-machine.md: RTX A4000 is the compute card), not on a
# hosted runner. Pick the Vulkan device with CFA4_APV_VULKAN_DEVICE (index or name, FFmpeg -init_hw_device syntax;
# default 0). CFA4_APV_GPU=off measures only the CPU baseline (no Vulkan needed).
# Knobs: CFA4_APV_FRAMES (default 60), CFA4_APV_QP (default 12), CFA4_APV_SIZES ("1920x1080 3840x2160"),
#        CFA4_APV_PROFILES ("422-10 444-10"), CFA4_APV_SOURCE (a clip to use instead of FFmpeg's synthetic testsrc2).
# Output: target/audit/apv-vulkan/<stamp>/results.tsv and logs/. Per case: frames per second of both encoders, the
# speed-up, the size of both streams and the PSNR of each stream's decode against the source (both decoded by FFmpeg).
# The bit-exactness check of our decoder against FFmpeg's reading of apv_vulkan streams is the oracle test, run last.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
die() { echo "CFA4 APV VULKAN MEASURE FAILED: $*" >&2; exit 1; }

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || die "Linux AMD64 required"
[[ "$#" -eq 0 ]] || die "usage: bash scripts/dev/measure-apv-vulkan.sh"
for program in cargo python3; do
    command -v "$program" >/dev/null 2>&1 || die "missing $program"
done

FFMPEG="${CFA4_FFMPEG_BIN:-$(command -v ffmpeg || true)}"
[[ -x "$FFMPEG" ]] || die "ffmpeg not executable; CFA4_FFMPEG_BIN may override the path"
# shellcheck source=packaging/ffmpeg-version.env
. "$ROOT/packaging/ffmpeg-version.env"
version="$("$FFMPEG" -version | awk 'NR == 1 { print $3 }')"
[[ "$(printf '%s\n%s\n' "$CFA4_FFMPEG_MIN_VERSION" "$version" | sort -V | head -n 1)" == "$CFA4_FFMPEG_MIN_VERSION" ]] ||
    die "needs ffmpeg $CFA4_FFMPEG_MIN_VERSION or newer; found $version"

GPU="${CFA4_APV_GPU:-on}"
DEVICE="${CFA4_APV_VULKAN_DEVICE:-0}"
FRAMES="${CFA4_APV_FRAMES:-60}"
QP="${CFA4_APV_QP:-12}"
SIZES="${CFA4_APV_SIZES:-1920x1080 3840x2160}"
PROFILES="${CFA4_APV_PROFILES:-422-10 444-10}"
SOURCE="${CFA4_APV_SOURCE:-}"
[[ "$FRAMES" =~ ^[0-9]+$ && "$QP" =~ ^[0-9]+$ ]] || die "CFA4_APV_FRAMES and CFA4_APV_QP must be numbers"
if [[ "$GPU" == on ]]; then
    "$FFMPEG" -hide_banner -encoders 2>/dev/null | grep -q apv_vulkan || die "this ffmpeg has no apv_vulkan encoder"
fi

pix_fmt() {
    case "$1" in
        422-10) echo yuv422p10le ;;
        422-12) echo yuv422p12le ;;
        444-10) echo yuv444p10le ;;
        444-12) echo yuv444p12le ;;
        *) die "profile $1 is not measured (4:4:4:4 and 4:0:0 are left out)" ;;
    esac
}

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
OUT="${CFA4_APV_AUDIT_DIR:-$ROOT/target/audit/apv-vulkan}/$STAMP"
WORK="$OUT/work"
mkdir -p "$OUT/logs" "$WORK"
printf 'CFA4 APV Vulkan measurement: %s\n' "$OUT"
{
    echo "ffmpeg: $version ($FFMPEG)"
    echo "vulkan device: $DEVICE (gpu path: $GPU)"
    echo "frames: $FRAMES, qp: $QP, source: ${SOURCE:-testsrc2}"
    command -v nvidia-smi >/dev/null 2>&1 && nvidia-smi -L || true
    uname -srm
} | tee "$OUT/environment.txt"

cargo build --release -p cfa4-apv --example apv_bench >"$OUT/logs/build.log" 2>&1 || die "cargo build failed (see $OUT/logs/build.log)"
BENCH="${CARGO_TARGET_DIR:-$ROOT/target}/release/examples/apv_bench"
[[ -x "$BENCH" ]] || die "missing $BENCH"

# wall-clock seconds of a command (its output goes to the log given as $1)
timed() {
    local log="$1"
    shift
    local t0 t1
    t0="$(date +%s.%N)"
    "$@" >"$log" 2>&1 || return 1
    t1="$(date +%s.%N)"
    python3 -c "print(f'{$t1 - $t0:.3f}')"
}

# average PSNR (dB) of an APV stream decoded by FFmpeg against the raw source
psnr() { # raw apv pix_fmt WxH log
    "$FFMPEG" -hide_banner -nostats -f rawvideo -pix_fmt "$3" -s "$4" -i "$1" -f apv -i "$2" \
        -lavfi "[1:v]format=$3[d];[0:v][d]psnr" -f null - >"$5" 2>&1 || { echo "n/a"; return; }
    sed -n 's/.*PSNR.*average:\([0-9.inf]*\).*/\1/p' "$5" | tail -n 1
}

printf 'profile\tsize\tcpu_fps\tvulkan_fps\tspeedup\tcpu_bytes\tvulkan_bytes\tcpu_psnr\tvulkan_psnr\n' >"$OUT/results.tsv"
for profile in $PROFILES; do
    pf="$(pix_fmt "$profile")"
    for size in $SIZES; do
        case_name="${profile}_${size}"
        w="${size%x*}"
        h="${size#*x}"
        raw="$WORK/$case_name.raw"
        if [[ -n "$SOURCE" ]]; then
            input=(-i "$SOURCE" -vf "scale=${w}:${h}:flags=lanczos,format=$pf")
        else
            input=(-f lavfi -i "testsrc2=s=${size}:r=30")
        fi
        "$FFMPEG" -hide_banner -v error -y "${input[@]}" -frames:v "$FRAMES" -pix_fmt "$pf" -f rawvideo "$raw" \
            >"$OUT/logs/$case_name.source.log" 2>&1 || die "could not make the source for $case_name"

        cpu_secs="$("$BENCH" "$profile" "$w" "$h" "$FRAMES" "$QP" "$raw" "$WORK/$case_name.cpu.apv" | tee "$OUT/logs/$case_name.cpu.log" | sed -n 's/.*secs=\([0-9.]*\).*/\1/p')"
        cpu_bytes="$(stat -c %s "$WORK/$case_name.cpu.apv")"
        cpu_fps="$(python3 -c "print(f'{$FRAMES / $cpu_secs:.2f}')")"
        cpu_psnr="$(psnr "$raw" "$WORK/$case_name.cpu.apv" "$pf" "$size" "$OUT/logs/$case_name.cpu.psnr.log")"

        vk_fps=n/a speedup=n/a vk_bytes=n/a vk_psnr=n/a
        if [[ "$GPU" == on ]]; then
            if vk_secs="$(timed "$OUT/logs/$case_name.vulkan.log" "$FFMPEG" -hide_banner -v error -xerror -y \
                -init_hw_device "vulkan=vk:$DEVICE" -filter_hw_device vk -f rawvideo -pix_fmt "$pf" -s "$size" -i "$raw" \
                -vf "format=$pf,hwupload" -c:v apv_vulkan -qp "$QP" -f apv "$WORK/$case_name.vulkan.apv")"; then
                vk_fps="$(python3 -c "print(f'{$FRAMES / $vk_secs:.2f}')")"
                speedup="$(python3 -c "print(f'{$vk_fps / $cpu_fps:.2f}')")"
                vk_bytes="$(stat -c %s "$WORK/$case_name.vulkan.apv")"
                vk_psnr="$(psnr "$raw" "$WORK/$case_name.vulkan.apv" "$pf" "$size" "$OUT/logs/$case_name.vulkan.psnr.log")"
            else
                echo "apv_vulkan failed for $case_name (see $OUT/logs/$case_name.vulkan.log)" >&2
            fi
        fi
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$profile" "$size" "$cpu_fps" "$vk_fps" "$speedup" "$cpu_bytes" "$vk_bytes" "$cpu_psnr" "$vk_psnr" \
            | tee -a "$OUT/results.tsv"
        rm -f "$raw"
    done
done

if [[ "$GPU" == on ]]; then
    echo "bit-exact check of our decoder on apv_vulkan streams (the F2b oracle):"
    CFA4_APV_VULKAN_DEVICE="$DEVICE" CFA4_REQUIRE_ORACLES=1 cargo test --release -p cfa4-apv --test ffmpeg_encode_oracle \
        2>&1 | tee "$OUT/logs/oracle.log" | tail -n 5
fi
printf 'D17 gate (plan IV/a): 2160p on the RTX A4000 needs speedup >= 2.0, or >= 50%% less CPU load at the same fps; the oracle must pass.\n'
printf 'Results: %s/results.tsv\n' "$OUT"
