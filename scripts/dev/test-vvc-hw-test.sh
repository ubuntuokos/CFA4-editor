#!/usr/bin/env bash
# Self-test of scripts/dev/vvc-hw-test.sh with a fake DRM tree and stub ffmpeg/vainfo/nvidia-smi.
# Runs on any machine (no GPU needed) and proves that the package picks the right path for the
# three kinds of machine: Intel with VVC (Lunar Lake / Xe3), Intel without (Battlemage), NVIDIA.
set -uo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
T="${KEEP:-$(mktemp -d)}"; [[ -n "${KEEP:-}" ]] || trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin"
fail=0
check() { # description, file, regex
    if grep -Eq "$3" "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}

cat > "$T/bin/ffmpeg" <<'STUB'
#!/usr/bin/env bash
args=("$@"); out="${args[-1]}"
case " $* " in
  *" -hwaccels "*) printf 'Hardware acceleration methods:\nvaapi\ncuda\nqsv\n'; exit 0 ;;
  *" -decoders "*) printf ' V....D vvc                  Versatile Video Coding\n'; exit 0 ;;
  *" -encoders "*) printf ' V....D libvvenc             VVenC\n'; exit 0 ;;
esac
accel=""; for ((i=0;i<${#args[@]};i++)); do [[ "${args[i]}" == -hwaccel ]] && accel="${args[i+1]}"; done
if [[ -n "$accel" ]]; then
    mode_var="STUB_HW_${accel^^}"; mode="${!mode_var:-fail}"
    [[ "$mode" == fail ]] && { echo "Device creation failed: -19" >&2; exit 1; }
    printf '#h\n0, 0, 0, 1, 10, aaaa%s\n' "$([[ $mode == bad ]] && echo 1)" > "$out"; exit 0
fi
printf '#h\n0, 0, 0, 1, 10, aaaa\n' > "$out"
STUB
printf '#!/usr/bin/env bash\necho yuv420p10le\n' > "$T/bin/ffprobe"
printf '#!/usr/bin/env bash\n[[ -n "${STUB_VVC_PROFILE:-}" ]] && echo "      VAProfileVVCMain10              : VAEntrypointVLD"\necho "      VAProfileHEVCMain               : VAEntrypointVLD"\n' > "$T/bin/vainfo"
printf '#!/usr/bin/env bash\n[[ -n "${STUB_NO_NVIDIA:-}" ]] && exit 127\necho "NVIDIA RTX A4000"\n' > "$T/bin/nvidia-smi"
chmod +x "$T/bin/"*
: > "$T/fixture.266"

mkdrm() { # name vendor device
    mkdir -p "$T/$1/card0/device/drm/renderD128"
    echo "$2" > "$T/$1/card0/device/vendor"; echo "$3" > "$T/$1/card0/device/device"
}
run() { # name -> results file
    PATH="$T/bin:$PATH" CFA4_VVC_HW_DRM_ROOT="$T/$1" CFA4_FFMPEG_BIN="$T/bin/ffmpeg" \
        CFA4_VVC_FIXTURE="$T/fixture.266" CFA4_VVC_HW_OUT="$T/out-$1" \
        bash "$ROOT/scripts/dev/vvc-hw-test.sh" > "$T/log-$1" 2>&1
    echo $? > "$T/rc-$1"; ls "$T/out-$1"/*/results.tsv | head -n1 > "$T/res-$1"
}

# Intel with VVC in the driver, hardware decode equal to CPU
mkdrm lnl 0x8086 0x64a0
STUB_VVC_PROFILE=1 STUB_HW_VAAPI=ok STUB_HW_QSV=fail run lnl
r="$(cat "$T/res-lnl")"
check "Intel with VVC: VA-API PASS"  "$r" 'hw-decode-vaapi.*PASS'
check "Intel with VVC: QSV failure is only NOT_SUPPORTED" "$r" 'hw-decode-qsv.*NOT_SUPPORTED'
# the same machine but the hardware output differs: FAIL, exit code 1
STUB_VVC_PROFILE=1 STUB_HW_VAAPI=bad run lnl
check "Intel with VVC, wrong output: FAIL" "$(cat "$T/res-lnl")" 'hw-decode-vaapi.*FAIL'
check "FAIL gives exit code 1" "$T/rc-lnl" '^1$'
# the driver lists VVC but the decode cannot start: FAIL
STUB_VVC_PROFILE=1 STUB_HW_VAAPI=fail run lnl
check "Listed but not decoding: FAIL" "$(cat "$T/res-lnl")" 'hw-decode-vaapi.*FAIL'

# Intel without VVC (Battlemage-like): NOT_SUPPORTED, exit code 0
mkdrm bmg 0x8086 0xe212
run bmg
check "Intel without VVC: NOT_SUPPORTED" "$(cat "$T/res-bmg")" 'hw-decode-vaapi.*NOT_SUPPORTED'
check "NOT_SUPPORTED gives exit code 0" "$T/rc-bmg" '^0$'

# NVIDIA: NVDEC does not decode VVC -> NOT_SUPPORTED; a surprise success would be PASS
mkdrm nv 0x10de 0x24b0
run nv
check "NVIDIA: NOT_SUPPORTED" "$(cat "$T/res-nv")" 'hw-decode-cuda.*NOT_SUPPORTED'
STUB_HW_CUDA=ok run nv
check "NVIDIA with a working NVDEC VVC: PASS" "$(cat "$T/res-nv")" 'hw-decode-cuda.*PASS'

# No GPU at all
mkdir -p "$T/none"
STUB_NO_NVIDIA=1 run none
check "No GPU: SKIP and exit 0" "$(cat "$T/res-none")" 'gpu-detect.*SKIP'
check "No GPU: CPU decode still runs" "$(cat "$T/res-none")" 'cpu-decode.*PASS'

[[ "$fail" -eq 0 ]] && echo "ALL OK" || { echo "SELF-TEST FAILED"; exit 1; }
