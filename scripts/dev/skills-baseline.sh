#!/usr/bin/env bash
# CFA4-SKILLS-PLAN-001 S3-0 4. pont (H-2): engine-side baseline for the S3-2 A/B comparison.
# Measures M3 (idle engine RSS), M4 (engine RSS with the demo project) and M5 (export wall time and
# peak RSS) on the reference machine (docs/development/reference-machine.md). M1/M2 (Qt start, GUI RSS)
# are tied to the finished Qt6 GUI and are not measured here. Installs nothing; writes a record under
# target/audit/skills-s3-baseline/<UTC>/ (copy it to docs/audit/skills-s3-baseline-<UTC>/).
# Usage: scripts/dev/skills-baseline.sh [CORES] [RUNS] [SETTLE_SECS]
#   CORES        cores to pin to (default 0-7: eight physical cores on NUMA node 0)
#   RUNS         warm runs per measure (default 10; the median, minimum and maximum are reported)
#   SETTLE_SECS  seconds to wait after the engine's `hello` before sampling (default 10)
# Needs /usr/bin/time (package `time`) and taskset. Run the same script on the S3-2 parent commit and
# on the S3-2 branch, alternating, on the same machine.
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CORES="${1:-0-7}"
RUNS="${2:-10}"
SETTLE="${3:-10}"

[ -x /usr/bin/time ] || { echo "skills-baseline: /usr/bin/time is missing (install the 'time' package)" >&2; exit 1; }
command -v taskset >/dev/null || { echo "skills-baseline: taskset is missing" >&2; exit 1; }
if [ -x "$ROOT/.venv/bin/python" ]; then PY="$ROOT/.venv/bin/python"; else PY="$(command -v python3)"; fi

OUT="$ROOT/target/audit/skills-s3-baseline/$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$OUT"
cargo build --release --locked -p cfa4-cli
cargo build --release --locked -p cfa4-engine --example bench_export
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}/release"
CLI="$TARGET/cfa4-cli"
BENCH="$TARGET/examples/bench_export"

# The measurement record every report needs (reference-machine.md): CPU, pinned cores, load, commit.
{
    echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "kernel: $(uname -r)"
    echo "cores: $CORES"
    echo "runs: $RUNS (warm), settle: ${SETTLE}s"
    echo "load: $(cut -d' ' -f1-3 /proc/loadavg)"
    echo "git: $(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
    echo "note: engine-side only (M3-M5); not a minimum-machine measurement"
} >"$OUT/record.txt"
lscpu >"$OUT/lscpu.txt" 2>/dev/null || echo "lscpu not available" >"$OUT/lscpu.txt"

# M3/M4: start `cfa4-cli serve`, wait for the `hello` reply, wait SETTLE seconds, read VmRSS/VmHWM.
sample_engine() { # $1 = label, $2... = serve options
    local label="$1"; shift
    : >"$OUT/$label.tsv"
    for _ in $(seq 1 "$RUNS"); do
        "$PY" -I - "$CORES" "$SETTLE" "$CLI" "$@" >>"$OUT/$label.tsv" <<'PY'
import json, subprocess, sys, time
cores, settle, cli, *opts = sys.argv[1:]
p = subprocess.Popen(["taskset", "-c", cores, cli, "serve", "--no-db", *opts],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
try:
    p.stdin.write(b'{"id":1,"method":"hello","params":{}}\n'); p.stdin.flush()
    if not p.stdout.readline():
        sys.exit("no hello reply")
    time.sleep(float(settle))
    # taskset execs the engine, so p.pid is the engine process
    vals = {}
    for line in open(f"/proc/{p.pid}/status"):
        k, _, v = line.partition(":")
        if k in ("VmRSS", "VmHWM"):
            vals[k] = int(v.split()[0])
    print(f"{vals['VmRSS']}\t{vals['VmHWM']}")
finally:
    p.kill(); p.wait()
PY
    done
}
summarise() { # $1 = file, $2 = column, $3 = unit label
    "$PY" -I - "$1" "$2" "$3" <<'PY'
import statistics, sys
path, col, unit = sys.argv[1], int(sys.argv[2]), sys.argv[3]
v = sorted(float(l.split("\t")[col]) for l in open(path) if l.strip())
print(f"median {statistics.median(v):.1f}, min {v[0]:.1f}, max {v[-1]:.1f} {unit} (n={len(v)})")
PY
}

echo "M3: idle engine (no project)"
sample_engine m3-idle
echo "M4: engine with the demo project"
sample_engine m4-demo --demo

# M5: export wall time (s) and peak RSS (KiB) of the documented bench clip, CPU only (--hw is the
# bench's own default: CPU renderer, no hardware encoder), pinned cores, one process per run.
: >"$OUT/m5-export.tsv"
for _ in $(seq 1 "$RUNS"); do
    /usr/bin/time -f '%e\t%M' -a -o "$OUT/m5-export.tsv" taskset -c "$CORES" "$BENCH" --runs 1 >>"$OUT/m5-export.log"
done

{
    echo "M3 idle VmRSS:        $(summarise "$OUT/m3-idle.tsv" 0 kB)"
    echo "M3 idle VmHWM:        $(summarise "$OUT/m3-idle.tsv" 1 kB)"
    echo "M4 demo VmRSS:        $(summarise "$OUT/m4-demo.tsv" 0 kB)"
    echo "M4 demo VmHWM:        $(summarise "$OUT/m4-demo.tsv" 1 kB)"
    echo "M5 export wall:       $(summarise "$OUT/m5-export.tsv" 0 s)"
    echo "M5 export peak RSS:   $(summarise "$OUT/m5-export.tsv" 1 kB)"
} | tee "$OUT/summary.txt"
echo "Send back: $OUT (record.txt, lscpu.txt, summary.txt, raw *.tsv)"
