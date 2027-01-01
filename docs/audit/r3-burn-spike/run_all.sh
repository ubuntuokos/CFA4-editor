#!/usr/bin/env bash
# R3.0 spike runner for the reference machine (RTX A4000 = compute card). Usage: ./run_all.sh <model-dir> [runs]
# Needs: Rust 1.97.1, LLVM 23 dev (LLVM_SYS_231_PREFIX, only for the cuda build), NVIDIA driver, nvidia-smi.
set -u
D=${1:?model dir with config.json + model.safetensors}; N=${2:-6}
export LLVM_SYS_231_PREFIX=${LLVM_SYS_231_PREFIX:-/usr/lib/llvm-23}
cargo fetch -q
if [ ! -d vendor/pliron-llvm ]; then   # upstream cubecl-llvm 0.11.4 + pliron-llvm 0.19.0 do not compile together (see report)
  mkdir -p vendor .cargo && cp -r "$(ls -d ~/.cargo/registry/src/*/pliron-llvm-0.19.0)" vendor/pliron-llvm
  (cd vendor/pliron-llvm && rm -f Cargo.toml.orig && patch -p2 < ../../patches/pliron-llvm-0.19.0-no-alltargets-init.patch)
  printf '[patch.crates-io]\npliron-llvm = { path = "vendor/pliron-llvm" }\n' > .cargo/config.toml
fi
cargo build --release --features cuda 2>&1 | tail -3
B=target/release/spikechk
nvidia-smi -L; nvidia-smi --query-gpu=index,name,memory.total,driver_version --format=csv
for w in "taskset -c 0-7 $B $D candle $N" "$B $D candle $N" "$B $D flex $N" "$B $D vulkan $N" "$B $D cuda $N"; do
  echo "=== $w"
  ( while true; do nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits >> /tmp/vram.log; sleep 0.2; done ) & P=$!
  : > /tmp/vram.log; $w 2>&1 | tail -$((N+3)); kill $P 2>/dev/null
  echo "vram peak MiB (all GPUs sampled): $(sort -n /tmp/vram.log | tail -1)"
  cp /tmp/out-$(echo $w | awk '{print $(NF-1)}').f32 /tmp/ 2>/dev/null
done
python3 - <<'P'
import numpy as np
r=np.fromfile('/tmp/out-candle.f32',dtype='<f4')
for w in ['flex','vulkan','cuda']:
    try:
        o=np.fromfile(f'/tmp/out-{w}.f32',dtype='<f4'); d=np.abs(o-r)
        print(w,'max abs',d.max(),'rel-L2',np.linalg.norm(o-r)/np.linalg.norm(r))
    except Exception as e: print(w,e)
P
for w in flex vulkan cuda; do target/release/kokoro_layers $w 2>&1; done
