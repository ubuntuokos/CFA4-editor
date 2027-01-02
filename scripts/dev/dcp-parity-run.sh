#!/usr/bin/env bash
# DCP-34: a valódi dcp_inspect-paritásmérés egy lépésben (terv: CFA4-DCP-VALIDATION-001, 21. fejezet).
#
# A szkript fejlesztési mérést végez, nem a termék része. Nem ír a rendszerbe, nem hív apt-ot vagy sudót;
# hiányzó eszköznél kiírja a parancsot (a telepítő elve: semmi globális, lásd setup-dcp-inspect.sh).
#
#   --check                 (alap) csak olvas: előfeltételek és a telepített motor; mindig 0-val tér vissza,
#                           ha maga a szkript lefutott. A végén "READY" vagy "NOT READY".
#   --run                   telepítés és ellenőrzés (setup-dcp-inspect.sh --install --verify), a paritás- és a
#                           valódi-motor teszt, végül a mérési jegyzőkönyv.
#   --protocol REPORT [LOG] csak a jegyzőkönyvet állítja össze a megadott report.md-ből (és a szűretlen
#                           naplóból); ez fut a felhős környezetben is, a tesztek ezt használják.
#
# Környezet:
#   CFA4_PARITY_OUT   kimeneti mappa (alap: target/dcp-parity)
#   CFA4_DCP_INSPECT_DIR, CFA4_ASDCPLIB_PREFIX, CFA4_FFMPEG_CACHE_DIR: mint a setup-dcp-inspect.sh-nál.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
setup="$here/setup-dcp-inspect.sh"
out="${CFA4_PARITY_OUT:-$repo/target/dcp-parity}"

pinned_commit() { sed -n 's/^COMMIT="\([0-9a-f]*\)"$/\1/p' "$setup"; }
pinned_version() { sed -n 's/^ENGINE_VERSION="\(.*\)"$/\1/p' "$setup"; }
pinned_gems() { sed -n 's/^GEMS=(\(.*\))$/\1/p' "$setup" | tr -d '"' ; }

os_pretty() { (. /etc/os-release 2>/dev/null && printf '%s' "${PRETTY_NAME:-unknown}") || printf 'unknown'; }
os_version_id() { (. /etc/os-release 2>/dev/null && printf '%s' "${VERSION_ID:-}") || true; }

check() {
  local ready=1
  echo "== DCP-34 előfeltételek =="
  if [[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 && "$(os_version_id)" == 26.04 ]]; then
    echo "OK      OS: $(os_pretty)"
  else
    echo "MISSING OS: $(os_pretty) ($(uname -m)); a valódi futás Ubuntu 26.04 x86_64-et követel (a motor telepítője elutasítja)"
    ready=0
  fi
  for t in ruby git cargo; do
    if command -v "$t" >/dev/null 2>&1; then echo "OK      $t"; else
      echo "MISSING $t (ruby: sudo apt install ruby ruby-dev build-essential)"; ready=0
    fi
  done
  local asdcp="${CFA4_ASDCPLIB_PREFIX:+$CFA4_ASDCPLIB_PREFIX/bin:}$PATH"
  if PATH="$asdcp" command -v asdcp-info >/dev/null 2>&1; then
    echo "OK      asdcp-info ($(PATH="$asdcp" command -v asdcp-info))"
  else
    echo "MISSING asdcp-info (asdcplib; rendszercsomag, vagy CFA4_ASDCPLIB_PREFIX alá épített kiadás, lásd docs/development/dcp-validation.md)"
    ready=0
  fi
  echo "-- a telepítő saját ellenőrzése --"
  if [[ "$(os_version_id)" == 26.04 ]]; then
    bash "$setup" --check || ready=0
  else
    echo "NOTE    a setup-dcp-inspect.sh --check csak 26.04-en fut; kihagyva"
  fi
  if [[ "$ready" == 1 ]]; then echo "READY"; else echo "NOT READY"; fi
  return 0
}

sha() { sha256sum "$1" | awk '{print $1}'; }

protocol() {
  local report="${1:-}" log="${2:-}"
  [[ -n "$report" && -f "$report" ]] || { echo "report.md nem található: ${report:-<nincs megadva>}" >&2; exit 2; }
  mkdir -p "$out"
  local stamp file
  stamp="$(date -u +%Y-%m-%dT%H-%M-%SZ)"
  file="$out/jegyzokonyv-$stamp.md"
  local commit dirty=""
  commit="$(git -C "$repo" rev-parse HEAD 2>/dev/null || echo unknown)"
  if [[ -n "$(git -C "$repo" status --porcelain 2>/dev/null || true)" ]]; then dirty=" (módosított munkafa)"; fi
  {
    echo "# DCP-paritás mérési jegyzőkönyv"
    echo
    echo "- Időpont (UTC): $stamp"
    echo "- OS: $(os_pretty)"
    echo "- Gép (lscpu): $(lscpu 2>/dev/null | grep -E '^(Model name|CPU\(s\)|Thread\(s\) per core):' | sed 's/  */ /g' | paste -sd ';' | sed 's/;/; /g' || echo n/a)"
    echo "- CFA4 commit: ${commit}${dirty}"
    echo "- dcp_inspect commit: $(pinned_commit) (motor $(pinned_version))"
    echo "- Rögzített gem-ek: $(pinned_gems)"
    local asdcp
    asdcp="${CFA4_ASDCPLIB_PREFIX:+$CFA4_ASDCPLIB_PREFIX/bin:}$PATH"
    if PATH="$asdcp" command -v asdcp-info >/dev/null 2>&1; then
      echo "- asdcp-info: $(PATH="$asdcp" asdcp-info -V 2>&1 | head -n1 || true)"
    else
      echo "- asdcp-info: nincs"
    fi
    echo
    echo "## Kimenetek (SHA-256)"
    echo
    echo "| Fájl | SHA-256 |"
    echo "|---|---|"
    echo "| $(basename "$report") | $(sha "$report") |"
    if [[ -n "$log" && -f "$log" ]]; then echo "| $(basename "$log") (szűretlen napló, R6.3) | $(sha "$log") |"; fi
    echo
    echo "## A paritásjelentés"
    echo
    cat "$report"
  } > "$file"
  echo "$file"
}

run() {
  [[ "$(os_version_id)" == 26.04 ]] || { echo "A valódi futás csak Ubuntu 26.04-en megy (P1); --check mutatja a hiányt." >&2; exit 2; }
  mkdir -p "$out"
  bash "$setup" --install --verify
  local log="$out/run-$(date -u +%Y%m%dT%H%M%SZ).log"
  # A valódi futás: a tesztek a telepített motort keresik; eltérés nem teszthiba (csak az ép csomag).
  (cd "$repo" && cargo test -p cfa4-dcp-inspect --release --test parity --test real_engine -- --nocapture) 2>&1 | tee "$log"
  protocol "$repo/target/dcp-parity/report.md" "$log"
}

case "${1:---check}" in
  --check) check ;;
  --run) run ;;
  --protocol) shift; protocol "$@" ;;
  *) echo "Használat: bash scripts/dev/dcp-parity-run.sh [--check|--run|--protocol REPORT [LOG]]" >&2; exit 2 ;;
esac
