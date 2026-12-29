# SPDX-License-Identifier: GPL-3.0-or-later
"""The PPA build of CFA4's FFmpeg (packaging/ppa/cfa4-ffmpeg) keeps the flags of build-ffmpeg.sh."""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FLAG = re.compile(r"(?<![,\w])--(?:enable|disable)-[a-z0-9-]+|--glslc=glslc")  # not the -Wl, linker option


def base_flags() -> set[str]:
    text = (ROOT / "scripts/dev/build-ffmpeg.sh").read_text(encoding="utf-8")
    body = text[text.index("flags=(") : text.index("if (( restricted )); then\n  has x264")]
    lines = [line for line in body.splitlines() if not line.lstrip().startswith("#")]
    return set(FLAG.findall("\n".join(lines)))


def ppa_flags() -> set[str]:
    text = (ROOT / "packaging/ppa/cfa4-ffmpeg/debian/rules").read_text(encoding="utf-8")
    body = text[text.index("CONFIGURE_FLAGS :=") : text.index("\n%:")]
    return set(FLAG.findall(body))


def test_ppa_build_uses_the_same_configure_flags() -> None:
    assert ppa_flags() == base_flags()
