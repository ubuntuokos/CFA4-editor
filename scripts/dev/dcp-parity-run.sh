#!/usr/bin/env bash
# DCP-34: real dcp_inspect parity run and its measurement record (CFA4-DCP-VALIDATION-001, chapter 21).
#
# Runs the native-vs-reference parity test and the real-engine test (crates/dcp-inspect/tests) on the
# owner's Ubuntu 26.04 reference machine and writes a measurement record (Markdown) next to the raw
# logs. The record belongs in the CFA4-Plans repository (docs/plans/CFA4-DCP-VALIDATION-001/), not in
# this repository (R1.14). Nothing is installed globally: no apt, no sudo; missing tools are reported
# with the command to run (setup-dcp-inspect.sh does the same).
#
#   --check             read-only: prerequisites of the engine (setup-dcp-inspect.sh --check)
#   --run [--out DIR]   install+verify the pinned engine, run both tests, write the record into DIR
#   --assemble DIR      build the record from an existing DIR/report.md and DIR/test.log (no test run)
#
# DIR defaults to target/dcp-parity-record. Files written: test.log (raw, unfiltered, R6.3),
# report.md (the parity comparison), RECORD.md (versions, machine, SHA-256 of the files above).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
setup="$here/setup-dcp-inspect.sh"
mode=""
out="$repo/target/dcp-parity-record"

usage() { sed -n '2,15p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check) mode=check ;;
    --run) mode=run ;;
    --assemble) mode=assemble; shift; [[ $# -gt 0 ]] || { echo "--assemble needs a directory" >&2; exit 2; }; out="$1" ;;
    --out) shift; [[ $# -gt 0 ]] || { echo "--out needs a directory" >&2; exit 2; }; out="$1" ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done
[[ -n "$mode" ]] || { usage >&2; exit 2; }

# Pinned values come from the setup script, so the record can never disagree with what was installed.
pinned() { sed -n "s/^$1=\"\\(.*\\)\"/\\1/p" "$setup" | head -1; }

assemble() {
  local dir="$1"
  [[ -f "$dir/report.md" ]] || { echo "missing $dir/report.md" >&2; return 2; }
  [[ -f "$dir/test.log" ]] || { echo "missing $dir/test.log" >&2; return 2; }
  {
    echo "# dcp_inspect parity measurement record"
    echo
    echo "- Date (UTC): $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "- CFA4 commit: $(git -C "$repo" rev-parse HEAD 2>/dev/null || echo unknown)"
    echo "- dcp_inspect: $(pinned ENGINE_VERSION) at $(pinned COMMIT)"
    echo "- Pinned gems: $(sed -n 's/^GEMS=(\(.*\))/\1/p' "$setup" | tr -d '"')"
    if command -v ruby >/dev/null 2>&1; then echo "- Ruby: $(ruby -e 'print RUBY_VERSION')"; fi
    if command -v asdcp-info >/dev/null 2>&1; then
      echo "- asdcp-info: $(command -v asdcp-info) ($(asdcp-info -V 2>&1 | head -1))"
    else
      echo "- asdcp-info: not on PATH (CFA4_ASDCPLIB_PREFIX=${CFA4_ASDCPLIB_PREFIX:-unset})"
    fi
    echo "- OS: $(. /etc/os-release 2>/dev/null && printf '%s' "${PRETTY_NAME:-unknown}")"
    echo "- Kernel: $(uname -r)"
    if command -v lscpu >/dev/null 2>&1; then
      echo
      echo '```'
      lscpu | grep -E '^(Model name|CPU\(s\)|Thread|Core|Socket|NUMA node\(s\))' || true
      echo '```'
    fi
    echo
    echo "## Files (SHA-256)"
    echo
    echo '```'
    (cd "$dir" && sha256sum test.log report.md)
    echo '```'
    echo
    echo "## Test result lines"
    echo
    echo '```'
    grep -E '^(test |test result:|running )' "$dir/test.log" || echo "(no test result lines found)"
    echo '```'
    if grep -q 'dcp_inspect is not installed\|skipping' "$dir/test.log"; then
      echo
      echo "**WARNING: the log mentions a skipped run. This is not a real parity measurement.**"
    fi
  } > "$dir/RECORD.md"
  echo "record: $dir/RECORD.md"
}

case "$mode" in
  check) exec bash "$setup" --check ;;
  assemble) assemble "$out" ;;
  run)
    bash "$setup" --install
    bash "$setup" --verify
    set -a; eval "$(bash "$setup" --print-env)"; set +a
    mkdir -p "$out"
    rm -rf "$repo/target/dcp-parity"
    (cd "$repo" && cargo test -p cfa4-dcp-inspect --release --test parity --test real_engine -- --nocapture) 2>&1 | tee "$out/test.log"
    [[ -f "$repo/target/dcp-parity/report.md" ]] || { echo "no parity report was written: the engine did not run" >&2; exit 1; }
    cp "$repo/target/dcp-parity/report.md" "$out/report.md"
    assemble "$out"
    ;;
esac
