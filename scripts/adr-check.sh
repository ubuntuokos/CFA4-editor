#!/usr/bin/env bash
# ADR Governance dev tooling (F5): runs the offline cfa4-adr validator on ADR files.
# Usage: scripts/adr-check.sh [PATH...]   (default: sibling CFA4-Plans registry)
set -euo pipefail

BIN="${CFA4_ADR_BIN:-}"
if [ -z "$BIN" ]; then
    for cand in \
        "$(dirname "$0")/../AI_modules/target/debug/cfa4-adr" \
        "/home/horvathi/GIT/CFA4-AI_modules/target/debug/cfa4-adr" ; do
        if [ -x "$cand" ]; then BIN="$cand"; break; fi
    done
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then
    echo "cfa4-adr binary not found. Set CFA4_ADR_BIN or build CFA4-AI_modules." >&2
    exit 2
fi

if [ "$#" -eq 0 ]; then
    set -- "/home/horvathi/GIT/CFA4-Plans/docs/architecture/decisions"
fi

echo "ADR check: $*"
"$BIN" validate "$@"
rc=$?
if [ "$rc" -ne 0 ]; then
    echo "ADR validation returned BLOCKER/WARNING (exit $rc)." >&2
fi
exit "$rc"
EOF