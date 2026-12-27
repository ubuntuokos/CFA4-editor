#!/usr/bin/env bash
# G1 measurement runner. Does not change packaging or the Qt GUI.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
HERE="$ROOT/scripts/dev/g1-viewport"
OUT="$ROOT/target/g1-viewport"
VENDOR="$HERE/html/vendor"
mkdir -p "$OUT" "$VENDOR" "${XDG_RUNTIME_DIR:-/tmp/runtime-cfa4-g1}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp/runtime-cfa4-g1}"
chmod 700 "$XDG_RUNTIME_DIR" || true

THREE_MOD_URL="https://cdn.jsdelivr.net/npm/three@0.188.0/build/three.module.js"
THREE_CORE_URL="https://cdn.jsdelivr.net/npm/three@0.188.0/build/three.core.js"
THREE_LIC_URL="https://raw.githubusercontent.com/mrdoob/three.js/r188/LICENSE"

fetch() {
  local url="$1" dest="$2"
  if [[ ! -f "$dest" ]]; then
    curl -fsSL "$url" -o "$dest"
  fi
}

fetch "$THREE_MOD_URL" "$VENDOR/three.module.js"
fetch "$THREE_CORE_URL" "$VENDOR/three.core.js"
fetch "$THREE_LIC_URL" "$VENDOR/THREE-LICENSE.txt"
sha256sum "$VENDOR/three.module.js" "$VENDOR/three.core.js" "$VENDOR/THREE-LICENSE.txt" | tee "$OUT/three-sha256.txt"
# Pin of the 2026-12-22 jsDelivr / GitHub r188 files used by this G1 run.
echo "39285d39d35cc2200d6f702a4ecdd72289ee905fdc47efee823b3b254221e25d  $VENDOR/three.module.js" | sha256sum -c
echo "d1b39908842386771ba74ea324af1e0e9778f9c3667a95fb2e4bef07038519a7  $VENDOR/three.core.js" | sha256sum -c
echo "8b378ebe60e2fe500158cb0ac71cb5e8b7d92953c2abcc63a0eb90499653b5bc  $VENDOR/THREE-LICENSE.txt" | sha256sum -c

echo "== Candidate B build =="
( cd "$HERE" && cargo test --offline --locked 2>/dev/null || cargo test )
BIN="$HERE/target/debug/cfa4-g1-viewport"
export CFA4_G1_BIN="$BIN"

echo "== Candidate B probe/render =="
# vulkaninfo/wgpu can BadMatch on this VM's DISPLAY; lavapipe works headless.
env -u DISPLAY -u WAYLAND_DISPLAY "$BIN" probe | tee "$OUT/b-probe.json"
env -u DISPLAY -u WAYLAND_DISPLAY "$BIN" render --width 640 --height 360 --frames 30 | tee "$OUT/b-render-640.json"
env -u DISPLAY -u WAYLAND_DISPLAY "$BIN" render --width 1920 --height 1080 --frames 12 | tee "$OUT/b-render-1080.json" || true

echo "== Candidate B protocol =="
printf '%s\n' \
  '{"v":1,"id":1,"kind":"capability"}' \
  '{"v":1,"id":2,"kind":"snapshot","yaw":0.5}' \
  '{"v":1,"id":3,"kind":"delta","base":0,"yaw":1.0}' \
  '{"v":1,"id":4,"kind":"delta","base":1,"yaw":1.0}' \
  '{"v":9,"id":5,"kind":"capability"}' \
  | "$BIN" protocol | tee "$OUT/b-protocol.jsonl"

echo "== Candidate B FrameMaps + Qt =="
QT_QPA_PLATFORM=offscreen "$ROOT/.venv/bin/python" "$HERE/python/candidate_b.py" | tee "$OUT/b-host-offscreen.json" || true
if [[ -n "${DISPLAY:-}" ]]; then
  QT_QPA_PLATFORM=xcb "$ROOT/.venv/bin/python" "$HERE/python/candidate_b.py" | tee "$OUT/b-host-xcb.json" || true
fi

echo "== Candidate A =="
run_a() {
  local name="$1"
  shift
  echo "-- A $name --"
  set +e
  "$@" "$ROOT/.venv/bin/python" "$HERE/python/candidate_a.py" >"$OUT/a-$name.json" 2>"$OUT/a-$name.err"
  local rc=$?
  set -e
  echo "exit $rc" | tee -a "$OUT/a-$name.err"
  cat "$OUT/a-$name.json" || true
}

run_a offscreen env QT_QPA_PLATFORM=offscreen
if [[ -n "${DISPLAY:-}" ]]; then
  run_a xcb env QT_QPA_PLATFORM=xcb DISPLAY="${DISPLAY}"
fi

# Headless Wayland via weston, if present.
if command -v weston >/dev/null; then
  export XDG_RUNTIME_DIR
  weston --backend=headless --socket=wayland-g1 --idle-time=0 >"$OUT/weston.log" 2>&1 &
  WESTON_PID=$!
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    [[ -S "$XDG_RUNTIME_DIR/wayland-g1" ]] && break
    sleep 0.3
  done
  if [[ -S "$XDG_RUNTIME_DIR/wayland-g1" ]]; then
    run_a wayland env -u DISPLAY QT_QPA_PLATFORM=wayland WAYLAND_DISPLAY=wayland-g1
    QT_QPA_PLATFORM=wayland WAYLAND_DISPLAY=wayland-g1 "$ROOT/.venv/bin/python" "$HERE/python/candidate_b.py" | tee "$OUT/b-host-wayland.json" || true
  else
    echo '{"candidate":"A","error":"weston socket missing","status":"NOT TESTED"}' | tee "$OUT/a-wayland.json"
  fi
  kill "$WESTON_PID" 2>/dev/null || true
  wait "$WESTON_PID" 2>/dev/null || true
else
  echo '{"candidate":"A","error":"weston not installed","status":"NOT TESTED"}' | tee "$OUT/a-wayland.json"
fi

echo "== packaging impact =="
"$ROOT/.venv/bin/python" "$HERE/python/packaging_impact.py" | tee "$OUT/packaging.json"

echo "== environment =="
{
  echo "date=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "uname=$(uname -a)"
  . /etc/os-release
  echo "os=$PRETTY_NAME"
  echo "rustc=$(rustc --version)"
  echo "python=$("$ROOT/.venv/bin/python" --version)"
  "$ROOT/.venv/bin/python" -c "import PySide6; print('pyside6', PySide6.__version__)"
  echo "display=${DISPLAY:-}"
  echo "xdg_session=${XDG_SESSION_TYPE:-}"
  lscpu | sed -n '1,20p'
} | tee "$OUT/environment.txt"

echo "results in $OUT"
