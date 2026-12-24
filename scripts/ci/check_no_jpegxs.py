#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""No JPEG XS in any CFA4 package (CFA4-LIVE-STUDIO-001 D10, register row EX-060).

Offline, stdlib only. Exit status 1 with one line per finding, 0 when clean.

  check_no_jpegxs.py --repo                    build scripts and packaging sources enable no JPEG XS library
  check_no_jpegxs.py --tree DIR [--tree DIR]   a staged package tree has no JPEG XS file
  check_no_jpegxs.py --deb FILE                a .deb's file list has no JPEG XS file (needs dpkg-deb)
  check_no_jpegxs.py --codecs FILE|-           `ffmpeg -codecs` output lists no JPEG XS codec
  check_no_jpegxs.py --gst-elements FILE|-     `gst-inspect-1.0` output lists no JPEG XS element (informational for the
                                               router allow-list: a hit is reported, so the test host can tell)
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# A file, library or element name that carries JPEG XS: jpegxs, jpeg-xs, jpeg_xs, svtjpegxs, libjxs, jxs encoder/decoder.
NAME_RE = re.compile(r"(?i)(jpeg[-_ ]?xs|svt[-_]?jpegxs|libjxs|\bjxs[-_]?(enc|dec)\b|\bjxsv\b)")
# Build sources that must never switch JPEG XS on (comments are ignored).
REPO_SOURCES = ["scripts/dev", "packaging"]
# the checker and its test, and the live-studio staging guard that refuses a JPEG XS library (and its test): they name
# JPEG XS only to detect or refuse it
SELF = {"check_no_jpegxs.py", "test_check_no_jpegxs.py", "stage-libobs.sh", "test_stage_libobs.py"}
TEXT_SUFFIXES = {".sh", ".yaml", ".yml", ".env", ".txt", ".cmake", ".toml", ".in", ".py", ".rules", ""}


def scan_names(names: list[str], origin: str) -> list[str]:
    return [f"{origin}: {name}" for name in names if NAME_RE.search(name)]


def scan_tree(root: Path) -> list[str]:
    if not root.is_dir():
        return [f"{root}: not a directory"]
    return scan_names([str(p.relative_to(root)) for p in root.rglob("*")], str(root))


def scan_deb(path: Path) -> list[str]:
    try:
        out = subprocess.run(["dpkg-deb", "-c", str(path)], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError) as exc:
        return [f"{path}: cannot list the package: {exc}"]
    return scan_names([line.split()[-1] for line in out.splitlines() if line.strip()], str(path))


# the flag column of an `ffmpeg -codecs` line: D = a decoder, E = an encoder (".." is a bare descriptor)
FFMPEG_FLAGS_RE = re.compile(r"^\s*([D.])([E.])[V.A.S.D.T.][I.][L.][S.]\s")


def scan_codecs(text: str, origin: str) -> list[str]:
    findings = []
    for line in text.splitlines():
        if not NAME_RE.search(line):
            continue
        flags = FFMPEG_FLAGS_RE.match(line)
        # FFmpeg 8 lists a JPEG XS descriptor ("..VILS jpegxs") with neither a decoder nor an encoder: nothing to ship
        if flags and flags.group(1) == "." and flags.group(2) == ".":
            continue
        findings.append(f"{origin}: {line.strip()}")
    return findings


def scan_repo(root: Path) -> list[str]:
    findings: list[str] = []
    for source in REPO_SOURCES:
        base = root / source
        if not base.exists():
            continue
        for path in sorted(base.rglob("*")):
            if not path.is_file() or path.name in SELF or path.suffix not in TEXT_SUFFIXES:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError):
                continue
            for number, line in enumerate(text.splitlines(), 1):
                # the call of this checker is not a JPEG XS switch: drop its own name before matching
                code = line.split("#", 1)[0].replace("check_no_jpegxs", "")
                if NAME_RE.search(code):
                    findings.append(f"{path.relative_to(root)}:{number}: {line.strip()}")
    return findings


def read_text(arg: str) -> str:
    return sys.stdin.read() if arg == "-" else Path(arg).read_text(encoding="utf-8")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", action="store_true")
    ap.add_argument("--tree", action="append", default=[])
    ap.add_argument("--deb", action="append", default=[])
    ap.add_argument("--codecs", action="append", default=[])
    ap.add_argument("--gst-elements", action="append", default=[])
    args = ap.parse_args(argv)
    if not (args.repo or args.tree or args.deb or args.codecs or args.gst_elements):
        ap.error("nothing to check")
    findings: list[str] = []
    if args.repo:
        findings += scan_repo(Path(__file__).resolve().parents[2])
    for tree in args.tree:
        findings += scan_tree(Path(tree))
    for deb in args.deb:
        findings += scan_deb(Path(deb))
    for codecs in args.codecs:
        findings += scan_codecs(read_text(codecs), "ffmpeg -codecs")
    for elements in args.gst_elements:
        findings += scan_codecs(read_text(elements), "gst-inspect")
    for line in findings:
        print(f"JPEG XS (D10, EX-060): {line}", file=sys.stderr)
    if not findings:
        print("PASS: no JPEG XS found")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
