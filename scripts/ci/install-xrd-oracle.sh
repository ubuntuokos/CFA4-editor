#!/usr/bin/env bash
# Builds the third external test oracle of the AVS2 decoder (crates/avs2): the PKU-VCL AVS2 reference
# software xRD1.0 (xrddec, the decoder, and xrdenc, the encoder; GPL-2.0-or-later, dual licensed by
# Peking University). Next to davs2 and xavs2 (scripts/ci/install-avs2-oracle.sh) it is an independent
# implementation, so a stream is checked against a second decoder and a second encoder.
#
# xRD1.0 has no public repository. The source is a local archive, named by CFA4_XRD_SRC:
#   CFA4_XRD_SRC=/path/to/PKU-VCL-xRD1.0.zip   (its sha256 is checked)
#   CFA4_XRD_SRC=/path/to/unpacked/xRD1.0      (a directory with source/dec and source/enc)
# Without CFA4_XRD_SRC this script does nothing and succeeds, and the tests skip, so CI stays green.
#
# The archive is a Windows (Visual Studio 2013) project with its own Windows pthread. It is built here
# with gcc/g++ against the system pthread, SSE intrinsics only (no assembly), from a configuration
# header written below; the archive's own configw.h, project files and pthread/ are not used. The
# source, the archive and every sample stay outside the repository (never committed); the binaries go
# to target/xrd-oracle/bin (or the directory given as the first argument). Nothing is linked into or
# shipped with CFA4.
#
#   scripts/ci/install-xrd-oracle.sh [bin-dir]
#
# The tests (crates/avs2/tests/xrd_oracle.rs and the xrd checks in davs2_oracle.rs) find xrddec and
# xrdenc through CFA4_XRD_ORACLE_DIR, else target/xrd-oracle/bin, else PATH.
set -euo pipefail

expected_sha256=c51237864e900fe38a0b8214f8b448d42a6ce55337890d0cf15888d547672bbc

if [[ -z "${CFA4_XRD_SRC:-}" ]]; then
  echo "SKIPPED (xRD oracle): CFA4_XRD_SRC is not set (path of PKU-VCL-xRD1.0.zip or its unpacked directory)"
  exit 0
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
bin="${1:-${CFA4_XRD_ORACLE_DIR:-$root/target/xrd-oracle/bin}}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [[ -d "$CFA4_XRD_SRC" ]]; then
  src="$CFA4_XRD_SRC"
elif [[ -f "$CFA4_XRD_SRC" ]]; then
  actual="$(sha256sum "$CFA4_XRD_SRC" | cut -d' ' -f1)"
  if [[ "$actual" != "$expected_sha256" ]]; then
    echo "xRD oracle: $CFA4_XRD_SRC has sha256 $actual, expected $expected_sha256" >&2
    exit 1
  fi
  mkdir -p "$work/src"
  unzip -q "$CFA4_XRD_SRC" -d "$work/src"
  src="$work/src"
else
  echo "xRD oracle: CFA4_XRD_SRC=$CFA4_XRD_SRC is neither a file nor a directory" >&2
  exit 1
fi
# The archive may hold one top-level directory.
if [[ ! -d "$src/source/dec" ]]; then
  inner="$(find "$src" -maxdepth 2 -type d -path '*/source/dec' | head -n 1)"
  [[ -n "$inner" ]] || { echo "xRD oracle: no source/dec under $src" >&2; exit 1; }
  src="${inner%/source/dec}"
fi

# Linux x86-64 configuration (the role of davs2's configure and the archive's Windows configw.h).
config() {
  cat > "$1/config.h" <<'CFG'
#define SYS_LINUX 1
#define SYS_WINDOWS 0
#define SYS_MACOSX 0
#define SYS_BEOS 0
#define SYS_FREEBSD 0
#define SYS_OPENBSD 0
#define ARCH_X86_64 1
#define ARCH_X86 0
#define HAVE_MMX 0
#define HAVE_ASM 0
#define HAVE_PIC 1
#define HAVE_THREAD 1
#define HAVE_WIN32THREAD 0
#define HAVE_PTHREAD 1
#define HAVE_BEOSTHREAD 0
#define HAVE_POSIXTHREAD 1
#define HAVE_INTERLACED 1
#define HAVE_MALLOC_H 1
#define WORDS_BIGENDIAN 0
#define HAVE_STDINT_H 1
#define HAVE_VECTOREXT 1
#define HAVE_LOG2F 1
#define HAVE_SWSCALE 0
#define HAVE_LAVF 0
#define HAVE_FFMS 0
#define HAVE_GPAC 0
#define HAVE_GF_MALLOC 0
#define HAVE_AVS 0
CFG
}

jobs="$(nproc)"
mkdir -p "$work/dec" "$work/enc" "$bin"

# --- decoder: C++ sources in source/dec/common, the command line in source/dec/test/test.c.
# The sources predate GCC 14 and C++ rules on pointer/integer comparison: -fpermissive, and -DNDEBUG
# drops an assert that compares a pointer with 0.
config "$work/dec"
d="$src/source/dec"
(
  cd "$work/dec"
  for f in "$d"/common/*.cc; do
    echo "g++ -O2 -fPIC -w -fpermissive -DNDEBUG -I. -I$d/common -I$d -c $f -o $(basename "$f" .cc).o"
  done | xargs -P "$jobs" -I{} sh -c '{}'
  gcc -O2 -w -DNDEBUG -I. -I"$d/common" -I"$d" -I"$d/test" -c "$d/test/test.c" -o test.o
  g++ ./*.o -o xrddec -lpthread -lm
)
install -m 0755 "$work/dec/xrddec" "$bin/xrddec"
echo "xRD oracle: xrddec in $bin"

# --- encoder: C sources in source/enc/common and source/enc/encoder, the command line in
# source/enc/test/test.c. Without the Windows thread layer, the ARM code, the GPU stub and the
# bit-estimation test file. The encoder is optional: a failure here keeps xrddec.
config "$work/enc"
e="$src/source/enc"
if (
  cd "$work/enc"
  for f in "$e"/common/*.c "$e"/encoder/*.c; do
    case "$f" in *win32thread*|*common_arm*|*aec_bitest*|*md_gpu*) continue ;; esac
    echo "gcc -O2 -fPIC -w -fcommon -DNDEBUG -include xmmintrin.h -I. -I$e/common -I$e/encoder -I$e -c $f -o $(basename "$f" .c).o"
  done | xargs -P "$jobs" -I{} sh -c '{}'
  gcc -O2 -w -DNDEBUG -include xmmintrin.h -I. -I"$e/common" -I"$e/encoder" -I"$e" -c "$e/test/test.c" -o test.o
  gcc ./*.o -o xrdenc -lpthread -lm
); then
  install -m 0755 "$work/enc/xrdenc" "$bin/xrdenc"
  echo "xRD oracle: xrdenc in $bin"
else
  echo "xRD oracle: xrdenc did not build; only xrddec is available" >&2
fi
