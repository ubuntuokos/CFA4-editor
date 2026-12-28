#!/usr/bin/env python3
"""Build the out-of-process H.266/VVC decoder helper and the VVenC test encoder (ADR 0013, VVC-02).

`build` fetches VVdeC at the commit pinned in packaging/vvc-decode/vvdec.json, builds it as a shared
library with CMake and compiles packaging/vvc-decode/cfa4-vvc-decode.c against it into a private
prefix (default target/vvc-decoder: bin/cfa4-vvc-decode, lib/libvvdec.so, VVDEC_COMMIT stamp).
Nothing is installed system-wide; packaging into /opt/cfa4 (cfa4-restricted-extras) is VVC-07.

`fixtures` builds VVenC at the pin in vvenc.json into target/vvc-encoder and encodes the test
streams into target/fixtures/vvc (never committed): a 330x202 10 bit stream with intra period 8,
and a 4:0:0 stream. Sources come from ffmpeg (testsrc).

`build --sanitize` makes the helper and VVdeC with AddressSanitizer and UndefinedBehaviorSanitizer
into target/vvc-decoder-asan; it is for fuzzing only, never shipped.

`fuzz` feeds mutated access units, garbage and request sequences to a helper (the sanitizer build by
default) and fails on a sanitizer report, a crash by signal or a hang; failing inputs are kept in
target/vvc-fuzz/failures.

`vtm` builds the JVET reference decoder (VTM, DecoderApp) at the pin in packaging/vvc-decode/vtm.json
into target/vvc-vtm. It is the second decoder of gate G3 (the export test decodes the exported file with it); a
test tool only, never shipped.

Usage:
    python3 scripts/dev/vvc-decoder.py vtm [--jobs N]
    python3 scripts/dev/vvc-decoder.py build [--prefix DIR] [--sanitize] [--jobs N]
    python3 scripts/dev/vvc-decoder.py fixtures [--jobs N]
    python3 scripts/dev/vvc-decoder.py fuzz [--helper EXE] [--rounds N] [--seconds N] [--seed N]

Then: CFA4_REQUIRE_VVC_ORACLE=1 cargo test -p cfa4-codecs --features vvc-external --test vvc_external
Requirements: git, cmake, a C and C++ compiler; ffmpeg for `fixtures`.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PKG = ROOT / "packaging" / "vvc-decode"
HELPER = PKG / "cfa4-vvc-decode.c"
SANITIZE_FLAGS = ["-fsanitize=address,undefined", "-fno-sanitize-recover=undefined", "-fno-omit-frame-pointer", "-g"]


def die(msg: str) -> None:
    sys.exit(f"vvc-decoder: {msg}")


def run(cmd: list[str], **kw) -> None:
    r = subprocess.run(cmd, check=False, capture_output=True, text=True, **kw)
    if r.returncode != 0:
        die(f"{' '.join(cmd[:3])} failed:\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")


def fetch(pin: dict, src: Path) -> None:
    if src.exists():
        head = subprocess.run(["git", "-C", str(src), "rev-parse", "HEAD"], capture_output=True, text=True, check=False).stdout.strip()
        if head == pin["commit"]:
            return
        shutil.rmtree(src)  # a checkout of another (older) pin: start again
    src.parent.mkdir(parents=True, exist_ok=True)
    for cmd in (
        ["git", "init", "-q", str(src)],
        ["git", "-C", str(src), "fetch", "-q", "--depth", "1", pin["repo"], pin["commit"]],
        ["git", "-C", str(src), "checkout", "-q", "FETCH_HEAD"],
    ):
        run(cmd)


def cmake_build(src: Path, build: Path, inst: Path, jobs: int, extra: list[str]) -> None:
    run(
        ["cmake", "-S", str(src), "-B", str(build), "-DCMAKE_BUILD_TYPE=Release", "-DBUILD_SHARED_LIBS=ON",
         f"-DCMAKE_INSTALL_PREFIX={inst}", *extra]
    )
    run(["cmake", "--build", str(build), "-j", str(jobs)])
    run(["cmake", "--install", str(build)])


def cmd_build(args: argparse.Namespace) -> int:
    pin = json.loads((PKG / "vvdec.json").read_text(encoding="utf-8"))
    prefix = (args.prefix or ROOT / "target" / ("vvc-decoder-asan" if args.sanitize else "vvc-decoder")).resolve()
    stamp, exe, hstamp = prefix / "VVDEC_COMMIT", prefix / "bin" / "cfa4-vvc-decode", prefix / "HELPER_MTIME"
    mtime = str(HELPER.stat().st_mtime_ns)
    if exe.is_file() and stamp.is_file() and stamp.read_text().strip() == pin["commit"] and hstamp.is_file() and hstamp.read_text().strip() == mtime:
        print(f"cfa4-vvc-decode already built in {prefix}")
        return 0
    work = prefix / "work"
    src, build = work / "src", work / "build"
    fetch(pin, src)
    extra = ["-DVVDEC_ENABLE_LINK_TIME_OPT=OFF"]
    if args.sanitize:
        flags = " ".join(SANITIZE_FLAGS)
        extra += [f"-DCMAKE_C_FLAGS={flags}", f"-DCMAKE_CXX_FLAGS={flags}", "-DVVDEC_ENABLE_X86_SIMD=ON"]
    cmake_build(src, build, prefix, args.jobs, extra)
    (prefix / "bin").mkdir(parents=True, exist_ok=True)
    cc = os.environ.get("CC", "cc")
    flags = SANITIZE_FLAGS if args.sanitize else ["-O2"]
    run([cc, *flags, "-Wall", "-Wextra", f"-I{prefix / 'include'}", "-o", str(exe), str(HELPER), f"-L{prefix / 'lib'}",
         "-lvvdec", "-Wl,-rpath,$ORIGIN/../lib"])
    stamp.write_text(pin["commit"] + "\n")
    hstamp.write_text(mtime + "\n")
    shutil.rmtree(build, ignore_errors=True)
    print(f"built {exe} (VVdeC {pin['version']})")
    return 0


def ffmpeg() -> str:
    for p in sorted(Path("/opt/cfa4").glob("ffmpeg-*/bin/ffmpeg"), reverse=True):
        return str(p)
    return shutil.which("ffmpeg") or die("ffmpeg not found")


def cmd_vtm(args: argparse.Namespace) -> int:
    pin = json.loads((PKG / "vtm.json").read_text(encoding="utf-8"))
    prefix = ROOT / "target" / "vvc-vtm"
    exe, stamp = prefix / "bin" / "DecoderApp", prefix / "VTM_COMMIT"
    if exe.is_file() and stamp.is_file() and stamp.read_text().strip() == pin["commit"]:
        print(f"DecoderApp already built in {prefix}")
        return 0
    work = prefix / "work"
    src, build = work / "src", work / "build"
    fetch(pin, src)
    run(["cmake", "-S", str(src), "-B", str(build), "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_POLICY_VERSION_MINIMUM=3.5"])
    run(["cmake", "--build", str(build), "--target", "DecoderApp", "-j", str(args.jobs)])
    found = sorted(src.glob("bin/**/DecoderApp")) or sorted(build.glob("**/DecoderApp"))
    found = [p for p in found if p.is_file()]
    if not found:
        die("DecoderApp was not built")
    (prefix / "bin").mkdir(parents=True, exist_ok=True)
    shutil.copy2(found[0], exe)
    stamp.write_text(pin["commit"] + "\n")
    shutil.rmtree(work, ignore_errors=True)
    print(f"built {exe} ({pin['version']})")
    return 0


def cmd_fixtures(args: argparse.Namespace) -> int:
    pin = json.loads((PKG / "vvenc.json").read_text(encoding="utf-8"))
    prefix = ROOT / "target" / "vvc-encoder"
    app = prefix / "bin" / "vvencapp"
    if not app.is_file():
        work = prefix / "work"
        fetch(pin, work / "src")
        cmake_build(work / "src", work / "build", prefix, args.jobs, ["-DVVENC_ENABLE_LINK_TIME_OPT=OFF"])
        shutil.rmtree(work / "build", ignore_errors=True)
    out = ROOT / "target" / "fixtures" / "vvc"
    out.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, LD_LIBRARY_PATH=str(prefix / "lib"))

    def encode(name: str, size: str, pix_fmt: str, fmt: str, frames: int, extra: list[str], noise: bool = False, qp: int = 32) -> None:
        dst = out / name
        if dst.is_file():
            return
        yuv = out / f"{name}.src.yuv"
        run([ffmpeg(), "-v", "error", "-y", "-f", "lavfi", "-i", f"testsrc=size={size}:rate=24" + (",noise=alls=25:allf=t" if noise else ""), "-frames:v", str(frames), "-pix_fmt", pix_fmt, str(yuv)])
        run([str(app), "-i", str(yuv), "-s", size, "-r", "24", "-c", fmt, "--preset", "faster", "-q", str(qp), "--threads", "4", *extra, "-o", str(dst)], env=env)
        yuv.unlink()

    encode("testsrc-330x202-24f-ip8.266", "330x202", "yuv420p10le", "yuv420_10", 24, ["--internal-bitdepth", "10", "--intraperiod", "8"])
    encode("testsrc-330x202-24f-8bit.266", "330x202", "yuv420p", "yuv420", 24, ["--internal-bitdepth", "8", "--intraperiod", "8"])
    encode("testsrc-330x202-24f-mono.266", "330x202", "gray10le", "yuv400_10", 24, ["--internal-bitdepth", "10", "--intraperiod", "8"])
    # 1080p for the performance test (VVC-TEST-021); a source of this size is generated, not downloaded
    encode("testsrc-1920x1080-48f.266", "1920x1080", "yuv420p10le", "yuv420_10", 48, ["--internal-bitdepth", "10", "--intraperiod", "24"], noise=True, qp=12)
    print(f"fixtures in {out}")
    return 0


def au_requests(path: Path) -> list[bytes]:
    """The access units of an Annex B stream as DATA request payloads (pts + Annex B bytes)."""
    import re
    import struct

    data = path.read_bytes()
    starts = [m.start() for m in re.finditer(b"\x00\x00\x01", data)]
    nals = [(s_, starts[i + 1] - 0 if i + 1 < len(starts) else len(data)) for i, s_ in enumerate(starts)]
    aus: list[bytes] = []
    cur = b""
    seen_vcl = False
    for a, b in nals:
        nal = data[a:b].rstrip(b"\x00")
        if len(nal) < 5:
            continue
        ty = nal[4] >> 3
        non_vcl_start = ty in (12, 13, 14, 15, 16, 17, 19, 20, 23)
        vcl = ty <= 11
        in_sh = vcl and len(nal) > 5 and nal[5] & 0x80
        if cur and seen_vcl and (non_vcl_start or in_sh):
            aus.append(cur)
            cur, seen_vcl = b"", False
        cur += b"\x00" + nal
        seen_vcl |= vcl
    if cur:
        aus.append(cur)
    return [struct.pack("<q", i) + au for i, au in enumerate(aus)]


def cmd_fuzz(args: argparse.Namespace) -> int:
    """Feed mutated access units and request sequences to a helper (ASan/UBSan build by default);
    fail on a sanitizer report, a crash by signal or a hang (VVC-TEST-017; plan chapter 6)."""
    import random
    import struct
    import time

    helper = args.helper or ROOT / "target" / "vvc-decoder-asan" / "bin" / "cfa4-vvc-decode"
    if not helper.is_file():
        die(f"{helper} not found (build --sanitize first)")
    seeds = [p for p in sorted((ROOT / "target" / "fixtures" / "vvc").glob("testsrc-330x202-*.266"))]
    if not seeds:
        die("no fixtures (run `fixtures` first)")
    rng = random.Random(args.seed)
    corpus = {p.name: au_requests(p) for p in seeds}
    failures = ROOT / "target" / "vvc-fuzz" / "failures"
    failures.mkdir(parents=True, exist_ok=True)
    runs = 0
    bad = 0
    t_end = time.time() + args.seconds
    while time.time() < t_end and runs < args.rounds:
        name = rng.choice(list(corpus))
        aus = corpus[name]
        # a short random walk over the stream with mutations, resets and flushes
        reqs: list[tuple[bytes, bytes]] = []
        for _ in range(rng.randint(3, 14)):
            r = rng.random()
            if r < 0.08:
                reqs.append((b"RSET", b""))
            elif r < 0.14:
                reqs.append((b"FLSH", b""))
            else:
                payload = bytearray(rng.choice(aus))
                m = rng.random()
                if m < 0.15:
                    del payload[rng.randint(8, len(payload)) :]
                elif m < 0.25:
                    payload += bytes(rng.getrandbits(8) for _ in range(rng.randint(1, 64)))
                elif m < 0.9 and len(payload) > 8:
                    for _ in range(rng.randint(1, 8)):
                        payload[rng.randrange(8, len(payload))] = rng.getrandbits(8)
                reqs.append((b"DATA", bytes(payload)))
        stream = b"".join(tag + struct.pack("<I", len(p)) + p for tag, p in reqs)
        env = dict(os.environ, ASAN_OPTIONS="detect_leaks=0:abort_on_error=0", UBSAN_OPTIONS="print_stacktrace=1")
        try:
            r = subprocess.run([str(helper), "--threads", "2"], input=stream, capture_output=True, timeout=120, env=env)
            err = r.stderr.decode(errors="replace")
            crashed = r.returncode < 0 or "AddressSanitizer" in err or "runtime error" in err
        except subprocess.TimeoutExpired:
            crashed, err = True, "timeout (hang)"
        runs += 1
        if crashed:
            bad += 1
            (failures / f"{args.seed}-{runs}.requests").write_bytes(stream)
            print(f"FAILURE in run {runs}: {err[:400]}")
    print(f"vvc fuzz: {runs} runs, {bad} failures (inputs kept in {failures})")
    return 1 if bad else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build")
    b.add_argument("--prefix", type=Path)
    b.add_argument("--sanitize", action="store_true")
    b.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    b.set_defaults(fn=cmd_build)
    t = sub.add_parser("vtm")
    t.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    t.set_defaults(fn=cmd_vtm)
    f = sub.add_parser("fixtures")
    f.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    f.set_defaults(fn=cmd_fixtures)
    z = sub.add_parser("fuzz")
    z.add_argument("--helper", type=Path)
    z.add_argument("--rounds", type=int, default=2000)
    z.add_argument("--seconds", type=int, default=600)
    z.add_argument("--seed", type=int, default=1)
    z.set_defaults(fn=cmd_fuzz)
    args = ap.parse_args()
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
