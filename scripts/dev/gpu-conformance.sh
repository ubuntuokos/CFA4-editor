#!/usr/bin/env bash
# CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 U5: run `cfa4-cli gpu-conformance` on this machine and
# keep the JSON report. A report goes to CFA4-Plans
# docs/plans/CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001/ (pass that folder with --out-dir); only such
# a report supports a support label above T2.
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || {
    echo "CFA4 GPU conformance requires Linux AMD64" >&2
    exit 2
}
out_dir="$ROOT/target/audit/gpu-conformance"
args=()
while (($#)); do
    case "$1" in
        --out-dir) out_dir="${2:?--out-dir takes a folder}"; shift 2 ;;
        *) args+=("$1"); shift ;;
    esac
done
mkdir -p "$out_dir"
report="$out_dir/gpu-conformance-$(date -u +%Y%m%dT%H%M%SZ).json"
status=0
(cd "$ROOT" && cargo run --locked --release -p cfa4-cli -- gpu-conformance "${args[@]}") >"$report" || status=$?
echo "report: $report (exit $status)"
exit "$status"
